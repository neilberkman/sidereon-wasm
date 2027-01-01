//! Satellite maneuvers, clock jumps, and event-free fit arcs from
//! `sidereon::satellite_events`.

use std::str::FromStr;

use js_sys::{Float64Array, Reflect};
use serde::Serialize;
use sidereon::satellite_events::{
    self as core_se, BroadcastEventOptions as CoreBroadcastEventOptions,
    ClockJumpOptions as CoreClockJumpOptions, ClockSample as CoreClockSample,
    EventEvidence as CoreEventEvidence, EventFreeArc as CoreEventFreeArc,
    EventSize as CoreEventSize, FitTarget as CoreFitTarget, GapFitOptions as CoreGapFitOptions,
    PostEventSeed as CorePostEventSeed, SatelliteEvent as CoreSatelliteEvent,
    SatelliteEventError as CoreSatelliteEventError, SatelliteEventKind as CoreSatelliteEventKind,
    SatelliteEventReport as CoreSatelliteEventReport, SatelliteSelection as CoreSatelliteSelection,
    SatelliteTimeline as CoreSatelliteTimeline, Sp3OrbitEventOptions as CoreSp3OrbitEventOptions,
    UntestedInterval as CoreUntestedInterval, UntestedReason as CoreUntestedReason,
};
use sidereon_core::astro::time::ValidityMode;
use sidereon_core::ephemeris::{ContinuityOptionRejection, Sp3 as CoreSp3};
use sidereon_core::{GnssSatelliteId, GnssSystem as CoreGnssSystem};
use wasm_bindgen::{prelude::*, JsCast};

use crate::error::{
    engine_error, error_with_detail, index_arg, range_error, reject_unknown_keys, type_error,
};
use crate::frames::TimeScale;
use crate::gnss::GnssSystem;
use crate::orbit_determination::orbit_options_for_gap_fit;
use crate::rinex_nav::{map_nav_message, BroadcastEphemeris};
use crate::sp3::{residual_tolerance_from_js, ResidualTolerance, Sp3};

fn to_js<T: Serialize>(value: &T) -> Result<JsValue, JsValue> {
    value
        .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
        .map_err(|e| engine_error(format!("failed to serialize satellite-events result: {e}")))
}

fn parse_satellite(token: &str) -> Result<GnssSatelliteId, JsValue> {
    GnssSatelliteId::from_str(token)
        .map_err(|e| type_error(&format!("invalid satellite token {token:?}: {e}")))
}

/// What a satellite event is.
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SatelliteEventKind {
    /// Trajectory before and after does not belong to one ballistic arc.
    Maneuver,
    /// Clock before and after does not belong to one continuous series.
    ClockJump,
    /// Broadcast message marked the satellite unusable with no step established.
    Outage,
}

impl From<CoreSatelliteEventKind> for SatelliteEventKind {
    fn from(kind: CoreSatelliteEventKind) -> Self {
        match kind {
            CoreSatelliteEventKind::Maneuver => Self::Maneuver,
            CoreSatelliteEventKind::ClockJump => Self::ClockJump,
            CoreSatelliteEventKind::Outage => Self::Outage,
            _ => unreachable!("unknown SatelliteEventKind variant"),
        }
    }
}

impl From<SatelliteEventKind> for CoreSatelliteEventKind {
    fn from(kind: SatelliteEventKind) -> Self {
        match kind {
            SatelliteEventKind::Maneuver => Self::Maneuver,
            SatelliteEventKind::ClockJump => Self::ClockJump,
            SatelliteEventKind::Outage => Self::Outage,
        }
    }
}

fn parse_event_kind(value: JsValue) -> Result<CoreSatelliteEventKind, JsValue> {
    if let Some(code) = value.as_f64() {
        return match index_arg(code, "kind")? {
            0 => Ok(CoreSatelliteEventKind::Maneuver),
            1 => Ok(CoreSatelliteEventKind::ClockJump),
            2 => Ok(CoreSatelliteEventKind::Outage),
            other => Err(range_error(&format!(
                "invalid SatelliteEventKind enum value {other}"
            ))),
        };
    }
    if let Some(label) = value.as_string() {
        return match label.as_str() {
            "maneuver" | "Maneuver" => Ok(CoreSatelliteEventKind::Maneuver),
            "clockJump" | "clock_jump" | "ClockJump" => Ok(CoreSatelliteEventKind::ClockJump),
            "outage" | "Outage" => Ok(CoreSatelliteEventKind::Outage),
            other => Err(type_error(&format!(
                "invalid SatelliteEventKind {other:?}: expected \"maneuver\", \"clockJump\", or \"outage\""
            ))),
        };
    }
    Err(type_error(
        "kind must be a SatelliteEventKind enum value or string label",
    ))
}

/// Why a span of a series was not tested for an event.
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum UntestedReason {
    /// Too few samples for an arc fit or too few first differences for noise estimation.
    TooFewSamples,
    /// Gap exceeds the arc-fit maximum gap duration.
    GapTooLong,
    /// Orbit fit across the gap did not produce a result.
    FitFailed,
    /// Interval between consecutive clock samples exceeds the sampling gap factor.
    ClockGap,
    /// Two broadcast data sets lie too far apart to be compared at one epoch.
    BroadcastExtrapolation,
    /// An isolated defective broadcast data set was set aside.
    IsolatedDataSet,
    /// Span lies at an end of a position run where hold-out predictions extrapolate.
    RunEnd,
    /// The interpolation error of the orbit at this spacing is too large for the
    /// hold-out check: the tolerance is above `maximumM` of
    /// `Sp3OrbitResidualTolerance`. A residual above the tolerance is still an event.
    ToleranceAboveMaximum,
    /// The hold-out check has no orbit limits for the satellite.
    NoOrbitLimits,
}

impl From<CoreUntestedReason> for UntestedReason {
    fn from(reason: CoreUntestedReason) -> Self {
        match reason {
            CoreUntestedReason::TooFewSamples => Self::TooFewSamples,
            CoreUntestedReason::GapTooLong => Self::GapTooLong,
            CoreUntestedReason::FitFailed => Self::FitFailed,
            CoreUntestedReason::ClockGap => Self::ClockGap,
            CoreUntestedReason::BroadcastExtrapolation => Self::BroadcastExtrapolation,
            CoreUntestedReason::IsolatedDataSet => Self::IsolatedDataSet,
            CoreUntestedReason::RunEnd => Self::RunEnd,
            CoreUntestedReason::ToleranceAboveMaximum => Self::ToleranceAboveMaximum,
            CoreUntestedReason::NoOrbitLimits => Self::NoOrbitLimits,
            _ => unreachable!("unknown UntestedReason variant"),
        }
    }
}

/// What an event-free arc is wanted for.
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FitTarget {
    /// An orbit fit: arcs end at maneuvers and outages.
    Orbit,
    /// A clock fit: arcs end at clock jumps and outages.
    Clock,
    /// A joint fit: arcs end at every event.
    OrbitAndClock,
}

impl From<FitTarget> for CoreFitTarget {
    fn from(target: FitTarget) -> Self {
        match target {
            FitTarget::Orbit => Self::Orbit,
            FitTarget::Clock => Self::Clock,
            FitTarget::OrbitAndClock => Self::OrbitAndClock,
        }
    }
}

