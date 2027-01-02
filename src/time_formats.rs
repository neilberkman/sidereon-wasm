//! ISO 8601 / RFC 3339 text timestamps, scale-dependent GPS coordinate
//! seconds/days, split Modified Julian Dates, and CCSDS 301.0-B-4 Day
//! Segmented (CDS) and Unsegmented (CUC) binary time codecs.
//!
//! Every conversion delegates directly to `sidereon_core::astro::time` without
//! rebuilding split Julian dates or instants by hand.

use serde_json::json;
use wasm_bindgen::prelude::*;

use sidereon_core::astro::time::{
    decode_ccsds_cds as core_decode_ccsds_cds, decode_ccsds_cuc as core_decode_ccsds_cuc,
    encode_ccsds_cds as core_encode_ccsds_cds, encode_ccsds_cuc as core_encode_ccsds_cuc,
    CcsdsCdsPField as CoreCcsdsCdsPField, CcsdsCdsTime as CoreCcsdsCdsTime,
    CcsdsCucPField as CoreCcsdsCucPField, CcsdsCucTime as CoreCcsdsCucTime,
    CcsdsTimeError as CoreCcsdsTimeError, CdsDayWidth as CoreCdsDayWidth, CdsEpoch as CoreCdsEpoch,
    CdsSubmillis as CoreCdsSubmillis, CdsSubmillisResolution as CoreCdsSubmillisResolution,
    CucEpoch as CoreCucEpoch, GpsCoordDays as CoreGpsCoordDays,
    GpsCoordSeconds as CoreGpsCoordSeconds, Instant as CoreInstant,
    Iso8601DateFormat as CoreIso8601DateFormat, Iso8601DateTime as CoreIso8601DateTime,
    Iso8601Error as CoreIso8601Error, Iso8601FormatOptions as CoreIso8601FormatOptions,
    Iso8601Options as CoreIso8601Options, Iso8601Precision as CoreIso8601Precision,
    Iso8601Separator as CoreIso8601Separator, Iso8601UtcSuffix as CoreIso8601UtcSuffix,
    ModifiedJulianDateSplit as CoreModifiedJulianDateSplit, TimeScale as CoreTimeScale,
    CCSDS_AGENCY_1950_EPOCH_MJD, CCSDS_EPOCH_JD, CCSDS_EPOCH_MJD, GPS_EPOCH_JD, GPS_EPOCH_JDN,
    GPS_EPOCH_MJD, ISO8601_GUARANTEED_FRACTIONAL_DIGITS,
    ISO8601_LEAP_SECOND_GUARANTEED_FRACTIONAL_DIGITS, ISO8601_MAX_FIXED_FRACTIONAL_DIGITS,
};

use crate::core_error::time_model_error;
use crate::error::{
    enum_arg, i32_arg, i64_bigint, opt_i32_arg, reject_unknown_keys, to_plain_js, type_error,
    typed_error, u128_bigint, u16_arg, u32_arg, u64_bigint, u8_arg,
};
use crate::frames::{time_scale_arg, TimeScale, TimeScales};
use crate::label::upper_snake_variant;
use crate::rinex_clock::ClockInstant;

#[wasm_bindgen(typescript_custom_section)]
const TS_TIME_FORMATS: &str = r#"
export interface Iso8601ParseOptionsInput {
  profile?: "default" | "rfc3339" | null;
  allow24Hour?: boolean | null;
  requireUtcDesignator?: boolean | null;
  allowSpaceSeparator?: boolean | null;
  allowOrdinalDate?: boolean | null;
  allowLowercase?: boolean | null;
}

export type Iso8601PrecisionInput =
  | "full"
  | number
  | { kind: "full" }
  | { kind: "fixed"; digits: number };

export interface Iso8601FormatOptionsInput {
  dateFormat?: Iso8601DateFormat | "calendar" | "ordinal" | null;
  separator?: Iso8601Separator | "T" | "t" | "space" | " " | null;
  precision?: Iso8601PrecisionInput | null;
  utcSuffix?: Iso8601UtcSuffix | "auto" | "none" | null;
}

export type Iso8601ErrorDetail =
  | { kind: "UNEXPECTED_END"; position: number; expected: string }
  | { kind: "UNEXPECTED_SYNTAX"; position: number; expected: string }
  | { kind: "TRAILING_CHARACTERS"; position: number }
  | { kind: "INVALID_DATE"; position: number; reason: string }
  | { kind: "INVALID_TIME"; position: number; reason: string }
  | { kind: "INVALID_OFFSET"; position: number; reason: string }
  | { kind: "OFFSET_REQUIRES_UTC"; position: number; scale: string }
  | { kind: "MISSING_UTC_DESIGNATOR"; position: number }
  | { kind: "UNFORMATTABLE_INSTANT"; position: null; reason: string }
  | { kind: "INVALID_PRECISION"; position: null; digits: number; max: number }
  | { kind: string; position: number | null };

export interface Iso8601Error extends Error {
  readonly name: "Iso8601Error";
  readonly kind: Iso8601ErrorDetail["kind"];
  readonly position: number | null;
  readonly detail: Iso8601ErrorDetail;
}

export type CdsEpochInput =
  | "standard1958"
  | { kind: "standard1958" }
  | { kind: "agency"; mjd: number };

export type CdsEpochValue =
  | { kind: "standard1958" }
  | { kind: "agency"; mjd: number };

export type CdsSubmillisInput =
  | "none"
  | null
  | undefined
  | { kind: "none" }
  | { kind: "microseconds"; value: number }
  | { kind: "picoseconds"; value: number };

export type CdsSubmillisValue =
  | { kind: "none" }
  | { kind: "microseconds"; value: number }
  | { kind: "picoseconds"; value: number };

export type CucEpochInput =
  | "standard1958Tai"
  | { kind: "standard1958Tai" }
  | { kind: "agency"; scale: TimeScale; epochMjd: number };

export type CucEpochValue =
  | { kind: "standard1958Tai" }
  | { kind: "agency"; scale: TimeScale; epochMjd: number };

export interface CucAgencyEpochInput {
  scale: TimeScale;
  epochMjd: number;
}

export interface CcsdsCucPFieldInput {
  agencyEpoch: boolean;
  coarseOctets: number;
  fineOctets: number;
  agencyReservedBits?: number | null;
}

export interface CcsdsCucPFieldDecodeResult {
  pField: CcsdsCucPField;
  length: number;
}

export type CcsdsTimeErrorDetail =
  | { kind: "EMPTY_INPUT" }
  | { kind: "TRUNCATED"; expected: number; actual: number }
  | { kind: "TRAILING_BYTES"; expected: number; actual: number }
  | { kind: "UNSUPPORTED_CODE_ID"; codeId: number }
  | { kind: "UNSUPPORTED_EXTENSION" }
  | { kind: "RESERVED_SUBMILLIS_CODE" }
  | { kind: "MISSING_AGENCY_EPOCH" }
  | { kind: "INVALID_COUNTER"; field: string; value: string; max: string }
  | { kind: "INVALID_FORMAT"; field: string; reason: string }
  | { kind: "UNSUPPORTED_SCALE"; expected: string; actual: string }
  | { kind: "INVALID_LEAP_SECOND"; mjd: number; millisOfDay: number }
  | { kind: "OUT_OF_RANGE"; reason: string }
  | { kind: string };

export interface CcsdsTimeError extends Error {
  readonly name: "CcsdsTimeError";
  readonly kind: CcsdsTimeErrorDetail["kind"];
  readonly detail: CcsdsTimeErrorDetail;
}
"#;

// ---- Constants --------------------------------------------------------------

/// Guaranteed lossless parse-after-format fractional-second digits for ordinary ISO 8601 timestamps (11).
#[wasm_bindgen(js_name = iso8601GuaranteedFractionalDigits)]
pub fn iso8601_guaranteed_fractional_digits() -> u8 {
    ISO8601_GUARANTEED_FRACTIONAL_DIGITS
}

/// Guaranteed lossless parse-after-format fractional-second digits during a `:60` leap second (14).
#[wasm_bindgen(js_name = iso8601LeapSecondGuaranteedFractionalDigits)]
pub fn iso8601_leap_second_guaranteed_fractional_digits() -> u8 {
    ISO8601_LEAP_SECOND_GUARANTEED_FRACTIONAL_DIGITS
}

/// Maximum fixed fractional-second digit width supported by ISO 8601 formatting (18).
#[wasm_bindgen(js_name = iso8601MaxFixedFractionalDigits)]
pub fn iso8601_max_fixed_fractional_digits() -> u8 {
    ISO8601_MAX_FIXED_FRACTIONAL_DIGITS
}

/// Julian Date of the GPS epoch (`1980-01-06T00:00:00`: `2444244.5`).
#[wasm_bindgen(js_name = gpsEpochJd)]
pub fn gps_epoch_jd() -> f64 {
    GPS_EPOCH_JD
}

/// Modified Julian Date of the GPS epoch (`44244`).
#[wasm_bindgen(js_name = gpsEpochMjd)]
pub fn gps_epoch_mjd() -> i32 {
    GPS_EPOCH_MJD
}

