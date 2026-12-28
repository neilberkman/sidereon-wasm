//! Frames + time binding: scale-tagged instants, two-part Julian dates, GNSS
//! week/TOW, leap-second / EOP table provenance, and batched coordinate
//! transforms.
//!
//! Every instant's TT/UT1/TDB scales come from the
//! `UtcInstant::try_time_scales` path, and every transform is the engine's own
//! `*_compute`, so the numbers are bit-identical to what `sidereon-core`
//! produces. The batched transforms take a flat row-major `Float64Array`
//! (`n`-by-3) of states plus a `BigInt64Array` of unix-microsecond epochs and
//! run the per-row loop inside Rust.

use serde::Serialize;
use wasm_bindgen::convert::TryFromJsValue;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

use sidereon_core::astro::frames::nutation::{
    build_skyfield_nutation_matrix, skyfield_iau2000a_radians, skyfield_mean_obliquity_radians,
};
use sidereon_core::astro::frames::precession::compute_skyfield_precession_matrix;
use sidereon_core::astro::frames::transforms::{
    self as transforms, gcrs_to_itrs_compute, gcrs_to_itrs_compute_with_polar_motion,
    gcrs_to_teme_compute, geodetic_to_itrs, greenwich_apparent_sidereal_time_radians,
    greenwich_mean_sidereal_time_radians, itrs_to_gcrs_compute,
    itrs_to_gcrs_compute_with_polar_motion, itrs_to_geodetic_compute, teme_to_gcrs_compute,
    with_ut1_validity, FrameTransformError, PolarMotion, TemeStateKm,
};
use sidereon_core::astro::time::civil::{
    civil_from_j2000_seconds, day_of_year as core_day_of_year, j2000_seconds,
    j2000_seconds_from_split, second_of_day as core_second_of_day,
};
use sidereon_core::astro::time::eop::check_ut1_coverage;
use sidereon_core::astro::time::model::Instant as CoreInstant;
use sidereon_core::astro::time::scales::{
    find_leap_seconds, gps_utc_offset_s as core_gps_utc_offset_s, julian_day_number,
    leap_second_table, tai_utc_offset_s as core_tai_utc_offset_s, ut1_coverage,
};
use sidereon_core::astro::time::{
    instant_to_rounded_unix_microseconds, timescale_offset_at_s, timescale_offset_s,
    ExactEpoch as CoreExactEpoch, ExactEpochQuery as CoreExactEpochQuery,
    GnssWeekTow as CoreGnssWeekTow, JulianDateSplit, LeapSecondHandling, TimeConversionError,
    TimeOffsetError, TimeRounding, TimeScale as CoreTimeScale, TimeScales as CoreTimeScales,
    Ut1Provenance,
};
use sidereon_core::data::{day_of_year as core_data_day_of_year, ProductDate};

use crate::domain_error::{frame_error, nutation_error, precession_error};
use crate::eop::TimeTables;
use crate::error::{
    engine_error, enum_arg, error_with_detail, i32_arg, opt_i32_arg, range_error, type_error,
    ut1_validity, validated_object,
};
use crate::marshal::{
    flat3, instant_from_civil_fields, mat3_flat, rows3, same_len, time_input_error, utc_instant,
    utc_time_scales,
};

const SECONDS_PER_DAY: f64 = 86_400.0;

/// A named time scale. The JS value matches the variant order below.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TimeScale {
    /// Coordinated Universal Time.
    Utc,
    /// International Atomic Time.
    Tai,
    /// Terrestrial Time.
    Tt,
    /// Barycentric Dynamical Time.
    Tdb,
    /// GPS time.
    Gpst,
    /// Galileo System Time.
    Gst,
    /// BeiDou Time.
    Bdt,
    /// GLONASS system time (UTC(SU)-based, leap-second carrying).
    Glonasst,
    /// QZSS system time (steered to GPST).
    Qzsst,
    /// Geocentric Coordinate Time.
    Tcg,
    /// Barycentric Coordinate Time.
    Tcb,
}

impl From<TimeScale> for CoreTimeScale {
    fn from(scale: TimeScale) -> Self {
        match scale {
            TimeScale::Utc => CoreTimeScale::Utc,
            TimeScale::Tai => CoreTimeScale::Tai,
            TimeScale::Tt => CoreTimeScale::Tt,
            TimeScale::Tdb => CoreTimeScale::Tdb,
            TimeScale::Gpst => CoreTimeScale::Gpst,
            TimeScale::Gst => CoreTimeScale::Gst,
            TimeScale::Bdt => CoreTimeScale::Bdt,
            TimeScale::Glonasst => CoreTimeScale::Glonasst,
            TimeScale::Qzsst => CoreTimeScale::Qzsst,
            TimeScale::Tcg => CoreTimeScale::Tcg,
            TimeScale::Tcb => CoreTimeScale::Tcb,
        }
    }
}

impl From<CoreTimeScale> for TimeScale {
    fn from(scale: CoreTimeScale) -> Self {
        match scale {
            CoreTimeScale::Utc => TimeScale::Utc,
            CoreTimeScale::Tai => TimeScale::Tai,
            CoreTimeScale::Tt => TimeScale::Tt,
            CoreTimeScale::Tdb => TimeScale::Tdb,
            CoreTimeScale::Gpst => TimeScale::Gpst,
            CoreTimeScale::Gst => TimeScale::Gst,
            CoreTimeScale::Bdt => TimeScale::Bdt,
            CoreTimeScale::Glonasst => TimeScale::Glonasst,
            CoreTimeScale::Qzsst => TimeScale::Qzsst,
            CoreTimeScale::Tcg => TimeScale::Tcg,
            CoreTimeScale::Tcb => TimeScale::Tcb,
        }
    }
}

