//! Multi-epoch static positioning binding.
//!
//! Each epoch uses the established SPP request shape, then the binding stacks
//! those epochs into the core `solve_static` entry point. The wrapper returns the
//! shared position, epoch-local clocks, covariance blocks, residuals, influence
//! diagnostics, and solve metadata without changing the core result.

use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

use sidereon_core::atmosphere::NequickGArithmetic;
use sidereon_core::positioning::{
    solve_static as core_solve_static, QzssClock, RobustConfig as CoreRobustConfig,
    StaticInfluenceStatus as CoreInfluenceStatus, StaticSolution as CoreStaticSolution,
    StaticSolveOptions as CoreStaticSolveOptions, TroposphereModel, DEFAULT_HUBER_K,
    DEFAULT_ROBUST_MAX_OUTER, DEFAULT_ROBUST_OUTER_TOL_M, DEFAULT_ROBUST_SCALE_FLOOR_M,
};
use sidereon_core::positioning::{
    NequickGArithmeticSource, SolveInputs, StaticEpoch as CoreStaticEpoch,
};
use sidereon_core::{GnssSystem, Wgs84Geodetic};

use crate::ephemeris_source::AnySource;
use crate::error::{agrees, engine_error, range_error, type_error};
use crate::geometry_quality::GeometryQuality;
use crate::marshal::mat3_flat;
use crate::positioning_error::{positioning_error, static_detail};
use crate::spp;

#[wasm_bindgen(typescript_custom_section)]
const STATIC_SOLUTION_ROW_TYPES: &str = r#"
export interface StaticClockBias {
  epochIndex: number;
  system: string;
  clockS: number;
}

export interface StaticSolutionResidual {
  epochIndex: number;
  satelliteId: string;
  residualM: number;
  baseWeight: number;
  effectiveWeight: number;
  robustWeightRatio: number;
}

export type StaticInfluenceStatusLabel =
  | "solved"
  | "tooFewMeasurements"
  | "singularGeometry"
  | "invalidInput"
  | "ephemerisUnavailable"
  | "solveFailed";

export interface StaticEpochInfluence {
  epochIndex: number;
  omittedMeasurements: number;
  status: StaticInfluenceStatusLabel;
  positionDeltaM: [number, number, number] | null;
  positionDeltaNormM: number | null;
  residualRmsM: number | null;
  minRobustWeightRatio: number;
}

export interface StaticSatelliteInfluence {
  epochIndex: number;
  satelliteId: string;
  status: StaticInfluenceStatusLabel;
  positionDeltaM: [number, number, number] | null;
  positionDeltaNormM: number | null;
  residualRmsM: number | null;
  residualM: number;
  baseWeight: number;
  effectiveWeight: number;
  robustWeightRatio: number;
}

export interface StaticSatelliteBatchInfluence {
  satelliteId: string;
  omittedMeasurements: number;
  status: StaticInfluenceStatusLabel;
  positionDeltaM: [number, number, number] | null;
  positionDeltaNormM: number | null;
  residualRmsM: number | null;
  minRobustWeightRatio: number;
}
"#;

fn to_js<T: Serialize>(value: &T) -> Result<JsValue, JsValue> {
    value
        .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
        .map_err(|e| engine_error(format!("failed to serialize result: {e}")))
}

fn system_label(system: GnssSystem) -> &'static str {
    system.as_str()
}

fn influence_status_label_core(status: CoreInfluenceStatus) -> &'static str {
    match status {
        CoreInfluenceStatus::Solved => "solved",
        CoreInfluenceStatus::TooFewMeasurements => "tooFewMeasurements",
        CoreInfluenceStatus::SingularGeometry => "singularGeometry",
        CoreInfluenceStatus::InvalidInput => "invalidInput",
        CoreInfluenceStatus::EphemerisUnavailable => "ephemerisUnavailable",
        CoreInfluenceStatus::SolveFailed => "solveFailed",
    }
}

