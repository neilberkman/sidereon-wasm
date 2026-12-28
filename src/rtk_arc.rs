//! Sequential RTK baseline arc driver.
//!
//! Thin wrapper over `sidereon_core::rtk_filter::arc::solve_rtk_arc`. The epoch
//! normalization, reference selection, double-difference construction, and the
//! per-epoch Kalman predict/update/search/hold all live in the crate; this
//! module only marshals the raw rover+base arc epochs and the driver config from
//! idiomatic JS objects into the `sidereon-core` input types and packages the
//! per-epoch reported solutions, the per-system references, and the final carried
//! filter state back into one JS object. No filtering logic lives here. The
//! single-epoch batch float/fixed solves are wrapped separately in [`crate::rtk`].

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

use sidereon_core::astro::time::ExactEpoch as CoreExactEpoch;
use sidereon_core::carrier_phase::CycleSlipOptions;
use sidereon_core::frame::Wgs84Geodetic;
use sidereon_core::positioning::{
    solve_static_reference_station_rinex, RinexSppAssemblySource, RinexSppOptions,
    StaticReferenceCarrierRinexOptions, StaticReferenceCarrierSolution,
    StaticReferenceCodeSolution, StaticReferenceEpochDiagnostic, StaticReferenceFixStatus,
    StaticReferenceModeError, StaticReferenceModeReport, StaticReferenceModeStatus,
    StaticReferenceStationCovariance, StaticReferenceStationMode,
    StaticReferenceStationRinexOptions, StaticReferenceStationSolution,
};
use sidereon_core::rtk::{
    BaselineReferenceSelection, CycleSlipPolicy, CycleSlipReceiver, CycleSlipSplitArc,
};
use sidereon_core::rtk_filter::{
    build_dual_frequency_rinex_rtk_arc, build_rinex_rtk_arc, defaults, fix_wide_lane_rtk_arc,
    prepare_ionosphere_free_rtk_arc, solve_rtk_arc, solve_static_rtk_arc,
    solve_wide_lane_fixed_rtk_arc, DynamicsModel, FilterState, FixedBaselineSolution,
    FloatBaselineSolution, FloatResidual, FloatSolveStatus, IntegerSearchMeta, IntegerStatus,
    MeasModel, ReceiverAntennaCalibration, ReceiverAntennaCorrections, ResidualComponentKind,
    ResidualValidationMeta, ResidualValidationOutlier, RtkArcConfig, RtkArcEpoch,
    RtkArcEpochSolution, RtkArcError, RtkArcObservation, RtkArcPreprocessing, RtkArcSolution,
    RtkDualCycleSlipConfig, RtkDualFrequencyArcEpoch, RtkDualFrequencyObservation,
    RtkDualFrequencySatelliteObservation, RtkHoldReleaseReason, RtkInputErrorKind,
    RtkIonosphereFreeArcConfig, RtkIonosphereFreeArcSolution, RtkRinexArc, RtkRinexArcOptions,
    RtkRinexDualArcOptions, RtkRinexDualFrequencyArc, RtkRinexDualSignalPair, RtkRinexReceiver,
    RtkRinexSignalPair, RtkRinexUnresolvedCarrier, RtkStaticArcConfig, RtkStaticArcSolution,
    RtkWideLaneArcConfig, RtkWideLaneArcSolution, RtkWideLaneFixedArcConfig,
    RtkWideLaneFixedArcIntegerMethod, RtkWideLaneFixedArcMetadata, RtkWideLaneFixedArcSolution,
    RtkWideLaneFixedArcSolveConfig, RtkWideLaneFixedSequentialArcSolution,
    RtkWideLaneFixedStaticArcSolution, SearchOpts, StochasticModel, UpdateError, UpdateOpts,
    ValidatedFixedBaselineSolution, ValidatedFixedSolveOpts, WideLaneOptions,
};
use sidereon_core::GnssSystem;

use crate::ephemeris_source::{AnySource, AssemblyCall, EphemerisSource};
use crate::error::{engine_error, stated, type_error};
use crate::geometry_quality::GeometryQualityJs;
use crate::rinex_obs::RinexObs;
use crate::rtk::{FixedOptionsInput, FloatOptionsInput, MeasModelInput, ResidualOptionsInput};
use crate::spp::RinexSppSource;

#[wasm_bindgen(typescript_custom_section)]
const STATIC_REFERENCE_TYPES: &str = r#"
export interface StaticReferenceCovariance {
  positionEcefM2: [[number, number, number], [number, number, number], [number, number, number]];
  positionEnuM2: [[number, number, number], [number, number, number], [number, number, number]];
}

export interface StaticReferenceEpochDiagnostic {
  mode: StaticReferenceMode;
  epochIndex: number;
  usedSatellites: string[];
  rejectedSatelliteCount: number;
  codeResidualRmsM: number | undefined;
  phaseResidualRmsM: number | undefined;
  residualRmsM: number | undefined;
}

export type StaticReferenceMode = "codeDgnss" | "carrierFloat" | "carrierFixed";

export interface StaticReferenceModeReport {
  mode: StaticReferenceMode;
  status: "solved" | "failed";
  usedEpochs: number;
  skippedEpochs: number;
  usedMeasurements: number;
  error:
    | {
        kind:
          | "rinexAssembly"
          | "noMatchedCodeEpochs"
          | "codeDgnss"
          | "staticSolve"
          | "carrierArc"
          | "carrierSolve"
          | "frame"
          | "correctedObservation"
          | "invalidCorrectedSatelliteId"
          | "ut1OutsideCoverage";
        message: string;
        side: string | undefined;
        field: string | undefined;
        reason: string | undefined;
        satelliteId: string | undefined;
      }
    | undefined;
}

export interface StaticReferenceCodeSolution {
  positionM: [number, number, number];
  geodetic: { latRad: number; lonRad: number; heightM: number } | undefined;
  covariance: StaticReferenceCovariance;
  baselineVectorM: [number, number, number];
  baselineM: number;
  diagnostics: StaticReferenceEpochDiagnostic[];
  ut1Degraded: Ut1DegradeReason | undefined;
}

export interface StaticReferenceCarrierSolution extends StaticReferenceCodeSolution {
  integerStatus: "Fixed" | "NotFixed";
  integerRatio: number | undefined;
  rtkSolution: RtkStaticArcSolution;
}

export interface StaticReferenceStationSolution extends StaticReferenceCodeSolution {
  mode: StaticReferenceMode;
  fixStatus: StaticReferenceMode;
  codeSolution: StaticReferenceCodeSolution | undefined;
  carrierSolution: StaticReferenceCarrierSolution | undefined;
  modeReports: StaticReferenceModeReport[];
}
"#;

#[wasm_bindgen(typescript_custom_section)]
const RINEX_BASELINE_TYPES: &str = r#"
export interface RtkReferenceSelection {
  mode?: "auto" | "satellite" | "perSystem" | null;
  satellite?: string | null;
  references?: Record<string, string> | null;
}

/** What the RINEX baseline solves read beside the position of the base. */
export interface RtkRinexSolveOptions {
  arcOptions?: RtkRinexArcOptions | null;
  reference?: RtkReferenceSelection | null;
  model?: RtkMeasModel | null;
  initialBaselineM?: Vec3 | null;
  baselinePriorSigmaM?: number | null;
  ambiguityPriorSigmaM?: number | null;
  updateOpts?: RtkUpdateOptions | null;
  preprocessing?: RtkArcPreprocessing | null;
  minAmbiguityEpochs?: number | null;
  opts?: RtkValidatedFixedOptions | null;
}

export interface RtkRinexStaticBaselineConfig extends RtkRinexSolveOptions {
  baseM: Vec3;
}

export interface RtkRinexWideLaneBaselineConfig extends Omit<RtkRinexSolveOptions, "arcOptions"> {
  baseM: Vec3;
  arcOptions?: RtkRinexDualArcOptions | null;
  wideLaneOptions?: RtkWideLaneOptions | null;
  cycleSlip?: RtkDualCycleSlipConfig | null;
  /** Remove the modelled tropospheric delay of each baseline end. Defaults to true. */
  applyTroposphere?: boolean | null;
}

export interface StaticReferenceStationRinexConfig {
  referencePositionM: Vec3;
  enableCodeDgnss?: boolean | null;
  enableCarrierRtk?: boolean | null;
  withGeodetic?: boolean | null;
  maxPdop?: number | null;
  maxGdop?: number | null;
  minPlausibleRadiusM?: number | null;
  maxPlausibleRadiusM?: number | null;
  maxConvergedResidualRmsM?: number | null;
  coarseSearchSeeds?: number | null;
  validation?: SolutionValidationOptionsInput | null;
  carrier?: RtkRinexSolveOptions | null;
}
"#;

// --- input objects ----------------------------------------------------------

fn default_measurement_model() -> MeasModel {
    MeasModel {
        code_sigma_m: defaults::CODE_SIGMA_M,
        phase_sigma_m: defaults::PHASE_SIGMA_M,
        sagnac: defaults::SAGNAC,
        stochastic: StochasticModel::Simple {
            elevation_weighting: false,
        },
    }
}

fn parse_gnss_system(value: Option<&str>) -> Result<GnssSystem, JsValue> {
    match value.unwrap_or("G") {
        "G" | "GPS" | "gps" | "Gps" => Ok(GnssSystem::Gps),
        "R" | "GLO" | "GLONASS" | "glonass" | "Glonass" => Ok(GnssSystem::Glonass),
        "E" | "GAL" | "GALILEO" | "galileo" | "Galileo" => Ok(GnssSystem::Galileo),
        "C" | "BDS" | "BEIDOU" | "beidou" | "BeiDou" => Ok(GnssSystem::BeiDou),
        "J" | "QZSS" | "qzss" | "Qzss" => Ok(GnssSystem::Qzss),
        "I" | "IRNSS" | "NAVIC" | "navic" | "NavIC" | "Navic" => Ok(GnssSystem::Navic),
        "S" | "SBAS" | "sbas" | "Sbas" => Ok(GnssSystem::Sbas),
        other => Err(type_error(&format!(
            "invalid GNSS system {other:?}: expected a RINEX system letter or label"
        ))),
    }
}

/// One RINEX code/carrier pair used to build a single-frequency RTK arc.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RinexSignalPairInput {
    #[serde(default)]
    system: Option<String>,
    code_observable: String,
    phase_observable: String,
}

impl RinexSignalPairInput {
    fn to_core(&self) -> Result<RtkRinexSignalPair, JsValue> {
        Ok(RtkRinexSignalPair {
            system: parse_gnss_system(self.system.as_deref())?,
            code_observable: self.code_observable.clone(),
            phase_observable: self.phase_observable.clone(),
        })
    }
}

/// Options for building single-frequency RTK arcs from paired RINEX OBS files.
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct RinexArcOptionsInput {
    signal_pairs: Option<Vec<RinexSignalPairInput>>,
    max_epochs: Option<usize>,
    min_common_satellites: Option<usize>,
    include_prediction_time: Option<bool>,
}

impl RinexArcOptionsInput {
    fn to_core(&self) -> Result<RtkRinexArcOptions, JsValue> {
        let defaults = RtkRinexArcOptions::gps_l1_c();
        let signal_pairs = match &self.signal_pairs {
            Some(pairs) => pairs
                .iter()
                .map(RinexSignalPairInput::to_core)
                .collect::<Result<Vec<_>, _>>()?,
            None => defaults.signal_pairs,
        };
        Ok(RtkRinexArcOptions::new(
            signal_pairs,
            self.max_epochs,
            self.min_common_satellites
                .unwrap_or(defaults.min_common_satellites),
            self.include_prediction_time
                .unwrap_or(defaults.include_prediction_time),
        ))
    }
}

fn rinex_arc_options_from_js(value: JsValue) -> Result<RtkRinexArcOptions, JsValue> {
    if value.is_null() || value.is_undefined() {
        return Ok(RtkRinexArcOptions::gps_l1_c());
    }
    let input: RinexArcOptionsInput = crate::decode::from_value(value)
        .map_err(|e| type_error(&format!("invalid RINEX RTK arc options: {e}")))?;
    input.to_core()
}

/// One RINEX code/carrier pair set used to build a dual-frequency RTK arc.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RinexDualSignalPairInput {
    #[serde(default)]
    system: Option<String>,
    code1_observable: String,
    phase1_observable: String,
    code2_observable: String,
    phase2_observable: String,
}

impl RinexDualSignalPairInput {
    fn to_core(&self) -> Result<RtkRinexDualSignalPair, JsValue> {
        Ok(RtkRinexDualSignalPair {
            system: parse_gnss_system(self.system.as_deref())?,
            code1_observable: self.code1_observable.clone(),
            phase1_observable: self.phase1_observable.clone(),
            code2_observable: self.code2_observable.clone(),
            phase2_observable: self.phase2_observable.clone(),
        })
    }
}

/// Options for building dual-frequency RTK arcs from paired RINEX OBS files.
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct RinexDualArcOptionsInput {
    signal_pairs: Option<Vec<RinexDualSignalPairInput>>,
    max_epochs: Option<usize>,
    min_common_satellites: Option<usize>,
    include_prediction_time: Option<bool>,
}

impl RinexDualArcOptionsInput {
    fn to_core(&self) -> Result<RtkRinexDualArcOptions, JsValue> {
        let defaults = RtkRinexDualArcOptions::gps_l1_l2_cw();
        let signal_pairs = match &self.signal_pairs {
            Some(pairs) => pairs
                .iter()
                .map(RinexDualSignalPairInput::to_core)
                .collect::<Result<Vec<_>, _>>()?,
            None => defaults.signal_pairs,
        };
        Ok(RtkRinexDualArcOptions::new(
            signal_pairs,
            self.max_epochs,
            self.min_common_satellites
                .unwrap_or(defaults.min_common_satellites),
            self.include_prediction_time
                .unwrap_or(defaults.include_prediction_time),
        ))
    }
}

fn rinex_dual_arc_options_from_js(value: JsValue) -> Result<RtkRinexDualArcOptions, JsValue> {
    if value.is_null() || value.is_undefined() {
        return Ok(RtkRinexDualArcOptions::gps_l1_l2_cw());
    }
    let input: RinexDualArcOptionsInput = crate::decode::from_value(value).map_err(|e| {
        type_error(&format!(
            "invalid dual-frequency RINEX RTK arc options: {e}"
        ))
    })?;
    input.to_core()
}

