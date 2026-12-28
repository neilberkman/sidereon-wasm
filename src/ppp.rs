//! Static multi-epoch PPP: float and integer-fixed solves.
//!
//! Marshals the structured ionosphere-free epoch records, initial state, and
//! solve config from idiomatic JS objects into the `sidereon-core` PPP input
//! types, then calls `sidereon::solve_ppp_float` / `sidereon::solve_ppp_fixed`
//! against a parsed SP3 product. No modeling lives here.

use std::collections::BTreeMap;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

use sidereon_core::astro::time::TimeScale;
use sidereon_core::atmosphere::troposphere::Met;
use sidereon_core::estimation::{
    EstimateError, EstimateInput, EstimateOutput, StrategyId, Technique,
};
use sidereon_core::observables::ObservableEphemerisSource;
use sidereon_core::positioning::EphemerisSource;
use sidereon_core::positioning::SurfaceMet;
use sidereon_core::ppp_corrections::CivilDateTime;
use sidereon_core::precise_positioning::{
    defaults::{
        AMBIGUITY_TOLERANCE_M, CLOCK_TOLERANCE_M, MAX_ITERATIONS, POSITION_TOLERANCE_M,
        RATIO_THRESHOLD, ZTD_TOLERANCE_M,
    },
    solve_ppp_auto_init_fixed, solve_ppp_auto_init_fixed_with_strategy, solve_ppp_auto_init_float,
    solve_ppp_auto_init_float_with_strategy, FixedAmbiguityOptions, FixedSolution,
    FixedSolveConfig, FloatEpoch, FloatObservation, FloatObservationSignals, FloatSolution,
    FloatSolveConfig, FloatSolveOptions, FloatState, FloatStatus, IntegerStatus,
    MeasurementWeights, PppAutoInitOptions, PppAutoInitStrategy, PppInitialGuess, RangeCorrections,
    TropoMapping, TroposphereOptions, VmfSiteSample, VmfSiteSeries,
};
use sidereon_core::ssr::{
    MissingCorrectionAction, SignalCode, SsrCorrectedEphemeris, SsrFallbackPolicy,
};
use sidereon_core::GnssSatelliteId;

use crate::ephemeris_source::{sized, EphemerisSource as JsEphemerisSource};
use crate::error::{engine_error, range_error, stated, type_error};
use crate::estimation_strategy::estimate;
use crate::label::{lower_camel_variant, Label};
use crate::marshal::mat3_flat;
use crate::ppp_range::PppRangeCorrections;
use crate::rinex_nav::BroadcastEphemeris;
use crate::ssr::SsrCorrectionSizeJs;
use crate::ssr::SsrCorrectionStore;

/// Maximum number of VMF site samples accepted by the core series.
#[wasm_bindgen(js_name = VMF_SITE_MAX_SAMPLES)]
pub fn vmf_site_max_samples() -> usize {
    sidereon_core::precise_positioning::VMF_SITE_MAX_SAMPLES
}

/// Half-width in days of the validity window for one VMF site sample.
#[wasm_bindgen(js_name = VMF_SITE_SINGLE_SAMPLE_CLAMP_DAYS)]
pub fn vmf_site_single_sample_clamp_days() -> f64 {
    sidereon_core::precise_positioning::VMF_SITE_SINGLE_SAMPLE_CLAMP_DAYS
}

// --- input objects ----------------------------------------------------------

/// Civil epoch timestamp for a PPP epoch.
#[derive(Deserialize)]
#[serde(rename(deserialize = "record"))]
struct CivilInput {
    year: i32,
    month: u8,
    day: u8,
    hour: u8,
    minute: u8,
    second: f64,
    #[serde(default, rename = "nequickGArithmetic")]
    _nequick_g_arithmetic: crate::ionosphere::MisplacedNequickGArithmetic,
}

impl CivilInput {
    fn to_core(&self) -> CivilDateTime {
        CivilDateTime {
            year: self.year,
            month: self.month,
            day: self.day,
            hour: self.hour,
            minute: self.minute,
            second: self.second,
        }
    }
}

/// One ionosphere-free code/phase observation in a PPP epoch.
#[derive(Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
struct ObservationInput {
    satellite_id: String,
    ambiguity_id: String,
    code_m: f64,
    phase_m: f64,
    #[serde(default)]
    freq1_hz: f64,
    #[serde(default)]
    freq2_hz: f64,
    #[serde(default)]
    glonass_channel: Option<i8>,
    /// The tracking codes of the two pseudoranges and two carrier phases, as
    /// RINEX 3.04 band-and-attribute codes (`"1C"`) or full observation codes
    /// (`"C1C"`). They identify the signals an SSR bias applies to; absent is
    /// an observation whose signals are not stated.
    #[serde(default)]
    signals: Option<ObservationSignalsInput>,
    #[serde(default, rename = "nequickGArithmetic")]
    _nequick_g_arithmetic: crate::ionosphere::MisplacedNequickGArithmetic,
}

#[derive(Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
struct ObservationSignalsInput {
    code1: String,
    code2: String,
    phase1: String,
    phase2: String,
    #[serde(default, rename = "nequickGArithmetic")]
    _nequick_g_arithmetic: crate::ionosphere::MisplacedNequickGArithmetic,
}

fn signal_code(text: &str, field: &str) -> Result<SignalCode, JsValue> {
    SignalCode::parse(text).ok_or_else(|| {
        type_error(&format!(
            "signals.{field} must be a RINEX 3 signal code such as \"1C\" or \"C1C\", got {text:?}"
        ))
    })
}

impl ObservationSignalsInput {
    fn to_core(&self) -> Result<FloatObservationSignals, JsValue> {
        Ok(FloatObservationSignals {
            code1: signal_code(&self.code1, "code1")?,
            code2: signal_code(&self.code2, "code2")?,
            phase1: signal_code(&self.phase1, "phase1")?,
            phase2: signal_code(&self.phase2, "phase2")?,
        })
    }
}

impl ObservationInput {
    fn to_core(&self) -> Result<FloatObservation, JsValue> {
        let sat = GnssSatelliteId::from_str(&self.satellite_id)
            .map_err(|_| type_error(&format!("invalid satellite token: {}", self.satellite_id)))?;
        Ok(FloatObservation {
            sat,
            satellite_id: self.satellite_id.clone(),
            ambiguity_id: self.ambiguity_id.clone(),
            code_m: self.code_m,
            phase_m: self.phase_m,
            freq1_hz: self.freq1_hz,
            freq2_hz: self.freq2_hz,
            glonass_channel: self.glonass_channel,
            signals: self
                .signals
                .as_ref()
                .map(ObservationSignalsInput::to_core)
                .transpose()?,
        })
    }
}

/// One static PPP epoch.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct EpochInput {
    civil: CivilInput,
    jd_whole: f64,
    jd_fraction: f64,
    t_rx_j2000_s: f64,
    observations: Vec<ObservationInput>,
    #[serde(default, rename = "nequickGArithmetic")]
    _nequick_g_arithmetic: crate::ionosphere::MisplacedNequickGArithmetic,
}

impl EpochInput {
    /// The epoch for a solve over a source whose receive times count in
    /// `receive_scale`. `name` is that of the epoch in an error.
    pub(crate) fn to_core(
        &self,
        name: &str,
        receive_scale: Option<TimeScale>,
    ) -> Result<FloatEpoch, JsValue> {
        let observations = self
            .observations
            .iter()
            .map(ObservationInput::to_core)
            .collect::<Result<Vec<_>, JsValue>>()?;
        let epoch = self.civil.to_core();
        crate::spp::check_ppp_civil(
            epoch,
            &format!("{name}.civil"),
            self.t_rx_j2000_s,
            receive_scale,
        )?;
        Ok(FloatEpoch {
            epoch,
            jd_whole: self.jd_whole,
            jd_fraction: self.jd_fraction,
            t_rx_j2000_s: self.t_rx_j2000_s,
            observations,
        })
    }
}

fn epochs_to_core(
    epochs: &[EpochInput],
    receive_scale: Option<TimeScale>,
) -> Result<Vec<FloatEpoch>, JsValue> {
    epochs
        .iter()
        .enumerate()
        .map(|(index, epoch)| epoch.to_core(&format!("epochs[{index}]"), receive_scale))
        .collect()
}

pub(crate) fn epochs_from_js(
    value: JsValue,
    receive_scale: Option<TimeScale>,
) -> Result<Vec<FloatEpoch>, JsValue> {
    let epochs: Vec<EpochInput> = crate::decode::from_value(value)
        .map_err(|error| type_error(&format!("invalid PPP epochs: {error}")))?;
    epochs_to_core(&epochs, receive_scale)
}

pub(crate) fn epoch_from_js(
    value: JsValue,
    receive_scale: Option<TimeScale>,
) -> Result<FloatEpoch, JsValue> {
    let epoch: EpochInput = crate::decode::from_value(value)
        .map_err(|error| type_error(&format!("invalid PPP epoch: {error}")))?;
    epoch.to_core("epoch", receive_scale)
}

/// Initial PPP state.
#[derive(Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
pub(crate) struct StateInput {
    #[serde(deserialize_with = "crate::exact::vec3")]
    position_m: [f64; 3],
    clocks_m: Vec<f64>,
    ambiguities_m: BTreeMap<String, f64>,
    #[serde(default)]
    ztd_m: f64,
    #[serde(default)]
    tropo_gradient_north_m: f64,
    #[serde(default)]
    tropo_gradient_east_m: f64,
    #[serde(default)]
    residual_ionosphere_m: BTreeMap<String, f64>,
    #[serde(default, rename = "nequickGArithmetic")]
    _nequick_g_arithmetic: crate::ionosphere::MisplacedNequickGArithmetic,
}

impl StateInput {
    pub(crate) fn to_core(&self) -> FloatState {
        FloatState {
            position_m: self.position_m,
            clocks_m: self.clocks_m.clone(),
            ambiguities_m: self.ambiguities_m.clone(),
            ztd_m: self.ztd_m,
            tropo_gradient_north_m: self.tropo_gradient_north_m,
            tropo_gradient_east_m: self.tropo_gradient_east_m,
            residual_ionosphere_m: self.residual_ionosphere_m.clone(),
        }
    }
}

/// The noise of the code and phase rows of a PPP solve, for each either as a standard
/// deviation in metres or as its inverse. The one left out is that of the engine.
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct WeightsInput {
    code_sigma_m: Option<f64>,
    phase_sigma_m: Option<f64>,
    code_weight: Option<f64>,
    phase_weight: Option<f64>,
    elevation_weighting: Option<bool>,
    #[serde(default, rename = "nequickGArithmetic")]
    _nequick_g_arithmetic: crate::ionosphere::MisplacedNequickGArithmetic,
}

