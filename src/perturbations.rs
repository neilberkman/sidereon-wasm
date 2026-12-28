//! The derivative of a state under a force, difference quotients of an acceleration and the
//! changes of the gravity field by the tides of the Earth.

use std::cell::RefCell;
use std::sync::Arc;

use nalgebra::Vector3;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

use sidereon_core::astro::error::PropagationError;
use sidereon_core::astro::forces::{self, ForceModel as CoreForceModel};
use sidereon_core::astro::integrators::DynamicsModel;
use sidereon_core::astro::propagator::api::PropagationContext as CoreContext;
use sidereon_core::astro::propagator::OrbitalDynamics;
use sidereon_core::astro::state::{CartesianState as CoreState, StateDerivative as CoreDerivative};

use crate::domain_error::propagation_error;
use crate::earth_orientation::{clone_propagation_context_from_js, PropagationContext};
use crate::error::{reject_unknown_keys, type_error};
use crate::force_model_input::{
    force_model_kind, parse_force_model_js, pole_tide_arg, solid_earth_tide_arg, stated_mu,
};
use crate::force_models::{AccelerationPartials, ForceModel};
use crate::frames::{polar_motion, TimeScales};
use crate::gravity_field::SphericalHarmonicCoefficient;
use crate::handles::copy_of;
use crate::marshal::vec3;
use crate::orbit_state::CartesianState;

#[wasm_bindgen(typescript_custom_section)]
const TS_PERTURBATIONS: &str = r#"
/** An acceleration in km/s^2, three numbers, at a state. The state is freed after the call. */
export type AccelerationFunction = (state: CartesianState) => ArrayLike<number>;

/** The inputs of a force model for `differenceQuotientPartials`. */
export interface DifferenceQuotientOptions {
  /** Values in place of those of the force model, in the order of `parameters()`. */
  parameters?: readonly number[] | Float64Array | null;
  context?: PropagationContext | null;
}
"#;

#[wasm_bindgen]
impl ForceModel {
    /// The force that the `forceModel` of a propagation states, such as
    /// `{ twoBody: false, zonal: "j2" }` or `{ twoBody: false, solidEarthTide: true }`.
    ///
    /// `muKm3S2` has the same meaning as in `propagateState`.
    #[wasm_bindgen(js_name = fromOptions)]
    pub fn from_options(
        #[wasm_bindgen(js_name = forceModel, unchecked_param_type = "NumericalForceModel")]
        force_model: JsValue,
        mu_km3_s2: Option<f64>,
    ) -> Result<ForceModel, JsValue> {
        let input = parse_force_model_js(&force_model)?
            .ok_or_else(|| type_error("forceModel must be a force-model name or object"))?;
        force_model_kind(Some(&input), stated_mu(mu_km3_s2)?)?
            .build()
            .map(|model| Self(Arc::from(model)))
            .map_err(propagation_error)
    }
}

/// The rates of a Cartesian state under a force.
#[wasm_bindgen]
pub struct StateDerivative(CoreDerivative);

#[wasm_bindgen]
impl StateDerivative {
    /// Rate of the position, km/s.
    #[wasm_bindgen(getter, js_name = positionRateKmS)]
    pub fn position_rate_km_s(&self) -> Vec<f64> {
        self.0.dpos_km_s.as_slice().to_vec()
    }

    /// Rate of the velocity, km/s^2.
    #[wasm_bindgen(getter, js_name = velocityRateKmS2)]
    pub fn velocity_rate_km_s2(&self) -> Vec<f64> {
        self.0.dvel_km_s2.as_slice().to_vec()
    }
}

/// The equations of motion that the integrators solve: the rates of `state` under `force`.
///
/// `asForceModel` of a `CompositeForceModel` gives the sum of several forces.
#[wasm_bindgen(js_name = stateDerivative)]
pub fn state_derivative(
    force: &ForceModel,
    state: &CartesianState,
    context: &PropagationContext,
) -> Result<StateDerivative, JsValue> {
    OrbitalDynamics {
        force_model: &*force.0,
    }
    .derivative(&state.0, &context.inner)
    .map(StateDerivative)
    .map_err(propagation_error)
}

struct Running {
    function: js_sys::Function,
    failure: Option<JsValue>,
}

