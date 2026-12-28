//! State covariance propagation and STM transport.
//!
//! This module only marshals flat JS arrays into the core covariance transport
//! types. The STM construction, Phi P Phi^T transport, RTN frame handling, and
//! process-noise math all run in `sidereon_core`.

use serde::Deserialize;
use wasm_bindgen::prelude::*;

use sidereon_core::astro::covariance::{
    covariance6_km_to_m as core_covariance6_km_to_m,
    covariance6_m_to_km as core_covariance6_m_to_km,
    eci_to_rtn_covariance6 as core_eci_to_rtn_covariance6,
    interpolate_covariance_psd as core_interpolate_covariance_psd,
    rtn_to_eci_covariance6 as core_rtn_to_eci_covariance6, RtnFrameError,
};
use sidereon_core::astro::forces::{DragParameters, SpaceWeather};
use sidereon_core::astro::propagator::{
    transport_covariance, CovarianceFrame as CoreCovarianceFrame, CovariancePropagationOptions,
    CovarianceSegment, ForceModelKind, IntegratorOptions, LabeledCovariance6, ProcessNoise,
    StatePropagator, StateTransitionMatrix,
};
use sidereon_core::astro::state::CartesianState;

use crate::error::{engine_error, range_error, reject_unknown_keys, type_error};
use crate::force_model_input::{
    force_model_kind, integrator_kind, reject_drag_property, reject_object_property_keys,
    stated_mu, DragForms, ForceModelInput, IntegratorOptionsInput,
};
use crate::marshal::{covariance6_error, covariance6_flat, covariance6_from_flat, vec3_finite};

#[wasm_bindgen(typescript_custom_section)]
const COVARIANCE_TRANSPORT_TYPES: &str = r#"
/** One step of `transportCovariance`. The state rotates the process noise from the RTN frame. */
export interface CovarianceTransportSegment {
  /** 36 numbers, row-major 6-by-6. */
  stateTransitionMatrix: NumberArray;
  dtS: number;
  qRotationEpochS: number;
  qRotationPositionKm: Vec3;
  qRotationVelocityKmS: Vec3;
}

export interface CovarianceTransportOptions {
  /** All three components together; without the object there is no process noise. */
  processNoise?: { qRadialKm2S3: number; qTransverseKm2S3: number; qNormalKm2S3: number } | null;
}
"#;

#[wasm_bindgen(typescript_custom_section)]
const TS_COVARIANCE: &str = r#"
/** Request for `propagateCovariance`. */
export interface CovariancePropagationRequest extends IntegratorOptions {
    epochS: number;
    positionKm: Vec3;
    velocityKmS: Vec3;
    covariance: number[] | Float64Array;
    timesS: number[] | Float64Array;
    covarianceFrame?: "inertial" | "rtn" | null;
    outputFrame?: "inertial" | "rtn" | null;
    /** All three components together; without the object there is no process noise. */
    processNoise?: { qRadialKm2S3: number; qTransverseKm2S3: number; qNormalKm2S3: number } | null;
    forceModel?: "two_body" | "two_body_j2" | null;
    /**
     * "dp54" is Dormand-Prince 5(4) and "rk4" the fixed-step Runge-Kutta method.
     * Without it the method is IntegrationSelector.Automatic, Dormand-Prince
     * 8(5,3), which can also be stated as integrationSelector. That method takes
     * its first step and relative tolerance from the state and absTol and refuses
     * relTol and initialStepS, which "dp54" reads. "rk4" refuses absTol, relTol,
     * minStepS and maxStepS.
     */
    integrator?: "dp54" | "rk4" | null;
    muKm3S2?: number | null;
    drag?: NumericalDragOptions | null;
}
"#;

const COVARIANCE_PROPAGATION_REQUEST_KEYS: &[&str] = &[
    "epochS",
    "positionKm",
    "velocityKmS",
    "covariance",
    "timesS",
    "covarianceFrame",
    "outputFrame",
    "processNoise",
    "forceModel",
    "integrator",
    "absTol",
    "relTol",
    "initialStepS",
    "minStepS",
    "maxStepS",
    "maxSteps",
    "method",
    "integrationSelector",
    "muKm3S2",
    "drag",
];

const PROCESS_NOISE_KEYS: &[&str] = &["qRadialKm2S3", "qTransverseKm2S3", "qNormalKm2S3"];

