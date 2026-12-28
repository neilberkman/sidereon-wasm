//! RTK baseline solving: static float and validated fixed.
//!
//! The RTK epoch input is a structured record (per-satellite base/rover
//! code+phase plus transmit-time satellite positions) that the engine builds
//! from RINEX+SP3 upstream. This binding only MARSHALS that record: idiomatic JS
//! objects are deserialized into mirror structs, rebuilt into the
//! `sidereon-core` input types, and handed to `sidereon::solve_rtk_float` /
//! `sidereon::solve_rtk_fixed`. No modeling happens here.

use std::collections::BTreeMap;

use serde::Deserialize;
use wasm_bindgen::prelude::*;

use sidereon_core::estimation::{
    EstimateError, EstimateInput, EstimateOutput, StrategyId, Technique,
};
use sidereon_core::rtk_filter::{
    defaults::{
        AMBIGUITY_TOL_M, MAX_ITERATIONS, PARTIAL_MIN_AMBIGUITIES, POSITION_TOL_M, RATIO_THRESHOLD,
    },
    AmbiguityScale, AmbiguitySet, Epoch, FixedSolveOpts, FloatBaselineSolution, FloatResidual,
    FloatSolveOpts, IntegerStatus, MeasModel, ResidualValidationOpts, SatMeas, StochasticModel,
    ValidatedFixedBaselineSolution, ValidatedFixedSolveOpts,
};

use crate::error::{engine_error, stated, type_error};
use crate::estimation_strategy::estimate;
use crate::geometry_quality::GeometryQuality;
use crate::rtk_arc::{
    float_solve_status_label, serialize_to_js, ReceiverAntennaCorrectionsInput, ResidualObject,
    ResidualValidationObject, SearchSummary,
};

#[wasm_bindgen(typescript_custom_section)]
const RTK_SOLVE_TYPES: &str = r#"
/** The undifferenced observations of one satellite at both receivers. Further properties are ignored. */
export interface RtkSatelliteMeasurement {
  sat: string;
  sdAmbiguityId: string;
  baseCodeM: number;
  basePhaseM: number;
  roverCodeM: number;
  roverPhaseM: number;
  baseTxPos: Vec3;
  roverTxPos: Vec3;
  pos: Vec3;
}

/** Further properties are ignored, and so is a misspelled optional one. */
export interface RtkSolveEpoch {
  references: readonly RtkSatelliteMeasurement[];
  nonref: readonly RtkSatelliteMeasurement[];
  dtS: number;
  velocityMps?: Vec3 | null;
}

export interface RtkFloatConfig {
  epochs: readonly RtkSolveEpoch[];
  base: Vec3;
  ambiguityIds: readonly string[];
  model: RtkMeasModel;
  /** Defaults to zero. */
  initialBaselineM?: Vec3 | null;
  options?: RtkFloatSolveOptions | null;
  /** Moves the observations of both receivers from the phase centers of their antennas to the reference points. */
  receiverAntennaCorrections?: RtkReceiverAntennaCorrections | null;
}

export interface RtkFixedConfig {
  epochs: readonly RtkSolveEpoch[];
  base: Vec3;
  ambiguityIds: readonly string[];
  ambiguitySatellites: Record<string, string>;
  wavelengthsM: Record<string, number>;
  offsetsM: Record<string, number>;
  floatOnlySystems?: readonly string[] | null;
  model: RtkMeasModel;
  floatOptions?: RtkFloatSolveOptions | null;
  fixedOptions?: RtkFixedSolveOptions | null;
  residualOptions?: RtkResidualValidationOptions | null;
  /** Defaults to zero. */
  initialBaselineM?: Vec3 | null;
  /** Moves the observations of both receivers from the phase centers of their antennas to the reference points. */
  receiverAntennaCorrections?: RtkReceiverAntennaCorrections | null;
}
"#;

// --- input objects ----------------------------------------------------------

/// One satellite's base/rover measurements for an RTK epoch.
#[derive(Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
pub(crate) struct SatMeasInput {
    sat: String,
    sd_ambiguity_id: String,
    base_code_m: f64,
    base_phase_m: f64,
    rover_code_m: f64,
    rover_phase_m: f64,
    #[serde(deserialize_with = "crate::exact::vec3")]
    base_tx_pos: [f64; 3],
    #[serde(deserialize_with = "crate::exact::vec3")]
    rover_tx_pos: [f64; 3],
    #[serde(deserialize_with = "crate::exact::vec3")]
    pos: [f64; 3],
}

