//! Estimation of an initial state and selected force-model parameters.

use std::collections::BTreeMap;

use serde_json::json;
use sidereon_core::orbit_determination as core;
use wasm_bindgen::prelude::*;

use crate::earth_orientation::{Iers2010EarthOrientationProvider, PropagationContext};
use crate::error::{
    range_error, reject_unknown_keys, to_plain_js, type_error, typed_error, ut1_validity,
    validated_object,
};
use crate::force_model_input::{
    force_model_kind, get_js_prop, integrator_base, integrator_kind, is_plain_js_object,
    opt_f64_prop, opt_string_prop, opt_u32_prop, opt_usize_prop, parse_drag_js,
    parse_force_model_js, parse_integrator_options_js, IntegrationMethod,
};
use crate::force_models::ForceModel;
use crate::forces::DragForce;
use crate::marshal::vec3;
use crate::orbit_state::CartesianState;
use crate::rinex_clock::ClockInstant;
use crate::sp3::{parse_sat, Sp3};
use crate::space_weather::SpaceWeatherTable;
use crate::variational::VariationalEpoch;

type JsResult<T> = Result<T, JsValue>;

fn row_major(matrix: &nalgebra::DMatrix<f64>) -> Vec<f64> {
    (0..matrix.nrows())
        .flat_map(|row| (0..matrix.ncols()).map(move |column| matrix[(row, column)]))
        .collect()
}

/// Observed position in the propagation's inertial frame.
#[wasm_bindgen]
#[derive(Clone, PartialEq)]
pub struct InertialPositionSample(core::InertialPositionSample);

#[wasm_bindgen]
impl InertialPositionSample {
    /// Compare the stored value.
    pub fn equals(&self, other: &InertialPositionSample) -> bool {
        self.0 == other.0
    }

    /// Build an inertial position observation.
    #[wasm_bindgen(constructor)]
    pub fn new(epoch: &ClockInstant, position_gcrf_m: &[f64]) -> JsResult<Self> {
        Ok(Self(core::InertialPositionSample {
            epoch: epoch.0,
            position_gcrf_m: vec3("positionGcrfM", position_gcrf_m)?,
        }))
    }

    /// Observation epoch, in any supported time scale.
    #[wasm_bindgen(getter)]
    pub fn epoch(&self) -> ClockInstant {
        ClockInstant(self.0.epoch)
    }

    /// GCRF position in metres.
    #[wasm_bindgen(getter, js_name = positionGcrfM)]
    pub fn position_gcrf_m(&self) -> Vec<f64> {
        self.0.position_gcrf_m.to_vec()
    }
}

/// An estimated force-model parameter and its initial value.
#[wasm_bindgen]
#[derive(Clone, PartialEq)]
pub struct EstimatedForceParameter(core::EstimatedForceParameter);

#[wasm_bindgen]
impl EstimatedForceParameter {
    /// Compare the stored value.
    pub fn equals(&self, other: &EstimatedForceParameter) -> bool {
        self.0 == other.0
    }

    /// Parameter name.
    #[wasm_bindgen(getter)]
    pub fn name(&self) -> String {
        self.0.name.clone()
    }

    /// Value before estimation.
    #[wasm_bindgen(getter, js_name = initialValue)]
    pub fn initial_value(&self) -> f64 {
        self.0.initial_value
    }

    /// Estimate in the force model's parameter units.
    #[wasm_bindgen(getter)]
    pub fn value(&self) -> f64 {
        self.0.value
    }
}

/// Observed minus fitted position in the satellite's radial, along-track and cross-track frame.
#[wasm_bindgen]
#[derive(Clone, PartialEq)]
pub struct OrbitRtnResidual(core::OrbitRtnResidual);

#[wasm_bindgen]
impl OrbitRtnResidual {
    /// Compare the stored value.
    pub fn equals(&self, other: &OrbitRtnResidual) -> bool {
        self.0 == other.0
    }

    /// Observation epoch in TDB seconds from J2000.
    #[wasm_bindgen(getter, js_name = epochTdbJ2000S)]
    pub fn epoch_tdb_j2000_s(&self) -> f64 {
        self.0.epoch_tdb_j2000_s
    }

    /// TT seconds since the fitted initial epoch.
    #[wasm_bindgen(getter, js_name = elapsedTtS)]
    pub fn elapsed_tt_s(&self) -> f64 {
        self.0.elapsed_tt_s
    }

    /// Radial residual in metres.
    #[wasm_bindgen(getter, js_name = radialM)]
    pub fn radial_m(&self) -> f64 {
        self.0.radial_m
    }

    /// Along-track residual in metres.
    #[wasm_bindgen(getter, js_name = alongM)]
    pub fn along_m(&self) -> f64 {
        self.0.along_m
    }

    /// Cross-track residual in metres.
    #[wasm_bindgen(getter, js_name = crossM)]
    pub fn cross_m(&self) -> f64 {
        self.0.cross_m
    }

    /// Time coordinates for propagating the fitted state to this observation.
    #[wasm_bindgen(js_name = variationalEpoch)]
    pub fn variational_epoch(&self) -> VariationalEpoch {
        VariationalEpoch(self.0.variational_epoch())
    }
}

/// Estimated initial state, selected force parameters, covariance and post-fit residuals.
#[wasm_bindgen]
#[derive(Clone, PartialEq)]
pub struct OrbitParameterFit(core::OrbitParameterFit);

#[wasm_bindgen]
impl OrbitParameterFit {
    /// Compare the stored value.
    pub fn equals(&self, other: &OrbitParameterFit) -> bool {
        self.0 == other.0
    }

    /// Satellite identifier.
    #[wasm_bindgen(getter)]
    pub fn satellite(&self) -> String {
        self.0.satellite.to_string()
    }