/// Short uppercase identifier for a time scale, e.g. `"GPST"`.
#[wasm_bindgen(js_name = timeScaleAbbrev)]
pub fn time_scale_abbrev(scale: TimeScale) -> String {
    CoreTimeScale::from(scale).abbrev().to_string()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TimeOffsetErrorDetailJs {
    family: &'static str,
    kind: &'static str,
    message: String,
    scale: &'static str,
}

fn time_offset_error(error: TimeOffsetError) -> JsValue {
    use TimeOffsetError as E;
    let (kind, scale) = match error {
        E::EpochRequired(scale) => ("EPOCH_REQUIRED", scale),
        E::Unsupported(scale) => ("UNSUPPORTED", scale),
        E::NonFiniteEpoch(scale) => ("NON_FINITE_EPOCH", scale),
    };
    let message = error.to_string();
    error_with_detail(
        "RangeError",
        &message,
        &TimeOffsetErrorDetailJs {
            family: "TimeOffsetError",
            kind,
            message: message.clone(),
            scale,
        },
    )
}

#[wasm_bindgen(typescript_custom_section)]
const TIME_OFFSET_ERROR_TYPES: &'static str = r#"
export type TimeOffsetErrorDetail =
  | {
      readonly family: "TimeOffsetError";
      readonly kind: "EPOCH_REQUIRED";
      readonly message: string;
      readonly scale: "UTC" | "GLONASST";
    }
  | {
      readonly family: "TimeOffsetError";
      readonly kind: "UNSUPPORTED";
      readonly message: string;
      readonly scale: "TCG" | "TDB" | "TCB";
    }
  | {
      readonly family: "TimeOffsetError";
      readonly kind: "NON_FINITE_EPOCH";
      readonly message: string;
      readonly scale: "UTC" | "GLONASST";
    };
"#;

/// Fixed inter-system offset `to_reading - from_reading`, in seconds, for the
/// same physical instant. Add the result to a `from`-scale reading to get the
/// `to`-scale reading.
///
/// Covers the atomic scales (TAI/TT/GPST/GST/QZSST/BDT), whose mutual offsets
/// are constants fixed by their ICDs. Throws a `RangeError` when either scale is
/// UTC-based (`Utc`/`Glonasst`): those carry leap seconds, so their offset is
/// epoch-dependent and needs [`timescaleOffsetAtS`], or for `Tcg`, `Tdb`, or `Tcb` (no fixed
/// offset; resolve it through an `Instant`).
#[wasm_bindgen(js_name = timescaleOffsetS)]
pub fn timescale_offset_s_js(from: TimeScale, to: TimeScale) -> Result<f64, JsValue> {
    timescale_offset_s(from.into(), to.into()).map_err(time_offset_error)
}

/// Leap-aware inter-system offset `to_reading - from_reading`, in seconds, at a
/// given UTC instant. Add the result to a `from`-scale reading to get the
/// `to`-scale reading.
///
/// `utcJd` is the UTC Julian date of the instant; it is consulted only to
/// resolve the leap-second count when `from` or `to` is UTC-based
/// (`Utc`/`Glonasst`), and is ignored for purely atomic pairs. Throws a
/// `RangeError` for `Tcg`/`Tdb`/`Tcb`, or a non-finite `utcJd` when a leap count is needed.
#[wasm_bindgen(js_name = timescaleOffsetAtS)]
pub fn timescale_offset_at_s_js(
    from: TimeScale,
    to: TimeScale,
    utc_jd: f64,
) -> Result<f64, JsValue> {
    timescale_offset_at_s(from.into(), to.into(), utc_jd).map_err(time_offset_error)
}

/// A two-part Julian date: an integer-day boundary plus a residual fraction,
/// preserving sub-microsecond precision across the Julian-date range.
#[wasm_bindgen]
#[derive(Clone, Copy)]
pub struct JulianDate {
    whole: f64,
    fraction: f64,
}

/// Civil calendar fields from a no-leap core time conversion.
#[wasm_bindgen]
#[derive(Clone, Copy)]
pub struct CivilDateTime {
    year: i64,
    month: i64,
    day: i64,
    hour: i64,
    minute: i64,
    second: i64,
}

#[wasm_bindgen(js_name = ExactEpoch)]
#[derive(Clone)]
pub struct ExactEpochValue {
    inner: CoreExactEpoch,
}

impl ExactEpochValue {
    pub(crate) fn from_core(inner: CoreExactEpoch) -> Self {
        Self { inner }
    }

    pub(crate) fn from_js(value: &JsValue, field: &str) -> Result<Option<CoreExactEpoch>, JsValue> {
        if value.is_null() || value.is_undefined() {
            return Ok(None);
        }
        let clone = js_sys::Reflect::get(value, &JsValue::from_str("clone"))?
            .dyn_into::<js_sys::Function>()
            .map_err(|_| type_error(&format!("{field} must be an ExactEpoch instance or null")))?
            .call0(value)?;
        let epoch = ExactEpochValue::try_from_js_value(clone)
            .map_err(|_| type_error(&format!("{field} must be an ExactEpoch instance or null")))?;
        Ok(Some(epoch.inner))
    }

    pub(crate) fn core(&self) -> CoreExactEpoch {
        self.inner
    }
}

#[wasm_bindgen(js_class = "ExactEpoch")]
impl ExactEpochValue {
    #[wasm_bindgen(constructor)]
    pub fn new(
        whole_seconds: js_sys::BigInt,
        attoseconds: js_sys::BigInt,
    ) -> Result<ExactEpochValue, JsValue> {
        let whole_seconds = crate::error::i64_arg(whole_seconds, "wholeSeconds")?;
        let attoseconds = crate::error::u64_arg(attoseconds, "attoseconds")?;

        let inner = CoreExactEpoch::new(whole_seconds, attoseconds)
            .ok_or_else(|| range_error("attoseconds must be below 1e18"))?;
        Ok(ExactEpochValue { inner })
    }

    #[wasm_bindgen(js_name = fromCivil)]
    pub fn from_civil(
        year: f64,
        month: f64,
        day: f64,
        hour: f64,
        minute: f64,
        second: f64,
    ) -> Result<ExactEpochValue, JsValue> {
        let year = crate::error::i32_arg(year, "year")?;
        let month = crate::error::i32_arg(month, "month")?;
        let day = crate::error::i32_arg(day, "day")?;
        let hour = crate::error::i32_arg(hour, "hour")?;
        let minute = crate::error::i32_arg(minute, "minute")?;

        let inner = CoreExactEpoch::from_civil(year, month, day, hour, minute, second)
            .ok_or_else(|| range_error("civil fields do not identify a representable epoch"))?;
        Ok(ExactEpochValue { inner })
    }

    #[wasm_bindgen(js_name = fromJ2000Seconds)]
    pub fn from_j2000_seconds(seconds: f64) -> Result<ExactEpochValue, JsValue> {
        let inner = CoreExactEpoch::from_j2000_seconds(seconds)
            .ok_or_else(|| range_error("J2000 seconds must identify a representable epoch"))?;
        Ok(ExactEpochValue { inner })
    }

    #[wasm_bindgen(js_name = j2000)]
    pub fn j2000() -> ExactEpochValue {
        ExactEpochValue {
            inner: CoreExactEpoch::J2000,
        }
    }

    #[wasm_bindgen(getter, js_name = wholeSeconds)]
    pub fn whole_seconds(&self) -> i64 {
        self.inner.whole_seconds()
    }

    #[wasm_bindgen(getter)]
    pub fn attoseconds(&self) -> u64 {
        self.inner.attoseconds()
    }

    #[wasm_bindgen(getter, js_name = subAttosecondDigits)]
    pub fn sub_attosecond_digits(&self) -> i64 {
        self.inner.sub_attosecond().0
    }

    #[wasm_bindgen(getter, js_name = subAttosecondPlaces)]
    pub fn sub_attosecond_places(&self) -> u16 {
        self.inner.sub_attosecond().1
    }

    #[wasm_bindgen(js_name = j2000Seconds)]
    pub fn j2000_seconds(&self) -> f64 {
        self.inner.j2000_seconds()
    }

    #[wasm_bindgen(js_name = splitJulianDate)]
    pub fn split_julian_date(&self) -> JulianDate {
        let (whole, fraction) = self.inner.split_julian_date();
        JulianDate { whole, fraction }
    }

    #[wasm_bindgen(js_name = secondsSince)]
    pub fn seconds_since(&self, earlier: &ExactEpochValue) -> f64 {
        self.inner.seconds_since(earlier.inner)
    }

    #[wasm_bindgen(js_name = checkedAddSeconds)]
    pub fn checked_add_seconds(&self, seconds: f64) -> Result<ExactEpochValue, JsValue> {
        let inner = self
            .inner
            .checked_add_seconds(seconds)
            .ok_or_else(|| range_error("decimal epoch offset is not representable"))?;
        Ok(ExactEpochValue { inner })
    }

    #[wasm_bindgen(js_name = checkedSubtractSeconds)]
    pub fn checked_subtract_seconds(&self, seconds: f64) -> Result<ExactEpochValue, JsValue> {
        let inner = self
            .inner
            .checked_sub_seconds(seconds)
            .ok_or_else(|| range_error("decimal epoch offset is not representable"))?;
        Ok(ExactEpochValue { inner })
    }

    #[wasm_bindgen(js_name = equals)]
    pub fn equals(&self, other: &ExactEpochValue) -> bool {
        self.inner == other.inner
    }

    #[wasm_bindgen(js_name = clone)]
    pub fn clone_epoch(&self) -> ExactEpochValue {
        ExactEpochValue { inner: self.inner }
    }

    #[wasm_bindgen(js_name = compare)]
    pub fn compare(&self, other: &ExactEpochValue) -> i8 {
        match self.inner.cmp(&other.inner) {
            std::cmp::Ordering::Less => -1,
            std::cmp::Ordering::Equal => 0,
            std::cmp::Ordering::Greater => 1,
        }
    }

    #[wasm_bindgen(js_name = asQuery)]
    pub fn as_query(&self) -> ExactEpochQueryValue {
        ExactEpochQueryValue {
            inner: self.inner.query(),
        }
    }
}

#[wasm_bindgen(js_name = ExactEpochQuery)]
#[derive(Clone)]
pub struct ExactEpochQueryValue {
    inner: CoreExactEpochQuery,
}

impl ExactEpochQueryValue {
    pub(crate) fn core(&self) -> CoreExactEpochQuery {
        self.inner.clone()
    }
}

#[wasm_bindgen(js_class = "ExactEpochQuery")]
impl ExactEpochQueryValue {
    #[wasm_bindgen(js_name = fromBinaryJ2000Seconds)]
    pub fn from_binary_j2000_seconds(seconds: f64) -> Result<ExactEpochQueryValue, JsValue> {
        let inner = CoreExactEpoch::from_binary_j2000_seconds(seconds)
            .ok_or_else(|| range_error("J2000 seconds must be finite"))?;
        Ok(ExactEpochQueryValue { inner })
    }

    #[wasm_bindgen(js_name = fromEpoch)]
    pub fn from_epoch(epoch: &ExactEpochValue) -> ExactEpochQueryValue {
        ExactEpochQueryValue {
            inner: epoch.inner.query(),
        }
    }

    #[wasm_bindgen(js_name = addBinarySeconds)]
    pub fn add_binary_seconds(&self, seconds: f64) -> Result<ExactEpochQueryValue, JsValue> {
        let inner = self
            .inner
            .clone()
            .checked_add_binary_seconds(seconds)
            .ok_or_else(|| range_error("query offset must be finite and representable"))?;
        Ok(ExactEpochQueryValue { inner })
    }

    #[wasm_bindgen(js_name = subtractBinarySeconds)]
    pub fn subtract_binary_seconds(&self, seconds: f64) -> Result<ExactEpochQueryValue, JsValue> {
        let inner = self
            .inner
            .clone()
            .checked_sub_binary_seconds(seconds)
            .ok_or_else(|| range_error("query offset must be finite and representable"))?;
        Ok(ExactEpochQueryValue { inner })
    }

    #[wasm_bindgen(getter, js_name = epoch)]
    pub fn epoch(&self) -> ExactEpochValue {
        ExactEpochValue {
            inner: self.inner.epoch(),
        }
    }

    #[wasm_bindgen(js_name = j2000Seconds)]
    pub fn j2000_seconds(&self) -> f64 {
        self.inner.j2000_seconds()
    }

    #[wasm_bindgen(js_name = secondsSince)]
    pub fn seconds_since(&self, earlier: &ExactEpochQueryValue) -> f64 {
        self.inner.seconds_since_query(&earlier.inner)
    }

    #[wasm_bindgen(js_name = secondsSinceEpoch)]
    pub fn seconds_since_epoch(&self, earlier: &ExactEpochValue) -> f64 {
        self.inner.seconds_since(earlier.inner)
    }

    #[wasm_bindgen(js_name = equals)]
    pub fn equals(&self, other: &ExactEpochQueryValue) -> bool {
        self.inner == other.inner
    }
}

#[wasm_bindgen(js_name = exactEpochAttosecondsPerSecond)]
pub fn exact_epoch_attoseconds_per_second() -> u64 {
    CoreExactEpoch::ATTOSECONDS_PER_SECOND
}

#[wasm_bindgen]
impl CivilDateTime {
    /// Civil year.
    #[wasm_bindgen(getter)]
    pub fn year(&self) -> i64 {
        self.year
    }

    /// Civil month, 1-12.
    #[wasm_bindgen(getter)]
    pub fn month(&self) -> i64 {
        self.month
    }

    /// Civil day of month.
    #[wasm_bindgen(getter)]
    pub fn day(&self) -> i64 {
        self.day
    }

    /// Civil hour of day.
    #[wasm_bindgen(getter)]
    pub fn hour(&self) -> i64 {
        self.hour
    }

    /// Civil minute of hour.
    #[wasm_bindgen(getter)]
    pub fn minute(&self) -> i64 {
        self.minute
    }

    /// Whole civil second of minute.
    #[wasm_bindgen(getter)]
    pub fn second(&self) -> i64 {
        self.second
    }
}

/// Continuous seconds since J2000 for a civil instant.
#[wasm_bindgen(js_name = civilToJ2000Seconds)]
pub fn civil_to_j2000_seconds(
    year: f64,
    month: f64,
    day: f64,
    hour: f64,
    minute: f64,
    second: f64,
) -> Result<f64, JsValue> {
    let year = crate::error::i32_arg(year, "year")?;
    let month = crate::error::i32_arg(month, "month")?;
    let day = crate::error::i32_arg(day, "day")?;
    let hour = crate::error::i32_arg(hour, "hour")?;
    let minute = crate::error::i32_arg(minute, "minute")?;
    Ok(j2000_seconds(year, month, day, hour, minute, second))
}

/// Seconds elapsed since the beginning of a civil day.
#[wasm_bindgen(js_name = secondOfDay)]
pub fn second_of_day(hour: f64, minute: f64, second: f64) -> Result<f64, JsValue> {
    let hour = crate::error::i32_arg(hour, "hour")?;
    let minute = crate::error::i32_arg(minute, "minute")?;
    Ok(core_second_of_day(hour, minute, second))
}

fn product_date(year: i32, month: i32, day: i32) -> Result<ProductDate, JsValue> {
    let month = u8::try_from(month).map_err(|_| range_error("month must fit a calendar date"))?;
    let day = u8::try_from(day).map_err(|_| range_error("day must fit a calendar date"))?;
    ProductDate::new(year, month, day)
        .map_err(|error| range_error(&format!("invalid calendar date: {error}")))
}

/// Fractional day-of-year from a civil calendar date and time.
#[wasm_bindgen(js_name = dayOfYear)]
pub fn day_of_year(
    year: f64,
    month: f64,
    day: f64,
    hour: f64,
    minute: f64,
    second: f64,
) -> Result<f64, JsValue> {
    let year = crate::error::i32_arg(year, "year")?;
    let month = crate::error::i32_arg(month, "month")?;
    let day = crate::error::i32_arg(day, "day")?;
    let hour = crate::error::i32_arg(hour, "hour")?;
    let minute = crate::error::i32_arg(minute, "minute")?;
    Ok(core_day_of_year(year, month, day, hour, minute, second))
}

/// Integer day-of-year from a validated product date.
#[wasm_bindgen(js_name = dataDayOfYear)]
pub fn data_day_of_year(year: f64, month: f64, day: f64) -> Result<u16, JsValue> {
    let year = crate::error::i32_arg(year, "year")?;
    let month = crate::error::i32_arg(month, "month")?;
    let day = crate::error::i32_arg(day, "day")?;

    let date = product_date(year, month, day)?;
    Ok(core_data_day_of_year(date))
}

/// Continuous seconds since J2000 for a split Julian date.
#[wasm_bindgen(js_name = splitJdToJ2000Seconds)]
pub fn split_jd_to_j2000_seconds(jd_whole: f64, jd_fraction: f64) -> f64 {
    j2000_seconds_from_split(jd_whole, jd_fraction)
}

/// Civil calendar fields from whole seconds since J2000.
#[wasm_bindgen(js_name = j2000SecondsToCivil)]
pub fn j2000_seconds_to_civil(seconds: js_sys::BigInt) -> Result<CivilDateTime, JsValue> {
    let seconds = crate::error::i64_arg(seconds, "seconds")?;
    let (year, month, day, hour, minute, second) = civil_from_j2000_seconds(seconds);
    Ok(CivilDateTime {
        year,
        month,
        day,
        hour,
        minute,
        second,
    })
}

#[wasm_bindgen]
impl JulianDate {
    /// Build the no-leap civil UTC two-part Julian date for calendar fields.
    ///
    /// Delegates to `sidereon_core::astro::time::model::Instant::from_utc_civil`:
    /// `(year, month, day, hour, minute, second)` are marshalled through the
    /// engine's `split_julian_date`, tagged UTC, with no leap second applied
    /// (the civil convention the ionosphere / troposphere dispatchers consume).
    /// This is distinct from the leap-aware `Instant`, whose TT/UT1/TDB scales
    /// run the full UTC conversion. `second` may be fractional. Throws a
    /// `RangeError` on an out-of-day field whose residual leaves the one-day
    /// fraction window.
    #[wasm_bindgen(js_name = fromUtcCivil)]
    pub fn from_utc_civil(
        year: f64,
        month: f64,
        day: f64,
        hour: Option<f64>,
        minute: Option<f64>,
        second: Option<f64>,
    ) -> Result<JulianDate, JsValue> {
        let year = crate::error::i32_arg(year, "year")?;
        let month = crate::error::i32_arg(month, "month")?;
        let day = crate::error::i32_arg(day, "day")?;
        let hour = hour
            .map(|value| crate::error::i32_arg(value, "hour"))
            .transpose()?;
        let minute = minute
            .map(|value| crate::error::i32_arg(value, "minute"))
            .transpose()?;

        let instant = CoreInstant::from_utc_civil(
            year,
            month,
            day,
            hour.unwrap_or(0),
            minute.unwrap_or(0),
            second.unwrap_or(0.0),
        )
        .map_err(crate::tropo::time_model_error)?;
        let split = instant
            .julian_date()
            .ok_or_else(|| engine_error("civil instant did not resolve to a split Julian date"))?;
        Ok(JulianDate {
            whole: split.jd_whole,
            fraction: split.fraction,
        })
    }

    /// Integer-day boundary (typically `*.0` or `*.5`).
    #[wasm_bindgen(getter)]
    pub fn whole(&self) -> f64 {
        self.whole
    }

    /// Residual day fraction relative to `whole`.
    #[wasm_bindgen(getter)]
    pub fn fraction(&self) -> f64 {
        self.fraction
    }

    /// The recombined single-`number` Julian date (`whole + fraction`).
    #[wasm_bindgen(getter)]
    pub fn jd(&self) -> f64 {
        let (jd_whole, fraction) = (self.whole, self.fraction);
        JulianDateSplit { jd_whole, fraction }.to_jd()
    }
}

impl JulianDate {
    pub(crate) fn from_split(
        split: Result<JulianDateSplit, TimeConversionError>,
    ) -> Result<JulianDate, JsValue> {
        split
            .map(|split| JulianDate {
                whole: split.jd_whole,
                fraction: split.fraction,
            })
            .map_err(|error| crate::tropo::time_model_error(time_input_error(error)))
    }
}

/// A point in time, tagged UTC, with the precise time scales resolved.
///
/// Construct from a unix-microsecond UTC stamp (a `bigint`) or from UTC calendar
/// fields. The resolved TT/UT1/TDB Julian dates, sidereal time, and
/// precession/nutation are exposed as read-only properties and methods, all from
/// the engine's parity-critical pipeline.
#[wasm_bindgen]
#[derive(Clone, Copy)]
pub struct Instant {
    pub(crate) unix_micros: i64,
}

/// 9999-12-31 23:59:59.999999 UTC, the last instant of the calendar range.
const LAST_UNIX_MICROS: i64 = 253_402_300_799_999_999;

impl Instant {
    pub(crate) fn time_scales(&self) -> Result<CoreTimeScales, JsValue> {
        utc_time_scales("unixMicros", self.unix_micros)
    }
}

fn utc_time_scales_with_tables(
    name: &str,
    unix_us: i64,
    tables: &TimeTables,
    mode: sidereon_core::astro::time::ValidityMode,
) -> Result<CoreTimeScales, JsValue> {
    let _ = utc_instant(name, unix_us)?;
    CoreTimeScales::from_utc_unix_microseconds_validated_with_tables(
        unix_us,
        mode,
        tables.as_core(),
    )
    .map(|validated| validated.value)
    .map_err(coverage_error)
}

/// Resolved time scales (TT, UT1, TDB) computed from embedded or caller-loaded
/// [`TimeTables`], with direct sidereal-time and frame-transform evaluators.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq)]
pub struct TimeScales {
    inner: CoreTimeScales,
}

/// Without `skyfieldCompat` the transforms use the matrices of the other engine
/// paths, so that a transform and its inverse agree.
const SKYFIELD_COMPAT: bool = false;

const CORE_TIME_SCALES: &[CoreTimeScale] = &[
    CoreTimeScale::Utc,
    CoreTimeScale::Tai,
    CoreTimeScale::Tt,
    CoreTimeScale::Tdb,
    CoreTimeScale::Gpst,
    CoreTimeScale::Gst,
    CoreTimeScale::Bdt,
    CoreTimeScale::Glonasst,
    CoreTimeScale::Qzsst,
    CoreTimeScale::Tcg,
    CoreTimeScale::Tcb,
];

pub(crate) fn parse_time_scale_arg(scale: f64, field: &str) -> Result<CoreTimeScale, JsValue> {
    enum_arg(scale, field, "TimeScale", CORE_TIME_SCALES)
}

#[wasm_bindgen]
impl TimeScales {
    /// Resolve time scales from a UTC calendar instant using the embedded tables.
    #[wasm_bindgen(js_name = fromUtc)]
    pub fn from_utc(
        year: f64,
        month: f64,
        day: f64,
        hour: Option<f64>,
        minute: Option<f64>,
        second: Option<f64>,
    ) -> Result<TimeScales, JsValue> {
        let inner = CoreTimeScales::from_utc(
            i32_arg(year, "year")?,
            i32_arg(month, "month")?,
            i32_arg(day, "day")?,
            opt_i32_arg(hour, "hour")?.unwrap_or(0),
            opt_i32_arg(minute, "minute")?.unwrap_or(0),
            second.unwrap_or(0.0),
        )
        .map_err(coverage_error)?;
        Ok(Self { inner })
    }

    /// Resolve time scales from a UTC calendar instant using caller-loaded
    /// [`TimeTables`] under `ut1` (`"strict"` by default, or `"permissive"`).
    #[allow(clippy::too_many_arguments)]
    #[wasm_bindgen(js_name = fromUtcWithTables)]
    pub fn from_utc_with_tables(
        year: f64,
        month: f64,
        day: f64,
        hour: f64,
        minute: f64,
        second: f64,
        tables: &TimeTables,
        #[wasm_bindgen(unchecked_optional_param_type = "Ut1Validity | null")] ut1: Option<String>,
    ) -> Result<TimeScales, JsValue> {
        let mode = ut1_validity(ut1)?;
        let validated = CoreTimeScales::from_utc_validated_with_tables(
            i32_arg(year, "year")?,
            i32_arg(month, "month")?,
            i32_arg(day, "day")?,
            i32_arg(hour, "hour")?,
            i32_arg(minute, "minute")?,
            second,
            mode,
            tables.as_core(),
        )
        .map_err(coverage_error)?;
        Ok(Self {
            inner: validated.value,
        })
    }

    pub(crate) fn core(&self) -> &CoreTimeScales {
        &self.inner
    }

    pub(crate) fn from_core(inner: CoreTimeScales) -> Self {
        Self { inner }
    }

    /// Resolve time scales directly from a split Terrestrial Time Julian date
    /// `(jdWhole, ttFraction)` using the embedded delta-T table.
    #[wasm_bindgen(js_name = fromTtSplit)]
    pub fn from_tt_split(jd_whole: f64, tt_fraction: f64) -> Result<TimeScales, JsValue> {
        let inner = CoreTimeScales::from_tt_split(jd_whole, tt_fraction).map_err(coverage_error)?;
        Ok(Self { inner })
    }

    /// Coverage-policy-enforced variant of [`TimeScales.fromTtSplit`].
    /// Returns `{ value, ut1Degraded }` with `value` the `TimeScales`.
    #[wasm_bindgen(js_name = fromTtSplitValidated, unchecked_return_type = "Ut1Validated<TimeScales>")]
    pub fn from_tt_split_validated(
        jd_whole: f64,
        tt_fraction: f64,
        #[wasm_bindgen(unchecked_optional_param_type = "Ut1Validity | null")] ut1: Option<String>,
    ) -> Result<JsValue, JsValue> {
        let mode = ut1_validity(ut1)?;
        let validated = CoreTimeScales::from_tt_split_validated(jd_whole, tt_fraction, mode)
            .map_err(coverage_error)?;
        validated_object(
            &JsValue::from(Self {
                inner: validated.value,
            }),
            validated.degraded,
        )
    }

    /// Build the 3x3 TEME-to-GCRS rotation matrix `R` for this epoch as a
    /// length-9 row-major `Float64Array`, mapping TEME positions via
    /// `r_gcrs = R * r_teme` and TEME position covariances via
    /// `P_gcrs = R * P_teme * R^T`.
    #[wasm_bindgen(js_name = temeToGcrsMatrix)]
    pub fn teme_to_gcrs_matrix(&self) -> Result<Vec<f64>, JsValue> {
        sidereon_core::astro::frames::transforms::teme_to_gcrs_matrix(&self.inner)
            .map(|matrix| mat3_flat(&matrix))
            .map_err(frame_error)
    }

    /// Resolve time scales from a calendar instant labelled in `scale` using
    /// the embedded tables.
    #[wasm_bindgen(js_name = fromScale)]
    pub fn from_scale(
        #[wasm_bindgen(unchecked_param_type = "TimeScale")] scale: f64,
        year: f64,
        month: f64,
        day: f64,
        hour: Option<f64>,
        minute: Option<f64>,
        second: Option<f64>,
    ) -> Result<TimeScales, JsValue> {
        let scale = parse_time_scale_arg(scale, "scale")?;
        let inner = CoreTimeScales::from_scale(
            scale,
            i32_arg(year, "year")?,
            i32_arg(month, "month")?,
            i32_arg(day, "day")?,
            opt_i32_arg(hour, "hour")?.unwrap_or(0),
            opt_i32_arg(minute, "minute")?.unwrap_or(0),
            second.unwrap_or(0.0),
        )
        .map_err(coverage_error)?;
        Ok(Self { inner })
    }

    /// Resolve time scales from a calendar instant labelled in `scale` using
    /// caller-loaded [`TimeTables`] under `ut1` (`"strict"` by default, or
    /// `"permissive"`).
    #[allow(clippy::too_many_arguments)]
    #[wasm_bindgen(js_name = fromScaleWithTables)]
    pub fn from_scale_with_tables(
        #[wasm_bindgen(unchecked_param_type = "TimeScale")] scale: f64,
        year: f64,
        month: f64,
        day: f64,
        hour: f64,
        minute: f64,
        second: f64,
        tables: &TimeTables,
        #[wasm_bindgen(unchecked_optional_param_type = "Ut1Validity | null")] ut1: Option<String>,
    ) -> Result<TimeScales, JsValue> {
        let scale = parse_time_scale_arg(scale, "scale")?;
        let mode = ut1_validity(ut1)?;
        let validated = CoreTimeScales::from_scale_validated_with_tables(
            scale,
            i32_arg(year, "year")?,
            i32_arg(month, "month")?,
            i32_arg(day, "day")?,
            i32_arg(hour, "hour")?,
            i32_arg(minute, "minute")?,
            second,
            mode,
            tables.as_core(),
        )
        .map_err(coverage_error)?;
        Ok(Self {
            inner: validated.value,
        })
    }

    /// Resolve time scales from nanoseconds since 1970-01-01 in UTC under `ut1`
    /// (`"strict"` by default, or `"permissive"`), with the embedded tables. Returns
    /// `{ value, ut1Degraded }`.
    #[wasm_bindgen(
        js_name = fromUtcUnixNanoseconds,
        unchecked_return_type = "Ut1Validated<TimeScales>"
    )]
    pub fn from_utc_unix_nanoseconds(
        unix_nanoseconds: js_sys::BigInt,
        #[wasm_bindgen(unchecked_optional_param_type = "Ut1Validity | null")] ut1: Option<String>,
    ) -> Result<JsValue, JsValue> {
        let validated = CoreTimeScales::from_utc_unix_nanoseconds_validated_with_tables(
            crate::time_labels::i128_arg(unix_nanoseconds, "unixNanoseconds")?,
            ut1_validity(ut1)?,
            sidereon_core::astro::time::TimeTables::embedded(),
        )
        .map_err(coverage_error)?;
        validated_object(
            &JsValue::from(Self {
                inner: validated.value,
            }),
            validated.degraded,
        )
    }

    /// These time scales as every function accepts them, under a rule for an instant
    /// outside the UT1 table: `"strict"` (the default) throws, `"permissive"` takes UT1 from
    /// the long-term curve. The functions that need UT1 refuse other time scales outside the
    /// table.
    #[wasm_bindgen(js_name = withUt1Validity, unchecked_return_type = "Ut1Validated<TimeScales>")]
    pub fn with_ut1_validity(
        &self,
        #[wasm_bindgen(unchecked_optional_param_type = "Ut1Validity | null")] ut1: Option<String>,
    ) -> Result<JsValue, JsValue> {
        let accepted = with_ut1_validity(&self.inner, ut1_validity(ut1)?, |scales| {
            Ok::<_, FrameTransformError>(*scales)
        })
        .map_err(frame_error)?;
        validated_object(
            &JsValue::from(Self {
                inner: accepted.value,
            }),
            accepted.degraded,
        )
    }

    /// An independent copy.
    #[allow(clippy::should_implement_trait)]
    #[wasm_bindgen(js_name = clone)]
    pub fn copy(&self) -> TimeScales {
        *self
    }

    /// The instant in TT.
    #[wasm_bindgen(js_name = ttInstant)]
    pub fn tt_instant(&self) -> Result<crate::rinex_clock::ClockInstant, JsValue> {
        crate::time_labels::clock_instant(self.inner.tt_instant())
    }

    /// The instant in TDB.
    #[wasm_bindgen(js_name = tdbInstant)]
    pub fn tdb_instant(&self) -> Result<crate::rinex_clock::ClockInstant, JsValue> {
        crate::time_labels::clock_instant(self.inner.tdb_instant())
    }

    /// The instant in TCG.
    #[wasm_bindgen(js_name = tcgInstant)]
    pub fn tcg_instant(&self) -> Result<crate::rinex_clock::ClockInstant, JsValue> {
        crate::time_labels::clock_instant(self.inner.tcg_instant())
    }

    /// The instant in TCB.
    #[wasm_bindgen(js_name = tcbInstant)]
    pub fn tcb_instant(&self) -> Result<crate::rinex_clock::ClockInstant, JsValue> {
        crate::time_labels::clock_instant(self.inner.tcb_instant())
    }

    /// Compare two resolved time-scale snapshots for equality.
    pub fn equals(&self, other: &TimeScales) -> bool {
        self.inner == other.inner
    }

    /// Shared integer Julian-day boundary.
    #[wasm_bindgen(getter, js_name = jdWhole)]
    pub fn jd_whole(&self) -> f64 {
        self.inner.jd_whole
    }

    /// Full Terrestrial Time (TT) Julian date.
    #[wasm_bindgen(getter, js_name = ttJd)]
    pub fn tt_jd(&self) -> f64 {
        self.inner.jd_tt
    }

    /// Full UT1 Julian date.
    #[wasm_bindgen(getter, js_name = ut1Jd)]
    pub fn ut1_jd(&self) -> f64 {
        self.inner.jd_ut1
    }

    /// Full Barycentric Dynamical Time (TDB) Julian date.
    #[wasm_bindgen(getter, js_name = tdbJd)]
    pub fn tdb_jd(&self) -> f64 {
        self.inner.jd_tdb
    }

    /// TT day fraction relative to `jdWhole`.
    #[wasm_bindgen(getter, js_name = ttFraction)]
    pub fn tt_fraction(&self) -> f64 {
        self.inner.tt_fraction
    }

    /// UT1 day fraction relative to `jdWhole`.
    #[wasm_bindgen(getter, js_name = ut1Fraction)]
    pub fn ut1_fraction(&self) -> f64 {
        self.inner.ut1_fraction
    }

    /// TDB day fraction relative to `jdWhole`.
    #[wasm_bindgen(getter, js_name = tdbFraction)]
    pub fn tdb_fraction(&self) -> f64 {
        self.inner.tdb_fraction
    }

    /// Two-part TT Julian date.
    #[wasm_bindgen(getter, js_name = ttJdSplit)]
    pub fn tt_jd_split(&self) -> Result<JulianDate, JsValue> {
        JulianDate::from_split(self.inner.tt_julian_date_split())
    }

    /// Two-part UT1 Julian date.
    #[wasm_bindgen(getter, js_name = ut1JdSplit)]
    pub fn ut1_jd_split(&self) -> Result<JulianDate, JsValue> {
        JulianDate::from_split(self.inner.ut1_julian_date_split())
    }

    /// Two-part TDB Julian date.
    #[wasm_bindgen(getter, js_name = tdbJdSplit)]
    pub fn tdb_jd_split(&self) -> Result<JulianDate, JsValue> {
        JulianDate::from_split(self.inner.tdb_julian_date_split())
    }

    /// Full Geocentric Coordinate Time (TCG) Julian date.
    #[wasm_bindgen(getter, js_name = tcgJd)]
    pub fn tcg_jd(&self) -> f64 {
        self.inner.jd_tcg()
    }

    /// TCG day fraction relative to `jdWhole`.
    #[wasm_bindgen(getter, js_name = tcgFraction)]
    pub fn tcg_fraction(&self) -> f64 {
        self.inner.tcg_fraction()
    }

    /// Two-part TCG Julian date.
    #[wasm_bindgen(getter, js_name = tcgJdSplit)]
    pub fn tcg_jd_split(&self) -> Result<JulianDate, JsValue> {
        JulianDate::from_split(self.inner.tcg_julian_date_split())
    }

    /// Full Barycentric Coordinate Time (TCB) Julian date.
    #[wasm_bindgen(getter, js_name = tcbJd)]
    pub fn tcb_jd(&self) -> f64 {
        self.inner.jd_tcb()
    }

    /// TCB day fraction relative to `jdWhole`.
    #[wasm_bindgen(getter, js_name = tcbFraction)]
    pub fn tcb_fraction(&self) -> f64 {
        self.inner.tcb_fraction()
    }

    /// Two-part TCB Julian date.
    #[wasm_bindgen(getter, js_name = tcbJdSplit)]
    pub fn tcb_jd_split(&self) -> Result<JulianDate, JsValue> {
        JulianDate::from_split(self.inner.tcb_julian_date_split())
    }

    /// Delta-T (TT minus UT1) in seconds.
    #[wasm_bindgen(getter, js_name = deltaTSeconds)]
    pub fn delta_t_seconds(&self) -> f64 {
        (self.inner.tt_fraction - self.inner.ut1_fraction) * SECONDS_PER_DAY
    }

    /// UT1 departure (`"beforeCoverage"`, `"afterCoverage"`, or `undefined`).
    #[wasm_bindgen(getter, js_name = ut1Degraded, unchecked_return_type = "Ut1DegradeReason | undefined")]
    pub fn ut1_degraded(&self) -> Option<String> {
        self.inner
            .ut1_degraded
            .map(|reason| crate::spp::degrade_reason_label(reason).to_owned())
    }

    /// IAU mean obliquity of the ecliptic, radians.
    #[wasm_bindgen(getter, js_name = meanObliquityRadians)]
    pub fn mean_obliquity_radians(&self) -> Result<f64, JsValue> {
        skyfield_mean_obliquity_radians(self.inner.jd_tdb).map_err(nutation_error)
    }

    /// Greenwich Mean Sidereal Time, radians in `[0, 2pi)`.
    #[wasm_bindgen(js_name = gmstRadians)]
    pub fn gmst_radians(&self) -> Result<f64, JsValue> {
        greenwich_mean_sidereal_time_radians(&self.inner).map_err(frame_error)
    }

    /// Greenwich Apparent Sidereal Time, radians in `[0, 2pi)`.
    #[wasm_bindgen(js_name = gastRadians)]
    pub fn gast_radians(&self) -> Result<f64, JsValue> {
        greenwich_apparent_sidereal_time_radians(&self.inner).map_err(frame_error)
    }

    /// GMST under a UT1 validity policy, returning `{ value, ut1Degraded }`.
    #[wasm_bindgen(js_name = gmstRadiansWithValidity, unchecked_return_type = "Ut1Validated<number>")]
    pub fn gmst_radians_with_validity(&self, ut1: Option<String>) -> Result<JsValue, JsValue> {
        let validated = with_ut1_validity(
            &self.inner,
            ut1_validity(ut1)?,
            greenwich_mean_sidereal_time_radians,
        )
        .map_err(frame_error)?;
        validated_object(&JsValue::from_f64(validated.value), validated.degraded)
    }

    /// GAST under a UT1 validity policy, returning `{ value, ut1Degraded }`.
    #[wasm_bindgen(js_name = gastRadiansWithValidity, unchecked_return_type = "Ut1Validated<number>")]
    pub fn gast_radians_with_validity(&self, ut1: Option<String>) -> Result<JsValue, JsValue> {
        let validated = with_ut1_validity(
            &self.inner,
            ut1_validity(ut1)?,
            greenwich_apparent_sidereal_time_radians,
        )
        .map_err(frame_error)?;
        validated_object(&JsValue::from_f64(validated.value), validated.degraded)
    }

    /// IAU 2000A nutation angles `[dpsi, deps]` in radians.
    #[wasm_bindgen(js_name = nutationAngles)]
    pub fn nutation_angles(&self) -> Result<Vec<f64>, JsValue> {
        let (dpsi, deps) = skyfield_iau2000a_radians(self.inner.jd_tt).map_err(nutation_error)?;
        Ok(vec![dpsi, deps])
    }

    /// IAU 2006 precession rotation matrix, flat row-major length 9.
    #[wasm_bindgen(js_name = precessionMatrix)]
    pub fn precession_matrix(&self) -> Result<Vec<f64>, JsValue> {
        let m = compute_skyfield_precession_matrix(self.inner.jd_tdb).map_err(precession_error)?;
        Ok(mat3_flat(&m))
    }

    /// IAU 2000A nutation rotation matrix, flat row-major length 9.
    #[wasm_bindgen(js_name = nutationMatrix)]
    pub fn nutation_matrix(&self) -> Result<Vec<f64>, JsValue> {
        let (dpsi, deps) = skyfield_iau2000a_radians(self.inner.jd_tt).map_err(nutation_error)?;
        let mean_ob = skyfield_mean_obliquity_radians(self.inner.jd_tdb).map_err(nutation_error)?;
        let m = build_skyfield_nutation_matrix(mean_ob, mean_ob + deps, dpsi)
            .map_err(nutation_error)?;
        Ok(mat3_flat(&m))
    }

    /// GCRS-to-ITRS rotation matrix, flat row-major length 9, with zero polar motion
    /// unless it is stated.
    #[wasm_bindgen(js_name = gcrsToItrsMatrix)]
    pub fn gcrs_to_itrs_matrix(
        &self,
        #[wasm_bindgen(unchecked_optional_param_type = "PolarMotionInput | null")]
        polar_motion: JsValue,
    ) -> Result<Vec<f64>, JsValue> {
        match self::polar_motion(polar_motion)? {
            Some(pole) => transforms::gcrs_to_itrs_matrix_with_polar_motion(&self.inner, pole),
            None => transforms::gcrs_to_itrs_matrix(&self.inner),
        }
        .map(|m| mat3_flat(&m))
        .map_err(frame_error)
    }

    /// ITRS-to-GCRS rotation matrix, flat row-major length 9, with zero polar motion
    /// unless it is stated.
    #[wasm_bindgen(js_name = itrsToGcrsMatrix)]
    pub fn itrs_to_gcrs_matrix(
        &self,
        #[wasm_bindgen(unchecked_optional_param_type = "PolarMotionInput | null")]
        polar_motion: JsValue,
    ) -> Result<Vec<f64>, JsValue> {
        match self::polar_motion(polar_motion)? {
            Some(pole) => transforms::itrs_to_gcrs_matrix_with_polar_motion(&self.inner, pole),
            None => transforms::itrs_to_gcrs_matrix(&self.inner),
        }
        .map(|m| mat3_flat(&m))
        .map_err(frame_error)
    }

    /// GCRS to mean-of-date rotation matrix, flat row-major length 9.
    #[wasm_bindgen(js_name = gcrsToMeanOfDateMatrix)]
    pub fn gcrs_to_mean_of_date_matrix(&self) -> Result<Vec<f64>, JsValue> {
        sidereon_core::astro::frames::transforms::gcrs_to_mean_of_date_matrix(&self.inner)
            .map(|m| mat3_flat(&m))
            .map_err(frame_error)
    }

    /// Mean-of-date to GCRS rotation matrix, flat row-major length 9.
    #[wasm_bindgen(js_name = meanOfDateToGcrsMatrix)]
    pub fn mean_of_date_to_gcrs_matrix(&self) -> Result<Vec<f64>, JsValue> {
        sidereon_core::astro::frames::transforms::mean_of_date_to_gcrs_matrix(&self.inner)
            .map(|m| mat3_flat(&m))
            .map_err(frame_error)
    }

    /// Rotation from the mean equator and equinox of date to the ITRS, flat row-major
    /// length 9, with zero polar motion unless it is stated.
    #[wasm_bindgen(js_name = meanOfDateToItrsMatrix)]
    pub fn mean_of_date_to_itrs_matrix(
        &self,
        #[wasm_bindgen(unchecked_optional_param_type = "PolarMotionInput | null")]
        polar_motion: JsValue,
    ) -> Result<Vec<f64>, JsValue> {
        match self::polar_motion(polar_motion)? {
            Some(pole) => {
                transforms::mean_of_date_to_itrs_matrix_with_polar_motion(&self.inner, pole)
            }
            None => transforms::mean_of_date_to_itrs_matrix(&self.inner),
        }
        .map(|m| mat3_flat(&m))
        .map_err(frame_error)
    }

    /// Rotation from the GCRS to the true equator and equinox of date, flat row-major
    /// length 9.
    #[wasm_bindgen(js_name = gcrsToTrueOfDateMatrix)]
    pub fn gcrs_to_true_of_date_matrix(&self) -> Result<Vec<f64>, JsValue> {
        transforms::gcrs_to_true_of_date_matrix(&self.inner)
            .map(|m| mat3_flat(&m))
            .map_err(frame_error)
    }

    /// Azimuth and elevation in degrees and range in kilometres, `[azimuthDeg,
    /// elevationDeg, rangeKm]`, from a station to a GCRS position. `skyfieldCompat`
    /// defaults to false.
    #[wasm_bindgen(js_name = gcrsToTopocentric)]
    pub fn gcrs_to_topocentric(
        &self,
        position_km: &[f64],
        latitude_deg: f64,
        longitude_deg: f64,
        altitude_km: f64,
        skyfield_compat: Option<bool>,
    ) -> Result<Vec<f64>, JsValue> {
        let station = transforms::GeodeticStationKm {
            latitude_deg,
            longitude_deg,
            altitude_km,
        };
        transforms::gcrs_to_topocentric_compute(
            crate::marshal::vec3("positionKm", position_km)?,
            &station,
            &self.inner,
            skyfield_compat.unwrap_or(SKYFIELD_COMPAT),
        )
        .map(|(azimuth, elevation, range)| vec![azimuth, elevation, range])
        .map_err(frame_error)
    }

    /// Transform a single GCRS position `[xKm, yKm, zKm]` to ITRS at these time scales.
    /// `skyfieldCompat` defaults to false, `polarMotion` to zero.
    #[wasm_bindgen(js_name = gcrsToItrs)]
    pub fn gcrs_to_itrs(
        &self,
        position_km: &[f64],
        #[wasm_bindgen(unchecked_optional_param_type = "boolean | null")] skyfield_compat: Option<
            bool,
        >,
        #[wasm_bindgen(unchecked_optional_param_type = "PolarMotionInput | null")]
        polar_motion: JsValue,
    ) -> Result<Vec<f64>, JsValue> {
        gcrs_to_itrs_at(
            crate::marshal::vec3("positionKm", position_km)?,
            &self.inner,
            skyfield_compat.unwrap_or(SKYFIELD_COMPAT),
            self::polar_motion(polar_motion)?,
        )
        .map(|position| position.to_vec())
        .map_err(frame_error)
    }

    /// Transform a single ITRS position `[xKm, yKm, zKm]` to GCRS at these time scales.
    /// `polarMotion` defaults to zero.
    #[wasm_bindgen(js_name = itrsToGcrs)]
    pub fn itrs_to_gcrs(
        &self,
        position_km: &[f64],
        #[wasm_bindgen(unchecked_optional_param_type = "PolarMotionInput | null")]
        polar_motion: JsValue,
    ) -> Result<Vec<f64>, JsValue> {
        itrs_to_gcrs_at(
            crate::marshal::vec3("positionKm", position_km)?,
            &self.inner,
            self::polar_motion(polar_motion)?,
        )
        .map(|position| position.to_vec())
        .map_err(frame_error)
    }

    /// Transform a single TEME position and velocity to GCRS at these time scales.
    /// `skyfieldCompat` defaults to false.
    #[wasm_bindgen(js_name = temeToGcrs)]
    pub fn teme_to_gcrs(
        &self,
        position_km: &[f64],
        velocity_km_s: &[f64],
        skyfield_compat: Option<bool>,
    ) -> Result<FrameStates, JsValue> {
        crate::marshal::vec3("positionKm", position_km)?;
        crate::marshal::vec3("velocityKmS", velocity_km_s)?;
        transform_states(
            teme_to_gcrs_compute,
            position_km,
            velocity_km_s,
            std::slice::from_ref(&self.inner),
            skyfield_compat,
            None,
        )
        .map(|(states, _)| states)
    }

    /// Transform a single GCRS position and velocity to TEME at these time scales.
    /// `skyfieldCompat` defaults to false.
    #[wasm_bindgen(js_name = gcrsToTeme)]
    pub fn gcrs_to_teme(
        &self,
        position_km: &[f64],
        velocity_km_s: &[f64],
        skyfield_compat: Option<bool>,
    ) -> Result<FrameStates, JsValue> {
        crate::marshal::vec3("positionKm", position_km)?;
        crate::marshal::vec3("velocityKmS", velocity_km_s)?;
        transform_states(
            gcrs_to_teme_compute,
            position_km,
            velocity_km_s,
            std::slice::from_ref(&self.inner),
            skyfield_compat,
            None,
        )
        .map(|(states, _)| states)
    }
}

