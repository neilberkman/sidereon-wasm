//! Sans-IO parsers for IERS Earth orientation (`finals2000A`, `finals` IAU 1980,
//! EOP 20 C04, EOP 14 C04) and leap-second (`leap-seconds.list`,
//! `Leap_Second.dat`, `tai-utc.dat`) files, together with owned [`TimeTables`]
//! and conversions into Earth-orientation providers.
//!
//! All parsing, SHA-1 verification, flag resolution, and provider projections
//! delegate directly to `sidereon_core::astro::time::eop`.

use serde::{Deserialize, Serialize};
use serde_json::json;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

use sidereon_core::astro::data::iers::Ut1Entry;
use sidereon_core::astro::time::eop::{
    parse_eop_14_c04 as core_parse_eop_14_c04, parse_eop_20_c04 as core_parse_eop_20_c04,
    parse_finals2000a as core_parse_finals2000a, parse_finals_iau1980 as core_parse_finals_iau1980,
    parse_iers_leap_second_dat as core_parse_iers_leap_second_dat,
    parse_leap_seconds_list as core_parse_leap_seconds_list,
    parse_tai_utc_dat as core_parse_tai_utc_dat, C04ConversionOptions as CoreC04ConversionOptions,
    C04Row as CoreC04Row, C04Series as CoreC04Series, C04Table as CoreC04Table,
    CelestialPoleConvention as CoreCelestialPoleConvention, EopFileError as CoreEopFileError,
    EopFlag as CoreEopFlag, FinalsConversionOptions as CoreFinalsConversionOptions,
    FinalsRow as CoreFinalsRow, FinalsTable as CoreFinalsTable,
    FinalsValueSource as CoreFinalsValueSource,
    LeapSecondExpirationStatus as CoreLeapSecondExpirationStatus,
    LeapSecondFile as CoreLeapSecondFile, LeapSecondFileEntry as CoreLeapSecondFileEntry,
    LeapSecondFileFormat as CoreLeapSecondFileFormat, MissingFieldPolicy as CoreMissingFieldPolicy,
};
use sidereon_core::astro::time::scales::{LeapSecondEntry, TimeTables as CoreTimeTables};

use crate::earth_orientation::{
    Iers2010EarthOrientationProvider, Iers2010EopSample, PolarMotionSample,
    PolarMotionSeriesEarthOrientationProvider,
};
use crate::error::{
    enum_arg, i32_arg, index_arg, range_error, reject_unknown_keys, to_plain_js, type_error,
    typed_error,
};
use crate::frames::coverage_error;
use crate::label::upper_snake_variant;

#[wasm_bindgen(typescript_custom_section)]
const TS_EOP: &str = r#"
export type MissingFieldPolicyLike = MissingFieldPolicy | "keep" | "skipRow" | "zero";

export interface FinalsConversionOptions {
  preferBulletinB?: boolean | null;
  includePredictions?: boolean | null;
  /** Rows without LOD; "keep" by default. */
  missingLod?: MissingFieldPolicyLike | null;
  /** Rows without dX/dY; "keep" by default. */
  missingCelestialPole?: MissingFieldPolicyLike | null;
}

export interface C04ConversionOptions {
  usePoleRates?: boolean | null;
  /** Rows without LOD; "keep" by default. */
  missingLod?: MissingFieldPolicyLike | null;
  /** Rows without dX/dY; "keep" by default. */
  missingCelestialPole?: MissingFieldPolicyLike | null;
}

export interface Ut1Entry {
  mjd: number;
  ut1Utc: number;
}

export interface LeapSecondEntry {
  mjd: number;
  taiUtc: number;
}

export interface LeapSecondTableSummary {
  source: string;
  firstMjd: number;
  lastMjd: number;
  entries: number;
}

export interface Ut1CoverageSummary {
  source: string;
  firstMjd: number;
  lastMjd: number;
  firstJdTt: number;
  lastJdTt: number;
  entries: number;
}

export interface ResolvedScalarValue {
  value: number;
  source: FinalsValueSource;
  sourceLabel: string;
}

export interface ResolvedPairValue {
  values: [number, number];
  source: FinalsValueSource;
  sourceLabel: string;
}

export interface FinalsRow {
  year: number;
  month: number;
  day: number;
  mjd: number;
  mjdUtc: number;
  pmFlagA: EopFlag | null;
  pmXAArcsec: number | null;
  pmXASigmaArcsec: number | null;
  pmYAArcsec: number | null;
  pmYASigmaArcsec: number | null;
  ut1FlagA: EopFlag | null;
  ut1UtcAS: number | null;
  ut1UtcASigmaS: number | null;
  lodAMs: number | null;
  lodASigmaMs: number | null;
  celestialFlagA: EopFlag | null;
  dxAMas: number | null;
  dxASigmaMas: number | null;
  dyAMas: number | null;
  dyASigmaMas: number | null;
  dpsiAMas: number | null;
  dpsiASigmaMas: number | null;
  depsAMas: number | null;
  depsASigmaMas: number | null;
  pmXBArcsec: number | null;
  pmYBArcsec: number | null;
  ut1UtcBS: number | null;
  dxBMas: number | null;
  dyBMas: number | null;
  dpsiBMas: number | null;
  depsBMas: number | null;
}

export interface C04Row {
  year: number;
  month: number;
  day: number;
  hour: number;
  mjd: number;
  mjdUtc: number;
  pmXArcsec: number | null;
  pmXSigmaArcsec: number | null;
  pmYArcsec: number | null;
  pmYSigmaArcsec: number | null;
  ut1UtcS: number | null;
  ut1UtcSigmaS: number | null;
  lodS: number | null;
  lodSigmaS: number | null;
  dxArcsec: number | null;
  dxSigmaArcsec: number | null;
  dyArcsec: number | null;
  dySigmaArcsec: number | null;
  dpsiArcsec: number | null;
  dpsiSigmaArcsec: number | null;
  depsArcsec: number | null;
  depsSigmaArcsec: number | null;
  pmXRateArcsecPerDay: number | null;
  pmXRateSigmaArcsecPerDay: number | null;
  pmYRateArcsecPerDay: number | null;
  pmYRateSigmaArcsecPerDay: number | null;
}

export interface LeapSecondFileEntry {
  mjdUtc: number;
  year: number;
  month: number;
  day: number;
  taiUtcS: number;
  ntpSeconds: string | null;
  driftRefMjd: number | null;
  driftRateSPerDay: number | null;
}

export interface LeapSecondExpiresDate {
  year: number;
  month: number;
  day: number;
}

export type LeapSecondExpirationStatus =
  | { kind: "valid"; expiresMjd: number }
  | { kind: "expired"; expiresMjd: number; daysExpired: number }
  | { kind: "unspecified" };

export type EopFileErrorDetail =
  | { kind: "NOT_UTF8" }
  | { kind: "EMPTY" }
  | { kind: "MALFORMED_LINE"; line: number; reason: string }
  | { kind: "NON_FINITE"; line: number; field: string }
  | { kind: "MISSING_CHECKSUM" }
  | { kind: "CHECKSUM_MISMATCH"; line: number; expected: string; computed: string }
  | { kind: "NON_MONOTONIC_EPOCH"; line: number; reason: string }
  | { kind: "CONVERSION"; reason: string }
  | { kind: string };
"#;

/// Quality / prediction flag carried by Bulletin A columns in IERS `finals*` files.
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum EopFlag {
    /// IERS final or rapid combined value (`'I'`).
    Final,
    /// IERS predicted value (`'P'`).
    Predicted,
}

impl From<CoreEopFlag> for EopFlag {
    fn from(flag: CoreEopFlag) -> Self {
        match flag {
            CoreEopFlag::Final => Self::Final,
            CoreEopFlag::Predicted => Self::Predicted,
            _ => Self::Predicted,
        }
    }
}

/// Stable string label for an [`EopFlag`] value.
#[wasm_bindgen(js_name = eopFlagLabel)]
pub fn eop_flag_label(
    #[wasm_bindgen(unchecked_param_type = "EopFlag")] flag: f64,
) -> Result<String, JsValue> {
    let flag = enum_arg(
        flag,
        "flag",
        "EopFlag",
        &[EopFlag::Final, EopFlag::Predicted],
    )?;
    Ok(match flag {
        EopFlag::Final => "final",
        EopFlag::Predicted => "predicted",
    }
    .to_owned())
}

/// Source class of a resolved parameter from an IERS `finals*` row.
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FinalsValueSource {
    /// Bulletin B final combined value.
    BulletinB,
    /// Bulletin A final or rapid value (`'I'`).
    BulletinAFinal,
    /// Bulletin A predicted value (`'P'`).
    BulletinAPredicted,
}

