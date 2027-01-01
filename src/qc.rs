//! Quality control: fault detection and exclusion (FDE) over the SPP solver.
//!
//! `sidereon_core::quality::fde_spp` is the single core driver for SPP with
//! RAIM-gated detection, exclusion, re-solve, and per-candidate solution
//! validation. This module is a thin wrapper: it marshals the JS request into
//! the driver's inputs/options, calls `fde_spp` against the SP3 ephemeris, and
//! packages the surviving solution plus the excluded satellites. No RAIM,
//! exclusion, validation, or solve loop lives here.

use std::str::FromStr;

use serde::Deserialize;
use wasm_bindgen::prelude::*;

use sidereon_core::positioning::{
    GalileoNequickCoeffs, NequickGArithmeticSource, Observation, ReceiverSolution, SolveInputs,
    DEFAULT_WITH_GEODETIC,
};
use sidereon_core::quality::{self, FdeError, FdeOptions, FdeSppError, FdeSppOptions};
use sidereon_core::GnssSatelliteId;

use crate::ephemeris_source::AnySource;
use crate::error::type_error;
use crate::spp::{
    CorrectionsInput, KlobucharInput, RinexSppEpochTimeObject, RobustInput,
    SolutionValidationInput, StatedPolicy, SurfaceMetInput,
};

#[derive(Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
struct ObservationInput {
    satellite_id: String,
    pseudorange_m: f64,
    #[serde(default, rename = "nequickGArithmetic")]
    _nequick_g_arithmetic: crate::ionosphere::MisplacedNequickGArithmetic,
}

/// The FDE request: the SPP solve inputs plus the RAIM/exclusion options.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FdeRequest {
    epoch: Option<RinexSppEpochTimeObject>,
    // `epochIndex` comes with the rows of `sppInputsFromRinexObs`; the RAIM
    // options of the request are read in `raim::options_from_js`.
    #[serde(default, rename = "epochIndex")]
    _epoch_index: crate::decode::ReadElsewhere,
    #[serde(default, rename = "sbasIono")]
    _sbas_iono: crate::decode::ReadElsewhere,
    #[serde(default, rename = "pFa")]
    _p_fa: crate::decode::ReadElsewhere,
    #[serde(default, rename = "weights")]
    _weights: crate::decode::ReadElsewhere,
    #[serde(default, rename = "weightsMode")]
    _weights_mode: crate::decode::ReadElsewhere,
    #[serde(default, rename = "weightEntries")]
    _weight_entries: crate::decode::ReadElsewhere,
    #[serde(default, rename = "varianceOptions")]
    _variance_options: crate::decode::ReadElsewhere,
    #[serde(default, rename = "nSystems")]
    _n_systems: crate::decode::ReadElsewhere,
    observations: Vec<ObservationInput>,
    t_rx_j2000_s: f64,
    t_rx_second_of_day_s: f64,
    day_of_year: f64,
    #[serde(default, deserialize_with = "crate::exact::vec4")]
    initial_guess: [f64; 4],
    #[serde(default)]
    corrections: CorrectionsInput,
    klobuchar: Option<KlobucharInput>,
    beidou_klobuchar: Option<KlobucharInput>,
    #[serde(default, deserialize_with = "crate::spp::nequick_input")]
    galileo_nequick: Option<GalileoNequickCoeffs>,
    /// `"exact"` (default) or `"fast"` NeQuick-G, as on `solveSpp`.
    #[serde(
        default,
        deserialize_with = "crate::ionosphere::nequick_g_arithmetic_or_exact"
    )]
    nequick_g_arithmetic: crate::ionosphere::NequickGArithmeticInput,
    met: Option<SurfaceMetInput>,
    #[serde(default)]
    glonass_channels: Vec<(u8, i8)>,
    with_geodetic: Option<bool>,
    /// Single-frequency (default) or ionosphere-free code, as on `solveSpp`.
    #[serde(default)]
    pseudorange_code: crate::spp::PseudorangeCodeInput,
    #[serde(default)]
    qzss_clock: crate::spp::QzssClockInput,
    #[serde(default)]
    troposphere_model: crate::spp::TroposphereModelInput,
    /// Maximum exclusions; defaults to the core's single-exclusion policy.
    #[serde(default)]
    max_exclusions: Option<usize>,
    /// Largest residual RMS (metres) an exclusion may leave; defaults to 100 m.
    #[serde(default)]
    max_exclusion_rms_m: Option<f64>,
    /// Optional PDOP ceiling applied to each candidate solution.
    #[serde(default)]
    max_pdop: Option<f64>,
    /// Optional single-clock GDOP ceiling applied to each candidate.
    #[serde(default)]
    max_gdop: Option<f64>,
    /// Minimum plausible geocentric radius in metres (defaults to 6_344_752.0).
    #[serde(default)]
    min_plausible_radius_m: Option<f64>,
    /// Maximum plausible geocentric radius in metres (defaults to 8_378_137.0).
    #[serde(default)]
    max_plausible_radius_m: Option<f64>,
    /// Maximum plausible post-fit residual RMS in metres (defaults to 1.0e4).
    #[serde(default)]
    max_converged_residual_rms_m: Option<f64>,
    /// Coarse search of the solve of all satellites, as on `solveSpp`.
    coarse_search_seeds: Option<usize>,
    /// The limits as one object. A limit stated here and on its own has to be the
    /// same value.
    #[serde(default)]
    validation: Option<SolutionValidationInput>,
    #[serde(default)]
    robust: Option<RobustInput>,
}

