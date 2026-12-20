//! SEM (`.al3`) and YUMA (`.alm`) GNSS almanac parsing, writing, construction,
//! week-rollover resolution, health decoding, and Keplerian state evaluation.
//!
//! Thin wrapper over `sidereon_core::gnss_almanac`. All parsing, serialization,
//! health bit decoding, rollover resolution, and `alm2pos` orbit/clock math
//! reside in the core crate.

use std::str::FromStr;

use serde::{Deserialize, Serialize};
use serde_json::json;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

use sidereon_core::astro::time::model::{Instant as CoreInstant, TimeScale as CoreTimeScale};
use sidereon_core::gnss_almanac::{
    resolve_week_rollover as core_resolve_week_rollover, AlmanacError as CoreAlmanacError,
    AlmanacFormat as CoreAlmanacFormat, AlmanacHealth as CoreAlmanacHealth,
    AlmanacParseOptions as CoreAlmanacParseOptions, AlmanacRecord as CoreAlmanacRecord,
    AlmanacState as CoreAlmanacState, AlmanacWriteOptions as CoreAlmanacWriteOptions,
    GnssAlmanac as CoreGnssAlmanac, GpsAlmanacHealth as CoreGpsAlmanacHealth,
    QzssAlmanacHealth as CoreQzssAlmanacHealth, SEMICIRCLE_TO_RAD,
    SEM_NOMINAL_INCLINATION_SEMICIRCLES,
};
use sidereon_core::GnssSatelliteId;

use crate::error::{
    enum_arg, index_arg, range_error, reject_unknown_keys, to_plain_js, type_error, typed_error,
    u16_arg, u32_arg, u8_arg,
};
use crate::gnss::GnssSystem;
use crate::label::upper_snake_variant;
use crate::marshal::carry_split_jd;
use crate::precise_samples::{instant_from_js, instant_to_js, InstantJs, InstantRepresentationJs};
use crate::spp::parse_gnss_system;

/// Microseconds from the Unix epoch (1970-01-01T00:00:00Z) to J2000 (2000-01-01T12:00:00Z).
const J2000_UNIX_MICROS: i128 = 946_728_000_000_000;

#[wasm_bindgen(typescript_custom_section)]
const TS_GNSS_ALMANAC: &str = r#"
export interface UtcCivilInstantInput {
  year: number;
  month: number;
  day: number;
  hour?: number | null;
  minute?: number | null;
  second?: number | null;
}

export type ScaleInstantInput = Sp3SampleInstant | UtcCivilInstantInput | Instant;

export type GnssSystemLike = GnssSystem | string;

export interface AlmanacParseOptions {
  defaultSystem?: GnssSystemLike | null;
  autoDetectQzssPrns?: boolean | null;
  rolloverModulus?: number | null;
}

export interface AlmanacWriteOptions {
  weekModulo1024?: boolean | null;
}

export interface GpsAlmanacHealth {
  raw: number;
  navDataHealth: number;
  signalHealth: number;
  allOk: boolean;
  satelliteAbsent: boolean;
}

export interface QzssAlmanacHealth {
  raw: number;
  l1caHealthy: boolean;
  l2cHealthy: boolean;
  l5Healthy: boolean;
  l1cHealthy: boolean;
  l1cbHealthy: boolean;
  anySignalHealthy: boolean;
}

export interface AlmanacRecordFields {
  prn?: number | null;
  svn?: number | null;
  ura?: number | null;
  health?: number | null;
  satelliteConfig?: number | null;
  rawWeek?: number | null;
  eccentricity?: number | null;
  inclinationRad?: number | null;
  omegaDotRadS?: number | null;
  sqrtAMSqrt?: number | null;
  omega0Rad?: number | null;
  argumentOfPerigeeRad?: number | null;
  meanAnomalyRad?: number | null;
  af0S?: number | null;
  af1SS?: number | null;
}

export interface AlmanacRecordObject {
  satellite: string;
  prn: number;
  svn: number | null;
  ura: number | null;
  health: number;
  satelliteConfig: number | null;
  week: number;
  rawWeek: number;
  toaS: number;
  eccentricity: number;
  inclinationRad: number;
  omegaDotRadS: number;
  sqrtAMSqrt: number;
  omega0Rad: number;
  argumentOfPerigeeRad: number;
  meanAnomalyRad: number;
  af0S: number;
  af1SS: number;
}

export interface AlmanacRecordInput {
  satellite: string;
  week: number;
  toaS: number;
  prn?: number | null;
  svn?: number | null;
  ura?: number | null;
  health?: number | null;
  satelliteConfig?: number | null;
  rawWeek?: number | null;
  eccentricity?: number | null;
  inclinationRad?: number | null;
  omegaDotRadS?: number | null;
  sqrtAMSqrt?: number | null;
  omega0Rad?: number | null;
  argumentOfPerigeeRad?: number | null;
  meanAnomalyRad?: number | null;
  af0S?: number | null;
  af1SS?: number | null;
}

export interface AlmanacState {
  positionEcefM: [number, number, number];
  clockBiasS: number;
  tkS: number;
}

export type AlmanacErrorDetail =
  | { kind: "EMPTY_INPUT" }
  | { kind: "INVALID_UTF8" }
  | { kind: "MALFORMED_LINE"; line: number; reason: string }
  | { kind: "MISSING_FIELD"; record: number; field: string }
  | { kind: "MALFORMED_FIELD"; line: number; field: string; reason: string; cause: NmeaFieldError }
  | { kind: "RECORD_COUNT_MISMATCH"; declared: number; actual: number }
  | { kind: "UNSUPPORTED_PRN"; prn: number; system: string }
  | { kind: "INVALID_REFERENCE_TIME"; reason: string }
  | { kind: "INVALID_ORBIT"; field: string; reason: string }
  | { kind: "KEPLER_DID_NOT_CONVERGE"; satellite: string }
  | { kind: "INVALID_SEM_WRITE"; reason: string }
  | { kind: string };
"#;

/// IS-GPS-200 semi-circle to radian conversion factor (`pi` per IS-GPS-200 Table 20-IV).
#[wasm_bindgen(js_name = semicircleToRad)]
pub fn semicircle_to_rad() -> f64 {
    SEMICIRCLE_TO_RAD
}

