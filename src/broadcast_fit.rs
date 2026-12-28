//! GPS broadcast ephemeris (LNAV and CNAV) curve fitting, field quantization,
//! and fit-accuracy assessment from `sidereon::broadcast_fit`.

use std::str::FromStr;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sidereon::broadcast_fit::{
    self as core_bf, BroadcastFit as CoreBroadcastFit,
    BroadcastFitAccuracy as CoreBroadcastFitAccuracy, BroadcastFitError as CoreBroadcastFitError,
    BroadcastFitMessage as CoreBroadcastFitMessage, BroadcastFitOptions as CoreBroadcastFitOptions,
    BroadcastFitSolution as CoreBroadcastFitSolution,
    BroadcastQuantizeError as CoreBroadcastQuantizeError,
};
use sidereon_core::GnssSatelliteId;
use wasm_bindgen::prelude::*;

use crate::ephemeris_source::EphemerisSource;
use crate::error::{engine_error, error_with_detail, range_error, type_error};
use crate::frames::GnssWeekTow;
use crate::rinex_nav::{BroadcastRecordJs, NavMessage};

fn to_js<T: Serialize>(value: &T) -> Result<JsValue, JsValue> {
    value
        .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
        .map_err(|e| engine_error(format!("failed to serialize broadcast-fit result: {e}")))
}

/// Semi-major axis the CNAV `deltaA` field is stated against, in metres
/// (`26_559_710.0`, IS-GPS-200 Table 30-I).
#[wasm_bindgen(js_name = GPS_CNAV_A_REF_M)]
pub fn gps_cnav_a_ref_m() -> f64 {
    core_bf::GPS_CNAV_A_REF_M
}

/// Rate of right ascension the CNAV `deltaOmegaDot` field is stated against, in
/// semicircles per second (`-2.6e-9`, IS-GPS-200 Table 30-I).
#[wasm_bindgen(js_name = GPS_CNAV_OMEGA_DOT_REF_SEMICIRCLES_S)]
pub fn gps_cnav_omega_dot_ref_semicircles_s() -> f64 {
    core_bf::GPS_CNAV_OMEGA_DOT_REF_SEMICIRCLES_S
}

/// GPS navigation message whose parameter set is fitted.
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BroadcastFitMessage {
    /// Legacy GPS LNAV (IS-GPS-200 Tables 20-I and 20-III).
    GpsLnav,
    /// Civil GPS CNAV (IS-GPS-200 Tables 30-I and 30-III).
    GpsCnav,
}

impl From<BroadcastFitMessage> for CoreBroadcastFitMessage {
    fn from(message: BroadcastFitMessage) -> Self {
        match message {
            BroadcastFitMessage::GpsLnav => Self::GpsLnav,
            BroadcastFitMessage::GpsCnav => Self::GpsCnav,
        }
    }
}

/// Nominal curve-fit interval in seconds for `message` (`14400` for LNAV,
/// `10800` for CNAV).
#[wasm_bindgen(js_name = broadcastFitMessageNominalFitIntervalS)]
pub fn broadcast_fit_message_nominal_fit_interval_s(message: BroadcastFitMessage) -> f64 {
    CoreBroadcastFitMessage::from(message).nominal_fit_interval_s()
}

/// Scale factor of `toe` and `toc` in seconds for `message` (`16` for LNAV,
/// `300` for CNAV).
#[wasm_bindgen(js_name = broadcastFitMessageReferenceTimeStepS)]
pub fn broadcast_fit_message_reference_time_step_s(message: BroadcastFitMessage) -> f64 {
    CoreBroadcastFitMessage::from(message).reference_time_step_s()
}