impl WeightsInput {
    pub(crate) fn to_core(&self) -> Result<MeasurementWeights, JsValue> {
        let mut weights = sidereon_core::precise_positioning::KinematicConfig::default().weights;
        for (kind, sigma_m, weight) in [
            ("code", self.code_sigma_m, self.code_weight),
            ("phase", self.phase_sigma_m, self.phase_weight),
        ] {
            if sigma_m.is_some() && weight.is_some() {
                return Err(type_error(&format!(
                    "weights has both {kind}SigmaM and {kind}Weight; state one of them"
                )));
            }
        }
        // A weight of 1 stands in for the noise that has no sigma.
        let of_sigmas = MeasurementWeights::from_sigmas(
            self.code_sigma_m.unwrap_or(1.0),
            self.phase_sigma_m.unwrap_or(1.0),
            false,
        )
        .map_err(|_| {
            range_error("weights.codeSigmaM and weights.phaseSigmaM must be finite and positive")
        })?;
        if self.code_sigma_m.is_some() {
            weights.code = of_sigmas.code;
        }
        if self.phase_sigma_m.is_some() {
            weights.phase = of_sigmas.phase;
        }
        weights.code = self.code_weight.unwrap_or(weights.code);
        weights.phase = self.phase_weight.unwrap_or(weights.phase);
        weights.elevation_weighting = self
            .elevation_weighting
            .unwrap_or(weights.elevation_weighting);
        Ok(weights)
    }
}

/// One VMF1 site-wise `a`-coefficient sample: `{ mjd, ah, aw }`.
///
/// The VMF data products tabulate the hydrostatic (`ah`) and wet (`aw`)
/// coefficients at the 00/06/12/18 UT nodes; supply the samples bracketing the
/// arc and the engine interpolates to each epoch.
#[derive(Deserialize)]
#[serde(rename(deserialize = "record"))]
struct VmfSampleInput {
    mjd: f64,
    ah: f64,
    aw: f64,
    #[serde(default, rename = "nequickGArithmetic")]
    _nequick_g_arithmetic: crate::ionosphere::MisplacedNequickGArithmetic,
}

impl VmfSampleInput {
    fn to_core(&self) -> VmfSiteSample {
        VmfSiteSample {
            mjd: self.mjd,
            ah: self.ah,
            aw: self.aw,
        }
    }
}

/// An engine error about the weather, with the fields as this package names them.
fn weather_error(error: impl core::fmt::Display) -> JsValue {
    crate::error::range_error(&in_js_names(
        error,
        &[
            ("pressure_hpa", "tropo.pressureHpa"),
            ("temperature_k", "tropo.temperatureK"),
            ("relative_humidity", "tropo.relativeHumidity"),
        ],
    ))
}

/// An error of a fixed solve, with the residual ionosphere as this package names it.
fn fixed_solve_error(error: impl core::fmt::Display) -> JsValue {
    engine_error(in_js_names(
        error,
        &[
            ("estimate_residual_ionosphere", "estimateResidualIonosphere"),
            (
                "ppp float_solution residual_ionosphere_m",
                "floatSolution.residualIonosphereM",
            ),
        ],
    ))
}

/// The text of `error` with each engine name replaced by the one of this package.
fn in_js_names(error: impl core::fmt::Display, names: &[(&str, &str)]) -> String {
    names.iter().fold(error.to_string(), |text, (engine, js)| {
        text.replace(engine, js)
    })
}

/// PPP troposphere controls.
///
/// When `vmf1` carries one or more samples the zenith delays are mapped with the
/// Vienna Mapping Function 1 (the site-wise `a`-coefficient series), otherwise
/// the climatological Niell (1996) mapping is used (no external data).
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct TroposphereInput {
    enabled: Option<bool>,
    estimate_ztd: bool,
    estimate_tropo_gradients: bool,
    pressure_hpa: Option<f64>,
    temperature_k: Option<f64>,
    relative_humidity: Option<f64>,
    vmf1: Vec<VmfSampleInput>,
    #[serde(default, rename = "nequickGArithmetic")]
    _nequick_g_arithmetic: crate::ionosphere::MisplacedNequickGArithmetic,
}

impl TroposphereInput {
    /// The stated weather. A part of it without the rest is refused.
    fn weather(&self) -> Result<Option<SurfaceMet>, JsValue> {
        let fields = [
            ("pressureHpa", self.pressure_hpa),
            ("temperatureK", self.temperature_k),
            ("relativeHumidity", self.relative_humidity),
        ];
        if let [(_, Some(pressure_hpa)), (_, Some(temperature_k)), (_, Some(relative_humidity))] =
            fields
        {
            return Ok(Some(SurfaceMet {
                pressure_hpa,
                temperature_k,
                relative_humidity,
            }));
        }
        let missing = fields.iter().find(|(_, value)| value.is_none());
        match (missing, fields.iter().find(|(_, value)| value.is_some())) {
            (Some((missing, _)), Some((given, _))) => Err(type_error(&format!(
                "tropo.{given} without tropo.{missing}: state all three weather values or none"
            ))),
            _ => Ok(None),
        }
    }

    pub(crate) fn to_core(&self) -> Result<TroposphereOptions, JsValue> {
        if self.enabled == Some(true) {
            let met = match self.weather()? {
                Some(met) => {
                    let met = crate::spp::surface_met("tropo", Some(met), self.enabled)?;
                    Met::new(met.pressure_hpa, met.temperature_k, met.relative_humidity)
                        .map_err(weather_error)?
                }
                None => Met::UNSTATED,
            };
            let mapping = if self.vmf1.is_empty() {
                TropoMapping::Niell
            } else {
                let samples: Vec<VmfSiteSample> =
                    self.vmf1.iter().map(VmfSampleInput::to_core).collect();
                TropoMapping::Vmf1(VmfSiteSeries::new(&samples).map_err(engine_error)?)
            };
            let opts = TroposphereOptions::new(met)
                .with_enabled(true)
                .with_estimate_ztd(self.estimate_ztd)
                .with_estimate_tropo_gradients(self.estimate_tropo_gradients)
                .with_mapping(mapping);
            Ok(opts)
        } else {
            let defaults = Self::default();
            crate::error::reject_unused(
                "tropo.enabled false",
                &[
                    stated(
                        "tropo.estimateZtd",
                        Some(self.estimate_ztd),
                        &[defaults.estimate_ztd],
                    ),
                    stated(
                        "tropo.estimateTropoGradients",
                        Some(self.estimate_tropo_gradients),
                        &[defaults.estimate_tropo_gradients],
                    ),
                ],
            )?;
            crate::error::reject_correction_data(
                "tropo.enabled",
                self.enabled,
                false,
                &[
                    stated("tropo.pressureHpa", self.pressure_hpa, &[]),
                    stated("tropo.temperatureK", self.temperature_k, &[]),
                    stated("tropo.relativeHumidity", self.relative_humidity, &[]),
                    stated("tropo.vmf1", Some(self.vmf1.is_empty()), &[true]),
                ],
            )?;
            self.weather()?;
            Ok(TroposphereOptions::disabled())
        }
    }
}

/// Iteration and convergence controls for PPP.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct OptionsInput {
    max_iterations: usize,
    position_tolerance_m: f64,
    clock_tolerance_m: f64,
    ambiguity_tolerance_m: f64,
    ztd_tolerance_m: f64,
    #[serde(default, rename = "nequickGArithmetic")]
    _nequick_g_arithmetic: crate::ionosphere::MisplacedNequickGArithmetic,
}

impl Default for OptionsInput {
    fn default() -> Self {
        Self {
            max_iterations: MAX_ITERATIONS,
            position_tolerance_m: POSITION_TOLERANCE_M,
            clock_tolerance_m: CLOCK_TOLERANCE_M,
            ambiguity_tolerance_m: AMBIGUITY_TOLERANCE_M,
            ztd_tolerance_m: ZTD_TOLERANCE_M,
            _nequick_g_arithmetic: Default::default(),
        }
    }
}

impl OptionsInput {
    fn to_core(&self) -> FloatSolveOptions {
        let mut options = FloatSolveOptions::default();
        options.max_iterations = self.max_iterations;
        options.position_tolerance_m = self.position_tolerance_m;
        options.clock_tolerance_m = self.clock_tolerance_m;
        options.ambiguity_tolerance_m = self.ambiguity_tolerance_m;
        options.ztd_tolerance_m = self.ztd_tolerance_m;
        options
    }
}

/// Complete typed configuration for a PPP float solve.
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct FloatConfigInput {
    weights: WeightsInput,
    tropo: TroposphereInput,
    options: OptionsInput,
    elevation_cutoff_deg: Option<f64>,
    residual_screen: bool,
    estimate_residual_ionosphere: bool,
    #[serde(default, rename = "nequickGArithmetic")]
    _nequick_g_arithmetic: crate::ionosphere::MisplacedNequickGArithmetic,
}

impl FloatConfigInput {
    pub(crate) fn to_core(&self) -> Result<FloatSolveConfig, JsValue> {
        self.to_core_with_corrections(RangeCorrections::disabled())
    }

    fn to_core_with_corrections(
        &self,
        corrections: RangeCorrections,
    ) -> Result<FloatSolveConfig, JsValue> {
        Ok(FloatSolveConfig::new(
            self.weights.to_core()?,
            self.tropo.to_core()?,
            corrections,
            self.options.to_core(),
            self.elevation_cutoff_deg,
            self.residual_screen,
            self.estimate_residual_ionosphere,
        ))
    }
}

/// Integer ambiguity controls for PPP fixed solving.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FixedAmbiguityInput {
    wavelengths_m: BTreeMap<String, f64>,
    offsets_m: BTreeMap<String, f64>,
    #[serde(default = "default_ratio_threshold")]
    ratio_threshold: f64,
    #[serde(default, rename = "nequickGArithmetic")]
    _nequick_g_arithmetic: crate::ionosphere::MisplacedNequickGArithmetic,
}

fn default_ratio_threshold() -> f64 {
    RATIO_THRESHOLD
}

impl FixedAmbiguityInput {
    fn to_core(&self) -> FixedAmbiguityOptions {
        let mut options = FixedAmbiguityOptions::new(self.ratio_threshold);
        options.wavelengths_m = self.wavelengths_m.clone();
        options.offsets_m = self.offsets_m.clone();
        options
    }
}