impl From<CoreFinalsValueSource> for FinalsValueSource {
    fn from(src: CoreFinalsValueSource) -> Self {
        match src {
            CoreFinalsValueSource::BulletinB => Self::BulletinB,
            CoreFinalsValueSource::BulletinAFinal => Self::BulletinAFinal,
            CoreFinalsValueSource::BulletinAPredicted => Self::BulletinAPredicted,
            _ => Self::BulletinAPredicted,
        }
    }
}

fn finals_value_source_str(src: CoreFinalsValueSource) -> &'static str {
    match src {
        CoreFinalsValueSource::BulletinB => "bulletinB",
        CoreFinalsValueSource::BulletinAFinal => "bulletinAFinal",
        CoreFinalsValueSource::BulletinAPredicted => "bulletinAPredicted",
        _ => "unknown",
    }
}

/// Stable string label for a [`FinalsValueSource`] value.
#[wasm_bindgen(js_name = finalsValueSourceLabel)]
pub fn finals_value_source_label(
    #[wasm_bindgen(unchecked_param_type = "FinalsValueSource")] source: f64,
) -> Result<String, JsValue> {
    let source = enum_arg(
        source,
        "source",
        "FinalsValueSource",
        &[
            FinalsValueSource::BulletinB,
            FinalsValueSource::BulletinAFinal,
            FinalsValueSource::BulletinAPredicted,
        ],
    )?;
    Ok(match source {
        FinalsValueSource::BulletinB => "bulletinB",
        FinalsValueSource::BulletinAFinal => "bulletinAFinal",
        FinalsValueSource::BulletinAPredicted => "bulletinAPredicted",
    }
    .to_owned())
}

/// Precession-nutation celestial pole offset convention carried by an EOP file.
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CelestialPoleConvention {
    /// IAU 2000A / 2006 celestial intermediate pole offsets `dX`, `dY`.
    Iau2000A,
    /// IAU 1980 nutation in longitude and obliquity `dPsi`, `dEps`.
    Iau1980,
}

impl From<CoreCelestialPoleConvention> for CelestialPoleConvention {
    fn from(conv: CoreCelestialPoleConvention) -> Self {
        match conv {
            CoreCelestialPoleConvention::Iau2000A => Self::Iau2000A,
            CoreCelestialPoleConvention::Iau1980 => Self::Iau1980,
            _ => Self::Iau2000A,
        }
    }
}

/// Stable string label for a [`CelestialPoleConvention`] value.
#[wasm_bindgen(js_name = celestialPoleConventionLabel)]
pub fn celestial_pole_convention_label(
    #[wasm_bindgen(unchecked_param_type = "CelestialPoleConvention")] convention: f64,
) -> Result<String, JsValue> {
    let convention = enum_arg(
        convention,
        "convention",
        "CelestialPoleConvention",
        &[
            CelestialPoleConvention::Iau2000A,
            CelestialPoleConvention::Iau1980,
        ],
    )?;
    Ok(match convention {
        CelestialPoleConvention::Iau2000A => "iau2000A",
        CelestialPoleConvention::Iau1980 => "iau1980",
    }
    .to_owned())
}

/// Policy for blank optional columns (`LOD` or `dX`/`dY`) when building
/// [`Iers2010EopSample`] values.
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MissingFieldPolicy {
    /// Skip any row where the optional field is blank.
    SkipRow,
    /// Substitute `0.0` for the blank optional field.
    Zero,
    /// Keep the row and leave the value missing (the default). The Earth
    /// orientation provider takes a missing LOD from the daily UT1 - UTC values
    /// and refuses epochs next to a row without `dX`/`dY`.
    Keep,
}

impl From<MissingFieldPolicy> for CoreMissingFieldPolicy {
    fn from(policy: MissingFieldPolicy) -> Self {
        match policy {
            MissingFieldPolicy::SkipRow => Self::SkipRow,
            MissingFieldPolicy::Zero => Self::Zero,
            MissingFieldPolicy::Keep => Self::Keep,
        }
    }
}

/// Stable string label for a [`MissingFieldPolicy`] value.
#[wasm_bindgen(js_name = missingFieldPolicyLabel)]
pub fn missing_field_policy_label(
    #[wasm_bindgen(unchecked_param_type = "MissingFieldPolicy")] policy: f64,
) -> Result<String, JsValue> {
    let policy = enum_arg(
        policy,
        "policy",
        "MissingFieldPolicy",
        &[
            MissingFieldPolicy::SkipRow,
            MissingFieldPolicy::Zero,
            MissingFieldPolicy::Keep,
        ],
    )?;
    Ok(match policy {
        MissingFieldPolicy::SkipRow => "skipRow",
        MissingFieldPolicy::Zero => "zero",
        MissingFieldPolicy::Keep => "keep",
    }
    .to_owned())
}

/// C04 series layout identifier.
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum C04Series {
    /// IERS EOP 20 C04 (21 columns, includes pole rates `xrt`/`yrt`).
    Eop20C04,
    /// IERS EOP 14 C04 / legacy 16-column C04 layout.
    Eop14C04,
}

impl From<CoreC04Series> for C04Series {
    fn from(series: CoreC04Series) -> Self {
        match series {
            CoreC04Series::Eop20C04 => Self::Eop20C04,
            CoreC04Series::Eop14C04 => Self::Eop14C04,
            _ => Self::Eop14C04,
        }
    }
}

/// Stable string label for a [`C04Series`] value.
#[wasm_bindgen(js_name = c04SeriesLabel)]
pub fn c04_series_label(
    #[wasm_bindgen(unchecked_param_type = "C04Series")] series: f64,
) -> Result<String, JsValue> {
    let series = enum_arg(
        series,
        "series",
        "C04Series",
        &[C04Series::Eop20C04, C04Series::Eop14C04],
    )?;
    Ok(match series {
        C04Series::Eop20C04 => "eop20C04",
        C04Series::Eop14C04 => "eop14C04",
    }
    .to_owned())
}

/// Source format of a parsed leap-second file.
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LeapSecondFileFormat {
    /// NIST / IETF / IANA / IERS `leap-seconds.list`.
    LeapSecondsList,
    /// IERS Bulletin C `Leap_Second.dat`.
    IersLeapSecondDat,
    /// USNO `tai-utc.dat`.
    UsnoTaiUtcDat,
}

impl From<CoreLeapSecondFileFormat> for LeapSecondFileFormat {
    fn from(format: CoreLeapSecondFileFormat) -> Self {
        match format {
            CoreLeapSecondFileFormat::LeapSecondsList => Self::LeapSecondsList,
            CoreLeapSecondFileFormat::IersLeapSecondDat => Self::IersLeapSecondDat,
            CoreLeapSecondFileFormat::UsnoTaiUtcDat => Self::UsnoTaiUtcDat,
            _ => Self::LeapSecondsList,
        }
    }
}

/// Stable string label for a [`LeapSecondFileFormat`] value.
#[wasm_bindgen(js_name = leapSecondFileFormatLabel)]
pub fn leap_second_file_format_label(
    #[wasm_bindgen(unchecked_param_type = "LeapSecondFileFormat")] format: f64,
) -> Result<String, JsValue> {
    let format = enum_arg(
        format,
        "format",
        "LeapSecondFileFormat",
        &[
            LeapSecondFileFormat::LeapSecondsList,
            LeapSecondFileFormat::IersLeapSecondDat,
            LeapSecondFileFormat::UsnoTaiUtcDat,
        ],
    )?;
    Ok(match format {
        LeapSecondFileFormat::LeapSecondsList => "leapSecondsList",
        LeapSecondFileFormat::IersLeapSecondDat => "iersLeapSecondDat",
        LeapSecondFileFormat::UsnoTaiUtcDat => "usnoTaiUtcDat",
    }
    .to_owned())
}

fn eop_file_error(error: CoreEopFileError) -> JsValue {
    let detail = match &error {
        CoreEopFileError::NotUtf8 => json!({ "kind": "NOT_UTF8" }),
        CoreEopFileError::Empty => json!({ "kind": "EMPTY" }),
        CoreEopFileError::MalformedLine { line, reason } => json!({
            "kind": "MALFORMED_LINE",
            "line": line,
            "reason": reason,
        }),
        CoreEopFileError::NonFinite { line, field } => json!({
            "kind": "NON_FINITE",
            "line": line,
            "field": field,
        }),
        CoreEopFileError::MissingChecksum => json!({ "kind": "MISSING_CHECKSUM" }),
        CoreEopFileError::ChecksumMismatch {
            line,
            expected,
            computed,
        } => json!({
            "kind": "CHECKSUM_MISMATCH",
            "line": line,
            "expected": expected,
            "computed": computed,
        }),
        CoreEopFileError::NonMonotonicEpoch { line, reason } => json!({
            "kind": "NON_MONOTONIC_EPOCH",
            "line": line,
            "reason": reason,
        }),
        CoreEopFileError::Conversion { reason } => json!({
            "kind": "CONVERSION",
            "reason": reason,
        }),
        other => json!({ "kind": upper_snake_variant(other) }),
    };
    typed_error("EopFileError", &error.to_string(), detail)
}