/// [`NavMessage`] carried by a fitted record of `message`.
#[wasm_bindgen(js_name = broadcastFitMessageNavMessage)]
pub fn broadcast_fit_message_nav_message(message: BroadcastFitMessage) -> NavMessage {
    match CoreBroadcastFitMessage::from(message).nav_message() {
        sidereon_core::ephemeris::NavMessage::GpsLnav => NavMessage::GpsLnav,
        sidereon_core::ephemeris::NavMessage::GpsCnav => NavMessage::GpsCnav,
        _ => unreachable!("BroadcastFitMessage maps only to GPS LNAV or CNAV"),
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum MessageInput {
    Enum(u32),
    Label(String),
}

fn parse_fit_message(input: MessageInput) -> Result<CoreBroadcastFitMessage, JsValue> {
    match input {
        MessageInput::Enum(0) => Ok(CoreBroadcastFitMessage::GpsLnav),
        MessageInput::Enum(1) => Ok(CoreBroadcastFitMessage::GpsCnav),
        MessageInput::Enum(other) => Err(range_error(&format!(
            "invalid BroadcastFitMessage enum value {other}"
        ))),
        MessageInput::Label(label) => match label.as_str() {
            "gpsLnav" | "gps_lnav" | "GpsLnav" | "LNAV" | "lnav" => {
                Ok(CoreBroadcastFitMessage::GpsLnav)
            }
            "gpsCnav" | "gps_cnav" | "GpsCnav" | "CNAV" | "cnav" => {
                Ok(CoreBroadcastFitMessage::GpsCnav)
            }
            other => Err(type_error(&format!(
                "invalid broadcast fit message {other:?}: expected BroadcastFitMessage.GpsLnav or BroadcastFitMessage.GpsCnav"
            ))),
        },
    }
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct BroadcastFitOptionsInput {
    message: Option<MessageInput>,
    fit_interval_s: Option<f64>,
    sample_step_s: Option<f64>,
    ftol: Option<f64>,
    xtol: Option<f64>,
    gtol: Option<f64>,
    max_nfev: Option<usize>,
    subproblem: Option<crate::trls::EnumOrLabel>,
}

fn parse_options(options: JsValue) -> Result<CoreBroadcastFitOptions, JsValue> {
    if options.is_undefined() || options.is_null() {
        return Ok(CoreBroadcastFitOptions::default());
    }
    let input: BroadcastFitOptionsInput = crate::decode::from_value(options)
        .map_err(|e| type_error(&format!("invalid BroadcastFitOptions: {e}")))?;
    let mut out = match input.message {
        Some(message) => CoreBroadcastFitOptions::for_message(parse_fit_message(message)?),
        None => CoreBroadcastFitOptions::default(),
    };
    if let Some(v) = input.fit_interval_s {
        out = out.with_fit_interval_s(v);
    }
    if let Some(v) = input.sample_step_s {
        out = out.with_sample_step_s(v);
    }
    if let Some(v) = input.ftol {
        out = out.with_ftol(v);
    }
    if let Some(v) = input.xtol {
        out = out.with_xtol(v);
    }
    if let Some(v) = input.gtol {
        out = out.with_gtol(v);
    }
    if let Some(v) = input.max_nfev {
        out = out.with_max_nfev(v);
    }
    if let Some(v) = crate::trls::parse_subproblem(input.subproblem)? {
        out = out.with_subproblem(v);
    }
    Ok(out)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct BroadcastFitOptionsJs {
    message: u32,
    fit_interval_s: f64,
    sample_step_s: f64,
    ftol: f64,
    xtol: f64,
    gtol: f64,
    max_nfev: usize,
    subproblem: &'static str,
}

/// Default [`BroadcastFitOptions`] for `message`, with its nominal curve-fit
/// interval.
#[wasm_bindgen(
    js_name = broadcastFitOptionsForMessage,
    unchecked_return_type = "Stated<BroadcastFitOptions>"
)]
pub fn broadcast_fit_options_for_message(message: BroadcastFitMessage) -> Result<JsValue, JsValue> {
    let core = CoreBroadcastFitOptions::for_message(message.into());
    to_js(&BroadcastFitOptionsJs {
        message: message as u32,
        fit_interval_s: core.fit_interval_s,
        sample_step_s: core.sample_step_s,
        ftol: core.ftol,
        xtol: core.xtol,
        gtol: core.gtol,
        max_nfev: core.max_nfev,
        subproblem: crate::trls::subproblem_label(core.subproblem)?,
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct BroadcastFitAccuracyJs {
    position_max_m: f64,
    position_rms_m: f64,
    orbit_ure_max_m: f64,
    orbit_ure_rms_m: f64,
    clock_max_m: f64,
    clock_rms_m: f64,
    ure_max_m: f64,
    ure_rms_m: f64,
}

impl From<CoreBroadcastFitAccuracy> for BroadcastFitAccuracyJs {
    fn from(a: CoreBroadcastFitAccuracy) -> Self {
        Self {
            position_max_m: a.position_max_m,
            position_rms_m: a.position_rms_m,
            orbit_ure_max_m: a.orbit_ure_max_m,
            orbit_ure_rms_m: a.orbit_ure_rms_m,
            clock_max_m: a.clock_max_m,
            clock_rms_m: a.clock_rms_m,
            ure_max_m: a.ure_max_m,
            ure_rms_m: a.ure_rms_m,
        }
    }
}

/// One fitted broadcast parameter set (`BroadcastRecordJs`) paired with its
/// fit-accuracy statistics over the fit samples.
#[wasm_bindgen]
#[derive(Clone, PartialEq)]
pub struct BroadcastFitSolution {
    inner: CoreBroadcastFitSolution,
}

#[wasm_bindgen]
impl BroadcastFitSolution {
    /// Fitted broadcast record, usable with broadcast evaluators and RINEX NAV
    /// writers.
    #[wasm_bindgen(getter)]
    pub fn record(&self) -> BroadcastRecordJs {
        BroadcastRecordJs::from_core(self.inner.record)
    }

    /// Position, clock, and URE accuracy metrics over the fit samples.
    #[wasm_bindgen(getter, unchecked_return_type = "BroadcastFitAccuracy")]
    pub fn accuracy(&self) -> Result<JsValue, JsValue> {
        to_js(&BroadcastFitAccuracyJs::from(self.inner.accuracy))
    }

    /// Value equality comparison.
    pub fn equals(&self, other: &BroadcastFitSolution) -> bool {
        self.inner == other.inner
    }
}

/// Result of [`fitBroadcastEphemeris`]: the binary64 solution, its quantized
/// broadcast representation, and trust-region solver diagnostics.
#[wasm_bindgen]
#[derive(Clone, PartialEq)]
pub struct BroadcastFit {
    inner: CoreBroadcastFit,
}

#[wasm_bindgen]
impl BroadcastFit {
    /// Parameter set as solved in binary64.
    #[wasm_bindgen(getter)]
    pub fn float(&self) -> BroadcastFitSolution {
        BroadcastFitSolution {
            inner: self.inner.float,
        }
    }

    /// Parameter set quantized to IS-GPS-200 transmitted scale factors.
    #[wasm_bindgen(getter)]
    pub fn quantized(&self) -> BroadcastFitSolution {
        BroadcastFitSolution {
            inner: self.inner.quantized,
        }
    }

    /// Number of samples across the fit interval.
    #[wasm_bindgen(getter, js_name = sampleCount)]
    pub fn sample_count(&self) -> usize {
        self.inner.sample_count
    }

    /// Solver termination status (`1` gtol, `2` ftol, `3` xtol, `4` ftol+xtol).
    #[wasm_bindgen(getter)]
    pub fn status(&self) -> i32 {
        self.inner.status
    }

    /// Residual evaluations performed (excluding Jacobian differences).
    #[wasm_bindgen(getter)]
    pub fn nfev(&self) -> usize {
        self.inner.nfev
    }

    /// Jacobian evaluations performed.
    #[wasm_bindgen(getter)]
    pub fn njev(&self) -> usize {
        self.inner.njev
    }

    /// Final half-sum-of-squares cost in square metres.
    #[wasm_bindgen(getter)]
    pub fn cost(&self) -> f64 {
        self.inner.cost
    }

    /// Final gradient infinity norm on the scaled unknowns.
    #[wasm_bindgen(getter)]
    pub fn optimality(&self) -> f64 {
        self.inner.optimality
    }

    /// Value equality comparison.
    pub fn equals(&self, other: &BroadcastFit) -> bool {
        self.inner == other.inner
    }
}

fn quantize_error_detail(error: CoreBroadcastQuantizeError) -> Value {
    let message = error.to_string();
    match error {
        CoreBroadcastQuantizeError::UnsupportedRecord {
            satellite,
            message: nav_msg,
        } => json!({
            "kind": "UNSUPPORTED_RECORD",
            "satellite": satellite.to_string(),
            "navMessage": format!("{nav_msg:?}"),
            "message": message,
        }),
        CoreBroadcastQuantizeError::ReferenceTime {
            field,
            tow_s,
            step_s,
        } => json!({
            "kind": "REFERENCE_TIME",
            "field": field,
            "towS": tow_s,
            "stepS": step_s,
            "message": message,
        }),
        CoreBroadcastQuantizeError::OutOfRange { field, value } => json!({
            "kind": "OUT_OF_RANGE",
            "field": field,
            "value": value,
            "message": message,
        }),
        other => json!({
            "kind": "UNKNOWN",
            "message": other.to_string(),
        }),
    }
}

fn quantize_error(error: CoreBroadcastQuantizeError) -> JsValue {
    let message = error.to_string();
    let detail = quantize_error_detail(error);
    error_with_detail("BroadcastQuantizeError", &message, &detail)
}

fn fit_error(error: CoreBroadcastFitError) -> JsValue {
    let message = error.to_string();
    match error {
        CoreBroadcastFitError::InvalidInput { field, reason } => error_with_detail(
            "BroadcastFitError",
            &message,
            &json!({
                "kind": "INVALID_INPUT",
                "field": field,
                "reason": reason,
                "message": message,
            }),
        ),
        CoreBroadcastFitError::NotGps(satellite) => error_with_detail(
            "BroadcastFitError",
            &message,
            &json!({
                "kind": "NOT_GPS",
                "satellite": satellite.to_string(),
                "message": message,
            }),
        ),
        CoreBroadcastFitError::ReferenceTimeNotRepresentable { tow_s, step_s } => {
            error_with_detail(
                "BroadcastFitError",
                &message,
                &json!({
                    "kind": "REFERENCE_TIME_NOT_REPRESENTABLE",
                    "towS": tow_s,
                    "stepS": step_s,
                    "message": message,
                }),
            )
        }
        CoreBroadcastFitError::SourceTimeUndefined {
            time_scale,
            t_j2000_s,
        } => error_with_detail(
            "BroadcastFitError",
            &message,
            &json!({
                "kind": "SOURCE_TIME_UNDEFINED",
                "timeScale": time_scale.abbrev(),
                "tJ2000S": t_j2000_s,
                "message": message,
            }),
        ),
        CoreBroadcastFitError::TooFewSamples { samples, needed } => error_with_detail(
            "BroadcastFitError",
            &message,
            &json!({
                "kind": "TOO_FEW_SAMPLES",
                "samples": samples,
                "needed": needed,
                "message": message,
            }),
        ),
        CoreBroadcastFitError::SourceGap {
            satellite,
            t_j2000_s,
        } => error_with_detail(
            "BroadcastFitError",
            &message,
            &json!({
                "kind": "SOURCE_GAP",
                "satellite": satellite.to_string(),
                "tJ2000S": t_j2000_s,
                "message": message,
            }),
        ),
        CoreBroadcastFitError::Source(source) => error_with_detail(
            "BroadcastFitError",
            &message,
            &json!({
                "kind": "SOURCE",
                "source": source.to_string(),
                "message": message,
            }),
        ),
        CoreBroadcastFitError::ClockRelativityUnavailable {
            satellite,
            t_j2000_s,
        } => error_with_detail(
            "BroadcastFitError",
            &message,
            &json!({
                "kind": "CLOCK_RELATIVITY_UNAVAILABLE",
                "satellite": satellite.to_string(),
                "tJ2000S": t_j2000_s,
                "message": message,
            }),
        ),
        CoreBroadcastFitError::NotElliptical => error_with_detail(
            "BroadcastFitError",
            &message,
            &json!({
                "kind": "NOT_ELLIPTICAL",
                "message": message,
            }),
        ),
        CoreBroadcastFitError::RecordState { tk_s, source } => error_with_detail(
            "BroadcastFitError",
            &message,
            &json!({
                "kind": "RECORD_STATE",
                "tkS": tk_s,
                "source": source.to_string(),
                "message": message,
            }),
        ),
        CoreBroadcastFitError::DifferenceNotFinite { tk_s } => error_with_detail(
            "BroadcastFitError",
            &message,
            &json!({
                "kind": "DIFFERENCE_NOT_FINITE",
                "tkS": tk_s,
                "message": message,
            }),
        ),
        CoreBroadcastFitError::Solver(source) => error_with_detail(
            "BroadcastFitError",
            &message,
            &json!({
                "kind": "SOLVER",
                "source": source.to_string(),
                "message": message,
            }),
        ),
        CoreBroadcastFitError::DidNotConverge { result } => {
            let err = error_with_detail(
                "BroadcastFitError",
                &message,
                &json!({
                    "kind": "DID_NOT_CONVERGE",
                    "message": message,
                }),
            );
            let _ = js_sys::Reflect::set(
                &err,
                &JsValue::from_str("result"),
                &JsValue::from(BroadcastFit { inner: *result }),
            );
            err
        }
        CoreBroadcastFitError::NotRepresentable { source, float } => {
            let err = error_with_detail(
                "BroadcastFitError",
                &message,
                &json!({
                    "kind": "NOT_REPRESENTABLE",
                    "source": quantize_error_detail(source),
                    "message": message,
                }),
            );
            let _ = js_sys::Reflect::set(
                &err,
                &JsValue::from_str("float"),
                &JsValue::from(BroadcastFitSolution { inner: *float }),
            );
            err
        }
        other => error_with_detail(
            "BroadcastFitError",
            &other.to_string(),
            &json!({
                "kind": "UNKNOWN",
                "message": other.to_string(),
            }),
        ),
    }
}

/// Fit a GPS LNAV or CNAV broadcast ephemeris and clock parameter set to
/// `source` over the fit interval centred on `toe`.
#[wasm_bindgen(js_name = fitBroadcastEphemeris)]
pub fn fit_broadcast_ephemeris(
    source: &EphemerisSource,
    satellite: &str,
    toe: &GnssWeekTow,
    #[wasm_bindgen(unchecked_param_type = "BroadcastFitOptions | undefined | null")]
    options: JsValue,
) -> Result<BroadcastFit, JsValue> {
    let satellite = GnssSatelliteId::from_str(satellite)
        .map_err(|e| type_error(&format!("invalid satellite token {satellite:?}: {e}")))?;
    let options = parse_options(options)?;
    let inner =
        core_bf::fit_broadcast_ephemeris(source.as_ephemeris(), satellite, toe.core(), &options)
            .map_err(fit_error)?;
    Ok(BroadcastFit { inner })
}

/// Assess differences between a GPS LNAV or CNAV [`BroadcastRecordJs`] and
/// `source` over the fit samples centred on the record's `toe`.
#[wasm_bindgen(
    js_name = broadcastRecordFitAccuracy,
    unchecked_return_type = "BroadcastFitAccuracy"
)]
pub fn broadcast_record_fit_accuracy(
    source: &EphemerisSource,
    record: &BroadcastRecordJs,
    #[wasm_bindgen(unchecked_param_type = "BroadcastFitOptions | undefined | null")]
    options: JsValue,
) -> Result<JsValue, JsValue> {
    let options = parse_options(options)?;
    let accuracy =
        core_bf::broadcast_record_fit_accuracy(source.as_ephemeris(), &record.inner, &options)
            .map_err(fit_error)?;
    to_js(&BroadcastFitAccuracyJs::from(accuracy))
}

/// Quantize a GPS LNAV or CNAV [`BroadcastRecordJs`] to the nearest multiples
/// of its IS-GPS-200 transmitted scale factors within its bit widths.
#[wasm_bindgen(js_name = quantizeBroadcastRecord)]
pub fn quantize_broadcast_record(record: &BroadcastRecordJs) -> Result<BroadcastRecordJs, JsValue> {
    core_bf::quantize_broadcast_record(&record.inner)
        .map(BroadcastRecordJs::from_core)
        .map_err(quantize_error)
}

#[wasm_bindgen(typescript_custom_section)]
const TS_BROADCAST_FIT: &str = r#"
export type EphemerisSourceInput =
    | EphemerisSource
    | Sp3
    | BroadcastEphemeris
    | PreciseEphemerisInterpolant
    | PreciseInterpolantArtifact
    | PreciseEphemerisSampleSource
    | SsrCorrectedEphemeris
    | SbasCorrectedEphemeris
    | Sp3Selection
    | RinexSppSource;

export type BroadcastFitMessageInput =
    | BroadcastFitMessage
    | "gpsLnav"
    | "gps_lnav"
    | "gpsCnav"
    | "gps_cnav";

export interface BroadcastFitOptions {
    message?: BroadcastFitMessageInput | null;
    fitIntervalS?: number | null;
    sampleStepS?: number | null;
    ftol?: number | null;
    xtol?: number | null;
    gtol?: number | null;
    maxNfev?: number | null;
    /** Method of the trust-region step. Default "minpackLmpar". */
    subproblem?: TrustRegionSubproblemLike | null;
}

export interface BroadcastFitAccuracy {
    positionMaxM: number;
    positionRmsM: number;
    orbitUreMaxM: number;
    orbitUreRmsM: number;
    clockMaxM: number;
    clockRmsM: number;
    ureMaxM: number;
    ureRmsM: number;
}

export type BroadcastQuantizeErrorDetail =
    | { kind: "UNSUPPORTED_RECORD"; satellite: string; navMessage: string; message: string }
    | { kind: "REFERENCE_TIME"; field: string; towS: number; stepS: number; message: string }
    | { kind: "OUT_OF_RANGE"; field: string; value: number; message: string };

export interface BroadcastQuantizeError extends Error {
    readonly name: "BroadcastQuantizeError";
    readonly detail: BroadcastQuantizeErrorDetail;
}

export type BroadcastFitErrorDetail =
    | { kind: "INVALID_INPUT"; field: string; reason: string; message: string }
    | { kind: "NOT_GPS"; satellite: string; message: string }
    | { kind: "REFERENCE_TIME_NOT_REPRESENTABLE"; towS: number; stepS: number; message: string }
    | { kind: "SOURCE_TIME_UNDEFINED"; timeScale: string; tJ2000S: number; message: string }
    | { kind: "TOO_FEW_SAMPLES"; samples: number; needed: number; message: string }
    | { kind: "SOURCE_GAP"; satellite: string; tJ2000S: number; message: string }
    | { kind: "SOURCE"; source: string; message: string }
    | { kind: "CLOCK_RELATIVITY_UNAVAILABLE"; satellite: string; tJ2000S: number; message: string }
    | { kind: "NOT_ELLIPTICAL"; message: string }
    | { kind: "RECORD_STATE"; tkS: number; source: string; message: string }
    | { kind: "DIFFERENCE_NOT_FINITE"; tkS: number; message: string }
    | { kind: "SOLVER"; source: string; message: string }
    | { kind: "DID_NOT_CONVERGE"; message: string }
    | { kind: "NOT_REPRESENTABLE"; source: BroadcastQuantizeErrorDetail; message: string };

export interface BroadcastFitError extends Error {
    readonly name: "BroadcastFitError";
    readonly detail: BroadcastFitErrorDetail;
    readonly result?: BroadcastFit;
    readonly float?: BroadcastFitSolution;
}
"#;