/// Complete typed configuration for a PPP fixed solve.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FixedConfigInput {
    ambiguity: FixedAmbiguityInput,
    #[serde(default)]
    weights: WeightsInput,
    #[serde(default)]
    tropo: TroposphereInput,
    #[serde(default)]
    options: OptionsInput,
    #[serde(default)]
    elevation_cutoff_deg: Option<f64>,
    #[serde(default)]
    estimate_residual_ionosphere: bool,
    #[serde(default, rename = "nequickGArithmetic")]
    _nequick_g_arithmetic: crate::ionosphere::MisplacedNequickGArithmetic,
}

impl FixedConfigInput {
    fn to_core(&self) -> Result<FixedSolveConfig, JsValue> {
        self.to_core_with_corrections(RangeCorrections::disabled())
    }

    fn to_core_with_corrections(
        &self,
        corrections: RangeCorrections,
    ) -> Result<FixedSolveConfig, JsValue> {
        Ok(FixedSolveConfig::new(
            self.weights.to_core()?,
            self.tropo.to_core()?,
            corrections,
            self.options.to_core(),
            self.elevation_cutoff_deg,
            self.ambiguity.to_core(),
            self.estimate_residual_ionosphere,
        ))
    }
}

// --- auto-init driver options -----------------------------------------------

/// Explicit static-position/clock seed that bypasses the SPP auto-init stages.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct InitialGuessInput {
    #[serde(deserialize_with = "crate::exact::vec3")]
    position_m: [f64; 3],
    clock_m: f64,
    #[serde(default, rename = "nequickGArithmetic")]
    _nequick_g_arithmetic: crate::ionosphere::MisplacedNequickGArithmetic,
}

impl InitialGuessInput {
    fn to_core(&self) -> PppInitialGuess {
        PppInitialGuess {
            position_m: self.position_m,
            clock_m: self.clock_m,
        }
    }
}

/// SPP surface meteorology for the auto-init seed troposphere.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SppMetInput {
    pressure_hpa: f64,
    temperature_k: f64,
    relative_humidity: f64,
    #[serde(default, rename = "nequickGArithmetic")]
    _nequick_g_arithmetic: crate::ionosphere::MisplacedNequickGArithmetic,
}

impl SppMetInput {
    fn to_core(&self) -> SurfaceMet {
        SurfaceMet {
            pressure_hpa: self.pressure_hpa,
            temperature_k: self.temperature_k,
            relative_humidity: self.relative_humidity,
        }
    }
}

/// Auto-initialization policy for the raw-epochs PPP driver. Every field is
/// optional: omit `initialGuess` to run the per-epoch SPP seed, whose
/// cold-start guess is all-zero by default. The seed corrects the troposphere
/// as the PPP solve does unless `sppTroposphere` is stated.
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct AutoInitOptionsInput {
    initial_guess: Option<InitialGuessInput>,
    spp_initial_guess: [f64; 4],
    spp_troposphere: Option<bool>,
    spp_met: Option<SppMetInput>,
    spp_policy: Option<crate::spp::SolvePolicyInput>,
    #[serde(default, rename = "nequickGArithmetic")]
    _nequick_g_arithmetic: crate::ionosphere::MisplacedNequickGArithmetic,
}

impl AutoInitOptionsInput {
    fn to_core(&self) -> Result<PppAutoInitOptions, JsValue> {
        let defaults = PppAutoInitOptions::default();
        let spp_policy = self
            .spp_policy
            .as_ref()
            .map(crate::spp::SolvePolicyInput::to_core)
            .transpose()?
            .unwrap_or(defaults.spp_policy);
        if self.initial_guess.is_some() {
            crate::error::reject_unused(
                "initialGuess, which replaces the SPP start",
                &[
                    stated(
                        "sppInitialGuess",
                        Some(self.spp_initial_guess),
                        &[defaults.spp_initial_guess],
                    ),
                    stated("sppTroposphere", self.spp_troposphere, &[false]),
                    stated("sppPolicy", Some(spp_policy), &[defaults.spp_policy]),
                ],
            )?;
        }
        let spp_met = self
            .spp_met
            .as_ref()
            .map(|met| crate::spp::surface_met("sppMet", Some(met.to_core()), self.spp_troposphere))
            .transpose()?;
        crate::error::reject_correction_data(
            "sppTroposphere",
            self.spp_troposphere,
            self.spp_troposphere.unwrap_or(defaults.spp_troposphere),
            &[stated("sppMet", spp_met, &[defaults.spp_met])],
        )?;
        let mut options = defaults
            .with_initial_guess(self.initial_guess.as_ref().map(InitialGuessInput::to_core))
            .with_spp_initial_guess(self.spp_initial_guess)
            .with_spp_policy(spp_policy);
        if let Some(troposphere) = self.spp_troposphere {
            // A stated choice holds whatever the PPP solve does. Without weather of
            // its own the start takes the standard atmosphere.
            options = options
                .with_spp_troposphere(troposphere)
                .with_follow_ppp_troposphere(false);
        }
        if let Some(met) = spp_met {
            options = options.with_spp_met(met);
        }
        Ok(options)
    }
}

fn auto_init_options(options: JsValue) -> Result<PppAutoInitOptions, JsValue> {
    let input: AutoInitOptionsInput = if options.is_undefined() || options.is_null() {
        AutoInitOptionsInput::default()
    } else {
        crate::decode::from_value(options)
            .map_err(|e| type_error(&format!("invalid PPP auto-init options: {e}")))?
    };
    input.to_core()
}

fn auto_init_strategy(strategy: &str) -> Result<PppAutoInitStrategy, JsValue> {
    match strategy {
        "reference" => Ok(PppAutoInitStrategy::Reference),
        "canonical" => Ok(PppAutoInitStrategy::Canonical),
        other => Err(type_error(&format!(
            "strategy must be \"reference\" or \"canonical\", got {other:?}"
        ))),
    }
}

/// Return the core default PPP auto-initialization strategy label.
#[wasm_bindgen(js_name = defaultPppAutoInitStrategy)]
pub fn default_ppp_auto_init_strategy() -> String {
    match PppAutoInitStrategy::default() {
        PppAutoInitStrategy::Reference => "reference",
        PppAutoInitStrategy::Canonical => "canonical",
    }
    .to_string()
}

// --- solve entry points -----------------------------------------------------

/// Solve a static multi-epoch float PPP arc from raw epochs, auto-initializing
/// The satellites of each epoch whose state `source` extrapolates in a PPP solve
/// of `epochs`: the receive and the transmission epoch both lie outside the
/// records of the satellite in the precise product, by up to 900 s. Their orbit
/// error can reach decimetres. Returns one array of satellite tokens per epoch.
#[wasm_bindgen(js_name = pppExtrapolatedSats, unchecked_return_type = "string[][]")]
pub fn ppp_extrapolated_sats(
    source: &JsEphemerisSource,
    #[wasm_bindgen(unchecked_param_type = "PppEpoch[]")] epochs: JsValue,
) -> Result<JsValue, JsValue> {
    let epochs: Vec<EpochInput> = crate::decode::from_value(epochs)
        .map_err(|e| type_error(&format!("invalid PPP epochs: {e}")))?;
    let receive_scale = source.time_scale();
    let epochs = epochs_to_core(&epochs, receive_scale)?;
    let sats = source.with(|s| {
        Ok(sidereon_core::precise_positioning::extrapolated_sats(
            s, &epochs,
        ))
    })?;
    let tokens: Vec<Vec<String>> = sats
        .iter()
        .map(|epoch| crate::spp::sat_tokens(epoch))
        .collect();
    serde_wasm_bindgen::to_value(&tokens).map_err(|error| engine_error(error.to_string()))
}

/// Solve a static multi-epoch float PPP arc from raw epochs: SPP auto-init
/// seed, then float PPP solve.
///
/// Accepts any exposed ephemeris source (`Sp3`, `BroadcastEphemeris`,
/// `PreciseEphemerisInterpolant`, `PreciseInterpolantArtifact`,
/// `PreciseEphemerisSampleSource`, `SsrCorrectedEphemeris`,
/// `SbasCorrectedEphemeris`, `Sp3Selection`, or `EphemerisSource`). Supply
/// optional `PppRangeCorrections` either on `config.rangeCorrections` or as the
/// trailing argument.
#[wasm_bindgen(js_name = solvePppAutoInitFloat)]
pub fn solve_ppp_auto_init_float_js(
    source: &JsEphemerisSource,
    epochs: JsValue,
    options: JsValue,
    config: JsValue,
    range_corrections: Option<PppRangeCorrections>,
) -> Result<PppFloatSolution, JsValue> {
    let epochs: Vec<EpochInput> = crate::decode::from_value(epochs)
        .map_err(|e| type_error(&format!("invalid PPP epochs: {e}")))?;
    let cfg: FloatConfigInput = crate::decode::from_value(config)
        .map_err(|e| type_error(&format!("invalid PPP float config: {e}")))?;

    let receive_scale = source.time_scale();
    let epochs = epochs_to_core(&epochs, receive_scale)?;
    let opts = auto_init_options(options)?;
    let corrections = range_corrections
        .map(|c| c.inner)
        .unwrap_or_else(RangeCorrections::disabled);
    let float_cfg = cfg.to_core_with_corrections(corrections)?;
    let inner = source.with(|s| {
        solve_ppp_auto_init_float(&sized(s), &epochs, opts, float_cfg).map_err(engine_error)
    })?;

    Ok(PppFloatSolution { inner })
}

/// Solve auto-initialized float PPP with an explicit engine strategy.
///
/// `strategy` is `"reference"` (the default path used by
/// [`solvePppAutoInitFloat`]) or `"canonical"`. Accepts any exposed ephemeris
/// source and optional `PppRangeCorrections` on `config.rangeCorrections`.
#[wasm_bindgen(js_name = solvePppAutoInitFloatWithStrategy)]
pub fn solve_ppp_auto_init_float_with_strategy_js(
    source: &JsEphemerisSource,
    epochs: JsValue,
    options: JsValue,
    config: JsValue,
    #[wasm_bindgen(unchecked_param_type = "PppAutoInitStrategy")] strategy: String,
    range_corrections: Option<PppRangeCorrections>,
) -> Result<PppFloatSolution, JsValue> {
    let epochs: Vec<EpochInput> = crate::decode::from_value(epochs)
        .map_err(|e| type_error(&format!("invalid PPP epochs: {e}")))?;
    let cfg: FloatConfigInput = crate::decode::from_value(config)
        .map_err(|e| type_error(&format!("invalid PPP float config: {e}")))?;
    let receive_scale = source.time_scale();
    let epochs = epochs_to_core(&epochs, receive_scale)?;
    let opts = auto_init_options(options)?;
    let corrections = range_corrections
        .map(|c| c.inner)
        .unwrap_or_else(RangeCorrections::disabled);
    let float_cfg = cfg.to_core_with_corrections(corrections)?;
    let strategy = auto_init_strategy(&strategy)?;
    let inner = source.with(|s| {
        solve_ppp_auto_init_float_with_strategy(&sized(s), &epochs, opts, float_cfg, strategy)
            .map_err(engine_error)
    })?;
    Ok(PppFloatSolution { inner })
}

