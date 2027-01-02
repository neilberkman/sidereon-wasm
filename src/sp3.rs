//! SP3 precise-ephemeris product: parse, query satellite states by epoch, and
//! feed the SPP solver. Positions cross to JS as `Float64Array`, epochs as plain
//! numbers (seconds since J2000 in the product's own time scale).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

use sidereon_core::data::ProductDate;
use sidereon_core::ephemeris::PositionClockGroupDelay;
use sidereon_core::ephemeris::{
    align_clock_reference as core_align_clock_reference,
    clock_reference_offset as core_clock_reference_offset, parse_exact_sp3 as core_parse_exact_sp3,
    precise_interpolant_store_checksum64 as core_precise_interpolant_store_checksum64,
    validate_exact_sp3 as core_validate_exact_sp3,
    ClockReferenceOffset as CoreClockReferenceOffset, ExactSp3Coverage as CoreExactSp3Coverage,
    ExactSp3Request as CoreExactSp3Request, ExactSp3ValidationError,
    MmapPreciseEphemerisInterpolant as CorePreciseInterpolantArtifact,
    PreciseInterpolantStoreError as CorePreciseInterpolantStoreError, Sp3 as CoreSp3,
    Sp3AccuracyRoundingPolicy as CoreSp3AccuracyRoundingPolicy,
    Sp3AccuracyRoundingReport as CoreSp3AccuracyRoundingReport,
    Sp3DetailedRoundingReport as CoreSp3DetailedRoundingReport,
    Sp3RoundingReport as CoreSp3RoundingReport, Sp3WriteError as CoreSp3WriteError,
};

/// Policy required by the accuracy-aware SP3 writer.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Sp3AccuracyRoundingPolicy {
    /// Raise finite encoded accuracy standard deviations only as needed.
    Conservative,
}
use sidereon_core::ephemeris::{
    assess_continuity, CellSelection, ContinuityDefect, ContinuityOptionRejection,
    ContinuityOptions, ContinuityOptionsError, ContinuityReport, EpochWindow, InterpolationNodes,
    MergeCombine, MergeContinuityCell, MergeContinuityCellRole, MergeContinuityReport,
    MergeContinuityViolation, MergeToleranceError, MergeToleranceField, OrbitClass, OrbitLimits,
    OrbitResidualTolerance, Sp3AccuracyCodeGroup as CoreAccuracyCodeGroup,
    Sp3AccuracyValue as CoreAccuracyValue, Sp3DataType as CoreSp3DataType, Sp3EpochIntervalError,
    Sp3Header as CoreSp3Header, Sp3InterpolationOptions,
    Sp3PositionClockAccuracy as CorePositionClockAccuracy,
    Sp3RawRecordAccuracy as CoreRawRecordAccuracy, Sp3RecordAccuracy as CoreRecordAccuracy,
    Sp3State as CoreState, Sp3VelocityAccuracy as CoreVelocityAccuracy,
    Sp3Version as CoreSp3Version, SpeedBound, StencilExtent, UntestedContinuitySample,
    UntestedSampleReason, UnusableSampleReason, WindowContinuityDecision, WindowContinuityVerdict,
};
use sidereon_core::observables::ObservableEphemerisSource;
use sidereon_core::positioning::{
    ClockRelativity as CoreClockRelativity, EphemerisSource, RinexSppAssemblySource,
};
use sidereon_core::DigestProvenance as CoreDigestProvenance;
use sidereon_core::Error as CoreError;
use sidereon_core::GnssSatelliteId;

#[cfg(feature = "positioning")]
use crate::data_distribution::GnssProductIdentity;
use crate::error::{
    engine_error, error_with_detail, range_error, safe_integer_number, type_error, u64_bigint,
};
use crate::frames::{ExactEpochQueryValue, RtklibEpoch};
use crate::marshal::instant_to_j2000_seconds;
use crate::sp3_merge::parse_system;
#[cfg(feature = "positioning")]
use crate::spp::{self, SppSolution};

#[wasm_bindgen(typescript_custom_section)]
const SP3_PREDICTION_TYPES: &str = r#"
export interface Sp3EpochPrediction {
  epochJ2000Seconds: number;
  observed: boolean;
  orbitPredictedSatellites: string[];
  clockPredictedSatellites: string[];
}

export interface Sp3PredictionSummary {
  epochs: Sp3EpochPrediction[];
  observedThroughJ2000Seconds: number | undefined;
}
"#;

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum ClockRelativityJs {
    NotApplicable,
    Term { seconds: f64 },
    Unavailable,
}

impl From<CoreClockRelativity> for ClockRelativityJs {
    fn from(value: CoreClockRelativity) -> Self {
        match value {
            CoreClockRelativity::NotApplicable => Self::NotApplicable,
            CoreClockRelativity::Term(seconds) => Self::Term { seconds },
            CoreClockRelativity::Unavailable => Self::Unavailable,
        }
    }
}

