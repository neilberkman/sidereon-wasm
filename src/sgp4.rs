//! SGP4 / TLE propagation, topocentric look angles, and dense pass finding. The
//! kernels are `propagate_teme_arc` / `look_angle_arc` / `find_passes_for_satellite` over a
//! satellite (and its parsed elements) built once from the two TLE lines,
//! unchanged.

use serde::Deserialize;
use wasm_bindgen::prelude::*;

use sidereon::passes::{
    find_passes_for_satellite, ground_track, ground_track_batch_serial, look_angle_arc,
    look_angle_batch_serial, propagate_teme_arc, propagate_teme_batch_serial,
    visible_from_satellites, GroundStation as CoreGroundStation, PassFinderOptions,
    SatellitePass as CoreSatellitePass, VisibleSatellite as CoreVisibleSatellite,
};
use sidereon::sgp4::{
    fit_tle as core_fit_tle, parse_tle_file_with_policy, DecayLatch as CoreDecayLatch, FitConfig,
    FitEpoch, FitSample, JulianDate as CoreJulianDate, Loss, OpsMode, RejectedTleRecord, Satellite,
    TleFit as CoreTleFit, TleMetadata, TleRecordIssue, XScale,
};
use sidereon::tle::{
    encode as encode_tle, parse_with_policy as parse_tle_with_policy,
    ChecksumWarning as CoreChecksumWarning, ChecksumWarningKind, TleElements, TlePolicy,
};
use sidereon_core::astro::passes::{
    find_exact_passes_batch_serial_with_opsmode, find_exact_passes_batch_serial_with_validity,
    find_exact_passes_for_satellite, find_exact_passes_for_satellite_with_validity,
    find_exact_passes_with_opsmode, find_exact_passes_with_validity,
    find_passes_for_satellite_with_validity, ground_track_batch_serial_with_validity,
    ground_track_with_validity, look_angle_arc_at_instants,
    look_angle_arc_at_instants_with_validity, look_angle_arc_with_validity,
    look_angle_at_instant as core_look_angle_at_instant,
    look_angle_at_instant_with_validity as core_look_angle_at_instant_with_validity,
    look_angle_batch_at_instants_serial, look_angle_batch_at_instants_serial_with_validity,
    look_angle_batch_serial_with_validity,
    pass_instant_to_utc_epoch as core_pass_instant_to_utc_epoch, visible_from_satellites_outcomes,
    visible_from_satellites_with_validity, ExactSatellitePass as CoreExactSatellitePass,
    LookAngle as CoreLookAngle, UtcInstant,
};
use sidereon_core::astro::sgp4::{
    propagate_batch as propagate_minutes_batch, DecayLatchedError, MinutesSinceEpoch,
    Prediction as CorePrediction,
};
use sidereon_core::frame::Wgs84Geodetic;
use sidereon_core::geometry::visible_at_elevation_mask;

use crate::error::{
    i64_bigint, limit_arg, range_error, stated, to_plain_js, type_error, ut1_validity,
    validated_object,
};
use crate::frames::RtklibEpoch;
use crate::marshal::{instants, utc_instant, utc_instants, vec3_finite};
use crate::ndm_error::omm_error;
use crate::omm::Omm;
use crate::rinex_clock::ClockInstant;
use crate::satellites::{catalog_number_text, satellites_of};
use crate::sgp4_error::{
    decay_cause, fit_error, indexed_pass_error, indexed_sgp4_error, look_angle_error, pass_error,
    record_issue_cause, sgp4_error, tle_error,
};

#[wasm_bindgen(typescript_custom_section)]
const TLE_FIT_RESULT_TYPES: &str = r#"
/** Fitted SGP4 elements of a `TleFit`, in the engine's own field names. */
export interface TleFitElements {
  epoch: [number, number];
  bstar: number;
  mean_motion_dot: number | undefined;
  mean_motion_double_dot: number | undefined;
  eccentricity: number;
  argument_of_perigee_deg: number;
  inclination_deg: number;
  mean_anomaly_deg: number;
  mean_motion_rev_per_day: number;
  right_ascension_deg: number;
  catalog_number: number | undefined;
  omm_epoch_days?: number;
}

/** Fit statistics of a `TleFit`, in the engine's own field names. */
export interface TleFitStatistics {
  rms_position_km: number;
  max_position_km: number;
  rms_position_axes_km: [number, number, number];
  rms_velocity_km_s: number | undefined;
  tle_rms_position_km: number;
  status: number;
  nfev: number;
  njev: number;
  cost: number;
  optimality: number;
  bstar_observable: boolean;
  seed_refine_passes: number;
}
"#;

#[wasm_bindgen(typescript_custom_section)]
const TS_OPS_MODE: &str = r#"
export type OpsMode = "improved" | "afspc";
"#;

/// A geodetic ground station: WGS84 latitude/longitude in degrees, altitude in
/// metres. Pass to [`Tle.lookAngles`] / [`Tle.findPasses`].
#[wasm_bindgen]
#[derive(Clone)]
pub struct GroundStation {
    inner: CoreGroundStation,
}

#[wasm_bindgen]
impl GroundStation {
    /// Create a ground station. Throws a `TypeError` without `altitudeM`.
    #[wasm_bindgen(constructor)]
    pub fn new(
        latitude_deg: f64,
        longitude_deg: f64,
        #[wasm_bindgen(unchecked_param_type = "number")] altitude_m: Option<f64>,
    ) -> Result<GroundStation, JsValue> {
        Ok(GroundStation {
            inner: CoreGroundStation {
                latitude_deg,
                longitude_deg,
                altitude_m: altitude_m.ok_or_else(|| type_error("altitudeM is required"))?,
            },
        })
    }

    #[wasm_bindgen(getter, js_name = latitudeDeg)]
    pub fn latitude_deg(&self) -> f64 {
        self.inner.latitude_deg
    }

    #[wasm_bindgen(getter, js_name = longitudeDeg)]
    pub fn longitude_deg(&self) -> f64 {
        self.inner.longitude_deg
    }

    #[wasm_bindgen(getter, js_name = altitudeM)]
    pub fn altitude_m(&self) -> f64 {
        self.inner.altitude_m
    }
}

impl GroundStation {
    /// The wrapped core ground station, for sibling bindings (e.g. coverage)
    /// that hand a station straight to a core entry point.
    pub(crate) fn core(&self) -> CoreGroundStation {
        self.inner
    }
}

fn look_angles_js(looks: &[CoreLookAngle]) -> LookAngles {
    LookAngles {
        azimuth_deg: looks.iter().map(|l| l.azimuth_deg).collect(),
        elevation_deg: looks.iter().map(|l| l.elevation_deg).collect(),
        range_km: looks.iter().map(|l| l.range_km).collect(),
    }
}

fn look_angle_arc_value(looks: &[CoreLookAngle]) -> Result<JsValue, JsValue> {
    let value = js_sys::Object::new();
    let azimuth = js_sys::Float64Array::from(
        looks
            .iter()
            .map(|l| l.azimuth_deg)
            .collect::<Vec<_>>()
            .as_slice(),
    );
    let elevation = js_sys::Float64Array::from(
        looks
            .iter()
            .map(|l| l.elevation_deg)
            .collect::<Vec<_>>()
            .as_slice(),
    );
    let range = js_sys::Float64Array::from(
        looks
            .iter()
            .map(|l| l.range_km)
            .collect::<Vec<_>>()
            .as_slice(),
    );
    js_sys::Reflect::set(&value, &JsValue::from_str("azimuthDeg"), &azimuth.into())?;
    js_sys::Reflect::set(
        &value,
        &JsValue::from_str("elevationDeg"),
        &elevation.into(),
    )?;
    js_sys::Reflect::set(&value, &JsValue::from_str("rangeKm"), &range.into())?;
    Ok(value.into())
}

fn degraded_js(reason: Option<sidereon_core::astro::time::DegradeReason>) -> JsValue {
    match reason {
        Some(r) => JsValue::from_str(crate::spp::degrade_reason_label(r)),
        None => JsValue::NULL,
    }
}

fn ground_track_js(points: &[Wgs84Geodetic]) -> GroundTrack {
    GroundTrack {
        latitude_deg: points.iter().map(|g| g.lat_rad.to_degrees()).collect(),
        longitude_deg: points.iter().map(|g| g.lon_rad.to_degrees()).collect(),
        altitude_km: points.iter().map(|g| g.height_m / 1000.0).collect(),
    }
}

fn ground_track_value(points: &[Wgs84Geodetic]) -> Result<JsValue, JsValue> {
    let track = ground_track_js(points);
    plain_object([
        (
            "latitudeDeg",
            js_sys::Float64Array::from(&track.latitude_deg[..]).into(),
        ),
        (
            "longitudeDeg",
            js_sys::Float64Array::from(&track.longitude_deg[..]).into(),
        ),
        (
            "altitudeKm",
            js_sys::Float64Array::from(&track.altitude_km[..]).into(),
        ),
    ])
}

fn js_array<T: Into<JsValue>>(values: impl IntoIterator<Item = T>) -> JsValue {
    let array = js_sys::Array::new();
    for value in values {
        array.push(&value.into());
    }
    array.into()
}

/// Map an `opsMode` string to the core enum. Defaults to `improved` (the engine
/// default, matching Python's `sgp4` package); `afspc` selects AFSPC parity.
fn ops_mode(label: Option<String>) -> Result<OpsMode, JsValue> {
    match label.as_deref() {
        None => Ok(OpsMode::default()),
        Some(label) => ops_mode_from_label(label),
    }
}

/// The mode with this label; any other text is a `TypeError`.
pub(crate) fn ops_mode_from_label(label: &str) -> Result<OpsMode, JsValue> {
    OpsMode::from_label(label).ok_or_else(|| {
        type_error(&format!(
            "invalid opsMode {label:?}: expected \"improved\" or \"afspc\""
        ))
    })
}

/// Map a TLE checksum policy string to the core enum. `"strict"` (the
/// default) refuses a column-69 digit that disagrees with the checksum and a
/// column 69 that is not a digit; `"lenient"` reads both and reports each in
/// `checksumWarnings`, as Vallado's `twoline2rv` reads.
fn tle_policy(label: Option<String>) -> Result<TlePolicy, JsValue> {
    match label.as_deref() {
        None | Some("strict") => Ok(TlePolicy::Strict),
        Some("lenient") => Ok(TlePolicy::Lenient),
        Some(other) => Err(type_error(&format!(
            "invalid TLE policy {other:?}: expected \"strict\" or \"lenient\""
        ))),
    }
}

/// A TLE line whose column 69 did not confirm its checksum. A line that ends
/// before column 69 is read and reported under both policies; a mismatching
/// digit or a non-digit is reported only under the `"lenient"` policy, which
/// the `"strict"` policy refuses.
#[wasm_bindgen]
#[derive(Clone)]
pub struct ChecksumWarning {
    line_label: &'static str,
    kind: ChecksumWarningKind,
    computed: u8,
}

#[wasm_bindgen]
impl ChecksumWarning {
    /// Compare checksum findings.
    pub fn equals(&self, other: &ChecksumWarning) -> bool {
        let left = CoreChecksumWarning {
            line_label: self.line_label,
            kind: self.kind,
            computed: self.computed,
        };
        let right = CoreChecksumWarning {
            line_label: other.line_label,
            kind: other.kind,
            computed: other.computed,
        };
        left == right
    }

    /// Which line the discrepancy is on: `"line 1"` or `"line 2"`.
    #[wasm_bindgen(getter, js_name = lineLabel)]
    pub fn line_label(&self) -> String {
        self.line_label.to_string()
    }

    /// What column 69 held: `"mismatch"` (a digit that differs from the
    /// computed checksum), `"notDigit"` (a character other than a digit) or
    /// `"missing"` (the line ends before column 69).
    #[wasm_bindgen(getter)]
    pub fn kind(&self) -> String {
        match self.kind {
            ChecksumWarningKind::Mismatch { .. } => "mismatch",
            ChecksumWarningKind::NotDigit { .. } => "notDigit",
            ChecksumWarningKind::Missing => "missing",
        }
        .to_string()
    }

    /// The checksum digit found in column 69 for a `"mismatch"`, else
    /// `undefined`.
    #[wasm_bindgen(getter)]
    pub fn expected(&self) -> Option<u8> {
        match self.kind {
            ChecksumWarningKind::Mismatch { expected } => Some(expected),
            _ => None,
        }
    }

    /// The character found in column 69 for a `"notDigit"`, else `undefined`.
    #[wasm_bindgen(getter)]
    pub fn found(&self) -> Option<String> {
        match self.kind {
            ChecksumWarningKind::NotDigit { found } => Some(found.to_string()),
            _ => None,
        }
    }

    /// The finding as the engine states it.
    #[wasm_bindgen(getter)]
    pub fn message(&self) -> String {
        CoreChecksumWarning {
            line_label: self.line_label,
            kind: self.kind,
            computed: self.computed,
        }
        .to_string()
    }

    /// The checksum digit recomputed from columns 1-68.
    #[wasm_bindgen(getter)]
    pub fn computed(&self) -> u8 {
        self.computed
    }
}

impl From<&CoreChecksumWarning> for ChecksumWarning {
    fn from(w: &CoreChecksumWarning) -> Self {
        Self {
            line_label: w.line_label,
            kind: w.kind,
            computed: w.computed,
        }
    }
}

/// A satellite pass over a ground station: acquisition of signal, loss of
/// signal, culmination time (all unix microseconds UTC), and the elevation at
/// culmination.
#[wasm_bindgen]
#[derive(Clone, Copy)]
pub struct SatellitePass {
    aos_unix_us: i64,
    los_unix_us: i64,
    culmination_unix_us: i64,
    max_elevation_deg: f64,
}

impl From<&CoreSatellitePass> for SatellitePass {
    fn from(pass: &CoreSatellitePass) -> Self {
        Self {
            aos_unix_us: pass.aos.unix_microseconds(),
            los_unix_us: pass.los.unix_microseconds(),
            culmination_unix_us: pass.culmination.unix_microseconds(),
            max_elevation_deg: pass.max_elevation_deg,
        }
    }
}

#[wasm_bindgen]
impl SatellitePass {
    /// Acquisition of signal (rise above the mask), unix microseconds UTC.
    #[wasm_bindgen(getter, js_name = aosUnixUs)]
    pub fn aos_unix_us(&self) -> i64 {
        self.aos_unix_us
    }

    /// Loss of signal (set below the mask), unix microseconds UTC.
    #[wasm_bindgen(getter, js_name = losUnixUs)]
    pub fn los_unix_us(&self) -> i64 {
        self.los_unix_us
    }

    /// Culmination (maximum elevation) time, unix microseconds UTC.
    #[wasm_bindgen(getter, js_name = culminationUnixUs)]
    pub fn culmination_unix_us(&self) -> i64 {
        self.culmination_unix_us
    }

    /// Elevation at culmination, degrees.
    #[wasm_bindgen(getter, js_name = maxElevationDeg)]
    pub fn max_elevation_deg(&self) -> f64 {
        self.max_elevation_deg
    }

    /// Pass duration (LOS minus AOS), seconds.
    #[wasm_bindgen(getter, js_name = durationS)]
    pub fn duration_s(&self) -> f64 {
        (self.los_unix_us - self.aos_unix_us) as f64 / 1.0e6
    }
}

/// Topocentric look angle (azimuth, elevation, slant range) at a single instant.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq)]
pub struct LookAngle {
    inner: CoreLookAngle,
}

impl From<CoreLookAngle> for LookAngle {
    fn from(inner: CoreLookAngle) -> Self {
        Self { inner }
    }
}

#[wasm_bindgen]
impl LookAngle {
    /// Azimuth, degrees clockwise from north.
    #[wasm_bindgen(getter, js_name = azimuthDeg)]
    pub fn azimuth_deg(&self) -> f64 {
        self.inner.azimuth_deg
    }

    /// Elevation, degrees above the horizon.
    #[wasm_bindgen(getter, js_name = elevationDeg)]
    pub fn elevation_deg(&self) -> f64 {
        self.inner.elevation_deg
    }

    /// Slant range from the ground station, kilometres.
    #[wasm_bindgen(getter, js_name = rangeKm)]
    pub fn range_km(&self) -> f64 {
        self.inner.range_km
    }

    /// Compare two look-angle samples for exact equality.
    pub fn equals(&self, other: &LookAngle) -> bool {
        self.inner == other.inner
    }
}

/// A satellite pass over a ground station with full-precision split-Julian-date
/// [`ClockInstant`] event times (in TT) instead of rounded microseconds.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq)]
pub struct ExactSatellitePass {
    inner: CoreExactSatellitePass,
}

impl From<&CoreExactSatellitePass> for ExactSatellitePass {
    fn from(pass: &CoreExactSatellitePass) -> Self {
        Self { inner: *pass }
    }
}

impl From<CoreExactSatellitePass> for ExactSatellitePass {
    fn from(inner: CoreExactSatellitePass) -> Self {
        Self { inner }
    }
}

#[wasm_bindgen]
impl ExactSatellitePass {
    /// Acquisition of signal (rise above the mask) as a full-precision [`ClockInstant`].
    #[wasm_bindgen(getter)]
    pub fn aos(&self) -> ClockInstant {
        ClockInstant(self.inner.aos)
    }

    /// Loss of signal (set below the mask) as a full-precision [`ClockInstant`].
    #[wasm_bindgen(getter)]
    pub fn los(&self) -> ClockInstant {
        ClockInstant(self.inner.los)
    }

    /// Culmination (maximum elevation) instant as a full-precision [`ClockInstant`].
    #[wasm_bindgen(getter)]
    pub fn culmination(&self) -> ClockInstant {
        ClockInstant(self.inner.culmination)
    }

    /// Elevation at culmination, degrees.
    #[wasm_bindgen(getter, js_name = maxElevationDeg)]
    pub fn max_elevation_deg(&self) -> f64 {
        self.inner.max_elevation_deg
    }

    /// Project this pass's event instants onto microsecond UTC timestamps.
    /// Returns `undefined` if any event instant cannot be converted.
    #[wasm_bindgen(js_name = toUtcPass)]
    pub fn to_utc_pass(&self) -> Option<SatellitePass> {
        self.inner.to_utc_pass().map(|p| SatellitePass::from(&p))
    }

    /// Compare two full-precision passes for exact equality.
    pub fn equals(&self, other: &ExactSatellitePass) -> bool {
        self.inner == other.inner
    }
}

/// Convert a full-precision pass event [`ClockInstant`] into a UTC
/// [`RtklibEpoch`] (whole J2000 seconds plus binary64 second fraction) for
/// direct use with troposphere and IONEX delay evaluators.
///
/// Returns `undefined` when the instant is invalid, falls during an inserted
/// leap second, lies before 1972 in a scale requiring the integer leap-second
/// table, or falls outside the signed 64-bit second range.
#[wasm_bindgen(js_name = passInstantToUtcEpoch)]
pub fn pass_instant_to_utc_epoch(instant: &ClockInstant) -> Option<RtklibEpoch> {
    core_pass_instant_to_utc_epoch(instant.0).map(RtklibEpoch)
}

/// A parsed two-line element set with an initialized SGP4 satellite.
#[wasm_bindgen]
#[derive(Clone)]
pub struct Tle {
    elements: TleElements,
    satellite: Satellite,
    checksum_warnings: Vec<CoreChecksumWarning>,
}