/// Nominal inclination offset in SEM almanac files (semi-circles; `0.3`).
#[wasm_bindgen(js_name = semNominalInclinationSemicircles)]
pub fn sem_nominal_inclination_semicircles() -> f64 {
    SEM_NOMINAL_INCLINATION_SEMICIRCLES
}

/// Source format of a parsed or constructed GNSS almanac.
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum AlmanacFormat {
    /// USCG NAVCEN SEM (`.al3`) format.
    Sem,
    /// YUMA (`.alm`) format.
    Yuma,
}

impl From<CoreAlmanacFormat> for AlmanacFormat {
    fn from(value: CoreAlmanacFormat) -> Self {
        match value {
            CoreAlmanacFormat::Sem => Self::Sem,
            CoreAlmanacFormat::Yuma => Self::Yuma,
            _ => Self::Yuma,
        }
    }
}

impl From<AlmanacFormat> for CoreAlmanacFormat {
    fn from(value: AlmanacFormat) -> Self {
        match value {
            AlmanacFormat::Sem => Self::Sem,
            AlmanacFormat::Yuma => Self::Yuma,
        }
    }
}

const ALMANAC_FORMATS: &[CoreAlmanacFormat] = &[CoreAlmanacFormat::Sem, CoreAlmanacFormat::Yuma];

fn parse_almanac_format(format: f64) -> Result<CoreAlmanacFormat, JsValue> {
    enum_arg(format, "format", "AlmanacFormat", ALMANAC_FORMATS)
}

/// Stable string label for an [`AlmanacFormat`] value.
#[wasm_bindgen(js_name = almanacFormatLabel)]
pub fn almanac_format_label(
    #[wasm_bindgen(unchecked_param_type = "AlmanacFormat")] format: f64,
) -> Result<String, JsValue> {
    Ok(match parse_almanac_format(format)? {
        CoreAlmanacFormat::Sem => "sem",
        CoreAlmanacFormat::Yuma => "yuma",
        _ => "yuma",
    }
    .to_owned())
}

/// High-level health classification for an almanac satellite record.
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum AlmanacHealth {
    /// All navigation data and signal components are healthy (`health == 0`).
    Healthy,
    /// Some signal components are healthy while others are unavailable.
    PartiallyHealthy,
    /// The satellite is unhealthy, out of service, or absent.
    Unhealthy,
}

impl From<CoreAlmanacHealth> for AlmanacHealth {
    fn from(value: CoreAlmanacHealth) -> Self {
        match value {
            CoreAlmanacHealth::Healthy => Self::Healthy,
            CoreAlmanacHealth::PartiallyHealthy => Self::PartiallyHealthy,
            CoreAlmanacHealth::Unhealthy => Self::Unhealthy,
            _ => Self::Unhealthy,
        }
    }
}

/// Stable string label for an [`AlmanacHealth`] value.
#[wasm_bindgen(js_name = almanacHealthLabel)]
pub fn almanac_health_label(
    #[wasm_bindgen(unchecked_param_type = "AlmanacHealth")] health: f64,
) -> Result<String, JsValue> {
    let health = enum_arg(
        health,
        "health",
        "AlmanacHealth",
        &[
            AlmanacHealth::Healthy,
            AlmanacHealth::PartiallyHealthy,
            AlmanacHealth::Unhealthy,
        ],
    )?;
    Ok(match health {
        AlmanacHealth::Healthy => "healthy",
        AlmanacHealth::PartiallyHealthy => "partiallyHealthy",
        AlmanacHealth::Unhealthy => "unhealthy",
    }
    .to_owned())
}

fn almanac_error_detail(error: &CoreAlmanacError) -> serde_json::Value {
    match error {
        CoreAlmanacError::EmptyInput => json!({ "kind": "EMPTY_INPUT" }),
        CoreAlmanacError::InvalidUtf8 => json!({ "kind": "INVALID_UTF8" }),
        CoreAlmanacError::MalformedLine { line, reason } => json!({
            "kind": "MALFORMED_LINE",
            "line": line,
            "reason": reason,
        }),
        CoreAlmanacError::MissingField { record, field } => json!({
            "kind": "MISSING_FIELD",
            "record": record,
            "field": field,
        }),
        CoreAlmanacError::MalformedField { line, error } => json!({
            "kind": "MALFORMED_FIELD",
            "line": line,
            "field": error.field(),
            "reason": error.reason(),
            "cause": crate::nmea::field_error_js(error),
        }),
        CoreAlmanacError::RecordCountMismatch { declared, actual } => json!({
            "kind": "RECORD_COUNT_MISMATCH",
            "declared": declared,
            "actual": actual,
        }),
        CoreAlmanacError::UnsupportedPrn { prn, system } => json!({
            "kind": "UNSUPPORTED_PRN",
            "prn": prn,
            "system": system.as_str(),
        }),
        CoreAlmanacError::InvalidReferenceTime { reason } => json!({
            "kind": "INVALID_REFERENCE_TIME",
            "reason": reason,
        }),
        CoreAlmanacError::InvalidOrbit { field, reason } => json!({
            "kind": "INVALID_ORBIT",
            "field": field,
            "reason": reason,
        }),
        CoreAlmanacError::KeplerDidNotConverge { satellite } => json!({
            "kind": "KEPLER_DID_NOT_CONVERGE",
            "satellite": satellite.to_string(),
        }),
        CoreAlmanacError::InvalidSemWrite { reason } => json!({
            "kind": "INVALID_SEM_WRITE",
            "reason": reason,
        }),
        other => json!({ "kind": upper_snake_variant(other) }),
    }
}