#[derive(Deserialize)]
#[serde(untagged)]
pub(crate) enum MissingFieldPolicyInput {
    Enum(f64),
    Label(String),
}

fn bulletin_b_or_default(stated: Option<bool>) -> bool {
    stated.unwrap_or(CoreFinalsConversionOptions::default().prefer_bulletin_b)
}

pub(crate) fn parse_missing_field_policy(
    value: MissingFieldPolicyInput,
    field: &str,
) -> Result<CoreMissingFieldPolicy, JsValue> {
    match value {
        MissingFieldPolicyInput::Enum(num) => match index_arg(num, field)? {
            0 => Ok(CoreMissingFieldPolicy::SkipRow),
            1 => Ok(CoreMissingFieldPolicy::Zero),
            2 => Ok(CoreMissingFieldPolicy::Keep),
            _ => Err(range_error(&format!(
                "{field} must be a MissingFieldPolicy value"
            ))),
        },
        MissingFieldPolicyInput::Label(label) => match label.as_str() {
            "skipRow" | "skip_row" => Ok(CoreMissingFieldPolicy::SkipRow),
            "zero" => Ok(CoreMissingFieldPolicy::Zero),
            "keep" => Ok(CoreMissingFieldPolicy::Keep),
            other => Err(type_error(&format!(
                "invalid {field} {other:?}: expected \"keep\", \"skipRow\" or \"zero\""
            ))),
        },
    }
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct FinalsConversionOptionsInput {
    prefer_bulletin_b: Option<bool>,
    include_predictions: Option<bool>,
    missing_lod: Option<MissingFieldPolicyInput>,
    missing_celestial_pole: Option<MissingFieldPolicyInput>,
}

fn parse_finals_options(value: JsValue) -> Result<CoreFinalsConversionOptions, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(CoreFinalsConversionOptions::default());
    }
    reject_unknown_keys(
        &value,
        "FinalsConversionOptions",
        &[
            "preferBulletinB",
            "includePredictions",
            "missingLod",
            "missingCelestialPole",
        ],
    )?;
    let input: FinalsConversionOptionsInput = crate::decode::part_from_value(value)
        .map_err(|e| type_error(&format!("invalid FinalsConversionOptions: {e}")))?;
    let mut opts = CoreFinalsConversionOptions::default();
    if let Some(v) = input.prefer_bulletin_b {
        opts = opts.with_prefer_bulletin_b(v);
    }
    if let Some(v) = input.include_predictions {
        opts = opts.with_include_predictions(v);
    }
    if let Some(v) = input.missing_lod {
        opts = opts.with_missing_lod(parse_missing_field_policy(v, "missingLod")?);
    }
    if let Some(v) = input.missing_celestial_pole {
        opts = opts
            .with_missing_celestial_pole(parse_missing_field_policy(v, "missingCelestialPole")?);
    }
    Ok(opts)
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct C04ConversionOptionsInput {
    use_pole_rates: Option<bool>,
    missing_lod: Option<MissingFieldPolicyInput>,
    missing_celestial_pole: Option<MissingFieldPolicyInput>,
}