    /// Estimated initial state at the first observation.
    #[wasm_bindgen(getter, js_name = initialState)]
    pub fn initial_state(&self) -> CartesianState {
        CartesianState(self.0.initial_state)
    }

    /// Estimated force parameters in covariance order.
    #[wasm_bindgen(getter, js_name = forceParameters)]
    pub fn force_parameters(&self) -> Vec<EstimatedForceParameter> {
        self.0
            .force_parameters
            .iter()
            .cloned()
            .map(EstimatedForceParameter)
            .collect()
    }

    /// Parameter names in covariance order.
    #[wasm_bindgen(getter, js_name = parameterNames)]
    pub fn parameter_names(&self) -> Vec<String> {
        self.0.parameter_names.clone()
    }

    /// Estimated or unbounded covariance.
    #[wasm_bindgen(getter)]
    pub fn covariance(&self) -> OrbitParameterCovariance {
        OrbitParameterCovariance(self.0.covariance.clone())
    }

    /// Residual at each observation epoch.
    #[wasm_bindgen(getter)]
    pub fn residuals(&self) -> Vec<OrbitRtnResidual> {
        self.0
            .residuals
            .iter()
            .copied()
            .map(OrbitRtnResidual)
            .collect()
    }

    /// RMS residuals and sample counts.
    #[wasm_bindgen(getter, js_name = residualStats, unchecked_return_type = "OrbitResidualStats")]
    pub fn residual_stats(&self) -> JsResult<JsValue> {
        let stats = crate::orbit_determination::OrbitResidualStatsJs::from(self.0.residual_stats);
        crate::error::to_plain_js(&stats, "orbit residual statistics")
    }

    /// Three-dimensional RMS residual of the initial guess in metres.
    #[wasm_bindgen(getter, js_name = seedRms3dM)]
    pub fn seed_rms_3d_m(&self) -> f64 {
        self.0.seed_rms_3d_m
    }

    /// Number of Gauss–Newton steps, excluding the initial evaluation.
    #[wasm_bindgen(getter)]
    pub fn iterations(&self) -> usize {
        self.0.iterations
    }

    /// Condition number of the column-scaled normal equations.
    #[wasm_bindgen(getter, js_name = conditionNumber)]
    pub fn condition_number(&self) -> f64 {
        self.0.condition_number
    }

    /// Estimated standard deviation for a named parameter, if available.
    pub fn sigma(&self, name: &str) -> Option<f64> {
        self.0.sigma(name)
    }

    /// Estimated correlation between two named parameters, if available.
    pub fn correlation(&self, first: &str, second: &str) -> Option<f64> {
        self.0.correlation(first, second)
    }

    /// Estimate of the named force parameter, if present.
    #[wasm_bindgen(js_name = forceParameter)]
    pub fn force_parameter(&self, name: &str) -> Option<EstimatedForceParameter> {
        self.0
            .force_parameter(name)
            .cloned()
            .map(EstimatedForceParameter)
    }
}

/// Scaled covariance of an orbit-parameter fit, or an unbounded estimate.
#[wasm_bindgen]
#[derive(Clone, PartialEq)]
pub struct OrbitParameterCovariance(core::OrbitParameterCovariance);

#[wasm_bindgen]
impl OrbitParameterCovariance {
    /// Compare the stored value.
    pub fn equals(&self, other: &OrbitParameterCovariance) -> bool {
        self.0 == other.0
    }

    /// Result of a fit with zero residual degrees of freedom.
    #[wasm_bindgen(js_name = UNBOUNDED)]
    pub fn unbounded() -> Self {
        Self(core::OrbitParameterCovariance::Unbounded)
    }

    /// Whether finite covariance data are available.
    #[wasm_bindgen(getter, js_name = isEstimated)]
    pub fn is_estimated(&self) -> bool {
        matches!(self.0, core::OrbitParameterCovariance::Estimated { .. })
    }
    /// Formal covariance scaled by the variance factor.
    #[wasm_bindgen(getter)]
    pub fn matrix(&self) -> Option<Vec<f64>> {
        match &self.0 {
            core::OrbitParameterCovariance::Estimated { matrix, .. } => Some(row_major(matrix)),
            core::OrbitParameterCovariance::Unbounded => None,
        }
    }
    /// Matrix of parameter correlation coefficients.
    #[wasm_bindgen(getter)]
    pub fn correlation(&self) -> Option<Vec<f64>> {
        match &self.0 {
            core::OrbitParameterCovariance::Estimated { correlation, .. } => {
                Some(row_major(correlation))
            }
            core::OrbitParameterCovariance::Unbounded => None,
        }
    }
    /// A-posteriori variance factor.
    #[wasm_bindgen(getter, js_name = varianceFactor)]
    pub fn variance_factor(&self) -> Option<f64> {
        match self.0 {
            core::OrbitParameterCovariance::Estimated {
                variance_factor, ..
            } => Some(variance_factor),
            core::OrbitParameterCovariance::Unbounded => None,
        }
    }

    /// Residual components minus estimated parameters.
    #[wasm_bindgen(getter, js_name = degreesOfFreedom)]
    pub fn degrees_of_freedom(&self) -> Option<usize> {
        match self.0 {
            core::OrbitParameterCovariance::Estimated {
                degrees_of_freedom, ..
            } => Some(degrees_of_freedom),
            core::OrbitParameterCovariance::Unbounded => None,
        }
    }
}

