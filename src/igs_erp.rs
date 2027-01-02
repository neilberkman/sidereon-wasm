//! IGS Earth Rotation Parameter (ERP, version 2) parsing, IERS Conventions
//! (2010) Chapter 8 zonal-tide restoration, RTKLIB-compatible evaluation, and
//! Earth-orientation provider conversions.
//!
//! Thin wrapper over `sidereon_core::igs_erp`. All parsing, zonal-tide series
//! (`FUNDARG` / `RG_ZONT2`), interpolation, extrapolation, and provider
//! conversions live in the core crate.

use serde::{Deserialize, Serialize};
use serde_json::json;
use wasm_bindgen::prelude::*;

use sidereon_core::igs_erp::{
    lunisolar_fundamental_arguments as core_lunisolar_fundamental_arguments,
    zonal_tide_ut1r_correction as core_zonal_tide_ut1r_correction,
    zonal_tide_ut1s_correction as core_zonal_tide_ut1s_correction, ErpCorrelations,
    ErpError as CoreErpError, ErpEvalOptions as CoreErpEvalOptions,
    ErpLodConvention as CoreErpLodConvention, ErpNutationOffset,
    ErpOutOfRangePolicy as CoreErpOutOfRangePolicy, ErpUt1Convention as CoreErpUt1Convention,
    ErpValue as CoreErpValue, ErpZonalTidePolicy as CoreErpZonalTidePolicy,
    IgsErpFile as CoreIgsErpFile, IgsErpHeader, IgsErpRecord,
    ZonalTideCorrection as CoreZonalTideCorrection, IGS_ERP_ARCSEC_TO_RAD, UT1R_TERM_COUNT,
    UT1S_TERM_COUNT,
};

use crate::domain_error::frame_transform_cause;
use crate::earth_orientation::{
    Iers2010EarthOrientationProvider, Iers2010EopSample, PolarMotionSample,
};
use crate::error::{
    enum_arg, index_arg, range_error, reject_unknown_keys, to_plain_js, type_error, typed_error,
};
use crate::gnss_almanac::parse_scale_instant;
use crate::label::upper_snake_variant;
use sidereon_core::astro::time::eop::MissingFieldPolicy;

#[wasm_bindgen(typescript_custom_section)]
const TS_IGS_ERP: &str = r#"
export type ErpZonalTidePolicyLike =
  | ErpZonalTidePolicy
  | "refuseRegularized"
  | "restoreIers2010";

export type ErpOutOfRangePolicyLike =
  | ErpOutOfRangePolicy
  | "strict"
  | "extrapolateRtklib";

export interface ErpEvalOptions {
  zonalTidePolicy?: ErpZonalTidePolicyLike | null;
  outOfRangePolicy?: ErpOutOfRangePolicyLike | null;
}

export interface ErpCorrelations {
  xy: number;
  xUt1: number;
  yUt1: number | null;
}

export type ErpNutationOffset =
  | {
      kind: "dpsiDeps";
      dpsiRad: number;
      depsRad: number;
      dpsiSigmaRad: number | null;
      depsSigmaRad: number | null;
    }
  | {
      kind: "dxDy";
      dxRad: number;
      dyRad: number;
      dxSigmaRad: number | null;
      dySigmaRad: number | null;
    };

export interface IgsErpHeader {
  version: number;
  ut1Convention: ErpUt1Convention;
  ut1ConventionLabel: string;
  lodConvention: ErpLodConvention;
  lodConventionLabel: string;
  comments: string[];
}

export interface IgsErpRecord {
  mjdUtc: number;
  xpRad: number;
  ypRad: number;
  xpArcsec: number;
  ypArcsec: number;
  ut1S: number;
  lodSD: number;
  xpSigmaRad: number | null;
  ypSigmaRad: number | null;
  ut1SigmaS: number | null;
  lodSigmaSD: number | null;
  nr: number | null;
  nf: number | null;
  nt: number | null;
  xprRadD: number | null;
  yprRadD: number | null;
  xprArcsecD: number | null;
  yprArcsecD: number | null;
  xprSigmaRadD: number | null;
  yprSigmaRadD: number | null;
  correlations: ErpCorrelations | null;
  nutation: ErpNutationOffset | null;
  ttJulianCenturies: number;
}

export interface ErpValue {
  mjdUtc: number;
  xpRad: number;
  ypRad: number;
  xpArcsec: number;
  ypArcsec: number;
  ut1MinusUtcS: number;
  ut1MinusTaiS: number;
  lodSD: number;
  xprRadD: number | null;
  yprRadD: number | null;
  extrapolated: boolean;
  zonalTidesRestored: boolean;
}

export interface ZonalTideCorrection {
  dut1S: number;
  dlodSD: number;
  domegaRadS: number;
}

export type ErpErrorDetail =
  | { kind: "EMPTY_INPUT" }
  | { kind: "INVALID_UTF8" }
  | { kind: "UNSUPPORTED_VERSION"; line: number; reason: string }
  | { kind: "INVALID_HEADER"; line: number; reason: string }
  | { kind: "MIXED_CONVENTIONS"; line: number }
  | { kind: "MALFORMED_LINE"; line: number; reason: string }
  | { kind: "MALFORMED_FIELD"; line: number; field: string; reason: string; cause: NmeaFieldError }
  | { kind: "ZONAL_TIDES_REMOVED"; ut1: string; lod: string }
  | { kind: "OUT_OF_COVERAGE"; requestedMjd: number; firstMjd: number; lastMjd: number }
  | { kind: "INVALID_INPUT"; field: string; reason: string }
  | { kind: "PROVIDER_ERROR"; message: string; cause: FrameTransformCause }
  | { kind: string };