/// Integer Julian Day Number of the GPS epoch (`2444245`).
#[wasm_bindgen(js_name = gpsEpochJdn)]
pub fn gps_epoch_jdn() -> i64 {
    GPS_EPOCH_JDN
}

/// Modified Julian Date of the CCSDS Level 1 epoch (`1958-01-01T00:00:00`: `36204`).
#[wasm_bindgen(js_name = ccsdsEpochMjd)]
pub fn ccsds_epoch_mjd() -> i32 {
    CCSDS_EPOCH_MJD
}

/// Julian Date of the CCSDS Level 1 epoch (`2436204.5`).
#[wasm_bindgen(js_name = ccsdsEpochJd)]
pub fn ccsds_epoch_jd() -> f64 {
    CCSDS_EPOCH_JD
}

/// Modified Julian Date of the CCSDS 1950 agency epoch (`33282`).
#[wasm_bindgen(js_name = ccsdsAgency1950EpochMjd)]
pub fn ccsds_agency_1950_epoch_mjd() -> i32 {
    CCSDS_AGENCY_1950_EPOCH_MJD
}

// ---- Enums ------------------------------------------------------------------

/// Date layout emitted by ISO 8601 formatting.
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Iso8601DateFormat {
    /// Extended calendar date `YYYY-MM-DD`.
    Calendar = 0,
    /// Extended ordinal date `YYYY-DDD`.
    Ordinal = 1,
}

impl From<Iso8601DateFormat> for CoreIso8601DateFormat {
    fn from(v: Iso8601DateFormat) -> Self {
        match v {
            Iso8601DateFormat::Calendar => Self::Calendar,
            Iso8601DateFormat::Ordinal => Self::Ordinal,
        }
    }
}

/// Date-time separator emitted by ISO 8601 formatting.
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Iso8601Separator {
    /// ISO 8601 `'T'` separator.
    T = 0,
    /// RFC 3339 ASCII space `' '` separator.
    Space = 1,
}

impl From<Iso8601Separator> for CoreIso8601Separator {
    fn from(v: Iso8601Separator) -> Self {
        match v {
            Iso8601Separator::T => Self::T,
            Iso8601Separator::Space => Self::Space,
        }
    }
}

/// UTC suffix policy for ISO 8601 formatting.
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Iso8601UtcSuffix {
    /// Emit `'Z'` for UTC instants and omit any suffix for other scales.
    Auto = 0,
    /// Omit the `'Z'` suffix even for UTC instants.
    None = 1,
}

impl From<Iso8601UtcSuffix> for CoreIso8601UtcSuffix {
    fn from(v: Iso8601UtcSuffix) -> Self {
        match v {
            Iso8601UtcSuffix::Auto => Self::Auto,
            Iso8601UtcSuffix::None => Self::None,
        }
    }
}

/// Day-counter width in a CCSDS CDS T-field.
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CdsDayWidth {
    /// 16-bit day counter (`0..=65535`).
    Bits16 = 0,
    /// 24-bit day counter (`0..=16777215`).
    Bits24 = 1,
}

impl From<CdsDayWidth> for CoreCdsDayWidth {
    fn from(v: CdsDayWidth) -> Self {
        match v {
            CdsDayWidth::Bits16 => Self::Bits16,
            CdsDayWidth::Bits24 => Self::Bits24,
        }
    }
}

impl From<CoreCdsDayWidth> for CdsDayWidth {
    fn from(v: CoreCdsDayWidth) -> Self {
        match v {
            CoreCdsDayWidth::Bits16 => Self::Bits16,
            CoreCdsDayWidth::Bits24 => Self::Bits24,
            _ => Self::Bits16,
        }
    }
}

const CDS_DAY_WIDTHS: &[CdsDayWidth] = &[CdsDayWidth::Bits16, CdsDayWidth::Bits24];

fn parse_cds_day_width(value: f64, field: &str) -> Result<CoreCdsDayWidth, JsValue> {
    Ok(enum_arg(value, field, "CdsDayWidth", CDS_DAY_WIDTHS)?.into())
}

/// Maximum day counter value representable in a [`CdsDayWidth`].
#[wasm_bindgen(js_name = cdsDayWidthMaxDays)]
pub fn cds_day_width_max_days(
    #[wasm_bindgen(unchecked_param_type = "CdsDayWidth")] day_width: f64,
) -> Result<u32, JsValue> {
    Ok(parse_cds_day_width(day_width, "dayWidth")?.max_days())
}

/// Byte width of the day segment (`2` or `3`) for a [`CdsDayWidth`].
#[wasm_bindgen(js_name = cdsDayWidthOctets)]
pub fn cds_day_width_octets(
    #[wasm_bindgen(unchecked_param_type = "CdsDayWidth")] day_width: f64,
) -> Result<usize, JsValue> {
    Ok(parse_cds_day_width(day_width, "dayWidth")?.octets())
}

/// Sub-millisecond resolution selector for CCSDS CDS timestamps.
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CdsSubmillisResolution {
    /// Millisecond resolution (no sub-millisecond segment).
    None = 0,
    /// 16-bit microsecond-of-millisecond segment (`0..=999`).
    Microseconds = 1,
    /// 32-bit picosecond-of-millisecond segment (`0..=999999999`).
    Picoseconds = 2,
}

impl From<CdsSubmillisResolution> for CoreCdsSubmillisResolution {
    fn from(v: CdsSubmillisResolution) -> Self {
        match v {
            CdsSubmillisResolution::None => Self::None,
            CdsSubmillisResolution::Microseconds => Self::Microseconds,
            CdsSubmillisResolution::Picoseconds => Self::Picoseconds,
        }
    }
}

impl From<CoreCdsSubmillisResolution> for CdsSubmillisResolution {
    fn from(v: CoreCdsSubmillisResolution) -> Self {
        match v {
            CoreCdsSubmillisResolution::None => Self::None,
            CoreCdsSubmillisResolution::Microseconds => Self::Microseconds,
            CoreCdsSubmillisResolution::Picoseconds => Self::Picoseconds,
            _ => Self::None,
        }
    }
}

const CDS_SUBMILLIS_RESOLUTIONS: &[CdsSubmillisResolution] = &[
    CdsSubmillisResolution::None,
    CdsSubmillisResolution::Microseconds,
    CdsSubmillisResolution::Picoseconds,
];

fn parse_cds_submillis_resolution(
    value: f64,
    field: &str,
) -> Result<CoreCdsSubmillisResolution, JsValue> {
    Ok(enum_arg(
        value,
        field,
        "CdsSubmillisResolution",
        CDS_SUBMILLIS_RESOLUTIONS,
    )?
    .into())
}

/// Byte width of the sub-millisecond segment (`0`, `2`, or `4`).
#[wasm_bindgen(js_name = cdsSubmillisResolutionOctets)]
pub fn cds_submillis_resolution_octets(
    #[wasm_bindgen(unchecked_param_type = "CdsSubmillisResolution")] resolution: f64,
) -> Result<usize, JsValue> {
    Ok(parse_cds_submillis_resolution(resolution, "resolution")?.octets())
}

// ---- Errors -----------------------------------------------------------------

pub(crate) fn iso8601_error(error: CoreIso8601Error) -> JsValue {
    let pos = error.position();
    let detail = match &error {
        CoreIso8601Error::UnexpectedEnd { position, expected } => json!({
            "kind": "UNEXPECTED_END",
            "position": position,
            "expected": expected,
        }),
        CoreIso8601Error::UnexpectedSyntax { position, expected } => json!({
            "kind": "UNEXPECTED_SYNTAX",
            "position": position,
            "expected": expected,
        }),
        CoreIso8601Error::TrailingCharacters { position } => json!({
            "kind": "TRAILING_CHARACTERS",
            "position": position,
        }),
        CoreIso8601Error::InvalidDate { position, reason } => json!({
            "kind": "INVALID_DATE",
            "position": position,
            "reason": reason,
        }),
        CoreIso8601Error::InvalidTime { position, reason } => json!({
            "kind": "INVALID_TIME",
            "position": position,
            "reason": reason,
        }),
        CoreIso8601Error::InvalidOffset { position, reason } => json!({
            "kind": "INVALID_OFFSET",
            "position": position,
            "reason": reason,
        }),
        CoreIso8601Error::OffsetRequiresUtc { position, scale } => json!({
            "kind": "OFFSET_REQUIRES_UTC",
            "position": position,
            "scale": scale.abbrev(),
        }),
        CoreIso8601Error::MissingUtcDesignator { position } => json!({
            "kind": "MISSING_UTC_DESIGNATOR",
            "position": position,
        }),
        CoreIso8601Error::UnformattableInstant { reason } => json!({
            "kind": "UNFORMATTABLE_INSTANT",
            "position": serde_json::Value::Null,
            "reason": reason,
        }),
        CoreIso8601Error::InvalidPrecision { digits, max } => json!({
            "kind": "INVALID_PRECISION",
            "position": serde_json::Value::Null,
            "digits": digits,
            "max": max,
        }),
        other => json!({
            "kind": upper_snake_variant(other),
            "position": pos,
        }),
    };
    let js_err = typed_error("Iso8601Error", &error.to_string(), detail);
    let pos_val = match pos {
        Some(p) => JsValue::from_f64(p as f64),
        None => JsValue::NULL,
    };
    let _ = js_sys::Reflect::set(&js_err, &JsValue::from_str("position"), &pos_val);
    js_err
}

