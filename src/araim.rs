//! ARAIM multi-hypothesis snapshot integrity binding.
//!
//! The JS API passes line-of-sight geometry, an integrity support message, and
//! an allocation object into `sidereon_core::araim`. The result is returned as a
//! plain object with protection levels and per-mode monitor data.

use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

use sidereon_core::araim::{
    araim as core_araim, araim_detailed as core_araim_detailed,
    araim_with_algorithm as core_araim_with_algorithm,
    enumerate_fault_modes as core_enumerate_fault_modes, AraimAlgorithm as CoreAraimAlgorithm,
    AraimError, AraimGeometry as CoreAraimGeometry, AraimRow as CoreAraimRow,
    ConstellationIsm as CoreConstellationIsm, FaultModeStatus as CoreFaultModeStatus,
    IntegrityAllocation as CoreIntegrityAllocation, Ism as CoreIsm,
    SatelliteIsm as CoreSatelliteIsm, SatelliteIsmModel as CoreSatelliteIsmModel,
};
use sidereon_core::frame::Wgs84Geodetic;
use sidereon_core::geometry::LineOfSight;
use sidereon_core::{GnssSatelliteId, GnssSystem};

use crate::error::{engine_error, index_arg, range_error, type_error};

#[derive(Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
struct AraimGeometryInput {
    rows: Vec<AraimRowInput>,
    receiver: AraimReceiverInput,
    clock_systems: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
struct AraimRowInput {
    id: String,
    #[serde(deserialize_with = "crate::exact::vec3")]
    line_of_sight: [f64; 3],
    #[serde(default)]
    system: Option<String>,
    elevation_rad: f64,
}

#[derive(Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
struct AraimReceiverInput {
    lat_rad: f64,
    lon_rad: f64,
    height_m: f64,
}

#[derive(Serialize, Deserialize, Clone, Copy)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
struct SatelliteIsmModelJs {
    sigma_ura_m: f64,
    sigma_ure_m: f64,
    #[serde(default)]
    effective_sigma_int_m: Option<f64>,
    #[serde(default)]
    effective_sigma_acc_m: Option<f64>,
    b_nom_m: f64,
    p_sat: f64,
}

#[derive(Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
struct ConstellationIsmInput {
    system: String,
    p_const: f64,
    default_sat: SatelliteIsmModelJs,
}

#[derive(Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
struct SatelliteIsmInput {
    id: String,
    sigma_ura_m: f64,
    sigma_ure_m: f64,
    #[serde(default)]
    effective_sigma_int_m: Option<f64>,
    #[serde(default)]
    effective_sigma_acc_m: Option<f64>,
    b_nom_m: f64,
    p_sat: f64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct IsmInput {
    constellations: Vec<ConstellationIsmInput>,
    #[serde(default)]
    satellites: Vec<SatelliteIsmInput>,
}

#[derive(Serialize, Deserialize, Clone, Copy)]
#[serde(rename_all = "camelCase")]
struct IntegrityAllocationJs {
    phmi_total: f64,
    phmi_vert: f64,
    phmi_hor: f64,
    pfa_vert: f64,
    pfa_hor: f64,
    p_threshold_unmonitored: f64,
    #[serde(default = "default_p_emt")]
    p_emt: f64,
    max_fault_order: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FaultHypothesisJs {
    excluded: Vec<String>,
    excluded_constellation: Option<String>,
    prior: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FaultModeJs {
    excluded: Vec<String>,
    excluded_constellation: Option<String>,
    prior: f64,
    sigma_int_enu_m: [f64; 3],
    bias_enu_m: [f64; 3],
    threshold_enu_m: [f64; 3],
    monitorable: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AraimResultJs {
    available: bool,
    hpl_m: f64,
    vpl_m: f64,
    sigma_acc_h_m: f64,
    sigma_acc_v_m: f64,
    emt_m: f64,
    fault_modes: Vec<FaultModeJs>,
    p_unmonitored: f64,
    /// Alias for `available`, kept for compatibility.
    availability: bool,
}

fn to_js<T: Serialize>(value: &T) -> Result<JsValue, JsValue> {
    value
        .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
        .map_err(|e| engine_error(format!("failed to serialize result: {e}")))
}

pub(crate) fn araim_error(error: AraimError) -> JsValue {
    let kind = match &error {
        AraimError::UnsupportedConstellation(_) => "unsupportedConstellation",
        AraimError::InsufficientGeometry => "insufficientGeometry",
        AraimError::UnmonitorableFaultMass => "unmonitorableFaultMass",
        AraimError::NumericalFailure => "numericalFailure",
        AraimError::InvalidIsm => "invalidIsm",
        AraimError::InvalidAllocation => "invalidAllocation",
        AraimError::Ut1OutsideCoverage(_) => "ut1OutsideCoverage",
    };
    let detail = match &error {
        AraimError::UnsupportedConstellation(system) => {
            serde_json::json!({"kind":kind,"system":system.as_str()})
        }
        AraimError::Ut1OutsideCoverage(reason) => {
            serde_json::json!({"kind":kind,"reason":crate::spp::degrade_reason_label(*reason)})
        }
        AraimError::InsufficientGeometry
        | AraimError::UnmonitorableFaultMass
        | AraimError::NumericalFailure
        | AraimError::InvalidIsm
        | AraimError::InvalidAllocation => serde_json::json!({"kind":kind}),
    };
    crate::error::error_with_detail("Error", &error.to_string(), &detail)
}

/// Construct the ADD v3.0 dual-frequency local-error model for one satellite.
///
/// Throws `Error` with `detail.kind = "invalidIsm"` for `sigmaUraM`, `sigmaUreM` or `bNomM`
/// outside `[0, 1e30]` m, a `pSat` that is neither 0 nor in `[1e-100, 1)`, and an elevation
/// outside 5 to 90 degrees.
#[wasm_bindgen(js_name = araimSatelliteIsmModelAddV30, unchecked_return_type = "Stated<AraimSatelliteIsmModel>")]
pub fn satellite_ism_model_add_v3_0(
    system: &str,
    elevation_rad: f64,
    sigma_ura_m: f64,
    sigma_ure_m: f64,
    b_nom_m: f64,
    p_sat: f64,
) -> Result<JsValue, JsValue> {
    let model = CoreSatelliteIsmModel::add_v3_0(
        parse_system(system)?,
        elevation_rad,
        sigma_ura_m,
        sigma_ure_m,
        b_nom_m,
        p_sat,
    )
    .map_err(araim_error)?;
    to_js(&SatelliteIsmModelJs {
        sigma_ura_m: model.sigma_ura_m,
        sigma_ure_m: model.sigma_ure_m,
        effective_sigma_int_m: model.effective_sigma_int_m,
        effective_sigma_acc_m: model.effective_sigma_acc_m,
        b_nom_m: model.b_nom_m,
        p_sat: model.p_sat,
    })
}

fn parse_sat(token: &str) -> Result<GnssSatelliteId, JsValue> {
    token
        .parse::<GnssSatelliteId>()
        .map_err(|e| type_error(&format!("invalid satellite token {token:?}: {e}")))
}

fn parse_system(label: &str) -> Result<GnssSystem, JsValue> {
    match label {
        "G" | "gps" | "GPS" | "Gps" => Ok(GnssSystem::Gps),
        "R" | "glonass" | "GLONASS" | "Glonass" => Ok(GnssSystem::Glonass),
        "E" | "galileo" | "Galileo" => Ok(GnssSystem::Galileo),
        "C" | "beidou" | "BeiDou" => Ok(GnssSystem::BeiDou),
        "J" | "qzss" | "QZSS" | "Qzss" => Ok(GnssSystem::Qzss),
        "I" | "navic" | "NavIC" | "Navic" => Ok(GnssSystem::Navic),
        "S" | "sbas" | "SBAS" | "Sbas" => Ok(GnssSystem::Sbas),
        other => Err(type_error(&format!("invalid GNSS system {other:?}"))),
    }
}

fn default_p_emt() -> f64 {
    CoreIntegrityAllocation::lpv_200().p_emt
}

fn system_label(system: GnssSystem) -> String {
    system.as_str().to_string()
}

fn satellite_tokens(sats: Vec<GnssSatelliteId>) -> Vec<String> {
    sats.into_iter().map(|sat| sat.to_string()).collect()
}

fn receiver(input: AraimReceiverInput) -> Result<Wgs84Geodetic, JsValue> {
    Wgs84Geodetic::new(input.lat_rad, input.lon_rad, input.height_m)
        .map_err(|e| range_error(&e.to_string()))
}

fn geometry(input: AraimGeometryInput) -> Result<CoreAraimGeometry, JsValue> {
    let receiver = receiver(input.receiver)?;
    let clock_systems = input
        .clock_systems
        .iter()
        .map(|system| parse_system(system))
        .collect::<Result<Vec<_>, _>>()?;
    let rows = input
        .rows
        .into_iter()
        .map(|row| {
            let id = parse_sat(&row.id)?;
            let system = match row.system {
                Some(system) => parse_system(&system)?,
                None => id.system,
            };
            Ok(CoreAraimRow {
                id,
                line_of_sight: LineOfSight::new(
                    row.line_of_sight[0],
                    row.line_of_sight[1],
                    row.line_of_sight[2],
                ),
                system,
                elevation_rad: row.elevation_rad,
            })
        })
        .collect::<Result<Vec<_>, JsValue>>()?;
    Ok(CoreAraimGeometry {
        rows,
        receiver,
        clock_systems,
        ut1_degraded: None,
    })
}

fn satellite_model(input: SatelliteIsmModelJs) -> Result<CoreSatelliteIsmModel, JsValue> {
    match (input.effective_sigma_int_m, input.effective_sigma_acc_m) {
        (Some(effective_sigma_int_m), Some(effective_sigma_acc_m)) => {
            Ok(CoreSatelliteIsmModel::new_with_effective_sigmas(
                input.sigma_ura_m,
                input.sigma_ure_m,
                input.b_nom_m,
                input.p_sat,
                effective_sigma_int_m,
                effective_sigma_acc_m,
            ))
        }
        (None, None) => Ok(CoreSatelliteIsmModel::new(
            input.sigma_ura_m,
            input.sigma_ure_m,
            input.b_nom_m,
            input.p_sat,
        )),
        _ => Err(type_error(
            "effectiveSigmaIntM and effectiveSigmaAccM must be set together",
        )),
    }
}

fn ism(input: IsmInput) -> Result<CoreIsm, JsValue> {
    let constellations = input
        .constellations
        .into_iter()
        .map(|constellation| {
            Ok(CoreConstellationIsm::new(
                parse_system(&constellation.system)?,
                constellation.p_const,
                satellite_model(constellation.default_sat)?,
            ))
        })
        .collect::<Result<Vec<_>, JsValue>>()?;
    let satellites = input
        .satellites
        .into_iter()
        .map(|satellite| {
            match (
                satellite.effective_sigma_int_m,
                satellite.effective_sigma_acc_m,
            ) {
                (Some(effective_sigma_int_m), Some(effective_sigma_acc_m)) => {
                    Ok(CoreSatelliteIsm::new_with_effective_sigmas(
                        parse_sat(&satellite.id)?,
                        satellite.sigma_ura_m,
                        satellite.sigma_ure_m,
                        satellite.b_nom_m,
                        satellite.p_sat,
                        effective_sigma_int_m,
                        effective_sigma_acc_m,
                    ))
                }
                (None, None) => Ok(CoreSatelliteIsm::new(
                    parse_sat(&satellite.id)?,
                    satellite.sigma_ura_m,
                    satellite.sigma_ure_m,
                    satellite.b_nom_m,
                    satellite.p_sat,
                )),
                _ => Err(type_error(
                    "effectiveSigmaIntM and effectiveSigmaAccM must be set together",
                )),
            }
        })
        .collect::<Result<Vec<_>, JsValue>>()?;
    Ok(CoreIsm::new(constellations, satellites))
}

fn allocation(input: IntegrityAllocationJs) -> CoreIntegrityAllocation {
    CoreIntegrityAllocation {
        phmi_total: input.phmi_total,
        phmi_vert: input.phmi_vert,
        phmi_hor: input.phmi_hor,
        pfa_vert: input.pfa_vert,
        pfa_hor: input.pfa_hor,
        p_threshold_unmonitored: input.p_threshold_unmonitored,
        p_emt: input.p_emt,
        max_fault_order: input.max_fault_order,
    }
}

fn allocation_from_core(input: CoreIntegrityAllocation) -> IntegrityAllocationJs {
    IntegrityAllocationJs {
        phmi_total: input.phmi_total,
        phmi_vert: input.phmi_vert,
        phmi_hor: input.phmi_hor,
        pfa_vert: input.pfa_vert,
        pfa_hor: input.pfa_hor,
        p_threshold_unmonitored: input.p_threshold_unmonitored,
        p_emt: input.p_emt,
        max_fault_order: input.max_fault_order,
    }
}

pub(crate) fn parse_geometry(value: JsValue) -> Result<CoreAraimGeometry, JsValue> {
    let input: AraimGeometryInput = crate::decode::from_value(value)
        .map_err(|e| type_error(&format!("invalid ARAIM geometry: {e}")))?;
    geometry(input)
}

pub(crate) fn parse_ism(value: JsValue) -> Result<CoreIsm, JsValue> {
    let input: IsmInput = crate::decode::from_value(value)
        .map_err(|e| type_error(&format!("invalid ARAIM ISM: {e}")))?;
    ism(input)
}

fn parse_allocation(value: JsValue) -> Result<CoreIntegrityAllocation, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(CoreIntegrityAllocation::lpv_200());
    }
    let input: IntegrityAllocationJs = crate::decode::from_value(value)
        .map_err(|e| type_error(&format!("invalid ARAIM allocation: {e}")))?;
    Ok(allocation(input))
}

fn fault_hypothesis_from_core(value: sidereon_core::araim::FaultHypothesis) -> FaultHypothesisJs {
    FaultHypothesisJs {
        excluded: satellite_tokens(value.excluded),
        excluded_constellation: value.excluded_constellation.map(system_label),
        prior: value.prior,
    }
}

fn fault_mode_from_core(value: sidereon_core::araim::FaultMode) -> FaultModeJs {
    FaultModeJs {
        excluded: satellite_tokens(value.excluded),
        excluded_constellation: value.excluded_constellation.map(system_label),
        prior: value.prior,
        sigma_int_enu_m: value.sigma_int_enu_m,
        bias_enu_m: value.bias_enu_m,
        threshold_enu_m: value.threshold_enu_m,
        monitorable: value.monitorable,
    }
}

fn result_from_core(value: sidereon_core::araim::AraimResult) -> AraimResultJs {
    AraimResultJs {
        available: value.available,
        hpl_m: value.hpl_m,
        vpl_m: value.vpl_m,
        sigma_acc_h_m: value.sigma_acc_h_m,
        sigma_acc_v_m: value.sigma_acc_v_m,
        emt_m: value.emt_m,
        fault_modes: value
            .fault_modes
            .into_iter()
            .map(fault_mode_from_core)
            .collect(),
        p_unmonitored: value.p_unmonitored,
        availability: value.available,
    }
}

/// LPV-200 ARAIM integrity and continuity allocation.
///
/// The returned object can be passed to `araim`. Probability fields are
/// dimensionless, `pEmt` defaults to `1e-5`, and `maxFaultOrder` is an integer
/// fault order.
#[wasm_bindgen(js_name = araimLpv200Allocation)]
pub fn araim_lpv_200_allocation() -> Result<JsValue, JsValue> {
    to_js(&allocation_from_core(CoreIntegrityAllocation::lpv_200()))
}

/// Enumerate ARAIM fault hypotheses for the given geometry, ISM, and allocation.
///
/// Inputs mirror `araim`. The returned priors are probabilities. Excluded
/// satellites are string tokens such as `"G01"`, and excluded constellations are
/// labels such as `"GPS"`. Each prior is the exact one rounded to the nearest
/// double, and the list does not depend on the order of the satellites.
///
/// Input limits: fault probabilities (`pSat`, `pConst`) must be `0` or in
/// `[1e-100, 1)`, effective range sigmas (when supplied) in `[1e-30, 1e30]` m
/// (`sigmaUraM <= 1e30` m), and nominal biases `bNomM` in `[0, 1e30]` m
/// (outside these bounds throws `Error` with `detail.kind = "invalidIsm"`);
/// `allocation.pThresholdUnmonitored` must be `0` or in `[1e-100, 1)` (outside
/// throws `Error` with `detail.kind = "invalidAllocation"`). A list that no memory
/// can be reserved for throws `Error` with `detail.kind = "numericalFailure"`.
#[wasm_bindgen(js_name = araimFaultModes)]
pub fn araim_fault_modes(
    geometry: JsValue,
    ism: JsValue,
    allocation: JsValue,
) -> Result<JsValue, JsValue> {
    let geometry = parse_geometry(geometry)?;
    let ism = parse_ism(ism)?;
    let allocation = parse_allocation(allocation)?;
    let modes: Vec<FaultHypothesisJs> = core_enumerate_fault_modes(&geometry, &ism, &allocation)
        .map_err(araim_error)?
        .into_iter()
        .map(fault_hypothesis_from_core)
        .collect();
    to_js(&modes)
}

/// ARAIM MHSS algorithm variant (EU-US Working Group C Reference ADD v3.1).
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum AraimAlgorithm {
    /// Two-pass WG-C Reference ADD v3.1 MHSS algorithm using the caller's
    /// maximum fault order.
    Conservative,
    /// Single-pass WG-C Reference ADD v3.1 / v3.0 protection-level equations.
    /// `hplM` and `vplM` are the exact levels rounded to the nearest double.
    AddFirstPass,
    /// Two-pass WG-C Reference ADD v3.1 MHSS algorithm deriving the maximum
    /// fault order from event probabilities and the unmonitored-risk threshold.
    MaastAutomatic,
}

impl From<AraimAlgorithm> for CoreAraimAlgorithm {
    fn from(value: AraimAlgorithm) -> Self {
        match value {
            AraimAlgorithm::Conservative => Self::Conservative,
            AraimAlgorithm::AddFirstPass => Self::AddFirstPass,
            AraimAlgorithm::MaastAutomatic => Self::MaastAutomatic,
        }
    }
}

impl TryFrom<CoreAraimAlgorithm> for AraimAlgorithm {
    type Error = JsValue;

