//! Source localization from arrival times.
//!
//! This module marshals plain JS arrays and objects into
//! `sidereon_core::source_localization`. Sensor and source coordinates are
//! caller-chosen 2D or 3D Cartesian metres, not geodetic coordinates. Arrival
//! times and residuals are seconds, propagation speeds are metres per second,
//! covariance position blocks are square metres, and DOP values multiply timing
//! sigma in seconds to produce position metres. Geometry observability is
//! reported through the shared `GeometryQuality` object.

use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

use sidereon_core::dop::{Dop as CoreDop, DopError};
use sidereon_core::source_localization::{
    closed_form_initial_guess as core_closed_form_initial_guess,
    locate_source_batch_serial as core_locate_source_batch_serial,
    locate_source_with as core_locate_source_with, source_crlb as core_source_crlb,
    source_dop as core_source_dop, Loss, Sensor as CoreSensor,
    SourceCovariance as CoreSourceCovariance, SourceCrlb as CoreSourceCrlb,
    SourceInitialGuess as CoreSourceInitialGuess, SourceLocalizationError,
    SourceLocateConfig as CoreSourceLocateConfig, SourceLocateOptions as CoreSourceLocateOptions,
    SourceResidual as CoreSourceResidual, SourceSensorInfluence as CoreSourceSensorInfluence,
    SourceSolution as CoreSourceSolution, SourceSolveMode as CoreSourceSolveMode,
};

use crate::error::{engine_error, range_error, stated, type_error};
use crate::geometry_quality::GeometryQualityJs;

#[wasm_bindgen(typescript_custom_section)]
const SOURCE_DOP_TYPES: &str = r#"
export interface SourceDop {
  gdop: number;
  pdop: number;
  hdop: number;
  vdop: number;
  tdop: number;
  systemTdops: Array<{ system: string; tdop: number }>;
}
"#;

#[wasm_bindgen(typescript_custom_section)]
const SOURCE_BATCH_TYPES: &str = r#"
/**
 * Why an event of `locateSourceBatch` has no solution. `name` is the class of the exception that
 * `locateSource` throws for the event, and `message` its text.
 */
export type SourceLocateErrorDetail =
  | { kind: "INVALID_INPUT"; name: "RangeError"; field: string; reason: string; message: string }
  | { kind: "TOO_FEW_SENSORS"; name: "TypeError"; sensors: number; needed: number; message: string }
  | { kind: "INITIALIZER_SINGULAR"; name: "Error"; message: string }
  | { kind: "GEOMETRY"; name: "RangeError" | "TypeError" | "Error"; source: string; message: string }
  | { kind: "SOLVER"; name: "Error"; source: string; message: string }
  | { kind: "DID_NOT_CONVERGE"; name: "Error"; status: number; message: string };

/** The row of one event of `locateSourceBatch`. */
export type SourceLocateBatchEntry =
  | { ok: true; solution: SourceSolution; error: null; detail: null }
  | { ok: false; solution: null; error: string; detail: SourceLocateErrorDetail };
"#;

fn to_js<T: Serialize>(value: &T) -> Result<JsValue, JsValue> {
    value
        .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
        .map_err(|e| engine_error(format!("failed to serialize result: {e}")))
}

fn from_js<T: for<'de> Deserialize<'de>>(value: JsValue, label: &str) -> Result<T, JsValue> {
    crate::decode::from_value(value).map_err(|e| type_error(&format!("invalid {label}: {e}")))
}

/// The class of the exception for `err`.
fn error_class(err: &SourceLocalizationError) -> &'static str {
    match err {
        SourceLocalizationError::InvalidInput { .. }
        | SourceLocalizationError::Geometry(DopError::InvalidInput { .. }) => "RangeError",
        SourceLocalizationError::TooFewSensors { .. }
        | SourceLocalizationError::Geometry(DopError::TooFewSatellites) => "TypeError",
        SourceLocalizationError::InitializerSingular
        | SourceLocalizationError::Geometry(DopError::Singular)
        | SourceLocalizationError::Solver(_)
        | SourceLocalizationError::DidNotConverge { .. } => "Error",
    }
}