/// Config for solving a static RTK baseline directly from RINEX OBS.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RinexStaticBaselineConfigInput {
    #[serde(deserialize_with = "crate::exact::vec3")]
    base_m: [f64; 3],
    #[serde(default)]
    arc_options: RinexArcOptionsInput,
    #[serde(default)]
    reference: ReferenceSelectionInput,
    #[serde(default)]
    model: Option<MeasModelInput>,
    #[serde(
        default = "default_initial_baseline_m",
        deserialize_with = "crate::exact::vec3"
    )]
    initial_baseline_m: [f64; 3],
    #[serde(default = "default_rinex_prior_sigma_m")]
    baseline_prior_sigma_m: f64,
    #[serde(default = "default_rinex_prior_sigma_m")]
    ambiguity_prior_sigma_m: f64,
    #[serde(default)]
    update_opts: UpdateOptsInput,
    #[serde(default)]
    preprocessing: ArcPreprocessingInput,
    min_ambiguity_epochs: Option<usize>,
    #[serde(default)]
    opts: ValidatedFixedOptionsInput,
}

impl RinexStaticBaselineConfigInput {
    fn arc_options(&self) -> Result<RtkRinexArcOptions, JsValue> {
        self.arc_options.to_core()
    }

    fn to_static_core(
        &self,
        wavelengths_m: BTreeMap<String, f64>,
        offsets_m: BTreeMap<String, f64>,
    ) -> Result<RtkStaticArcConfig, JsValue> {
        reject_static_priors(self.baseline_prior_sigma_m, self.ambiguity_prior_sigma_m)?;
        let model = match &self.model {
            Some(model) => model.to_core()?,
            None => default_measurement_model(),
        };
        let arc = RtkArcConfig::new(
            self.base_m,
            self.reference.to_core()?,
            model,
            self.baseline_prior_sigma_m,
            self.ambiguity_prior_sigma_m,
            self.initial_baseline_m,
            wavelengths_m,
            offsets_m,
            self.update_opts.to_static_core()?,
            self.preprocessing.to_core(),
        );
        let arc = with_min_ambiguity_epochs(arc, self.min_ambiguity_epochs)?;
        Ok(RtkStaticArcConfig::new(arc, self.opts.to_core()?))
    }
}

/// Config for solving a reference-station coordinate from paired RINEX OBS.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StaticReferenceStationConfigInput {
    #[serde(deserialize_with = "crate::exact::vec3")]
    reference_position_m: [f64; 3],
    #[serde(default)]
    enable_code_dgnss: Option<bool>,
    #[serde(default)]
    enable_carrier_rtk: Option<bool>,
    #[serde(default)]
    with_geodetic: Option<bool>,
    max_pdop: Option<f64>,
    max_gdop: Option<f64>,
    min_plausible_radius_m: Option<f64>,
    max_plausible_radius_m: Option<f64>,
    max_converged_residual_rms_m: Option<f64>,
    coarse_search_seeds: Option<usize>,
    validation: Option<crate::spp::SolutionValidationInput>,
    #[serde(default)]
    carrier: Option<StaticReferenceCarrierConfigInput>,
}

impl StaticReferenceStationConfigInput {
    fn code_enabled(&self) -> bool {
        self.enable_code_dgnss.unwrap_or(true)
    }

    fn carrier_enabled(&self) -> bool {
        self.enable_carrier_rtk.unwrap_or(true)
    }

    fn with_geodetic(&self) -> bool {
        self.with_geodetic
            .unwrap_or(sidereon_core::positioning::DEFAULT_WITH_GEODETIC)
    }

    /// The limits and the coarse search of the code solution.
    fn code_policy(&self) -> Result<sidereon_core::positioning::SolvePolicy, JsValue> {
        crate::spp::StatedPolicy {
            max_pdop: self.max_pdop,
            max_gdop: self.max_gdop,
            min_plausible_radius_m: self.min_plausible_radius_m,
            max_plausible_radius_m: self.max_plausible_radius_m,
            max_converged_residual_rms_m: self.max_converged_residual_rms_m,
            coarse_search_seeds: self.coarse_search_seeds,
        }
        .with_nested(self.validation.as_ref())
        .and_then(crate::spp::StatedPolicy::to_core)
    }
}

/// Carrier-RTK portion of the static reference-station wrapper.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct StaticReferenceCarrierConfigInput {
    arc_options: RinexArcOptionsInput,
    reference: ReferenceSelectionInput,
    model: Option<MeasModelInput>,
    #[serde(deserialize_with = "crate::exact::vec3")]
    initial_baseline_m: [f64; 3],
    baseline_prior_sigma_m: f64,
    ambiguity_prior_sigma_m: f64,
    update_opts: UpdateOptsInput,
    preprocessing: ArcPreprocessingInput,
    min_ambiguity_epochs: Option<usize>,
    opts: ValidatedFixedOptionsInput,
}

impl Default for StaticReferenceCarrierConfigInput {
    fn default() -> Self {
        Self {
            arc_options: RinexArcOptionsInput::default(),
            reference: ReferenceSelectionInput::default(),
            model: None,
            initial_baseline_m: default_initial_baseline_m(),
            baseline_prior_sigma_m: default_rinex_prior_sigma_m(),
            ambiguity_prior_sigma_m: default_rinex_prior_sigma_m(),
            update_opts: UpdateOptsInput::default(),
            preprocessing: ArcPreprocessingInput::default(),
            min_ambiguity_epochs: None,
            opts: ValidatedFixedOptionsInput::default(),
        }
    }
}

impl StaticReferenceCarrierConfigInput {
    fn to_core(
        &self,
        reference_position_m: [f64; 3],
    ) -> Result<StaticReferenceCarrierRinexOptions, JsValue> {
        reject_static_priors(self.baseline_prior_sigma_m, self.ambiguity_prior_sigma_m)?;
        let model = match &self.model {
            Some(model) => model.to_core()?,
            None => default_measurement_model(),
        };
        let arc = RtkArcConfig::new(
            reference_position_m,
            self.reference.to_core()?,
            model,
            self.baseline_prior_sigma_m,
            self.ambiguity_prior_sigma_m,
            self.initial_baseline_m,
            BTreeMap::new(),
            BTreeMap::new(),
            self.update_opts.to_static_core()?,
            self.preprocessing.to_core(),
        );
        let arc = with_min_ambiguity_epochs(arc, self.min_ambiguity_epochs)?;
        let static_config = RtkStaticArcConfig::new(arc, self.opts.to_core()?);
        Ok(StaticReferenceCarrierRinexOptions::new(
            self.arc_options.to_core()?,
            static_config,
        ))
    }
}

/// Config for solving a dual-frequency wide-lane fixed baseline from RINEX OBS.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RinexWideLaneFixedBaselineConfigInput {
    #[serde(deserialize_with = "crate::exact::vec3")]
    base_m: [f64; 3],
    #[serde(default)]
    arc_options: RinexDualArcOptionsInput,
    #[serde(default)]
    reference: ReferenceSelectionInput,
    #[serde(default)]
    model: Option<MeasModelInput>,
    #[serde(
        default = "default_initial_baseline_m",
        deserialize_with = "crate::exact::vec3"
    )]
    initial_baseline_m: [f64; 3],
    #[serde(default = "default_rinex_prior_sigma_m")]
    baseline_prior_sigma_m: f64,
    #[serde(default = "default_rinex_prior_sigma_m")]
    ambiguity_prior_sigma_m: f64,
    #[serde(default)]
    wide_lane_options: WideLaneOptionsInput,
    #[serde(default)]
    cycle_slip: DualCycleSlipConfigInput,
    #[serde(default)]
    apply_troposphere: Option<bool>,
    #[serde(default)]
    update_opts: UpdateOptsInput,
    #[serde(default)]
    preprocessing: ArcPreprocessingInput,
    min_ambiguity_epochs: Option<usize>,
    #[serde(default)]
    opts: ValidatedFixedOptionsInput,
}

impl RinexWideLaneFixedBaselineConfigInput {
    fn arc_options(&self) -> Result<RtkRinexDualArcOptions, JsValue> {
        self.arc_options.to_core()
    }

    fn static_core(&self) -> Result<RtkStaticArcConfig, JsValue> {
        reject_static_priors(self.baseline_prior_sigma_m, self.ambiguity_prior_sigma_m)?;
        let model = match &self.model {
            Some(model) => model.to_core()?,
            None => default_measurement_model(),
        };
        let arc = RtkArcConfig::new(
            self.base_m,
            BaselineReferenceSelection::Auto,
            model,
            self.baseline_prior_sigma_m,
            self.ambiguity_prior_sigma_m,
            self.initial_baseline_m,
            BTreeMap::new(),
            BTreeMap::new(),
            self.update_opts.to_static_core()?,
            self.preprocessing.to_core(),
        );
        let arc = with_min_ambiguity_epochs(arc, self.min_ambiguity_epochs)?;
        Ok(RtkStaticArcConfig::new(arc, self.opts.to_core()?))
    }

    fn combined_core(&self) -> Result<RtkWideLaneFixedArcConfig, JsValue> {
        let wide_lane = RtkWideLaneArcConfig::new(
            self.base_m,
            self.reference.to_core()?,
            self.wide_lane_options.to_core(),
            self.cycle_slip.to_core()?,
        );
        let ionosphere_free = RtkIonosphereFreeArcConfig::new(
            self.base_m,
            self.initial_baseline_m,
            self.reference.to_core()?,
            self.apply_troposphere
                .unwrap_or(defaults::APPLY_TROPOSPHERE),
        );
        let solve =
            sidereon_core::rtk_filter::RtkWideLaneFixedArcSolveConfig::Static(self.static_core()?);
        Ok(RtkWideLaneFixedArcConfig::new(
            wide_lane,
            ionosphere_free,
            solve,
        ))
    }
}

fn default_initial_baseline_m() -> [f64; 3] {
    [0.0; 3]
}

fn default_rinex_prior_sigma_m() -> f64 {
    30.0
}

/// One raw single-frequency code/carrier observation at a receiver.
#[derive(Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
pub(crate) struct ArcObservationInput {
    pub(crate) satellite_id: String,
    ambiguity_id: String,
    code_m: f64,
    phase_m: f64,
    #[serde(default)]
    lli: Option<i64>,
}

impl ArcObservationInput {
    pub(crate) fn to_core(&self) -> RtkArcObservation {
        RtkArcObservation {
            satellite_id: self.satellite_id.clone(),
            ambiguity_id: self.ambiguity_id.clone(),
            code_m: self.code_m,
            phase_m: self.phase_m,
            lli: self.lli,
        }
    }
}

/// Cycle-slip preprocessing policy. The core owns all slip detection and
/// split/drop behavior; this enum only maps JS string labels onto core variants.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum CycleSlipPolicyInput {
    /// Do not look for slips.
    None,
    Error,
    DropSatellite,
    SplitArc,
}

impl CycleSlipPolicyInput {
    /// The policy of a call, the default of the engine where none is stated.
    pub(crate) fn of(stated: Option<&Self>) -> Option<CycleSlipPolicy> {
        match stated {
            None => Some(CycleSlipPolicy::default()),
            Some(Self::None) => None,
            Some(Self::Error) => Some(CycleSlipPolicy::Error),
            Some(Self::DropSatellite) => Some(CycleSlipPolicy::DropSatellite),
            Some(Self::SplitArc) => Some(CycleSlipPolicy::SplitArc),
        }
    }
}

/// `arc` with the stated least number of epochs of a split part, which applies to
/// arcs that are split at cycle slips.
fn with_min_ambiguity_epochs(
    arc: RtkArcConfig,
    stated_epochs: Option<usize>,
) -> Result<RtkArcConfig, JsValue> {
    let Some(epochs) = stated_epochs else {
        return Ok(arc);
    };
    if arc.preprocessing.cycle_slip != Some(CycleSlipPolicy::SplitArc) {
        crate::error::reject_unused(
            "preprocessing.cycleSlip other than \"splitArc\"",
            &[stated(
                "minAmbiguityEpochs",
                Some(epochs),
                &[arc.min_ambiguity_epochs],
            )],
        )?;
    }
    Ok(arc.with_min_ambiguity_epochs(epochs))
}

/// Optional preprocessing chained ahead of the core arc solve.
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct ArcPreprocessingInput {
    cycle_slip: Option<CycleSlipPolicyInput>,
    hatch_window_cap: Option<usize>,
    elevation_mask_deg: Option<f64>,
}

impl ArcPreprocessingInput {
    fn to_core(&self) -> RtkArcPreprocessing {
        RtkArcPreprocessing {
            cycle_slip: CycleSlipPolicyInput::of(self.cycle_slip.as_ref()),
            hatch_window_cap: self.hatch_window_cap,
            elevation_mask_deg: self.elevation_mask_deg,
        }
    }
}

fn base_positions<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<BTreeMap<String, [f64; 3]>, D::Error> {
    own_positions("baseSatellitePositionsM", deserializer)
}

fn rover_positions<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<BTreeMap<String, [f64; 3]>, D::Error> {
    own_positions("roverSatellitePositionsM", deserializer)
}

/// The satellite positions of one receiver. Left out, they are the shared ones, which
/// the engine takes for an empty map, so a stated map has to name a satellite.
fn own_positions<'de, D: serde::Deserializer<'de>>(
    name: &str,
    deserializer: D,
) -> Result<BTreeMap<String, [f64; 3]>, D::Error> {
    struct Positions(BTreeMap<String, [f64; 3]>);
    impl<'de> Deserialize<'de> for Positions {
        fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            crate::exact::map_vec3(deserializer).map(Self)
        }
    }
    match Option::<Positions>::deserialize(deserializer)? {
        Some(Positions(positions)) if positions.is_empty() => Err(serde::de::Error::custom(
            format!("{name} must not be empty; leave it out to take satellitePositionsM"),
        )),
        stated => Ok(stated.map_or_else(BTreeMap::new, |positions| positions.0)),
    }
}

/// One raw RTK arc epoch: paired base/rover observations and the satellite
/// positions needed to form double differences.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ArcEpochInput {
    base: Vec<ArcObservationInput>,
    rover: Vec<ArcObservationInput>,
    #[serde(deserialize_with = "crate::exact::map_vec3")]
    satellite_positions_m: BTreeMap<String, [f64; 3]>,
    #[serde(default, deserialize_with = "base_positions")]
    base_satellite_positions_m: BTreeMap<String, [f64; 3]>,
    #[serde(default, deserialize_with = "rover_positions")]
    rover_satellite_positions_m: BTreeMap<String, [f64; 3]>,
    #[serde(default, deserialize_with = "crate::exact::option_vec3")]
    velocity_mps: Option<[f64; 3]>,
    #[serde(default)]
    prediction_time_s: Option<f64>,
    #[serde(default, rename = "predictionEpoch")]
    _prediction_epoch: crate::decode::ReadElsewhere,
    #[serde(skip)]
    prediction_epoch: Option<CoreExactEpoch>,
}