"#;

/// Arcseconds to radians matching RTKLIB `AS2R = (PI / 180) / 3600`.
#[wasm_bindgen(js_name = igsErpArcsecToRad)]
pub fn igs_erp_arcsec_to_rad() -> f64 {
    IGS_ERP_ARCSEC_TO_RAD
}

/// Number of short-period zonal Earth tide terms (< 35 days, `UT1R`/`LODR`).
#[wasm_bindgen(js_name = ut1rTermCount)]
pub fn ut1r_term_count() -> usize {
    UT1R_TERM_COUNT
}

/// Total number of zonal Earth tide terms in IERS Conventions (2010) Table 8.1 (`UT1S`/`LODS`).
#[wasm_bindgen(js_name = ut1sTermCount)]
pub fn ut1s_term_count() -> usize {
    UT1S_TERM_COUNT
}

/// UT1 column convention declared in an IGS ERP version 2 header.
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ErpUt1Convention {
    Ut1MinusUtc,
    Ut1MinusTai,
    Ut1rMinusUtc,
    Ut1rMinusTai,
    Ut1sMinusUtc,
    Ut1sMinusTai,
}

impl From<CoreErpUt1Convention> for ErpUt1Convention {
    fn from(value: CoreErpUt1Convention) -> Self {
        match value {
            CoreErpUt1Convention::Ut1MinusUtc => Self::Ut1MinusUtc,
            CoreErpUt1Convention::Ut1MinusTai => Self::Ut1MinusTai,
            CoreErpUt1Convention::Ut1rMinusUtc => Self::Ut1rMinusUtc,
            CoreErpUt1Convention::Ut1rMinusTai => Self::Ut1rMinusTai,
            CoreErpUt1Convention::Ut1sMinusUtc => Self::Ut1sMinusUtc,
            CoreErpUt1Convention::Ut1sMinusTai => Self::Ut1sMinusTai,
            _ => Self::Ut1MinusUtc,
        }
    }
}

impl From<ErpUt1Convention> for CoreErpUt1Convention {
    fn from(value: ErpUt1Convention) -> Self {
        match value {
            ErpUt1Convention::Ut1MinusUtc => Self::Ut1MinusUtc,
            ErpUt1Convention::Ut1MinusTai => Self::Ut1MinusTai,
            ErpUt1Convention::Ut1rMinusUtc => Self::Ut1rMinusUtc,
            ErpUt1Convention::Ut1rMinusTai => Self::Ut1rMinusTai,
            ErpUt1Convention::Ut1sMinusUtc => Self::Ut1sMinusUtc,
            ErpUt1Convention::Ut1sMinusTai => Self::Ut1sMinusTai,
        }
    }
}

fn ut1_convention_str(value: CoreErpUt1Convention) -> &'static str {
    match value {
        CoreErpUt1Convention::Ut1MinusUtc => "ut1MinusUtc",
        CoreErpUt1Convention::Ut1MinusTai => "ut1MinusTai",
        CoreErpUt1Convention::Ut1rMinusUtc => "ut1rMinusUtc",
        CoreErpUt1Convention::Ut1rMinusTai => "ut1rMinusTai",
        CoreErpUt1Convention::Ut1sMinusUtc => "ut1sMinusUtc",
        CoreErpUt1Convention::Ut1sMinusTai => "ut1sMinusTai",
        _ => "unknown",
    }
}

const ERP_UT1_CONVENTIONS: &[CoreErpUt1Convention] = &[
    CoreErpUt1Convention::Ut1MinusUtc,
    CoreErpUt1Convention::Ut1MinusTai,
    CoreErpUt1Convention::Ut1rMinusUtc,
    CoreErpUt1Convention::Ut1rMinusTai,
    CoreErpUt1Convention::Ut1sMinusUtc,
    CoreErpUt1Convention::Ut1sMinusTai,
];

fn parse_ut1_convention(convention: f64) -> Result<CoreErpUt1Convention, JsValue> {
    enum_arg(
        convention,
        "convention",
        "ErpUt1Convention",
        ERP_UT1_CONVENTIONS,
    )
}

/// Stable camelCase string label for an [`ErpUt1Convention`] value.
#[wasm_bindgen(js_name = erpUt1ConventionLabel)]
pub fn erp_ut1_convention_label(
    #[wasm_bindgen(unchecked_param_type = "ErpUt1Convention")] convention: f64,
) -> Result<String, JsValue> {
    Ok(ut1_convention_str(parse_ut1_convention(convention)?).to_owned())
}

/// Whether `convention` references `TAI` rather than `UTC`.
#[wasm_bindgen(js_name = erpUt1ConventionIsTaiReferenced)]
pub fn erp_ut1_convention_is_tai_referenced(
    #[wasm_bindgen(unchecked_param_type = "ErpUt1Convention")] convention: f64,
) -> Result<bool, JsValue> {
    Ok(parse_ut1_convention(convention)?.is_tai_referenced())
}

/// Whether `convention` has zonal Earth tides removed (`UT1R` or `UT1S`).
#[wasm_bindgen(js_name = erpUt1ConventionHasZonalTidesRemoved)]
pub fn erp_ut1_convention_has_zonal_tides_removed(
    #[wasm_bindgen(unchecked_param_type = "ErpUt1Convention")] convention: f64,
) -> Result<bool, JsValue> {
    Ok(parse_ut1_convention(convention)?.has_zonal_tides_removed())
}

/// Return the full (non-regularized) counterpart of `convention`.
#[wasm_bindgen(js_name = erpUt1ConventionFull)]
pub fn erp_ut1_convention_full(
    #[wasm_bindgen(unchecked_param_type = "ErpUt1Convention")] convention: f64,
) -> Result<ErpUt1Convention, JsValue> {
    Ok(parse_ut1_convention(convention)?.full_convention().into())
}