/// Solve a static integer-fixed PPP arc from raw epochs: SPP auto-init seed, the
/// float solve, then the LAMBDA integer fix and ambiguity-conditioned re-solve.
///
/// Accepts any exposed ephemeris source and optional `PppRangeCorrections` on
/// `floatConfig.rangeCorrections` and `fixedConfig.rangeCorrections`.
#[wasm_bindgen(js_name = solvePppAutoInitFixed)]
pub fn solve_ppp_auto_init_fixed_js(
    source: &JsEphemerisSource,
    epochs: JsValue,
    options: JsValue,
    float_config: JsValue,
    fixed_config: JsValue,
    float_corrections: Option<PppRangeCorrections>,
    fixed_corrections: Option<PppRangeCorrections>,
) -> Result<PppFixedSolution, JsValue> {
    let epochs: Vec<EpochInput> = crate::decode::from_value(epochs)
        .map_err(|e| type_error(&format!("invalid PPP epochs: {e}")))?;
    let float_cfg: FloatConfigInput = crate::decode::from_value(float_config)
        .map_err(|e| type_error(&format!("invalid PPP float config: {e}")))?;
    let fixed_cfg: FixedConfigInput = crate::decode::from_value(fixed_config)
        .map_err(|e| type_error(&format!("invalid PPP fixed config: {e}")))?;

    let receive_scale = source.time_scale();
    let epochs = epochs_to_core(&epochs, receive_scale)?;
    let opts = auto_init_options(options)?;
    let float_core = float_cfg.to_core_with_corrections(
        float_corrections
            .map(|c| c.inner)
            .unwrap_or_else(RangeCorrections::disabled),
    )?;
    let fixed_core = fixed_cfg.to_core_with_corrections(
        fixed_corrections
            .map(|c| c.inner)
            .unwrap_or_else(RangeCorrections::disabled),
    )?;
    let inner = source.with(|s| {
        solve_ppp_auto_init_fixed(&sized(s), &epochs, opts, float_core, fixed_core)
            .map_err(fixed_solve_error)
    })?;

    Ok(PppFixedSolution { inner })
}

/// Solve auto-initialized integer-fixed PPP with an explicit engine strategy.
///
/// Accepts any exposed ephemeris source and optional `PppRangeCorrections` on
/// `floatConfig.rangeCorrections` and `fixedConfig.rangeCorrections`.
#[allow(clippy::too_many_arguments)]
#[wasm_bindgen(js_name = solvePppAutoInitFixedWithStrategy)]
pub fn solve_ppp_auto_init_fixed_with_strategy_js(
    source: &JsEphemerisSource,
    epochs: JsValue,
    options: JsValue,
    float_config: JsValue,
    fixed_config: JsValue,
    #[wasm_bindgen(unchecked_param_type = "PppAutoInitStrategy")] strategy: String,
    float_corrections: Option<PppRangeCorrections>,
    fixed_corrections: Option<PppRangeCorrections>,
) -> Result<PppFixedSolution, JsValue> {
    let epochs: Vec<EpochInput> = crate::decode::from_value(epochs)
        .map_err(|e| type_error(&format!("invalid PPP epochs: {e}")))?;
    let float_cfg: FloatConfigInput = crate::decode::from_value(float_config)
        .map_err(|e| type_error(&format!("invalid PPP float config: {e}")))?;
    let fixed_cfg: FixedConfigInput = crate::decode::from_value(fixed_config)
        .map_err(|e| type_error(&format!("invalid PPP fixed config: {e}")))?;
    let receive_scale = source.time_scale();
    let epochs = epochs_to_core(&epochs, receive_scale)?;
    let opts = auto_init_options(options)?;
    let float_core = float_cfg.to_core_with_corrections(
        float_corrections
            .map(|c| c.inner)
            .unwrap_or_else(RangeCorrections::disabled),
    )?;
    let fixed_core = fixed_cfg.to_core_with_corrections(
        fixed_corrections
            .map(|c| c.inner)
            .unwrap_or_else(RangeCorrections::disabled),
    )?;
    let strategy = auto_init_strategy(&strategy)?;
    let inner = source.with(|s| {
        solve_ppp_auto_init_fixed_with_strategy(
            &sized(s),
            &epochs,
            opts,
            float_core,
            fixed_core,
            strategy,
        )
        .map_err(fixed_solve_error)
    })?;
    Ok(PppFixedSolution { inner })
}

/// Solve a static multi-epoch float PPP arc against an SP3 product.
///
/// `epochs`, `initialState`, and `config` are plain objects; see the
/// `PppEpoch`, `PppFloatState`, and `PppFloatConfig` TypeScript types. Throws a
/// `TypeError` for malformed input and an `Error` if the solve fails.
///
/// `strategy` solves in another operation order, see [`describeEstimationStrategy`].
#[wasm_bindgen(js_name = solvePppFloat)]
pub fn solve_ppp_float(
    source: &JsEphemerisSource,
    #[wasm_bindgen(unchecked_param_type = "readonly PppEpoch[]")] epochs: JsValue,
    #[wasm_bindgen(unchecked_param_type = "PppFloatState")] initial_state: JsValue,
    #[wasm_bindgen(unchecked_param_type = "PppFloatConfig")] config: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "EstimationStrategy | null")] strategy: Option<
        String,
    >,
) -> Result<PppFloatSolution, JsValue> {
    float_solve(source, epochs, initial_state, config, None, strategy)
}

/// Solve float PPP with an owned range-correction selection.
#[wasm_bindgen(js_name = solvePppFloatWithCorrections)]
pub fn solve_ppp_float_with_corrections(
    source: &JsEphemerisSource,
    #[wasm_bindgen(unchecked_param_type = "readonly PppEpoch[]")] epochs: JsValue,
    #[wasm_bindgen(unchecked_param_type = "PppFloatState")] initial_state: JsValue,
    #[wasm_bindgen(unchecked_param_type = "PppFloatConfig")] config: JsValue,
    corrections: &PppRangeCorrections,
    #[wasm_bindgen(unchecked_optional_param_type = "EstimationStrategy | null")] strategy: Option<
        String,
    >,
) -> Result<PppFloatSolution, JsValue> {
    float_solve(
        source,
        epochs,
        initial_state,
        config,
        Some(corrections),
        strategy,
    )
}

fn float_solve(
    source: &JsEphemerisSource,
    epochs: JsValue,
    initial_state: JsValue,
    config: JsValue,
    corrections: Option<&PppRangeCorrections>,
    strategy: Option<String>,
) -> Result<PppFloatSolution, JsValue> {
    let strategy = crate::estimation_strategy::stated(Technique::Ppp, strategy)?
        .unwrap_or(StrategyId::ppp_reference());
    let epochs = epochs_from_js(epochs, source.time_scale())?;
    let state: StateInput = crate::decode::from_value(initial_state)
        .map_err(|error| type_error(&format!("invalid PPP initial state: {error}")))?;
    let config: FloatConfigInput = crate::decode::from_value(config)
        .map_err(|error| type_error(&format!("invalid PPP float config: {error}")))?;
    let config = match corrections {
        Some(corrections) => config.to_core_with_corrections(corrections.inner.clone())?,
        None => config.to_core()?,
    };
    source.with_observable(|source| {
        match estimate(
            EstimateInput::PppFloat {
                source,
                epochs: &epochs,
                initial_state: state.to_core(),
                config,
            },
            strategy,
        ) {
            Ok(EstimateOutput::PppFloat(solution)) => Ok(PppFloatSolution { inner: *solution }),
            Err(EstimateError::PppFloat(error)) => {
                Err(engine_error(sidereon::Error::PppFloat(error)))
            }
            Ok(_) => Err(engine_error("the strategy gave another solution")),
            Err(error) => Err(engine_error(format!("{error:?}"))),
        }
    })
}

/// Solve one float PPP epoch with one receiver clock and one ambiguity per row.
///
/// This delegates to the core single-epoch operation. `initialState.clocksM`
/// must contain exactly one clock.
#[wasm_bindgen(js_name = solvePppFloatEpoch)]
pub fn solve_ppp_float_epoch(
    source: &JsEphemerisSource,
    #[wasm_bindgen(unchecked_param_type = "PppEpoch")] epoch: JsValue,
    #[wasm_bindgen(unchecked_param_type = "PppFloatState")] initial_state: JsValue,
    #[wasm_bindgen(unchecked_param_type = "PppFloatConfig")] config: JsValue,
) -> Result<PppFloatSolution, JsValue> {
    let epoch: EpochInput = crate::decode::from_value(epoch)
        .map_err(|e| type_error(&format!("invalid PPP epoch: {e}")))?;
    let state: StateInput = crate::decode::from_value(initial_state)
        .map_err(|e| type_error(&format!("invalid PPP initial state: {e}")))?;
    let cfg: FloatConfigInput = crate::decode::from_value(config)
        .map_err(|e| type_error(&format!("invalid PPP float config: {e}")))?;
    let epoch = epoch.to_core("epoch", source.time_scale())?;
    let config = cfg.to_core()?;
    source.with_observable(|source| {
        sidereon_core::precise_positioning::solve_float_epoch(
            source,
            epoch,
            state.to_core(),
            config,
        )
        .map(|inner| PppFloatSolution { inner })
        .map_err(engine_error)
    })
}