/// A satellite for SGP4 from an OMM, from elements or from the text of a three-line set.
/// `Tle.satellite` is that of a two-line set.
#[wasm_bindgen]
#[derive(Clone)]
pub struct Sgp4Satellite {
    pub(crate) satellite: Satellite,
}

pub(crate) fn element_set_to_js(
    value: &sidereon_core::astro::sgp4::ElementSet,
) -> Result<JsValue, JsValue> {
    to_plain_js(
        &serde_json::json!({
            "epoch": [value.epoch.0, value.epoch.1],
            "bstar": value.bstar,
            "meanMotionDot": value.mean_motion_dot,
            "meanMotionDoubleDot": value.mean_motion_double_dot,
            "eccentricity": value.eccentricity,
            "argumentOfPerigeeDeg": value.argument_of_perigee_deg,
            "inclinationDeg": value.inclination_deg,
            "meanAnomalyDeg": value.mean_anomaly_deg,
            "meanMotionRevPerDay": value.mean_motion_rev_per_day,
            "rightAscensionDeg": value.right_ascension_deg,
            "catalogNumber": value.catalog_number,
            "ommEpochDays": value.omm_epoch_days,
        }),
        "ElementSet",
    )
}

#[wasm_bindgen]
impl Sgp4Satellite {
    /// Initialize SGP4 from an OMM through the engine's canonical OMM bridge.
    /// Throws an `OmmError` with structured detail for incompatible metadata,
    /// a missing `MEAN_MOTION` or `BSTAR`, or another invalid OMM field.
    #[wasm_bindgen(js_name = fromOmm)]
    pub fn from_omm(omm: &Omm) -> Result<Sgp4Satellite, JsValue> {
        // Validate through Omm::to_element_set first so its lossless OmmError
        // reaches JavaScript. Satellite::from_omm maps the same bridge errors
        // to SGP4 input errors, then initializes the reusable core satellite.
        omm.core().to_element_set().map_err(omm_error)?;
        let satellite = Satellite::from_omm(omm.core()).map_err(sgp4_error)?;
        Ok(Sgp4Satellite { satellite })
    }

    /// Initialize SGP4 from elements. `opsMode` is `"improved"` (default) or `"afspc"`.
    #[wasm_bindgen(js_name = fromElements)]
    pub fn from_elements(
        #[wasm_bindgen(unchecked_param_type = "ElementSet")] elements: JsValue,
        #[wasm_bindgen(js_name = opsMode, unchecked_optional_param_type = "OpsMode | null")]
        ops_mode_label: Option<String>,
    ) -> Result<Sgp4Satellite, JsValue> {
        let elements = crate::tca::parse_element_set(elements, "elements")?;
        let satellite = Satellite::from_elements_with_opsmode(&elements, ops_mode(ops_mode_label)?)
            .map_err(sgp4_error)?;
        Ok(Sgp4Satellite { satellite })
    }

    /// Initialize SGP4 from the text of a two-line element set that can have a line with
    /// the name before it. `parseTleFile` reads more than one set and gives the names.
    #[wasm_bindgen(js_name = from3Line)]
    pub fn from_3line(
        text: &str,
        #[wasm_bindgen(js_name = opsMode, unchecked_optional_param_type = "OpsMode | null")]
        ops_mode_label: Option<String>,
    ) -> Result<Sgp4Satellite, JsValue> {
        let satellite = Satellite::from_3line_with_opsmode(text, ops_mode(ops_mode_label)?)
            .map_err(sgp4_error)?;
        Ok(Sgp4Satellite { satellite })
    }

    /// Another handle of this satellite, which the caller frees.
    #[wasm_bindgen(js_name = clone)]
    pub fn clone_handle(&self) -> Sgp4Satellite {
        self.clone()
    }

    /// The two lines that the satellite was made from, or `null` without such lines.
    #[wasm_bindgen(getter, unchecked_return_type = "[string, string] | null")]
    pub fn lines(&self) -> JsValue {
        if self.satellite.line1().is_empty() {
            return JsValue::NULL;
        }
        js_array([
            JsValue::from_str(self.satellite.line1()),
            JsValue::from_str(self.satellite.line2()),
        ])
    }

    /// Propagate over a `BigInt64Array` of unix-microsecond epochs. Returns TEME
    /// position (km) and velocity (km/s). Throws an `Error` on SGP4 failure.
    pub fn propagate(&self, epochs_unix_us: &[i64]) -> Result<TlePropagation, JsValue> {
        propagate_satellite(&self.satellite, epochs_unix_us)
    }

    /// Vallado SGP4 operation mode (`"improved"` or `"afspc"`).
    #[wasm_bindgen(getter, unchecked_return_type = "OpsMode")]
    pub fn opsmode(&self) -> String {
        self.satellite.opsmode().label().to_owned()
    }

    /// Source canonical SGP4 element set used to initialize this satellite.
    #[wasm_bindgen(getter, unchecked_return_type = "ElementSet")]
    pub fn elements(&self) -> Result<JsValue, JsValue> {
        element_set_to_js(self.satellite.elements())
    }

    /// Source canonical SGP4 element set (alias of `elements`, matching `Tle.elementSet`).
    #[wasm_bindgen(getter, js_name = elementSet, unchecked_return_type = "ElementSet")]
    pub fn element_set(&self) -> Result<JsValue, JsValue> {
        element_set_to_js(self.satellite.elements())
    }

    /// Satellite epoch as a split Julian date `[jdWhole, jdFraction]` (`Float64Array`).
    #[wasm_bindgen(getter, js_name = epochJd)]
    pub fn epoch_jd(&self) -> Vec<f64> {
        let jd = self.satellite.epoch_jd();
        vec![jd.0, jd.1]
    }

    /// Topocentric look angle from `station` at a full-precision [`ClockInstant`].
    #[wasm_bindgen(js_name = lookAngleAtInstant)]
    pub fn look_angle_at_instant(
        &self,
        station: &GroundStation,
        instant: &ClockInstant,
    ) -> Result<LookAngle, JsValue> {
        let looks = look_angle_arc_at_instants(&self.satellite, station.inner, &[instant.0])
            .map_err(look_angle_error)?;
        Ok(LookAngle::from(looks[0]))
    }

    /// [`lookAngleAtInstant`] under a UT1 validity policy (`"strict"` or `"permissive"`).
    #[wasm_bindgen(
        js_name = lookAngleAtInstantWithValidity,
        unchecked_return_type = "Ut1Validated<LookAngle>"
    )]
    pub fn look_angle_at_instant_with_validity(
        &self,
        station: &GroundStation,
        instant: &ClockInstant,
        ut1: Option<String>,
    ) -> Result<JsValue, JsValue> {
        let validated = look_angle_arc_at_instants_with_validity(
            &self.satellite,
            station.inner,
            &[instant.0],
            ut1_validity(ut1)?,
        )
        .map_err(look_angle_error)?;
        validated_object(
            &JsValue::from(LookAngle::from(validated.value[0])),
            validated.degraded,
        )
    }

    /// Topocentric azimuth/elevation/range from `station` over an array of
    /// full-precision [`ClockInstant`]s.
    #[wasm_bindgen(js_name = lookAngleArcAtInstants)]
    pub fn look_angle_arc_at_instants(
        &self,
        station: &GroundStation,
        instants: Vec<ClockInstant>,
    ) -> Result<LookAngles, JsValue> {
        let core_instants: Vec<_> = instants.into_iter().map(|i| i.0).collect();
        let looks = look_angle_arc_at_instants(&self.satellite, station.inner, &core_instants)
            .map_err(look_angle_error)?;
        Ok(look_angles_js(&looks))
    }

    /// [`lookAngleArcAtInstants`] under a UT1 validity policy (`"strict"` or `"permissive"`).
    #[wasm_bindgen(
        js_name = lookAngleArcAtInstantsWithValidity,
        unchecked_return_type = "Ut1Validated<LookAngles>"
    )]
    pub fn look_angle_arc_at_instants_with_validity(
        &self,
        station: &GroundStation,
        instants: Vec<ClockInstant>,
        ut1: Option<String>,
    ) -> Result<JsValue, JsValue> {
        let core_instants: Vec<_> = instants.into_iter().map(|i| i.0).collect();
        let validated = look_angle_arc_at_instants_with_validity(
            &self.satellite,
            station.inner,
            &core_instants,
            ut1_validity(ut1)?,
        )
        .map_err(look_angle_error)?;
        validated_object(
            &JsValue::from(look_angles_js(&validated.value)),
            validated.degraded,
        )
    }

    /// Find passes over `station` within `[startUnixUs, endUnixUs)`.
    /// A search takes at most `1e8` sampling steps, a century at one step a minute.
    /// Without a positive `timeToleranceS`, dips below the mask and passes of at most
    /// 0.5 s can be missed; with one, those between two samples, which a smaller
    /// `stepSeconds` finds.
    #[wasm_bindgen(js_name = findPasses)]
    pub fn find_passes(
        &self,
        station: &GroundStation,
        #[wasm_bindgen(unchecked_param_type = "bigint")] start_unix_us: JsValue,
        #[wasm_bindgen(unchecked_param_type = "bigint")] end_unix_us: JsValue,
        elevation_mask_deg: Option<f64>,
        step_seconds: Option<f64>,
        time_tolerance_s: Option<f64>,
    ) -> Result<Vec<SatellitePass>, JsValue> {
        let start_unix_us = i64_bigint(start_unix_us, "startUnixUs")?;
        let end_unix_us = i64_bigint(end_unix_us, "endUnixUs")?;
        let options = pass_options(elevation_mask_deg, step_seconds, time_tolerance_s)?;
        let (start, end) = pass_window(start_unix_us, end_unix_us)?;
        let passes = find_passes_for_satellite(&self.satellite, station.inner, start, end, options)
            .map_err(pass_error)?;
        Ok(passes.iter().map(SatellitePass::from).collect())
    }

    /// [`findPasses`] under a UT1 validity policy (`"strict"` or `"permissive"`).
    /// A search takes at most `1e8` sampling steps, a century at one step a minute.
    /// Without a positive `timeToleranceS`, dips below the mask and passes of at most
    /// 0.5 s can be missed; with one, those between two samples, which a smaller
    /// `stepSeconds` finds.
    #[wasm_bindgen(
        js_name = findPassesWithValidity,
        unchecked_return_type = "Ut1Validated<SatellitePass[]>"
    )]
    #[allow(clippy::too_many_arguments)]
    pub fn find_passes_with_validity(
        &self,
        station: &GroundStation,
        #[wasm_bindgen(unchecked_param_type = "bigint")] start_unix_us: JsValue,
        #[wasm_bindgen(unchecked_param_type = "bigint")] end_unix_us: JsValue,
        elevation_mask_deg: Option<f64>,
        step_seconds: Option<f64>,
        time_tolerance_s: Option<f64>,
        ut1: Option<String>,
    ) -> Result<JsValue, JsValue> {
        let start_unix_us = i64_bigint(start_unix_us, "startUnixUs")?;
        let end_unix_us = i64_bigint(end_unix_us, "endUnixUs")?;
        let options = pass_options(elevation_mask_deg, step_seconds, time_tolerance_s)?;
        let (start, end) = pass_window(start_unix_us, end_unix_us)?;
        let validated = find_passes_for_satellite_with_validity(
            &self.satellite,
            station.inner,
            start,
            end,
            options,
            ut1_validity(ut1)?,
        )
        .map_err(pass_error)?;
        validated_object(
            &js_array(validated.value.iter().map(SatellitePass::from)),
            validated.degraded,
        )
    }

    /// Find full-precision passes over `station` within `[startUnixUs, endUnixUs)`.
    /// A search takes at most `1e8` sampling steps, a century at one step a minute.
    /// Without a positive `timeToleranceS`, dips below the mask and passes of at most
    /// 0.5 s can be missed; with one, those between two samples, which a smaller
    /// `stepSeconds` finds.
    #[wasm_bindgen(js_name = findExactPasses)]
    pub fn find_exact_passes(
        &self,
        station: &GroundStation,
        #[wasm_bindgen(unchecked_param_type = "bigint")] start_unix_us: JsValue,
        #[wasm_bindgen(unchecked_param_type = "bigint")] end_unix_us: JsValue,
        elevation_mask_deg: Option<f64>,
        step_seconds: Option<f64>,
        time_tolerance_s: Option<f64>,
    ) -> Result<Vec<ExactSatellitePass>, JsValue> {
        let start_unix_us = i64_bigint(start_unix_us, "startUnixUs")?;
        let end_unix_us = i64_bigint(end_unix_us, "endUnixUs")?;
        let options = pass_options(elevation_mask_deg, step_seconds, time_tolerance_s)?;
        let (start, end) = pass_window(start_unix_us, end_unix_us)?;
        let passes =
            find_exact_passes_for_satellite(&self.satellite, station.inner, start, end, options)
                .map_err(pass_error)?;
        Ok(passes.into_iter().map(ExactSatellitePass::from).collect())
    }

    /// [`findExactPasses`] under a UT1 validity policy (`"strict"` or `"permissive"`).
    /// A search takes at most `1e8` sampling steps, a century at one step a minute.
    /// Without a positive `timeToleranceS`, dips below the mask and passes of at most
    /// 0.5 s can be missed; with one, those between two samples, which a smaller
    /// `stepSeconds` finds.
    #[wasm_bindgen(
        js_name = findExactPassesWithValidity,
        unchecked_return_type = "Ut1Validated<ExactSatellitePass[]>"
    )]
    #[allow(clippy::too_many_arguments)]
    pub fn find_exact_passes_with_validity(
        &self,
        station: &GroundStation,
        #[wasm_bindgen(unchecked_param_type = "bigint")] start_unix_us: JsValue,
        #[wasm_bindgen(unchecked_param_type = "bigint")] end_unix_us: JsValue,
        elevation_mask_deg: Option<f64>,
        step_seconds: Option<f64>,
        time_tolerance_s: Option<f64>,
        ut1: Option<String>,
    ) -> Result<JsValue, JsValue> {
        let start_unix_us = i64_bigint(start_unix_us, "startUnixUs")?;
        let end_unix_us = i64_bigint(end_unix_us, "endUnixUs")?;
        let options = pass_options(elevation_mask_deg, step_seconds, time_tolerance_s)?;
        let (start, end) = pass_window(start_unix_us, end_unix_us)?;
        let validated = find_exact_passes_for_satellite_with_validity(
            &self.satellite,
            station.inner,
            start,
            end,
            options,
            ut1_validity(ut1)?,
        )
        .map_err(pass_error)?;
        validated_object(
            &js_array(validated.value.into_iter().map(ExactSatellitePass::from)),
            validated.degraded,
        )
    }
}

fn propagate_satellite(
    satellite: &Satellite,
    epochs_unix_us: &[i64],
) -> Result<TlePropagation, JsValue> {
    propagate_teme_arc(satellite, &instants(epochs_unix_us))
        .map_err(sgp4_error)
        .map(|predictions| TlePropagation::from_states(&predictions))
}