fn parse_force_parameter_scales_js(value: &JsValue) -> Result<BTreeMap<String, f64>, JsValue> {
    if !is_plain_js_object(value) {
        return Err(type_error("forceParameterScales must be an object"));
    }
    let obj = js_sys::Object::from(value.clone());
    let keys = js_sys::Object::keys(&obj);
    let mut out = BTreeMap::new();
    for idx in 0..keys.length() {
        let key_js = keys.get(idx);
        let key = key_js
            .as_string()
            .ok_or_else(|| type_error("forceParameterScales keys must be strings"))?;
        let val = js_sys::Reflect::get(value, &key_js)
            .map_err(|_| type_error(&format!("could not read forceParameterScales.{key}")))?;
        let scale = val
            .as_f64()
            .ok_or_else(|| type_error(&format!("forceParameterScales.{key} must be a number")))?;
        out.insert(key, scale);
    }
    Ok(out)
}

/// Driver scales and factorization thresholds for normalized Gauss-Newton.
#[wasm_bindgen]
#[derive(Clone, PartialEq)]
pub struct NormalizedQrOptions(core::NormalizedQrOptions);

#[wasm_bindgen]
impl NormalizedQrOptions {
    #[wasm_bindgen(js_name = __cloneHandle, skip_typescript)]
    pub fn clone_handle(&self) -> Self {
        self.clone()
    }

    /// Compare the stored value.
    pub fn equals(&self, other: &NormalizedQrOptions) -> bool {
        self.0 == other.0
    }

    /// Configure driver scales and QR thresholds, using core defaults for omitted fields.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_optional_param_type = "NormalizedQrOptionsInput | null")]
        input: JsValue,
    ) -> JsResult<Self> {
        let mut inner = core::NormalizedQrOptions::default();
        if input.is_null() || input.is_undefined() {
            return Ok(Self(inner));
        }
        if !is_plain_js_object(&input) {
            return Err(type_error("normalized QR options must be an object"));
        }
        reject_unknown_keys(
            &input,
            "normalized QR options",
            &[
                "positionScaleM",
                "positionToleranceM",
                "qrThreshold",
                "covarianceThreshold",
                "maxEvaluations",
                "forceParameterScales",
            ],
        )?;
        if let Some(value) = opt_f64_prop(&input, "positionScaleM", "positionScaleM")? {
            inner.position_scale_m = value;
        }
        if let Some(value) = opt_f64_prop(&input, "positionToleranceM", "positionToleranceM")? {
            inner.position_tolerance_m = Some(value);
        }
        if let Some(value) = opt_f64_prop(&input, "qrThreshold", "qrThreshold")? {
            inner.qr_threshold = value;
        }
        if let Some(value) = opt_f64_prop(&input, "covarianceThreshold", "covarianceThreshold")? {
            inner.covariance_threshold = value;
        }
        if let Some(value) = opt_usize_prop(&input, "maxEvaluations", "maxEvaluations")? {
            inner.max_evaluations = value;
        }
        let scales_val = get_js_prop(&input, "forceParameterScales", "normalized QR options")?;
        if !scales_val.is_undefined() && !scales_val.is_null() {
            inner.force_parameter_scales = parse_force_parameter_scales_js(&scales_val)?;
        }
        Ok(Self(inner))
    }

    /// Core default normalized QR options.
    #[wasm_bindgen(js_name = default)]
    pub fn default_value() -> Self {
        Self(core::NormalizedQrOptions::default())
    }

    /// Position driver scale in metres.
    #[wasm_bindgen(getter, js_name = positionScaleM)]
    pub fn position_scale_m(&self) -> f64 {
        self.0.position_scale_m
    }

    /// Optional Cartesian position tolerance in metres for DP853 step control.
    #[wasm_bindgen(getter, js_name = positionToleranceM)]
    pub fn position_tolerance_m(&self) -> Option<f64> {
        self.0.position_tolerance_m
    }

    /// Absolute threshold on the QR diagonal of the normalized design matrix.
    #[wasm_bindgen(getter, js_name = qrThreshold)]
    pub fn qr_threshold(&self) -> f64 {
        self.0.qr_threshold
    }

    /// Absolute threshold on the QR diagonal of the formal normal matrix.
    #[wasm_bindgen(getter, js_name = covarianceThreshold)]
    pub fn covariance_threshold(&self) -> f64 {
        self.0.covariance_threshold
    }

    /// Maximum number of evaluations of measurements and their Jacobian.
    #[wasm_bindgen(getter, js_name = maxEvaluations)]
    pub fn max_evaluations(&self) -> usize {
        self.0.max_evaluations
    }

    /// Per-parameter scale overrides by name.
    #[wasm_bindgen(
        getter,
        js_name = forceParameterScales,
        unchecked_return_type = "Record<string, number>"
    )]
    pub fn force_parameter_scales(&self) -> JsResult<JsValue> {
        to_plain_js(&self.0.force_parameter_scales, "force parameter scales")
    }
}

/// Estimator selection for a force-parameter orbit fit.
#[wasm_bindgen]
#[derive(Clone, PartialEq)]
pub struct OrbitParameterEstimator(core::OrbitParameterEstimator);

#[wasm_bindgen]
impl OrbitParameterEstimator {
    #[wasm_bindgen(js_name = __cloneHandle, skip_typescript)]
    pub fn clone_handle(&self) -> Self {
        self.clone()
    }

    /// Compare the stored value.
    pub fn equals(&self, other: &OrbitParameterEstimator) -> bool {
        self.0 == other.0
    }

    /// Column-scaled least squares with line search.
    #[wasm_bindgen(js_name = columnScaled)]
    pub fn column_scaled() -> Self {
        Self(core::OrbitParameterEstimator::ColumnScaled)
    }

    /// Direct Gauss-Newton with normalized drivers and QR factorization.
    #[wasm_bindgen(js_name = normalizedQr)]
    pub fn normalized_qr(options: Option<NormalizedQrOptions>) -> Self {
        Self(core::OrbitParameterEstimator::NormalizedQr(
            options.map(|o| o.0).unwrap_or_default(),
        ))
    }