impl ArcEpochInput {
    fn to_core(&self) -> RtkArcEpoch {
        RtkArcEpoch {
            base: self.base.iter().map(ArcObservationInput::to_core).collect(),
            rover: self
                .rover
                .iter()
                .map(ArcObservationInput::to_core)
                .collect(),
            satellite_positions_m: self.satellite_positions_m.clone(),
            base_satellite_positions_m: self.base_satellite_positions_m.clone(),
            rover_satellite_positions_m: self.rover_satellite_positions_m.clone(),
            velocity_mps: self.velocity_mps,
            prediction_time_s: self.prediction_time_s,
            prediction_epoch: self.prediction_epoch,
        }
    }
}

fn parse_arc_epochs(value: JsValue) -> Result<Vec<ArcEpochInput>, JsValue> {
    let rows = js_sys::Array::from(&value);
    let mut epochs: Vec<ArcEpochInput> = crate::decode::from_value(value)
        .map_err(|error| type_error(&format!("invalid RTK arc epochs: {error}")))?;
    for (index, epoch) in epochs.iter_mut().enumerate() {
        let row = rows.get(index as u32);
        let exact = js_sys::Reflect::get(&row, &JsValue::from_str("predictionEpoch"))
            .map_err(|_| type_error("could not read predictionEpoch"))?;
        epoch.prediction_epoch =
            crate::frames::ExactEpochValue::from_js(&exact, "predictionEpoch")?;
    }
    Ok(epochs)
}

/// Reference-satellite selection policy. `mode` is `"auto"` (default, highest
/// average elevation per constellation), `"satellite"` with `satellite`, or
/// `"perSystem"` with a `references` map (constellation letter -> satellite).
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct ReferenceSelectionInput {
    mode: Option<String>,
    satellite: Option<String>,
    references: BTreeMap<String, String>,
}

impl ReferenceSelectionInput {
    pub(crate) fn to_core(&self) -> Result<BaselineReferenceSelection, JsValue> {
        let mode = self.mode.as_deref().unwrap_or("auto");
        // Both statements of one satellite: alone and under its constellation.
        let satellite = self
            .satellite
            .iter()
            .filter_map(|sat| Some((sat.get(..1)?.to_string(), sat.clone())))
            .collect::<BTreeMap<_, _>>();
        let same = !satellite.is_empty() && self.references == satellite;
        crate::error::reject_unused(
            &format!("the reference mode {mode:?}"),
            &[
                stated(
                    "reference.satellite",
                    self.satellite
                        .as_ref()
                        .map(|_| mode == "satellite" || (mode == "perSystem" && same)),
                    &[true],
                ),
                stated(
                    "reference.references",
                    Some(&self.references)
                        .filter(|references| !references.is_empty())
                        .map(|_| mode == "perSystem" || (mode == "satellite" && same)),
                    &[true],
                ),
            ],
        )?;
        match self.mode.as_deref() {
            None | Some("auto") => Ok(BaselineReferenceSelection::Auto),
            Some("satellite") => {
                let sat = self.satellite.clone().ok_or_else(|| {
                    type_error("reference mode \"satellite\" requires a satellite token")
                })?;
                Ok(BaselineReferenceSelection::Satellite(sat))
            }
            Some("perSystem") => Ok(BaselineReferenceSelection::PerSystem(
                self.references.clone(),
            )),
            Some(other) => Err(type_error(&format!(
                "invalid reference mode {other:?}: expected \"auto\", \"satellite\", or \"perSystem\""
            ))),
        }
    }
}

enum NoAziPcvSampleInput {
    Tuple([f64; 2]),
    Object(NoAziPcvSampleObject),
}

crate::decode::decode_by_type!(NoAziPcvSampleInput, "a pair or an object", is_list => Tuple, is_object => Object);

#[derive(Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
struct NoAziPcvSampleObject {
    zenith_deg: f64,
    value_m: f64,
}

impl NoAziPcvSampleInput {
    fn to_tuple(&self) -> (f64, f64) {
        match *self {
            Self::Tuple([z, v]) => (z, v),
            Self::Object(NoAziPcvSampleObject {
                zenith_deg,
                value_m,
            }) => (zenith_deg, value_m),
        }
    }
}

enum AziPcvSampleInput {
    Tuple([f64; 3]),
    Object(AziPcvSampleObject),
}

crate::decode::decode_by_type!(AziPcvSampleInput, "a triple or an object", is_list => Tuple, is_object => Object);

#[derive(Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
struct AziPcvSampleObject {
    azimuth_deg: f64,
    zenith_deg: f64,
    value_m: f64,
}

impl AziPcvSampleInput {
    fn to_tuple(&self) -> (f64, f64, f64) {
        match *self {
            Self::Tuple([a, z, v]) => (a, z, v),
            Self::Object(AziPcvSampleObject {
                azimuth_deg,
                zenith_deg,
                value_m,
            }) => (azimuth_deg, zenith_deg, value_m),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReceiverAntennaCalibrationInput {
    #[serde(deserialize_with = "crate::exact::vec3")]
    pco_neu_m: [f64; 3],
    #[serde(default)]
    noazi_pcv_m: Vec<NoAziPcvSampleInput>,
    #[serde(default)]
    azi_pcv_m: Vec<AziPcvSampleInput>,
}

impl ReceiverAntennaCalibrationInput {
    fn to_core(&self) -> ReceiverAntennaCalibration {
        ReceiverAntennaCalibration {
            pco_neu_m: self.pco_neu_m,
            noazi_pcv_m: self
                .noazi_pcv_m
                .iter()
                .map(NoAziPcvSampleInput::to_tuple)
                .collect(),
            azi_pcv_m: self
                .azi_pcv_m
                .iter()
                .map(AziPcvSampleInput::to_tuple)
                .collect(),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ReceiverAntennaCorrectionsInput {
    base: ReceiverAntennaCalibrationInput,
    rover: ReceiverAntennaCalibrationInput,
}

impl ReceiverAntennaCorrectionsInput {
    pub(crate) fn to_core(&self) -> ReceiverAntennaCorrections {
        ReceiverAntennaCorrections {
            base: self.base.to_core(),
            rover: self.rover.to_core(),
        }
    }
}

/// Per-epoch sequential-update controls.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct UpdateOptsInput {
    hold_sigma_m: f64,
    position_tol_m: f64,
    ambiguity_tol_m: f64,
    max_iterations: usize,
    process_noise_baseline_sigma_m: f64,
    dynamics_model: Option<String>,
    float_only_systems: Vec<String>,
    report_residuals: bool,
    #[serde(default)]
    receiver_antenna_corrections: Option<ReceiverAntennaCorrectionsInput>,
    ar_arming_sigma_m: Option<f64>,
    ratio_threshold: f64,
}

impl Default for UpdateOptsInput {
    fn default() -> Self {
        let defaults = UpdateOpts::default();
        Self {
            hold_sigma_m: defaults.hold_sigma_m,
            position_tol_m: defaults.position_tol_m,
            ambiguity_tol_m: defaults.ambiguity_tol_m,
            max_iterations: defaults.max_iterations,
            process_noise_baseline_sigma_m: defaults.process_noise_baseline_sigma_m,
            dynamics_model: None,
            float_only_systems: defaults.float_only_systems,
            report_residuals: defaults.report_residuals,
            receiver_antenna_corrections: None,
            ar_arming_sigma_m: defaults.ar_arming_sigma_m,
            ratio_threshold: defaults.search.ratio_threshold,
        }
    }
}

impl UpdateOptsInput {
    pub(crate) fn to_core(&self) -> Result<UpdateOpts, JsValue> {
        let dynamics_model = match self.dynamics_model.as_deref() {
            None => UpdateOpts::default().dynamics_model,
            Some("constantPosition") => DynamicsModel::ConstantPosition,
            Some("velocityPropagated") => DynamicsModel::VelocityPropagated,
            Some(other) => {
                return Err(type_error(&format!(
                    "invalid dynamics model {other:?}: expected \"constantPosition\" or \"velocityPropagated\""
                )))
            }
        };
        Ok(UpdateOpts {
            hold_sigma_m: self.hold_sigma_m,
            position_tol_m: self.position_tol_m,
            ambiguity_tol_m: self.ambiguity_tol_m,
            max_iterations: self.max_iterations,
            process_noise_baseline_sigma_m: self.process_noise_baseline_sigma_m,
            dynamics_model,
            float_only_systems: self.float_only_systems.clone(),
            report_residuals: self.report_residuals,
            receiver_antenna_corrections: self
                .receiver_antenna_corrections
                .as_ref()
                .map(ReceiverAntennaCorrectionsInput::to_core),
            ar_arming_sigma_m: self.ar_arming_sigma_m,
            search: SearchOpts {
                ratio_threshold: self.ratio_threshold,
            },
        })
    }
}

impl UpdateOptsInput {
    /// The options of a static solve, which has no filter: only
    /// `floatOnlySystems` and `receiverAntennaCorrections` apply to it.
    fn to_static_core(&self) -> Result<UpdateOpts, JsValue> {
        let defaults = UpdateOpts::default();
        let options = self.to_core()?;
        crate::error::reject_unused(
            "a static solve",
            &[
                stated(
                    "updateOpts.holdSigmaM",
                    Some(options.hold_sigma_m),
                    &[defaults.hold_sigma_m],
                ),
                stated(
                    "updateOpts.positionTolM",
                    Some(options.position_tol_m),
                    &[defaults.position_tol_m],
                ),
                stated(
                    "updateOpts.ambiguityTolM",
                    Some(options.ambiguity_tol_m),
                    &[defaults.ambiguity_tol_m],
                ),
                stated(
                    "updateOpts.maxIterations",
                    Some(options.max_iterations),
                    &[defaults.max_iterations],
                ),
                stated(
                    "updateOpts.processNoiseBaselineSigmaM",
                    Some(options.process_noise_baseline_sigma_m),
                    &[defaults.process_noise_baseline_sigma_m],
                ),
                stated(
                    "updateOpts.dynamicsModel",
                    Some(options.dynamics_model),
                    &[defaults.dynamics_model],
                ),
                stated(
                    "updateOpts.reportResiduals",
                    Some(options.report_residuals),
                    &[defaults.report_residuals],
                ),
                stated(
                    "updateOpts.arArmingSigmaM",
                    Some(options.ar_arming_sigma_m),
                    &[defaults.ar_arming_sigma_m],
                ),
                stated(
                    "updateOpts.ratioThreshold",
                    Some(options.search.ratio_threshold),
                    &[defaults.search.ratio_threshold],
                ),
            ],
        )?;
        Ok(options)
    }
}

/// Refuse prior sigmas that a static solve does not use.
fn reject_static_priors(baseline_m: f64, ambiguity_m: f64) -> Result<(), JsValue> {
    let default = default_rinex_prior_sigma_m();
    crate::error::reject_unused(
        "a static solve",
        &[
            stated("baselinePriorSigmaM", Some(baseline_m), &[default]),
            stated("ambiguityPriorSigmaM", Some(ambiguity_m), &[default]),
        ],
    )
}

/// Complete typed configuration for a sequential RTK arc solve.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ArcConfigInput {
    #[serde(deserialize_with = "crate::exact::vec3")]
    base_m: [f64; 3],
    #[serde(default)]
    reference: ReferenceSelectionInput,
    model: MeasModelInput,
    baseline_prior_sigma_m: f64,
    ambiguity_prior_sigma_m: f64,
    #[serde(default, deserialize_with = "crate::exact::vec3")]
    initial_baseline_m: [f64; 3],
    #[serde(default)]
    wavelengths_m: BTreeMap<String, f64>,
    #[serde(default)]
    offsets_m: BTreeMap<String, f64>,
    #[serde(default)]
    update_opts: UpdateOptsInput,
    #[serde(default)]
    preprocessing: ArcPreprocessingInput,
    min_ambiguity_epochs: Option<usize>,
}

impl ArcConfigInput {
    fn to_core(&self) -> Result<RtkArcConfig, JsValue> {
        self.with_update_opts(self.update_opts.to_core()?)
    }

    fn with_update_opts(&self, update_opts: UpdateOpts) -> Result<RtkArcConfig, JsValue> {
        let arc = RtkArcConfig::new(
            self.base_m,
            self.reference.to_core()?,
            self.model.to_core()?,
            self.baseline_prior_sigma_m,
            self.ambiguity_prior_sigma_m,
            self.initial_baseline_m,
            self.wavelengths_m.clone(),
            self.offsets_m.clone(),
            update_opts,
            self.preprocessing.to_core(),
        );
        with_min_ambiguity_epochs(arc, self.min_ambiguity_epochs)
    }
}

/// The three option groups used by the validated fixed solve inside the static
/// arc driver.
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct ValidatedFixedOptionsInput {
    float: FloatOptionsInput,
    fixed: FixedOptionsInput,
    residual: ResidualOptionsInput,
}

impl ValidatedFixedOptionsInput {
    fn to_core(&self) -> Result<ValidatedFixedSolveOpts, JsValue> {
        Ok(ValidatedFixedSolveOpts {
            float: self.float.to_core(),
            fixed: self.fixed.to_core()?,
            residual: self.residual.to_core(),
        })
    }
}

/// Complete typed configuration for a static RTK arc solve.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StaticArcConfigInput {
    arc: ArcConfigInput,
    #[serde(default)]
    opts: ValidatedFixedOptionsInput,
}

impl StaticArcConfigInput {
    fn to_core(&self) -> Result<RtkStaticArcConfig, JsValue> {
        Ok(RtkStaticArcConfig::new(
            self.arc
                .with_update_opts(self.arc.update_opts.to_static_core()?)?,
            self.opts.to_core()?,
        ))
    }
}

/// One receiver's dual-frequency code/carrier observation.
#[derive(Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
struct DualFrequencyObservationInput {
    ambiguity_id: String,
    p1_m: f64,
    p2_m: f64,
    phi1_cycles: f64,
    phi2_cycles: f64,
    f1_hz: f64,
    f2_hz: f64,
    #[serde(default)]
    lli1: Option<i64>,
    #[serde(default)]
    lli2: Option<i64>,
}

impl DualFrequencyObservationInput {
    fn to_core(&self) -> RtkDualFrequencyObservation {
        RtkDualFrequencyObservation {
            ambiguity_id: self.ambiguity_id.clone(),
            p1_m: self.p1_m,
            p2_m: self.p2_m,
            phi1_cycles: self.phi1_cycles,
            phi2_cycles: self.phi2_cycles,
            f1_hz: self.f1_hz,
            f2_hz: self.f2_hz,
            lli1: self.lli1,
            lli2: self.lli2,
        }
    }
}

/// Paired base/rover dual-frequency observation for one satellite.
#[derive(Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
pub(crate) struct DualFrequencySatelliteObservationInput {
    satellite_id: String,
    base: DualFrequencyObservationInput,
    rover: DualFrequencyObservationInput,
}

impl DualFrequencySatelliteObservationInput {
    pub(crate) fn satellite_id(&self) -> &str {
        &self.satellite_id
    }

    pub(crate) fn to_core(&self) -> RtkDualFrequencySatelliteObservation {
        RtkDualFrequencySatelliteObservation {
            satellite_id: self.satellite_id.clone(),
            base: self.base.to_core(),
            rover: self.rover.to_core(),
        }
    }
}

/// One dual-frequency RTK arc epoch.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DualFrequencyArcEpochInput {
    jd_whole: f64,
    jd_fraction: f64,
    #[serde(default)]
    epoch_sort_key: Option<String>,
    #[serde(default)]
    gap_time_s: Option<f64>,
    #[serde(default, rename = "gapEpoch")]
    _gap_epoch: crate::decode::ReadElsewhere,
    #[serde(skip)]
    gap_epoch: Option<CoreExactEpoch>,
    observations: Vec<DualFrequencySatelliteObservationInput>,
    #[serde(deserialize_with = "crate::exact::map_vec3")]
    satellite_positions_m: BTreeMap<String, [f64; 3]>,
    #[serde(default, deserialize_with = "base_positions")]
    base_satellite_positions_m: BTreeMap<String, [f64; 3]>,
    #[serde(default, deserialize_with = "rover_positions")]
    rover_satellite_positions_m: BTreeMap<String, [f64; 3]>,
    #[serde(default, deserialize_with = "crate::exact::option_vec3")]
    velocity_mps: Option<[f64; 3]>,
    #[serde(default)]
    prediction_time_s: Option<f64>,
    #[serde(default, rename = "predictionEpoch")]
    _prediction_epoch: crate::decode::ReadElsewhere,
    #[serde(skip)]
    prediction_epoch: Option<CoreExactEpoch>,
}

impl DualFrequencyArcEpochInput {
    fn to_core(&self) -> RtkDualFrequencyArcEpoch {
        RtkDualFrequencyArcEpoch {
            jd_whole: self.jd_whole,
            jd_fraction: self.jd_fraction,
            epoch_sort_key: self.epoch_sort_key.clone(),
            gap_time_s: self.gap_time_s,
            gap_epoch: self.gap_epoch,
            observations: self
                .observations
                .iter()
                .map(DualFrequencySatelliteObservationInput::to_core)
                .collect(),
            satellite_positions_m: self.satellite_positions_m.clone(),
            base_satellite_positions_m: self.base_satellite_positions_m.clone(),
            rover_satellite_positions_m: self.rover_satellite_positions_m.clone(),
            velocity_mps: self.velocity_mps,
            prediction_time_s: self.prediction_time_s,
            prediction_epoch: self.prediction_epoch,
        }
    }
}

fn parse_dual_frequency_arc_epochs(
    value: JsValue,
) -> Result<Vec<DualFrequencyArcEpochInput>, JsValue> {
    let rows = js_sys::Array::from(&value);
    let mut epochs: Vec<DualFrequencyArcEpochInput> = crate::decode::from_value(value)
        .map_err(|error| type_error(&format!("invalid dual-frequency RTK arc epochs: {error}")))?;
    for (index, epoch) in epochs.iter_mut().enumerate() {
        let row = rows.get(index as u32);
        let gap = js_sys::Reflect::get(&row, &JsValue::from_str("gapEpoch"))
            .map_err(|_| type_error("could not read gapEpoch"))?;
        let prediction = js_sys::Reflect::get(&row, &JsValue::from_str("predictionEpoch"))
            .map_err(|_| type_error("could not read predictionEpoch"))?;
        epoch.gap_epoch = crate::frames::ExactEpochValue::from_js(&gap, "gapEpoch")?;
        epoch.prediction_epoch =
            crate::frames::ExactEpochValue::from_js(&prediction, "predictionEpoch")?;
    }
    Ok(epochs)
}

fn attach_exact_epoch_rows(
    output: JsValue,
    epochs: impl Iterator<Item = (Option<CoreExactEpoch>, Option<CoreExactEpoch>)>,
    gap_key: Option<&str>,
    prediction_key: Option<&str>,
) -> Result<JsValue, JsValue> {
    let rows = js_sys::Reflect::get(&output, &JsValue::from_str("epochs"))?;
    let rows = js_sys::Array::from(&rows);
    for (index, (gap_epoch, prediction_epoch)) in epochs.enumerate() {
        let row = rows.get(index as u32);
        if let Some(key) = gap_key {
            let value = gap_epoch
                .map(crate::frames::ExactEpochValue::from_core)
                .map(JsValue::from)
                .unwrap_or(JsValue::NULL);
            js_sys::Reflect::set(&row, &JsValue::from_str(key), &value)?;
        }
        if let Some(key) = prediction_key {
            let value = prediction_epoch
                .map(crate::frames::ExactEpochValue::from_core)
                .map(JsValue::from)
                .unwrap_or(JsValue::NULL);
            js_sys::Reflect::set(&row, &JsValue::from_str(key), &value)?;
        }
    }
    Ok(output)
}

/// Dual-frequency cycle-slip classifier thresholds.
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct DualCycleSlipOptionsInput {
    gf_threshold_m: Option<f64>,
    mw_threshold_cycles: Option<f64>,
    min_arc_gap_s: Option<f64>,
}

impl DualCycleSlipOptionsInput {
    fn to_core(&self) -> CycleSlipOptions {
        let defaults = CycleSlipOptions::default();
        let mut options = CycleSlipOptions::default();
        options.gf_threshold_m = self.gf_threshold_m.unwrap_or(defaults.gf_threshold_m);
        options.mw_threshold_cycles = self
            .mw_threshold_cycles
            .unwrap_or(defaults.mw_threshold_cycles);
        options.min_arc_gap_s = self.min_arc_gap_s.unwrap_or(defaults.min_arc_gap_s);
        options
    }
}

/// Optional dual-frequency cycle-slip preprocessing for wide-lane fixing.
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct DualCycleSlipConfigInput {
    policy: Option<CycleSlipPolicyInput>,
    options: DualCycleSlipOptionsInput,
}

impl DualCycleSlipConfigInput {
    pub(crate) fn to_core(&self) -> Result<Option<RtkDualCycleSlipConfig>, JsValue> {
        let options = self.options.to_core();
        let Some(policy) = CycleSlipPolicyInput::of(self.policy.as_ref()) else {
            crate::error::reject_unused(
                "cycleSlip.policy \"none\"",
                &[stated(
                    "cycleSlip.options",
                    Some(options),
                    &[CycleSlipOptions::default()],
                )],
            )?;
            return Ok(None);
        };
        Ok(Some(RtkDualCycleSlipConfig::new(policy, options)))
    }
}

/// Wide-lane integer estimation controls.
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct WideLaneOptionsInput {
    min_epochs: Option<usize>,
    tolerance_cycles: Option<f64>,
    skip_short_fragments: Option<bool>,
}

impl WideLaneOptionsInput {
    fn to_core(&self) -> WideLaneOptions {
        let mut options = WideLaneOptions::default();
        options.min_epochs = self.min_epochs.unwrap_or(options.min_epochs);
        options.tolerance_cycles = self.tolerance_cycles.unwrap_or(options.tolerance_cycles);
        options.skip_short_fragments = self
            .skip_short_fragments
            .unwrap_or(options.skip_short_fragments);
        options
    }
}

/// Complete typed configuration for wide-lane RTK arc fixing.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WideLaneArcConfigInput {
    #[serde(deserialize_with = "crate::exact::vec3")]
    base_m: [f64; 3],
    #[serde(default)]
    reference: ReferenceSelectionInput,
    #[serde(default)]
    options: WideLaneOptionsInput,
    #[serde(default)]
    cycle_slip: DualCycleSlipConfigInput,
}

impl WideLaneArcConfigInput {
    fn to_core(&self) -> Result<RtkWideLaneArcConfig, JsValue> {
        Ok(RtkWideLaneArcConfig::new(
            self.base_m,
            self.reference.to_core()?,
            self.options.to_core(),
            self.cycle_slip.to_core()?,
        ))
    }
}

/// Complete typed configuration for ionosphere-free RTK arc preparation.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct IonosphereFreeArcConfigInput {
    #[serde(deserialize_with = "crate::exact::vec3")]
    base_m: [f64; 3],
    #[serde(default, deserialize_with = "crate::exact::vec3")]
    initial_baseline_m: [f64; 3],
    #[serde(default)]
    reference: ReferenceSelectionInput,
    #[serde(default)]
    apply_troposphere: Option<bool>,
}