fn parse_c04_options(value: JsValue) -> Result<CoreC04ConversionOptions, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(CoreC04ConversionOptions::default());
    }
    reject_unknown_keys(
        &value,
        "C04ConversionOptions",
        &["usePoleRates", "missingLod", "missingCelestialPole"],
    )?;
    let input: C04ConversionOptionsInput = crate::decode::part_from_value(value)
        .map_err(|e| type_error(&format!("invalid C04ConversionOptions: {e}")))?;
    let mut opts = CoreC04ConversionOptions::default();
    if let Some(v) = input.use_pole_rates {
        opts = opts.with_use_pole_rates(v);
    }
    if let Some(v) = input.missing_lod {
        opts = opts.with_missing_lod(parse_missing_field_policy(v, "missingLod")?);
    }
    if let Some(v) = input.missing_celestial_pole {
        opts = opts
            .with_missing_celestial_pole(parse_missing_field_policy(v, "missingCelestialPole")?);
    }
    Ok(opts)
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Ut1EntryJs {
    pub mjd: i32,
    pub ut1_utc: f64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Ut1EntryInput {
    mjd: f64,
    ut1_utc: f64,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LeapSecondEntryJs {
    pub mjd: i32,
    pub tai_utc: f64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LeapSecondEntryInput {
    mjd: f64,
    tai_utc: f64,
}

pub(crate) fn parse_ut1_entries_js(value: JsValue) -> Result<Vec<Ut1Entry>, JsValue> {
    if !js_sys::Array::is_array(&value) {
        return Err(type_error("ut1Entries must be an array of { mjd, ut1Utc }"));
    }
    let array = value.unchecked_into::<js_sys::Array>();
    let mut out = Vec::with_capacity(array.length() as usize);
    for i in 0..array.length() {
        let item = array.get(i);
        reject_unknown_keys(&item, "Ut1Entry", &["mjd", "ut1Utc"])?;
        let parsed: Ut1EntryInput = crate::decode::part_from_value(item)
            .map_err(|e| type_error(&format!("invalid Ut1Entry at index {i}: {e}")))?;
        out.push(Ut1Entry {
            mjd: i32_arg(parsed.mjd, "mjd")?,
            ut1_utc: parsed.ut1_utc,
        });
    }
    Ok(out)
}

pub(crate) fn parse_leap_second_entries_js(
    value: JsValue,
) -> Result<Vec<LeapSecondEntry>, JsValue> {
    if value.is_object() && !value.is_null() {
        if let Ok(ptr) = js_sys::Reflect::get(&value, &JsValue::from_str("__wbg_ptr")) {
            if let Some(raw_ptr) = ptr.as_f64() {
                if raw_ptr == 0.0 {
                    return Err(type_error("LeapSecondFile handle has been freed"));
                }
                let func = js_sys::Reflect::get(&value, &JsValue::from_str("toLeapSecondEntries"))
                    .map_err(|_| type_error("expected a LeapSecondFile or LeapSecondEntry[]"))?
                    .dyn_into::<js_sys::Function>()
                    .map_err(|_| type_error("expected a LeapSecondFile or LeapSecondEntry[]"))?;
                let entries = func.call0(&value)?;
                return parse_leap_second_entries_js(entries);
            }
        }
    }
    if !js_sys::Array::is_array(&value) {
        return Err(type_error(
            "leapSeconds must be a LeapSecondFile or an array of { mjd, taiUtc }",
        ));
    }
    let array = value.unchecked_into::<js_sys::Array>();
    let mut out = Vec::with_capacity(array.length() as usize);
    for i in 0..array.length() {
        let item = array.get(i);
        reject_unknown_keys(&item, "LeapSecondEntry", &["mjd", "taiUtc"])?;
        let parsed: LeapSecondEntryInput = crate::decode::part_from_value(item)
            .map_err(|e| type_error(&format!("invalid LeapSecondEntry at index {i}: {e}")))?;
        out.push(LeapSecondEntry {
            mjd: i32_arg(parsed.mjd, "mjd")?,
            tai_utc: parsed.tai_utc,
        });
    }
    Ok(out)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FinalsRowJs {
    year: i32,
    month: u8,
    day: u8,
    mjd: f64,
    mjd_utc: i32,
    pm_flag_a: Option<u32>,
    #[serde(rename = "pmXAArcsec")]
    pm_x_a_arcsec: Option<f64>,
    #[serde(rename = "pmXASigmaArcsec")]
    pm_x_a_sigma_arcsec: Option<f64>,
    #[serde(rename = "pmYAArcsec")]
    pm_y_a_arcsec: Option<f64>,
    #[serde(rename = "pmYASigmaArcsec")]
    pm_y_a_sigma_arcsec: Option<f64>,
    ut1_flag_a: Option<u32>,
    #[serde(rename = "ut1UtcAS")]
    ut1_utc_a_s: Option<f64>,
    #[serde(rename = "ut1UtcASigmaS")]
    ut1_utc_a_sigma_s: Option<f64>,
    #[serde(rename = "lodAMs")]
    lod_a_ms: Option<f64>,
    #[serde(rename = "lodASigmaMs")]
    lod_a_sigma_ms: Option<f64>,
    celestial_flag_a: Option<u32>,
    #[serde(rename = "dxAMas")]
    dx_a_mas: Option<f64>,
    #[serde(rename = "dxASigmaMas")]
    dx_a_sigma_mas: Option<f64>,
    #[serde(rename = "dyAMas")]
    dy_a_mas: Option<f64>,
    #[serde(rename = "dyASigmaMas")]
    dy_a_sigma_mas: Option<f64>,
    #[serde(rename = "dpsiAMas")]
    dpsi_a_mas: Option<f64>,
    #[serde(rename = "dpsiASigmaMas")]
    dpsi_a_sigma_mas: Option<f64>,
    #[serde(rename = "depsAMas")]
    deps_a_mas: Option<f64>,
    #[serde(rename = "depsASigmaMas")]
    deps_a_sigma_mas: Option<f64>,
    #[serde(rename = "pmXBArcsec")]
    pm_x_b_arcsec: Option<f64>,
    #[serde(rename = "pmYBArcsec")]
    pm_y_b_arcsec: Option<f64>,
    #[serde(rename = "ut1UtcBS")]
    ut1_utc_b_s: Option<f64>,
    #[serde(rename = "dxBMas")]
    dx_b_mas: Option<f64>,
    #[serde(rename = "dyBMas")]
    dy_b_mas: Option<f64>,
    #[serde(rename = "dpsiBMas")]
    dpsi_b_mas: Option<f64>,
    #[serde(rename = "depsBMas")]
    deps_b_mas: Option<f64>,
}

impl From<&CoreFinalsRow> for FinalsRowJs {
    fn from(r: &CoreFinalsRow) -> Self {
        Self {
            year: r.year,
            month: r.month,
            day: r.day,
            mjd: r.mjd,
            mjd_utc: r.mjd_utc,
            pm_flag_a: r.pm_flag_a.map(|f| EopFlag::from(f) as u32),
            pm_x_a_arcsec: r.pm_x_a_arcsec,
            pm_x_a_sigma_arcsec: r.pm_x_a_sigma_arcsec,
            pm_y_a_arcsec: r.pm_y_a_arcsec,
            pm_y_a_sigma_arcsec: r.pm_y_a_sigma_arcsec,
            ut1_flag_a: r.ut1_flag_a.map(|f| EopFlag::from(f) as u32),
            ut1_utc_a_s: r.ut1_utc_a_s,
            ut1_utc_a_sigma_s: r.ut1_utc_a_sigma_s,
            lod_a_ms: r.lod_a_ms,
            lod_a_sigma_ms: r.lod_a_sigma_ms,
            celestial_flag_a: r.celestial_flag_a.map(|f| EopFlag::from(f) as u32),
            dx_a_mas: r.dx_a_mas,
            dx_a_sigma_mas: r.dx_a_sigma_mas,
            dy_a_mas: r.dy_a_mas,
            dy_a_sigma_mas: r.dy_a_sigma_mas,
            dpsi_a_mas: r.dpsi_a_mas,
            dpsi_a_sigma_mas: r.dpsi_a_sigma_mas,
            deps_a_mas: r.deps_a_mas,
            deps_a_sigma_mas: r.deps_a_sigma_mas,
            pm_x_b_arcsec: r.pm_x_b_arcsec,
            pm_y_b_arcsec: r.pm_y_b_arcsec,
            ut1_utc_b_s: r.ut1_utc_b_s,
            dx_b_mas: r.dx_b_mas,
            dy_b_mas: r.dy_b_mas,
            dpsi_b_mas: r.dpsi_b_mas,
            deps_b_mas: r.deps_b_mas,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ResolvedScalarJs {
    value: f64,
    source: u32,
    source_label: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ResolvedPairJs {
    values: [f64; 2],
    source: u32,
    source_label: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct C04RowJs {
    year: i32,
    month: u8,
    day: u8,
    hour: u8,
    mjd: f64,
    mjd_utc: i32,
    pm_x_arcsec: Option<f64>,
    pm_x_sigma_arcsec: Option<f64>,
    pm_y_arcsec: Option<f64>,
    pm_y_sigma_arcsec: Option<f64>,
    ut1_utc_s: Option<f64>,
    ut1_utc_sigma_s: Option<f64>,
    lod_s: Option<f64>,
    lod_sigma_s: Option<f64>,
    dx_arcsec: Option<f64>,
    dx_sigma_arcsec: Option<f64>,
    dy_arcsec: Option<f64>,
    dy_sigma_arcsec: Option<f64>,
    dpsi_arcsec: Option<f64>,
    dpsi_sigma_arcsec: Option<f64>,
    deps_arcsec: Option<f64>,
    deps_sigma_arcsec: Option<f64>,
    pm_x_rate_arcsec_per_day: Option<f64>,
    pm_x_rate_sigma_arcsec_per_day: Option<f64>,
    pm_y_rate_arcsec_per_day: Option<f64>,
    pm_y_rate_sigma_arcsec_per_day: Option<f64>,
}

impl From<&CoreC04Row> for C04RowJs {
    fn from(r: &CoreC04Row) -> Self {
        Self {
            year: r.year,
            month: r.month,
            day: r.day,
            hour: r.hour,
            mjd: r.mjd,
            mjd_utc: r.mjd_utc,
            pm_x_arcsec: r.pm_x_arcsec,
            pm_x_sigma_arcsec: r.pm_x_sigma_arcsec,
            pm_y_arcsec: r.pm_y_arcsec,
            pm_y_sigma_arcsec: r.pm_y_sigma_arcsec,
            ut1_utc_s: r.ut1_utc_s,
            ut1_utc_sigma_s: r.ut1_utc_sigma_s,
            lod_s: r.lod_s,
            lod_sigma_s: r.lod_sigma_s,
            dx_arcsec: r.dx_arcsec,
            dx_sigma_arcsec: r.dx_sigma_arcsec,
            dy_arcsec: r.dy_arcsec,
            dy_sigma_arcsec: r.dy_sigma_arcsec,
            dpsi_arcsec: r.dpsi_arcsec,
            dpsi_sigma_arcsec: r.dpsi_sigma_arcsec,
            deps_arcsec: r.deps_arcsec,
            deps_sigma_arcsec: r.deps_sigma_arcsec,
            pm_x_rate_arcsec_per_day: r.pm_x_rate_arcsec_per_day,
            pm_x_rate_sigma_arcsec_per_day: r.pm_x_rate_sigma_arcsec_per_day,
            pm_y_rate_arcsec_per_day: r.pm_y_rate_arcsec_per_day,
            pm_y_rate_sigma_arcsec_per_day: r.pm_y_rate_sigma_arcsec_per_day,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LeapSecondFileEntryJs {
    mjd_utc: i32,
    year: i32,
    month: u8,
    day: u8,
    tai_utc_s: f64,
    ntp_seconds: Option<String>,
    drift_ref_mjd: Option<f64>,
    drift_rate_s_per_day: Option<f64>,
}

impl From<&CoreLeapSecondFileEntry> for LeapSecondFileEntryJs {
    fn from(e: &CoreLeapSecondFileEntry) -> Self {
        Self {
            mjd_utc: e.mjd_utc,
            year: e.year,
            month: e.month,
            day: e.day,
            tai_utc_s: e.tai_utc_s,
            ntp_seconds: e.ntp_seconds.map(|n| n.to_string()),
            drift_ref_mjd: e.drift_ref_mjd,
            drift_rate_s_per_day: e.drift_rate_s_per_day,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LeapSecondTableSummaryJs {
    source: &'static str,
    first_mjd: i32,
    last_mjd: i32,
    entries: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Ut1CoverageSummaryJs {
    source: &'static str,
    first_mjd: i32,
    last_mjd: i32,
    first_jd_tt: f64,
    last_jd_tt: f64,
    entries: usize,
}

#[derive(Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum LeapSecondExpirationStatusJs {
    Valid { expires_mjd: i32 },
    Expired { expires_mjd: i32, days_expired: i32 },
    Unspecified,
}

impl From<CoreLeapSecondExpirationStatus> for LeapSecondExpirationStatusJs {
    fn from(status: CoreLeapSecondExpirationStatus) -> Self {
        match status {
            CoreLeapSecondExpirationStatus::Valid { expires_mjd } => Self::Valid { expires_mjd },
            CoreLeapSecondExpirationStatus::Expired {
                expires_mjd,
                days_expired,
            } => Self::Expired {
                expires_mjd,
                days_expired,
            },
            CoreLeapSecondExpirationStatus::Unspecified => Self::Unspecified,
            _ => Self::Unspecified,
        }
    }
}

/// Owned leap-second and UT1-UTC tables for time-scale and frame functions.
#[wasm_bindgen]
#[derive(Clone, PartialEq)]
pub struct TimeTables {
    leap_seconds: Vec<LeapSecondEntry>,
    ut1_utc: Vec<Ut1Entry>,
}

impl TimeTables {
    pub(crate) fn as_core(&self) -> CoreTimeTables<'_> {
        CoreTimeTables {
            leap_seconds: &self.leap_seconds,
            ut1_utc: &self.ut1_utc,
        }
    }

    pub(crate) fn leap_seconds_slice(&self) -> &[LeapSecondEntry] {
        &self.leap_seconds
    }

    pub(crate) fn ut1_entries_slice(&self) -> &[Ut1Entry] {
        &self.ut1_utc
    }
}

#[wasm_bindgen]
impl TimeTables {
    /// Construct validated time tables from caller-supplied leap-second and
    /// UT1-UTC entries (accepts a [`LeapSecondFile`] or `LeapSecondEntry[]`,
    /// paired with `Ut1Entry[]`).
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_param_type = "LeapSecondFile | LeapSecondEntry[]")]
        leap_seconds: JsValue,
        #[wasm_bindgen(unchecked_param_type = "Ut1Entry[]")] ut1_utc: JsValue,
    ) -> Result<TimeTables, JsValue> {
        let leap_seconds = parse_leap_second_entries_js(leap_seconds)?;
        let ut1_utc = parse_ut1_entries_js(ut1_utc)?;
        CoreTimeTables::new(&leap_seconds, &ut1_utc).map_err(coverage_error)?;
        Ok(Self {
            leap_seconds,
            ut1_utc,
        })
    }

    /// Embedded leap-second and UT1-UTC tables bundled with the core crate.
    pub fn embedded() -> TimeTables {
        let embedded = CoreTimeTables::embedded();
        Self {
            leap_seconds: embedded.leap_seconds.to_vec(),
            ut1_utc: embedded.ut1_utc.to_vec(),
        }
    }

    /// Build validated time tables directly from a parsed [`FinalsTable`] and
    /// [`LeapSecondFile`].
    #[wasm_bindgen(js_name = fromFinalsAndLeaps)]
    pub fn from_finals_and_leaps(
        finals: &FinalsTable,
        leaps: &LeapSecondFile,
        #[wasm_bindgen(unchecked_optional_param_type = "FinalsConversionOptions | null")]
        options: JsValue,
    ) -> Result<TimeTables, JsValue> {
        let options = parse_finals_options(options)?;
        let leap_seconds = leaps.inner.to_leap_second_entries();
        let ut1_utc = finals.inner.to_ut1_entries(&options);
        CoreTimeTables::new(&leap_seconds, &ut1_utc).map_err(coverage_error)?;
        Ok(Self {
            leap_seconds,
            ut1_utc,
        })
    }

    /// Build validated time tables directly from a parsed [`C04Table`] and
    /// [`LeapSecondFile`].
    #[wasm_bindgen(js_name = fromC04AndLeaps)]
    pub fn from_c04_and_leaps(
        c04: &C04Table,
        leaps: &LeapSecondFile,
    ) -> Result<TimeTables, JsValue> {
        let leap_seconds = leaps.inner.to_leap_second_entries();
        let ut1_utc = c04.inner.to_ut1_entries().map_err(eop_file_error)?;
        CoreTimeTables::new(&leap_seconds, &ut1_utc).map_err(coverage_error)?;
        Ok(Self {
            leap_seconds,
            ut1_utc,
        })
    }

    /// Compare two time-table bundles for exact equality.
    pub fn equals(&self, other: &TimeTables) -> bool {
        self.leap_seconds == other.leap_seconds && self.ut1_utc == other.ut1_utc
    }

    /// Provenance and coverage of the leap-second table.
    #[wasm_bindgen(getter, js_name = leapSecondTable, unchecked_return_type = "LeapSecondTableSummary")]
    pub fn leap_second_table(&self) -> Result<JsValue, JsValue> {
        let t = self.as_core().leap_second_table();
        to_plain_js(
            &LeapSecondTableSummaryJs {
                source: t.source,
                first_mjd: t.first_mjd,
                last_mjd: t.last_mjd,
                entries: t.entries,
            },
            "LeapSecondTableSummary",
        )
    }

    /// Coverage of the UT1-UTC table on the TT Julian-date axis.
    #[wasm_bindgen(getter, js_name = ut1Coverage, unchecked_return_type = "Ut1CoverageSummary")]
    pub fn ut1_coverage(&self) -> Result<JsValue, JsValue> {
        let cov = self.as_core().ut1_coverage();
        to_plain_js(
            &Ut1CoverageSummaryJs {
                source: cov.source,
                first_mjd: cov.first_mjd,
                last_mjd: cov.last_mjd,
                first_jd_tt: cov.first_jd_tt,
                last_jd_tt: cov.last_jd_tt,
                entries: cov.entries,
            },
            "Ut1CoverageSummary",
        )
    }

    /// Check a TT Julian date against the UT1 table under a UT1 validity policy. `null`
    /// inside it. Outside it, `"permissive"` gives on which side, and `"strict"` (the
    /// default) throws a `CoverageError`.
    #[wasm_bindgen(js_name = checkUt1Coverage, unchecked_return_type = "Ut1DegradeReason | null")]
    pub fn check_ut1_coverage(
        &self,
        jd_tt: f64,
        #[wasm_bindgen(unchecked_optional_param_type = "Ut1Validity | null")] ut1: Option<String>,
    ) -> Result<JsValue, JsValue> {
        crate::frames::Ut1Coverage(self.as_core().ut1_coverage()).check(jd_tt, ut1)
    }

    /// Leap-second entries held by this table.
    #[wasm_bindgen(getter, js_name = leapSeconds, unchecked_return_type = "LeapSecondEntry[]")]
    pub fn leap_seconds(&self) -> Result<JsValue, JsValue> {
        let out: Vec<LeapSecondEntryJs> = self
            .leap_seconds
            .iter()
            .map(|e| LeapSecondEntryJs {
                mjd: e.mjd,
                tai_utc: e.tai_utc,
            })
            .collect();
        to_plain_js(&out, "LeapSecondEntry[]")
    }

    /// UT1-UTC entries held by this table.
    #[wasm_bindgen(getter, js_name = ut1Entries, unchecked_return_type = "Ut1Entry[]")]
    pub fn ut1_entries(&self) -> Result<JsValue, JsValue> {
        let out: Vec<Ut1EntryJs> = self
            .ut1_utc
            .iter()
            .map(|e| Ut1EntryJs {
                mjd: e.mjd,
                ut1_utc: e.ut1_utc,
            })
            .collect();
        to_plain_js(&out, "Ut1Entry[]")
    }
}

/// Parsed IERS `finals2000A.*` or `finals.*` (IAU 1980) table.
#[wasm_bindgen]
#[derive(Clone, PartialEq)]
pub struct FinalsTable {
    inner: CoreFinalsTable,
}

#[wasm_bindgen]
impl FinalsTable {
    /// Compare two parsed finals tables for exact equality.
    pub fn equals(&self, other: &FinalsTable) -> bool {
        self.inner == other.inner
    }

    /// Celestial pole offset convention carried by this file.
    #[wasm_bindgen(getter)]
    pub fn convention(&self) -> CelestialPoleConvention {
        self.inner.convention.into()
    }

    /// Number of daily rows parsed from the file.
    #[wasm_bindgen(getter)]
    pub fn length(&self) -> usize {
        self.inner.rows.len()
    }

    /// All parsed rows in strictly increasing MJD order.
    #[wasm_bindgen(getter, unchecked_return_type = "FinalsRow[]")]
    pub fn rows(&self) -> Result<JsValue, JsValue> {
        let out: Vec<FinalsRowJs> = self.inner.rows.iter().map(FinalsRowJs::from).collect();
        to_plain_js(&out, "FinalsRow[]")
    }

    /// Return the row at zero-based `index`.
    #[wasm_bindgen(js_name = rowAt, unchecked_return_type = "FinalsRow")]
    pub fn row_at(&self, index: f64) -> Result<JsValue, JsValue> {
        let idx = index_arg(index, "index")?;
        let row = self.inner.rows.get(idx).ok_or_else(|| {
            range_error(&format!(
                "finals row index {idx} out of range (length {})",
                self.inner.rows.len()
            ))
        })?;
        to_plain_js(&FinalsRowJs::from(row), "FinalsRow")
    }

    /// Resolve `UT1 - UTC` (seconds) and its source class for row `index`, or `null`.
    #[wasm_bindgen(
        js_name = resolvedUt1UtcSAt,
        unchecked_return_type = "ResolvedScalarValue | null"
    )]
    pub fn resolved_ut1_utc_s_at(
        &self,
        index: f64,
        prefer_bulletin_b: Option<bool>,
    ) -> Result<JsValue, JsValue> {
        let idx = index_arg(index, "index")?;
        let row = self.inner.rows.get(idx).ok_or_else(|| {
            range_error(&format!(
                "finals row index {idx} out of range (length {})",
                self.inner.rows.len()
            ))
        })?;
        match row.resolved_ut1_utc_s(bulletin_b_or_default(prefer_bulletin_b)) {
            Some((value, src)) => to_plain_js(
                &ResolvedScalarJs {
                    value,
                    source: FinalsValueSource::from(src) as u32,
                    source_label: finals_value_source_str(src),
                },
                "ResolvedScalarValue",
            ),
            None => Ok(JsValue::NULL),
        }
    }

    /// Resolve polar motion `[pmXArcsec, pmYArcsec]` and source class for row `index`, or `null`.
    #[wasm_bindgen(
        js_name = resolvedPolarMotionArcsecAt,
        unchecked_return_type = "ResolvedPairValue | null"
    )]
    pub fn resolved_polar_motion_arcsec_at(
        &self,
        index: f64,
        prefer_bulletin_b: Option<bool>,
    ) -> Result<JsValue, JsValue> {
        let idx = index_arg(index, "index")?;
        let row = self.inner.rows.get(idx).ok_or_else(|| {
            range_error(&format!(
                "finals row index {idx} out of range (length {})",
                self.inner.rows.len()
            ))
        })?;
        match row.resolved_polar_motion_arcsec(bulletin_b_or_default(prefer_bulletin_b)) {
            Some((values, src)) => to_plain_js(
                &ResolvedPairJs {
                    values,
                    source: FinalsValueSource::from(src) as u32,
                    source_label: finals_value_source_str(src),
                },
                "ResolvedPairValue",
            ),
            None => Ok(JsValue::NULL),
        }
    }

    /// Resolve IAU 2000A celestial pole offsets `[dXMas, dYMas]` for row `index`, or `null`.
    #[wasm_bindgen(
        js_name = resolvedCelestialPoleIau2000aMasAt,
        unchecked_return_type = "ResolvedPairValue | null"
    )]
    pub fn resolved_celestial_pole_iau2000a_mas_at(
        &self,
        index: f64,
        prefer_bulletin_b: Option<bool>,
    ) -> Result<JsValue, JsValue> {
        let idx = index_arg(index, "index")?;
        let row = self.inner.rows.get(idx).ok_or_else(|| {
            range_error(&format!(
                "finals row index {idx} out of range (length {})",
                self.inner.rows.len()
            ))
        })?;
        match row.resolved_celestial_pole_iau2000a_mas(bulletin_b_or_default(prefer_bulletin_b)) {
            Some((values, src)) => to_plain_js(
                &ResolvedPairJs {
                    values,
                    source: FinalsValueSource::from(src) as u32,
                    source_label: finals_value_source_str(src),
                },
                "ResolvedPairValue",
            ),
            None => Ok(JsValue::NULL),
        }
    }

    /// Resolve IAU 1980 nutation offsets `[dPsiMas, dEpsMas]` for row `index`, or `null`.
    #[wasm_bindgen(
        js_name = resolvedCelestialPoleIau1980MasAt,
        unchecked_return_type = "ResolvedPairValue | null"
    )]
    pub fn resolved_celestial_pole_iau1980_mas_at(
        &self,
        index: f64,
        prefer_bulletin_b: Option<bool>,
    ) -> Result<JsValue, JsValue> {
        let idx = index_arg(index, "index")?;
        let row = self.inner.rows.get(idx).ok_or_else(|| {
            range_error(&format!(
                "finals row index {idx} out of range (length {})",
                self.inner.rows.len()
            ))
        })?;
        match row.resolved_celestial_pole_iau1980_mas(bulletin_b_or_default(prefer_bulletin_b)) {
            Some((values, src)) => to_plain_js(
                &ResolvedPairJs {
                    values,
                    source: FinalsValueSource::from(src) as u32,
                    source_label: finals_value_source_str(src),
                },
                "ResolvedPairValue",
            ),
            None => Ok(JsValue::NULL),
        }
    }

    /// First UTC MJD where Bulletin A polar motion or UT1-UTC is predicted (`'P'`), or `undefined`.
    #[wasm_bindgen(getter, js_name = firstPredictedMjd)]
    pub fn first_predicted_mjd(&self) -> Option<i32> {
        self.inner.first_predicted_mjd()
    }

    /// Last UTC MJD carrying at least one populated Bulletin B column, or `undefined`.
    #[wasm_bindgen(getter, js_name = lastBulletinBMjd)]
    pub fn last_bulletin_b_mjd(&self) -> Option<i32> {
        self.inner.last_bulletin_b_mjd()
    }

    /// Extract [`Ut1Entry`] rows for [`TimeTables`].
    #[wasm_bindgen(js_name = toUt1Entries, unchecked_return_type = "Ut1Entry[]")]
    pub fn to_ut1_entries(
        &self,
        #[wasm_bindgen(unchecked_optional_param_type = "FinalsConversionOptions | null")]
        options: JsValue,
    ) -> Result<JsValue, JsValue> {
        let options = parse_finals_options(options)?;
        let out: Vec<Ut1EntryJs> = self
            .inner
            .to_ut1_entries(&options)
            .into_iter()
            .map(|e| Ut1EntryJs {
                mjd: e.mjd,
                ut1_utc: e.ut1_utc,
            })
            .collect();
        to_plain_js(&out, "Ut1Entry[]")
    }

    /// Project into [`Iers2010EopSample`] handles (refuses IAU 1980 tables).
    #[wasm_bindgen(js_name = toIers2010Samples)]
    pub fn to_iers2010_samples(
        &self,
        #[wasm_bindgen(unchecked_optional_param_type = "FinalsConversionOptions | null")]
        options: JsValue,
    ) -> Result<Vec<Iers2010EopSample>, JsValue> {
        let options = parse_finals_options(options)?;
        let samples = self
            .inner
            .to_iers2010_samples(&options)
            .map_err(eop_file_error)?;
        Ok(samples
            .into_iter()
            .map(Iers2010EopSample::from_core)
            .collect())
    }

    /// Build an [`Iers2010EarthOrientationProvider`] using the built-in leap-second table.
    #[wasm_bindgen(js_name = toIers2010Provider)]
    pub fn to_iers2010_provider(
        &self,
        #[wasm_bindgen(unchecked_optional_param_type = "FinalsConversionOptions | null")]
        options: JsValue,
    ) -> Result<Iers2010EarthOrientationProvider, JsValue> {
        let options = parse_finals_options(options)?;
        let provider = self
            .inner
            .to_iers2010_provider(&options)
            .map_err(eop_file_error)?;
        Ok(Iers2010EarthOrientationProvider::from_core(provider))
    }

    /// Build an [`Iers2010EarthOrientationProvider`] backed by both this table
    /// and caller-supplied leap seconds (`LeapSecondFile` or `LeapSecondEntry[]`).
    #[wasm_bindgen(js_name = toIers2010ProviderWithLeapSeconds)]
    pub fn to_iers2010_provider_with_leap_seconds(
        &self,
        #[wasm_bindgen(unchecked_param_type = "LeapSecondFile | LeapSecondEntry[]")]
        leap_seconds: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "FinalsConversionOptions | null")]
        options: JsValue,
    ) -> Result<Iers2010EarthOrientationProvider, JsValue> {
        let leap_seconds = parse_leap_second_entries_js(leap_seconds)?;
        let options = parse_finals_options(options)?;
        let provider = self
            .inner
            .to_iers2010_provider_with_leap_seconds(leap_seconds, &options)
            .map_err(eop_file_error)?;
        Ok(Iers2010EarthOrientationProvider::from_core(provider))
    }

    /// Extract [`PolarMotionSample`] handles keyed by TDB seconds since J2000.
    #[wasm_bindgen(js_name = toPolarMotionSamples)]
    pub fn to_polar_motion_samples(
        &self,
        #[wasm_bindgen(unchecked_param_type = "LeapSecondFile | LeapSecondEntry[]")]
        leap_seconds: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "FinalsConversionOptions | null")]
        options: JsValue,
    ) -> Result<Vec<PolarMotionSample>, JsValue> {
        let leap_seconds = parse_leap_second_entries_js(leap_seconds)?;
        let options = parse_finals_options(options)?;
        let samples = self
            .inner
            .to_polar_motion_samples(&leap_seconds, &options)
            .map_err(eop_file_error)?;
        Ok(samples
            .into_iter()
            .map(PolarMotionSample::from_core)
            .collect())
    }

    /// Build a [`PolarMotionSeriesEarthOrientationProvider`] backed by this
    /// table's polar-motion and UT1-UTC series plus `leapSeconds`.
    #[wasm_bindgen(js_name = toPolarMotionProvider)]
    pub fn to_polar_motion_provider(
        &self,
        #[wasm_bindgen(unchecked_param_type = "LeapSecondFile | LeapSecondEntry[]")]
        leap_seconds: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "FinalsConversionOptions | null")]
        options: JsValue,
    ) -> Result<PolarMotionSeriesEarthOrientationProvider, JsValue> {
        let leap_seconds = parse_leap_second_entries_js(leap_seconds)?;
        let options = parse_finals_options(options)?;
        let provider = self
            .inner
            .to_polar_motion_provider(leap_seconds, &options)
            .map_err(eop_file_error)?;
        Ok(PolarMotionSeriesEarthOrientationProvider::from_core(
            provider,
        ))
    }

    /// Find the consecutive `[before, after]` [`Iers2010EopSample`] pair
    /// bracketing `mjdUtc`.
    #[wasm_bindgen(js_name = bracketIers2010Samples)]
    pub fn bracket_iers2010_samples(
        &self,
        mjd_utc: f64,
        #[wasm_bindgen(unchecked_optional_param_type = "FinalsConversionOptions | null")]
        options: JsValue,
    ) -> Result<Vec<Iers2010EopSample>, JsValue> {
        let mjd_utc = i32_arg(mjd_utc, "mjdUtc")?;
        let options = parse_finals_options(options)?;
        let (before, after) = self
            .inner
            .bracket_iers2010_samples(mjd_utc, &options)
            .map_err(eop_file_error)?;
        Ok(vec![
            Iers2010EopSample::from_core(before),
            Iers2010EopSample::from_core(after),
        ])
    }
}

