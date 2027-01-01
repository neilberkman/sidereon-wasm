//! Numerical orbit propagation. Marshals one idiomatic JS request object into
//! the core `StatePropagator` and returns the sampled ephemeris. The
//! force-model composition, integrator/option defaults, and the integration
//! itself all live in core: the binding only translates the request's selectors
//! and marshals the returned states back out.

use serde::Deserialize;
use std::sync::Arc;
use wasm_bindgen::prelude::*;

use sidereon_core::astro::forces::{ForceModel as CoreForceModel, SpaceWeatherSource};
use sidereon_core::astro::frames::orientation::TdbEarthOrientationProvider;
use sidereon_core::astro::propagator::api::PropagationContext;
use sidereon_core::astro::propagator::StatePropagator as CoreStatePropagator;
use sidereon_core::astro::state::CartesianState;

use crate::domain_error::propagation_error;
use crate::earth_orientation::PropagationContext as Context;
use crate::error::{range_error, reject_unknown_keys, type_error};
use crate::force_model_input::{
    force_model_kind, force_model_requires_body_fixed_frame, integrator_kind, reject_drag_property,
    reject_force_model_property, reject_integrator_options_property, reject_object_property_keys,
    stated_mu, DragInput, ForceModelInput, IntegratorOptionsInput,
};
use crate::force_models::ForceModel;
use crate::space_weather::{
    clone_space_weather_source_and_table_from_js, clone_space_weather_source_from_js,
};

/// Numerical propagation request:
/// `{ epochS, positionKm: [x, y, z], velocityKmS: [vx, vy, vz], timesS: [...] }`
/// plus the optional force-model / integrator / tolerance controls. Omitted
/// option fields fall back to the engine's `IntegratorOptions::default`, so the
/// binding holds no defaults of its own.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PropagateRequest {
    epoch_s: f64,
    position_km: Vec<f64>,
    velocity_km_s: Vec<f64>,
    times_s: Vec<f64>,
    #[serde(default)]
    force_model: Option<ForceModelInput>,
    #[serde(default)]
    integrator: Option<String>,
    /// Read from the same object as the other fields.
    #[serde(skip)]
    integrator_options: IntegratorOptionsInput,
    #[serde(default)]
    mu_km3_s2: Option<f64>,
    #[serde(default)]
    drag: Option<DragInput>,
}

const PROPAGATION_REQUEST_KEYS: &[&str] = &[
    "epochS",
    "positionKm",
    "velocityKmS",
    "timesS",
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
    "additionalForces",
    "context",
];

fn fixed3(values: &[f64], field: &str) -> Result<[f64; 3], JsValue> {
    if values.len() != 3 {
        return Err(type_error(&format!(
            "{field} must have exactly 3 elements, got {}",
            values.len()
        )));
    }
    Ok([values[0], values[1], values[2]])
}

/// Numerically propagate an ECI Cartesian state and sample it at a grid of
/// epochs.
///
/// `request` is a plain object; see the `PropagateStateRequest` TypeScript type.
/// Throws a `TypeError` for malformed input (wrong layout, unknown selector), a
/// `RangeError` for a non-positive initial step, and an `Error` if the engine's
/// propagation fails.
#[wasm_bindgen(js_name = propagateState, skip_typescript)]
pub fn propagate_state(
    #[wasm_bindgen(unchecked_param_type = "PropagateStateRequest")] request: JsValue,
    force_handles: Vec<ForceModel>,
    context: Option<Context>,
) -> Result<Ephemeris, JsValue> {
    let req = decode_request(request)?;
    let propagator = req.propagator(None)?;
    let default_context = default_ephemeris_context(&propagator);
    let context = context
        .as_ref()
        .map_or(&default_context, |context| &context.inner);
    sample_ephemeris(req.times_s, propagator, force_handles, context)
}

fn default_ephemeris_context(propagator: &CoreStatePropagator) -> PropagationContext {
    let context = PropagationContext::new();
    if force_model_requires_body_fixed_frame(&propagator.force_model) {
        context.with_body_fixed_frame_provider(Arc::new(TdbEarthOrientationProvider::new()))
    } else {
        context
    }
}