impl SatMeasInput {
    pub(crate) fn to_core(&self) -> SatMeas {
        SatMeas {
            sat: self.sat.clone(),
            sd_ambiguity_id: self.sd_ambiguity_id.clone(),
            base_code_m: self.base_code_m,
            base_phase_m: self.base_phase_m,
            rover_code_m: self.rover_code_m,
            rover_phase_m: self.rover_phase_m,
            base_tx_pos: self.base_tx_pos,
            rover_tx_pos: self.rover_tx_pos,
            pos: self.pos,
        }
    }
}

/// One RTK epoch with reference and non-reference satellite rows.
#[derive(Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
pub(crate) struct EpochInput {
    references: Vec<SatMeasInput>,
    nonref: Vec<SatMeasInput>,
    dt_s: f64,
    #[serde(default, deserialize_with = "crate::exact::option_vec3")]
    velocity_mps: Option<[f64; 3]>,
}

impl EpochInput {
    pub(crate) fn to_core(&self) -> Epoch {
        Epoch {
            references: self.references.iter().map(SatMeasInput::to_core).collect(),
            nonref: self.nonref.iter().map(SatMeasInput::to_core).collect(),
            velocity_mps: self.velocity_mps,
            dt_s: self.dt_s,
        }
    }
}

/// RTK measurement weighting and correction model.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MeasModelInput {
    code_sigma_m: f64,
    phase_sigma_m: f64,
    #[serde(default = "default_sagnac")]
    sagnac: bool,
    #[serde(default = "default_stochastic")]
    stochastic: String,
    #[serde(default)]
    elevation_weighting: bool,
}

fn default_sagnac() -> bool {
    sidereon_core::rtk_filter::defaults::SAGNAC
}
fn default_stochastic() -> String {
    "simple".to_string()
}

impl MeasModelInput {
    pub(crate) fn to_core(&self) -> Result<MeasModel, JsValue> {
        let stochastic = match self.stochastic.as_str() {
            "simple" => StochasticModel::Simple {
                elevation_weighting: self.elevation_weighting,
            },
            "rtklib" => {
                crate::error::reject_unused(
                    "the stochastic model \"rtklib\"",
                    &[stated(
                        "elevationWeighting",
                        Some(self.elevation_weighting),
                        &[false],
                    )],
                )?;
                StochasticModel::Rtklib
            }
            other => {
                return Err(type_error(&format!(
                    "invalid stochastic model {other:?}: expected \"simple\" or \"rtklib\""
                )))
            }
        };
        Ok(MeasModel {
            code_sigma_m: self.code_sigma_m,
            phase_sigma_m: self.phase_sigma_m,
            sagnac: self.sagnac,
            stochastic,
        })
    }
}

/// Iteration controls for an RTK float solve.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct FloatOptionsInput {
    position_tol_m: f64,
    ambiguity_tol_m: f64,
    max_iterations: usize,
}

impl Default for FloatOptionsInput {
    fn default() -> Self {
        Self {
            position_tol_m: POSITION_TOL_M,
            ambiguity_tol_m: AMBIGUITY_TOL_M,
            max_iterations: MAX_ITERATIONS,
        }
    }
}

impl FloatOptionsInput {
    pub(crate) fn to_core(&self) -> FloatSolveOpts {
        FloatSolveOpts {
            position_tol_m: self.position_tol_m,
            ambiguity_tol_m: self.ambiguity_tol_m,
            max_iterations: self.max_iterations,
        }
    }
}

/// Iteration and integer-search controls for RTK fixed solving.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct FixedOptionsInput {
    position_tol_m: f64,
    ambiguity_tol_m: f64,
    max_iterations: usize,
    ratio_threshold: f64,
    partial_ambiguity_resolution: bool,
    partial_min_ambiguities: usize,
}

impl Default for FixedOptionsInput {
    fn default() -> Self {
        Self {
            position_tol_m: POSITION_TOL_M,
            ambiguity_tol_m: AMBIGUITY_TOL_M,
            max_iterations: MAX_ITERATIONS,
            ratio_threshold: RATIO_THRESHOLD,
            partial_ambiguity_resolution: false,
            partial_min_ambiguities: PARTIAL_MIN_AMBIGUITIES,
        }
    }
}