/// Parsed IERS EOP 20 C04 or EOP 14 C04 table.
#[wasm_bindgen]
#[derive(Clone, PartialEq)]
pub struct C04Table {
    inner: CoreC04Table,
}

#[wasm_bindgen]
impl C04Table {
    /// Compare two parsed C04 tables for exact equality.
    pub fn equals(&self, other: &C04Table) -> bool {
        self.inner == other.inner
    }

    /// C04 format layout (`Eop20C04` or `Eop14C04`).
    #[wasm_bindgen(getter)]
    pub fn series(&self) -> C04Series {
        self.inner.series.into()
    }

    /// Celestial pole offset convention detected from the header.
    #[wasm_bindgen(getter)]
    pub fn convention(&self) -> CelestialPoleConvention {
        self.inner.convention.into()
    }

    /// Number of parsed records.
    #[wasm_bindgen(getter)]
    pub fn length(&self) -> usize {
        self.inner.rows.len()
    }

    /// All parsed rows in strictly increasing epoch order.
    #[wasm_bindgen(getter, unchecked_return_type = "C04Row[]")]
    pub fn rows(&self) -> Result<JsValue, JsValue> {
        let out: Vec<C04RowJs> = self.inner.rows.iter().map(C04RowJs::from).collect();
        to_plain_js(&out, "C04Row[]")
    }