/// A fault-detection-and-exclusion result: the surviving solution, the excluded
/// satellites in exclusion order, and the number of exclusions performed.
#[wasm_bindgen]
pub struct FdeSolution {
    solution: ReceiverSolution,
    excluded: Vec<String>,
    iterations: usize,
    raim: crate::raim::RaimResultObject,
}

#[wasm_bindgen]
impl FdeSolution {
    /// The complete accepted receiver solution, including its covariance,
    /// variances, effective weights, status, clocks and diagnostics.
    #[wasm_bindgen(getter)]
    pub fn solution(&self) -> crate::spp::SppSolution {
        crate::spp::SppSolution::from_inner(self.solution.clone())
    }

    /// Surviving-solution ECEF position `[x, y, z]`, metres.
    #[wasm_bindgen(getter, js_name = positionM)]
    pub fn position_m(&self) -> Vec<f64> {
        vec![
            self.solution.position.x_m,
            self.solution.position.y_m,
            self.solution.position.z_m,
        ]
    }

    /// Receiver clock bias, seconds.
    #[wasm_bindgen(getter, js_name = rxClockS)]
    pub fn rx_clock_s(&self) -> f64 {
        self.solution.rx_clock_s
    }

    /// `[latRad, lonRad, heightM]` when geodetic output was requested.
    #[wasm_bindgen(getter)]
    pub fn geodetic(&self) -> Option<Vec<f64>> {
        self.solution
            .geodetic
            .map(|g| vec![g.lat_rad, g.lon_rad, g.height_m])
    }

    /// Satellite tokens used in the surviving solution, ascending.
    #[wasm_bindgen(getter, js_name = usedSats)]
    pub fn used_sats(&self) -> Vec<String> {
        self.solution
            .used_sats
            .iter()
            .map(|s| s.to_string())
            .collect()
    }

    /// Post-fit residuals, metres, index-aligned to `usedSats`.
    #[wasm_bindgen(getter, js_name = residualsM)]
    pub fn residuals_m(&self) -> Vec<f64> {
        self.solution.residuals_m.clone()
    }

    /// Excluded satellite tokens, in the order RAIM removed them.
    #[wasm_bindgen(getter)]
    pub fn excluded(&self) -> Vec<String> {
        self.excluded.clone()
    }

    /// Number of exclusions performed before the set passed RAIM.
    #[wasm_bindgen(getter)]
    pub fn iterations(&self) -> usize {
        self.iterations
    }

    /// The accepted solution's detection test, including weighted residuals.
    #[wasm_bindgen(getter, unchecked_return_type = "FdeRaimResult")]
    pub fn raim(&self) -> Result<JsValue, JsValue> {
        crate::raim::to_js(&self.raim)
    }
}

fn fde_error_to_js(err: FdeError<ReceiverSolution, FdeSppError>) -> JsValue {
    crate::positioning_error::positioning_error(&crate::positioning_error::fde_detail(&err))
}

