//! Calendar times, days of the year, weeks and whole counts of instants, and the coordinate
//! scales TCG and TCB.

use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

use sidereon_core::astro::time::{
    self, CalendarDateTime, Instant, LeapSecondHandling, TimeConversionError, TimeRounding,
};

use crate::eop::TimeTables;
use crate::error::{i32_arg, i64_arg, range_error, to_plain_js, type_error, u8_arg};
use crate::frames::{time_scale_arg, GnssWeekTow, JulianDate, TimeScale, TimeScales};
use crate::rinex_clock::ClockInstant;

#[wasm_bindgen(typescript_custom_section)]
const TS_TIME_LABELS: &str = r#"
/**
 * A calendar time in a time scale. The second can have a fraction, and `23:59:60` is a time in
 * UTC on a day that ends with a leap second. A clock time that is left out is midnight.
 */
export interface CalendarDateTimeInput {
  scale: TimeScale;
  year: number;
  month: number;
  day: number;
  hour?: number | null;
  minute?: number | null;
  second?: number | null;
}

/** The calendar time of an instant in its own time scale. */
export interface CalendarDateTime {
  scale: TimeScale;
  year: number;
  month: number;
  day: number;
  hour: number;
  minute: number;
  second: number;
}

/** A day of the year: 1.0 is the start of January 1, 1.5 its noon. */
export interface YearAndDay {
  year: number;
  dayOfYear: number;
}

/**
 * The rules of a whole count. Without `rounding` an instant between two whole units throws;
 * `"nearest"` takes the nearest one, the later of two that are equally near, and `"floor"` the
 * last one at or before the instant. `leapSecond` is the rule for an instant inside a leap
 * second and needs `rounding`: `"refuse"`, the default, throws, and `"following_second"` gives
 * the count of the second that follows, as in unix time.
 */
export interface TimeCountOptions {
  rounding?: "nearest" | "floor" | null;
  leapSecond?: "refuse" | "following_second" | null;
}
"#;

/// The error of a refused conversion.
pub(crate) fn time_error(error: TimeConversionError) -> JsValue {
    crate::core_error::time_model_error(crate::marshal::time_input_error(error))
}

pub(crate) fn clock_instant(
    result: Result<Instant, TimeConversionError>,
) -> Result<ClockInstant, JsValue> {
    result.map(ClockInstant).map_err(time_error)
}

/// Read a signed 128-bit integer from a `bigint` parameter.
pub(crate) fn i128_arg(value: js_sys::BigInt, field: &str) -> Result<i128, JsValue> {
    crate::decode::from_value(value.into())
        .map_err(|_| range_error(&format!("{field} must fit a signed 128-bit integer")))
}