    /// Return the row at zero-based `index`.
    #[wasm_bindgen(js_name = rowAt, unchecked_return_type = "C04Row")]
    pub fn row_at(&self, index: f64) -> Result<JsValue, JsValue> {
        let idx = index_arg(index, "index")?;
        let row = self.inner.rows.get(idx).ok_or_else(|| {
            range_error(&format!(
                "C04 row index {idx} out of range (length {})",
                self.inner.rows.len()
            ))
        })?;
        to_plain_js(&C04RowJs::from(row), "C04Row")
    }

    /// Extract midnight-UTC [`Ut1Entry`] rows (refuses 12h UTC C04 files).
    #[wasm_bindgen(js_name = toUt1Entries, unchecked_return_type = "Ut1Entry[]")]
    pub fn to_ut1_entries(&self) -> Result<JsValue, JsValue> {
        let out: Vec<Ut1EntryJs> = self
            .inner
            .to_ut1_entries()
            .map_err(eop_file_error)?
            .into_iter()
            .map(|e| Ut1EntryJs {
                mjd: e.mjd,
                ut1_utc: e.ut1_utc,
            })
            .collect();
        to_plain_js(&out, "Ut1Entry[]")
    }

    /// Project midnight-UTC IAU 2000A C04 rows into [`Iers2010EopSample`] handles.
    #[wasm_bindgen(js_name = toIers2010Samples)]
    pub fn to_iers2010_samples(
        &self,
        #[wasm_bindgen(unchecked_optional_param_type = "C04ConversionOptions | null")]
        options: JsValue,
    ) -> Result<Vec<Iers2010EopSample>, JsValue> {
        let options = parse_c04_options(options)?;
        let samples = self
            .inner
            .to_iers2010_samples(&options)
            .map_err(eop_file_error)?;
        Ok(samples
            .into_iter()
            .map(Iers2010EopSample::from_core)
            .collect())
    }