fn decode_request(request: JsValue) -> Result<PropagateRequest, JsValue> {
    reject_unknown_keys(&request, "propagation request", PROPAGATION_REQUEST_KEYS)?;
    reject_drag_property(&request)?;
    reject_force_model_property(&request, "forceModel")?;
    let invalid = |error| type_error(&format!("invalid propagation request: {error}"));
    let mut decoded: PropagateRequest =
        crate::decode::part_from_value(request.clone()).map_err(invalid)?;
    decoded.integrator_options = crate::decode::part_from_value(request).map_err(invalid)?;
    Ok(decoded)
}

fn core_forces(forces: Vec<ForceModel>) -> Vec<Arc<dyn CoreForceModel>> {
    forces.into_iter().map(|force| force.0).collect()
}

fn sample_ephemeris(
    times: Vec<f64>,
    propagator: CoreStatePropagator,
    additional_forces: Vec<ForceModel>,
    context: &PropagationContext,
) -> Result<Ephemeris, JsValue> {
    let states = propagator
        .ephemeris_with_additional_forces(&times, &core_forces(additional_forces), context)
        .map_err(propagation_error)?;
    Ok(Ephemeris::from_states(times, &states))
}

impl PropagateRequest {
    fn initial_state(&self) -> Result<CartesianState, JsValue> {
        Ok(CartesianState::new(
            self.epoch_s,
            fixed3(&self.position_km, "positionKm")?,
            fixed3(&self.velocity_km_s, "velocityKmS")?,
        ))
    }

    fn options(&self) -> Result<sidereon_core::astro::propagator::IntegratorOptions, JsValue> {
        let options = self
            .integrator_options
            .to_core(self.integrator.as_deref())?;
        if options.initial_step <= 0.0 {
            return Err(range_error("initialStepS must be positive"));
        }
        Ok(options)
    }

    fn propagator(
        &self,
        space_weather: Option<SpaceWeatherSource>,
    ) -> Result<CoreStatePropagator, JsValue> {
        if let (Some(drag), Some(source)) = (&self.drag, &space_weather) {
            drag.reject_space_weather(source)?;
        }
        Ok(CoreStatePropagator {
            initial: self.initial_state()?,
            force_model: force_model_kind(self.force_model.as_ref(), stated_mu(self.mu_km3_s2)?)?,
            integrator: integrator_kind(self.integrator.as_deref())?,
            options: self.options()?,
            drag: self.drag.as_ref().map(DragInput::to_core).transpose()?,
            space_weather,
        })
    }
}

/// Propagate using a per-epoch space weather source (table, optional policy, or fixed values)
/// for the configured drag model.
#[wasm_bindgen(js_name = propagateStateWithSpaceWeather, skip_typescript)]
pub fn propagate_state_with_space_weather(
    #[wasm_bindgen(unchecked_param_type = "SampledPropagationRequest")] request: JsValue,
    table: JsValue,
    context: &Context,
    policy: JsValue,
    force_handles: Vec<ForceModel>,
) -> Result<Ephemeris, JsValue> {
    let (source, _) = clone_space_weather_source_and_table_from_js(&table, policy)?;
    let request_context = js_sys::Reflect::get(&request, &JsValue::from_str("context"))?;
    if !request_context.is_undefined() && !request_context.is_null() {
        return Err(type_error(
            "state the context as an argument, not in the request",
        ));
    }
    let req = decode_request(request)?;
    let propagator = req.propagator(Some(source))?;
    sample_ephemeris(req.times_s, propagator, force_handles, &context.inner)
}

impl Ephemeris {
    fn from_states(times: Vec<f64>, states: &[CartesianState]) -> Self {
        let mut positions = Vec::with_capacity(states.len() * 3);
        let mut velocities = Vec::with_capacity(states.len() * 3);
        for state in states {
            positions.extend_from_slice(&state.position_array());
            velocities.extend_from_slice(&state.velocity_array());
        }

        Self {
            times,
            positions,
            velocities,
        }
    }
}