/// Length-of-day column convention declared in an IGS ERP version 2 header.
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ErpLodConvention {
    Lod,
    LodR,
    LodS,
}

impl From<CoreErpLodConvention> for ErpLodConvention {
    fn from(value: CoreErpLodConvention) -> Self {
        match value {
            CoreErpLodConvention::Lod => Self::Lod,
            CoreErpLodConvention::LodR => Self::LodR,
            CoreErpLodConvention::LodS => Self::LodS,
            _ => Self::Lod,
        }
    }
}

impl From<ErpLodConvention> for CoreErpLodConvention {
    fn from(value: ErpLodConvention) -> Self {
        match value {
            ErpLodConvention::Lod => Self::Lod,
            ErpLodConvention::LodR => Self::LodR,
            ErpLodConvention::LodS => Self::LodS,
        }
    }
}

fn lod_convention_str(value: CoreErpLodConvention) -> &'static str {
    match value {
        CoreErpLodConvention::Lod => "lod",
        CoreErpLodConvention::LodR => "lodR",
        CoreErpLodConvention::LodS => "lodS",
        _ => "unknown",
    }
}

const ERP_LOD_CONVENTIONS: &[CoreErpLodConvention] = &[
    CoreErpLodConvention::Lod,
    CoreErpLodConvention::LodR,
    CoreErpLodConvention::LodS,
];

fn parse_lod_convention(convention: f64) -> Result<CoreErpLodConvention, JsValue> {
    enum_arg(
        convention,
        "convention",
        "ErpLodConvention",
        ERP_LOD_CONVENTIONS,
    )
}

/// Stable camelCase string label for an [`ErpLodConvention`] value.
#[wasm_bindgen(js_name = erpLodConventionLabel)]
pub fn erp_lod_convention_label(
    #[wasm_bindgen(unchecked_param_type = "ErpLodConvention")] convention: f64,
) -> Result<String, JsValue> {
    Ok(lod_convention_str(parse_lod_convention(convention)?).to_owned())
}

/// Whether `convention` has zonal Earth tides removed (`LODR` or `LODS`).
#[wasm_bindgen(js_name = erpLodConventionHasZonalTidesRemoved)]
pub fn erp_lod_convention_has_zonal_tides_removed(
    #[wasm_bindgen(unchecked_param_type = "ErpLodConvention")] convention: f64,
) -> Result<bool, JsValue> {
    Ok(parse_lod_convention(convention)?.has_zonal_tides_removed())
}

/// Policy for handling regularized `UT1R`/`LODR` or `UT1S`/`LODS` columns.
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ErpZonalTidePolicy {
    RefuseRegularized,
    RestoreIers2010,
}

impl From<ErpZonalTidePolicy> for CoreErpZonalTidePolicy {
    fn from(value: ErpZonalTidePolicy) -> Self {
        match value {
            ErpZonalTidePolicy::RefuseRegularized => Self::RefuseRegularized,
            ErpZonalTidePolicy::RestoreIers2010 => Self::RestoreIers2010,
        }
    }
}

/// Stable string label for an [`ErpZonalTidePolicy`] value.
#[wasm_bindgen(js_name = erpZonalTidePolicyLabel)]
pub fn erp_zonal_tide_policy_label(
    #[wasm_bindgen(unchecked_param_type = "ErpZonalTidePolicy")] policy: f64,
) -> Result<String, JsValue> {
    let policy = enum_arg(
        policy,
        "policy",
        "ErpZonalTidePolicy",
        &[
            ErpZonalTidePolicy::RefuseRegularized,
            ErpZonalTidePolicy::RestoreIers2010,
        ],
    )?;
    Ok(match policy {
        ErpZonalTidePolicy::RefuseRegularized => "refuseRegularized",
        ErpZonalTidePolicy::RestoreIers2010 => "restoreIers2010",
    }
    .to_owned())
}

/// Policy for queries outside the closed MJD span of an [`IgsErpFile`].
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ErpOutOfRangePolicy {
    Strict,
    ExtrapolateRtklib,
}

impl From<ErpOutOfRangePolicy> for CoreErpOutOfRangePolicy {
    fn from(value: ErpOutOfRangePolicy) -> Self {
        match value {
            ErpOutOfRangePolicy::Strict => Self::Strict,
            ErpOutOfRangePolicy::ExtrapolateRtklib => Self::ExtrapolateRtklib,
        }
    }
}

/// Stable string label for an [`ErpOutOfRangePolicy`] value.
#[wasm_bindgen(js_name = erpOutOfRangePolicyLabel)]
pub fn erp_out_of_range_policy_label(
    #[wasm_bindgen(unchecked_param_type = "ErpOutOfRangePolicy")] policy: f64,
) -> Result<String, JsValue> {
    let policy = enum_arg(
        policy,
        "policy",
        "ErpOutOfRangePolicy",
        &[
            ErpOutOfRangePolicy::Strict,
            ErpOutOfRangePolicy::ExtrapolateRtklib,
        ],
    )?;
    Ok(match policy {
        ErpOutOfRangePolicy::Strict => "strict",
        ErpOutOfRangePolicy::ExtrapolateRtklib => "extrapolateRtklib",
    }
    .to_owned())
}