#[wasm_bindgen]
impl Instant {
    /// Build an instant from a unix-microsecond UTC stamp.
    #[wasm_bindgen(js_name = fromUnixMicros)]
    pub fn from_unix_micros(unix_micros: js_sys::BigInt) -> Result<Instant, JsValue> {
        let unix_micros = crate::error::i64_arg(unix_micros, "unixMicros")?;
        Ok(Instant { unix_micros })
    }

    /// Build an instant from UTC calendar fields. `second` may be fractional and
    /// is held to microsecond resolution. Throws a `RangeError` on an
    /// out-of-range calendar field.
    #[wasm_bindgen(js_name = fromUtc)]
    pub fn from_utc(
        year: f64,
        month: f64,
        day: f64,
        hour: Option<f64>,
        minute: Option<f64>,
        second: Option<f64>,
    ) -> Result<Instant, JsValue> {
        let year = crate::error::i32_arg(year, "year")?;
        let month = crate::error::i32_arg(month, "month")?;
        let day = crate::error::i32_arg(day, "day")?;
        let hour = hour
            .map(|value| crate::error::i32_arg(value, "hour"))
            .transpose()?;
        let minute = minute
            .map(|value| crate::error::i32_arg(value, "minute"))
            .transpose()?;

        let hour = hour.unwrap_or(0);
        let minute = minute.unwrap_or(0);
        let second = second.unwrap_or(0.0);
        if !second.is_finite() || second < 0.0 {
            return Err(range_error("second must be finite and non-negative"));
        }
        instant_from_civil_fields(CoreTimeScale::Utc, year, month, day, hour, minute, second)
            .and_then(|instant| {
                instant_to_rounded_unix_microseconds(
                    instant,
                    TimeRounding::Nearest,
                    LeapSecondHandling::Refuse,
                )
            })
            .ok()
            .filter(|unix_micros| *unix_micros <= LAST_UNIX_MICROS)
            .map(|unix_micros| Instant { unix_micros })
            .ok_or_else(|| range_error("UTC calendar field out of range"))
    }