pub(crate) fn precise_variance_at_queries(
    source: &impl EphemerisSource,
    satellite: GnssSatelliteId,
    state_epoch: &ExactEpochQueryValue,
    selection_epoch: &ExactEpochQueryValue,
) -> f64 {
    source.ephemeris_variance_at_epoch_query(
        satellite,
        &state_epoch.core(),
        &selection_epoch.core(),
    )
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SelectedPositionClockJs {
    position_ecef_m: [f64; 3],
    clock_s: f64,
    group_delay_s: Option<f64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SelectedPositionOptionalClockJs {
    position_ecef_m: [f64; 3],
    clock_s: Option<f64>,
}

pub(crate) fn position_optional_clock_selected_at_j2000_s(
    source: &dyn EphemerisSource,
    satellite: GnssSatelliteId,
    t_j2000_s: f64,
    selection_j2000_s: f64,
) -> Result<JsValue, JsValue> {
    let checked = source
        .try_position_optional_clock_selected_at_j2000_s(satellite, t_j2000_s, selection_j2000_s)
        .map_err(|error| crate::core_error::core_source_error(&error))?;
    let Some(checked) = checked else {
        return Ok(JsValue::NULL);
    };
    let (position_ecef_m, clock_s) = checked.value;
    let value = SelectedPositionOptionalClockJs {
        position_ecef_m,
        clock_s,
    }
    .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
    .map_err(engine_error)?;
    crate::error::validated_object(&value, checked.degraded)
}

pub(crate) fn selected_position_clock_at_queries(
    source: &impl EphemerisSource,
    satellite: GnssSatelliteId,
    state_epoch: &ExactEpochQueryValue,
    selection_epoch: &ExactEpochQueryValue,
) -> Result<JsValue, JsValue> {
    let checked = source
        .try_position_clock_group_delay_selected_at_epoch_query(
            satellite,
            &state_epoch.core(),
            &selection_epoch.core(),
        )
        .map_err(|error| crate::core_error::core_source_error(&error))?;
    let Some(checked) = checked else {
        return Ok(JsValue::NULL);
    };
    let (position_ecef_m, clock_s, group_delay_s): PositionClockGroupDelay = checked.value;
    let value = serde_wasm_bindgen::to_value(&SelectedPositionClockJs {
        position_ecef_m,
        clock_s,
        group_delay_s,
    })
    .map_err(engine_error)?;
    crate::error::validated_object(&value, checked.degraded)
}

pub(crate) fn transmit_epoch_clock_at_queries(
    source: &impl EphemerisSource,
    satellite: GnssSatelliteId,
    state_epoch: &ExactEpochQueryValue,
    selection_epoch: &ExactEpochQueryValue,
) -> Result<JsValue, JsValue> {
    let checked = source
        .try_transmit_epoch_clock_at_epoch_query(
            satellite,
            &state_epoch.core(),
            &selection_epoch.core(),
        )
        .map_err(|error| crate::core_error::core_source_error(&error))?;
    let Some(checked) = checked else {
        return Ok(JsValue::NULL);
    };
    let value = JsValue::from_f64(checked.value);
    crate::error::validated_object(&value, checked.degraded)
}

pub(crate) fn precise_clock_relativity_at_query(
    source: &impl EphemerisSource,
    satellite: GnssSatelliteId,
    state_epoch: &ExactEpochQueryValue,
    position_ecef_m: [f64; 3],
) -> Result<JsValue, JsValue> {
    let relativity: ClockRelativityJs = source
        .clock_relativity_for_state_at_epoch_query(satellite, &state_epoch.core(), position_ecef_m)
        .into();
    serde_wasm_bindgen::to_value(&relativity).map_err(engine_error)
}

pub(crate) fn velocity_selected_at_query(
    source: &dyn ObservableEphemerisSource,
    satellite: GnssSatelliteId,
    state_epoch: &ExactEpochQueryValue,
    selection_j2000_s: f64,
) -> Result<Vec<f64>, JsValue> {
    source
        .velocity_selected_at_epoch_query(satellite, &state_epoch.core(), selection_j2000_s)
        .map(|velocity| velocity.to_vec())
        .map_err(|error| {
            crate::core_error::observables_error_js(
                &crate::core_error::ObservablesErrorDetail::from(&error),
            )
        })
}

#[derive(Serialize)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
enum Sp3AccuracyValueJs {
    Known(f64),
    Unknown,
    TooLarge,
    InvalidBase,
    Overflow,
}

impl From<CoreAccuracyValue> for Sp3AccuracyValueJs {
    fn from(value: CoreAccuracyValue) -> Self {
        match value {
            CoreAccuracyValue::Known(value) => Self::Known(value),
            CoreAccuracyValue::Unknown => Self::Unknown,
            CoreAccuracyValue::TooLarge => Self::TooLarge,
            CoreAccuracyValue::InvalidBase => Self::InvalidBase,
            CoreAccuracyValue::Overflow => Self::Overflow,
            _ => Self::Unknown,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Sp3AccuracyCodeGroupJs {
    axis_exponents: [Option<i16>; 3],
    clock_exponent: Option<i16>,
    position_velocity_base: Option<f64>,
    clock_rate_base: Option<f64>,
}

impl From<CoreAccuracyCodeGroup> for Sp3AccuracyCodeGroupJs {
    fn from(group: CoreAccuracyCodeGroup) -> Self {
        Self {
            axis_exponents: group.axis_exponents,
            clock_exponent: group.clock_exponent,
            position_velocity_base: group.position_velocity_base,
            clock_rate_base: group.clock_rate_base,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Sp3RawRecordAccuracyJs {
    p: Option<Sp3AccuracyCodeGroupJs>,
    v: Option<Sp3AccuracyCodeGroupJs>,
}

impl From<CoreRawRecordAccuracy> for Sp3RawRecordAccuracyJs {
    fn from(accuracy: CoreRawRecordAccuracy) -> Self {
        Self {
            p: accuracy.p.map(Into::into),
            v: accuracy.v.map(Into::into),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Sp3PositionClockAccuracyJs {
    position_sigma_m: [Sp3AccuracyValueJs; 3],
    clock_sigma_m: Sp3AccuracyValueJs,
    position_variance_m2: [Sp3AccuracyValueJs; 3],
    clock_variance_m2: Sp3AccuracyValueJs,
}

impl From<CorePositionClockAccuracy> for Sp3PositionClockAccuracyJs {
    fn from(accuracy: CorePositionClockAccuracy) -> Self {
        Self {
            position_sigma_m: accuracy.position_sigma_m.map(Into::into),
            clock_sigma_m: accuracy.clock_sigma_m.into(),
            position_variance_m2: accuracy.position_variance_m2().map(Into::into),
            clock_variance_m2: accuracy.clock_variance_m2().into(),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Sp3VelocityAccuracyJs {
    velocity_sigma_m_s: [Sp3AccuracyValueJs; 3],
    clock_rate_sigma_m_s: Sp3AccuracyValueJs,
    velocity_variance_m2_s2: [Sp3AccuracyValueJs; 3],
    clock_rate_variance_m2_s2: Sp3AccuracyValueJs,
}

impl From<CoreVelocityAccuracy> for Sp3VelocityAccuracyJs {
    fn from(accuracy: CoreVelocityAccuracy) -> Self {
        Self {
            velocity_sigma_m_s: accuracy.velocity_sigma_m_s.map(Into::into),
            clock_rate_sigma_m_s: accuracy.clock_rate_sigma_m_s.into(),
            velocity_variance_m2_s2: accuracy.velocity_variance_m2_s2().map(Into::into),
            clock_rate_variance_m2_s2: accuracy.clock_rate_variance_m2_s2().into(),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Sp3RecordAccuracyJs {
    p: Option<Sp3PositionClockAccuracyJs>,
    v: Option<Sp3VelocityAccuracyJs>,
}

impl From<CoreRecordAccuracy> for Sp3RecordAccuracyJs {
    fn from(accuracy: CoreRecordAccuracy) -> Self {
        Self {
            p: accuracy.p.map(Into::into),
            v: accuracy.v.map(Into::into),
        }
    }
}

pub(crate) fn sp3_state_from_core(state: CoreState) -> Sp3State {
    Sp3State {
        position: state.position.as_array().to_vec(),
        clock_s: state.clock_s,
        velocity: state.velocity.map(|velocity| velocity.as_array().to_vec()),
        clock_event: state.flags.clock_event,
        clock_predicted: state.flags.clock_predicted,
        maneuver: state.flags.maneuver,
        orbit_predicted: state.flags.orbit_predicted,
    }
}

/// Parse a satellite token (e.g. `"G01"`) into a typed id, or a `TypeError`.
pub(crate) fn parse_sat(token: &str) -> Result<GnssSatelliteId, JsValue> {
    token
        .parse::<GnssSatelliteId>()
        .map_err(|e| type_error(&format!("invalid satellite token {token:?}: {e}")))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ContinuityOptionsErrorDetailJs {
    field: &'static str,
    value: String,
    reason: &'static str,
}

pub(crate) fn continuity_options_error_js(error: ContinuityOptionsError) -> JsValue {
    let reason = match error.reason {
        ContinuityOptionRejection::NotFinite => "notFinite",
        ContinuityOptionRejection::Negative => "negative",
        ContinuityOptionRejection::OutOfRange => "outOfRange",
        _ => "unknown",
    };
    let detail = ContinuityOptionsErrorDetailJs {
        field: error.field,
        value: error.value.to_string(),
        reason,
    };
    error_with_detail("ContinuityOptionsError", &error.to_string(), &detail)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Sp3PolicyErrorDetailJs {
    field: String,
    value: String,
    reason: String,
}

pub(crate) fn sp3_epoch_interval_error_js(error: Sp3EpochIntervalError) -> JsValue {
    let detail = Sp3PolicyErrorDetailJs {
        field: error.field.to_string(),
        value: error.value.to_string(),
        reason: error.reason.to_string(),
    };
    error_with_detail("Sp3EpochIntervalError", &error.to_string(), &detail)
}

pub(crate) fn merge_tolerance_error_js(error: MergeToleranceError) -> JsValue {
    let field = match error.field {
        MergeToleranceField::Position => "positionToleranceM",
        MergeToleranceField::Clock => "clockToleranceS",
        MergeToleranceField::OutlierPosition => "outlierReject.positionToleranceM",
        MergeToleranceField::OutlierClock => "outlierReject.clockToleranceS",
        _ => "unknown",
    };
    let detail = Sp3PolicyErrorDetailJs {
        field: field.to_string(),
        value: error.value.to_string(),
        reason: "must be finite and nonnegative".to_string(),
    };
    error_with_detail("Sp3MergeToleranceError", &error.to_string(), &detail)
}

pub(crate) fn sp3_core_error_js(error: CoreError) -> JsValue {
    match error {
        CoreError::Sp3EpochInterval(error) => sp3_epoch_interval_error_js(error),
        CoreError::Sp3MergeTolerance(error) => merge_tolerance_error_js(error),
        CoreError::ContinuityOptions(error) => continuity_options_error_js(error),
        other => engine_error(other),
    }
}

/// Lossless public detail for every current exact-SP3 validation failure.
///
/// Integer fields cross as decimal strings because Rust's `usize`, `u64`, and
/// `i128` ranges exceed JavaScript's exact integer range. Floating-point fields
/// other than the already-public declared-start pair also cross as strings, so
/// a non-finite diagnostic is retained rather than becoming `null`.
fn exact_sp3_validation_error_detail(error: &ExactSp3ValidationError) -> serde_json::Value {
    use ExactSp3ValidationError as E;

    match error {
        E::Parse(value) => serde_json::json!({
            "kind": "parse", "value": value.to_string(), "debug": format!("{value:?}")
        }),
        E::Catalog(value) => serde_json::json!({
            "kind": "catalog", "value": value.to_string(), "debug": format!("{value:?}")
        }),
        E::WrongProductFamily { actual } => {
            serde_json::json!({"kind": "wrong_product_family", "actual": actual.code()})
        }
        E::InvalidIssue { issue } => {
            serde_json::json!({"kind": "invalid_issue", "issue": issue})
        }
        E::UnsupportedSpanToken { token } => {
            serde_json::json!({"kind": "unsupported_span_token", "token": token})
        }
        E::UnsupportedSampleToken { token } => {
            serde_json::json!({"kind": "unsupported_sample_token", "token": token})
        }
        E::NonCanonicalSpanToken { token, canonical } => serde_json::json!({
            "kind": "non_canonical_span_token", "token": token, "canonical": canonical
        }),
        E::NonCanonicalSampleToken { token, canonical } => serde_json::json!({
            "kind": "non_canonical_sample_token", "token": token, "canonical": canonical
        }),
        E::InvalidExpectedAgency { agency } => {
            serde_json::json!({"kind": "invalid_expected_agency", "agency": agency})
        }
        E::AgencyMismatch { expected, actual } => serde_json::json!({
            "kind": "agency_mismatch", "expected": expected, "actual": actual
        }),
        E::MissingEof => serde_json::json!({"kind": "missing_eof"}),
        E::MalformedEofRecord {
            line_number,
            record_length,
        } => serde_json::json!({
            "kind": "malformed_eof_record",
            "lineNumber": line_number.to_string(),
            "recordLength": record_length.to_string()
        }),
        E::TrailingContentAfterEof => {
            serde_json::json!({"kind": "trailing_content_after_eof"})
        }
        E::MandatoryHeaderRecordCount {
            record,
            expected,
            actual,
        } => serde_json::json!({
            "kind": "mandatory_header_record_count",
            "record": record,
            "expected": expected.to_string(),
            "actual": actual.to_string()
        }),
        E::MissingDeclaredSatelliteCount => {
            serde_json::json!({"kind": "missing_declared_satellite_count"})
        }
        E::DeclaredSatelliteCountMismatch { declared, tokens } => serde_json::json!({
            "kind": "declared_satellite_count_mismatch",
            "declared": declared.to_string(),
            "tokens": tokens.to_string()
        }),
        E::DuplicateDeclaredSatellite {
            token,
            first_index,
            duplicate_index,
        } => serde_json::json!({
            "kind": "duplicate_declared_satellite",
            "token": token,
            "firstIndex": first_index.to_string(),
            "duplicateIndex": duplicate_index.to_string()
        }),
        E::NoDeclaredSatellites => serde_json::json!({"kind": "no_declared_satellites"}),
        E::SatelliteRecordSequenceMismatch {
            record,
            epoch_index,
            expected,
            actual,
        } => serde_json::json!({
            "kind": "satellite_record_sequence_mismatch",
            "record": record,
            "epochIndex": epoch_index.to_string(),
            "expected": expected,
            "actual": actual
        }),
        E::BodyRecordInterleavingMismatch {
            epoch_index,
            expected,
            actual,
        } => serde_json::json!({
            "kind": "body_record_interleaving_mismatch",
            "epochIndex": epoch_index.to_string(),
            "expected": expected,
            "actual": actual
        }),
        E::NonFiniteHeaderCadence => {
            serde_json::json!({"kind": "non_finite_header_cadence"})
        }
        E::NonPositiveHeaderCadence { actual_s } => serde_json::json!({
            "kind": "non_positive_header_cadence", "actualS": actual_s.to_string()
        }),
        E::UnsupportedHeaderCadence { actual_s } => serde_json::json!({
            "kind": "unsupported_header_cadence", "actualS": actual_s.to_string()
        }),
        E::CadenceMismatch {
            requested_s,
            header_s,
        } => serde_json::json!({
            "kind": "cadence_mismatch",
            "requestedS": requested_s.to_string(),
            "headerS": header_s.to_string()
        }),
        E::DeclaredEpochCountMismatch { declared, parsed } => serde_json::json!({
            "kind": "declared_epoch_count_mismatch",
            "declared": declared.to_string(),
            "parsed": parsed.to_string()
        }),
        E::MissingDeclaredStart => serde_json::json!({"kind": "missing_declared_start"}),
        E::DeclaredStartMismatch {
            requested_j2000_s,
            declared_j2000_s,
            requested_tick,
            declared_tick,
        } => serde_json::json!({
            "kind": "declared_start_mismatch",
            "requestedJ2000S": requested_j2000_s,
            "declaredJ2000S": declared_j2000_s,
            "requestedTick": requested_tick.to_string(),
            "declaredTick": declared_tick.map(|tick| tick.to_string())
        }),
        E::RequestBeforeGpsEpoch => serde_json::json!({"kind": "request_before_gps_epoch"}),
        E::NonFiniteHeaderStartMetadata { field } => serde_json::json!({
            "kind": "non_finite_header_start_metadata", "field": field
        }),
        E::InvalidHeaderStartMetadata { field, actual } => serde_json::json!({
            "kind": "invalid_header_start_metadata",
            "field": field,
            "actual": actual.to_string()
        }),
        E::HeaderStartMetadataMismatch {
            field,
            requested,
            actual,
        } => serde_json::json!({
            "kind": "header_start_metadata_mismatch",
            "field": field,
            "requested": requested.to_string(),
            "actual": actual.to_string()
        }),
        E::EmptyEpochGrid => serde_json::json!({"kind": "empty_epoch_grid"}),
        E::FirstEpochMismatch {
            requested_j2000_s,
            actual_j2000_s,
        } => serde_json::json!({
            "kind": "first_epoch_mismatch",
            "requestedJ2000S": requested_j2000_s.to_string(),
            "actualJ2000S": actual_j2000_s.to_string()
        }),
        E::IrregularEpochGrid {
            epoch_index,
            requested_s,
            actual_s,
        } => serde_json::json!({
            "kind": "irregular_epoch_grid",
            "epochIndex": epoch_index.to_string(),
            "requestedS": requested_s.to_string(),
            "actualS": actual_s.to_string()
        }),
        E::SpanNotMultipleOfCadence { span_s, cadence_s } => serde_json::json!({
            "kind": "span_not_multiple_of_cadence",
            "spanS": span_s.to_string(),
            "cadenceS": cadence_s.to_string()
        }),
        E::SpanMismatch {
            parsed,
            half_open,
            inclusive,
        } => serde_json::json!({
            "kind": "span_mismatch",
            "parsed": parsed.to_string(),
            "halfOpen": half_open.to_string(),
            "inclusive": inclusive.to_string()
        }),
        E::FormatVersionMismatch { requested, actual } => serde_json::json!({
            "kind": "format_version_mismatch", "requested": requested, "actual": actual
        }),
        other => serde_json::json!({
            "kind": "unknown", "value": other.to_string(), "debug": format!("{other:?}")
        }),
    }
}

fn exact_sp3_validation_error_js(error: ExactSp3ValidationError) -> JsValue {
    let detail = exact_sp3_validation_error_detail(&error);
    error_with_detail("ExactSp3ValidationError", &error.to_string(), &detail)
}

pub(crate) fn parse_orbit_class(label: &str) -> Result<OrbitClass, JsValue> {
    match label {
        "meo_gnss" => Ok(OrbitClass::MeoGnss),
        "geosynchronous" => Ok(OrbitClass::Geosynchronous),
        "leo" => Ok(OrbitClass::Leo),
        other => Err(type_error(&format!(
            "unknown orbit class {other:?}: expected \"meo_gnss\", \"geosynchronous\", or \"leo\""
        ))),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OrbitLimitsInput {
    min_semi_major_axis_m: f64,
    max_eccentricity: f64,
}

/// `Sp3OrbitResidualTolerance`; what is left out has the engine's default.
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct OrbitResidualToleranceInput {
    base_m: Option<f64>,
    bound_factor: Option<f64>,
    maximum_m: Option<f64>,
    systems: Option<BTreeMap<String, OrbitLimitsInput>>,
    satellites: Option<BTreeMap<String, OrbitLimitsInput>>,
    built_in_limits: Option<bool>,
}

impl OrbitResidualToleranceInput {
    fn to_core(&self, place: &str) -> Result<OrbitResidualTolerance, JsValue> {
        let limits = |input: &OrbitLimitsInput| {
            OrbitLimits::new(input.min_semi_major_axis_m, input.max_eccentricity)
                .map_err(continuity_options_error_js)
        };
        let mut tolerance = OrbitResidualTolerance::default();
        if let Some(base_m) = self.base_m {
            tolerance.base_m = base_m;
        }
        if let Some(bound_factor) = self.bound_factor {
            tolerance.bound_factor = bound_factor;
        }
        if let Some(maximum_m) = self.maximum_m {
            tolerance.maximum_m = maximum_m;
        }
        if let Some(built_in_limits) = self.built_in_limits {
            tolerance.built_in_limits = built_in_limits;
        }
        for (label, input) in self.systems.iter().flatten() {
            let system = parse_system(label)?;
            if tolerance.systems.insert(system, limits(input)?).is_some() {
                return Err(type_error(&format!(
                    "{place}orbitResidualTolerance.systems states the system {label:?} twice"
                )));
            }
        }
        for (token, input) in self.satellites.iter().flatten() {
            let satellite = parse_sat(token)?;
            if tolerance
                .satellites
                .insert(satellite, limits(input)?)
                .is_some()
            {
                return Err(type_error(&format!(
                    "{place}orbitResidualTolerance.satellites states the satellite {satellite} twice"
                )));
            }
        }
        Ok(tolerance)
    }
}

/// The tolerance of the residual check: one value for every sample, or one that
/// follows the orbit.
pub(crate) enum ResidualTolerance {
    Flat(f64),
    Orbit(OrbitResidualTolerance),
}

/// The residual tolerance from the two properties that state it. `None` takes the
/// engine's default, `Some(None)` turns the check off: `null` for either, without
/// a value for the other.
pub(crate) fn residual_tolerance_from_js(
    flat_name: &str,
    place: &str,
    residual_tolerance_m: &JsValue,
    orbit_residual_tolerance: JsValue,
) -> Result<Option<Option<ResidualTolerance>>, JsValue> {
    let flat =
        if residual_tolerance_m.is_undefined() || residual_tolerance_m.is_null() {
            None
        } else {
            Some(residual_tolerance_m.as_f64().ok_or_else(|| {
                type_error(&format!("{place}{flat_name} must be a number or null"))
            })?)
        };
    let stated = !residual_tolerance_m.is_undefined() || !orbit_residual_tolerance.is_undefined();
    if orbit_residual_tolerance.is_undefined() || orbit_residual_tolerance.is_null() {
        return Ok(match flat {
            Some(tolerance_m) => Some(Some(ResidualTolerance::Flat(tolerance_m))),
            None => stated.then_some(None),
        });
    }
    if flat.is_some() {
        return Err(type_error(&format!(
            "{place}{flat_name} and {place}orbitResidualTolerance cannot both have a value"
        )));
    }
    // None of these has the properties, so each would count as "all defaults".
    if crate::decode::is_array(&orbit_residual_tolerance)?
        || orbit_residual_tolerance.is_instance_of::<js_sys::Map>()
        || orbit_residual_tolerance.is_instance_of::<js_sys::Set>()
        || orbit_residual_tolerance.is_instance_of::<js_sys::Date>()
    {
        return Err(type_error(&format!(
            "{place}orbitResidualTolerance must be an object or null"
        )));
    }
    let input: OrbitResidualToleranceInput = crate::decode::from_value(orbit_residual_tolerance)
        .map_err(|error| type_error(&format!("invalid {place}orbitResidualTolerance: {error}")))?;
    Ok(Some(Some(ResidualTolerance::Orbit(input.to_core(place)?))))
}

/// Continuity options from what the caller states; the outer `None` of the first
/// two takes the engine's default for the orbit class, MEO GNSS if none is
/// stated, and `Some(None)` turns the check off.
pub(crate) fn continuity_options_from_bound(
    speed_bound: Option<Option<SpeedBound>>,
    residual_tolerance: Option<Option<ResidualTolerance>>,
    gap_threshold_factor: Option<f64>,
) -> Result<ContinuityOptions, JsValue> {
    let class = match speed_bound {
        Some(Some(SpeedBound::OrbitClass(class))) => class,
        _ => OrbitClass::MeoGnss,
    };
    let mut options = ContinuityOptions::for_orbit_class(class);
    if let Some(speed_bound) = speed_bound {
        options.speed_bound = speed_bound;
    }
    if let Some(residual_tolerance) = residual_tolerance {
        (
            options.residual_tolerance_m,
            options.orbit_residual_tolerance,
        ) = match residual_tolerance {
            Some(ResidualTolerance::Flat(tolerance_m)) => (Some(tolerance_m), None),
            Some(ResidualTolerance::Orbit(tolerance)) => (None, Some(tolerance)),
            None => (None, None),
        };
    }
    options.validate().map_err(continuity_options_error_js)?;
    if let Some(factor) = gap_threshold_factor {
        let interpolation = Sp3InterpolationOptions::new(factor).map_err(engine_error)?;
        options = options.with_interpolation_options(interpolation);
    }
    Ok(options)
}

fn parse_speed_bound_js(value: JsValue) -> Result<Option<Option<SpeedBound>>, JsValue> {
    if value.is_undefined() {
        return Ok(None);
    }
    if value.is_null() {
        return Ok(Some(None));
    }
    if let Some(label) = value.as_string() {
        return Ok(Some(Some(SpeedBound::OrbitClass(parse_orbit_class(
            &label,
        )?))));
    }
    if value.is_object() && !crate::decode::is_array(&value)? {
        crate::error::reject_unknown_keys(&value, "speedBound", &["explicitMaxSpeedMS"])?;
        let speed_val = js_sys::Reflect::get(&value, &JsValue::from_str("explicitMaxSpeedMS"))?;
        let speed = speed_val
            .as_f64()
            .ok_or_else(|| type_error("speedBound.explicitMaxSpeedMS must be a number"))?;
        return Ok(Some(Some(SpeedBound::ExplicitMaxSpeed(speed))));
    }
    Err(type_error(
        "orbitClass must be a string, { explicitMaxSpeedMS }, or null",
    ))
}

pub(crate) fn continuity_options(
    orbit_class: JsValue,
    residual_tolerance_m: JsValue,
    gap_threshold_factor: JsValue,
    orbit_residual_tolerance: JsValue,
) -> Result<ContinuityOptions, JsValue> {
    let speed_bound = parse_speed_bound_js(orbit_class)?;
    let residual_tolerance = residual_tolerance_from_js(
        "residualToleranceM",
        "",
        &residual_tolerance_m,
        orbit_residual_tolerance,
    )?;
    let gap_threshold_factor =
        if gap_threshold_factor.is_undefined() || gap_threshold_factor.is_null() {
            None
        } else {
            Some(
                gap_threshold_factor
                    .as_f64()
                    .ok_or_else(|| type_error("gapThresholdFactor must be a number or null"))?,
            )
        };
    continuity_options_from_bound(speed_bound, residual_tolerance, gap_threshold_factor)
}

fn attach_detail<T: Serialize>(value: &JsValue, detail: &T) {
    let detail_value =
        serde_wasm_bindgen::to_value(detail).expect("serialize precise artifact error detail");
    js_sys::Reflect::set(value, &JsValue::from_str("detail"), &detail_value)
        .expect("attach precise artifact error detail");
}

fn typed_artifact_error<T: Serialize>(name: &'static str, message: String, detail: &T) -> JsValue {
    let js_error = js_sys::Error::new(&message);
    js_error.set_name(name);
    let value: JsValue = js_error.into();
    js_sys::Reflect::set(&value, &JsValue::from_str("kind"), &JsValue::from_str(name))
        .expect("attach precise artifact error kind");
    attach_detail(&value, detail);
    value
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Sp3HeaderJs {
    version: &'static str,
    data_type: &'static str,
    num_epochs: u64,
    data_used: Option<String>,
    coordinate_system: String,
    orbit_type: String,
    agency: String,
    gnss_week: u32,
    seconds_of_week: f64,
    epoch_interval_s: f64,
    mjd: u32,
    mjd_fraction: f64,
    file_type: Option<String>,
    time_system: String,
    time_scale: String,
    pos_vel_base: Option<f64>,
    clock_rate_base: Option<f64>,
    satellites: Vec<String>,
    satellite_accuracy_codes: Vec<u16>,
}

impl From<&CoreSp3Header> for Sp3HeaderJs {
    fn from(header: &CoreSp3Header) -> Self {
        Self {
            version: match header.version {
                CoreSp3Version::A => "a",
                CoreSp3Version::B => "b",
                CoreSp3Version::C => "c",
                CoreSp3Version::D => "d",
            },
            data_type: match header.data_type {
                CoreSp3DataType::Position => "position",
                CoreSp3DataType::Velocity => "velocity",
            },
            num_epochs: header.num_epochs,
            data_used: header.data_used.clone(),
            coordinate_system: header.coordinate_system.clone(),
            orbit_type: header.orbit_type.clone(),
            agency: header.agency.clone(),
            gnss_week: header.gnss_week,
            seconds_of_week: header.seconds_of_week,
            epoch_interval_s: header.epoch_interval_s,
            mjd: header.mjd,
            mjd_fraction: header.mjd_fraction,
            file_type: header.file_type.clone(),
            time_system: header.time_system.label().to_string(),
            time_scale: crate::time_labels::time_scale_label(header.time_scale).to_string(),
            pos_vel_base: header.pos_vel_base,
            clock_rate_base: header.clock_rate_base,
            satellites: header.satellites.iter().map(ToString::to_string).collect(),
            satellite_accuracy_codes: header.satellite_accuracy_codes.clone(),
        }
    }
}

#[wasm_bindgen(typescript_custom_section)]
const TS_SP3_HEADER: &str = r#"
export interface Sp3Header {
  version: "a" | "b" | "c" | "d";
  dataType: "position" | "velocity";
  numEpochs: number;
  dataUsed: string | undefined;
  coordinateSystem: string;
  orbitType: string;
  agency: string;
  gnssWeek: number;
  secondsOfWeek: number;
  epochIntervalS: number;
  mjd: number;
  mjdFraction: number;
  fileType: string | undefined;
  timeSystem: "GPS" | "GLO" | "GAL" | "TAI" | "UTC" | "QZS" | "BDT" | "IRN";
  timeScale: "utc" | "tai" | "tt" | "tdb" | "gpst" | "gst" | "bdt" | "glonasst" | "qzsst" | "tcg" | "tcb";
  posVelBase: number | undefined;
  clockRateBase: number | undefined;
  satellites: string[];
  satelliteAccuracyCodes: number[];
}
"#;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Sp3EpochPredictionJs {
    epoch_j2000_seconds: f64,
    observed: bool,
    orbit_predicted_satellites: Vec<String>,
    clock_predicted_satellites: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Sp3PredictionSummaryJs {
    epochs: Vec<Sp3EpochPredictionJs>,
    observed_through_j2000_seconds: Option<f64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PreciseInterpolantArtifactErrorDetail {
    name: &'static str,
    message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    version: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tag: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    satellite_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    expected: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    found: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    claimed: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    declared: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    available: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    region: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    offset: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    len: Option<String>,
}

impl PreciseInterpolantArtifactErrorDetail {
    fn new(name: &'static str, message: String) -> Self {
        Self {
            name,
            message,
            path: None,
            reason: None,
            version: None,
            tag: None,
            satellite_id: None,
            expected: None,
            found: None,
            claimed: None,
            declared: None,
            available: None,
            region: None,
            offset: None,
            len: None,
        }
    }
}

fn hex_u64(value: u64) -> String {
    format!("{value:#x}")
}

fn precise_artifact_error_name(error: PreciseInterpolantArtifactError) -> &'static str {
    match error {
        PreciseInterpolantArtifactError::Io => "Io",
        PreciseInterpolantArtifactError::Parse => "Parse",
        PreciseInterpolantArtifactError::BadMagic => "BadMagic",
        PreciseInterpolantArtifactError::HeaderTruncated => "HeaderTruncated",
        PreciseInterpolantArtifactError::Truncated => "Truncated",
        PreciseInterpolantArtifactError::TrailingBytes => "TrailingBytes",
        PreciseInterpolantArtifactError::RangeOutOfBounds => "RangeOutOfBounds",
        PreciseInterpolantArtifactError::UnsupportedVersion => "UnsupportedVersion",
        PreciseInterpolantArtifactError::UnsupportedTimeScale => "UnsupportedTimeScale",
        PreciseInterpolantArtifactError::UnsupportedSatelliteSystem => "UnsupportedSatelliteSystem",
        PreciseInterpolantArtifactError::DuplicateSatellite => "DuplicateSatellite",
        PreciseInterpolantArtifactError::Checksum => "Checksum",
        PreciseInterpolantArtifactError::SatelliteChecksum => "SatelliteChecksum",
        PreciseInterpolantArtifactError::AttestedChecksumMismatch => "AttestedChecksumMismatch",
        PreciseInterpolantArtifactError::Unknown => "Unknown",
    }
}

fn precise_artifact_error(error: CorePreciseInterpolantStoreError) -> JsValue {
    let kind = PreciseInterpolantArtifactError::from(&error);
    let name = precise_artifact_error_name(kind);
    let mut detail = PreciseInterpolantArtifactErrorDetail::new(name, error.to_string());
    match &error {
        CorePreciseInterpolantStoreError::Io { path, .. } => {
            detail.path = Some(path.display().to_string());
        }
        CorePreciseInterpolantStoreError::Parse { reason } => {
            detail.reason = Some(reason.clone());
        }
        CorePreciseInterpolantStoreError::BadMagic { found } => {
            detail.found = Some(format!("{found:02x?}"));
        }
        CorePreciseInterpolantStoreError::HeaderTruncated { available } => {
            detail.available = Some(available.to_string());
        }
        CorePreciseInterpolantStoreError::Truncated {
            declared,
            available,
        }
        | CorePreciseInterpolantStoreError::TrailingBytes {
            declared,
            available,
        } => {
            detail.declared = Some(declared.to_string());
            detail.available = Some(available.to_string());
        }
        CorePreciseInterpolantStoreError::RangeOutOfBounds {
            region,
            sat,
            offset,
            len,
            available,
        } => {
            detail.region = Some((*region).to_string());
            detail.satellite_id = sat.map(|satellite| satellite.to_string());
            detail.offset = Some(offset.to_string());
            detail.len = Some(len.to_string());
            detail.available = Some(available.to_string());
        }
        CorePreciseInterpolantStoreError::UnsupportedVersion { version } => {
            detail.version = Some(*version);
        }
        CorePreciseInterpolantStoreError::UnsupportedTimeScale { tag }
        | CorePreciseInterpolantStoreError::UnsupportedSatelliteSystem { tag } => {
            detail.tag = Some(*tag);
        }
        CorePreciseInterpolantStoreError::DuplicateSatellite { sat } => {
            detail.satellite_id = Some(sat.to_string());
        }
        CorePreciseInterpolantStoreError::Checksum { expected, found } => {
            detail.expected = Some(hex_u64(*expected));
            detail.found = Some(hex_u64(*found));
        }
        CorePreciseInterpolantStoreError::SatelliteChecksum {
            sat,
            expected,
            found,
        } => {
            detail.satellite_id = Some(sat.to_string());
            detail.expected = Some(hex_u64(*expected));
            detail.found = Some(hex_u64(*found));
        }
        CorePreciseInterpolantStoreError::AttestedChecksumMismatch { claimed, declared } => {
            detail.claimed = Some(hex_u64(*claimed));
            detail.declared = Some(hex_u64(*declared));
        }
        _ => detail.reason = Some(error.to_string()),
    }
    typed_artifact_error(name, detail.message.clone(), &detail)
}

/// Error category for precise-interpolant artifact open or serialization.
#[wasm_bindgen]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreciseInterpolantArtifactError {
    /// File I/O failed in the core artifact API.
    Io,
    /// Artifact bytes could not be parsed.
    Parse,
    /// Artifact magic does not match the mapped-store format.
    BadMagic,
    /// Artifact bytes end before the fixed header is complete.
    HeaderTruncated,
    /// The header declares more bytes than are available.
    Truncated,
    /// Bytes remain after the header-declared artifact length.
    TrailingBytes,
    /// An indexed payload region lies beyond the declared artifact bounds.
    RangeOutOfBounds,
    /// The artifact version tag is unsupported.
    UnsupportedVersion,
    /// The artifact time-scale tag is unsupported.
    UnsupportedTimeScale,
    /// A satellite-system tag is unsupported.
    UnsupportedSatelliteSystem,
    /// A satellite appears more than once in the artifact index.
    DuplicateSatellite,
    /// The artifact file-level checksum did not match.
    Checksum,
    /// A satellite payload checksum did not match its index record.
    SatelliteChecksum,
    /// A caller claim did not match the checksum declared by the header.
    AttestedChecksumMismatch,
    /// A future artifact-store error not yet mapped by this binding.
    Unknown,
}

impl From<&CorePreciseInterpolantStoreError> for PreciseInterpolantArtifactError {
    fn from(value: &CorePreciseInterpolantStoreError) -> Self {
        match value {
            CorePreciseInterpolantStoreError::Io { .. } => Self::Io,
            CorePreciseInterpolantStoreError::Parse { .. } => Self::Parse,
            CorePreciseInterpolantStoreError::BadMagic { .. } => Self::BadMagic,
            CorePreciseInterpolantStoreError::HeaderTruncated { .. } => Self::HeaderTruncated,
            CorePreciseInterpolantStoreError::Truncated { .. } => Self::Truncated,
            CorePreciseInterpolantStoreError::TrailingBytes { .. } => Self::TrailingBytes,
            CorePreciseInterpolantStoreError::RangeOutOfBounds { .. } => Self::RangeOutOfBounds,
            CorePreciseInterpolantStoreError::UnsupportedVersion { .. } => Self::UnsupportedVersion,
            CorePreciseInterpolantStoreError::UnsupportedTimeScale { .. } => {
                Self::UnsupportedTimeScale
            }
            CorePreciseInterpolantStoreError::UnsupportedSatelliteSystem { .. } => {
                Self::UnsupportedSatelliteSystem
            }
            CorePreciseInterpolantStoreError::DuplicateSatellite { .. } => Self::DuplicateSatellite,
            CorePreciseInterpolantStoreError::Checksum { .. } => Self::Checksum,
            CorePreciseInterpolantStoreError::SatelliteChecksum { .. } => Self::SatelliteChecksum,
            CorePreciseInterpolantStoreError::AttestedChecksumMismatch { .. } => {
                Self::AttestedChecksumMismatch
            }
            _ => Self::Unknown,
        }
    }
}

/// Stable string label for a [`PreciseInterpolantArtifactError`] enum value.
#[wasm_bindgen(js_name = preciseInterpolantArtifactErrorLabel)]
pub fn precise_interpolant_artifact_error_label(error: PreciseInterpolantArtifactError) -> String {
    precise_artifact_error_name(error).to_string()
}

/// Accepted boundary convention for a validated exact SP3 product.
#[wasm_bindgen]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExactSp3Coverage {
    /// The declared boundary is excluded (288 five-minute epochs in one day).
    HalfOpen,
    /// The declared boundary epoch is present (289 five-minute epochs).
    Inclusive,
}

impl From<CoreExactSp3Coverage> for ExactSp3Coverage {
    fn from(value: CoreExactSp3Coverage) -> Self {
        match value {
            CoreExactSp3Coverage::HalfOpen => Self::HalfOpen,
            CoreExactSp3Coverage::Inclusive => Self::Inclusive,
        }
    }
}

/// Source-independent exact SP3 content request.
#[wasm_bindgen]
pub struct ExactSp3Request {
    inner: CoreExactSp3Request,
}

#[wasm_bindgen]
impl ExactSp3Request {
    /// Construct an exact request from explicit catalog identity fields.
    #[wasm_bindgen(constructor)]
    pub fn new(
        year: f64,
        month: f64,
        day: f64,
        span: &str,
        sample: &str,
        issue: Option<String>,
    ) -> Result<ExactSp3Request, JsValue> {
        let year = crate::error::i32_arg(year, "year")?;
        let month = crate::error::u8_arg(month, "month")?;
        let day = crate::error::u8_arg(day, "day")?;

        let date = ProductDate::new(year, month, day).map_err(engine_error)?;
        let inner =
            CoreExactSp3Request::new(date, issue.as_deref(), span, sample).map_err(engine_error)?;
        Ok(Self { inner })
    }

    /// Construct an exact request from a complete catalog product identity.
    #[cfg(feature = "positioning")]
    #[wasm_bindgen(js_name = fromIdentity)]
    pub fn from_identity(identity: &GnssProductIdentity) -> Result<ExactSp3Request, JsValue> {
        CoreExactSp3Request::from_identity(&identity.inner)
            .map(|inner| Self { inner })
            .map_err(engine_error)
    }

    /// Require a particular SP3 line-1 producing-agency code.
    #[wasm_bindgen(js_name = requireAgency)]
    pub fn require_agency(&mut self, agency: &str) -> Result<(), JsValue> {
        self.inner = self
            .inner
            .clone()
            .with_expected_agency(agency)
            .map_err(engine_error)?;
        Ok(())
    }

    #[wasm_bindgen(getter)]
    pub fn year(&self) -> i32 {
        self.inner.date().year
    }

    #[wasm_bindgen(getter)]
    pub fn month(&self) -> u8 {
        self.inner.date().month
    }

    #[wasm_bindgen(getter)]
    pub fn day(&self) -> u8 {
        self.inner.date().day
    }

    #[wasm_bindgen(getter)]
    pub fn issue(&self) -> Option<String> {
        self.inner.issue().map(str::to_owned)
    }

    #[wasm_bindgen(getter)]
    pub fn span(&self) -> String {
        self.inner.span().to_owned()
    }

    #[wasm_bindgen(getter)]
    pub fn sample(&self) -> String {
        self.inner.sample().to_owned()
    }

    #[wasm_bindgen(getter, js_name = formatVersion)]
    pub fn format_version(&self) -> Option<String> {
        self.inner.format_version().map(str::to_owned)
    }

    #[wasm_bindgen(getter, js_name = expectedAgency)]
    pub fn expected_agency(&self) -> Option<String> {
        self.inner.expected_agency().map(str::to_owned)
    }
}

/// Result of parsing and validating exact SP3 bytes in one core call.
#[wasm_bindgen]
pub struct ExactSp3ParseResult {
    product: CoreSp3,
    coverage: ExactSp3Coverage,
}

#[wasm_bindgen]
impl ExactSp3ParseResult {
    #[wasm_bindgen(getter)]
    pub fn coverage(&self) -> ExactSp3Coverage {
        self.coverage
    }

    /// Return the validated parsed product.
    #[wasm_bindgen(getter)]
    pub fn product(&self) -> Sp3 {
        Sp3 {
            inner: self.product.clone(),
        }
    }
}

/// Parse and exact-validate SP3 bytes, returning both product and coverage.
/// Every validation refusal throws `ExactSp3ValidationError` with a
/// discriminated `ExactSp3ValidationErrorDetail`. Integer and diagnostic float
/// strings preserve values that JavaScript numbers cannot represent exactly.
#[wasm_bindgen(js_name = parseExactSp3)]
pub fn parse_exact_sp3(
    bytes: &[u8],
    request: &ExactSp3Request,
) -> Result<ExactSp3ParseResult, JsValue> {
    let (product, coverage) =
        core_parse_exact_sp3(bytes, &request.inner).map_err(exact_sp3_validation_error_js)?;
    Ok(ExactSp3ParseResult {
        product,
        coverage: coverage.into(),
    })
}

/// Validate an already parsed SP3 product against an exact request, with the
/// same typed refusal detail as [`parse_exact_sp3`].
#[wasm_bindgen(js_name = validateExactSp3)]
pub fn validate_exact_sp3(
    product: &Sp3,
    request: &ExactSp3Request,
) -> Result<ExactSp3Coverage, JsValue> {
    core_validate_exact_sp3(&product.inner, &request.inner)
        .map(Into::into)
        .map_err(exact_sp3_validation_error_js)
}

#[wasm_bindgen(typescript_custom_section)]
const TS_SP3_RTKLIB: &str = r#"
/** SP3 transmission epoch and state returned by `Sp3.transmitStateRtklib`. */
export interface RtklibTransmitState {
    transmitEpoch: RtklibEpoch;
    state: Sp3State;
}
"#;

/// A parsed SP3-c or SP3-d precise-ephemeris product.
///
/// Create with [`load_sp3`]. Query interpolated states with
/// `Sp3.interpolate`, the exact parsed records with `Sp3.state`, the node
/// epoch axis with `Sp3.epochsJ2000Seconds`, run positioning with
/// `Sp3.solveSpp`, and serialize back with `Sp3.toSp3String` or explicitly
/// quantize record values with `Sp3.toSp3StringWithRounding`.
#[wasm_bindgen]
#[derive(Clone)]
pub struct Sp3 {
    pub(crate) inner: CoreSp3,
}

#[wasm_bindgen]
impl Sp3 {
    /// Number of epochs in the product.
    #[wasm_bindgen(getter, js_name = epochCount)]
    pub fn epoch_count(&self) -> usize {
        self.inner.epoch_count()
    }

    /// Full parsed SP3 header with the values and labels retained by the core.
    #[wasm_bindgen(getter, unchecked_return_type = "Sp3Header")]
    pub fn header(&self) -> Result<JsValue, JsValue> {
        serde_wasm_bindgen::to_value(&Sp3HeaderJs::from(&self.inner.header))
            .map_err(|error| engine_error(error.to_string()))
    }

    /// Header comments in source order.
    #[wasm_bindgen(getter)]
    pub fn comments(&self) -> Vec<String> {
        self.inner.comments.clone()
    }

    /// Number of input satellite declarations or records the parser could not retain.
    #[wasm_bindgen(getter, js_name = skippedRecords)]
    pub fn skipped_records(&self) -> usize {
        self.inner.skipped_records
    }

    /// Epoch count declared by SP3 header line 1, independent of the parsed
    /// body count used by `Sp3::epochCount`.
    #[wasm_bindgen(getter, js_name = declaredEpochCount)]
    pub fn declared_epoch_count(&self) -> usize {
        usize::try_from(self.inner.declared_epoch_count()).unwrap_or(usize::MAX)
    }

    /// Start epoch declared by SP3 header line 1, in product-scale seconds
    /// since J2000. Missing or malformed legacy header fields return undefined.
    #[wasm_bindgen(getter, js_name = declaredStartJ2000Seconds)]
    pub fn declared_start_j2000_seconds(&self) -> Option<f64> {
        self.inner.declared_start_j2000_s()
    }

    /// Per-epoch observed/predicted flags and the contiguous observed-through
    /// boundary, derived from the parsed SP3 record flags.
    #[wasm_bindgen(js_name = predictionSummary, unchecked_return_type = "Sp3PredictionSummary")]
    pub fn prediction_summary(&self) -> Result<JsValue, JsValue> {
        let summary = self.inner.prediction_summary();
        let value = Sp3PredictionSummaryJs {
            epochs: summary
                .epochs
                .into_iter()
                .map(|epoch| Sp3EpochPredictionJs {
                    epoch_j2000_seconds: instant_to_j2000_seconds(&epoch.epoch),
                    observed: epoch.is_observed(),
                    orbit_predicted_satellites: epoch
                        .orbit_predicted_satellites
                        .into_iter()
                        .map(|satellite| satellite.to_string())
                        .collect(),
                    clock_predicted_satellites: epoch
                        .clock_predicted_satellites
                        .into_iter()
                        .map(|satellite| satellite.to_string())
                        .collect(),
                })
                .collect(),
            observed_through_j2000_seconds: summary
                .observed_through
                .as_ref()
                .map(instant_to_j2000_seconds),
        };
        serde_wasm_bindgen::to_value(&value).map_err(|error| engine_error(error.to_string()))
    }

    /// Satellite tokens present in the product (e.g. `"G01"`), ascending.
    #[wasm_bindgen(getter)]
    pub fn satellites(&self) -> Vec<String> {
        self.inner
            .satellites()
            .iter()
            .map(|sat| sat.to_string())
            .collect()
    }

    /// Whether the functions that return a state extrapolate past the records
    /// of a satellite; see `withExtrapolate`.
    #[wasm_bindgen(getter)]
    pub fn extrapolate(&self) -> bool {
        self.inner.interpolation_options().extrapolate()
    }

    /// Return a copy whose state functions extrapolate past the records of a
    /// satellite, as far as the interpolation reaches: 900 s by the default gap
    /// threshold factor. The orbit error can reach decimetres there. Without it
    /// such an epoch throws. Positioning solves extrapolate in either case and
    /// name the satellites in `extrapolatedSats`.
    #[wasm_bindgen(js_name = withExtrapolate)]
    pub fn with_extrapolate(&self, extrapolate: bool) -> Sp3 {
        Sp3 {
            inner: self.inner.clone().with_interpolation_options(
                self.inner
                    .interpolation_options()
                    .with_extrapolate(extrapolate),
            ),
        }
    }

    /// SP3 interpolation gap threshold factor carried by this product.
    #[wasm_bindgen(getter, js_name = gapThresholdFactor)]
    pub fn gap_threshold_factor(&self) -> f64 {
        self.inner.interpolation_options().gap_threshold_factor()
    }

    /// Return a copy of this product with an explicit gap threshold factor.
    #[wasm_bindgen(js_name = withInterpolationOptions)]
    pub fn with_interpolation_options(&self, gap_threshold_factor: f64) -> Result<Sp3, JsValue> {
        let options = Sp3InterpolationOptions::new(gap_threshold_factor)
            .map_err(engine_error)?
            .with_extrapolate(self.extrapolate());
        Ok(Sp3 {
            inner: self.inner.clone().with_interpolation_options(options),
        })
    }

    /// The product's parsed epochs as seconds since J2000 (the product's own
    /// time scale), ascending. This is the exact axis `Sp3.interpolate`
    /// consumes.
    #[wasm_bindgen(js_name = epochsJ2000Seconds)]
    pub fn epochs_j2000_seconds(&self) -> Vec<f64> {
        self.inner.epochs_j2000_seconds()
    }

    /// Time reach of the SP3 position interpolator before and after a query.
    ///
    /// The core derives both values from this product's declared epoch interval
    /// and interpolation-node count. Callers never supply a stencil duration.
    #[wasm_bindgen(js_name = stencilExtent)]
    pub fn stencil_extent(&self) -> Result<JsValue, JsValue> {
        let stencil = StencilExtent::for_sp3(&self.inner).map_err(engine_error)?;
        serde_wasm_bindgen::to_value(&StencilExtentJs {
            before_s: stencil.before_s(),
            after_s: stencil.after_s(),
        })
        .map_err(|error| engine_error(error.to_string()))
    }

    /// Epochs of the position nodes that some interpolation of `satellite` in
    /// the inclusive window selects, ascending, seconds since J2000; empty when
    /// no query in the window is served for it.
    ///
    /// The engine applies the position interpolator's own serving and
    /// node-selection rule to the satellite's node series, under this
    /// product's interpolation options. Merge continuity verdicts read the
    /// merged product's nodes this way.
    #[wasm_bindgen(js_name = selectedNodes)]
    pub fn selected_nodes(
        &self,
        satellite: &str,
        from_j2000_s: f64,
        through_j2000_s: f64,
    ) -> Result<Vec<f64>, JsValue> {
        let sat = parse_sat(satellite)?;
        let window = EpochWindow::new(from_j2000_s, through_j2000_s).map_err(engine_error)?;
        Ok(InterpolationNodes::for_sp3(&self.inner).selected_nodes(sat, window))
    }

    /// Attest that this product is physically continuous, or report each
    /// violation.
    ///
    /// A merged product is assembled per satellite and epoch from several
    /// analysis centers, which is exactly the operation that can splice two
    /// physically inconsistent arcs together while every input stays
    /// individually well-formed. Two checks run, with different jobs: a
    /// physical earth-fixed speed gate whose bound is a true upper bound for
    /// the orbit class, so it cannot false-positive and catches gross
    /// corruption; and a hold-out interpolation residual, which supplies the
    /// sensitivity a speed gate structurally cannot - adjacent GNSS MEO epochs
    /// are hundreds of kilometres apart, so a metre-scale splice moves the
    /// implied speed by a fraction of a percent.
    ///
    /// `orbitClass` is `"meo_gnss"` (default), `"geosynchronous"`, `"leo"`, or
    /// `null` to disable the speed gate. `residualToleranceM` bounds the
    /// residual check with one tolerance for every sample; by default the
    /// tolerance follows the interpolation error the orbit can leave at each
    /// epoch. `orbitResidualTolerance` states the constants and orbit limits of
    /// that default tolerance. The two cannot both have a value, and `null` for
    /// either, without a value for the other, disables the residual check.
    /// `gapThresholdFactor` configures the hold-out interpolation policy;
    /// `null` leaves the core default (1.5).
    ///
    /// Returns `{ attested, defects, pairsChecked, residualsChecked,
    /// residualsSkipped, untested }`. `untested` names every sample the residual
    /// check did not judge, with the reason; `attested` is false when there is
    /// one. Reports rather than refuses: whether a product with
    /// defects is acceptable is the caller's decision.
    /// An unusable sample is retained as an `unusable_sample` defect with its
    /// original `sampleIndex`, optional `epochJ2000S`, and reason. Invalid
    /// numeric bounds throw `ContinuityOptionsError` with a `detail` object
    /// naming the field, its decimal-string value, and rejection reason.
    #[wasm_bindgen(js_name = checkContinuity)]
    pub fn check_continuity(
        &self,
        orbit_class: JsValue,
        residual_tolerance_m: JsValue,
        gap_threshold_factor: JsValue,
        orbit_residual_tolerance: JsValue,
    ) -> Result<JsValue, JsValue> {
        let assessment = assess_continuity(
            &self.inner.precise_ephemeris_samples(),
            &continuity_options(
                orbit_class,
                residual_tolerance_m,
                gap_threshold_factor,
                orbit_residual_tolerance,
            )?,
        )
        .map_err(continuity_options_error_js)?;
        let out = ContinuityReportJs::new(&assessment.report, &assessment.untested);
        serde_wasm_bindgen::to_value(&out).map_err(|error| JsValue::from_str(&error.to_string()))
    }

    /// Decide whether product-wide continuity findings can influence an
    /// inclusive evaluation window through this product's interpolation
    /// stencil.
    ///
    /// Omitted options have the defaults of `checkContinuity`.
    /// Passing `null` disables the corresponding check. `report` of the returned
    /// object is what `checkContinuity` returns for the same arguments, from the
    /// same pass; `allDefects` is its list of defects.
    #[wasm_bindgen(js_name = continuityVerdict)]
    pub fn continuity_verdict(
        &self,
        from_j2000_s: f64,
        through_j2000_s: f64,
        orbit_class: JsValue,
        residual_tolerance_m: JsValue,
        gap_threshold_factor: JsValue,
        orbit_residual_tolerance: JsValue,
    ) -> Result<JsValue, JsValue> {
        let window = EpochWindow::new(from_j2000_s, through_j2000_s).map_err(engine_error)?;
        let stencil = StencilExtent::for_sp3(&self.inner).map_err(engine_error)?;
        let assessment = assess_continuity(
            &self.inner.precise_ephemeris_samples(),
            &continuity_options(
                orbit_class,
                residual_tolerance_m,
                gap_threshold_factor,
                orbit_residual_tolerance,
            )?,
        )
        .map_err(continuity_options_error_js)?;
        continuity_verdict_to_js(
            assessment.verdict_for_window(window, stencil),
            &[],
            &assessment.untested_influencing(window, stencil),
            ContinuityReportJs::new(&assessment.report, &assessment.untested),
        )
    }

    /// Interpolate `satellite`'s position and clock at each query epoch.
    ///
    /// `j2000Seconds` is a `Float64Array` of query times in seconds since J2000,
    /// in the product's own time scale. Throws a `TypeError` if the satellite is
    /// absent or the query array is empty, and an `Error` for an epoch outside the
    /// records of the satellite unless the product comes from
    /// `withExtrapolate(true)`, which allows up to 900 s. A complete eleven-epoch
    /// orbit stencil is required.
    /// A missing clock is represented by NaN in the corresponding clock slot.
    #[wasm_bindgen]
    pub fn interpolate(
        &self,
        satellite: &str,
        j2000_seconds: &[f64],
    ) -> Result<Sp3Interpolation, JsValue> {
        let sat = parse_sat(satellite)?;
        if j2000_seconds.is_empty() {
            return Err(type_error("j2000Seconds array is empty"));
        }

        let mut positions = Vec::with_capacity(j2000_seconds.len() * 3);
        let mut clocks = Vec::with_capacity(j2000_seconds.len());
        for &q in j2000_seconds {
            let state = self
                .inner
                .position_at_j2000_seconds(sat, q)
                .map_err(|e| match e {
                    CoreError::UnknownSatellite(id) => {
                        type_error(&format!("satellite {id} is not in the product"))
                    }
                    other => engine_error(format!("interpolation at j2000 second {q}: {other}")),
                })?;
            let p = state.position.as_array();
            positions.extend_from_slice(&p);
            clocks.push(state.clock_s.unwrap_or(f64::NAN));
        }
        Ok(Sp3Interpolation { positions, clocks })
    }

    /// The exact parsed state of `satellite` at record `epochIndex` (no
    /// interpolation). Throws a `RangeError` past the last epoch and a
    /// `TypeError` if the satellite has no record there.
    #[wasm_bindgen]
    pub fn state(&self, satellite: &str, epoch_index: f64) -> Result<Sp3State, JsValue> {
        let epoch_index = crate::error::index_arg(epoch_index, "epochIndex")?;

        let sat = parse_sat(satellite)?;
        let state = self.inner.state(sat, epoch_index).map_err(|e| match e {
            CoreError::EpochOutOfRange => {
                crate::error::range_error(&format!("epoch index {epoch_index} out of range"))
            }
            CoreError::UnknownSatellite(id) => type_error(&format!(
                "satellite {id} has no record at epoch {epoch_index}"
            )),
            other => engine_error(other),
        })?;
        Ok(sp3_state_from_core(state))
    }

    #[wasm_bindgen(js_name = stateAtExactQuery)]
    pub fn state_at_exact_query(
        &self,
        satellite: &str,
        query: &ExactEpochQueryValue,
    ) -> Result<Sp3State, JsValue> {
        let satellite = parse_sat(satellite)?;
        self.inner
            .position_at_epoch_query(satellite, &query.core())
            .map(sp3_state_from_core)
            .map_err(engine_error)
    }

    /// Evaluate a GPS-time SP3 product using RTKLIB's 11-point Neville interpolant
    /// in metres, linear clock interpolation, and 1 ms velocity difference.
    #[wasm_bindgen(js_name = positionRtklib)]
    pub fn position_rtklib(
        &self,
        satellite: &str,
        epoch: &RtklibEpoch,
    ) -> Result<Sp3State, JsValue> {
        let satellite = parse_sat(satellite)?;
        self.inner
            .position_rtklib(satellite, epoch.0)
            .map(sp3_state_from_core)
            .map_err(|error| crate::core_error::core_error_js(&error))
    }

    /// Evaluate an SP3 transmission state with RTKLIB's light-time and SP3 clock
    /// subtraction. Returns `{ transmitEpoch, state }`.
    #[wasm_bindgen(
        js_name = transmitStateRtklib,
        unchecked_return_type = "RtklibTransmitState"
    )]
    pub fn transmit_state_rtklib(
        &self,
        satellite: &str,
        receive_epoch: &RtklibEpoch,
        pseudorange_m: f64,
    ) -> Result<JsValue, JsValue> {
        let satellite = parse_sat(satellite)?;
        let (tx, state) = self
            .inner
            .transmit_state_rtklib(satellite, receive_epoch.0, pseudorange_m)
            .map_err(|error| crate::core_error::core_error_js(&error))?;
        crate::error::result_object(
            &[
                ("transmitEpoch", &RtklibEpoch(tx).into()),
                ("state", &sp3_state_from_core(state).into()),
            ],
            "RTKLIB transmit state",
        )
    }

    #[wasm_bindgen(js_name = ephemerisVarianceAtExactQuery)]
    pub fn ephemeris_variance_at_exact_query(
        &self,
        satellite: &str,
        state_epoch: &ExactEpochQueryValue,
        selection_epoch: &ExactEpochQueryValue,
    ) -> Result<f64, JsValue> {
        let satellite = parse_sat(satellite)?;
        Ok(precise_variance_at_queries(
            &self.inner,
            satellite,
            state_epoch,
            selection_epoch,
        ))
    }

    #[wasm_bindgen(js_name = selectedPositionClockAtExactQueries, unchecked_return_type = "Ut1Validated<SelectedPositionClock> | null")]
    pub fn selected_position_clock_at_exact_queries(
        &self,
        satellite: &str,
        state_epoch: &ExactEpochQueryValue,
        selection_epoch: &ExactEpochQueryValue,
    ) -> Result<JsValue, JsValue> {
        let satellite = parse_sat(satellite)?;
        selected_position_clock_at_queries(&self.inner, satellite, state_epoch, selection_epoch)
    }

    #[wasm_bindgen(js_name = transmitEpochClockAtExactQueries, unchecked_return_type = "Ut1Validated<number> | null")]
    pub fn transmit_epoch_clock_at_exact_queries(
        &self,
        satellite: &str,
        state_epoch: &ExactEpochQueryValue,
        selection_epoch: &ExactEpochQueryValue,
    ) -> Result<JsValue, JsValue> {
        let satellite = parse_sat(satellite)?;
        transmit_epoch_clock_at_queries(&self.inner, satellite, state_epoch, selection_epoch)
    }

    #[wasm_bindgen(
        js_name = clockRelativityAtExactQuery,
        unchecked_return_type = "ClockRelativity"
    )]
    pub fn clock_relativity_at_exact_query(
        &self,
        satellite: &str,
        state_epoch: &ExactEpochQueryValue,
        position_ecef_m: Vec<f64>,
    ) -> Result<JsValue, JsValue> {
        let satellite = parse_sat(satellite)?;
        let position_ecef_m: [f64; 3] = position_ecef_m
            .try_into()
            .map_err(|_| type_error("positionEcefM must contain exactly three coordinates"))?;
        precise_clock_relativity_at_query(&self.inner, satellite, state_epoch, position_ecef_m)
    }

    /// Time scale this source's epochs are queried in, or `undefined` if undeclared.
    #[wasm_bindgen(getter, js_name = queryTimeScale)]
    pub fn query_time_scale(&self) -> Option<crate::frames::TimeScale> {
        EphemerisSource::query_time_scale(&self.inner).map(Into::into)
    }

    /// Position in ECEF metres and optional clock offset in seconds at `tJ2000S`
    /// for the record selected at `selectionJ2000S`, returning `null` when no
    /// position is available.
    #[wasm_bindgen(
        js_name = positionOptionalClockSelectedAtJ2000S,
        unchecked_return_type = "Ut1Validated<SelectedPositionOptionalClock> | null"
    )]
    pub fn position_optional_clock_selected_at_j2000_s(
        &self,
        satellite: &str,
        t_j2000_s: f64,
        selection_j2000_s: f64,
    ) -> Result<JsValue, JsValue> {
        let satellite = parse_sat(satellite)?;
        position_optional_clock_selected_at_j2000_s(
            &self.inner,
            satellite,
            t_j2000_s,
            selection_j2000_s,
        )
    }

    /// Borrow this SP3 product as a polymorphic [`EphemerisSource`] handle.
    #[wasm_bindgen(js_name = asEphemerisSource)]
    pub fn as_ephemeris_source(&self) -> crate::ephemeris_source::EphemerisSource {
        crate::ephemeris_source::EphemerisSource::from_sp3(self.inner.clone())
    }

    /// Extract ECEF position and velocity state samples from SP3 `P` and `V` records.
    #[wasm_bindgen(
        js_name = preciseEphemerisStateSamples,
        unchecked_return_type = "Sp3PreciseEphemerisStateSample[]"
    )]
    pub fn precise_ephemeris_state_samples(&self) -> Result<JsValue, JsValue> {
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct StateSampleJs {
            sat: String,
            epoch: f64,
            instant: crate::precise_samples::InstantJs,
            position_ecef_m: [f64; 3],
            velocity_ecef_m_s: [f64; 3],
            clock_s: Option<f64>,
            clock_rate_s_s: Option<f64>,
            clock_event: bool,
        }

        let out: Vec<StateSampleJs> = self
            .inner
            .precise_ephemeris_state_samples()
            .into_iter()
            .map(|sample| StateSampleJs {
                sat: sample.sat.to_string(),
                epoch: instant_to_j2000_seconds(&sample.epoch),
                instant: crate::precise_samples::instant_to_js(&sample.epoch),
                position_ecef_m: sample.position_ecef_m,
                velocity_ecef_m_s: sample.velocity_ecef_m_s,
                clock_s: sample.clock_s,
                clock_rate_s_s: sample.clock_rate_s_s,
                clock_event: sample.clock_event,
            })
            .collect();
        out.serialize(&serde_wasm_bindgen::Serializer::json_compatible())
            .map_err(engine_error)
    }

    /// Time scale of the receive epochs RINEX SPP assembly supplies to the solver.
    #[wasm_bindgen(getter, js_name = rinexSppReceiveTimeScale)]
    pub fn rinex_spp_receive_time_scale(&self) -> Option<crate::frames::TimeScale> {
        RinexSppAssemblySource::rinex_spp_receive_time_scale(&self.inner).map(Into::into)
    }

    /// Satellite ECEF velocity in m/s at a split transmission epoch for the record selected at reception.
    #[wasm_bindgen(js_name = velocitySelectedAtExactQuery)]
    pub fn velocity_selected_at_exact_query(
        &self,
        satellite: &str,
        state_epoch: &ExactEpochQueryValue,
        selection_j2000_s: f64,
    ) -> Result<Vec<f64>, JsValue> {
        let satellite = parse_sat(satellite)?;
        velocity_selected_at_query(&self.inner, satellite, state_epoch, selection_j2000_s)
    }

    #[wasm_bindgen(js_name = recordAccuracyCodes, unchecked_return_type = "Sp3RawRecordAccuracy")]
    pub fn record_accuracy_codes(
        &self,
        satellite: &str,
        epoch_index: f64,
    ) -> Result<JsValue, JsValue> {
        let epoch_index = crate::error::index_arg(epoch_index, "epochIndex")?;

        let satellite = parse_sat(satellite)?;
        let accuracy = self
            .inner
            .record_accuracy_codes(satellite, epoch_index)
            .map_err(|error| match error {
                CoreError::EpochOutOfRange => {
                    range_error(&format!("epoch index {epoch_index} out of range"))
                }
                CoreError::UnknownSatellite(id) => type_error(&format!(
                    "satellite {id} has no record at epoch {epoch_index}"
                )),
                other => engine_error(other),
            })?;
        serde_wasm_bindgen::to_value(&Sp3RawRecordAccuracyJs::from(accuracy))
            .map_err(|error| engine_error(error.to_string()))
    }

    #[wasm_bindgen(js_name = recordAccuracy, unchecked_return_type = "Sp3RecordAccuracy")]
    pub fn record_accuracy(&self, satellite: &str, epoch_index: f64) -> Result<JsValue, JsValue> {
        let epoch_index = crate::error::index_arg(epoch_index, "epochIndex")?;

        let satellite = parse_sat(satellite)?;
        let accuracy = self
            .inner
            .record_accuracy(satellite, epoch_index)
            .map_err(|error| match error {
                CoreError::EpochOutOfRange => {
                    range_error(&format!("epoch index {epoch_index} out of range"))
                }
                CoreError::UnknownSatellite(id) => type_error(&format!(
                    "satellite {id} has no record at epoch {epoch_index}"
                )),
                other => engine_error(other),
            })?;
        serde_wasm_bindgen::to_value(&Sp3RecordAccuracyJs::from(accuracy))
            .map_err(|error| engine_error(error.to_string()))
    }

    /// Run single-point positioning against this ephemeris.
    ///
    /// `request` is a plain object; see the `SppRequest` TypeScript type. Throws
    /// a `TypeError` for malformed input and an `Error` if the solve fails.
    ///
    /// The call is synchronous and blocks its thread; see `SppRequest`.
    #[cfg(feature = "positioning")]
    #[wasm_bindgen(js_name = solveSpp)]
    pub fn solve_spp(&self, request: JsValue) -> Result<SppSolution, JsValue> {
        spp::solve(&self.inner, request)
    }

    /// Run SPP and attach a Doppler velocity/clock-drift solve when Doppler rows solve.
    ///
    /// `request` is an SPP request without `maxGdop`, which this path rejects. `dopplerObservations` is an
    /// array of `{ satelliteId, dopplerHz, carrierHz, satClockDriftSS? }`. The
    /// returned receiver solution carries `rxClockDriftSS` when velocity solved.
    ///
    /// The call is synchronous and blocks its thread; see `SppRequest`.
    #[cfg(feature = "positioning")]
    #[wasm_bindgen(js_name = solveSppWithDopplerVelocity)]
    pub fn solve_spp_with_doppler_velocity(
        &self,
        #[wasm_bindgen(unchecked_param_type = "SppRequestArgument")] request: JsValue,
        #[wasm_bindgen(unchecked_param_type = "SppDopplerObservation[]")]
        doppler_observations: JsValue,
    ) -> Result<crate::spp::SppDopplerSolution, JsValue> {
        spp::solve_with_doppler_velocity(&self.inner, request, doppler_observations)
    }

    /// Run SPP with separate raw pseudoranges for satellite placement
    /// (`SppPlacementOptions`).
    ///
    /// The call is synchronous and blocks its thread; see `SppRequest`.
    #[cfg(feature = "positioning")]
    #[wasm_bindgen(js_name = solveSppWithPlacementPseudoranges)]
    pub fn solve_spp_with_placement_pseudoranges(
        &self,
        #[wasm_bindgen(unchecked_param_type = "SppRequest")] request: JsValue,
        #[wasm_bindgen(unchecked_param_type = "SppPlacementOptions")] placement: JsValue,
    ) -> Result<SppSolution, JsValue> {
        spp::solve_with_placement_pseudoranges_for_eph(&self.inner, request, placement)
    }

    /// Run SPP and Doppler velocity with explicit `DopplerVelocityOptions`.
    ///
    /// The call is synchronous and blocks its thread; see `SppRequest`.
    #[cfg(feature = "positioning")]
    #[wasm_bindgen(js_name = solveSppWithDopplerVelocityWithOptions)]
    pub fn solve_spp_with_doppler_velocity_with_options(
        &self,
        #[wasm_bindgen(unchecked_param_type = "SppRequest")] request: JsValue,
        #[wasm_bindgen(unchecked_param_type = "SppDopplerObservation[]")]
        doppler_observations: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "DopplerVelocityOptions | null")]
        options: JsValue,
    ) -> Result<crate::spp::SppDopplerSolution, JsValue> {
        spp::solve_with_doppler_velocity_with_options_for_eph(
            &self.inner,
            request,
            doppler_observations,
            options,
        )
    }

    /// Solve a batch of independent SPP epochs against this ephemeris in one call.
    ///
    /// `epochs` is an array of SPP request objects (the `SppRequest` shape) and
    /// `options` the `SppBatchOptions` that replace those of every epoch. Returns an `SppBatchSolution` whose per-epoch
    /// results are index-aligned to `epochs`; each epoch independently converged
    /// or failed. Delegates to the serial reference batch kernel.
    ///
    /// The call is synchronous and blocks its thread; see `SppBatchOptions`.
    #[cfg(feature = "positioning")]
    #[wasm_bindgen(js_name = solveSppBatch)]
    pub fn solve_spp_batch(
        &self,
        epochs: JsValue,
        options: JsValue,
    ) -> Result<crate::spp::SppBatchSolution, JsValue> {
        spp::solve_batch(&self.inner, epochs, options)
    }

    /// Solve one static receiver position from multiple SPP-shaped epochs.
    ///
    /// `epochs` is an array of SPP request objects. `options` accepts
    /// `{ initialPositionM?, withGeodetic?, robust?, qzssClock?,
    /// troposphereModel?, nequickGArithmetic? }` and returns shared
    /// position, per-epoch clocks, covariance, residual, and influence surfaces.
    ///
    /// The call is synchronous and blocks its thread; see `StaticSolveOptions`.
    #[cfg(feature = "positioning")]
    #[wasm_bindgen(js_name = solveStatic)]
    pub fn solve_static(
        &self,
        epochs: JsValue,
        options: JsValue,
    ) -> Result<crate::static_positioning::StaticSolution, JsValue> {
        crate::static_positioning::solve_over(&self.inner, epochs, options)
    }

    /// Compute DGNSS pseudorange corrections from a surveyed base station.
    ///
    /// `request` is `{ basePositionM, baseObservations, tRxJ2000S }`; returns a
    /// `{ satelliteId, correctionM }[]` array sorted by satellite token.
    #[cfg(feature = "positioning")]
    #[wasm_bindgen(js_name = dgnssCorrections, unchecked_return_type = "DgnssCorrection[]")]
    pub fn dgnss_corrections(
        &self,
        #[wasm_bindgen(unchecked_param_type = "DgnssCorrectionsRequest")] request: JsValue,
    ) -> Result<JsValue, JsValue> {
        crate::dgnss::corrections(&self.inner, request)
    }

    /// Solve a DGNSS rover position: compute base corrections, apply them to the
    /// rover, and run the corrected SPP. `request` carries the base + rover
    /// observations and the receive-time scalars; see the `DgnssSolveRequest`
    /// TypeScript type. Returns the corrected solution and the base baseline.
    #[cfg(feature = "positioning")]
    #[wasm_bindgen(js_name = dgnssSolve)]
    pub fn dgnss_solve(
        &self,
        #[wasm_bindgen(unchecked_param_type = "DgnssSolveRequest")] request: JsValue,
    ) -> Result<crate::dgnss::DgnssSolution, JsValue> {
        crate::dgnss::solve(&self.inner, request)
    }

    /// Run fault detection and exclusion (FDE) against this ephemeris.
    ///
    /// `request` is the SPP solve request plus RAIM/exclusion options. Omitted
    /// weights use the solve's pseudorange variances; unit and per-satellite
    /// modes are also available. The default exclusion budget is one and the
    /// candidate residual RMS cap is 100 m. The core loop returns the surviving
    /// solution, exclusions, and its detection result; unresolved faults throw a
    /// `PositioningError` with the last solution, exclusions, reason, and RAIM
    /// result.
    ///
    /// The call is synchronous and blocks its thread; see `SppRequest`.
    #[cfg(feature = "positioning")]
    #[wasm_bindgen(js_name = fde)]
    pub fn fde(&self, request: JsValue) -> Result<crate::qc::FdeSolution, JsValue> {
        crate::qc::fde(&self.inner, request)
    }

    /// Run the core robust-reweighted SPP driver under the RAIM/FDE exclusion loop.
    ///
    /// `request` is the FDE request with a `robust` object. The implementation
    /// delegates to `sidereon_core::quality::spp_robust_fde_driver`.
    ///
    /// The call is synchronous and blocks its thread; see `SppRequest`.
    #[cfg(feature = "positioning")]
    #[wasm_bindgen(js_name = sppRobustFdeDriver)]
    pub fn spp_robust_fde_driver(
        &self,
        request: JsValue,
    ) -> Result<crate::qc::FdeSolution, JsValue> {
        crate::qc::fde(&self.inner, request)
    }

    /// Estimate `other`'s per-epoch common clock offset relative to this product.
    ///
    /// The result is one row per matched epoch with enough common clocked
    /// satellites. Subtract `offsetS` from `other` clocks to put them on this
    /// product's clock datum. Delegates to
    /// `sidereon_core::ephemeris::clock_reference_offset`.
    #[wasm_bindgen(js_name = clockReferenceOffset)]
    pub fn clock_reference_offset(
        &self,
        other: &Sp3,
        min_common: Option<f64>,
    ) -> Result<Vec<Sp3ClockReferenceOffset>, JsValue> {
        let min_common = min_common
            .map(|value| crate::error::index_arg(value, "minCommon"))
            .transpose()?;

        let min_common = min_common.unwrap_or(sidereon_core::ephemeris::DEFAULT_CLOCK_MIN_COMMON);
        if min_common == 0 {
            return Err(range_error("minCommon must be at least 1"));
        }
        Ok(
            core_clock_reference_offset(&self.inner, &other.inner, min_common)
                .into_iter()
                .map(Into::into)
                .collect(),
        )
    }

    /// Return a copy of `other` with its clocks shifted onto this product's
    /// clock datum. Epochs without an offset estimate are left unchanged.
    /// Delegates to `sidereon_core::ephemeris::align_clock_reference`.
    #[wasm_bindgen(js_name = alignClockReference)]
    pub fn align_clock_reference(
        &self,
        other: &Sp3,
        min_common: Option<f64>,
    ) -> Result<Sp3, JsValue> {
        let min_common = min_common
            .map(|value| crate::error::index_arg(value, "minCommon"))
            .transpose()?;

        let min_common = min_common.unwrap_or(sidereon_core::ephemeris::DEFAULT_CLOCK_MIN_COMMON);
        if min_common == 0 {
            return Err(range_error("minCommon must be at least 1"));
        }
        Ok(Sp3 {
            inner: core_align_clock_reference(&self.inner, &other.inner, min_common),
        })
    }

    /// Serialize to standard SP3 text (the version named by the header, `c` or
    /// `d`). Deterministic: the same product always produces byte-identical text.
    ///
    /// Every field is written only when reading its columns back gives the
    /// value the product holds. Otherwise this throws an `Sp3WriteError` whose
    /// `detail` names the field, the value and, for a record, the satellite and
    /// epoch, as an `Sp3WriteErrorDetail`; nothing is rounded, shifted or
    /// dropped to make the product fit.
    #[wasm_bindgen(js_name = toSp3String)]
    pub fn to_sp3_string(&self) -> Result<String, JsValue> {
        self.inner.to_sp3_string().map_err(sp3_write_error)
    }

    /// Serialize after explicitly rounding a copy of the record values to SP3
    /// column precision. The returned report gives the maximum absolute
    /// change in each record field, in that field's SI units. Header fields
    /// and epochs retain their existing precision. Structural failures,
    /// overflow, and values that would become SP3 absence sentinels still
    /// throw a typed `Sp3WriteError`.
    #[wasm_bindgen(js_name = toSp3StringWithRounding, unchecked_return_type = "Sp3StringWithRounding")]
    pub fn to_sp3_string_with_rounding(&self) -> Result<JsValue, JsValue> {
        let (text, report) = self
            .inner
            .to_sp3_string_with_rounding()
            .map_err(sp3_write_error)?;
        serde_wasm_bindgen::to_value(&Sp3StringWithRoundingJs {
            text,
            report: report.into(),
        })
        .map_err(|error| engine_error(error.to_string()))
    }

    /// Serialize after rounding values and conservatively raising finite
    /// accuracy standard deviations when required by their SP3 columns.
    /// `policy` is required and must be
    /// `Sp3AccuracyRoundingPolicy::Conservative`.
    #[wasm_bindgen(
        js_name = toSp3StringWithAccuracyRounding,
        unchecked_return_type = "Sp3StringWithAccuracyRounding"
    )]
    pub fn to_sp3_string_with_accuracy_rounding(
        &self,
        #[wasm_bindgen(unchecked_param_type = "Sp3AccuracyRoundingPolicy")] policy: JsValue,
    ) -> Result<JsValue, JsValue> {
        let policy = match policy.as_f64() {
            Some(value) if value == Sp3AccuracyRoundingPolicy::Conservative as u32 as f64 => {
                CoreSp3AccuracyRoundingPolicy::Conservative
            }
            _ => {
                return Err(js_sys::TypeError::new(
                    "policy must be Sp3AccuracyRoundingPolicy.Conservative",
                )
                .into())
            }
        };
        let (text, report) = self
            .inner
            .to_sp3_string_with_accuracy_rounding(policy)
            .map_err(sp3_write_error)?;
        serde_wasm_bindgen::to_value(&Sp3StringWithAccuracyRoundingJs {
            text,
            report: report.into(),
        })
        .map_err(|error| engine_error(error.to_string()))
    }

    /// Build deterministic precise-interpolant artifact bytes from this SP3 product.
    ///
    /// `gapThresholdFactor` optionally overrides the product's interpolation policy;
    /// `null` or omitted retains this product's active policy.
    #[wasm_bindgen(js_name = preciseInterpolantArtifactBytes)]
    pub fn precise_interpolant_artifact_bytes(
        &self,
        gap_threshold_factor: Option<f64>,
    ) -> Result<Vec<u8>, JsValue> {
        let mut product = self.inner.clone();
        if let Some(factor) = gap_threshold_factor {
            let options = Sp3InterpolationOptions::new(factor).map_err(engine_error)?;
            product = product.with_interpolation_options(options);
        }
        product
            .precise_interpolant_store_bytes()
            .map_err(precise_artifact_error)
    }

    /// Predict geometric ranges for many `(satellite, receiver, epoch)` requests
    /// against this ephemeris in one call. `requests` is an array of
    /// `{ sat, receiverEcefM, tRxJ2000S }`; returns an array of
    /// `{ geometricRangeM, satClockS, transmitTimeJ2000S, satPosEcefM }`
    /// index-aligned to `requests`. The same call shape works on a
    /// `PreciseEphemerisSampleSource`. Delegates to the serial reference kernel
    /// `sidereon_core::observables::predict_ranges`.
    #[cfg(feature = "positioning")]
    #[wasm_bindgen(js_name = predictRanges, unchecked_return_type = "RangePrediction[]")]
    pub fn predict_ranges(
        &self,
        #[wasm_bindgen(unchecked_param_type = "readonly RangePredictionRequest[]")]
        requests: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "PredictOptions | null")] options: JsValue,
    ) -> Result<JsValue, JsValue> {
        crate::precise_samples::predict_ranges_over(&self.inner, requests, options)
    }

    /// Evaluate emission-time state and media corrections for index-aligned satellites.
    ///
    /// `satellites` and `emissionEpochsJ2000S` share a row count. `receiverEcefM`
    /// is `[x, y, z]` metres. Without an IONEX product this can still request
    /// troposphere corrections by passing `{ troposphere: true }`.
    #[cfg(feature = "positioning")]
    #[wasm_bindgen(js_name = emissionMediaBatch)]
    pub fn emission_media_batch(
        &self,
        satellites: Vec<String>,
        emission_epochs_j2000_s: &[f64],
        receiver_ecef_m: &[f64],
        #[wasm_bindgen(unchecked_optional_param_type = "EmissionMediaOptions | null")]
        options: JsValue,
    ) -> Result<crate::emission_media::EmissionMediaBatch, JsValue> {
        crate::emission_media::emission_media_batch_over(
            &self.inner,
            None,
            satellites,
            emission_epochs_j2000_s,
            receiver_ecef_m,
            options,
        )
    }

    /// Evaluate emission-time state plus IONEX/troposphere media corrections.
    ///
    /// `options.ionosphere` defaults to `true` on this IONEX-bearing path.
    /// `options.troposphere` defaults to `false`.
    #[cfg(feature = "positioning")]
    #[wasm_bindgen(js_name = emissionMediaBatchIonex)]
    pub fn emission_media_batch_ionex(
        &self,
        ionex: &crate::ionex::Ionex,
        satellites: Vec<String>,
        emission_epochs_j2000_s: &[f64],
        receiver_ecef_m: &[f64],
        #[wasm_bindgen(unchecked_optional_param_type = "EmissionMediaOptions | null")]
        options: JsValue,
    ) -> Result<crate::emission_media::EmissionMediaBatch, JsValue> {
        crate::emission_media::emission_media_batch_over(
            &self.inner,
            Some(ionex),
            satellites,
            emission_epochs_j2000_s,
            receiver_ecef_m,
            options,
        )
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Sp3StringWithRoundingJs {
    text: String,
    report: Sp3RoundingReportJs,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Sp3StringWithAccuracyRoundingJs {
    text: String,
    report: Sp3DetailedRoundingReportJs,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Sp3DetailedRoundingReportJs {
    record_values: Sp3RoundingReportJs,
    accuracy_sigmas: Sp3AccuracyRoundingReportJs,
}

impl From<CoreSp3DetailedRoundingReport> for Sp3DetailedRoundingReportJs {
    fn from(value: CoreSp3DetailedRoundingReport) -> Self {
        Self {
            record_values: value.record_values.into(),
            accuracy_sigmas: value.accuracy_sigmas.into(),
        }
    }
}

#[derive(Serialize)]
struct Sp3AccuracyRoundingReportJs {
    #[serde(rename = "positionSigmaXMaxChangeM")]
    position_sigma_x_max_change_m: f64,
    #[serde(rename = "positionSigmaYMaxChangeM")]
    position_sigma_y_max_change_m: f64,
    #[serde(rename = "positionSigmaZMaxChangeM")]
    position_sigma_z_max_change_m: f64,
    #[serde(rename = "velocitySigmaXMaxChangeMPerS")]
    velocity_sigma_x_max_change_m_per_s: f64,
    #[serde(rename = "velocitySigmaYMaxChangeMPerS")]
    velocity_sigma_y_max_change_m_per_s: f64,
    #[serde(rename = "velocitySigmaZMaxChangeMPerS")]
    velocity_sigma_z_max_change_m_per_s: f64,
    #[serde(rename = "clockSigmaMaxChangeM")]
    clock_sigma_max_change_m: f64,
    #[serde(rename = "clockRateSigmaMaxChangeMPerS")]
    clock_rate_sigma_max_change_m_per_s: f64,
}

impl From<CoreSp3AccuracyRoundingReport> for Sp3AccuracyRoundingReportJs {
    fn from(value: CoreSp3AccuracyRoundingReport) -> Self {
        Self {
            position_sigma_x_max_change_m: value.position_sigma_x_m,
            position_sigma_y_max_change_m: value.position_sigma_y_m,
            position_sigma_z_max_change_m: value.position_sigma_z_m,
            velocity_sigma_x_max_change_m_per_s: value.velocity_sigma_x_m_s,
            velocity_sigma_y_max_change_m_per_s: value.velocity_sigma_y_m_s,
            velocity_sigma_z_max_change_m_per_s: value.velocity_sigma_z_m_s,
            clock_sigma_max_change_m: value.clock_sigma_m,
            clock_rate_sigma_max_change_m_per_s: value.clock_rate_sigma_m_s,
        }
    }
}

#[derive(Serialize)]
struct Sp3RoundingReportJs {
    #[serde(rename = "positionXMaxChangeM")]
    position_x_max_change_m: f64,
    #[serde(rename = "positionYMaxChangeM")]
    position_y_max_change_m: f64,
    #[serde(rename = "positionZMaxChangeM")]
    position_z_max_change_m: f64,
    #[serde(rename = "velocityXMaxChangeMPerS")]
    velocity_x_max_change_m_per_s: f64,
    #[serde(rename = "velocityYMaxChangeMPerS")]
    velocity_y_max_change_m_per_s: f64,
    #[serde(rename = "velocityZMaxChangeMPerS")]
    velocity_z_max_change_m_per_s: f64,
    #[serde(rename = "clockMaxChangeS")]
    clock_max_change_s: f64,
    #[serde(rename = "clockRateMaxChangeSPerS")]
    clock_rate_max_change_s_per_s: f64,
}

impl From<CoreSp3RoundingReport> for Sp3RoundingReportJs {
    fn from(value: CoreSp3RoundingReport) -> Self {
        Self {
            position_x_max_change_m: value.position_x_m,
            position_y_max_change_m: value.position_y_m,
            position_z_max_change_m: value.position_z_m,
            velocity_x_max_change_m_per_s: value.velocity_x_m_s,
            velocity_y_max_change_m_per_s: value.velocity_y_m_s,
            velocity_z_max_change_m_per_s: value.velocity_z_m_s,
            clock_max_change_s: value.clock_s,
            clock_rate_max_change_s_per_s: value.clock_rate_s_s,
        }
    }
}

/// Why an SP3 product could not be written, as the `detail` of the thrown
/// `Sp3WriteError`: a discriminated union on `kind`, each variant carrying only
/// its own payload and the engine's message.
///
/// An engine `u64` or `i64` crosses as an exact decimal string beside a
/// `number` that is `null` where the integer is not exactly representable as
/// one. A satellite is its RINEX token (`"G01"`), a time scale its short
/// identifier (`"GPST"`), and an SP3 time system its three-character label.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(tag = "kind")]
enum Sp3WriteErrorDetailJs {
    #[serde(rename = "ACCURACY_NOT_REPRESENTABLE", rename_all = "camelCase")]
    AccuracyNotRepresentable {
        satellite: String,
        epoch_index: usize,
        component: String,
        exponent: Option<i16>,
        message: String,
    },
    #[serde(rename = "ACCURACY_RECORD_MISMATCH", rename_all = "camelCase")]
    AccuracyRecordMismatch {
        satellite: String,
        epoch_index: usize,
        message: String,
    },
    #[serde(rename = "ACCURACY_BASIS_MISSING", rename_all = "camelCase")]
    AccuracyBasisMissing {
        satellite: String,
        epoch_index: usize,
        message: String,
    },
    #[serde(rename = "TEXT_NOT_COLUMN_SAFE", rename_all = "camelCase")]
    TextNotColumnSafe {
        field: String,
        value: String,
        message: String,
    },
    #[serde(rename = "TEXT_NOT_COLUMN_STABLE", rename_all = "camelCase")]
    TextNotColumnStable {
        field: String,
        value: String,
        message: String,
    },
    #[serde(rename = "BLANK_DESCRIPTOR", rename_all = "camelCase")]
    BlankDescriptor {
        field: String,
        value: String,
        message: String,
    },
    #[serde(rename = "EMPTY_COMMENT", rename_all = "camelCase")]
    EmptyComment {
        index: usize,
        value: String,
        message: String,
    },
    #[serde(rename = "TEXT_TOO_WIDE", rename_all = "camelCase")]
    TextTooWide {
        field: String,
        columns: usize,
        value: String,
        message: String,
    },
    #[serde(rename = "INTEGER_TOO_WIDE", rename_all = "camelCase")]
    IntegerTooWide {
        field: String,
        columns: usize,
        value: String,
        value_number: Option<f64>,
        message: String,
    },
    #[serde(rename = "NON_FINITE", rename_all = "camelCase")]
    NonFinite { field: String, message: String },
    #[serde(rename = "NUMBER_TOO_WIDE", rename_all = "camelCase")]
    NumberTooWide {
        field: String,
        columns: usize,
        decimals: usize,
        value: f64,
        message: String,
    },
    #[serde(rename = "PRECISION_NOT_REPRESENTABLE", rename_all = "camelCase")]
    PrecisionNotRepresentable {
        field: String,
        columns: usize,
        decimals: usize,
        value: f64,
        message: String,
    },
    #[serde(rename = "YEAR_NOT_REPRESENTABLE", rename_all = "camelCase")]
    YearNotRepresentable {
        epoch_index: usize,
        year: String,
        year_number: Option<f64>,
        message: String,
    },
    #[serde(rename = "EPOCH_NOT_RESTATABLE", rename_all = "camelCase")]
    EpochNotRestatable {
        epoch_index: usize,
        field_seconds: f64,
        /// `null` where no candidate record could be read back at all, which
        /// the engine marks with NaN.
        residual_s: Option<f64>,
        message: String,
    },
    #[serde(rename = "EPOCH_TIME_SCALE_MISMATCH", rename_all = "camelCase")]
    EpochTimeScaleMismatch {
        epoch_index: usize,
        epoch_scale: String,
        header_scale: String,
        message: String,
    },
    #[serde(rename = "HEADER_TIME_SCALE_MISMATCH", rename_all = "camelCase")]
    HeaderTimeScaleMismatch {
        time_system: String,
        time_scale: String,
        message: String,
    },
    #[serde(rename = "EPOCH_COUNT_MISMATCH", rename_all = "camelCase")]
    EpochCountMismatch {
        declared: String,
        declared_number: Option<f64>,
        epochs: usize,
        message: String,
    },
    #[serde(rename = "ACCURACY_CODE_COUNT_MISMATCH", rename_all = "camelCase")]
    AccuracyCodeCountMismatch {
        satellites: usize,
        codes: usize,
        message: String,
    },
    #[serde(rename = "DUPLICATE_SATELLITE", rename_all = "camelCase")]
    DuplicateSatellite { satellite: String, message: String },
    /// A header satellite with no `01`..`99` token that reads back as itself.
    /// The satellite crosses as its system letter and number, since it has no
    /// token.
    #[serde(rename = "SATELLITE_NOT_REPRESENTABLE", rename_all = "camelCase")]
    SatelliteNotRepresentable {
        system: String,
        prn: u8,
        message: String,
    },
    #[serde(rename = "EPOCH_ARRAY_LENGTH_MISMATCH", rename_all = "camelCase")]
    EpochArrayLengthMismatch {
        field: String,
        epochs: usize,
        entries: usize,
        message: String,
    },
    #[serde(rename = "UNDECLARED_SATELLITE_RECORD", rename_all = "camelCase")]
    UndeclaredSatelliteRecord {
        satellite: String,
        epoch_index: usize,
        message: String,
    },
    #[serde(rename = "CONFLICTING_RECORDS", rename_all = "camelCase")]
    ConflictingRecords {
        satellite: String,
        epoch_index: usize,
        message: String,
    },
    #[serde(
        rename = "VELOCITY_STATE_IN_POSITION_PRODUCT",
        rename_all = "camelCase"
    )]
    VelocityStateInPositionProduct {
        field: String,
        satellite: String,
        epoch_index: usize,
        message: String,
    },
    #[serde(rename = "RECORD_VALUE_NON_FINITE", rename_all = "camelCase")]
    RecordValueNonFinite {
        field: String,
        satellite: String,
        epoch_index: usize,
        message: String,
    },
    #[serde(rename = "RECORD_VALUE_TOO_WIDE", rename_all = "camelCase")]
    RecordValueTooWide {
        field: String,
        satellite: String,
        epoch_index: usize,
        columns: usize,
        decimals: usize,
        column_value: f64,
        message: String,
    },
    #[serde(rename = "RECORD_VALUE_NOT_REPRESENTABLE", rename_all = "camelCase")]
    RecordValueNotRepresentable {
        field: String,
        satellite: String,
        epoch_index: usize,
        columns: usize,
        decimals: usize,
        stored: f64,
        column_value: f64,
        message: String,
    },
    #[serde(rename = "RECORD_READS_AS_ABSENT", rename_all = "camelCase")]
    RecordReadsAsAbsent {
        field: String,
        satellite: String,
        epoch_index: usize,
        column_value: f64,
        message: String,
    },
    #[serde(rename = "RECORD_FIELDS_DISAGREE", rename_all = "camelCase")]
    RecordFieldsDisagree {
        field: String,
        satellite: String,
        epoch_index: usize,
        stored: Option<f64>,
        native: Option<f64>,
        message: String,
    },
    /// A refusal this binding does not yet name, carrying the engine's own
    /// message in full rather than being folded into a known kind.
    #[serde(rename = "UNKNOWN", rename_all = "camelCase")]
    Unknown { message: String },
}

impl Sp3WriteErrorDetailJs {
    fn from_core(err: &CoreSp3WriteError) -> Self {
        let message = err.to_string();
        match err {
            CoreSp3WriteError::AccuracyNotRepresentable {
                sat,
                epoch_index,
                component,
                exponent,
            } => Self::AccuracyNotRepresentable {
                satellite: sat.to_string(),
                epoch_index: *epoch_index,
                component: (*component).to_string(),
                exponent: *exponent,
                message,
            },
            CoreSp3WriteError::AccuracyRecordMismatch { sat, epoch_index } => {
                Self::AccuracyRecordMismatch {
                    satellite: sat.to_string(),
                    epoch_index: *epoch_index,
                    message,
                }
            }
            CoreSp3WriteError::AccuracyBasisMissing { sat, epoch_index } => {
                Self::AccuracyBasisMissing {
                    satellite: sat.to_string(),
                    epoch_index: *epoch_index,
                    message,
                }
            }
            CoreSp3WriteError::TextNotColumnSafe { field, value } => Self::TextNotColumnSafe {
                field: (*field).to_string(),
                value: value.clone(),
                message,
            },
            CoreSp3WriteError::TextNotColumnStable { field, value } => Self::TextNotColumnStable {
                field: (*field).to_string(),
                value: value.clone(),
                message,
            },
            CoreSp3WriteError::BlankDescriptor { field, value } => Self::BlankDescriptor {
                field: (*field).to_string(),
                value: value.clone(),
                message,
            },
            CoreSp3WriteError::EmptyComment { index, value } => Self::EmptyComment {
                index: *index,
                value: value.clone(),
                message,
            },
            CoreSp3WriteError::TextTooWide {
                field,
                columns,
                value,
            } => Self::TextTooWide {
                field: (*field).to_string(),
                columns: *columns,
                value: value.clone(),
                message,
            },
            CoreSp3WriteError::IntegerTooWide {
                field,
                columns,
                value,
            } => Self::IntegerTooWide {
                field: (*field).to_string(),
                columns: *columns,
                value: value.to_string(),
                value_number: safe_integer_number(i128::from(*value)),
                message,
            },
            CoreSp3WriteError::NonFinite { field } => Self::NonFinite {
                field: (*field).to_string(),
                message,
            },
            CoreSp3WriteError::NumberTooWide {
                field,
                columns,
                decimals,
                value,
            } => Self::NumberTooWide {
                field: (*field).to_string(),
                columns: *columns,
                decimals: *decimals,
                value: *value,
                message,
            },
            CoreSp3WriteError::PrecisionNotRepresentable {
                field,
                columns,
                decimals,
                value,
            } => Self::PrecisionNotRepresentable {
                field: (*field).to_string(),
                columns: *columns,
                decimals: *decimals,
                value: *value,
                message,
            },
            CoreSp3WriteError::YearNotRepresentable { epoch_index, year } => {
                Self::YearNotRepresentable {
                    epoch_index: *epoch_index,
                    year: year.to_string(),
                    year_number: safe_integer_number(i128::from(*year)),
                    message,
                }
            }
            CoreSp3WriteError::EpochNotRestatable {
                epoch_index,
                field_seconds,
                residual_s,
            } => Self::EpochNotRestatable {
                epoch_index: *epoch_index,
                field_seconds: *field_seconds,
                residual_s: (!residual_s.is_nan()).then_some(*residual_s),
                message,
            },
            CoreSp3WriteError::EpochTimeScaleMismatch {
                epoch_index,
                epoch_scale,
                header_scale,
            } => Self::EpochTimeScaleMismatch {
                epoch_index: *epoch_index,
                epoch_scale: epoch_scale.abbrev().to_string(),
                header_scale: header_scale.abbrev().to_string(),
                message,
            },
            CoreSp3WriteError::HeaderTimeScaleMismatch {
                time_system,
                time_scale,
            } => Self::HeaderTimeScaleMismatch {
                time_system: time_system.label().to_string(),
                time_scale: time_scale.abbrev().to_string(),
                message,
            },
            CoreSp3WriteError::EpochCountMismatch { declared, epochs } => {
                Self::EpochCountMismatch {
                    declared: declared.to_string(),
                    declared_number: safe_integer_number(i128::from(*declared)),
                    epochs: *epochs,
                    message,
                }
            }
            CoreSp3WriteError::AccuracyCodeCountMismatch { satellites, codes } => {
                Self::AccuracyCodeCountMismatch {
                    satellites: *satellites,
                    codes: *codes,
                    message,
                }
            }
            CoreSp3WriteError::DuplicateSatellite { sat } => Self::DuplicateSatellite {
                satellite: sat.to_string(),
                message,
            },
            CoreSp3WriteError::SatelliteNotRepresentable { sat } => {
                Self::SatelliteNotRepresentable {
                    system: sat.system.letter().to_string(),
                    prn: sat.prn,
                    message,
                }
            }
            CoreSp3WriteError::EpochArrayLengthMismatch {
                field,
                epochs,
                entries,
            } => Self::EpochArrayLengthMismatch {
                field: (*field).to_string(),
                epochs: *epochs,
                entries: *entries,
                message,
            },
            CoreSp3WriteError::UndeclaredSatelliteRecord { sat, epoch_index } => {
                Self::UndeclaredSatelliteRecord {
                    satellite: sat.to_string(),
                    epoch_index: *epoch_index,
                    message,
                }
            }
            CoreSp3WriteError::ConflictingRecords { sat, epoch_index } => {
                Self::ConflictingRecords {
                    satellite: sat.to_string(),
                    epoch_index: *epoch_index,
                    message,
                }
            }
            CoreSp3WriteError::VelocityStateInPositionProduct {
                field,
                sat,
                epoch_index,
            } => Self::VelocityStateInPositionProduct {
                field: (*field).to_string(),
                satellite: sat.to_string(),
                epoch_index: *epoch_index,
                message,
            },
            CoreSp3WriteError::RecordValueNonFinite {
                field,
                sat,
                epoch_index,
            } => Self::RecordValueNonFinite {
                field: (*field).to_string(),
                satellite: sat.to_string(),
                epoch_index: *epoch_index,
                message,
            },
            CoreSp3WriteError::RecordValueTooWide {
                field,
                sat,
                epoch_index,
                columns,
                decimals,
                column_value,
            } => Self::RecordValueTooWide {
                field: (*field).to_string(),
                satellite: sat.to_string(),
                epoch_index: *epoch_index,
                columns: *columns,
                decimals: *decimals,
                column_value: *column_value,
                message,
            },
            CoreSp3WriteError::RecordValueNotRepresentable {
                field,
                sat,
                epoch_index,
                columns,
                decimals,
                stored,
                column_value,
            } => Self::RecordValueNotRepresentable {
                field: (*field).to_string(),
                satellite: sat.to_string(),
                epoch_index: *epoch_index,
                columns: *columns,
                decimals: *decimals,
                stored: *stored,
                column_value: *column_value,
                message,
            },
            CoreSp3WriteError::RecordReadsAsAbsent {
                field,
                sat,
                epoch_index,
                column_value,
            } => Self::RecordReadsAsAbsent {
                field: (*field).to_string(),
                satellite: sat.to_string(),
                epoch_index: *epoch_index,
                column_value: *column_value,
                message,
            },
            CoreSp3WriteError::RecordFieldsDisagree {
                field,
                sat,
                epoch_index,
                stored,
                native,
            } => Self::RecordFieldsDisagree {
                field: (*field).to_string(),
                satellite: sat.to_string(),
                epoch_index: *epoch_index,
                stored: *stored,
                native: *native,
                message,
            },
            // `Sp3WriteError` is `#[non_exhaustive]`: a variant added later
            // reaches here and keeps its full message.
            _ => Self::Unknown { message },
        }
    }
}

fn sp3_write_error(err: CoreSp3WriteError) -> JsValue {
    let detail = Sp3WriteErrorDetailJs::from_core(&err);
    error_with_detail("Sp3WriteError", &err.to_string(), &detail)
}

/// Parse an SP3-c or SP3-d byte buffer (the full, already-decompressed file)
/// into a precise-ephemeris product. Throws an `Error` on malformed input.
///
/// `gapThresholdFactor` optionally configures the product-carried SP3 coverage-gap
/// interpolation policy; omitted or `null` leaves the core default (1.5).
#[wasm_bindgen(js_name = loadSp3)]
pub fn load_sp3(bytes: &[u8], gap_threshold_factor: Option<f64>) -> Result<Sp3, JsValue> {
    let mut inner = sidereon::load_sp3(bytes).map_err(engine_error)?;
    if let Some(factor) = gap_threshold_factor {
        let options = Sp3InterpolationOptions::new(factor).map_err(engine_error)?;
        inner = inner.with_interpolation_options(options);
    }
    Ok(Sp3 { inner })
}

/// Compute the precise-interpolant artifact file-level checksum for byte content.
#[wasm_bindgen(js_name = preciseInterpolantArtifactChecksum64)]
pub fn precise_interpolant_artifact_checksum64(bytes: &[u8]) -> u64 {
    core_precise_interpolant_store_checksum64(bytes)
}

/// Open precise-interpolant artifact bytes as an evaluable in-memory product.
///
/// The returned handle owns its byte buffer because JS byte slices cannot be
/// borrowed across calls by this class boundary.
#[wasm_bindgen(js_name = openPreciseInterpolantArtifact)]
pub fn open_precise_interpolant_artifact(
    bytes: &[u8],
) -> Result<PreciseInterpolantArtifact, JsValue> {
    let inner =
        CorePreciseInterpolantArtifact::from_vec(bytes.to_vec()).map_err(precise_artifact_error)?;
    Ok(PreciseInterpolantArtifact { inner })
}

/// Evaluable precise-interpolant artifact opened from canonical store bytes.
#[wasm_bindgen]
pub struct PreciseInterpolantArtifact {
    inner: CorePreciseInterpolantArtifact<'static>,
}

#[wasm_bindgen]
impl PreciseInterpolantArtifact {
    /// Read a precise-interpolant artifact from host I/O and open it in memory.
    ///
    /// Browser runtimes should use `openPreciseInterpolantArtifact` with
    /// fetched bytes.
    #[wasm_bindgen(js_name = fromPath)]
    pub fn from_path(path: &str) -> Result<PreciseInterpolantArtifact, JsValue> {
        let inner =
            CorePreciseInterpolantArtifact::from_path(path).map_err(precise_artifact_error)?;
        Ok(Self { inner })
    }

    /// Read a precise-interpolant artifact using a caller-attested checksum.
    ///
    /// `claimedChecksum64` is an exact JavaScript `bigint` in the unsigned
    /// 64-bit range. It must equal the checksum declared by the artifact
    /// header; a mismatch fails immediately without hashing the payload.
    #[wasm_bindgen(js_name = fromPathAttested)]
    pub fn from_path_attested(
        path: &str,
        claimed_checksum64: JsValue,
    ) -> Result<PreciseInterpolantArtifact, JsValue> {
        let claimed_checksum64 = u64_bigint(claimed_checksum64, "claimedChecksum64")?;
        let inner = CorePreciseInterpolantArtifact::from_path_attested(path, claimed_checksum64)
            .map_err(precise_artifact_error)?;
        Ok(Self { inner })
    }

    /// Internal byte bridge used by the generated Node path adapter.
    #[doc(hidden)]
    #[wasm_bindgen(js_name = __fromBytesAttested)]
    pub fn from_bytes_attested(
        bytes: &[u8],
        claimed_checksum64: JsValue,
    ) -> Result<PreciseInterpolantArtifact, JsValue> {
        let claimed_checksum64 = u64_bigint(claimed_checksum64, "claimedChecksum64")?;
        let inner =
            CorePreciseInterpolantArtifact::from_vec_attested(bytes.to_vec(), claimed_checksum64)
                .map_err(precise_artifact_error)?;
        Ok(Self { inner })
    }

    /// Number of bytes retained by this artifact handle.
    #[wasm_bindgen(getter, js_name = byteLength)]
    pub fn byte_length(&self) -> usize {
        self.inner.as_bytes().len()
    }

    /// File-level artifact checksum as a JavaScript `bigint`. An attested
    /// handle returns its caller-supplied claim without hashing.
    #[wasm_bindgen(getter)]
    pub fn checksum64(&self) -> u64 {
        self.inner.checksum64()
    }

    /// Checksum provenance: `"verified"` or `"attested"`.
    #[wasm_bindgen(getter, js_name = digestProvenance)]
    pub fn digest_provenance(&self) -> String {
        match self.inner.digest_provenance() {
            CoreDigestProvenance::Verified => "verified",
            CoreDigestProvenance::Attested => "attested",
        }
        .to_string()
    }

    /// Whether the functions that return a state extrapolate past the records
    /// of a satellite; see `withExtrapolate`.
    #[wasm_bindgen(getter)]
    pub fn extrapolate(&self) -> bool {
        self.inner.interpolation_options().extrapolate()
    }

    /// Return a copy whose state functions extrapolate past the records of a
    /// satellite, as far as the interpolation reaches: 900 s by the default gap
    /// threshold factor. The orbit error can reach decimetres there. Without it
    /// such an epoch throws. An artifact does not state the setting. Positioning solves extrapolate in either case and
    /// name the satellites in `extrapolatedSats`.
    #[wasm_bindgen(js_name = withExtrapolate)]
    pub fn with_extrapolate(
        &self,
        extrapolate: bool,
    ) -> Result<PreciseInterpolantArtifact, JsValue> {
        let copy = match self.inner.digest_provenance() {
            CoreDigestProvenance::Verified => {
                CorePreciseInterpolantArtifact::from_vec(self.inner.as_bytes().to_vec())
                    .map_err(precise_artifact_error)?
            }
            CoreDigestProvenance::Attested => self.attested_copy()?,
        };
        Ok(PreciseInterpolantArtifact {
            inner: copy.with_extrapolate(extrapolate),
        })
    }

    /// SP3 interpolation gap threshold factor read from the artifact header.
    #[wasm_bindgen(getter, js_name = gapThresholdFactor)]
    pub fn gap_threshold_factor(&self) -> f64 {
        self.inner.interpolation_options().gap_threshold_factor()
    }

    /// Recompute and verify the file-level and per-satellite checksums.
    ///
    /// Success changes `PreciseInterpolantArtifact.digestProvenance` to
    /// `"verified"`.
    pub fn verify(&mut self) -> Result<(), JsValue> {
        self.inner.verify().map_err(precise_artifact_error)
    }

    /// Artifact time scale label from the stored epoch axis.
    #[wasm_bindgen(getter, js_name = timeScale)]
    pub fn time_scale(&self) -> String {
        format!("{:?}", self.inner.time_scale())
    }

    /// Satellite tokens present in the artifact, ascending.
    #[wasm_bindgen(getter)]
    pub fn satellites(&self) -> Vec<String> {
        self.inner
            .satellites()
            .iter()
            .map(ToString::to_string)
            .collect()
    }

    /// Evaluate one satellite state at a J2000-second epoch.
    pub fn evaluate(&self, satellite: &str, j2000_seconds: f64) -> Result<Sp3State, JsValue> {
        let sat = parse_sat(satellite)?;
        let state = self
            .inner
            .position_at_j2000_seconds(sat, j2000_seconds)
            .map_err(engine_error)?;
        Ok(sp3_state_from_core(state))
    }

    #[wasm_bindgen(js_name = evaluateExact)]
    pub fn evaluate_exact(
        &self,
        satellite: &str,
        query: &ExactEpochQueryValue,
    ) -> Result<Sp3State, JsValue> {
        let satellite = parse_sat(satellite)?;
        self.inner
            .position_at_epoch_query(satellite, &query.core())
            .map(sp3_state_from_core)
            .map_err(engine_error)
    }

    #[wasm_bindgen(js_name = ephemerisVarianceAtExactQuery)]
    pub fn ephemeris_variance_at_exact_query(
        &self,
        satellite: &str,
        state_epoch: &ExactEpochQueryValue,
        selection_epoch: &ExactEpochQueryValue,
    ) -> Result<f64, JsValue> {
        let satellite = parse_sat(satellite)?;
        Ok(precise_variance_at_queries(
            &self.inner,
            satellite,
            state_epoch,
            selection_epoch,
        ))
    }

    #[wasm_bindgen(js_name = selectedPositionClockAtExactQueries, unchecked_return_type = "Ut1Validated<SelectedPositionClock> | null")]
    pub fn selected_position_clock_at_exact_queries(
        &self,
        satellite: &str,
        state_epoch: &ExactEpochQueryValue,
        selection_epoch: &ExactEpochQueryValue,
    ) -> Result<JsValue, JsValue> {
        let satellite = parse_sat(satellite)?;
        selected_position_clock_at_queries(&self.inner, satellite, state_epoch, selection_epoch)
    }

    #[wasm_bindgen(js_name = transmitEpochClockAtExactQueries, unchecked_return_type = "Ut1Validated<number> | null")]
    pub fn transmit_epoch_clock_at_exact_queries(
        &self,
        satellite: &str,
        state_epoch: &ExactEpochQueryValue,
        selection_epoch: &ExactEpochQueryValue,
    ) -> Result<JsValue, JsValue> {
        let satellite = parse_sat(satellite)?;
        transmit_epoch_clock_at_queries(&self.inner, satellite, state_epoch, selection_epoch)
    }

    #[wasm_bindgen(
        js_name = clockRelativityAtExactQuery,
        unchecked_return_type = "ClockRelativity"
    )]
    pub fn clock_relativity_at_exact_query(
        &self,
        satellite: &str,
        state_epoch: &ExactEpochQueryValue,
        position_ecef_m: Vec<f64>,
    ) -> Result<JsValue, JsValue> {
        let satellite = parse_sat(satellite)?;
        let position_ecef_m: [f64; 3] = position_ecef_m
            .try_into()
            .map_err(|_| type_error("positionEcefM must contain exactly three coordinates"))?;
        precise_clock_relativity_at_query(&self.inner, satellite, state_epoch, position_ecef_m)
    }

    /// Time scale this source's epochs are queried in, or `undefined` if undeclared.
    #[wasm_bindgen(getter, js_name = queryTimeScale)]
    pub fn query_time_scale(&self) -> Option<crate::frames::TimeScale> {
        EphemerisSource::query_time_scale(&self.inner).map(Into::into)
    }

    /// Position in ECEF metres and optional clock offset in seconds at `tJ2000S`
    /// for the record selected at `selectionJ2000S`, returning `null` when no
    /// position is available.
    #[wasm_bindgen(
        js_name = positionOptionalClockSelectedAtJ2000S,
        unchecked_return_type = "Ut1Validated<SelectedPositionOptionalClock> | null"
    )]
    pub fn position_optional_clock_selected_at_j2000_s(
        &self,
        satellite: &str,
        t_j2000_s: f64,
        selection_j2000_s: f64,
    ) -> Result<JsValue, JsValue> {
        let satellite = parse_sat(satellite)?;
        position_optional_clock_selected_at_j2000_s(
            &self.inner,
            satellite,
            t_j2000_s,
            selection_j2000_s,
        )
    }

    /// Satellite ECEF velocity in m/s at a split transmission epoch for the record selected at reception.
    #[wasm_bindgen(js_name = velocitySelectedAtExactQuery)]
    pub fn velocity_selected_at_exact_query(
        &self,
        satellite: &str,
        state_epoch: &ExactEpochQueryValue,
        selection_j2000_s: f64,
    ) -> Result<Vec<f64>, JsValue> {
        let satellite = parse_sat(satellite)?;
        velocity_selected_at_query(&self.inner, satellite, state_epoch, selection_j2000_s)
    }

    /// Copy this artifact into a polymorphic [`EphemerisSource`] handle.
    #[wasm_bindgen(js_name = asEphemerisSource)]
    pub fn as_ephemeris_source(&self) -> Result<crate::ephemeris_source::EphemerisSource, JsValue> {
        let copy = self.attested_copy()?.with_extrapolate(self.extrapolate());
        Ok(crate::ephemeris_source::EphemerisSource::from_precise_artifact(copy))
    }
}

impl PreciseInterpolantArtifact {
    fn attested_copy(&self) -> Result<CorePreciseInterpolantArtifact<'static>, JsValue> {
        CorePreciseInterpolantArtifact::from_vec_attested(
            self.inner.as_bytes().to_vec(),
            self.inner.checksum64(),
        )
        .map_err(precise_artifact_error)
    }
}

/// One epoch's common clock offset between two SP3 products.
#[wasm_bindgen]
#[derive(Clone)]
pub struct Sp3ClockReferenceOffset {
    epoch_j2000_seconds: f64,
    offset_s: f64,
    satellites: usize,
}

#[wasm_bindgen]
impl Sp3ClockReferenceOffset {
    /// Matched epoch as seconds since J2000 in the product time scale.
    #[wasm_bindgen(getter, js_name = epochJ2000Seconds)]
    pub fn epoch_j2000_seconds(&self) -> f64 {
        self.epoch_j2000_seconds
    }

    /// `other - reference` clock datum, seconds.
    #[wasm_bindgen(getter, js_name = offsetS)]
    pub fn offset_s(&self) -> f64 {
        self.offset_s
    }

    /// Number of satellites used in the median offset estimate.
    #[wasm_bindgen(getter)]
    pub fn satellites(&self) -> usize {
        self.satellites
    }
}

impl From<CoreClockReferenceOffset> for Sp3ClockReferenceOffset {
    fn from(value: CoreClockReferenceOffset) -> Self {
        Self {
            epoch_j2000_seconds: instant_to_j2000_seconds(&value.epoch),
            offset_s: value.offset_s,
            satellites: value.satellites,
        }
    }
}

/// A batch of interpolated SP3 states.
#[wasm_bindgen]
pub struct Sp3Interpolation {
    positions: Vec<f64>,
    clocks: Vec<f64>,
}

#[wasm_bindgen]
impl Sp3Interpolation {
    /// Interpolated ECEF positions, metres, as a flat row-major `Float64Array`
    /// of length `3 * epochCount` (`[x0, y0, z0, x1, y1, z1, ...]`).
    #[wasm_bindgen(getter, js_name = positionM)]
    pub fn position_m(&self) -> Vec<f64> {
        self.positions.clone()
    }

    /// Interpolated clock offsets, seconds, as a `Float64Array` (NaN where the
    /// satellite has no clock estimate at that epoch).
    #[wasm_bindgen(getter, js_name = clockS)]
    pub fn clock_s(&self) -> Vec<f64> {
        self.clocks.clone()
    }

    /// Number of query epochs in the batch.
    #[wasm_bindgen(getter, js_name = epochCount)]
    pub fn epoch_count(&self) -> usize {
        self.clocks.len()
    }
}

/// The exact parsed state of one satellite at one SP3 epoch.
#[wasm_bindgen]
pub struct Sp3State {
    position: Vec<f64>,
    clock_s: Option<f64>,
    velocity: Option<Vec<f64>>,
    clock_event: bool,
    clock_predicted: bool,
    maneuver: bool,
    orbit_predicted: bool,
}

#[wasm_bindgen]
impl Sp3State {
    /// ECEF position as a `Float64Array` `[x, y, z]`, metres.
    #[wasm_bindgen(getter, js_name = positionM)]
    pub fn position_m(&self) -> Vec<f64> {
        self.position.clone()
    }

    /// Clock offset in seconds, or `undefined` for the bad-clock sentinel.
    #[wasm_bindgen(getter, js_name = clockS)]
    pub fn clock_s(&self) -> Option<f64> {
        self.clock_s
    }

    /// ECEF velocity as a `Float64Array` `[vx, vy, vz]`, metres per second, or
    /// `undefined` for a position-only product.
    #[wasm_bindgen(getter, js_name = velocityMS)]
    pub fn velocity_m_s(&self) -> Option<Vec<f64>> {
        self.velocity.clone()
    }

    /// Clock discontinuity (`E`) flagged at this epoch.
    #[wasm_bindgen(getter, js_name = clockEvent)]
    pub fn clock_event(&self) -> bool {
        self.clock_event
    }

    /// The clock is predicted, not fitted.
    #[wasm_bindgen(getter, js_name = clockPredicted)]
    pub fn clock_predicted(&self) -> bool {
        self.clock_predicted
    }

    /// The satellite was being maneuvered at this epoch.
    #[wasm_bindgen(getter)]
    pub fn maneuver(&self) -> bool {
        self.maneuver
    }

    /// The orbit is predicted, not fitted.
    #[wasm_bindgen(getter, js_name = orbitPredicted)]
    pub fn orbit_predicted(&self) -> bool {
        self.orbit_predicted
    }
}

/// One continuity defect, as returned by [`Sp3.checkContinuity`]: the
/// summary fields every kind fills where it has them, and every field of its
/// kind under the engine's name.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct ContinuityDefectJs {
    kind: String,
    satellite: String,
    from_j2000_s: Option<f64>,
    to_j2000_s: Option<f64>,
    magnitude: Option<f64>,
    bound: Option<f64>,
    epoch_j2000_s: Option<f64>,
    sample_index: Option<usize>,
    reason: Option<String>,
    occurrences: Option<usize>,
    interval_s: Option<f64>,
    displacement_m: Option<f64>,
    implied_speed_m_s: Option<f64>,
    bound_m_s: Option<f64>,
    preceding_j2000_s: Option<f64>,
    residual_m: Option<f64>,
    tolerance_m: Option<f64>,
    node_epochs_j2000_s: Option<Vec<f64>>,
}

#[cfg(test)]
mod continuity_defect_tests {
    use super::*;

    #[test]
    fn unusable_sample_detail_preserves_index_and_reason() {
        let satellite = "G01".parse().expect("satellite");
        let defect = ContinuityDefect::UnusableSample {
            sat: satellite,
            sample_index: 7,
            epoch_j2000_s: None,
            reason: UnusableSampleReason::EpochNotPlaced,
        };
        let output = ContinuityDefectJs::from(&defect);
        assert_eq!(output.kind, "unusable_sample");
        assert_eq!(output.sample_index, Some(7));
        assert_eq!(output.epoch_j2000_s, None);
        assert_eq!(output.reason.as_deref(), Some("epochNotPlaced"));
        let declared = crate::sp3_merge::declared_literals;
        assert!(declared("ContinuityDefect", "kind").contains(&output.kind));
        assert!(declared("ContinuityDefect", "reason").contains("epochNotPlaced"));
    }
}

impl From<&ContinuityDefect> for ContinuityDefectJs {
    fn from(defect: &ContinuityDefect) -> Self {
        let mut out = Self {
            kind: String::new(),
            satellite: defect.satellite().to_string(),
            from_j2000_s: None,
            to_j2000_s: None,
            magnitude: None,
            bound: None,
            epoch_j2000_s: None,
            sample_index: None,
            reason: None,
            occurrences: None,
            interval_s: None,
            displacement_m: None,
            implied_speed_m_s: None,
            bound_m_s: None,
            preceding_j2000_s: None,
            residual_m: None,
            tolerance_m: None,
            node_epochs_j2000_s: None,
        };
        match defect {
            ContinuityDefect::DuplicateEpoch {
                epoch_j2000_s,
                occurrences,
                ..
            } => {
                out.kind = "duplicate_epoch".to_string();
                out.from_j2000_s = Some(*epoch_j2000_s);
                out.to_j2000_s = Some(*epoch_j2000_s);
                out.magnitude = Some(*occurrences as f64);
                out.epoch_j2000_s = Some(*epoch_j2000_s);
                out.occurrences = Some(*occurrences);
            }
            ContinuityDefect::SingleSampleSeries { .. } => {
                out.kind = "single_sample_series".to_string();
            }
            ContinuityDefect::UnusableSample {
                sample_index,
                epoch_j2000_s,
                reason,
                ..
            } => {
                out.kind = "unusable_sample".to_string();
                out.from_j2000_s = *epoch_j2000_s;
                out.to_j2000_s = *epoch_j2000_s;
                out.epoch_j2000_s = *epoch_j2000_s;
                out.sample_index = Some(*sample_index);
                out.reason = Some(match reason {
                    UnusableSampleReason::EpochNotPlaced => "epochNotPlaced".to_string(),
                    UnusableSampleReason::NonFinitePosition => "nonFinitePosition".to_string(),
                    _ => "unknown".to_string(),
                });
            }
            ContinuityDefect::SpeedBound {
                from_j2000_s,
                to_j2000_s,
                interval_s,
                displacement_m,
                implied_speed_m_s,
                bound_m_s,
                ..
            } => {
                out.kind = "speed_bound".to_string();
                out.from_j2000_s = Some(*from_j2000_s);
                out.to_j2000_s = Some(*to_j2000_s);
                out.magnitude = Some(*implied_speed_m_s);
                out.bound = Some(*bound_m_s);
                out.interval_s = Some(*interval_s);
                out.displacement_m = Some(*displacement_m);
                out.implied_speed_m_s = Some(*implied_speed_m_s);
                out.bound_m_s = Some(*bound_m_s);
            }
            ContinuityDefect::HoldOutResidual {
                preceding_j2000_s,
                epoch_j2000_s,
                residual_m,
                tolerance_m,
                node_epochs_j2000_s,
                ..
            } => {
                out.kind = "hold_out_residual".to_string();
                out.from_j2000_s = Some(*preceding_j2000_s);
                out.to_j2000_s = Some(*epoch_j2000_s);
                out.magnitude = Some(*residual_m);
                out.bound = Some(*tolerance_m);
                out.epoch_j2000_s = Some(*epoch_j2000_s);
                out.preceding_j2000_s = Some(*preceding_j2000_s);
                out.residual_m = Some(*residual_m);
                out.tolerance_m = Some(*tolerance_m);
                out.node_epochs_j2000_s = Some(node_epochs_j2000_s.clone());
            }
        }
        out
    }
}

/// How the merge arrived at the value it wrote for one channel of one cell.
#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum CellSelectionJs {
    SingleSource {
        source: usize,
    },
    Precedence {
        source: usize,
        members: Vec<usize>,
    },
    Combined {
        rule: &'static str,
        members: Vec<usize>,
    },
}

impl From<&CellSelection> for CellSelectionJs {
    fn from(selection: &CellSelection) -> Self {
        match selection {
            CellSelection::SingleSource { source } => Self::SingleSource { source: *source },
            CellSelection::Precedence { source, members } => Self::Precedence {
                source: *source,
                members: members.clone(),
            },
            CellSelection::Combined { rule, members } => Self::Combined {
                rule: match rule {
                    MergeCombine::Mean => "mean",
                    MergeCombine::Median => "median",
                    MergeCombine::Precedence => "precedence",
                },
                members: members.clone(),
            },
        }
    }
}

/// One merged cell a continuity finding rests on.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MergeContinuityCellJs {
    epoch_j2000_s: f64,
    role: &'static str,
    selection: Option<CellSelectionJs>,
}