fn parse_fit_target(value: JsValue) -> Result<CoreFitTarget, JsValue> {
    if let Some(code) = value.as_f64() {
        return match index_arg(code, "target")? {
            0 => Ok(CoreFitTarget::Orbit),
            1 => Ok(CoreFitTarget::Clock),
            2 => Ok(CoreFitTarget::OrbitAndClock),
            other => Err(range_error(&format!(
                "invalid FitTarget enum value {other}"
            ))),
        };
    }
    if let Some(label) = value.as_string() {
        return match label.as_str() {
            "orbit" | "Orbit" => Ok(CoreFitTarget::Orbit),
            "clock" | "Clock" => Ok(CoreFitTarget::Clock),
            "orbitAndClock" | "orbit_and_clock" | "OrbitAndClock" => {
                Ok(CoreFitTarget::OrbitAndClock)
            }
            other => Err(type_error(&format!(
                "invalid FitTarget {other:?}: expected \"orbit\", \"clock\", or \"orbitAndClock\""
            ))),
        };
    }
    Err(type_error(
        "target must be a FitTarget enum value or string label",
    ))
}

// ── error mapping ───────────────────────────────────────────────────────────

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(tag = "kind")]
enum SatelliteEventErrorDetail {
    #[serde(rename = "NO_PRODUCTS", rename_all = "camelCase")]
    NoProducts { message: String },
    #[serde(rename = "EMPTY_SERIES", rename_all = "camelCase")]
    EmptySeries { message: String },
    #[serde(rename = "MIXED_TIME_SCALES", rename_all = "camelCase")]
    MixedTimeScales {
        first: &'static str,
        other: &'static str,
        message: String,
    },
    #[serde(rename = "INVALID_OPTION", rename_all = "camelCase")]
    InvalidOption {
        field: &'static str,
        reason: &'static str,
        message: String,
    },
    #[serde(rename = "INVALID_SAMPLE", rename_all = "camelCase")]
    InvalidSample {
        index: usize,
        reason: &'static str,
        message: String,
    },
    #[serde(rename = "CONTINUITY", rename_all = "camelCase")]
    Continuity {
        field: &'static str,
        value: f64,
        reason: &'static str,
        message: String,
    },
    #[serde(rename = "GAP_FIT_OPTIONS", rename_all = "camelCase")]
    GapFitOptions {
        cause: serde_json::Value,
        message: String,
    },
    #[serde(rename = "EVENT_NOT_ENDED", rename_all = "camelCase")]
    EventNotEnded { satellite: String, message: String },
    #[serde(rename = "NO_POST_EVENT_EPHEMERIS", rename_all = "camelCase")]
    NoPostEventEphemeris { satellite: String, message: String },
    #[serde(rename = "SEED_EPOCH_OUTSIDE_EPHEMERIS", rename_all = "camelCase")]
    SeedEpochOutsideEphemeris {
        epoch_j2000_s: f64,
        distance_s: f64,
        limit_s: f64,
        message: String,
    },
    #[serde(rename = "UNSUPPORTED_SYSTEM", rename_all = "camelCase")]
    UnsupportedSystem {
        system: &'static str,
        message: String,
    },
    #[serde(rename = "SEED_STATE_UNAVAILABLE", rename_all = "camelCase")]
    SeedStateUnavailable { satellite: String, message: String },
    #[serde(rename = "INVALID_EVENT", rename_all = "camelCase")]
    InvalidEvent {
        satellite: String,
        reason: &'static str,
        message: String,
    },
    #[serde(rename = "INVALID_TIMELINE", rename_all = "camelCase")]
    InvalidTimeline {
        satellite: String,
        reason: &'static str,
        message: String,
    },
    #[serde(rename = "NUMERIC_OVERFLOW", rename_all = "camelCase")]
    NumericOverflow {
        satellite: String,
        quantity: &'static str,
        message: String,
    },
    #[serde(rename = "UNKNOWN", rename_all = "camelCase")]
    Unknown { message: String },
}

fn satellite_event_error_detail(error: &CoreSatelliteEventError) -> SatelliteEventErrorDetail {
    let message = error.to_string();
    match error {
        CoreSatelliteEventError::NoProducts => SatelliteEventErrorDetail::NoProducts { message },
        CoreSatelliteEventError::EmptySeries => SatelliteEventErrorDetail::EmptySeries { message },
        CoreSatelliteEventError::MixedTimeScales { first, other } => {
            SatelliteEventErrorDetail::MixedTimeScales {
                first: first.abbrev(),
                other: other.abbrev(),
                message,
            }
        }
        CoreSatelliteEventError::InvalidOption { field, reason } => {
            SatelliteEventErrorDetail::InvalidOption {
                field,
                reason,
                message,
            }
        }
        CoreSatelliteEventError::InvalidSample { index, reason } => {
            SatelliteEventErrorDetail::InvalidSample {
                index: *index,
                reason,
                message,
            }
        }
        CoreSatelliteEventError::Continuity(err) => {
            let reason = match err.reason {
                ContinuityOptionRejection::NotFinite => "notFinite",
                ContinuityOptionRejection::Negative => "negative",
                _ => "unknown",
            };
            SatelliteEventErrorDetail::Continuity {
                field: err.field,
                value: err.value,
                reason,
                message,
            }
        }
        CoreSatelliteEventError::GapFitOptions(refusal) => {
            SatelliteEventErrorDetail::GapFitOptions {
                cause: crate::orbit_fit_error::options_detail(refusal),
                message,
            }
        }
        CoreSatelliteEventError::EventNotEnded { satellite } => {
            SatelliteEventErrorDetail::EventNotEnded {
                satellite: satellite.to_string(),
                message,
            }
        }
        CoreSatelliteEventError::NoPostEventEphemeris { satellite } => {
            SatelliteEventErrorDetail::NoPostEventEphemeris {
                satellite: satellite.to_string(),
                message,
            }
        }
        CoreSatelliteEventError::SeedEpochOutsideEphemeris {
            epoch_j2000_s,
            distance_s,
            limit_s,
        } => SatelliteEventErrorDetail::SeedEpochOutsideEphemeris {
            epoch_j2000_s: *epoch_j2000_s,
            distance_s: *distance_s,
            limit_s: *limit_s,
            message,
        },
        CoreSatelliteEventError::UnsupportedSystem(system) => {
            SatelliteEventErrorDetail::UnsupportedSystem {
                system: system.as_str(),
                message,
            }
        }
        CoreSatelliteEventError::SeedStateUnavailable { satellite } => {
            SatelliteEventErrorDetail::SeedStateUnavailable {
                satellite: satellite.to_string(),
                message,
            }
        }
        CoreSatelliteEventError::InvalidEvent { satellite, reason } => {
            SatelliteEventErrorDetail::InvalidEvent {
                satellite: satellite.to_string(),
                reason,
                message,
            }
        }
        CoreSatelliteEventError::InvalidTimeline { satellite, reason } => {
            SatelliteEventErrorDetail::InvalidTimeline {
                satellite: satellite.to_string(),
                reason,
                message,
            }
        }
        CoreSatelliteEventError::NumericOverflow {
            satellite,
            quantity,
        } => SatelliteEventErrorDetail::NumericOverflow {
            satellite: satellite.to_string(),
            quantity,
            message,
        },
        _ => SatelliteEventErrorDetail::Unknown { message },
    }
}

fn satellite_event_error(error: CoreSatelliteEventError) -> JsValue {
    let message = error.to_string();
    let detail = satellite_event_error_detail(&error);
    error_with_detail("SatelliteEventError", &message, &detail)
}

// ── option and sample parsing ───────────────────────────────────────────────