pub(crate) fn ccsds_time_error(error: CoreCcsdsTimeError) -> JsValue {
    let detail = match &error {
        CoreCcsdsTimeError::EmptyInput => json!({ "kind": "EMPTY_INPUT" }),
        CoreCcsdsTimeError::Truncated { expected, actual } => json!({
            "kind": "TRUNCATED",
            "expected": expected,
            "actual": actual,
        }),
        CoreCcsdsTimeError::TrailingBytes { expected, actual } => json!({
            "kind": "TRAILING_BYTES",
            "expected": expected,
            "actual": actual,
        }),
        CoreCcsdsTimeError::UnsupportedCodeId { code_id } => json!({
            "kind": "UNSUPPORTED_CODE_ID",
            "codeId": code_id,
        }),
        CoreCcsdsTimeError::UnsupportedExtension => json!({ "kind": "UNSUPPORTED_EXTENSION" }),
        CoreCcsdsTimeError::ReservedSubmillisCode => json!({ "kind": "RESERVED_SUBMILLIS_CODE" }),
        CoreCcsdsTimeError::MissingAgencyEpoch => json!({ "kind": "MISSING_AGENCY_EPOCH" }),
        CoreCcsdsTimeError::InvalidCounter { field, value, max } => json!({
            "kind": "INVALID_COUNTER",
            "field": field,
            "value": value.to_string(),
            "max": max.to_string(),
        }),
        CoreCcsdsTimeError::InvalidFormat { field, reason } => json!({
            "kind": "INVALID_FORMAT",
            "field": field,
            "reason": reason,
        }),
        CoreCcsdsTimeError::UnsupportedScale { expected, actual } => json!({
            "kind": "UNSUPPORTED_SCALE",
            "expected": expected,
            "actual": actual.abbrev(),
        }),
        CoreCcsdsTimeError::InvalidLeapSecond { mjd, millis_of_day } => json!({
            "kind": "INVALID_LEAP_SECOND",
            "mjd": mjd,
            "millisOfDay": millis_of_day,
        }),
        CoreCcsdsTimeError::OutOfRange { reason } => json!({
            "kind": "OUT_OF_RANGE",
            "reason": reason,
        }),
        other => json!({ "kind": upper_snake_variant(other) }),
    };
    typed_error("CcsdsTimeError", &error.to_string(), detail)
}

// ---- Option Parsers ---------------------------------------------------------

const ISO8601_PARSE_KEYS: &[&str] = &[
    "profile",
    "allow24Hour",
    "requireUtcDesignator",
    "allowSpaceSeparator",
    "allowOrdinalDate",
    "allowLowercase",
];

fn opt_bool_prop(obj: &JsValue, key: &str, container: &str) -> Result<Option<bool>, JsValue> {
    let v = js_sys::Reflect::get(obj, &JsValue::from_str(key))?;
    if v.is_undefined() || v.is_null() {
        return Ok(None);
    }
    v.as_bool()
        .map(Some)
        .ok_or_else(|| type_error(&format!("{container}.{key} must be a boolean")))
}

pub(crate) fn parse_iso8601_options(value: JsValue) -> Result<CoreIso8601Options, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(CoreIso8601Options::default());
    }
    reject_unknown_keys(&value, "Iso8601Options", ISO8601_PARSE_KEYS)?;
    let profile_val = js_sys::Reflect::get(&value, &JsValue::from_str("profile"))?;
    let mut opts = if profile_val.is_undefined() || profile_val.is_null() {
        CoreIso8601Options::new()
    } else if let Some(profile) = profile_val.as_string() {
        match profile.as_str() {
            "default" => CoreIso8601Options::new(),
            "rfc3339" => CoreIso8601Options::rfc3339(),
            other => {
                return Err(type_error(&format!(
                    "invalid Iso8601Options.profile {other:?}: expected \"default\" or \"rfc3339\""
                )))
            }
        }
    } else {
        return Err(type_error(
            "Iso8601Options.profile must be \"default\" or \"rfc3339\"",
        ));
    };
    if let Some(v) = opt_bool_prop(&value, "allow24Hour", "Iso8601Options")? {
        opts = opts.with_allow_24_hour(v);
    }
    if let Some(v) = opt_bool_prop(&value, "requireUtcDesignator", "Iso8601Options")? {
        opts = opts.with_require_utc_designator(v);
    }
    if let Some(v) = opt_bool_prop(&value, "allowSpaceSeparator", "Iso8601Options")? {
        opts = opts.with_allow_space_separator(v);
    }
    if let Some(v) = opt_bool_prop(&value, "allowOrdinalDate", "Iso8601Options")? {
        opts = opts.with_allow_ordinal_date(v);
    }
    if let Some(v) = opt_bool_prop(&value, "allowLowercase", "Iso8601Options")? {
        opts = opts.with_allow_lowercase(v);
    }
    Ok(opts)
}

const ISO8601_FORMAT_KEYS: &[&str] = &["dateFormat", "separator", "precision", "utcSuffix"];

fn parse_iso8601_date_format(value: JsValue) -> Result<CoreIso8601DateFormat, JsValue> {
    if let Some(num) = value.as_f64() {
        return Ok(enum_arg(
            num,
            "dateFormat",
            "Iso8601DateFormat",
            &[Iso8601DateFormat::Calendar, Iso8601DateFormat::Ordinal],
        )?
        .into());
    }
    if let Some(label) = value.as_string() {
        return match label.as_str() {
            "calendar" => Ok(CoreIso8601DateFormat::Calendar),
            "ordinal" => Ok(CoreIso8601DateFormat::Ordinal),
            other => Err(type_error(&format!(
                "invalid dateFormat {other:?}: expected \"calendar\" or \"ordinal\""
            ))),
        };
    }
    Err(type_error(
        "Iso8601FormatOptions.dateFormat must be an Iso8601DateFormat, \"calendar\", or \"ordinal\"",
    ))
}

fn parse_iso8601_separator(value: JsValue) -> Result<CoreIso8601Separator, JsValue> {
    if let Some(num) = value.as_f64() {
        return Ok(enum_arg(
            num,
            "separator",
            "Iso8601Separator",
            &[Iso8601Separator::T, Iso8601Separator::Space],
        )?
        .into());
    }
    if let Some(label) = value.as_string() {
        return match label.as_str() {
            "T" | "t" => Ok(CoreIso8601Separator::T),
            "space" | " " => Ok(CoreIso8601Separator::Space),
            other => Err(type_error(&format!(
                "invalid separator {other:?}: expected \"T\" or \"space\""
            ))),
        };
    }
    Err(type_error(
        "Iso8601FormatOptions.separator must be an Iso8601Separator, \"T\", or \"space\"",
    ))
}

fn parse_iso8601_utc_suffix(value: JsValue) -> Result<CoreIso8601UtcSuffix, JsValue> {
    if let Some(num) = value.as_f64() {
        return Ok(enum_arg(
            num,
            "utcSuffix",
            "Iso8601UtcSuffix",
            &[Iso8601UtcSuffix::Auto, Iso8601UtcSuffix::None],
        )?
        .into());
    }
    if let Some(label) = value.as_string() {
        return match label.as_str() {
            "auto" => Ok(CoreIso8601UtcSuffix::Auto),
            "none" => Ok(CoreIso8601UtcSuffix::None),
            other => Err(type_error(&format!(
                "invalid utcSuffix {other:?}: expected \"auto\" or \"none\""
            ))),
        };
    }
    Err(type_error(
        "Iso8601FormatOptions.utcSuffix must be an Iso8601UtcSuffix, \"auto\", or \"none\"",
    ))
}

fn parse_iso8601_precision(value: JsValue) -> Result<CoreIso8601Precision, JsValue> {
    if let Some(label) = value.as_string() {
        return match label.as_str() {
            "full" => Ok(CoreIso8601Precision::Full),
            other => Err(type_error(&format!(
                "invalid precision {other:?}: expected \"full\", a digit count, or {{ kind: \"fixed\", digits }}"
            ))),
        };
    }
    if let Some(num) = value.as_f64() {
        let digits = u8_arg(num, "precision")?;
        return Ok(CoreIso8601Precision::Fixed(digits));
    }
    if value.is_object() && !value.is_null() && !crate::decode::is_array(&value)? {
        let kind = js_sys::Reflect::get(&value, &JsValue::from_str("kind"))?
            .as_string()
            .ok_or_else(|| type_error("precision.kind must be \"full\" or \"fixed\""))?;
        return match kind.as_str() {
            "full" => {
                reject_unknown_keys(&value, "Iso8601Precision", &["kind"])?;
                Ok(CoreIso8601Precision::Full)
            }
            "fixed" => {
                reject_unknown_keys(&value, "Iso8601Precision", &["kind", "digits"])?;
                let d_val = js_sys::Reflect::get(&value, &JsValue::from_str("digits"))?;
                let d_num = d_val
                    .as_f64()
                    .ok_or_else(|| type_error("precision.digits must be a number"))?;
                let digits = u8_arg(d_num, "precision.digits")?;
                Ok(CoreIso8601Precision::Fixed(digits))
            }
            other => Err(type_error(&format!(
                "invalid precision.kind {other:?}: expected \"full\" or \"fixed\""
            ))),
        };
    }
    Err(type_error(
        "Iso8601FormatOptions.precision must be \"full\", a digit count, or a tagged precision object",
    ))
}

