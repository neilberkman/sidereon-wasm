//! Code-differential GNSS (DGPS): base-station pseudorange corrections, rover
//! application, and the corrected-observation SPP solve.
//!
//! All modeling is `sidereon_core::dgnss` (`pseudorange_corrections`,
//! `apply_corrections`, `solve_position`); this module only marshals the JS
//! request objects and packages the report. The corrections and the solve take any
//! ephemeris source; [`dgnssApply`] is sourceless.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

use sidereon_core::dgnss::{
    apply_corrections, pseudorange_corrections, solve_position_with_policy, CodeObservation,
    DgnssError,
};
use sidereon_core::observables::ObservableEphemerisSource;
use sidereon_core::positioning::{
    Corrections, KlobucharCoeffs, ReceiverSolution, SolveInputs, SolvePolicy, SurfaceMet,
    DEFAULT_WITH_GEODETIC,
};
use sidereon_core::GnssSatelliteId;

use crate::ephemeris_source::{sized, AnySource, EphemerisSource as JsEphemerisSource};
use crate::error::{engine_error, reject_unknown_keys, type_error};
use crate::spp;

#[wasm_bindgen(typescript_custom_section)]
const DGNSS_CORRECTION_TYPES: &str = r#"
/** Observations of a base station at a surveyed position. */
export interface DgnssCorrectionsRequest {
  basePositionM: Vec3;
  baseObservations: SppObservation[];
  tRxJ2000S: number;
}

export interface DgnssCorrection {
  satelliteId: string;
  correctionM: number;
}
"#;

#[wasm_bindgen(typescript_custom_section)]
const TS_DGNSS: &str = r#"
/** Request for `dgnssSolve`. */
export interface DgnssSolveRequest {
    basePositionM: Vec3;
    baseObservations: SppObservation[];
    roverObservations: SppObservation[];
    tRxJ2000S: number;
    tRxSecondOfDayS: number;
    dayOfYear: number;
    initialGuess?: Vec4 | null;
    withGeodetic?: boolean | null;
    pseudorangeCode?: PseudorangeCode | null;
    robust?: RobustOptions | null;
    qzssClock?: QzssClock | null;
    glonassChannels?: [number, number][] | null;
    maxPdop?: number | null;
    maxGdop?: number | null;
    /** This limit and the next two are checked with the engine's values when left out. */
    minPlausibleRadiusM?: number | null;
    maxPlausibleRadiusM?: number | null;
    maxConvergedResidualRmsM?: number | null;
    validation?: SolutionValidationOptionsInput | null;
    coarseSearchSeeds?: number | null;
}
"#;

const DGNSS_SOLVE_REQUEST_KEYS: &[&str] = &[
    "basePositionM",
    "baseObservations",
    "roverObservations",
    "tRxJ2000S",
    "tRxSecondOfDayS",
    "dayOfYear",
    "initialGuess",
    "withGeodetic",
    "pseudorangeCode",
    "robust",
    "qzssClock",
    "glonassChannels",
    "maxPdop",
    "maxGdop",
    "minPlausibleRadiusM",
    "maxPlausibleRadiusM",
    "maxConvergedResidualRmsM",
    "validation",
    "coarseSearchSeeds",
];

const CODE_OBS_KEYS: &[&str] = &["satelliteId", "pseudorangeM"];
const ROBUST_KEYS: &[&str] = &["huberK", "scaleFloorM", "maxOuter", "outerTolM"];

/// One code pseudorange observation: `{ satelliteId: "G21", pseudorangeM: 2.3e7 }`.
#[derive(Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
struct CodeObsInput {
    satellite_id: String,
    pseudorange_m: f64,
    #[serde(default, rename = "nequickGArithmetic")]
    _nequick_g_arithmetic: crate::ionosphere::MisplacedNequickGArithmetic,
}