/// Run FDE against the given ephemeris under the core RAIM-gated exclusion loop.
/// Omitted `weightsMode` and weights use the solution's pseudorange variances;
/// accepted modes are `solution`, `unit`, and `bySatellite`. An empty `weights`
/// array is refused. The default exclusion budget is one and the default
/// candidate residual RMS cap is 100 m.
pub(crate) fn fde(source: &dyn AnySource, request: JsValue) -> Result<FdeSolution, JsValue> {
    if (request.is_object() || request.is_function())
        && js_sys::Reflect::has(&request, &JsValue::from_str("maxIterations"))?
    {
        return Err(type_error(
            "maxIterations is unsupported; use maxExclusions",
        ));
    }
    let sbas_iono = crate::spp::parse_sbas_iono_from_request(&request)?;
    let req: FdeRequest = crate::decode::from_value(request.clone())
        .map_err(|e| type_error(&format!("invalid FDE request: {e}")))?;
    // The solve takes its time from `tRxJ2000S`.
    if let Some(epoch) = &req.epoch {
        epoch.check_receive_time(req.t_rx_j2000_s, source.query_time_scale())?;
    }

    let observations = req
        .observations
        .iter()
        .map(|obs| {
            let satellite_id = GnssSatelliteId::from_str(&obs.satellite_id).map_err(|_| {
                type_error(&format!("invalid satellite token: {}", obs.satellite_id))
            })?;
            Ok(Observation {
                satellite_id,
                pseudorange_m: obs.pseudorange_m,
            })
        })
        .collect::<Result<Vec<_>, JsValue>>()?;

    let inputs = SolveInputs {
        observations: observations.clone(),
        t_rx_j2000_s: req.t_rx_j2000_s,
        t_rx_second_of_day_s: req.t_rx_second_of_day_s,
        day_of_year: req.day_of_year,
        initial_guess: req.initial_guess,
        corrections: req.corrections.to_core(),
        klobuchar: crate::spp::gps_set(req.klobuchar),
        beidou_klobuchar: req.beidou_klobuchar.map(Into::into),
        galileo_nequick: req.galileo_nequick,
        sbas_iono,
        glonass_channels: crate::spp::glonass_channels(&req.glonass_channels)?,
        met: crate::spp::surface_met(
            "met",
            req.met.as_ref().map(Into::into),
            req.corrections.troposphere,
        )?,
        robust: None,
        pseudorange_code: req.pseudorange_code.into(),
        qzss_clock: req.qzss_clock.into(),
        troposphere_model: req.troposphere_model.into(),
    };
    crate::spp::reject_unread_data(&inputs)?;
    if inputs.corrections.ionosphere
        && !crate::spp::evaluates_nequick(&inputs, source, inputs.t_rx_j2000_s)
    {
        crate::spp::reject_unused_arithmetic(req.nequick_g_arithmetic.into())?;
    }

    let defaults = FdeOptions::default();
    let mut fde = FdeOptions::new(
        crate::raim::options_from_js(&request, true)?,
        req.max_exclusions.unwrap_or(defaults.max_exclusions),
    );
    fde.max_exclusion_rms_m = req
        .max_exclusion_rms_m
        .unwrap_or(defaults.max_exclusion_rms_m);
    let policy = StatedPolicy {
        max_pdop: req.max_pdop,
        max_gdop: req.max_gdop,
        min_plausible_radius_m: req.min_plausible_radius_m,
        max_plausible_radius_m: req.max_plausible_radius_m,
        max_converged_residual_rms_m: req.max_converged_residual_rms_m,
        coarse_search_seeds: req.coarse_search_seeds,
    }
    .with_nested(req.validation.as_ref())?
    .to_core()?;
    let options = FdeSppOptions::new(fde, policy.validation)
        .with_coarse_search_seeds(policy.coarse_search_seeds);
    let with_geodetic = req.with_geodetic.unwrap_or(DEFAULT_WITH_GEODETIC);

    let source = NequickGArithmeticSource::new(source, req.nequick_g_arithmetic.into());
    let result = if let Some(robust) = &req.robust {
        quality::spp_robust_fde_driver(
            &source,
            &inputs,
            with_geodetic,
            robust.to_config()?,
            &options,
        )
    } else {
        quality::fde_spp(&source, &inputs, with_geodetic, &options)
    }
    .map_err(fde_error_to_js)?;

    let raim_input = sidereon_core::quality::RaimInput {
        used_sats: result
            .solution
            .used_sats
            .iter()
            .map(ToString::to_string)
            .collect(),
        residuals_m: result.solution.residuals_m.clone(),
        variances_m2: Some(result.solution.pseudorange_variances_m2.clone()),
    };
    let raim = crate::raim::result_from_core(result.raim, &raim_input);
    Ok(FdeSolution {
        solution: result.solution,
        excluded: result.excluded,
        iterations: result.iterations,
        raim,
    })
}

/// Solve a position over any ephemeris source and exclude faulty satellites.
///
/// `request` is the solve request plus the options of the test and the exclusion; see the
/// `FdeRequest` type. With `robust` the solves reweight the satellites too. `Sp3.fde` and
/// `BroadcastEphemeris.fde` are this call over the product.
///
/// The call is synchronous and blocks its thread; see `SppRequest`.
#[wasm_bindgen(js_name = solveSppWithFde)]
pub fn solve_spp_with_fde(
    source: &crate::ephemeris_source::EphemerisSource,
    #[wasm_bindgen(unchecked_param_type = "FdeRequest")] request: JsValue,
) -> Result<FdeSolution, JsValue> {
    source.with(|source| fde(source, request))
}
