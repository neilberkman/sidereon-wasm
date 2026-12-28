use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

use sidereon_core::astro::covariance::RtnFrameError;
use sidereon_core::astro::relative::{
    absolute_from_relative as core_absolute_from_relative, cw_propagate as core_cw_propagate,
    cw_stm as core_cw_stm, lvlh_to_inertial_rotation as core_lvlh_to_inertial_rotation,
    mean_motion_circular as core_mean_motion_circular,
    mean_motion_from_state as core_mean_motion_from_state, relative_state as core_relative_state,
    ric_to_inertial_rotation as core_ric_to_inertial_rotation,
    rsw_to_inertial_rotation as core_rsw_to_inertial_rotation,
    rtn_to_inertial_rotation as core_rtn_to_inertial_rotation,
};
use sidereon_core::astro::state::CartesianState;

use crate::error::{engine_error, type_error};
use crate::marshal::{mat3_flat, vec3_finite};

#[wasm_bindgen(typescript_custom_section)]
const RELATIVE_STATE_TYPES: &str = r#"
export interface InertialStateInput {
  epochS: number;
  positionKm: Vec3;
  velocityKmS: Vec3;
}

export interface InertialStateValue {
  epochS: number;
  positionKm: [number, number, number];
  velocityKmS: [number, number, number];
}
"#;