    /// The unix-microsecond UTC stamp backing this instant.
    #[wasm_bindgen(getter, js_name = unixMicros)]
    pub fn unix_micros(&self) -> i64 {
        self.unix_micros
    }

    /// The shared integer Julian-day boundary (TAI-aligned).
    #[wasm_bindgen(getter, js_name = jdWhole)]
    pub fn jd_whole(&self) -> Result<f64, JsValue> {
        Ok(self.time_scales()?.jd_whole)
    }

    /// Full Terrestrial Time (TT) Julian date.
    #[wasm_bindgen(getter, js_name = ttJd)]
    pub fn tt_jd(&self) -> Result<f64, JsValue> {
        Ok(self.time_scales()?.jd_tt)
    }

    /// Full UT1 Julian date.
    #[wasm_bindgen(getter, js_name = ut1Jd)]
    pub fn ut1_jd(&self) -> Result<f64, JsValue> {
        Ok(self.time_scales()?.jd_ut1)
    }

    /// Full Barycentric Dynamical Time (TDB) Julian date.
    #[wasm_bindgen(getter, js_name = tdbJd)]
    pub fn tdb_jd(&self) -> Result<f64, JsValue> {
        Ok(self.time_scales()?.jd_tdb)
    }

    /// TT day fraction relative to `jdWhole`.
    #[wasm_bindgen(getter, js_name = ttFraction)]
    pub fn tt_fraction(&self) -> Result<f64, JsValue> {
        Ok(self.time_scales()?.tt_fraction)
    }

    /// UT1 day fraction relative to `jdWhole`.
    #[wasm_bindgen(getter, js_name = ut1Fraction)]
    pub fn ut1_fraction(&self) -> Result<f64, JsValue> {
        Ok(self.time_scales()?.ut1_fraction)
    }

    /// TDB day fraction relative to `jdWhole`.
    #[wasm_bindgen(getter, js_name = tdbFraction)]
    pub fn tdb_fraction(&self) -> Result<f64, JsValue> {
        Ok(self.time_scales()?.tdb_fraction)
    }

    /// The two-part TT Julian date (`jdWhole`, `ttFraction`).
    #[wasm_bindgen(getter, js_name = ttJdSplit)]
    pub fn tt_jd_split(&self) -> Result<JulianDate, JsValue> {
        JulianDate::from_split(self.time_scales()?.tt_julian_date_split())
    }

    /// The two-part UT1 Julian date (`jdWhole`, `ut1Fraction`).
    #[wasm_bindgen(getter, js_name = ut1JdSplit)]
    pub fn ut1_jd_split(&self) -> Result<JulianDate, JsValue> {
        JulianDate::from_split(self.time_scales()?.ut1_julian_date_split())
    }

    /// The two-part TDB Julian date (`jdWhole`, `tdbFraction`).
    #[wasm_bindgen(getter, js_name = tdbJdSplit)]
    pub fn tdb_jd_split(&self) -> Result<JulianDate, JsValue> {
        JulianDate::from_split(self.time_scales()?.tdb_julian_date_split())
    }

    /// Full Geocentric Coordinate Time (TCG) Julian date.
    #[wasm_bindgen(getter, js_name = tcgJd)]
    pub fn tcg_jd(&self) -> Result<f64, JsValue> {
        Ok(self.time_scales()?.jd_tcg())
    }

    /// TCG day fraction relative to `jdWhole`.
    #[wasm_bindgen(getter, js_name = tcgFraction)]
    pub fn tcg_fraction(&self) -> Result<f64, JsValue> {
        Ok(self.time_scales()?.tcg_fraction())
    }

    /// Two-part TCG Julian date.
    #[wasm_bindgen(getter, js_name = tcgJdSplit)]
    pub fn tcg_jd_split(&self) -> Result<JulianDate, JsValue> {
        JulianDate::from_split(self.time_scales()?.tcg_julian_date_split())
    }

    /// Full Barycentric Coordinate Time (TCB) Julian date.
    #[wasm_bindgen(getter, js_name = tcbJd)]
    pub fn tcb_jd(&self) -> Result<f64, JsValue> {
        Ok(self.time_scales()?.jd_tcb())
    }