fn source_error(err: SourceLocalizationError) -> JsValue {
    match error_class(&err) {
        "RangeError" => range_error(&err.to_string()),
        "TypeError" => type_error(&err.to_string()),
        _ => engine_error(err),
    }
}

/// The error of one event of a batch.
#[derive(Serialize)]
struct SourceErrorDetailJs {
    name: &'static str,
    message: String,
    #[serde(flatten)]
    cause: SourceErrorCauseJs,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "SCREAMING_SNAKE_CASE")]
enum SourceErrorCauseJs {
    InvalidInput {
        field: &'static str,
        reason: &'static str,
    },
    TooFewSensors {
        sensors: usize,
        needed: usize,
    },
    InitializerSingular,
    Geometry {
        source: String,
    },
    Solver {
        source: String,
    },
    DidNotConverge {
        status: i32,
    },
}

impl From<&SourceLocalizationError> for SourceErrorDetailJs {
    fn from(err: &SourceLocalizationError) -> Self {
        let cause = match err {
            SourceLocalizationError::InvalidInput { field, reason } => {
                SourceErrorCauseJs::InvalidInput { field, reason }
            }
            SourceLocalizationError::TooFewSensors { sensors, needed } => {
                SourceErrorCauseJs::TooFewSensors {
                    sensors: *sensors,
                    needed: *needed,
                }
            }
            SourceLocalizationError::InitializerSingular => SourceErrorCauseJs::InitializerSingular,
            SourceLocalizationError::Geometry(source) => SourceErrorCauseJs::Geometry {
                source: source.to_string(),
            },
            SourceLocalizationError::Solver(source) => SourceErrorCauseJs::Solver {
                source: source.to_string(),
            },
            SourceLocalizationError::DidNotConverge { status } => {
                SourceErrorCauseJs::DidNotConverge { status: *status }
            }
        };
        Self {
            name: error_class(err),
            message: err.to_string(),
            cause,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
struct SensorJs {
    position_m: Vec<f64>,
    #[serde(default)]
    propagation_speed_m_s: Option<f64>,
}

impl From<SensorJs> for CoreSensor {
    fn from(value: SensorJs) -> Self {
        Self {
            position_m: value.position_m,
            propagation_speed_m_s: value.propagation_speed_m_s,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct SourceLocateOptionsJs {
    mode: Option<String>,
    reference_sensor: Option<usize>,
    timing_sigma_s: Option<f64>,
    include_influence: Option<bool>,
    loss: Option<String>,
    f_scale_s: Option<f64>,
    ftol: Option<f64>,
    xtol: Option<f64>,
    gtol: Option<f64>,
    max_nfev: Option<usize>,
    subproblem: Option<crate::fit_options::EnumOrLabel>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct SourceSolveModeObjectJs {
    mode: Option<String>,
    reference_sensor: Option<usize>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SourceSolveModeTdoaJs {
    mode: &'static str,
    reference_sensor: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DopSystemTdopJs {
    system: String,
    tdop: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DopJs {
    gdop: f64,
    pdop: f64,
    hdop: f64,
    vdop: f64,
    tdop: f64,
    system_tdops: Vec<DopSystemTdopJs>,
}

impl From<CoreDop> for DopJs {
    fn from(value: CoreDop) -> Self {
        Self {
            gdop: value.gdop,
            pdop: value.pdop,
            hdop: value.hdop,
            vdop: value.vdop,
            tdop: value.tdop,
            system_tdops: value
                .system_tdops
                .into_iter()
                .map(|(system, tdop)| DopSystemTdopJs {
                    system: system.as_str().to_string(),
                    tdop,
                })
                .collect(),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SourceInitialGuessJs {
    position_m: Vec<f64>,
    origin_time_s: Option<f64>,
    residual_rms_s: f64,
}

impl From<CoreSourceInitialGuess> for SourceInitialGuessJs {
    fn from(value: CoreSourceInitialGuess) -> Self {
        Self {
            position_m: value.position_m,
            origin_time_s: value.origin_time_s,
            residual_rms_s: value.residual_rms_s,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SourceResidualJs {
    sensor_index: usize,
    reference_sensor_index: Option<usize>,
    residual_s: f64,
}

impl From<CoreSourceResidual> for SourceResidualJs {
    fn from(value: CoreSourceResidual) -> Self {
        Self {
            sensor_index: value.sensor_index,
            reference_sensor_index: value.reference_sensor_index,
            residual_s: value.residual_s,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SourceSensorInfluenceJs {
    sensor_index: usize,
    residual_s: f64,
    leave_one_out_residual_s: Option<f64>,
    position_delta_m: Option<f64>,
    origin_time_delta_s: Option<f64>,
    loss_weight: f64,
    score: f64,
}

impl From<CoreSourceSensorInfluence> for SourceSensorInfluenceJs {
    fn from(value: CoreSourceSensorInfluence) -> Self {
        Self {
            sensor_index: value.sensor_index,
            residual_s: value.residual_s,
            leave_one_out_residual_s: value.leave_one_out_residual_s,
            position_delta_m: value.position_delta_m,
            origin_time_delta_s: value.origin_time_delta_s,
            loss_weight: value.loss_weight,
            score: value.score,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SourceCovarianceJs {
    state: Vec<Vec<f64>>,
    position_m2: Vec<Vec<f64>>,
    origin_time_s2: Option<f64>,
    timing_sigma_s: f64,
}

impl From<CoreSourceCovariance> for SourceCovarianceJs {
    fn from(value: CoreSourceCovariance) -> Self {
        Self {
            state: value.state,
            position_m2: value.position_m2,
            origin_time_s2: value.origin_time_s2,
            timing_sigma_s: value.timing_sigma_s,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SourceSolutionJs {
    position_m: Vec<f64>,
    origin_time_s: Option<f64>,
    covariance: Option<SourceCovarianceJs>,
    residuals: Vec<SourceResidualJs>,
    per_sensor_influence: Vec<SourceSensorInfluenceJs>,
    geometry_quality: GeometryQualityJs,
    initial_guess: SourceInitialGuessJs,
    status: i32,
    nfev: usize,
    njev: usize,
    cost: f64,
    optimality: f64,
}

impl From<CoreSourceSolution> for SourceSolutionJs {
    fn from(value: CoreSourceSolution) -> Self {
        Self {
            position_m: value.position_m,
            origin_time_s: value.origin_time_s,
            covariance: value.covariance.map(Into::into),
            residuals: value.residuals.into_iter().map(Into::into).collect(),
            per_sensor_influence: value
                .per_sensor_influence
                .into_iter()
                .map(Into::into)
                .collect(),
            geometry_quality: value.geometry_quality.into(),
            initial_guess: value.initial_guess.into(),
            status: value.status,
            nfev: value.nfev,
            njev: value.njev,
            cost: value.cost,
            optimality: value.optimality,
        }
    }
}

/// The result of one event of a batch.
#[derive(Serialize)]
struct SourceBatchEntryJs {
    ok: bool,
    solution: Option<SourceSolutionJs>,
    error: Option<String>,
    detail: Option<SourceErrorDetailJs>,
}

impl From<Result<CoreSourceSolution, SourceLocalizationError>> for SourceBatchEntryJs {
    fn from(value: Result<CoreSourceSolution, SourceLocalizationError>) -> Self {
        match value {
            Ok(solution) => Self {
                ok: true,
                solution: Some(solution.into()),
                error: None,
                detail: None,
            },
            Err(err) => Self {
                ok: false,
                solution: None,
                error: Some(err.to_string()),
                detail: Some((&err).into()),
            },
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SourceCrlbJs {
    dop: DopJs,
    covariance: SourceCovarianceJs,
}

impl From<CoreSourceCrlb> for SourceCrlbJs {
    fn from(value: CoreSourceCrlb) -> Self {
        Self {
            dop: value.dop.into(),
            covariance: value.covariance.into(),
        }
    }
}

fn parse_sensors(value: JsValue) -> Result<Vec<CoreSensor>, JsValue> {
    let sensors: Vec<SensorJs> = from_js(value, "sensors")?;
    Ok(sensors.into_iter().map(Into::into).collect())
}

fn parse_f64_array(value: JsValue, label: &str) -> Result<Vec<f64>, JsValue> {
    from_js(value, label)
}

/// An element of a list that is decoded in a later step.
#[derive(Deserialize)]
struct Kept(#[serde(deserialize_with = "crate::decode::kept")] JsValue);

/// The arrival times of each event. An error names the event.
fn parse_events(value: JsValue) -> Result<Vec<Vec<f64>>, JsValue> {
    let events: Vec<Kept> = from_js(value, "arrivalTimesS")?;
    events
        .into_iter()
        .enumerate()
        .map(|(index, Kept(times))| parse_f64_array(times, &format!("arrivalTimesS[{index}]")))
        .collect()
}

fn parse_loss(value: Option<&str>) -> Result<Loss, JsValue> {
    let Some(label) = value else {
        return Ok(Loss::default());
    };
    crate::fit_options::loss_from_label(label).ok_or_else(|| {
        type_error(&format!(
            "unknown loss {label:?}; expected linear, softL1, huber, cauchy, or arctan"
        ))
    })
}

fn parse_mode_parts(
    mode: Option<&str>,
    reference_sensor: Option<usize>,
) -> Result<CoreSourceSolveMode, JsValue> {
    if !matches!(mode, Some("tdoa" | "TDOA")) && !crate::error::agrees(&reference_sensor, &[0]) {
        return Err(type_error("referenceSensor needs mode \"tdoa\""));
    }
    match mode {
        None => Ok(CoreSourceSolveMode::default()),
        Some("toa" | "ToA" | "TOA") => Ok(CoreSourceSolveMode::Toa),
        Some("tdoa" | "TDOA") => Ok(CoreSourceSolveMode::Tdoa {
            reference_sensor: reference_sensor.unwrap_or(0),
        }),
        Some(other) => Err(type_error(&format!(
            "unknown source solve mode {other:?}; expected toa or tdoa"
        ))),
    }
}

fn parse_mode_value(value: JsValue) -> Result<CoreSourceSolveMode, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(CoreSourceSolveMode::default());
    }
    if let Some(label) = value.as_string() {
        return parse_mode_parts(Some(&label), None);
    }
    let mode: SourceSolveModeObjectJs = from_js(value, "source solve mode")?;
    parse_mode_parts(mode.mode.as_deref(), mode.reference_sensor)
}

fn parse_options(value: JsValue) -> Result<CoreSourceLocateConfig, JsValue> {
    let input = if value.is_undefined() || value.is_null() {
        SourceLocateOptionsJs::default()
    } else {
        from_js(value, "source locate options")?
    };
    let mut options = CoreSourceLocateOptions::default();
    options.mode = parse_mode_parts(input.mode.as_deref(), input.reference_sensor)?;
    options.loss = parse_loss(input.loss.as_deref())?;
    options.ftol = input.ftol;
    options.xtol = input.xtol;
    options.gtol = input.gtol;
    options.max_nfev = input.max_nfev;
    if let Some(timing_sigma_s) = input.timing_sigma_s {
        options.timing_sigma_s = timing_sigma_s;
    }
    if options.loss == Loss::Linear {
        crate::error::reject_unused(
            "the linear loss",
            &[stated(
                "fScaleS",
                crate::error::loss_scale(input.f_scale_s),
                &[options.f_scale_s],
            )],
        )?;
    }
    if let Some(f_scale_s) = input.f_scale_s {
        options.f_scale_s = f_scale_s;
    }
    let mut config = CoreSourceLocateConfig::from(options);
    if let Some(include_influence) = input.include_influence {
        config.include_influence = include_influence;
    }
    if let Some(subproblem) = crate::fit_options::parse_subproblem(input.subproblem)? {
        config.subproblem = subproblem;
    }
    Ok(config)
}

/// Return the plain mode value for absolute time-of-arrival solves.
#[wasm_bindgen(js_name = sourceSolveModeToa)]
pub fn source_solve_mode_toa() -> String {
    "toa".to_string()
}

/// Return the plain mode object for TDOA solves against `referenceSensor`.
#[wasm_bindgen(js_name = sourceSolveModeTdoa)]
pub fn source_solve_mode_tdoa(reference_sensor: f64) -> Result<JsValue, JsValue> {
    let reference_sensor = crate::error::index_arg(reference_sensor, "referenceSensor")?;

    to_js(&SourceSolveModeTdoaJs {
        mode: "tdoa",
        reference_sensor,
    })
}

/// Locate a source from sensor arrival times.
///
/// `sensors` is an array of `{ positionM, propagationSpeedMS? }`; each
/// `positionM` is a 2D or 3D Cartesian metre vector and all sensors must share
/// the same dimension. `arrivalTimesS` is an aligned seconds array,
/// `propagationSpeedMS` is the call-level speed in metres per second, and
/// `options` may include `mode`, `referenceSensor`, `timingSigmaS`, `loss`,
/// `fScaleS`, `ftol`, `xtol`, `gtol`, `maxNfev`, `subproblem`, and `includeInfluence`.
/// `includeInfluence` defaults to `true`; set it to `false` to skip the
/// per-sensor leave-one-out re-solves and return an empty `perSensorInfluence`
/// array without changing any other output. A solution whose cost, optimality,
/// condition number or GDOP is beyond the double range throws `RangeError`.
#[wasm_bindgen(js_name = locateSource)]
pub fn locate_source(
    sensors: JsValue,
    arrival_times_s: JsValue,
    propagation_speed_m_s: f64,
    options: JsValue,
) -> Result<JsValue, JsValue> {
    let sensors = parse_sensors(sensors)?;
    let arrival_times_s = parse_f64_array(arrival_times_s, "arrivalTimesS")?;
    let config = parse_options(options)?;
    let solution =
        core_locate_source_with(&sensors, &arrival_times_s, propagation_speed_m_s, &config)
            .map_err(source_error)?;
    to_js(&SourceSolutionJs::from(solution))
}

/// Locate many sources with one sensor array.
///
/// `arrivalTimesS` is an array with the arrival times of one event in each
/// element, a number array or a `Float64Array`. The other arguments are those of
/// `locateSource`, with the same defaults.
///
/// The result has one row per event, in the order of the events:
/// `{ ok: true, solution, error: null, detail: null }` with the solution that
/// `locateSource` returns for the event, bit for bit, or
/// `{ ok: false, solution: null, error, detail }` with the text of the exception
/// that it throws. `detail.name` is the class of that exception (`"RangeError"`,
/// `"TypeError"` or `"Error"`) and `detail.kind` its cause.
///
/// An event that cannot be solved, such as one with a wrong number of times or
/// with `NaN`, leaves the other rows as they are. A fault of the sensors, the speed
/// or an option that the solve finds, such as a negative `timingSigmaS`, is in every
/// row. An argument of the wrong type, an unknown option and an element of
/// `arrivalTimesS` that is no list of numbers throw, as in `locateSource`. No
/// events give an empty array, without a check of the values of the other
/// arguments.
///
/// The module has one thread, so the events are solved one after the other and
/// there is no `parallel` option.
#[wasm_bindgen(js_name = locateSourceBatch, unchecked_return_type = "SourceLocateBatchEntry[]")]
pub fn locate_source_batch(
    #[wasm_bindgen(unchecked_param_type = "readonly SourceSensor[]")] sensors: JsValue,
    #[wasm_bindgen(js_name = arrivalTimesS, unchecked_param_type = "ReadonlyArray<NumberArray>")]
    arrival_times_s: JsValue,
    #[wasm_bindgen(js_name = propagationSpeedMS)] propagation_speed_m_s: f64,
    #[wasm_bindgen(unchecked_optional_param_type = "SourceLocateOptions | null")] options: JsValue,
) -> Result<JsValue, JsValue> {
    let sensors = parse_sensors(sensors)?;
    let events = parse_events(arrival_times_s)?;
    let config = parse_options(options)?;
    let rows = core_locate_source_batch_serial(&sensors, &events, propagation_speed_m_s, &config);
    to_js(
        &rows
            .into_iter()
            .map(SourceBatchEntryJs::from)
            .collect::<Vec<_>>(),
    )
}

fn closed_form_initial_guess_impl(
    sensors: JsValue,
    arrival_times_s: JsValue,
    propagation_speed_m_s: f64,
    mode: JsValue,
) -> Result<JsValue, JsValue> {
    let sensors = parse_sensors(sensors)?;
    let arrival_times_s = parse_f64_array(arrival_times_s, "arrivalTimesS")?;
    let mode = parse_mode_value(mode)?;
    let guess =
        core_closed_form_initial_guess(&sensors, &arrival_times_s, propagation_speed_m_s, mode)
            .map_err(source_error)?;
    to_js(&SourceInitialGuessJs::from(guess))
}

/// Compute the closed-form spherical-intersection seed used by `locateSource`.
///
/// `mode` is `"toa"`, `"tdoa"`, or `{ mode: "tdoa", referenceSensor }`.
/// Per-sensor speed overrides are not used by the closed-form equations, but
/// they are used by `locateSource` during iterative refinement.
#[wasm_bindgen(js_name = closedFormInitialGuess)]
pub fn closed_form_initial_guess(
    sensors: JsValue,
    arrival_times_s: JsValue,
    propagation_speed_m_s: f64,
    mode: JsValue,
) -> Result<JsValue, JsValue> {
    closed_form_initial_guess_impl(sensors, arrival_times_s, propagation_speed_m_s, mode)
}

/// Deprecated alias for [`closed_form_initial_guess`].
///
/// @deprecated Use `closedFormInitialGuess` instead.
#[wasm_bindgen(js_name = chanHoInitialGuess)]
pub fn chan_ho_initial_guess(
    sensors: JsValue,
    arrival_times_s: JsValue,
    propagation_speed_m_s: f64,
    mode: JsValue,
) -> Result<JsValue, JsValue> {
    closed_form_initial_guess_impl(sensors, arrival_times_s, propagation_speed_m_s, mode)
}

/// Compute timing DOP for a proposed source position.
///
/// `sourcePositionM` is a 2D or 3D Cartesian metre vector in the same frame as
/// the sensors. The returned DOP values multiply timing sigma in seconds to
/// produce metres in the caller's Cartesian axes.
#[wasm_bindgen(js_name = sourceDop, unchecked_return_type = "SourceDop")]
pub fn source_dop(
    #[wasm_bindgen(unchecked_param_type = "readonly SourceSensor[]")] sensors: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumberArray")] source_position_m: JsValue,
    propagation_speed_m_s: f64,
) -> Result<JsValue, JsValue> {
    let sensors = parse_sensors(sensors)?;
    let source_position_m = parse_f64_array(source_position_m, "sourcePositionM")?;
    let dop = core_source_dop(&sensors, &source_position_m, propagation_speed_m_s)
        .map_err(source_error)?;
    to_js(&DopJs::from(dop))
}

/// Compute the timing Cramer-Rao lower bound for a proposed source position.
///
/// The covariance is `(H^T H)^-1 * timingSigmaS^2`; position blocks are square
/// metres and origin-time variance is square seconds.
#[wasm_bindgen(js_name = sourceCrlb, unchecked_return_type = "{ dop: SourceDop; covariance: SourceCovariance }")]
pub fn source_crlb(
    #[wasm_bindgen(unchecked_param_type = "readonly SourceSensor[]")] sensors: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumberArray")] source_position_m: JsValue,
    propagation_speed_m_s: f64,
    timing_sigma_s: f64,
) -> Result<JsValue, JsValue> {
    let sensors = parse_sensors(sensors)?;
    let source_position_m = parse_f64_array(source_position_m, "sourcePositionM")?;
    let crlb = core_source_crlb(
        &sensors,
        &source_position_m,
        propagation_speed_m_s,
        timing_sigma_s,
    )
    .map_err(source_error)?;
    to_js(&SourceCrlbJs::from(crlb))
}