fn influence_status_name(status: StaticInfluenceStatus) -> &'static str {
    match status {
        StaticInfluenceStatus::Solved => "solved",
        StaticInfluenceStatus::TooFewMeasurements => "tooFewMeasurements",
        StaticInfluenceStatus::SingularGeometry => "singularGeometry",
        StaticInfluenceStatus::InvalidInput => "invalidInput",
        StaticInfluenceStatus::EphemerisUnavailable => "ephemerisUnavailable",
        StaticInfluenceStatus::SolveFailed => "solveFailed",
    }
}

fn robust_config(input: &RobustInput) -> Result<CoreRobustConfig, JsValue> {
    let huber_k = input.huber_k.unwrap_or(DEFAULT_HUBER_K);
    let scale_floor_m = input.scale_floor_m.unwrap_or(DEFAULT_ROBUST_SCALE_FLOOR_M);
    let outer_tol_m = input.outer_tol_m.unwrap_or(DEFAULT_ROBUST_OUTER_TOL_M);
    let max_outer = input.max_outer.unwrap_or(DEFAULT_ROBUST_MAX_OUTER);
    if !(huber_k.is_finite() && huber_k > 0.0) {
        return Err(range_error(
            "robust.huberK must be a finite positive number",
        ));
    }
    if !(scale_floor_m.is_finite() && scale_floor_m > 0.0) {
        return Err(range_error(
            "robust.scaleFloorM must be a finite positive number",
        ));
    }
    if !(outer_tol_m.is_finite() && outer_tol_m > 0.0) {
        return Err(range_error(
            "robust.outerTolM must be a finite positive number",
        ));
    }
    if max_outer < 1 {
        return Err(range_error("robust.maxOuter must be at least 1"));
    }
    let mut cfg = CoreRobustConfig::default();
    cfg.huber_k = huber_k;
    cfg.scale_floor_m = scale_floor_m;
    cfg.max_outer = max_outer;
    cfg.outer_tol_m = outer_tol_m;
    Ok(cfg)
}

fn decode_epoch_array(epochs: JsValue) -> Result<Vec<JsValue>, JsValue> {
    if !crate::decode::is_array(&epochs)? {
        return Err(type_error("epochs must be an array"));
    }
    let array = crate::decode::array_from(&epochs)?;
    Ok((0..array.length()).map(|idx| array.get(idx)).collect())
}

/// A setting of the whole solve: that of the options, else that of the epochs.
/// Everything that is stated has to be the same value.
fn shared_setting<T: PartialEq + Copy>(
    name: &str,
    option: Option<T>,
    epochs: &[spp::EpochSettings],
    setting: impl Fn(&spp::EpochSettings) -> Option<T>,
) -> Result<Option<T>, JsValue> {
    let value = option.or_else(|| epochs.iter().find_map(&setting));
    let Some(value) = value else {
        return Ok(None);
    };
    if epochs.iter().all(|epoch| agrees(&setting(epoch), &[value])) {
        return Ok(Some(value));
    }
    Err(type_error(&match option {
        Some(_) => format!("static options.{name} differs from the {name} that an epoch states"),
        None => format!("static epochs select different {name} values, a static solve has one"),
    }))
}