    /// TCB day fraction relative to `jdWhole`.
    #[wasm_bindgen(getter, js_name = tcbFraction)]
    pub fn tcb_fraction(&self) -> Result<f64, JsValue> {
        Ok(self.time_scales()?.tcb_fraction())
    }

    /// Two-part TCB Julian date.
    #[wasm_bindgen(getter, js_name = tcbJdSplit)]
    pub fn tcb_jd_split(&self) -> Result<JulianDate, JsValue> {
        JulianDate::from_split(self.time_scales()?.tcb_julian_date_split())
    }

    /// Delta-T (TT minus UT1), seconds.
    #[wasm_bindgen(getter, js_name = deltaTSeconds)]
    pub fn delta_t_seconds(&self) -> Result<f64, JsValue> {
        let ts = self.time_scales()?;
        Ok((ts.tt_fraction - ts.ut1_fraction) * SECONDS_PER_DAY)
    }

    /// IAU mean obliquity of the ecliptic, radians.
    #[wasm_bindgen(getter, js_name = meanObliquityRadians)]
    pub fn mean_obliquity_radians(&self) -> Result<f64, JsValue> {
        skyfield_mean_obliquity_radians(self.time_scales()?.jd_tdb).map_err(nutation_error)
    }

    /// The UT1 departure of this instant's time scales: `"beforeCoverage"` or
    /// `"afterCoverage"` when the instant lies outside the UT1 table and UT1
    /// comes from the long-term delta-T curve, `undefined` inside the table.
    #[wasm_bindgen(getter, js_name = ut1Degraded, unchecked_return_type = "Ut1DegradeReason | undefined")]
    pub fn ut1_degraded(&self) -> Result<Option<String>, JsValue> {
        Ok(self
            .time_scales()?
            .ut1_degraded
            .map(|reason| crate::spp::degrade_reason_label(reason).to_owned()))
    }

    /// [`gmstRadians`] under a UT1 validity policy: `"strict"` (the default)
    /// refuses an instant outside the UT1 table, `"permissive"` accepts it.
    /// Returns `{ value, ut1Degraded }`.
    #[wasm_bindgen(js_name = gmstRadiansWithValidity, unchecked_return_type = "Ut1Validated<number>")]
    pub fn gmst_radians_with_validity(&self, ut1: Option<String>) -> Result<JsValue, JsValue> {
        let validated = with_ut1_validity(
            &self.time_scales()?,
            ut1_validity(ut1)?,
            greenwich_mean_sidereal_time_radians,
        )
        .map_err(frame_error)?;
        validated_object(&JsValue::from_f64(validated.value), validated.degraded)
    }

    /// [`gastRadians`] under a UT1 validity policy, as
    /// [`gmstRadiansWithValidity`].
    #[wasm_bindgen(js_name = gastRadiansWithValidity, unchecked_return_type = "Ut1Validated<number>")]
    pub fn gast_radians_with_validity(&self, ut1: Option<String>) -> Result<JsValue, JsValue> {
        let validated = with_ut1_validity(
            &self.time_scales()?,
            ut1_validity(ut1)?,
            greenwich_apparent_sidereal_time_radians,
        )
        .map_err(frame_error)?;
        validated_object(&JsValue::from_f64(validated.value), validated.degraded)
    }

    /// Greenwich Mean Sidereal Time, radians in `[0, 2pi)`.
    #[wasm_bindgen(js_name = gmstRadians)]
    pub fn gmst_radians(&self) -> Result<f64, JsValue> {
        greenwich_mean_sidereal_time_radians(&self.time_scales()?).map_err(frame_error)
    }

    /// Greenwich Apparent Sidereal Time, radians in `[0, 2pi)`.
    #[wasm_bindgen(js_name = gastRadians)]
    pub fn gast_radians(&self) -> Result<f64, JsValue> {
        greenwich_apparent_sidereal_time_radians(&self.time_scales()?).map_err(frame_error)
    }

    /// IAU 2000A nutation in longitude and obliquity `[dpsi, deps]`, radians,
    /// as a `Float64Array` of length 2.
    #[wasm_bindgen(js_name = nutationAngles)]
    pub fn nutation_angles(&self) -> Result<Vec<f64>, JsValue> {
        let (dpsi, deps) =
            skyfield_iau2000a_radians(self.time_scales()?.jd_tt).map_err(nutation_error)?;
        Ok(vec![dpsi, deps])
    }

    /// IAU 2006 precession rotation matrix as a flat row-major `Float64Array` of
    /// length 9 (3-by-3).
    #[wasm_bindgen(js_name = precessionMatrix)]
    pub fn precession_matrix(&self) -> Result<Vec<f64>, JsValue> {
        let m = compute_skyfield_precession_matrix(self.time_scales()?.jd_tdb)
            .map_err(precession_error)?;
        Ok(mat3_flat(&m))
    }

    /// IAU 2000A nutation rotation matrix as a flat row-major `Float64Array` of
    /// length 9 (3-by-3).
    #[wasm_bindgen(js_name = nutationMatrix)]
    pub fn nutation_matrix(&self) -> Result<Vec<f64>, JsValue> {
        let ts = self.time_scales()?;
        let (dpsi, deps) = skyfield_iau2000a_radians(ts.jd_tt).map_err(nutation_error)?;
        let mean_ob = skyfield_mean_obliquity_radians(ts.jd_tdb).map_err(nutation_error)?;
        let m = build_skyfield_nutation_matrix(mean_ob, mean_ob + deps, dpsi)
            .map_err(nutation_error)?;
        Ok(mat3_flat(&m))
    }

    /// The time scales of this instant by the embedded tables. Outside the UT1 table they
    /// carry the mark `ut1Degraded`, and the functions that need UT1 refuse them;
    /// `TimeScales.withUt1Validity` accepts them.
    #[wasm_bindgen(js_name = timeScales)]
    pub fn resolved(&self) -> Result<TimeScales, JsValue> {
        self.time_scales().map(TimeScales::from_core)
    }

    /// Resolve [`TimeScales`] at this instant using caller-loaded [`TimeTables`]
    /// under `ut1` (`"strict"` by default, or `"permissive"`).
    #[wasm_bindgen(js_name = timeScalesWithTables)]
    pub fn time_scales_with_tables(
        &self,
        tables: &TimeTables,
        #[wasm_bindgen(unchecked_optional_param_type = "Ut1Validity | null")] ut1: Option<String>,
    ) -> Result<TimeScales, JsValue> {
        let mode = ut1_validity(ut1)?;
        let inner = utc_time_scales_with_tables("unixMicros", self.unix_micros, tables, mode)?;
        Ok(TimeScales { inner })
    }
}

/// A GNSS week number plus time-of-week, tagged by constellation.
#[wasm_bindgen]
#[derive(Clone, Copy)]
pub struct GnssWeekTow {
    inner: CoreGnssWeekTow,
}

impl GnssWeekTow {
    pub(crate) fn from_core(inner: CoreGnssWeekTow) -> Self {
        Self { inner }
    }
}

#[wasm_bindgen]
impl GnssWeekTow {
    /// Create a week/TOW. Throws a `RangeError` on an invalid value.
    #[wasm_bindgen(constructor)]
    pub fn new(system: TimeScale, week: f64, tow_s: f64) -> Result<GnssWeekTow, JsValue> {
        let week = crate::error::u32_arg(week, "week")?;

        Ok(GnssWeekTow {
            inner: CoreGnssWeekTow::new(system.into(), week, tow_s)
                .map_err(crate::tropo::time_model_error)?,
        })
    }

    /// The constellation/system whose week/TOW convention this uses.
    #[wasm_bindgen(getter)]
    pub fn system(&self) -> TimeScale {
        self.inner.system.into()
    }

    /// Week number (constellation-native, may have rolled over).
    #[wasm_bindgen(getter)]
    pub fn week(&self) -> u32 {
        self.inner.week
    }

    /// Time of week, seconds, nominally `[0, 604800)`.
    #[wasm_bindgen(getter, js_name = towS)]
    pub fn tow_s(&self) -> f64 {
        self.inner.tow_s
    }

    /// Normalize so `towS` lands in `[0, 604800)`, carrying whole weeks into
    /// `week`. Negative `towS` borrows from the week count.
    pub fn normalized(&self) -> Result<GnssWeekTow, JsValue> {
        Ok(GnssWeekTow {
            inner: self
                .inner
                .normalized()
                .map_err(crate::tropo::time_model_error)?,
        })
    }

    /// Apply a 1024-week rollover count to recover the continuous week number.
    #[wasm_bindgen(js_name = unrolledWeek)]
    pub fn unrolled_week(&self, rollovers: f64) -> Result<u32, JsValue> {
        let rollovers = crate::error::u32_arg(rollovers, "rollovers")?;

        self.inner
            .unrolled_week(rollovers)
            .map_err(crate::tropo::time_model_error)
    }
}

impl GnssWeekTow {
    pub(crate) fn core(self) -> CoreGnssWeekTow {
        self.inner
    }
}

/// Provenance and coverage of the embedded IERS leap-second (TAI-UTC) table.
#[wasm_bindgen]
pub struct LeapSecondTable {
    source: String,
    first_mjd: i32,
    last_mjd: i32,
    entries: usize,
}

#[wasm_bindgen]
impl LeapSecondTable {
    /// Human-readable provenance string for the table.
    #[wasm_bindgen(getter)]
    pub fn source(&self) -> String {
        self.source.clone()
    }

    /// Modified Julian date of the first table entry.
    #[wasm_bindgen(getter, js_name = firstMjd)]
    pub fn first_mjd(&self) -> i32 {
        self.first_mjd
    }

    /// Modified Julian date of the last table entry.
    #[wasm_bindgen(getter, js_name = lastMjd)]
    pub fn last_mjd(&self) -> i32 {
        self.last_mjd
    }

    /// Number of entries in the table.
    #[wasm_bindgen(getter)]
    pub fn entries(&self) -> usize {
        self.entries
    }
}

/// Provenance and coverage of a UT1-UTC / delta-T (EOP) table.
#[wasm_bindgen]
pub struct Ut1Coverage(pub(crate) Ut1Provenance);

#[wasm_bindgen]
impl Ut1Coverage {
    /// Human-readable provenance string for the table.
    #[wasm_bindgen(getter)]
    pub fn source(&self) -> String {
        self.0.source.to_string()
    }

    /// Modified Julian date of the first table entry.
    #[wasm_bindgen(getter, js_name = firstMjd)]
    pub fn first_mjd(&self) -> i32 {
        self.0.first_mjd
    }

    /// Modified Julian date of the last table entry.
    #[wasm_bindgen(getter, js_name = lastMjd)]
    pub fn last_mjd(&self) -> i32 {
        self.0.last_mjd
    }

    /// TT Julian date of the first table entry (coverage lower bound).
    #[wasm_bindgen(getter, js_name = firstJdTt)]
    pub fn first_jd_tt(&self) -> f64 {
        self.0.first_jd_tt
    }

    /// TT Julian date of the last table entry (coverage upper bound).
    #[wasm_bindgen(getter, js_name = lastJdTt)]
    pub fn last_jd_tt(&self) -> f64 {
        self.0.last_jd_tt
    }

    /// Number of entries in the table.
    #[wasm_bindgen(getter)]
    pub fn entries(&self) -> usize {
        self.0.entries
    }

    /// Whether the table covers a TT Julian date.
    #[wasm_bindgen(js_name = coversJdTt)]
    pub fn covers_jd_tt(&self, jd_tt: f64) -> bool {
        self.0.covers_jd_tt(jd_tt)
    }

    /// Check a TT Julian date against the table under a UT1 validity policy. `null` inside
    /// it. Outside it, `"permissive"` gives on which side, and `"strict"` (the default)
    /// throws a `CoverageError`.
    #[wasm_bindgen(unchecked_return_type = "Ut1DegradeReason | null")]
    pub fn check(
        &self,
        jd_tt: f64,
        #[wasm_bindgen(unchecked_optional_param_type = "Ut1Validity | null")] ut1: Option<String>,
    ) -> Result<JsValue, JsValue> {
        check_ut1_coverage(&self.0, jd_tt, ut1_validity(ut1)?)
            .map(|reason| {
                reason.map_or(JsValue::NULL, |reason| {
                    crate::spp::degrade_reason_label(reason).into()
                })
            })
            .map_err(coverage_error)
    }
}

/// TAI-UTC (cumulative leap seconds) in effect on a UTC calendar date.
#[wasm_bindgen(js_name = leapSeconds)]
pub fn leap_seconds(year: f64, month: f64, day: f64) -> Result<f64, JsValue> {
    let year = crate::error::i32_arg(year, "year")?;
    let month = crate::error::i32_arg(month, "month")?;
    let day = crate::error::i32_arg(day, "day")?;
    Ok(leap_seconds_on(year, month, day))
}

fn leap_seconds_on(year: i32, month: i32, day: i32) -> f64 {
    let jd_utc_midnight = julian_day_number(year, month, day) as f64 - 0.5;
    find_leap_seconds(jd_utc_midnight)
}

/// TAI-UTC (cumulative leap seconds) in effect on a UTC calendar date.
///
/// This is **not** the GNSS "GPS - UTC" offset; for the quantity a GPS receiver
/// applies use [`gpsUtcOffsetS`] (they differ by a constant 19 s). Delegates to
/// `sidereon_core::astro::time::scales::tai_utc_offset_s`.
#[wasm_bindgen(js_name = taiUtcOffsetS)]
pub fn tai_utc_offset_s(year: f64, month: f64, day: f64) -> Result<f64, JsValue> {
    let year = crate::error::i32_arg(year, "year")?;
    let month = crate::error::i32_arg(month, "month")?;
    let day = crate::error::i32_arg(day, "day")?;
    let jd_utc_midnight = julian_day_number(year, month, day) as f64 - 0.5;
    Ok(core_tai_utc_offset_s(jd_utc_midnight))
}

/// GPS - UTC (the GNSS leap-second offset since the GPS epoch) on a UTC calendar
/// date: the IS-GPS-200 quantity broadcast in the navigation message (18 s from
/// 2017-01-01). Equals `taiUtcOffsetS - 19`. Use this, not [`taiUtcOffsetS`],
/// whenever you mean the leap seconds a GPS receiver applies. Delegates to
/// `sidereon_core::astro::time::scales::gps_utc_offset_s`.
#[wasm_bindgen(js_name = gpsUtcOffsetS)]
pub fn gps_utc_offset_s(year: f64, month: f64, day: f64) -> Result<f64, JsValue> {
    let year = crate::error::i32_arg(year, "year")?;
    let month = crate::error::i32_arg(month, "month")?;
    let day = crate::error::i32_arg(day, "day")?;
    let jd_utc_midnight = julian_day_number(year, month, day) as f64 - 0.5;
    Ok(core_gps_utc_offset_s(jd_utc_midnight))
}