impl IonosphereFreeArcConfigInput {
    fn to_core(&self) -> Result<RtkIonosphereFreeArcConfig, JsValue> {
        Ok(RtkIonosphereFreeArcConfig::new(
            self.base_m,
            self.initial_baseline_m,
            self.reference.to_core()?,
            self.apply_troposphere
                .unwrap_or(defaults::APPLY_TROPOSPHERE),
        ))
    }
}

// --- result mirror objects --------------------------------------------------

fn integer_status_label(status: IntegerStatus) -> &'static str {
    match status {
        IntegerStatus::Fixed => "Fixed",
        IntegerStatus::NotFixed => "NotFixed",
    }
}

fn wide_lane_fixed_integer_method_label(method: RtkWideLaneFixedArcIntegerMethod) -> &'static str {
    match method {
        RtkWideLaneFixedArcIntegerMethod::WideLaneNarrowLaneLambda => "wideLaneNarrowLaneLambda",
        RtkWideLaneFixedArcIntegerMethod::WideLaneNarrowLaneSequential => {
            "wideLaneNarrowLaneSequential"
        }
    }
}

pub(crate) fn float_solve_status_label(status: FloatSolveStatus) -> &'static str {
    match status {
        FloatSolveStatus::StateTolerance => "StateTolerance",
        FloatSolveStatus::MaxIterations => "MaxIterations",
    }
}

fn residual_component_label(kind: ResidualComponentKind) -> &'static str {
    match kind {
        ResidualComponentKind::Code => "code",
        ResidualComponentKind::Phase => "phase",
    }
}

fn static_reference_mode_label(mode: StaticReferenceStationMode) -> &'static str {
    match mode {
        StaticReferenceStationMode::CodeDgnss => "codeDgnss",
        StaticReferenceStationMode::CarrierFloat => "carrierFloat",
        StaticReferenceStationMode::CarrierFixed => "carrierFixed",
    }
}

fn static_reference_fix_status_label(status: StaticReferenceFixStatus) -> &'static str {
    match status {
        StaticReferenceFixStatus::CodeDgnss => "codeDgnss",
        StaticReferenceFixStatus::CarrierFloat => "carrierFloat",
        StaticReferenceFixStatus::CarrierFixed => "carrierFixed",
    }
}

fn static_reference_mode_status_label(status: StaticReferenceModeStatus) -> &'static str {
    match status {
        StaticReferenceModeStatus::Solved => "solved",
        StaticReferenceModeStatus::Failed => "failed",
    }
}

fn static_reference_mode_error_kind(error: &StaticReferenceModeError) -> &'static str {
    match error {
        StaticReferenceModeError::RinexAssembly { .. } => "rinexAssembly",
        StaticReferenceModeError::NoMatchedCodeEpochs => "noMatchedCodeEpochs",
        StaticReferenceModeError::CodeDgnss { .. } => "codeDgnss",
        StaticReferenceModeError::StaticSolve { .. } => "staticSolve",
        StaticReferenceModeError::CarrierArc { .. } => "carrierArc",
        StaticReferenceModeError::CarrierSolve { .. } => "carrierSolve",
        StaticReferenceModeError::Frame { .. } => "frame",
        StaticReferenceModeError::CorrectedObservation { .. } => "correctedObservation",
        StaticReferenceModeError::InvalidCorrectedSatelliteId { .. } => {
            "invalidCorrectedSatelliteId"
        }
        StaticReferenceModeError::Ut1OutsideCoverage(_) => "ut1OutsideCoverage",
    }
}