    fn try_from(value: CoreAraimAlgorithm) -> Result<Self, JsValue> {
        match value {
            CoreAraimAlgorithm::Conservative => Ok(Self::Conservative),
            CoreAraimAlgorithm::AddFirstPass => Ok(Self::AddFirstPass),
            CoreAraimAlgorithm::MaastAutomatic => Ok(Self::MaastAutomatic),
            _ => Err(range_error("unsupported AraimAlgorithm value")),
        }
    }
}

/// Core default ARAIM algorithm.
#[wasm_bindgen(js_name = araimAlgorithmDefault)]
pub fn araim_algorithm_default() -> Result<AraimAlgorithm, JsValue> {
    CoreAraimAlgorithm::default().try_into()
}

fn parse_algorithm(value: f64) -> Result<CoreAraimAlgorithm, JsValue> {
    const VALUES: [CoreAraimAlgorithm; 3] = [
        CoreAraimAlgorithm::Conservative,
        CoreAraimAlgorithm::AddFirstPass,
        CoreAraimAlgorithm::MaastAutomatic,
    ];
    VALUES
        .get(index_arg(value, "algorithm")?)
        .copied()
        .ok_or_else(|| range_error("algorithm must be an AraimAlgorithm value"))
}

/// Per-mode disposition aligned with `AraimResult.faultModes`.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum FaultModeStatus {
    /// Fault mode was monitored in the protection-level calculation.
    Monitored,
    /// The remaining satellites give no position: along some direction, the
    /// line-of-sight components of the satellites of each clock deviate from
    /// their mean by at most `2^-46` (root sum of squares).
    Unmonitorable,
    /// Fault mode was removed during integrity allocation.
    RemovedInAllocation,
}

impl TryFrom<CoreFaultModeStatus> for FaultModeStatus {
    type Error = JsValue;