    /// Core default estimator.
    #[wasm_bindgen(js_name = default)]
    pub fn default_value() -> Self {
        Self(core::OrbitParameterEstimator::default())
    }

    /// Estimator variant name: `"columnScaled"` or `"normalizedQr"`.
    #[wasm_bindgen(getter, unchecked_return_type = "\"columnScaled\" | \"normalizedQr\"")]
    pub fn kind(&self) -> JsResult<String> {
        match &self.0 {
            core::OrbitParameterEstimator::ColumnScaled => Ok("columnScaled".to_owned()),
            core::OrbitParameterEstimator::NormalizedQr(_) => Ok("normalizedQr".to_owned()),
            _ => Err(range_error("unsupported OrbitParameterEstimator variant")),
        }
    }

    /// Normalized QR options, or `undefined` for the column-scaled estimator.
    #[wasm_bindgen(getter, js_name = normalizedQrOptions)]
    pub fn normalized_qr_options(&self) -> Option<NormalizedQrOptions> {
        match &self.0 {
            core::OrbitParameterEstimator::NormalizedQr(options) => {
                Some(NormalizedQrOptions(options.clone()))
            }
            _ => None,
        }
    }
}

/// Unscaled physical formal covariance `(H^T W H)^-1` of a force-parameter orbit fit.
#[wasm_bindgen]
#[derive(Clone, PartialEq)]
pub struct FormalOrbitParameterCovariance(core::FormalOrbitParameterCovariance);

#[wasm_bindgen]
impl FormalOrbitParameterCovariance {
    /// Compare the stored value.
    pub fn equals(&self, other: &FormalOrbitParameterCovariance) -> bool {
        self.0 == other.0
    }

    /// Unscaled physical formal covariance matrix in parameter order, flat row-major.
    #[wasm_bindgen(getter)]
    pub fn matrix(&self) -> Vec<f64> {
        row_major(&self.0.matrix)
    }

    /// Matrix of parameter correlation coefficients, flat row-major.
    #[wasm_bindgen(getter)]
    pub fn correlation(&self) -> Vec<f64> {
        row_major(&self.0.correlation)
    }

    /// A-posteriori variance factor `s0^2`, or `undefined` when `degreesOfFreedom == 0`.
    #[wasm_bindgen(getter, js_name = varianceFactor)]
    pub fn variance_factor(&self) -> Option<f64> {
        self.0.variance_factor
    }

    /// Residual components minus estimated parameters.
    #[wasm_bindgen(getter, js_name = degreesOfFreedom)]
    pub fn degrees_of_freedom(&self) -> usize {
        self.0.degrees_of_freedom
    }
}

/// Orbit-parameter fit together with its unscaled physical formal covariance.
#[wasm_bindgen]
#[derive(Clone, PartialEq)]
pub struct FormalOrbitParameterFit(core::FormalOrbitParameterFit);

#[wasm_bindgen]
impl FormalOrbitParameterFit {
    /// Compare the stored value.
    pub fn equals(&self, other: &FormalOrbitParameterFit) -> bool {
        self.0 == other.0
    }

    /// Fitted initial state, force parameters, residuals, and a-posteriori scaled covariance.
    #[wasm_bindgen(getter)]
    pub fn fit(&self) -> OrbitParameterFit {
        OrbitParameterFit(self.0.fit.clone())
    }

    /// Orekit's evaluation count, including the seed evaluation for normalized
    /// QR. Returns `undefined` for the column-scaled estimator.
    #[wasm_bindgen(getter)]
    pub fn evaluations(&self) -> Option<usize> {
        self.0.evaluations
    }

    /// Unscaled physical formal covariance `(H^T W H)^-1`, when defined and finite.
    #[wasm_bindgen(getter, js_name = formalCovariance)]
    pub fn formal_covariance(&self) -> Option<FormalOrbitParameterCovariance> {
        self.0
            .formal_covariance
            .clone()
            .map(FormalOrbitParameterCovariance)
    }

    /// Unscaled formal standard deviation for a named parameter, if available.
    pub fn sigma(&self, name: &str) -> Option<f64> {
        self.0.sigma(name)
    }

    /// Correlation between two named parameters from the formal covariance, if available.
    pub fn correlation(&self, first: &str, second: &str) -> Option<f64> {
        self.0.correlation(first, second)
    }
}

fn exact_float(value: f64) -> serde_json::Value {
    json!({"decimal":value.to_string(),"bitsHex":format!("{:016x}",value.to_bits())})
}

fn fit_error(error: core::OrbitParameterFitError) -> JsValue {
    use core::OrbitParameterFitError as E;
    let detail = match &error {
        E::Fit(source) => json!({"kind":"fit","cause":crate::orbit_fit_error::detail(source)}),
        E::InvalidParameter { name, reason } => {
            json!({"kind":"invalidParameter","name":name,"reason":reason})
        }
        E::UnobservableParameter { satellite, name } => {
            json!({"kind":"unobservableParameter","satellite":satellite.to_string(),"name":name})
        }
        E::SingularNormalEquations {
            satellite,
            condition_number,
            weakest,
        } => {
            json!({"kind":"singularNormalEquations","satellite":satellite.to_string(),"conditionNumber":exact_float(*condition_number),"weakest":weakest})
        }
        E::IllConditionedNormalEquations {
            satellite,
            condition_number,
            limit,
            weakest,
        } => {
            json!({"kind":"illConditionedNormalEquations","satellite":satellite.to_string(),"conditionNumber":exact_float(*condition_number),"limit":exact_float(*limit),"weakest":weakest})
        }
        E::NumericalFailure {
            satellite,
            quantity,
        } => {
            json!({"kind":"numericalFailure","satellite":satellite.to_string(),"quantity":quantity})
        }
        E::DidNotConverge {
            satellite,
            iterations,
            last_step_sigmas,
        } => {
            json!({"kind":"didNotConverge","satellite":satellite.to_string(),"iterations":iterations,"lastStepSigmas":exact_float(*last_step_sigmas)})
        }
    };
    typed_error("OrbitParameterFitError", &error.to_string(), detail)
}