fn get_prop(object: &JsValue, key: &str) -> Result<JsValue, JsValue> {
    Reflect::get(object, &JsValue::from_str(key))
}

fn parse_system_value(value: JsValue) -> Result<CoreGnssSystem, JsValue> {
    if let Some(code) = value.as_f64() {
        let sys: GnssSystem = crate::gnss_attitude::parse_system(code)?;
        return Ok(sys.into());
    }
    if let Some(label) = value.as_string() {
        return match label.trim().to_ascii_lowercase().as_str() {
            "g" | "gps" => Ok(CoreGnssSystem::Gps),
            "r" | "glo" | "glonass" => Ok(CoreGnssSystem::Glonass),
            "e" | "gal" | "galileo" => Ok(CoreGnssSystem::Galileo),
            "c" | "bds" | "beidou" => Ok(CoreGnssSystem::BeiDou),
            "j" | "qzs" | "qzss" => Ok(CoreGnssSystem::Qzss),
            "i" | "irn" | "irnss" | "navic" => Ok(CoreGnssSystem::Navic),
            "s" | "sbs" | "sbas" => Ok(CoreGnssSystem::Sbas),
            other => Err(type_error(&format!(
                "invalid GNSS system {other:?}: expected a GnssSystem value or constellation name"
            ))),
        };
    }
    Err(type_error(
        "system must be a GnssSystem enum value or constellation label",
    ))
}

fn parse_satellite_array(value: JsValue, field: &str) -> Result<Vec<GnssSatelliteId>, JsValue> {
    if !crate::decode::is_array(&value)? {
        return Err(type_error(&format!(
            "{field} must be an array of satellite IDs"
        )));
    }
    let array = crate::decode::array_from(&value)?;
    if array.length() == 0 {
        return Err(type_error(&format!(
            "{field} must not be empty; state \"all\" or leave the selection out for all satellites"
        )));
    }
    let mut out = Vec::with_capacity(array.length() as usize);
    for i in 0..array.length() {
        let item = array.get(i);
        let token = item
            .as_string()
            .ok_or_else(|| type_error(&format!("{field}[{i}] must be a satellite ID string")))?;
        out.push(parse_satellite(&token)?);
    }
    Ok(out)
}

fn parse_satellite_selection(value: JsValue) -> Result<CoreSatelliteSelection, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(CoreSatelliteSelection::All);
    }
    if let Some(label) = value.as_string() {
        return match label.as_str() {
            "all" | "All" => Ok(CoreSatelliteSelection::All),
            other => Err(type_error(&format!(
                "invalid satellites selection {other:?}: expected \"all\", a satellite ID array, or a selection object"
            ))),
        };
    }
    if crate::decode::is_array(&value)? {
        return Ok(CoreSatelliteSelection::Satellites(parse_satellite_array(
            value,
            "satellites",
        )?));
    }
    if !value.is_object() {
        return Err(type_error(
            "satellites must be \"all\", a satellite ID array, or a selection object",
        ));
    }
    let kind_val = get_prop(&value, "kind")?;
    let kind = kind_val.as_string().ok_or_else(|| {
        type_error("satellites.kind must be \"all\", \"system\", or \"satellites\"")
    })?;
    match kind.as_str() {
        "all" => {
            reject_unknown_keys(&value, "SatelliteSelection", &["kind"])?;
            Ok(CoreSatelliteSelection::All)
        }
        "system" => {
            reject_unknown_keys(&value, "SatelliteSelection", &["kind", "system"])?;
            let system = parse_system_value(get_prop(&value, "system")?)?;
            Ok(CoreSatelliteSelection::System(system))
        }
        "satellites" => {
            reject_unknown_keys(&value, "SatelliteSelection", &["kind", "satellites"])?;
            let list =
                parse_satellite_array(get_prop(&value, "satellites")?, "satellites.satellites")?;
            Ok(CoreSatelliteSelection::Satellites(list))
        }
        other => Err(type_error(&format!(
            "invalid satellites.kind {other:?}: expected \"all\", \"system\", or \"satellites\""
        ))),
    }
}

fn parse_opt_f64(obj: &JsValue, key: &str) -> Result<Option<f64>, JsValue> {
    let val = get_prop(obj, key)?;
    if val.is_null_or_undefined() {
        return Ok(None);
    }
    val.as_f64()
        .map(Some)
        .ok_or_else(|| type_error(&format!("{key} must be a number")))
}

fn parse_opt_usize_option(
    obj: &JsValue,
    js_key: &str,
    core_field: &'static str,
) -> Result<Option<usize>, JsValue> {
    let val = get_prop(obj, js_key)?;
    if val.is_null_or_undefined() {
        return Ok(None);
    }
    let num = val
        .as_f64()
        .ok_or_else(|| type_error(&format!("{js_key} must be a number")))?;
    if !num.is_finite() || num.fract() != 0.0 || num < 0.0 || num > u32::MAX as f64 {
        return Err(satellite_event_error(
            CoreSatelliteEventError::InvalidOption {
                field: core_field,
                reason: "not a non-negative integer",
            },
        ));
    }
    Ok(Some(num as usize))
}

fn parse_gap_fit_options(value: JsValue) -> Result<CoreGapFitOptions, JsValue> {
    if !value.is_object() || value.is_null() {
        return Err(type_error("gapFit must be an object or null"));
    }
    reject_unknown_keys(
        &value,
        "GapFitOptions",
        &[
            "sideS",
            "minSideSamples",
            "maxGapS",
            "boundM",
            "fit",
            "validity",
        ],
    )?;
    let mut out = CoreGapFitOptions::default();
    if let Some(v) = parse_opt_f64(&value, "sideS")? {
        out.side_s = v;
    }
    if let Some(v) = parse_opt_usize_option(&value, "minSideSamples", "gap_fit.min_side_samples")? {
        out.min_side_samples = v;
    }
    if let Some(v) = parse_opt_f64(&value, "maxGapS")? {
        out.max_gap_s = v;
    }
    if let Some(v) = parse_opt_f64(&value, "boundM")? {
        out.bound_m = v;
    }
    let fit_val = get_prop(&value, "fit")?;
    if !fit_val.is_undefined() && !fit_val.is_null() {
        out.fit = orbit_options_for_gap_fit(fit_val)?;
    }
    let validity_val = get_prop(&value, "validity")?;
    if !validity_val.is_null_or_undefined() {
        let label = validity_val
            .as_string()
            .ok_or_else(|| type_error("gapFit.validity must be \"strict\" or \"permissive\""))?;
        out.validity = match label.as_str() {
            "strict" => ValidityMode::Strict,
            "permissive" => ValidityMode::Permissive,
            other => {
                return Err(type_error(&format!(
                    "invalid gapFit.validity {other:?}: expected \"strict\" or \"permissive\""
                )));
            }
        };
    }
    Ok(out)
}