/// An ephemeris from numerical state-vector propagation: the requested output
/// epochs plus the Cartesian state at each. Arrays are flat row-major.
#[wasm_bindgen]
pub struct Ephemeris {
    times: Vec<f64>,
    positions: Vec<f64>,
    velocities: Vec<f64>,
}

#[wasm_bindgen]
impl Ephemeris {
    /// The output epochs (TDB seconds), as a `Float64Array` of length `epochCount`.
    #[wasm_bindgen(getter, js_name = timesS)]
    pub fn times_s(&self) -> Vec<f64> {
        self.times.clone()
    }

    /// ECI positions, km, flat `[x0, y0, z0, x1, ...]`, length `3 * epochCount`.
    #[wasm_bindgen(getter, js_name = positionKm)]
    pub fn position_km(&self) -> Vec<f64> {
        self.positions.clone()
    }

    /// ECI velocities, km/s, flat `[vx0, vy0, vz0, ...]`, length `3 * epochCount`.
    #[wasm_bindgen(getter, js_name = velocityKmS)]
    pub fn velocity_km_s(&self) -> Vec<f64> {
        self.velocities.clone()
    }

    /// The full state ephemeris as a flat row-major `Float64Array` of length
    /// `6 * epochCount`, each row `[x, y, z, vx, vy, vz]` (km, km/s).
    #[wasm_bindgen(getter)]
    pub fn states(&self) -> Vec<f64> {
        let n = self.times.len();
        let mut out = Vec::with_capacity(n * 6);
        for i in 0..n {
            out.extend_from_slice(&self.positions[i * 3..i * 3 + 3]);
            out.extend_from_slice(&self.velocities[i * 3..i * 3 + 3]);
        }
        out
    }

    /// Number of output epochs.
    #[wasm_bindgen(getter, js_name = epochCount)]
    pub fn epoch_count(&self) -> usize {
        self.times.len()
    }
}

/// Continuous GCRF output from DP5(4) numerical propagation.
#[wasm_bindgen]
#[derive(Clone)]
pub struct DenseOutput(pub(crate) Arc<sidereon_core::astro::propagator::dense_output::DenseOutput>);

#[wasm_bindgen]
impl DenseOutput {
    /// `[start, end]` in TDB seconds past J2000, or `undefined` for empty output.
    #[wasm_bindgen(js_name = coverageTdbSeconds)]
    pub fn coverage_tdb_seconds(&self) -> Option<Vec<f64>> {
        self.0
            .coverage_tdb_seconds()
            .map(|(start, end)| vec![start, end])
    }

    /// The state at TDB seconds from J2000 between the steps. A time outside
    /// `coverageTdbSeconds` throws a `RangeError`.
    #[wasm_bindgen(js_name = stateAt)]
    pub fn state_at(
        &self,
        epoch_tdb_seconds: f64,
    ) -> Result<crate::orbit_state::CartesianState, JsValue> {
        self.0
            .eval(epoch_tdb_seconds)
            .map(crate::orbit_state::CartesianState)
            .map_err(|error| range_error(&error.to_string()))
    }
}