impl From<&MergeContinuityCell> for MergeContinuityCellJs {
    fn from(cell: &MergeContinuityCell) -> Self {
        Self {
            epoch_j2000_s: cell.epoch_j2000_s,
            role: match cell.role {
                MergeContinuityCellRole::HeldOut => "held_out",
                MergeContinuityCellRole::InterpolationNode => "interpolation_node",
                MergeContinuityCellRole::PairEnd => "pair_end",
                MergeContinuityCellRole::RepeatedEpoch => "repeated_epoch",
            },
            selection: cell.selection.as_ref().map(CellSelectionJs::from),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MergeContinuityViolationJs {
    defect: ContinuityDefectJs,
    from_sources: Vec<usize>,
    to_sources: Vec<usize>,
    cells: Vec<MergeContinuityCellJs>,
    sources: Vec<usize>,
    crosses_contributors: bool,
}

impl From<&MergeContinuityViolation> for MergeContinuityViolationJs {
    fn from(violation: &MergeContinuityViolation) -> Self {
        Self {
            defect: (&violation.defect).into(),
            from_sources: violation.from_sources.clone(),
            to_sources: violation.to_sources.clone(),
            cells: violation
                .cells
                .iter()
                .map(MergeContinuityCellJs::from)
                .collect(),
            sources: violation.sources.clone(),
            crosses_contributors: violation.crosses_contributors,
        }
    }
}

/// Continuity verification of a merged product, as a merge post-condition.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MergeContinuityReportJs {
    attested: bool,
    defects: Vec<ContinuityDefectJs>,
    pairs_checked: usize,
    residuals_checked: usize,
    residuals_skipped: usize,
    untested: Vec<UntestedContinuitySampleJs>,
    violations: Vec<MergeContinuityViolationJs>,
    splices: Vec<MergeContinuityViolationJs>,
}

impl MergeContinuityReportJs {
    fn new(report: &MergeContinuityReport) -> Self {
        let ContinuityReportJs {
            attested,
            defects,
            pairs_checked,
            residuals_checked,
            residuals_skipped,
            untested,
        } = ContinuityReportJs::new(&report.report, report.untested());
        Self {
            attested,
            defects,
            pairs_checked,
            residuals_checked,
            residuals_skipped,
            untested,
            violations: report
                .violations
                .iter()
                .map(MergeContinuityViolationJs::from)
                .collect(),
            splices: report
                .splices()
                .map(MergeContinuityViolationJs::from)
                .collect(),
        }
    }
}

pub(crate) fn merge_continuity_report_to_js(
    report: &MergeContinuityReport,
) -> Result<JsValue, JsValue> {
    serde_wasm_bindgen::to_value(&MergeContinuityReportJs::new(report))
        .map_err(|error| engine_error(error.to_string()))
}

/// The verdict of a merge's continuity check.
pub(crate) fn merge_continuity_verdict_to_js(
    report: &MergeContinuityReport,
    window: EpochWindow,
) -> Result<JsValue, JsValue> {
    continuity_verdict_to_js(
        report.verdict_for_window(window),
        &report.violations_influencing(window),
        &report.untested_influencing(window),
        MergeContinuityReportJs::new(report),
    )
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WindowContinuityVerdictJs<R> {
    decision: &'static str,
    accepted: bool,
    influencing_defects: Vec<ContinuityDefectJs>,
    influencing_violations: Vec<MergeContinuityViolationJs>,
    influencing_splices: Vec<MergeContinuityViolationJs>,
    influencing_untested: Vec<UntestedContinuitySampleJs>,
    all_defects: Vec<ContinuityDefectJs>,
    all_splices: Vec<MergeContinuityViolationJs>,
    report: R,
}

fn continuity_verdict_to_js<R: Serialize>(
    verdict: WindowContinuityVerdict<'_>,
    violations: &[&MergeContinuityViolation],
    untested: &[&UntestedContinuitySample],
    report: R,
) -> Result<JsValue, JsValue> {
    let out = WindowContinuityVerdictJs {
        decision: match verdict.decision {
            WindowContinuityDecision::Accept => "accept",
            WindowContinuityDecision::Refuse => "refuse",
        },
        accepted: verdict.accepted(),
        influencing_defects: verdict
            .influencing_defects
            .into_iter()
            .map(ContinuityDefectJs::from)
            .collect(),
        influencing_violations: violations
            .iter()
            .copied()
            .map(MergeContinuityViolationJs::from)
            .collect(),
        influencing_splices: verdict
            .influencing_splices
            .into_iter()
            .map(MergeContinuityViolationJs::from)
            .collect(),
        influencing_untested: untested_js(untested.iter().copied()),
        all_defects: verdict
            .all_defects
            .iter()
            .map(ContinuityDefectJs::from)
            .collect(),
        all_splices: verdict
            .all_splices
            .into_iter()
            .map(MergeContinuityViolationJs::from)
            .collect(),
        report,
    };
    serde_wasm_bindgen::to_value(&out).map_err(|error| engine_error(error.to_string()))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StencilExtentJs {
    before_s: f64,
    after_s: f64,
}

/// Continuity verdict for one product.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ContinuityReportJs {
    attested: bool,
    defects: Vec<ContinuityDefectJs>,
    pairs_checked: usize,
    residuals_checked: usize,
    residuals_skipped: usize,
    untested: Vec<UntestedContinuitySampleJs>,
}

impl ContinuityReportJs {
    pub(crate) fn new(report: &ContinuityReport, untested: &[UntestedContinuitySample]) -> Self {
        Self {
            attested: report.attested(),
            defects: report
                .defects
                .iter()
                .map(ContinuityDefectJs::from)
                .collect(),
            pairs_checked: report.pairs_checked,
            residuals_checked: report.residuals_checked,
            residuals_skipped: report.residuals_skipped,
            untested: untested_js(untested),
        }
    }
}

/// A sample that the hold-out residual check did not judge.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct UntestedContinuitySampleJs {
    satellite: String,
    epoch_j2000_s: f64,
    reason: &'static str,
    tolerance_m: Option<f64>,
}

fn untested_js<'a>(
    samples: impl IntoIterator<Item = &'a UntestedContinuitySample>,
) -> Vec<UntestedContinuitySampleJs> {
    samples
        .into_iter()
        .map(|sample| {
            let (reason, tolerance_m) = match sample.reason {
                UntestedSampleReason::NoPrediction => ("no_prediction", None),
                UntestedSampleReason::OutsideNodes => ("outside_nodes", None),
                UntestedSampleReason::ToleranceAboveMaximum { tolerance_m } => {
                    ("tolerance_above_maximum", Some(tolerance_m))
                }
                UntestedSampleReason::NoOrbitLimits => ("no_orbit_limits", None),
                _ => ("unknown", None),
            };
            UntestedContinuitySampleJs {
                satellite: sample.sat.to_string(),
                epoch_j2000_s: sample.epoch_j2000_s,
                reason,
                tolerance_m,
            }
        })
        .collect()
}

// Typed error details. `wasm-pack` writes these into both `sidereon.d.ts`
// targets; `types/sidereon-extra.d.ts` re-exports them.
#[wasm_bindgen(typescript_custom_section)]
const TS_SP3_WRITE_DEFINITIONS: &str = r#"
export type Sp3PreciseEphemerisAccuracySample = {
  sat: string;
  epoch: number;
  instant: Sp3SampleInstant;
  positionVarianceM2: [Sp3AccuracyValue, Sp3AccuracyValue, Sp3AccuracyValue];
  clockVarianceM2: Sp3AccuracyValue;
};

export interface Sp3PreciseEphemerisSample {
  sat: string;
  epoch: number;
  instant?: Sp3SampleInstant;
  positionEcefM: [number, number, number];
  clockS: number | null;
  clockEvent: boolean;
}

/** The accuracy of one sample. Its time is `instant` or, without one, `epoch`. Stated together they have to agree. */
export type Sp3PreciseEphemerisAccuracySampleInput = Omit<
  Sp3PreciseEphemerisAccuracySample,
  "epoch" | "instant"
> &
  (
    | { epoch: number; instant?: Sp3SampleInstant | null }
    | { epoch?: number | null; instant: Sp3SampleInstant }
  );

/** A sample to interpolate. Its time is `instant` or, without one, `epoch`. Stated together they have to agree. */
export type Sp3PreciseEphemerisSampleInput = {
  sat: string;
  positionEcefM: [number, number, number];
  clockS?: number | null;
  clockEvent?: boolean | null;
} & (
  | { epoch: number; instant?: Sp3SampleInstant | null }
  | { epoch?: number | null; instant: Sp3SampleInstant }
);

export interface Sp3RoundingReport {
  /** Maps to core `position_x_m`; maximum absolute change in meters. */
  positionXMaxChangeM: number;
  /** Maps to core `position_y_m`; maximum absolute change in meters. */
  positionYMaxChangeM: number;
  /** Maps to core `position_z_m`; maximum absolute change in meters. */
  positionZMaxChangeM: number;
  /** Maps to core `velocity_x_m_s`; maximum absolute change in m/s. */
  velocityXMaxChangeMPerS: number;
  /** Maps to core `velocity_y_m_s`; maximum absolute change in m/s. */
  velocityYMaxChangeMPerS: number;
  /** Maps to core `velocity_z_m_s`; maximum absolute change in m/s. */
  velocityZMaxChangeMPerS: number;
  /** Maps to core `clock_s`; maximum absolute change in seconds. */
  clockMaxChangeS: number;
  /** Maps to core `clock_rate_s_s`; maximum absolute change in s/s. */
  clockRateMaxChangeSPerS: number;
}

export interface Sp3StringWithRounding {
  text: string;
  report: Sp3RoundingReport;
}

export interface Sp3AccuracyRoundingReport {
  /** Maximum absolute change in decoded position standard deviation, meters. */
  positionSigmaXMaxChangeM: number;
  positionSigmaYMaxChangeM: number;
  positionSigmaZMaxChangeM: number;
  /** Maximum absolute change in decoded velocity standard deviation, m/s. */
  velocitySigmaXMaxChangeMPerS: number;
  velocitySigmaYMaxChangeMPerS: number;
  velocitySigmaZMaxChangeMPerS: number;
  /** Maximum absolute changes in decoded clock standard deviations. */
  clockSigmaMaxChangeM: number;
  clockRateSigmaMaxChangeMPerS: number;
}

export interface Sp3DetailedRoundingReport {
  recordValues: Sp3RoundingReport;
  accuracySigmas: Sp3AccuracyRoundingReport;
}

export interface Sp3StringWithAccuracyRounding {
  text: string;
  report: Sp3DetailedRoundingReport;
}

export type Sp3SampleInstant = {
  scale: "UTC" | "TAI" | "TT" | "TCG" | "TDB" | "TCB" | "GPST" | "GST" | "BDT" | "GLONASST" | "QZSST";
  representation:
    | { kind: "julianDate"; jdWhole: number; fraction: number }
    | { kind: "nanos"; nanos: string };
};

export interface PreciseSamplesErrorDetail {
  kind:
    | "EMPTY"
    | "SINGLE_SAMPLE_SATELLITE"
    | "NON_MONOTONIC_EPOCHS"
    | "MIXED_TIME_SCALES"
    | "EPOCH_NOT_REPRESENTABLE"
    | "NON_FINITE_SAMPLE"
    | "ACCURACY_SAMPLES_MISMATCH"
    | "INVALID_ACCURACY_VALUE"
    | "UNKNOWN";
  satellite: string | null;
  message: string;
}

export interface PreciseInterpolantArtifactErrorDetail {
  name: string;
  message: string;
  path?: string;
  reason?: string;
  version?: number;
  tag?: number;
  satelliteId?: string;
  expected?: string;
  found?: string;
  claimed?: string;
  declared?: string;
  available?: string;
  region?: string;
  offset?: string;
  len?: string;
}

export type ClockRelativity =
  | { kind: "notApplicable" }
  | { kind: "term"; seconds: number }
  | { kind: "unavailable" };

export interface Ut1Validated<T> { value: T; ut1Degraded: "beforeCoverage" | "afterCoverage" | null; }
export interface SelectedPositionClock { positionEcefM: [number, number, number]; clockS: number; groupDelayS: number | null; }
export interface SelectedPositionOptionalClock { positionEcefM: [number, number, number]; clockS: number | null; }
export interface Sp3PreciseEphemerisStateSample {
  sat: string;
  epoch: number;
  instant: Sp3SampleInstant;
  positionEcefM: [number, number, number];
  velocityEcefMS: [number, number, number];
  clockS?: number | null;
  clockRateSS?: number | null;
  clockEvent: boolean;
}

/** Further properties are ignored, and so is a misspelled optional one. */
export type Sp3PreciseEphemerisStateSampleInput = Omit<
  Sp3PreciseEphemerisStateSample,
  "epoch" | "instant" | "clockEvent"
> & { clockEvent?: boolean | null } & (
    | { epoch: number; instant?: Sp3SampleInstant | null }
    | { epoch?: number | null; instant: Sp3SampleInstant }
  );

export type Sp3AccuracyValue =
  | { kind: "known"; value: number }
  | { kind: "unknown" }
  | { kind: "tooLarge" }
  | { kind: "invalidBase" }
  | { kind: "overflow" };

export interface Sp3AccuracyCodeGroup {
  axisExponents: [number | undefined, number | undefined, number | undefined];
  clockExponent: number | undefined;
  positionVelocityBase: number | undefined;
  clockRateBase: number | undefined;
}

export interface Sp3RawRecordAccuracy {
  p: Sp3AccuracyCodeGroup | undefined;
  v: Sp3AccuracyCodeGroup | undefined;
}

export interface Sp3PositionClockAccuracy {
  positionSigmaM: [Sp3AccuracyValue, Sp3AccuracyValue, Sp3AccuracyValue];
  clockSigmaM: Sp3AccuracyValue;
  positionVarianceM2: [Sp3AccuracyValue, Sp3AccuracyValue, Sp3AccuracyValue];
  clockVarianceM2: Sp3AccuracyValue;
}

export interface Sp3VelocityAccuracy {
  velocitySigmaMS: [Sp3AccuracyValue, Sp3AccuracyValue, Sp3AccuracyValue];
  clockRateSigmaMS: Sp3AccuracyValue;
  velocityVarianceM2S2: [Sp3AccuracyValue, Sp3AccuracyValue, Sp3AccuracyValue];
  clockRateVarianceM2S2: Sp3AccuracyValue;
}

export interface Sp3RecordAccuracy {
  p: Sp3PositionClockAccuracy | undefined;
  v: Sp3VelocityAccuracy | undefined;
}

export type ExactSp3ValidationErrorDetail =
  | { kind: "parse"; value: string; debug: string }
  | { kind: "catalog"; value: string; debug: string }
  | { kind: "wrong_product_family"; actual: string }
  | { kind: "invalid_issue"; issue: string }
  | { kind: "unsupported_span_token"; token: string }
  | { kind: "unsupported_sample_token"; token: string }
  | { kind: "non_canonical_span_token"; token: string; canonical: string }
  | { kind: "non_canonical_sample_token"; token: string; canonical: string }
  | { kind: "invalid_expected_agency"; agency: string }
  | { kind: "agency_mismatch"; expected: string; actual: string }
  | { kind: "missing_eof" }
  | { kind: "malformed_eof_record"; lineNumber: string; recordLength: string }
  | { kind: "trailing_content_after_eof" }
  | { kind: "mandatory_header_record_count"; record: string; expected: string; actual: string }
  | { kind: "missing_declared_satellite_count" }
  | { kind: "declared_satellite_count_mismatch"; declared: string; tokens: string }
  | { kind: "duplicate_declared_satellite"; token: string; firstIndex: string; duplicateIndex: string }
  | { kind: "no_declared_satellites" }
  | {
      kind: "satellite_record_sequence_mismatch";
      record: string;
      epochIndex: string;
      expected: string[];
      actual: string[];
    }
  | { kind: "body_record_interleaving_mismatch"; epochIndex: string; expected: string[]; actual: string[] }
  | { kind: "non_finite_header_cadence" }
  | { kind: "non_positive_header_cadence"; actualS: string }
  | { kind: "unsupported_header_cadence"; actualS: string }
  | { kind: "cadence_mismatch"; requestedS: string; headerS: string }
  | { kind: "declared_epoch_count_mismatch"; declared: string; parsed: string }
  | { kind: "missing_declared_start" }
  | {
      kind: "declared_start_mismatch";
      requestedJ2000S: number;
      declaredJ2000S: number;
      requestedTick: string;
      declaredTick: string | null;
    }
  | { kind: "request_before_gps_epoch" }
  | { kind: "non_finite_header_start_metadata"; field: string }
  | { kind: "invalid_header_start_metadata"; field: string; actual: string }
  | { kind: "header_start_metadata_mismatch"; field: string; requested: string; actual: string }
  | { kind: "empty_epoch_grid" }
  | { kind: "first_epoch_mismatch"; requestedJ2000S: string; actualJ2000S: string }
  | { kind: "irregular_epoch_grid"; epochIndex: string; requestedS: string; actualS: string }
  | { kind: "span_not_multiple_of_cadence"; spanS: string; cadenceS: string }
  | { kind: "span_mismatch"; parsed: string; halfOpen: string; inclusive: string }
  | { kind: "format_version_mismatch"; requested: string; actual: string }
  | { kind: "unknown"; value: string; debug: string };

export type Sp3WriteErrorDetail =
  | { kind: "ACCURACY_NOT_REPRESENTABLE"; satellite: string; epochIndex: number; component: string; exponent: number | null; message: string }
  | { kind: "ACCURACY_RECORD_MISMATCH"; satellite: string; epochIndex: number; message: string }
  | { kind: "ACCURACY_BASIS_MISSING"; satellite: string; epochIndex: number; message: string }
  | { kind: "TEXT_NOT_COLUMN_SAFE"; field: string; value: string; message: string }
  | { kind: "TEXT_NOT_COLUMN_STABLE"; field: string; value: string; message: string }
  | { kind: "BLANK_DESCRIPTOR"; field: string; value: string; message: string }
  | { kind: "EMPTY_COMMENT"; index: number; value: string; message: string }
  | { kind: "TEXT_TOO_WIDE"; field: string; columns: number; value: string; message: string }
  | {
      kind: "INTEGER_TOO_WIDE";
      field: string;
      columns: number;
      value: string;
      valueNumber: number | null;
      message: string;
    }
  | { kind: "NON_FINITE"; field: string; message: string }
  | {
      kind: "NUMBER_TOO_WIDE";
      field: string;
      columns: number;
      decimals: number;
      value: number;
      message: string;
    }
  | {
      kind: "PRECISION_NOT_REPRESENTABLE";
      field: string;
      columns: number;
      decimals: number;
      value: number;
      message: string;
    }
  | {
      kind: "YEAR_NOT_REPRESENTABLE";
      epochIndex: number;
      year: string;
      yearNumber: number | null;
      message: string;
    }
  | {
      kind: "EPOCH_NOT_RESTATABLE";
      epochIndex: number;
      fieldSeconds: number;
      residualS: number | null;
      message: string;
    }
  | {
      kind: "EPOCH_TIME_SCALE_MISMATCH";
      epochIndex: number;
      epochScale: string;
      headerScale: string;
      message: string;
    }
  | { kind: "HEADER_TIME_SCALE_MISMATCH"; timeSystem: string; timeScale: string; message: string }
  | {
      kind: "EPOCH_COUNT_MISMATCH";
      declared: string;
      declaredNumber: number | null;
      epochs: number;
      message: string;
    }
  | { kind: "ACCURACY_CODE_COUNT_MISMATCH"; satellites: number; codes: number; message: string }
  | { kind: "DUPLICATE_SATELLITE"; satellite: string; message: string }
  | { kind: "SATELLITE_NOT_REPRESENTABLE"; system: string; prn: number; message: string }
  | {
      kind: "EPOCH_ARRAY_LENGTH_MISMATCH";
      field: string;
      epochs: number;
      entries: number;
      message: string;
    }
  | { kind: "UNDECLARED_SATELLITE_RECORD"; satellite: string; epochIndex: number; message: string }
  | { kind: "CONFLICTING_RECORDS"; satellite: string; epochIndex: number; message: string }
  | {
      kind: "VELOCITY_STATE_IN_POSITION_PRODUCT";
      field: string;
      satellite: string;
      epochIndex: number;
      message: string;
    }
  | {
      kind: "RECORD_VALUE_NON_FINITE";
      field: string;
      satellite: string;
      epochIndex: number;
      message: string;
    }
  | {
      kind: "RECORD_VALUE_TOO_WIDE";
      field: string;
      satellite: string;
      epochIndex: number;
      columns: number;
      decimals: number;
      columnValue: number;
      message: string;
    }
  | {
      kind: "RECORD_VALUE_NOT_REPRESENTABLE";
      field: string;
      satellite: string;
      epochIndex: number;
      columns: number;
      decimals: number;
      stored: number;
      columnValue: number;
      message: string;
    }
  | {
      kind: "RECORD_READS_AS_ABSENT";
      field: string;
      satellite: string;
      epochIndex: number;
      columnValue: number;
      message: string;
    }
  | {
      kind: "RECORD_FIELDS_DISAGREE";
      field: string;
      satellite: string;
      epochIndex: number;
      stored: number | null;
      native: number | null;
      message: string;
    }
  | { kind: "UNKNOWN"; message: string };
"#;

#[cfg(test)]
mod exact_sp3_validation_detail_mapping_tests {
    use super::*;
    use sidereon_core::data::{DataCatalogError, ProductType};