/// The methods of every class that holds one satellite.
macro_rules! satellite_methods {
    ($class:ident) => {
#[wasm_bindgen]
impl $class {
    /// Propagate to minutes since the epoch of the elements. Returns TEME position (km) and
    /// velocity (km/s).
    ///
    /// An orbit with a period of 12 or 24 hours takes a step for each 720 minutes from the
    /// epoch. `maxResonanceSteps` limits them: an instant that takes more throws an `Error`.
    #[wasm_bindgen(js_name = propagateMinutes)]
    pub fn propagate_minutes(
        &self,
        minutes: &[f64],
        #[wasm_bindgen(js_name = maxResonanceSteps)] max_resonance_steps: Option<f64>,
    ) -> Result<TlePropagation, JsValue> {
        let limit = max_resonance_steps
            .map(|steps| limit_arg(Some(steps), "maxResonanceSteps", 0))
            .transpose()?;
        TlePropagation::of(minutes.iter().map(|&minutes| {
            let time = MinutesSinceEpoch(minutes);
            match limit {
                Some(limit) => self.satellite.propagate_with_step_budget(time, limit),
                None => self.satellite.propagate(time),
            }
        }))
    }

    /// As `propagateMinutes`, with a decay latch and the results of
    /// `propagateWithDecayLatch`.
    #[wasm_bindgen(js_name = propagateMinutesWithDecayLatch)]
    pub fn propagate_minutes_with_decay_latch(
        &self,
        minutes: &[f64],
        latch: &mut DecayLatch,
    ) -> DecayLatchPropagation {
        let mut out = DecayLatchPropagation::default();
        for &minutes in minutes {
            out.push(
                self.satellite
                    .propagate_with_decay_latch(MinutesSinceEpoch(minutes), &mut latch.inner),
            );
        }
        out
    }

    /// Propagate to Julian dates in UTC, each split into two parts whose sum it is. The
    /// parts are arrays of the same length.
    #[wasm_bindgen(js_name = propagateJd)]
    pub fn propagate_jd(
        &self,
        #[wasm_bindgen(js_name = jdWhole)] jd_whole: &[f64],
        #[wasm_bindgen(js_name = jdFraction)] jd_fraction: &[f64],
    ) -> Result<TlePropagation, JsValue> {
        TlePropagation::of(
            split_dates(jd_whole, jd_fraction)?.map(|date| self.satellite.propagate_jd(date)),
        )
    }

    /// As `propagateJd`, with a decay latch and the results of `propagateWithDecayLatch`.
    #[wasm_bindgen(js_name = propagateJdWithDecayLatch)]
    pub fn propagate_jd_with_decay_latch(
        &self,
        #[wasm_bindgen(js_name = jdWhole)] jd_whole: &[f64],
        #[wasm_bindgen(js_name = jdFraction)] jd_fraction: &[f64],
        latch: &mut DecayLatch,
    ) -> Result<DecayLatchPropagation, JsValue> {
        let mut out = DecayLatchPropagation::default();
        for date in split_dates(jd_whole, jd_fraction)? {
            out.push(
                self.satellite
                    .propagate_jd_with_decay_latch(date, &mut latch.inner),
            );
        }
        Ok(out)
    }

    /// Propagate over unix-microsecond epochs with a decay latch, one result per epoch.
    ///
    /// The first decay-like SGP4 failure is recorded in `latch`. That epoch and those
    /// at or after it have `NaN` states and an entry in `errors`, also in later calls
    /// with the same latch; the other epochs keep their states. `propagate` takes no
    /// latch and throws at the first failure.
    #[wasm_bindgen(js_name = propagateWithDecayLatch)]
    pub fn propagate_with_decay_latch(
        &self,
        epochs_unix_us: &[i64],
        latch: &mut DecayLatch,
    ) -> DecayLatchPropagation {
        let mut out = DecayLatchPropagation::default();
        for &epoch_unix_us in epochs_unix_us {
            let jd = CoreJulianDate::from_unix_microseconds(epoch_unix_us);
            out.push(
                self.satellite
                    .propagate_jd_with_decay_latch(jd, &mut latch.inner),
            );
        }
        out
    }

    /// Topocentric azimuth/elevation/range from `station` over a
    /// `BigInt64Array` of unix-microsecond epochs. Throws an `Error` on failure.
    #[wasm_bindgen(js_name = lookAngles)]
    pub fn look_angles(
        &self,
        station: &GroundStation,
        epochs_unix_us: &[i64],
    ) -> Result<LookAngles, JsValue> {
        let datetimes = utc_instants("epochsUnixUs", epochs_unix_us)?;
        let looks =
            look_angle_arc(&self.satellite, station.inner, &datetimes).map_err(look_angle_error)?;
        Ok(look_angles_js(&looks))
    }

    /// [`lookAngles`] under a UT1 validity policy: `"strict"` (the default)
    /// refuses an epoch outside the UT1 table, `"permissive"` accepts it.
    /// Returns `{ value, ut1Degraded }` with `value` the `LookAngles`.
    #[wasm_bindgen(js_name = lookAnglesWithValidity, unchecked_return_type = "Ut1Validated<LookAngles>")]
    pub fn look_angles_with_validity(
        &self,
        station: &GroundStation,
        epochs_unix_us: &[i64],
        ut1: Option<String>,
    ) -> Result<JsValue, JsValue> {
        let validated = look_angle_arc_with_validity(
            &self.satellite,
            station.inner,
            &utc_instants("epochsUnixUs", epochs_unix_us)?,
            ut1_validity(ut1)?,
        )
        .map_err(look_angle_error)?;
        validated_object(
            &JsValue::from(look_angles_js(&validated.value)),
            validated.degraded,
        )
    }

    /// Topocentric visibility arrays and a dense pass list over an epoch grid.
    ///
    /// `epochsUnixUs` must be a strictly increasing `BigInt64Array` with at least
    /// two samples. The az/el geometry is the same path as [`lookAngles`]; the
    /// pass list is the dense finder over `[first, last]`.
    #[wasm_bindgen(js_name = visibilitySeries)]
    pub fn visibility_series(
        &self,
        station: &GroundStation,
        epochs_unix_us: &[i64],
        elevation_mask_deg: Option<f64>,
        step_seconds: Option<f64>,
        time_tolerance_s: Option<f64>,
    ) -> Result<VisibilitySeries, JsValue> {
        let mask = elevation_mask_deg.unwrap_or(PassFinderOptions::default().elevation_mask_deg);
        let options = pass_options(elevation_mask_deg, step_seconds, time_tolerance_s)?;
        let inst = utc_instants("epochsUnixUs", epochs_unix_us)?;
        if inst.len() < 2 {
            return Err(type_error("epochsUnixUs must contain at least two samples"));
        }
        if epochs_unix_us.windows(2).any(|pair| pair[0] >= pair[1]) {
            return Err(range_error("epochsUnixUs must be strictly increasing"));
        }
        let looks =
            look_angle_arc(&self.satellite, station.inner, &inst).map_err(look_angle_error)?;
        let passes = find_passes_for_satellite(
            &self.satellite,
            station.inner,
            inst[0],
            *inst.last().expect("non-empty instants checked"),
            options,
        )
        .map_err(pass_error)?;
        Ok(VisibilitySeries {
            epochs_unix_us: epochs_unix_us.to_vec(),
            azimuth_deg: looks.iter().map(|l| l.azimuth_deg).collect(),
            elevation_deg: looks.iter().map(|l| l.elevation_deg).collect(),
            range_km: looks.iter().map(|l| l.range_km).collect(),
            visible: looks
                .iter()
                .map(|l| u8::from(visible_at_elevation_mask(l.elevation_deg, mask)))
                .collect(),
            passes: passes.iter().map(SatellitePass::from).collect(),
        })
    }

    /// Sub-satellite (ground-track) WGS84 geodetic points over a `BigInt64Array`
    /// of unix-microsecond epochs. For each epoch the satellite is propagated to
    /// TEME and reduced TEME->GCRS->ECEF->geodetic by the engine's own transforms,
    /// honoring this `Tle`'s opsmode. Throws an `Error` on propagation or frame
    /// failure.
    #[wasm_bindgen(js_name = groundTrack)]
    pub fn ground_track(&self, epochs_unix_us: &[i64]) -> Result<GroundTrack, JsValue> {
        let datetimes = utc_instants("epochsUnixUs", epochs_unix_us)?;
        let points = ground_track(&self.satellite, &datetimes).map_err(look_angle_error)?;
        Ok(ground_track_js(&points))
    }

    /// [`groundTrack`] under a UT1 validity policy, as
    /// [`lookAnglesWithValidity`]. Returns `{ value, ut1Degraded }` with
    /// `value` the `GroundTrack`.
    #[wasm_bindgen(js_name = groundTrackWithValidity, unchecked_return_type = "Ut1Validated<GroundTrack>")]
    pub fn ground_track_with_validity(
        &self,
        epochs_unix_us: &[i64],
        ut1: Option<String>,
    ) -> Result<JsValue, JsValue> {
        let validated = ground_track_with_validity(
            &self.satellite,
            &utc_instants("epochsUnixUs", epochs_unix_us)?,
            ut1_validity(ut1)?,
        )
        .map_err(look_angle_error)?;
        validated_object(
            &JsValue::from(ground_track_js(&validated.value)),
            validated.degraded,
        )
    }
}
    };
}

satellite_methods!(Tle);
satellite_methods!(Sgp4Satellite);

/// The Julian dates of two arrays of parts.
fn split_dates<'a>(
    whole: &'a [f64],
    fraction: &'a [f64],
) -> Result<impl Iterator<Item = CoreJulianDate> + 'a, JsValue> {
    if whole.len() != fraction.len() {
        return Err(type_error(&format!(
            "jdWhole and jdFraction must have the same length, got {} and {}",
            whole.len(),
            fraction.len()
        )));
    }
    Ok(whole
        .iter()
        .zip(fraction)
        .map(|(&whole, &fraction)| CoreJulianDate(whole, fraction)))
}

/// Stateful opt-in latch for SGP4 decay-like failures.
///
/// Pass one latch per satellite to [`Tle.propagateWithDecayLatch`]. The first
/// decay-like SGP4 failure records the requested epoch in minutes since the TLE
/// epoch; later requests at the same or a later epoch throw immediately through
/// the core latch instead of returning a raw post-decay state.
#[wasm_bindgen]
pub struct DecayLatch {
    inner: CoreDecayLatch,
}

impl Default for DecayLatch {
    fn default() -> Self {
        Self::new()
    }
}

#[wasm_bindgen]
impl DecayLatch {
    /// Construct an empty decay latch.
    #[wasm_bindgen(constructor)]
    pub fn new() -> DecayLatch {
        DecayLatch {
            inner: CoreDecayLatch::new(),
        }
    }

    /// First observed decay-like epoch, in minutes since the TLE epoch.
    #[wasm_bindgen(getter, js_name = firstFailingEpochMinutes)]
    pub fn first_failing_epoch_minutes(&self) -> Option<f64> {
        self.inner.first_failing_epoch().map(|epoch| epoch.0)
    }

    /// Clear the recorded decay state.
    pub fn clear(&mut self) {
        self.inner.clear();
    }
}

impl Tle {
    /// Wrap an already-initialized core `Satellite` with the checksum findings
    /// its reader accepted, recovering the parsed elements from its own TLE
    /// lines under the policy it was read with. Used by [`parse_tle_file`] so
    /// each record's SGP4 record is reused rather than re-initialized.
    fn from_core_satellite(
        satellite: Satellite,
        policy: TlePolicy,
        checksum_warnings: Vec<CoreChecksumWarning>,
    ) -> Result<Tle, JsValue> {
        let parsed = parse_tle_with_policy(satellite.line1(), satellite.line2(), policy)
            .map_err(tle_error)?;
        Ok(Tle {
            elements: parsed.elements,
            satellite,
            checksum_warnings,
        })
    }
}

#[derive(Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
struct FitSampleInput {
    epoch: Vec<f64>,
    position_teme_km: Vec<f64>,
    #[serde(default)]
    velocity_teme_km_s: Option<Vec<f64>>,
}

fn split_jd(values: &[f64], name: &str) -> Result<CoreJulianDate, JsValue> {
    if values.len() != 2 {
        return Err(type_error(&format!(
            "{name} must have length 2 as [jdWhole, jdFraction], got {}",
            values.len()
        )));
    }
    if !values[0].is_finite() || !values[1].is_finite() {
        return Err(range_error(&format!("{name} values must be finite")));
    }
    Ok(CoreJulianDate(values[0], values[1]))
}

impl FitSampleInput {
    fn to_core(&self, index: usize) -> Result<FitSample, JsValue> {
        Ok(FitSample {
            epoch: split_jd(&self.epoch, &format!("samples[{index}].epoch"))?,
            position_teme_km: vec3_finite(
                &format!("samples[{index}].positionTemeKm"),
                &self.position_teme_km,
            )?,
            velocity_teme_km_s: self
                .velocity_teme_km_s
                .as_ref()
                .map(|velocity| vec3_finite(&format!("samples[{index}].velocityTemeKmS"), velocity))
                .transpose()?,
        })
    }
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct FitMetadataInput {
    catalog_number: Option<u32>,
    classification: Option<String>,
    international_designator: Option<String>,
    element_set_number: Option<i32>,
    rev_at_epoch: Option<i64>,
    object_name: Option<String>,
}

impl FitMetadataInput {
    fn to_core(&self) -> TleMetadata {
        let defaults = TleMetadata::default();
        TleMetadata {
            catalog_number: self.catalog_number.unwrap_or(defaults.catalog_number),
            classification: self
                .classification
                .clone()
                .unwrap_or(defaults.classification),
            international_designator: self
                .international_designator
                .clone()
                .unwrap_or(defaults.international_designator),
            element_set_number: self
                .element_set_number
                .unwrap_or(defaults.element_set_number),
            rev_at_epoch: self.rev_at_epoch.unwrap_or(defaults.rev_at_epoch),
            object_name: self.object_name.clone().unwrap_or(defaults.object_name),
        }
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum XScaleInput {
    Label(String),
    Values(Vec<f64>),
}

fn x_scale(input: Option<XScaleInput>) -> Result<Option<XScale>, JsValue> {
    match input {
        None => Ok(None),
        Some(XScaleInput::Label(label)) => match label.as_str() {
            "unit" => Ok(Some(XScale::Unit)),
            "jac" => Ok(Some(XScale::Jac)),
            other => Err(type_error(&format!(
                "invalid xScale {other:?}: expected \"unit\", \"jac\", or a numeric array"
            ))),
        },
        Some(XScaleInput::Values(values)) => Ok(Some(XScale::Values(values))),
    }
}

fn loss(label: Option<&str>) -> Result<Loss, JsValue> {
    let Some(label) = label else {
        return Ok(Loss::default());
    };
    crate::trls::loss_from_label(label).ok_or_else(|| {
        type_error(&format!("invalid loss {label:?}: expected \"linear\", \"softL1\", \"huber\", \"cauchy\", or \"arctan\""))
    })
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct FitConfigInput {
    omm_header: Option<FitOmmHeaderInput>,
    epoch: Option<String>,
    epoch_sample_index: Option<usize>,
    epoch_jd: Option<Vec<f64>>,
    fit_bstar: Option<bool>,
    bstar_seed: Option<f64>,
    use_velocity: Option<bool>,
    velocity_weight_s: Option<f64>,
    weights: Option<Vec<f64>>,
    ops_mode: Option<String>,
    ftol: Option<f64>,
    xtol: Option<f64>,
    gtol: Option<f64>,
    max_nfev: Option<usize>,
    x_scale: Option<XScaleInput>,
    loss: Option<String>,
    f_scale: Option<f64>,
    subproblem: Option<crate::trls::EnumOrLabel>,
    metadata: Option<FitMetadataInput>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FitOmmHeaderInput {
    creation_date: String,
    originator: String,
}

/// The epoch of a TLE fit. A second choice beside the one that counts has to
/// name the same time.
fn fit_epoch(input: &FitConfigInput, samples: &[FitSample]) -> Result<FitEpoch, JsValue> {
    let sample_epoch = |index: usize| samples.get(index).map(|sample| sample.epoch);
    let label =
        match input.epoch.as_deref() {
            None => FitEpoch::default(),
            Some("midpoint") => FitEpoch::Midpoint,
            Some("first") => FitEpoch::First,
            Some("last") => FitEpoch::Last,
            Some("sample") => FitEpoch::Sample(input.epoch_sample_index.ok_or_else(|| {
                type_error("epoch \"sample\" requires epochSampleIndex to be set")
            })?),
            Some(other) => {
                return Err(type_error(&format!(
                    "invalid fit epoch {other:?}: expected \"midpoint\", \"first\", or \"last\""
                )));
            }
        };
    let (name, chosen, time) = match (&input.epoch_jd, input.epoch_sample_index) {
        (Some(jd), _) => {
            let jd = split_jd(jd, "epochJd")?;
            ("epochJd", FitEpoch::Jd(jd), Some(jd))
        }
        (None, Some(index)) => (
            "epochSampleIndex",
            FitEpoch::Sample(index),
            sample_epoch(index),
        ),
        (None, None) => return Ok(label),
    };
    // Days from the time of the choice that counts, NaN where a sample is missing.
    let days_after = |other: Option<CoreJulianDate>| match (other, time) {
        (Some(other), Some(time)) => (other.0 - time.0) + (other.1 - time.1),
        _ => f64::NAN,
    };
    let label_time = match label {
        FitEpoch::First => Some(sample_epoch(0)),
        FitEpoch::Last => Some(samples.last().map(|sample| sample.epoch)),
        _ => None,
    };
    crate::error::reject_unused(
        name,
        &[
            stated("epoch", label_time.map(days_after), &[0.0]),
            stated(
                "epochSampleIndex",
                input
                    .epoch_sample_index
                    .filter(|_| name == "epochJd")
                    .map(|index| days_after(sample_epoch(index))),
                &[0.0],
            ),
        ],
    )?;
    Ok(chosen)
}

fn fit_config(value: JsValue, samples: &[FitSample]) -> Result<FitConfig, JsValue> {
    let input: FitConfigInput = if value.is_null() || value.is_undefined() {
        FitConfigInput::default()
    } else {
        crate::decode::from_value(value)
            .map_err(|e| type_error(&format!("invalid TLE fit config: {e}")))?
    };
    let defaults = FitConfig::default();
    let loss = loss(input.loss.as_deref())?;
    if loss == Loss::Linear {
        crate::error::reject_unused(
            "the linear loss",
            &[stated(
                "fScale",
                crate::error::loss_scale(input.f_scale),
                &[defaults.f_scale],
            )],
        )?;
    }
    if input.use_velocity == Some(false) {
        crate::error::reject_unused(
            "useVelocity false",
            &[stated("velocityWeightS", input.velocity_weight_s, &[])],
        )?;
    }
    let options = FitConfig::default()
        .with_epoch(fit_epoch(&input, samples)?)
        .with_fit_bstar(input.fit_bstar.unwrap_or(defaults.fit_bstar))
        .with_bstar_seed(input.bstar_seed.unwrap_or(defaults.bstar_seed))
        .with_use_velocity(input.use_velocity.unwrap_or(defaults.use_velocity))
        .with_velocity_weight_s(input.velocity_weight_s)
        .with_weights(input.weights)
        .with_opsmode(ops_mode(input.ops_mode)?)
        .with_ftol(input.ftol)
        .with_xtol(input.xtol)
        .with_gtol(input.gtol)
        .with_max_nfev(input.max_nfev)
        .with_x_scale(x_scale(input.x_scale)?)
        .with_loss(loss)
        .with_f_scale(input.f_scale.unwrap_or(defaults.f_scale))
        .with_subproblem(
            crate::trls::parse_subproblem(input.subproblem)?.unwrap_or(defaults.subproblem),
        )
        .with_omm_header(input.omm_header.map(|header| {
            sidereon_core::astro::sgp4::fit::FitOmmHeader {
                creation_date: header.creation_date,
                originator: header.originator,
            }
        }))
        .with_metadata(
            input
                .metadata
                .map(|metadata| metadata.to_core())
                .unwrap_or(defaults.metadata),
        );
    Ok(options)
}

/// Result of fitting a TLE to TEME samples.
#[wasm_bindgen]
pub struct TleFit {
    inner: CoreTleFit,
}

#[wasm_bindgen]
impl TleFit {
    #[wasm_bindgen(getter, unchecked_return_type = "TleFitElements")]
    pub fn elements(&self) -> Result<JsValue, JsValue> {
        serde_wasm_bindgen::to_value(&self.inner.elements).map_err(|e| type_error(&e.to_string()))
    }

    #[wasm_bindgen(getter)]
    pub fn line1(&self) -> String {
        self.inner.line1.clone()
    }

    #[wasm_bindgen(getter)]
    pub fn line2(&self) -> String {
        self.inner.line2.clone()
    }

    #[wasm_bindgen(js_name = toLines)]
    pub fn to_lines(&self) -> Vec<String> {
        vec![self.inner.line1.clone(), self.inner.line2.clone()]
    }

    #[wasm_bindgen(getter)]
    pub fn omm(&self) -> Omm {
        Omm::from_core(self.inner.omm.clone())
    }

    #[wasm_bindgen(getter, unchecked_return_type = "TleFitStatistics")]
    pub fn stats(&self) -> Result<JsValue, JsValue> {
        serde_wasm_bindgen::to_value(&self.inner.stats).map_err(|e| type_error(&e.to_string()))
    }
}

/// Fit SGP4 mean elements and optional B* to TEME state samples.
#[wasm_bindgen(js_name = fitTle)]
pub fn fit_tle(
    #[wasm_bindgen(unchecked_param_type = "TleFitSample[]")] samples: JsValue,
    #[wasm_bindgen(unchecked_param_type = "TleFitConfig | null | undefined")] config: JsValue,
) -> Result<TleFit, JsValue> {
    let sample_inputs: Vec<FitSampleInput> = crate::decode::from_value(samples)
        .map_err(|e| type_error(&format!("invalid TLE fit samples: {e}")))?;
    let core_samples: Vec<_> = sample_inputs
        .iter()
        .enumerate()
        .map(|(index, sample)| sample.to_core(index))
        .collect::<Result<_, _>>()?;
    let inner =
        core_fit_tle(&core_samples, &fit_config(config, &core_samples)?).map_err(fit_error)?;
    Ok(TleFit { inner })
}

#[wasm_bindgen]
impl Tle {
    /// The satellite of the lines. The caller frees it.
    #[wasm_bindgen(getter)]
    pub fn satellite(&self) -> Sgp4Satellite {
        Sgp4Satellite {
            satellite: self.satellite.clone(),
        }
    }

    /// Parsed fixed-column element fields.
    #[wasm_bindgen(getter, unchecked_return_type = "TleElements")]
    pub fn elements(&self) -> Result<JsValue, JsValue> {
        crate::celestrak::tle_elements_value(&self.elements)
    }

    /// Parse two TLE lines and initialize SGP4. `opsMode` is `"improved"`
    /// (default) or `"afspc"`. `policy` is `"strict"` (default), which refuses
    /// a column-69 checksum digit that disagrees and a column 69 that is not a
    /// digit, or `"lenient"`, which reads both and reports each in
    /// `checksumWarnings`. Throws an `Error` if the lines fail to parse or SGP4
    /// fails to initialize.
    #[wasm_bindgen(constructor)]
    pub fn new(
        line1: &str,
        line2: &str,
        ops_mode_label: Option<String>,
        policy: Option<String>,
    ) -> Result<Tle, JsValue> {
        let mode = ops_mode(ops_mode_label)?;
        let policy = tle_policy(policy)?;
        let parsed = parse_tle_with_policy(line1, line2, policy).map_err(tle_error)?;
        let (satellite, _) =
            Satellite::from_tle_with_policy(line1, line2, mode, policy).map_err(sgp4_error)?;
        Ok(Tle {
            elements: parsed.elements,
            satellite,
            checksum_warnings: parsed.checksum_warnings,
        })
    }

    /// Re-encode the parsed elements as the two 69-character TLE lines (with
    /// checksums), as a `[line1, line2]` string array. For a well-formed input
    /// the round-trip is character-exact.
    #[wasm_bindgen(js_name = toLines)]
    pub fn to_lines(&self) -> Result<Vec<String>, JsValue> {
        let (line1, line2) = encode_tle(&self.elements).map_err(tle_error)?;
        Ok(vec![line1, line2])
    }

    /// Checksum findings the policy accepted while parsing: a line with no
    /// column 69 under either policy, and under `"lenient"` also a mismatching
    /// or non-digit column 69. Empty when both lines' checksums are valid.
    #[wasm_bindgen(getter, js_name = checksumWarnings)]
    pub fn checksum_warnings(&self) -> Vec<ChecksumWarning> {
        self.checksum_warnings
            .iter()
            .map(ChecksumWarning::from)
            .collect()
    }

    /// Propagate over a `BigInt64Array` of unix-microsecond epochs. Returns TEME
    /// position (km) and velocity (km/s). Throws an `Error` on SGP4 failure.
    #[wasm_bindgen]
    pub fn propagate(&self, epochs_unix_us: &[i64]) -> Result<TlePropagation, JsValue> {
        propagate_satellite(&self.satellite, epochs_unix_us)
    }

    /// Find passes over `station` within `[startUnixUs, endUnixUs)`.
    /// The default mask is zero degrees. A zero or omitted `timeToleranceS`
    /// selects orbital-period sampling capped by `stepSeconds` (default 4320).
    /// The default search finds the dips below the mask between two maxima as well.
    /// A positive tolerance selects bisection between samples.
    /// A search takes at most `1e8` sampling steps, a century at one step a minute.
    /// Without a positive `timeToleranceS`, dips below the mask and passes of at most
    /// 0.5 s can be missed; with one, those between two samples, which a smaller
    /// `stepSeconds` finds.
    #[wasm_bindgen(js_name = findPasses)]
    pub fn find_passes(
        &self,
        station: &GroundStation,
        start_unix_us: js_sys::BigInt,
        end_unix_us: js_sys::BigInt,
        elevation_mask_deg: Option<f64>,
        step_seconds: Option<f64>,
        time_tolerance_s: Option<f64>,
    ) -> Result<Vec<SatellitePass>, JsValue> {
        let start_unix_us = crate::error::i64_arg(start_unix_us, "startUnixUs")?;
        let end_unix_us = crate::error::i64_arg(end_unix_us, "endUnixUs")?;

        let options = pass_options(elevation_mask_deg, step_seconds, time_tolerance_s)?;
        let (start, end) = pass_window(start_unix_us, end_unix_us)?;
        let passes = find_passes_for_satellite(&self.satellite, station.inner, start, end, options)
            .map_err(pass_error)?;
        Ok(passes.iter().map(SatellitePass::from).collect())
    }

    /// [`findPasses`] under a UT1 validity policy. The search checks every
    /// instant it evaluates, so under `"strict"` (the default) a window
    /// reaching past the UT1 table is refused rather than cut short. Returns
    /// `{ value, ut1Degraded }` with `value` the `SatellitePass[]`.
    /// A search takes at most `1e8` sampling steps, a century at one step a minute.
    /// Without a positive `timeToleranceS`, dips below the mask and passes of at most
    /// 0.5 s can be missed; with one, those between two samples, which a smaller
    /// `stepSeconds` finds.
    #[wasm_bindgen(js_name = findPassesWithValidity, unchecked_return_type = "Ut1Validated<SatellitePass[]>")]
    #[allow(clippy::too_many_arguments)]
    pub fn find_passes_with_validity(
        &self,
        station: &GroundStation,
        start_unix_us: js_sys::BigInt,
        end_unix_us: js_sys::BigInt,
        elevation_mask_deg: Option<f64>,
        step_seconds: Option<f64>,
        time_tolerance_s: Option<f64>,
        ut1: Option<String>,
    ) -> Result<JsValue, JsValue> {
        let start_unix_us = crate::error::i64_arg(start_unix_us, "startUnixUs")?;
        let end_unix_us = crate::error::i64_arg(end_unix_us, "endUnixUs")?;

        let options = pass_options(elevation_mask_deg, step_seconds, time_tolerance_s)?;
        let (start, end) = pass_window(start_unix_us, end_unix_us)?;
        let validated = find_passes_for_satellite_with_validity(
            &self.satellite,
            station.inner,
            start,
            end,
            options,
            ut1_validity(ut1)?,
        )
        .map_err(pass_error)?;
        validated_object(
            &js_array(validated.value.iter().map(SatellitePass::from)),
            validated.degraded,
        )
    }

    /// Topocentric look angle from `station` at a full-precision [`ClockInstant`],
    /// honoring this `Tle`'s opsmode.
    #[wasm_bindgen(js_name = lookAngleAtInstant)]
    pub fn look_angle_at_instant(
        &self,
        station: &GroundStation,
        instant: &ClockInstant,
    ) -> Result<LookAngle, JsValue> {
        let looks = look_angle_arc_at_instants(&self.satellite, station.inner, &[instant.0])
            .map_err(look_angle_error)?;
        Ok(LookAngle::from(looks[0]))
    }

    /// [`lookAngleAtInstant`] under a UT1 validity policy (`"strict"` or `"permissive"`).
    #[wasm_bindgen(
        js_name = lookAngleAtInstantWithValidity,
        unchecked_return_type = "Ut1Validated<LookAngle>"
    )]
    pub fn look_angle_at_instant_with_validity(
        &self,
        station: &GroundStation,
        instant: &ClockInstant,
        ut1: Option<String>,
    ) -> Result<JsValue, JsValue> {
        let validated = look_angle_arc_at_instants_with_validity(
            &self.satellite,
            station.inner,
            &[instant.0],
            ut1_validity(ut1)?,
        )
        .map_err(look_angle_error)?;
        validated_object(
            &JsValue::from(LookAngle::from(validated.value[0])),
            validated.degraded,
        )
    }

    /// Topocentric azimuth/elevation/range from `station` over an array of
    /// full-precision [`ClockInstant`]s.
    #[wasm_bindgen(js_name = lookAngleArcAtInstants)]
    pub fn look_angle_arc_at_instants(
        &self,
        station: &GroundStation,
        instants: Vec<ClockInstant>,
    ) -> Result<LookAngles, JsValue> {
        let core_instants: Vec<_> = instants.into_iter().map(|i| i.0).collect();
        let looks = look_angle_arc_at_instants(&self.satellite, station.inner, &core_instants)
            .map_err(look_angle_error)?;
        Ok(look_angles_js(&looks))
    }

    /// [`lookAngleArcAtInstants`] under a UT1 validity policy (`"strict"` or `"permissive"`).
    #[wasm_bindgen(
        js_name = lookAngleArcAtInstantsWithValidity,
        unchecked_return_type = "Ut1Validated<LookAngles>"
    )]
    pub fn look_angle_arc_at_instants_with_validity(
        &self,
        station: &GroundStation,
        instants: Vec<ClockInstant>,
        ut1: Option<String>,
    ) -> Result<JsValue, JsValue> {
        let core_instants: Vec<_> = instants.into_iter().map(|i| i.0).collect();
        let validated = look_angle_arc_at_instants_with_validity(
            &self.satellite,
            station.inner,
            &core_instants,
            ut1_validity(ut1)?,
        )
        .map_err(look_angle_error)?;
        validated_object(
            &JsValue::from(look_angles_js(&validated.value)),
            validated.degraded,
        )
    }