fn scale_arg(scale: f64) -> Result<time::TimeScale, JsValue> {
    time_scale_arg(scale).map(Into::into)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CalendarInput {
    scale: f64,
    year: f64,
    month: f64,
    day: f64,
    hour: Option<f64>,
    minute: Option<f64>,
    second: Option<f64>,
}

fn calendar_arg(value: JsValue) -> Result<CalendarDateTime, JsValue> {
    let input: CalendarInput = crate::decode::from_value(value)
        .map_err(|e| type_error(&format!("invalid calendar time: {e}")))?;
    CalendarDateTime::new(
        scale_arg(input.scale)?,
        i32_arg(input.year, "year")?,
        u8_arg(input.month, "month")?,
        u8_arg(input.day, "day")?,
        u8_arg(input.hour.unwrap_or(0.0), "hour")?,
        u8_arg(input.minute.unwrap_or(0.0), "minute")?,
        input.second.unwrap_or(0.0),
    )
    .map_err(time_error)
}

#[derive(Serialize)]
struct CalendarOutput {
    scale: u8,
    year: i32,
    month: u8,
    day: u8,
    hour: u8,
    minute: u8,
    second: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct YearAndDayOutput {
    year: i32,
    day_of_year: f64,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct CountOptions {
    rounding: Option<String>,
    leap_second: Option<String>,
}

type CountRule = Option<(TimeRounding, LeapSecondHandling)>;

fn count_rule(options: JsValue) -> Result<CountRule, JsValue> {
    if options.is_null() || options.is_undefined() {
        return Ok(None);
    }
    let options: CountOptions = crate::decode::from_value(options)
        .map_err(|e| type_error(&format!("invalid count options: {e}")))?;
    let leap_second = options
        .leap_second
        .map(|label| {
            LeapSecondHandling::from_label(&label)
                .ok_or_else(|| type_error("leapSecond must be \"refuse\" or \"following_second\""))
        })
        .transpose()?;
    match options.rounding {
        Some(label) => {
            let rounding = TimeRounding::from_label(&label)
                .ok_or_else(|| type_error("rounding must be \"nearest\" or \"floor\""))?;
            Ok(Some((rounding, leap_second.unwrap_or_default())))
        }
        None if leap_second.is_some_and(|rule| rule != LeapSecondHandling::default()) => Err(
            type_error("leapSecond applies to a rounded count; state rounding with it"),
        ),
        None => Ok(None),
    }
}

/// A whole count by the stated rule.
fn count(
    options: JsValue,
    whole: impl FnOnce() -> Result<i64, TimeConversionError>,
    rounded: impl FnOnce(TimeRounding, LeapSecondHandling) -> Result<i64, TimeConversionError>,
) -> Result<i64, JsValue> {
    match count_rule(options)? {
        Some((rounding, leap_second)) => rounded(rounding, leap_second),
        None => whole(),
    }
    .map_err(time_error)
}

#[wasm_bindgen]
impl ClockInstant {
    /// The instant of a calendar time.
    #[wasm_bindgen(js_name = fromCalendar)]
    pub fn from_calendar(
        #[wasm_bindgen(unchecked_param_type = "CalendarDateTimeInput")] calendar: JsValue,
    ) -> Result<ClockInstant, JsValue> {
        clock_instant(calendar_arg(calendar)?.to_instant())
    }

    /// The calendar time of this instant in its own scale.
    #[wasm_bindgen(js_name = toCalendar, unchecked_return_type = "CalendarDateTime")]
    pub fn to_calendar(&self) -> Result<JsValue, JsValue> {
        let calendar = self.0.to_calendar().map_err(time_error)?;
        to_plain_js(
            &CalendarOutput {
                scale: TimeScale::from(calendar.scale) as u8,
                year: calendar.year,
                month: calendar.month,
                day: calendar.day,
                hour: calendar.hour,
                minute: calendar.minute,
                second: calendar.second,
            },
            "a calendar time",
        )
    }

    /// The instant of a day of the year in `scale`: 1.0 is the start of January 1, 1.5 its
    /// noon. A day outside the year is one of the year before or after.
    #[wasm_bindgen(js_name = fromDayOfYear)]
    pub fn from_day_of_year(
        #[wasm_bindgen(unchecked_param_type = "TimeScale")] scale: f64,
        year: f64,
        day_of_year: f64,
    ) -> Result<ClockInstant, JsValue> {
        let year = i32_arg(year, "year")?;
        clock_instant(Instant::from_day_of_year(
            scale_arg(scale)?,
            year,
            day_of_year,
        ))
    }

    /// The year and the day of the year in the scale of this instant.
    #[wasm_bindgen(js_name = toDayOfYear, unchecked_return_type = "YearAndDay")]
    pub fn to_day_of_year(&self) -> Result<JsValue, JsValue> {
        let (year, day_of_year) = self.0.to_day_of_year().map_err(time_error)?;
        to_plain_js(&YearAndDayOutput { year, day_of_year }, "a day of the year")
    }

    /// The instant of a week and seconds of the week, in the time scale of the system.
    #[wasm_bindgen(js_name = fromGnssWeekTow)]
    pub fn from_gnss_week_tow(week_tow: &GnssWeekTow) -> Result<ClockInstant, JsValue> {
        clock_instant(Instant::from_gnss_week_tow(week_tow.core()))
    }

    /// The week and the seconds of the week in the scale of this instant. A scale without
    /// weeks, such as UTC, throws.
    #[wasm_bindgen(js_name = toGnssWeekTow)]
    pub fn to_gnss_week_tow(&self) -> Result<GnssWeekTow, JsValue> {
        self.0
            .to_gnss_week_tow()
            .map(GnssWeekTow::from_core)
            .map_err(time_error)
    }

    /// The Julian date in the scale of this instant: a civil midnight and a day fraction.
    #[wasm_bindgen(js_name = toJulianDate)]
    pub fn to_julian_date(&self) -> Result<JulianDate, JsValue> {
        JulianDate::from_split(self.0.to_julian_date_split())
    }

    /// The instant of seconds since J2000, 2000-01-01 12:00:00 in `scale`.
    #[wasm_bindgen(js_name = fromJ2000Seconds)]
    pub fn from_j2000_seconds(
        #[wasm_bindgen(unchecked_param_type = "TimeScale")] scale: f64,
        seconds: f64,
    ) -> Result<ClockInstant, JsValue> {
        clock_instant(Instant::from_j2000_seconds(scale_arg(scale)?, seconds))
    }

    /// Seconds since J2000 in the scale of this instant.
    #[wasm_bindgen(js_name = toJ2000Seconds)]
    pub fn to_j2000_seconds(&self) -> Result<f64, JsValue> {
        self.0.to_j2000_seconds().map_err(time_error)
    }

    /// The instant of whole seconds since J2000 in `scale`.
    #[wasm_bindgen(js_name = fromWholeJ2000Seconds)]
    pub fn from_whole_j2000_seconds(
        #[wasm_bindgen(unchecked_param_type = "TimeScale")] scale: f64,
        seconds: js_sys::BigInt,
    ) -> Result<ClockInstant, JsValue> {
        let seconds = i64_arg(seconds, "seconds")?;
        Ok(Self(Instant::from_whole_j2000_seconds(
            scale_arg(scale)?,
            seconds,
        )))
    }

    /// Whole seconds since J2000 in the scale of this instant.
    #[wasm_bindgen(js_name = toWholeJ2000Seconds)]
    pub fn to_whole_j2000_seconds(
        &self,
        #[wasm_bindgen(unchecked_optional_param_type = "TimeCountOptions | null")] options: JsValue,
    ) -> Result<i64, JsValue> {
        count(
            options,
            || self.0.to_whole_j2000_seconds(),
            |rounding, leap| self.0.to_rounded_whole_j2000_seconds(rounding, leap),
        )
    }

    /// The instant of seconds since 1970-01-01 in `scale` itself, without leap seconds.
    #[wasm_bindgen(js_name = fromUnixSeconds)]
    pub fn from_unix_seconds(
        #[wasm_bindgen(unchecked_param_type = "TimeScale")] scale: f64,
        unix_seconds: js_sys::BigInt,
    ) -> Result<ClockInstant, JsValue> {
        let unix_seconds = i64_arg(unix_seconds, "unixSeconds")?;
        clock_instant(Instant::from_unix_seconds(scale_arg(scale)?, unix_seconds))
    }

    /// Seconds since 1970-01-01 in the scale of this instant.
    #[wasm_bindgen(js_name = toUnixSeconds)]
    pub fn to_unix_seconds(
        &self,
        #[wasm_bindgen(unchecked_optional_param_type = "TimeCountOptions | null")] options: JsValue,
    ) -> Result<i64, JsValue> {
        count(
            options,
            || self.0.unix_seconds(),
            |rounding, leap| self.0.rounded_unix_seconds(rounding, leap),
        )
    }

    /// The instant of microseconds since 1970-01-01 in `scale` itself, without leap seconds.
    #[wasm_bindgen(js_name = fromUnixMicroseconds)]
    pub fn from_unix_microseconds(
        #[wasm_bindgen(unchecked_param_type = "TimeScale")] scale: f64,
        unix_microseconds: js_sys::BigInt,
    ) -> Result<ClockInstant, JsValue> {
        let unix_microseconds = i64_arg(unix_microseconds, "unixMicroseconds")?;
        clock_instant(Instant::from_unix_microseconds(
            scale_arg(scale)?,
            unix_microseconds,
        ))
    }

    /// Microseconds since 1970-01-01 in the scale of this instant.
    #[wasm_bindgen(js_name = toUnixMicroseconds)]
    pub fn to_unix_microseconds(
        &self,
        #[wasm_bindgen(unchecked_optional_param_type = "TimeCountOptions | null")] options: JsValue,
    ) -> Result<i64, JsValue> {
        count(
            options,
            || self.0.unix_microseconds(),
            |rounding, leap| self.0.rounded_unix_microseconds(rounding, leap),
        )
    }

    /// The instant of nanoseconds since 1970-01-01 in `scale` itself, without leap seconds.
    #[wasm_bindgen(js_name = fromUnixNanoseconds)]
    pub fn from_unix_nanoseconds(
        #[wasm_bindgen(unchecked_param_type = "TimeScale")] scale: f64,
        unix_nanoseconds: js_sys::BigInt,
    ) -> Result<ClockInstant, JsValue> {
        let unix_nanoseconds = i128_arg(unix_nanoseconds, "unixNanoseconds")?;
        clock_instant(Instant::from_unix_nanoseconds(
            scale_arg(scale)?,
            unix_nanoseconds,
        ))
    }

    /// Nanoseconds since 1970-01-01 in the scale of this instant. An instant between two of
    /// them throws.
    #[wasm_bindgen(js_name = toUnixNanoseconds)]
    pub fn to_unix_nanoseconds(&self) -> Result<i128, JsValue> {
        self.0.unix_nanoseconds().map_err(time_error)
    }

    /// The instant in `scale` of unix seconds in UTC.
    #[wasm_bindgen(js_name = fromUtcUnixSeconds)]
    pub fn from_utc_unix_seconds(
        #[wasm_bindgen(unchecked_param_type = "TimeScale")] scale: f64,
        unix_seconds: js_sys::BigInt,
    ) -> Result<ClockInstant, JsValue> {
        let unix_seconds = i64_arg(unix_seconds, "unixSeconds")?;
        clock_instant(Instant::from_utc_unix_seconds(
            scale_arg(scale)?,
            unix_seconds,
        ))
    }

    /// Unix seconds in UTC, from an instant in any scale.
    #[wasm_bindgen(js_name = toUtcUnixSeconds)]
    pub fn to_utc_unix_seconds(
        &self,
        #[wasm_bindgen(unchecked_optional_param_type = "TimeCountOptions | null")] options: JsValue,
    ) -> Result<i64, JsValue> {
        count(
            options,
            || self.0.to_utc_unix_seconds(),
            |rounding, leap| self.0.to_rounded_utc_unix_seconds(rounding, leap),
        )
    }

    /// The instant in `scale` of unix microseconds in UTC.
    #[wasm_bindgen(js_name = fromUtcUnixMicroseconds)]
    pub fn from_utc_unix_microseconds(
        #[wasm_bindgen(unchecked_param_type = "TimeScale")] scale: f64,
        unix_microseconds: js_sys::BigInt,
    ) -> Result<ClockInstant, JsValue> {
        let unix_microseconds = i64_arg(unix_microseconds, "unixMicroseconds")?;
        clock_instant(Instant::from_utc_unix_microseconds(
            scale_arg(scale)?,
            unix_microseconds,
        ))
    }

    /// Unix microseconds in UTC, from an instant in any scale.
    #[wasm_bindgen(js_name = toUtcUnixMicroseconds)]
    pub fn to_utc_unix_microseconds(
        &self,
        #[wasm_bindgen(unchecked_optional_param_type = "TimeCountOptions | null")] options: JsValue,
    ) -> Result<i64, JsValue> {
        count(
            options,
            || self.0.to_utc_unix_microseconds(),
            |rounding, leap| self.0.to_rounded_utc_unix_microseconds(rounding, leap),
        )
    }

    /// The instant in `scale` of unix nanoseconds in UTC.
    #[wasm_bindgen(js_name = fromUtcUnixNanoseconds)]
    pub fn from_utc_unix_nanoseconds(
        #[wasm_bindgen(unchecked_param_type = "TimeScale")] scale: f64,
        unix_nanoseconds: js_sys::BigInt,
    ) -> Result<ClockInstant, JsValue> {
        let unix_nanoseconds = i128_arg(unix_nanoseconds, "unixNanoseconds")?;
        clock_instant(Instant::from_utc_unix_nanoseconds(
            scale_arg(scale)?,
            unix_nanoseconds,
        ))
    }

    /// Unix nanoseconds in UTC, from an instant in any scale. An instant between two of them
    /// throws.
    #[wasm_bindgen(js_name = toUtcUnixNanoseconds)]
    pub fn to_utc_unix_nanoseconds(&self) -> Result<i128, JsValue> {
        self.0.to_utc_unix_nanoseconds().map_err(time_error)
    }
}

#[wasm_bindgen]
impl TimeScales {
    /// The TT, UT1 and TDB of a calendar time in any time scale, by the `tables` of the
    /// caller. `ut1` is the policy for a time outside the UT1 table.
    #[wasm_bindgen(js_name = fromCalendarWithTables, unchecked_return_type = "Ut1Validated<TimeScales>")]
    pub fn from_calendar_with_tables(
        #[wasm_bindgen(unchecked_param_type = "CalendarDateTimeInput")] calendar: JsValue,
        tables: &TimeTables,
        #[wasm_bindgen(unchecked_optional_param_type = "Ut1Validity | null")] ut1: Option<String>,
    ) -> Result<JsValue, JsValue> {
        let mode = crate::error::ut1_validity(ut1)?;
        let resolved = calendar_arg(calendar)?
            .to_time_scales_validated_with_tables(mode, tables.as_core())
            .map_err(crate::frames::coverage_error)?;
        crate::error::validated_object(
            &TimeScales::from_core(resolved.value).into(),
            resolved.degraded,
        )
    }
}

/// Whether an epoch label and a count of seconds since J2000 state one instant.
///
/// `labelJ2000S` is the label counted in seconds since J2000 in its own time scale. `tJ2000S`
/// counts in `timeScale`, or in one that is not known. The two agree if they are equal within
/// 1e-4 s or are the same instant with the label in GPS time, UTC, BeiDou time or TAI. `false`
/// for a value that is not finite.
#[wasm_bindgen(js_name = labelStatesTime)]
pub fn label_states_time(
    #[wasm_bindgen(js_name = labelJ2000S)] label_j2000_s: f64,
    #[wasm_bindgen(js_name = tJ2000S)] t_j2000_s: f64,
    #[wasm_bindgen(js_name = timeScale, unchecked_optional_param_type = "TimeScale | null")]
    time_scale: Option<f64>,
) -> Result<bool, JsValue> {
    let time_scale = time_scale.map(scale_arg).transpose()?;
    Ok(time::label_states_time(
        label_j2000_s,
        t_j2000_s,
        time_scale,
    ))
}

fn finite(value: f64, field: &str) -> Result<f64, JsValue> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(range_error(&format!("{field} must be finite")))
    }
}

/// The TCG Julian date of a TT Julian date.
#[wasm_bindgen(js_name = ttToTcgJd)]
pub fn tt_to_tcg_jd(#[wasm_bindgen(js_name = jdTt)] jd_tt: f64) -> Result<f64, JsValue> {
    finite(jd_tt, "jdTt").map(time::tt_to_tcg_jd)
}

/// The TT Julian date of a TCG Julian date.
#[wasm_bindgen(js_name = tcgToTtJd)]
pub fn tcg_to_tt_jd(#[wasm_bindgen(js_name = jdTcg)] jd_tcg: f64) -> Result<f64, JsValue> {
    finite(jd_tcg, "jdTcg").map(time::tcg_to_tt_jd)
}

/// The TCB Julian date of a TDB Julian date.
#[wasm_bindgen(js_name = tdbToTcbJd)]
pub fn tdb_to_tcb_jd(#[wasm_bindgen(js_name = jdTdb)] jd_tdb: f64) -> Result<f64, JsValue> {
    finite(jd_tdb, "jdTdb").map(time::tdb_to_tcb_jd)
}

/// The TDB Julian date of a TCB Julian date.
#[wasm_bindgen(js_name = tcbToTdbJd)]
pub fn tcb_to_tdb_jd(#[wasm_bindgen(js_name = jdTcb)] jd_tcb: f64) -> Result<f64, JsValue> {
    finite(jd_tcb, "jdTcb").map(time::tcb_to_tdb_jd)
}

/// The JS label of a UT1 departure a permissive UT1 policy accepted.
pub(crate) fn degrade_reason_label(
    reason: sidereon_core::astro::time::DegradeReason,
) -> &'static str {
    match reason {
        sidereon_core::astro::time::DegradeReason::BeforeCoverage => "beforeCoverage",
        sidereon_core::astro::time::DegradeReason::AfterCoverage => "afterCoverage",
    }
}

pub(crate) fn time_scale_label(scale: time::TimeScale) -> &'static str {
    match scale {
        time::TimeScale::Utc => "utc",
        time::TimeScale::Tai => "tai",
        time::TimeScale::Tt => "tt",
        time::TimeScale::Tdb => "tdb",
        time::TimeScale::Gpst => "gpst",
        time::TimeScale::Gst => "gst",
        time::TimeScale::Bdt => "bdt",
        time::TimeScale::Glonasst => "glonasst",
        time::TimeScale::Qzsst => "qzsst",
        time::TimeScale::Tcg => "tcg",
        time::TimeScale::Tcb => "tcb",
    }
}