    #[test]
    fn every_current_variant_keeps_its_exact_public_payload() {
        use ExactSp3ValidationError as E;

        let parse_value = sidereon_core::Error::Parse("bad bytes".into());
        let parse_text = parse_value.to_string();
        let parse_debug = format!("{parse_value:?}");
        let catalog_value = DataCatalogError::UnknownCenter("bad".into());
        let catalog_text = catalog_value.to_string();
        let catalog_debug = format!("{catalog_value:?}");
        let cases = vec![
            (
                E::Parse(parse_value),
                serde_json::json!({"kind":"parse","value":parse_text,"debug":parse_debug}),
            ),
            (
                E::Catalog(catalog_value),
                serde_json::json!({"kind":"catalog","value":catalog_text,"debug":catalog_debug}),
            ),
            (
                E::WrongProductFamily {
                    actual: ProductType::Clk,
                },
                serde_json::json!({"kind":"wrong_product_family","actual":"clk"}),
            ),
            (
                E::InvalidIssue {
                    issue: "2460".into(),
                },
                serde_json::json!({"kind":"invalid_issue","issue":"2460"}),
            ),
            (
                E::UnsupportedSpanToken { token: "3D".into() },
                serde_json::json!({"kind":"unsupported_span_token","token":"3D"}),
            ),
            (
                E::UnsupportedSampleToken { token: "7S".into() },
                serde_json::json!({"kind":"unsupported_sample_token","token":"7S"}),
            ),
            (
                E::NonCanonicalSpanToken {
                    token: "24H".into(),
                    canonical: "1D".into(),
                },
                serde_json::json!({"kind":"non_canonical_span_token","token":"24H","canonical":"1D"}),
            ),
            (
                E::NonCanonicalSampleToken {
                    token: "60S".into(),
                    canonical: "1M".into(),
                },
                serde_json::json!({"kind":"non_canonical_sample_token","token":"60S","canonical":"1M"}),
            ),
            (
                E::InvalidExpectedAgency {
                    agency: "bad!".into(),
                },
                serde_json::json!({"kind":"invalid_expected_agency","agency":"bad!"}),
            ),
            (
                E::AgencyMismatch {
                    expected: "COD".into(),
                    actual: "GFZ".into(),
                },
                serde_json::json!({"kind":"agency_mismatch","expected":"COD","actual":"GFZ"}),
            ),
            (E::MissingEof, serde_json::json!({"kind":"missing_eof"})),
            (
                E::MalformedEofRecord {
                    line_number: usize::MAX,
                    record_length: 2048,
                },
                serde_json::json!({"kind":"malformed_eof_record","lineNumber":usize::MAX.to_string(),"recordLength":"2048"}),
            ),
            (
                E::TrailingContentAfterEof,
                serde_json::json!({"kind":"trailing_content_after_eof"}),
            ),
            (
                E::MandatoryHeaderRecordCount {
                    record: "%i",
                    expected: 2,
                    actual: 1,
                },
                serde_json::json!({"kind":"mandatory_header_record_count","record":"%i","expected":"2","actual":"1"}),
            ),
            (
                E::MissingDeclaredSatelliteCount,
                serde_json::json!({"kind":"missing_declared_satellite_count"}),
            ),
            (
                E::DeclaredSatelliteCountMismatch {
                    declared: usize::MAX,
                    tokens: 3,
                },
                serde_json::json!({"kind":"declared_satellite_count_mismatch","declared":usize::MAX.to_string(),"tokens":"3"}),
            ),
            (
                E::DuplicateDeclaredSatellite {
                    token: "G01".into(),
                    first_index: 0,
                    duplicate_index: usize::MAX,
                },
                serde_json::json!({"kind":"duplicate_declared_satellite","token":"G01","firstIndex":"0","duplicateIndex":usize::MAX.to_string()}),
            ),
            (
                E::NoDeclaredSatellites,
                serde_json::json!({"kind":"no_declared_satellites"}),
            ),
            (
                E::SatelliteRecordSequenceMismatch {
                    record: "P",
                    epoch_index: 4,
                    expected: vec!["G01".into()],
                    actual: vec!["G02".into()],
                },
                serde_json::json!({"kind":"satellite_record_sequence_mismatch","record":"P","epochIndex":"4","expected":["G01"],"actual":["G02"]}),
            ),
            (
                E::BodyRecordInterleavingMismatch {
                    epoch_index: 5,
                    expected: vec!["PG01".into(), "VG01".into()],
                    actual: vec!["VG01".into(), "PG01".into()],
                },
                serde_json::json!({"kind":"body_record_interleaving_mismatch","epochIndex":"5","expected":["PG01","VG01"],"actual":["VG01","PG01"]}),
            ),
            (
                E::NonFiniteHeaderCadence,
                serde_json::json!({"kind":"non_finite_header_cadence"}),
            ),
            (
                E::NonPositiveHeaderCadence {
                    actual_s: f64::NEG_INFINITY,
                },
                serde_json::json!({"kind":"non_positive_header_cadence","actualS":"-inf"}),
            ),
            (
                E::UnsupportedHeaderCadence { actual_s: 100000.0 },
                serde_json::json!({"kind":"unsupported_header_cadence","actualS":"100000"}),
            ),
            (
                E::CadenceMismatch {
                    requested_s: 300.0,
                    header_s: 600.0,
                },
                serde_json::json!({"kind":"cadence_mismatch","requestedS":"300","headerS":"600"}),
            ),
            (
                E::DeclaredEpochCountMismatch {
                    declared: u64::MAX,
                    parsed: usize::MAX,
                },
                serde_json::json!({"kind":"declared_epoch_count_mismatch","declared":u64::MAX.to_string(),"parsed":usize::MAX.to_string()}),
            ),
            (
                E::MissingDeclaredStart,
                serde_json::json!({"kind":"missing_declared_start"}),
            ),
            (
                E::DeclaredStartMismatch {
                    requested_j2000_s: 1.25,
                    declared_j2000_s: 1.5,
                    requested_tick: i128::MAX,
                    declared_tick: Some(i128::MIN),
                },
                serde_json::json!({"kind":"declared_start_mismatch","requestedJ2000S":1.25,"declaredJ2000S":1.5,"requestedTick":i128::MAX.to_string(),"declaredTick":i128::MIN.to_string()}),
            ),
            (
                E::RequestBeforeGpsEpoch,
                serde_json::json!({"kind":"request_before_gps_epoch"}),
            ),
            (
                E::NonFiniteHeaderStartMetadata { field: "mjd" },
                serde_json::json!({"kind":"non_finite_header_start_metadata","field":"mjd"}),
            ),
            (
                E::InvalidHeaderStartMetadata {
                    field: "seconds_of_week",
                    actual: f64::INFINITY,
                },
                serde_json::json!({"kind":"invalid_header_start_metadata","field":"seconds_of_week","actual":"inf"}),
            ),
            (
                E::HeaderStartMetadataMismatch {
                    field: "mjd",
                    requested: 60000.0,
                    actual: 60001.0,
                },
                serde_json::json!({"kind":"header_start_metadata_mismatch","field":"mjd","requested":"60000","actual":"60001"}),
            ),
            (
                E::EmptyEpochGrid,
                serde_json::json!({"kind":"empty_epoch_grid"}),
            ),
            (
                E::FirstEpochMismatch {
                    requested_j2000_s: 1.0,
                    actual_j2000_s: 2.0,
                },
                serde_json::json!({"kind":"first_epoch_mismatch","requestedJ2000S":"1","actualJ2000S":"2"}),
            ),
            (
                E::IrregularEpochGrid {
                    epoch_index: usize::MAX,
                    requested_s: 300.0,
                    actual_s: 299.99999999,
                },
                serde_json::json!({"kind":"irregular_epoch_grid","epochIndex":usize::MAX.to_string(),"requestedS":"300","actualS":"299.99999999"}),
            ),
            (
                E::SpanNotMultipleOfCadence {
                    span_s: u64::MAX,
                    cadence_s: 300,
                },
                serde_json::json!({"kind":"span_not_multiple_of_cadence","spanS":u64::MAX.to_string(),"cadenceS":"300"}),
            ),
            (
                E::SpanMismatch {
                    parsed: 20,
                    half_open: 21,
                    inclusive: 22,
                },
                serde_json::json!({"kind":"span_mismatch","parsed":"20","halfOpen":"21","inclusive":"22"}),
            ),
            (
                E::FormatVersionMismatch {
                    requested: "d".into(),
                    actual: "c".into(),
                },
                serde_json::json!({"kind":"format_version_mismatch","requested":"d","actual":"c"}),
            ),
        ];

        assert_eq!(cases.len(), 37);
        let mut kinds = std::collections::BTreeSet::new();
        for (error, expected) in cases {
            let actual = exact_sp3_validation_error_detail(&error);
            assert_eq!(actual, expected, "{error:?}");
            kinds.insert(actual["kind"].as_str().expect("kind string").to_owned());
        }
        assert_eq!(kinds.len(), 37);
    }
}

#[cfg(test)]
mod sp3_writer_detail_mapping_tests {
    use super::*;

