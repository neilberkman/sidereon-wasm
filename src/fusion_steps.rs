//! The steps of the inertial filter, each as a call of its own: the error-state model, the
//! prediction of the covariance and one correction with rows of the caller.

use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

use sidereon_core::fusion::{
    self as core_fusion, apply_closed_loop_error, ekf_correct_closed_loop,
    error_state_process_noise_discrete, linearize_error_state_ecef_with_imu_to_body,
    ukf_correct_closed_loop, EkfCorrection, ErrorStateImuKinematics, ErrorStateLayout,
};
use sidereon_core::inertial::NavState;

use crate::error::type_error;
use crate::fusion::{
    build_nav_state, filter_state_from_parts, flat_mat3, fusion_error, mat3_flat, parse_imu_spec,
    parse_layout, parse_ukf_options, parse_update_options, to_js, vec3, EkfReportJs, ImuSpecInput,
    NavStateInput, UkfUpdateOptionsInput, UpdateOptionsInput,
};

#[wasm_bindgen(typescript_custom_section)]
const TYPES: &str = r#"
/** The number of errors: 15 for position, velocity, attitude and the two biases, 21 with the scale factors. */
export type FusionErrorStateLayout = "fifteen" | "15" | "twentyOne" | "twenty_one" | "21";

/** What the inertial unit measures, in body axes and without its biases. */
export interface FusionImuKinematics {
  specificForceBodyMps2: NumberArray;
  angularRateBodyRps: NumberArray;
}

export interface FusionLinearizationOptions {
  /** Defaults to `"fifteen"`. */
  layout?: FusionErrorStateLayout | null;
  /** Turns the axes of the unit into those of the body. 9 numbers, row-major. The axes are the same when left out. */
  imuToBodyDcm?: NumberArray | null;
}

/** The error-state model of one prediction. */
export interface FusionErrorStateLinearization {
  /** System matrix of the errors in continuous time. */
  systemMatrix: number[][];
  /** Transition matrix over `dtS`, to the second order. */
  transitionMatrix: number[][];
  /** Covariance of the process noise over `dtS`. */
  processNoise: number[][];
  dtS: number;
  /** Specific force in Earth-fixed axes. */
  specificForceEcefMps2: [number, number, number];
}

/** A navigation state. A `FusionState` is one: further properties are ignored, and so is a misspelled optional one. */
export type FusionNavState = FusionInitialState;

export interface FusionNavStateResult {
  tJ2000S: number;
  positionEcefM: [number, number, number];
  velocityEcefMps: [number, number, number];
  /** 9 numbers, row-major. */
  attitudeBodyToEcef: number[];
  accelBiasMps2: [number, number, number];
  gyroBiasRps: [number, number, number];
}

/** A state with its covariance. A `FusionState` is one: further properties are ignored, and so is a misspelled optional one. */
export interface FusionCorrectionState extends FusionInitialState {
  /** One row and column for each error; the number tells the layout. */
  covariance: MatrixRows;
  accelScaleFactor?: NumberArray | null;
  gyroScaleFactor?: NumberArray | null;
}

/** The rows of one correction. */
export interface FusionCorrectionRows {
  /** The measurement minus its prediction. */
  innovation: NumberArray;
  /** One row for each innovation, one column for each error. */
  design: MatrixRows;
  /** Positive definite. */
  measurementCovariance: MatrixRows;
}

export interface FusionCorrection {
  /** The corrected state, or the one of the argument where a gate refused the rows. */
  state: Omit<FusionState, "lastBodyRateWrtEcefRps">;
  report: FusionUpdate["ekf"];
}
"#;

type Matrix = Vec<Vec<f64>>;

fn matrix(value: JsValue, name: &str) -> Result<Matrix, JsValue> {
    let rows: Matrix = crate::decode::from_value(value)
        .map_err(|e| type_error(&format!("invalid {name}: {e}")))?;
    if rows.iter().any(|row| row.len() != rows[0].len()) {
        return Err(type_error(&format!("the rows of {name} differ in length")));
    }
    Ok(rows)
}

fn square(value: JsValue, name: &str, dimension: Option<usize>) -> Result<Matrix, JsValue> {
    let rows = matrix(value, name)?;
    let dimension = dimension.unwrap_or(rows.len());
    if rows.len() != dimension || rows.iter().any(|row| row.len() != dimension) {
        return Err(type_error(&format!(
            "{name} must have {dimension} rows of {dimension} numbers"
        )));
    }
    Ok(rows)
}