fn rtn_frame_error(error: RtnFrameError) -> JsValue {
    match error {
        RtnFrameError::InvalidInput { field, reason } => {
            range_error(&format!("invalid input for {field}: {reason}"))
        }
        other => engine_error(other.message()),
    }
}

fn state_from_vectors(
    position_km: &[f64],
    velocity_km_s: &[f64],
) -> Result<CartesianState, JsValue> {
    Ok(CartesianState::new(
        0.0,
        vec3_finite("positionKm", position_km)?,
        vec3_finite("velocityKmS", velocity_km_s)?,
    ))
}

/// Convert a validated flat row-major 6x6 covariance from km²-based state
/// units to m²-based state units.
#[wasm_bindgen(js_name = covariance6KmToM)]
pub fn covariance6_km_to_m(covariance: &[f64]) -> Result<Vec<f64>, JsValue> {
    let covariance = covariance6_from_flat("covariance", covariance)?;
    core_covariance6_km_to_m(&covariance)
        .map(|covariance| covariance6_flat(&covariance))
        .map_err(|error| covariance6_error("covariance", error))
}

/// Convert a validated flat row-major 6x6 covariance from m²-based state
/// units to km²-based state units.
#[wasm_bindgen(js_name = covariance6MToKm)]
pub fn covariance6_m_to_km(covariance: &[f64]) -> Result<Vec<f64>, JsValue> {
    let covariance = covariance6_from_flat("covariance", covariance)?;
    core_covariance6_m_to_km(&covariance)
        .map(|covariance| covariance6_flat(&covariance))
        .map_err(|error| covariance6_error("covariance", error))
}

/// Interpolate two validated same-frame flat row-major 6x6 covariances with
/// the core PSD-preserving interpolation.
#[wasm_bindgen(js_name = interpolateCovariance6)]
pub fn interpolate_covariance6(
    covariance_a: &[f64],
    covariance_b: &[f64],
    u: f64,
) -> Result<Vec<f64>, JsValue> {
    let covariance_a = covariance6_from_flat("covarianceA", covariance_a)?;
    let covariance_b = covariance6_from_flat("covarianceB", covariance_b)?;
    core_interpolate_covariance_psd(&covariance_a, &covariance_b, u)
        .map(|covariance| covariance6_flat(&covariance))
        .map_err(|error| covariance6_error("covariance interpolation", error))
}

/// Transform a flat row-major 6x6 ECI state covariance into RTN coordinates.
/// Position is in km and velocity is in km/s.
#[wasm_bindgen(js_name = eciToRtnCovariance6)]
pub fn eci_to_rtn_covariance6(
    covariance: &[f64],
    position_km: &[f64],
    velocity_km_s: &[f64],
) -> Result<Vec<f64>, JsValue> {
    let covariance = covariance6_from_flat("covariance", covariance)?;
    let state = state_from_vectors(position_km, velocity_km_s)?;
    core_eci_to_rtn_covariance6(&covariance, &state)
        .map(|covariance| covariance6_flat(&covariance))
        .map_err(rtn_frame_error)
}

/// Transform a flat row-major 6x6 RTN state covariance into ECI coordinates.
/// Position is in km and velocity is in km/s.
#[wasm_bindgen(js_name = rtnToEciCovariance6)]
pub fn rtn_to_eci_covariance6(
    covariance: &[f64],
    position_km: &[f64],
    velocity_km_s: &[f64],
) -> Result<Vec<f64>, JsValue> {
    let covariance = covariance6_from_flat("covariance", covariance)?;
    let state = state_from_vectors(position_km, velocity_km_s)?;
    core_rtn_to_eci_covariance6(&covariance, &state)
        .map(|covariance| covariance6_flat(&covariance))
        .map_err(rtn_frame_error)
}

/// Frame a 6x6 state covariance is expressed in.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CovarianceFrame {
    Inertial,
    Rtn,
}

pub(crate) fn parse_frame(label: Option<&str>) -> Result<CoreCovarianceFrame, JsValue> {
    match label.unwrap_or("inertial") {
        "inertial" => Ok(CoreCovarianceFrame::Inertial),
        "rtn" => Ok(CoreCovarianceFrame::Rtn),
        other => Err(type_error(&format!(
            "invalid covariance frame {other:?}: expected \"inertial\" or \"rtn\""
        ))),
    }
}