impl FixedOptionsInput {
    pub(crate) fn to_core(&self) -> Result<FixedSolveOpts, JsValue> {
        if !self.partial_ambiguity_resolution {
            crate::error::reject_unused(
                "partialAmbiguityResolution false",
                &[stated(
                    "partialMinAmbiguities",
                    Some(self.partial_min_ambiguities),
                    &[PARTIAL_MIN_AMBIGUITIES],
                )],
            )?;
        }
        Ok(FixedSolveOpts {
            position_tol_m: self.position_tol_m,
            ambiguity_tol_m: self.ambiguity_tol_m,
            max_iterations: self.max_iterations,
            ratio_threshold: self.ratio_threshold,
            partial_ambiguity_resolution: self.partial_ambiguity_resolution,
            partial_min_ambiguities: self.partial_min_ambiguities,
        })
    }
}

/// Residual validation controls for RTK fixed solving.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct ResidualOptionsInput {
    threshold_sigma: Option<f64>,
    max_exclusions: usize,
}

impl Default for ResidualOptionsInput {
    fn default() -> Self {
        let ResidualValidationOpts {
            threshold_sigma,
            max_exclusions,
        } = ResidualValidationOpts::default();
        Self {
            threshold_sigma,
            max_exclusions,
        }
    }
}

impl ResidualOptionsInput {
    pub(crate) fn to_core(&self) -> ResidualValidationOpts {
        ResidualValidationOpts {
            threshold_sigma: self.threshold_sigma,
            max_exclusions: self.max_exclusions,
        }
    }
}

/// Complete typed input bundle for an RTK float solve.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FloatConfigInput {
    epochs: Vec<EpochInput>,
    #[serde(deserialize_with = "crate::exact::vec3")]
    base: [f64; 3],
    ambiguity_ids: Vec<String>,
    model: MeasModelInput,
    #[serde(default, deserialize_with = "crate::exact::vec3")]
    initial_baseline_m: [f64; 3],
    #[serde(default)]
    options: FloatOptionsInput,
    receiver_antenna_corrections: Option<ReceiverAntennaCorrectionsInput>,
}

/// Complete typed input bundle for an RTK fixed solve.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FixedConfigInput {
    epochs: Vec<EpochInput>,
    #[serde(deserialize_with = "crate::exact::vec3")]
    base: [f64; 3],
    ambiguity_ids: Vec<String>,
    ambiguity_satellites: BTreeMap<String, String>,
    wavelengths_m: BTreeMap<String, f64>,
    offsets_m: BTreeMap<String, f64>,
    model: MeasModelInput,
    #[serde(default)]
    float_options: FloatOptionsInput,
    #[serde(default)]
    fixed_options: FixedOptionsInput,
    #[serde(default)]
    residual_options: ResidualOptionsInput,
    #[serde(default)]
    float_only_systems: Vec<String>,
    #[serde(default, deserialize_with = "crate::exact::vec3")]
    initial_baseline_m: [f64; 3],
    receiver_antenna_corrections: Option<ReceiverAntennaCorrectionsInput>,
}

// --- solve entry points -----------------------------------------------------

/// Solve a static float RTK baseline.
///
/// `config` is a plain object; see the `RtkFloatConfig` TypeScript type. Throws
/// a `TypeError` for malformed input and a typed `PositioningError` if the core
/// solve fails.
#[wasm_bindgen(js_name = solveRtkFloat)]
pub fn solve_rtk_float(
    #[wasm_bindgen(unchecked_param_type = "RtkFloatConfig")] config: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "EstimationStrategy | null")] strategy: Option<
        String,
    >,
) -> Result<RtkFloatSolution, JsValue> {
    let cfg: FloatConfigInput = crate::decode::from_value(config)
        .map_err(|e| type_error(&format!("invalid RTK float config: {e}")))?;
    let strategy = crate::estimation_strategy::stated(Technique::Rtk, strategy)?
        .unwrap_or(StrategyId::rtk_reference());

    let epochs: Vec<Epoch> = cfg.epochs.iter().map(EpochInput::to_core).collect();
    let model = cfg.model.to_core()?;
    let antennas = cfg
        .receiver_antenna_corrections
        .as_ref()
        .map(ReceiverAntennaCorrectionsInput::to_core);

    match estimate(
        EstimateInput::RtkFloat {
            epochs: &epochs,
            base: cfg.base,
            ambiguity_ids: &cfg.ambiguity_ids,
            initial_baseline_m: cfg.initial_baseline_m,
            model: &model,
            opts: cfg.options.to_core(),
            receiver_antenna_corrections: antennas.as_ref(),
        },
        strategy,
    ) {
        Ok(EstimateOutput::RtkFloat(solution)) => Ok(RtkFloatSolution { inner: *solution }),
        Err(EstimateError::RtkFloat(cause)) => {
            Err(crate::positioning_error::rtk_float_error(&cause))
        }
        Ok(_) => Err(engine_error("the strategy gave another solution")),
        Err(error) => Err(engine_error(format!("{error:?}"))),
    }
}