pub(crate) fn almanac_error(error: CoreAlmanacError) -> JsValue {
    let detail = almanac_error_detail(&error);
    typed_error("AlmanacError", &error.to_string(), detail)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UtcCivilInput {
    year: f64,
    month: f64,
    day: f64,
    #[serde(default)]
    hour: Option<f64>,
    #[serde(default)]
    minute: Option<f64>,
    #[serde(default)]
    second: Option<f64>,
}

/// Parse a scale-tagged instant from an `Instant` handle, a `Sp3SampleInstant`
/// plain object (`{ scale, representation }`), or a UTC civil object
/// (`{ year, month, day, hour?, minute?, second? }`).
pub(crate) fn parse_scale_instant(value: JsValue, field: &str) -> Result<CoreInstant, JsValue> {
    if !value.is_object() || value.is_null() {
        return Err(type_error(&format!(
            "{field} must be an Instant, a scale-tagged instant object, or a UTC civil date object"
        )));
    }
    if let Ok(ptr) = js_sys::Reflect::get(&value, &JsValue::from_str("__wbg_ptr")) {
        if let Some(raw_ptr) = ptr.as_f64() {
            if raw_ptr == 0.0 {
                return Err(type_error(&format!("{field} handle has been freed")));
            }
            let unix_micros = js_sys::Reflect::get(&value, &JsValue::from_str("unixMicros"))
                .map_err(|_| type_error(&format!("{field} must be a valid Instant handle")))?;
            if !unix_micros.is_bigint() {
                return Err(type_error(&format!(
                    "{field} wasm handle is not an Instant"
                )));
            }
            let us: i64 = serde_wasm_bindgen::from_value(unix_micros)
                .map_err(|_| range_error(&format!("{field}.unixMicros exceeds i64 range")))?;
            let nanos = (i128::from(us) - J2000_UNIX_MICROS)
                .checked_mul(1_000)
                .ok_or_else(|| range_error(&format!("{field} overflows Instant nanoseconds")))?;
            return Ok(CoreInstant::from_nanos(CoreTimeScale::Utc, nanos));
        }
    }

    let has_scale = js_sys::Reflect::has(&value, &JsValue::from_str("scale")).unwrap_or(false);
    if has_scale {
        reject_unknown_keys(&value, field, &["scale", "representation"])?;
        let repr = js_sys::Reflect::get(&value, &JsValue::from_str("representation"))?;
        if !repr.is_object() || repr.is_null() {
            return Err(type_error(&format!(
                "{field}.representation must be an object"
            )));
        }
        let kind = js_sys::Reflect::get(&repr, &JsValue::from_str("kind"))?
            .as_string()
            .ok_or_else(|| {
                type_error(&format!(
                    "{field}.representation.kind must be \"julianDate\" or \"nanos\""
                ))
            })?;
        match kind.as_str() {
            "julianDate" => reject_unknown_keys(
                &repr,
                &format!("{field}.representation"),
                &["kind", "jdWhole", "fraction"],
            )?,
            "nanos" => reject_unknown_keys(
                &repr,
                &format!("{field}.representation"),
                &["kind", "nanos"],
            )?,
            other => {
                return Err(type_error(&format!(
                    "unknown {field}.representation.kind {other:?}: expected \"julianDate\" or \"nanos\""
                )));
            }
        }
        let mut instant: InstantJs = serde_wasm_bindgen::from_value(value)
            .map_err(|e| type_error(&format!("invalid {field}: {e}")))?;
        if let InstantRepresentationJs::JulianDate { jd_whole, fraction } =
            &mut instant.representation
        {
            let carried = carry_split_jd(*jd_whole, *fraction);
            *jd_whole = carried.jd_whole;
            *fraction = carried.fraction;
        }
        return instant_from_js(instant);
    }

    let has_year = js_sys::Reflect::has(&value, &JsValue::from_str("year")).unwrap_or(false);
    if has_year {
        reject_unknown_keys(
            &value,
            field,
            &["year", "month", "day", "hour", "minute", "second"],
        )?;
        let civil: UtcCivilInput = serde_wasm_bindgen::from_value(value)
            .map_err(|e| type_error(&format!("invalid {field}: {e}")))?;
        let year = crate::error::i32_arg(civil.year, "year")?;
        let month = crate::error::i32_arg(civil.month, "month")?;
        let day = crate::error::i32_arg(civil.day, "day")?;
        let hour = civil
            .hour
            .map(|v| crate::error::i32_arg(v, "hour"))
            .transpose()?
            .unwrap_or(0);
        let minute = civil
            .minute
            .map(|v| crate::error::i32_arg(v, "minute"))
            .transpose()?
            .unwrap_or(0);
        let second = civil.second.unwrap_or(0.0);
        return CoreInstant::from_utc_civil(year, month, day, hour, minute, second)
            .map_err(crate::tropo::time_model_error);
    }

    Err(type_error(&format!(
        "{field} must be an Instant, {{ scale, representation }}, or {{ year, month, day }}"
    )))
}

#[derive(Deserialize)]
#[serde(untagged)]
enum GnssSystemInput {
    Enum(f64),
    Label(String),
}

fn parse_gnss_system_like(value: GnssSystemInput) -> Result<sidereon_core::GnssSystem, JsValue> {
    match value {
        GnssSystemInput::Enum(num) => match index_arg(num, "defaultSystem")? {
            0 => Ok(sidereon_core::GnssSystem::Gps),
            1 => Ok(sidereon_core::GnssSystem::Glonass),
            2 => Ok(sidereon_core::GnssSystem::Galileo),
            3 => Ok(sidereon_core::GnssSystem::BeiDou),
            4 => Ok(sidereon_core::GnssSystem::Qzss),
            5 => Ok(sidereon_core::GnssSystem::Navic),
            6 => Ok(sidereon_core::GnssSystem::Sbas),
            _ => Err(range_error("defaultSystem must be a GnssSystem value")),
        },
        GnssSystemInput::Label(label) => parse_gnss_system(&label),
    }
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct AlmanacParseOptionsInput {
    default_system: Option<GnssSystemInput>,
    auto_detect_qzss_prns: Option<bool>,
    rollover_modulus: Option<f64>,
}

fn parse_almanac_parse_options(value: JsValue) -> Result<CoreAlmanacParseOptions, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(CoreAlmanacParseOptions::default());
    }
    reject_unknown_keys(
        &value,
        "AlmanacParseOptions",
        &["defaultSystem", "autoDetectQzssPrns", "rolloverModulus"],
    )?;
    let input: AlmanacParseOptionsInput = serde_wasm_bindgen::from_value(value)
        .map_err(|e| type_error(&format!("invalid AlmanacParseOptions: {e}")))?;
    let mut opts = CoreAlmanacParseOptions::default();
    if let Some(sys) = input.default_system {
        opts = opts.with_default_system(parse_gnss_system_like(sys)?);
    }
    if let Some(auto_qzss) = input.auto_detect_qzss_prns {
        opts = opts.with_auto_detect_qzss_prns(auto_qzss);
    }
    if let Some(modulus) = input.rollover_modulus {
        opts = opts.with_rollover_modulus(u32_arg(modulus, "rolloverModulus")?);
    }
    Ok(opts)
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct AlmanacWriteOptionsInput {
    week_modulo_1024: Option<bool>,
}

fn parse_almanac_write_options(value: JsValue) -> Result<CoreAlmanacWriteOptions, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(CoreAlmanacWriteOptions::default());
    }
    reject_unknown_keys(&value, "AlmanacWriteOptions", &["weekModulo1024"])?;
    let input: AlmanacWriteOptionsInput = serde_wasm_bindgen::from_value(value)
        .map_err(|e| type_error(&format!("invalid AlmanacWriteOptions: {e}")))?;
    let mut opts = CoreAlmanacWriteOptions::default();
    if let Some(modulo) = input.week_modulo_1024 {
        opts = opts.with_week_modulo_1024(modulo);
    }
    Ok(opts)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GpsAlmanacHealthJs {
    raw: u8,
    nav_data_health: u8,
    signal_health: u8,
    all_ok: bool,
    satellite_absent: bool,
}