pub(crate) fn parse_iso8601_format_options(
    value: JsValue,
) -> Result<CoreIso8601FormatOptions, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(CoreIso8601FormatOptions::default());
    }
    reject_unknown_keys(&value, "Iso8601FormatOptions", ISO8601_FORMAT_KEYS)?;
    let mut opts = CoreIso8601FormatOptions::default();
    let df = js_sys::Reflect::get(&value, &JsValue::from_str("dateFormat"))?;
    if !df.is_undefined() && !df.is_null() {
        opts = opts.with_date_format(parse_iso8601_date_format(df)?);
    }
    let sep = js_sys::Reflect::get(&value, &JsValue::from_str("separator"))?;
    if !sep.is_undefined() && !sep.is_null() {
        opts = opts.with_separator(parse_iso8601_separator(sep)?);
    }
    let prec = js_sys::Reflect::get(&value, &JsValue::from_str("precision"))?;
    if !prec.is_undefined() && !prec.is_null() {
        opts = opts.with_precision(parse_iso8601_precision(prec)?);
    }
    let suf = js_sys::Reflect::get(&value, &JsValue::from_str("utcSuffix"))?;
    if !suf.is_undefined() && !suf.is_null() {
        opts = opts.with_utc_suffix(parse_iso8601_utc_suffix(suf)?);
    }
    Ok(opts)
}

// ---- ISO 8601 DateTime ------------------------------------------------------

/// Validated civil date-time parsed from an ISO 8601 or RFC 3339 string.
///
/// Any UTC offset and `24:00:00` end-of-day rollover have already been applied.
/// `Iso8601DateTime.toInstant` preserves the full split-Julian-date precision.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq)]
pub struct Iso8601DateTime {
    inner: CoreIso8601DateTime,
}

#[wasm_bindgen]
impl Iso8601DateTime {
    /// Parse a complete ISO 8601 / RFC 3339 timestamp string in `scale`.
    ///
    /// A UTC offset (`Z`, `±hh:mm`, `±hhmm`) is accepted only with `TimeScale.Utc`
    /// and converted to UTC; non-UTC scales reject any offset with
    /// `Iso8601Error` (`OFFSET_REQUIRES_UTC`) carrying the byte `position`.
    pub fn parse(
        text: &str,
        #[wasm_bindgen(unchecked_param_type = "TimeScale")] scale: f64,
        #[wasm_bindgen(unchecked_optional_param_type = "Iso8601ParseOptionsInput | null")]
        options: JsValue,
    ) -> Result<Iso8601DateTime, JsValue> {
        let scale: CoreTimeScale = time_scale_arg(scale)?.into();
        let options = parse_iso8601_options(options)?;
        let inner = CoreIso8601DateTime::parse(text, scale, options).map_err(iso8601_error)?;
        Ok(Self { inner })
    }

    /// Time scale supplied by the caller.
    #[wasm_bindgen(getter)]
    pub fn scale(&self) -> TimeScale {
        self.inner.scale.into()
    }

    /// Proleptic Gregorian year (`0..=9999`), after offset and `24:00:00` normalization.
    #[wasm_bindgen(getter)]
    pub fn year(&self) -> i32 {
        self.inner.year
    }

    /// Calendar month (`1..=12`).
    #[wasm_bindgen(getter)]
    pub fn month(&self) -> u8 {
        self.inner.month
    }

    /// Day of month (`1..=31`).
    #[wasm_bindgen(getter)]
    pub fn day(&self) -> u8 {
        self.inner.day
    }

    /// Hour of day (`0..=23`).
    #[wasm_bindgen(getter)]
    pub fn hour(&self) -> u8 {
        self.inner.hour
    }

    /// Minute of hour (`0..=59`).
    #[wasm_bindgen(getter)]
    pub fn minute(&self) -> u8 {
        self.inner.minute
    }

    /// Whole second of minute (`0..=60`).
    #[wasm_bindgen(getter)]
    pub fn second(&self) -> u8 {
        self.inner.second
    }

    /// Fractional second in attoseconds (`0n..1000000000000000000n`) as a `bigint`.
    #[wasm_bindgen(getter)]
    pub fn attosecond(&self) -> u64 {
        self.inner.attosecond
    }

    /// Parsed UTC offset in signed minutes (`0` for `Z`), or `undefined` when absent.
    #[wasm_bindgen(getter, js_name = offsetMinutes)]
    pub fn offset_minutes(&self) -> Option<i16> {
        self.inner.offset_minutes
    }

    /// `true` if the input used an ordinal date (`YYYY-DDD`).
    #[wasm_bindgen(getter, js_name = wasOrdinal)]
    pub fn was_ordinal(&self) -> bool {
        self.inner.was_ordinal
    }

    /// `true` if the input used `24:00:00` end-of-day notation.
    #[wasm_bindgen(getter, js_name = wasEndOfDay)]
    pub fn was_end_of_day(&self) -> bool {
        self.inner.was_end_of_day
    }

    /// Return the full-precision scale-tagged [`ClockInstant`].
    #[wasm_bindgen(js_name = toInstant)]
    pub fn to_instant(&self) -> ClockInstant {
        ClockInstant(self.inner.to_instant())
    }

    /// One-based ordinal day of the year (`1..=366`).
    #[wasm_bindgen(js_name = dayOfYear)]
    pub fn day_of_year(&self) -> u16 {
        self.inner.day_of_year()
    }

    /// Resolve astronomical [`TimeScales`] (UT1, TT, TDB) from this timestamp.
    #[wasm_bindgen(js_name = toTimeScales)]
    pub fn to_time_scales(&self) -> Result<TimeScales, JsValue> {
        let inner = self
            .inner
            .to_time_scales()
            .map_err(crate::frames::coverage_error)?;
        Ok(TimeScales::from_core(inner))
    }

    /// Compare two parsed ISO 8601 timestamps for exact equality.
    pub fn equals(&self, other: &Iso8601DateTime) -> bool {
        self.inner == other.inner
    }
}

/// Parse a complete ISO 8601 / RFC 3339 timestamp string into a [`ClockInstant`].
#[wasm_bindgen(js_name = parseIso8601)]
pub fn parse_iso8601(
    text: &str,
    #[wasm_bindgen(unchecked_param_type = "TimeScale")] scale: f64,
    #[wasm_bindgen(unchecked_optional_param_type = "Iso8601ParseOptionsInput | null")]
    options: JsValue,
) -> Result<ClockInstant, JsValue> {
    let scale: CoreTimeScale = time_scale_arg(scale)?.into();
    let options = parse_iso8601_options(options)?;
    let instant = CoreInstant::parse_iso8601(text, scale, options).map_err(iso8601_error)?;
    Ok(ClockInstant(instant))
}

/// Format a [`ClockInstant`] as ISO 8601 with a fixed number of fractional digits (`0..=18`).
#[wasm_bindgen(js_name = formatIso8601)]
pub fn format_iso8601(instant: &ClockInstant, fractional_digits: f64) -> Result<String, JsValue> {
    let digits = u8_arg(fractional_digits, "fractionalDigits")?;
    instant.0.to_iso8601(digits).map_err(iso8601_error)
}

/// Format a [`ClockInstant`] as shortest bit-exact full-precision ISO 8601 text.
#[wasm_bindgen(js_name = formatIso8601FullPrecision)]
pub fn format_iso8601_full_precision(instant: &ClockInstant) -> Result<String, JsValue> {
    instant.0.to_iso8601_full_precision().map_err(iso8601_error)
}

/// Format a [`ClockInstant`] as ISO 8601 / RFC 3339 text with explicit options.
#[wasm_bindgen(js_name = formatIso8601WithOptions)]
pub fn format_iso8601_with_options(
    instant: &ClockInstant,
    #[wasm_bindgen(unchecked_optional_param_type = "Iso8601FormatOptionsInput | null")]
    options: JsValue,
) -> Result<String, JsValue> {
    let options = parse_iso8601_format_options(options)?;
    instant
        .0
        .to_iso8601_with_options(options)
        .map_err(iso8601_error)
}

// ---- GPS Coordinate Seconds, Days, and Modified Julian Date Split -----------

/// Scale-dependent continuous seconds elapsed since `1980-01-06T00:00:00`
/// split into whole seconds (`bigint`) and sub-second fraction in `[0, 1)`.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq)]
pub struct GpsCoordSeconds {
    pub(crate) inner: CoreGpsCoordSeconds,
}