fn parse_sp3_orbit_options(options: JsValue) -> Result<CoreSp3OrbitEventOptions, JsValue> {
    if options.is_undefined() || options.is_null() {
        return Ok(CoreSp3OrbitEventOptions::default());
    }
    reject_unknown_keys(
        &options,
        "Sp3OrbitEventOptions",
        &[
            "satellites",
            "productDisagreementBoundM",
            "holdOutToleranceM",
            "orbitResidualTolerance",
            "gapFit",
        ],
    )?;
    let mut out = CoreSp3OrbitEventOptions::default();
    let sats_val = get_prop(&options, "satellites")?;
    if !sats_val.is_undefined() {
        out.satellites = parse_satellite_selection(sats_val)?;
    }
    let prod_val = get_prop(&options, "productDisagreementBoundM")?;
    if prod_val.is_null() {
        out.product_disagreement_bound_m = None;
    } else if !prod_val.is_undefined() {
        let v = prod_val
            .as_f64()
            .ok_or_else(|| type_error("productDisagreementBoundM must be a number or null"))?;
        out.product_disagreement_bound_m = Some(v);
    }
    let hold_val = get_prop(&options, "holdOutToleranceM")?;
    let orbit_val = get_prop(&options, "orbitResidualTolerance")?;
    if let Some(stated) = residual_tolerance_from_js("holdOutToleranceM", "", &hold_val, orbit_val)?
    {
        (out.hold_out_tolerance_m, out.orbit_residual_tolerance) = match stated {
            Some(ResidualTolerance::Flat(tolerance_m)) => (Some(tolerance_m), None),
            Some(ResidualTolerance::Orbit(tolerance)) => (None, Some(tolerance)),
            None => (None, None),
        };
    }
    let gap_val = get_prop(&options, "gapFit")?;
    if gap_val.is_null() {
        out.gap_fit = None;
    } else if !gap_val.is_undefined() {
        out.gap_fit = Some(parse_gap_fit_options(gap_val)?);
    }
    Ok(out)
}

fn parse_clock_jump_options(options: JsValue) -> Result<CoreClockJumpOptions, JsValue> {
    if options.is_undefined() || options.is_null() {
        return Ok(CoreClockJumpOptions::default());
    }
    reject_unknown_keys(
        &options,
        "ClockJumpOptions",
        &[
            "satellites",
            "thresholdSigmas",
            "minStepS",
            "minDifferences",
            "gapFactor",
        ],
    )?;
    let mut out = CoreClockJumpOptions::default();
    let sats_val = get_prop(&options, "satellites")?;
    if !sats_val.is_undefined() {
        out.satellites = parse_satellite_selection(sats_val)?;
    }
    if let Some(v) = parse_opt_f64(&options, "thresholdSigmas")? {
        out.threshold_sigmas = v;
    }
    if let Some(v) = parse_opt_f64(&options, "minStepS")? {
        out.min_step_s = v;
    }
    if let Some(v) = parse_opt_usize_option(&options, "minDifferences", "min_differences")? {
        out.min_differences = v;
    }
    if let Some(v) = parse_opt_f64(&options, "gapFactor")? {
        out.gap_factor = v;
    }
    Ok(out)
}

fn parse_broadcast_options(options: JsValue) -> Result<CoreBroadcastEventOptions, JsValue> {
    if options.is_undefined() || options.is_null() {
        return Ok(CoreBroadcastEventOptions::default());
    }
    reject_unknown_keys(
        &options,
        "BroadcastEventOptions",
        &[
            "satellites",
            "orbitStepBoundM",
            "clockStepBoundS",
            "maxExtrapolationS",
        ],
    )?;
    let mut out = CoreBroadcastEventOptions::default();
    let sats_val = get_prop(&options, "satellites")?;
    if !sats_val.is_undefined() {
        out.satellites = parse_satellite_selection(sats_val)?;
    }
    if let Some(v) = parse_opt_f64(&options, "orbitStepBoundM")? {
        out.orbit_step_bound_m = v;
    }
    if let Some(v) = parse_opt_f64(&options, "clockStepBoundS")? {
        out.clock_step_bound_s = v;
    }
    if let Some(v) = parse_opt_f64(&options, "maxExtrapolationS")? {
        out.max_extrapolation_s = v;
    }
    Ok(out)
}

pub(crate) fn read_f64_series(value: JsValue, field: &str) -> Result<Vec<f64>, JsValue> {
    if let Some(typed) = value.dyn_ref::<Float64Array>() {
        return crate::decode::numbers(typed);
    }
    if crate::decode::is_array(&value)? {
        let array = crate::decode::array_from(&value)?;
        let mut out = Vec::with_capacity(array.length() as usize);
        for i in 0..array.length() {
            let v = array
                .get(i)
                .as_f64()
                .ok_or_else(|| type_error(&format!("{field}[{i}] must be a number")))?;
            out.push(v);
        }
        return Ok(out);
    }
    Err(type_error(&format!(
        "{field} must be a Float64Array or number array"
    )))
}

fn parse_clock_samples(samples: JsValue) -> Result<Vec<CoreClockSample>, JsValue> {
    if crate::decode::is_array(&samples)? {
        let array = crate::decode::array_from(&samples)?;
        let mut out = Vec::with_capacity(array.length() as usize);
        for i in 0..array.length() {
            let item = array.get(i);
            if !item.is_object() || item.is_null() {
                return Err(type_error(&format!(
                    "samples[{i}] must be a ClockSample or object with epochJ2000S and clockS"
                )));
            }
            reject_unknown_keys(&item, "ClockSample", &["epochJ2000S", "clockS"])?;
            let epoch = get_prop(&item, "epochJ2000S")?
                .as_f64()
                .ok_or_else(|| type_error(&format!("samples[{i}].epochJ2000S must be a number")))?;
            let clock = get_prop(&item, "clockS")?
                .as_f64()
                .ok_or_else(|| type_error(&format!("samples[{i}].clockS must be a number")))?;
            out.push(CoreClockSample::new(epoch, clock));
        }
        return Ok(out);
    }
    if samples.is_object() && !samples.is_null() {
        reject_unknown_keys(&samples, "ClockSampleSeries", &["epochsJ2000S", "clocksS"])?;
        let epochs = read_f64_series(get_prop(&samples, "epochsJ2000S")?, "epochsJ2000S")?;
        let clocks = read_f64_series(get_prop(&samples, "clocksS")?, "clocksS")?;
        if epochs.len() != clocks.len() {
            return Err(type_error(&format!(
                "epochsJ2000S length ({}) must match clocksS length ({})",
                epochs.len(),
                clocks.len()
            )));
        }
        let mut out = Vec::with_capacity(epochs.len());
        for (epoch, clock) in epochs.into_iter().zip(clocks) {
            out.push(CoreClockSample::new(epoch, clock));
        }
        return Ok(out);
    }
    Err(type_error(
        "samples must be an array of ClockSample values or { epochsJ2000S, clocksS }",
    ))
}

// ── serialized output mirrors ───────────────────────────────────────────────

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum EventEvidenceJs {
    #[serde(rename_all = "camelCase")]
    Sp3ManeuverFlag { records: usize },
    #[serde(rename_all = "camelCase")]
    Sp3ClockEventFlag { records: usize },
    #[serde(rename_all = "camelCase")]
    ProductDisagreement { separation_m: f64, bound_m: f64 },
    #[serde(rename_all = "camelCase")]
    HoldOutResidual { residual_m: f64, tolerance_m: f64 },
    #[serde(rename_all = "camelCase")]
    ArcFitResidual {
        #[serde(rename = "rms3dM")]
        rms_3d_m: f64,
        bound_m: f64,
        samples: usize,
    },
    #[serde(rename_all = "camelCase")]
    BroadcastHealth { health: u32, records: usize },
    #[serde(rename_all = "camelCase")]
    BroadcastUpload { toe_offset_s: f64 },
    #[serde(rename_all = "camelCase")]
    BroadcastOrbitStep {
        separation_m: f64,
        bound_m: f64,
        semi_major_axis_step_m: f64,
        #[serde(rename = "alongTrackDeltaVMS")]
        along_track_delta_v_m_s: f64,
    },
    #[serde(rename_all = "camelCase")]
    BroadcastClockStep { step_s: f64, bound_s: f64 },
    #[serde(rename_all = "camelCase")]
    ClockSeriesStep {
        step_s: f64,
        noise_s: f64,
        threshold_sigmas: f64,
    },
}