fn static_options(
    options: JsValue,
    inputs: &[SolveInputs],
    epochs: &[spp::EpochSettings],
) -> Result<(CoreStaticSolveOptions, NequickGArithmetic), JsValue> {
    let mut input: StaticSolveOptionsInput = if options.is_undefined() || options.is_null() {
        StaticSolveOptionsInput::default()
    } else {
        spp::validate_nested_validation_keys(&options)?;
        crate::decode::from_value(options)
            .map_err(|e| type_error(&format!("invalid static solve options: {e}")))?
    };
    let troposphere_model = input.troposphere_model.map(TroposphereModel::from);
    let arithmetic = input.nequick_g_arithmetic.map(NequickGArithmetic::from);
    let ionosphere = inputs.iter().any(|epoch| epoch.corrections.ionosphere);

    let mut options = CoreStaticSolveOptions::default();
    if let Some(subproblem) = crate::fit_options::parse_subproblem(input.subproblem.take())? {
        options.subproblem = subproblem;
    }
    options.initial_position_m = input.initial_position_m.unwrap_or_default();
    if input.initial_position_m.is_none() {
        options = options.with_start_of_first_epoch(inputs);
    }
    options.with_geodetic = shared_setting("withGeodetic", input.with_geodetic, epochs, |epoch| {
        epoch.with_geodetic
    })?
    .unwrap_or(options.with_geodetic);
    let robust = input.robust.as_ref().map(robust_config).transpose()?;
    options.robust = shared_setting("robust", robust, epochs, |epoch| epoch.robust)?;
    let qzss_clock = input.qzss_clock.map(QzssClock::from);
    options.qzss_clock = shared_setting("qzssClock", qzss_clock, epochs, |epoch| epoch.qzss_clock)?
        .unwrap_or_default();
    options.troposphere_model =
        shared_setting("troposphereModel", troposphere_model, epochs, |epoch| {
            epoch.troposphere_model
        })?
        .unwrap_or_default();
    let policy = input.stated_policy()?;
    let shared = |name, limit: fn(&spp::StatedPolicy) -> Option<f64>| {
        shared_setting(name, limit(&policy), epochs, |epoch| limit(&epoch.policy))
    };
    let policy = spp::StatedPolicy {
        max_pdop: shared("maxPdop", |policy| policy.max_pdop)?,
        max_gdop: shared("maxGdop", |policy| policy.max_gdop)?,
        min_plausible_radius_m: shared("minPlausibleRadiusM", |policy| {
            policy.min_plausible_radius_m
        })?,
        max_plausible_radius_m: shared("maxPlausibleRadiusM", |policy| {
            policy.max_plausible_radius_m
        })?,
        max_converged_residual_rms_m: shared("maxConvergedResidualRmsM", |policy| {
            policy.max_converged_residual_rms_m
        })?,
        coarse_search_seeds: shared_setting(
            "coarseSearchSeeds",
            policy.coarse_search_seeds,
            epochs,
            |epoch| epoch.policy.coarse_search_seeds,
        )?,
    }
    .to_core()?;
    options.validation = policy.validation;
    options.coarse_search_seeds = policy.coarse_search_seeds;
    let arithmetic = shared_setting("nequickGArithmetic", arithmetic, epochs, |epoch| {
        epoch.nequick_g_arithmetic
    })?
    .unwrap_or_default();
    if ionosphere && !epochs.iter().any(|epoch| epoch.evaluates_nequick) {
        spp::reject_unused_arithmetic(arithmetic)?;
    }
    if options.troposphere_model == TroposphereModel::Rtklib {
        for met in epochs.iter().filter_map(|epoch| epoch.met) {
            spp::reject_unread_weather(met)?;
        }
    }
    Ok((options, arithmetic))
}