    fn assert_complete_mapping(error: CoreSp3WriteError, mut expected: serde_json::Value) {
        expected
            .as_object_mut()
            .expect("expected mapping is an object")
            .insert("message".to_string(), serde_json::json!(error.to_string()));
        assert_eq!(
            serde_json::to_value(Sp3WriteErrorDetailJs::from_core(&error)).unwrap(),
            expected,
            "mapping for {error:?}"
        );
    }

    #[test]
    fn current_epoch_and_accuracy_variants_keep_typed_payloads() {
        let satellite = "G07".parse().expect("valid test satellite");
        for (error, expected) in [
            (
                CoreSp3WriteError::AccuracyNotRepresentable {
                    sat: satellite,
                    epoch_index: 5,
                    component: "position",
                    exponent: Some(12),
                },
                serde_json::json!({"kind":"ACCURACY_NOT_REPRESENTABLE","satellite":"G07","epochIndex":5,"component":"position","exponent":12,"message":CoreSp3WriteError::AccuracyNotRepresentable { sat: satellite, epoch_index: 5, component: "position", exponent: Some(12) }.to_string()}),
            ),
            (
                CoreSp3WriteError::AccuracyNotRepresentable {
                    sat: satellite,
                    epoch_index: 9,
                    component: "clock",
                    exponent: None,
                },
                serde_json::json!({"kind":"ACCURACY_NOT_REPRESENTABLE","satellite":"G07","epochIndex":9,"component":"clock","exponent":null,"message":CoreSp3WriteError::AccuracyNotRepresentable { sat: satellite, epoch_index: 9, component: "clock", exponent: None }.to_string()}),
            ),
            (
                CoreSp3WriteError::AccuracyRecordMismatch {
                    sat: satellite,
                    epoch_index: 6,
                },
                serde_json::json!({"kind":"ACCURACY_RECORD_MISMATCH","satellite":"G07","epochIndex":6,"message":CoreSp3WriteError::AccuracyRecordMismatch { sat: satellite, epoch_index: 6 }.to_string()}),
            ),
            (
                CoreSp3WriteError::AccuracyBasisMissing {
                    sat: satellite,
                    epoch_index: 8,
                },
                serde_json::json!({"kind":"ACCURACY_BASIS_MISSING","satellite":"G07","epochIndex":8,"message":CoreSp3WriteError::AccuracyBasisMissing { sat: satellite, epoch_index: 8 }.to_string()}),
            ),
        ] {
            assert_eq!(
                serde_json::to_value(Sp3WriteErrorDetailJs::from_core(&error)).unwrap(),
                expected
            );
        }
    }