fn erp_error_detail(error: &CoreErpError) -> serde_json::Value {
    match error {
        CoreErpError::EmptyInput => json!({ "kind": "EMPTY_INPUT" }),
        CoreErpError::InvalidUtf8 => json!({ "kind": "INVALID_UTF8" }),
        CoreErpError::UnsupportedVersion { line, reason } => json!({
            "kind": "UNSUPPORTED_VERSION",
            "line": line,
            "reason": reason,
        }),
        CoreErpError::InvalidHeader { line, reason } => json!({
            "kind": "INVALID_HEADER",
            "line": line,
            "reason": reason,
        }),
        CoreErpError::MixedConventions { line } => json!({
            "kind": "MIXED_CONVENTIONS",
            "line": line,
        }),
        CoreErpError::MalformedLine { line, reason } => json!({
            "kind": "MALFORMED_LINE",
            "line": line,
            "reason": reason,
        }),
        CoreErpError::MalformedField { line, error } => json!({
            "kind": "MALFORMED_FIELD",
            "line": line,
            "field": error.field(),
            "reason": error.reason(),
            "cause": crate::core_error::field_error_js(error),
        }),
        CoreErpError::ZonalTidesRemoved { ut1, lod } => json!({
            "kind": "ZONAL_TIDES_REMOVED",
            "ut1": ut1_convention_str(*ut1),
            "lod": lod_convention_str(*lod),
        }),
        CoreErpError::OutOfCoverage {
            requested_mjd,
            first_mjd,
            last_mjd,
        } => json!({
            "kind": "OUT_OF_COVERAGE",
            "requestedMjd": requested_mjd,
            "firstMjd": first_mjd,
            "lastMjd": last_mjd,
        }),
        CoreErpError::InvalidInput { field, reason } => json!({
            "kind": "INVALID_INPUT",
            "field": field,
            "reason": reason,
        }),
        CoreErpError::ProviderError(err) => json!({
            "kind": "PROVIDER_ERROR",
            "message": err.to_string(),
            "cause": frame_transform_cause(*err),
        }),
        other => json!({ "kind": upper_snake_variant(other) }),
    }
}

fn erp_error(error: CoreErpError) -> JsValue {
    let detail = erp_error_detail(&error);
    typed_error("ErpError", &error.to_string(), detail)
}

#[derive(Deserialize)]
#[serde(untagged)]
enum ZonalTidePolicyInput {
    Enum(f64),
    Label(String),
}

fn parse_zonal_tide_policy(value: ZonalTidePolicyInput) -> Result<CoreErpZonalTidePolicy, JsValue> {
    match value {
        ZonalTidePolicyInput::Enum(num) => match index_arg(num, "zonalTidePolicy")? {
            0 => Ok(CoreErpZonalTidePolicy::RefuseRegularized),
            1 => Ok(CoreErpZonalTidePolicy::RestoreIers2010),
            _ => Err(range_error("zonalTidePolicy must be an ErpZonalTidePolicy value")),
        },
        ZonalTidePolicyInput::Label(label) => match label.as_str() {
            "refuseRegularized" | "refuse_regularized" => {
                Ok(CoreErpZonalTidePolicy::RefuseRegularized)
            }
            "restoreIers2010" | "restore_iers2010" => Ok(CoreErpZonalTidePolicy::RestoreIers2010),
            other => Err(type_error(&format!(
                "invalid zonalTidePolicy {other:?}: expected \"refuseRegularized\" or \"restoreIers2010\""
            ))),
        },
    }
}

fn parse_zonal_tide_policy_js(value: JsValue) -> Result<CoreErpZonalTidePolicy, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(CoreErpZonalTidePolicy::default());
    }
    let input: ZonalTidePolicyInput = crate::decode::from_value(value)
        .map_err(|e| type_error(&format!("invalid zonalTidePolicy: {e}")))?;
    parse_zonal_tide_policy(input)
}

#[derive(Deserialize)]
#[serde(untagged)]
enum OutOfRangePolicyInput {
    Enum(f64),
    Label(String),
}

fn parse_out_of_range_policy(
    value: OutOfRangePolicyInput,
) -> Result<CoreErpOutOfRangePolicy, JsValue> {
    match value {
        OutOfRangePolicyInput::Enum(num) => match index_arg(num, "outOfRangePolicy")? {
            0 => Ok(CoreErpOutOfRangePolicy::Strict),
            1 => Ok(CoreErpOutOfRangePolicy::ExtrapolateRtklib),
            _ => Err(range_error(
                "outOfRangePolicy must be an ErpOutOfRangePolicy value",
            )),
        },
        OutOfRangePolicyInput::Label(label) => match label.as_str() {
            "strict" => Ok(CoreErpOutOfRangePolicy::Strict),
            "extrapolateRtklib" | "extrapolate_rtklib" => {
                Ok(CoreErpOutOfRangePolicy::ExtrapolateRtklib)
            }
            other => Err(type_error(&format!(
                "invalid outOfRangePolicy {other:?}: expected \"strict\" or \"extrapolateRtklib\""
            ))),
        },
    }
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct ErpEvalOptionsInput {
    zonal_tide_policy: Option<ZonalTidePolicyInput>,
    out_of_range_policy: Option<OutOfRangePolicyInput>,
}

fn parse_erp_eval_options(value: JsValue) -> Result<CoreErpEvalOptions, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(CoreErpEvalOptions::default());
    }
    reject_unknown_keys(
        &value,
        "ErpEvalOptions",
        &["zonalTidePolicy", "outOfRangePolicy"],
    )?;
    let input: ErpEvalOptionsInput = crate::decode::part_from_value(value)
        .map_err(|e| type_error(&format!("invalid ErpEvalOptions: {e}")))?;
    let mut opts = CoreErpEvalOptions::default();
    if let Some(p) = input.zonal_tide_policy {
        opts = opts.with_zonal_tide_policy(parse_zonal_tide_policy(p)?);
    }
    if let Some(p) = input.out_of_range_policy {
        opts = opts.with_out_of_range_policy(parse_out_of_range_policy(p)?);
    }
    Ok(opts)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ErpCorrelationsJs {
    xy: f64,
    x_ut1: f64,
    y_ut1: Option<f64>,
}