impl From<&CodeObsInput> for CodeObservation {
    fn from(o: &CodeObsInput) -> Self {
        CodeObservation::new(o.satellite_id.clone(), o.pseudorange_m)
    }
}

/// One per-satellite pseudorange correction: `{ satelliteId, correctionM }`.
#[derive(Serialize, Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
pub struct CorrectionEntry {
    satellite_id: String,
    correction_m: f64,
    #[serde(default, rename = "nequickGArithmetic", skip_serializing)]
    _nequick_g_arithmetic: crate::ionosphere::MisplacedNequickGArithmetic,
}

/// Request for [`Sp3.dgnssCorrections`]: the surveyed base and its observations.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CorrectionsRequest {
    #[serde(deserialize_with = "crate::exact::vec3")]
    base_position_m: [f64; 3],
    base_observations: Vec<CodeObsInput>,
    t_rx_j2000_s: f64,
    #[serde(default, rename = "nequickGArithmetic")]
    _nequick_g_arithmetic: crate::ionosphere::MisplacedNequickGArithmetic,
}

/// Request for [`Sp3.dgnssSolve`]: base + rover observations and the receive-time
/// scalars. The differential removes the common path delays, so the corrected
/// solve runs with ionosphere/troposphere off (handled by the core); the
/// Klobuchar/met fields exist only to fill the engine `SolveInputs`.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SolveRequest {
    #[serde(deserialize_with = "crate::exact::vec3")]
    base_position_m: [f64; 3],
    base_observations: Vec<CodeObsInput>,
    rover_observations: Vec<CodeObsInput>,
    t_rx_j2000_s: f64,
    t_rx_second_of_day_s: f64,
    day_of_year: f64,
    #[serde(default)]
    initial_guess: [f64; 4],
    with_geodetic: Option<bool>,
    /// Single-frequency (default) or ionosphere-free code, as on `solveSpp`.
    #[serde(default)]
    pseudorange_code: crate::spp::PseudorangeCodeInput,
    /// Opt-in Huber/IRLS robust reweighting on the corrected rover solve.
    #[serde(default)]
    robust: Option<crate::spp::RobustInput>,
    /// QZSS receiver-clock grouping (`"gps"` default or `"separate"`).
    #[serde(default)]
    qzss_clock: crate::spp::QzssClockInput,
    /// Optional GLONASS `(slot, frequencyChannel)` pairs.
    #[serde(default)]
    glonass_channels: Vec<(u8, i8)>,
    max_pdop: Option<f64>,
    max_gdop: Option<f64>,
    min_plausible_radius_m: Option<f64>,
    max_plausible_radius_m: Option<f64>,
    max_converged_residual_rms_m: Option<f64>,
    coarse_search_seeds: Option<usize>,
    validation: Option<crate::spp::SolutionValidationInput>,
    #[serde(default, rename = "nequickGArithmetic")]
    _nequick_g_arithmetic: crate::ionosphere::MisplacedNequickGArithmetic,
}

impl SolveRequest {
    fn policy(&self) -> Result<SolvePolicy, JsValue> {
        spp::StatedPolicy {
            max_pdop: self.max_pdop,
            max_gdop: self.max_gdop,
            min_plausible_radius_m: self.min_plausible_radius_m,
            max_plausible_radius_m: self.max_plausible_radius_m,
            max_converged_residual_rms_m: self.max_converged_residual_rms_m,
            coarse_search_seeds: self.coarse_search_seeds,
        }
        .with_nested(self.validation.as_ref())
        .and_then(spp::StatedPolicy::to_core)
    }
}

fn map_err(err: DgnssError) -> JsValue {
    crate::positioning_error::positioning_error(&crate::positioning_error::dgnss_detail(&err))
}

fn obs_vec(input: &[CodeObsInput]) -> Vec<CodeObservation> {
    input.iter().map(CodeObservation::from).collect()
}