/// Solve a static fixed RTK baseline with residual validation / FDE.
///
/// `config` is a plain object; see the `RtkFixedConfig` TypeScript type. Throws
/// a `TypeError` for malformed input and an `Error` if the solve fails.
///
/// `strategy` solves in another operation order, see [`describeEstimationStrategy`].
#[wasm_bindgen(js_name = solveRtkFixed)]
pub fn solve_rtk_fixed(
    #[wasm_bindgen(unchecked_param_type = "RtkFixedConfig")] config: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "EstimationStrategy | null")] strategy: Option<
        String,
    >,
) -> Result<RtkFixedSolution, JsValue> {
    let cfg: FixedConfigInput = crate::decode::from_value(config)
        .map_err(|e| type_error(&format!("invalid RTK fixed config: {e}")))?;
    let strategy = crate::estimation_strategy::stated(Technique::Rtk, strategy)?
        .unwrap_or(StrategyId::rtk_reference());

    let epochs: Vec<Epoch> = cfg.epochs.iter().map(EpochInput::to_core).collect();
    let model = cfg.model.to_core()?;
    let antennas = cfg
        .receiver_antenna_corrections
        .as_ref()
        .map(ReceiverAntennaCorrectionsInput::to_core);

    let ambiguities = AmbiguitySet {
        ids: &cfg.ambiguity_ids,
        satellites: &cfg.ambiguity_satellites,
        scale: AmbiguityScale {
            wavelengths_m: &cfg.wavelengths_m,
            offsets_m: &cfg.offsets_m,
        },
        float_only_systems: &cfg.float_only_systems,
    };

    let opts = ValidatedFixedSolveOpts {
        float: cfg.float_options.to_core(),
        fixed: cfg.fixed_options.to_core()?,
        residual: cfg.residual_options.to_core(),
    };

    match estimate(
        EstimateInput::RtkFixed {
            epochs: &epochs,
            base: cfg.base,
            initial_ambiguities: ambiguities,
            initial_baseline_m: cfg.initial_baseline_m,
            model: &model,
            opts,
            receiver_antenna_corrections: antennas.as_ref(),
        },
        strategy,
    ) {
        Ok(EstimateOutput::RtkFixed(solution)) => Ok(RtkFixedSolution { inner: *solution }),
        Err(EstimateError::RtkFixed(cause)) => {
            Err(crate::positioning_error::rtk_fixed_error(&cause))
        }
        Ok(_) => Err(engine_error("the strategy gave another solution")),
        Err(error) => Err(engine_error(format!("{error:?}"))),
    }
}

/// Map the core integer-status enum to a stable JS string.
fn integer_status_label(status: IntegerStatus) -> String {
    match status {
        IntegerStatus::Fixed => "Fixed".to_string(),
        IntegerStatus::NotFixed => "NotFixed".to_string(),
    }
}

/// Serialize an id-keyed map to a plain JS object (not a JS `Map`).
fn ambiguity_object<T: serde::Serialize>(entries: &[(String, T)]) -> JsValue {
    use serde::Serialize;
    let map: BTreeMap<&str, &T> = entries.iter().map(|(id, value)| (&**id, value)).collect();
    let serializer = serde_wasm_bindgen::Serializer::new().serialize_maps_as_objects(true);
    map.serialize(&serializer).unwrap_or(JsValue::UNDEFINED)
}