#[derive(Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
struct StateInput {
    epoch_s: f64,
    position_km: Vec<f64>,
    velocity_km_s: Vec<f64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StateOutput {
    epoch_s: f64,
    position_km: [f64; 3],
    velocity_km_s: [f64; 3],
}

fn state_from_js(value: JsValue, name: &str) -> Result<CartesianState, JsValue> {
    let input: StateInput = crate::decode::from_value(value)
        .map_err(|e| type_error(&format!("invalid {name}: {e}")))?;
    let position = vec3_finite(&format!("{name}.positionKm"), &input.position_km)?;
    let velocity = vec3_finite(&format!("{name}.velocityKmS"), &input.velocity_km_s)?;
    Ok(CartesianState::new(input.epoch_s, position, velocity))
}

fn rtn_error(error: RtnFrameError) -> JsValue {
    match error {
        RtnFrameError::InvalidInput { field, reason } => engine_error(format!("{field}: {reason}")),
        other => engine_error(other.message()),
    }
}

/// An error of a call with two states names the state that it is about: the engine names
/// the members of every other state itself.
fn chief_error(error: RtnFrameError) -> JsValue {
    match error {
        RtnFrameError::InvalidInput { field, reason } if !field.contains('.') => {
            engine_error(format!("chief.{field}: {reason}"))
        }
        RtnFrameError::InvalidInput { .. } => rtn_error(error),
        other => engine_error(format!("chief: {}", other.message())),
    }
}

fn state_to_js(state: CartesianState) -> Result<JsValue, JsValue> {
    serde_wasm_bindgen::to_value(&StateOutput {
        epoch_s: state.epoch_tdb_seconds,
        position_km: state.position_array(),
        velocity_km_s: state.velocity_array(),
    })
    .map_err(|e| type_error(&e.to_string()))
}

fn chief_state(position_km: &[f64], velocity_km_s: &[f64]) -> Result<CartesianState, JsValue> {
    Ok(CartesianState::new(
        0.0,
        vec3_finite("positionKm", position_km)?,
        vec3_finite("velocityKmS", velocity_km_s)?,
    ))
}

#[wasm_bindgen(js_name = rswRotation)]
pub fn rsw_rotation(position_km: &[f64], velocity_km_s: &[f64]) -> Result<Vec<f64>, JsValue> {
    let state = chief_state(position_km, velocity_km_s)?;
    Ok(mat3_flat(
        &core_rsw_to_inertial_rotation(&state).map_err(rtn_error)?,
    ))
}

#[wasm_bindgen(js_name = rtnRotation)]
pub fn rtn_rotation(position_km: &[f64], velocity_km_s: &[f64]) -> Result<Vec<f64>, JsValue> {
    let state = chief_state(position_km, velocity_km_s)?;
    Ok(mat3_flat(
        &core_rtn_to_inertial_rotation(&state).map_err(rtn_error)?,
    ))
}

#[wasm_bindgen(js_name = ricRotation)]
pub fn ric_rotation(position_km: &[f64], velocity_km_s: &[f64]) -> Result<Vec<f64>, JsValue> {
    let state = chief_state(position_km, velocity_km_s)?;
    Ok(mat3_flat(
        &core_ric_to_inertial_rotation(&state).map_err(rtn_error)?,
    ))
}

#[wasm_bindgen(js_name = lvlhRotation)]
pub fn lvlh_rotation(position_km: &[f64], velocity_km_s: &[f64]) -> Result<Vec<f64>, JsValue> {
    let state = chief_state(position_km, velocity_km_s)?;
    Ok(mat3_flat(
        &core_lvlh_to_inertial_rotation(&state).map_err(rtn_error)?,
    ))
}

/// The state of the deputy relative to the chief in the rotating radial, transverse and
/// normal axes of the chief. The states have to be for one instant; the result carries the
/// epoch of the deputy.
#[wasm_bindgen(js_name = relativeState, unchecked_return_type = "InertialStateValue")]
pub fn relative_state(
    #[wasm_bindgen(unchecked_param_type = "InertialStateInput")] chief: JsValue,
    #[wasm_bindgen(unchecked_param_type = "InertialStateInput")] deputy: JsValue,
) -> Result<JsValue, JsValue> {
    let chief = state_from_js(chief, "chief")?;
    let deputy = state_from_js(deputy, "deputy")?;
    state_to_js(core_relative_state(&chief, &deputy).map_err(chief_error)?)
}

/// The inertial state of a deputy from its state relative to the chief: the inverse of
/// `relativeState` for the same chief. The result carries the epoch of the chief.
#[wasm_bindgen(js_name = absoluteFromRelative, unchecked_return_type = "InertialStateValue")]
pub fn absolute_from_relative(
    #[wasm_bindgen(unchecked_param_type = "InertialStateInput")] chief: JsValue,
    #[wasm_bindgen(unchecked_param_type = "InertialStateInput")] relative: JsValue,
) -> Result<JsValue, JsValue> {
    let chief = state_from_js(chief, "chief")?;
    let relative = state_from_js(relative, "relative")?;
    state_to_js(core_absolute_from_relative(&chief, &relative).map_err(chief_error)?)
}

/// Clohessy-Wiltshire state transition matrix over `dt_s` seconds at mean motion
/// `n_rad_s`: 36 row-major entries, each the double nearest to the exact value.
#[wasm_bindgen(js_name = cwStm)]
pub fn cw_stm(n_rad_s: f64, dt_s: f64) -> Result<Vec<f64>, JsValue> {
    let matrix = core_cw_stm(n_rad_s, dt_s).map_err(rtn_error)?;
    let mut out = Vec::with_capacity(36);
    for row in &matrix {
        out.extend_from_slice(row);
    }
    Ok(out)
}

/// Propagate a relative state by the closed-form Clohessy-Wiltshire solution.
/// Every component is the double nearest to the exact value.
#[wasm_bindgen(js_name = cwPropagate, unchecked_return_type = "InertialStateValue")]
pub fn cw_propagate(
    #[wasm_bindgen(unchecked_param_type = "InertialStateInput")] rel: JsValue,
    n_rad_s: f64,
    dt_s: f64,
) -> Result<JsValue, JsValue> {
    let rel = state_from_js(rel, "relativeState")?;
    state_to_js(core_cw_propagate(&rel, n_rad_s, dt_s).map_err(rtn_error)?)
}

#[wasm_bindgen(js_name = meanMotionCircular)]
pub fn mean_motion_circular(radius_km: f64) -> Result<f64, JsValue> {
    core_mean_motion_circular(radius_km).map_err(rtn_error)
}

#[wasm_bindgen(js_name = meanMotionFromState)]
pub fn mean_motion_from_state(position_km: &[f64], velocity_km_s: &[f64]) -> Result<f64, JsValue> {
    let state = chief_state(position_km, velocity_km_s)?;
    core_mean_motion_from_state(&state).map_err(rtn_error)
}