#[allow(clippy::too_many_arguments)]
#[wasm_bindgen(js_name = solvePppFloatWithSsr)]
pub fn solve_ppp_float_with_ssr(
    broadcast: &BroadcastEphemeris,
    store: &SsrCorrectionStore,
    #[wasm_bindgen(unchecked_param_type = "readonly PppEpoch[]")] epochs: JsValue,
    #[wasm_bindgen(unchecked_param_type = "PppFloatState")] initial_state: JsValue,
    #[wasm_bindgen(unchecked_param_type = "PppFloatConfig")] config: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "boolean | null")] fallback_to_broadcast: Option<
        bool,
    >,
    #[wasm_bindgen(unchecked_optional_param_type = "number | null")]
    allow_regional_provider: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "string | null")] validity: Option<String>,
) -> Result<PppFloatSolution, JsValue> {
    let allow_regional_provider =
        crate::ssr::optional_regional_provider(allow_regional_provider, "allowRegionalProvider")?;
    let epochs: Vec<EpochInput> = crate::decode::from_value(epochs)
        .map_err(|error| type_error(&format!("invalid PPP epochs: {error}")))?;
    let state: StateInput = crate::decode::from_value(initial_state)
        .map_err(|error| type_error(&format!("invalid PPP initial state: {error}")))?;
    let config: FloatConfigInput = crate::decode::from_value(config)
        .map_err(|error| type_error(&format!("invalid PPP float config: {error}")))?;
    let validity = crate::error::ut1_validity(validity)?;
    let fallback = SsrFallbackPolicy {
        on_missing_correction: if fallback_to_broadcast.unwrap_or(false) {
            MissingCorrectionAction::FallBackToBroadcast
        } else {
            MissingCorrectionAction::Decline
        },
        ..Default::default()
    };
    let mut source = SsrCorrectedEphemeris::new(&broadcast.inner, store.core())
        .with_fallback(fallback)
        .with_validity(validity)
        .with_correction_size_policy(store.correction_size_policy().into());
    if let Some(provider) = allow_regional_provider {
        source = source.allow_regional_provider(provider);
    }
    let epochs = epochs_to_core(&epochs, broadcast.inner.query_time_scale())?;
    let result = sidereon::solve_ppp_float(
        &source as &dyn ObservableEphemerisSource,
        &epochs,
        state.to_core(),
        config.to_core()?,
    );
    store.record_oversized(source.oversized_corrections());
    let inner = result.map_err(|error| match error {
        sidereon::Error::PppFloat(
            sidereon_core::precise_positioning::FloatSolveError::Ut1OutsideCoverage(reason),
        ) => crate::positioning_error::ut1_refusal_error(
            reason,
            format!("the ephemeris source refused a PPP satellite state: {reason}"),
        ),
        other => engine_error(other),
    })?;
    Ok(PppFloatSolution { inner })
}

/// Search integer ambiguities from a float PPP solution and re-solve fixed.
///
/// `epochs` and `config` are plain objects (`PppEpoch`, `PppFixedConfig`);
/// `floatSolution` is the result of [`solvePppFloat`] over the same arc. Throws
/// a `TypeError` for malformed input and an `Error` if the solve fails.
///
/// `strategy` solves in another operation order, see [`describeEstimationStrategy`].
#[wasm_bindgen(js_name = solvePppFixed)]
pub fn solve_ppp_fixed(
    source: &JsEphemerisSource,
    #[wasm_bindgen(unchecked_param_type = "readonly PppEpoch[]")] epochs: JsValue,
    float_solution: &PppFloatSolution,
    #[wasm_bindgen(unchecked_param_type = "PppFixedConfig")] config: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "EstimationStrategy | null")] strategy: Option<
        String,
    >,
) -> Result<PppFixedSolution, JsValue> {
    fixed_solve(source, epochs, float_solution, config, None, strategy)
}

/// Re-solve fixed PPP with an owned range-correction selection.
#[wasm_bindgen(js_name = solvePppFixedWithCorrections)]
pub fn solve_ppp_fixed_with_corrections(
    source: &JsEphemerisSource,
    #[wasm_bindgen(unchecked_param_type = "readonly PppEpoch[]")] epochs: JsValue,
    float_solution: &PppFloatSolution,
    #[wasm_bindgen(unchecked_param_type = "PppFixedConfig")] config: JsValue,
    corrections: &PppRangeCorrections,
    #[wasm_bindgen(unchecked_optional_param_type = "EstimationStrategy | null")] strategy: Option<
        String,
    >,
) -> Result<PppFixedSolution, JsValue> {
    fixed_solve(
        source,
        epochs,
        float_solution,
        config,
        Some(corrections),
        strategy,
    )
}

fn fixed_solve(
    source: &JsEphemerisSource,
    epochs: JsValue,
    float_solution: &PppFloatSolution,
    config: JsValue,
    corrections: Option<&PppRangeCorrections>,
    strategy: Option<String>,
) -> Result<PppFixedSolution, JsValue> {
    let strategy = crate::estimation_strategy::stated(Technique::Ppp, strategy)?
        .unwrap_or(StrategyId::ppp_reference());
    let epochs = epochs_from_js(epochs, source.time_scale())?;
    let config: FixedConfigInput = crate::decode::from_value(config)
        .map_err(|error| type_error(&format!("invalid PPP fixed config: {error}")))?;
    let config = match corrections {
        Some(corrections) => config.to_core_with_corrections(corrections.inner.clone())?,
        None => config.to_core()?,
    };
    source.with_observable(|source| {
        match estimate(
            EstimateInput::PppFixed {
                source,
                epochs: &epochs,
                float_solution: float_solution.inner.clone(),
                config,
            },
            strategy,
        ) {
            Ok(EstimateOutput::PppFixed(solution)) => Ok(PppFixedSolution { inner: *solution }),
            Err(EstimateError::PppFixed(error)) => {
                Err(fixed_solve_error(sidereon::Error::PppFixed(error)))
            }
            Ok(_) => Err(engine_error("the strategy gave another solution")),
            Err(error) => Err(engine_error(format!("{error:?}"))),
        }
    })
}

#[allow(clippy::too_many_arguments)]
#[wasm_bindgen(js_name = solvePppFixedWithSsr)]
pub fn solve_ppp_fixed_with_ssr(
    broadcast: &BroadcastEphemeris,
    store: &SsrCorrectionStore,
    #[wasm_bindgen(unchecked_param_type = "readonly PppEpoch[]")] epochs: JsValue,
    float_solution: &PppFloatSolution,
    #[wasm_bindgen(unchecked_param_type = "PppFixedConfig")] config: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "boolean | null")] fallback_to_broadcast: Option<
        bool,
    >,
    #[wasm_bindgen(unchecked_optional_param_type = "number | null")]
    allow_regional_provider: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "string | null")] validity: Option<String>,
) -> Result<PppFixedSolution, JsValue> {
    let allow_regional_provider =
        crate::ssr::optional_regional_provider(allow_regional_provider, "allowRegionalProvider")?;
    let epochs: Vec<EpochInput> = crate::decode::from_value(epochs)
        .map_err(|error| type_error(&format!("invalid PPP epochs: {error}")))?;
    let config: FixedConfigInput = crate::decode::from_value(config)
        .map_err(|error| type_error(&format!("invalid PPP fixed config: {error}")))?;
    let validity = crate::error::ut1_validity(validity)?;
    let fallback = SsrFallbackPolicy {
        on_missing_correction: if fallback_to_broadcast.unwrap_or(false) {
            MissingCorrectionAction::FallBackToBroadcast
        } else {
            MissingCorrectionAction::Decline
        },
        ..Default::default()
    };
    let mut source = SsrCorrectedEphemeris::new(&broadcast.inner, store.core())
        .with_fallback(fallback)
        .with_validity(validity)
        .with_correction_size_policy(store.correction_size_policy().into());
    if let Some(provider) = allow_regional_provider {
        source = source.allow_regional_provider(provider);
    }
    let epochs = epochs_to_core(&epochs, broadcast.inner.query_time_scale())?;
    let result = sidereon::solve_ppp_fixed(
        &source as &dyn ObservableEphemerisSource,
        &epochs,
        float_solution.inner.clone(),
        config.to_core()?,
    );
    store.record_oversized(source.oversized_corrections());
    let inner = result.map_err(|error| match error {
        sidereon::Error::PppFixed(sidereon_core::precise_positioning::FixedSolveError::Float(
            sidereon_core::precise_positioning::FloatSolveError::Ut1OutsideCoverage(reason),
        )) => crate::positioning_error::ut1_refusal_error(
            reason,
            format!("the ephemeris source refused a PPP satellite state: {reason}"),
        ),
        other => fixed_solve_error(other),
    })?;
    Ok(PppFixedSolution { inner })
}

fn integer_status_label(status: IntegerStatus) -> String {
    match status {
        IntegerStatus::Fixed => "Fixed".to_string(),
        IntegerStatus::NotFixed => "NotFixed".to_string(),
    }
}

fn float_status_label(status: FloatStatus) -> String {
    match status {
        FloatStatus::StateTolerance => "StateTolerance".to_string(),
        FloatStatus::MaxIterations => "MaxIterations".to_string(),
    }
}

/// Serialize an id-keyed map to a plain JS object (not a JS `Map`).
fn map_f64_object(map: &BTreeMap<String, f64>) -> JsValue {
    use serde::Serialize;
    let serializer = serde_wasm_bindgen::Serializer::new().serialize_maps_as_objects(true);
    map.serialize(&serializer).unwrap_or(JsValue::UNDEFINED)
}

fn map_i64_object(map: &BTreeMap<String, i64>) -> JsValue {
    use serde::Serialize;
    let serializer = serde_wasm_bindgen::Serializer::new().serialize_maps_as_objects(true);
    map.serialize(&serializer).unwrap_or(JsValue::UNDEFINED)
}

fn mat2_flat(matrix: &[[f64; 2]; 2]) -> Vec<f64> {
    vec![matrix[0][0], matrix[0][1], matrix[1][0], matrix[1][1]]
}