thread_local! {
    /// The functions in use, the innermost last. A force model has to be `Send`, which a
    /// function of the caller is not.
    static FUNCTIONS: RefCell<Vec<Running>> = const { RefCell::new(Vec::new()) };
}

/// The acceleration of the innermost function in use.
struct FunctionForce;

impl FunctionForce {
    /// Runs `evaluate` with `function` as the force. An exception of the function is raised
    /// as it is.
    fn run<T>(
        function: js_sys::Function,
        evaluate: impl FnOnce(&Self) -> Result<T, PropagationError>,
    ) -> Result<T, JsValue> {
        FUNCTIONS.with(|running| {
            running.borrow_mut().push(Running {
                function,
                failure: None,
            })
        });
        let result = evaluate(&Self);
        let ended = FUNCTIONS.with(|running| running.borrow_mut().pop());
        match ended.and_then(|running| running.failure) {
            Some(failure) => Err(failure),
            None => result.map_err(propagation_error),
        }
    }

    fn call(state: &CoreState) -> Result<Vector3<f64>, JsValue> {
        let function = FUNCTIONS
            .with(|running| running.borrow().last().map(|last| last.function.clone()))
            .ok_or_else(|| type_error("no function is in use"))?;
        let handle = JsValue::from(CartesianState(*state));
        let given = function.call1(&JsValue::UNDEFINED, &handle);
        // The state of this call. A caller that has freed it already gets no error.
        if let Ok(free) = js_sys::Reflect::get(&handle, &JsValue::from_str("free")) {
            if let Some(free) = free.dyn_ref::<js_sys::Function>() {
                let _ = free.call0(&handle);
            }
        }
        let values: Vec<f64> = crate::decode::from_value(given?)
            .map_err(|error| type_error(&format!("the function must return numbers: {error}")))?;
        if values.len() != 3 {
            return Err(type_error("the function must return three numbers"));
        }
        Ok(Vector3::new(values[0], values[1], values[2]))
    }
}

impl CoreForceModel for FunctionForce {
    fn acceleration(
        &self,
        state: &CoreState,
        _context: &CoreContext,
    ) -> Result<Vector3<f64>, PropagationError> {
        Self::call(state).map_err(|error| {
            FUNCTIONS.with(|running| {
                if let Some(last) = running.borrow_mut().last_mut() {
                    last.failure.get_or_insert(error);
                }
            });
            PropagationError::ForceModelFailure("the function raised an exception".to_string())
        })
    }
}

/// The derivatives of an acceleration by position and velocity, as central difference
/// quotients.
///
/// `force` is a `ForceModel` or a function that takes a `CartesianState` and returns three
/// numbers in km/s^2. Every component of the state is moved by a millionth of the position
/// or the velocity, at least by 1 mm or 1 um/s. An exception of the function is raised as it
/// is. A function takes neither `parameters` nor `context`, so they are refused with one.
#[wasm_bindgen(js_name = differenceQuotientPartials)]
pub fn difference_quotient_partials(
    #[wasm_bindgen(unchecked_param_type = "ForceModel | AccelerationFunction")] force: JsValue,
    state: &CartesianState,
    #[wasm_bindgen(unchecked_optional_param_type = "DifferenceQuotientOptions | null")]
    options: JsValue,
) -> Result<AccelerationPartials, JsValue> {
    let absent = options.is_undefined() || options.is_null();
    let member = |name: &str| -> Result<Option<JsValue>, JsValue> {
        if absent {
            return Ok(None);
        }
        let value = js_sys::Reflect::get(&options, &JsValue::from_str(name))?;
        Ok((!value.is_undefined() && !value.is_null()).then_some(value))
    };
    if !absent {
        if !options.is_object() {
            return Err(type_error("options must be an object"));
        }
        reject_unknown_keys(&options, "options", &["parameters", "context"])?;
    }
    let (parameters, context) = (member("parameters")?, member("context")?);
    if let Some(function) = force.dyn_ref::<js_sys::Function>() {
        for (name, stated) in [("parameters", &parameters), ("context", &context)] {
            if stated.is_some() {
                return Err(type_error(&format!("{name} has no effect on a function")));
            }
        }
        return FunctionForce::run(function.clone(), |force| {
            forces::difference_quotient_partials(force, &[], &state.0, &CoreContext::new())
        })
        .map(AccelerationPartials);
    }
    let force: ForceModel = copy_of(&force, "force", "a ForceModel or a function", "")?;
    let parameters: Vec<f64> = match parameters {
        Some(values) => crate::decode::from_value(values)
            .map_err(|error| type_error(&format!("invalid parameters: {error}")))?,
        None => force
            .0
            .parameters()
            .into_iter()
            .map(|parameter| parameter.value)
            .collect(),
    };
    let context = match context {
        Some(context) => clone_propagation_context_from_js(&context)?,
        None => CoreContext::new(),
    };
    forces::difference_quotient_partials(&*force.0, &parameters, &state.0, &context)
        .map(AccelerationPartials)
        .map_err(propagation_error)
}