    /// Find full-precision passes over `station` within `[startUnixUs, endUnixUs)`.
    /// Returns [`ExactSatellitePass`] instances whose `aos`, `los`, and
    /// `culmination` keep full split-Julian-date TT precision.
    /// A search takes at most `1e8` sampling steps, a century at one step a minute.
    /// Without a positive `timeToleranceS`, dips below the mask and passes of at most
    /// 0.5 s can be missed; with one, those between two samples, which a smaller
    /// `stepSeconds` finds.
    #[wasm_bindgen(js_name = findExactPasses)]
    pub fn find_exact_passes(
        &self,
        station: &GroundStation,
        #[wasm_bindgen(unchecked_param_type = "bigint")] start_unix_us: JsValue,
        #[wasm_bindgen(unchecked_param_type = "bigint")] end_unix_us: JsValue,
        elevation_mask_deg: Option<f64>,
        step_seconds: Option<f64>,
        time_tolerance_s: Option<f64>,
    ) -> Result<Vec<ExactSatellitePass>, JsValue> {
        let start_unix_us = i64_bigint(start_unix_us, "startUnixUs")?;
        let end_unix_us = i64_bigint(end_unix_us, "endUnixUs")?;
        let options = pass_options(elevation_mask_deg, step_seconds, time_tolerance_s)?;
        let (start, end) = pass_window(start_unix_us, end_unix_us)?;
        let passes =
            find_exact_passes_for_satellite(&self.satellite, station.inner, start, end, options)
                .map_err(pass_error)?;
        Ok(passes.into_iter().map(ExactSatellitePass::from).collect())
    }

    /// [`findExactPasses`] under a UT1 validity policy (`"strict"` or `"permissive"`).
    /// A search takes at most `1e8` sampling steps, a century at one step a minute.
    /// Without a positive `timeToleranceS`, dips below the mask and passes of at most
    /// 0.5 s can be missed; with one, those between two samples, which a smaller
    /// `stepSeconds` finds.
    #[wasm_bindgen(
        js_name = findExactPassesWithValidity,
        unchecked_return_type = "Ut1Validated<ExactSatellitePass[]>"
    )]
    #[allow(clippy::too_many_arguments)]
    pub fn find_exact_passes_with_validity(
        &self,
        station: &GroundStation,
        #[wasm_bindgen(unchecked_param_type = "bigint")] start_unix_us: JsValue,
        #[wasm_bindgen(unchecked_param_type = "bigint")] end_unix_us: JsValue,
        elevation_mask_deg: Option<f64>,
        step_seconds: Option<f64>,
        time_tolerance_s: Option<f64>,
        ut1: Option<String>,
    ) -> Result<JsValue, JsValue> {
        let start_unix_us = i64_bigint(start_unix_us, "startUnixUs")?;
        let end_unix_us = i64_bigint(end_unix_us, "endUnixUs")?;
        let options = pass_options(elevation_mask_deg, step_seconds, time_tolerance_s)?;
        let (start, end) = pass_window(start_unix_us, end_unix_us)?;
        let validated = find_exact_passes_for_satellite_with_validity(
            &self.satellite,
            station.inner,
            start,
            end,
            options,
            ut1_validity(ut1)?,
        )
        .map_err(pass_error)?;
        validated_object(
            &js_array(validated.value.into_iter().map(ExactSatellitePass::from)),
            validated.degraded,
        )
    }

    /// NORAD catalog number (as recorded in the TLE).
    #[wasm_bindgen(getter, js_name = catalogNumber)]
    pub fn catalog_number(&self) -> String {
        self.elements.catalog_number.clone()
    }

    /// Classification character (`U`/`C`/`S`).
    #[wasm_bindgen(getter)]
    pub fn classification(&self) -> String {
        self.elements.classification.clone()
    }

    /// International designator (COSPAR ID).
    #[wasm_bindgen(getter, js_name = internationalDesignator)]
    pub fn international_designator(&self) -> String {
        self.elements.international_designator.clone()
    }

    /// Four-digit epoch year.
    #[wasm_bindgen(getter, js_name = epochYear)]
    pub fn epoch_year(&self) -> i32 {
        self.elements.epoch_year
    }

    /// Fractional day-of-year of the epoch.
    #[wasm_bindgen(getter, js_name = epochDayOfYear)]
    pub fn epoch_day_of_year(&self) -> f64 {
        self.elements.epoch_day_of_year
    }

    /// Inclination, degrees.
    #[wasm_bindgen(getter, js_name = inclinationDeg)]
    pub fn inclination_deg(&self) -> f64 {
        self.elements.inclination_deg
    }

    /// Right ascension of the ascending node, degrees.
    #[wasm_bindgen(getter, js_name = raanDeg)]
    pub fn raan_deg(&self) -> f64 {
        self.elements.raan_deg
    }

    /// Orbital eccentricity (dimensionless).
    #[wasm_bindgen(getter)]
    pub fn eccentricity(&self) -> f64 {
        self.elements.eccentricity
    }

    /// Argument of perigee, degrees.
    #[wasm_bindgen(getter, js_name = argPerigeeDeg)]
    pub fn arg_perigee_deg(&self) -> f64 {
        self.elements.arg_perigee_deg
    }

    /// Mean anomaly at epoch, degrees.
    #[wasm_bindgen(getter, js_name = meanAnomalyDeg)]
    pub fn mean_anomaly_deg(&self) -> f64 {
        self.elements.mean_anomaly_deg
    }

    /// Mean motion, revolutions per day.
    #[wasm_bindgen(getter, js_name = meanMotionRevPerDay)]
    pub fn mean_motion_rev_per_day(&self) -> f64 {
        self.elements.mean_motion
    }

    /// First derivative of mean motion (rev/day^2).
    #[wasm_bindgen(getter, js_name = meanMotionDot)]
    pub fn mean_motion_dot(&self) -> f64 {
        self.elements.mean_motion_dot
    }

    /// Second derivative of mean motion (rev/day^3).
    #[wasm_bindgen(getter, js_name = meanMotionDoubleDot)]
    pub fn mean_motion_double_dot(&self) -> f64 {
        self.elements.mean_motion_double_dot
    }

    /// B* drag term (TLE dimensionless convention).
    #[wasm_bindgen(getter)]
    pub fn bstar(&self) -> f64 {
        self.elements.bstar
    }

    /// Revolution number at epoch, or `undefined` when the field is blank.
    #[wasm_bindgen(getter, js_name = revNumber)]
    pub fn rev_number(&self) -> Option<i32> {
        self.elements.rev_number
    }

    /// Element-set number (line 1 columns 65-68), or `undefined` when the
    /// field is blank.
    #[wasm_bindgen(getter, js_name = elementSetNumber)]
    pub fn element_set_number(&self) -> Option<i32> {
        self.elements.elset_number
    }

    /// Ephemeris type (line 1 column 63), or `undefined` when the field is
    /// blank. SGP4 reads a blank type as 0.
    #[wasm_bindgen(getter, js_name = ephemerisType)]
    pub fn ephemeris_type(&self) -> Option<i32> {
        self.elements.ephemeris_type
    }

    /// Vallado SGP4 operation mode (`"improved"` or `"afspc"`).
    #[wasm_bindgen(getter, unchecked_return_type = "OpsMode")]
    pub fn opsmode(&self) -> String {
        self.satellite.opsmode().label().to_owned()
    }

    /// Source canonical SGP4 element set used to initialize this satellite.
    #[wasm_bindgen(getter, js_name = elementSet, unchecked_return_type = "ElementSet")]
    pub fn element_set(&self) -> Result<JsValue, JsValue> {
        element_set_to_js(self.satellite.elements())
    }

    /// Satellite epoch as a split Julian date `[jdWhole, jdFraction]` (`Float64Array`).
    #[wasm_bindgen(getter, js_name = epochJd)]
    pub fn epoch_jd(&self) -> Vec<f64> {
        let jd = self.satellite.epoch_jd();
        vec![jd.0, jd.1]
    }
}

/// A named entry from a parsed TLE file: the satellite's name line (empty for a
/// bare 2-line set) paired with its initialized [`Tle`].
#[wasm_bindgen]
#[derive(Clone)]
pub struct NamedTle {
    name: String,
    tle: Tle,
    line_number: usize,
}

#[wasm_bindgen]
impl NamedTle {
    /// The satellite name from the preceding name line, with any CelesTrak `0 `
    /// marker stripped. Empty string for a bare 2-line element set.
    #[wasm_bindgen(getter)]
    pub fn name(&self) -> String {
        self.name.clone()
    }

    /// The initialized two-line element set. Call `.propagate()` /
    /// `.lookAngles()` / `.findPasses()` on it directly.
    #[wasm_bindgen(getter)]
    pub fn tle(&self) -> Tle {
        self.tle.clone()
    }

    /// One-based line number of the record's line 1 in the file text.
    #[wasm_bindgen(getter, js_name = lineNumber)]
    pub fn line_number(&self) -> usize {
        self.line_number
    }

    /// Checksum findings the policy accepted for this record (the same list
    /// as `tle.checksumWarnings`).
    #[wasm_bindgen(getter, js_name = checksumWarnings)]
    pub fn checksum_warnings(&self) -> Vec<ChecksumWarning> {
        self.tle.checksum_warnings()
    }
}

/// A stretch of a TLE file the reader did not turn into a satellite.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct RejectedTleRecordJs {
    line_number: usize,
    name: String,
    issue: &'static str,
    message: String,
    detail: serde_json::Value,
}

impl From<&RejectedTleRecord> for RejectedTleRecordJs {
    fn from(record: &RejectedTleRecord) -> Self {
        Self {
            line_number: record.line_number,
            name: record.name.clone(),
            issue: match record.issue {
                TleRecordIssue::Invalid(_) => "invalid",
                TleRecordIssue::MissingLine2 => "missingLine2",
                TleRecordIssue::OrphanLine2 => "orphanLine2",
                TleRecordIssue::OrphanName => "orphanName",
            },
            message: record.issue.to_string(),
            detail: record_issue_cause(&record.issue),
        }
    }
}

/// The result of [`parseTleFile`]: the satellites that parsed, and every
/// other non-blank stretch of the file with the reason it did not.
#[wasm_bindgen]
pub struct ParsedTleFile {
    satellites: Vec<NamedTle>,
    rejected: Vec<RejectedTleRecord>,
}

#[wasm_bindgen]
impl ParsedTleFile {
    /// The successfully parsed satellites, in file order, each as a `{ name, tle }`.
    #[wasm_bindgen(getter)]
    pub fn satellites(&self) -> Vec<NamedTle> {
        self.satellites.clone()
    }

    /// Number of entries in `rejected`.
    #[wasm_bindgen(getter)]
    pub fn skipped(&self) -> usize {
        self.rejected.len()
    }

    /// Every rejected record, stray line and orphan name line, in file order,
    /// as `{ lineNumber, name, issue, message, detail }`. `lineNumber` is one-based
    /// and names the name line when the record had one; `issue` is
    /// `"invalid"` (refused by the TLE grammar, the checksum policy or SGP4
    /// initialization), `"missingLine2"`, `"orphanLine2"` or `"orphanName"`.
    /// `detail` preserves the exact issue variant and, for invalid records,
    /// the complete SGP4 error payload.
    #[wasm_bindgen(getter, unchecked_return_type = "RejectedTleRecord[]")]
    pub fn rejected(&self) -> Result<JsValue, JsValue> {
        crate::error::to_plain_js(
            &self
                .rejected
                .iter()
                .map(RejectedTleRecordJs::from)
                .collect::<Vec<_>>(),
            "rejected TLE records",
        )
    }