/// Provenance and coverage of the embedded leap-second (TAI-UTC) table.
#[wasm_bindgen(js_name = leapSecondTableInfo)]
pub fn leap_second_table_info() -> LeapSecondTable {
    let table = leap_second_table();
    LeapSecondTable {
        source: table.source.to_string(),
        first_mjd: table.first_mjd,
        last_mjd: table.last_mjd,
        entries: table.entries,
    }
}

/// Provenance and coverage of the embedded UT1-UTC / delta-T (EOP) table.
#[wasm_bindgen(js_name = ut1CoverageInfo)]
pub fn ut1_coverage_info() -> Ut1Coverage {
    Ut1Coverage(ut1_coverage())
}

/// A batch of transformed states from [`temeToGcrs`]: flat row-major
/// `positionKm` and `velocityKmS` `Float64Array`s, each length `3 * epochCount`.
#[wasm_bindgen]
pub struct FrameStates {
    positions: Vec<f64>,
    velocities: Vec<f64>,
}

#[wasm_bindgen]
impl FrameStates {
    /// Transformed positions, kilometres, flat row-major `(n, 3)`.
    #[wasm_bindgen(getter, js_name = positionKm)]
    pub fn position_km(&self) -> Vec<f64> {
        self.positions.clone()
    }

    /// Transformed velocities, km/s, flat row-major `(n, 3)`.
    #[wasm_bindgen(getter, js_name = velocityKmS)]
    pub fn velocity_km_s(&self) -> Vec<f64> {
        self.velocities.clone()
    }

    /// Number of states in the batch.
    #[wasm_bindgen(getter, js_name = epochCount)]
    pub fn epoch_count(&self) -> usize {
        self.positions.len() / 3
    }
}

#[wasm_bindgen(typescript_custom_section)]
const TS_EPOCH_INPUT: &str = r#"
/** One epoch: unix microseconds in UTC, or time scales, as of the caller's own tables. */
export type EpochInput = bigint | Instant | TimeScales;
"#;

/// The time scales of an `EpochInput`.
pub(crate) fn epoch_arg(value: &JsValue, name: &str) -> Result<CoreTimeScales, JsValue> {
    if let Some(unix_us) = value.dyn_ref::<js_sys::BigInt>() {
        return utc_time_scales(name, crate::error::i64_arg(unix_us.clone(), name)?);
    }
    let expected = "a bigint of unix microseconds, an Instant or a TimeScales";
    let resolve = js_sys::Reflect::get(value, &JsValue::from_str("timeScales"))
        .ok()
        .and_then(|member| member.dyn_into::<js_sys::Function>().ok());
    let scales = match resolve {
        Some(resolve) => TimeScales::try_from_js_value(resolve.call0(value)?)
            .map_err(|_| type_error(&format!("{name} must be {expected}")))?,
        None => crate::handles::copy_of::<TimeScales>(value, name, expected, "timeScales")?,
    };
    Ok(scales.inner)
}

#[wasm_bindgen(typescript_custom_section)]
const TS_POLAR_MOTION: &str = r#"
/** The pole of the Earth in arcseconds, the unit of the IERS tables. */
export interface PolarMotionInput {
    xpArcsec: number;
    ypArcsec: number;
}
"#;

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PolarMotionInput {
    pub(crate) xp_arcsec: f64,
    pub(crate) yp_arcsec: f64,
}

impl PolarMotionInput {
    pub(crate) fn to_core(&self) -> Result<PolarMotion, JsValue> {
        PolarMotion::from_arcseconds(self.xp_arcsec, self.yp_arcsec).map_err(engine_error)
    }
}

/// The stated pole of one epoch.
pub(crate) fn polar_motion(value: JsValue) -> Result<Option<PolarMotion>, JsValue> {
    let input: Option<PolarMotionInput> = crate::decode::from_value(value)
        .map_err(|e| type_error(&format!("invalid polarMotion: {e}")))?;
    input.map(|pole| pole.to_core()).transpose()
}

/// The stated pole of each epoch: one for all of them, or a list with one for each.
pub(crate) fn polar_motions(
    value: JsValue,
    epochs: usize,
) -> Result<Vec<Option<PolarMotion>>, JsValue> {
    if !js_sys::Array::is_array(&value) {
        return Ok(vec![polar_motion(value)?; epochs]);
    }
    let list: Vec<PolarMotionInput> = crate::decode::from_value(value)
        .map_err(|e| type_error(&format!("invalid polarMotion: {e}")))?;
    same_len("polarMotion", list.len(), "epochs", epochs)?;
    list.iter().map(|pole| pole.to_core().map(Some)).collect()
}

fn gcrs_to_itrs_at(
    [x, y, z]: [f64; 3],
    ts: &CoreTimeScales,
    skyfield_compat: bool,
    pole: Option<PolarMotion>,
) -> Result<[f64; 3], FrameTransformError> {
    let (x, y, z) = match pole {
        Some(pole) => gcrs_to_itrs_compute_with_polar_motion(x, y, z, ts, skyfield_compat, pole)?,
        None => gcrs_to_itrs_compute(x, y, z, ts, skyfield_compat)?,
    };
    Ok([x, y, z])
}

fn itrs_to_gcrs_at(
    [x, y, z]: [f64; 3],
    ts: &CoreTimeScales,
    pole: Option<PolarMotion>,
) -> Result<[f64; 3], FrameTransformError> {
    let (x, y, z) = match pole {
        Some(pole) => itrs_to_gcrs_compute_with_polar_motion(x, y, z, ts, pole)?,
        None => itrs_to_gcrs_compute(x, y, z, ts)?,
    };
    Ok([x, y, z])
}

pub(crate) fn scales_from_epochs(epochs_unix_us: &[i64]) -> Result<Vec<CoreTimeScales>, JsValue> {
    if epochs_unix_us.is_empty() {
        return Err(type_error("epochsUnixUs must not be empty"));
    }
    epochs_unix_us
        .iter()
        .enumerate()
        .map(|(index, &us)| utc_time_scales(&format!("epochsUnixUs[{index}]"), us))
        .collect()
}

fn scales_from_epochs_with_tables(
    epochs_unix_us: &[i64],
    tables: &TimeTables,
    mode: sidereon_core::astro::time::ValidityMode,
) -> Result<Vec<CoreTimeScales>, JsValue> {
    if epochs_unix_us.is_empty() {
        return Err(type_error("epochsUnixUs must not be empty"));
    }
    epochs_unix_us
        .iter()
        .enumerate()
        .map(|(index, &us)| {
            utc_time_scales_with_tables(&format!("epochsUnixUs[{index}]"), us, tables, mode)
        })
        .collect()
}

type Vec3 = (f64, f64, f64);

type StateTransform =
    fn(&TemeStateKm, &CoreTimeScales, bool) -> Result<(Vec3, Vec3), FrameTransformError>;

/// Transform one state at each epoch.
fn transform_states(
    transform: StateTransform,
    position_km: &[f64],
    velocity_km_s: &[f64],
    scales: &[CoreTimeScales],
    skyfield_compat: Option<bool>,
    mode: Option<sidereon_core::astro::time::ValidityMode>,
) -> Result<
    (
        FrameStates,
        Option<sidereon_core::astro::time::DegradeReason>,
    ),
    JsValue,
> {
    let compat = skyfield_compat.unwrap_or(SKYFIELD_COMPAT);
    let positions = rows3("positionKm", position_km, false)?;
    let velocities = rows3("velocityKmS", velocity_km_s, false)?;
    same_len("positionKm rows", positions.len(), "epochs", scales.len())?;
    same_len("velocityKmS rows", velocities.len(), "epochs", scales.len())?;
    let at = |index: usize, ts: &CoreTimeScales| {
        let state = TemeStateKm {
            position_km: positions[index],
            velocity_km_s: velocities[index],
        };
        let (p, v) = transform(&state, ts, compat)?;
        Ok(([p.0, p.1, p.2], [v.0, v.1, v.2]))
    };
    let (states, degraded) = match mode {
        Some(mode) => per_epoch_with_validity(scales, mode, at)?,
        None => {
            let states = scales.iter().enumerate().map(|(index, ts)| at(index, ts));
            (
                states.collect::<Result<Vec<_>, _>>().map_err(frame_error)?,
                None,
            )
        }
    };
    let (positions, velocities): (Vec<_>, Vec<_>) = states.into_iter().unzip();
    let states = FrameStates {
        positions: flat3(&positions),
        velocities: flat3(&velocities),
    };
    Ok((states, degraded))
}

/// Transform a batch of TEME states to GCRS, each at its own epoch.
///
/// `positionKm` and `velocityKmS` are flat row-major `(n, 3)` `Float64Array`s;
/// `epochsUnixUs` is a `BigInt64Array` of unix-microsecond UTC stamps.
/// `skyfieldCompat` (default false) selects the AU-scaled Skyfield path.
#[wasm_bindgen(js_name = temeToGcrs)]
pub fn teme_to_gcrs(
    position_km: &[f64],
    velocity_km_s: &[f64],
    epochs_unix_us: &[i64],
    skyfield_compat: Option<bool>,
) -> Result<FrameStates, JsValue> {
    transform_states(
        teme_to_gcrs_compute,
        position_km,
        velocity_km_s,
        &scales_from_epochs(epochs_unix_us)?,
        skyfield_compat,
        None,
    )
    .map(|(states, _)| states)
}

/// Transform a batch of GCRS states to TEME, each at its own epoch: the inverse of
/// `temeToGcrs`, with the same arguments.
#[wasm_bindgen(js_name = gcrsToTeme)]
pub fn gcrs_to_teme(
    position_km: &[f64],
    velocity_km_s: &[f64],
    epochs_unix_us: &[i64],
    skyfield_compat: Option<bool>,
) -> Result<FrameStates, JsValue> {
    transform_states(
        gcrs_to_teme_compute,
        position_km,
        velocity_km_s,
        &scales_from_epochs(epochs_unix_us)?,
        skyfield_compat,
        None,
    )
    .map(|(states, _)| states)
}

/// Transform a batch of GCRS positions to ITRS (Earth-fixed / ECEF), each at its
/// own epoch. Returns a flat row-major `(n, 3)` `Float64Array`. `skyfieldCompat`
/// (default false) selects the AU-scaled Skyfield path.
///
/// `polarMotion` is the pole of the Earth, one for all epochs or a list with one for each,
/// and zero where it is left out.
#[wasm_bindgen(js_name = gcrsToItrs)]
pub fn gcrs_to_itrs(
    position_km: &[f64],
    epochs_unix_us: &[i64],
    #[wasm_bindgen(unchecked_optional_param_type = "boolean | null")] skyfield_compat: Option<bool>,
    #[wasm_bindgen(
        unchecked_optional_param_type = "PolarMotionInput | readonly PolarMotionInput[] | null"
    )]
    polar_motion: JsValue,
) -> Result<Vec<f64>, JsValue> {
    let compat = skyfield_compat.unwrap_or(SKYFIELD_COMPAT);
    let positions = rows3("positionKm", position_km, false)?;
    let scales = scales_from_epochs(epochs_unix_us)?;
    same_len("positionKm rows", positions.len(), "epochs", scales.len())?;
    let poles = polar_motions(polar_motion, scales.len())?;
    let out: Vec<[f64; 3]> = positions
        .iter()
        .zip(scales.iter().zip(poles))
        .map(|(&p, (ts, pole))| gcrs_to_itrs_at(p, ts, compat, pole).map_err(frame_error))
        .collect::<Result<Vec<_>, JsValue>>()?;
    Ok(flat3(&out))
}

/// Run `compute` at each epoch's time scales under `mode`, keeping the first
/// UT1 departure accepted.
fn per_epoch_with_validity<T>(
    scales: &[CoreTimeScales],
    mode: sidereon_core::astro::time::ValidityMode,
    compute: impl FnMut(usize, &CoreTimeScales) -> Result<T, FrameTransformError>,
) -> Result<(Vec<T>, Option<sidereon_core::astro::time::DegradeReason>), JsValue> {
    at_epochs(scales, mode, compute).map_err(frame_error)
}

/// As [`per_epoch_with_validity`], for a `compute` with an error of its own.
pub(crate) fn at_epochs<T, E: From<FrameTransformError>>(
    scales: &[CoreTimeScales],
    mode: sidereon_core::astro::time::ValidityMode,
    mut compute: impl FnMut(usize, &CoreTimeScales) -> Result<T, E>,
) -> Result<(Vec<T>, Option<sidereon_core::astro::time::DegradeReason>), E> {
    let mut out = Vec::with_capacity(scales.len());
    let mut degraded = None;
    for (index, ts) in scales.iter().enumerate() {
        let validated = with_ut1_validity(ts, mode, |accepted| compute(index, accepted))?;
        degraded = degraded.or(validated.degraded);
        out.push(validated.value);
    }
    Ok((out, degraded))
}

/// [`gcrsToItrs`] under a UT1 validity policy: `"strict"` (the default)
/// refuses an epoch outside the UT1 table, `"permissive"` accepts it. Returns
/// `{ value, ut1Degraded }` with `value` the flat `(n, 3)` `Float64Array` and
/// `ut1Degraded` the first departure accepted.
#[wasm_bindgen(js_name = gcrsToItrsWithValidity, unchecked_return_type = "Ut1Validated<Float64Array>")]
pub fn gcrs_to_itrs_with_validity(
    position_km: &[f64],
    epochs_unix_us: &[i64],
    #[wasm_bindgen(unchecked_optional_param_type = "boolean | null")] skyfield_compat: Option<bool>,
    #[wasm_bindgen(unchecked_optional_param_type = "string | null")] ut1: Option<String>,
    #[wasm_bindgen(
        unchecked_optional_param_type = "PolarMotionInput | readonly PolarMotionInput[] | null"
    )]
    polar_motion: JsValue,
) -> Result<JsValue, JsValue> {
    let compat = skyfield_compat.unwrap_or(SKYFIELD_COMPAT);
    let mode = ut1_validity(ut1)?;
    let positions = rows3("positionKm", position_km, false)?;
    let scales = scales_from_epochs(epochs_unix_us)?;
    same_len("positionKm rows", positions.len(), "epochs", scales.len())?;
    let poles = polar_motions(polar_motion, scales.len())?;
    let (out, degraded) = per_epoch_with_validity(&scales, mode, |index, ts| {
        gcrs_to_itrs_at(positions[index], ts, compat, poles[index])
    })?;
    let value = js_sys::Float64Array::from(flat3(&out).as_slice());
    validated_object(&value.into(), degraded)
}