#[wasm_bindgen]
impl GpsCoordSeconds {
    /// Construct and validate split GPS coordinate seconds.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_param_type = "TimeScale")] scale: f64,
        #[wasm_bindgen(unchecked_param_type = "bigint")] whole_s: JsValue,
        frac_s: f64,
    ) -> Result<GpsCoordSeconds, JsValue> {
        let scale: CoreTimeScale = time_scale_arg(scale)?.into();
        let whole_s = i64_bigint(whole_s, "wholeS")?;
        let inner = CoreGpsCoordSeconds::new(scale, whole_s, frac_s).map_err(time_model_error)?;
        Ok(Self { inner })
    }

    /// Split a finite floating-point GPS coordinate seconds value.
    #[wasm_bindgen(js_name = fromSeconds)]
    pub fn from_seconds(
        #[wasm_bindgen(unchecked_param_type = "TimeScale")] scale: f64,
        seconds: f64,
    ) -> Result<GpsCoordSeconds, JsValue> {
        let scale: CoreTimeScale = time_scale_arg(scale)?.into();
        let inner = CoreGpsCoordSeconds::from_seconds(scale, seconds).map_err(time_model_error)?;
        Ok(Self { inner })
    }

    /// Extract scale-dependent split GPS coordinate seconds from a [`ClockInstant`].
    #[wasm_bindgen(js_name = fromInstant)]
    pub fn from_instant(instant: &ClockInstant) -> Result<GpsCoordSeconds, JsValue> {
        let inner = CoreGpsCoordSeconds::from_instant(instant.0).map_err(time_model_error)?;
        Ok(Self { inner })
    }

    #[wasm_bindgen(getter)]
    pub fn scale(&self) -> TimeScale {
        self.inner.scale.into()
    }

    #[wasm_bindgen(getter, js_name = wholeS)]
    pub fn whole_s(&self) -> i64 {
        self.inner.whole_s
    }

    #[wasm_bindgen(getter, js_name = fracS)]
    pub fn frac_s(&self) -> f64 {
        self.inner.frac_s
    }

    /// Recombine into a single `number`, rounded once to nearest (ties to even).
    #[wasm_bindgen(js_name = toSeconds)]
    pub fn to_seconds(&self) -> f64 {
        self.inner.to_seconds()
    }

    /// Convert to a scale-tagged [`ClockInstant`] at full split-Julian-date precision.
    #[wasm_bindgen(js_name = toInstant)]
    pub fn to_instant(&self) -> Result<ClockInstant, JsValue> {
        self.inner
            .to_instant()
            .map(ClockInstant)
            .map_err(time_model_error)
    }

    pub fn equals(&self, other: &GpsCoordSeconds) -> bool {
        self.inner == other.inner
    }
}

/// Scale-dependent continuous days elapsed since `1980-01-06T00:00:00`
/// split into whole days (`bigint`) and day fraction in `[0, 1)`.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq)]
pub struct GpsCoordDays {
    pub(crate) inner: CoreGpsCoordDays,
}

#[wasm_bindgen]
impl GpsCoordDays {
    /// Construct and validate split GPS coordinate days.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_param_type = "TimeScale")] scale: f64,
        #[wasm_bindgen(unchecked_param_type = "bigint")] days: JsValue,
        fraction: f64,
    ) -> Result<GpsCoordDays, JsValue> {
        let scale: CoreTimeScale = time_scale_arg(scale)?.into();
        let days = i64_bigint(days, "days")?;
        let inner = CoreGpsCoordDays::new(scale, days, fraction).map_err(time_model_error)?;
        Ok(Self { inner })
    }

    /// Extract scale-dependent split GPS coordinate days from a [`ClockInstant`].
    #[wasm_bindgen(js_name = fromInstant)]
    pub fn from_instant(instant: &ClockInstant) -> Result<GpsCoordDays, JsValue> {
        let inner = CoreGpsCoordDays::from_instant(instant.0).map_err(time_model_error)?;
        Ok(Self { inner })
    }

    #[wasm_bindgen(getter)]
    pub fn scale(&self) -> TimeScale {
        self.inner.scale.into()
    }

    #[wasm_bindgen(getter)]
    pub fn days(&self) -> i64 {
        self.inner.days
    }

    #[wasm_bindgen(getter)]
    pub fn fraction(&self) -> f64 {
        self.inner.fraction
    }

    /// Recombine into a single `number` day count, rounded once to nearest.
    #[wasm_bindgen(js_name = toDays)]
    pub fn to_days(&self) -> f64 {
        self.inner.to_days()
    }

    /// Convert to a scale-tagged [`ClockInstant`] at full split-Julian-date precision.
    #[wasm_bindgen(js_name = toInstant)]
    pub fn to_instant(&self) -> Result<ClockInstant, JsValue> {
        self.inner
            .to_instant()
            .map(ClockInstant)
            .map_err(time_model_error)
    }

    pub fn equals(&self, other: &GpsCoordDays) -> bool {
        self.inner == other.inner
    }
}

/// Scale-dependent two-part Modified Julian Date (`MJD = JD - 2400000.5`).
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq)]
pub struct ModifiedJulianDateSplit {
    pub(crate) inner: CoreModifiedJulianDateSplit,
}

#[wasm_bindgen]
impl ModifiedJulianDateSplit {
    /// Construct and validate a two-part Modified Julian Date.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_param_type = "TimeScale")] scale: f64,
        mjd_whole: f64,
        fraction: f64,
    ) -> Result<ModifiedJulianDateSplit, JsValue> {
        let scale: CoreTimeScale = time_scale_arg(scale)?.into();
        let inner = CoreModifiedJulianDateSplit::new(scale, mjd_whole, fraction)
            .map_err(time_model_error)?;
        Ok(Self { inner })
    }

    /// Extract a two-part Modified Julian Date from a [`ClockInstant`].
    #[wasm_bindgen(js_name = fromInstant)]
    pub fn from_instant(instant: &ClockInstant) -> Result<ModifiedJulianDateSplit, JsValue> {
        let inner =
            CoreModifiedJulianDateSplit::from_instant(instant.0).map_err(time_model_error)?;
        Ok(Self { inner })
    }

    #[wasm_bindgen(getter)]
    pub fn scale(&self) -> TimeScale {
        self.inner.scale.into()
    }

    #[wasm_bindgen(getter, js_name = mjdWhole)]
    pub fn mjd_whole(&self) -> f64 {
        self.inner.mjd_whole
    }

    #[wasm_bindgen(getter)]
    pub fn fraction(&self) -> f64 {
        self.inner.fraction
    }

    /// Recombine into a single `number` Modified Julian Date (`mjdWhole + fraction`).
    #[wasm_bindgen(js_name = toMjd)]
    pub fn to_mjd(&self) -> f64 {
        self.inner.to_mjd()
    }

    /// Convert to a scale-tagged [`ClockInstant`].
    #[wasm_bindgen(js_name = toInstant)]
    pub fn to_instant(&self) -> Result<ClockInstant, JsValue> {
        self.inner
            .to_instant()
            .map(ClockInstant)
            .map_err(time_model_error)
    }

    pub fn equals(&self, other: &ModifiedJulianDateSplit) -> bool {
        self.inner == other.inner
    }
}

// ---- CCSDS CDS & CUC Binary Time Codecs -------------------------------------

pub(crate) fn parse_cds_epoch(value: JsValue) -> Result<CoreCdsEpoch, JsValue> {
    if let Some(label) = value.as_string() {
        return match label.as_str() {
            "standard1958" => Ok(CoreCdsEpoch::Standard1958),
            other => Err(type_error(&format!(
                "invalid CdsEpoch {other:?}: expected \"standard1958\" or {{ kind: \"agency\", mjd }}"
            ))),
        };
    }
    if !value.is_object() || value.is_null() || crate::decode::is_array(&value)? {
        return Err(type_error(
            "CdsEpoch must be \"standard1958\" or a tagged object",
        ));
    }
    let kind = js_sys::Reflect::get(&value, &JsValue::from_str("kind"))?
        .as_string()
        .ok_or_else(|| type_error("CdsEpoch.kind must be \"standard1958\" or \"agency\""))?;
    match kind.as_str() {
        "standard1958" => {
            reject_unknown_keys(&value, "CdsEpoch", &["kind"])?;
            Ok(CoreCdsEpoch::Standard1958)
        }
        "agency" => {
            reject_unknown_keys(&value, "CdsEpoch", &["kind", "mjd"])?;
            let mjd_val = js_sys::Reflect::get(&value, &JsValue::from_str("mjd"))?;
            let mjd_num = mjd_val
                .as_f64()
                .ok_or_else(|| type_error("CdsEpoch.mjd must be a number"))?;
            let mjd = i32_arg(mjd_num, "CdsEpoch.mjd")?;
            Ok(CoreCdsEpoch::Agency { mjd })
        }
        other => Err(type_error(&format!(
            "invalid CdsEpoch.kind {other:?}: expected \"standard1958\" or \"agency\""
        ))),
    }
}