fn to_js<T: Serialize>(value: &T) -> JsValue {
    value
        .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
        .unwrap_or(JsValue::UNDEFINED)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PppResidualJs {
    epoch_index: usize,
    satellite_id: String,
    ambiguity_id: String,
    code_m: f64,
    phase_m: f64,
    code_weight: f64,
    phase_weight: f64,
}

impl From<&sidereon_core::precise_positioning::FloatResidual> for PppResidualJs {
    fn from(value: &sidereon_core::precise_positioning::FloatResidual) -> Self {
        Self {
            epoch_index: value.epoch_index,
            satellite_id: value.satellite_id.clone(),
            ambiguity_id: value.ambiguity_id.clone(),
            code_m: value.code_m,
            phase_m: value.phase_m,
            code_weight: value.code_weight,
            phase_weight: value.phase_weight,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PppObservationRefJs<'a> {
    epoch_index: usize,
    ambiguity_id: &'a str,
}

/// An observation the solve could not place at a transmission epoch.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PppUnplacedObservationJs<'a> {
    /// Input epoch index.
    epoch_index: usize,
    satellite_id: &'a str,
    ambiguity_id: &'a str,
    reason: Label,
    #[serde(skip_serializing_if = "Option::is_none")]
    ssr_correction_size: Option<SsrCorrectionSizeJs>,
}

/// The iteration and convergence controls a PPP float solve ran with.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PppSolveOptionsJs {
    max_iterations: usize,
    position_tolerance_m: f64,
    clock_tolerance_m: f64,
    ambiguity_tolerance_m: f64,
    ztd_tolerance_m: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PppAmbiguitySearchJs<'a> {
    order: &'a [String],
    float_cycles: &'a BTreeMap<String, f64>,
    covariance_cycles: &'a [Vec<f64>],
    covariance_inverse_cycles: &'a [Vec<f64>],
}

pub(crate) fn unplaced_observations(
    rows: &[sidereon_core::precise_positioning::UnplacedObservation],
) -> JsValue {
    to_js(
        &rows
            .iter()
            .map(PppUnplacedObservationJs::from_core)
            .collect::<Vec<_>>(),
    )
}

impl<'a> PppUnplacedObservationJs<'a> {
    fn from_core(row: &'a sidereon_core::precise_positioning::UnplacedObservation) -> Self {
        use sidereon_core::precise_positioning::UnplacedObservationReason;
        Self {
            epoch_index: row.epoch_index,
            satellite_id: &row.satellite_id,
            ambiguity_id: &row.ambiguity_id,
            reason: match row.reason {
                UnplacedObservationReason::CodeNotPositive => Label::Borrowed("codeNotPositive"),
                UnplacedObservationReason::SsrCorrectionExceedsLimit(_) => {
                    Label::Borrowed("ssrCorrectionExceedsLimit")
                }
                other => lower_camel_variant(&other),
            },
            ssr_correction_size: match row.reason {
                UnplacedObservationReason::SsrCorrectionExceedsLimit(size) => Some(size.into()),
                _ => None,
            },
        }
    }
}

fn observation_refs(rows: &[(usize, String)]) -> JsValue {
    to_js(
        &rows
            .iter()
            .map(|(epoch_index, ambiguity_id)| PppObservationRefJs {
                epoch_index: *epoch_index,
                ambiguity_id,
            })
            .collect::<Vec<_>>(),
    )
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TemporalCorrelationJs {
    lag1_autocorrelation: f64,
    decorrelation_time_epochs: f64,
    decorrelation_time_s: Option<f64>,
    nominal_sample_count: usize,
    effective_sample_count: f64,
    variance_inflation_factor: f64,
    arcs_used: usize,
}

impl From<&sidereon_core::precise_positioning::TemporalCorrelationSummary>
    for TemporalCorrelationJs
{
    fn from(value: &sidereon_core::precise_positioning::TemporalCorrelationSummary) -> Self {
        Self {
            lag1_autocorrelation: value.lag1_autocorrelation,
            decorrelation_time_epochs: value.decorrelation_time_epochs,
            decorrelation_time_s: value.decorrelation_time_s,
            nominal_sample_count: value.nominal_sample_count,
            effective_sample_count: value.effective_sample_count,
            variance_inflation_factor: value.variance_inflation_factor,
            arcs_used: value.arcs_used,
        }
    }
}

// --- result objects ---------------------------------------------------------

/// Static float PPP solution.
#[wasm_bindgen]
pub struct PppFloatSolution {
    pub(crate) inner: FloatSolution,
}

#[wasm_bindgen]
impl PppFloatSolution {
    /// Value equality delegated to the core `FloatSolution` implementation.
    pub fn equals(&self, other: &PppFloatSolution) -> bool {
        self.inner == other.inner
    }
    /// ECEF position as a `Float64Array` `[x, y, z]`, metres.
    #[wasm_bindgen(getter, js_name = positionM)]
    pub fn position_m(&self) -> Vec<f64> {
        self.inner.position_m.to_vec()
    }

    /// Receiver clock states, metres, one per solved epoch in the order of
    /// `solvedEpochIndices`.
    #[wasm_bindgen(getter, js_name = epochClocksM)]
    pub fn epoch_clocks_m(&self) -> Vec<f64> {
        self.inner.epoch_clocks_m.clone()
    }

    /// The input epoch index of each solved epoch, ascending. An input epoch
    /// the elevation cutoff or the residual screen left without observations
    /// has no receiver clock to estimate and is absent.
    #[wasm_bindgen(getter, js_name = solvedEpochIndices)]
    pub fn solved_epoch_indices(&self) -> Vec<usize> {
        self.inner.solved_epoch_indices.clone()
    }

    /// Whether the solve ran the residual screen.
    #[wasm_bindgen(getter, js_name = residualScreen)]
    pub fn residual_screen(&self) -> bool {
        self.inner.residual_screen
    }

    /// The iteration cap and convergence tolerances the solve ran with, as
    /// `{ maxIterations, positionToleranceM, clockToleranceM,
    /// ambiguityToleranceM, ztdToleranceM }`.
    #[wasm_bindgen(getter, js_name = solveOptions, unchecked_return_type = "PppAppliedSolveOptions")]
    pub fn solve_options(&self) -> JsValue {
        let options = &self.inner.solve_options;
        to_js(&PppSolveOptionsJs {
            max_iterations: options.max_iterations,
            position_tolerance_m: options.position_tolerance_m,
            clock_tolerance_m: options.clock_tolerance_m,
            ambiguity_tolerance_m: options.ambiguity_tolerance_m,
            ztd_tolerance_m: options.ztd_tolerance_m,
        })
    }

    /// Observations the solve left out because a code or phase bias that the corrections
    /// require is missing or does not hold, with the reason.
    #[wasm_bindgen(getter, js_name = ssrBiasExclusions, unchecked_return_type = "PppSsrBiasExclusion[]")]
    pub fn ssr_bias_exclusions(&self) -> Result<JsValue, JsValue> {
        crate::ppp_ssr::exclusions_js(&self.inner.ssr_bias_exclusions)
    }

    /// Observations the solve left out before placement. Reasons are
    /// `"codeNotPositive"` or `"ssrCorrectionExceedsLimit"`; the latter
    /// includes its typed `ssrCorrectionSize` payload.
    #[wasm_bindgen(getter, js_name = unplacedObservations, unchecked_return_type = "PppUnplacedObservation[]")]
    pub fn unplaced_observations(&self) -> JsValue {
        unplaced_observations(&self.inner.unplaced_observations)
    }

    /// Observations the residual screen removed from the accepted solution, as
    /// `{ epochIndex, ambiguityId }` rows with the input epoch index.
    #[wasm_bindgen(getter, js_name = residualScreenRemovals, unchecked_return_type = "PppObservationRef[]")]
    pub fn residual_screen_removals(&self) -> JsValue {
        observation_refs(&self.inner.residual_screen_removals)
    }

    /// Float ambiguities, metres, as an id-keyed object.
    #[wasm_bindgen(getter, js_name = ambiguitiesM)]
    pub fn ambiguities_m(&self) -> JsValue {
        map_f64_object(&self.inner.ambiguities_m)
    }

    /// Residual ionosphere states, metres, as an id-keyed object, empty unless the
    /// solve estimated them. They sum to zero over the arcs that common epochs
    /// connect; `epochClocksM` holds the mean of their residual delays.
    #[wasm_bindgen(getter, js_name = residualIonosphereM)]
    pub fn residual_ionosphere_m(&self) -> JsValue {
        map_f64_object(&self.inner.residual_ionosphere_m)
    }

    /// Estimated zenith tropospheric delay residual, metres, or `undefined`.
    #[wasm_bindgen(getter, js_name = ztdResidualM)]
    pub fn ztd_residual_m(&self) -> Option<f64> {
        self.inner.ztd_residual_m
    }

    /// Estimated north tropospheric gradient, metres, or `undefined`.
    #[wasm_bindgen(getter, js_name = tropoGradientNorthM)]
    pub fn tropo_gradient_north_m(&self) -> Option<f64> {
        self.inner.tropo_gradient_north_m
    }

    /// Estimated east tropospheric gradient, metres, or `undefined`.
    #[wasm_bindgen(getter, js_name = tropoGradientEastM)]
    pub fn tropo_gradient_east_m(&self) -> Option<f64> {
        self.inner.tropo_gradient_east_m
    }

    /// Posterior north/east tropospheric-gradient covariance, row-major 2-by-2.
    #[wasm_bindgen(getter, js_name = tropoGradientCovarianceM2)]
    pub fn tropo_gradient_covariance_m2(&self) -> Option<Vec<f64>> {
        self.inner
            .tropo_gradient_covariance_m2
            .as_ref()
            .map(mat2_flat)
    }

    /// Formal north/east tropospheric-gradient covariance, row-major 2-by-2.
    #[wasm_bindgen(getter, js_name = formalTropoGradientCovarianceM2)]
    pub fn formal_tropo_gradient_covariance_m2(&self) -> Option<Vec<f64>> {
        self.inner
            .formal_tropo_gradient_covariance_m2
            .as_ref()
            .map(mat2_flat)
    }

    /// Posterior ECEF position covariance, row-major 3-by-3.
    #[wasm_bindgen(getter, js_name = positionCovarianceEcefM2)]
    pub fn position_covariance_ecef_m2(&self) -> Vec<f64> {
        mat3_flat(&self.inner.position_covariance.ecef_m2)
    }

    /// Posterior ENU position covariance, row-major 3-by-3.
    #[wasm_bindgen(getter, js_name = positionCovarianceEnuM2)]
    pub fn position_covariance_enu_m2(&self) -> Vec<f64> {
        mat3_flat(&self.inner.position_covariance.enu_m2)
    }

    /// Formal ECEF position covariance, row-major 3-by-3.
    #[wasm_bindgen(getter, js_name = formalPositionCovarianceEcefM2)]
    pub fn formal_position_covariance_ecef_m2(&self) -> Vec<f64> {
        mat3_flat(&self.inner.formal_position_covariance.ecef_m2)
    }

    /// Formal ENU position covariance, row-major 3-by-3.
    #[wasm_bindgen(getter, js_name = formalPositionCovarianceEnuM2)]
    pub fn formal_position_covariance_enu_m2(&self) -> Vec<f64> {
        mat3_flat(&self.inner.formal_position_covariance.enu_m2)
    }

    /// Temporal-correlation-deflated ECEF covariance, row-major 3-by-3.
    #[wasm_bindgen(getter, js_name = temporalPositionCovarianceEcefM2)]
    pub fn temporal_position_covariance_ecef_m2(&self) -> Vec<f64> {
        mat3_flat(&self.inner.temporal_position_covariance.ecef_m2)
    }

    /// Temporal-correlation-deflated ENU covariance, row-major 3-by-3.
    #[wasm_bindgen(getter, js_name = temporalPositionCovarianceEnuM2)]
    pub fn temporal_position_covariance_enu_m2(&self) -> Vec<f64> {
        mat3_flat(&self.inner.temporal_position_covariance.enu_m2)
    }

    #[wasm_bindgen(getter, js_name = posteriorVarianceFactor)]
    pub fn posterior_variance_factor(&self) -> f64 {
        self.inner.posterior_variance_factor
    }

    /// Whether the posterior variance factor was estimated from residual redundancy.
    #[wasm_bindgen(getter, js_name = posteriorVarianceFactorEstimated)]
    pub fn posterior_variance_factor_estimated(&self) -> bool {
        self.inner.posterior_variance_factor_estimated
    }

    #[wasm_bindgen(getter, js_name = positionCovarianceScaleFactor)]
    pub fn position_covariance_scale_factor(&self) -> f64 {
        self.inner.position_covariance_scale_factor
    }

    #[wasm_bindgen(getter, js_name = temporalPositionCovarianceScaleFactor)]
    pub fn temporal_position_covariance_scale_factor(&self) -> f64 {
        self.inner.temporal_position_covariance_scale_factor
    }

    /// Temporal-correlation summary used by the conservative covariance.
    #[wasm_bindgen(getter, js_name = temporalCorrelation)]
    pub fn temporal_correlation(&self) -> JsValue {
        to_js(&TemporalCorrelationJs::from(
            &self.inner.temporal_correlation,
        ))
    }

    /// Post-fit PPP residual rows.
    #[wasm_bindgen(getter)]
    pub fn residuals(&self) -> JsValue {
        to_js(
            &self
                .inner
                .residuals_m
                .iter()
                .map(PppResidualJs::from)
                .collect::<Vec<_>>(),
        )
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

    /// Static PPP termination status.
    #[wasm_bindgen(getter)]
    pub fn status(&self) -> String {
        float_status_label(self.inner.status)
    }

    /// Satellite tokens used in the accepted solution.
    #[wasm_bindgen(getter, js_name = usedSats)]
    pub fn used_sats(&self) -> Vec<String> {
        self.inner.used_sats.clone()
    }
}

/// Static integer-fixed PPP solution.
#[wasm_bindgen]
pub struct PppFixedSolution {
    inner: FixedSolution,
}

#[wasm_bindgen]
impl PppFixedSolution {
    /// Value equality delegated to the core `FixedSolution` implementation.
    pub fn equals(&self, other: &PppFixedSolution) -> bool {
        self.inner == other.inner
    }

    /// Frozen ambiguity-search order, float cycles, and covariance matrices.
    #[wasm_bindgen(getter, js_name = ambiguitySearch, unchecked_return_type = "PppAmbiguitySearch")]
    pub fn ambiguity_search(&self) -> JsValue {
        let search = &self.inner.integer.ambiguity_search;
        to_js(&PppAmbiguitySearchJs {
            order: &search.order,
            float_cycles: &search.float_cycles,
            covariance_cycles: &search.covariance_cycles,
            covariance_inverse_cycles: &search.covariance_inverse_cycles,
        })
    }
    /// ECEF position as a `Float64Array` `[x, y, z]`, metres.
    #[wasm_bindgen(getter, js_name = positionM)]
    pub fn position_m(&self) -> Vec<f64> {
        self.inner.position_m.to_vec()
    }

    /// Receiver clock states, metres, one per solved epoch in the order of
    /// `solvedEpochIndices`.
    #[wasm_bindgen(getter, js_name = epochClocksM)]
    pub fn epoch_clocks_m(&self) -> Vec<f64> {
        self.inner.epoch_clocks_m.clone()
    }

    /// The input epoch index of each solved epoch, ascending.
    #[wasm_bindgen(getter, js_name = solvedEpochIndices)]
    pub fn solved_epoch_indices(&self) -> Vec<usize> {
        self.inner.solved_epoch_indices.clone()
    }

    /// Observations the solve left out because a code or phase bias that the corrections
    /// require is missing or does not hold, with the reason.
    #[wasm_bindgen(getter, js_name = ssrBiasExclusions, unchecked_return_type = "PppSsrBiasExclusion[]")]
    pub fn ssr_bias_exclusions(&self) -> Result<JsValue, JsValue> {
        crate::ppp_ssr::exclusions_js(&self.inner.ssr_bias_exclusions)
    }

    /// Observations the solve left out before placement, with the same typed
    /// reasons and SSR correction-size payload as the float solution.
    #[wasm_bindgen(getter, js_name = unplacedObservations, unchecked_return_type = "PppUnplacedObservation[]")]
    pub fn unplaced_observations(&self) -> JsValue {
        unplaced_observations(&self.inner.unplaced_observations)
    }

    /// Fixed ambiguities, integer cycles, as an id-keyed object.
    #[wasm_bindgen(getter, js_name = fixedAmbiguitiesCycles)]
    pub fn fixed_ambiguities_cycles(&self) -> JsValue {
        map_i64_object(&self.inner.fixed_ambiguities_cycles)
    }

    /// Fixed ambiguities, metres, as an id-keyed object.
    #[wasm_bindgen(getter, js_name = fixedAmbiguitiesM)]
    pub fn fixed_ambiguities_m(&self) -> JsValue {
        map_f64_object(&self.inner.fixed_ambiguities_m)
    }

    /// Always empty: the fixed solves do not estimate residual ionosphere states.
    #[wasm_bindgen(getter, js_name = residualIonosphereM)]
    pub fn residual_ionosphere_m(&self) -> JsValue {
        map_f64_object(&self.inner.residual_ionosphere_m)
    }

    /// Estimated zenith tropospheric delay residual, metres, or `undefined`.
    #[wasm_bindgen(getter, js_name = ztdResidualM)]
    pub fn ztd_residual_m(&self) -> Option<f64> {
        self.inner.ztd_residual_m
    }

    /// Estimated north tropospheric gradient, metres, or `undefined`.
    #[wasm_bindgen(getter, js_name = tropoGradientNorthM)]
    pub fn tropo_gradient_north_m(&self) -> Option<f64> {
        self.inner.tropo_gradient_north_m
    }

    /// Estimated east tropospheric gradient, metres, or `undefined`.
    #[wasm_bindgen(getter, js_name = tropoGradientEastM)]
    pub fn tropo_gradient_east_m(&self) -> Option<f64> {
        self.inner.tropo_gradient_east_m
    }

    /// Posterior north/east tropospheric-gradient covariance, row-major 2-by-2.
    #[wasm_bindgen(getter, js_name = tropoGradientCovarianceM2)]
    pub fn tropo_gradient_covariance_m2(&self) -> Option<Vec<f64>> {
        self.inner
            .tropo_gradient_covariance_m2
            .as_ref()
            .map(mat2_flat)
    }

    /// Formal north/east tropospheric-gradient covariance, row-major 2-by-2.
    #[wasm_bindgen(getter, js_name = formalTropoGradientCovarianceM2)]
    pub fn formal_tropo_gradient_covariance_m2(&self) -> Option<Vec<f64>> {
        self.inner
            .formal_tropo_gradient_covariance_m2
            .as_ref()
            .map(mat2_flat)
    }

    /// Posterior ECEF position covariance, row-major 3-by-3.
    #[wasm_bindgen(getter, js_name = positionCovarianceEcefM2)]
    pub fn position_covariance_ecef_m2(&self) -> Vec<f64> {
        mat3_flat(&self.inner.position_covariance.ecef_m2)
    }

    /// Posterior ENU position covariance, row-major 3-by-3.
    #[wasm_bindgen(getter, js_name = positionCovarianceEnuM2)]
    pub fn position_covariance_enu_m2(&self) -> Vec<f64> {
        mat3_flat(&self.inner.position_covariance.enu_m2)
    }

    /// Formal ECEF position covariance, row-major 3-by-3.
    #[wasm_bindgen(getter, js_name = formalPositionCovarianceEcefM2)]
    pub fn formal_position_covariance_ecef_m2(&self) -> Vec<f64> {
        mat3_flat(&self.inner.formal_position_covariance.ecef_m2)
    }

    /// Formal ENU position covariance, row-major 3-by-3.
    #[wasm_bindgen(getter, js_name = formalPositionCovarianceEnuM2)]
    pub fn formal_position_covariance_enu_m2(&self) -> Vec<f64> {
        mat3_flat(&self.inner.formal_position_covariance.enu_m2)
    }

    /// Temporal-correlation-deflated ECEF covariance, row-major 3-by-3.
    #[wasm_bindgen(getter, js_name = temporalPositionCovarianceEcefM2)]
    pub fn temporal_position_covariance_ecef_m2(&self) -> Vec<f64> {
        mat3_flat(&self.inner.temporal_position_covariance.ecef_m2)
    }

    /// Temporal-correlation-deflated ENU covariance, row-major 3-by-3.
    #[wasm_bindgen(getter, js_name = temporalPositionCovarianceEnuM2)]
    pub fn temporal_position_covariance_enu_m2(&self) -> Vec<f64> {
        mat3_flat(&self.inner.temporal_position_covariance.enu_m2)
    }

    #[wasm_bindgen(getter, js_name = posteriorVarianceFactor)]
    pub fn posterior_variance_factor(&self) -> f64 {
        self.inner.posterior_variance_factor
    }

    /// Whether the posterior variance factor was estimated from residual redundancy.
    #[wasm_bindgen(getter, js_name = posteriorVarianceFactorEstimated)]
    pub fn posterior_variance_factor_estimated(&self) -> bool {
        self.inner.posterior_variance_factor_estimated
    }

    #[wasm_bindgen(getter, js_name = positionCovarianceScaleFactor)]
    pub fn position_covariance_scale_factor(&self) -> f64 {
        self.inner.position_covariance_scale_factor
    }

    #[wasm_bindgen(getter, js_name = temporalPositionCovarianceScaleFactor)]
    pub fn temporal_position_covariance_scale_factor(&self) -> f64 {
        self.inner.temporal_position_covariance_scale_factor
    }

    /// Temporal-correlation summary used by the conservative covariance.
    #[wasm_bindgen(getter, js_name = temporalCorrelation)]
    pub fn temporal_correlation(&self) -> JsValue {
        to_js(&TemporalCorrelationJs::from(
            &self.inner.temporal_correlation,
        ))
    }

    /// Post-fit PPP residual rows.
    #[wasm_bindgen(getter)]
    pub fn residuals(&self) -> JsValue {
        to_js(
            &self
                .inner
                .residuals_m
                .iter()
                .map(PppResidualJs::from)
                .collect::<Vec<_>>(),
        )
    }

    /// The float solution that seeded the integer search.
    #[wasm_bindgen(getter, js_name = floatSolution)]
    pub fn float_solution(&self) -> PppFloatSolution {
        PppFloatSolution {
            inner: self.inner.float_solution.clone(),
        }
    }

    /// Integer ambiguity-fix status: `"Fixed"` or `"NotFixed"`.
    #[wasm_bindgen(getter, js_name = integerStatus)]
    pub fn integer_status(&self) -> String {
        integer_status_label(self.inner.integer.integer_status)
    }

    #[wasm_bindgen(getter, js_name = integerRatio)]
    pub fn integer_ratio(&self) -> f64 {
        self.inner.integer.integer_ratio
    }

    #[wasm_bindgen(getter, js_name = integerCandidates)]
    pub fn integer_candidates(&self) -> usize {
        self.inner.integer.integer_candidates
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

    /// Static PPP termination status.
    #[wasm_bindgen(getter)]
    pub fn status(&self) -> String {
        float_status_label(self.inner.status)
    }

    /// Satellite tokens used in the accepted solution.
    #[wasm_bindgen(getter, js_name = usedSats)]
    pub fn used_sats(&self) -> Vec<String> {
        self.inner.used_sats.clone()
    }
}

#[wasm_bindgen(typescript_custom_section)]
const TS_PPP_UNPLACED_DEFINITIONS: &str = r#"
/** Runtime implementation selected by the auto-initialized PPP drivers. */
export type PppAutoInitStrategy = "reference" | "canonical";
/** Frozen inputs and matrices used by the integer ambiguity search. */
export interface PppAmbiguitySearch {
  /** Ambiguity ids in lattice-search order. */
  order: string[];
  /** Float ambiguity estimates in cycles, keyed by ambiguity id. */
  floatCycles: Record<string, number>;
  /** Ambiguity covariance in cycles squared, in `order`. */
  covarianceCycles: number[][];
  /** Inverse ambiguity covariance in `order`. */
  covarianceInverseCycles: number[][];
}
/** Or, for a reason this binding does not name yet, the engine variant's name. */
export type PppUnplacedObservationReason = "codeNotPositive" | "ssrCorrectionExceedsLimit" | (string & {});
export interface PppUnplacedObservation {
  /** Input epoch index. */
  epochIndex: number;
  satelliteId: string;
  ambiguityId: string;
  reason: PppUnplacedObservationReason;
  /** Present only when `reason` is `"ssrCorrectionExceedsLimit"`. */
  ssrCorrectionSize?: SsrCorrectionSize;
}
"#;

#[cfg(test)]
mod drift_tests {
    //! The PPP iteration, convergence-tolerance, and LAMBDA ratio defaults track
    //! the canonical core constants rather than literals duplicated here.
    use super::*;

    #[test]
    fn float_options_defaults_track_core() {
        let d = OptionsInput::default();
        assert_eq!(d.max_iterations, MAX_ITERATIONS);
        assert_eq!(d.position_tolerance_m, POSITION_TOLERANCE_M);
        assert_eq!(d.clock_tolerance_m, CLOCK_TOLERANCE_M);
        assert_eq!(d.ambiguity_tolerance_m, AMBIGUITY_TOLERANCE_M);
        assert_eq!(d.ztd_tolerance_m, ZTD_TOLERANCE_M);
    }

    #[test]
    fn fixed_ratio_threshold_tracks_core() {
        assert_eq!(default_ratio_threshold(), RATIO_THRESHOLD);
    }

    #[test]
    fn core_ppp_constants_pinned() {
        assert_eq!(MAX_ITERATIONS, 8);
        assert_eq!(POSITION_TOLERANCE_M, 1.0e-4);
        assert_eq!(CLOCK_TOLERANCE_M, 1.0e-4);
        assert_eq!(AMBIGUITY_TOLERANCE_M, 1.0e-4);
        assert_eq!(ZTD_TOLERANCE_M, 1.0e-4);
        assert_eq!(RATIO_THRESHOLD, 3.0);
    }

    #[test]
    fn oversized_ssr_unplaced_reason_keeps_typed_size_payload() {
        let row = sidereon_core::precise_positioning::UnplacedObservation {
            epoch_index: 2,
            satellite_id: "G07".to_string(),
            ambiguity_id: "G07:L1C/L2W".to_string(),
            reason: sidereon_core::precise_positioning::UnplacedObservationReason::
                SsrCorrectionExceedsLimit(sidereon_core::ssr::SsrCorrectionSize {
                    orbit_m: 31.0,
                    clock_m: -2.5,
                }),
        };
        let value = serde_json::to_value(PppUnplacedObservationJs::from_core(&row)).unwrap();
        assert_eq!(value["reason"], "ssrCorrectionExceedsLimit");
        assert_eq!(value["ssrCorrectionSize"]["orbitM"], 31.0);
        assert_eq!(value["ssrCorrectionSize"]["clockM"], -2.5);
        assert_eq!(value["ssrCorrectionSize"]["orbitExceedsLimit"], true);
        assert_eq!(value["ssrCorrectionSize"]["clockExceedsLimit"], false);
    }
}

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = Reflect, js_name = get, catch)]
    fn get_from(target: &JsValue, key: &JsValue, receiver: &JsValue) -> Result<JsValue, JsValue>;
}

// Read the intrinsic typed array properties even for subclasses and views
// from another realm. A fresh view also avoids a caller-defined set method
// throwing after the first output has changed.
fn ppp_output(value: &JsValue) -> Result<(js_sys::Float64Array, std::ops::Range<f64>), JsValue> {
    use js_sys::{Array, Float64Array, Object, Reflect, Symbol};
    let float64 = Object::get_prototype_of(&Float64Array::new_with_length(0));
    let prototype = Object::get_prototype_of(&float64);
    let get = |key: JsValue| get_from(&prototype, &key, value);
    if get(Symbol::to_string_tag().into())? != "Float64Array" {
        return Err(type_error("PPP outputs must be Float64Array views"));
    }
    let buffer = get("buffer".into())?;
    let offset = get("byteOffset".into())?;
    let length = get("length".into())?;
    let start = offset.as_f64().unwrap();
    let bytes = length.as_f64().unwrap() * 8.0;
    if bytes > i32::MAX as f64 {
        return Err(crate::error::range_error(
            "PPP output exceeds address space",
        ));
    }
    let args = Array::of3(&buffer, &offset, &length);
    let view = Reflect::construct(&float64.constructor(), &args)?;
    Ok((view.unchecked_into(), start..start + bytes))
}

fn shares_ppp_byte(
    first: &js_sys::ArrayBuffer,
    second: &js_sys::ArrayBuffer,
    offset: f64,
) -> Result<bool, JsValue> {
    use js_sys::{Array, ArrayBuffer, Atomics, Object, Reflect, Uint8Array};
    let prototype = Object::get_prototype_of(&ArrayBuffer::new(0));
    let shared = |buffer: &ArrayBuffer| get_from(&prototype, &"byteLength".into(), buffer).is_err();
    if !shared(first) || !shared(second) {
        return Ok(false);
    }
    // A cloned shared buffer exposes the same bytes through another object.
    // Probe one common offset while the caller has exclusive access.
    let constructor = Object::get_prototype_of(&Uint8Array::new_with_length(0)).constructor();
    let byte_view = |buffer: &ArrayBuffer| -> Result<Uint8Array, JsValue> {
        let args = Array::of3(buffer, &offset.into(), &1.into());
        Ok(Reflect::construct(&constructor, &args)?.unchecked_into())
    };
    let first = byte_view(first)?;
    let second = byte_view(second)?;
    let original = Atomics::load(&second, 0)?;
    if Atomics::load(&first, 0)? != original {
        return Ok(false);
    }
    let before = Atomics::xor(&first, 0, 1)?;
    let observed = Atomics::load(&second, 0);
    Atomics::compare_exchange(&first, 0, before ^ 1, before)?;
    Ok(observed? != original)
}

/// Update disjoint state and covariance views in place for a linearized PPP epoch.
/// For n states and m innovations the column-major matrices are n by n
/// (covariance), n by m (design), and m by m (noise).
/// Synchronize access to shared output storage for the duration of the call.
#[wasm_bindgen(js_name = pppFilterUpdate)]
pub fn ppp_filter_update(
    state: &js_sys::Float64Array,
    covariance: &js_sys::Float64Array,
    design: &[f64],
    innovation: &[f64],
    noise: &[f64],
) -> Result<(), JsValue> {
    use sidereon::precise_positioning::{ppp_filter_update, PppFilterError};
    let failure = |error: PppFilterError| {
        let kind = crate::label::upper_snake_variant(&error);
        let detail = match &error {
            PppFilterError::NegativePosteriorVariance { state_index } => {
                serde_json::json!({ "kind": kind, "stateIndex": state_index })
            }
            _ => serde_json::json!({ "kind": kind }),
        };
        crate::error::error_with_detail("PppFilterError", &error.to_string(), &detail)
    };
    let (state, x_range) = ppp_output(state)?;
    let (covariance, p_range) = ppp_output(covariance)?;
    let overlap_start = x_range.start.max(p_range.start);
    let overlap_end = x_range.end.min(p_range.end);
    let x_buffer = state.buffer();
    let p_buffer = covariance.buffer();
    if overlap_start < overlap_end
        && (x_buffer == p_buffer || shares_ppp_byte(&x_buffer, &p_buffer, overlap_start)?)
    {
        return Err(failure(PppFilterError::Dimensions));
    }
    let mut x = state.to_vec();
    let mut p = covariance.to_vec();
    ppp_filter_update(&mut x, &mut p, design, innovation, noise).map_err(failure)?;
    state.copy_from(&x);
    covariance.copy_from(&p);
    Ok(())
}