fn frame_label(frame: CoreCovarianceFrame) -> &'static str {
    match frame {
        CoreCovarianceFrame::Inertial => "inertial",
        CoreCovarianceFrame::Rtn => "rtn",
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ProcessNoiseInput {
    q_radial_km2_s3: Option<f64>,
    q_transverse_km2_s3: Option<f64>,
    q_normal_km2_s3: Option<f64>,
}

/// No object is no process noise. An object states all three components.
pub(crate) fn process_noise(input: Option<ProcessNoiseInput>) -> Result<ProcessNoise, JsValue> {
    let Some(input) = input else {
        return Ok(ProcessNoise::None);
    };
    let component = |name: &str, value: Option<f64>| {
        value.ok_or_else(|| {
            type_error(&format!(
                "processNoise.{name} is missing: state qRadialKm2S3, qTransverseKm2S3 and \
                 qNormalKm2S3 together, 0 for a component without noise"
            ))
        })
    };
    Ok(ProcessNoise::RtnAccelerationPsd {
        q_radial_km2_s3: component("qRadialKm2S3", input.q_radial_km2_s3)?,
        q_transverse_km2_s3: component("qTransverseKm2S3", input.q_transverse_km2_s3)?,
        q_normal_km2_s3: component("qNormalKm2S3", input.q_normal_km2_s3)?,
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CovariancePropagationRequest {
    epoch_s: f64,
    position_km: Vec<f64>,
    velocity_km_s: Vec<f64>,
    covariance: Vec<f64>,
    times_s: Vec<f64>,
    #[serde(default)]
    covariance_frame: Option<String>,
    #[serde(default)]
    output_frame: Option<String>,
    #[serde(default)]
    process_noise: Option<ProcessNoiseInput>,
    #[serde(default)]
    force_model: Option<String>,
    #[serde(default)]
    integrator: Option<String>,
    #[serde(default)]
    abs_tol: Option<f64>,
    #[serde(default)]
    rel_tol: Option<f64>,
    #[serde(default)]
    initial_step_s: Option<f64>,
    #[serde(default)]
    min_step_s: Option<f64>,
    #[serde(default)]
    max_step_s: Option<f64>,
    #[serde(default)]
    max_steps: Option<u32>,
    #[serde(default)]
    method: Option<f64>,
    #[serde(default)]
    integration_selector: Option<f64>,
    #[serde(default)]
    mu_km3_s2: Option<f64>,
    #[serde(default)]
    drag: Option<DragInput>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct SpaceWeatherInput {
    f107: Option<f64>,
    f107a: Option<f64>,
    ap: Option<f64>,
}

impl SpaceWeatherInput {
    fn to_core(&self) -> SpaceWeather {
        let defaults = SpaceWeather::default();
        SpaceWeather {
            f107: self.f107.unwrap_or(defaults.f107),
            f107a: self.f107a.unwrap_or(defaults.f107a),
            ap: self.ap.unwrap_or(defaults.ap),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DragInput {
    #[serde(default)]
    bc_factor_m2_kg: Option<f64>,
    #[serde(default)]
    ballistic_coefficient_kg_m2: Option<f64>,
    #[serde(default)]
    cd: Option<f64>,
    #[serde(default)]
    area_m2: Option<f64>,
    #[serde(default)]
    mass_kg: Option<f64>,
    #[serde(default)]
    cutoff_altitude_km: Option<f64>,
    #[serde(default)]
    space_weather: SpaceWeatherInput,
}

impl DragInput {
    fn to_core(&self) -> Result<DragParameters, JsValue> {
        DragForms {
            bc_factor_m2_kg: self.bc_factor_m2_kg,
            ballistic_coefficient_kg_m2: self.ballistic_coefficient_kg_m2,
            cd: self.cd,
            area_m2: self.area_m2,
            mass_kg: self.mass_kg,
        }
        .parameters(
            self.space_weather.to_core(),
            self.cutoff_altitude_km,
            engine_error,
        )
    }
}

fn force_model(label: Option<&str>, mu_km3_s2: Option<f64>) -> Result<ForceModelKind, JsValue> {
    let mu_km3_s2 = stated_mu(mu_km3_s2)?;
    match label.unwrap_or("two_body") {
        "two_body" => Ok(match mu_km3_s2 {
            Some(mu_km3_s2) => ForceModelKind::TwoBody { mu_km3_s2 },
            None => ForceModelKind::two_body(),
        }),
        "two_body_j2" => force_model_kind(
            Some(&ForceModelInput::Label("two_body_j2".into())),
            mu_km3_s2,
        ),
        other => Err(type_error(&format!(
            "invalid forceModel {other:?}: expected \"two_body\" or \"two_body_j2\""
        ))),
    }
}

fn integrator_options(req: &CovariancePropagationRequest) -> Result<IntegratorOptions, JsValue> {
    let input = IntegratorOptionsInput {
        abs_tol: req.abs_tol,
        rel_tol: req.rel_tol,
        initial_step_s: req.initial_step_s,
        min_step_s: req.min_step_s,
        max_step_s: req.max_step_s,
        max_steps: req.max_steps,
        method: req.method,
        integration_selector: req.integration_selector,
    };
    let options = input
        .to_core(req.integrator.as_deref())?
        .with_dense_output(false);
    if !(options.initial_step.is_finite() && options.initial_step > 0.0) {
        return Err(range_error("initialStepS must be finite and positive"));
    }
    Ok(options)
}

/// Propagated state plus covariance nodes.
#[wasm_bindgen]
pub struct CovarianceEphemeris {
    times: Vec<f64>,
    positions: Vec<f64>,
    velocities: Vec<f64>,
    covariances: Vec<f64>,
    frame: CoreCovarianceFrame,
    inner: sidereon_core::astro::propagator::CovarianceEphemeris,
}

#[wasm_bindgen]
impl CovarianceEphemeris {
    #[wasm_bindgen(getter, js_name = timesS)]
    pub fn times_s(&self) -> Vec<f64> {
        self.times.clone()
    }

    #[wasm_bindgen(getter, js_name = positionKm)]
    pub fn position_km(&self) -> Vec<f64> {
        self.positions.clone()
    }

    #[wasm_bindgen(getter, js_name = velocityKmS)]
    pub fn velocity_km_s(&self) -> Vec<f64> {
        self.velocities.clone()
    }

    #[wasm_bindgen(getter)]
    pub fn covariance(&self) -> Vec<f64> {
        self.covariances.clone()
    }

    #[wasm_bindgen(getter)]
    pub fn frame(&self) -> String {
        frame_label(self.frame).to_string()
    }

    #[wasm_bindgen(getter, js_name = epochCount)]
    pub fn epoch_count(&self) -> usize {
        self.times.len()
    }

    #[wasm_bindgen(js_name = covarianceAt)]
    pub fn covariance_at(&self, epoch_tdb_seconds: f64) -> Result<Vec<f64>, JsValue> {
        self.inner
            .covariance_at(epoch_tdb_seconds)
            .map(|cov| covariance6_flat(&cov))
            .map_err(engine_error)
    }
}

/// Propagate an ECI Cartesian state and 6x6 covariance to requested epochs.
#[wasm_bindgen(js_name = propagateCovariance)]
pub fn propagate_covariance(
    #[wasm_bindgen(unchecked_param_type = "CovariancePropagationRequest")] request: JsValue,
) -> Result<CovarianceEphemeris, JsValue> {
    reject_unknown_keys(
        &request,
        "covariance propagation request",
        COVARIANCE_PROPAGATION_REQUEST_KEYS,
    )?;
    reject_object_property_keys(
        &request,
        "processNoise",
        "process noise",
        PROCESS_NOISE_KEYS,
    )?;
    reject_drag_property(&request)?;
    let req: CovariancePropagationRequest = crate::decode::part_from_value(request)
        .map_err(|e| type_error(&format!("invalid covariance propagation request: {e}")))?;
    let position = vec3_finite("positionKm", &req.position_km)?;
    let velocity = vec3_finite("velocityKmS", &req.velocity_km_s)?;
    let covariance = covariance6_from_flat("covariance", &req.covariance)?;
    let kind = integrator_kind(req.integrator.as_deref())?;

    let mut propagator = StatePropagator::new(
        req.epoch_s,
        position,
        velocity,
        force_model(req.force_model.as_deref(), req.mu_km3_s2)?,
        kind,
    )
    .with_options(integrator_options(&req)?);

    if let Some(drag) = &req.drag {
        let drag_params = drag.to_core()?;
        propagator = propagator.with_drag(drag_params);
    }

    let mut options = CovariancePropagationOptions::default();
    options.process_noise = process_noise(req.process_noise)?;
    options.output_frame = parse_frame(req.output_frame.as_deref())?;
    let inner = propagator
        .propagate_covariance(
            LabeledCovariance6 {
                covariance,
                frame: parse_frame(req.covariance_frame.as_deref())?,
            },
            &req.times_s,
            &options,
        )
        .map_err(engine_error)?;

    Ok(CovarianceEphemeris::from_core(inner, options.output_frame))
}

impl CovarianceEphemeris {
    pub(crate) fn from_core(
        inner: sidereon_core::astro::propagator::CovarianceEphemeris,
        frame: CoreCovarianceFrame,
    ) -> Self {
        let mut times = Vec::with_capacity(inner.len());
        let mut positions = Vec::with_capacity(inner.len() * 3);
        let mut velocities = Vec::with_capacity(inner.len() * 3);
        let mut covariances = Vec::with_capacity(inner.len() * 36);
        for node in inner.nodes() {
            times.push(node.state.epoch_tdb_seconds);
            positions.extend_from_slice(&node.state.position_array());
            velocities.extend_from_slice(&node.state.velocity_array());
            covariances.extend(covariance6_flat(&node.covariance));
        }

        Self {
            times,
            positions,
            velocities,
            covariances,
            frame,
            inner,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
struct TransportSegmentInput {
    state_transition_matrix: Vec<f64>,
    dt_s: f64,
    q_rotation_epoch_s: f64,
    q_rotation_position_km: Vec<f64>,
    q_rotation_velocity_km_s: Vec<f64>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct TransportRequest {
    process_noise: Option<ProcessNoiseInput>,
}

/// Covariances returned by explicit STM transport.
#[wasm_bindgen]
pub struct CovarianceTransportResult {
    covariances: Vec<f64>,
    node_count: usize,
}

#[wasm_bindgen]
impl CovarianceTransportResult {
    #[wasm_bindgen(getter)]
    pub fn covariance(&self) -> Vec<f64> {
        self.covariances.clone()
    }

    #[wasm_bindgen(getter, js_name = nodeCount)]
    pub fn node_count(&self) -> usize {
        self.node_count
    }
}

fn stm_from_flat(values: &[f64]) -> Result<StateTransitionMatrix, JsValue> {
    if values.len() != 36 {
        return Err(type_error(&format!(
            "stateTransitionMatrix must have length 36 (flat row-major 6-by-6), got {}",
            values.len()
        )));
    }
    let mut matrix = [[0.0_f64; 6]; 6];
    for (i, row) in matrix.iter_mut().enumerate() {
        for (j, cell) in row.iter_mut().enumerate() {
            *cell = values[i * 6 + j];
        }
    }
    Ok(matrix)
}

/// Transport a 6x6 covariance through caller-supplied STM segments.
#[wasm_bindgen(js_name = transportCovariance)]
pub fn transport_covariance_js(
    covariance: &[f64],
    #[wasm_bindgen(unchecked_param_type = "readonly CovarianceTransportSegment[]")]
    segments: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "CovarianceTransportOptions | null")]
    options: JsValue,
) -> Result<CovarianceTransportResult, JsValue> {
    let covariance0 = covariance6_from_flat("covariance", covariance)?;
    let segment_inputs: Vec<TransportSegmentInput> = crate::decode::from_value(segments)
        .map_err(|e| type_error(&format!("invalid covariance segments: {e}")))?;
    let options: TransportRequest = if options.is_undefined() || options.is_null() {
        TransportRequest::default()
    } else {
        crate::decode::from_value(options)
            .map_err(|e| type_error(&format!("invalid covariance transport options: {e}")))?
    };

    let mut core_segments = Vec::with_capacity(segment_inputs.len());
    for (index, input) in segment_inputs.iter().enumerate() {
        let position = vec3_finite(
            &format!("segments[{index}].qRotationPositionKm"),
            &input.q_rotation_position_km,
        )?;
        let velocity = vec3_finite(
            &format!("segments[{index}].qRotationVelocityKmS"),
            &input.q_rotation_velocity_km_s,
        )?;
        core_segments.push(CovarianceSegment {
            stm: stm_from_flat(&input.state_transition_matrix)?,
            dt_seconds: input.dt_s,
            q_rotation_state: CartesianState::new(input.q_rotation_epoch_s, position, velocity),
        });
    }

    let covariances = transport_covariance(
        covariance0,
        &core_segments,
        process_noise(options.process_noise)?,
    )
    .map_err(engine_error)?;
    let mut flat = Vec::with_capacity(covariances.len() * 36);
    for covariance in &covariances {
        flat.extend(covariance6_flat(covariance));
    }
    Ok(CovarianceTransportResult {
        covariances: flat,
        node_count: covariances.len(),
    })
}