/// Final Cartesian state and optional continuous output of numerical propagation.
#[wasm_bindgen]
pub struct PropagationResult {
    final_state: CartesianState,
    dense: Option<DenseOutput>,
    points: Vec<sidereon_core::astro::propagator::PropagationPoint>,
    stats: sidereon_core::astro::propagator::PropagationStats,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct PropagationStatsObject {
    accepted_steps: u32,
    rejected_steps: u32,
    evaluations: u32,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct PropagationPointObject {
    epoch_tdb_seconds: f64,
    position_km: [f64; 3],
    velocity_km_s: [f64; 3],
}

impl From<sidereon_core::astro::propagator::PropagationResult> for PropagationResult {
    fn from(result: sidereon_core::astro::propagator::PropagationResult) -> Self {
        Self {
            final_state: result.final_state,
            dense: result.dense.map(|output| DenseOutput(Arc::new(output))),
            points: result.points,
            stats: result.stats,
        }
    }
}

#[wasm_bindgen]
impl PropagationResult {
    /// Cartesian state at the requested TDB epoch.
    #[wasm_bindgen(getter, js_name = finalState)]
    pub fn final_state(&self) -> crate::orbit_state::CartesianState {
        crate::orbit_state::CartesianState(self.final_state)
    }

    /// The initial state and, with `denseOutput: true`, the state at the end of
    /// every accepted integration step; without it, the initial and final states.
    #[wasm_bindgen(getter, unchecked_return_type = "PropagationPoint[]")]
    pub fn points(&self) -> Result<JsValue, JsValue> {
        let points: Vec<_> = self
            .points
            .iter()
            .map(|point| PropagationPointObject {
                epoch_tdb_seconds: point.epoch_tdb_seconds,
                position_km: point.position_km,
                velocity_km_s: point.velocity_km_s,
            })
            .collect();
        crate::error::to_plain_js(&points, "the propagation points")
    }

    /// How many steps the integrator took and rejected, and how often it evaluated the
    /// forces.
    #[wasm_bindgen(getter, unchecked_return_type = "PropagationStats")]
    pub fn stats(&self) -> Result<JsValue, JsValue> {
        crate::error::to_plain_js(
            &PropagationStatsObject {
                accepted_steps: self.stats.accepted_steps,
                rejected_steps: self.stats.rejected_steps,
                evaluations: self.stats.evaluations,
            },
            "the propagation statistics",
        )
    }

    /// Continuous output with `denseOutput: true` and Dormand–Prince 5(4).
    /// Dormand–Prince 8(5,3), which is the automatic choice, has none:
    /// `undefined`. Its accepted steps are in `points`.
    #[wasm_bindgen(getter)]
    pub fn dense(&self) -> Option<DenseOutput> {
        self.dense.clone()
    }
}

/// Numerical propagator with a built-in force configuration.
#[wasm_bindgen]
pub struct StatePropagator(CoreStatePropagator);

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct StatePropagatorOptions {
    force_model: Option<ForceModelInput>,
    integrator: Option<String>,
    integrator_options: Option<IntegratorOptionsInput>,
    drag: Option<DragInput>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct CovarianceContextOptions {
    covariance_frame: Option<String>,
    output_frame: Option<String>,
    process_noise: Option<crate::covariance::ProcessNoiseInput>,
}

#[wasm_bindgen]
impl StatePropagator {
    /// Configure gravity, integration and optional drag for an initial Cartesian state.
    #[wasm_bindgen(constructor)]
    pub fn new(
        initial: &crate::orbit_state::CartesianState,
        #[wasm_bindgen(unchecked_optional_param_type = "StatePropagatorOptions | null")]
        input: JsValue,
    ) -> Result<Self, JsValue> {
        let space_weather = if !(input.is_null() || input.is_undefined()) {
            reject_unknown_keys(
                &input,
                "state propagator options",
                &[
                    "forceModel",
                    "integrator",
                    "integratorOptions",
                    "drag",
                    "spaceWeather",
                ],
            )?;
            reject_force_model_property(&input, "forceModel")?;
            reject_drag_property(&input)?;
            reject_integrator_options_property(&input)?;
            let sw_val = js_sys::Reflect::get(&input, &JsValue::from_str("spaceWeather"))?;
            if sw_val.is_undefined() || sw_val.is_null() {
                None
            } else {
                Some(clone_space_weather_source_from_js(&sw_val)?)
            }
        } else {
            None
        };
        let options: Option<StatePropagatorOptions> = crate::decode::part_from_value(input)
            .map_err(|error| type_error(&format!("invalid state propagator options: {error}")))?;
        let options = options.unwrap_or_default();
        let mut propagator = CoreStatePropagator::new(
            initial.0.epoch_tdb_seconds,
            initial.0.position_array(),
            initial.0.velocity_array(),
            force_model_kind(options.force_model.as_ref(), None)?,
            integrator_kind(options.integrator.as_deref())?,
        )
        .with_options(
            options
                .integrator_options
                .unwrap_or_default()
                .to_core(options.integrator.as_deref())?,
        );
        if let Some(drag) = options.drag {
            if let Some(source) = &space_weather {
                drag.reject_space_weather(source)?;
            }
            propagator = propagator.with_drag(drag.to_core()?);
        }
        if let Some(sw) = space_weather {
            propagator = propagator.with_space_weather(sw);
            propagator
                .force_model_with_drag()
                .map_err(propagation_error)?;
        }
        Ok(Self(propagator))
    }

    /// Propagate to TDB seconds past J2000 using the configured forces and integrator.
    #[wasm_bindgen(js_name = propagateTo)]
    pub fn propagate_to(
        &self,
        epoch_tdb_seconds: f64,
        #[wasm_bindgen(unchecked_optional_param_type = "StatePropagationOptions | null")]
        options: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "ForceModel[]")] force_handles: Option<
            Vec<ForceModel>,
        >,
    ) -> Result<PropagationResult, JsValue> {
        self.propagate_to_in_context(
            epoch_tdb_seconds,
            options,
            force_handles.unwrap_or_default(),
            &PropagationContext::new(),
        )
    }

    /// Propagate to TDB seconds past J2000 with an explicit propagation context.
    #[wasm_bindgen(js_name = propagateToWithContext)]
    pub fn propagate_to_with_context(
        &self,
        epoch_tdb_seconds: f64,
        context: &Context,
        #[wasm_bindgen(unchecked_optional_param_type = "StatePropagationOptions | null")]
        options: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "ForceModel[]")] force_handles: Option<
            Vec<ForceModel>,
        >,
    ) -> Result<PropagationResult, JsValue> {
        self.propagate_to_in_context(
            epoch_tdb_seconds,
            options,
            force_handles.unwrap_or_default(),
            &context.inner,
        )
    }

    /// Set a per-epoch space-weather source (table, `{ table, policy }`, or fixed
    /// `{ f107?, f107a?, ap? }` values) for the configured drag.
    #[wasm_bindgen(js_name = setSpaceWeather)]
    pub fn set_space_weather(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "SpaceWeatherSourceInput")] source: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "SpaceWeatherPolicyInput | null")]
        policy: JsValue,
    ) -> Result<(), JsValue> {
        let (core_source, _) = clone_space_weather_source_and_table_from_js(&source, policy)?;
        let previous = self.0.space_weather.replace(core_source);
        if let Err(error) = self.0.force_model_with_drag() {
            self.0.space_weather = previous;
            return Err(propagation_error(error));
        }
        Ok(())
    }

    /// Evaluate Cartesian states at absolute TDB epochs.
    #[wasm_bindgen(js_name = ephemerisWithContext)]
    pub fn ephemeris_with_context(
        &self,
        epochs_tdb_seconds: &[f64],
        context: &Context,
        #[wasm_bindgen(unchecked_optional_param_type = "readonly ForceModel[] | null")]
        additional_forces: Option<Vec<ForceModel>>,
    ) -> Result<Vec<crate::orbit_state::CartesianState>, JsValue> {
        self.0
            .ephemeris_with_additional_forces(
                epochs_tdb_seconds,
                &core_forces(additional_forces.unwrap_or_default()),
                &context.inner,
            )
            .map(|states| {
                states
                    .into_iter()
                    .map(crate::orbit_state::CartesianState)
                    .collect()
            })
            .map_err(propagation_error)
    }

    /// Evaluate the flat row-major state transition matrix at an absolute TDB epoch.
    #[wasm_bindgen(js_name = stateTransitionMatrixToWithContext)]
    pub fn state_transition_matrix_to_with_context(
        &self,
        epoch_tdb_seconds: f64,
        context: &Context,
    ) -> Result<Vec<f64>, JsValue> {
        self.0
            .state_transition_matrix_to_with_context(epoch_tdb_seconds, &context.inner)
            .map(|matrix| matrix.into_iter().flatten().collect())
            .map_err(propagation_error)
    }

    /// Propagate a state covariance and optional process noise over absolute TDB epochs.
    #[wasm_bindgen(js_name = propagateCovarianceWithContext)]
    pub fn propagate_covariance_with_context(
        &self,
        covariance: &[f64],
        epochs_tdb_seconds: &[f64],
        context: &Context,
        #[wasm_bindgen(unchecked_optional_param_type = "CovarianceContextOptions | null")]
        options: JsValue,
    ) -> Result<crate::covariance::CovarianceEphemeris, JsValue> {
        use sidereon_core::astro::propagator::{CovariancePropagationOptions, LabeledCovariance6};
        if !options.is_null() && !options.is_undefined() {
            reject_unknown_keys(
                &options,
                "covariance options",
                &["covarianceFrame", "outputFrame", "processNoise"],
            )?;
            reject_object_property_keys(
                &options,
                "processNoise",
                "process noise",
                &["qRadialKm2S3", "qTransverseKm2S3", "qNormalKm2S3"],
            )?;
        }
        let input: Option<CovarianceContextOptions> = crate::decode::part_from_value(options)
            .map_err(|error| type_error(&format!("invalid covariance options: {error}")))?;
        let input = input.unwrap_or_default();
        let covariance = crate::marshal::covariance6_from_flat("covariance", covariance)?;
        let frame = crate::covariance::parse_frame(input.covariance_frame.as_deref())?;
        let mut options = CovariancePropagationOptions::default();
        options.process_noise = crate::covariance::process_noise(input.process_noise)?;
        options.output_frame = crate::covariance::parse_frame(input.output_frame.as_deref())?;
        self.0
            .propagate_covariance_with_context(
                LabeledCovariance6 { covariance, frame },
                epochs_tdb_seconds,
                &options,
                &context.inner,
            )
            .map(|result| {
                crate::covariance::CovarianceEphemeris::from_core(result, options.output_frame)
            })
            .map_err(propagation_error)
    }

    /// Propagate inertial state and covariance over a relative span in seconds.
    #[wasm_bindgen(js_name = propagateStateWithCovarianceWithContext, unchecked_return_type = "StateWithCovariance")]
    pub fn propagate_state_with_covariance_with_context(
        &self,
        covariance: &[f64],
        span_seconds: f64,
        context: &Context,
    ) -> Result<JsValue, JsValue> {
        let covariance = crate::marshal::covariance6_from_flat("covariance", covariance)?;
        let (state, covariance) = self
            .0
            .propagate_state_with_covariance_with_context(covariance, span_seconds, &context.inner)
            .map_err(propagation_error)?;
        crate::error::result_object(
            &[
                ("state", &crate::orbit_state::CartesianState(state).into()),
                (
                    "covariance",
                    &js_sys::Float64Array::from(
                        crate::marshal::covariance6_flat(&covariance).as_slice(),
                    )
                    .into(),
                ),
            ],
            "state and covariance",
        )
    }
}