/// [`itrsToGcrs`] under a UT1 validity policy, as [`gcrsToItrsWithValidity`].
#[wasm_bindgen(js_name = itrsToGcrsWithValidity, unchecked_return_type = "Ut1Validated<Float64Array>")]
pub fn itrs_to_gcrs_with_validity(
    position_km: &[f64],
    epochs_unix_us: &[i64],
    #[wasm_bindgen(unchecked_optional_param_type = "string | null")] ut1: Option<String>,
    #[wasm_bindgen(
        unchecked_optional_param_type = "PolarMotionInput | readonly PolarMotionInput[] | null"
    )]
    polar_motion: JsValue,
) -> Result<JsValue, JsValue> {
    let mode = ut1_validity(ut1)?;
    let positions = rows3("positionKm", position_km, false)?;
    let scales = scales_from_epochs(epochs_unix_us)?;
    same_len("positionKm rows", positions.len(), "epochs", scales.len())?;
    let poles = polar_motions(polar_motion, scales.len())?;
    let (out, degraded) = per_epoch_with_validity(&scales, mode, |index, ts| {
        itrs_to_gcrs_at(positions[index], ts, poles[index])
    })?;
    let value = js_sys::Float64Array::from(flat3(&out).as_slice());
    validated_object(&value.into(), degraded)
}

/// Transform a batch of ITRS (ECEF) positions to GCRS, each at its own epoch.
/// Returns a flat row-major `(n, 3)` `Float64Array`.
///
/// `polarMotion` is the pole of the Earth, one for all epochs or a list with one for each,
/// and zero where it is left out.
#[wasm_bindgen(js_name = itrsToGcrs)]
pub fn itrs_to_gcrs(
    position_km: &[f64],
    epochs_unix_us: &[i64],
    #[wasm_bindgen(
        unchecked_optional_param_type = "PolarMotionInput | readonly PolarMotionInput[] | null"
    )]
    polar_motion: JsValue,
) -> Result<Vec<f64>, JsValue> {
    let positions = rows3("positionKm", position_km, false)?;
    let scales = scales_from_epochs(epochs_unix_us)?;
    same_len("positionKm rows", positions.len(), "epochs", scales.len())?;
    let poles = polar_motions(polar_motion, scales.len())?;
    let out: Vec<[f64; 3]> = positions
        .iter()
        .zip(scales.iter().zip(poles))
        .map(|(&p, (ts, pole))| itrs_to_gcrs_at(p, ts, pole).map_err(frame_error))
        .collect::<Result<Vec<_>, JsValue>>()?;
    Ok(flat3(&out))
}

/// [`temeToGcrs`] evaluated against caller-loaded [`TimeTables`] under `ut1`
/// (`"strict"` by default, or `"permissive"`). Returns `{ value, ut1Degraded }`.
/// `skyfieldCompat` defaults to false.
#[wasm_bindgen(js_name = temeToGcrsWithTables, unchecked_return_type = "Ut1Validated<FrameStates>")]
pub fn teme_to_gcrs_with_tables(
    position_km: &[f64],
    velocity_km_s: &[f64],
    epochs_unix_us: &[i64],
    tables: &TimeTables,
    #[wasm_bindgen(unchecked_optional_param_type = "boolean | null")] skyfield_compat: Option<bool>,
    #[wasm_bindgen(unchecked_optional_param_type = "Ut1Validity | null")] ut1: Option<String>,
) -> Result<JsValue, JsValue> {
    let mode = ut1_validity(ut1)?;
    let (states, degraded) = transform_states(
        teme_to_gcrs_compute,
        position_km,
        velocity_km_s,
        &scales_from_epochs_with_tables(epochs_unix_us, tables, mode)?,
        skyfield_compat,
        Some(mode),
    )?;
    validated_object(&JsValue::from(states), degraded)
}

/// [`gcrsToTeme`] evaluated against caller-loaded [`TimeTables`] under `ut1`
/// (`"strict"` by default, or `"permissive"`). Returns `{ value, ut1Degraded }`.
/// `skyfieldCompat` defaults to false.
#[wasm_bindgen(js_name = gcrsToTemeWithTables, unchecked_return_type = "Ut1Validated<FrameStates>")]
pub fn gcrs_to_teme_with_tables(
    position_km: &[f64],
    velocity_km_s: &[f64],
    epochs_unix_us: &[i64],
    tables: &TimeTables,
    #[wasm_bindgen(unchecked_optional_param_type = "boolean | null")] skyfield_compat: Option<bool>,
    #[wasm_bindgen(unchecked_optional_param_type = "Ut1Validity | null")] ut1: Option<String>,
) -> Result<JsValue, JsValue> {
    let mode = ut1_validity(ut1)?;
    let (states, degraded) = transform_states(
        gcrs_to_teme_compute,
        position_km,
        velocity_km_s,
        &scales_from_epochs_with_tables(epochs_unix_us, tables, mode)?,
        skyfield_compat,
        Some(mode),
    )?;
    validated_object(&JsValue::from(states), degraded)
}

/// [`gcrsToItrs`] evaluated against caller-loaded [`TimeTables`] under `ut1`
/// (`"strict"` by default, or `"permissive"`). Returns `{ value, ut1Degraded }`.
/// `skyfieldCompat` defaults to false.
#[wasm_bindgen(js_name = gcrsToItrsWithTables, unchecked_return_type = "Ut1Validated<Float64Array>")]
#[allow(clippy::too_many_arguments)]
pub fn gcrs_to_itrs_with_tables(
    position_km: &[f64],
    epochs_unix_us: &[i64],
    tables: &TimeTables,
    #[wasm_bindgen(unchecked_optional_param_type = "boolean | null")] skyfield_compat: Option<bool>,
    #[wasm_bindgen(unchecked_optional_param_type = "Ut1Validity | null")] ut1: Option<String>,
    #[wasm_bindgen(
        unchecked_optional_param_type = "PolarMotionInput | readonly PolarMotionInput[] | null"
    )]
    polar_motion: JsValue,
) -> Result<JsValue, JsValue> {
    let compat = skyfield_compat.unwrap_or(SKYFIELD_COMPAT);
    let mode = ut1_validity(ut1)?;
    let positions = rows3("positionKm", position_km, false)?;
    let scales = scales_from_epochs_with_tables(epochs_unix_us, tables, mode)?;
    same_len("positionKm rows", positions.len(), "epochs", scales.len())?;
    let poles = polar_motions(polar_motion, scales.len())?;
    let (out, degraded) = per_epoch_with_validity(&scales, mode, |index, ts| {
        gcrs_to_itrs_at(positions[index], ts, compat, poles[index])
    })?;
    let value = js_sys::Float64Array::from(flat3(&out).as_slice());
    validated_object(&value.into(), degraded)
}

/// [`itrsToGcrs`] evaluated against caller-loaded [`TimeTables`] under `ut1`
/// (`"strict"` by default, or `"permissive"`). Returns `{ value, ut1Degraded }`.
#[wasm_bindgen(js_name = itrsToGcrsWithTables, unchecked_return_type = "Ut1Validated<Float64Array>")]
pub fn itrs_to_gcrs_with_tables(
    position_km: &[f64],
    epochs_unix_us: &[i64],
    tables: &TimeTables,
    #[wasm_bindgen(unchecked_optional_param_type = "Ut1Validity | null")] ut1: Option<String>,
    #[wasm_bindgen(
        unchecked_optional_param_type = "PolarMotionInput | readonly PolarMotionInput[] | null"
    )]
    polar_motion: JsValue,
) -> Result<JsValue, JsValue> {
    let mode = ut1_validity(ut1)?;
    let positions = rows3("positionKm", position_km, false)?;
    let scales = scales_from_epochs_with_tables(epochs_unix_us, tables, mode)?;
    same_len("positionKm rows", positions.len(), "epochs", scales.len())?;
    let poles = polar_motions(polar_motion, scales.len())?;
    let (out, degraded) = per_epoch_with_validity(&scales, mode, |index, ts| {
        itrs_to_gcrs_at(positions[index], ts, poles[index])
    })?;
    let value = js_sys::Float64Array::from(flat3(&out).as_slice());
    validated_object(&value.into(), degraded)
}

/// Convert a batch of geodetic coordinates to ITRS (ECEF).
///
/// `geodetic` is a flat row-major `(n, 3)` `Float64Array` whose columns are
/// `[latitudeDeg, longitudeDeg, altitudeKm]` (WGS84). Returns a flat `(n, 3)`
/// ITRS `Float64Array` in kilometres. Time-independent.
#[wasm_bindgen(js_name = geodeticToEcef)]
pub fn geodetic_to_ecef(geodetic: &[f64]) -> Result<Vec<f64>, JsValue> {
    let rows = rows3("geodetic", geodetic, false)?;
    let out: Vec<[f64; 3]> = rows
        .iter()
        .map(|g| {
            geodetic_to_itrs(g[0], g[1], g[2])
                .map(|(x, y, z)| [x, y, z])
                .map_err(frame_error)
        })
        .collect::<Result<Vec<_>, JsValue>>()?;
    Ok(flat3(&out))
}

/// Convert a batch of ITRS (ECEF) positions to geodetic coordinates.
///
/// `positionKm` is a flat row-major `(n, 3)` `Float64Array` in kilometres.
/// Returns a flat `(n, 3)` `Float64Array` whose columns are
/// `[latitudeDeg, longitudeDeg, altitudeKm]` (WGS84). Time-independent.
#[wasm_bindgen(js_name = ecefToGeodetic)]
pub fn ecef_to_geodetic(position_km: &[f64]) -> Result<Vec<f64>, JsValue> {
    let rows = rows3("positionKm", position_km, false)?;
    let out: Vec<[f64; 3]> = rows
        .iter()
        .map(|p| {
            itrs_to_geodetic_compute(p[0], p[1], p[2])
                .map(|(lat, lon, alt)| [lat, lon, alt])
                .map_err(frame_error)
        })
        .collect::<Result<Vec<_>, JsValue>>()?;
    Ok(flat3(&out))
}

/// Leap seconds for a batch of UTC dates, as a `Float64Array`. `dates` is a flat
/// row-major `(n, 3)` `Int32Array` (or `number[]`) of `[year, month, day]`.
#[wasm_bindgen(js_name = leapSecondsBatch)]
pub fn leap_seconds_batch(dates: &[i32]) -> Result<Vec<f64>, JsValue> {
    if !dates.len().is_multiple_of(3) {
        return Err(type_error(
            "dates length must be a multiple of 3 (year, month, day)",
        ));
    }
    Ok(dates
        .as_chunks::<3>()
        .0
        .iter()
        .map(|d| leap_seconds_on(d[0], d[1], d[2]))
        .collect())
}

/// Build the 3x3 TEME-to-GCRS rotation matrix `R` for a resolved [`TimeScales`]
/// epoch, as a length-9 row-major `Float64Array`.
///
/// Maps a TEME position via `r_gcrs = R * r_teme` and rotates a 3x3 TEME
/// position covariance into GCRS via `P_gcrs = R * P_teme * R^T`, matching the
/// GCRS frame expected by close-approach collision probability.
#[wasm_bindgen(js_name = temeToGcrsMatrix)]
pub fn teme_to_gcrs_matrix(time_scales: &TimeScales) -> Result<Vec<f64>, JsValue> {
    time_scales.teme_to_gcrs_matrix()
}

/// GCRS to mean equator and equinox of date rotation, flat row-major.
#[wasm_bindgen(js_name = gcrsToMeanOfDateMatrix)]
pub fn gcrs_to_mean_of_date_matrix(instant: &Instant) -> Result<Vec<f64>, JsValue> {
    sidereon_core::astro::frames::transforms::gcrs_to_mean_of_date_matrix(&instant.time_scales()?)
        .map(|matrix| mat3_flat(&matrix))
        .map_err(frame_error)
}

/// Mean equator and equinox of date to GCRS rotation, flat row-major.
#[wasm_bindgen(js_name = meanOfDateToGcrsMatrix)]
pub fn mean_of_date_to_gcrs_matrix(instant: &Instant) -> Result<Vec<f64>, JsValue> {
    sidereon_core::astro::frames::transforms::mean_of_date_to_gcrs_matrix(&instant.time_scales()?)
        .map(|matrix| mat3_flat(&matrix))
        .map_err(frame_error)
}

/// Rotate a vector from GCRS into the mean equator and equinox of date at TT.
#[wasm_bindgen(js_name = gcrsToMeanOfDateVector)]
pub fn gcrs_to_mean_of_date_vector(vector: &[f64], instant: &Instant) -> Result<Vec<f64>, JsValue> {
    let vector = crate::marshal::vec3("vector", vector)?;
    sidereon_core::astro::frames::transforms::gcrs_to_mean_of_date_vector(
        vector,
        &instant.time_scales()?,
    )
    .map(|out| out.to_vec())
    .map_err(frame_error)
}

/// Rotate a vector from the mean equator and equinox of date into GCRS at TT.
#[wasm_bindgen(js_name = meanOfDateToGcrsVector)]
pub fn mean_of_date_to_gcrs_vector(vector: &[f64], instant: &Instant) -> Result<Vec<f64>, JsValue> {
    let vector = crate::marshal::vec3("vector", vector)?;
    sidereon_core::astro::frames::transforms::mean_of_date_to_gcrs_vector(
        vector,
        &instant.time_scales()?,
    )
    .map(|out| out.to_vec())
    .map_err(frame_error)
}

/// Azimuth and elevation in degrees and range in kilometres, `[azimuthDeg, elevationDeg,
/// rangeKm]`, from a station to an ITRS position in kilometres.
#[wasm_bindgen(js_name = itrsToTopocentric)]
pub fn itrs_to_topocentric(
    target_itrs_km: &[f64],
    latitude_deg: f64,
    longitude_deg: f64,
    altitude_km: f64,
) -> Result<Vec<f64>, JsValue> {
    let station = transforms::GeodeticStationKm {
        latitude_deg,
        longitude_deg,
        altitude_km,
    };
    transforms::itrs_to_topocentric(
        crate::marshal::vec3("targetItrsKm", target_itrs_km)?,
        &station,
    )
    .map(|(azimuth, elevation, range)| vec![azimuth, elevation, range])
    .map_err(frame_error)
}

/// Geometrical topocentric `[azimuthDeg, elevationDeg, rangeKm]` from ITRS
/// kilometres using astronomical-unit station coordinates.
#[wasm_bindgen(js_name = itrsToTopocentricSkyfield)]
pub fn itrs_to_topocentric_skyfield(
    target_itrs_km: &[f64],
    latitude_deg: f64,
    longitude_deg: f64,
    #[wasm_bindgen(unchecked_param_type = "number")] altitude_km: Option<f64>,
) -> Result<Vec<f64>, JsValue> {
    let target = crate::marshal::vec3("targetItrsKm", target_itrs_km)?;
    let station = sidereon_core::astro::frames::transforms::GeodeticStationKm {
        latitude_deg,
        longitude_deg,
        altitude_km: altitude_km.ok_or_else(|| type_error("altitudeKm is required"))?,
    };
    let (az, el, range) =
        sidereon_core::astro::frames::transforms::itrs_to_topocentric_skyfield(target, &station)
            .map_err(frame_error)?;
    Ok(vec![az, el, range])
}

/// A continuous epoch with separate integer and fractional seconds for RTKLIB
/// time arithmetic.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq)]
pub struct RtklibEpoch(pub(crate) sidereon_core::astro::time::RtklibEpoch);