fn parse_cds_submillis(value: JsValue) -> Result<CoreCdsSubmillis, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(CoreCdsSubmillis::None);
    }
    if let Some(label) = value.as_string() {
        return match label.as_str() {
            "none" => Ok(CoreCdsSubmillis::None),
            other => Err(type_error(&format!(
                "invalid CdsSubmillis {other:?}: expected \"none\" or a tagged sub-millisecond object"
            ))),
        };
    }
    if !value.is_object() || crate::decode::is_array(&value)? {
        return Err(type_error(
            "CdsSubmillis must be \"none\", null, or a tagged object",
        ));
    }
    let kind = js_sys::Reflect::get(&value, &JsValue::from_str("kind"))?
        .as_string()
        .ok_or_else(|| {
            type_error("CdsSubmillis.kind must be \"none\", \"microseconds\", or \"picoseconds\"")
        })?;
    match kind.as_str() {
        "none" => {
            reject_unknown_keys(&value, "CdsSubmillis", &["kind"])?;
            Ok(CoreCdsSubmillis::None)
        }
        "microseconds" => {
            reject_unknown_keys(&value, "CdsSubmillis", &["kind", "value"])?;
            let v = js_sys::Reflect::get(&value, &JsValue::from_str("value"))?
                .as_f64()
                .ok_or_else(|| type_error("CdsSubmillis.value must be a number"))?;
            Ok(CoreCdsSubmillis::Microseconds(u16_arg(
                v,
                "CdsSubmillis.value",
            )?))
        }
        "picoseconds" => {
            reject_unknown_keys(&value, "CdsSubmillis", &["kind", "value"])?;
            let v = js_sys::Reflect::get(&value, &JsValue::from_str("value"))?
                .as_f64()
                .ok_or_else(|| type_error("CdsSubmillis.value must be a number"))?;
            Ok(CoreCdsSubmillis::Picoseconds(u32_arg(
                v,
                "CdsSubmillis.value",
            )?))
        }
        other => Err(type_error(&format!(
            "invalid CdsSubmillis.kind {other:?}: expected \"none\", \"microseconds\", or \"picoseconds\""
        ))),
    }
}

pub(crate) fn parse_cuc_epoch(value: JsValue) -> Result<CoreCucEpoch, JsValue> {
    if let Some(label) = value.as_string() {
        return match label.as_str() {
            "standard1958Tai" => Ok(CoreCucEpoch::Standard1958Tai),
            other => Err(type_error(&format!(
                "invalid CucEpoch {other:?}: expected \"standard1958Tai\" or {{ kind: \"agency\", scale, epochMjd }}"
            ))),
        };
    }
    if !value.is_object() || value.is_null() || crate::decode::is_array(&value)? {
        return Err(type_error(
            "CucEpoch must be \"standard1958Tai\" or a tagged object",
        ));
    }
    let kind = js_sys::Reflect::get(&value, &JsValue::from_str("kind"))?
        .as_string()
        .ok_or_else(|| type_error("CucEpoch.kind must be \"standard1958Tai\" or \"agency\""))?;
    match kind.as_str() {
        "standard1958Tai" => {
            reject_unknown_keys(&value, "CucEpoch", &["kind"])?;
            Ok(CoreCucEpoch::Standard1958Tai)
        }
        "agency" => {
            reject_unknown_keys(&value, "CucEpoch", &["kind", "scale", "epochMjd"])?;
            let scale_num = js_sys::Reflect::get(&value, &JsValue::from_str("scale"))?
                .as_f64()
                .ok_or_else(|| type_error("CucEpoch.scale must be a TimeScale"))?;
            let scale: CoreTimeScale = time_scale_arg(scale_num)?.into();
            let mjd_num = js_sys::Reflect::get(&value, &JsValue::from_str("epochMjd"))?
                .as_f64()
                .ok_or_else(|| type_error("CucEpoch.epochMjd must be a number"))?;
            let epoch_mjd = i32_arg(mjd_num, "CucEpoch.epochMjd")?;
            Ok(CoreCucEpoch::Agency { scale, epoch_mjd })
        }
        other => Err(type_error(&format!(
            "invalid CucEpoch.kind {other:?}: expected \"standard1958Tai\" or \"agency\""
        ))),
    }
}

/// Decoded 1-octet preamble field (P-field) for CCSDS Day Segmented (CDS) time.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct CcsdsCdsPField {
    inner: CoreCcsdsCdsPField,
}

#[wasm_bindgen]
impl CcsdsCdsPField {
    /// Construct a CDS P-field descriptor.
    #[wasm_bindgen(constructor)]
    pub fn new(
        agency_epoch: bool,
        #[wasm_bindgen(unchecked_param_type = "CdsDayWidth")] day_width: f64,
        #[wasm_bindgen(unchecked_param_type = "CdsSubmillisResolution")] submillis_resolution: f64,
    ) -> Result<CcsdsCdsPField, JsValue> {
        let day_width = parse_cds_day_width(day_width, "dayWidth")?;
        let submillis_resolution =
            parse_cds_submillis_resolution(submillis_resolution, "submillisResolution")?;
        Ok(Self {
            inner: CoreCcsdsCdsPField::new(agency_epoch, day_width, submillis_resolution),
        })
    }

    /// Decode a 1-octet CDS P-field byte.
    #[wasm_bindgen(js_name = fromByte)]
    pub fn from_byte(byte: f64) -> Result<CcsdsCdsPField, JsValue> {
        let byte = u8_arg(byte, "byte")?;
        let inner = CoreCcsdsCdsPField::from_byte(byte).map_err(ccsds_time_error)?;
        Ok(Self { inner })
    }

    #[wasm_bindgen(getter, js_name = agencyEpoch)]
    pub fn agency_epoch(&self) -> bool {
        self.inner.agency_epoch
    }

    #[wasm_bindgen(getter, js_name = dayWidth)]
    pub fn day_width(&self) -> CdsDayWidth {
        self.inner.day_width.into()
    }

    #[wasm_bindgen(getter, js_name = submillisResolution)]
    pub fn submillis_resolution(&self) -> CdsSubmillisResolution {
        self.inner.submillis_resolution.into()
    }

    /// Encode this P-field descriptor to its wire byte.
    #[wasm_bindgen(js_name = toByte)]
    pub fn to_byte(&self) -> u8 {
        self.inner.to_byte()
    }

    /// Exact byte length of the accompanying CDS T-field (`6..=11`).
    #[wasm_bindgen(js_name = tFieldLen)]
    pub fn t_field_len(&self) -> usize {
        self.inner.t_field_len()
    }

    pub fn equals(&self, other: &CcsdsCdsPField) -> bool {
        self.inner == other.inner
    }
}

/// CCSDS 301.0-B-4 Day Segmented (CDS) UTC timestamp.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct CcsdsCdsTime {
    pub(crate) inner: CoreCcsdsCdsTime,
}

#[wasm_bindgen]
impl CcsdsCdsTime {
    /// Construct and validate a CCSDS CDS timestamp.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_param_type = "CdsEpochInput")] epoch: JsValue,
        #[wasm_bindgen(unchecked_param_type = "CdsDayWidth")] day_width: f64,
        days: f64,
        millis_of_day: f64,
        #[wasm_bindgen(unchecked_optional_param_type = "CdsSubmillisInput")] sub_millis: JsValue,
    ) -> Result<CcsdsCdsTime, JsValue> {
        let epoch = parse_cds_epoch(epoch)?;
        let day_width = parse_cds_day_width(day_width, "dayWidth")?;
        let days = u32_arg(days, "days")?;
        let millis_of_day = u32_arg(millis_of_day, "millisOfDay")?;
        let sub_millis = parse_cds_submillis(sub_millis)?;
        let inner = CoreCcsdsCdsTime::new(epoch, day_width, days, millis_of_day, sub_millis)
            .map_err(ccsds_time_error)?;
        Ok(Self { inner })
    }

    /// Convert a UTC [`ClockInstant`] into a CCSDS CDS timestamp.
    #[wasm_bindgen(js_name = fromInstant)]
    pub fn from_instant(
        instant: &ClockInstant,
        #[wasm_bindgen(unchecked_param_type = "CdsEpochInput")] epoch: JsValue,
        #[wasm_bindgen(unchecked_param_type = "CdsDayWidth")] day_width: f64,
        #[wasm_bindgen(unchecked_param_type = "CdsSubmillisResolution")] resolution: f64,
    ) -> Result<CcsdsCdsTime, JsValue> {
        let epoch = parse_cds_epoch(epoch)?;
        let day_width = parse_cds_day_width(day_width, "dayWidth")?;
        let resolution = parse_cds_submillis_resolution(resolution, "resolution")?;
        let inner = CoreCcsdsCdsTime::from_instant(instant.0, epoch, day_width, resolution)
            .map_err(ccsds_time_error)?;
        Ok(Self { inner })
    }

    #[wasm_bindgen(getter, unchecked_return_type = "CdsEpochValue")]
    pub fn epoch(&self) -> Result<JsValue, JsValue> {
        let val = match self.inner.epoch {
            CoreCdsEpoch::Standard1958 => json!({ "kind": "standard1958" }),
            CoreCdsEpoch::Agency { mjd } => json!({ "kind": "agency", "mjd": mjd }),
            _ => json!({ "kind": "standard1958" }),
        };
        to_plain_js(&val, "CdsEpoch")
    }

    #[wasm_bindgen(getter, js_name = epochMjd)]
    pub fn epoch_mjd(&self) -> i32 {
        self.inner.epoch_mjd()
    }

    #[wasm_bindgen(getter, js_name = isAgencyEpoch)]
    pub fn is_agency_epoch(&self) -> bool {
        self.inner.epoch.is_agency()
    }

    #[wasm_bindgen(getter, js_name = dayWidth)]
    pub fn day_width(&self) -> CdsDayWidth {
        self.inner.day_width.into()
    }

    #[wasm_bindgen(getter)]
    pub fn days(&self) -> u32 {
        self.inner.days
    }

    #[wasm_bindgen(getter, js_name = millisOfDay)]
    pub fn millis_of_day(&self) -> u32 {
        self.inner.millis_of_day
    }

    #[wasm_bindgen(getter, js_name = subMillis, unchecked_return_type = "CdsSubmillisValue")]
    pub fn sub_millis(&self) -> Result<JsValue, JsValue> {
        let val = match self.inner.sub_millis {
            CoreCdsSubmillis::None => json!({ "kind": "none" }),
            CoreCdsSubmillis::Microseconds(v) => json!({ "kind": "microseconds", "value": v }),
            CoreCdsSubmillis::Picoseconds(v) => json!({ "kind": "picoseconds", "value": v }),
            _ => json!({ "kind": "none" }),
        };
        to_plain_js(&val, "CdsSubmillis")
    }

    #[wasm_bindgen(getter, js_name = submillisResolution)]
    pub fn submillis_resolution(&self) -> CdsSubmillisResolution {
        self.inner.sub_millis.resolution().into()
    }

    #[wasm_bindgen(js_name = pField)]
    pub fn p_field(&self) -> CcsdsCdsPField {
        CcsdsCdsPField {
            inner: self.inner.p_field(),
        }
    }

    #[wasm_bindgen(js_name = pFieldByte)]
    pub fn p_field_byte(&self) -> u8 {
        self.inner.p_field_byte()
    }

    /// Convert to a UTC [`ClockInstant`] at full split-Julian-date precision.
    #[wasm_bindgen(js_name = toInstant)]
    pub fn to_instant(&self) -> Result<ClockInstant, JsValue> {
        self.inner
            .to_instant()
            .map(ClockInstant)
            .map_err(ccsds_time_error)
    }

    pub fn equals(&self, other: &CcsdsCdsTime) -> bool {
        self.inner == other.inner
    }
}