pub(crate) fn serialize_to_js<T: Serialize>(value: &T) -> Result<JsValue, JsValue> {
    value
        .serialize(&serde_wasm_bindgen::Serializer::new().serialize_maps_as_objects(true))
        .map_err(|e| type_error(&e.to_string()))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GeodeticObject {
    lat_rad: f64,
    lon_rad: f64,
    height_m: f64,
}

impl From<Wgs84Geodetic> for GeodeticObject {
    fn from(value: Wgs84Geodetic) -> Self {
        Self {
            lat_rad: value.lat_rad,
            lon_rad: value.lon_rad,
            height_m: value.height_m,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StaticReferenceCovarianceObject {
    position_ecef_m2: [[f64; 3]; 3],
    position_enu_m2: [[f64; 3]; 3],
}

impl From<StaticReferenceStationCovariance> for StaticReferenceCovarianceObject {
    fn from(value: StaticReferenceStationCovariance) -> Self {
        Self {
            position_ecef_m2: value.position_ecef_m2,
            position_enu_m2: value.position_enu_m2,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StaticReferenceEpochDiagnosticObject {
    mode: &'static str,
    epoch_index: usize,
    used_satellites: Vec<String>,
    rejected_satellite_count: usize,
    code_residual_rms_m: Option<f64>,
    phase_residual_rms_m: Option<f64>,
    residual_rms_m: Option<f64>,
}

impl From<&StaticReferenceEpochDiagnostic> for StaticReferenceEpochDiagnosticObject {
    fn from(value: &StaticReferenceEpochDiagnostic) -> Self {
        Self {
            mode: static_reference_mode_label(value.mode),
            epoch_index: value.epoch_index,
            used_satellites: value.used_satellites.clone(),
            rejected_satellite_count: value.rejected_satellite_count,
            code_residual_rms_m: value.code_residual_rms_m,
            phase_residual_rms_m: value.phase_residual_rms_m,
            residual_rms_m: value.residual_rms_m,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StaticReferenceModeErrorObject {
    kind: &'static str,
    message: String,
    side: Option<&'static str>,
    field: Option<&'static str>,
    reason: Option<String>,
    satellite_id: Option<String>,
}

impl From<&StaticReferenceModeError> for StaticReferenceModeErrorObject {
    fn from(value: &StaticReferenceModeError) -> Self {
        let (side, field, reason, satellite_id) = match value {
            StaticReferenceModeError::RinexAssembly { side, reason } => {
                (Some(*side), None, Some(reason.clone()), None)
            }
            StaticReferenceModeError::NoMatchedCodeEpochs => (None, None, None, None),
            StaticReferenceModeError::CodeDgnss { reason }
            | StaticReferenceModeError::StaticSolve { reason }
            | StaticReferenceModeError::CarrierArc { reason }
            | StaticReferenceModeError::CarrierSolve { reason }
            | StaticReferenceModeError::CorrectedObservation { reason } => {
                (None, None, Some(reason.clone()), None)
            }
            StaticReferenceModeError::Frame { field, reason } => {
                (None, Some(*field), Some(reason.clone()), None)
            }
            StaticReferenceModeError::InvalidCorrectedSatelliteId { satellite_id } => {
                (None, None, None, Some(satellite_id.clone()))
            }
            StaticReferenceModeError::Ut1OutsideCoverage(reason) => (
                None,
                None,
                Some(crate::spp::degrade_reason_label(*reason).to_owned()),
                None,
            ),
        };
        Self {
            kind: static_reference_mode_error_kind(value),
            message: value.to_string(),
            side,
            field,
            reason,
            satellite_id,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StaticReferenceModeReportObject {
    mode: &'static str,
    status: &'static str,
    used_epochs: usize,
    skipped_epochs: usize,
    used_measurements: usize,
    error: Option<StaticReferenceModeErrorObject>,
}

impl From<&StaticReferenceModeReport> for StaticReferenceModeReportObject {
    fn from(value: &StaticReferenceModeReport) -> Self {
        Self {
            mode: static_reference_mode_label(value.mode),
            status: static_reference_mode_status_label(value.status),
            used_epochs: value.used_epochs,
            skipped_epochs: value.skipped_epochs,
            used_measurements: value.used_measurements,
            error: value
                .error
                .as_ref()
                .map(StaticReferenceModeErrorObject::from),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StaticReferenceCodeSolutionObject {
    position_m: [f64; 3],
    geodetic: Option<GeodeticObject>,
    covariance: StaticReferenceCovarianceObject,
    baseline_vector_m: [f64; 3],
    baseline_m: f64,
    diagnostics: Vec<StaticReferenceEpochDiagnosticObject>,
    ut1_degraded: Option<&'static str>,
}

impl From<&StaticReferenceCodeSolution> for StaticReferenceCodeSolutionObject {
    fn from(value: &StaticReferenceCodeSolution) -> Self {
        Self {
            position_m: value.position.as_array(),
            geodetic: value.geodetic.map(GeodeticObject::from),
            covariance: value.covariance.into(),
            baseline_vector_m: value.baseline_vector_m,
            baseline_m: value.baseline_m,
            diagnostics: value
                .diagnostics
                .iter()
                .map(StaticReferenceEpochDiagnosticObject::from)
                .collect(),
            ut1_degraded: value.ut1_degraded.map(crate::spp::degrade_reason_label),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StaticReferenceCarrierSolutionObject {
    position_m: [f64; 3],
    geodetic: Option<GeodeticObject>,
    covariance: StaticReferenceCovarianceObject,
    baseline_vector_m: [f64; 3],
    baseline_m: f64,
    integer_status: &'static str,
    integer_ratio: Option<f64>,
    rtk_solution: StaticArcSolutionObject,
    diagnostics: Vec<StaticReferenceEpochDiagnosticObject>,
    ut1_degraded: Option<&'static str>,
}

impl From<&StaticReferenceCarrierSolution> for StaticReferenceCarrierSolutionObject {
    fn from(value: &StaticReferenceCarrierSolution) -> Self {
        Self {
            position_m: value.position.as_array(),
            geodetic: value.geodetic.map(GeodeticObject::from),
            covariance: value.covariance.into(),
            baseline_vector_m: value.baseline_vector_m,
            baseline_m: value.baseline_m,
            integer_status: integer_status_label(value.integer_status),
            integer_ratio: value.integer_ratio,
            rtk_solution: StaticArcSolutionObject::from(&value.rtk_solution),
            diagnostics: value
                .diagnostics
                .iter()
                .map(StaticReferenceEpochDiagnosticObject::from)
                .collect(),
            ut1_degraded: value.ut1_degraded.map(crate::spp::degrade_reason_label),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StaticReferenceStationSolutionObject {
    mode: &'static str,
    fix_status: &'static str,
    position_m: [f64; 3],
    geodetic: Option<GeodeticObject>,
    covariance: StaticReferenceCovarianceObject,
    baseline_vector_m: [f64; 3],
    baseline_m: f64,
    code_solution: Option<StaticReferenceCodeSolutionObject>,
    carrier_solution: Option<StaticReferenceCarrierSolutionObject>,
    mode_reports: Vec<StaticReferenceModeReportObject>,
    diagnostics: Vec<StaticReferenceEpochDiagnosticObject>,
    ut1_degraded: Option<&'static str>,
}

impl From<&StaticReferenceStationSolution> for StaticReferenceStationSolutionObject {
    fn from(value: &StaticReferenceStationSolution) -> Self {
        Self {
            mode: static_reference_mode_label(value.mode),
            fix_status: static_reference_fix_status_label(value.fix_status),
            position_m: value.position.as_array(),
            geodetic: value.geodetic.map(GeodeticObject::from),
            covariance: value.covariance.into(),
            baseline_vector_m: value.baseline_vector_m,
            baseline_m: value.baseline_m,
            code_solution: value
                .code_solution
                .as_ref()
                .map(StaticReferenceCodeSolutionObject::from),
            carrier_solution: value
                .carrier_solution
                .as_ref()
                .map(StaticReferenceCarrierSolutionObject::from),
            mode_reports: value
                .mode_reports
                .iter()
                .map(StaticReferenceModeReportObject::from)
                .collect(),
            diagnostics: value
                .diagnostics
                .iter()
                .map(StaticReferenceEpochDiagnosticObject::from)
                .collect(),
            ut1_degraded: value.ut1_degraded.map(crate::spp::degrade_reason_label),
        }
    }
}

/// The integer search of one epoch or solve.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SearchSummary {
    integer_status: &'static str,
    integer_method: &'static str,
    integer_ratio: Option<f64>,
    integer_best_score: Option<f64>,
    integer_second_best_score: Option<f64>,
    integer_candidates: usize,
    partial_enabled: bool,
    partial_fixed: bool,
    partial_fixed_ambiguities: Vec<String>,
    partial_free_ambiguities: Vec<String>,
    partial_subsets_evaluated: Option<usize>,
    full_set: Option<FullSetObject>,
    ambiguity_order: Vec<String>,
    float_ambiguities_cycles: BTreeMap<String, f64>,
    ambiguity_covariance_cycles2: Vec<f64>,
    ambiguity_offsets_m: BTreeMap<String, f64>,
}

/// The search over all ambiguities that went before the one over a part of them.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FullSetObject {
    integer_status: &'static str,
    integer_ratio: Option<f64>,
    integer_best_score: Option<f64>,
    integer_second_best_score: Option<f64>,
    integer_candidates: usize,
    ambiguity_order: Vec<String>,
}

impl From<&IntegerSearchMeta> for SearchSummary {
    fn from(m: &IntegerSearchMeta) -> Self {
        Self {
            integer_status: integer_status_label(m.integer_status),
            integer_method: m.integer_method,
            integer_ratio: m.integer_ratio,
            integer_best_score: m.integer_best_score,
            integer_second_best_score: m.integer_second_best_score,
            integer_candidates: m.integer_candidates,
            partial_enabled: m.partial.enabled,
            partial_fixed: m.partial.fixed,
            partial_fixed_ambiguities: m.partial.fixed_ambiguities.clone(),
            partial_free_ambiguities: m.partial.free_ambiguities.clone(),
            partial_subsets_evaluated: m.partial.exhaustive_subsets_evaluated,
            full_set: m.partial.full_set.as_ref().map(|full| FullSetObject {
                integer_status: integer_status_label(full.integer_status),
                integer_ratio: full.integer_ratio,
                integer_best_score: full.integer_best_score,
                integer_second_best_score: full.integer_second_best_score,
                integer_candidates: full.integer_candidates,
                ambiguity_order: full.order.clone(),
            }),
            ambiguity_order: m.ambiguity_search.order.clone(),
            float_ambiguities_cycles: m.ambiguity_search.float_cycles.iter().cloned().collect(),
            ambiguity_covariance_cycles2: m.ambiguity_search.covariance_cycles.clone(),
            ambiguity_offsets_m: m.ambiguity_offsets_m.iter().cloned().collect(),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ResidualObject {
    epoch_index: usize,
    satellite_id: String,
    reference_satellite_id: String,
    ambiguity_id: String,
    code_m: f64,
    phase_m: f64,
    code_sigma_m: f64,
    phase_sigma_m: f64,
    code_normalized: f64,
    phase_normalized: f64,
}

pub(crate) fn cycle_slip_receiver_label(receiver: CycleSlipReceiver) -> &'static str {
    match receiver {
        CycleSlipReceiver::Base => "base",
        CycleSlipReceiver::Rover => "rover",
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CycleSlipSplitArcObject {
    receiver: &'static str,
    satellite_id: String,
    ambiguity_id: String,
    start_epoch_index: usize,
    end_epoch_index: usize,
    n_epochs: usize,
}

impl From<&CycleSlipSplitArc> for CycleSlipSplitArcObject {
    fn from(arc: &CycleSlipSplitArc) -> Self {
        Self {
            receiver: cycle_slip_receiver_label(arc.receiver),
            satellite_id: arc.satellite_id.clone(),
            ambiguity_id: arc.ambiguity_id.clone(),
            start_epoch_index: arc.start_epoch_index,
            end_epoch_index: arc.end_epoch_index,
            n_epochs: arc.n_epochs,
        }
    }
}

impl From<&FloatResidual> for ResidualObject {
    fn from(r: &FloatResidual) -> Self {
        Self {
            epoch_index: r.epoch_index,
            satellite_id: r.satellite_id.clone(),
            reference_satellite_id: r.reference_satellite_id.clone(),
            ambiguity_id: r.ambiguity_id.clone(),
            code_m: r.code_m,
            phase_m: r.phase_m,
            code_sigma_m: r.code_sigma_m,
            phase_sigma_m: r.phase_sigma_m,
            code_normalized: r.code_normalized,
            phase_normalized: r.phase_normalized,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FloatSolutionObject {
    baseline_m: [f64; 3],
    baseline_covariance_m2: [[f64; 3]; 3],
    ambiguities_m: BTreeMap<String, f64>,
    ambiguity_covariance_m: Vec<f64>,
    ambiguity_covariance_inverse_m: Vec<f64>,
    residuals: Vec<ResidualObject>,
    iterations: usize,
    converged: bool,
    status: &'static str,
    code_rms_m: f64,
    phase_rms_m: f64,
    weighted_rms_m: f64,
    n_observations: usize,
    geometry_quality: GeometryQualityJs,
}

impl From<&FloatBaselineSolution> for FloatSolutionObject {
    fn from(s: &FloatBaselineSolution) -> Self {
        Self {
            baseline_m: s.baseline_m,
            baseline_covariance_m2: s.baseline_covariance_m2,
            ambiguities_m: s.ambiguities_m.iter().cloned().collect(),
            ambiguity_covariance_m: s.ambiguity_covariance_m.clone(),
            ambiguity_covariance_inverse_m: s.ambiguity_covariance_inverse_m.clone(),
            residuals: s.residuals.iter().map(ResidualObject::from).collect(),
            iterations: s.iterations,
            converged: s.converged,
            status: float_solve_status_label(s.status),
            code_rms_m: s.code_rms_m,
            phase_rms_m: s.phase_rms_m,
            weighted_rms_m: s.weighted_rms_m,
            n_observations: s.n_observations,
            geometry_quality: s.geometry_quality.into(),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FixedSolutionObject {
    baseline_m: [f64; 3],
    free_ambiguities_m: BTreeMap<String, f64>,
    fixed_ambiguities_cycles: BTreeMap<String, i64>,
    fixed_ambiguities_m: BTreeMap<String, f64>,
    residuals: Vec<ResidualObject>,
    search: SearchSummary,
    iterations: usize,
    converged: bool,
    status: &'static str,
    code_rms_m: f64,
    phase_rms_m: f64,
    weighted_rms_m: f64,
    n_observations: usize,
}

impl From<&FixedBaselineSolution> for FixedSolutionObject {
    fn from(s: &FixedBaselineSolution) -> Self {
        Self {
            baseline_m: s.baseline_m,
            free_ambiguities_m: s.free_ambiguities_m.iter().cloned().collect(),
            fixed_ambiguities_cycles: s.fixed_ambiguities_cycles.iter().cloned().collect(),
            fixed_ambiguities_m: s.fixed_ambiguities_m.iter().cloned().collect(),
            residuals: s.residuals.iter().map(ResidualObject::from).collect(),
            search: SearchSummary::from(&s.search),
            iterations: s.iterations,
            converged: s.converged,
            status: float_solve_status_label(s.status),
            code_rms_m: s.code_rms_m,
            phase_rms_m: s.phase_rms_m,
            weighted_rms_m: s.weighted_rms_m,
            n_observations: s.n_observations,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ResidualValidationOutlierObject {
    epoch_index: usize,
    satellite_id: String,
    reference_satellite_id: String,
    ambiguity_id: String,
    kind: &'static str,
    residual_m: f64,
    sigma_m: f64,
    normalized_residual: f64,
    threshold_sigma: f64,
}

impl From<&ResidualValidationOutlier> for ResidualValidationOutlierObject {
    fn from(o: &ResidualValidationOutlier) -> Self {
        Self {
            epoch_index: o.epoch_index,
            satellite_id: o.satellite_id.clone(),
            reference_satellite_id: o.reference_satellite_id.clone(),
            ambiguity_id: o.ambiguity_id.clone(),
            kind: residual_component_label(o.kind),
            residual_m: o.residual_m,
            sigma_m: o.sigma_m,
            normalized_residual: o.normalized_residual,
            threshold_sigma: o.threshold_sigma,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ResidualValidationObject {
    threshold_sigma: f64,
    max_exclusions: usize,
    excluded_sats: Vec<String>,
    exclusions: Vec<ResidualValidationOutlierObject>,
}

impl From<&ResidualValidationMeta> for ResidualValidationObject {
    fn from(m: &ResidualValidationMeta) -> Self {
        Self {
            threshold_sigma: m.threshold_sigma,
            max_exclusions: m.max_exclusions,
            excluded_sats: m.excluded_sats.clone(),
            exclusions: m
                .exclusions
                .iter()
                .map(ResidualValidationOutlierObject::from)
                .collect(),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ValidatedFixedSolutionObject {
    float_solution: FloatSolutionObject,
    fixed_solution: FixedSolutionObject,
    residual_validation: Option<ResidualValidationObject>,
    ambiguity_ids: Vec<String>,
    ambiguity_satellites: BTreeMap<String, String>,
}

impl From<&ValidatedFixedBaselineSolution> for ValidatedFixedSolutionObject {
    fn from(s: &ValidatedFixedBaselineSolution) -> Self {
        Self {
            float_solution: FloatSolutionObject::from(&s.float_solution),
            fixed_solution: FixedSolutionObject::from(&s.fixed_solution),
            residual_validation: s
                .residual_validation
                .as_ref()
                .map(ResidualValidationObject::from),
            ambiguity_ids: s.ambiguity_ids.clone(),
            ambiguity_satellites: s.ambiguity_satellites.clone(),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StaticArcSolutionObject {
    geometry_quality: GeometryQualityJs,
    references: BTreeMap<String, String>,
    ambiguity_ids: Vec<String>,
    ambiguity_satellites: BTreeMap<String, String>,
    float_solution: FloatSolutionObject,
    fixed_solution: ValidatedFixedSolutionObject,
    dropped_sats: Vec<String>,
    split_cycle_slip_arcs: Vec<CycleSlipSplitArcObject>,
    elevation_masked_sats: Vec<String>,
    elevation_mask_converged: bool,
}

impl From<&RtkStaticArcSolution> for StaticArcSolutionObject {
    fn from(s: &RtkStaticArcSolution) -> Self {
        Self {
            geometry_quality: s.geometry_quality.into(),
            references: s.references.clone(),
            ambiguity_ids: s.ambiguity_ids.clone(),
            ambiguity_satellites: s.ambiguity_satellites.clone(),
            float_solution: FloatSolutionObject::from(&s.float_solution),
            fixed_solution: ValidatedFixedSolutionObject::from(&s.fixed_solution),
            dropped_sats: s.dropped_sats.clone(),
            split_cycle_slip_arcs: s
                .split_cycle_slip_arcs
                .iter()
                .map(CycleSlipSplitArcObject::from)
                .collect(),
            elevation_masked_sats: s.elevation_masked_sats.clone(),
            elevation_mask_converged: s.elevation_mask_converged,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ReleasedHoldObject {
    ambiguity_id: String,
    reason: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct EpochSolutionObject {
    reported_baseline_m: [f64; 3],
    float_baseline_m: [f64; 3],
    integer_fixed: bool,
    integer_ratio: f64,
    newly_fixed: Vec<String>,
    fixed_ids: Vec<String>,
    sd_ambiguities_m: BTreeMap<String, f64>,
    fixed_double_difference_ids: Vec<String>,
    used_satellite_ids: Vec<String>,
    reference_satellite_ids: Vec<String>,
    elevation_masked_satellite_ids: Vec<String>,
    elevation_mask_converged: bool,
    released_holds: Vec<ReleasedHoldObject>,
    search: Option<SearchSummary>,
    residuals: Vec<ResidualObject>,
    geometry_quality: GeometryQualityJs,
}

impl From<&RtkArcEpochSolution> for EpochSolutionObject {
    fn from(e: &RtkArcEpochSolution) -> Self {
        Self {
            reported_baseline_m: e.reported_baseline_m,
            float_baseline_m: e.float_baseline_m,
            integer_fixed: e.integer_fixed,
            integer_ratio: e.integer_ratio,
            newly_fixed: e.newly_fixed.clone(),
            fixed_ids: e.fixed_ids.clone(),
            sd_ambiguities_m: e.sd_ambiguities_m.iter().cloned().collect(),
            fixed_double_difference_ids: e.fixed_double_difference_ids.clone(),
            used_satellite_ids: e.used_satellite_ids.clone(),
            reference_satellite_ids: e.reference_satellite_ids.clone(),
            elevation_masked_satellite_ids: e.elevation_masked_satellite_ids.clone(),
            elevation_mask_converged: e.elevation_mask_converged,
            released_holds: e
                .released_holds
                .iter()
                .map(|hold| ReleasedHoldObject {
                    ambiguity_id: hold.ambiguity_id.clone(),
                    reason: match hold.reason {
                        RtkHoldReleaseReason::UnheldReference => "unheldReference",
                        RtkHoldReleaseReason::IncompatibleWavelengths => "incompatibleWavelengths",
                    },
                })
                .collect(),
            search: e.search.as_ref().map(SearchSummary::from),
            residuals: e.residuals.iter().map(ResidualObject::from).collect(),
            geometry_quality: e.geometry_quality.into(),
        }
    }
}

/// The [`RtkUpdateErrorDetail`] of a failed update of the filter.
pub(crate) fn update_error_detail(error: &UpdateError) -> serde_json::Value {
    use serde_json::json;
    match error {
        UpdateError::InvalidState { field, kind } => {
            json!({"kind":"invalidState", "field":field, "reason":format!("{kind:?}")})
        }
        UpdateError::ReferenceChanged {
            system,
            expected,
            actual,
        } => {
            json!({"kind":"referenceChanged", "system":system, "expected":expected, "actual":actual})
        }
        UpdateError::UnknownReferenceSystem(system) => {
            json!({"kind":"unknownReferenceSystem", "system":system})
        }
        UpdateError::MissingSystemReference(system) => {
            json!({"kind":"missingSystemReference", "system":system})
        }
        UpdateError::MissingAmbiguityColumn(id) => {
            json!({"kind":"missingAmbiguityColumn", "ambiguityId":id})
        }
        UpdateError::MissingWavelength(id) => {
            json!({"kind":"missingWavelength", "ambiguityId":id})
        }
        UpdateError::MissingOffset(id) => json!({"kind":"missingOffset", "ambiguityId":id}),
        UpdateError::InvalidInput { field, kind } => {
            json!({"kind":"invalidInput", "field":field, "reason":match kind {
                RtkInputErrorKind::NonFinite => "NonFinite", RtkInputErrorKind::NotPositive => "NotPositive",
                RtkInputErrorKind::Negative => "Negative", RtkInputErrorKind::OutOfRange => "OutOfRange",
                RtkInputErrorKind::Missing => "Missing", RtkInputErrorKind::FloatParse => "FloatParse",
                RtkInputErrorKind::IntParse => "IntParse", RtkInputErrorKind::InvalidCivilDate => "InvalidCivilDate",
                RtkInputErrorKind::InvalidCivilTime => "InvalidCivilTime",
            }})
        }
        UpdateError::SingularGeometry => json!({"kind":"singularGeometry"}),
        UpdateError::ReceiverAntenna(cause) => {
            json!({"kind":"receiverAntenna", "cause":format!("{cause:?}")})
        }
        UpdateError::Ils(cause) => json!({"kind":"ils", "cause":format!("{cause:?}")}),
    }
}

fn rtk_arc_error(error: RtkArcError) -> JsValue {
    use serde_json::json;
    let detail = match &error {
        RtkArcError::EmptyEpochs => json!({"kind":"emptyEpochs"}),
        RtkArcError::TooFewSatellites { count, minimum } => {
            json!({"kind":"tooFewSatellites", "count":count, "minimum":minimum})
        }
        RtkArcError::Reference(cause) => json!({"kind":"reference", "cause":format!("{cause:?}")}),
        RtkArcError::FilterState(cause) => {
            json!({"kind":"filterState", "cause":format!("{cause:?}")})
        }
        RtkArcError::Update {
            epoch_index,
            source,
        } => {
            let cause = update_error_detail(source);
            json!({"kind":"update", "epochIndex":epoch_index, "cause":cause})
        }
        RtkArcError::InvalidEpochTime { epoch_index } => {
            json!({"kind":"invalidEpochTime", "epochIndex":epoch_index})
        }
        RtkArcError::MissingPosition {
            epoch_index,
            satellite_id,
        } => {
            json!({"kind":"missingPosition", "epochIndex":epoch_index, "satelliteId":satellite_id})
        }
        RtkArcError::CycleSlipPrep(cause) => {
            json!({"kind":"cycleSlipPrep", "cause":format!("{cause:?}")})
        }
        RtkArcError::CodeSmoothing(cause) => {
            json!({"kind":"codeSmoothing", "cause":format!("{cause:?}")})
        }
        RtkArcError::ElevationMask(cause) => {
            json!({"kind":"elevationMask", "cause":format!("{cause:?}")})
        }
    };
    crate::error::error_with_detail("Error", &error.to_string(), &detail)
}

/// The final carried filter state (the serializable streaming ABI).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FilterStateObject {
    version: u16,
    references: BTreeMap<String, String>,
    sd_ambiguity_ids: Vec<String>,
    baseline_m: [f64; 3],
    sd_ambiguities_m: Vec<f64>,
    information: Vec<f64>,
    ambiguity_prior_sigma_m: f64,
    epoch_count: usize,
    fixed_cycles: BTreeMap<String, i64>,
    fixed_m: BTreeMap<String, f64>,
}

impl From<&FilterState> for FilterStateObject {
    fn from(s: &FilterState) -> Self {
        Self {
            version: s.version,
            references: s.references.clone(),
            sd_ambiguity_ids: s.sd_ambiguity_ids.clone(),
            baseline_m: s.baseline_m,
            sd_ambiguities_m: s.sd_ambiguities_m.clone(),
            information: s.information.clone(),
            ambiguity_prior_sigma_m: s.ambiguity_prior_sigma_m,
            epoch_count: s.epoch_count,
            fixed_cycles: s.fixed_cycles.clone(),
            fixed_m: s.fixed_m.clone(),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ArcObservationObject {
    satellite_id: String,
    ambiguity_id: String,
    code_m: f64,
    phase_m: f64,
    lli: Option<i64>,
}

impl From<&RtkArcObservation> for ArcObservationObject {
    fn from(o: &RtkArcObservation) -> Self {
        Self {
            satellite_id: o.satellite_id.clone(),
            ambiguity_id: o.ambiguity_id.clone(),
            code_m: o.code_m,
            phase_m: o.phase_m,
            lli: o.lli,
        }
    }
}

/// The satellite positions of one receiver, left out where the epoch has none of its
/// own, so that the epoch can be given to a solve again.
fn stated_positions(positions: &BTreeMap<String, [f64; 3]>) -> Option<BTreeMap<String, [f64; 3]>> {
    (!positions.is_empty()).then(|| positions.clone())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ArcEpochObject {
    base: Vec<ArcObservationObject>,
    rover: Vec<ArcObservationObject>,
    satellite_positions_m: BTreeMap<String, [f64; 3]>,
    base_satellite_positions_m: Option<BTreeMap<String, [f64; 3]>>,
    rover_satellite_positions_m: Option<BTreeMap<String, [f64; 3]>>,
    velocity_mps: Option<[f64; 3]>,
    prediction_time_s: Option<f64>,
}

impl From<&RtkArcEpoch> for ArcEpochObject {
    fn from(e: &RtkArcEpoch) -> Self {
        Self {
            base: e.base.iter().map(ArcObservationObject::from).collect(),
            rover: e.rover.iter().map(ArcObservationObject::from).collect(),
            satellite_positions_m: e.satellite_positions_m.clone(),
            base_satellite_positions_m: stated_positions(&e.base_satellite_positions_m),
            rover_satellite_positions_m: stated_positions(&e.rover_satellite_positions_m),
            velocity_mps: e.velocity_mps,
            prediction_time_s: e.prediction_time_s,
        }
    }
}

/// A satellite's measurement left out of one epoch because a selected phase
/// observable has no carrier frequency in its file's context.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct UnresolvedCarrierObject {
    /// `"base"` or `"rover"`: the receiver whose file holds the measurement.
    receiver: &'static str,
    /// Index of the epoch in that receiver's file.
    epoch_index: usize,
    satellite_id: String,
    /// Full RINEX phase observable code with no carrier frequency.
    observable_code: String,
}

impl From<&RtkRinexUnresolvedCarrier> for UnresolvedCarrierObject {
    fn from(row: &RtkRinexUnresolvedCarrier) -> Self {
        Self {
            receiver: match row.receiver {
                RtkRinexReceiver::Base => "base",
                RtkRinexReceiver::Rover => "rover",
            },
            epoch_index: row.epoch_index,
            satellite_id: row.satellite_id.clone(),
            observable_code: row.observable_code.clone(),
        }
    }
}

fn unresolved_carrier_objects(rows: &[RtkRinexUnresolvedCarrier]) -> Vec<UnresolvedCarrierObject> {
    rows.iter().map(UnresolvedCarrierObject::from).collect()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RinexArcObject {
    epochs: Vec<ArcEpochObject>,
    wavelengths_m: BTreeMap<String, f64>,
    offsets_m: BTreeMap<String, f64>,
    skipped_epoch_count: usize,
    unresolved_carriers: Vec<UnresolvedCarrierObject>,
}

impl From<&RtkRinexArc> for RinexArcObject {
    fn from(arc: &RtkRinexArc) -> Self {
        Self {
            epochs: arc.epochs.iter().map(ArcEpochObject::from).collect(),
            wavelengths_m: arc.wavelengths_m.clone(),
            offsets_m: arc.offsets_m.clone(),
            skipped_epoch_count: arc.skipped_epoch_count,
            unresolved_carriers: unresolved_carrier_objects(&arc.unresolved_carriers),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DualFrequencyObservationObject {
    ambiguity_id: String,
    p1_m: f64,
    p2_m: f64,
    phi1_cycles: f64,
    phi2_cycles: f64,
    f1_hz: f64,
    f2_hz: f64,
    lli1: Option<i64>,
    lli2: Option<i64>,
}

impl From<&RtkDualFrequencyObservation> for DualFrequencyObservationObject {
    fn from(o: &RtkDualFrequencyObservation) -> Self {
        Self {
            ambiguity_id: o.ambiguity_id.clone(),
            p1_m: o.p1_m,
            p2_m: o.p2_m,
            phi1_cycles: o.phi1_cycles,
            phi2_cycles: o.phi2_cycles,
            f1_hz: o.f1_hz,
            f2_hz: o.f2_hz,
            lli1: o.lli1,
            lli2: o.lli2,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DualFrequencySatelliteObservationObject {
    satellite_id: String,
    base: DualFrequencyObservationObject,
    rover: DualFrequencyObservationObject,
}

impl From<&RtkDualFrequencySatelliteObservation> for DualFrequencySatelliteObservationObject {
    fn from(o: &RtkDualFrequencySatelliteObservation) -> Self {
        Self {
            satellite_id: o.satellite_id.clone(),
            base: DualFrequencyObservationObject::from(&o.base),
            rover: DualFrequencyObservationObject::from(&o.rover),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DualFrequencyArcEpochObject {
    jd_whole: f64,
    jd_fraction: f64,
    epoch_sort_key: Option<String>,
    gap_time_s: Option<f64>,
    observations: Vec<DualFrequencySatelliteObservationObject>,
    satellite_positions_m: BTreeMap<String, [f64; 3]>,
    base_satellite_positions_m: Option<BTreeMap<String, [f64; 3]>>,
    rover_satellite_positions_m: Option<BTreeMap<String, [f64; 3]>>,
    velocity_mps: Option<[f64; 3]>,
    prediction_time_s: Option<f64>,
}

impl From<&RtkDualFrequencyArcEpoch> for DualFrequencyArcEpochObject {
    fn from(e: &RtkDualFrequencyArcEpoch) -> Self {
        Self {
            jd_whole: e.jd_whole,
            jd_fraction: e.jd_fraction,
            epoch_sort_key: e.epoch_sort_key.clone(),
            gap_time_s: e.gap_time_s,
            observations: e
                .observations
                .iter()
                .map(DualFrequencySatelliteObservationObject::from)
                .collect(),
            satellite_positions_m: e.satellite_positions_m.clone(),
            base_satellite_positions_m: stated_positions(&e.base_satellite_positions_m),
            rover_satellite_positions_m: stated_positions(&e.rover_satellite_positions_m),
            velocity_mps: e.velocity_mps,
            prediction_time_s: e.prediction_time_s,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RinexDualFrequencyArcObject {
    epochs: Vec<DualFrequencyArcEpochObject>,
    skipped_epoch_count: usize,
    unresolved_carriers: Vec<UnresolvedCarrierObject>,
}

impl From<&RtkRinexDualFrequencyArc> for RinexDualFrequencyArcObject {
    fn from(arc: &RtkRinexDualFrequencyArc) -> Self {
        Self {
            epochs: arc
                .epochs
                .iter()
                .map(DualFrequencyArcEpochObject::from)
                .collect(),
            skipped_epoch_count: arc.skipped_epoch_count,
            unresolved_carriers: unresolved_carrier_objects(&arc.unresolved_carriers),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WideLaneArcSolutionObject {
    geometry_quality: GeometryQualityJs,
    references: BTreeMap<String, String>,
    wide_lane_cycles: BTreeMap<String, i64>,
    epochs: Vec<DualFrequencyArcEpochObject>,
    dropped_sats: Vec<String>,
    split_cycle_slip_arcs: Vec<CycleSlipSplitArcObject>,
}

impl From<&RtkWideLaneArcSolution> for WideLaneArcSolutionObject {
    fn from(s: &RtkWideLaneArcSolution) -> Self {
        Self {
            geometry_quality: s.geometry_quality.into(),
            references: s.references.clone(),
            wide_lane_cycles: s.wide_lane_cycles.clone(),
            epochs: s
                .epochs
                .iter()
                .map(DualFrequencyArcEpochObject::from)
                .collect(),
            dropped_sats: s.dropped_sats.clone(),
            split_cycle_slip_arcs: s
                .split_cycle_slip_arcs
                .iter()
                .map(CycleSlipSplitArcObject::from)
                .collect(),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WideLaneFixedArcMetadataObject {
    integer_method: &'static str,
    wide_lane_fixed: bool,
    wide_lane_ambiguities_cycles: BTreeMap<String, i64>,
    dropped_cycle_slip_sats: Vec<String>,
    split_cycle_slip_arcs: Vec<CycleSlipSplitArcObject>,
}

impl From<&RtkWideLaneFixedArcMetadata> for WideLaneFixedArcMetadataObject {
    fn from(m: &RtkWideLaneFixedArcMetadata) -> Self {
        Self {
            integer_method: wide_lane_fixed_integer_method_label(m.integer_method),
            wide_lane_fixed: m.wide_lane_fixed,
            wide_lane_ambiguities_cycles: m.wide_lane_ambiguities_cycles.clone(),
            dropped_cycle_slip_sats: m.dropped_cycle_slip_sats.clone(),
            split_cycle_slip_arcs: m
                .split_cycle_slip_arcs
                .iter()
                .map(CycleSlipSplitArcObject::from)
                .collect(),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WideLaneFixedStaticArcSolutionObject {
    mode: &'static str,
    wide_lane: WideLaneArcSolutionObject,
    ionosphere_free: IonosphereFreeArcSolutionObject,
    solution: StaticArcSolutionObject,
    metadata: WideLaneFixedArcMetadataObject,
    float_baseline_m: [f64; 3],
    fixed_baseline_m: [f64; 3],
    integer_status: &'static str,
    integer_ratio: Option<f64>,
    wide_lane_fixed: bool,
    wide_lane_ambiguities_cycles: BTreeMap<String, i64>,
}

impl From<&RtkWideLaneFixedStaticArcSolution> for WideLaneFixedStaticArcSolutionObject {
    fn from(s: &RtkWideLaneFixedStaticArcSolution) -> Self {
        Self {
            mode: "static",
            wide_lane: WideLaneArcSolutionObject::from(&s.wide_lane),
            ionosphere_free: IonosphereFreeArcSolutionObject::from(&s.ionosphere_free),
            solution: StaticArcSolutionObject::from(&s.solution),
            metadata: WideLaneFixedArcMetadataObject::from(&s.metadata),
            float_baseline_m: s.solution.float_solution.baseline_m,
            fixed_baseline_m: s.solution.fixed_solution.fixed_solution.baseline_m,
            integer_status: integer_status_label(
                s.solution
                    .fixed_solution
                    .fixed_solution
                    .search
                    .integer_status,
            ),
            integer_ratio: s
                .solution
                .fixed_solution
                .fixed_solution
                .search
                .integer_ratio,
            wide_lane_fixed: s.metadata.wide_lane_fixed,
            wide_lane_ambiguities_cycles: s.metadata.wide_lane_ambiguities_cycles.clone(),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WideLaneFixedSequentialArcSolutionObject {
    mode: &'static str,
    wide_lane: WideLaneArcSolutionObject,
    ionosphere_free: IonosphereFreeArcSolutionObject,
    solution: ArcSolutionObject,
    metadata: WideLaneFixedArcMetadataObject,
    final_baseline_m: [f64; 3],
    wide_lane_fixed: bool,
    wide_lane_ambiguities_cycles: BTreeMap<String, i64>,
}

impl From<&RtkWideLaneFixedSequentialArcSolution> for WideLaneFixedSequentialArcSolutionObject {
    fn from(s: &RtkWideLaneFixedSequentialArcSolution) -> Self {
        Self {
            mode: "sequential",
            wide_lane: WideLaneArcSolutionObject::from(&s.wide_lane),
            ionosphere_free: IonosphereFreeArcSolutionObject::from(&s.ionosphere_free),
            solution: ArcSolutionObject::from(&s.solution),
            metadata: WideLaneFixedArcMetadataObject::from(&s.metadata),
            final_baseline_m: s.solution.final_state.baseline_m,
            wide_lane_fixed: s.metadata.wide_lane_fixed,
            wide_lane_ambiguities_cycles: s.metadata.wide_lane_ambiguities_cycles.clone(),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct IonosphereFreeArcSolutionObject {
    references: BTreeMap<String, String>,
    epochs: Vec<ArcEpochObject>,
    wavelengths_m: BTreeMap<String, f64>,
    offsets_m: BTreeMap<String, f64>,
}

impl From<&RtkIonosphereFreeArcSolution> for IonosphereFreeArcSolutionObject {
    fn from(s: &RtkIonosphereFreeArcSolution) -> Self {
        Self {
            references: s.references.clone(),
            epochs: s.epochs.iter().map(ArcEpochObject::from).collect(),
            wavelengths_m: s.wavelengths_m.clone(),
            offsets_m: s.offsets_m.clone(),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ArcSolutionObject {
    references: BTreeMap<String, String>,
    epochs: Vec<EpochSolutionObject>,
    final_state: FilterStateObject,
    dropped_sats: Vec<String>,
    split_cycle_slip_arcs: Vec<CycleSlipSplitArcObject>,
    elevation_masked_sats: Vec<String>,
    measurement_covariance: Vec<f64>,
}

impl From<&RtkArcSolution> for ArcSolutionObject {
    fn from(s: &RtkArcSolution) -> Self {
        Self {
            references: s.references.clone(),
            epochs: s.epochs.iter().map(EpochSolutionObject::from).collect(),
            final_state: FilterStateObject::from(&s.final_state),
            dropped_sats: s.dropped_sats.clone(),
            split_cycle_slip_arcs: s
                .split_cycle_slip_arcs
                .iter()
                .map(CycleSlipSplitArcObject::from)
                .collect(),
            elevation_masked_sats: s.elevation_masked_sats.clone(),
            measurement_covariance: s.measurement_covariance.clone(),
        }
    }
}

/// Build single-frequency RTK arc records from parsed RINEX OBS products.
///
/// `source` is any ephemeris source, `baseObs` and `roverObs`
/// are parsed RINEX observation files, and `options` may provide
/// `{ signalPairs, maxEpochs, minCommonSatellites, includePredictionTime }`.
/// Defaults build the GPS `C1C`/`L1C` arc used by the real WTZR/WTZZ fixtures.
///
/// A satellite's measurement is formed from the first configured pair whose
/// values are present and whose carrier resolves, so a GLONASS slot whose
/// FDMA channel is missing or outside `-7..=6` falls back to a later pair such
/// as a CDMA `L3Q`. A satellite no configured pair resolves for is left out of
/// that epoch only and listed in `unresolvedCarriers` as
/// `{ receiver: "base" | "rover", epochIndex, satelliteId, observableCode }`,
/// with `epochIndex` counted in that receiver's file.
#[wasm_bindgen(js_name = buildRinexRtkArc, unchecked_return_type = "RtkRinexArc")]
pub fn build_rinex_rtk_arc_js(
    source: &EphemerisSource,
    base_obs: &RinexObs,
    rover_obs: &RinexObs,
    #[wasm_bindgen(unchecked_optional_param_type = "RtkRinexArcOptions | null")] options: Option<
        JsValue,
    >,
) -> Result<JsValue, JsValue> {
    let options = match options {
        Some(value) => rinex_arc_options_from_js(value)?,
        None => RtkRinexArcOptions::gps_l1_c(),
    };
    let arc = source.with_observable(|source| {
        build_rinex_rtk_arc(source, &base_obs.inner, &rover_obs.inner, &options)
            .map_err(engine_error)
    })?;

    let output = serialize_to_js(&RinexArcObject::from(&arc))?;
    attach_exact_epoch_rows(
        output,
        arc.epochs
            .iter()
            .map(|epoch| (None, epoch.prediction_epoch)),
        None,
        Some("predictionEpoch"),
    )
}

/// Build dual-frequency RTK arc records from parsed RINEX OBS products.
///
/// `source` is any ephemeris source. Defaults build the GPS `C1C`/`L1C` plus `C2W`/`L2W` arc used by the real
/// WTZR/WTZZ fixtures. A satellite whose configured pairs leave a phase
/// observable without a carrier frequency is reported in `unresolvedCarriers`
/// exactly as [`buildRinexRtkArc`] reports it.
#[wasm_bindgen(js_name = buildDualFrequencyRinexRtkArc, unchecked_return_type = "RtkRinexDualFrequencyArc")]
pub fn build_dual_frequency_rinex_rtk_arc_js(
    source: &EphemerisSource,
    base_obs: &RinexObs,
    rover_obs: &RinexObs,
    #[wasm_bindgen(unchecked_optional_param_type = "RtkRinexDualArcOptions | null")]
    options: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let options = match options {
        Some(value) => rinex_dual_arc_options_from_js(value)?,
        None => RtkRinexDualArcOptions::gps_l1_l2_cw(),
    };
    let arc = source.with_observable(|source| {
        build_dual_frequency_rinex_rtk_arc(source, &base_obs.inner, &rover_obs.inner, &options)
            .map_err(engine_error)
    })?;

    let output = serialize_to_js(&RinexDualFrequencyArcObject::from(&arc))?;
    attach_exact_epoch_rows(
        output,
        arc.epochs
            .iter()
            .map(|epoch| (epoch.gap_epoch, epoch.prediction_epoch)),
        Some("gapEpoch"),
        Some("predictionEpoch"),
    )
}

/// Solve one static RTK baseline directly from paired RINEX OBS, over any
/// ephemeris source.
///
/// `config.baseM` is the base antenna phase-center ECEF position in metres.
/// Optional `config.arcOptions` controls RINEX signal extraction; other fields
/// mirror `RtkStaticArcConfig` but the wavelength and offset maps are filled by
/// the RINEX builder.
#[wasm_bindgen(js_name = solveStaticRinexRtkBaseline, unchecked_return_type = "RtkStaticArcSolution")]
pub fn solve_static_rinex_rtk_baseline_js(
    source: &EphemerisSource,
    base_obs: &RinexObs,
    rover_obs: &RinexObs,
    #[wasm_bindgen(unchecked_param_type = "RtkRinexStaticBaselineConfig")] config: JsValue,
) -> Result<JsValue, JsValue> {
    let cfg: RinexStaticBaselineConfigInput = crate::decode::from_value(config)
        .map_err(|e| type_error(&format!("invalid static RINEX RTK config: {e}")))?;
    let arc_options = cfg.arc_options()?;
    let arc = source.with_observable(|source| {
        build_rinex_rtk_arc(source, &base_obs.inner, &rover_obs.inner, &arc_options)
            .map_err(engine_error)
    })?;
    let static_config = cfg.to_static_core(arc.wavelengths_m.clone(), arc.offsets_m.clone())?;
    let solution = solve_static_rtk_arc(&arc.epochs, &static_config).map_err(engine_error)?;

    serialize_to_js(&StaticArcSolutionObject::from(&solution))
}

struct ReferenceStationSolve<'a> {
    reference_obs: &'a RinexObs,
    rover_obs: &'a RinexObs,
    reference_position_m: [f64; 3],
    options: &'a StaticReferenceStationRinexOptions,
}

impl AssemblyCall for ReferenceStationSolve<'_> {
    type Output = Result<StaticReferenceStationSolution, JsValue>;
    fn run<S: AnySource + RinexSppAssemblySource>(self, source: &S) -> Self::Output {
        solve_static_reference_station_rinex(
            source,
            &self.reference_obs.inner,
            &self.rover_obs.inner,
            self.reference_position_m,
            self.options,
        )
        .map_err(engine_error)
    }
}

/// Solve one static station coordinate from paired RINEX observation files, over any
/// ephemeris source, or a [`RinexSppSource`] with a navigation product beside it.
#[wasm_bindgen(js_name = solveStaticReferenceStationRinex, unchecked_return_type = "StaticReferenceStationSolution")]
pub fn solve_static_reference_station_rinex_js(
    source: &RinexSppSource,
    reference_obs: &RinexObs,
    rover_obs: &RinexObs,
    #[wasm_bindgen(unchecked_param_type = "StaticReferenceStationRinexConfig")] config: JsValue,
) -> Result<JsValue, JsValue> {
    crate::spp::validate_nested_validation_keys(&config)?;
    let cfg: StaticReferenceStationConfigInput = crate::decode::from_value(config)
        .map_err(|e| type_error(&format!("invalid static reference-station config: {e}")))?;
    let code_policy = cfg.code_policy()?;
    let code_options = if cfg.code_enabled() {
        Some(RinexSppOptions::default_for(&rover_obs.inner).map_err(engine_error)?)
    } else {
        crate::error::reject_unused(
            "enableCodeDgnss false",
            &[stated(
                "a limit or the coarse search of the code solution",
                Some(code_policy),
                &[Default::default()],
            )],
        )?;
        None
    };
    let carrier_options = if cfg.carrier_enabled() {
        Some(
            cfg.carrier
                .as_ref()
                .unwrap_or(&StaticReferenceCarrierConfigInput::default())
                .to_core(cfg.reference_position_m)?,
        )
    } else {
        crate::error::reject_unused(
            "enableCarrierRtk false",
            &[stated(
                "carrier",
                cfg.carrier
                    .as_ref()
                    .map(|carrier| carrier.to_core(cfg.reference_position_m))
                    .transpose()?,
                &[StaticReferenceCarrierConfigInput::default()
                    .to_core(cfg.reference_position_m)?],
            )],
        )?;
        None
    };
    let options =
        StaticReferenceStationRinexOptions::new(code_options, carrier_options, cfg.with_geodetic())
            .with_code_policy(code_policy);
    let solution = source.assemble(
        Default::default(),
        ReferenceStationSolve {
            reference_obs,
            rover_obs,
            reference_position_m: cfg.reference_position_m,
            options: &options,
        },
    )?;

    serialize_to_js(&StaticReferenceStationSolutionObject::from(&solution))
}

/// Solve a static dual-frequency wide-lane fixed RTK baseline from RINEX OBS.
///
/// The function builds the dual-frequency RINEX arc, fixes wide-lane
/// ambiguities, prepares ionosphere-free narrow-lane records, then runs the
/// static fixed baseline solver.
#[wasm_bindgen(js_name = solveWideLaneFixedRinexRtkBaseline, unchecked_return_type = "RtkWideLaneCombinedResult")]
pub fn solve_wide_lane_fixed_rinex_rtk_baseline_js(
    source: &EphemerisSource,
    base_obs: &RinexObs,
    rover_obs: &RinexObs,
    #[wasm_bindgen(unchecked_param_type = "RtkRinexWideLaneBaselineConfig")] config: JsValue,
) -> Result<JsValue, JsValue> {
    let cfg: RinexWideLaneFixedBaselineConfigInput = crate::decode::from_value(config)
        .map_err(|e| type_error(&format!("invalid wide-lane fixed RINEX RTK config: {e}")))?;
    let arc_options = cfg.arc_options()?;
    let arc = source.with_observable(|source| {
        build_dual_frequency_rinex_rtk_arc(source, &base_obs.inner, &rover_obs.inner, &arc_options)
            .map_err(engine_error)
    })?;
    let solution =
        solve_wide_lane_fixed_rtk_arc(&arc.epochs, &cfg.combined_core()?).map_err(engine_error)?;

    match solution {
        RtkWideLaneFixedArcSolution::Static(solution) => {
            serialize_to_js(&WideLaneFixedStaticArcSolutionObject::from(&solution))
        }
        RtkWideLaneFixedArcSolution::Sequential(_) => Err(type_error(
            "wide-lane RINEX convenience expected a static solution",
        )),
    }
}

enum WideLaneFixedSolveConfigInput {
    Static { config: StaticArcConfigInput },
    Sequential { config: ArcConfigInput },
}

impl<'de> Deserialize<'de> for WideLaneFixedSolveConfigInput {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        enum Mode {
            Static,
            Sequential,
        }
        #[derive(Deserialize)]
        struct Input {
            mode: Mode,
            #[serde(deserialize_with = "crate::decode::kept")]
            config: JsValue,
        }
        let Input { mode, config } = Input::deserialize(deserializer)?;
        match mode {
            Mode::Static => crate::decode::from_value(config).map(|config| Self::Static { config }),
            Mode::Sequential => {
                crate::decode::from_value(config).map(|config| Self::Sequential { config })
            }
        }
        .map_err(serde::de::Error::custom)
    }
}

impl WideLaneFixedSolveConfigInput {
    fn to_core(
        &self,
        ionosphere_free: &RtkIonosphereFreeArcConfig,
    ) -> Result<RtkWideLaneFixedArcSolveConfig, JsValue> {
        let arc = match self {
            Self::Static { config } => &config.arc,
            Self::Sequential { config } => config,
        };
        crate::error::reject_unused(
            "the wide-lane solve, which takes it from its earlier steps",
            &[
                stated(
                    "solve.config reference",
                    Some(arc.reference.to_core()?),
                    &[
                        BaselineReferenceSelection::Auto,
                        ionosphere_free.reference.clone(),
                    ],
                ),
                stated(
                    "solve.config wavelengthsM",
                    Some(arc.wavelengths_m.is_empty()),
                    &[true],
                ),
                stated(
                    "solve.config offsetsM",
                    Some(arc.offsets_m.is_empty()),
                    &[true],
                ),
            ],
        )?;
        match self {
            Self::Static { config } => {
                Ok(RtkWideLaneFixedArcSolveConfig::Static(config.to_core()?))
            }
            Self::Sequential { config } => Ok(RtkWideLaneFixedArcSolveConfig::Sequential(
                config.to_core()?,
            )),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WideLaneFixedStructuredConfigInput {
    wide_lane: WideLaneArcConfigInput,
    ionosphere_free: IonosphereFreeArcConfigInput,
    solve: WideLaneFixedSolveConfigInput,
}

impl WideLaneFixedStructuredConfigInput {
    fn to_core(&self) -> Result<RtkWideLaneFixedArcConfig, JsValue> {
        let ionosphere_free = self.ionosphere_free.to_core()?;
        Ok(RtkWideLaneFixedArcConfig::new(
            self.wide_lane.to_core()?,
            ionosphere_free.clone(),
            self.solve.to_core(&ionosphere_free)?,
        ))
    }
}

enum WideLaneFixedArcRequestInput {
    Structured(Box<WideLaneFixedStructuredConfigInput>),
    Flat(Box<RinexWideLaneFixedBaselineConfigInput>),
}

impl<'de> Deserialize<'de> for WideLaneFixedArcRequestInput {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = crate::decode::kept(deserializer)?;
        // Only the structured form has these properties.
        let structured = ["wideLane", "ionosphereFree", "solve"].iter().any(|key| {
            js_sys::Reflect::get(&value, &JsValue::from_str(key))
                .is_ok_and(|part| !part.is_undefined() && !part.is_null())
        });
        if structured {
            crate::decode::from_value(value).map(Self::Structured)
        } else {
            crate::decode::from_value(value).map(Self::Flat)
        }
        .map_err(serde::de::Error::custom)
    }
}

impl WideLaneFixedArcRequestInput {
    fn to_core(&self) -> Result<RtkWideLaneFixedArcConfig, JsValue> {
        match self {
            Self::Structured(cfg) => cfg.to_core(),
            Self::Flat(cfg) => cfg.combined_core(),
        }
    }
}

/// Solve a static or sequential wide-lane / ionosphere-free baseline from
/// dual-frequency arc epochs.
///
/// Accepts either the full structured `RtkWideLaneFixedArcConfig`
/// (`{ wideLane, ionosphereFree, solve: { mode: "static", config } | { mode: "sequential", config } }`)
/// or the legacy flat static configuration object.
#[wasm_bindgen(js_name = solveWideLaneFixedRtkArc)]
pub fn solve_wide_lane_fixed_rtk_arc_js(
    epochs: JsValue,
    config: JsValue,
) -> Result<JsValue, JsValue> {
    let epochs = parse_dual_frequency_arc_epochs(epochs)?;
    let cfg: WideLaneFixedArcRequestInput = crate::decode::from_value(config)
        .map_err(|e| type_error(&format!("invalid wide-lane fixed RTK config: {e}")))?;
    let core_epochs: Vec<_> = epochs
        .iter()
        .map(DualFrequencyArcEpochInput::to_core)
        .collect();
    match solve_wide_lane_fixed_rtk_arc(&core_epochs, &cfg.to_core()?).map_err(engine_error)? {
        RtkWideLaneFixedArcSolution::Static(solution) => {
            serialize_to_js(&WideLaneFixedStaticArcSolutionObject::from(&solution))
        }
        RtkWideLaneFixedArcSolution::Sequential(solution) => {
            serialize_to_js(&WideLaneFixedSequentialArcSolutionObject::from(&solution))
        }
    }
}

/// Solve a sequential RTK baseline arc from raw rover+base epochs.
///
/// `epochs` is an array of `RtkArcEpoch` objects and `config` an `RtkArcConfig`
/// object (see the TypeScript types). Returns `{ references, epochs, finalState }`:
/// one reported baseline/ambiguity solution per input epoch, the per-system
/// reference satellites selected once for the whole arc, and the final carried
/// filter state. Delegates to `sidereon_core::rtk_filter::arc::solve_rtk_arc`.
/// Throws a `TypeError` for malformed input and an `Error` if the solve fails.
#[wasm_bindgen(js_name = solveRtkArc)]
pub fn solve_rtk_arc_js(epochs: JsValue, config: JsValue) -> Result<JsValue, JsValue> {
    let epochs = parse_arc_epochs(epochs)?;
    let cfg: ArcConfigInput = crate::decode::from_value(config)
        .map_err(|e| type_error(&format!("invalid RTK arc config: {e}")))?;

    let core_epochs: Vec<RtkArcEpoch> = epochs.iter().map(ArcEpochInput::to_core).collect();
    let solution = solve_rtk_arc(&core_epochs, &cfg.to_core()?).map_err(rtk_arc_error)?;

    serialize_to_js(&ArcSolutionObject::from(&solution))
}

/// Solve a static RTK arc with one batch float solution and one validated fixed
/// solution over the whole arc.
///
/// `epochs` is an array of `RtkArcEpoch` objects and `config` a
/// `RtkStaticArcConfig` object. Delegates to
/// `sidereon_core::rtk_filter::arc::solve_static_rtk_arc`.
#[wasm_bindgen(js_name = solveStaticRtkArc)]
pub fn solve_static_rtk_arc_js(epochs: JsValue, config: JsValue) -> Result<JsValue, JsValue> {
    let epochs = parse_arc_epochs(epochs)?;
    let cfg: StaticArcConfigInput = crate::decode::from_value(config)
        .map_err(|e| type_error(&format!("invalid static RTK arc config: {e}")))?;

    let core_epochs: Vec<RtkArcEpoch> = epochs.iter().map(ArcEpochInput::to_core).collect();
    let solution = solve_static_rtk_arc(&core_epochs, &cfg.to_core()?).map_err(engine_error)?;

    serialize_to_js(&StaticArcSolutionObject::from(&solution))
}

/// Fix Melbourne-Wubbena wide-lane ambiguities over a dual-frequency RTK arc.
///
/// `epochs` is an array of `RtkDualFrequencyArcEpoch` objects and `config` a
/// `RtkWideLaneArcConfig` object. Delegates to
/// `sidereon_core::rtk_filter::arc::fix_wide_lane_rtk_arc`.
#[wasm_bindgen(js_name = fixWideLaneRtkArc)]
pub fn fix_wide_lane_rtk_arc_js(epochs: JsValue, config: JsValue) -> Result<JsValue, JsValue> {
    let epochs = parse_dual_frequency_arc_epochs(epochs)?;
    let cfg: WideLaneArcConfigInput = crate::decode::from_value(config)
        .map_err(|e| type_error(&format!("invalid wide-lane RTK arc config: {e}")))?;

    let core_epochs: Vec<RtkDualFrequencyArcEpoch> = epochs
        .iter()
        .map(DualFrequencyArcEpochInput::to_core)
        .collect();
    let solution = fix_wide_lane_rtk_arc(&core_epochs, &cfg.to_core()?).map_err(engine_error)?;

    let output = serialize_to_js(&WideLaneArcSolutionObject::from(&solution))?;
    attach_exact_epoch_rows(
        output,
        solution
            .epochs
            .iter()
            .map(|epoch| (epoch.gap_epoch, epoch.prediction_epoch)),
        Some("gapEpoch"),
        Some("predictionEpoch"),
    )
}

/// Prepare ionosphere-free single-frequency RTK arc inputs from a
/// dual-frequency arc and fixed wide-lane ambiguities.
///
/// `epochs` is an array of `RtkDualFrequencyArcEpoch` objects, `wideLaneCycles`
/// is an id-keyed integer object, and `config` is an
/// `RtkIonosphereFreeArcConfig` object. Delegates to
/// `sidereon_core::rtk_filter::arc::prepare_ionosphere_free_rtk_arc`.
#[wasm_bindgen(js_name = prepareIonosphereFreeRtkArc)]
pub fn prepare_ionosphere_free_rtk_arc_js(
    epochs: JsValue,
    wide_lane_cycles: JsValue,
    config: JsValue,
) -> Result<JsValue, JsValue> {
    let epochs = parse_dual_frequency_arc_epochs(epochs)?;
    let wide_lane_cycles: BTreeMap<String, i64> = crate::decode::from_value(wide_lane_cycles)
        .map_err(|e| type_error(&format!("invalid RTK wide-lane cycles: {e}")))?;
    let cfg: IonosphereFreeArcConfigInput = crate::decode::from_value(config)
        .map_err(|e| type_error(&format!("invalid ionosphere-free RTK arc config: {e}")))?;

    let core_epochs: Vec<RtkDualFrequencyArcEpoch> = epochs
        .iter()
        .map(DualFrequencyArcEpochInput::to_core)
        .collect();
    let solution =
        prepare_ionosphere_free_rtk_arc(&core_epochs, &wide_lane_cycles, &cfg.to_core()?)
            .map_err(engine_error)?;

    let output = serialize_to_js(&IonosphereFreeArcSolutionObject::from(&solution))?;
    attach_exact_epoch_rows(
        output,
        solution
            .epochs
            .iter()
            .map(|epoch| (None, epoch.prediction_epoch)),
        None,
        Some("predictionEpoch"),
    )
}

#[cfg(test)]
mod drift_tests {
    //! The arc update defaults track the canonical core RTK constants rather than
    //! literals duplicated in this binding.
    use super::*;

    #[test]
    fn update_opts_defaults_track_core() {
        let d = UpdateOptsInput::default();
        assert_eq!(d.position_tol_m, defaults::POSITION_TOL_M);
        assert_eq!(d.ambiguity_tol_m, defaults::AMBIGUITY_TOL_M);
        assert_eq!(d.max_iterations, defaults::MAX_ITERATIONS);
        assert_eq!(d.ratio_threshold, defaults::RATIO_THRESHOLD);
    }
}