impl StatePropagator {
    fn propagate_to_in_context(
        &self,
        epoch_tdb_seconds: f64,
        input: JsValue,
        additional_forces: Vec<ForceModel>,
        context: &PropagationContext,
    ) -> Result<PropagationResult, JsValue> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct StatePropagationOptionsInput {
            dense_output: Option<bool>,
        }

        if !input.is_null() && !input.is_undefined() {
            reject_unknown_keys(
                &input,
                "state propagation options",
                &["denseOutput", "additionalForces"],
            )?;
        }
        let options: Option<StatePropagationOptionsInput> = crate::decode::part_from_value(input)
            .map_err(|error| {
            type_error(&format!("invalid state propagation options: {error}"))
        })?;
        let mut integrator_options = self.0.options;
        if let Some(dense_output) = options.and_then(|options| options.dense_output) {
            integrator_options.dense_output = dense_output;
        }
        let propagator = CoreStatePropagator {
            initial: self.0.initial,
            force_model: self.0.force_model,
            integrator: self.0.integrator,
            options: integrator_options,
            drag: self.0.drag,
            space_weather: self.0.space_weather.clone(),
        };
        propagator
            .propagate_to_with_additional_forces(
                epoch_tdb_seconds,
                &core_forces(additional_forces),
                context,
            )
            .map(PropagationResult::from)
            .map_err(propagation_error)
    }
}