/// Decode a CCSDS 301.0-B-4 Day Segmented (CDS) binary timestamp.
#[wasm_bindgen(js_name = decodeCcsdsCds)]
pub fn decode_ccsds_cds(
    bytes: &[u8],
    implicit_p_field: Option<f64>,
    agency_epoch_mjd: Option<f64>,
) -> Result<CcsdsCdsTime, JsValue> {
    let implicit_p_field = implicit_p_field
        .map(|v| u8_arg(v, "implicitPField"))
        .transpose()?;
    let agency_epoch_mjd = opt_i32_arg(agency_epoch_mjd, "agencyEpochMjd")?;
    let inner = core_decode_ccsds_cds(bytes, implicit_p_field, agency_epoch_mjd)
        .map_err(ccsds_time_error)?;
    Ok(CcsdsCdsTime { inner })
}

/// Encode a CCSDS 301.0-B-4 Day Segmented (CDS) timestamp into big-endian bytes.
#[wasm_bindgen(js_name = encodeCcsdsCds)]
pub fn encode_ccsds_cds(time: &CcsdsCdsTime, include_p_field: bool) -> Result<Vec<u8>, JsValue> {
    core_encode_ccsds_cds(time.inner, include_p_field).map_err(ccsds_time_error)
}

/// Decoded 1- or 2-octet preamble field (P-field) for CCSDS Unsegmented (CUC) time.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct CcsdsCucPField {
    inner: CoreCcsdsCucPField,
}

#[wasm_bindgen]
impl CcsdsCucPField {
    /// Construct and validate a CUC P-field descriptor.
    ///
    /// `coarseOctets` lies in `1..=7`, `fineOctets` in `0..=10`, and optional
    /// `agencyReservedBits` in `0..=3` (default `0`).
    #[wasm_bindgen(constructor)]
    pub fn new(
        agency_epoch: bool,
        coarse_octets: f64,
        fine_octets: f64,
        agency_reserved_bits: Option<f64>,
    ) -> Result<CcsdsCucPField, JsValue> {
        let coarse_octets = u8_arg(coarse_octets, "coarseOctets")?;
        let fine_octets = u8_arg(fine_octets, "fineOctets")?;
        let agency_reserved_bits = agency_reserved_bits
            .map(|v| u8_arg(v, "agencyReservedBits"))
            .transpose()?
            .unwrap_or(0);
        let mut inner = CoreCcsdsCucPField::new(agency_epoch, coarse_octets, fine_octets)
            .map_err(ccsds_time_error)?;
        inner.agency_reserved_bits = agency_reserved_bits;
        // Validate agency_reserved_bits via the engine's encoder validation.
        inner.to_bytes().map_err(ccsds_time_error)?;
        Ok(Self { inner })
    }

    /// Decode a 1- or 2-octet CUC P-field from the front of `bytes`.
    /// Returns `{ pField, length }`.
    #[wasm_bindgen(js_name = fromBytes, unchecked_return_type = "CcsdsCucPFieldDecodeResult")]
    pub fn from_bytes(bytes: &[u8]) -> Result<JsValue, JsValue> {
        let (inner, len) = CoreCcsdsCucPField::from_bytes(bytes).map_err(ccsds_time_error)?;
        let p_field = JsValue::from(CcsdsCucPField { inner });
        let length = JsValue::from_f64(len as f64);
        crate::error::result_object(
            &[("pField", &p_field), ("length", &length)],
            "CcsdsCucPField decode result",
        )
    }

    #[wasm_bindgen(getter, js_name = agencyEpoch)]
    pub fn agency_epoch(&self) -> bool {
        self.inner.agency_epoch
    }

    #[wasm_bindgen(getter, js_name = coarseOctets)]
    pub fn coarse_octets(&self) -> u8 {
        self.inner.coarse_octets
    }

    #[wasm_bindgen(getter, js_name = fineOctets)]
    pub fn fine_octets(&self) -> u8 {
        self.inner.fine_octets
    }

    #[wasm_bindgen(getter, js_name = agencyReservedBits)]
    pub fn agency_reserved_bits(&self) -> u8 {
        self.inner.agency_reserved_bits
    }

    /// Encode this CUC P-field descriptor to 1 or 2 wire octets.
    #[wasm_bindgen(js_name = toBytes)]
    pub fn to_bytes(&self) -> Result<Vec<u8>, JsValue> {
        self.inner.to_bytes().map_err(ccsds_time_error)
    }

    /// Exact byte length of the accompanying CUC T-field (`1..=17`).
    #[wasm_bindgen(js_name = tFieldLen)]
    pub fn t_field_len(&self) -> usize {
        self.inner.t_field_len()
    }

    pub fn equals(&self, other: &CcsdsCucPField) -> bool {
        self.inner == other.inner
    }
}

/// CCSDS 301.0-B-4 Unsegmented (CUC) binary timestamp.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct CcsdsCucTime {
    pub(crate) inner: CoreCcsdsCucTime,
}