pub(crate) fn solve_over(
    source: &dyn AnySource,
    epochs: JsValue,
    options: JsValue,
) -> Result<StaticSolution, JsValue> {
    let epoch_values = decode_epoch_array(epochs)?;
    let mut inputs = Vec::with_capacity(epoch_values.len());
    let mut settings = Vec::with_capacity(epoch_values.len());
    for value in epoch_values {
        let (epoch, stated) = spp::build_static_epoch(value, source)?;
        settings.push(stated);
        inputs.push(epoch);
    }

    let (options, nequick_g_arithmetic) = static_options(options, &inputs, &settings)?;
    let core_epochs: Vec<_> = inputs
        .into_iter()
        .map(CoreStaticEpoch::from_solve_inputs)
        .collect();
    let source = NequickGArithmeticSource::new(source, nequick_g_arithmetic);
    let inner = core_solve_static(&source, &core_epochs, options)
        .map_err(|e| positioning_error(&static_detail(&e)))?;
    let extrapolated_sats = inner
        .extrapolated_sats(&source, &core_epochs)
        .iter()
        .map(|sats| spp::sat_tokens(sats))
        .collect();
    Ok(StaticSolution {
        inner,
        extrapolated_sats,
    })
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct StaticSolveOptionsInput {
    #[serde(default, deserialize_with = "crate::exact::option_vec3")]
    initial_position_m: Option<[f64; 3]>,
    with_geodetic: Option<bool>,
    robust: Option<RobustInput>,
    qzss_clock: Option<spp::QzssClockInput>,
    troposphere_model: Option<spp::TroposphereModelInput>,
    nequick_g_arithmetic: Option<crate::ionosphere::NequickGArithmeticInput>,
    max_pdop: Option<f64>,
    max_gdop: Option<f64>,
    min_plausible_radius_m: Option<f64>,
    max_plausible_radius_m: Option<f64>,
    max_converged_residual_rms_m: Option<f64>,
    coarse_search_seeds: Option<usize>,
    validation: Option<spp::SolutionValidationInput>,
    subproblem: Option<crate::fit_options::EnumOrLabel>,
}

impl StaticSolveOptionsInput {
    fn stated_policy(&self) -> Result<spp::StatedPolicy, JsValue> {
        spp::StatedPolicy {
            max_pdop: self.max_pdop,
            max_gdop: self.max_gdop,
            min_plausible_radius_m: self.min_plausible_radius_m,
            max_plausible_radius_m: self.max_plausible_radius_m,
            max_converged_residual_rms_m: self.max_converged_residual_rms_m,
            coarse_search_seeds: self.coarse_search_seeds,
        }
        .with_nested(self.validation.as_ref())
    }
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct RobustInput {
    huber_k: Option<f64>,
    scale_floor_m: Option<f64>,
    max_outer: Option<usize>,
    outer_tol_m: Option<f64>,
    #[serde(default, rename = "nequickGArithmetic")]
    _nequick_g_arithmetic: crate::ionosphere::MisplacedNequickGArithmetic,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StaticClockBiasJs {
    epoch_index: usize,
    system: String,
    clock_s: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StaticResidualJs {
    epoch_index: usize,
    satellite_id: String,
    residual_m: f64,
    base_weight: f64,
    effective_weight: f64,
    robust_weight_ratio: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StaticEpochInfluenceJs {
    epoch_index: usize,
    omitted_measurements: usize,
    status: &'static str,
    position_delta_m: Option<[f64; 3]>,
    position_delta_norm_m: Option<f64>,
    residual_rms_m: Option<f64>,
    min_robust_weight_ratio: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StaticSatelliteInfluenceJs {
    epoch_index: usize,
    satellite_id: String,
    status: &'static str,
    position_delta_m: Option<[f64; 3]>,
    position_delta_norm_m: Option<f64>,
    residual_rms_m: Option<f64>,
    residual_m: f64,
    base_weight: f64,
    effective_weight: f64,
    robust_weight_ratio: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StaticSatelliteBatchInfluenceJs {
    satellite_id: String,
    omitted_measurements: usize,
    status: &'static str,
    position_delta_m: Option<[f64; 3]>,
    position_delta_norm_m: Option<f64>,
    residual_rms_m: Option<f64>,
    min_robust_weight_ratio: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StaticMetadataJs {
    iterations: usize,
    converged: bool,
    status: &'static str,
    outer_iterations: usize,
    final_robust_scale_m: Option<f64>,
    used_measurements: usize,
    n_parameters: usize,
    redundancy: isize,
}

/// Status for a leave-one-out static positioning diagnostic.
#[wasm_bindgen]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StaticInfluenceStatus {
    /// The diagnostic solve completed.
    Solved,
    /// The omitted subset left too few measurements.
    TooFewMeasurements,
    /// The diagnostic geometry was singular.
    SingularGeometry,
    /// Input validation failed for the diagnostic subset.
    InvalidInput,
    /// Ephemeris was unavailable for the diagnostic subset.
    EphemerisUnavailable,
    /// The diagnostic subset failed for another reason.
    SolveFailed,
}

impl From<CoreInfluenceStatus> for StaticInfluenceStatus {
    fn from(value: CoreInfluenceStatus) -> Self {
        match value {
            CoreInfluenceStatus::Solved => Self::Solved,
            CoreInfluenceStatus::TooFewMeasurements => Self::TooFewMeasurements,
            CoreInfluenceStatus::SingularGeometry => Self::SingularGeometry,
            CoreInfluenceStatus::InvalidInput => Self::InvalidInput,
            CoreInfluenceStatus::EphemerisUnavailable => Self::EphemerisUnavailable,
            CoreInfluenceStatus::SolveFailed => Self::SolveFailed,
        }
    }
}

/// Stable string label for a [`StaticInfluenceStatus`] enum value.
#[wasm_bindgen(js_name = staticInfluenceStatusLabel)]
pub fn static_influence_status_label(status: StaticInfluenceStatus) -> String {
    influence_status_name(status).to_string()
}

/// Multi-epoch static receiver solution.
#[wasm_bindgen]
pub struct StaticSolution {
    inner: CoreStaticSolution,
    extrapolated_sats: Vec<Vec<String>>,
}

#[wasm_bindgen]
impl StaticSolution {
    /// Satellites of each epoch whose state the solve extrapolated, as
    /// `extrapolatedSats` of an SPP solution.
    #[wasm_bindgen(getter, js_name = extrapolatedSats, unchecked_return_type = "string[][]")]
    pub fn extrapolated_sats(&self) -> Result<JsValue, JsValue> {
        serde_wasm_bindgen::to_value(&self.extrapolated_sats)
            .map_err(|error| engine_error(error.to_string()))
    }

    /// ECEF position as `[x, y, z]`, metres.
    #[wasm_bindgen(getter, js_name = positionM)]
    pub fn position_m(&self) -> Vec<f64> {
        self.inner.position.as_array().to_vec()
    }

    /// ECEF X, metres.
    #[wasm_bindgen(getter, js_name = xM)]
    pub fn x_m(&self) -> f64 {
        self.inner.position.x_m
    }

    /// ECEF Y, metres.
    #[wasm_bindgen(getter, js_name = yM)]
    pub fn y_m(&self) -> f64 {
        self.inner.position.y_m
    }

    /// ECEF Z, metres.
    #[wasm_bindgen(getter, js_name = zM)]
    pub fn z_m(&self) -> f64 {
        self.inner.position.z_m
    }

    /// `[latRad, lonRad, heightM]` when geodetic output was requested.
    #[wasm_bindgen(getter)]
    pub fn geodetic(&self) -> Option<Vec<f64>> {
        self.inner.geodetic.map(
            |Wgs84Geodetic {
                 lat_rad,
                 lon_rad,
                 height_m,
             }| vec![lat_rad, lon_rad, height_m],
        )
    }

    /// Epoch-local receiver clocks as `{ epochIndex, system, clockS }[]`.
    #[wasm_bindgen(getter, js_name = perEpochClocks, unchecked_return_type = "StaticClockBias[]")]
    pub fn per_epoch_clocks(&self) -> Result<JsValue, JsValue> {
        let clocks = self
            .inner
            .per_epoch_clock
            .iter()
            .map(|clock| StaticClockBiasJs {
                epoch_index: clock.epoch_index,
                system: system_label(clock.system).to_string(),
                clock_s: clock.clock_s,
            })
            .collect::<Vec<_>>();
        to_js(&clocks)
    }

    /// Full state covariance, flat row-major square matrix in square metres.
    #[wasm_bindgen(getter, js_name = stateCovarianceM2)]
    pub fn state_covariance_m2(&self) -> Vec<f64> {
        self.inner
            .covariance
            .state_m2
            .iter()
            .flatten()
            .copied()
            .collect()
    }

    /// State covariance matrix dimension.
    #[wasm_bindgen(getter, js_name = stateParameterCount)]
    pub fn state_parameter_count(&self) -> usize {
        self.inner.covariance.state_m2.len()
    }

    /// ECEF position covariance, flat row-major 3-by-3 in square metres.
    #[wasm_bindgen(getter, js_name = positionCovarianceEcefM2)]
    pub fn position_covariance_ecef_m2(&self) -> Vec<f64> {
        mat3_flat(&self.inner.covariance.position_ecef_m2)
    }

    /// ENU position covariance, flat row-major 3-by-3 in square metres.
    #[wasm_bindgen(getter, js_name = positionCovarianceEnuM2)]
    pub fn position_covariance_enu_m2(&self) -> Vec<f64> {
        mat3_flat(&self.inner.covariance.position_enu_m2)
    }

    /// Post-fit residuals as `{ epochIndex, satelliteId, residualM, ... }[]`.
    #[wasm_bindgen(getter, unchecked_return_type = "StaticSolutionResidual[]")]
    pub fn residuals(&self) -> Result<JsValue, JsValue> {
        let residuals = self
            .inner
            .residuals_m
            .iter()
            .map(|row| StaticResidualJs {
                epoch_index: row.epoch_index,
                satellite_id: row.satellite_id.to_string(),
                residual_m: row.residual_m,
                base_weight: row.base_weight,
                effective_weight: row.effective_weight,
                robust_weight_ratio: row.robust_weight_ratio,
            })
            .collect::<Vec<_>>();
        to_js(&residuals)
    }

    /// Root-mean-square of the unweighted post-fit residuals, metres.
    #[wasm_bindgen(getter, js_name = residualRmsM)]
    pub fn residual_rms_m(&self) -> f64 {
        self.inner.residual_rms_m()
    }

    /// Used satellite tokens grouped by input epoch.
    #[wasm_bindgen(getter, js_name = usedSats, unchecked_return_type = "string[][]")]
    pub fn used_sats(&self) -> Result<JsValue, JsValue> {
        let used = self
            .inner
            .used_sats
            .iter()
            .map(|epoch| epoch.iter().map(ToString::to_string).collect::<Vec<_>>())
            .collect::<Vec<_>>();
        to_js(&used)
    }

    /// Rejected satellites grouped by input epoch, each as
    /// `{ satelliteId, reason }` with the reasons `SppSolution.rejectedSats`
    /// reports. An ionosphere-corrected epoch leaves out a satellite with no
    /// resolvable carrier as `"ionosphereCarrierUnresolved"` and keeps its
    /// other satellites.
    #[wasm_bindgen(
        getter,
        js_name = rejectedSats,
        unchecked_return_type = "SppRejectedSatellite[][]"
    )]
    pub fn rejected_sats(&self) -> Result<JsValue, JsValue> {
        let rejected = self
            .inner
            .rejected_sats
            .iter()
            .map(|epoch| {
                epoch
                    .iter()
                    .map(spp::RejectedSatJs::from)
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>();
        to_js(&rejected)
    }

    /// Geometry observability and covariance-validation diagnostics.
    #[wasm_bindgen(getter, js_name = geometryQuality)]
    pub fn geometry_quality(&self) -> GeometryQuality {
        self.inner.geometry_quality.into()
    }

    /// Solver iteration, convergence, and redundancy metadata. `status` is
    /// `"SelectionSettled"` when the solve converged; `"OuterBudgetExhausted"`
    /// and `"OuterOscillation"` identify robust solves that did not settle.
    #[wasm_bindgen(getter, unchecked_return_type = "StaticSolveMetadata")]
    pub fn metadata(&self) -> Result<JsValue, JsValue> {
        to_js(&StaticMetadataJs {
            iterations: self.inner.metadata.iterations,
            converged: self.inner.metadata.converged,
            status: crate::spp::solve_status_label(self.inner.metadata.status),
            outer_iterations: self.inner.metadata.outer_iterations,
            final_robust_scale_m: self.inner.metadata.final_robust_scale_m,
            used_measurements: self.inner.metadata.used_measurements,
            n_parameters: self.inner.metadata.n_parameters,
            redundancy: self.inner.metadata.redundancy,
        })
    }

    /// The UT1 departure that the ephemeris source accepted under a permissive UT1 policy:
    /// `"beforeCoverage"` or `"afterCoverage"`, or `undefined` when every state was
    /// produced inside UT1 coverage or read no UT1.
    #[wasm_bindgen(getter, js_name = ut1Degraded, unchecked_return_type = "Ut1DegradeReason | undefined")]
    pub fn ut1_degraded(&self) -> Option<String> {
        self.inner
            .metadata
            .ut1_degraded
            .map(|reason| spp::degrade_reason_label(reason).to_owned())
    }

    /// Leave-one-epoch-out diagnostics.
    #[wasm_bindgen(getter, js_name = perEpochInfluence, unchecked_return_type = "StaticEpochInfluence[]")]
    pub fn per_epoch_influence(&self) -> Result<JsValue, JsValue> {
        let values = self
            .inner
            .per_epoch_influence
            .iter()
            .map(|row| StaticEpochInfluenceJs {
                epoch_index: row.epoch_index,
                omitted_measurements: row.omitted_measurements,
                status: influence_status_label_core(row.status),
                position_delta_m: row.position_delta_m,
                position_delta_norm_m: row.position_delta_norm_m,
                residual_rms_m: row.residual_rms_m,
                min_robust_weight_ratio: row.min_robust_weight_ratio,
            })
            .collect::<Vec<_>>();
        to_js(&values)
    }

    /// Leave-one-satellite-out diagnostics per epoch.
    #[wasm_bindgen(getter, js_name = perSatelliteInfluence, unchecked_return_type = "StaticSatelliteInfluence[]")]
    pub fn per_satellite_influence(&self) -> Result<JsValue, JsValue> {
        let values = self
            .inner
            .per_satellite_influence
            .iter()
            .map(|row| StaticSatelliteInfluenceJs {
                epoch_index: row.epoch_index,
                satellite_id: row.satellite_id.to_string(),
                status: influence_status_label_core(row.status),
                position_delta_m: row.position_delta_m,
                position_delta_norm_m: row.position_delta_norm_m,
                residual_rms_m: row.residual_rms_m,
                residual_m: row.residual_m,
                base_weight: row.base_weight,
                effective_weight: row.effective_weight,
                robust_weight_ratio: row.robust_weight_ratio,
            })
            .collect::<Vec<_>>();
        to_js(&values)
    }

    /// Leave-one-satellite-out diagnostics across every epoch.
    #[wasm_bindgen(getter, js_name = perSatelliteBatchInfluence, unchecked_return_type = "StaticSatelliteBatchInfluence[]")]
    pub fn per_satellite_batch_influence(&self) -> Result<JsValue, JsValue> {
        let values = self
            .inner
            .per_satellite_batch_influence
            .iter()
            .map(|row| StaticSatelliteBatchInfluenceJs {
                satellite_id: row.satellite_id.to_string(),
                omitted_measurements: row.omitted_measurements,
                status: influence_status_label_core(row.status),
                position_delta_m: row.position_delta_m,
                position_delta_norm_m: row.position_delta_norm_m,
                residual_rms_m: row.residual_rms_m,
                min_robust_weight_ratio: row.min_robust_weight_ratio,
            })
            .collect::<Vec<_>>();
        to_js(&values)
    }
}

/// Solve one static receiver position from multiple SPP-shaped epochs over any
/// ephemeris source.
///
/// The call is synchronous and blocks its thread; see `StaticSolveOptions`.
#[wasm_bindgen(js_name = solveStatic)]
pub fn solve_static(
    source: &crate::ephemeris_source::EphemerisSource,
    #[wasm_bindgen(unchecked_param_type = "readonly SppRequest[]")] epochs: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "StaticSolveOptions | null")] options: JsValue,
) -> Result<StaticSolution, JsValue> {
    source.with(|source| solve_over(source, epochs, options))
}