fn residual_rows(rows: &[FloatResidual]) -> Result<JsValue, JsValue> {
    serialize_to_js(&rows.iter().map(ResidualObject::from).collect::<Vec<_>>())
}

// --- result objects ---------------------------------------------------------

/// Static float RTK baseline solution.
#[wasm_bindgen]
pub struct RtkFloatSolution {
    inner: FloatBaselineSolution,
}

#[wasm_bindgen]
impl RtkFloatSolution {
    /// Baseline (rover minus base) as a `Float64Array` `[dx, dy, dz]`, metres.
    #[wasm_bindgen(getter, js_name = baselineM)]
    pub fn baseline_m(&self) -> Vec<f64> {
        self.inner.baseline_m.to_vec()
    }

    /// Float single-difference ambiguities, metres, as an id-keyed object.
    #[wasm_bindgen(getter, js_name = ambiguitiesM, unchecked_return_type = "Record<string, number>")]
    pub fn ambiguities_m(&self) -> JsValue {
        ambiguity_object(&self.inner.ambiguities_m)
    }

    /// Covariance of the baseline, 9 numbers, row-major, square metres.
    #[wasm_bindgen(getter, js_name = baselineCovarianceM2)]
    pub fn baseline_covariance_m2(&self) -> Vec<f64> {
        self.inner.baseline_covariance_m2.concat()
    }

    /// Ids of the ambiguities, in the order of `ambiguityCovarianceM2`.
    #[wasm_bindgen(getter, js_name = ambiguityIds)]
    pub fn ambiguity_ids(&self) -> Vec<String> {
        let ambiguities = self.inner.ambiguities_m.iter();
        ambiguities.map(|(id, _)| id.clone()).collect()
    }

    /// Covariance of the ambiguities, row-major, square metres, in the order of
    /// `ambiguityIds`.
    #[wasm_bindgen(getter, js_name = ambiguityCovarianceM2)]
    pub fn ambiguity_covariance_m2(&self) -> Vec<f64> {
        self.inner.ambiguity_covariance_m.clone()
    }

    /// Residuals of every satellite and epoch.
    #[wasm_bindgen(getter, unchecked_return_type = "RtkArcResidual[]")]
    pub fn residuals(&self) -> Result<JsValue, JsValue> {
        residual_rows(&self.inner.residuals)
    }

    /// What ended the iterations.
    #[wasm_bindgen(
        getter,
        unchecked_return_type = "\"StateTolerance\" | \"MaxIterations\""
    )]
    pub fn status(&self) -> String {
        float_solve_status_label(self.inner.status).to_string()
    }

    #[wasm_bindgen(getter, js_name = codeRmsM)]
    pub fn code_rms_m(&self) -> f64 {
        self.inner.code_rms_m
    }

    #[wasm_bindgen(getter, js_name = phaseRmsM)]
    pub fn phase_rms_m(&self) -> f64 {
        self.inner.phase_rms_m
    }

    #[wasm_bindgen(getter, js_name = weightedRmsM)]
    pub fn weighted_rms_m(&self) -> f64 {
        self.inner.weighted_rms_m
    }

    #[wasm_bindgen(getter)]
    pub fn converged(&self) -> bool {
        self.inner.converged
    }

    #[wasm_bindgen(getter)]
    pub fn iterations(&self) -> usize {
        self.inner.iterations
    }

    #[wasm_bindgen(getter, js_name = nObservations)]
    pub fn n_observations(&self) -> usize {
        self.inner.n_observations
    }

    /// Geometry observability and covariance-validation diagnostics for the
    /// final double-difference design. `ZeroRedundancy` bounds are unvalidated
    /// for snapshot solves, `Weak` bounds are unclamped, and rank-deficient
    /// designs are returned as a singular-geometry `Error`.
    #[wasm_bindgen(getter, js_name = geometryQuality)]
    pub fn geometry_quality(&self) -> GeometryQuality {
        self.inner.geometry_quality.into()
    }

    /// Observation redundancy, `nObs - nParams`, for the float design.
    #[wasm_bindgen(getter)]
    pub fn redundancy(&self) -> i32 {
        self.inner.geometry_quality.redundancy
    }

    /// Whether residual-based RAIM can test the float design.
    #[wasm_bindgen(getter, js_name = raimCheckable)]
    pub fn raim_checkable(&self) -> bool {
        self.inner.geometry_quality.raim_checkable
    }
}