/// Names of the six estimated Cartesian state components, in covariance order.
#[wasm_bindgen(js_name = STATE_PARAMETER_NAMES)]
pub fn state_parameter_names() -> Vec<String> {
    core::STATE_PARAMETER_NAMES.map(str::to_owned).to_vec()
}

fn parse_estimated_parameters_js(value: &JsValue) -> Result<Vec<String>, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(Vec::new());
    }
    if !js_sys::Array::is_array(value) {
        return Err(type_error(
            "estimatedParameters must be an array of strings",
        ));
    }
    let array = js_sys::Array::from(value);
    let mut out = Vec::with_capacity(array.length() as usize);
    for idx in 0..array.length() {
        let token = array
            .get(idx)
            .as_string()
            .ok_or_else(|| type_error(&format!("estimatedParameters[{idx}] must be a string")))?;
        out.push(token);
    }
    Ok(out)
}

/// Force composition, integration and estimation controls.
///
/// By default, normalized-QR Gauss–Newton with Dormand–Prince 8(5,3) reproduces
/// the Orekit 13.1.10 batch estimator. The default iteration limit is 40.
/// `OrbitParameterFit.iterations` counts steps. The formal result's
/// `evaluations` includes the seed evaluation.
///
/// For either estimator, an explicit `integratorOptions.method` takes
/// precedence, followed by `integrator`, `"dp54"` or `"rk4"`. Otherwise
/// normalized QR uses DP853 and column-scaled uses DP54.
/// Both estimators support DP853, DP54 and RK4. The default options leave
/// `integratorOptions.method` unset.
///
/// To select the 4.2.0 estimator and integrator settings, use
/// `OrbitParameterEstimator.columnScaled()`, `integrator: "dp54"`,
/// the standard `IntegratorOptions` defaults and `maxIterations: 25`.
#[wasm_bindgen]
#[derive(Default)]
pub struct OrbitParameterFitOptions {
    inner: core::OrbitParameterFitOptions,
    context: PropagationContext,
    space_weather: Option<SpaceWeatherTable>,
}