/// Whether a filter covariance of any size is symmetric and positive semidefinite up to
/// rounding errors, as [`GnssInsFilter`] requires it.
#[wasm_bindgen(js_name = fusionCovarianceIsPositiveSemidefinite)]
pub fn fusion_covariance_is_positive_semidefinite(
    #[wasm_bindgen(unchecked_param_type = "MatrixRows")] covariance: JsValue,
) -> Result<bool, JsValue> {
    let covariance = square(covariance, "covariance", None)?;
    core_fusion::covariance_is_positive_semidefinite(&covariance).map_err(fusion_error)
}

/// The covariance made exactly symmetric and without negative eigenvalues of the size of a
/// rounding error. A larger negative eigenvalue throws.
#[wasm_bindgen(js_name = reprojectFusionCovariance, unchecked_return_type = "number[][]")]
pub fn reproject_fusion_covariance(
    #[wasm_bindgen(unchecked_param_type = "MatrixRows")] covariance: JsValue,
) -> Result<JsValue, JsValue> {
    let mut covariance = square(covariance, "covariance", None)?;
    core_fusion::reproject_covariance_psd(&mut covariance, "covariance").map_err(fusion_error)?;
    to_js(&covariance)
}

fn nav_state(value: JsValue) -> Result<NavState, JsValue> {
    let input: NavStateInput = crate::decode::part_from_value(value)
        .map_err(|e| type_error(&format!("invalid navigation state: {e}")))?;
    build_nav_state(input)
}