impl From<CoreEventEvidence> for EventEvidenceJs {
    fn from(evidence: CoreEventEvidence) -> Self {
        match evidence {
            CoreEventEvidence::Sp3ManeuverFlag { records } => Self::Sp3ManeuverFlag { records },
            CoreEventEvidence::Sp3ClockEventFlag { records } => Self::Sp3ClockEventFlag { records },
            CoreEventEvidence::ProductDisagreement {
                separation_m,
                bound_m,
            } => Self::ProductDisagreement {
                separation_m,
                bound_m,
            },
            CoreEventEvidence::HoldOutResidual {
                residual_m,
                tolerance_m,
            } => Self::HoldOutResidual {
                residual_m,
                tolerance_m,
            },
            CoreEventEvidence::ArcFitResidual {
                rms_3d_m,
                bound_m,
                samples,
            } => Self::ArcFitResidual {
                rms_3d_m,
                bound_m,
                samples,
            },
            CoreEventEvidence::BroadcastHealth { health, records } => {
                Self::BroadcastHealth { health, records }
            }
            CoreEventEvidence::BroadcastUpload { toe_offset_s } => {
                Self::BroadcastUpload { toe_offset_s }
            }
            CoreEventEvidence::BroadcastOrbitStep {
                separation_m,
                bound_m,
                semi_major_axis_step_m,
                along_track_delta_v_m_s,
            } => Self::BroadcastOrbitStep {
                separation_m,
                bound_m,
                semi_major_axis_step_m,
                along_track_delta_v_m_s,
            },
            CoreEventEvidence::BroadcastClockStep { step_s, bound_s } => {
                Self::BroadcastClockStep { step_s, bound_s }
            }
            CoreEventEvidence::ClockSeriesStep {
                step_s,
                noise_s,
                threshold_sigmas,
            } => Self::ClockSeriesStep {
                step_s,
                noise_s,
                threshold_sigmas,
            },
            _ => unreachable!("unknown EventEvidence variant"),
        }
    }
}

#[derive(Serialize)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
enum EventSizeJs {
    PositionM(f64),
    #[serde(rename = "alongTrackDeltaVMS")]
    AlongTrackDeltaVMS(f64),
    ClockS(f64),
}