/// Validated fixed RTK baseline solution.
#[wasm_bindgen]
pub struct RtkFixedSolution {
    pub(crate) inner: ValidatedFixedBaselineSolution,
}

#[wasm_bindgen]
impl RtkFixedSolution {
    /// Fixed (integer-resolved) baseline as a `Float64Array` `[dx, dy, dz]`, metres.
    #[wasm_bindgen(getter, js_name = fixedBaselineM)]
    pub fn fixed_baseline_m(&self) -> Vec<f64> {
        self.inner.fixed_solution.baseline_m.to_vec()
    }

    /// The underlying float baseline as a `Float64Array` `[dx, dy, dz]`, metres.
    #[wasm_bindgen(getter, js_name = floatBaselineM)]
    pub fn float_baseline_m(&self) -> Vec<f64> {
        self.inner.float_solution.baseline_m.to_vec()
    }

    /// The float solution that the integers were searched from. The caller frees it.
    #[wasm_bindgen(js_name = floatSolution)]
    pub fn float_solution(&self) -> RtkFloatSolution {
        RtkFloatSolution {
            inner: self.inner.float_solution.clone(),
        }
    }

    /// Fixed integers in cycles, by ambiguity id.
    #[wasm_bindgen(getter, js_name = fixedAmbiguitiesCycles, unchecked_return_type = "Record<string, number>")]
    pub fn fixed_ambiguities_cycles(&self) -> JsValue {
        ambiguity_object(&self.inner.fixed_solution.fixed_ambiguities_cycles)
    }

    /// Fixed ambiguities in metres, by ambiguity id.
    #[wasm_bindgen(getter, js_name = fixedAmbiguitiesM, unchecked_return_type = "Record<string, number>")]
    pub fn fixed_ambiguities_m(&self) -> JsValue {
        ambiguity_object(&self.inner.fixed_solution.fixed_ambiguities_m)
    }

    /// Ambiguities that stayed float, in metres, by ambiguity id.
    #[wasm_bindgen(getter, js_name = freeAmbiguitiesM, unchecked_return_type = "Record<string, number>")]
    pub fn free_ambiguities_m(&self) -> JsValue {
        ambiguity_object(&self.inner.fixed_solution.free_ambiguities_m)
    }

    /// Residuals of every satellite and epoch at the fixed solution.
    #[wasm_bindgen(getter, unchecked_return_type = "RtkArcResidual[]")]
    pub fn residuals(&self) -> Result<JsValue, JsValue> {
        residual_rows(&self.inner.fixed_solution.residuals)
    }

    /// The integer search with its float ambiguities and their covariance.
    #[wasm_bindgen(getter, unchecked_return_type = "RtkIntegerSearch")]
    pub fn search(&self) -> Result<JsValue, JsValue> {
        serialize_to_js(&SearchSummary::from(&self.inner.fixed_solution.search))
    }

    /// The test of the residuals, or `undefined` without a `thresholdSigma` for it.
    #[wasm_bindgen(getter, js_name = residualValidation, unchecked_return_type = "RtkResidualValidation | undefined")]
    pub fn residual_validation(&self) -> Result<JsValue, JsValue> {
        serialize_to_js(
            &self
                .inner
                .residual_validation
                .as_ref()
                .map(ResidualValidationObject::from),
        )
    }

    /// Ambiguity ids of the satellites that the solution uses.
    #[wasm_bindgen(getter, js_name = ambiguityIds)]
    pub fn ambiguity_ids(&self) -> Vec<String> {
        self.inner.ambiguity_ids.clone()
    }

    /// The satellite of each ambiguity id.
    #[wasm_bindgen(getter, js_name = ambiguitySatellites, unchecked_return_type = "Record<string, string>")]
    pub fn ambiguity_satellites(&self) -> Result<JsValue, JsValue> {
        serialize_to_js(&self.inner.ambiguity_satellites)
    }

    /// Iterations of the fixed solution.
    #[wasm_bindgen(getter)]
    pub fn iterations(&self) -> usize {
        self.inner.fixed_solution.iterations
    }