#[wasm_bindgen(typescript_custom_section)]
const PROPAGATION_TYPES: &str = r#"
declare const denseOutputHandle: unique symbol;

/** Continuous output is an opaque handle returned by PropagationResult. */
export interface DenseOutput {
    readonly [denseOutputHandle]: never;
}

/** `relTol` and `initialStepS` are refused without `integrator` or `method`, whose method does not read them. */
interface SampledPropagationRequest extends IntegratorOptions {
    epochS: number;
    positionKm: Vec3;
    velocityKmS: Vec3;
    timesS: number[] | Float64Array;
    /** `"dp54"` is Dormand–Prince 5(4). Without it the method is chosen automatically, Dormand–Prince 8(5,3). */
    integrator?: "rk4" | "dp54" | null;
    drag?: NumericalDragOptions | null;
    forceModel?: NumericalForceModel | null;
    /**
     * Gravitational parameter in km^3/s^2 for `"two_body"`, `"two_body_j2"` and
     * the two-body gravity of a composite. The Earth Phase A and Earth Phase B
     * force models have their own gravitational parameter and refuse another
     * value here. In a composite the other components keep their own values. A
     * different value in the `forceModel` object is refused.
     */
    muKm3S2?: number | null;
    /** Forces summed after the configured gravity and drag, in array order. */
    additionalForces?: readonly ForceModel[] | null;
}