fn corrections_to_js(map: BTreeMap<String, f64>) -> Result<JsValue, JsValue> {
    let entries: Vec<CorrectionEntry> = map
        .into_iter()
        .map(|(satellite_id, correction_m)| CorrectionEntry {
            satellite_id,
            correction_m,
            _nequick_g_arithmetic: Default::default(),
        })
        .collect();
    serde_wasm_bindgen::to_value(&entries).map_err(|e| engine_error(e.to_string()))
}

/// Compute per-satellite pseudorange corrections from a surveyed base station.
///
/// Returns a `{ satelliteId, correctionM }[]` array sorted by satellite token.
pub(crate) fn corrections(
    eph: &dyn ObservableEphemerisSource,
    request: JsValue,
) -> Result<JsValue, JsValue> {
    let req: CorrectionsRequest = crate::decode::from_value(request)
        .map_err(|e| type_error(&format!("invalid DGNSS corrections request: {e}")))?;
    let base = obs_vec(&req.base_observations);
    let map = pseudorange_corrections(eph, req.base_position_m, &base, req.t_rx_j2000_s)
        .map_err(map_err)?;
    corrections_to_js(map)
}

/// Result of applying base corrections to rover observations.
#[wasm_bindgen]
pub struct AppliedCorrections {
    corrected: Vec<CodeObservation>,
    dropped: Vec<String>,
}

#[wasm_bindgen]
impl AppliedCorrections {
    /// Corrected rover observations as `{ satelliteId, pseudorangeM }[]`, in
    /// rover-observation order.
    #[wasm_bindgen(getter, unchecked_return_type = "SppObservation[]")]
    pub fn corrected(&self) -> Result<JsValue, JsValue> {
        let out: Vec<CorrectedObs> = self
            .corrected
            .iter()
            .map(|o| CorrectedObs {
                satellite_id: o.satellite_id.clone(),
                pseudorange_m: o.pseudorange_m,
            })
            .collect();
        serde_wasm_bindgen::to_value(&out).map_err(|e| engine_error(e.to_string()))
    }