#[wasm_bindgen]
impl OrbitParameterFitOptions {
    /// Build from estimation controls or use the core defaults.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_optional_param_type = "OrbitParameterFitInput | null")]
        input: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "ForceModel[]")] force_handles: Option<
            Vec<ForceModel>,
        >,
        #[wasm_bindgen(unchecked_optional_param_type = "OrbitParameterEstimator | null")]
        estimator_handle: Option<OrbitParameterEstimator>,
    ) -> JsResult<Self> {
        let mut options = Self::default();
        options.inner.additional_forces = force_handles
            .unwrap_or_default()
            .into_iter()
            .map(|force| force.0)
            .collect();
        if let Some(estimator) = estimator_handle {
            options.inner.estimator = estimator.0;
        }
        if input.is_null() || input.is_undefined() {
            return Ok(options);
        }
        reject_unknown_keys(
            &input,
            "orbit parameter fit options",
            &[
                "forceModel",
                "additionalForces",
                "drag",
                "spaceWeather",
                "estimatedParameters",
                "integrator",
                "integratorOptions",
                "observationSigmaM",
                "maxIterations",
                "convergenceThreshold",
                "maxConditionNumber",
                "minLedgerSamples",
                "estimator",
            ],
        )?;
        let force_model_input = parse_force_model_js(&get_js_prop(
            &input,
            "forceModel",
            "orbit parameter fit options",
        )?)?;
        let integrator_label = opt_string_prop(&input, "integrator", "integrator")?;
        let integrator_options = parse_integrator_options_js(
            &get_js_prop(&input, "integratorOptions", "orbit parameter fit options")?,
            integrator_base(
                integrator_label.as_deref(),
                options.inner.integrator_options,
            ),
        )?;
        let sw_val = get_js_prop(&input, "spaceWeather", "orbit parameter fit options")?;
        let parsed_sw = if sw_val.is_undefined() || sw_val.is_null() {
            None
        } else {
            Some(
                crate::space_weather::clone_space_weather_source_and_table_from_js(
                    &sw_val,
                    JsValue::UNDEFINED,
                )?,
            )
        };
        let drag = parse_drag_js(
            &get_js_prop(&input, "drag", "orbit parameter fit options")?,
            parsed_sw.as_ref().map(|(source, _)| source),
        )?;
        let estimated_parameters = parse_estimated_parameters_js(&get_js_prop(
            &input,
            "estimatedParameters",
            "orbit parameter fit options",
        )?)?;
        let observation_sigma_m = opt_f64_prop(&input, "observationSigmaM", "observationSigmaM")?;
        let max_iterations = opt_u32_prop(&input, "maxIterations", "maxIterations")?;
        let convergence_threshold =
            opt_f64_prop(&input, "convergenceThreshold", "convergenceThreshold")?;
        let max_condition_number =
            opt_f64_prop(&input, "maxConditionNumber", "maxConditionNumber")?;
        let min_ledger_samples = opt_u32_prop(&input, "minLedgerSamples", "minLedgerSamples")?;

        let defaults = &mut options.inner;
        if let Some(force) = force_model_input.as_ref() {
            defaults.force_model = force_model_kind(Some(force), None)?;
        }
        defaults.drag = drag;
        if let Some((source, table)) = parsed_sw {
            defaults.space_weather = Some(source);
            options.space_weather = table;
        }
        let defaults = &mut options.inner;
        defaults.estimated_parameters = estimated_parameters;
        defaults.integrator = integrator_kind(integrator_label.as_deref())?;
        defaults.integrator_options = integrator_options;
        defaults.observation_sigma_m = observation_sigma_m.unwrap_or(defaults.observation_sigma_m);
        defaults.max_iterations =
            max_iterations.map_or(defaults.max_iterations, |count| count as usize);
        defaults.convergence_threshold =
            convergence_threshold.unwrap_or(defaults.convergence_threshold);
        defaults.max_condition_number =
            max_condition_number.unwrap_or(defaults.max_condition_number);
        defaults.min_ledger_samples =
            min_ledger_samples.map_or(defaults.min_ledger_samples, |count| count as usize);
        Ok(options)
    }

    /// Supply a drag model.
    #[wasm_bindgen(js_name = setDrag)]
    pub fn set_drag(&mut self, drag: &DragForce) -> JsResult<()> {
        self.inner.drag = Some(drag.drag_parameters()?);
        Ok(())
    }

    /// Supply a space-weather source (table, `{ table, policy }`, or fixed
    /// `{ f107?, f107a?, ap? }` values) for the configured drag model.
    #[wasm_bindgen(js_name = setSpaceWeather)]
    pub fn set_space_weather(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "SpaceWeatherSourceInput")] source: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "SpaceWeatherPolicyInput | null")]
        policy: JsValue,
    ) -> JsResult<()> {
        let (core_source, table) =
            crate::space_weather::clone_space_weather_source_and_table_from_js(&source, policy)?;
        self.inner.space_weather = Some(core_source);
        self.space_weather = table;
        Ok(())
    }

    /// Set the DE and Earth orientation context for the force models.
    #[wasm_bindgen(js_name = setPropagationContext)]
    pub fn set_propagation_context(&mut self, context: &PropagationContext) {
        self.context = context.clone();
        self.inner.propagation_context = context.inner.clone();
    }

    /// Set the estimator algorithm and normalized QR controls.
    #[wasm_bindgen(js_name = setEstimator)]
    pub fn set_estimator(&mut self, estimator: &OrbitParameterEstimator) {
        self.inner.estimator = estimator.0.clone();
    }

    /// Build the fit's configured gravity and other built-in forces.
    #[wasm_bindgen(getter, js_name = forceModel)]
    pub fn force_model(&self) -> JsResult<ForceModel> {
        self.inner
            .force_model
            .build()
            .map(|model| ForceModel(model.into()))
            .map_err(crate::domain_error::propagation_error)
    }

    /// Configured drag force if supplied.
    #[wasm_bindgen(getter)]
    pub fn drag(&self) -> Option<DragForce> {
        self.inner.drag.map(DragForce::from_parameters)
    }

    /// Configured weather table if supplied.
    #[wasm_bindgen(getter, js_name = spaceWeather)]
    pub fn space_weather(&self) -> Option<SpaceWeatherTable> {
        self.space_weather.clone()
    }

    /// Additional force models in evaluation order.
    #[wasm_bindgen(getter, js_name = additionalForces)]
    pub fn additional_forces(&self) -> Vec<ForceModel> {
        self.inner
            .additional_forces
            .iter()
            .cloned()
            .map(ForceModel)
            .collect()
    }

    /// Estimated force parameter names in covariance order.
    #[wasm_bindgen(getter, js_name = estimatedParameters)]
    pub fn estimated_parameters(&self) -> Vec<String> {
        self.inner.estimated_parameters.clone()
    }

    /// Propagation context shared with the fit.
    #[wasm_bindgen(getter, js_name = propagationContext)]
    pub fn propagation_context(&self) -> PropagationContext {
        self.context.clone()
    }

    /// Integrator fallback for the trajectory and derivatives when `integratorOptions.method` is unset.
    /// With `"dp54"` and no method the estimator chooses its own.
    #[wasm_bindgen(getter, unchecked_return_type = "'rk4' | 'dp54'")]
    pub fn integrator(&self) -> String {
        match self.inner.integrator {
            sidereon_core::astro::propagator::IntegratorKind::Rk4 => "rk4",
            sidereon_core::astro::propagator::IntegratorKind::Dp54 => "dp54",
        }
        .to_owned()
    }

    /// Integration step and tolerance controls. Automatic selection is represented
    /// by a null method because the estimator chooses its integrator.
    #[wasm_bindgen(getter, js_name = integratorOptions, unchecked_return_type = "Stated<Omit<IntegratorOptions, \"method\" | \"integrationSelector\">> & { method: IntegrationMethod | null }")]
    pub fn integrator_options(&self) -> JsResult<JsValue> {
        let options = &self.inner.integrator_options;
        let method = options
            .method
            .filter(|&method| {
                method != sidereon_core::astro::propagator::IntegrationMethod::Automatic
            })
            .map(IntegrationMethod::try_from)
            .transpose()?
            .map(|value| value as u32);
        crate::error::to_plain_js(
            &json!({
                "absTol": options.abs_tol, "relTol": options.rel_tol,
                "initialStepS": options.initial_step, "minStepS": options.min_step,
                "maxStepS": options.max_step, "maxSteps": options.max_steps,
                "method": method,
            }),
            "integrator options",
        )
    }

    /// A-priori observation standard deviation in metres.
    #[wasm_bindgen(getter, js_name = observationSigmaM)]
    pub fn observation_sigma_m(&self) -> f64 {
        self.inner.observation_sigma_m
    }

    /// Maximum number of fit iterations.
    #[wasm_bindgen(getter, js_name = maxIterations)]
    pub fn max_iterations(&self) -> usize {
        self.inner.max_iterations
    }

    /// Convergence threshold in formal standard deviations.
    #[wasm_bindgen(getter, js_name = convergenceThreshold)]
    pub fn convergence_threshold(&self) -> f64 {
        self.inner.convergence_threshold
    }

    /// Maximum condition number of the scaled normal equations.
    #[wasm_bindgen(getter, js_name = maxConditionNumber)]
    pub fn max_condition_number(&self) -> f64 {
        self.inner.max_condition_number
    }

    /// Number of residuals needed to clear the low-sample-count flag.
    #[wasm_bindgen(getter, js_name = minLedgerSamples)]
    pub fn min_ledger_samples(&self) -> usize {
        self.inner.min_ledger_samples
    }

    /// Estimator algorithm and normalized QR controls.
    #[wasm_bindgen(getter)]
    pub fn estimator(&self) -> OrbitParameterEstimator {
        OrbitParameterEstimator(self.inner.estimator.clone())
    }
}