#[wasm_bindgen]
impl CcsdsCucTime {
    /// Construct and validate a CCSDS CUC timestamp.
    ///
    /// `coarseSeconds` and `fineFraction` are unsigned `bigint` values so
    /// 7-octet coarse counters and 10-octet fine counters preserve every bit.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_param_type = "CucEpochInput")] epoch: JsValue,
        coarse_octets: f64,
        fine_octets: f64,
        #[wasm_bindgen(unchecked_param_type = "bigint")] coarse_seconds: JsValue,
        #[wasm_bindgen(unchecked_param_type = "bigint")] fine_fraction: JsValue,
    ) -> Result<CcsdsCucTime, JsValue> {
        let epoch = parse_cuc_epoch(epoch)?;
        let coarse_octets = u8_arg(coarse_octets, "coarseOctets")?;
        let fine_octets = u8_arg(fine_octets, "fineOctets")?;
        let coarse_seconds = u64_bigint(coarse_seconds, "coarseSeconds")?;
        let fine_fraction = u128_bigint(fine_fraction, "fineFraction")?;
        let inner = CoreCcsdsCucTime::new(
            epoch,
            coarse_octets,
            fine_octets,
            coarse_seconds,
            fine_fraction,
        )
        .map_err(ccsds_time_error)?;
        Ok(Self { inner })
    }

    /// Convert a continuous-scale [`ClockInstant`] into a CCSDS CUC timestamp.
    #[wasm_bindgen(js_name = fromInstant)]
    pub fn from_instant(
        instant: &ClockInstant,
        #[wasm_bindgen(unchecked_param_type = "CucEpochInput")] epoch: JsValue,
        coarse_octets: f64,
        fine_octets: f64,
    ) -> Result<CcsdsCucTime, JsValue> {
        let epoch = parse_cuc_epoch(epoch)?;
        let coarse_octets = u8_arg(coarse_octets, "coarseOctets")?;
        let fine_octets = u8_arg(fine_octets, "fineOctets")?;
        let inner = CoreCcsdsCucTime::from_instant(instant.0, epoch, coarse_octets, fine_octets)
            .map_err(ccsds_time_error)?;
        Ok(Self { inner })
    }

    #[wasm_bindgen(getter, unchecked_return_type = "CucEpochValue")]
    pub fn epoch(&self) -> Result<JsValue, JsValue> {
        let val = match self.inner.epoch {
            CoreCucEpoch::Standard1958Tai => json!({ "kind": "standard1958Tai" }),
            CoreCucEpoch::Agency { scale, epoch_mjd } => json!({
                "kind": "agency",
                "scale": TimeScale::from(scale) as u32,
                "epochMjd": epoch_mjd,
            }),
            _ => json!({ "kind": "standard1958Tai" }),
        };
        to_plain_js(&val, "CucEpoch")
    }

    #[wasm_bindgen(getter)]
    pub fn scale(&self) -> TimeScale {
        self.inner.epoch.scale().into()
    }

    #[wasm_bindgen(getter, js_name = epochMjd)]
    pub fn epoch_mjd(&self) -> i32 {
        self.inner.epoch.epoch_mjd()
    }

    #[wasm_bindgen(getter, js_name = isAgencyEpoch)]
    pub fn is_agency_epoch(&self) -> bool {
        self.inner.epoch.is_agency()
    }

    #[wasm_bindgen(getter, js_name = coarseOctets)]
    pub fn coarse_octets(&self) -> u8 {
        self.inner.coarse_octets
    }

    #[wasm_bindgen(getter, js_name = fineOctets)]
    pub fn fine_octets(&self) -> u8 {
        self.inner.fine_octets
    }

    #[wasm_bindgen(getter, js_name = coarseSeconds)]
    pub fn coarse_seconds(&self) -> u64 {
        self.inner.coarse_seconds
    }

    #[wasm_bindgen(getter, js_name = fineFraction)]
    pub fn fine_fraction(&self) -> u128 {
        self.inner.fine_fraction
    }

    #[wasm_bindgen(js_name = pField)]
    pub fn p_field(&self) -> Result<CcsdsCucPField, JsValue> {
        let inner = self.inner.p_field().map_err(ccsds_time_error)?;
        Ok(CcsdsCucPField { inner })
    }

    /// Convert to a continuous-scale [`ClockInstant`] at full split-Julian-date precision.
    #[wasm_bindgen(js_name = toInstant)]
    pub fn to_instant(&self) -> Result<ClockInstant, JsValue> {
        self.inner
            .to_instant()
            .map(ClockInstant)
            .map_err(ccsds_time_error)
    }

    pub fn equals(&self, other: &CcsdsCucTime) -> bool {
        self.inner == other.inner
    }
}

fn parse_cuc_p_field_input(value: JsValue) -> Result<Option<CoreCcsdsCucPField>, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(None);
    }
    if !value.is_object() || crate::decode::is_array(&value)? {
        return Err(type_error(
            "implicitPField must be a CcsdsCucPField or an object",
        ));
    }
    reject_unknown_keys(
        &value,
        "CcsdsCucPField",
        &[
            "agencyEpoch",
            "coarseOctets",
            "fineOctets",
            "agencyReservedBits",
        ],
    )?;
    let agency_epoch = js_sys::Reflect::get(&value, &JsValue::from_str("agencyEpoch"))?
        .as_bool()
        .ok_or_else(|| type_error("implicitPField.agencyEpoch must be a boolean"))?;
    let coarse_octets = u8_arg(
        js_sys::Reflect::get(&value, &JsValue::from_str("coarseOctets"))?
            .as_f64()
            .ok_or_else(|| type_error("implicitPField.coarseOctets must be a number"))?,
        "implicitPField.coarseOctets",
    )?;
    let fine_octets = u8_arg(
        js_sys::Reflect::get(&value, &JsValue::from_str("fineOctets"))?
            .as_f64()
            .ok_or_else(|| type_error("implicitPField.fineOctets must be a number"))?,
        "implicitPField.fineOctets",
    )?;
    let reserved_val = js_sys::Reflect::get(&value, &JsValue::from_str("agencyReservedBits"))?;
    let agency_reserved_bits = if reserved_val.is_undefined() || reserved_val.is_null() {
        0
    } else {
        u8_arg(
            reserved_val
                .as_f64()
                .ok_or_else(|| type_error("implicitPField.agencyReservedBits must be a number"))?,
            "implicitPField.agencyReservedBits",
        )?
    };
    let mut p = CoreCcsdsCucPField::new(agency_epoch, coarse_octets, fine_octets)
        .map_err(ccsds_time_error)?;
    p.agency_reserved_bits = agency_reserved_bits;
    p.to_bytes().map_err(ccsds_time_error)?;
    Ok(Some(p))
}

fn parse_cuc_agency_epoch(value: JsValue) -> Result<Option<(CoreTimeScale, i32)>, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(None);
    }
    reject_unknown_keys(&value, "CucAgencyEpoch", &["scale", "epochMjd"])?;
    let scale_num = js_sys::Reflect::get(&value, &JsValue::from_str("scale"))?
        .as_f64()
        .ok_or_else(|| type_error("agencyEpoch.scale must be a TimeScale"))?;
    let scale: CoreTimeScale = time_scale_arg(scale_num)?.into();
    let mjd_num = js_sys::Reflect::get(&value, &JsValue::from_str("epochMjd"))?
        .as_f64()
        .ok_or_else(|| type_error("agencyEpoch.epochMjd must be a number"))?;
    let epoch_mjd = i32_arg(mjd_num, "agencyEpoch.epochMjd")?;
    Ok(Some((scale, epoch_mjd)))
}

/// Decode a CCSDS 301.0-B-4 Unsegmented (CUC) binary timestamp.
#[wasm_bindgen(js_name = decodeCcsdsCuc)]
pub fn decode_ccsds_cuc(
    bytes: &[u8],
    #[wasm_bindgen(unchecked_optional_param_type = "CcsdsCucPField | CcsdsCucPFieldInput | null")]
    implicit_p_field: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "CucAgencyEpochInput | null")]
    agency_epoch: JsValue,
) -> Result<CcsdsCucTime, JsValue> {
    let implicit_p_field = parse_cuc_p_field_input(implicit_p_field)?;
    let agency_epoch = parse_cuc_agency_epoch(agency_epoch)?;
    let inner =
        core_decode_ccsds_cuc(bytes, implicit_p_field, agency_epoch).map_err(ccsds_time_error)?;
    Ok(CcsdsCucTime { inner })
}

/// Encode a CCSDS 301.0-B-4 Unsegmented (CUC) timestamp into big-endian bytes.
#[wasm_bindgen(js_name = encodeCcsdsCuc)]
pub fn encode_ccsds_cuc(time: &CcsdsCucTime, include_p_field: bool) -> Result<Vec<u8>, JsValue> {
    core_encode_ccsds_cuc(time.inner, include_p_field).map_err(ccsds_time_error)
}

// ---- ClockInstant helper bridge (called by methods on ClockInstant) ---------

pub(crate) fn clock_instant_to_ccsds_cds(
    instant: CoreInstant,
    epoch: JsValue,
    day_width: f64,
    resolution: f64,
) -> Result<CcsdsCdsTime, JsValue> {
    let epoch = parse_cds_epoch(epoch)?;
    let day_width = parse_cds_day_width(day_width, "dayWidth")?;
    let resolution = parse_cds_submillis_resolution(resolution, "resolution")?;
    let inner = instant
        .to_ccsds_cds(epoch, day_width, resolution)
        .map_err(ccsds_time_error)?;
    Ok(CcsdsCdsTime { inner })
}

pub(crate) fn clock_instant_to_ccsds_cuc(
    instant: CoreInstant,
    epoch: JsValue,
    coarse_octets: f64,
    fine_octets: f64,
) -> Result<CcsdsCucTime, JsValue> {
    let epoch = parse_cuc_epoch(epoch)?;
    let coarse_octets = u8_arg(coarse_octets, "coarseOctets")?;
    let fine_octets = u8_arg(fine_octets, "fineOctets")?;
    let inner = instant
        .to_ccsds_cuc(epoch, coarse_octets, fine_octets)
        .map_err(ccsds_time_error)?;
    Ok(CcsdsCucTime { inner })
}

pub(crate) fn clock_instant_from_gps_coord_seconds(
    scale: f64,
    seconds: f64,
) -> Result<ClockInstant, JsValue> {
    let scale: CoreTimeScale = time_scale_arg(scale)?.into();
    CoreInstant::from_gps_coord_seconds(scale, seconds)
        .map(ClockInstant)
        .map_err(time_model_error)
}

pub(crate) fn clock_instant_gps_coord_seconds(instant: CoreInstant) -> Result<f64, JsValue> {
    instant.gps_coord_seconds().map_err(time_model_error)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sidereon_core::astro::time::TimeScale as S;

    #[test]
    fn iso8601_error_preserves_byte_position_across_variants() {
        let err = CoreIso8601DateTime::parse(
            "2026-01-01T00:00:00Z",
            S::Tai,
            CoreIso8601Options::default(),
        )
        .unwrap_err();
        assert_eq!(err.position(), Some(19));
        let err_bad = CoreIso8601DateTime::parse(
            "2026-02-30T00:00:00Z",
            S::Utc,
            CoreIso8601Options::default(),
        )
        .unwrap_err();
        assert!(err_bad.position().is_some());
    }
}