    /// Build an [`Iers2010EarthOrientationProvider`] using the built-in leap-second table.
    #[wasm_bindgen(js_name = toIers2010Provider)]
    pub fn to_iers2010_provider(
        &self,
        #[wasm_bindgen(unchecked_optional_param_type = "C04ConversionOptions | null")]
        options: JsValue,
    ) -> Result<Iers2010EarthOrientationProvider, JsValue> {
        let options = parse_c04_options(options)?;
        let provider = self
            .inner
            .to_iers2010_provider(&options)
            .map_err(eop_file_error)?;
        Ok(Iers2010EarthOrientationProvider::from_core(provider))
    }

    /// Build an [`Iers2010EarthOrientationProvider`] backed by both this C04
    /// table and caller-supplied leap seconds.
    #[wasm_bindgen(js_name = toIers2010ProviderWithLeapSeconds)]
    pub fn to_iers2010_provider_with_leap_seconds(
        &self,
        #[wasm_bindgen(unchecked_param_type = "LeapSecondFile | LeapSecondEntry[]")]
        leap_seconds: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "C04ConversionOptions | null")]
        options: JsValue,
    ) -> Result<Iers2010EarthOrientationProvider, JsValue> {
        let leap_seconds = parse_leap_second_entries_js(leap_seconds)?;
        let options = parse_c04_options(options)?;
        let provider = self
            .inner
            .to_iers2010_provider_with_leap_seconds(leap_seconds, &options)
            .map_err(eop_file_error)?;
        Ok(Iers2010EarthOrientationProvider::from_core(provider))
    }

    /// Extract [`PolarMotionSample`] handles keyed by TDB seconds since J2000.
    #[wasm_bindgen(js_name = toPolarMotionSamples)]
    pub fn to_polar_motion_samples(
        &self,
        #[wasm_bindgen(unchecked_param_type = "LeapSecondFile | LeapSecondEntry[]")]
        leap_seconds: JsValue,
    ) -> Result<Vec<PolarMotionSample>, JsValue> {
        let leap_seconds = parse_leap_second_entries_js(leap_seconds)?;
        let samples = self
            .inner
            .to_polar_motion_samples(&leap_seconds)
            .map_err(eop_file_error)?;
        Ok(samples
            .into_iter()
            .map(PolarMotionSample::from_core)
            .collect())
    }

    /// Build a [`PolarMotionSeriesEarthOrientationProvider`] backed by this
    /// 0h-UTC C04 table's polar-motion and UT1-UTC series plus `leapSeconds`.
    #[wasm_bindgen(js_name = toPolarMotionProvider)]
    pub fn to_polar_motion_provider(
        &self,
        #[wasm_bindgen(unchecked_param_type = "LeapSecondFile | LeapSecondEntry[]")]
        leap_seconds: JsValue,
    ) -> Result<PolarMotionSeriesEarthOrientationProvider, JsValue> {
        let leap_seconds = parse_leap_second_entries_js(leap_seconds)?;
        let provider = self
            .inner
            .to_polar_motion_provider(leap_seconds)
            .map_err(eop_file_error)?;
        Ok(PolarMotionSeriesEarthOrientationProvider::from_core(
            provider,
        ))
    }

    /// Find the consecutive `[before, after]` [`Iers2010EopSample`] pair
    /// bracketing `mjdUtc`.
    #[wasm_bindgen(js_name = bracketIers2010Samples)]
    pub fn bracket_iers2010_samples(
        &self,
        mjd_utc: f64,
        #[wasm_bindgen(unchecked_optional_param_type = "C04ConversionOptions | null")]
        options: JsValue,
    ) -> Result<Vec<Iers2010EopSample>, JsValue> {
        let mjd_utc = i32_arg(mjd_utc, "mjdUtc")?;
        let options = parse_c04_options(options)?;
        let (before, after) = self
            .inner
            .bracket_iers2010_samples(mjd_utc, &options)
            .map_err(eop_file_error)?;
        Ok(vec![
            Iers2010EopSample::from_core(before),
            Iers2010EopSample::from_core(after),
        ])
    }
}

/// Parsed leap-second file (`leap-seconds.list`, `Leap_Second.dat`, or
/// `tai-utc.dat`) with expiration metadata and optional SHA-1 digest.
#[wasm_bindgen]
#[derive(Clone, PartialEq)]
pub struct LeapSecondFile {
    inner: CoreLeapSecondFile,
}

#[wasm_bindgen]
impl LeapSecondFile {
    /// Compare two parsed leap-second files for exact equality.
    pub fn equals(&self, other: &LeapSecondFile) -> bool {
        self.inner == other.inner
    }

    /// Source file format.
    #[wasm_bindgen(getter)]
    pub fn format(&self) -> LeapSecondFileFormat {
        self.inner.format.into()
    }

    /// Number of parsed entries.
    #[wasm_bindgen(getter)]
    pub fn length(&self) -> usize {
        self.inner.entries.len()
    }