/// Fit initial state and force parameters to inertial observations.
/// The call copies the handles; the caller frees them.
#[wasm_bindgen(js_name = fitInertialOrbitParameters)]
pub fn fit_inertial_orbit_parameters(
    samples: Vec<InertialPositionSample>,
    satellite: &str,
    initial_state: Option<CartesianState>,
    options: &OrbitParameterFitOptions,
) -> JsResult<OrbitParameterFit> {
    let samples: Vec<_> = samples.into_iter().map(|sample| sample.0).collect();
    core::fit_inertial_orbit_parameters(
        &samples,
        parse_sat(satellite)?,
        initial_state.map(|state| state.0),
        &options.inner,
    )
    .map(OrbitParameterFit)
    .map_err(fit_error)
}

/// Fit initial state and force parameters to inertial observations under a UT1 coverage policy.
/// The call copies the handles; the caller frees them.
#[wasm_bindgen(js_name = fitInertialOrbitParametersWithValidity, unchecked_return_type = "Ut1Validated<OrbitParameterFit>")]
pub fn fit_inertial_orbit_parameters_with_validity(
    samples: Vec<InertialPositionSample>,
    satellite: &str,
    initial_state: Option<CartesianState>,
    options: &OrbitParameterFitOptions,
    #[wasm_bindgen(unchecked_param_type = "Ut1Validity")] mode: String,
) -> JsResult<JsValue> {
    let samples: Vec<_> = samples.into_iter().map(|sample| sample.0).collect();
    let result = core::fit_inertial_orbit_parameters_with_validity(
        &samples,
        parse_sat(satellite)?,
        initial_state.map(|state| state.0),
        &options.inner,
        ut1_validity(Some(mode))?,
    )
    .map_err(fit_error)?;
    validated_object(&OrbitParameterFit(result.value).into(), result.degraded)
}

/// Fit initial state and force parameters to Earth-fixed SP3 positions.
/// The call copies the optional seed; the caller frees it.
#[wasm_bindgen(js_name = fitSp3EcefOrbitParameters)]
pub fn fit_sp3_ecef_orbit_parameters(
    product: &Sp3,
    satellite: &str,
    orientation_provider: &Iers2010EarthOrientationProvider,
    initial_state: Option<CartesianState>,
    options: &OrbitParameterFitOptions,
) -> JsResult<OrbitParameterFit> {
    core::fit_sp3_ecef_orbit_parameters(
        &product.inner,
        parse_sat(satellite)?,
        orientation_provider.0.as_ref(),
        initial_state.map(|state| state.0),
        &options.inner,
    )
    .map(OrbitParameterFit)
    .map_err(fit_error)
}

/// Fit initial state and force parameters to Earth-fixed SP3 positions under a UT1 coverage policy.
/// The call copies the optional seed; the caller frees it.
#[wasm_bindgen(js_name = fitSp3EcefOrbitParametersWithValidity, unchecked_return_type = "Ut1Validated<OrbitParameterFit>")]
pub fn fit_sp3_ecef_orbit_parameters_with_validity(
    product: &Sp3,
    satellite: &str,
    orientation_provider: &Iers2010EarthOrientationProvider,
    initial_state: Option<CartesianState>,
    options: &OrbitParameterFitOptions,
    #[wasm_bindgen(unchecked_param_type = "Ut1Validity")] mode: String,
) -> JsResult<JsValue> {
    let result = core::fit_sp3_ecef_orbit_parameters_with_validity(
        &product.inner,
        parse_sat(satellite)?,
        orientation_provider.0.as_ref(),
        initial_state.map(|state| state.0),
        &options.inner,
        ut1_validity(Some(mode))?,
    )
    .map_err(fit_error)?;
    validated_object(&OrbitParameterFit(result.value).into(), result.degraded)
}

/// Fit initial state and force parameters to inertial observations, returning the
/// unscaled physical formal covariance alongside the scaled fit.
/// The call copies the handles; the caller frees them.
#[wasm_bindgen(js_name = fitInertialOrbitParametersWithFormalCovariance)]
pub fn fit_inertial_orbit_parameters_with_formal_covariance(
    samples: Vec<InertialPositionSample>,
    satellite: &str,
    initial_state: Option<CartesianState>,
    options: &OrbitParameterFitOptions,
) -> JsResult<FormalOrbitParameterFit> {
    let samples: Vec<_> = samples.into_iter().map(|sample| sample.0).collect();
    core::fit_inertial_orbit_parameters_with_formal_covariance(
        &samples,
        parse_sat(satellite)?,
        initial_state.map(|state| state.0),
        &options.inner,
    )
    .map(FormalOrbitParameterFit)
    .map_err(fit_error)
}