/** Cartesian trajectory input with optional gravity, drag, context and additional forces. */
export interface PropagateStateRequest extends SampledPropagationRequest {
    context?: PropagationContext | null;
}

/**
 * Sample a numerical trajectory at the requested TDB epochs.
 */
export function propagateState(request: PropagateStateRequest): Ephemeris;

/** Sample a trajectory using table-driven or policy-controlled atmospheric drag. */
export function propagateStateWithSpaceWeather(
    request: SampledPropagationRequest,
    table: SpaceWeatherSourceInput,
    context: PropagationContext,
    policy?: SpaceWeatherPolicyInput | null,
): Ephemeris;

/** The state at the end of an integration step. */
export interface PropagationPoint {
    epochTdbSeconds: number;
    positionKm: [number, number, number];
    velocityKmS: [number, number, number];
}

/** The work of an integrator. A method with a fixed step rejects none. */
export interface PropagationStats {
    acceptedSteps: number;
    rejectedSteps: number;
    /** Evaluations of the forces, also those of rejected steps. */
    evaluations: number;
}

/** Options for a propagation that returns a final state and optional dense output. */
export interface StatePropagationOptions {
    /**
     * Retain every accepted step in `points`, and with Dormand–Prince 5(4) the
     * continuous solution in `dense`. Dormand–Prince 8(5,3), which is the
     * automatic choice, has no continuous solution: state
     * `method: IntegrationMethod.DormandPrince54` for one.
     */
    denseOutput?: boolean | null;
    /** Forces summed after the configured gravity and drag, in array order. */
    additionalForces?: readonly ForceModel[] | null;
}

/** Force and integration configuration for a numerical propagator. */
export interface StatePropagatorOptions {
    forceModel?: NumericalForceModel | null;
    /** `"dp54"` is Dormand–Prince 5(4). Without it the method is chosen automatically, Dormand–Prince 8(5,3). */
    integrator?: "rk4" | "dp54" | null;
    integratorOptions?: IntegratorOptions | null;
    drag?: NumericalDragOptions | null;
    spaceWeather?: SpaceWeatherSourceInput | null;
}

/** Options for transporting an initial state covariance. */
export interface CovarianceContextOptions {
    covarianceFrame?: "inertial" | "rtn" | null;
    outputFrame?: "inertial" | "rtn" | null;
    /** All three components together; without the object there is no process noise. */
    processNoise?: { qRadialKm2S3: number; qTransverseKm2S3: number; qNormalKm2S3: number } | null;
}

/** A propagated inertial state and its row-major 6-by-6 covariance. */
export interface StateWithCovariance {
    state: CartesianState;
    covariance: Float64Array;
}
"#;