#[wasm_bindgen]
impl RtklibEpoch {
    /// Construct an epoch from whole J2000 seconds (`bigint`) and a fractional
    /// second in `[0, 1)`.
    #[wasm_bindgen(constructor)]
    pub fn new(
        whole_j2000_s: js_sys::BigInt,
        #[wasm_bindgen(unchecked_param_type = "number")] fraction_s: JsValue,
    ) -> Result<RtklibEpoch, JsValue> {
        let whole_j2000_s = crate::error::i64_arg(whole_j2000_s, "wholeJ2000S")?;

        let fraction_s = fraction_s
            .as_f64()
            .ok_or_else(|| type_error("fractionS must be a number"))?;
        let inner = sidereon_core::astro::time::RtklibEpoch::new(whole_j2000_s, fraction_s)
            .ok_or_else(|| range_error("fractionS must be finite and in [0.0, 1.0)"))?;
        Ok(Self(inner))
    }

    /// Construct from a civil date and time in a continuous time scale such as GPST.
    #[wasm_bindgen(js_name = fromCivil)]
    pub fn from_civil(
        year: f64,
        month: f64,
        day: f64,
        hour: Option<f64>,
        minute: Option<f64>,
        seconds: Option<f64>,
    ) -> Result<RtklibEpoch, JsValue> {
        let year = crate::error::i32_arg(year, "year")?;
        let month = crate::error::i32_arg(month, "month")?;
        let day = crate::error::i32_arg(day, "day")?;
        let hour = hour
            .map(|value| crate::error::i32_arg(value, "hour"))
            .transpose()?;
        let minute = minute
            .map(|value| crate::error::i32_arg(value, "minute"))
            .transpose()?;

        let inner = sidereon_core::astro::time::RtklibEpoch::from_civil(
            year,
            month,
            day,
            hour.unwrap_or(0),
            minute.unwrap_or(0),
            seconds.unwrap_or(0.0),
        )
        .ok_or_else(|| range_error("civil fields do not name a representable RTKLIB epoch"))?;
        Ok(Self(inner))
    }

    /// Return `[wholeJ2000S, fractionS]`.
    #[wasm_bindgen(unchecked_return_type = "[bigint, number]")]
    pub fn parts(&self) -> JsValue {
        let (whole, fraction) = self.0.parts();
        js_sys::Array::of2(&JsValue::from(whole), &JsValue::from_f64(fraction)).into()
    }

    /// Add elapsed seconds to the fractional part, carrying into whole seconds.
    #[wasm_bindgen(js_name = checkedAddSeconds)]
    pub fn checked_add_seconds(&self, seconds: f64) -> Result<RtklibEpoch, JsValue> {
        self.0
            .checked_add_seconds(seconds)
            .map(Self)
            .ok_or_else(|| range_error("addition does not produce a representable epoch"))
    }

    /// Difference in seconds from `earlier`, keeping separate fractional seconds.
    #[wasm_bindgen(js_name = secondsSince)]
    pub fn seconds_since(&self, earlier: &RtklibEpoch) -> f64 {
        self.0.seconds_since(earlier.0)
    }

    /// Compare both integer and fractional parts.
    pub fn equals(&self, other: &RtklibEpoch) -> bool {
        self.0 == other.0
    }
}

pub(crate) fn time_scale_arg(value: f64) -> Result<TimeScale, JsValue> {
    const SCALES: [TimeScale; 11] = [
        TimeScale::Utc,
        TimeScale::Tai,
        TimeScale::Tt,
        TimeScale::Tdb,
        TimeScale::Gpst,
        TimeScale::Gst,
        TimeScale::Bdt,
        TimeScale::Glonasst,
        TimeScale::Qzsst,
        TimeScale::Tcg,
        TimeScale::Tcb,
    ];
    SCALES
        .get(crate::error::index_arg(value, "scale")?)
        .copied()
        .ok_or_else(|| range_error("scale must be a TimeScale value"))
}

/// TDB seconds from J2000 at the given TT seconds from J2000.
#[wasm_bindgen(js_name = tdbFromTtJ2000Seconds)]
pub fn tdb_from_tt_j2000_seconds(tt_j2000_s: f64) -> f64 {
    sidereon_core::astro::time::tdb_from_tt_j2000_seconds(tt_j2000_s)
}

/// TDB minus TT, in seconds, at the given TT seconds from J2000.
#[wasm_bindgen(js_name = tdbMinusTtSeconds)]
pub fn tdb_minus_tt_seconds(tt_j2000_s: f64) -> f64 {
    sidereon_core::astro::time::tdb_minus_tt_seconds(tt_j2000_s)
}

/// TT seconds from J2000 at the given TDB seconds from J2000.
#[wasm_bindgen(js_name = ttFromTdbJ2000Seconds)]
pub fn tt_from_tdb_j2000_seconds(tdb_j2000_s: f64) -> f64 {
    sidereon_core::astro::time::tt_from_tdb_j2000_seconds(tdb_j2000_s)
}

pub(crate) fn coverage_error(error: sidereon_core::astro::time::CoverageError) -> JsValue {
    use crate::label::upper_snake_variant;
    use sidereon_core::astro::time::CoverageError;
    let detail = match error {
        CoverageError::InvalidInput { field, kind } => serde_json::json!({
            "kind": "INVALID_INPUT", "field": field, "reason": upper_snake_variant(&kind)
        }),
        CoverageError::OutsideCoverage(reason) => serde_json::json!({
            "kind": "OUTSIDE_COVERAGE", "reason": upper_snake_variant(&reason)
        }),
    };
    error_with_detail("CoverageError", &error.to_string(), &detail)
}

/// TAI minus UTC in seconds at a UTC Julian date from 1960 onward.
#[wasm_bindgen(js_name = tryFindLeapSeconds)]
pub fn try_find_leap_seconds(utc_jd: f64) -> Result<f64, JsValue> {
    sidereon_core::astro::time::try_find_leap_seconds(utc_jd).map_err(coverage_error)
}

const FIRST_UTC_JD: [f64; 2] = [2_436_934.5, 0.0];
const LAST_UTC_JD: [f64; 2] = [1.0e9, 0.0];

fn ordered_jd([a, b]: [f64; 2]) -> (f64, f64) {
    let (large, small) = if a.abs() >= b.abs() { (a, b) } else { (b, a) };
    let sum = large + small;
    // FastTwoSum retains the residual for dates closer than one ULP to a bound.
    (sum, (large - sum) + small)
}

fn check_jd_coverage(
    parts: [f64; 2],
    first: [f64; 2],
    last: [f64; 2],
    field: &'static str,
) -> Result<(), JsValue> {
    use sidereon_core::astro::time::{CoverageError, TimeScaleInputErrorKind};
    let kind = if parts.iter().any(|part| !part.is_finite()) {
        TimeScaleInputErrorKind::NonFinite
    } else {
        let date = ordered_jd(parts);
        if date >= ordered_jd(first) && date <= ordered_jd(last) {
            return Ok(());
        }
        TimeScaleInputErrorKind::OutOfRange
    };
    Err(coverage_error(CoverageError::InvalidInput { field, kind }))
}

/// Convert a two-part UTC quasi-Julian date to TAI in the same part order.
#[wasm_bindgen(js_name = utcToTaiJd)]
pub fn utc_to_tai_jd(utc1: f64, utc2: f64) -> Result<Vec<f64>, JsValue> {
    let utc = [utc1, utc2];
    check_jd_coverage(utc, FIRST_UTC_JD, LAST_UTC_JD, "utc_jd")?;
    sidereon_core::astro::time::utc_to_tai_jd(utc)
        .map(Vec::from)
        .map_err(coverage_error)
}

/// Convert a two-part TAI Julian date to UTC in the same part order.
#[wasm_bindgen(js_name = taiToUtcJd)]
pub fn tai_to_utc_jd(tai1: f64, tai2: f64) -> Result<Vec<f64>, JsValue> {
    use sidereon_core::astro::time;
    let tai = [tai1, tai2];
    let first_tai = time::utc_to_tai_jd(FIRST_UTC_JD).map_err(coverage_error)?;
    let last_tai = time::utc_to_tai_jd(LAST_UTC_JD).map_err(coverage_error)?;
    check_jd_coverage(tai, first_tai, last_tai, "tai_jd")?;
    let utc = time::tai_to_utc_jd(tai).map_err(coverage_error)?;
    check_jd_coverage(utc, FIRST_UTC_JD, LAST_UTC_JD, "tai_jd")?;
    Ok(utc.into())
}

// ── sidereon::frame value types and geocentric local basis ──────────────────

/// Geocentric local vertical at a receiver ECEF position: normalized position
/// vector, degenerating to `[0, 0, 1]` at the origin.
#[wasm_bindgen(js_name = geocentricUp)]
pub fn geocentric_up(position_ecef_m: &[f64]) -> Result<Vec<f64>, JsValue> {
    let pos = crate::marshal::vec3("positionEcefM", position_ecef_m)?;
    Ok(sidereon::frame::geocentric_up(pos).to_vec())
}

/// Geocentric local east unit vector for a given local `up`: `normalize(Z x up)`,
/// degenerating to `[1, 0, 0]` when `up` is parallel to `Z`.
#[wasm_bindgen(js_name = geocentricEast)]
pub fn geocentric_east(up: &[f64]) -> Result<Vec<f64>, JsValue> {
    let up = crate::marshal::vec3("up", up)?;
    Ok(sidereon::frame::geocentric_east(up).to_vec())
}

/// Geocentric local North-East-Up basis `(north, east, up)` at a receiver ECEF
/// position in metres.
#[wasm_bindgen(js_name = geocentricNeuBasis, unchecked_return_type = "GeocentricNeuBasis")]
pub fn geocentric_neu_basis(position_ecef_m: &[f64]) -> Result<JsValue, JsValue> {
    #[derive(serde::Serialize)]
    struct NeuBasisJs {
        north: [f64; 3],
        east: [f64; 3],
        up: [f64; 3],
    }

    let pos = crate::marshal::vec3("positionEcefM", position_ecef_m)?;
    let (north, east, up) = sidereon::frame::geocentric_neu_basis(pos);
    NeuBasisJs { north, east, up }
        .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
        .map_err(|e| engine_error(e.to_string()))
}

/// Position in the ITRF / IGS-realization ECEF frame, in metres.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq)]
pub struct ItrfPositionM {
    inner: sidereon::frame::ItrfPositionM,
}

impl ItrfPositionM {
    pub(crate) fn core(&self) -> sidereon::frame::ItrfPositionM {
        self.inner
    }
}

#[wasm_bindgen]
impl ItrfPositionM {
    /// Construct an ITRF ECEF position from finite metre components.
    #[wasm_bindgen(constructor)]
    pub fn new(x_m: f64, y_m: f64, z_m: f64) -> Result<ItrfPositionM, JsValue> {
        let inner = sidereon::frame::ItrfPositionM::new(x_m, y_m, z_m)
            .map_err(|e| range_error(&e.to_string()))?;
        Ok(Self { inner })
    }

    /// ECEF X coordinate in metres.
    #[wasm_bindgen(getter, js_name = xM)]
    pub fn x_m(&self) -> f64 {
        self.inner.x_m
    }

    /// ECEF Y coordinate in metres.
    #[wasm_bindgen(getter, js_name = yM)]
    pub fn y_m(&self) -> f64 {
        self.inner.y_m
    }

    /// ECEF Z coordinate in metres.
    #[wasm_bindgen(getter, js_name = zM)]
    pub fn z_m(&self) -> f64 {
        self.inner.z_m
    }

    /// Components as a length-3 `Float64Array` `[xM, yM, zM]`.
    #[wasm_bindgen(js_name = asArray)]
    pub fn as_array(&self) -> Vec<f64> {
        self.inner.as_array().to_vec()
    }

    /// Formatted string representation matching core `Display`.
    #[wasm_bindgen(js_name = toString)]
    pub fn to_string_js(&self) -> String {
        self.inner.to_string()
    }

    /// Value comparison against another `ItrfPositionM`.
    pub fn equals(&self, other: &ItrfPositionM) -> bool {
        self.inner == other.inner
    }
}

/// Velocity in the ITRF / IGS-realization ECEF frame, in metres per second.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq)]
pub struct ItrfVelocityMS {
    inner: sidereon::frame::ItrfVelocityMS,
}

#[wasm_bindgen]
impl ItrfVelocityMS {
    /// Construct an ITRF ECEF velocity from finite metre-per-second components.
    #[wasm_bindgen(constructor)]
    pub fn new(vx_m_s: f64, vy_m_s: f64, vz_m_s: f64) -> Result<ItrfVelocityMS, JsValue> {
        let inner = sidereon::frame::ItrfVelocityMS::new(vx_m_s, vy_m_s, vz_m_s)
            .map_err(|e| range_error(&e.to_string()))?;
        Ok(Self { inner })
    }

    /// ECEF X velocity in metres per second.
    #[wasm_bindgen(getter, js_name = vxMS)]
    pub fn vx_m_s(&self) -> f64 {
        self.inner.vx_m_s
    }

    /// ECEF Y velocity in metres per second.
    #[wasm_bindgen(getter, js_name = vyMS)]
    pub fn vy_m_s(&self) -> f64 {
        self.inner.vy_m_s
    }

    /// ECEF Z velocity in metres per second.
    #[wasm_bindgen(getter, js_name = vzMS)]
    pub fn vz_m_s(&self) -> f64 {
        self.inner.vz_m_s
    }

    /// Components as a length-3 `Float64Array` `[vxMS, vyMS, vzMS]`.
    #[wasm_bindgen(js_name = asArray)]
    pub fn as_array(&self) -> Vec<f64> {
        self.inner.as_array().to_vec()
    }

    /// Value comparison against another `ItrfVelocityMS`.
    pub fn equals(&self, other: &ItrfVelocityMS) -> bool {
        self.inner == other.inner
    }
}

/// Convert a [`Wgs84Geodetic`] position (radians, metres) to [`ItrfPositionM`]
/// (metres), matching `sidereon::frame::geodetic_to_itrf` bit for bit.
#[wasm_bindgen(js_name = geodeticToItrf)]
pub fn geodetic_to_itrf(geodetic: &crate::dop::Wgs84Geodetic) -> Result<ItrfPositionM, JsValue> {
    let inner = sidereon::frame::geodetic_to_itrf(geodetic.to_core()?).map_err(frame_error)?;
    Ok(ItrfPositionM { inner })
}

/// Convert an [`ItrfPositionM`] position (metres) to [`Wgs84Geodetic`]
/// (radians, metres), matching `sidereon::frame::itrf_to_geodetic` bit for bit.
#[wasm_bindgen(js_name = itrfToGeodetic)]
pub fn itrf_to_geodetic(position: &ItrfPositionM) -> Result<crate::dop::Wgs84Geodetic, JsValue> {
    let geodetic = sidereon::frame::itrf_to_geodetic(position.inner).map_err(frame_error)?;
    Ok(crate::dop::Wgs84Geodetic::from_core(geodetic))
}

#[wasm_bindgen(typescript_custom_section)]
const TS_FRAME_BASIS: &str = r#"
export interface GeocentricNeuBasis {
    north: [number, number, number];
    east: [number, number, number];
    up: [number, number, number];
}
"#;