    #[test]
    fn every_sp3_write_refusal_keeps_its_complete_public_payload() {
        use sidereon_core::astro::time::TimeScale;
        use sidereon_core::ephemeris::Sp3TimeSystem;

        let satellite = "G07".parse().expect("valid test satellite");
        let unrepresentable = GnssSatelliteId {
            system: sidereon_core::GnssSystem::Gps,
            prn: 100,
        };

        let cases = vec![
            (
                CoreSp3WriteError::TextNotColumnSafe {
                    field: "agency",
                    value: "A\nB".to_string(),
                },
                serde_json::json!({"kind":"TEXT_NOT_COLUMN_SAFE","field":"agency","value":"A\nB"}),
            ),
            (
                CoreSp3WriteError::TextNotColumnStable {
                    field: "orbit type",
                    value: " FIT ".to_string(),
                },
                serde_json::json!({"kind":"TEXT_NOT_COLUMN_STABLE","field":"orbit type","value":" FIT "}),
            ),
            (
                CoreSp3WriteError::BlankDescriptor {
                    field: "data used",
                    value: "".to_string(),
                },
                serde_json::json!({"kind":"BLANK_DESCRIPTOR","field":"data used","value":""}),
            ),
            (
                CoreSp3WriteError::EmptyComment {
                    index: 3,
                    value: "".to_string(),
                },
                serde_json::json!({"kind":"EMPTY_COMMENT","index":3,"value":""}),
            ),
            (
                CoreSp3WriteError::TextTooWide {
                    field: "agency",
                    columns: 4,
                    value: "ABCDE".to_string(),
                },
                serde_json::json!({"kind":"TEXT_TOO_WIDE","field":"agency","columns":4,"value":"ABCDE"}),
            ),
            (
                CoreSp3WriteError::IntegerTooWide {
                    field: "epoch count",
                    columns: 7,
                    value: 9_007_199_254_740_993,
                },
                serde_json::json!({"kind":"INTEGER_TOO_WIDE","field":"epoch count","columns":7,"value":"9007199254740993","valueNumber":null}),
            ),
            (
                CoreSp3WriteError::NonFinite { field: "interval" },
                serde_json::json!({"kind":"NON_FINITE","field":"interval"}),
            ),
            (
                CoreSp3WriteError::NumberTooWide {
                    field: "clock base",
                    columns: 10,
                    decimals: 7,
                    value: 12_345.25,
                },
                serde_json::json!({"kind":"NUMBER_TOO_WIDE","field":"clock base","columns":10,"decimals":7,"value":12345.25}),
            ),
            (
                CoreSp3WriteError::PrecisionNotRepresentable {
                    field: "position base",
                    columns: 10,
                    decimals: 7,
                    value: 1.25000001,
                },
                serde_json::json!({"kind":"PRECISION_NOT_REPRESENTABLE","field":"position base","columns":10,"decimals":7,"value":1.25000001}),
            ),
            (
                CoreSp3WriteError::AccuracyNotRepresentable {
                    sat: satellite,
                    epoch_index: 5,
                    component: "position",
                    exponent: Some(-12),
                },
                serde_json::json!({"kind":"ACCURACY_NOT_REPRESENTABLE","satellite":"G07","epochIndex":5,"component":"position","exponent":-12}),
            ),
            (
                CoreSp3WriteError::AccuracyRecordMismatch {
                    sat: satellite,
                    epoch_index: 6,
                },
                serde_json::json!({"kind":"ACCURACY_RECORD_MISMATCH","satellite":"G07","epochIndex":6}),
            ),
            (
                CoreSp3WriteError::AccuracyBasisMissing {
                    sat: satellite,
                    epoch_index: 8,
                },
                serde_json::json!({"kind":"ACCURACY_BASIS_MISSING","satellite":"G07","epochIndex":8}),
            ),
            (
                CoreSp3WriteError::YearNotRepresentable {
                    epoch_index: 9,
                    year: -12_345,
                },
                serde_json::json!({"kind":"YEAR_NOT_REPRESENTABLE","epochIndex":9,"year":"-12345","yearNumber":-12345.0}),
            ),
            (
                CoreSp3WriteError::EpochNotRestatable {
                    epoch_index: 10,
                    field_seconds: 59.125,
                    residual_s: 0.000_000_01,
                },
                serde_json::json!({"kind":"EPOCH_NOT_RESTATABLE","epochIndex":10,"fieldSeconds":59.125,"residualS":0.00000001}),
            ),
            (
                CoreSp3WriteError::EpochTimeScaleMismatch {
                    epoch_index: 11,
                    epoch_scale: TimeScale::Gpst,
                    header_scale: TimeScale::Utc,
                },
                serde_json::json!({"kind":"EPOCH_TIME_SCALE_MISMATCH","epochIndex":11,"epochScale":"GPST","headerScale":"UTC"}),
            ),
            (
                CoreSp3WriteError::HeaderTimeScaleMismatch {
                    time_system: Sp3TimeSystem::Galileo,
                    time_scale: TimeScale::Gpst,
                },
                serde_json::json!({"kind":"HEADER_TIME_SCALE_MISMATCH","timeSystem":"GAL","timeScale":"GPST"}),
            ),
            (
                CoreSp3WriteError::EpochCountMismatch {
                    declared: 9_007_199_254_740_993,
                    epochs: 12,
                },
                serde_json::json!({"kind":"EPOCH_COUNT_MISMATCH","declared":"9007199254740993","declaredNumber":null,"epochs":12}),
            ),
            (
                CoreSp3WriteError::AccuracyCodeCountMismatch {
                    satellites: 13,
                    codes: 12,
                },
                serde_json::json!({"kind":"ACCURACY_CODE_COUNT_MISMATCH","satellites":13,"codes":12}),
            ),
            (
                CoreSp3WriteError::DuplicateSatellite { sat: satellite },
                serde_json::json!({"kind":"DUPLICATE_SATELLITE","satellite":"G07"}),
            ),
            (
                CoreSp3WriteError::SatelliteNotRepresentable {
                    sat: unrepresentable,
                },
                serde_json::json!({"kind":"SATELLITE_NOT_REPRESENTABLE","system":"G","prn":100}),
            ),
            (
                CoreSp3WriteError::EpochArrayLengthMismatch {
                    field: "clocks",
                    epochs: 14,
                    entries: 13,
                },
                serde_json::json!({"kind":"EPOCH_ARRAY_LENGTH_MISMATCH","field":"clocks","epochs":14,"entries":13}),
            ),
            (
                CoreSp3WriteError::UndeclaredSatelliteRecord {
                    sat: satellite,
                    epoch_index: 15,
                },
                serde_json::json!({"kind":"UNDECLARED_SATELLITE_RECORD","satellite":"G07","epochIndex":15}),
            ),
            (
                CoreSp3WriteError::ConflictingRecords {
                    sat: satellite,
                    epoch_index: 16,
                },
                serde_json::json!({"kind":"CONFLICTING_RECORDS","satellite":"G07","epochIndex":16}),
            ),
            (
                CoreSp3WriteError::VelocityStateInPositionProduct {
                    field: "velocity x",
                    sat: satellite,
                    epoch_index: 17,
                },
                serde_json::json!({"kind":"VELOCITY_STATE_IN_POSITION_PRODUCT","field":"velocity x","satellite":"G07","epochIndex":17}),
            ),
            (
                CoreSp3WriteError::RecordValueNonFinite {
                    field: "clock",
                    sat: satellite,
                    epoch_index: 18,
                },
                serde_json::json!({"kind":"RECORD_VALUE_NON_FINITE","field":"clock","satellite":"G07","epochIndex":18}),
            ),
            (
                CoreSp3WriteError::RecordValueTooWide {
                    field: "position x",
                    sat: satellite,
                    epoch_index: 19,
                    columns: 14,
                    decimals: 6,
                    column_value: 123_456_789.25,
                },
                serde_json::json!({"kind":"RECORD_VALUE_TOO_WIDE","field":"position x","satellite":"G07","epochIndex":19,"columns":14,"decimals":6,"columnValue":123456789.25}),
            ),
            (
                CoreSp3WriteError::RecordValueNotRepresentable {
                    field: "clock",
                    sat: satellite,
                    epoch_index: 20,
                    columns: 14,
                    decimals: 6,
                    stored: 0.000_001_25,
                    column_value: 1.250_000_01,
                },
                serde_json::json!({"kind":"RECORD_VALUE_NOT_REPRESENTABLE","field":"clock","satellite":"G07","epochIndex":20,"columns":14,"decimals":6,"stored":0.00000125,"columnValue":1.25000001}),
            ),
            (
                CoreSp3WriteError::RecordReadsAsAbsent {
                    field: "clock",
                    sat: satellite,
                    epoch_index: 21,
                    column_value: 999_999.999_999,
                },
                serde_json::json!({"kind":"RECORD_READS_AS_ABSENT","field":"clock","satellite":"G07","epochIndex":21,"columnValue":999999.999999}),
            ),
            (
                CoreSp3WriteError::RecordFieldsDisagree {
                    field: "velocity y",
                    sat: satellite,
                    epoch_index: 22,
                    stored: Some(-0.0),
                    native: None,
                },
                serde_json::json!({"kind":"RECORD_FIELDS_DISAGREE","field":"velocity y","satellite":"G07","epochIndex":22,"stored":-0.0,"native":null}),
            ),
        ];

        assert_eq!(cases.len(), 29);
        for (error, expected) in cases {
            assert_complete_mapping(error, expected);
        }

        assert_complete_mapping(
            CoreSp3WriteError::EpochNotRestatable {
                epoch_index: 23,
                field_seconds: 0.0,
                residual_s: f64::NAN,
            },
            serde_json::json!({"kind":"EPOCH_NOT_RESTATABLE","epochIndex":23,"fieldSeconds":0.0,"residualS":null}),
        );
        assert_complete_mapping(
            CoreSp3WriteError::RecordFieldsDisagree {
                field: "clock rate",
                sat: satellite,
                epoch_index: 24,
                stored: None,
                native: Some(-2.5),
            },
            serde_json::json!({"kind":"RECORD_FIELDS_DISAGREE","field":"clock rate","satellite":"G07","epochIndex":24,"stored":null,"native":-2.5}),
        );
    }
}