    /// Number of satellites that parsed (length of `satellites`).
    #[wasm_bindgen(getter)]
    pub fn count(&self) -> usize {
        self.satellites.len()
    }
}

/// Parse a multi-record TLE file (CelesTrak / Space-Track style) into named,
/// initialized [`Tle`] instances. Handles bare 2-line sets, 3-line name+line1+line2
/// sets, and CelesTrak `0 NAME` markers; CRLF endings, blank lines, and
/// surrounding whitespace are tolerated. A record that fails is kept out of
/// `satellites` and listed in `rejected` with its line number and reason; the
/// rest of the file is still read. `opsMode` is `"improved"` (default) or
/// `"afspc"`; `policy` is `"strict"` (default) or `"lenient"`, as for `new Tle`.
#[wasm_bindgen(js_name = parseTleFile)]
pub fn parse_tle_file(
    text: &str,
    ops_mode_label: Option<String>,
    policy: Option<String>,
) -> Result<ParsedTleFile, JsValue> {
    let mode = ops_mode(ops_mode_label)?;
    let policy = tle_policy(policy)?;
    let parsed = parse_tle_file_with_policy(text, mode, policy);
    let mut satellites = Vec::with_capacity(parsed.satellites.len());
    for named in parsed.satellites {
        satellites.push(NamedTle {
            name: named.name,
            line_number: named.line_number,
            tle: Tle::from_core_satellite(named.satellite, policy, named.checksum_warnings)?,
        });
    }
    Ok(ParsedTleFile {
        satellites,
        rejected: parsed.rejected,
    })
}

/// The ends of a pass search. Equal ends are a window of one instant.
fn pass_window(start_unix_us: i64, end_unix_us: i64) -> Result<(UtcInstant, UtcInstant), JsValue> {
    if end_unix_us < start_unix_us {
        return Err(range_error("endUnixUs must not be before startUnixUs"));
    }
    Ok((
        utc_instant("startUnixUs", start_unix_us)?,
        utc_instant("endUnixUs", end_unix_us)?,
    ))
}

fn pass_options(
    elevation_mask_deg: Option<f64>,
    step_seconds: Option<f64>,
    time_tolerance_s: Option<f64>,
) -> Result<PassFinderOptions, JsValue> {
    let core_default = PassFinderOptions::default();
    let elevation_mask_deg = elevation_mask_deg.unwrap_or(core_default.elevation_mask_deg);
    let step_seconds = step_seconds.unwrap_or(core_default.coarse_step_seconds);
    let time_tolerance_seconds = time_tolerance_s.unwrap_or(core_default.time_tolerance_seconds);
    if !elevation_mask_deg.is_finite() {
        return Err(range_error("elevationMaskDeg must be finite"));
    }
    if !step_seconds.is_finite() || step_seconds <= 0.0 {
        return Err(range_error("stepSeconds must be positive"));
    }
    if !time_tolerance_seconds.is_finite() || time_tolerance_seconds < 0.0 {
        return Err(range_error(
            "timeToleranceS must be finite and non-negative",
        ));
    }
    let options = PassFinderOptions::default()
        .with_elevation_mask_deg(elevation_mask_deg)
        .with_coarse_step_seconds(step_seconds)
        .with_time_tolerance_seconds(time_tolerance_seconds);
    Ok(options)
}

/// TEME states from a batched SGP4 propagation. Each array is flat row-major,
/// length `3 * epochCount`.
#[wasm_bindgen]
pub struct TlePropagation {
    positions: Vec<f64>,
    velocities: Vec<f64>,
}

impl TlePropagation {
    fn from_states(states: &[CorePrediction]) -> Self {
        Self {
            positions: states.iter().flat_map(|state| state.position).collect(),
            velocities: states.iter().flat_map(|state| state.velocity).collect(),
        }
    }

    fn of(
        states: impl Iterator<Item = Result<CorePrediction, sidereon::sgp4::Error>>,
    ) -> Result<Self, JsValue> {
        let states = states.collect::<Result<Vec<_>, _>>().map_err(sgp4_error)?;
        Ok(Self::from_states(&states))
    }
}

#[wasm_bindgen]
impl TlePropagation {
    /// TEME positions, km, flat `[x0, y0, z0, x1, ...]`.
    #[wasm_bindgen(getter, js_name = positionKm)]
    pub fn position_km(&self) -> Vec<f64> {
        self.positions.clone()
    }

    /// TEME velocities, km/s, flat `[vx0, vy0, vz0, ...]`.
    #[wasm_bindgen(getter, js_name = velocityKmS)]
    pub fn velocity_km_s(&self) -> Vec<f64> {
        self.velocities.clone()
    }

    /// Number of epochs propagated.
    #[wasm_bindgen(getter, js_name = epochCount)]
    pub fn epoch_count(&self) -> usize {
        self.positions.len() / 3
    }
}

/// The states of a propagation with a [`DecayLatch`], one per epoch.
#[wasm_bindgen]
#[derive(Default)]
pub struct DecayLatchPropagation {
    positions: Vec<f64>,
    velocities: Vec<f64>,
    errors: Vec<Option<serde_json::Value>>,
}

impl DecayLatchPropagation {
    fn push(&mut self, state: Result<CorePrediction, DecayLatchedError>) {
        let (position, velocity, error) = match state {
            Ok(state) => (state.position, state.velocity, None),
            Err(error) => (
                [f64::NAN; 3],
                [f64::NAN; 3],
                Some(serde_json::json!({
                    "message": error.to_string(),
                    "cause": decay_cause(&error),
                })),
            ),
        };
        self.positions.extend_from_slice(&position);
        self.velocities.extend_from_slice(&velocity);
        self.errors.push(error);
    }
}

#[wasm_bindgen]
impl DecayLatchPropagation {
    /// TEME positions, km, flat `[x0, y0, z0, x1, ...]`. `NaN` for a failed epoch.
    #[wasm_bindgen(getter, js_name = positionKm)]
    pub fn position_km(&self) -> Vec<f64> {
        self.positions.clone()
    }

    /// TEME velocities, km/s, flat `[vx0, vy0, vz0, ...]`. `NaN` for a failed epoch.
    #[wasm_bindgen(getter, js_name = velocityKmS)]
    pub fn velocity_km_s(&self) -> Vec<f64> {
        self.velocities.clone()
    }

    /// Number of epochs.
    #[wasm_bindgen(getter, js_name = epochCount)]
    pub fn epoch_count(&self) -> usize {
        self.errors.len()
    }

    /// Why an epoch has no state, `null` for one that has.
    #[wasm_bindgen(
        getter,
        unchecked_return_type = "Array<{ message: string; cause: DecayLatchedErrorCause } | null>"
    )]
    pub fn errors(&self) -> Result<JsValue, JsValue> {
        crate::error::to_plain_js(&self.errors, "the errors of a propagation")
    }
}

/// Topocentric look angles from a batched arc, each a `Float64Array` of length
/// `epochCount`.
#[wasm_bindgen]
pub struct LookAngles {
    azimuth_deg: Vec<f64>,
    elevation_deg: Vec<f64>,
    range_km: Vec<f64>,
}

#[wasm_bindgen]
impl LookAngles {
    /// Azimuth, degrees clockwise from north.
    #[wasm_bindgen(getter, js_name = azimuthDeg)]
    pub fn azimuth_deg(&self) -> Vec<f64> {
        self.azimuth_deg.clone()
    }

    /// Elevation, degrees above the horizon.
    #[wasm_bindgen(getter, js_name = elevationDeg)]
    pub fn elevation_deg(&self) -> Vec<f64> {
        self.elevation_deg.clone()
    }

    /// Slant range, kilometres.
    #[wasm_bindgen(getter, js_name = rangeKm)]
    pub fn range_km(&self) -> Vec<f64> {
        self.range_km.clone()
    }

    /// Number of epochs evaluated.
    #[wasm_bindgen(getter, js_name = epochCount)]
    pub fn epoch_count(&self) -> usize {
        self.azimuth_deg.len()
    }
}

/// Per-epoch topocentric visibility plus the dense pass list over the grid
/// window.
#[wasm_bindgen]
pub struct VisibilitySeries {
    epochs_unix_us: Vec<i64>,
    azimuth_deg: Vec<f64>,
    elevation_deg: Vec<f64>,
    range_km: Vec<f64>,
    visible: Vec<u8>,
    passes: Vec<SatellitePass>,
}

#[wasm_bindgen]
impl VisibilitySeries {
    /// Epoch grid, UTC unix microseconds, as a `BigInt64Array`.
    #[wasm_bindgen(getter, js_name = epochUnixUs)]
    pub fn epoch_unix_us(&self) -> Vec<i64> {
        self.epochs_unix_us.clone()
    }

    /// Azimuth, degrees clockwise from north.
    #[wasm_bindgen(getter, js_name = azimuthDeg)]
    pub fn azimuth_deg(&self) -> Vec<f64> {
        self.azimuth_deg.clone()
    }

    /// Elevation, degrees above the horizon.
    #[wasm_bindgen(getter, js_name = elevationDeg)]
    pub fn elevation_deg(&self) -> Vec<f64> {
        self.elevation_deg.clone()
    }

    /// Slant range, kilometres.
    #[wasm_bindgen(getter, js_name = rangeKm)]
    pub fn range_km(&self) -> Vec<f64> {
        self.range_km.clone()
    }

    /// Visibility mask as a `Uint8Array` (1 where `elevationDeg >=
    /// elevationMaskDeg`, else 0).
    #[wasm_bindgen(getter)]
    pub fn visible(&self) -> Vec<u8> {
        self.visible.clone()
    }

    /// Dense pass-finder results over the epoch-grid window.
    #[wasm_bindgen(getter)]
    pub fn passes(&self) -> Vec<SatellitePass> {
        self.passes.clone()
    }

    /// Number of epochs evaluated.
    #[wasm_bindgen(getter, js_name = epochCount)]
    pub fn epoch_count(&self) -> usize {
        self.epochs_unix_us.len()
    }

    /// Number of passes found over the epoch-grid window.
    #[wasm_bindgen(getter, js_name = passCount)]
    pub fn pass_count(&self) -> usize {
        self.passes.len()
    }
}

/// Sub-satellite ground-track points from a batched [`Tle.groundTrack`] call.
/// Each array is a `Float64Array` of length `epochCount`, aligned to the input
/// epoch grid. WGS84 geodetic: latitude/longitude in degrees, ellipsoidal height
/// in kilometres.
#[wasm_bindgen]
pub struct GroundTrack {
    latitude_deg: Vec<f64>,
    longitude_deg: Vec<f64>,
    altitude_km: Vec<f64>,
}

#[wasm_bindgen]
impl GroundTrack {
    /// Geodetic latitude of the sub-satellite point, degrees north.
    #[wasm_bindgen(getter, js_name = latDeg)]
    pub fn lat_deg(&self) -> Vec<f64> {
        self.latitude_deg.clone()
    }

    /// Geodetic longitude of the sub-satellite point, degrees east in `[-180, 180]`.
    #[wasm_bindgen(getter, js_name = lonDeg)]
    pub fn lon_deg(&self) -> Vec<f64> {
        self.longitude_deg.clone()
    }

    /// Ellipsoidal height above the WGS84 ellipsoid, kilometres.
    #[wasm_bindgen(getter, js_name = altKm)]
    pub fn alt_km(&self) -> Vec<f64> {
        self.altitude_km.clone()
    }

    /// Number of epochs evaluated.
    #[wasm_bindgen(getter, js_name = epochCount)]
    pub fn epoch_count(&self) -> usize {
        self.latitude_deg.len()
    }
}

/// One satellite visible above the elevation mask at a single instant, from
/// [`visibleFromSatellites`].
#[wasm_bindgen]
#[derive(Clone)]
pub struct VisibleSatellite {
    catalog_number: String,
    azimuth_deg: f64,
    elevation_deg: f64,
    range_km: f64,
    position_km: Vec<f64>,
}

impl From<&CoreVisibleSatellite> for VisibleSatellite {
    fn from(v: &CoreVisibleSatellite) -> Self {
        Self {
            catalog_number: v.catalog_number.clone(),
            azimuth_deg: v.azimuth_deg,
            elevation_deg: v.elevation_deg,
            range_km: v.range_km,
            position_km: v.position_km.to_vec(),
        }
    }
}

#[wasm_bindgen]
impl VisibleSatellite {
    /// The caller-supplied identity (the `ids[i]` paired with this satellite):
    /// a NORAD catalog number, a name, or whatever the caller chose.
    #[wasm_bindgen(getter, js_name = catalogNumber)]
    pub fn catalog_number(&self) -> String {
        self.catalog_number.clone()
    }

    /// Topocentric azimuth, degrees clockwise from north.
    #[wasm_bindgen(getter, js_name = azimuthDeg)]
    pub fn azimuth_deg(&self) -> f64 {
        self.azimuth_deg
    }

    /// Topocentric elevation, degrees above the horizon.
    #[wasm_bindgen(getter, js_name = elevationDeg)]
    pub fn elevation_deg(&self) -> f64 {
        self.elevation_deg
    }

    /// Slant range from the ground station, kilometres.
    #[wasm_bindgen(getter, js_name = rangeKm)]
    pub fn range_km(&self) -> f64 {
        self.range_km
    }

    /// TEME position of the satellite at the instant, km, as a length-3
    /// `Float64Array` `[x, y, z]`.
    #[wasm_bindgen(getter, js_name = positionKm)]
    pub fn position_km(&self) -> Vec<f64> {
        self.position_km.clone()
    }
}

/// Satellites visible above `minElevationDeg` from `station` at a single instant,
/// from initialized satellites: the opsmode-preserving constellation snapshot.
///
/// Each `Tle` or `Sgp4Satellite` in `satellites` keeps the opsmode it was constructed
/// with. `ids` supplies the identity
/// out-of-band: `ids[i]` (a catalog number, name, or anything) becomes the
/// `catalogNumber` of `satellites[i]`, so the two arrays must be the same length.
/// The caller frees the satellites.
///
/// `epochUnixUs` is a unix-microsecond UTC `bigint`. The result is filtered by
/// `minElevationDeg` and sorted by elevation descending. Throws an `Error` for a
/// satellite without a state at that time, on an invalid station or elevation
/// threshold, and for `ids` and `satellites` of different length.
/// [`visibleFromSatellitesOutcomes`] keeps the other satellites.
#[wasm_bindgen(js_name = visibleFromSatellites)]
pub fn visible_from_satellites_js(
    #[wasm_bindgen(unchecked_param_type = "readonly Sgp4SatelliteInput[]")] satellites: Vec<
        JsValue,
    >,
    ids: Vec<String>,
    station: &GroundStation,
    epoch_unix_us: js_sys::BigInt,
    min_elevation_deg: f64,
) -> Result<Vec<VisibleSatellite>, JsValue> {
    let epoch_unix_us = crate::error::i64_arg(epoch_unix_us, "epochUnixUs")?;

    let sats = satellites_of(&satellites)?;
    let visible = visible_from_satellites(
        &sats,
        &ids,
        station.inner,
        utc_instant("epochUnixUs", epoch_unix_us)?,
        min_elevation_deg,
    )
    .map_err(pass_error)?;
    Ok(visible.iter().map(VisibleSatellite::from).collect())
}

/// [`visibleFromSatellites`] under a UT1 validity policy: `"strict"` (the
/// default) refuses an epoch outside the UT1 table, `"permissive"` accepts it.
/// Returns `{ value, ut1Degraded }` with `value` the `VisibleSatellite[]`.
#[wasm_bindgen(
    js_name = visibleFromSatellitesWithValidity,
    unchecked_return_type = "Ut1Validated<VisibleSatellite[]>"
)]
pub fn visible_from_satellites_with_validity_js(
    #[wasm_bindgen(unchecked_param_type = "readonly Sgp4SatelliteInput[]")] satellites: Vec<
        JsValue,
    >,
    ids: Vec<String>,
    station: &GroundStation,
    epoch_unix_us: js_sys::BigInt,
    min_elevation_deg: f64,
    ut1: Option<String>,
) -> Result<JsValue, JsValue> {
    let epoch_unix_us = crate::error::i64_arg(epoch_unix_us, "epochUnixUs")?;

    let sats = satellites_of(&satellites)?;
    let validated = visible_from_satellites_with_validity(
        &sats,
        &ids,
        station.inner,
        utc_instant("epochUnixUs", epoch_unix_us)?,
        min_elevation_deg,
        ut1_validity(ut1)?,
    )
    .map_err(pass_error)?;
    validated_object(
        &js_array(validated.value.iter().map(VisibleSatellite::from)),
        validated.degraded,
    )
}

/// One outcome per satellite of [`visibleFromSatellites`], in input order: `value` is
/// null for a satellite below `minElevationDeg`, and `error` says why one has no state.
/// `ut1` is the policy for a time outside the UT1 table, `"strict"` by default. Returns
/// `{ value, ut1Degraded }`.
#[wasm_bindgen(
    js_name = visibleFromSatellitesOutcomes,
    unchecked_return_type = "Ut1Validated<FleetVisibleOutcome[]>"
)]
pub fn visible_from_satellites_outcomes_js(
    #[wasm_bindgen(unchecked_param_type = "readonly Sgp4SatelliteInput[]")] satellites: Vec<
        JsValue,
    >,
    ids: Vec<String>,
    station: &GroundStation,
    epoch_unix_us: js_sys::BigInt,
    min_elevation_deg: f64,
    ut1: Option<String>,
) -> Result<JsValue, JsValue> {
    let sats = satellites_of(&satellites)?;
    visible_outcomes(&sats, &ids, station, epoch_unix_us, min_elevation_deg, ut1)
}

fn visible_outcomes(
    satellites: &[Satellite],
    ids: &[String],
    station: &GroundStation,
    epoch_unix_us: js_sys::BigInt,
    min_elevation_deg: f64,
    ut1: Option<String>,
) -> Result<JsValue, JsValue> {
    let epoch_unix_us = crate::error::i64_arg(epoch_unix_us, "epochUnixUs")?;
    let validated = visible_from_satellites_outcomes(
        satellites,
        ids,
        station.inner,
        utc_instant("epochUnixUs", epoch_unix_us)?,
        min_elevation_deg,
        ut1_validity(ut1)?,
    )
    .map_err(pass_error)?;
    let outcomes = js_sys::Array::new();
    for (index, result) in validated.value.into_iter().enumerate() {
        let (value, error) = match result {
            Ok(Some(visible)) => (VisibleSatellite::from(&visible).into(), JsValue::NULL),
            Ok(None) => (JsValue::NULL, JsValue::NULL),
            Err(error) => (JsValue::NULL, pass_error(error)),
        };
        let outcome = js_sys::Object::new();
        for (key, member) in [
            ("satelliteIndex", JsValue::from_f64(index as f64)),
            ("value", value),
            ("error", error),
        ] {
            js_sys::Reflect::set(&outcome, &JsValue::from_str(key), &member)?;
        }
        outcomes.push(&outcome);
    }
    validated_object(&outcomes, validated.degraded)
}