impl From<CoreEventSize> for EventSizeJs {
    fn from(size: CoreEventSize) -> Self {
        match size {
            CoreEventSize::PositionM(v) => Self::PositionM(v),
            CoreEventSize::AlongTrackDeltaVMS(v) => Self::AlongTrackDeltaVMS(v),
            CoreEventSize::ClockS(v) => Self::ClockS(v),
            _ => unreachable!("unknown EventSize variant"),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct UntestedIntervalJs {
    start_j2000_s: f64,
    end_j2000_s: f64,
    reason: u32,
}

impl From<CoreUntestedInterval> for UntestedIntervalJs {
    fn from(span: CoreUntestedInterval) -> Self {
        let reason: UntestedReason = span.reason.into();
        Self {
            start_j2000_s: span.start_j2000_s,
            end_j2000_s: span.end_j2000_s,
            reason: reason as u32,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct EventFreeArcJs {
    satellite: String,
    start_j2000_s: f64,
    end_j2000_s: f64,
    duration_s: f64,
}

impl From<CoreEventFreeArc> for EventFreeArcJs {
    fn from(arc: CoreEventFreeArc) -> Self {
        Self {
            satellite: arc.satellite.to_string(),
            start_j2000_s: arc.start_j2000_s,
            end_j2000_s: arc.end_j2000_s,
            duration_s: arc.duration_s(),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct BroadcastIssueJs {
    message: u32,
    issue: u32,
}

// ── exported handles ────────────────────────────────────────────────────────

/// One sample of a satellite clock series.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq)]
pub struct ClockSample {
    inner: CoreClockSample,
}

#[wasm_bindgen]
impl ClockSample {
    /// Construct a clock sample from its J2000 epoch (seconds) and clock offset (seconds).
    #[wasm_bindgen(constructor)]
    pub fn new(epoch_j2000_s: f64, clock_s: f64) -> Self {
        Self {
            inner: CoreClockSample::new(epoch_j2000_s, clock_s),
        }
    }

    /// Epoch, seconds since J2000.
    #[wasm_bindgen(getter, js_name = epochJ2000S)]
    pub fn epoch_j2000_s(&self) -> f64 {
        self.inner.epoch_j2000_s
    }

    /// Clock offset, seconds.
    #[wasm_bindgen(getter, js_name = clockS)]
    pub fn clock_s(&self) -> f64 {
        self.inner.clock_s
    }

    /// Value equality comparison.
    pub fn equals(&self, other: &ClockSample) -> bool {
        self.inner == other.inner
    }
}

/// One event of one satellite.
#[wasm_bindgen]
#[derive(Clone, PartialEq)]
pub struct SatelliteEvent {
    inner: CoreSatelliteEvent,
}

#[wasm_bindgen]
impl SatelliteEvent {
    /// Satellite identifier, e.g. `"G03"`.
    #[wasm_bindgen(getter)]
    pub fn satellite(&self) -> String {
        self.inner.satellite.to_string()
    }

    /// Event classification (`Maneuver`, `ClockJump`, or `Outage`).
    #[wasm_bindgen(getter)]
    pub fn kind(&self) -> SatelliteEventKind {
        self.inner.kind.into()
    }

    /// Last epoch known to precede the event, seconds since J2000.
    #[wasm_bindgen(getter, js_name = startJ2000S)]
    pub fn start_j2000_s(&self) -> f64 {
        self.inner.start_j2000_s
    }

    /// First epoch known to follow the event, seconds since J2000, or
    /// `undefined` when the data ends before the event does.
    #[wasm_bindgen(getter, js_name = endJ2000S)]
    pub fn end_j2000_s(&self) -> Option<f64> {
        self.inner.end_j2000_s
    }

    /// Evidence supporting the event, in the order it was found.
    #[wasm_bindgen(getter, unchecked_return_type = "EventEvidence[]")]
    pub fn evidence(&self) -> Result<JsValue, JsValue> {
        let items: Vec<EventEvidenceJs> = self
            .inner
            .evidence
            .iter()
            .copied()
            .map(Into::into)
            .collect();
        to_js(&items)
    }

    /// Size of the event from its strongest evidence, or `null` when its
    /// evidence measured none.
    #[wasm_bindgen(getter, unchecked_return_type = "EventSize | null")]
    pub fn size(&self) -> Result<JsValue, JsValue> {
        let size = self.inner.size().map(EventSizeJs::from);
        to_js(&size)
    }

    /// Value equality comparison.
    pub fn equals(&self, other: &SatelliteEvent) -> bool {
        self.inner == other.inner
    }
}

/// Events and untested spans of one satellite over the examined data.
#[wasm_bindgen]
#[derive(Clone, PartialEq)]
pub struct SatelliteTimeline {
    inner: CoreSatelliteTimeline,
}

#[wasm_bindgen]
impl SatelliteTimeline {
    /// Satellite identifier, e.g. `"G03"`.
    #[wasm_bindgen(getter)]
    pub fn satellite(&self) -> String {
        self.inner.satellite.to_string()
    }

    /// First epoch of the examined data, seconds since J2000.
    #[wasm_bindgen(getter, js_name = firstJ2000S)]
    pub fn first_j2000_s(&self) -> f64 {
        self.inner.first_j2000_s
    }

    /// Last epoch of the examined data, seconds since J2000.
    #[wasm_bindgen(getter, js_name = lastJ2000S)]
    pub fn last_j2000_s(&self) -> f64 {
        self.inner.last_j2000_s
    }

    /// Events in order of their start.
    #[wasm_bindgen(getter)]
    pub fn events(&self) -> Vec<SatelliteEvent> {
        self.inner
            .events
            .iter()
            .cloned()
            .map(|inner| SatelliteEvent { inner })
            .collect()
    }

    /// Spans a detector could not examine, in order of their start.
    #[wasm_bindgen(getter, unchecked_return_type = "UntestedInterval[]")]
    pub fn untested(&self) -> Result<JsValue, JsValue> {
        let items: Vec<UntestedIntervalJs> = self
            .inner
            .untested
            .iter()
            .copied()
            .map(Into::into)
            .collect();
        to_js(&items)
    }

    /// Events of one kind, in order.
    #[wasm_bindgen(js_name = eventsOf)]
    pub fn events_of(
        &self,
        #[wasm_bindgen(unchecked_param_type = "SatelliteEventKindInput")] kind: JsValue,
    ) -> Result<Vec<SatelliteEvent>, JsValue> {
        let kind = parse_event_kind(kind)?;
        Ok(self
            .inner
            .events_of(kind)
            .cloned()
            .map(|inner| SatelliteEvent { inner })
            .collect())
    }

    /// Length of event-free data after the event at `index`, seconds, or
    /// `undefined` when out of bounds or the event has no end.
    #[wasm_bindgen(js_name = cleanHistoryAfterS)]
    pub fn clean_history_after_s(&self, index: f64) -> Result<Option<f64>, JsValue> {
        let index = index_arg(index, "index")?;
        Ok(self.inner.clean_history_after_s(index))
    }

    /// Maximal event-free arcs for `target`, in order.
    #[wasm_bindgen(js_name = eventFreeArcs, unchecked_return_type = "EventFreeArc[]")]
    pub fn event_free_arcs(
        &self,
        #[wasm_bindgen(unchecked_param_type = "FitTargetInput")] target: JsValue,
    ) -> Result<JsValue, JsValue> {
        let target = parse_fit_target(target)?;
        let arcs: Vec<EventFreeArcJs> = self
            .inner
            .event_free_arcs(target)
            .into_iter()
            .map(Into::into)
            .collect();
        to_js(&arcs)
    }

    /// Value equality comparison.
    pub fn equals(&self, other: &SatelliteTimeline) -> bool {
        self.inner == other.inner
    }
}

/// Timelines of every satellite examined, in one time scale.
#[wasm_bindgen]
#[derive(Clone, PartialEq)]
pub struct SatelliteEventReport {
    inner: CoreSatelliteEventReport,
}

#[wasm_bindgen]
impl SatelliteEventReport {
    /// Time scale of every epoch in the report.
    #[wasm_bindgen(getter, js_name = timeScale)]
    pub fn time_scale(&self) -> TimeScale {
        self.inner.time_scale.into()
    }

    /// Satellite identifiers present in the report, in sorted order.
    #[wasm_bindgen(getter)]
    pub fn satellites(&self) -> Vec<String> {
        self.inner
            .satellites
            .keys()
            .map(ToString::to_string)
            .collect()
    }

    /// Timeline of one satellite, or `undefined` if it had no data.
    pub fn timeline(&self, satellite: &str) -> Result<Option<SatelliteTimeline>, JsValue> {
        let sat = parse_satellite(satellite)?;
        Ok(self
            .inner
            .timeline(sat)
            .cloned()
            .map(|inner| SatelliteTimeline { inner }))
    }

    /// Every timeline in the report, ordered by satellite identifier.
    pub fn timelines(&self) -> Vec<SatelliteTimeline> {
        self.inner
            .satellites
            .values()
            .cloned()
            .map(|inner| SatelliteTimeline { inner })
            .collect()
    }

    /// Every event of every satellite, by satellite and then by start.
    pub fn events(&self) -> Vec<SatelliteEvent> {
        self.inner
            .events()
            .cloned()
            .map(|inner| SatelliteEvent { inner })
            .collect()
    }

    /// Event-free arcs of every satellite for `target`.
    #[wasm_bindgen(js_name = eventFreeArcs, unchecked_return_type = "EventFreeArc[]")]
    pub fn event_free_arcs(
        &self,
        #[wasm_bindgen(unchecked_param_type = "FitTargetInput")] target: JsValue,
    ) -> Result<JsValue, JsValue> {
        let target = parse_fit_target(target)?;
        let arcs: Vec<EventFreeArcJs> = self
            .inner
            .event_free_arcs(target)
            .into_iter()
            .map(Into::into)
            .collect();
        to_js(&arcs)
    }

    /// Combine with another report in the same time scale without consuming either report.
    pub fn combine(&self, other: &SatelliteEventReport) -> Result<SatelliteEventReport, JsValue> {
        self.inner
            .clone()
            .combine(other.inner.clone())
            .map(|inner| SatelliteEventReport { inner })
            .map_err(satellite_event_error)
    }

    /// Value equality comparison.
    pub fn equals(&self, other: &SatelliteEventReport) -> bool {
        self.inner == other.inner
    }
}

/// Orbit and clock state of a satellite after an event, from the first clean
/// healthy broadcast data set transmitted after it.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq)]
pub struct PostEventSeed {
    inner: CorePostEventSeed,
}

#[wasm_bindgen]
impl PostEventSeed {
    /// Satellite identifier, e.g. `"G03"`.
    #[wasm_bindgen(getter)]
    pub fn satellite(&self) -> String {
        self.inner.satellite.to_string()
    }

    /// Epoch of the state, seconds since J2000, GPS time.
    #[wasm_bindgen(getter, js_name = epochJ2000S)]
    pub fn epoch_j2000_s(&self) -> f64 {
        self.inner.epoch_j2000_s
    }

    /// ECEF position of the antenna phase center as a 3-element `Float64Array`, metres.
    #[wasm_bindgen(getter, js_name = positionEcefM)]
    pub fn position_ecef_m(&self) -> Vec<f64> {
        self.inner.position_ecef_m.to_vec()
    }

    /// ECEF velocity as a 3-element `Float64Array`, metres per second.
    #[wasm_bindgen(getter, js_name = velocityEcefMS)]
    pub fn velocity_ecef_m_s(&self) -> Vec<f64> {
        self.inner.velocity_ecef_m_s.to_vec()
    }

    /// Satellite clock offset with relativistic term and without group delay, seconds.
    #[wasm_bindgen(getter, js_name = clockS)]
    pub fn clock_s(&self) -> f64 {
        self.inner.clock_s
    }

    /// Satellite clock drift, seconds per second.
    #[wasm_bindgen(getter, js_name = clockDriftSS)]
    pub fn clock_drift_s_s(&self) -> f64 {
        self.inner.clock_drift_s_s
    }

    /// Reference epoch `toe` of the data set, seconds since J2000, GPS time.
    #[wasm_bindgen(getter, js_name = toeJ2000S)]
    pub fn toe_j2000_s(&self) -> f64 {
        self.inner.toe_j2000_s
    }

    /// Transmission epoch of the data set, seconds since J2000, GPS time.
    #[wasm_bindgen(getter, js_name = transmittedJ2000S)]
    pub fn transmitted_j2000_s(&self) -> f64 {
        self.inner.transmitted_j2000_s
    }

    /// Broadcast post-event epoch, seconds since J2000, GPS time.
    #[wasm_bindgen(getter, js_name = postEventJ2000S)]
    pub fn post_event_j2000_s(&self) -> f64 {
        self.inner.post_event_j2000_s
    }

    /// Issue of data of the data set, or `null` when the record states none.
    #[wasm_bindgen(getter, js_name = issueOfData, unchecked_return_type = "BroadcastIssue | null")]
    pub fn issue_of_data(&self) -> Result<JsValue, JsValue> {
        let issue = self.inner.issue_of_data.map(|issue| BroadcastIssueJs {
            message: map_nav_message(issue.message) as u32,
            issue: issue.issue,
        });
        to_js(&issue)
    }

    /// Signal-in-space accuracy stated by the data set, metres, or `undefined`.
    #[wasm_bindgen(getter, js_name = svAccuracyM)]
    pub fn sv_accuracy_m(&self) -> Option<f64> {
        self.inner.sv_accuracy_m
    }

    /// Post-event broadcast history length, seconds.
    #[wasm_bindgen(getter, js_name = broadcastHistoryS)]
    pub fn broadcast_history_s(&self) -> f64 {
        self.inner.broadcast_history_s
    }

    /// Post-event history available at `epochJ2000S`, seconds (zero before `postEventJ2000S`).
    #[wasm_bindgen(js_name = historySAt)]
    pub fn history_s_at(&self, epoch_j2000_s: f64) -> f64 {
        self.inner.history_s_at(epoch_j2000_s)
    }

    /// Value equality comparison.
    pub fn equals(&self, other: &PostEventSeed) -> bool {
        self.inner == other.inner
    }
}

// ── top-level detectors and recovery helper ─────────────────────────────────

/// Detect maneuvers over a series of SP3 products.
#[wasm_bindgen(js_name = sp3OrbitEvents)]
pub fn sp3_orbit_events(
    products: Vec<Sp3>,
    #[wasm_bindgen(unchecked_optional_param_type = "Sp3OrbitEventOptions | null")] options: JsValue,
) -> Result<SatelliteEventReport, JsValue> {
    let options = parse_sp3_orbit_options(options)?;
    let refs: Vec<&CoreSp3> = products.iter().map(|p| &p.inner).collect();
    let report = core_se::sp3_orbit_events(&refs, &options).map_err(satellite_event_error)?;
    Ok(SatelliteEventReport { inner: report })
}

/// Detect clock events and clock-series jumps over a series of SP3 products.
#[wasm_bindgen(js_name = sp3ClockEvents)]
pub fn sp3_clock_events(
    products: Vec<Sp3>,
    #[wasm_bindgen(unchecked_optional_param_type = "ClockJumpOptions | null")] options: JsValue,
) -> Result<SatelliteEventReport, JsValue> {
    let options = parse_clock_jump_options(options)?;
    let refs: Vec<&CoreSp3> = products.iter().map(|p| &p.inner).collect();
    let report = core_se::sp3_clock_events(&refs, &options).map_err(satellite_event_error)?;
    Ok(SatelliteEventReport { inner: report })
}

/// Detect phase jumps in one satellite's clock series.
#[wasm_bindgen(js_name = clockSeriesJumps)]
pub fn clock_series_jumps(
    satellite: &str,
    #[wasm_bindgen(unchecked_param_type = "ClockSampleSeriesInput")] samples: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "ClockJumpOptions | null")] options: JsValue,
) -> Result<SatelliteTimeline, JsValue> {
    let sat = parse_satellite(satellite)?;
    let samples = parse_clock_samples(samples)?;
    let options = parse_clock_jump_options(options)?;
    let timeline =
        core_se::clock_series_jumps(sat, &samples, &options).map_err(satellite_event_error)?;
    Ok(SatelliteTimeline { inner: timeline })
}

/// Detect outages, maneuvers, and clock steps in a broadcast navigation product.
#[wasm_bindgen(js_name = broadcastEvents)]
pub fn broadcast_events(
    broadcast: &BroadcastEphemeris,
    #[wasm_bindgen(unchecked_optional_param_type = "BroadcastEventOptions | null")]
    options: JsValue,
) -> Result<SatelliteEventReport, JsValue> {
    let options = parse_broadcast_options(options)?;
    let report =
        core_se::broadcast_events(&broadcast.inner, &options).map_err(satellite_event_error)?;
    Ok(SatelliteEventReport { inner: report })
}

/// Seed the orbit and clock of a satellite after `event` from the first clean
/// healthy broadcast data set transmitted after it.
#[wasm_bindgen(js_name = postEventBroadcastSeed)]
pub fn post_event_broadcast_seed(
    broadcast: &BroadcastEphemeris,
    event: &SatelliteEvent,
    #[wasm_bindgen(unchecked_optional_param_type = "number | null")] epoch_j2000_s: Option<f64>,
    #[wasm_bindgen(unchecked_optional_param_type = "BroadcastEventOptions | null")]
    options: JsValue,
) -> Result<PostEventSeed, JsValue> {
    let options = parse_broadcast_options(options)?;
    let seed =
        core_se::post_event_broadcast_seed(&broadcast.inner, &event.inner, epoch_j2000_s, &options)
            .map_err(satellite_event_error)?;
    Ok(PostEventSeed { inner: seed })
}

#[wasm_bindgen(typescript_custom_section)]
const TS_SATELLITE_EVENTS: &str = r#"
export type SatelliteEventKindInput =
    | SatelliteEventKind
    | "maneuver"
    | "clockJump"
    | "clock_jump"
    | "outage";

export type FitTargetInput =
    | FitTarget
    | "orbit"
    | "clock"
    | "orbitAndClock"
    | "orbit_and_clock";

/** The satellites of an event search. An empty list is refused. */
export type SatelliteSelectionInput =
    | "all"
    | string[]
    | { kind: "all" }
    | { kind: "system"; system: GnssSystem | string }
    | { kind: "satellites"; satellites: string[] };

export interface ClockSampleInput {
    epochJ2000S: number;
    clockS: number;
}

export interface ClockSamplePackedSeries {
    epochsJ2000S: Float64Array | number[];
    clocksS: Float64Array | number[];
}

export type ClockSampleSeriesInput =
    | Array<ClockSample | ClockSampleInput>
    | ClockSamplePackedSeries;

export interface GapFitOptions {
    sideS?: number | null;
    minSideSamples?: number | null;
    maxGapS?: number | null;
    boundM?: number | null;
    /**
     * Options of the fit across each gap. Unknown names are refused, in nested
     * options too.
     * Options that no samples can be fitted with throw `SatelliteEventError`
     * (`GAP_FIT_OPTIONS`), with or without a gap in the series.
     */
    fit?: OrbitFitOptions | null;
    /**
     * UT1 policy of the fit, `"permissive"` by default. A body-fixed frame
     * provider in `fit.propagationContext` keeps its own policy, strict unless
     * `withValidity("permissive")` made it, and one that differs is refused.
     */
    validity?: "strict" | "permissive" | null;
}

export interface Sp3OrbitEventOptions {
    satellites?: SatelliteSelectionInput | null;
    /** `null` leaves the comparison at shared epochs out. */
    productDisagreementBoundM?: number | null;
    /**
     * One tolerance in meters for the hold-out interpolation residual of every
     * sample, in place of `orbitResidualTolerance`. It does not know the
     * interpolation error, which grows with the spacing and the eccentricity. At
     * 900 s that is up to 20 m for Galileo E14 and E18: a tolerance below it
     * reports events they did not have.
     */
    holdOutToleranceM?: number | null;
    /**
     * The hold-out tolerance that follows the orbit of the satellite, the
     * default. `null` for either of the two, without a value for the other,
     * leaves the check out.
     */
    orbitResidualTolerance?: Sp3OrbitResidualTolerance | null;
    /** `null` leaves the fit across gaps out. */
    gapFit?: GapFitOptions | null;
}

export interface ClockJumpOptions {
    satellites?: SatelliteSelectionInput | null;
    thresholdSigmas?: number | null;
    minStepS?: number | null;
    minDifferences?: number | null;
    gapFactor?: number | null;
}

export interface BroadcastEventOptions {
    satellites?: SatelliteSelectionInput | null;
    orbitStepBoundM?: number | null;
    clockStepBoundS?: number | null;
    maxExtrapolationS?: number | null;
}

export type EventEvidence =
    | { kind: "sp3ManeuverFlag"; records: number }
    | { kind: "sp3ClockEventFlag"; records: number }
    | { kind: "productDisagreement"; separationM: number; boundM: number }
    | { kind: "holdOutResidual"; residualM: number; toleranceM: number }
    | { kind: "arcFitResidual"; rms3dM: number; boundM: number; samples: number }
    | { kind: "broadcastHealth"; health: number; records: number }
    | { kind: "broadcastUpload"; toeOffsetS: number }
    | {
          kind: "broadcastOrbitStep";
          separationM: number;
          boundM: number;
          semiMajorAxisStepM: number;
          alongTrackDeltaVMS: number;
      }
    | { kind: "broadcastClockStep"; stepS: number; boundS: number }
    | { kind: "clockSeriesStep"; stepS: number; noiseS: number; thresholdSigmas: number };

export type EventSize =
    | { kind: "positionM"; value: number }
    | { kind: "alongTrackDeltaVMS"; value: number }
    | { kind: "clockS"; value: number };

export interface UntestedInterval {
    startJ2000S: number;
    endJ2000S: number;
    reason: UntestedReason;
}

export interface EventFreeArc {
    satellite: string;
    startJ2000S: number;
    endJ2000S: number;
    durationS: number;
}

export interface BroadcastIssue {
    message: NavMessage;
    issue: number;
}

export type SatelliteEventErrorDetail =
    | { kind: "NO_PRODUCTS"; message: string }
    | { kind: "EMPTY_SERIES"; message: string }
    | { kind: "MIXED_TIME_SCALES"; first: string; other: string; message: string }
    | { kind: "INVALID_OPTION"; field: string; reason: string; message: string }
    | { kind: "INVALID_SAMPLE"; index: number; reason: string; message: string }
    | { kind: "CONTINUITY"; field: string; value: number; reason: string; message: string }
    | { kind: "GAP_FIT_OPTIONS"; cause: OrbitFitOptionsErrorDetail; message: string }
    | { kind: "EVENT_NOT_ENDED"; satellite: string; message: string }
    | { kind: "NO_POST_EVENT_EPHEMERIS"; satellite: string; message: string }
    | {
          kind: "SEED_EPOCH_OUTSIDE_EPHEMERIS";
          epochJ2000S: number;
          distanceS: number;
          limitS: number;
          message: string;
      }
    | { kind: "UNSUPPORTED_SYSTEM"; system: string; message: string }
    | { kind: "SEED_STATE_UNAVAILABLE"; satellite: string; message: string }
    | { kind: "INVALID_EVENT"; satellite: string; reason: string; message: string }
    | { kind: "INVALID_TIMELINE"; satellite: string; reason: string; message: string }
    | { kind: "NUMERIC_OVERFLOW"; satellite: string; quantity: string; message: string }
    | { kind: "UNKNOWN"; message: string };

export interface SatelliteEventError extends Error {
    readonly name: "SatelliteEventError";
    readonly detail: SatelliteEventErrorDetail;
}
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use sidereon_core::astro::time::model::TimeScale as CoreTimeScale;
    use sidereon_core::ephemeris::ContinuityOptions;
    use sidereon_core::orbit_determination::OrbitFitOptionsError;

    #[test]
    fn maps_every_satellite_event_error_variant() {
        let g03 = GnssSatelliteId::new(CoreGnssSystem::Gps, 3).expect("valid sat");
        let continuity_err = ContinuityOptions::new(None, Some(-1.0)).expect_err("negative tol");
        let variants = [
            (CoreSatelliteEventError::NoProducts, "NO_PRODUCTS"),
            (CoreSatelliteEventError::EmptySeries, "EMPTY_SERIES"),
            (
                CoreSatelliteEventError::MixedTimeScales {
                    first: CoreTimeScale::Gpst,
                    other: CoreTimeScale::Utc,
                },
                "MIXED_TIME_SCALES",
            ),
            (
                CoreSatelliteEventError::InvalidOption {
                    field: "bound_m",
                    reason: "not a positive finite number",
                },
                "INVALID_OPTION",
            ),
            (
                CoreSatelliteEventError::InvalidSample {
                    index: 2,
                    reason: "epoch or clock is not finite",
                },
                "INVALID_SAMPLE",
            ),
            (
                CoreSatelliteEventError::Continuity(continuity_err),
                "CONTINUITY",
            ),
            (
                CoreSatelliteEventError::GapFitOptions(OrbitFitOptionsError::DidNotConverge {
                    iterations: 0,
                }),
                "GAP_FIT_OPTIONS",
            ),
            (
                CoreSatelliteEventError::EventNotEnded { satellite: g03 },
                "EVENT_NOT_ENDED",
            ),
            (
                CoreSatelliteEventError::NoPostEventEphemeris { satellite: g03 },
                "NO_POST_EVENT_EPHEMERIS",
            ),
            (
                CoreSatelliteEventError::SeedEpochOutsideEphemeris {
                    epoch_j2000_s: 100.0,
                    distance_s: 7202.0,
                    limit_s: 7201.0,
                },
                "SEED_EPOCH_OUTSIDE_EPHEMERIS",
            ),
            (
                CoreSatelliteEventError::UnsupportedSystem(CoreGnssSystem::Glonass),
                "UNSUPPORTED_SYSTEM",
            ),
            (
                CoreSatelliteEventError::SeedStateUnavailable { satellite: g03 },
                "SEED_STATE_UNAVAILABLE",
            ),
            (
                CoreSatelliteEventError::InvalidEvent {
                    satellite: g03,
                    reason: "start epoch follows end epoch",
                },
                "INVALID_EVENT",
            ),
            (
                CoreSatelliteEventError::InvalidTimeline {
                    satellite: g03,
                    reason: "first epoch follows last epoch",
                },
                "INVALID_TIMELINE",
            ),
            (
                CoreSatelliteEventError::NumericOverflow {
                    satellite: g03,
                    quantity: "step_s",
                },
                "NUMERIC_OVERFLOW",
            ),
        ];

        for (error, expected_kind) in variants {
            let detail = satellite_event_error_detail(&error);
            let serialized = serde_json::to_value(&detail).expect("serialize detail");
            assert_eq!(serialized["kind"], expected_kind);
            assert_eq!(serialized["message"], error.to_string());
        }
    }
}