    /// All parsed entries in strictly increasing MJD order.
    #[wasm_bindgen(getter, unchecked_return_type = "LeapSecondFileEntry[]")]
    pub fn entries(&self) -> Result<JsValue, JsValue> {
        let out: Vec<LeapSecondFileEntryJs> = self
            .inner
            .entries
            .iter()
            .map(LeapSecondFileEntryJs::from)
            .collect();
        to_plain_js(&out, "LeapSecondFileEntry[]")
    }

    /// Return the entry at zero-based `index`.
    #[wasm_bindgen(js_name = entryAt, unchecked_return_type = "LeapSecondFileEntry")]
    pub fn entry_at(&self, index: f64) -> Result<JsValue, JsValue> {
        let idx = index_arg(index, "index")?;
        let entry = self.inner.entries.get(idx).ok_or_else(|| {
            range_error(&format!(
                "leap-second entry index {idx} out of range (length {})",
                self.inner.entries.len()
            ))
        })?;
        to_plain_js(&LeapSecondFileEntryJs::from(entry), "LeapSecondFileEntry")
    }

    /// Last-update NTP timestamp (`#$` line in `leap-seconds.list`) as an exact
    /// decimal string, or `undefined`.
    #[wasm_bindgen(getter, js_name = updatedNtpS)]
    pub fn updated_ntp_s(&self) -> Option<String> {
        self.inner.updated_ntp_s.map(|n| n.to_string())
    }

    /// Expiration NTP timestamp (`#@` line in `leap-seconds.list`) as an exact
    /// decimal string, or `undefined`.
    #[wasm_bindgen(getter, js_name = expiresNtpS)]
    pub fn expires_ntp_s(&self) -> Option<String> {
        self.inner.expires_ntp_s.map(|n| n.to_string())
    }

    /// Expiration date as UTC MJD, or `undefined` when undeclared.
    #[wasm_bindgen(getter, js_name = expiresMjd)]
    pub fn expires_mjd(&self) -> Option<i32> {
        self.inner.expires_mjd
    }

    /// Expiration date as `{ year, month, day }`, or `null` when undeclared.
    #[wasm_bindgen(
        getter,
        js_name = expiresDate,
        unchecked_return_type = "LeapSecondExpiresDate | null"
    )]
    pub fn expires_date(&self) -> Result<JsValue, JsValue> {
        match self.inner.expires_date {
            Some((year, month, day)) => to_plain_js(
                &json!({ "year": year, "month": month, "day": day }),
                "LeapSecondExpiresDate",
            ),
            None => Ok(JsValue::NULL),
        }
    }

    /// Verified FIPS 180-4 SHA-1 digest as five 32-bit unsigned integers (`Uint32Array`),
    /// or `undefined` when absent.
    #[wasm_bindgen(getter, js_name = sha1Digest)]
    pub fn sha1_digest(&self) -> Option<Vec<u32>> {
        self.inner.sha1_digest.map(|words| words.to_vec())
    }

    /// Whether the declared expiration date precedes `mjdUtc`, or `undefined` if undeclared.
    #[wasm_bindgen(js_name = isExpiredAtMjd)]
    pub fn is_expired_at_mjd(&self, mjd_utc: f64) -> Result<Option<bool>, JsValue> {
        Ok(self.inner.is_expired_at_mjd(i32_arg(mjd_utc, "mjdUtc")?))
    }

    /// Whether the declared expiration date precedes the UTC day of `jdUtc`, or `undefined`.
    #[wasm_bindgen(js_name = isExpiredAtJd)]
    pub fn is_expired_at_jd(&self, jd_utc: f64) -> Option<bool> {
        self.inner.is_expired_at_jd(jd_utc)
    }

    /// Classify the file's expiration state relative to `mjdUtc`.
    #[wasm_bindgen(
        js_name = expirationStatusAtMjd,
        unchecked_return_type = "LeapSecondExpirationStatus"
    )]
    pub fn expiration_status_at_mjd(&self, mjd_utc: f64) -> Result<JsValue, JsValue> {
        let status = self
            .inner
            .expiration_status_at_mjd(i32_arg(mjd_utc, "mjdUtc")?);
        to_plain_js(
            &LeapSecondExpirationStatusJs::from(status),
            "LeapSecondExpirationStatus",
        )
    }

    /// Project constant-offset (post-1972 step) entries into `LeapSecondEntry[]`.
    #[wasm_bindgen(js_name = toLeapSecondEntries, unchecked_return_type = "LeapSecondEntry[]")]
    pub fn to_leap_second_entries(&self) -> Result<JsValue, JsValue> {
        let out: Vec<LeapSecondEntryJs> = self
            .inner
            .to_leap_second_entries()
            .into_iter()
            .map(|e| LeapSecondEntryJs {
                mjd: e.mjd,
                tai_utc: e.tai_utc,
            })
            .collect();
        to_plain_js(&out, "LeapSecondEntry[]")
    }

    /// Summary of the constant-step entries in this file.
    #[wasm_bindgen(js_name = leapSecondTable, unchecked_return_type = "LeapSecondTableSummary")]
    pub fn leap_second_table(&self) -> Result<JsValue, JsValue> {
        let t = self.inner.leap_second_table();
        to_plain_js(
            &LeapSecondTableSummaryJs {
                source: t.source,
                first_mjd: t.first_mjd,
                last_mjd: t.last_mjd,
                entries: t.entries,
            },
            "LeapSecondTableSummary",
        )
    }

    /// Evaluate `TAI - UTC` in seconds at fractional UTC `mjdUtc`, including
    /// pre-1972 linear-drift segments from USNO `tai-utc.dat`, or `undefined`.
    #[wasm_bindgen(js_name = taiMinusUtcAtMjd)]
    pub fn tai_minus_utc_at_mjd(&self, mjd_utc: f64) -> Option<f64> {
        self.inner.tai_minus_utc_at_mjd(mjd_utc)
    }
}

/// Parse an IERS `finals2000A.all`, `finals2000A.daily`, or `finals2000A.data` byte slice.
#[wasm_bindgen(js_name = parseFinals2000a)]
pub fn parse_finals2000a(bytes: &[u8]) -> Result<FinalsTable, JsValue> {
    let inner = core_parse_finals2000a(bytes).map_err(eop_file_error)?;
    Ok(FinalsTable { inner })
}

/// Parse an IERS `finals.all`, `finals.daily`, or `finals.data` (IAU 1980) byte slice.
#[wasm_bindgen(js_name = parseFinalsIau1980)]
pub fn parse_finals_iau1980(bytes: &[u8]) -> Result<FinalsTable, JsValue> {
    let inner = core_parse_finals_iau1980(bytes).map_err(eop_file_error)?;
    Ok(FinalsTable { inner })
}

/// Parse an IERS EOP 20 C04 (`eopc04.1962-now`, `eopc04.12h.1984-now`, or
/// `eopc04.dPsi_dEps.IAU1980.1962-now`) byte slice.
#[wasm_bindgen(js_name = parseEop20C04)]
pub fn parse_eop_20_c04(bytes: &[u8]) -> Result<C04Table, JsValue> {
    let inner = core_parse_eop_20_c04(bytes).map_err(eop_file_error)?;
    Ok(C04Table { inner })
}

/// Parse an IERS EOP 14 C04 (`eopc04_14_IAU2000.62-now`, `eopc04_14_IAU1980.62-now`,
/// or legacy 16-column C04) byte slice.
#[wasm_bindgen(js_name = parseEop14C04)]
pub fn parse_eop_14_c04(bytes: &[u8]) -> Result<C04Table, JsValue> {
    let inner = core_parse_eop_14_c04(bytes).map_err(eop_file_error)?;
    Ok(C04Table { inner })
}

/// Parse a NIST / IETF / IANA / IERS `leap-seconds.list` byte slice and verify
/// its `#h` SHA-1 checksum.
#[wasm_bindgen(js_name = parseLeapSecondsList)]
pub fn parse_leap_seconds_list(bytes: &[u8]) -> Result<LeapSecondFile, JsValue> {
    let inner = core_parse_leap_seconds_list(bytes).map_err(eop_file_error)?;
    Ok(LeapSecondFile { inner })
}

/// Parse an IERS Bulletin C `Leap_Second.dat` byte slice.
#[wasm_bindgen(js_name = parseIersLeapSecondDat)]
pub fn parse_iers_leap_second_dat(bytes: &[u8]) -> Result<LeapSecondFile, JsValue> {
    let inner = core_parse_iers_leap_second_dat(bytes).map_err(eop_file_error)?;
    Ok(LeapSecondFile { inner })
}

/// Parse a USNO `tai-utc.dat` byte slice (pre-1972 linear drift and post-1972 steps).
#[wasm_bindgen(js_name = parseTaiUtcDat)]
pub fn parse_tai_utc_dat(bytes: &[u8]) -> Result<LeapSecondFile, JsValue> {
    let inner = core_parse_tai_utc_dat(bytes).map_err(eop_file_error)?;
    Ok(LeapSecondFile { inner })
}