/// Propagate a fleet of `Tle` and `Sgp4Satellite` satellites over a shared epoch grid
/// in a single call: the batched form of [`Tle.propagate`].
///
/// Element `(i, j)` of the result is `satellites[i]` propagated to
/// `epochsUnixUs[j]`, bit-for-bit identical to `satellites[i].propagate([
/// epochsUnixUs[j] ])` on its own; this is a thin wrapper over the engine's
/// serial batch kernel (the binding never spawns the rayon thread pool, since
/// wasm is single-threaded). Each satellite keeps the opsmode it was constructed
/// with, so a deep-space / opsmode-sensitive object is propagated in its own
/// mode. The caller frees the satellites.
///
/// `epochsUnixUs` is a `BigInt64Array` of unix-microsecond UTC epochs shared by
/// every satellite. The hot case for a constellation animation is a single epoch
/// (`epochCount == 1`), giving one TEME state per satellite, but any epoch count
/// is supported. An empty fleet or empty epoch grid yields empty arrays. Throws
/// an `Error` (naming the satellite index) if a satellite fails to propagate.
#[wasm_bindgen(js_name = propagateBatch)]
pub fn propagate_batch(
    #[wasm_bindgen(unchecked_param_type = "readonly Sgp4SatelliteInput[]")] satellites: Vec<
        JsValue,
    >,
    epochs_unix_us: &[i64],
) -> Result<FleetPropagation, JsValue> {
    let sats = satellites_of(&satellites)?;
    let satellite_count = sats.len();
    let datetimes = instants(epochs_unix_us);
    let epoch_count = datetimes.len();

    let results = propagate_teme_batch_serial(&sats, &datetimes);

    let mut positions = Vec::with_capacity(satellite_count * epoch_count * 3);
    let mut velocities = Vec::with_capacity(satellite_count * epoch_count * 3);
    for (idx, arc) in results.into_iter().enumerate() {
        let predictions = arc.map_err(|e| indexed_sgp4_error(idx, e))?;
        for p in &predictions {
            positions.extend_from_slice(&p.position);
            velocities.extend_from_slice(&p.velocity);
        }
    }

    Ok(FleetPropagation {
        satellite_count,
        epoch_count,
        positions,
        velocities,
    })
}

/// TEME states from a batched fleet SGP4 propagation. Each array is flat
/// row-major with shape `(satelliteCount, epochCount, 3)`: satellite `i`'s arc
/// occupies the contiguous slice `[i * epochCount * 3 .. (i + 1) * epochCount *
/// 3]`, and within it epoch `j` is `[.. j * 3 + 3]`. Satellite `i`'s arc equals
/// the [`TlePropagation`] from `satellites[i].propagate(epochsUnixUs)`.
#[wasm_bindgen]
pub struct FleetPropagation {
    satellite_count: usize,
    epoch_count: usize,
    positions: Vec<f64>,
    velocities: Vec<f64>,
}

impl FleetPropagation {
    /// The states of each satellite, with `NaN` for one that fails.
    fn with_gaps(epoch_count: usize, results: Vec<PropagatedArc>) -> Self {
        let size = results.len() * epoch_count * 3;
        let mut out = Self {
            satellite_count: results.len(),
            epoch_count,
            positions: Vec::with_capacity(size),
            velocities: Vec::with_capacity(size),
        };
        for (index, arc) in results.into_iter().enumerate() {
            for state in arc.iter().flatten() {
                out.positions.extend_from_slice(&state.position);
                out.velocities.extend_from_slice(&state.velocity);
            }
            out.positions
                .resize((index + 1) * epoch_count * 3, f64::NAN);
            out.velocities
                .resize((index + 1) * epoch_count * 3, f64::NAN);
        }
        out
    }
}

type PropagatedArc = Result<Vec<CorePrediction>, sidereon::sgp4::Error>;

fn minutes_since_epoch(minutes: &[f64]) -> Vec<MinutesSinceEpoch> {
    minutes.iter().copied().map(MinutesSinceEpoch).collect()
}

fn propagation_outcomes(results: Vec<PropagatedArc>) -> Result<js_sys::Array, JsValue> {
    results
        .into_iter()
        .enumerate()
        .map(|(index, arc)| {
            let arc = arc.map(|states| TlePropagation::from_states(&states));
            let value = arc.map_err(sgp4_error).and_then(|states| {
                plain_object([
                    (
                        "positionKm",
                        js_sys::Float64Array::from(&states.positions[..]).into(),
                    ),
                    (
                        "velocityKmS",
                        js_sys::Float64Array::from(&states.velocities[..]).into(),
                    ),
                ])
            });
            fleet_outcome(index, value, None)
        })
        .collect()
}

fn plain_object<const N: usize>(members: [(&str, JsValue); N]) -> Result<JsValue, JsValue> {
    let object = js_sys::Object::new();
    for (name, value) in members {
        js_sys::Reflect::set(&object, &JsValue::from_str(name), &value)?;
    }
    Ok(object.into())
}

/// The outcome of one satellite of a fleet. `degraded` is there in the outcomes that have a
/// UT1 mark.
fn fleet_outcome(
    index: usize,
    value: Result<JsValue, JsValue>,
    degraded: Option<Option<sidereon_core::astro::time::DegradeReason>>,
) -> Result<JsValue, JsValue> {
    let (value, error) = match value {
        Ok(value) => (value, JsValue::NULL),
        Err(error) => (JsValue::NULL, error),
    };
    let outcome = plain_object([
        ("satelliteIndex", JsValue::from_f64(index as f64)),
        ("value", value),
        ("error", error),
    ])?;
    if let Some(degraded) = degraded {
        js_sys::Reflect::set(
            &outcome,
            &JsValue::from_str("ut1Degraded"),
            &degraded_js(degraded),
        )?;
    }
    Ok(outcome)
}

#[wasm_bindgen]
impl FleetPropagation {
    /// TEME positions, km, flat row-major `(satelliteCount, epochCount, 3)`,
    /// length `3 * satelliteCount * epochCount`.
    #[wasm_bindgen(getter, js_name = positionKm)]
    pub fn position_km(&self) -> Vec<f64> {
        self.positions.clone()
    }

    /// TEME velocities, km/s, flat row-major `(satelliteCount, epochCount, 3)`,
    /// length `3 * satelliteCount * epochCount`.
    #[wasm_bindgen(getter, js_name = velocityKmS)]
    pub fn velocity_km_s(&self) -> Vec<f64> {
        self.velocities.clone()
    }

    /// Number of satellites in the fleet (the leading axis).
    #[wasm_bindgen(getter, js_name = satelliteCount)]
    pub fn satellite_count(&self) -> usize {
        self.satellite_count
    }

    /// Number of epochs each satellite was propagated to (the second axis).
    #[wasm_bindgen(getter, js_name = epochCount)]
    pub fn epoch_count(&self) -> usize {
        self.epoch_count
    }
}

/// A built-once constellation of already-initialized SGP4 satellites for repeated
/// batch operations.
///
/// Build it once from `Tle` and `Sgp4Satellite` satellites, then call
/// [`Constellation.propagate`] (and `visible` / `lookAngleArcs` / `groundTracks` /
/// `passes`) as often as you like: it has its own copy of the satellites, so that the
/// same `Constellation` drives a live scene across frames with no re-parse. This is the JS form of Elixir's `Sidereon.Constellation`.
///
/// It does no parsing or I/O: TLE text becomes satellites at the interface
/// boundary ([`Tle`] / [`parseTleFile`]); the constellation only batches the core
/// geometry over the satellites it was handed.
#[wasm_bindgen]
pub struct Constellation {
    satellites: Vec<Satellite>,
    ids: Vec<String>,
}