fn corrections(
    corrections: [forces::SphericalHarmonicCoefficient; 10],
) -> Vec<SphericalHarmonicCoefficient> {
    corrections
        .into_iter()
        .map(SphericalHarmonicCoefficient)
        .collect()
}

/// The change of the normalized coefficients of the gravity of the Earth by its solid tides
/// at TDB seconds from J2000, IERS Conventions (2010), section 6.2.1.
///
/// `context` has an orientation of the Earth, for the positions of the Sun and the Moon in
/// the rotating frame. The caller frees the coefficients.
#[wasm_bindgen(js_name = solidEarthTideCorrections)]
pub fn solid_earth_tide_corrections(
    epoch_tdb_seconds: f64,
    context: &PropagationContext,
    #[wasm_bindgen(unchecked_optional_param_type = "SolidEarthTideGravityInput | null")]
    tide: JsValue,
) -> Result<Vec<SphericalHarmonicCoefficient>, JsValue> {
    solid_earth_tide_arg(tide)?
        .coefficient_corrections_at_epoch(epoch_tdb_seconds, &context.inner)
        .map(corrections)
        .map_err(propagation_error)
}

/// The change of the normalized coefficients by the solid tides for stated positions of the
/// Sun and the Moon in the rotating frame, in kilometres.
///
/// It leaves out the corrections that depend on the frequency: these depend on the epoch,
/// and `solidEarthTideCorrections` gives them. `frequencyDependent: true` is therefore
/// refused. The caller frees the coefficients.
#[wasm_bindgen(js_name = solidEarthTideCorrectionsForBodies)]
pub fn solid_earth_tide_corrections_for_bodies(
    sun_itrf_km: &[f64],
    moon_itrf_km: &[f64],
    #[wasm_bindgen(unchecked_optional_param_type = "SolidEarthTideGravityInput | null")]
    tide: JsValue,
) -> Result<Vec<SphericalHarmonicCoefficient>, JsValue> {
    if tide.is_object() {
        let stated = js_sys::Reflect::get(&tide, &JsValue::from_str("frequencyDependent"))?;
        if stated.as_bool() == Some(true) {
            return Err(type_error(
                "frequencyDependent has no effect without an epoch",
            ));
        }
    }
    solid_earth_tide_arg(tide)?
        .coefficient_corrections_for_body_fixed_bodies(
            vec3("sunItrfKm", sun_itrf_km)?,
            vec3("moonItrfKm", moon_itrf_km)?,
        )
        .map(corrections)
        .map_err(propagation_error)
}

/// The change of the normalized coefficient of degree 2 and order 1 by the pole tide of the
/// Earth, IERS Conventions (2010), section 6.4.
#[wasm_bindgen(js_name = poleTideCorrection)]
pub fn pole_tide_correction(
    time_scales: &TimeScales,
    #[wasm_bindgen(js_name = polarMotion, unchecked_param_type = "PolarMotionInput")] pole: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "SolidEarthPoleTideGravityInput | null")]
    tide: JsValue,
) -> Result<SphericalHarmonicCoefficient, JsValue> {
    let pole = polar_motion(pole)?.ok_or_else(|| type_error("polarMotion is required"))?;
    pole_tide_arg(tide)?
        .coefficient_correction(*time_scales.core(), pole)
        .map(SphericalHarmonicCoefficient)
        .map_err(propagation_error)
}