    /// What ended the iterations of the fixed solution.
    #[wasm_bindgen(
        getter,
        unchecked_return_type = "\"StateTolerance\" | \"MaxIterations\""
    )]
    pub fn status(&self) -> String {
        float_solve_status_label(self.inner.fixed_solution.status).to_string()
    }

    #[wasm_bindgen(getter, js_name = codeRmsM)]
    pub fn code_rms_m(&self) -> f64 {
        self.inner.fixed_solution.code_rms_m
    }

    #[wasm_bindgen(getter, js_name = phaseRmsM)]
    pub fn phase_rms_m(&self) -> f64 {
        self.inner.fixed_solution.phase_rms_m
    }

    #[wasm_bindgen(getter, js_name = weightedRmsM)]
    pub fn weighted_rms_m(&self) -> f64 {
        self.inner.fixed_solution.weighted_rms_m
    }

    #[wasm_bindgen(getter, js_name = nObservations)]
    pub fn n_observations(&self) -> usize {
        self.inner.fixed_solution.n_observations
    }

    /// Integer ambiguity-fix status: `"Fixed"` or `"NotFixed"`.
    #[wasm_bindgen(getter, js_name = integerStatus)]
    pub fn integer_status(&self) -> String {
        integer_status_label(self.inner.fixed_solution.search.integer_status)
    }

    /// Integer ambiguity ratio, or `undefined` when no ratio was computed.
    #[wasm_bindgen(getter, js_name = integerRatio)]
    pub fn integer_ratio(&self) -> Option<f64> {
        self.inner.fixed_solution.search.integer_ratio
    }

    #[wasm_bindgen(getter, js_name = integerCandidates)]
    pub fn integer_candidates(&self) -> usize {
        self.inner.fixed_solution.search.integer_candidates
    }

    #[wasm_bindgen(getter)]
    pub fn converged(&self) -> bool {
        self.inner.fixed_solution.converged
    }

    /// Geometry observability and covariance-validation diagnostics for the
    /// float design used by the integer-fixed solve.
    #[wasm_bindgen(getter, js_name = geometryQuality)]
    pub fn geometry_quality(&self) -> GeometryQuality {
        self.inner.float_solution.geometry_quality.into()
    }

    /// Observation redundancy, `nObs - nParams`, for the float design used by
    /// the integer-fixed solve.
    #[wasm_bindgen(getter)]
    pub fn redundancy(&self) -> i32 {
        self.inner.float_solution.geometry_quality.redundancy
    }

    /// Whether residual-based RAIM can test the float design used by the
    /// integer-fixed solve.
    #[wasm_bindgen(getter, js_name = raimCheckable)]
    pub fn raim_checkable(&self) -> bool {
        self.inner.float_solution.geometry_quality.raim_checkable
    }
}

#[cfg(test)]
mod drift_tests {
    //! The float and fixed iteration defaults track the canonical core constant
    //! rather than a literal duplicated in this binding.
    use super::*;

    #[test]
    fn float_max_iterations_tracks_core() {
        assert_eq!(FloatOptionsInput::default().max_iterations, MAX_ITERATIONS);
    }

    #[test]
    fn fixed_max_iterations_tracks_core() {
        assert_eq!(FixedOptionsInput::default().max_iterations, MAX_ITERATIONS);
    }

    #[test]
    fn float_tolerances_track_core() {
        let d = FloatOptionsInput::default();
        assert_eq!(d.position_tol_m, POSITION_TOL_M);
        assert_eq!(d.ambiguity_tol_m, AMBIGUITY_TOL_M);
    }

    #[test]
    fn fixed_defaults_track_core() {
        let d = FixedOptionsInput::default();
        assert_eq!(d.position_tol_m, POSITION_TOL_M);
        assert_eq!(d.ambiguity_tol_m, AMBIGUITY_TOL_M);
        assert_eq!(d.ratio_threshold, RATIO_THRESHOLD);
        assert_eq!(d.partial_min_ambiguities, PARTIAL_MIN_AMBIGUITIES);
    }

    #[test]
    fn core_filter_constants_pinned() {
        assert_eq!(POSITION_TOL_M, 1.0e-4);
        assert_eq!(AMBIGUITY_TOL_M, 1.0e-4);
        assert_eq!(RATIO_THRESHOLD, 3.0);
        assert_eq!(PARTIAL_MIN_AMBIGUITIES, 4);
    }
}