#[wasm_bindgen]
impl Constellation {
    /// Build a constellation from `Tle` and `Sgp4Satellite` satellites. Each keeps the
    /// opsmode it was constructed with. `ids` names them in `visible`, one text for each
    /// satellite; without it the id is the NORAD catalog number, empty for elements that
    /// state none. The input order is the fleet order (the leading axis of every batch
    /// result and the `satelliteIndex` of every pass). The caller frees the satellites.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_param_type = "readonly Sgp4SatelliteInput[]")] satellites: Vec<
            JsValue,
        >,
        ids: Option<Vec<String>>,
    ) -> Result<Constellation, JsValue> {
        let satellites = satellites_of(&satellites)?;
        if let Some(ids) = ids.as_ref().filter(|ids| ids.len() != satellites.len()) {
            return Err(type_error(&format!(
                "ids must have one entry for each of the {} satellites, got {}",
                satellites.len(),
                ids.len()
            )));
        }
        let ids = ids.unwrap_or_else(|| satellites.iter().map(catalog_number_text).collect());
        Ok(Constellation { satellites, ids })
    }

    /// Number of satellites in the constellation (the leading axis of every batch
    /// result).
    #[wasm_bindgen(getter, js_name = satelliteCount)]
    pub fn satellite_count(&self) -> usize {
        self.satellites.len()
    }

    /// The ids of the satellites in fleet order: the NORAD catalog numbers without `ids`.
    #[wasm_bindgen(getter, js_name = catalogNumbers)]
    pub fn catalog_numbers(&self) -> Vec<String> {
        self.ids.clone()
    }

    /// Propagate the whole constellation over a shared epoch grid in one call,
    /// borrowing it (NOT consumed, so the same `Constellation` drives every frame).
    ///
    /// `epochsUnixUs` is a `BigInt64Array` of unix-microsecond UTC epochs shared
    /// by every satellite. Element `(i, j)` of the result is satellite `i`
    /// propagated to epoch `j`, bit-for-bit identical to the per-satellite
    /// [`Tle.propagate`] path. A satellite that fails to propagate yields `NaN`
    /// for all of its epochs, keeping the result index-aligned (mirroring Elixir's
    /// `propagate_all`, which surfaces per-satellite outcomes rather than failing
    /// the whole batch). An empty constellation or empty epoch grid yields empty
    /// arrays.
    #[wasm_bindgen]
    pub fn propagate(&self, epochs_unix_us: &[i64]) -> FleetPropagation {
        let results = propagate_teme_batch_serial(&self.satellites, &instants(epochs_unix_us));
        FleetPropagation::with_gaps(epochs_unix_us.len(), results)
    }

    /// One outcome per satellite of `propagate`, with the error of one that fails.
    #[wasm_bindgen(js_name = propagateOutcomes, unchecked_return_type = "FleetPropagationOutcome[]")]
    pub fn propagate_outcomes(&self, epochs_unix_us: &[i64]) -> Result<js_sys::Array, JsValue> {
        propagation_outcomes(propagate_teme_batch_serial(
            &self.satellites,
            &instants(epochs_unix_us),
        ))
    }

    /// As `propagate`, to minutes since the epoch of the elements of each satellite.
    #[wasm_bindgen(js_name = propagateMinutes)]
    pub fn propagate_minutes(&self, minutes: &[f64]) -> FleetPropagation {
        FleetPropagation::with_gaps(
            minutes.len(),
            propagate_minutes_batch(&self.satellites, &minutes_since_epoch(minutes)),
        )
    }

    /// One outcome per satellite of `propagateMinutes`.
    #[wasm_bindgen(
        js_name = propagateMinutesOutcomes,
        unchecked_return_type = "FleetPropagationOutcome[]"
    )]
    pub fn propagate_minutes_outcomes(&self, minutes: &[f64]) -> Result<js_sys::Array, JsValue> {
        propagation_outcomes(propagate_minutes_batch(
            &self.satellites,
            &minutes_since_epoch(minutes),
        ))
    }

    /// Satellites above `minElevationDeg` from `station` at a single epoch, each
    /// with its catalog number and topocentric az/el/range, sorted by elevation
    /// (highest first). The constellation form of `visibleFromSatellites`. Throws for a satellite without a state at
    /// that time, which `visibleOutcomes` reports beside the others, and on an invalid
    /// station or elevation threshold.
    #[wasm_bindgen]
    pub fn visible(
        &self,
        station: &GroundStation,
        epoch_unix_us: js_sys::BigInt,
        min_elevation_deg: f64,
    ) -> Result<Vec<VisibleSatellite>, JsValue> {
        let epoch_unix_us = crate::error::i64_arg(epoch_unix_us, "epochUnixUs")?;

        let visible = visible_from_satellites(
            &self.satellites,
            &self.ids,
            station.inner,
            utc_instant("epochUnixUs", epoch_unix_us)?,
            min_elevation_deg,
        )
        .map_err(pass_error)?;
        Ok(visible.iter().map(VisibleSatellite::from).collect())
    }

    /// One outcome per satellite of `visible`, as `visibleFromSatellitesOutcomes` gives
    /// it, in fleet order.
    #[wasm_bindgen(
        js_name = visibleOutcomes,
        unchecked_return_type = "Ut1Validated<FleetVisibleOutcome[]>"
    )]
    pub fn visible_outcomes(
        &self,
        station: &GroundStation,
        epoch_unix_us: js_sys::BigInt,
        min_elevation_deg: f64,
        ut1: Option<String>,
    ) -> Result<JsValue, JsValue> {
        visible_outcomes(
            &self.satellites,
            &self.ids,
            station,
            epoch_unix_us,
            min_elevation_deg,
            ut1,
        )
    }

    /// Topocentric az/el/range arcs from `station` for every satellite over a
    /// shared epoch grid, in fleet order (element `i` is satellite `i`'s arc). A
    /// satellite that fails to propagate yields an empty arc, so the result stays
    /// index-aligned with the constellation. The batched form of [`Tle.lookAngles`].
    #[wasm_bindgen(js_name = lookAngleArcs)]
    pub fn look_angle_arcs(
        &self,
        station: &GroundStation,
        epochs_unix_us: &[i64],
    ) -> Result<Vec<LookAngles>, JsValue> {
        let datetimes = utc_instants("epochsUnixUs", epochs_unix_us)?;
        let results = look_angle_batch_serial(&self.satellites, station.inner, &datetimes);
        Ok(results
            .into_iter()
            .map(|arc| match arc {
                Ok(looks) => LookAngles {
                    azimuth_deg: looks.iter().map(|l| l.azimuth_deg).collect(),
                    elevation_deg: looks.iter().map(|l| l.elevation_deg).collect(),
                    range_km: looks.iter().map(|l| l.range_km).collect(),
                },
                Err(_) => LookAngles {
                    azimuth_deg: Vec::new(),
                    elevation_deg: Vec::new(),
                    range_km: Vec::new(),
                },
            })
            .collect())
    }

    /// Per-satellite detailed outcomes for `lookAngleArcs`. Each result has
    /// `satelliteIndex`, `value` (the angle arrays or `null`), and `error` (the
    /// complete typed core error or `null`). The legacy method keeps its
    /// index-aligned empty-arc placeholders.
    #[wasm_bindgen(js_name = lookAngleArcOutcomes, unchecked_return_type = "FleetLookAngleOutcome[]")]
    pub fn look_angle_arc_outcomes(
        &self,
        station: &GroundStation,
        epochs_unix_us: &[i64],
    ) -> Result<js_sys::Array, JsValue> {
        let datetimes = utc_instants("epochsUnixUs", epochs_unix_us)?;
        let outcomes = js_sys::Array::new();
        for (satellite_index, result) in
            look_angle_batch_serial(&self.satellites, station.inner, &datetimes)
                .into_iter()
                .enumerate()
        {
            let outcome = js_sys::Object::new();
            js_sys::Reflect::set(
                &outcome,
                &JsValue::from_str("satelliteIndex"),
                &JsValue::from_f64(satellite_index as f64),
            )?;
            match result {
                Ok(looks) => {
                    let value = js_sys::Object::new();
                    let azimuth = js_sys::Float64Array::from(
                        looks
                            .iter()
                            .map(|l| l.azimuth_deg)
                            .collect::<Vec<_>>()
                            .as_slice(),
                    );
                    let elevation = js_sys::Float64Array::from(
                        looks
                            .iter()
                            .map(|l| l.elevation_deg)
                            .collect::<Vec<_>>()
                            .as_slice(),
                    );
                    let range = js_sys::Float64Array::from(
                        looks
                            .iter()
                            .map(|l| l.range_km)
                            .collect::<Vec<_>>()
                            .as_slice(),
                    );
                    js_sys::Reflect::set(
                        &value,
                        &JsValue::from_str("azimuthDeg"),
                        &azimuth.into(),
                    )?;
                    js_sys::Reflect::set(
                        &value,
                        &JsValue::from_str("elevationDeg"),
                        &elevation.into(),
                    )?;
                    js_sys::Reflect::set(&value, &JsValue::from_str("rangeKm"), &range.into())?;
                    js_sys::Reflect::set(&outcome, &JsValue::from_str("value"), &value)?;
                    js_sys::Reflect::set(&outcome, &JsValue::from_str("error"), &JsValue::NULL)?;
                }
                Err(error) => {
                    js_sys::Reflect::set(&outcome, &JsValue::from_str("value"), &JsValue::NULL)?;
                    js_sys::Reflect::set(
                        &outcome,
                        &JsValue::from_str("error"),
                        &look_angle_error(error),
                    )?;
                }
            }
            outcomes.push(&outcome);
        }
        Ok(outcomes)
    }

    /// `lookAngleArcOutcomes` under a UT1 validity policy, `"strict"` or `"permissive"`. Each
    /// outcome has `ut1Degraded`.
    #[wasm_bindgen(
        js_name = lookAngleArcOutcomesWithValidity,
        unchecked_return_type = "FleetLookAngleValidatedOutcome[]"
    )]
    pub fn look_angle_arc_outcomes_with_validity(
        &self,
        station: &GroundStation,
        epochs_unix_us: &[i64],
        ut1: Option<String>,
    ) -> Result<js_sys::Array, JsValue> {
        look_angle_validated_outcomes_array(look_angle_batch_serial_with_validity(
            &self.satellites,
            station.inner,
            &utc_instants("epochsUnixUs", epochs_unix_us)?,
            ut1_validity(ut1)?,
        ))
    }

    /// Sub-satellite WGS84 ground tracks for every satellite over a shared epoch
    /// grid, in fleet order (element `i` is satellite `i`'s track), each reduced
    /// TEME->GCRS->ITRS->geodetic by the engine's validated transforms. A satellite
    /// that fails yields an empty track, keeping the result index-aligned. The
    /// batched form of [`Tle.groundTrack`].
    #[wasm_bindgen(js_name = groundTracks)]
    pub fn ground_tracks(&self, epochs_unix_us: &[i64]) -> Result<Vec<GroundTrack>, JsValue> {
        let datetimes = utc_instants("epochsUnixUs", epochs_unix_us)?;
        let results = ground_track_batch_serial(&self.satellites, &datetimes);
        Ok(results
            .into_iter()
            .map(|track| match track {
                Ok(points) => GroundTrack {
                    latitude_deg: points.iter().map(|g| g.lat_rad.to_degrees()).collect(),
                    longitude_deg: points.iter().map(|g| g.lon_rad.to_degrees()).collect(),
                    altitude_km: points.iter().map(|g| g.height_m / 1000.0).collect(),
                },
                Err(_) => GroundTrack {
                    latitude_deg: Vec::new(),
                    longitude_deg: Vec::new(),
                    altitude_km: Vec::new(),
                },
            })
            .collect())
    }

    /// Per-satellite detailed outcomes for `groundTracks`, retaining every
    /// indexed look-angle/frame/SGP4 failure while preserving the legacy empty
    /// track rows.
    #[wasm_bindgen(js_name = groundTrackOutcomes, unchecked_return_type = "FleetGroundTrackOutcome[]")]
    pub fn ground_track_outcomes(&self, epochs_unix_us: &[i64]) -> Result<js_sys::Array, JsValue> {
        ground_track_batch_serial(
            &self.satellites,
            &utc_instants("epochsUnixUs", epochs_unix_us)?,
        )
        .into_iter()
        .enumerate()
        .map(|(index, points)| {
            let value = points.map_err(look_angle_error);
            fleet_outcome(
                index,
                value.and_then(|points| ground_track_value(&points)),
                None,
            )
        })
        .collect()
    }

    /// `groundTrackOutcomes` under a UT1 validity policy, `"strict"` or `"permissive"`. Each
    /// outcome has `ut1Degraded`.
    #[wasm_bindgen(
        js_name = groundTrackOutcomesWithValidity,
        unchecked_return_type = "FleetGroundTrackValidatedOutcome[]"
    )]
    pub fn ground_track_outcomes_with_validity(
        &self,
        epochs_unix_us: &[i64],
        ut1: Option<String>,
    ) -> Result<js_sys::Array, JsValue> {
        ground_track_batch_serial_with_validity(
            &self.satellites,
            &utc_instants("epochsUnixUs", epochs_unix_us)?,
            ut1_validity(ut1)?,
        )
        .into_iter()
        .enumerate()
        .map(|(index, track)| {
            let degraded = track.as_ref().map_or(None, |track| track.degraded);
            let value = track
                .map_err(look_angle_error)
                .and_then(|track| ground_track_value(&track.value));
            fleet_outcome(index, value, Some(degraded))
        })
        .collect()
    }

    /// Passes over `station` within `[startUnixUs, endUnixUs)` for every satellite,
    /// flattened across the constellation: each [`FleetPass`] carries the
    /// `satelliteIndex` (fleet-order) it belongs to. `elevationMaskDeg` defaults to
    /// 0, `stepSeconds` to 4320, `timeToleranceS` to 0, with the limits of
    /// [`Tle.findPasses`]. Throws a `RangeError` on a non-positive step or an end
    /// before the start, and an `Error` that names the satellite if the search of one
    /// fails: `detail.cause` has its `satelliteIndex` and, as `cause`, what
    /// `passOutcomes` gives for it. `passOutcomes` keeps the passes of the others.
    #[wasm_bindgen]
    pub fn passes(
        &self,
        station: &GroundStation,
        start_unix_us: js_sys::BigInt,
        end_unix_us: js_sys::BigInt,
        elevation_mask_deg: Option<f64>,
        step_seconds: Option<f64>,
        time_tolerance_s: Option<f64>,
    ) -> Result<Vec<FleetPass>, JsValue> {
        let start_unix_us = crate::error::i64_arg(start_unix_us, "startUnixUs")?;
        let end_unix_us = crate::error::i64_arg(end_unix_us, "endUnixUs")?;

        let options = pass_options(elevation_mask_deg, step_seconds, time_tolerance_s)?;
        let (start, end) = pass_window(start_unix_us, end_unix_us)?;

        let mut out = Vec::new();
        for (index, satellite) in self.satellites.iter().enumerate() {
            let passes = find_passes_for_satellite(satellite, station.inner, start, end, options)
                .map_err(|error| indexed_pass_error(index, error))?;
            for pass in &passes {
                out.push(FleetPass {
                    satellite_index: index as u32,
                    pass: SatellitePass::from(pass),
                });
            }
        }
        Ok(out)
    }

    /// Per-satellite detailed outcomes for `passes`. Each row keeps its fleet
    /// index and either the satellite's pass list (possibly empty) or the full
    /// typed `PassError`, with which `passes` as a whole fails.
    #[wasm_bindgen(js_name = passOutcomes, unchecked_return_type = "FleetPassOutcome[]")]
    pub fn pass_outcomes(
        &self,
        station: &GroundStation,
        start_unix_us: js_sys::BigInt,
        end_unix_us: js_sys::BigInt,
        elevation_mask_deg: Option<f64>,
        step_seconds: Option<f64>,
        time_tolerance_s: Option<f64>,
    ) -> Result<js_sys::Array, JsValue> {
        let start_unix_us = crate::error::i64_arg(start_unix_us, "startUnixUs")?;
        let end_unix_us = crate::error::i64_arg(end_unix_us, "endUnixUs")?;

        let options = pass_options(elevation_mask_deg, step_seconds, time_tolerance_s)?;
        let (start, end) = pass_window(start_unix_us, end_unix_us)?;
        let outcomes = js_sys::Array::new();
        for (satellite_index, satellite) in self.satellites.iter().enumerate() {
            let outcome = js_sys::Object::new();
            js_sys::Reflect::set(
                &outcome,
                &JsValue::from_str("satelliteIndex"),
                &JsValue::from_f64(satellite_index as f64),
            )?;
            match find_passes_for_satellite(satellite, station.inner, start, end, options) {
                Ok(passes) => {
                    let rows = js_sys::Array::new();
                    for pass in &passes {
                        let row = js_sys::Object::new();
                        js_sys::Reflect::set(
                            &row,
                            &JsValue::from_str("aosUnixUs"),
                            &js_sys::BigInt::from(pass.aos.unix_microseconds()).into(),
                        )?;
                        js_sys::Reflect::set(
                            &row,
                            &JsValue::from_str("losUnixUs"),
                            &js_sys::BigInt::from(pass.los.unix_microseconds()).into(),
                        )?;
                        js_sys::Reflect::set(
                            &row,
                            &JsValue::from_str("maxElevationDeg"),
                            &JsValue::from_f64(pass.max_elevation_deg),
                        )?;
                        js_sys::Reflect::set(
                            &row,
                            &JsValue::from_str("culminationUnixUs"),
                            &js_sys::BigInt::from(pass.culmination.unix_microseconds()).into(),
                        )?;
                        rows.push(&row);
                    }
                    js_sys::Reflect::set(&outcome, &JsValue::from_str("value"), &rows)?;
                    js_sys::Reflect::set(&outcome, &JsValue::from_str("error"), &JsValue::NULL)?;
                }
                Err(error) => {
                    js_sys::Reflect::set(&outcome, &JsValue::from_str("value"), &JsValue::NULL)?;
                    js_sys::Reflect::set(
                        &outcome,
                        &JsValue::from_str("error"),
                        &pass_error(error),
                    )?;
                }
            }
            outcomes.push(&outcome);
        }
        Ok(outcomes)
    }

    /// Full-precision passes over `station` within `[startUnixUs, endUnixUs)` for
    /// every satellite, flattened across the constellation. Throws a `RangeError` on
    /// an end before the start, and an `Error` that names the satellite if the search
    /// of one fails: `detail.cause` has its `satelliteIndex` and, as `cause`, what
    /// `exactPassOutcomes` gives for it. `exactPassOutcomes` keeps the passes of the
    /// others.
    #[wasm_bindgen(js_name = exactPasses)]
    pub fn exact_passes(
        &self,
        station: &GroundStation,
        #[wasm_bindgen(unchecked_param_type = "bigint")] start_unix_us: JsValue,
        #[wasm_bindgen(unchecked_param_type = "bigint")] end_unix_us: JsValue,
        elevation_mask_deg: Option<f64>,
        step_seconds: Option<f64>,
        time_tolerance_s: Option<f64>,
    ) -> Result<Vec<FleetExactPass>, JsValue> {
        let start_unix_us = i64_bigint(start_unix_us, "startUnixUs")?;
        let end_unix_us = i64_bigint(end_unix_us, "endUnixUs")?;
        let options = pass_options(elevation_mask_deg, step_seconds, time_tolerance_s)?;
        let (start, end) = pass_window(start_unix_us, end_unix_us)?;
        let mut out = Vec::new();
        for (index, satellite) in self.satellites.iter().enumerate() {
            let passes =
                find_exact_passes_for_satellite(satellite, station.inner, start, end, options)
                    .map_err(|error| indexed_pass_error(index, error))?;
            for pass in passes {
                out.push(FleetExactPass {
                    satellite_index: index as u32,
                    pass: ExactSatellitePass::from(pass),
                });
            }
        }
        Ok(out)
    }

    /// Per-satellite detailed outcomes for [`exactPasses`].
    #[wasm_bindgen(
        js_name = exactPassOutcomes,
        unchecked_return_type = "FleetExactPassOutcome[]"
    )]
    pub fn exact_pass_outcomes(
        &self,
        station: &GroundStation,
        #[wasm_bindgen(unchecked_param_type = "bigint")] start_unix_us: JsValue,
        #[wasm_bindgen(unchecked_param_type = "bigint")] end_unix_us: JsValue,
        elevation_mask_deg: Option<f64>,
        step_seconds: Option<f64>,
        time_tolerance_s: Option<f64>,
    ) -> Result<js_sys::Array, JsValue> {
        let start_unix_us = i64_bigint(start_unix_us, "startUnixUs")?;
        let end_unix_us = i64_bigint(end_unix_us, "endUnixUs")?;
        let options = pass_options(elevation_mask_deg, step_seconds, time_tolerance_s)?;
        let (start, end) = pass_window(start_unix_us, end_unix_us)?;
        let outcomes = js_sys::Array::new();
        for (satellite_index, satellite) in self.satellites.iter().enumerate() {
            let outcome = js_sys::Object::new();
            js_sys::Reflect::set(
                &outcome,
                &JsValue::from_str("satelliteIndex"),
                &JsValue::from_f64(satellite_index as f64),
            )?;
            match find_exact_passes_for_satellite(satellite, station.inner, start, end, options) {
                Ok(passes) => {
                    js_sys::Reflect::set(
                        &outcome,
                        &JsValue::from_str("value"),
                        &js_array(passes.into_iter().map(ExactSatellitePass::from)),
                    )?;
                    js_sys::Reflect::set(&outcome, &JsValue::from_str("error"), &JsValue::NULL)?;
                }
                Err(error) => {
                    js_sys::Reflect::set(&outcome, &JsValue::from_str("value"), &JsValue::NULL)?;
                    js_sys::Reflect::set(
                        &outcome,
                        &JsValue::from_str("error"),
                        &pass_error(error),
                    )?;
                }
            }
            outcomes.push(&outcome);
        }
        Ok(outcomes)
    }

    /// Per-satellite detailed outcomes for [`exactPasses`] under an explicit UT1
    /// validity policy (`"strict"` or `"permissive"`).
    #[wasm_bindgen(
        js_name = exactPassOutcomesWithValidity,
        unchecked_return_type = "FleetExactPassValidatedOutcome[]"
    )]
    #[allow(clippy::too_many_arguments)]
    pub fn exact_pass_outcomes_with_validity(
        &self,
        station: &GroundStation,
        #[wasm_bindgen(unchecked_param_type = "bigint")] start_unix_us: JsValue,
        #[wasm_bindgen(unchecked_param_type = "bigint")] end_unix_us: JsValue,
        elevation_mask_deg: Option<f64>,
        step_seconds: Option<f64>,
        time_tolerance_s: Option<f64>,
        ut1: Option<String>,
    ) -> Result<js_sys::Array, JsValue> {
        let start_unix_us = i64_bigint(start_unix_us, "startUnixUs")?;
        let end_unix_us = i64_bigint(end_unix_us, "endUnixUs")?;
        let options = pass_options(elevation_mask_deg, step_seconds, time_tolerance_s)?;
        let (start, end) = pass_window(start_unix_us, end_unix_us)?;
        let mode = ut1_validity(ut1)?;
        let outcomes = js_sys::Array::new();
        for (satellite_index, satellite) in self.satellites.iter().enumerate() {
            let outcome = js_sys::Object::new();
            js_sys::Reflect::set(
                &outcome,
                &JsValue::from_str("satelliteIndex"),
                &JsValue::from_f64(satellite_index as f64),
            )?;
            match find_exact_passes_for_satellite_with_validity(
                satellite,
                station.inner,
                start,
                end,
                options,
                mode,
            ) {
                Ok(validated) => {
                    js_sys::Reflect::set(
                        &outcome,
                        &JsValue::from_str("value"),
                        &js_array(validated.value.into_iter().map(ExactSatellitePass::from)),
                    )?;
                    js_sys::Reflect::set(
                        &outcome,
                        &JsValue::from_str("ut1Degraded"),
                        &degraded_js(validated.degraded),
                    )?;
                    js_sys::Reflect::set(&outcome, &JsValue::from_str("error"), &JsValue::NULL)?;
                }
                Err(error) => {
                    js_sys::Reflect::set(&outcome, &JsValue::from_str("value"), &JsValue::NULL)?;
                    js_sys::Reflect::set(
                        &outcome,
                        &JsValue::from_str("ut1Degraded"),
                        &JsValue::NULL,
                    )?;
                    js_sys::Reflect::set(
                        &outcome,
                        &JsValue::from_str("error"),
                        &pass_error(error),
                    )?;
                }
            }
            outcomes.push(&outcome);
        }
        Ok(outcomes)
    }

    /// Topocentric look-angle arcs from `station` for every satellite over a
    /// shared array of full-precision [`ClockInstant`]s.
    #[wasm_bindgen(js_name = lookAngleArcsAtInstants)]
    pub fn look_angle_arcs_at_instants(
        &self,
        station: &GroundStation,
        instants: Vec<ClockInstant>,
    ) -> Result<Vec<LookAngles>, JsValue> {
        let core_instants: Vec<_> = instants.into_iter().map(|i| i.0).collect();
        let results =
            look_angle_batch_at_instants_serial(&self.satellites, station.inner, &core_instants);
        Ok(results
            .into_iter()
            .map(|arc| match arc {
                Ok(looks) => look_angles_js(&looks),
                Err(_) => LookAngles {
                    azimuth_deg: Vec::new(),
                    elevation_deg: Vec::new(),
                    range_km: Vec::new(),
                },
            })
            .collect())
    }

    /// Per-satellite detailed outcomes for [`lookAngleArcsAtInstants`].
    #[wasm_bindgen(
        js_name = lookAngleArcOutcomesAtInstants,
        unchecked_return_type = "FleetLookAngleOutcome[]"
    )]
    pub fn look_angle_arc_outcomes_at_instants(
        &self,
        station: &GroundStation,
        instants: Vec<ClockInstant>,
    ) -> Result<js_sys::Array, JsValue> {
        let core_instants: Vec<_> = instants.into_iter().map(|i| i.0).collect();
        look_angle_outcomes_array(look_angle_batch_at_instants_serial(
            &self.satellites,
            station.inner,
            &core_instants,
        ))
    }

    /// Per-satellite detailed outcomes for [`lookAngleArcsAtInstants`] under a
    /// UT1 validity policy (`"strict"` or `"permissive"`).
    #[wasm_bindgen(
        js_name = lookAngleArcOutcomesAtInstantsWithValidity,
        unchecked_return_type = "FleetLookAngleValidatedOutcome[]"
    )]
    pub fn look_angle_arc_outcomes_at_instants_with_validity(
        &self,
        station: &GroundStation,
        instants: Vec<ClockInstant>,
        ut1: Option<String>,
    ) -> Result<js_sys::Array, JsValue> {
        let core_instants: Vec<_> = instants.into_iter().map(|i| i.0).collect();
        let mode = ut1_validity(ut1)?;
        look_angle_validated_outcomes_array(look_angle_batch_at_instants_serial_with_validity(
            &self.satellites,
            station.inner,
            &core_instants,
            mode,
        ))
    }
}

fn look_angle_outcomes_array(
    results: Vec<Result<Vec<CoreLookAngle>, sidereon::passes::LookAngleError>>,
) -> Result<js_sys::Array, JsValue> {
    let outcomes = js_sys::Array::new();
    for (satellite_index, result) in results.into_iter().enumerate() {
        let outcome = js_sys::Object::new();
        js_sys::Reflect::set(
            &outcome,
            &JsValue::from_str("satelliteIndex"),
            &JsValue::from_f64(satellite_index as f64),
        )?;
        match result {
            Ok(looks) => {
                js_sys::Reflect::set(
                    &outcome,
                    &JsValue::from_str("value"),
                    &look_angle_arc_value(&looks)?,
                )?;
                js_sys::Reflect::set(&outcome, &JsValue::from_str("error"), &JsValue::NULL)?;
            }
            Err(error) => {
                js_sys::Reflect::set(&outcome, &JsValue::from_str("value"), &JsValue::NULL)?;
                js_sys::Reflect::set(
                    &outcome,
                    &JsValue::from_str("error"),
                    &look_angle_error(error),
                )?;
            }
        }
        outcomes.push(&outcome);
    }
    Ok(outcomes)
}

fn look_angle_validated_outcomes_array(
    results: Vec<
        Result<
            sidereon_core::astro::time::Validated<Vec<CoreLookAngle>>,
            sidereon::passes::LookAngleError,
        >,
    >,
) -> Result<js_sys::Array, JsValue> {
    let outcomes = js_sys::Array::new();
    for (satellite_index, result) in results.into_iter().enumerate() {
        let outcome = js_sys::Object::new();
        js_sys::Reflect::set(
            &outcome,
            &JsValue::from_str("satelliteIndex"),
            &JsValue::from_f64(satellite_index as f64),
        )?;
        match result {
            Ok(validated) => {
                js_sys::Reflect::set(
                    &outcome,
                    &JsValue::from_str("value"),
                    &look_angle_arc_value(&validated.value)?,
                )?;
                js_sys::Reflect::set(
                    &outcome,
                    &JsValue::from_str("ut1Degraded"),
                    &degraded_js(validated.degraded),
                )?;
                js_sys::Reflect::set(&outcome, &JsValue::from_str("error"), &JsValue::NULL)?;
            }
            Err(error) => {
                js_sys::Reflect::set(&outcome, &JsValue::from_str("value"), &JsValue::NULL)?;
                js_sys::Reflect::set(&outcome, &JsValue::from_str("ut1Degraded"), &JsValue::NULL)?;
                js_sys::Reflect::set(
                    &outcome,
                    &JsValue::from_str("error"),
                    &look_angle_error(error),
                )?;
            }
        }
        outcomes.push(&outcome);
    }
    Ok(outcomes)
}

/// One full-precision pass in a [`Constellation.exactPasses`] result.
#[wasm_bindgen]
pub struct FleetExactPass {
    satellite_index: u32,
    pass: ExactSatellitePass,
}

#[wasm_bindgen]
impl FleetExactPass {
    /// Fleet-order index of the satellite this pass belongs to.
    #[wasm_bindgen(getter, js_name = satelliteIndex)]
    pub fn satellite_index(&self) -> u32 {
        self.satellite_index
    }

    /// Acquisition of signal as a full-precision [`ClockInstant`].
    #[wasm_bindgen(getter)]
    pub fn aos(&self) -> ClockInstant {
        self.pass.aos()
    }

    /// Loss of signal as a full-precision [`ClockInstant`].
    #[wasm_bindgen(getter)]
    pub fn los(&self) -> ClockInstant {
        self.pass.los()
    }

    /// Culmination instant as a full-precision [`ClockInstant`].
    #[wasm_bindgen(getter)]
    pub fn culmination(&self) -> ClockInstant {
        self.pass.culmination()
    }

    /// Peak elevation during the pass, degrees.
    #[wasm_bindgen(getter, js_name = maxElevationDeg)]
    pub fn max_elevation_deg(&self) -> f64 {
        self.pass.max_elevation_deg()
    }

    /// Project this pass's event instants onto microsecond UTC timestamps.
    #[wasm_bindgen(js_name = toUtcPass)]
    pub fn to_utc_pass(&self) -> Option<SatellitePass> {
        self.pass.to_utc_pass()
    }
}