impl From<ErpCorrelations> for ErpCorrelationsJs {
    fn from(c: ErpCorrelations) -> Self {
        Self {
            xy: c.xy,
            x_ut1: c.x_ut1,
            y_ut1: c.y_ut1,
        }
    }
}

#[derive(Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum ErpNutationOffsetJs {
    DpsiDeps {
        dpsi_rad: f64,
        deps_rad: f64,
        dpsi_sigma_rad: Option<f64>,
        deps_sigma_rad: Option<f64>,
    },
    DxDy {
        dx_rad: f64,
        dy_rad: f64,
        dx_sigma_rad: Option<f64>,
        dy_sigma_rad: Option<f64>,
    },
}

impl From<ErpNutationOffset> for ErpNutationOffsetJs {
    fn from(n: ErpNutationOffset) -> Self {
        match n {
            ErpNutationOffset::DpsiDeps {
                dpsi_rad,
                deps_rad,
                dpsi_sigma_rad,
                deps_sigma_rad,
            } => Self::DpsiDeps {
                dpsi_rad,
                deps_rad,
                dpsi_sigma_rad,
                deps_sigma_rad,
            },
            ErpNutationOffset::DxDy {
                dx_rad,
                dy_rad,
                dx_sigma_rad,
                dy_sigma_rad,
            } => Self::DxDy {
                dx_rad,
                dy_rad,
                dx_sigma_rad,
                dy_sigma_rad,
            },
            _ => Self::DxDy {
                dx_rad: 0.0,
                dy_rad: 0.0,
                dx_sigma_rad: None,
                dy_sigma_rad: None,
            },
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct IgsErpHeaderJs {
    version: u8,
    ut1_convention: u32,
    ut1_convention_label: &'static str,
    lod_convention: u32,
    lod_convention_label: &'static str,
    comments: Vec<String>,
}

impl From<&IgsErpHeader> for IgsErpHeaderJs {
    fn from(h: &IgsErpHeader) -> Self {
        Self {
            version: h.version,
            ut1_convention: ErpUt1Convention::from(h.ut1_convention) as u32,
            ut1_convention_label: ut1_convention_str(h.ut1_convention),
            lod_convention: ErpLodConvention::from(h.lod_convention) as u32,
            lod_convention_label: lod_convention_str(h.lod_convention),
            comments: h.comments.clone(),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct IgsErpRecordJs {
    mjd_utc: f64,
    xp_rad: f64,
    yp_rad: f64,
    xp_arcsec: f64,
    yp_arcsec: f64,
    ut1_s: f64,
    #[serde(rename = "lodSD")]
    lod_s_d: f64,
    xp_sigma_rad: Option<f64>,
    yp_sigma_rad: Option<f64>,
    ut1_sigma_s: Option<f64>,
    #[serde(rename = "lodSigmaSD")]
    lod_sigma_s_d: Option<f64>,
    nr: Option<u32>,
    nf: Option<u32>,
    nt: Option<u32>,
    #[serde(rename = "xprRadD")]
    xpr_rad_d: Option<f64>,
    #[serde(rename = "yprRadD")]
    ypr_rad_d: Option<f64>,
    #[serde(rename = "xprArcsecD")]
    xpr_arcsec_d: Option<f64>,
    #[serde(rename = "yprArcsecD")]
    ypr_arcsec_d: Option<f64>,
    #[serde(rename = "xprSigmaRadD")]
    xpr_sigma_rad_d: Option<f64>,
    #[serde(rename = "yprSigmaRadD")]
    ypr_sigma_rad_d: Option<f64>,
    correlations: Option<ErpCorrelationsJs>,
    nutation: Option<ErpNutationOffsetJs>,
    tt_julian_centuries: f64,
}

impl From<&IgsErpRecord> for IgsErpRecordJs {
    fn from(r: &IgsErpRecord) -> Self {
        Self {
            mjd_utc: r.mjd_utc,
            xp_rad: r.xp_rad,
            yp_rad: r.yp_rad,
            xp_arcsec: r.xp_arcsec(),
            yp_arcsec: r.yp_arcsec(),
            ut1_s: r.ut1_s,
            lod_s_d: r.lod_s_d,
            xp_sigma_rad: r.xp_sigma_rad,
            yp_sigma_rad: r.yp_sigma_rad,
            ut1_sigma_s: r.ut1_sigma_s,
            lod_sigma_s_d: r.lod_sigma_s_d,
            nr: r.nr,
            nf: r.nf,
            nt: r.nt,
            xpr_rad_d: r.xpr_rad_d,
            ypr_rad_d: r.ypr_rad_d,
            xpr_arcsec_d: r.xpr_arcsec_d(),
            ypr_arcsec_d: r.ypr_arcsec_d(),
            xpr_sigma_rad_d: r.xpr_sigma_rad_d,
            ypr_sigma_rad_d: r.ypr_sigma_rad_d,
            correlations: r.correlations.map(ErpCorrelationsJs::from),
            nutation: r.nutation.map(ErpNutationOffsetJs::from),
            tt_julian_centuries: r.tt_julian_centuries(),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ErpValueJs {
    mjd_utc: f64,
    xp_rad: f64,
    yp_rad: f64,
    xp_arcsec: f64,
    yp_arcsec: f64,
    ut1_minus_utc_s: f64,
    ut1_minus_tai_s: f64,
    #[serde(rename = "lodSD")]
    lod_s_d: f64,
    #[serde(rename = "xprRadD")]
    xpr_rad_d: Option<f64>,
    #[serde(rename = "yprRadD")]
    ypr_rad_d: Option<f64>,
    extrapolated: bool,
    zonal_tides_restored: bool,
}

impl ErpValueJs {
    fn try_from_core(v: CoreErpValue) -> Result<Self, CoreErpError> {
        let xp_arcsec = v.xp_arcsec();
        let yp_arcsec = v.yp_arcsec();
        if !xp_arcsec.is_finite() || !yp_arcsec.is_finite() {
            return Err(CoreErpError::InvalidInput {
                field: "mjd_utc",
                reason: "evaluated ERP pole coordinates overflow arcsecond representation",
            });
        }
        Ok(Self {
            mjd_utc: v.mjd_utc,
            xp_rad: v.xp_rad,
            yp_rad: v.yp_rad,
            xp_arcsec,
            yp_arcsec,
            ut1_minus_utc_s: v.ut1_minus_utc_s,
            ut1_minus_tai_s: v.ut1_minus_tai_s,
            lod_s_d: v.lod_s_d,
            xpr_rad_d: v.xpr_rad_d,
            ypr_rad_d: v.ypr_rad_d,
            extrapolated: v.extrapolated,
            zonal_tides_restored: v.zonal_tides_restored,
        })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ZonalTideCorrectionJs {
    dut1_s: f64,
    #[serde(rename = "dlodSD")]
    dlod_s_d: f64,
    domega_rad_s: f64,
}

impl From<CoreZonalTideCorrection> for ZonalTideCorrectionJs {
    fn from(c: CoreZonalTideCorrection) -> Self {
        Self {
            dut1_s: c.dut1_s,
            dlod_s_d: c.dlod_s_d,
            domega_rad_s: c.domega_rad_s,
        }
    }
}

/// Evaluate IERS Conventions (2010) Simon et al. (1994) lunisolar fundamental
/// arguments `[l, l', F, D, Omega]` in radians at `tJc` (TT Julian centuries
/// since J2000).
#[wasm_bindgen(js_name = lunisolarFundamentalArguments)]
pub fn lunisolar_fundamental_arguments(t_jc: f64) -> Result<Vec<f64>, JsValue> {
    let args = core_lunisolar_fundamental_arguments(t_jc).map_err(erp_error)?;
    Ok(args.to_vec())
}

/// Evaluate the 41-term short-period zonal Earth tide correction (`UT1 - UT1R`,
/// `LOD - LODR`, `Omega - OmegaR`) at `tJc` (TT Julian centuries since J2000).
#[wasm_bindgen(js_name = zonalTideUt1rCorrection, unchecked_return_type = "ZonalTideCorrection")]
pub fn zonal_tide_ut1r_correction(t_jc: f64) -> Result<JsValue, JsValue> {
    let corr = core_zonal_tide_ut1r_correction(t_jc).map_err(erp_error)?;
    to_plain_js(&ZonalTideCorrectionJs::from(corr), "ZonalTideCorrection")
}

/// Evaluate the full 62-term zonal Earth tide correction (`UT1 - UT1S`,
/// `LOD - LODS`, `Omega - OmegaS`) at `tJc` (TT Julian centuries since J2000).
#[wasm_bindgen(js_name = zonalTideUt1sCorrection, unchecked_return_type = "ZonalTideCorrection")]
pub fn zonal_tide_ut1s_correction(t_jc: f64) -> Result<JsValue, JsValue> {
    let corr = core_zonal_tide_ut1s_correction(t_jc).map_err(erp_error)?;
    to_plain_js(&ZonalTideCorrectionJs::from(corr), "ZonalTideCorrection")
}

/// A parsed IGS Earth Rotation Parameter (ERP, version 2) file.
#[wasm_bindgen]
#[derive(Clone, PartialEq)]
pub struct IgsErpFile {
    inner: CoreIgsErpFile,
}

fn missing_celestial_pole_policy(value: JsValue) -> Result<MissingFieldPolicy, JsValue> {
    let stated: Option<crate::eop::MissingFieldPolicyInput> = crate::decode::from_value(value)
        .map_err(|e| type_error(&format!("invalid missingCelestialPole: {e}")))?;
    stated.map_or_else(
        || Ok(MissingFieldPolicy::default()),
        |policy| crate::eop::parse_missing_field_policy(policy, "missingCelestialPole"),
    )
}

#[wasm_bindgen]
impl IgsErpFile {
    /// Parse an IGS ERP version 2 file from UTF-8 text.
    pub fn parse(text: &str) -> Result<IgsErpFile, JsValue> {
        let inner = CoreIgsErpFile::parse(text).map_err(erp_error)?;
        Ok(Self { inner })
    }

    /// Parse an IGS ERP version 2 file from raw UTF-8 bytes.
    #[wasm_bindgen(js_name = parseBytes)]
    pub fn parse_bytes(bytes: &[u8]) -> Result<IgsErpFile, JsValue> {
        let inner = CoreIgsErpFile::parse_bytes(bytes).map_err(erp_error)?;
        Ok(Self { inner })
    }

    /// Compare two parsed ERP files for exact equality.
    pub fn equals(&self, other: &IgsErpFile) -> bool {
        self.inner == other.inner
    }

    /// Parsed header metadata and declared UT1/LOD conventions.
    #[wasm_bindgen(getter, unchecked_return_type = "IgsErpHeader")]
    pub fn header(&self) -> Result<JsValue, JsValue> {
        to_plain_js(&IgsErpHeaderJs::from(&self.inner.header), "IgsErpHeader")
    }

    /// Number of time-ordered ERP records in this file.
    #[wasm_bindgen(getter)]
    pub fn length(&self) -> usize {
        self.inner.records.len()
    }

    /// All ERP records in time order.
    #[wasm_bindgen(getter, unchecked_return_type = "IgsErpRecord[]")]
    pub fn records(&self) -> Result<JsValue, JsValue> {
        let out: Vec<IgsErpRecordJs> = self
            .inner
            .records
            .iter()
            .map(IgsErpRecordJs::from)
            .collect();
        to_plain_js(&out, "IgsErpRecord[]")
    }

    /// Return the ERP record at zero-based `index`.
    #[wasm_bindgen(js_name = recordAt, unchecked_return_type = "IgsErpRecord")]
    pub fn record_at(&self, index: f64) -> Result<JsValue, JsValue> {
        let idx = index_arg(index, "index")?;
        let record = self.inner.records.get(idx).ok_or_else(|| {
            range_error(&format!(
                "ERP record index {idx} out of range (length {})",
                self.inner.records.len()
            ))
        })?;
        to_plain_js(&IgsErpRecordJs::from(record), "IgsErpRecord")
    }

    /// Whether either the UT1 or LOD column has zonal Earth tides removed
    /// (`UT1R`, `UT1S`, `LODR`, or `LODS`).
    #[wasm_bindgen(getter, js_name = hasZonalTidesRemoved)]
    pub fn has_zonal_tides_removed(&self) -> bool {
        self.inner.has_zonal_tides_removed()
    }

    /// Return a copy of this file with IERS Conventions (2010) Chapter 8 zonal
    /// Earth tides restored onto any `UT1R`/`LODR` or `UT1S`/`LODS` columns.
    #[wasm_bindgen(js_name = restoreZonalTides)]
    pub fn restore_zonal_tides(&self) -> Result<IgsErpFile, JsValue> {
        let inner = self.inner.restore_zonal_tides().map_err(erp_error)?;
        Ok(Self { inner })
    }

    /// Evaluate pole coordinates, `UT1 - UTC`, `UT1 - TAI`, and `LOD` at `epoch`
    /// using strict defaults (`RefuseRegularized`, `Strict`).
    #[wasm_bindgen(unchecked_return_type = "ErpValue")]
    pub fn evaluate(
        &self,
        #[wasm_bindgen(unchecked_param_type = "ScaleInstantInput")] epoch: JsValue,
    ) -> Result<JsValue, JsValue> {
        let epoch = parse_scale_instant(epoch, "epoch")?;
        let val = self.inner.evaluate(epoch).map_err(erp_error)?;
        let js_val = ErpValueJs::try_from_core(val).map_err(erp_error)?;
        to_plain_js(&js_val, "ErpValue")
    }

    /// Evaluate ERP values at `epoch` under explicit `ErpEvalOptions`.
    #[wasm_bindgen(js_name = evaluateWithOptions, unchecked_return_type = "ErpValue")]
    pub fn evaluate_with_options(
        &self,
        #[wasm_bindgen(unchecked_param_type = "ScaleInstantInput")] epoch: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "ErpEvalOptions | null")] options: JsValue,
    ) -> Result<JsValue, JsValue> {
        let epoch = parse_scale_instant(epoch, "epoch")?;
        let options = parse_erp_eval_options(options)?;
        let val = self
            .inner
            .evaluate_with_options(epoch, options)
            .map_err(erp_error)?;
        let js_val = ErpValueJs::try_from_core(val).map_err(erp_error)?;
        to_plain_js(&js_val, "ErpValue")
    }

    /// Evaluate ERP values at a UTC Modified Julian Date under explicit
    /// `ErpEvalOptions`.
    #[wasm_bindgen(js_name = evaluateAtUtcMjd, unchecked_return_type = "ErpValue")]
    pub fn evaluate_at_utc_mjd(
        &self,
        mjd_utc: f64,
        #[wasm_bindgen(unchecked_optional_param_type = "ErpEvalOptions | null")] options: JsValue,
    ) -> Result<JsValue, JsValue> {
        let options = parse_erp_eval_options(options)?;
        let val = self
            .inner
            .evaluate_at_utc_mjd(mjd_utc, options)
            .map_err(erp_error)?;
        let js_val = ErpValueJs::try_from_core(val).map_err(erp_error)?;
        to_plain_js(&js_val, "ErpValue")
    }

    /// Convert this ERP file into daily midnight-UTC [`Iers2010EopSample`]
    /// entries spanning the integer UTC MJDs covered by the file. Throws when
    /// adjacent records are out of order or more than 37 days apart.
    /// `missingCelestialPole` says what days without `dX`/`dY` become: `"keep"`
    /// (the default) leaves them missing, `"zero"` states zero, `"skipRow"`
    /// leaves the day out.
    #[wasm_bindgen(js_name = toIers2010EopSamples)]
    pub fn to_iers2010_eop_samples(
        &self,
        #[wasm_bindgen(unchecked_optional_param_type = "ErpZonalTidePolicyLike | null")]
        tide_policy: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "MissingFieldPolicyLike | null")]
        missing_celestial_pole: JsValue,
    ) -> Result<Vec<Iers2010EopSample>, JsValue> {
        let policy = parse_zonal_tide_policy_js(tide_policy)?;
        let samples = self
            .inner
            .to_iers2010_eop_samples_with_policy(
                policy,
                missing_celestial_pole_policy(missing_celestial_pole)?,
            )
            .map_err(erp_error)?;
        Ok(samples
            .into_iter()
            .map(Iers2010EopSample::from_core)
            .collect())
    }

    /// Convert this ERP file directly into a strict
    /// [`Iers2010EarthOrientationProvider`] over the covered midnight-UTC days.
    /// Throws when adjacent records are out of order or more than 37 days apart.
    /// `missingCelestialPole` is that of `toIers2010EopSamples`; with `"keep"`
    /// the provider refuses epochs next to a day without `dX`/`dY`.
    #[wasm_bindgen(js_name = toIers2010Provider)]
    pub fn to_iers2010_provider(
        &self,
        #[wasm_bindgen(unchecked_optional_param_type = "ErpZonalTidePolicyLike | null")]
        tide_policy: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "MissingFieldPolicyLike | null")]
        missing_celestial_pole: JsValue,
    ) -> Result<Iers2010EarthOrientationProvider, JsValue> {
        let policy = parse_zonal_tide_policy_js(tide_policy)?;
        let provider = self
            .inner
            .to_iers2010_provider_with_policy(
                policy,
                missing_celestial_pole_policy(missing_celestial_pole)?,
            )
            .map_err(erp_error)?;
        Ok(Iers2010EarthOrientationProvider::from_core(provider))
    }

    /// Convert every ERP record's terrestrial pole coordinates into
    /// [`PolarMotionSample`] values.
    #[wasm_bindgen(js_name = toPolarMotionSamples)]
    pub fn to_polar_motion_samples(&self) -> Result<Vec<PolarMotionSample>, JsValue> {
        let samples = self.inner.to_polar_motion_samples().map_err(erp_error)?;
        Ok(samples
            .into_iter()
            .map(PolarMotionSample::from_core)
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::{erp_error_detail, ErpValueJs};
    use sidereon_core::astro::frames::transforms::FrameTransformError;
    use sidereon_core::astro::time::DegradeReason;
    use sidereon_core::igs_erp::{
        ErpError as CoreErpError, ErpEvalOptions, ErpOutOfRangePolicy, IgsErpFile as CoreIgsErpFile,
    };
    use sidereon_core::nmea::FieldError;

    #[test]
    fn provider_error_preserves_structured_frame_transform_cause() {
        let invalid = CoreErpError::ProviderError(FrameTransformError::InvalidInput {
            field: "samples",
            reason: "MJDs must be strictly increasing",
        });
        let detail = erp_error_detail(&invalid);
        assert_eq!(detail["kind"], "PROVIDER_ERROR");
        assert!(detail["message"].as_str().is_some_and(|s| !s.is_empty()));
        assert_eq!(detail["cause"]["kind"], "invalidInput");
        assert_eq!(detail["cause"]["field"], "samples");
        assert_eq!(
            detail["cause"]["reason"],
            "MJDs must be strictly increasing"
        );

        let outside = CoreErpError::ProviderError(FrameTransformError::Ut1OutsideCoverage {
            reason: DegradeReason::AfterCoverage,
        });
        let outside_detail = erp_error_detail(&outside);
        assert_eq!(outside_detail["kind"], "PROVIDER_ERROR");
        assert_eq!(outside_detail["cause"]["kind"], "ut1OutsideCoverage");
        assert_eq!(outside_detail["cause"]["reason"], "afterCoverage");
    }

    #[test]
    fn malformed_field_preserves_structured_field_error_cause() {
        let err = CoreErpError::MalformedField {
            line: 7,
            error: FieldError::FloatParse {
                field: "MJD",
                value: "BAD_MJD".to_string(),
            },
        };
        let detail = erp_error_detail(&err);
        assert_eq!(detail["kind"], "MALFORMED_FIELD");
        assert_eq!(detail["line"], 7);
        assert_eq!(detail["field"], "MJD");
        assert_eq!(detail["reason"], "invalid float");
        assert_eq!(detail["cause"]["kind"], "floatParse");
        assert_eq!(detail["cause"]["field"], "MJD");
        assert_eq!(detail["cause"]["value"], "BAD_MJD");
    }

    #[test]
    fn erp_value_js_rejects_arcsecond_overflow() {
        let text = "\
version 2
  MJD       Xpole    Ypole   UT1-UTC    LOD   Xsig   Ysig   UTsig LODsig  Nr Nf Nt     Xrt    Yrt  Xrtsig Yrtsig
               10**-6\"        .1us    .1us/d    10**-6\"     .1us  .1us/d                10**-6\"/d    10**-6\"/d
60344.50    56729   225125     31770    -29      4      4       0      8   0  0  0 2000000 2000000      15     15
60345.50    54781   226968     32637  -1523      4      4       0      8   0  0  0 2000000 2000000      15     15
";
        let file = CoreIgsErpFile::parse(text).expect("valid ERP v2 file");
        let opts =
            ErpEvalOptions::new().with_out_of_range_policy(ErpOutOfRangePolicy::ExtrapolateRtklib);
        let core_val = file
            .evaluate_at_utc_mjd(1e308, opts)
            .expect("core radian extrapolation succeeds");
        assert!(core_val.xp_rad.is_finite());
        assert!(!core_val.xp_arcsec().is_finite());

        let err = match ErpValueJs::try_from_core(core_val) {
            Ok(_) => panic!("arcsecond overflow must be rejected"),
            Err(err) => err,
        };
        let detail = erp_error_detail(&err);
        assert_eq!(detail["kind"], "INVALID_INPUT");
        assert_eq!(detail["field"], "mjd_utc");

        let ok_val = file
            .evaluate_at_utc_mjd(60350.0, opts)
            .expect("finite extrapolation succeeds");
        let js_val = ErpValueJs::try_from_core(ok_val).expect("finite arcsec succeeds");
        assert!(js_val.xp_arcsec.is_finite());
        assert!(js_val.yp_arcsec.is_finite());
    }
}