impl From<CoreGpsAlmanacHealth> for GpsAlmanacHealthJs {
    fn from(h: CoreGpsAlmanacHealth) -> Self {
        Self {
            raw: h.raw,
            nav_data_health: h.nav_data_health,
            signal_health: h.signal_health,
            all_ok: h.all_ok,
            satellite_absent: h.satellite_absent,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct QzssAlmanacHealthJs {
    raw: u8,
    l1ca_healthy: bool,
    l2c_healthy: bool,
    l5_healthy: bool,
    l1c_healthy: bool,
    l1cb_healthy: bool,
    any_signal_healthy: bool,
}

impl From<CoreQzssAlmanacHealth> for QzssAlmanacHealthJs {
    fn from(h: CoreQzssAlmanacHealth) -> Self {
        Self {
            raw: h.raw,
            l1ca_healthy: h.l1ca_healthy,
            l2c_healthy: h.l2c_healthy,
            l5_healthy: h.l5_healthy,
            l1c_healthy: h.l1c_healthy,
            l1cb_healthy: h.l1cb_healthy,
            any_signal_healthy: h.any_signal_healthy(),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AlmanacStateJs {
    position_ecef_m: [f64; 3],
    clock_bias_s: f64,
    tk_s: f64,
}

impl From<CoreAlmanacState> for AlmanacStateJs {
    fn from(s: CoreAlmanacState) -> Self {
        Self {
            position_ecef_m: s.position_ecef_m.as_array(),
            clock_bias_s: s.clock_bias_s,
            tk_s: s.tk_s,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AlmanacRecordObjectJs {
    satellite: String,
    prn: u16,
    svn: Option<u16>,
    ura: Option<u8>,
    health: u8,
    satellite_config: Option<u8>,
    week: u32,
    raw_week: u32,
    toa_s: f64,
    eccentricity: f64,
    inclination_rad: f64,
    omega_dot_rad_s: f64,
    sqrt_a_m_sqrt: f64,
    omega0_rad: f64,
    argument_of_perigee_rad: f64,
    mean_anomaly_rad: f64,
    af0_s: f64,
    af1_s_s: f64,
}

impl From<&CoreAlmanacRecord> for AlmanacRecordObjectJs {
    fn from(r: &CoreAlmanacRecord) -> Self {
        Self {
            satellite: r.satellite.to_string(),
            prn: r.prn,
            svn: r.svn,
            ura: r.ura,
            health: r.health,
            satellite_config: r.satellite_config,
            week: r.week,
            raw_week: r.raw_week,
            toa_s: r.toa_s,
            eccentricity: r.eccentricity,
            inclination_rad: r.inclination_rad,
            omega_dot_rad_s: r.omega_dot_rad_s,
            sqrt_a_m_sqrt: r.sqrt_a_m_sqrt,
            omega0_rad: r.omega0_rad,
            argument_of_perigee_rad: r.argument_of_perigee_rad,
            mean_anomaly_rad: r.mean_anomaly_rad,
            af0_s: r.af0_s,
            af1_s_s: r.af1_s_s,
        }
    }
}

const ALMANAC_RECORD_FIELD_KEYS: &[&str] = &[
    "prn",
    "svn",
    "ura",
    "health",
    "satelliteConfig",
    "rawWeek",
    "eccentricity",
    "inclinationRad",
    "omegaDotRadS",
    "sqrtAMSqrt",
    "omega0Rad",
    "argumentOfPerigeeRad",
    "meanAnomalyRad",
    "af0S",
    "af1SS",
];

const ALMANAC_RECORD_INPUT_KEYS: &[&str] = &[
    "satellite",
    "week",
    "toaS",
    "prn",
    "svn",
    "ura",
    "health",
    "satelliteConfig",
    "rawWeek",
    "eccentricity",
    "inclinationRad",
    "omegaDotRadS",
    "sqrtAMSqrt",
    "omega0Rad",
    "argumentOfPerigeeRad",
    "meanAnomalyRad",
    "af0S",
    "af1SS",
];

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct AlmanacRecordFieldsInput {
    prn: Option<f64>,
    svn: Option<f64>,
    ura: Option<f64>,
    health: Option<f64>,
    satellite_config: Option<f64>,
    raw_week: Option<f64>,
    eccentricity: Option<f64>,
    inclination_rad: Option<f64>,
    omega_dot_rad_s: Option<f64>,
    sqrt_a_m_sqrt: Option<f64>,
    omega0_rad: Option<f64>,
    argument_of_perigee_rad: Option<f64>,
    mean_anomaly_rad: Option<f64>,
    af0_s: Option<f64>,
    af1_s_s: Option<f64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AlmanacRecordFullInput {
    satellite: String,
    week: f64,
    toa_s: f64,
    #[serde(flatten)]
    fields: AlmanacRecordFieldsInput,
}

fn apply_record_fields(
    record: &mut CoreAlmanacRecord,
    fields: AlmanacRecordFieldsInput,
) -> Result<(), JsValue> {
    if let Some(v) = fields.prn {
        record.prn = u16_arg(v, "prn")?;
    }
    if let Some(v) = fields.svn {
        record.svn = Some(u16_arg(v, "svn")?);
    }
    if let Some(v) = fields.ura {
        record.ura = Some(u8_arg(v, "ura")?);
    }
    if let Some(v) = fields.health {
        record.health = u8_arg(v, "health")?;
    }
    if let Some(v) = fields.satellite_config {
        record.satellite_config = Some(u8_arg(v, "satelliteConfig")?);
    }
    if let Some(v) = fields.raw_week {
        record.raw_week = u32_arg(v, "rawWeek")?;
    }
    if let Some(v) = fields.eccentricity {
        record.eccentricity = v;
    }
    if let Some(v) = fields.inclination_rad {
        record.inclination_rad = v;
    }
    if let Some(v) = fields.omega_dot_rad_s {
        record.omega_dot_rad_s = v;
    }
    if let Some(v) = fields.sqrt_a_m_sqrt {
        record.sqrt_a_m_sqrt = v;
    }
    if let Some(v) = fields.omega0_rad {
        record.omega0_rad = v;
    }
    if let Some(v) = fields.argument_of_perigee_rad {
        record.argument_of_perigee_rad = v;
    }
    if let Some(v) = fields.mean_anomaly_rad {
        record.mean_anomaly_rad = v;
    }
    if let Some(v) = fields.af0_s {
        record.af0_s = v;
    }
    if let Some(v) = fields.af1_s_s {
        record.af1_s_s = v;
    }
    Ok(())
}

fn record_from_js_value(value: JsValue) -> Result<CoreAlmanacRecord, JsValue> {
    if !value.is_object() || value.is_null() {
        return Err(type_error(
            "almanac record must be an AlmanacRecord or plain object",
        ));
    }
    if let Ok(ptr) = js_sys::Reflect::get(&value, &JsValue::from_str("__wbg_ptr")) {
        if let Some(raw_ptr) = ptr.as_f64() {
            if raw_ptr == 0.0 {
                return Err(type_error("AlmanacRecord handle has been freed"));
            }
            let to_object = js_sys::Reflect::get(&value, &JsValue::from_str("toObject"))
                .map_err(|_| type_error("expected an AlmanacRecord handle"))?;
            let func = to_object
                .dyn_into::<js_sys::Function>()
                .map_err(|_| type_error("expected an AlmanacRecord handle"))?;
            let plain = func.call0(&value)?;
            return record_from_plain_object(plain);
        }
    }
    record_from_plain_object(value)
}

fn record_from_plain_object(value: JsValue) -> Result<CoreAlmanacRecord, JsValue> {
    reject_unknown_keys(&value, "AlmanacRecordInput", ALMANAC_RECORD_INPUT_KEYS)?;
    let input: AlmanacRecordFullInput = serde_wasm_bindgen::from_value(value)
        .map_err(|e| type_error(&format!("invalid AlmanacRecordInput: {e}")))?;
    let sat = GnssSatelliteId::from_str(&input.satellite).map_err(|e| {
        type_error(&format!(
            "invalid satellite token {:?}: {e}",
            input.satellite
        ))
    })?;
    let week = u32_arg(input.week, "week")?;
    let mut rec = CoreAlmanacRecord::new(sat, week, input.toa_s).map_err(almanac_error)?;
    apply_record_fields(&mut rec, input.fields)?;
    Ok(rec)
}

/// Resolve a truncated GNSS week number (`rawWeek < modulus`) against a
/// caller-supplied continuous `referenceWeek`.
#[wasm_bindgen(js_name = resolveWeekRollover)]
pub fn resolve_week_rollover(
    raw_week: f64,
    reference_week: f64,
    modulus: f64,
) -> Result<u32, JsValue> {
    Ok(core_resolve_week_rollover(
        u32_arg(raw_week, "rawWeek")?,
        u32_arg(reference_week, "referenceWeek")?,
        u32_arg(modulus, "modulus")?,
    ))
}

/// Decode an 8-bit IS-GPS-200 almanac health word.
#[wasm_bindgen(js_name = decodeGpsAlmanacHealth, unchecked_return_type = "GpsAlmanacHealth")]
pub fn decode_gps_almanac_health(raw: f64) -> Result<JsValue, JsValue> {
    let decoded = CoreGpsAlmanacHealth::decode(u8_arg(raw, "raw")?);
    to_plain_js(&GpsAlmanacHealthJs::from(decoded), "GpsAlmanacHealth")
}

/// Decode a 5-bit IS-QZSS-PNT almanac health word.
#[wasm_bindgen(js_name = decodeQzssAlmanacHealth, unchecked_return_type = "QzssAlmanacHealth")]
pub fn decode_qzss_almanac_health(raw: f64) -> Result<JsValue, JsValue> {
    let decoded = CoreQzssAlmanacHealth::decode(u8_arg(raw, "raw")?);
    to_plain_js(&QzssAlmanacHealthJs::from(decoded), "QzssAlmanacHealth")
}

/// One satellite entry decoded from or constructed for a SEM or YUMA almanac.
#[wasm_bindgen]
#[derive(Clone, PartialEq)]
pub struct AlmanacRecord {
    inner: CoreAlmanacRecord,
}

#[wasm_bindgen]
impl AlmanacRecord {
    /// Construct a new almanac record for `satellite` (e.g. `"G01"`, `"J02"`)
    /// at continuous `week` and `toaS` (`0..=604800`), with optional orbital,
    /// clock, and SEM metadata fields.
    #[wasm_bindgen(constructor)]
    pub fn new(
        satellite: &str,
        week: f64,
        toa_s: f64,
        #[wasm_bindgen(unchecked_optional_param_type = "AlmanacRecordFields | null")]
        fields: JsValue,
    ) -> Result<AlmanacRecord, JsValue> {
        let sat = GnssSatelliteId::from_str(satellite)
            .map_err(|e| type_error(&format!("invalid satellite token {satellite:?}: {e}")))?;
        let mut inner =
            CoreAlmanacRecord::new(sat, u32_arg(week, "week")?, toa_s).map_err(almanac_error)?;
        if !fields.is_undefined() && !fields.is_null() {
            reject_unknown_keys(&fields, "AlmanacRecordFields", ALMANAC_RECORD_FIELD_KEYS)?;
            let parsed: AlmanacRecordFieldsInput = serde_wasm_bindgen::from_value(fields)
                .map_err(|e| type_error(&format!("invalid AlmanacRecordFields: {e}")))?;
            apply_record_fields(&mut inner, parsed)?;
        }
        Ok(Self { inner })
    }

    /// Construct an [`AlmanacRecord`] from a plain object matching
    /// `AlmanacRecordInput` / `AlmanacRecordObject`.
    #[wasm_bindgen(js_name = fromObject)]
    pub fn from_object(
        #[wasm_bindgen(unchecked_param_type = "AlmanacRecordInput")] value: JsValue,
    ) -> Result<AlmanacRecord, JsValue> {
        Ok(Self {
            inner: record_from_plain_object(value)?,
        })
    }

    /// Return a copy of this record with SEM metadata (`svn`, `ura`,
    /// `satelliteConfig`) attached.
    #[wasm_bindgen(js_name = withSemMetadata)]
    pub fn with_sem_metadata(
        &self,
        svn: f64,
        ura: f64,
        satellite_config: f64,
    ) -> Result<AlmanacRecord, JsValue> {
        Ok(Self {
            inner: self.inner.clone().with_sem_metadata(
                u16_arg(svn, "svn")?,
                u8_arg(ura, "ura")?,
                u8_arg(satellite_config, "satelliteConfig")?,
            ),
        })
    }

    /// Compare two almanac records for exact equality.
    pub fn equals(&self, other: &AlmanacRecord) -> bool {
        self.inner == other.inner
    }

    /// Plain JavaScript object representation preserving every record field.
    #[wasm_bindgen(js_name = toObject, unchecked_return_type = "AlmanacRecordObject")]
    pub fn to_object(&self) -> Result<JsValue, JsValue> {
        to_plain_js(&AlmanacRecordObjectJs::from(&self.inner), "AlmanacRecord")
    }

    #[wasm_bindgen(getter)]
    pub fn satellite(&self) -> String {
        self.inner.satellite.to_string()
    }

    #[wasm_bindgen(getter)]
    pub fn system(&self) -> GnssSystem {
        self.inner.satellite.system.into()
    }

    #[wasm_bindgen(getter)]
    pub fn prn(&self) -> u16 {
        self.inner.prn
    }

    #[wasm_bindgen(getter)]
    pub fn svn(&self) -> Option<u16> {
        self.inner.svn
    }

    #[wasm_bindgen(getter)]
    pub fn ura(&self) -> Option<u8> {
        self.inner.ura
    }

    #[wasm_bindgen(getter)]
    pub fn health(&self) -> u8 {
        self.inner.health
    }

    #[wasm_bindgen(getter, js_name = satelliteConfig)]
    pub fn satellite_config(&self) -> Option<u8> {
        self.inner.satellite_config
    }

    #[wasm_bindgen(getter)]
    pub fn week(&self) -> u32 {
        self.inner.week
    }

    #[wasm_bindgen(getter, js_name = rawWeek)]
    pub fn raw_week(&self) -> u32 {
        self.inner.raw_week
    }

    #[wasm_bindgen(getter, js_name = toaS)]
    pub fn toa_s(&self) -> f64 {
        self.inner.toa_s
    }

    #[wasm_bindgen(getter)]
    pub fn eccentricity(&self) -> f64 {
        self.inner.eccentricity
    }

    #[wasm_bindgen(getter, js_name = inclinationRad)]
    pub fn inclination_rad(&self) -> f64 {
        self.inner.inclination_rad
    }

    #[wasm_bindgen(getter, js_name = omegaDotRadS)]
    pub fn omega_dot_rad_s(&self) -> f64 {
        self.inner.omega_dot_rad_s
    }

    #[wasm_bindgen(getter, js_name = sqrtAMSqrt)]
    pub fn sqrt_a_m_sqrt(&self) -> f64 {
        self.inner.sqrt_a_m_sqrt
    }

    #[wasm_bindgen(getter, js_name = omega0Rad)]
    pub fn omega0_rad(&self) -> f64 {
        self.inner.omega0_rad
    }

    #[wasm_bindgen(getter, js_name = argumentOfPerigeeRad)]
    pub fn argument_of_perigee_rad(&self) -> f64 {
        self.inner.argument_of_perigee_rad
    }

    #[wasm_bindgen(getter, js_name = meanAnomalyRad)]
    pub fn mean_anomaly_rad(&self) -> f64 {
        self.inner.mean_anomaly_rad
    }

    #[wasm_bindgen(getter, js_name = af0S)]
    pub fn af0_s(&self) -> f64 {
        self.inner.af0_s
    }

    #[wasm_bindgen(getter, js_name = af1SS)]
    pub fn af1_s_s(&self) -> f64 {
        self.inner.af1_s_s
    }

    /// True when the raw health word is zero (all signals healthy).
    #[wasm_bindgen(getter, js_name = isAllSignalsHealthy)]
    pub fn is_all_signals_healthy(&self) -> bool {
        self.inner.is_all_signals_healthy()
    }

    /// High-level health classification according to constellation rules.
    #[wasm_bindgen(getter, js_name = healthStatus)]
    pub fn health_status(&self) -> AlmanacHealth {
        self.inner.health_status().into()
    }

    /// Decoded GPS 8-bit almanac health word when this record is GPS, else `null`.
    #[wasm_bindgen(getter, js_name = gpsHealth, unchecked_return_type = "GpsAlmanacHealth | null")]
    pub fn gps_health(&self) -> Result<JsValue, JsValue> {
        match self.inner.gps_health() {
            Some(h) => to_plain_js(&GpsAlmanacHealthJs::from(h), "GpsAlmanacHealth"),
            None => Ok(JsValue::NULL),
        }
    }

    /// Decoded QZSS 5-bit almanac health word when this record is QZSS, else `null`.
    #[wasm_bindgen(getter, js_name = qzssHealth, unchecked_return_type = "QzssAlmanacHealth | null")]
    pub fn qzss_health(&self) -> Result<JsValue, JsValue> {
        match self.inner.qzss_health() {
            Some(h) => to_plain_js(&QzssAlmanacHealthJs::from(h), "QzssAlmanacHealth"),
            None => Ok(JsValue::NULL),
        }
    }

    /// Time of applicability as a scale-tagged instant (`GPST` or `BDT`).
    #[wasm_bindgen(js_name = toaInstant, unchecked_return_type = "Sp3SampleInstant")]
    pub fn toa_instant(&self) -> Result<JsValue, JsValue> {
        let instant = self.inner.toa_instant().map_err(almanac_error)?;
        to_plain_js(&instant_to_js(&instant), "toaInstant")
    }

    /// Evaluate ECEF position, clock bias, and elapsed `tk` at `epoch`
    /// following RTKLIB `alm2pos` bit for bit.
    #[wasm_bindgen(js_name = satelliteStateAt, unchecked_return_type = "AlmanacState")]
    pub fn satellite_state_at(
        &self,
        #[wasm_bindgen(unchecked_param_type = "ScaleInstantInput")] epoch: JsValue,
    ) -> Result<JsValue, JsValue> {
        let epoch = parse_scale_instant(epoch, "epoch")?;
        let state = self
            .inner
            .satellite_state_at(epoch)
            .map_err(almanac_error)?;
        to_plain_js(&AlmanacStateJs::from(state), "AlmanacState")
    }

    /// Evaluate ECEF satellite position `[x, y, z]` in metres at `epoch`.
    #[wasm_bindgen(js_name = positionEcefAt)]
    pub fn position_ecef_at(
        &self,
        #[wasm_bindgen(unchecked_param_type = "ScaleInstantInput")] epoch: JsValue,
    ) -> Result<Vec<f64>, JsValue> {
        let epoch = parse_scale_instant(epoch, "epoch")?;
        let pos = self.inner.position_ecef_at(epoch).map_err(almanac_error)?;
        Ok(pos.as_array().to_vec())
    }
}

/// A parsed or constructed SEM (`.al3`) or YUMA (`.alm`) GNSS almanac.
#[wasm_bindgen]
#[derive(Clone, PartialEq)]
pub struct GnssAlmanac {
    inner: CoreGnssAlmanac,
}

#[wasm_bindgen]
impl GnssAlmanac {
    /// Construct a [`GnssAlmanac`] programmatically from its format tag,
    /// satellite records (`AlmanacRecord` instances or plain `AlmanacRecordInput`
    /// objects), and optional SEM title.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_param_type = "AlmanacFormat")] format: f64,
        #[wasm_bindgen(unchecked_param_type = "Array<AlmanacRecord | AlmanacRecordInput>")]
        records: JsValue,
        title: Option<String>,
    ) -> Result<GnssAlmanac, JsValue> {
        let format = parse_almanac_format(format)?;
        if !js_sys::Array::is_array(&records) {
            return Err(type_error("records must be an array of almanac records"));
        }
        let array = records.unchecked_into::<js_sys::Array>();
        let mut parsed = Vec::with_capacity(array.length() as usize);
        for i in 0..array.length() {
            parsed.push(record_from_js_value(array.get(i))?);
        }
        let mut inner = CoreGnssAlmanac::new(format, parsed);
        if let Some(title) = title {
            inner = inner.with_title(title);
        }
        Ok(Self { inner })
    }

    /// Parse a SEM (`.al3`) almanac from UTF-8 text, resolving 1024-week rollover
    /// against `reference`.
    #[wasm_bindgen(js_name = parseSem)]
    pub fn parse_sem(
        text: &str,
        #[wasm_bindgen(unchecked_param_type = "ScaleInstantInput")] reference: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "AlmanacParseOptions | null")]
        options: JsValue,
    ) -> Result<GnssAlmanac, JsValue> {
        let reference = parse_scale_instant(reference, "reference")?;
        let options = parse_almanac_parse_options(options)?;
        let inner = CoreGnssAlmanac::parse_sem_with_options(text, reference, options)
            .map_err(almanac_error)?;
        Ok(Self { inner })
    }

    /// Parse a SEM (`.al3`) almanac from raw bytes, resolving 1024-week rollover
    /// against `reference`.
    #[wasm_bindgen(js_name = parseSemBytes)]
    pub fn parse_sem_bytes(
        bytes: &[u8],
        #[wasm_bindgen(unchecked_param_type = "ScaleInstantInput")] reference: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "AlmanacParseOptions | null")]
        options: JsValue,
    ) -> Result<GnssAlmanac, JsValue> {
        let text = core::str::from_utf8(bytes)
            .map_err(|_| almanac_error(CoreAlmanacError::InvalidUtf8))?;
        Self::parse_sem(text, reference, options)
    }

    /// Parse a SEM (`.al3`) almanac using an explicit continuous reference week.
    #[wasm_bindgen(js_name = parseSemWithReferenceWeek)]
    pub fn parse_sem_with_reference_week(
        text: &str,
        reference_week: f64,
        #[wasm_bindgen(unchecked_optional_param_type = "AlmanacParseOptions | null")]
        options: JsValue,
    ) -> Result<GnssAlmanac, JsValue> {
        let reference_week = u32_arg(reference_week, "referenceWeek")?;
        let options = parse_almanac_parse_options(options)?;
        let inner = CoreGnssAlmanac::parse_sem_with_reference_week(text, reference_week, options)
            .map_err(almanac_error)?;
        Ok(Self { inner })
    }

    /// Parse a YUMA (`.alm`) almanac from UTF-8 text, resolving 1024-week
    /// rollover against `reference`.
    #[wasm_bindgen(js_name = parseYuma)]
    pub fn parse_yuma(
        text: &str,
        #[wasm_bindgen(unchecked_param_type = "ScaleInstantInput")] reference: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "AlmanacParseOptions | null")]
        options: JsValue,
    ) -> Result<GnssAlmanac, JsValue> {
        let reference = parse_scale_instant(reference, "reference")?;
        let options = parse_almanac_parse_options(options)?;
        let inner = CoreGnssAlmanac::parse_yuma_with_options(text, reference, options)
            .map_err(almanac_error)?;
        Ok(Self { inner })
    }

    /// Parse a YUMA (`.alm`) almanac from raw bytes, resolving 1024-week
    /// rollover against `reference`.
    #[wasm_bindgen(js_name = parseYumaBytes)]
    pub fn parse_yuma_bytes(
        bytes: &[u8],
        #[wasm_bindgen(unchecked_param_type = "ScaleInstantInput")] reference: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "AlmanacParseOptions | null")]
        options: JsValue,
    ) -> Result<GnssAlmanac, JsValue> {
        let text = core::str::from_utf8(bytes)
            .map_err(|_| almanac_error(CoreAlmanacError::InvalidUtf8))?;
        Self::parse_yuma(text, reference, options)
    }

    /// Parse a YUMA (`.alm`) almanac using an explicit continuous reference week.
    #[wasm_bindgen(js_name = parseYumaWithReferenceWeek)]
    pub fn parse_yuma_with_reference_week(
        text: &str,
        reference_week: f64,
        #[wasm_bindgen(unchecked_optional_param_type = "AlmanacParseOptions | null")]
        options: JsValue,
    ) -> Result<GnssAlmanac, JsValue> {
        let reference_week = u32_arg(reference_week, "referenceWeek")?;
        let options = parse_almanac_parse_options(options)?;
        let inner = CoreGnssAlmanac::parse_yuma_with_reference_week(text, reference_week, options)
            .map_err(almanac_error)?;
        Ok(Self { inner })
    }

    /// Return a copy of this almanac with a SEM title attached.
    #[wasm_bindgen(js_name = withTitle)]
    pub fn with_title(&self, title: &str) -> GnssAlmanac {
        Self {
            inner: self.inner.clone().with_title(title),
        }
    }

    /// Compare two almanacs for exact equality.
    pub fn equals(&self, other: &GnssAlmanac) -> bool {
        self.inner == other.inner
    }

    /// Source format of this almanac.
    #[wasm_bindgen(getter)]
    pub fn format(&self) -> AlmanacFormat {
        self.inner.format.into()
    }

    /// Optional SEM header title.
    #[wasm_bindgen(getter)]
    pub fn title(&self) -> Option<String> {
        self.inner.title.clone()
    }

    /// Number of satellite records in this almanac.
    #[wasm_bindgen(getter)]
    pub fn length(&self) -> usize {
        self.inner.records.len()
    }

    /// All satellite records as plain objects in file order.
    #[wasm_bindgen(getter, unchecked_return_type = "AlmanacRecordObject[]")]
    pub fn records(&self) -> Result<JsValue, JsValue> {
        let out: Vec<AlmanacRecordObjectJs> = self
            .inner
            .records
            .iter()
            .map(AlmanacRecordObjectJs::from)
            .collect();
        to_plain_js(&out, "almanac records")
    }

    /// Return the satellite record handle at zero-based `index`.
    #[wasm_bindgen(js_name = recordAt)]
    pub fn record_at(&self, index: f64) -> Result<AlmanacRecord, JsValue> {
        let idx = index_arg(index, "index")?;
        self.inner
            .records
            .get(idx)
            .cloned()
            .map(|inner| AlmanacRecord { inner })
            .ok_or_else(|| {
                range_error(&format!(
                    "almanac record index {idx} out of range (length {})",
                    self.inner.records.len()
                ))
            })
    }

    /// Look up the first almanac record matching `satellite` (e.g. `"G01"`,
    /// `"J02"`), or `undefined` when absent.
    pub fn record(&self, satellite: &str) -> Result<Option<AlmanacRecord>, JsValue> {
        let sat = GnssSatelliteId::from_str(satellite)
            .map_err(|e| type_error(&format!("invalid satellite token {satellite:?}: {e}")))?;
        Ok(self
            .inner
            .record(sat)
            .cloned()
            .map(|inner| AlmanacRecord { inner }))
    }

    /// Serialize this almanac in YUMA (`.alm`) format.
    #[wasm_bindgen(js_name = toYuma)]
    pub fn to_yuma(
        &self,
        #[wasm_bindgen(unchecked_optional_param_type = "AlmanacWriteOptions | null")]
        options: JsValue,
    ) -> Result<String, JsValue> {
        let options = parse_almanac_write_options(options)?;
        self.inner
            .to_yuma_with_options(options)
            .map_err(almanac_error)
    }

    /// Serialize this almanac in SEM (`.al3`) format.
    #[wasm_bindgen(js_name = toSem)]
    pub fn to_sem(
        &self,
        title: &str,
        #[wasm_bindgen(unchecked_optional_param_type = "AlmanacWriteOptions | null")]
        options: JsValue,
    ) -> Result<String, JsValue> {
        let options = parse_almanac_write_options(options)?;
        self.inner
            .to_sem_with_options(title, options)
            .map_err(almanac_error)
    }
}

#[cfg(test)]
mod tests {
    use super::almanac_error_detail;
    use sidereon_core::gnss_almanac::AlmanacError as CoreAlmanacError;
    use sidereon_core::nmea::FieldError;

    #[test]
    fn malformed_field_preserves_structured_field_error_cause() {
        let float_err = CoreAlmanacError::MalformedField {
            line: 4,
            error: FieldError::FloatParse {
                field: "Eccentricity",
                value: "NOT_A_FLOAT".to_string(),
            },
        };
        let detail = almanac_error_detail(&float_err);
        assert_eq!(detail["kind"], "MALFORMED_FIELD");
        assert_eq!(detail["line"], 4);
        assert_eq!(detail["field"], "Eccentricity");
        assert_eq!(detail["reason"], "invalid float");
        assert_eq!(detail["cause"]["kind"], "floatParse");
        assert_eq!(detail["cause"]["field"], "Eccentricity");
        assert_eq!(detail["cause"]["value"], "NOT_A_FLOAT");

        let range_err = CoreAlmanacError::MalformedField {
            line: 7,
            error: FieldError::OutOfRange {
                field: "Time of Applicability(s)",
                min: 0.0,
                max: 604800.0,
                upper_inclusive: true,
            },
        };
        let detail = almanac_error_detail(&range_err);
        assert_eq!(detail["cause"]["kind"], "outOfRange");
        assert_eq!(detail["cause"]["min"], 0.0);
        assert_eq!(detail["cause"]["max"], 604800.0);
        assert_eq!(detail["cause"]["upperInclusive"], true);
    }
}