    /// Rover satellite tokens with no matching base correction, in rover order.
    #[wasm_bindgen(getter)]
    pub fn dropped(&self) -> Vec<String> {
        self.dropped.clone()
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CorrectedObs {
    satellite_id: String,
    pseudorange_m: f64,
}

/// Apply base pseudorange corrections to rover observations by satellite token.
///
/// `roverObservations` is `{ satelliteId, pseudorangeM }[]`; `corrections` is the
/// `{ satelliteId, correctionM }[]` array from [`Sp3.dgnssCorrections`]. Output
/// order follows the rover order; rover satellites with no correction are
/// reported in `dropped`. Duplicate corrections targeting the same satellite
/// (whether with identical strings such as `"G05"` twice or distinct spellings
/// such as `"G05"` and `"G5"`) are refused with `PositioningError`
/// (`DGNSS_INVALID_INPUT`).
#[wasm_bindgen(js_name = dgnssApply)]
pub fn dgnss_apply(
    #[wasm_bindgen(unchecked_param_type = "readonly SppObservation[]")] rover_observations: JsValue,
    #[wasm_bindgen(unchecked_param_type = "readonly DgnssCorrection[]")] corrections: JsValue,
) -> Result<AppliedCorrections, JsValue> {
    let rover: Vec<CodeObsInput> = crate::decode::from_value(rover_observations)
        .map_err(|e| type_error(&format!("invalid rover observations: {e}")))?;
    let entries: Vec<CorrectionEntry> = crate::decode::from_value(corrections)
        .map_err(|e| type_error(&format!("invalid corrections: {e}")))?;
    let mut map = BTreeMap::new();
    let mut seen_sats = BTreeSet::new();
    for entry in entries {
        if !entry.correction_m.is_finite() {
            return Err(map_err(DgnssError::InvalidInput {
                field: "pseudorange_correction_m",
                reason: "must be finite",
            }));
        }
        if let Ok(sat) = entry.satellite_id.trim().parse::<GnssSatelliteId>() {
            if !seen_sats.insert(sat) {
                return Err(map_err(DgnssError::InvalidInput {
                    field: "corrections",
                    reason: "duplicate satellite correction",
                }));
            }
        }
        map.insert(entry.satellite_id, entry.correction_m);
    }
    let applied = apply_corrections(&obs_vec(&rover), &map).map_err(map_err)?;
    Ok(AppliedCorrections {
        corrected: applied.corrected,
        dropped: applied.dropped,
    })
}

/// A DGNSS rover solve: the corrected SPP solution plus the base-relative
/// baseline.
#[wasm_bindgen]
pub struct DgnssSolution {
    solution: ReceiverSolution,
    baseline_vector_m: [f64; 3],
    baseline_m: f64,
    dropped_sats: Vec<String>,
}

#[wasm_bindgen]
impl DgnssSolution {
    /// Satellites whose state the solve extrapolated: the receive and the
    /// transmission epoch both lie outside the records of the satellite in the
    /// precise product, by up to 900 s. Their orbit error can reach decimetres.
    #[wasm_bindgen(getter, js_name = extrapolatedSats)]
    pub fn extrapolated_sats(&self) -> Vec<String> {
        spp::sat_tokens(&self.solution.extrapolated_sats)
    }

    /// Corrected rover ECEF position `[x, y, z]`, metres.
    #[wasm_bindgen(getter, js_name = positionM)]
    pub fn position_m(&self) -> Vec<f64> {
        vec![
            self.solution.position.x_m,
            self.solution.position.y_m,
            self.solution.position.z_m,
        ]
    }

    /// Receiver clock bias, seconds (absorbs the base/rover clock difference).
    #[wasm_bindgen(getter, js_name = rxClockS)]
    pub fn rx_clock_s(&self) -> f64 {
        self.solution.rx_clock_s
    }

    /// `[latRad, lonRad, heightM]` when the solve was asked for geodetic output.
    #[wasm_bindgen(getter)]
    pub fn geodetic(&self) -> Option<Vec<f64>> {
        self.solution
            .geodetic
            .map(|g| vec![g.lat_rad, g.lon_rad, g.height_m])
    }

    /// Satellite tokens used in the accepted solution, ascending.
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

    /// The corrected position as an [`SppSolution`](crate::SppSolution), with its dilution of
    /// precision, covariance, rejected satellites and UT1 mark. The caller frees it.
    #[wasm_bindgen(getter)]
    pub fn solution(&self) -> spp::SppSolution {
        spp::SppSolution::from_inner(self.solution.clone())
    }

    /// Rover-minus-base ECEF vector `[dx, dy, dz]`, metres.
    #[wasm_bindgen(getter, js_name = baselineVectorM)]
    pub fn baseline_vector_m(&self) -> Vec<f64> {
        self.baseline_vector_m.to_vec()
    }

    /// Baseline length, metres.
    #[wasm_bindgen(getter, js_name = baselineM)]
    pub fn baseline_m(&self) -> f64 {
        self.baseline_m
    }

    /// Rover satellite tokens without a matching base correction.
    #[wasm_bindgen(getter, js_name = droppedSats)]
    pub fn dropped_sats(&self) -> Vec<String> {
        self.dropped_sats.clone()
    }
}

/// Compute corrections, apply them to the rover, and solve corrected SPP.
pub(crate) fn solve(eph: &dyn AnySource, request: JsValue) -> Result<DgnssSolution, JsValue> {
    reject_unknown_keys(&request, "DgnssSolveRequest", DGNSS_SOLVE_REQUEST_KEYS)?;
    for obs_field in ["baseObservations", "roverObservations"] {
        let arr_val = js_sys::Reflect::get(&request, &JsValue::from_str(obs_field))?;
        if crate::decode::is_array(&arr_val)? {
            let arr = arr_val.unchecked_ref::<crate::decode::InputArray>();
            for i in 0..arr.length()? {
                let item = arr.get(i)?;
                reject_unknown_keys(
                    &item,
                    &format!("DgnssSolveRequest.{obs_field}[{i}]"),
                    CODE_OBS_KEYS,
                )?;
            }
        }
    }
    let robust_val = js_sys::Reflect::get(&request, &JsValue::from_str("robust"))?;
    if !robust_val.is_undefined() && !robust_val.is_null() {
        reject_unknown_keys(&robust_val, "DgnssSolveRequest.robust", ROBUST_KEYS)?;
    }

    spp::validate_nested_validation_keys(&request)?;
    let req: SolveRequest = crate::decode::part_from_value(request)
        .map_err(|e| type_error(&format!("invalid DGNSS solve request: {e}")))?;

    let robust = match &req.robust {
        Some(r) => Some(r.to_config()?),
        None => None,
    };

    // The base/rover tokens are validated inside the core solve; the SolveInputs
    // observations field is replaced by the corrected rover set, so it starts
    // empty. The core disables ionosphere/troposphere for the differential solve.
    let inputs = SolveInputs {
        observations: Vec::new(),
        t_rx_j2000_s: req.t_rx_j2000_s,
        t_rx_second_of_day_s: req.t_rx_second_of_day_s,
        day_of_year: req.day_of_year,
        initial_guess: req.initial_guess,
        corrections: Corrections::NONE,
        klobuchar: KlobucharCoeffs {
            alpha: [0.0; 4],
            beta: [0.0; 4],
        },
        beidou_klobuchar: None,
        galileo_nequick: None,
        sbas_iono: None,
        glonass_channels: req.glonass_channels.iter().copied().collect(),
        met: SurfaceMet::default(),
        robust,
        pseudorange_code: req.pseudorange_code.into(),
        qzss_clock: req.qzss_clock.into(),
        troposphere_model: Default::default(),
    };

    let base = obs_vec(&req.base_observations);
    let rover = obs_vec(&req.rover_observations);
    let result = solve_position_with_policy(
        &sized(eph),
        req.base_position_m,
        &base,
        &rover,
        inputs,
        req.with_geodetic.unwrap_or(DEFAULT_WITH_GEODETIC),
        req.policy()?,
    )
    .map_err(|error| {
        crate::positioning_error::positioning_error(&crate::positioning_error::dgnss_policy_detail(
            &error,
        ))
    })?;

    Ok(DgnssSolution {
        solution: result.solution,
        baseline_vector_m: result.baseline_vector_m,
        baseline_m: result.baseline_m,
        dropped_sats: result.dropped_sats,
    })
}

/// Pseudorange corrections of a base station at a surveyed position, over any ephemeris
/// source. Returns `{ satelliteId, correctionM }[]` sorted by satellite token.
///
/// A satellite without a state or a clock in the source gets no correction.
#[wasm_bindgen(js_name = dgnssCorrections, unchecked_return_type = "DgnssCorrection[]")]
pub fn dgnss_corrections(
    source: &JsEphemerisSource,
    #[wasm_bindgen(unchecked_param_type = "DgnssCorrectionsRequest")] request: JsValue,
) -> Result<JsValue, JsValue> {
    source.with_observable(|eph| corrections(eph, request))
}

/// Correct the observations of a rover with those of a base station and solve its
/// position, over any ephemeris source.
///
/// The call is synchronous and blocks its thread; see `SppRequest`.
#[wasm_bindgen(js_name = dgnssSolve)]
pub fn dgnss_solve(
    source: &JsEphemerisSource,
    #[wasm_bindgen(unchecked_param_type = "DgnssSolveRequest")] request: JsValue,
) -> Result<DgnssSolution, JsValue> {
    source.with(|eph| solve(eph, request))
}