    fn try_from(value: CoreFaultModeStatus) -> Result<Self, JsValue> {
        match value {
            CoreFaultModeStatus::Monitored => Ok(Self::Monitored),
            CoreFaultModeStatus::Unmonitorable => Ok(Self::Unmonitorable),
            CoreFaultModeStatus::RemovedInAllocation => Ok(Self::RemovedInAllocation),
            _ => Err(range_error("unsupported FaultModeStatus value")),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AraimDetailedResultJs {
    result: AraimResultJs,
    mode_statuses: Vec<u32>,
}

/// Run the default ARAIM MHSS algorithm (two-pass EU-US WG-C Reference ADD
/// v3.1) using the caller's `maxFaultOrder`.
///
/// `geometry.rows` contains satellite IDs, ECEF line-of-sight unit vectors,
/// optional constellation labels, and elevations in radians. `receiver` is WGS84
/// geodetic radians plus ellipsoidal height meters. `ism` contains
/// constellation defaults and optional satellite overrides. Satellite models may
/// provide paired `effectiveSigmaIntM` and `effectiveSigmaAccM` fields; omit both
/// to let the core derive them from elevation. `allocation` may be omitted to use
/// `araimLpv200Allocation()`. Returned `hplM`, `vplM`, `sigmaAccHM`,
/// `sigmaAccVM`, `emtM`, and per-mode ENU arrays are meters.
///
/// The results are exact for the given doubles and rounded once: `vplM` is the
/// smallest double at which the integrity equation holds, `hplM` is rounded up,
/// and all other numbers are rounded to the nearest double. They do not depend on
/// the order of the satellites. `available` is false and the levels are infinite
/// if the integrity allocation cannot be met.
///
/// The call blocks the thread, and its time grows with the number of fault modes;
/// the README has times. A list of fault modes that no memory can be reserved for
/// throws `Error` with `detail.kind = "numericalFailure"`.
///
/// Input limits:
/// - Effective integrity and accuracy range sigmas must lie in `[1e-30, 1e30]` m
///   (`sigmaUraM <= 1e30` m), with largest-to-smallest integrity and accuracy
///   sigma ratios across the geometry each at most `1e15`, nominal biases `bNomM`
///   in `[0, 1e30]` m, and fault probabilities (`pSat`, `pConst`) equal to `0` or
///   in `[1e-100, 1)`; values outside these bounds throw `Error` with
///   `detail.kind = "invalidIsm"`.
/// - An accuracy sigma above the integrity sigma of the same satellite throws
///   `Error` with `detail.kind = "invalidIsm"`.
/// - Integrity and continuity allocations (`phmiTotal`, `phmiVert`, `phmiHor`,
///   `pfaVert`, `pfaHor`, `pThresholdUnmonitored`, `pEmt`) must be `0` where
///   allowed (disabled axis, not both `phmiVert` and `phmiHor` zero; zero
///   `pThresholdUnmonitored` or `pEmt`; or zero `pfaVert`/`pfaHor` when no fault
///   modes are monitored) or in `[1e-100, 1)`, with `phmiTotal > 0`; values
///   outside these bounds throw `Error` with `detail.kind = "invalidAllocation"`.
#[wasm_bindgen(js_name = araim)]
pub fn araim(geometry: JsValue, ism: JsValue, allocation: JsValue) -> Result<JsValue, JsValue> {
    let geometry = parse_geometry(geometry)?;
    let ism = parse_ism(ism)?;
    let allocation = parse_allocation(allocation)?;
    let result = core_araim(&geometry, &ism, &allocation).map_err(araim_error)?;
    to_js(&result_from_core(result))
}

/// Run the selected ARAIM MHSS algorithm.
///
/// Results are exact and rounded once, as described on `araim`; the levels of
/// `AraimAlgorithm.AddFirstPass` are rounded to the nearest double.
///
/// Enforces the same ISM range/bias/probability limits (`detail.kind = "invalidIsm"`)
/// and integrity/continuity allocation limits (`detail.kind = "invalidAllocation"`)
/// documented on `araim`.
#[wasm_bindgen(js_name = araimWithAlgorithm, unchecked_return_type = "AraimResult")]
pub fn araim_with_algorithm(
    #[wasm_bindgen(unchecked_param_type = "AraimGeometry")] geometry: JsValue,
    #[wasm_bindgen(unchecked_param_type = "AraimIsm")] ism: JsValue,
    #[wasm_bindgen(unchecked_param_type = "AraimAllocation | null | undefined")]
    allocation: JsValue,
    #[wasm_bindgen(unchecked_param_type = "AraimAlgorithm")] algorithm: f64,
) -> Result<JsValue, JsValue> {
    let geometry = parse_geometry(geometry)?;
    let ism = parse_ism(ism)?;
    let allocation = parse_allocation(allocation)?;
    let algorithm = parse_algorithm(algorithm)?;
    let result =
        core_araim_with_algorithm(&geometry, &ism, &allocation, algorithm).map_err(araim_error)?;
    to_js(&result_from_core(result))
}

/// Run the selected ARAIM MHSS algorithm and report per-mode disposition.
///
/// Results are exact and rounded once, as described on `araim`; the levels of
/// `AraimAlgorithm.AddFirstPass` are rounded to the nearest double.
///
/// Enforces the same ISM range/bias/probability limits (`detail.kind = "invalidIsm"`)
/// and integrity/continuity allocation limits (`detail.kind = "invalidAllocation"`)
/// documented on `araim`.
#[wasm_bindgen(js_name = araimDetailed, unchecked_return_type = "AraimDetailedResult")]
pub fn araim_detailed(
    #[wasm_bindgen(unchecked_param_type = "AraimGeometry")] geometry: JsValue,
    #[wasm_bindgen(unchecked_param_type = "AraimIsm")] ism: JsValue,
    #[wasm_bindgen(unchecked_param_type = "AraimAllocation | null | undefined")]
    allocation: JsValue,
    #[wasm_bindgen(unchecked_param_type = "AraimAlgorithm")] algorithm: f64,
) -> Result<JsValue, JsValue> {
    let geometry = parse_geometry(geometry)?;
    let ism = parse_ism(ism)?;
    let allocation = parse_allocation(allocation)?;
    let algorithm = parse_algorithm(algorithm)?;
    let detailed =
        core_araim_detailed(&geometry, &ism, &allocation, algorithm).map_err(araim_error)?;
    let mode_statuses = detailed
        .mode_statuses
        .into_iter()
        .map(|status| FaultModeStatus::try_from(status).map(|value| value as u32))
        .collect::<Result<Vec<_>, _>>()?;
    to_js(&AraimDetailedResultJs {
        result: result_from_core(detailed.result),
        mode_statuses,
    })
}

#[wasm_bindgen(typescript_custom_section)]
const ARAIM_DETAILED_TYPES: &str = r#"
/** ARAIM result with per-mode disposition aligned by index with `result.faultModes`. */
export interface AraimDetailedResult {
    result: AraimResult;
    modeStatuses: FaultModeStatus[];
}
"#;