fn parse_element_set_list(
    elements_list: JsValue,
) -> Result<Vec<sidereon_core::astro::sgp4::ElementSet>, JsValue> {
    use wasm_bindgen::JsCast;
    if !js_sys::Array::is_array(&elements_list) {
        return Err(type_error(
            "elementsList must be an array of ElementSet objects",
        ));
    }
    let array = elements_list.unchecked_ref::<js_sys::Array>();
    let mut out = Vec::with_capacity(array.length() as usize);
    for i in 0..array.length() {
        out.push(crate::tca::parse_element_set(
            array.get(i),
            &format!("elementsList[{i}]"),
        )?);
    }
    Ok(out)
}

/// Find full-precision satellite passes from an `ElementSet` object.
/// A search takes at most `1e8` sampling steps, a century at one step a minute.
/// Without a positive `timeToleranceS`, dips below the mask and passes of at most
/// 0.5 s can be missed; with one, those between two samples, which a smaller
/// `stepSeconds` finds.
#[wasm_bindgen(js_name = findExactPasses)]
#[allow(clippy::too_many_arguments)]
pub fn find_exact_passes(
    #[wasm_bindgen(unchecked_param_type = "ElementSet")] elements: JsValue,
    station: &GroundStation,
    #[wasm_bindgen(unchecked_param_type = "bigint")] start_unix_us: JsValue,
    #[wasm_bindgen(unchecked_param_type = "bigint")] end_unix_us: JsValue,
    elevation_mask_deg: Option<f64>,
    step_seconds: Option<f64>,
    time_tolerance_s: Option<f64>,
    ops_mode_label: Option<String>,
) -> Result<Vec<ExactSatellitePass>, JsValue> {
    let elements = crate::tca::parse_element_set(elements, "elements")?;
    let start_unix_us = i64_bigint(start_unix_us, "startUnixUs")?;
    let end_unix_us = i64_bigint(end_unix_us, "endUnixUs")?;
    let options = pass_options(elevation_mask_deg, step_seconds, time_tolerance_s)?;
    let mode = ops_mode(ops_mode_label)?;
    let (start, end) = pass_window(start_unix_us, end_unix_us)?;
    let passes =
        find_exact_passes_with_opsmode(&elements, station.inner, start, end, options, mode)
            .map_err(pass_error)?;
    Ok(passes.into_iter().map(ExactSatellitePass::from).collect())
}

/// [`findExactPasses`] under an explicit UT1 validity policy (`"strict"` or `"permissive"`).
/// A search takes at most `1e8` sampling steps, a century at one step a minute.
/// Without a positive `timeToleranceS`, dips below the mask and passes of at most
/// 0.5 s can be missed; with one, those between two samples, which a smaller
/// `stepSeconds` finds.
#[wasm_bindgen(
    js_name = findExactPassesWithValidity,
    unchecked_return_type = "Ut1Validated<ExactSatellitePass[]>"
)]
#[allow(clippy::too_many_arguments)]
pub fn find_exact_passes_with_validity_js(
    #[wasm_bindgen(unchecked_param_type = "ElementSet")] elements: JsValue,
    station: &GroundStation,
    #[wasm_bindgen(unchecked_param_type = "bigint")] start_unix_us: JsValue,
    #[wasm_bindgen(unchecked_param_type = "bigint")] end_unix_us: JsValue,
    elevation_mask_deg: Option<f64>,
    step_seconds: Option<f64>,
    time_tolerance_s: Option<f64>,
    ops_mode_label: Option<String>,
    ut1: Option<String>,
) -> Result<JsValue, JsValue> {
    let elements = crate::tca::parse_element_set(elements, "elements")?;
    let start_unix_us = i64_bigint(start_unix_us, "startUnixUs")?;
    let end_unix_us = i64_bigint(end_unix_us, "endUnixUs")?;
    let options = pass_options(elevation_mask_deg, step_seconds, time_tolerance_s)?;
    let mode = ops_mode(ops_mode_label)?;
    let (start, end) = pass_window(start_unix_us, end_unix_us)?;
    let validated = find_exact_passes_with_validity(
        &elements,
        station.inner,
        start,
        end,
        options,
        mode,
        ut1_validity(ut1)?,
    )
    .map_err(pass_error)?;
    validated_object(
        &js_array(validated.value.into_iter().map(ExactSatellitePass::from)),
        validated.degraded,
    )
}

/// Find full-precision satellite passes for a batch of `ElementSet` objects, serially.
/// A search takes at most `1e8` sampling steps, a century at one step a minute.
/// Without a positive `timeToleranceS`, dips below the mask and passes of at most
/// 0.5 s can be missed; with one, those between two samples, which a smaller
/// `stepSeconds` finds.
#[wasm_bindgen(
    js_name = findExactPassesBatch,
    unchecked_return_type = "FleetExactPassOutcome[]"
)]
#[allow(clippy::too_many_arguments)]
pub fn find_exact_passes_batch(
    #[wasm_bindgen(unchecked_param_type = "ElementSet[]")] elements_list: JsValue,
    station: &GroundStation,
    #[wasm_bindgen(unchecked_param_type = "bigint")] start_unix_us: JsValue,
    #[wasm_bindgen(unchecked_param_type = "bigint")] end_unix_us: JsValue,
    elevation_mask_deg: Option<f64>,
    step_seconds: Option<f64>,
    time_tolerance_s: Option<f64>,
    ops_mode_label: Option<String>,
) -> Result<js_sys::Array, JsValue> {
    let elements = parse_element_set_list(elements_list)?;
    let start_unix_us = i64_bigint(start_unix_us, "startUnixUs")?;
    let end_unix_us = i64_bigint(end_unix_us, "endUnixUs")?;
    let options = pass_options(elevation_mask_deg, step_seconds, time_tolerance_s)?;
    let mode = ops_mode(ops_mode_label)?;
    let (start, end) = pass_window(start_unix_us, end_unix_us)?;
    let results = find_exact_passes_batch_serial_with_opsmode(
        &elements,
        station.inner,
        start,
        end,
        options,
        mode,
    );
    let outcomes = js_sys::Array::new();
    for (satellite_index, result) in results.into_iter().enumerate() {
        let outcome = js_sys::Object::new();
        js_sys::Reflect::set(
            &outcome,
            &JsValue::from_str("satelliteIndex"),
            &JsValue::from_f64(satellite_index as f64),
        )?;
        match result {
            Ok(passes) => {
                js_sys::Reflect::set(
                    &outcome,
                    &JsValue::from_str("value"),
                    &js_array(passes.into_iter().map(ExactSatellitePass::from)),
                )?;
                js_sys::Reflect::set(&outcome, &JsValue::from_str("error"), &JsValue::NULL)?;
            }
            Err(error) => {
                js_sys::Reflect::set(&outcome, &JsValue::from_str("value"), &JsValue::NULL)?;
                js_sys::Reflect::set(&outcome, &JsValue::from_str("error"), &pass_error(error))?;
            }
        }
        outcomes.push(&outcome);
    }
    Ok(outcomes)
}

/// [`findExactPassesBatch`] under an explicit UT1 validity policy (`"strict"` or `"permissive"`).
/// A search takes at most `1e8` sampling steps, a century at one step a minute.
/// Without a positive `timeToleranceS`, dips below the mask and passes of at most
/// 0.5 s can be missed; with one, those between two samples, which a smaller
/// `stepSeconds` finds.
#[wasm_bindgen(
    js_name = findExactPassesBatchWithValidity,
    unchecked_return_type = "FleetExactPassValidatedOutcome[]"
)]
#[allow(clippy::too_many_arguments)]
pub fn find_exact_passes_batch_with_validity(
    #[wasm_bindgen(unchecked_param_type = "ElementSet[]")] elements_list: JsValue,
    station: &GroundStation,
    #[wasm_bindgen(unchecked_param_type = "bigint")] start_unix_us: JsValue,
    #[wasm_bindgen(unchecked_param_type = "bigint")] end_unix_us: JsValue,
    elevation_mask_deg: Option<f64>,
    step_seconds: Option<f64>,
    time_tolerance_s: Option<f64>,
    ops_mode_label: Option<String>,
    ut1: Option<String>,
) -> Result<js_sys::Array, JsValue> {
    let elements = parse_element_set_list(elements_list)?;
    let start_unix_us = i64_bigint(start_unix_us, "startUnixUs")?;
    let end_unix_us = i64_bigint(end_unix_us, "endUnixUs")?;
    let options = pass_options(elevation_mask_deg, step_seconds, time_tolerance_s)?;
    let mode = ops_mode(ops_mode_label)?;
    let (start, end) = pass_window(start_unix_us, end_unix_us)?;
    let results = find_exact_passes_batch_serial_with_validity(
        &elements,
        station.inner,
        start,
        end,
        options,
        mode,
        ut1_validity(ut1)?,
    );
    let outcomes = js_sys::Array::new();
    for (satellite_index, result) in results.into_iter().enumerate() {
        let outcome = js_sys::Object::new();
        js_sys::Reflect::set(
            &outcome,
            &JsValue::from_str("satelliteIndex"),
            &JsValue::from_f64(satellite_index as f64),
        )?;
        match result {
            Ok(validated) => {
                js_sys::Reflect::set(
                    &outcome,
                    &JsValue::from_str("value"),
                    &js_array(validated.value.into_iter().map(ExactSatellitePass::from)),
                )?;
                js_sys::Reflect::set(
                    &outcome,
                    &JsValue::from_str("ut1Degraded"),
                    &degraded_js(validated.degraded),
                )?;
                js_sys::Reflect::set(&outcome, &JsValue::from_str("error"), &JsValue::NULL)?;
            }
            Err(error) => {
                js_sys::Reflect::set(&outcome, &JsValue::from_str("value"), &JsValue::NULL)?;
                js_sys::Reflect::set(&outcome, &JsValue::from_str("ut1Degraded"), &JsValue::NULL)?;
                js_sys::Reflect::set(&outcome, &JsValue::from_str("error"), &pass_error(error))?;
            }
        }
        outcomes.push(&outcome);
    }
    Ok(outcomes)
}

/// Topocentric look angle from `station` to an `ElementSet` at a full-precision
/// [`ClockInstant`] (using improved SGP4 mode).
#[wasm_bindgen(js_name = lookAngleAtInstant)]
pub fn look_angle_at_instant_js(
    #[wasm_bindgen(unchecked_param_type = "ElementSet")] elements: JsValue,
    station: &GroundStation,
    instant: &ClockInstant,
) -> Result<LookAngle, JsValue> {
    let elements = crate::tca::parse_element_set(elements, "elements")?;
    let look = core_look_angle_at_instant(&elements, station.inner, instant.0)
        .map_err(look_angle_error)?;
    Ok(LookAngle::from(look))
}

/// [`lookAngleAtInstant`] under an explicit UT1 validity policy (`"strict"` or `"permissive"`).
#[wasm_bindgen(
    js_name = lookAngleAtInstantWithValidity,
    unchecked_return_type = "Ut1Validated<LookAngle>"
)]
pub fn look_angle_at_instant_with_validity_js(
    #[wasm_bindgen(unchecked_param_type = "ElementSet")] elements: JsValue,
    station: &GroundStation,
    instant: &ClockInstant,
    ut1: Option<String>,
) -> Result<JsValue, JsValue> {
    let elements = crate::tca::parse_element_set(elements, "elements")?;
    let validated = core_look_angle_at_instant_with_validity(
        &elements,
        station.inner,
        instant.0,
        ut1_validity(ut1)?,
    )
    .map_err(look_angle_error)?;
    validated_object(
        &JsValue::from(LookAngle::from(validated.value)),
        validated.degraded,
    )
}

/// Topocentric look-angle arcs for a fleet of [`Tle`] satellites over a shared
/// array of full-precision [`ClockInstant`]s, serially.
#[wasm_bindgen(
    js_name = lookAngleBatchAtInstants,
    unchecked_return_type = "FleetLookAngleOutcome[]"
)]
pub fn look_angle_batch_at_instants_js(
    #[wasm_bindgen(unchecked_param_type = "readonly Sgp4SatelliteInput[]")] satellites: Vec<
        JsValue,
    >,
    station: &GroundStation,
    instants: Vec<ClockInstant>,
) -> Result<js_sys::Array, JsValue> {
    let sats = satellites_of(&satellites)?;
    let core_instants: Vec<_> = instants.into_iter().map(|i| i.0).collect();
    look_angle_outcomes_array(look_angle_batch_at_instants_serial(
        &sats,
        station.inner,
        &core_instants,
    ))
}

/// [`lookAngleBatchAtInstants`] under an explicit UT1 validity policy (`"strict"` or `"permissive"`).
#[wasm_bindgen(
    js_name = lookAngleBatchAtInstantsWithValidity,
    unchecked_return_type = "FleetLookAngleValidatedOutcome[]"
)]
pub fn look_angle_batch_at_instants_with_validity_js(
    #[wasm_bindgen(unchecked_param_type = "readonly Sgp4SatelliteInput[]")] satellites: Vec<
        JsValue,
    >,
    station: &GroundStation,
    instants: Vec<ClockInstant>,
    ut1: Option<String>,
) -> Result<js_sys::Array, JsValue> {
    let sats = satellites_of(&satellites)?;
    let core_instants: Vec<_> = instants.into_iter().map(|i| i.0).collect();
    let mode = ut1_validity(ut1)?;
    look_angle_validated_outcomes_array(look_angle_batch_at_instants_serial_with_validity(
        &sats,
        station.inner,
        &core_instants,
        mode,
    ))
}

/// One pass in a [`Constellation.passes`] result: the pass geometry plus the
/// fleet-order `satelliteIndex` of the satellite it belongs to (map that index to
/// your own per-satellite metadata).
#[wasm_bindgen]
pub struct FleetPass {
    satellite_index: u32,
    pass: SatellitePass,
}

#[wasm_bindgen]
impl FleetPass {
    /// Fleet-order index of the satellite this pass belongs to.
    #[wasm_bindgen(getter, js_name = satelliteIndex)]
    pub fn satellite_index(&self) -> u32 {
        self.satellite_index
    }

    /// AOS (acquisition of signal), unix microseconds.
    #[wasm_bindgen(getter, js_name = aosUnixUs)]
    pub fn aos_unix_us(&self) -> i64 {
        self.pass.aos_unix_us()
    }

    /// LOS (loss of signal), unix microseconds.
    #[wasm_bindgen(getter, js_name = losUnixUs)]
    pub fn los_unix_us(&self) -> i64 {
        self.pass.los_unix_us()
    }

    /// Culmination (peak elevation) time, unix microseconds.
    #[wasm_bindgen(getter, js_name = culminationUnixUs)]
    pub fn culmination_unix_us(&self) -> i64 {
        self.pass.culmination_unix_us()
    }

    /// Peak elevation during the pass, degrees.
    #[wasm_bindgen(getter, js_name = maxElevationDeg)]
    pub fn max_elevation_deg(&self) -> f64 {
        self.pass.max_elevation_deg()
    }
}

#[cfg(test)]
mod drift_tests {
    //! The pass-finder defaults track the core `PassFinderOptions::default()`
    //! rather than literals duplicated in this binding.
    use super::*;

    #[test]
    fn pass_options_defaults_track_core() {
        let got = pass_options(None, None, None).expect("default pass options are valid");
        let core = PassFinderOptions::default();
        assert_eq!(got.elevation_mask_deg, core.elevation_mask_deg);
        assert_eq!(got.coarse_step_seconds, core.coarse_step_seconds);
        assert_eq!(got.time_tolerance_seconds, core.time_tolerance_seconds);
    }
}

#[wasm_bindgen(typescript_custom_section)]
const FLEET_OUTCOME_TYPES: &'static str = r#"
export type FleetSgp4ErrorCause =
    | { kind: "invalidInput"; field: string; inputKind: string; reason: string }
    | { kind: "nonFiniteOutput"; field: string }
    | { kind: "invalidTle"; message: string }
    | { kind: "sgp4"; code: number }
    | { kind: "resonanceStepBudget"; budget: string };
export type FleetLookAngleErrorCause =
    | { kind: "invalidInput"; field: string; reason: string }
    | { kind: "init" | "propagate"; message: string; cause: FleetSgp4ErrorCause }
    | {
          kind: "frameTransform";
          message: string;
          cause:
              | { kind: "invalidInput"; field: string; reason: string }
              | { kind: "ut1OutsideCoverage"; reason: "beforeCoverage" | "afterCoverage" };
      };
export type FleetPropagationError = Error & { detail: Sgp4ErrorDetail };
export type FleetLookAngleError = Error & {
    detail: { family: "lookAngle"; cause: FleetLookAngleErrorCause };
};
export type FleetPassErrorCause =
    /** sgp4Code is the error code with which SGP4 refused the elements, such as 6 for a decay. */
    | { kind: "invalidInput"; field: string; reason: string; sgp4Code?: number }
    | { kind: "ut1OutsideCoverage"; reason: "beforeCoverage" | "afterCoverage" };
export type FleetPassError = Error & {
    detail: { family: "pass"; cause: FleetPassErrorCause };
};
export type FleetLookAngleArcValue = {
    azimuthDeg: Float64Array;
    elevationDeg: Float64Array;
    rangeKm: Float64Array;
};
export type FleetGroundTrackValue = {
    latitudeDeg: Float64Array;
    longitudeDeg: Float64Array;
    altitudeKm: Float64Array;
};
export type FleetPassOutcomeValue = {
    aosUnixUs: bigint;
    losUnixUs: bigint;
    maxElevationDeg: number;
    culminationUnixUs: bigint;
};
export type FleetLookAngleOutcome = {
    satelliteIndex: number;
    value: FleetLookAngleArcValue | null;
    error: FleetLookAngleError | null;
};
export type FleetGroundTrackOutcome = {
    satelliteIndex: number;
    value: FleetGroundTrackValue | null;
    error: FleetLookAngleError | null;
};
export type FleetGroundTrackValidatedOutcome = {
    satelliteIndex: number;
    value: FleetGroundTrackValue | null;
    ut1Degraded: "beforeCoverage" | "afterCoverage" | null;
    error: FleetLookAngleError | null;
};
export type FleetPropagationOutcome = {
    satelliteIndex: number;
    /** TEME states, km and km/s, flat with three numbers for each epoch. */
    value: { positionKm: Float64Array; velocityKmS: Float64Array } | null;
    error: FleetPropagationError | null;
};
export type FleetVisibleOutcome = {
    satelliteIndex: number;
    /** Null for a satellite below the elevation and for one with an error. */
    value: VisibleSatellite | null;
    error: FleetPassError | null;
};
export type FleetPassOutcome = {
    satelliteIndex: number;
    value: FleetPassOutcomeValue[] | null;
    error: FleetPassError | null;
};
export type FleetExactPassOutcome = {
    satelliteIndex: number;
    value: ExactSatellitePass[] | null;
    error: FleetPassError | null;
};
export type FleetExactPassValidatedOutcome = {
    satelliteIndex: number;
    value: ExactSatellitePass[] | null;
    ut1Degraded: "beforeCoverage" | "afterCoverage" | null;
    error: FleetPassError | null;
};
export type FleetLookAngleValidatedOutcome = {
    satelliteIndex: number;
    value: FleetLookAngleArcValue | null;
    ut1Degraded: "beforeCoverage" | "afterCoverage" | null;
    error: FleetLookAngleError | null;
};
"#;