/// Fit initial state and force parameters to inertial observations with formal
/// covariance under a UT1 coverage policy.
/// The call copies the handles; the caller frees them.
#[wasm_bindgen(
    js_name = fitInertialOrbitParametersWithFormalCovarianceAndValidity,
    unchecked_return_type = "Ut1Validated<FormalOrbitParameterFit>"
)]
pub fn fit_inertial_orbit_parameters_with_formal_covariance_and_validity(
    samples: Vec<InertialPositionSample>,
    satellite: &str,
    initial_state: Option<CartesianState>,
    options: &OrbitParameterFitOptions,
    #[wasm_bindgen(unchecked_param_type = "Ut1Validity")] mode: String,
) -> JsResult<JsValue> {
    let samples: Vec<_> = samples.into_iter().map(|sample| sample.0).collect();
    let result = core::fit_inertial_orbit_parameters_with_formal_covariance_and_validity(
        &samples,
        parse_sat(satellite)?,
        initial_state.map(|state| state.0),
        &options.inner,
        ut1_validity(Some(mode))?,
    )
    .map_err(fit_error)?;
    validated_object(
        &FormalOrbitParameterFit(result.value).into(),
        result.degraded,
    )
}

/// Fit initial state and force parameters to Earth-fixed SP3 positions, returning
/// the unscaled physical formal covariance alongside the scaled fit.
/// The call copies the optional seed; the caller frees it.
#[wasm_bindgen(js_name = fitSp3EcefOrbitParametersWithFormalCovariance)]
pub fn fit_sp3_ecef_orbit_parameters_with_formal_covariance(
    product: &Sp3,
    satellite: &str,
    orientation_provider: &Iers2010EarthOrientationProvider,
    initial_state: Option<CartesianState>,
    options: &OrbitParameterFitOptions,
) -> JsResult<FormalOrbitParameterFit> {
    core::fit_sp3_ecef_orbit_parameters_with_formal_covariance(
        &product.inner,
        parse_sat(satellite)?,
        orientation_provider.0.as_ref(),
        initial_state.map(|state| state.0),
        &options.inner,
    )
    .map(FormalOrbitParameterFit)
    .map_err(fit_error)
}

/// Fit initial state and force parameters to Earth-fixed SP3 positions with formal
/// covariance under a UT1 coverage policy.
/// The call copies the optional seed; the caller frees it.
#[wasm_bindgen(
    js_name = fitSp3EcefOrbitParametersWithFormalCovarianceAndValidity,
    unchecked_return_type = "Ut1Validated<FormalOrbitParameterFit>"
)]
pub fn fit_sp3_ecef_orbit_parameters_with_formal_covariance_and_validity(
    product: &Sp3,
    satellite: &str,
    orientation_provider: &Iers2010EarthOrientationProvider,
    initial_state: Option<CartesianState>,
    options: &OrbitParameterFitOptions,
    #[wasm_bindgen(unchecked_param_type = "Ut1Validity")] mode: String,
) -> JsResult<JsValue> {
    let result = core::fit_sp3_ecef_orbit_parameters_with_formal_covariance_and_validity(
        &product.inner,
        parse_sat(satellite)?,
        orientation_provider.0.as_ref(),
        initial_state.map(|state| state.0),
        &options.inner,
        ut1_validity(Some(mode))?,
    )
    .map_err(fit_error)?;
    validated_object(
        &FormalOrbitParameterFit(result.value).into(),
        result.degraded,
    )
}

#[wasm_bindgen(typescript_custom_section)]
const PARAMETER_FIT_TYPES: &str = r#"
/** Optional controls for normalized-driver Gauss-Newton QR estimation. */
export interface NormalizedQrOptionsInput {
    positionScaleM?: number | null;
    positionToleranceM?: number | null;
    qrThreshold?: number | null;
    covarianceThreshold?: number | null;
    maxEvaluations?: number | null;
    forceParameterScales?: Record<string, number> | null;
}

/** Controls for a force-parameter fit. */
export interface OrbitParameterFitInput {
    forceModel?: NumericalForceModel | null;
    additionalForces?: readonly ForceModel[];
    drag?: NumericalDragOptions | null;
    spaceWeather?: SpaceWeatherSourceInput | null;
    estimatedParameters?: string[] | null;
    /** `"dp54"` is Dormand–Prince 5(4). Without it the method is that of the estimator: Dormand–Prince 8(5,3) for normalized QR, 5(4) for column-scaled. */
    integrator?: "rk4" | "dp54" | null;
    integratorOptions?: IntegratorOptions | null;
    observationSigmaM?: number | null;
    maxIterations?: number | null;
    convergenceThreshold?: number | null;
    maxConditionNumber?: number | null;
    minLedgerSamples?: number | null;
    estimator?: OrbitParameterEstimator | null;
}

/** Binary64 diagnostic value, including infinities. */
export interface OrbitParameterFitDiagnosticNumber { decimal: string; bitsHex: string }

/** Details returned by force-parameter fitting. */
export type OrbitParameterFitErrorDetail =
  | { kind: "fit"; cause: OrbitFitErrorDetail }
  | { kind: "invalidParameter"; name: string; reason: string }
  | { kind: "unobservableParameter"; satellite: string; name: string }
  | { kind: "singularNormalEquations"; satellite: string; conditionNumber: OrbitParameterFitDiagnosticNumber; weakest: [string, number][] }
  | { kind: "illConditionedNormalEquations"; satellite: string; conditionNumber: OrbitParameterFitDiagnosticNumber; limit: OrbitParameterFitDiagnosticNumber; weakest: [string, number][] }
  | { kind: "numericalFailure"; satellite: string; quantity: string }
  | { kind: "didNotConverge"; satellite: string; iterations: number; lastStepSigmas: OrbitParameterFitDiagnosticNumber };

/** Error thrown by force-parameter fitting. */
export interface OrbitParameterFitError extends Error {
    readonly name: "OrbitParameterFitError";
    readonly kind: OrbitParameterFitErrorDetail["kind"];
    readonly detail: OrbitParameterFitErrorDetail;
}
"#;