fn imu_spec(value: JsValue) -> Result<sidereon_core::inertial::ImuSpec, JsValue> {
    let input: Option<ImuSpecInput> = crate::decode::from_value(value)
        .map_err(|e| type_error(&format!("invalid imuSpec: {e}")))?;
    parse_imu_spec(input)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct KinematicsInput {
    specific_force_body_mps2: Vec<f64>,
    angular_rate_body_rps: Vec<f64>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct LinearizationOptionsInput {
    layout: Option<String>,
    imu_to_body_dcm: Option<Vec<f64>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LinearizationJs {
    system_matrix: Matrix,
    transition_matrix: Matrix,
    process_noise: Matrix,
    dt_s: f64,
    specific_force_ecef_mps2: [f64; 3],
}

/// The error-state model of the filter for one prediction over `dtS` seconds.
///
/// The errors are those of position, velocity and attitude in Earth-fixed axes, then of
/// the accelerometer and gyro biases, and with the layout `"twentyOne"` of their scale
/// factors.
#[wasm_bindgen(js_name = linearizeErrorState, unchecked_return_type = "FusionErrorStateLinearization")]
pub fn linearize_error_state(
    #[wasm_bindgen(unchecked_param_type = "FusionNavState")] state: JsValue,
    #[wasm_bindgen(unchecked_param_type = "FusionImuKinematics")] kinematics: JsValue,
    #[wasm_bindgen(unchecked_param_type = "FusionImuSpec")] imu: JsValue,
    dt_s: f64,
    #[wasm_bindgen(unchecked_optional_param_type = "FusionLinearizationOptions | null")]
    options: JsValue,
) -> Result<JsValue, JsValue> {
    let state = nav_state(state)?;
    let kinematics: KinematicsInput = crate::decode::from_value(kinematics)
        .map_err(|e| type_error(&format!("invalid kinematics: {e}")))?;
    let kinematics = ErrorStateImuKinematics::new(
        vec3(
            "specificForceBodyMps2",
            &kinematics.specific_force_body_mps2,
        )?,
        vec3("angularRateBodyRps", &kinematics.angular_rate_body_rps)?,
    )
    .map_err(fusion_error)?;
    let options: Option<LinearizationOptionsInput> = crate::decode::from_value(options)
        .map_err(|e| type_error(&format!("invalid linearization options: {e}")))?;
    let options = options.unwrap_or_default();
    let imu_to_body = match &options.imu_to_body_dcm {
        Some(dcm) => mat3_flat("imuToBodyDcm", dcm)?,
        None => [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
    };
    let model = linearize_error_state_ecef_with_imu_to_body(
        &state,
        kinematics,
        &imu_spec(imu)?,
        dt_s,
        parse_layout(options.layout.as_deref())?,
        imu_to_body,
    )
    .map_err(fusion_error)?;
    to_js(&LinearizationJs {
        system_matrix: model.f,
        transition_matrix: model.phi,
        process_noise: model.q_d,
        dt_s: model.dt_s,
        specific_force_ecef_mps2: model.specific_force_ecef_mps2,
    })
}

/// The transition matrix of a stated system matrix, of 15 or 21 errors, over `dtS` seconds,
/// to the second order.
#[wasm_bindgen(js_name = errorStateTransitionMatrix, unchecked_return_type = "number[][]")]
pub fn error_state_transition_matrix(
    #[wasm_bindgen(unchecked_param_type = "MatrixRows")] system_matrix: JsValue,
    dt_s: f64,
) -> Result<JsValue, JsValue> {
    let system = square(system_matrix, "systemMatrix", None)?;
    to_js(&core_fusion::error_state_transition_matrix(&system, dt_s).map_err(fusion_error)?)
}

/// The covariance of the process noise of an inertial unit over `dtS` seconds. `layout` is
/// `"fifteen"` when left out.
#[wasm_bindgen(js_name = errorStateProcessNoise, unchecked_return_type = "number[][]")]
pub fn error_state_process_noise(
    #[wasm_bindgen(unchecked_param_type = "FusionImuSpec")] imu: JsValue,
    dt_s: f64,
    #[wasm_bindgen(unchecked_optional_param_type = "FusionErrorStateLayout | null")] layout: Option<
        String,
    >,
) -> Result<JsValue, JsValue> {
    let layout = parse_layout(layout.as_deref())?;
    let noise =
        error_state_process_noise_discrete(&imu_spec(imu)?, dt_s, layout).map_err(fusion_error)?;
    to_js(&noise)
}

/// The predicted covariance of the errors: the transition matrix times the covariance times
/// the transposed transition matrix, plus the process noise.
#[wasm_bindgen(js_name = predictErrorStateCovariance, unchecked_return_type = "number[][]")]
pub fn predict_error_state_covariance(
    #[wasm_bindgen(unchecked_param_type = "MatrixRows")] covariance: JsValue,
    #[wasm_bindgen(unchecked_param_type = "MatrixRows")] transition_matrix: JsValue,
    #[wasm_bindgen(unchecked_param_type = "MatrixRows")] process_noise: JsValue,
) -> Result<JsValue, JsValue> {
    let mut covariance = square(covariance, "covariance", None)?;
    let dimension = Some(covariance.len());
    let transition = square(transition_matrix, "transitionMatrix", dimension)?;
    let noise = square(process_noise, "processNoise", dimension)?;
    core_fusion::predict_error_state_covariance(&mut covariance, &transition, &noise)
        .map_err(fusion_error)?;
    to_js(&covariance)
}

fn layout_of(dimension: usize, name: &str) -> Result<ErrorStateLayout, JsValue> {
    [ErrorStateLayout::Fifteen, ErrorStateLayout::TwentyOne]
        .into_iter()
        .find(|layout| layout.dimension() == dimension)
        .ok_or_else(|| type_error(&format!("{name} must be of 15 or 21 errors")))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct NavStateJs {
    t_j2000_s: f64,
    position_ecef_m: [f64; 3],
    velocity_ecef_mps: [f64; 3],
    attitude_body_to_ecef: Vec<f64>,
    accel_bias_mps2: [f64; 3],
    gyro_bias_rps: [f64; 3],
}

/// The navigation state without the estimated errors `dx`.
///
/// `dx` has 15 or 21 errors in the order of [`linearizeErrorState`]. A navigation state has
/// no scale factors, so errors of them that are not zero throw; [`correctFusionStateEkf`]
/// applies them.
#[wasm_bindgen(js_name = applyErrorState, unchecked_return_type = "FusionNavStateResult")]
pub fn apply_error_state(
    #[wasm_bindgen(unchecked_param_type = "FusionNavState")] state: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumberArray")] dx: &[f64],
) -> Result<JsValue, JsValue> {
    let mut state = nav_state(state)?;
    apply_closed_loop_error(&mut state, dx, layout_of(dx.len(), "dx")?).map_err(fusion_error)?;
    to_js(&NavStateJs {
        t_j2000_s: state.t_j2000_s,
        position_ecef_m: state.position_ecef_m,
        velocity_ecef_mps: state.velocity_ecef_mps,
        attitude_body_to_ecef: flat_mat3(&state.attitude_body_to_ecef),
        accel_bias_mps2: state.accel_bias_mps2,
        gyro_bias_rps: state.gyro_bias_rps,
    })
}

/// The covariance after an update with any gain, in the form of Joseph.
#[wasm_bindgen(js_name = josephCovarianceUpdate, unchecked_return_type = "number[][]")]
pub fn joseph_covariance_update(
    #[wasm_bindgen(unchecked_param_type = "MatrixRows")] covariance: JsValue,
    #[wasm_bindgen(unchecked_param_type = "MatrixRows")] design: JsValue,
    #[wasm_bindgen(unchecked_param_type = "MatrixRows")] kalman_gain: JsValue,
    #[wasm_bindgen(unchecked_param_type = "MatrixRows")] measurement_covariance: JsValue,
) -> Result<JsValue, JsValue> {
    let updated = core_fusion::joseph_covariance_update(
        &square(covariance, "covariance", None)?,
        &matrix(design, "design")?,
        &matrix(kalman_gain, "kalmanGain")?,
        &square(measurement_covariance, "measurementCovariance", None)?,
    )
    .map_err(fusion_error)?;
    to_js(&updated)
}

/// The part of a state beside the navigation state.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CorrectionStateInput {
    covariance: Matrix,
    error_state: Option<Vec<f64>>,
    accel_scale_factor: Option<Vec<f64>>,
    gyro_scale_factor: Option<Vec<f64>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CorrectionRowsInput {
    innovation: Vec<f64>,
    design: Matrix,
    measurement_covariance: Matrix,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CorrectionJs {
    state: crate::fusion::FilterStateJs,
    report: EkfReportJs,
}

fn correct(
    state: JsValue,
    correction: JsValue,
    update: impl FnOnce(
        &mut core_fusion::InsFilterState,
        &EkfCorrection,
    ) -> Result<core_fusion::EkfCorrectionReport, JsValue>,
) -> Result<JsValue, JsValue> {
    let nominal = nav_state(state.clone())?;
    let rest: CorrectionStateInput = crate::decode::part_from_value(state)
        .map_err(|e| type_error(&format!("invalid filter state: {e}")))?;
    let layout = layout_of(rest.covariance.len(), "covariance")?;
    let scale = |values: Option<Vec<f64>>, name: &str| match values {
        Some(values) => {
            let values = vec3(name, &values)?;
            if layout == ErrorStateLayout::Fifteen && values != [0.0; 3] {
                return Err(type_error(&format!(
                    "{name} has no effect on a state of 15 errors: leave it out"
                )));
            }
            Ok(values)
        }
        None => Ok([0.0; 3]),
    };
    let mut state =
        core_fusion::InsFilterState::new(nominal, layout, rest.covariance).map_err(fusion_error)?;
    state.accel_scale_factor = scale(rest.accel_scale_factor, "accelScaleFactor")?;
    state.gyro_scale_factor = scale(rest.gyro_scale_factor, "gyroScaleFactor")?;
    if let Some(errors) = rest.error_state {
        state.error_state =
            core_fusion::ErrorStateVector::from_vec(layout, errors).map_err(fusion_error)?;
    }
    let rows: CorrectionRowsInput = crate::decode::from_value(correction)
        .map_err(|e| type_error(&format!("invalid correction: {e}")))?;
    let report = update(
        &mut state,
        &EkfCorrection {
            innovation: rows.innovation,
            design: rows.design,
            measurement_covariance: rows.measurement_covariance,
        },
    )?;
    let out = to_js(&CorrectionJs {
        state: filter_state_from_parts(&state, [0.0; 3])?,
        report: report.into(),
    })?;
    // The body rate belongs to a filter, which keeps it of its last inertial sample.
    let corrected = js_sys::Reflect::get(&out, &JsValue::from_str("state"))?;
    js_sys::Reflect::delete_property(
        corrected.unchecked_ref::<js_sys::Object>(),
        &JsValue::from_str("lastBodyRateWrtEcefRps"),
    )?;
    Ok(out)
}

/// Correct a state with rows of the caller, by an extended Kalman update.
///
/// `state` stays as it is. The report says whether a gate of `options` refused the rows.
#[wasm_bindgen(js_name = correctFusionStateEkf, unchecked_return_type = "FusionCorrection")]
pub fn correct_fusion_state_ekf(
    #[wasm_bindgen(unchecked_param_type = "FusionCorrectionState")] state: JsValue,
    #[wasm_bindgen(unchecked_param_type = "FusionCorrectionRows")] correction: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "FusionUpdateOptions | null")] options: JsValue,
) -> Result<JsValue, JsValue> {
    let options: Option<UpdateOptionsInput> = crate::decode::from_value(options)
        .map_err(|e| type_error(&format!("invalid update options: {e}")))?;
    let options = parse_update_options(options)?;
    correct(state, correction, |state, rows| {
        ekf_correct_closed_loop(state, rows, options).map_err(fusion_error)
    })
}

/// Correct a state with rows of the caller, by an unscented Kalman update.
///
/// As [`correctFusionStateEkf`]; the design is the linear measurement function at each
/// sigma point.
#[wasm_bindgen(js_name = correctFusionStateUkf, unchecked_return_type = "FusionCorrection")]
pub fn correct_fusion_state_ukf(
    #[wasm_bindgen(unchecked_param_type = "FusionCorrectionState")] state: JsValue,
    #[wasm_bindgen(unchecked_param_type = "FusionCorrectionRows")] correction: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "UkfUpdateOptions | null")] options: JsValue,
) -> Result<JsValue, JsValue> {
    let options: Option<UkfUpdateOptionsInput> = crate::decode::from_value(options)
        .map_err(|e| type_error(&format!("invalid update options: {e}")))?;
    correct(state, correction, |state, rows| {
        let options = parse_ukf_options(options, state.dimension())?;
        ukf_correct_closed_loop(state, rows, options).map_err(fusion_error)
    })
}
