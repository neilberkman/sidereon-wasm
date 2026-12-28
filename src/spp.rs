//! Single-point positioning. Marshals one idiomatic JS request object into the
//! core `SolveInputs` and returns the reference `ReceiverSolution`. The solve is
//! `sidereon::solve_spp` under the public default policy, unchanged.

use std::collections::{BTreeMap, BTreeSet};
use std::str::FromStr;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

use sidereon_core::astro::math::least_squares::Status as SolveStatus;
use sidereon_core::astro::time::{
    timescale_offset_at_s, ExactEpoch, RtklibEpoch as CoreRtklibEpoch, TimeScale as CoreTimeScale,
};
use sidereon_core::atmosphere::NequickGArithmetic;
use sidereon_core::ephemeris::BroadcastEphemeris as CoreBroadcastStore;
use sidereon_core::estimation::{EstimateError, EstimateInput, EstimateOutput, Technique};
use sidereon_core::positioning::{
    solve_spp_from_rinex_obs_exact_with_policy as core_solve_spp_from_rinex_obs_exact_with_policy,
    solve_with_doppler_velocity_with_policy as core_solve_with_doppler_velocity_with_policy,
    solve_with_exact_epoch_and_policy,
    solve_with_placement_pseudoranges_and_policy as core_solve_with_placement_pseudoranges_and_policy,
    solve_with_policy, solve_with_solver_and_policy,
    spp_inputs_from_rinex_obs as core_spp_inputs_from_rinex_obs, AppliedIonosphere, Corrections,
    DopplerEarthRotation as CoreDopplerEarthRotation, DopplerObservation,
    DopplerVelocityOptions as CoreDopplerVelocityOptions, EphemerisSource, ExactSolveInputs,
    GalileoNequickCoeffs, KlobucharCoeffs, NequickGArithmeticSource, Observation, PseudorangeCode,
    QzssClock, ReceiverSolution, RejectionReason, RinexSppAssemblySource,
    RinexSppEpochInputs as CoreRinexSppEpochInputs, RinexSppEpochSolution,
    RinexSppOptions as CoreRinexSppOptions, RobustConfig, RtcmSppEpochInputs, SolveInputs,
    SolvePolicy, SolvePolicyError, SppDopplerSolution as CoreSppDopplerSolution,
    SppPlacementOptions as CoreSppPlacementOptions, SurfaceMet, TroposphereModel, DEFAULT_HUBER_K,
    DEFAULT_ROBUST_MAX_OUTER, DEFAULT_ROBUST_OUTER_TOL_M, DEFAULT_ROBUST_SCALE_FLOOR_M,
    DEFAULT_WITH_GEODETIC,
};
use sidereon_core::ppp_corrections::CivilDateTime;
use sidereon_core::quality::SolutionValidationOptions;
use sidereon_core::rinex::observations::{
    ObsEpochTime as CoreObsEpochTime, SignalPolicy as CoreSignalPolicy,
};
use sidereon_core::sbas::{SbasIgp, SbasIonoGrid};
use sidereon_core::ssr::{MissingCorrectionAction, SsrCorrectedEphemeris, SsrFallbackPolicy};
use sidereon_core::{GnssSatelliteId, GnssSystem};

use crate::dop::Dop;
use crate::ephemeris_source::{AnySource, AssemblyCall, EphemerisSource as JsEphemerisSource};
use crate::error::{
    engine_error, enum_arg, fits_memory, index_arg, range_error, reject_unknown_keys,
    reject_unused, stated, type_error, typed_error, u8_arg,
};
use crate::estimation_strategy::estimate;
use crate::frames::{ExactEpochValue, RtklibEpoch, TimeScale};
use crate::geometry_quality::GeometryQuality;
use crate::ionosphere::NequickGArithmeticInput;
use crate::marshal::{mat3_flat, same_second};
use crate::observables::VelocitySolution;
use crate::positioning_error::{
    detail_to_js, positioning_error, rinex_spp_detail, solve_policy_detail, PositioningErrorDetail,
};
use crate::rinex_nav::BroadcastEphemeris;
use crate::rinex_obs::RinexObs;
use crate::ssr::SsrCorrectionStore;

fn to_js<T: Serialize>(value: &T) -> Result<JsValue, JsValue> {
    value
        .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
        .map_err(|e| engine_error(format!("failed to serialize result: {e}")))
}

/// One constellation's time DOP: `{ system: "gps", tdop: 1.23 }`.
#[derive(Serialize)]
struct SystemTdopJs {
    system: String,
    tdop: f64,
}

fn system_label(system: GnssSystem) -> &'static str {
    system.as_str()
}

/// The label a rejected satellite's reason crosses as. Selection tests the
/// reasons in the order the core documents on `RejectionReason` and reports the
/// first that applies.
pub(crate) fn rejection_reason_label(reason: RejectionReason) -> &'static str {
    match reason {
        RejectionReason::NonFinitePseudorange => "nonFinitePseudorange",
        RejectionReason::NonPositivePseudorange => "nonPositivePseudorange",
        RejectionReason::NoEphemeris => "noEphemeris",
        RejectionReason::SsrCorrectionExceedsLimit(_) => "ssrCorrectionExceedsLimit",
        RejectionReason::LowElevation => "lowElevation",
        RejectionReason::SbasWithdrawn => "sbasWithdrawn",
        RejectionReason::SbasIonoUncovered => "sbasIonoUncovered",
        RejectionReason::IonosphereCarrierUnresolved => "ionosphereCarrierUnresolved",
    }
}

/// One satellite left out of a solve: `{ satelliteId: "R01", reason }`, plus
/// `ssrCorrectionSize` when the reason is `"ssrCorrectionExceedsLimit"`.
#[derive(Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RejectedSatJs {
    pub(crate) satellite_id: String,
    pub(crate) reason: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) ssr_correction_size: Option<crate::ssr::SsrCorrectionSizeJs>,
}

impl From<&sidereon_core::positioning::RejectedSat> for RejectedSatJs {
    fn from(row: &sidereon_core::positioning::RejectedSat) -> Self {
        Self {
            satellite_id: row.satellite_id.to_string(),
            reason: rejection_reason_label(row.reason),
            ssr_correction_size: match row.reason {
                RejectionReason::SsrCorrectionExceedsLimit(size) => Some(size.into()),
                _ => None,
            },
        }
    }
}

/// One pseudorange observation: `{ satelliteId: "G01", pseudorangeM: 2.3e7 }`.
#[derive(Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
struct ObservationInput {
    satellite_id: String,
    pseudorange_m: f64,
    #[serde(default, rename = "nequickGArithmetic")]
    _nequick_g_arithmetic: crate::ionosphere::MisplacedNequickGArithmetic,
}

/// One Doppler observation: `{ satelliteId, dopplerHz, carrierHz, satClockDriftSS? }`.
#[derive(Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
struct DopplerObservationInput {
    satellite_id: String,
    doppler_hz: f64,
    carrier_hz: f64,
    #[serde(default)]
    sat_clock_drift_s_s: f64,
    #[serde(default, rename = "nequickGArithmetic")]
    _nequick_g_arithmetic: crate::ionosphere::MisplacedNequickGArithmetic,
}

/// Boolean correction switches. An omitted switch is that of
/// [`Corrections::default`], which is on.
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct CorrectionsInput {
    pub(crate) ionosphere: Option<bool>,
    pub(crate) troposphere: Option<bool>,
    #[serde(default, rename = "nequickGArithmetic")]
    _nequick_g_arithmetic: crate::ionosphere::MisplacedNequickGArithmetic,
}

/// GPS or BeiDou Klobuchar ionosphere coefficients.
#[derive(Deserialize, Serialize, Clone, Copy)]
pub(crate) struct KlobucharInput {
    #[serde(deserialize_with = "crate::exact::vec4")]
    alpha: [f64; 4],
    #[serde(deserialize_with = "crate::exact::vec4")]
    beta: [f64; 4],
    #[serde(default, rename = "nequickGArithmetic", skip_serializing)]
    _nequick_g_arithmetic: crate::ionosphere::MisplacedNequickGArithmetic,
}

/// The GPS Klobuchar coefficients of 2004-01-01, which RTKLIB takes where it has none.
/// A solve does not take them by itself; state them as `klobuchar` to use them.
#[wasm_bindgen(
    js_name = klobucharGps20040101,
    unchecked_return_type = "{ alpha: Vec4; beta: Vec4 }"
)]
pub fn klobuchar_gps_2004_01_01() -> Result<JsValue, JsValue> {
    crate::error::to_plain_js(
        &KlobucharInput::from(KlobucharCoeffs::GPS_2004_01_01),
        "the Klobuchar coefficients",
    )
}

/// The GPS set of a request, or the mark of the engine for none: a solve then takes
/// that of the navigation product.
pub(crate) fn gps_set(stated: Option<KlobucharInput>) -> KlobucharCoeffs {
    stated.map_or(KlobucharCoeffs::UNSTATED, Into::into)
}

impl From<KlobucharInput> for KlobucharCoeffs {
    fn from(value: KlobucharInput) -> Self {
        Self {
            alpha: value.alpha,
            beta: value.beta,
        }
    }
}

impl From<KlobucharCoeffs> for KlobucharInput {
    fn from(value: KlobucharCoeffs) -> Self {
        Self {
            alpha: value.alpha,
            beta: value.beta,
            _nequick_g_arithmetic: Default::default(),
        }
    }
}

pub(crate) fn nequick_input<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<GalileoNequickCoeffs>, D::Error> {
    struct Coefficients([f64; 3]);
    impl<'de> Deserialize<'de> for Coefficients {
        fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            crate::exact::vec3(deserializer).map(Self)
        }
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    enum Word {
        GpsKlobuchar,
    }
    enum Stated {
        Word(Word),
        Coefficients(Coefficients),
    }
    crate::decode::decode_by_type!(Stated, "three coefficients or \"gpsKlobuchar\"", is_text => Word, is_list => Coefficients);

    Ok(
        Option::<Stated>::deserialize(deserializer)?.map(|stated| match stated {
            Stated::Word(Word::GpsKlobuchar) => GalileoNequickCoeffs::USE_GPS_KLOBUCHAR,
            Stated::Coefficients(Coefficients([ai0, ai1, ai2])) => {
                GalileoNequickCoeffs { ai0, ai1, ai2 }
            }
        }),
    )
}

/// `SppRequest.galileoNequick` of assembled inputs.
#[derive(Serialize)]
#[serde(untagged)]
enum GalileoNequickObject {
    Word(&'static str),
    Coefficients([f64; 3]),
}

impl From<GalileoNequickCoeffs> for GalileoNequickObject {
    fn from(value: GalileoNequickCoeffs) -> Self {
        if value == GalileoNequickCoeffs::USE_GPS_KLOBUCHAR {
            Self::Word("gpsKlobuchar")
        } else {
            Self::Coefficients([value.ai0, value.ai1, value.ai2])
        }
    }
}

/// Surface meteorology for the troposphere model.
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SurfaceMetInput {
    pub(crate) pressure_hpa: f64,
    pub(crate) temperature_k: f64,
    pub(crate) relative_humidity: f64,
    #[serde(default, rename = "nequickGArithmetic", skip_serializing)]
    _nequick_g_arithmetic: crate::ionosphere::MisplacedNequickGArithmetic,
}

impl From<&SurfaceMetInput> for SurfaceMet {
    fn from(met: &SurfaceMetInput) -> Self {
        Self {
            pressure_hpa: met.pressure_hpa,
            temperature_k: met.temperature_k,
            relative_humidity: met.relative_humidity,
        }
    }
}

/// The weather that a request states under `name`, or the mark of the engine for
/// none. Three zeros are that mark and no weather, so a caller who states them is
/// refused unless the `troposphere` correction is stated as off.
pub(crate) fn surface_met(
    name: &str,
    stated: Option<SurfaceMet>,
    troposphere: Option<bool>,
) -> Result<SurfaceMet, JsValue> {
    if stated == Some(SurfaceMet::UNSTATED) && troposphere != Some(false) {
        return Err(range_error(&format!(
            "{name}.pressureHpa must be finite and positive: leave the weather out to state none"
        )));
    }
    Ok(stated.unwrap_or(SurfaceMet::UNSTATED))
}

/// Opt-in Huber/IRLS robust-reweighting tuning. The presence of the `robust` key
/// on the request enables the core outer reweighting loop; every field is
/// optional and falls back to the engine default ([`RobustConfig::default`]), so
/// `robust: {}` enables it at the engine-default tuning.
#[derive(Deserialize, Serialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct RobustInput {
    pub(crate) huber_k: Option<f64>,
    pub(crate) scale_floor_m: Option<f64>,
    pub(crate) max_outer: Option<usize>,
    pub(crate) outer_tol_m: Option<f64>,
    #[serde(default, rename = "nequickGArithmetic", skip_serializing)]
    _nequick_g_arithmetic: crate::ionosphere::MisplacedNequickGArithmetic,
}

impl RobustInput {
    /// Resolve to a core [`RobustConfig`], filling each absent field from the
    /// engine default and rejecting an out-of-domain tuning value at the boundary
    /// with a `RangeError` (the JS class for a bad numeric range), so a malformed
    /// knob never reaches the solver.
    pub(crate) fn to_config(&self) -> Result<RobustConfig, JsValue> {
        let huber_k = self.huber_k.unwrap_or(DEFAULT_HUBER_K);
        let scale_floor_m = self.scale_floor_m.unwrap_or(DEFAULT_ROBUST_SCALE_FLOOR_M);
        let outer_tol_m = self.outer_tol_m.unwrap_or(DEFAULT_ROBUST_OUTER_TOL_M);
        let max_outer = self.max_outer.unwrap_or(DEFAULT_ROBUST_MAX_OUTER);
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
        let mut cfg = RobustConfig::default();
        cfg.huber_k = huber_k;
        cfg.scale_floor_m = scale_floor_m;
        cfg.max_outer = max_outer;
        cfg.outer_tol_m = outer_tol_m;
        Ok(cfg)
    }
}

/// One SBAS ionospheric grid point accepted in `SppRequest.sbasIono` and
/// `FdeRequest.sbasIono`, matching the shape emitted by `SbasCorrectionStore.ionoGrid`.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SbasIgpInput {
    lat_deg: f64,
    lon_deg: f64,
    vertical_delay_m: f64,
    give_variance_m2: Option<f64>,
    t0_j2000_s: f64,
    #[serde(default, rename = "nequickGArithmetic")]
    _nequick_g_arithmetic: crate::ionosphere::MisplacedNequickGArithmetic,
}

#[wasm_bindgen(typescript_custom_section)]
const TS_SPP_V47: &str = r#"
export type DopplerEarthRotationLike =
  | DopplerEarthRotation
  | "rtklibResdop"
  | "rangeDerivative";

/** Further properties are ignored, and so is a misspelled optional one. */
export interface SppDopplerObservation {
  satelliteId: string;
  dopplerHz: number;
  carrierHz: number;
  satClockDriftSS?: number | null;
}

export interface DopplerVelocityOptions {
  earthRotation?: DopplerEarthRotationLike | null;
}

export interface SppPlacementOptions {
  pseudorangesM: Record<string, number> | Array<[string, number]>;
  beidouIfBiasCorrected?: boolean | null;
}
"#;

/// Earth-rotation (Sagnac) range-rate sign convention for placed Doppler velocity solves.
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DopplerEarthRotation {
    /// RTKLIB demo5 `resdop` convention. Its sign of the Earth-rotation term
    /// leaves an error of about 10 mm/s in the velocity.
    RtklibResdop = 0,
    /// First-order time derivative of the `geodist` Earth-rotation range term
    /// (the default).
    RangeDerivative = 1,
}

impl From<DopplerEarthRotation> for CoreDopplerEarthRotation {
    fn from(mode: DopplerEarthRotation) -> Self {
        match mode {
            DopplerEarthRotation::RtklibResdop => Self::RtklibResdop,
            DopplerEarthRotation::RangeDerivative => Self::RangeDerivative,
        }
    }
}

const DOPPLER_EARTH_ROTATIONS: &[CoreDopplerEarthRotation] = &[
    CoreDopplerEarthRotation::RtklibResdop,
    CoreDopplerEarthRotation::RangeDerivative,
];

/// Stable camelCase string label for a [`DopplerEarthRotation`] value.
#[wasm_bindgen(js_name = dopplerEarthRotationLabel)]
pub fn doppler_earth_rotation_label(
    #[wasm_bindgen(unchecked_param_type = "DopplerEarthRotation")] mode: f64,
) -> Result<String, JsValue> {
    let mode = enum_arg(
        mode,
        "mode",
        "DopplerEarthRotation",
        DOPPLER_EARTH_ROTATIONS,
    )?;
    Ok(match mode {
        CoreDopplerEarthRotation::RtklibResdop => "rtklibResdop",
        CoreDopplerEarthRotation::RangeDerivative => "rangeDerivative",
        _ => "rtklibResdop",
    }
    .to_owned())
}

const SBAS_IONO_PLAIN_KEYS: &[&str] = &["iodi", "igps", "varianceModel", "unavailableIgps"];
const SBAS_IGP_KEYS: &[&str] = &[
    "latDeg",
    "lonDeg",
    "verticalDelayM",
    "giveVarianceM2",
    "t0J2000S",
];

/// Parse optional `request.sbasIono` from a raw JS request object, accepting
/// either a live [`crate::sbas::SbasIonoGrid`] handle (preserving internal band
/// tables and unavailable IGPs without consuming the handle) or a plain
/// `SbasIonoGridInput` object.
pub(crate) fn parse_sbas_iono_from_request(
    request: &JsValue,
) -> Result<Option<SbasIonoGrid>, JsValue> {
    if !request.is_object() || request.is_null() || js_sys::Array::is_array(request) {
        return Ok(None);
    }
    let raw = js_sys::Reflect::get(request, &JsValue::from_str("sbasIono"))?;
    if raw.is_undefined() || raw.is_null() {
        return Ok(None);
    }
    if let Some(grid) = crate::sbas::clone_sbas_iono_grid_from_js(&raw)? {
        return Ok(Some(grid));
    }
    reject_unknown_keys(&raw, "SbasIonoGridInput", SBAS_IONO_PLAIN_KEYS)?;
    let unavailable = js_sys::Reflect::get(&raw, &JsValue::from_str("unavailableIgps"))?;
    if !unavailable.is_undefined() && !unavailable.is_null() {
        if !js_sys::Array::is_array(&unavailable) {
            return Err(type_error("sbasIono.unavailableIgps must be an array"));
        }
        if unavailable.unchecked_ref::<js_sys::Array>().length() > 0 {
            return Err(type_error(
                "sbasIono plain object with non-empty unavailableIgps cannot preserve band tables and unavailable IGPs; pass the SbasIonoGrid handle directly",
            ));
        }
    }
    let iodi_val = js_sys::Reflect::get(&raw, &JsValue::from_str("iodi"))?;
    let iodi = if iodi_val.is_undefined() || iodi_val.is_null() {
        0
    } else {
        let num = iodi_val
            .as_f64()
            .ok_or_else(|| type_error("sbasIono.iodi must be a number"))?;
        u8_arg(num, "sbasIono.iodi")?
    };
    let igps_val = js_sys::Reflect::get(&raw, &JsValue::from_str("igps"))?;
    if !js_sys::Array::is_array(&igps_val) {
        return Err(type_error("sbasIono.igps must be an array of SbasIgpInput"));
    }
    let arr = igps_val.unchecked_into::<js_sys::Array>();
    let mut igps = Vec::with_capacity(arr.length() as usize);
    for i in 0..arr.length() {
        let item = arr.get(i);
        reject_unknown_keys(&item, &format!("sbasIono.igps[{i}]"), SBAS_IGP_KEYS)?;
        let p: SbasIgpInput = crate::decode::part_from_value(item)
            .map_err(|e| type_error(&format!("invalid sbasIono.igps[{i}]: {e}")))?;
        let igp = SbasIgp {
            lat_deg: p.lat_deg,
            lon_deg: p.lon_deg,
            vertical_delay_m: p.vertical_delay_m,
            give_variance_m2: p.give_variance_m2,
            t0_j2000_s: p.t0_j2000_s,
        };
        crate::sbas::validate_sbas_igp(&format!("sbasIono.igps[{i}]"), &igp)?;
        igps.push(igp);
    }
    let variance_model_val = js_sys::Reflect::get(&raw, &JsValue::from_str("varianceModel"))?;
    let variance_model = crate::sbas::parse_variance_model_js(variance_model_val)?;
    let mut grid = SbasIonoGrid::new(igps, iodi);
    if let Some(model) = variance_model {
        grid = grid.with_variance_model(model);
    }
    Ok(Some(grid))
}

/// The full SPP request. `observations`, `tRxJ2000S`, `tRxSecondOfDayS`, and
/// `dayOfYear` are required; the rest carry engine-standard defaults.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SppRequest {
    // `epochIndex` comes with the rows of `sppInputsFromRinexObs`.
    #[serde(default, rename = "epochIndex")]
    _epoch_index: crate::decode::ReadElsewhere,
    #[serde(default, rename = "sbasIono")]
    _sbas_iono: crate::decode::ReadElsewhere,
    observations: Vec<ObservationInput>,
    t_rx_j2000_s: f64,
    t_rx_second_of_day_s: f64,
    day_of_year: f64,
    epoch: Option<RinexSppEpochTimeObject>,
    #[serde(default, deserialize_with = "crate::exact::vec4")]
    initial_guess: [f64; 4],
    #[serde(default)]
    corrections: CorrectionsInput,
    klobuchar: Option<KlobucharInput>,
    beidou_klobuchar: Option<KlobucharInput>,
    #[serde(default, deserialize_with = "nequick_input")]
    galileo_nequick: Option<GalileoNequickCoeffs>,
    /// `"exact"` (default) or `"fast"`: how the solve evaluates NeQuick-G where
    /// `galileoNequick` selects it. `"fast"` without NeQuick-G is refused.
    nequick_g_arithmetic: Option<NequickGArithmeticInput>,
    met: Option<SurfaceMetInput>,
    /// GLONASS FDMA channel numbers as `[slot, channel]` pairs, e.g.
    /// `[[1, 1], [2, -4]]`: each `slot` is the GLONASS satellite slot/PRN and
    /// each `channel` the FDMA frequency channel `k` (the allocation is
    /// `[-7, +6]`). Absent or empty is correct for any solve with no GLONASS
    /// observation. With the ionosphere correction on, a GLONASS observation
    /// with no channel here, or a channel outside the allocation, has no carrier
    /// to scale the delay to: the engine leaves that satellite out, reports it
    /// in `rejectedSats` as `"ionosphereCarrierUnresolved"`, and solves the rest
    /// of the epoch.
    #[serde(default)]
    glonass_channels: Vec<(u8, i8)>,
    with_geodetic: Option<bool>,
    /// Opt-in Huber/IRLS robust reweighting. Absent runs the static
    /// elevation-weighted reference solve byte-identically; present routes through
    /// the core `SolveInputs.robust` outer reweighting loop. Shared by the SP3,
    /// broadcast-only, and fallback paths, since it is a property of the solve
    /// inputs.
    #[serde(default)]
    robust: Option<RobustInput>,
    /// Cold-start convergence-basin widening: the number of near-surface
    /// golden-spiral seeds the core `SolvePolicy` tries (plus the caller's
    /// `initialGuess`), selecting the best redundant converged fix. Absent is the
    /// single exact solve from `initialGuess`. Honored only on the SP3 `solveSpp`
    /// path (the policy-bearing core entry), not the broadcast/fallback paths.
    #[serde(default)]
    coarse_search_seeds: Option<usize>,
    /// Optional positive PDOP ceiling applied by the core `SolvePolicy` solution
    /// validation: a fix whose geometry is rank-deficient or exceeds this ceiling
    /// is refused with an `Error`. Honored only on the SP3 `solveSpp` path.
    #[serde(default)]
    max_pdop: Option<f64>,
    max_gdop: Option<f64>,
    #[serde(default)]
    min_plausible_radius_m: Option<f64>,
    #[serde(default)]
    max_plausible_radius_m: Option<f64>,
    #[serde(default)]
    max_converged_residual_rms_m: Option<f64>,
    #[serde(default)]
    validation: Option<SolutionValidationInput>,
    /// Which code the pseudoranges are: `"singleFrequency"` (the default) or
    /// `"ionosphereFree"`. The broadcast single-frequency group delay (GPS and
    /// QZSS TGD, Galileo BGD, BeiDou TGD1) applies to single-frequency code only,
    /// as RTKLIB `prange` applies it; a source without a group delay, such as
    /// SP3, is unaffected.
    #[serde(default)]
    pseudorange_code: PseudorangeCodeInput,
    qzss_clock: Option<QzssClockInput>,
    troposphere_model: Option<TroposphereModelInput>,
}

/// The JS spelling of the core [`PseudorangeCode`], shared by every request
/// that builds [`SolveInputs`].
#[derive(Deserialize, Clone, Copy, Default)]
#[serde(rename_all = "camelCase")]
pub(crate) enum PseudorangeCodeInput {
    #[default]
    SingleFrequency,
    IonosphereFree,
}

impl From<PseudorangeCodeInput> for PseudorangeCode {
    fn from(code: PseudorangeCodeInput) -> Self {
        match code {
            PseudorangeCodeInput::SingleFrequency => PseudorangeCode::SingleFrequency,
            PseudorangeCodeInput::IonosphereFree => PseudorangeCode::IonosphereFree,
        }
    }
}

#[derive(Deserialize, Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) enum QzssClockInput {
    Gps,
    Separate,
}

impl Default for QzssClockInput {
    fn default() -> Self {
        QzssClock::default().into()
    }
}

impl From<QzssClockInput> for QzssClock {
    fn from(value: QzssClockInput) -> Self {
        match value {
            QzssClockInput::Gps => Self::Gps,
            QzssClockInput::Separate => Self::Separate,
        }
    }
}

impl From<QzssClock> for QzssClockInput {
    fn from(value: QzssClock) -> Self {
        match value {
            QzssClock::Gps => Self::Gps,
            QzssClock::Separate => Self::Separate,
        }
    }
}

#[derive(Deserialize, Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) enum TroposphereModelInput {
    Rtklib,
    SaastamoinenNiell,
}

impl CorrectionsInput {
    pub(crate) fn to_core(&self) -> Corrections {
        let default = Corrections::default();
        Corrections {
            ionosphere: self.ionosphere.unwrap_or(default.ionosphere),
            troposphere: self.troposphere.unwrap_or(default.troposphere),
        }
    }
}

fn no_weather() -> [SurfaceMet; 1] {
    [SurfaceMet::UNSTATED]
}

/// Refuse a fast NeQuick-G where the solve evaluates none.
pub(crate) fn reject_unused_arithmetic(arithmetic: NequickGArithmetic) -> Result<(), JsValue> {
    reject_unused(
        "a solve that does not evaluate NeQuick-G",
        &[stated(
            "nequickGArithmetic",
            Some(arithmetic),
            &[NequickGArithmetic::default()],
        )],
    )
}

/// Refuse weather where the troposphere model is that of RTKLIB.
pub(crate) fn reject_unread_weather(met: SurfaceMet) -> Result<(), JsValue> {
    reject_unused(
        "troposphereModel \"rtklib\", which does not read the weather",
        &[stated("met", Some(met), &no_weather())],
    )
}

/// Whether the solve of `inputs` at `receive_j2000_s` over `source` evaluates NeQuick-G
/// where it has Galileo satellites. One that takes the SBAS grid of the source does not.
pub(crate) fn evaluates_nequick(
    inputs: &SolveInputs,
    source: &dyn EphemerisSource,
    receive_j2000_s: f64,
) -> bool {
    let states_no_set = |set: KlobucharCoeffs| set == KlobucharCoeffs::UNSTATED;
    let takes_grid = states_no_set(inputs.klobuchar)
        && inputs.beidou_klobuchar.is_none_or(states_no_set)
        && inputs.galileo_nequick.is_none()
        && source
            .sbas_iono_grid_at_gpst_j2000_s(receive_j2000_s)
            .is_some();
    !takes_grid && evaluates_nequick_of_product(inputs, source, receive_j2000_s)
}

/// As [`evaluates_nequick`], for a solve that takes the coefficients of the navigation
/// product of `source` and not its grid.
pub(crate) fn evaluates_nequick_of_product(
    inputs: &SolveInputs,
    source: &dyn EphemerisSource,
    receive_j2000_s: f64,
) -> bool {
    inputs.corrections.ionosphere
        && inputs.sbas_iono.is_none()
        && match inputs.galileo_nequick {
            Some(stated) => stated != GalileoNequickCoeffs::USE_GPS_KLOBUCHAR,
            None => source
                .broadcast_ionosphere_at_gpst_j2000_s(receive_j2000_s)
                .galileo
                .is_some(),
        }
}

/// Refuse what the applied corrections of one epoch do not read: the coefficients
/// of other ionosphere models beside an SBAS grid, and weather with the
/// troposphere model of RTKLIB.
pub(crate) fn reject_unread_data(inputs: &SolveInputs) -> Result<(), JsValue> {
    if inputs.corrections.ionosphere && inputs.sbas_iono.is_some() {
        let zero = KlobucharCoeffs::UNSTATED;
        reject_unused(
            "sbasIono, whose grid gives the ionosphere delay of every satellite",
            &[
                stated("klobuchar", Some(inputs.klobuchar), &[zero]),
                stated("beidouKlobuchar", inputs.beidou_klobuchar, &[zero]),
                stated("galileoNequick", inputs.galileo_nequick, &[]),
            ],
        )?;
    }
    if inputs.corrections.troposphere && inputs.troposphere_model == TroposphereModel::Rtklib {
        reject_unread_weather(inputs.met)?;
    }
    Ok(())
}

impl Default for TroposphereModelInput {
    fn default() -> Self {
        TroposphereModel::default().into()
    }
}

impl From<TroposphereModelInput> for TroposphereModel {
    fn from(value: TroposphereModelInput) -> Self {
        match value {
            TroposphereModelInput::Rtklib => Self::Rtklib,
            TroposphereModelInput::SaastamoinenNiell => Self::SaastamoinenNiell,
        }
    }
}

impl From<TroposphereModel> for TroposphereModelInput {
    fn from(value: TroposphereModel) -> Self {
        match value {
            TroposphereModel::Rtklib => Self::Rtklib,
            TroposphereModel::SaastamoinenNiell => Self::SaastamoinenNiell,
        }
    }
}

/// The JS label of how a solve ended: the engine variant's name. The first four
/// end a single trust-region solve; `"SelectionSettled"` (converged),
/// `"OuterBudgetExhausted"` and `"OuterOscillation"` (not converged) end an SPP
/// or static solve as a whole.
pub(crate) fn solve_status_label(status: SolveStatus) -> &'static str {
    match status {
        SolveStatus::GradientTolerance => "GradientTolerance",
        SolveStatus::CostTolerance => "CostTolerance",
        SolveStatus::StepTolerance => "StepTolerance",
        SolveStatus::MaxEvaluations => "MaxEvaluations",
        SolveStatus::SelectionSettled => "SelectionSettled",
        SolveStatus::OuterBudgetExhausted => "OuterBudgetExhausted",
        SolveStatus::OuterOscillation => "OuterOscillation",
    }
}

/// How an SPP solve ran and ended.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SppMetadataJs {
    iterations: usize,
    converged: bool,
    status: &'static str,
    outer_iterations: usize,
    final_robust_scale_m: Option<f64>,
    ionosphere_applied: bool,
    troposphere_applied: bool,
    used_count: usize,
    systems: Vec<&'static str>,
    ionosphere_models: Vec<AppliedIonosphereJs>,
}

/// The ionosphere model that corrected the satellites of one system.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct AppliedIonosphereJs {
    system: &'static str,
    model: &'static str,
}

/// The model of each system of a solution, in the order of the engine.
pub(crate) fn applied_ionosphere(solution: &ReceiverSolution) -> Vec<AppliedIonosphereJs> {
    solution
        .ionosphere_models
        .iter()
        .map(|(system, model)| AppliedIonosphereJs {
            system: system.as_str(),
            model: applied_ionosphere_label(*model),
        })
        .collect()
}

fn applied_ionosphere_label(model: AppliedIonosphere) -> &'static str {
    match model {
        AppliedIonosphere::GpsKlobuchar => "gpsKlobuchar",
        AppliedIonosphere::BeidouKlobuchar => "beidouKlobuchar",
        AppliedIonosphere::NequickG => "nequickG",
        AppliedIonosphere::QzssWideAreaKlobuchar => "qzssWideAreaKlobuchar",
        AppliedIonosphere::QzssJapanAreaKlobuchar => "qzssJapanAreaKlobuchar",
        AppliedIonosphere::NavicKlobuchar => "navicKlobuchar",
        AppliedIonosphere::SbasGrid => "sbasGrid",
        _ => "unknown",
    }
}

impl SppRequest {
    /// `eph` with the NeQuick-G arithmetic of this request.
    fn source<'a, S: ?Sized>(&self, eph: &'a S) -> NequickGArithmeticSource<'a, S> {
        NequickGArithmeticSource::new(eph, self.arithmetic())
    }

    fn arithmetic(&self) -> NequickGArithmetic {
        self.nequick_g_arithmetic.unwrap_or_default().into()
    }
}

/// The JS label of a UT1 departure a permissive UT1 policy accepted.
pub(crate) fn degrade_reason_label(
    reason: sidereon_core::astro::time::DegradeReason,
) -> &'static str {
    match reason {
        sidereon_core::astro::time::DegradeReason::BeforeCoverage => "beforeCoverage",
        sidereon_core::astro::time::DegradeReason::AfterCoverage => "afterCoverage",
    }
}

/// Build the core [`SolveInputs`] and the caller's `withGeodetic` flag from an
/// already-parsed request. The opt-in `robust` Huber/IRLS config is resolved
/// here because it is a property of the solve inputs, shared by every path.
fn build_solve_inputs(
    req: &SppRequest,
    sbas_iono: Option<SbasIonoGrid>,
    source: &dyn AnySource,
) -> Result<(SolveInputs, bool), JsValue> {
    build_solve_inputs_at(req, sbas_iono, source, None)
}

/// [`build_solve_inputs`] for a solve that receives at `exact` in place of the
/// `tRxJ2000S` of the request.
fn build_solve_inputs_at(
    req: &SppRequest,
    sbas_iono: Option<SbasIonoGrid>,
    source: &dyn AnySource,
    exact: Option<ExactEpoch>,
) -> Result<(SolveInputs, bool), JsValue> {
    let receive_j2000_s = exact.map_or(req.t_rx_j2000_s, |epoch| epoch.j2000_seconds());
    let (inputs, with_geodetic) = build_epoch_inputs(req, sbas_iono, source)?;
    if inputs.corrections.ionosphere && !evaluates_nequick(&inputs, source, receive_j2000_s) {
        reject_unused_arithmetic(req.arithmetic())?;
    }
    Ok((inputs, with_geodetic))
}

/// The channel of each GLONASS slot. A slot with two entries is refused.
pub(crate) fn glonass_channels(pairs: &[(u8, i8)]) -> Result<BTreeMap<u8, i8>, JsValue> {
    let mut channels = BTreeMap::new();
    for (slot, channel) in pairs {
        if channels.insert(*slot, *channel).is_some() {
            return Err(type_error(&format!(
                "glonassChannels has slot {slot} twice"
            )));
        }
    }
    Ok(channels)
}

/// [`build_solve_inputs`] for one of several epochs, which may share the
/// NeQuick-G arithmetic.
fn build_epoch_inputs(
    req: &SppRequest,
    sbas_iono: Option<SbasIonoGrid>,
    source: &dyn AnySource,
) -> Result<(SolveInputs, bool), JsValue> {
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

    let robust = match &req.robust {
        Some(r) => Some(r.to_config()?),
        None => None,
    };

    let inputs = SolveInputs {
        observations,
        t_rx_j2000_s: req.t_rx_j2000_s,
        t_rx_second_of_day_s: req.t_rx_second_of_day_s,
        day_of_year: req.day_of_year,
        initial_guess: req.initial_guess,
        corrections: req.corrections.to_core(),
        klobuchar: gps_set(req.klobuchar),
        beidou_klobuchar: req.beidou_klobuchar.map(Into::into),
        galileo_nequick: req.galileo_nequick,
        sbas_iono,
        glonass_channels: glonass_channels(&req.glonass_channels)?,
        met: surface_met(
            "met",
            req.met.as_ref().map(Into::into),
            req.corrections.troposphere,
        )?,
        robust,
        pseudorange_code: req.pseudorange_code.into(),
        qzss_clock: req.qzss_clock.unwrap_or_default().into(),
        troposphere_model: req.troposphere_model.unwrap_or_default().into(),
    };
    reject_unread_data(&inputs)?;

    Ok((inputs, req.with_geodetic.unwrap_or(DEFAULT_WITH_GEODETIC)))
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct SolutionValidationInput {
    max_pdop: Option<f64>,
    max_gdop: Option<f64>,
    min_plausible_radius_m: Option<f64>,
    max_plausible_radius_m: Option<f64>,
    max_converged_residual_rms_m: Option<f64>,
    #[serde(default, rename = "nequickGArithmetic")]
    _nequick_g_arithmetic: crate::ionosphere::MisplacedNequickGArithmetic,
}

const VALIDATION_OPTIONS_KEYS: &[&str] = &[
    "maxPdop",
    "maxGdop",
    "minPlausibleRadiusM",
    "maxPlausibleRadiusM",
    "maxConvergedResidualRmsM",
];

pub(crate) fn validate_nested_validation_keys(container: &JsValue) -> Result<(), JsValue> {
    if !container.is_object() || container.is_null() {
        return Ok(());
    }
    let val = js_sys::Reflect::get(container, &JsValue::from_str("validation"))?;
    if !val.is_undefined() && !val.is_null() {
        reject_unknown_keys(&val, "validation", VALIDATION_OPTIONS_KEYS)?;
    }
    Ok(())
}

fn merge_validation_bound(
    field: &str,
    top: Option<f64>,
    nested: Option<f64>,
) -> Result<Option<f64>, JsValue> {
    crate::error::one_value(field, top, &format!("validation.{field}"), nested)
}

/// The solution limits and the coarse search as a caller states them, each at
/// top level or inside `validation`; two different values are a `TypeError`.
#[derive(Clone, Copy, Default)]
pub(crate) struct StatedPolicy {
    pub(crate) max_pdop: Option<f64>,
    pub(crate) max_gdop: Option<f64>,
    pub(crate) min_plausible_radius_m: Option<f64>,
    pub(crate) max_plausible_radius_m: Option<f64>,
    pub(crate) max_converged_residual_rms_m: Option<f64>,
    pub(crate) coarse_search_seeds: Option<usize>,
}

impl StatedPolicy {
    pub(crate) fn with_nested(
        self,
        nested: Option<&SolutionValidationInput>,
    ) -> Result<Self, JsValue> {
        let Some(nested) = nested else {
            return Ok(self);
        };
        Ok(Self {
            max_pdop: merge_validation_bound("maxPdop", self.max_pdop, nested.max_pdop)?,
            max_gdop: merge_validation_bound("maxGdop", self.max_gdop, nested.max_gdop)?,
            min_plausible_radius_m: merge_validation_bound(
                "minPlausibleRadiusM",
                self.min_plausible_radius_m,
                nested.min_plausible_radius_m,
            )?,
            max_plausible_radius_m: merge_validation_bound(
                "maxPlausibleRadiusM",
                self.max_plausible_radius_m,
                nested.max_plausible_radius_m,
            )?,
            max_converged_residual_rms_m: merge_validation_bound(
                "maxConvergedResidualRmsM",
                self.max_converged_residual_rms_m,
                nested.max_converged_residual_rms_m,
            )?,
            coarse_search_seeds: self.coarse_search_seeds,
        })
    }

    /// These values, and those of `other` where this one states none.
    fn or(self, other: Self) -> Self {
        Self {
            max_pdop: self.max_pdop.or(other.max_pdop),
            max_gdop: self.max_gdop.or(other.max_gdop),
            min_plausible_radius_m: self.min_plausible_radius_m.or(other.min_plausible_radius_m),
            max_plausible_radius_m: self.max_plausible_radius_m.or(other.max_plausible_radius_m),
            max_converged_residual_rms_m: self
                .max_converged_residual_rms_m
                .or(other.max_converged_residual_rms_m),
            coarse_search_seeds: self.coarse_search_seeds.or(other.coarse_search_seeds),
        }
    }

    /// The core [`SolvePolicy`], the engine's default where nothing is stated.
    pub(crate) fn to_core(self) -> Result<SolvePolicy, JsValue> {
        make_policy(
            self.max_pdop,
            self.max_gdop,
            self.min_plausible_radius_m,
            self.max_plausible_radius_m,
            self.max_converged_residual_rms_m,
            self.coarse_search_seeds,
        )
    }
}

impl SppRequest {
    fn stated_policy(&self) -> Result<StatedPolicy, JsValue> {
        StatedPolicy {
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

/// Build the [`SolvePolicy`] of one request. Out-of-domain values are rejected
/// at the boundary with a `RangeError`.
fn build_policy(req: &SppRequest) -> Result<SolvePolicy, JsValue> {
    req.stated_policy()?.to_core()
}

/// Validate solution-validation bounds and coarse-search seed count at the
/// boundary (a `RangeError` for an out-of-domain value) and assemble the core
/// [`SolvePolicy`]. Shared by the single-solve, batch, and RINEX paths.
fn make_policy(
    max_pdop: Option<f64>,
    max_gdop: Option<f64>,
    min_plausible_radius_m: Option<f64>,
    max_plausible_radius_m: Option<f64>,
    max_converged_residual_rms_m: Option<f64>,
    coarse_search_seeds: Option<usize>,
) -> Result<SolvePolicy, JsValue> {
    if let Some(max_pdop) = max_pdop {
        if !(max_pdop.is_finite() && max_pdop > 0.0) {
            return Err(range_error("maxPdop must be a finite positive number"));
        }
    }
    if let Some(max_gdop) = max_gdop {
        if !(max_gdop.is_finite() && max_gdop > 0.0) {
            return Err(range_error("maxGdop must be a finite positive number"));
        }
    }
    if let Some(seeds) = coarse_search_seeds {
        if seeds < 1 {
            return Err(range_error("coarseSearchSeeds must be at least 1"));
        }
        fits_memory::<[f64; 4]>(seeds, "coarseSearchSeeds")?;
    }
    let mut validation = SolutionValidationOptions::default();
    validation.max_pdop = max_pdop;
    validation.max_gdop = max_gdop;
    if let Some(min_r) = min_plausible_radius_m {
        if !(min_r.is_finite() && min_r > 0.0) {
            return Err(range_error(
                "minPlausibleRadiusM must be a finite positive number",
            ));
        }
        validation.min_plausible_radius_m = min_r;
    }
    if let Some(max_r) = max_plausible_radius_m {
        if !(max_r.is_finite() && max_r > 0.0) {
            return Err(range_error(
                "maxPlausibleRadiusM must be a finite positive number",
            ));
        }
        validation.max_plausible_radius_m = max_r;
    }
    if validation.min_plausible_radius_m >= validation.max_plausible_radius_m {
        return Err(range_error(
            "minPlausibleRadiusM must be less than maxPlausibleRadiusM",
        ));
    }
    if let Some(max_rms) = max_converged_residual_rms_m {
        if !(max_rms.is_finite() && max_rms > 0.0) {
            return Err(range_error(
                "maxConvergedResidualRmsM must be a finite positive number",
            ));
        }
        validation.max_converged_residual_rms_m = max_rms;
    }
    Ok(SolvePolicy {
        validation,
        coarse_search_seeds,
    })
}

const SPP_REQUEST_KEYS: &[&str] = &[
    "epochIndex",
    "observations",
    "tRxJ2000S",
    "tRxSecondOfDayS",
    "dayOfYear",
    "epoch",
    "initialGuess",
    "corrections",
    "klobuchar",
    "beidouKlobuchar",
    "galileoNequick",
    "nequickGArithmetic",
    "sbasIono",
    "met",
    "glonassChannels",
    "withGeodetic",
    "robust",
    "pseudorangeCode",
    "qzssClock",
    "troposphereModel",
    "coarseSearchSeeds",
    "maxPdop",
    "maxGdop",
    "minPlausibleRadiusM",
    "maxPlausibleRadiusM",
    "maxConvergedResidualRmsM",
    "validation",
];

fn reject_unknown_spp_request_keys(request: &JsValue) -> Result<(), JsValue> {
    reject_unknown_keys(request, "SppRequest", SPP_REQUEST_KEYS)?;
    let obs = js_sys::Reflect::get(request, &JsValue::from_str("observations"))?;
    if js_sys::Array::is_array(&obs) {
        let arr = obs.unchecked_ref::<js_sys::Array>();
        for i in 0..arr.length() {
            let item = arr.get(i);
            reject_unknown_keys(
                &item,
                &format!("SppRequest.observations[{i}]"),
                &["satelliteId", "pseudorangeM"],
            )?;
        }
    }
    for (field, container, keys) in [
        (
            "epoch",
            "SppRequest.epoch",
            &["year", "month", "day", "hour", "minute", "second"][..],
        ),
        (
            "corrections",
            "SppRequest.corrections",
            &["ionosphere", "troposphere"][..],
        ),
        ("klobuchar", "SppRequest.klobuchar", &["alpha", "beta"][..]),
        (
            "beidouKlobuchar",
            "SppRequest.beidouKlobuchar",
            &["alpha", "beta"][..],
        ),
        (
            "met",
            "SppRequest.met",
            &["pressureHpa", "temperatureK", "relativeHumidity"][..],
        ),
        (
            "robust",
            "SppRequest.robust",
            &["huberK", "scaleFloorM", "maxOuter", "outerTolM"][..],
        ),
    ] {
        let val = js_sys::Reflect::get(request, &JsValue::from_str(field))?;
        if !val.is_undefined() && !val.is_null() {
            reject_unknown_keys(&val, container, keys)?;
        }
    }
    Ok(())
}

fn spp_request(request: JsValue) -> Result<(SppRequest, Option<SbasIonoGrid>), JsValue> {
    validate_nested_validation_keys(&request)?;
    let sbas_iono = parse_sbas_iono_from_request(&request)?;
    let req: SppRequest = crate::decode::from_value(request)
        .map_err(|e| type_error(&format!("invalid SPP request: {e}")))?;
    Ok((req, sbas_iono))
}

/// What one epoch of a static solve states about the whole solve. A model of a
/// correction that the epoch does not apply is left out.
pub(crate) struct EpochSettings {
    pub(crate) with_geodetic: Option<bool>,
    pub(crate) robust: Option<RobustConfig>,
    pub(crate) qzss_clock: Option<QzssClock>,
    pub(crate) troposphere_model: Option<TroposphereModel>,
    pub(crate) nequick_g_arithmetic: Option<NequickGArithmetic>,
    pub(crate) policy: StatedPolicy,
    /// The weather of an epoch that corrects the troposphere.
    pub(crate) met: Option<SurfaceMet>,
    pub(crate) evaluates_nequick: bool,
}

/// The inputs and the settings of one epoch of a static solve.
pub(crate) fn build_static_epoch(
    request: JsValue,
    source: &dyn AnySource,
) -> Result<(SolveInputs, EpochSettings), JsValue> {
    let (req, sbas_iono) = spp_request(request)?;
    let (inputs, _) = build_epoch_inputs(&req, sbas_iono, source)?;
    let settings = EpochSettings {
        with_geodetic: req.with_geodetic,
        robust: inputs.robust,
        qzss_clock: req.qzss_clock.map(Into::into),
        troposphere_model: req
            .troposphere_model
            .filter(|_| inputs.corrections.troposphere)
            .map(Into::into),
        nequick_g_arithmetic: req
            .nequick_g_arithmetic
            .filter(|_| inputs.corrections.ionosphere)
            .map(Into::into),
        policy: req.stated_policy()?,
        met: inputs.corrections.troposphere.then_some(inputs.met),
        evaluates_nequick: evaluates_nequick(&inputs, source, inputs.t_rx_j2000_s),
    };
    Ok((inputs, settings))
}

/// The limits and the coarse search of a solve as one object.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SolvePolicyInput {
    max_pdop: Option<f64>,
    max_gdop: Option<f64>,
    min_plausible_radius_m: Option<f64>,
    max_plausible_radius_m: Option<f64>,
    max_converged_residual_rms_m: Option<f64>,
    coarse_search_seeds: Option<usize>,
    #[serde(default, rename = "nequickGArithmetic")]
    _nequick_g_arithmetic: crate::ionosphere::MisplacedNequickGArithmetic,
}

impl SolvePolicyInput {
    pub(crate) fn to_core(&self) -> Result<SolvePolicy, JsValue> {
        StatedPolicy {
            max_pdop: self.max_pdop,
            max_gdop: self.max_gdop,
            min_plausible_radius_m: self.min_plausible_radius_m,
            max_plausible_radius_m: self.max_plausible_radius_m,
            max_converged_residual_rms_m: self.max_converged_residual_rms_m,
            coarse_search_seeds: self.coarse_search_seeds,
        }
        .to_core()
    }
}

/// What a solve through its own core entry point takes from a request.
pub(crate) struct SolveCall {
    pub(crate) inputs: SolveInputs,
    pub(crate) with_geodetic: bool,
    pub(crate) arithmetic: NequickGArithmetic,
    /// The engine's default limits where the request states none.
    pub(crate) policy: SolvePolicy,
}

/// The call of `request`. Where NeQuick-G is evaluated is left to the caller.
pub(crate) fn solve_call(request: JsValue, source: &dyn AnySource) -> Result<SolveCall, JsValue> {
    let (req, sbas_iono) = spp_request(request)?;
    let (inputs, with_geodetic) = build_epoch_inputs(&req, sbas_iono, source)?;
    let policy = build_policy(&req)?;
    Ok(SolveCall {
        inputs,
        with_geodetic,
        arithmetic: req.arithmetic(),
        policy,
    })
}

/// The solver of the trust region or the strategy of a solve.
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct SppSolveOptions {
    strategy: Option<String>,
    solver: Option<String>,
}

/// The receive epoch of the request, where it states `tRxJ2000S` itself.
fn exact_epoch(req: &SppRequest, inputs: &SolveInputs) -> Option<ExactEpoch> {
    req.epoch
        .as_ref()
        .and_then(RinexSppEpochTimeObject::exact)
        .filter(|epoch| epoch.j2000_seconds() == inputs.t_rx_j2000_s)
}

/// Solve one epoch at its exact receive time where the request states one.
fn solve_at(
    source: &dyn EphemerisSource,
    inputs: SolveInputs,
    receive_epoch: Option<ExactEpoch>,
    with_geodetic: bool,
    policy: SolvePolicy,
) -> Result<ReceiverSolution, SolvePolicyError> {
    match receive_epoch {
        Some(receive_epoch) => solve_with_exact_epoch_and_policy(
            source,
            &ExactSolveInputs {
                inputs,
                receive_epoch,
            },
            with_geodetic,
            policy,
        ),
        None => solve_with_policy(source, &inputs, with_geodetic, policy),
    }
}

/// Marshal one SPP request and solve it over `eph`.
pub(crate) fn solve(source: &dyn AnySource, request: JsValue) -> Result<SppSolution, JsValue> {
    solve_with_options(source, request, SppSolveOptions::default())
}

fn solve_with_options(
    source: &dyn AnySource,
    request: JsValue,
    options: SppSolveOptions,
) -> Result<SppSolution, JsValue> {
    let (req, sbas_iono) = spp_request(request)?;
    let (inputs, with_geodetic) = build_solve_inputs(&req, sbas_iono, source)?;
    let policy = build_policy(&req)?;
    let source = req.source(source);
    let strategy = crate::estimation_strategy::stated(Technique::Spp, options.strategy)?;
    let solver = crate::estimation_strategy::stated_solver(options.solver)?;
    match (strategy, solver) {
        (Some(_), Some(_)) => {
            return Err(type_error(
                "state strategy or solver, not both: a strategy has a solver of its own",
            ))
        }
        (Some(strategy), None) => match estimate(
            EstimateInput::Spp {
                eph: &source,
                inputs: &inputs,
                with_geodetic,
                policy,
            },
            strategy,
        ) {
            Ok(EstimateOutput::Spp(solution)) => Ok(*solution),
            Err(EstimateError::Spp(error)) => Err(error),
            Ok(_) => return Err(engine_error("the strategy gave another solution")),
            Err(error) => return Err(engine_error(format!("{error:?}"))),
        },
        (None, Some(solver)) => {
            solve_with_solver_and_policy(&source, &inputs, with_geodetic, solver, policy)
        }
        (None, None) => {
            let receive_epoch = exact_epoch(&req, &inputs);
            solve_at(&source, inputs, receive_epoch, with_geodetic, policy)
        }
    }
    .map(SppSolution::from_inner)
    .map_err(|error| positioning_error(&solve_policy_detail(&error)))
}

/// Solve a receiver position from pseudoranges over any ephemeris source.
///
/// `request` is one epoch of observations with the corrections and limits of the solve;
/// see the `SppRequest` type. `Sp3.solveSpp` and `BroadcastEphemeris.solveBroadcast` are
/// this call over the product.
///
/// `options.strategy` solves in another operation order: `"reference"`, the default, takes
/// the least-squares steps of RTKLIB, `"ownedDeterministic"` a trust region of scalar
/// operations in a fixed order, and `"canonical"` the light time iterated until it
/// converges and the geodetic frame in closed form. `options.solver` names the solver of
/// the trust region alone, see `SolverRecipe`. One of the two can be stated. A solve with
/// either is at `tRxJ2000S` and reads no fraction of a second from `epoch`.
///
/// The call is synchronous and blocks its thread; see `SppRequest`.
#[wasm_bindgen(js_name = solveSpp)]
pub fn solve_spp(
    source: &JsEphemerisSource,
    #[wasm_bindgen(unchecked_param_type = "SppRequestArgument")] request: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "SppSolveOptions | null")] options: JsValue,
) -> Result<SppSolution, JsValue> {
    let options = if options.is_undefined() || options.is_null() {
        SppSolveOptions::default()
    } else {
        crate::decode::from_value(options)
            .map_err(|e| type_error(&format!("invalid SPP solve options: {e}")))?
    };
    source.with(|source| solve_with_options(source, request, options))
}

/// Solve a batch of independent epochs over one ephemeris source.
///
/// `epochs` is an array of `SppRequest` objects and `options` the `SppBatchOptions` that
/// replace those of every epoch. The result has one entry for each epoch, a solution or
/// the failure of that epoch.
///
/// The call is synchronous and blocks its thread; see `SppBatchOptions`.
#[wasm_bindgen(js_name = solveSppBatch)]
pub fn solve_spp_batch(
    source: &JsEphemerisSource,
    #[wasm_bindgen(unchecked_param_type = "readonly SppRequest[]")] epochs: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "SppBatchOptions | null")] options: JsValue,
) -> Result<SppBatchSolution, JsValue> {
    source.with(|source| solve_batch(source, epochs, options))
}

/// Solve a receiver position at a receive time given without rounding, over any
/// ephemeris source.
///
/// The call is synchronous and blocks its thread; see `SppRequest`.
#[wasm_bindgen(js_name = solveWithExactEpoch)]
pub fn solve_with_exact_epoch_js(
    source: &JsEphemerisSource,
    #[wasm_bindgen(unchecked_param_type = "SppRequestArgument")] request: JsValue,
    receive_epoch: &ExactEpochValue,
) -> Result<SppSolution, JsValue> {
    let (req, sbas_iono) = spp_request(request)?;
    let policy = build_policy(&req)?;
    let receive_epoch = receive_epoch.core();
    source.with(|source| {
        let (inputs, with_geodetic) =
            build_solve_inputs_at(&req, sbas_iono, source, Some(receive_epoch))?;
        solve_at(
            &req.source(source),
            inputs,
            Some(receive_epoch),
            with_geodetic,
            policy,
        )
        .map(SppSolution::from_inner)
        .map_err(|error| positioning_error(&solve_policy_detail(&error)))
    })
}

/// The call is synchronous and blocks its thread; see `SppRequest`.
#[wasm_bindgen(js_name = solveSppWithSsrExactEpoch)]
pub fn solve_spp_with_ssr_exact_epoch_js(
    broadcast: &BroadcastEphemeris,
    store: &SsrCorrectionStore,
    #[wasm_bindgen(unchecked_param_type = "SppRequestArgument")] request: JsValue,
    receive_epoch: &ExactEpochValue,
    #[wasm_bindgen(unchecked_optional_param_type = "boolean | null")] fallback_to_broadcast: Option<
        bool,
    >,
    #[wasm_bindgen(unchecked_optional_param_type = "number | null")]
    allow_regional_provider: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "string | null")] validity: Option<String>,
) -> Result<SppSolution, JsValue> {
    let allow_regional_provider =
        crate::ssr::optional_regional_provider(allow_regional_provider, "allowRegionalProvider")?;
    let (req, sbas_iono) = spp_request(request)?;
    let (inputs, with_geodetic) = build_solve_inputs_at(
        &req,
        sbas_iono,
        broadcast.inner.as_ref(),
        Some(receive_epoch.core()),
    )?;
    let policy = build_policy(&req)?;
    let validity = crate::error::ut1_validity(validity)?;
    let fallback = SsrFallbackPolicy {
        on_missing_correction: if fallback_to_broadcast.unwrap_or(false) {
            MissingCorrectionAction::FallBackToBroadcast
        } else {
            MissingCorrectionAction::Decline
        },
        ..Default::default()
    };
    let mut source = SsrCorrectedEphemeris::new(broadcast.inner.as_ref(), store.core())
        .with_fallback(fallback)
        .with_validity(validity)
        .with_correction_size_policy(store.correction_size_policy().into());
    if let Some(provider) = allow_regional_provider {
        source = source.allow_regional_provider(provider);
    }
    let exact_inputs = ExactSolveInputs {
        inputs,
        receive_epoch: receive_epoch.core(),
    };
    let result = sidereon_core::positioning::solve_with_exact_epoch_and_policy(
        &req.source(&source),
        &exact_inputs,
        with_geodetic,
        policy,
    );
    store.record_oversized(source.oversized_corrections());
    let solution = result.map_err(|error| positioning_error(&solve_policy_detail(&error)))?;
    Ok(SppSolution { inner: solution })
}

pub(crate) fn build_doppler_observations(
    value: JsValue,
    strict_keys: bool,
) -> Result<Vec<DopplerObservation>, JsValue> {
    if strict_keys {
        if !js_sys::Array::is_array(&value) {
            return Err(type_error(
                "invalid Doppler observations: expected an array",
            ));
        }
        let arr = value.unchecked_ref::<js_sys::Array>();
        for i in 0..arr.length() {
            let item = arr.get(i);
            reject_unknown_keys(
                &item,
                &format!("dopplerObservations[{i}]"),
                &["satelliteId", "dopplerHz", "carrierHz", "satClockDriftSS"],
            )?;
        }
    }
    let rows: Vec<DopplerObservationInput> = crate::decode::from_value(value)
        .map_err(|e| type_error(&format!("invalid Doppler observations: {e}")))?;
    rows.into_iter()
        .map(|row| {
            Ok(DopplerObservation {
                satellite_id: GnssSatelliteId::from_str(&row.satellite_id).map_err(|_| {
                    type_error(&format!("invalid satellite token: {}", row.satellite_id))
                })?,
                doppler_hz: row.doppler_hz,
                carrier_hz: row.carrier_hz,
                sat_clock_drift_s_s: row.sat_clock_drift_s_s,
            })
        })
        .collect::<Result<Vec<_>, JsValue>>()
}

/// Marshal one SPP request and a Doppler row array into the core fused
/// position/velocity entry point.
pub(crate) fn solve_with_doppler_velocity(
    source: &dyn AnySource,
    request: JsValue,
    doppler_observations: JsValue,
) -> Result<SppDopplerSolution, JsValue> {
    let (req, sbas_iono) = spp_request(request)?;
    let doppler_observations = build_doppler_observations(doppler_observations, false)?;
    let options = CoreDopplerVelocityOptions::default();
    solve_doppler(source, &req, sbas_iono, &doppler_observations, options)
}

fn solve_doppler(
    source: &dyn AnySource,
    req: &SppRequest,
    sbas_iono: Option<SbasIonoGrid>,
    doppler_observations: &[DopplerObservation],
    options: CoreDopplerVelocityOptions,
) -> Result<SppDopplerSolution, JsValue> {
    let (inputs, with_geodetic) = build_solve_inputs(req, sbas_iono, source)?;
    let inner = core_solve_with_doppler_velocity_with_policy(
        &req.source(source),
        &inputs,
        doppler_observations,
        with_geodetic,
        options,
        build_policy(req)?,
    )
    .map_err(|error| positioning_error(&solve_policy_detail(&error)))?;
    Ok(SppDopplerSolution { inner })
}

#[derive(Deserialize)]
#[serde(untagged)]
enum PlacementMapInput {
    Pairs(Vec<(String, f64)>),
    Map(BTreeMap<String, f64>),
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SppPlacementOptionsInput {
    pseudoranges_m: PlacementMapInput,
    #[serde(default)]
    beidou_if_bias_corrected: Option<bool>,
    #[serde(default, rename = "nequickGArithmetic")]
    _nequick_g_arithmetic: crate::ionosphere::MisplacedNequickGArithmetic,
}

fn parse_placement_options(
    value: JsValue,
) -> Result<(BTreeMap<GnssSatelliteId, f64>, bool), JsValue> {
    if !value.is_object() || value.is_null() {
        return Err(type_error(
            "placement must be an SppPlacementOptions object",
        ));
    }
    reject_unknown_keys(
        &value,
        "SppPlacementOptions",
        &["pseudorangesM", "beidouIfBiasCorrected"],
    )?;
    let parsed: SppPlacementOptionsInput = crate::decode::part_from_value(value)
        .map_err(|e| type_error(&format!("invalid SppPlacementOptions: {e}")))?;
    let mut map = BTreeMap::new();
    match parsed.pseudoranges_m {
        PlacementMapInput::Pairs(pairs) => {
            for (token, code_m) in pairs {
                let sat = GnssSatelliteId::from_str(&token)
                    .map_err(|_| type_error(&format!("invalid satellite token: {token}")))?;
                if map.insert(sat, code_m).is_some() {
                    return Err(type_error(&format!(
                        "duplicate placement pseudorange for satellite {sat}"
                    )));
                }
            }
        }
        PlacementMapInput::Map(entries) => {
            for (token, code_m) in entries {
                let sat = GnssSatelliteId::from_str(&token)
                    .map_err(|_| type_error(&format!("invalid satellite token: {token}")))?;
                if map.insert(sat, code_m).is_some() {
                    return Err(type_error(&format!(
                        "duplicate placement pseudorange for satellite {sat}"
                    )));
                }
            }
        }
    }
    Ok((map, parsed.beidou_if_bias_corrected.unwrap_or(false)))
}

fn parse_doppler_velocity_options(value: JsValue) -> Result<CoreDopplerVelocityOptions, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(CoreDopplerVelocityOptions::default());
    }
    reject_unknown_keys(&value, "DopplerVelocityOptions", &["earthRotation"])?;
    let er_val = js_sys::Reflect::get(&value, &JsValue::from_str("earthRotation"))?;
    let mut opts = CoreDopplerVelocityOptions::default();
    if !er_val.is_undefined() && !er_val.is_null() {
        let mode = if let Some(num) = er_val.as_f64() {
            enum_arg(
                num,
                "earthRotation",
                "DopplerEarthRotation",
                DOPPLER_EARTH_ROTATIONS,
            )?
        } else if let Some(label) = er_val.as_string() {
            match label.as_str() {
                "rtklibResdop" | "rtklib_resdop" => CoreDopplerEarthRotation::RtklibResdop,
                "rangeDerivative" | "range_derivative" => CoreDopplerEarthRotation::RangeDerivative,
                other => {
                    return Err(type_error(&format!(
                        "invalid earthRotation {other:?}: expected \"rtklibResdop\" or \"rangeDerivative\""
                    )))
                }
            }
        } else {
            return Err(type_error(
                "earthRotation must be a DopplerEarthRotation, \"rtklibResdop\", or \"rangeDerivative\"",
            ));
        };
        opts = opts.with_earth_rotation(mode);
    }
    Ok(opts)
}

pub(crate) fn solve_with_placement_pseudoranges_for_eph(
    source: &dyn AnySource,
    request: JsValue,
    placement: JsValue,
) -> Result<SppSolution, JsValue> {
    reject_unknown_spp_request_keys(&request)?;
    let (req, sbas_iono) = spp_request(request)?;
    let (inputs, with_geodetic) = build_solve_inputs(&req, sbas_iono, source)?;
    let (pseudoranges_m, beidou_if_bias_corrected) = parse_placement_options(placement)?;
    let mut opts = CoreSppPlacementOptions::new(&pseudoranges_m);
    opts.beidou_if_bias_corrected = beidou_if_bias_corrected;
    let inner = core_solve_with_placement_pseudoranges_and_policy(
        &req.source(source),
        &inputs,
        opts,
        with_geodetic,
        build_policy(&req)?,
    )
    .map_err(|error| positioning_error(&solve_policy_detail(&error)))?;
    Ok(SppSolution { inner })
}

pub(crate) fn solve_with_doppler_velocity_with_options_for_eph(
    source: &dyn AnySource,
    request: JsValue,
    doppler_observations: JsValue,
    options: JsValue,
) -> Result<SppDopplerSolution, JsValue> {
    reject_unknown_spp_request_keys(&request)?;
    let (req, sbas_iono) = spp_request(request)?;
    let doppler_observations = build_doppler_observations(doppler_observations, true)?;
    let options = parse_doppler_velocity_options(options)?;
    solve_doppler(source, &req, sbas_iono, &doppler_observations, options)
}

/// Solve SPP against any [`EphemerisSource`] using separate raw pseudoranges
/// for satellite placement (`SppPlacementOptions`).
///
/// The call is synchronous and blocks its thread; see `SppRequest`.
#[wasm_bindgen(js_name = solveSppWithPlacementPseudoranges)]
pub fn solve_spp_with_placement_pseudoranges(
    source: &JsEphemerisSource,
    #[wasm_bindgen(unchecked_param_type = "SppRequest")] request: JsValue,
    #[wasm_bindgen(unchecked_param_type = "SppPlacementOptions")] placement: JsValue,
) -> Result<SppSolution, JsValue> {
    source.with(|source| solve_with_placement_pseudoranges_for_eph(source, request, placement))
}

/// Solve SPP and Doppler velocity against any [`EphemerisSource`] with
/// explicit [`DopplerVelocityOptions`] (e.g. `DopplerEarthRotation.RangeDerivative`).
///
/// The call is synchronous and blocks its thread; see `SppRequest`.
#[wasm_bindgen(js_name = solveSppWithDopplerVelocityWithOptions)]
pub fn solve_spp_with_doppler_velocity_with_options(
    source: &JsEphemerisSource,
    #[wasm_bindgen(unchecked_param_type = "SppRequest")] request: JsValue,
    #[wasm_bindgen(unchecked_param_type = "SppDopplerObservation[]")] doppler_observations: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "DopplerVelocityOptions | null")]
    options: JsValue,
) -> Result<SppDopplerSolution, JsValue> {
    source.with(|source| {
        solve_with_doppler_velocity_with_options_for_eph(
            source,
            request,
            doppler_observations,
            options,
        )
    })
}

/// Options of a batch SPP solve for all of its epochs. Every field is optional. A
/// stated one replaces that of the epochs; otherwise each epoch keeps its own,
/// and the default applies where it states none.
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct SppBatchOptions {
    with_geodetic: Option<bool>,
    coarse_search_seeds: Option<usize>,
    max_pdop: Option<f64>,
    max_gdop: Option<f64>,
    min_plausible_radius_m: Option<f64>,
    max_plausible_radius_m: Option<f64>,
    max_converged_residual_rms_m: Option<f64>,
    validation: Option<SolutionValidationInput>,
    nequick_g_arithmetic: Option<NequickGArithmeticInput>,
}

impl SppBatchOptions {
    fn stated_policy(&self) -> Result<StatedPolicy, JsValue> {
        StatedPolicy {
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
struct RinexSppOptionsInput {
    galileo_ionosphere: Option<GalileoIonosphereModel>,
    #[serde(deserialize_with = "crate::ionosphere::nequick_g_arithmetic_or_exact")]
    nequick_g_arithmetic: NequickGArithmeticInput,
    signal_policy: Option<BTreeMap<String, Vec<String>>>,
    corrections: Option<CorrectionsInput>,
    #[serde(default, deserialize_with = "crate::exact::option_vec4")]
    initial_guess: Option<[f64; 4]>,
    satellites: Option<Vec<String>>,
    met: Option<SurfaceMetInput>,
    robust: Option<RobustInput>,
    qzss_clock: Option<QzssClockInput>,
    troposphere_model: Option<TroposphereModelInput>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum GalileoIonosphereModel {
    Broadcast,
    GpsKlobuchar,
    NequickG,
}

pub(crate) fn parse_gnss_system(label: &str) -> Result<GnssSystem, JsValue> {
    match label {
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

impl RinexSppOptionsInput {
    /// The stated codes over the default policy of the file version, or over that of
    /// RTCM observations without one.
    fn signal_policy(&self, version: Option<f64>) -> Result<CoreSignalPolicy, JsValue> {
        let default = match version {
            Some(version) => CoreSignalPolicy::default_for(version).map_err(engine_error)?,
            None => CoreSignalPolicy::rtcm_default(),
        };
        let Some(policy) = &self.signal_policy else {
            return Ok(default);
        };
        crate::error::refuse_empty(
            "signalPolicy",
            policy.is_empty(),
            "the codes of SignalPolicy.defaultFor",
        )?;
        let mut codes = BTreeMap::new();
        for (system, preferred_codes) in policy {
            if codes
                .insert(parse_gnss_system(system)?, preferred_codes.clone())
                .is_some()
            {
                return Err(type_error(&format!(
                    "signalPolicy names the system of {system:?} twice"
                )));
            }
        }
        default
            .with_codes(codes)
            .map_err(|error| range_error(&format!("invalid signalPolicy: {error}")))
    }

    fn to_core(&self, version: Option<f64>) -> Result<CoreRinexSppOptions, JsValue> {
        let mut options = CoreRinexSppOptions::new(self.signal_policy(version)?);
        if let Some(model) = &self.galileo_ionosphere {
            use sidereon::GalileoIonosphereModel as CoreModel;
            options = options.with_galileo_ionosphere(match (model, self.nequick_g_arithmetic) {
                (GalileoIonosphereModel::Broadcast, _) => CoreModel::Broadcast,
                (GalileoIonosphereModel::GpsKlobuchar, _) => CoreModel::GpsKlobuchar,
                (GalileoIonosphereModel::NequickG, NequickGArithmeticInput::Exact) => {
                    CoreModel::NequickG
                }
                (GalileoIonosphereModel::NequickG, NequickGArithmeticInput::Fast) => {
                    CoreModel::NequickGFast
                }
            });
        }
        if let Some(corrections) = &self.corrections {
            options = options.with_corrections(corrections.to_core());
        }
        if let Some(initial_guess) = self.initial_guess {
            if !initial_guess.iter().all(|x| x.is_finite()) {
                return Err(range_error("initialGuess must contain finite values"));
            }
            options = options.with_initial_guess(initial_guess);
        }
        if let Some(satellites) = &self.satellites {
            crate::error::refuse_empty("satellites", satellites.is_empty(), "all satellites")?;
            let satellites = satellites
                .iter()
                .map(|satellite| {
                    GnssSatelliteId::from_str(satellite)
                        .map_err(|_| type_error(&format!("invalid satellite token: {satellite}")))
                })
                .collect::<Result<BTreeSet<_>, _>>()?;
            options = options.with_satellites(satellites);
        }
        let met = surface_met(
            "met",
            self.met.as_ref().map(Into::into),
            self.corrections
                .as_ref()
                .and_then(|switches| switches.troposphere),
        )?;
        let model = self.troposphere_model.unwrap_or_default().into();
        if options.corrections.troposphere && model == TroposphereModel::Rtklib {
            reject_unread_weather(met)?;
        }
        if options.corrections.ionosphere
            && options.galileo_ionosphere == sidereon::GalileoIonosphereModel::GpsKlobuchar
        {
            reject_unused_arithmetic(self.nequick_g_arithmetic.into())?;
        }
        if options.corrections.troposphere
            && model == TroposphereModel::SaastamoinenNiell
            && !no_weather().contains(&met)
        {
            for (field, value) in [
                ("pressureHpa", met.pressure_hpa),
                ("temperatureK", met.temperature_k),
            ] {
                if !value.is_finite() || value <= 0.0 {
                    return Err(range_error(&format!(
                        "met.{field} must be finite and positive"
                    )));
                }
            }
            if !(0.0..=1.0).contains(&met.relative_humidity) {
                return Err(range_error("met.relativeHumidity must be in [0, 1]"));
            }
        }
        options = options.with_surface_met(met);
        if let Some(robust) = &self.robust {
            options = options.with_robust(Some(robust.to_config()?));
        }
        options = options
            .with_qzss_clock(self.qzss_clock.unwrap_or_default().into())
            .with_troposphere_model(model);
        Ok(options)
    }
}

fn rinex_spp_options(
    version: Option<f64>,
    value: JsValue,
    nequick_g_arithmetic: Option<NequickGArithmeticInput>,
) -> Result<(CoreRinexSppOptions, NequickGArithmetic), JsValue> {
    let mut input: RinexSppOptionsInput = if value.is_undefined() || value.is_null() {
        RinexSppOptionsInput::default()
    } else {
        crate::decode::from_value(value)
            .map_err(|e| type_error(&format!("invalid RINEX SPP options: {e}")))?
    };
    if let Some(arithmetic) = nequick_g_arithmetic {
        input.nequick_g_arithmetic = arithmetic;
    }
    Ok((input.to_core(version)?, input.nequick_g_arithmetic.into()))
}

fn rinex_solve_options(value: JsValue) -> Result<SppBatchOptions, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(SppBatchOptions::default());
    }
    validate_nested_validation_keys(&value)?;
    crate::decode::from_value(value)
        .map_err(|e| type_error(&format!("invalid RINEX SPP solve options: {e}")))
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RinexSppEpochTimeObject {
    year: i32,
    month: u8,
    day: u8,
    hour: u8,
    minute: u8,
    second: f64,
    #[serde(default, rename = "nequickGArithmetic", skip_serializing)]
    _nequick_g_arithmetic: crate::ionosphere::MisplacedNequickGArithmetic,
}

impl RinexSppEpochTimeObject {
    fn exact(&self) -> Option<ExactEpoch> {
        ExactEpoch::from_civil(
            self.year,
            self.month.into(),
            self.day.into(),
            self.hour.into(),
            self.minute.into(),
            self.second,
        )
    }

    /// The label at another time of its day.
    fn at(&self, hour: i32, minute: i32, second: f64) -> Option<ExactEpoch> {
        ExactEpoch::from_civil(
            self.year,
            self.month.into(),
            self.day.into(),
            hour,
            minute,
            second,
        )
    }

    /// Whether the clock fields are in range. A second of 60 is a leap second.
    fn is_valid(&self) -> bool {
        CoreRtklibEpoch::from_civil(
            self.year,
            self.month.into(),
            self.day.into(),
            self.hour.into(),
            self.minute.into(),
            if (60.0..61.0).contains(&self.second) {
                59.0
            } else {
                self.second
            },
        )
        .is_some()
    }

    /// Refuse a label that is another instant than `t_rx_j2000_s`, which counts in
    /// `receive_scale`, the time scale of the ephemeris.
    ///
    /// The assembled rows keep the label of the observation file, which can be in
    /// GPS time, UTC, BeiDou time or TAI. A label in one of them is accepted if it
    /// is the same instant.
    pub(crate) fn check_receive_time(
        &self,
        t_rx_j2000_s: f64,
        receive_scale: Option<CoreTimeScale>,
    ) -> Result<(), JsValue> {
        if !t_rx_j2000_s.is_finite() {
            // The solve refuses the receive time itself.
            return Ok(());
        }
        if !self.is_valid() {
            return Err(range_error("epoch is not a valid date and time"));
        }
        self.check_instant("epoch", t_rx_j2000_s, receive_scale)
    }

    /// Refuse a valid label, called `name` in the error, that is another instant than
    /// `t_rx_j2000_s`, as [`Self::check_receive_time`].
    fn check_instant(
        &self,
        name: &str,
        t_rx_j2000_s: f64,
        receive_scale: Option<CoreTimeScale>,
    ) -> Result<(), JsValue> {
        if self.states(t_rx_j2000_s, receive_scale) {
            return Ok(());
        }
        Err(range_error(&format!(
            "{name} {:04}-{:02}-{:02} {:02}:{:02}:{} is not the instant of tRxJ2000S {t_rx_j2000_s}",
            self.year, self.month, self.day, self.hour, self.minute, self.second
        )))
    }

    fn states(&self, t_rx_j2000_s: f64, receive_scale: Option<CoreTimeScale>) -> bool {
        let (Some(label), Some(noon)) = (self.exact(), self.at(12, 0, 0.0)) else {
            return false;
        };
        let label_s = label.j2000_seconds();
        if same_second(label_s, t_rx_j2000_s) {
            return true;
        }
        let Some(scale) = receive_scale else {
            return false;
        };
        // TDB, TCG and TCB have no fixed offset. They differ from TT by less than
        // these seconds until the year 2060.
        let (scale, drift_s) = match scale {
            CoreTimeScale::Tdb => (CoreTimeScale::Tt, 0.01),
            CoreTimeScale::Tcg => (CoreTimeScale::Tt, 2.0),
            CoreTimeScale::Tcb => (CoreTimeScale::Tt, 45.0),
            scale => (scale, 0.0),
        };
        // The leap seconds are those of the day of a UTC label. For a UTC receive
        // time they can be those before the label too, which is ahead of UTC.
        let days = [Some(noon), label.checked_sub_seconds(60.0)];
        days.into_iter().flatten().any(|day| {
            let (midnight, part) = day.split_julian_date();
            LABEL_SCALES.into_iter().any(|from| {
                timescale_offset_at_s(from, scale, midnight + part).is_ok_and(|offset_s| {
                    let receive_s = label_s + offset_s;
                    same_second(receive_s, t_rx_j2000_s)
                        || (receive_s - t_rx_j2000_s).abs() <= drift_s
                })
            })
        })
    }
}

/// Refuse the civil time of a PPP epoch, called `name` in the error, that is another
/// instant than its receive time, as [`RinexSppEpochTimeObject::check_receive_time`].
/// An invalid date and a receive time that is not finite are left to the engine.
pub(crate) fn check_ppp_civil(
    civil: CivilDateTime,
    name: &str,
    t_rx_j2000_s: f64,
    receive_scale: Option<CoreTimeScale>,
) -> Result<(), JsValue> {
    let label = RinexSppEpochTimeObject {
        year: civil.year,
        month: civil.month,
        day: civil.day,
        hour: civil.hour,
        minute: civil.minute,
        second: civil.second,
        _nequick_g_arithmetic: Default::default(),
    };
    if !t_rx_j2000_s.is_finite() || !label.is_valid() {
        return Ok(());
    }
    label.check_instant(name, t_rx_j2000_s, receive_scale)
}

/// The time scales of the epoch labels in an observation file.
const LABEL_SCALES: [CoreTimeScale; 4] = [
    CoreTimeScale::Gpst,
    CoreTimeScale::Utc,
    CoreTimeScale::Bdt,
    CoreTimeScale::Tai,
];

impl From<CoreObsEpochTime> for RinexSppEpochTimeObject {
    fn from(epoch: CoreObsEpochTime) -> Self {
        Self {
            year: epoch.year,
            month: epoch.month,
            day: epoch.day,
            hour: epoch.hour,
            minute: epoch.minute,
            second: epoch.second,
            _nequick_g_arithmetic: Default::default(),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RinexSppObservationObject {
    satellite_id: String,
    pseudorange_m: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RinexSppCorrectionsObject {
    ionosphere: bool,
    troposphere: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RinexSppEpochInputsObject {
    epoch_index: usize,
    epoch: RinexSppEpochTimeObject,
    observations: Vec<RinexSppObservationObject>,
    t_rx_j2000_s: f64,
    t_rx_second_of_day_s: f64,
    day_of_year: f64,
    initial_guess: [f64; 4],
    corrections: RinexSppCorrectionsObject,
    glonass_channels: Vec<[i32; 2]>,
    klobuchar: KlobucharInput,
    #[serde(skip_serializing_if = "Option::is_none")]
    beidou_klobuchar: Option<KlobucharInput>,
    galileo_nequick: Option<GalileoNequickObject>,
    #[serde(skip_serializing_if = "Option::is_none")]
    met: Option<SurfaceMetInput>,
    #[serde(skip_serializing_if = "Option::is_none")]
    robust: Option<RobustInput>,
    qzss_clock: QzssClockInput,
    troposphere_model: TroposphereModelInput,
}

/// The rows as objects. Successive rows with the same SBAS grid have one handle of it.
fn assembled_rows<'a>(
    epochs: impl Iterator<Item = (usize, CoreObsEpochTime, &'a SolveInputs)>,
) -> Result<JsValue, JsValue> {
    let rows = js_sys::Array::new();
    let mut held: Option<(&SbasIonoGrid, JsValue)> = None;
    for (index, epoch, inputs) in epochs {
        let row = to_js(&RinexSppEpochInputsObject::new(index, epoch, inputs))?;
        if let Some(grid) = &inputs.sbas_iono {
            let handle = match &held {
                Some((same, handle)) if *same == grid => handle.clone(),
                _ => crate::sbas::SbasIonoGrid::from_core(grid.clone()).into(),
            };
            js_sys::Reflect::set(&row, &JsValue::from_str("sbasIono"), &handle)?;
            held = Some((grid, handle));
        }
        rows.push(&row);
    }
    Ok(rows.into())
}

impl RinexSppEpochInputsObject {
    fn new(epoch_index: usize, epoch: CoreObsEpochTime, inputs: &SolveInputs) -> Self {
        // A grid corrects every satellite, and a request states no coefficients beside it.
        let reads_sets = inputs.sbas_iono.is_none();
        let gps = if reads_sets {
            inputs.klobuchar
        } else {
            KlobucharCoeffs::UNSTATED
        };
        Self {
            epoch_index,
            epoch: epoch.into(),
            observations: inputs
                .observations
                .iter()
                .map(|observation| RinexSppObservationObject {
                    satellite_id: observation.satellite_id.to_string(),
                    pseudorange_m: observation.pseudorange_m,
                })
                .collect(),
            t_rx_j2000_s: inputs.t_rx_j2000_s,
            t_rx_second_of_day_s: inputs.t_rx_second_of_day_s,
            day_of_year: inputs.day_of_year,
            initial_guess: inputs.initial_guess,
            corrections: RinexSppCorrectionsObject {
                ionosphere: inputs.corrections.ionosphere,
                troposphere: inputs.corrections.troposphere,
            },
            klobuchar: gps.into(),
            beidou_klobuchar: inputs
                .beidou_klobuchar
                .filter(|_| reads_sets)
                .map(Into::into),
            galileo_nequick: inputs
                .galileo_nequick
                .filter(|_| reads_sets)
                .map(Into::into),
            met: (inputs.met != SurfaceMet::UNSTATED).then(|| SurfaceMetInput {
                pressure_hpa: inputs.met.pressure_hpa,
                temperature_k: inputs.met.temperature_k,
                relative_humidity: inputs.met.relative_humidity,
                _nequick_g_arithmetic: Default::default(),
            }),
            robust: inputs.robust.map(|r| RobustInput {
                huber_k: Some(r.huber_k),
                scale_floor_m: Some(r.scale_floor_m),
                max_outer: Some(r.max_outer),
                outer_tol_m: Some(r.outer_tol_m),
                _nequick_g_arithmetic: Default::default(),
            }),
            glonass_channels: inputs
                .glonass_channels
                .iter()
                .map(|(slot, channel)| [i32::from(*slot), i32::from(*channel)])
                .collect(),
            qzss_clock: inputs.qzss_clock.into(),
            troposphere_model: inputs.troposphere_model.into(),
        }
    }
}

/// Delegating ephemeris source for RINEX OBS / RTCM MSM SPP assembly and
/// solving, pairing any exposed ephemeris source with an optional broadcast
/// store for ionospheric coefficients, GLONASS FDMA channels, and SP3
/// broadcast-clock fallback.
#[wasm_bindgen]
#[derive(Clone)]
pub struct RinexSppSource {
    ephemeris: JsEphemerisSource,
    broadcast: Option<Arc<CoreBroadcastStore>>,
}

struct ReceiveScale;

impl AssemblyCall for ReceiveScale {
    type Output = Result<Option<CoreTimeScale>, JsValue>;
    fn run<S: AnySource + RinexSppAssemblySource>(self, source: &S) -> Self::Output {
        Ok(source.rinex_spp_receive_time_scale())
    }
}

impl RinexSppSource {
    /// Run a call of the engine that assembles observations over this source.
    pub(crate) fn assemble<R, C: AssemblyCall<Output = Result<R, JsValue>>>(
        &self,
        arithmetic: NequickGArithmetic,
        call: C,
    ) -> Result<R, JsValue> {
        self.ephemeris
            .assemble(self.broadcast.as_deref(), arithmetic, call)
    }

    fn receive_scale(&self) -> Result<Option<CoreTimeScale>, JsValue> {
        self.assemble(NequickGArithmetic::default(), ReceiveScale)
    }
}

#[wasm_bindgen]
impl RinexSppSource {
    /// Wrap any ephemeris source for RINEX SPP assembly, optionally paired with
    /// a broadcast navigation store for ionospheric and GLONASS metadata.
    #[wasm_bindgen(constructor)]
    pub fn new(
        ephemeris: &JsEphemerisSource,
        broadcast_context: Option<BroadcastEphemeris>,
    ) -> Self {
        Self {
            ephemeris: ephemeris.clone(),
            broadcast: broadcast_context.map(|b| b.inner),
        }
    }

    /// Wrap an ephemeris source paired with a broadcast navigation store for
    /// RINEX SPP assembly metadata and SP3 broadcast-clock fallback.
    #[wasm_bindgen(js_name = withBroadcastContext)]
    pub fn with_broadcast_context(
        ephemeris: &JsEphemerisSource,
        broadcast_context: &BroadcastEphemeris,
    ) -> Self {
        Self {
            ephemeris: ephemeris.clone(),
            broadcast: Some(Arc::clone(&broadcast_context.inner)),
        }
    }

    /// Whether the assembly has the metadata of a navigation product: one was supplied, or
    /// the ephemeris is one.
    #[wasm_bindgen(getter, js_name = hasBroadcastContext)]
    pub fn has_broadcast_context(&self) -> bool {
        self.broadcast.is_some() || self.ephemeris.is_navigation()
    }

    /// Time scale this source's ephemeris is queried in, or `undefined`.
    #[wasm_bindgen(getter, js_name = queryTimeScale)]
    pub fn query_time_scale(&self) -> Option<TimeScale> {
        self.ephemeris.query_time_scale()
    }

    /// Time scale of the receive epochs RINEX SPP assembly supplies to the solver.
    #[wasm_bindgen(getter, js_name = rinexSppReceiveTimeScale)]
    pub fn rinex_spp_receive_time_scale(&self) -> Result<Option<TimeScale>, JsValue> {
        Ok(self.receive_scale()?.map(Into::into))
    }

    /// Position in ECEF metres and optional clock offset in seconds at `tJ2000S`
    /// selected at `selectionJ2000S`, returning `null` when unavailable.
    #[wasm_bindgen(
        js_name = positionOptionalClockSelectedAtJ2000S,
        unchecked_return_type = "Ut1Validated<SelectedPositionOptionalClock> | null"
    )]
    pub fn position_optional_clock_selected_at_j2000_s(
        &self,
        satellite: &str,
        t_j2000_s: f64,
        selection_j2000_s: f64,
    ) -> Result<JsValue, JsValue> {
        self.ephemeris.position_optional_clock_selected_at_j2000_s(
            satellite,
            t_j2000_s,
            selection_j2000_s,
        )
    }

    /// View the underlying ephemeris as a polymorphic [`EphemerisSource`] handle.
    #[wasm_bindgen(js_name = asEphemerisSource)]
    pub fn as_ephemeris_source(&self) -> JsEphemerisSource {
        self.ephemeris.clone()
    }
}

struct RinexInputs<'a> {
    obs: &'a RinexObs,
    options: &'a CoreRinexSppOptions,
}

impl AssemblyCall for RinexInputs<'_> {
    type Output = Result<Vec<CoreRinexSppEpochInputs>, JsValue>;
    fn run<S: AnySource + RinexSppAssemblySource>(self, source: &S) -> Self::Output {
        core_spp_inputs_from_rinex_obs(&self.obs.inner, source, self.options)
            .map_err(|e| positioning_error(&rinex_spp_detail(&e)))
    }
}

/// Assemble parsed RINEX OBS epochs into SPP solve inputs over any ephemeris
/// source, or a [`RinexSppSource`] with a navigation product beside it.
///
/// `options` accepts `signalPolicy`, `corrections`, `initialGuess`,
/// `satellites`, `met`, `robust`, `qzssClock`, `galileoIonosphere`,
/// `nequickGArithmetic`, and `troposphereModel`. The rows do not carry
/// `nequickGArithmetic`: set it again in the request of the solve that takes a
/// row, which is exact otherwise.
///
/// Over an `SbasCorrectedEphemeris` whose store holds a usable grid at the epoch, `sbasIono`
/// of the row is a handle of that grid and the row has no coefficients. Successive rows can
/// have the same handle, which the caller frees. A stated `galileoIonosphere` other than
/// `"broadcast"` keeps the coefficients.
#[wasm_bindgen(js_name = sppInputsFromRinexObs)]
pub fn spp_inputs_from_rinex_obs_js(
    source: &RinexSppSource,
    obs: &RinexObs,
    options: JsValue,
) -> Result<JsValue, JsValue> {
    let (options, _) = rinex_spp_options(Some(obs.inner.header().version), options, None)?;
    let epochs = source.assemble(
        NequickGArithmetic::default(),
        RinexInputs {
            obs,
            options: &options,
        },
    )?;
    assembled_rows(
        epochs
            .iter()
            .map(|row| (row.epoch_index, row.epoch, &row.inputs)),
    )
}

#[derive(Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
struct MappedEpoch {
    epoch: RinexSppEpochTimeObject,
    t_rx_j2000_s: f64,
    #[serde(default, rename = "nequickGArithmetic")]
    _nequick_g_arithmetic: crate::ionosphere::MisplacedNequickGArithmetic,
}

fn map_msm_epoch(
    callback: &js_sys::Function,
    system: GnssSystem,
    raw: u32,
) -> Result<Option<(f64, CoreObsEpochTime)>, JsValue> {
    let value = callback.call2(&JsValue::UNDEFINED, &system.as_str().into(), &raw.into())?;
    let Some(mapped): Option<MappedEpoch> = crate::decode::from_value(value)
        .map_err(|e| type_error(&format!("invalid MSM epoch: {e}")))?
    else {
        return Ok(None);
    };
    // The assembler validates the original UTC label, including leap seconds.
    if !mapped.t_rx_j2000_s.is_finite() || !mapped.epoch.is_valid() {
        return Err(range_error("invalid MSM receive time"));
    }
    let e = mapped.epoch;
    Ok(Some((
        mapped.t_rx_j2000_s,
        CoreObsEpochTime {
            year: e.year,
            month: e.month,
            day: e.day,
            hour: e.hour,
            minute: e.minute,
            second: e.second,
        },
    )))
}

struct MsmInputs<'a> {
    messages: &'a [sidereon_core::rtcm::MsmMessage],
    options: &'a CoreRinexSppOptions,
    map_epoch: &'a js_sys::Function,
}

impl AssemblyCall for MsmInputs<'_> {
    type Output = Result<Vec<RtcmSppEpochInputs>, JsValue>;
    fn run<S: AnySource + RinexSppAssemblySource>(self, source: &S) -> Self::Output {
        let mut failure = None;
        let epochs = sidereon::spp_inputs_from_rtcm_msm(
            self.messages,
            source,
            self.options,
            &mut |system, raw| {
                if failure.is_some() {
                    return None;
                }
                map_msm_epoch(self.map_epoch, system, raw).unwrap_or_else(|error| {
                    failure = Some(error);
                    None
                })
            },
        );
        match failure {
            Some(error) => Err(error),
            None => epochs.map_err(|e| positioning_error(&rinex_spp_detail(&e))),
        }
    }
}

/// Assemble decoded RTCM observations in stream order, grouped by reference
/// station, system and raw epoch. The callback maps each group's system and raw
/// epoch to its civil label and receive time, or skips the group with null.
/// The civil label uses UTC, including valid positive leap seconds. A label that is
/// another instant than its `tRxJ2000S` throws a `RangeError`.
/// The default signal preferences are those of RINEX 3.03. The rows do not
/// carry `nequickGArithmetic`: set it again in the request of the solve that
/// takes a row, which is exact otherwise. `sbasIono` of a row is as in
/// `sppInputsFromRinexObs`.
#[wasm_bindgen(js_name = sppInputsFromRtcmMsm, unchecked_return_type = "RtcmSppEpochInputs[]")]
pub fn spp_inputs_from_rtcm_msm(
    source: &RinexSppSource,
    #[wasm_bindgen(unchecked_param_type = "(RtcmMsmMessage | RtcmMsmMessageInput)[]")]
    messages: Vec<JsValue>,
    #[wasm_bindgen(unchecked_param_type = "RtcmSppEpochMapper")] map_epoch: &js_sys::Function,
    #[wasm_bindgen(unchecked_optional_param_type = "RinexSppOptions | null")] options: JsValue,
) -> Result<JsValue, JsValue> {
    let messages = messages
        .into_iter()
        .map(crate::rtcm::checked_msm)
        .collect::<Result<Vec<_>, _>>()?;
    let (options, _) = rinex_spp_options(None, options, None)?;
    let epochs = source.assemble(
        NequickGArithmetic::default(),
        MsmInputs {
            messages: &messages,
            options: &options,
            map_epoch,
        },
    )?;
    let receive_scale = source.receive_scale()?;
    for row in &epochs {
        RinexSppEpochTimeObject::from(row.epoch)
            .check_receive_time(row.inputs.t_rx_j2000_s, receive_scale)?;
    }
    assembled_rows(
        epochs
            .iter()
            .map(|row| (row.epoch_index, row.epoch, &row.inputs)),
    )
}

struct RinexSolve<'a> {
    obs: &'a RinexObs,
    options: &'a CoreRinexSppOptions,
    with_geodetic: bool,
    policy: SolvePolicy,
}

impl AssemblyCall for RinexSolve<'_> {
    type Output = Result<Vec<RinexSppEpochSolution>, JsValue>;
    fn run<S: AnySource + RinexSppAssemblySource>(self, source: &S) -> Self::Output {
        core_solve_spp_from_rinex_obs_exact_with_policy(
            source,
            &self.obs.inner,
            self.options,
            self.with_geodetic,
            self.policy,
        )
        .map_err(|e| positioning_error(&rinex_spp_detail(&e)))
    }
}

/// Solve parsed RINEX OBS epochs serially over any ephemeris source, or a
/// [`RinexSppSource`] with a navigation product beside it.
///
/// `rinexOptions` selects `galileoIonosphere`, `qzssClock` and `troposphereModel`. Over an
/// `SbasCorrectedEphemeris` the grid of its GEO corrects the ionosphere where it is usable at
/// the epoch, unless a `galileoIonosphere` other than `"broadcast"` is stated; satellites
/// outside of the grid are left out.
/// `nequickGArithmetic` is `"exact"` (default) or `"fast"`, which is refused with
/// `galileoIonosphere: "gpsKlobuchar"`.
/// `solveOptions` accepts `withGeodetic`, `maxPdop`, `coarseSearchSeeds` and
/// `nequickGArithmetic`, which replaces that of `rinexOptions`. The returned batch keeps per-epoch solve failures, so
/// use `isOk(index)` before `solution(index)`.
///
/// The call is synchronous and blocks its thread; see `SppBatchOptions`.
#[wasm_bindgen(js_name = solveSppFromRinexObs)]
pub fn solve_spp_from_rinex_obs_js(
    source: &RinexSppSource,
    obs: &RinexObs,
    rinex_options: JsValue,
    solve_options: JsValue,
) -> Result<RinexSppSolutionBatch, JsValue> {
    let solve_options = rinex_solve_options(solve_options)?;
    let with_geodetic = solve_options.with_geodetic.unwrap_or(DEFAULT_WITH_GEODETIC);
    let policy = solve_options.stated_policy()?.to_core()?;
    let (rinex_options, arithmetic) = rinex_spp_options(
        Some(obs.inner.header().version),
        rinex_options,
        solve_options.nequick_g_arithmetic,
    )?;
    let epochs = source.assemble(
        arithmetic,
        RinexSolve {
            obs,
            options: &rinex_options,
            with_geodetic,
            policy,
        },
    )?;
    Ok(RinexSppSolutionBatch { epochs })
}

/// Per-epoch results returned by `solveSppFromRinexObs`.
#[wasm_bindgen]
pub struct RinexSppSolutionBatch {
    epochs: Vec<RinexSppEpochSolution>,
}

#[wasm_bindgen]
impl RinexSppSolutionBatch {
    /// Number of assembled RINEX epochs in the batch.
    #[wasm_bindgen(getter)]
    pub fn count(&self) -> usize {
        self.epochs.len()
    }

    /// Original RINEX OBS epoch index for assembled batch item `index`.
    #[wasm_bindgen(js_name = epochIndex)]
    pub fn epoch_index(&self, index: f64) -> Result<usize, JsValue> {
        let index = crate::error::index_arg(index, "index")?;

        self.epochs
            .get(index)
            .map(|epoch| epoch.epoch_index)
            .ok_or_else(|| range_error(&format!("epoch index {index} out of range")))
    }

    /// Whether assembled batch item `index` converged to a solution.
    #[wasm_bindgen(js_name = isOk)]
    pub fn is_ok(&self, index: f64) -> Result<bool, JsValue> {
        let index = crate::error::index_arg(index, "index")?;

        self.epochs
            .get(index)
            .map(|epoch| epoch.solution.is_ok())
            .ok_or_else(|| range_error(&format!("epoch index {index} out of range")))
    }

    /// The SPP solution for assembled batch item `index`.
    pub fn solution(&self, index: f64) -> Result<SppSolution, JsValue> {
        let index = crate::error::index_arg(index, "index")?;

        match self
            .epochs
            .get(index)
            .ok_or_else(|| range_error(&format!("epoch index {index} out of range")))?
            .solution
            .as_ref()
        {
            Ok(solution) => Ok(SppSolution::from_inner(solution.clone())),
            Err(error) => Err(positioning_error(&solve_policy_detail(error))),
        }
    }

    /// The solve failure of assembled batch item `index` as a
    /// `PositioningErrorDetail`, or `undefined` when it solved.
    #[wasm_bindgen(unchecked_return_type = "PositioningErrorDetail | undefined")]
    pub fn error(&self, index: f64) -> Result<JsValue, JsValue> {
        let index = crate::error::index_arg(index, "index")?;

        match self
            .epochs
            .get(index)
            .ok_or_else(|| range_error(&format!("epoch index {index} out of range")))?
            .solution
            .as_ref()
        {
            Ok(_) => Ok(JsValue::UNDEFINED),
            Err(error) => detail_to_js(&solve_policy_detail(error)),
        }
    }
}

/// Solve a batch of independent SPP epochs against this shared ephemeris.
///
/// `epochs` is an array of SPP request objects (the same `SppRequest` shape as
/// `solveSpp`), and each entry is solved with the options it states:
/// `withGeodetic`, the solution limits, `coarseSearchSeeds` and
/// `nequickGArithmetic`. An option stated in `options` replaces that of every
/// entry. Element `i` of the result corresponds to `epochs[i]` and is either a
/// solution or that epoch's solve error, as `solveSpp` gives it.
pub(crate) fn solve_batch(
    source: &dyn AnySource,
    epochs: JsValue,
    options: JsValue,
) -> Result<SppBatchSolution, JsValue> {
    let mut sbas_ionos = Vec::new();
    if js_sys::Array::is_array(&epochs) {
        for epoch in js_sys::Array::from(&epochs).iter() {
            validate_nested_validation_keys(&epoch)?;
            sbas_ionos.push(parse_sbas_iono_from_request(&epoch)?);
        }
    }
    let reqs: Vec<SppRequest> = crate::decode::from_value(epochs)
        .map_err(|e| type_error(&format!("invalid SPP batch epochs: {e}")))?;
    let opts: SppBatchOptions = if options.is_undefined() || options.is_null() {
        SppBatchOptions::default()
    } else {
        validate_nested_validation_keys(&options)?;
        crate::decode::from_value(options)
            .map_err(|e| type_error(&format!("invalid SPP batch options: {e}")))?
    };

    let shared = opts.stated_policy()?;
    // Limits stated for the batch are checked without an epoch too.
    shared.to_core()?;

    let mut inputs = Vec::with_capacity(reqs.len());
    let mut sbas_iter = sbas_ionos.into_iter();
    for req in &reqs {
        let (input, with_geodetic) =
            build_solve_inputs(req, sbas_iter.next().unwrap_or(None), source)?;
        inputs.push((
            input,
            opts.with_geodetic.unwrap_or(with_geodetic),
            shared.or(req.stated_policy()?).to_core()?,
        ));
    }

    let shared_arithmetic = opts.nequick_g_arithmetic.map(NequickGArithmetic::from);
    if inputs
        .iter()
        .any(|(input, ..)| input.corrections.ionosphere)
        && !inputs
            .iter()
            .any(|(input, ..)| evaluates_nequick(input, source, input.t_rx_j2000_s))
    {
        reject_unused_arithmetic(shared_arithmetic.unwrap_or_default())?;
    }

    let mut epochs = Vec::with_capacity(reqs.len());
    for (req, (input, with_geodetic, policy)) in reqs.iter().zip(inputs) {
        let arithmetic = opts
            .nequick_g_arithmetic
            .or(req.nequick_g_arithmetic)
            .unwrap_or_default();
        let source = NequickGArithmeticSource::new(source, arithmetic.into());
        let receive_epoch = exact_epoch(req, &input);
        epochs.push(
            solve_at(&source, input, receive_epoch, with_geodetic, policy)
                .map_err(|error| solve_policy_detail(&error)),
        );
    }

    Ok(SppBatchSolution { epochs })
}

/// The per-epoch results of a batch SPP solve, index-aligned to the input epochs.
/// Each epoch independently either converged to a solution or failed; query an
/// epoch with [`SppBatchSolution.isOk`] / [`SppBatchSolution.solution`] /
/// [`SppBatchSolution.error`].
#[wasm_bindgen]
pub struct SppBatchSolution {
    epochs: Vec<Result<ReceiverSolution, PositioningErrorDetail>>,
}

#[wasm_bindgen]
impl SppBatchSolution {
    /// Number of epochs in the batch (equals the input epoch count).
    #[wasm_bindgen(getter)]
    pub fn count(&self) -> usize {
        self.epochs.len()
    }

    /// Whether epoch `index` converged to a solution. Throws a `RangeError` for
    /// an out-of-range index.
    #[wasm_bindgen(js_name = isOk)]
    pub fn is_ok(&self, index: f64) -> Result<bool, JsValue> {
        let index = crate::error::index_arg(index, "index")?;

        self.epochs
            .get(index)
            .map(Result::is_ok)
            .ok_or_else(|| range_error(&format!("epoch index {index} out of range")))
    }

    /// The solution for epoch `index`. Throws a `RangeError` for an out-of-range
    /// index and a `PositioningError` carrying that epoch's failure when the
    /// epoch did not converge (check [`SppBatchSolution.isOk`] first).
    pub fn solution(&self, index: f64) -> Result<SppSolution, JsValue> {
        let index = crate::error::index_arg(index, "index")?;

        match self
            .epochs
            .get(index)
            .ok_or_else(|| range_error(&format!("epoch index {index} out of range")))?
        {
            Ok(solution) => Ok(SppSolution {
                inner: solution.clone(),
            }),
            Err(detail) => Err(positioning_error(detail)),
        }
    }

    /// The solve failure of epoch `index` as a `PositioningErrorDetail`, or
    /// `undefined` when the epoch converged. Throws a `RangeError` for an
    /// out-of-range index.
    #[wasm_bindgen(unchecked_return_type = "PositioningErrorDetail | undefined")]
    pub fn error(&self, index: f64) -> Result<JsValue, JsValue> {
        let index = crate::error::index_arg(index, "index")?;

        match self
            .epochs
            .get(index)
            .ok_or_else(|| range_error(&format!("epoch index {index} out of range")))?
        {
            Ok(_) => Ok(JsValue::UNDEFINED),
            Err(detail) => detail_to_js(detail),
        }
    }
}

/// Position solution with an optional Doppler velocity solve.
#[wasm_bindgen]
pub struct SppDopplerSolution {
    inner: CoreSppDopplerSolution,
}

#[wasm_bindgen]
impl SppDopplerSolution {
    /// Receiver position, clock, and covariance solution.
    #[wasm_bindgen(getter)]
    pub fn receiver(&self) -> SppSolution {
        SppSolution {
            inner: self.inner.receiver.clone(),
        }
    }

    /// Doppler-derived receiver velocity and clock drift, if the velocity rows solved.
    #[wasm_bindgen(getter)]
    pub fn velocity(&self) -> Option<VelocitySolution> {
        self.inner
            .velocity
            .clone()
            .map(VelocitySolution::from_inner)
    }

    /// Velocity-solve failure text when Doppler rows were present but unusable.
    #[wasm_bindgen(getter, js_name = velocityError)]
    pub fn velocity_error(&self) -> Option<String> {
        self.inner.velocity_error.map(|error| error.to_string())
    }
}

/// The result of an SPP solve.
#[wasm_bindgen]
pub struct SppSolution {
    pub(crate) inner: ReceiverSolution,
}

impl SppSolution {
    /// Wrap a core [`ReceiverSolution`] (used by the broadcast and fallback
    /// paths, which solve through their own core entry points).
    pub(crate) fn from_inner(inner: ReceiverSolution) -> Self {
        Self { inner }
    }
}

/// Satellite identifiers as strings.
pub(crate) fn sat_tokens(sats: &[GnssSatelliteId]) -> Vec<String> {
    sats.iter().map(ToString::to_string).collect()
}

#[wasm_bindgen]
impl SppSolution {
    /// Satellites whose state the solve extrapolated: the receive and the
    /// transmission epoch both lie outside the records of the satellite in the
    /// precise product, by up to 900 s. Their orbit error can reach decimetres.
    #[wasm_bindgen(getter, js_name = extrapolatedSats)]
    pub fn extrapolated_sats(&self) -> Vec<String> {
        sat_tokens(&self.inner.extrapolated_sats)
    }

    /// ECEF position as a `Float64Array` `[x, y, z]`, metres.
    #[wasm_bindgen(getter, js_name = positionM)]
    pub fn position_m(&self) -> Vec<f64> {
        vec![
            self.inner.position.x_m,
            self.inner.position.y_m,
            self.inner.position.z_m,
        ]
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

    /// Receiver clock bias, seconds.
    #[wasm_bindgen(getter, js_name = rxClockS)]
    pub fn rx_clock_s(&self) -> f64 {
        self.inner.rx_clock_s
    }

    /// Receiver clock drift in seconds per second when a Doppler solve was fused.
    #[wasm_bindgen(getter, js_name = rxClockDriftSS)]
    pub fn rx_clock_drift_s_s(&self) -> Option<f64> {
        self.inner.rx_clock_drift_s_s
    }

    /// ECEF position covariance, flat row-major 3-by-3 in square metres.
    #[wasm_bindgen(getter, js_name = positionCovarianceEcefM2)]
    pub fn position_covariance_ecef_m2(&self) -> Vec<f64> {
        mat3_flat(&self.inner.position_covariance.ecef_m2)
    }

    /// ENU position covariance, flat row-major 3-by-3 in square metres.
    #[wasm_bindgen(getter, js_name = positionCovarianceEnuM2)]
    pub fn position_covariance_enu_m2(&self) -> Vec<f64> {
        mat3_flat(&self.inner.position_covariance.enu_m2)
    }

    /// `[latRad, lonRad, heightM]` as a `Float64Array` if the solve was asked
    /// for geodetic output, otherwise `undefined`.
    #[wasm_bindgen(getter)]
    pub fn geodetic(&self) -> Option<Vec<f64>> {
        self.inner
            .geodetic
            .map(|g| vec![g.lat_rad, g.lon_rad, g.height_m])
    }

    /// Satellite tokens used in the accepted solution, ascending.
    #[wasm_bindgen(getter, js_name = usedSats)]
    pub fn used_sats(&self) -> Vec<String> {
        self.inner
            .used_sats
            .iter()
            .map(|sat| sat.to_string())
            .collect()
    }

    /// Post-fit residuals, metres, index-aligned to `usedSats`.
    #[wasm_bindgen(getter, js_name = residualsM)]
    pub fn residuals_m(&self) -> Vec<f64> {
        self.inner.residuals_m.clone()
    }

    /// Root mean square of the unweighted post-fit residuals, metres.
    #[wasm_bindgen(getter, js_name = residualRmsM)]
    pub fn residual_rms_m(&self) -> f64 {
        self.inner.residual_rms_m()
    }

    /// Pseudorange variance in square metres, aligned with `usedSats` and
    /// `residualsM`; this is the variance used by the solve before robust
    /// reweighting.
    #[wasm_bindgen(getter, js_name = pseudorangeVariancesM2)]
    pub fn pseudorange_variances_m2(&self) -> Vec<f64> {
        self.inner.pseudorange_variances_m2.clone()
    }

    /// Effective inverse-variance weight, including any final robust Huber
    /// factor, aligned with `usedSats`, `residualsM`, and `pseudorangeVariancesM2`.
    #[wasm_bindgen(getter)]
    pub fn weights(&self) -> Vec<f64> {
        self.inner.weights.clone()
    }

    /// Satellites left out of the solve, in observation order, each as
    /// `{ satelliteId, reason }`. `reason` is the first that applies, tested
    /// in the order `"noEphemeris"`, `"lowElevation"`, `"sbasIonoUncovered"`,
    /// `"ionosphereCarrierUnresolved"`; `"sbasWithdrawn"` comes from the
    /// augmentation paths.
    #[wasm_bindgen(getter, js_name = rejectedSats, unchecked_return_type = "SppRejectedSatellite[]")]
    pub fn rejected_sats(&self) -> Result<JsValue, JsValue> {
        let rows: Vec<RejectedSatJs> = self
            .inner
            .rejected_sats
            .iter()
            .map(RejectedSatJs::from)
            .collect();
        to_js(&rows)
    }

    /// Geometry observability and covariance-validation diagnostics for this
    /// solved design. `ZeroRedundancy` marks unvalidated snapshot covariance
    /// bounds, `Weak` leaves large bounds unclamped, and rank-deficient designs
    /// are returned as a singular-geometry `Error` rather than a solution.
    #[wasm_bindgen(getter, js_name = geometryQuality)]
    pub fn geometry_quality(&self) -> GeometryQuality {
        self.inner.geometry_quality.into()
    }

    /// Degrees of freedom in the accepted solve: `usedCount - (3 + clocks)`.
    #[wasm_bindgen(getter)]
    pub fn redundancy(&self) -> i32 {
        self.inner.metadata.redundancy as i32
    }

    /// Whether residual-based RAIM can test the accepted solve.
    #[wasm_bindgen(getter, js_name = raimCheckable)]
    pub fn raim_checkable(&self) -> bool {
        self.inner.metadata.raim_checkable
    }

    /// The UT1 departure the ephemeris source accepted under a permissive UT1
    /// policy while producing a satellite state for this solve:
    /// `"beforeCoverage"` or `"afterCoverage"`, or `undefined` when every state
    /// was produced inside UT1 coverage or read no UT1.
    #[wasm_bindgen(getter, js_name = ut1Degraded, unchecked_return_type = "Ut1DegradeReason | undefined")]
    pub fn ut1_degraded(&self) -> Option<String> {
        self.inner
            .metadata
            .ut1_degraded
            .map(|reason| degrade_reason_label(reason).to_owned())
    }

    /// Dilution-of-precision scalars (GDOP/PDOP/HDOP/VDOP/TDOP) from the
    /// converged geometry, or `undefined` when the converged geometry is
    /// rank-deficient. The same `Dop` produced by [`gnssDop`](crate::gnss_dop).
    #[wasm_bindgen(getter)]
    pub fn dop(&self) -> Option<Dop> {
        self.inner.dop.clone().map(Dop::from)
    }

    /// RTKLIB-style DOP using one shared receiver clock.
    #[wasm_bindgen(getter, js_name = rtklibSingleClockDop)]
    pub fn rtklib_single_clock_dop(&self) -> Option<Dop> {
        self.inner.rtklib_single_clock_dop.clone().map(Dop::from)
    }

    /// Per-constellation time (clock) DOP as a `{ system, tdop }[]`, one entry
    /// per GNSS in the solve in ascending system order (the same order as the
    /// per-system clocks). The first entry's `tdop` equals the reference clock's
    /// `dop.tdop`. Empty when the converged geometry is rank-deficient.
    /// How the solve ran and ended: `{ iterations, converged, status,
    /// outerIterations, finalRobustScaleM, ionosphereApplied,
    /// troposphereApplied, usedCount }`. `converged` describes the whole solve:
    /// `status` is `"SelectionSettled"` when it converged, and
    /// `"OuterBudgetExhausted"` or `"OuterOscillation"` when a robust solve did
    /// not settle.
    #[wasm_bindgen(getter, unchecked_return_type = "SppSolveMetadata")]
    pub fn metadata(&self) -> Result<JsValue, JsValue> {
        let m = &self.inner.metadata;
        SppMetadataJs {
            iterations: m.iterations,
            converged: m.converged,
            status: solve_status_label(m.status),
            outer_iterations: m.outer_iterations,
            final_robust_scale_m: m.final_robust_scale_m,
            ionosphere_applied: m.ionosphere_applied,
            troposphere_applied: m.troposphere_applied,
            used_count: m.used_count,
            systems: m.systems.iter().map(|system| system.as_str()).collect(),
            ionosphere_models: applied_ionosphere(&self.inner),
        }
        .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
        .map_err(|e| engine_error(e.to_string()))
    }

    #[wasm_bindgen(getter, js_name = systemTdops, unchecked_return_type = "Array<{ system: string; tdop: number }>")]
    pub fn system_tdops(&self) -> Result<JsValue, JsValue> {
        let out: Vec<SystemTdopJs> = self
            .inner
            .system_tdops
            .iter()
            .map(|(system, tdop)| SystemTdopJs {
                system: system_label(*system).to_string(),
                tdop: *tdop,
            })
            .collect();
        serde_wasm_bindgen::to_value(&out).map_err(|e| engine_error(e.to_string()))
    }
}

// The rejected-satellite shape shared by `SppSolution.rejectedSats` and
// `StaticSolution.rejectedSats`. `wasm-pack` writes it into both `sidereon.d.ts`
// targets; `types/sidereon-extra.d.ts` re-exports it.
#[wasm_bindgen(typescript_custom_section)]
const TS_SPP_DEFINITIONS: &str = r#"
/**
 * Why a satellite was left out of a solve. Selection reports the first reason
 * that applies, tested in the order noEphemeris, lowElevation,
 * sbasIonoUncovered, ionosphereCarrierUnresolved.
 */
/**
 * How a solve ended. The first four end one trust-region solve;
 * SelectionSettled (converged) and OuterBudgetExhausted (not converged) end an
 * SPP or static solve as a whole.
 */
export type SolveStatus =
  | "GradientTolerance"
  | "CostTolerance"
  | "StepTolerance"
  | "MaxEvaluations"
  | "SelectionSettled"
  | "OuterBudgetExhausted"
  | "OuterOscillation";

/** How an SPP solve ran and ended. */
export interface SppSolveMetadata {
  iterations: number;
  converged: boolean;
  status: SolveStatus;
  outerIterations: number;
  finalRobustScaleM: number | null;
  ionosphereApplied: boolean;
  troposphereApplied: boolean;
  usedCount: number;
  systems: string[];
  /** The model that corrected the ionosphere of each system; empty without that correction. */
  ionosphereModels: AppliedIonosphere[];
}

/**
 * The ionosphere model that corrected the satellites of one system. The Klobuchar
 * models differ in their coefficients and in the carrier their delay is scaled from:
 * L1 for the GPS and QZSS sets, B1I for the BeiDou set and L5 for the NavIC set.
 */
export interface AppliedIonosphere {
  system: string;
  model:
    | "gpsKlobuchar"
    | "beidouKlobuchar"
    | "nequickG"
    | "qzssWideAreaKlobuchar"
    | "qzssJapanAreaKlobuchar"
    | "navicKlobuchar"
    | "sbasGrid"
    | "unknown";
}

/** How a static solve ran and ended. */
export interface StaticSolveMetadata {
  iterations: number;
  converged: boolean;
  status: SolveStatus;
  outerIterations: number;
  finalRobustScaleM: number | null;
  usedMeasurements: number;
  nParameters: number;
  redundancy: number;
}

export type SppRejectionReason =
  | "nonFinitePseudorange"
  | "nonPositivePseudorange"
  | "noEphemeris"
  | "ssrCorrectionExceedsLimit"
  | "lowElevation"
  | "sbasWithdrawn"
  | "sbasIonoUncovered"
  | "ionosphereCarrierUnresolved";

/**
 * A satellite left out of a solve, with the first reason that applies. An
 * oversized SSR correction also carries the size that exceeded the limit.
 */
export type SppRejectedSatellite =
  | { satelliteId: string; reason: "ssrCorrectionExceedsLimit"; ssrCorrectionSize: SsrCorrectionSize }
  | { satelliteId: string; reason: Exclude<SppRejectionReason, "ssrCorrectionExceedsLimit"> };
"#;

#[cfg(test)]
mod drift_tests {
    //! The binding holds no robust-reweighting default of its own: every absent
    //! field resolves from the canonical `sidereon_core::positioning` constant.
    use super::*;

    fn no_satellites() -> CoreBroadcastStore {
        CoreBroadcastStore::new(Vec::new()).expect("a store can be empty")
    }

    #[test]
    fn robust_defaults_track_core() {
        let config = RobustInput::default()
            .to_config()
            .expect("engine-default robust tuning is valid");
        assert_eq!(config.huber_k, DEFAULT_HUBER_K);
        assert_eq!(config.scale_floor_m, DEFAULT_ROBUST_SCALE_FLOOR_M);
        assert_eq!(config.max_outer, DEFAULT_ROBUST_MAX_OUTER);
        assert_eq!(config.outer_tol_m, DEFAULT_ROBUST_OUTER_TOL_M);
    }

    #[test]
    fn solve_status_mapping_includes_nonconverged_outer_oscillation() {
        assert_eq!(
            solve_status_label(SolveStatus::SelectionSettled),
            "SelectionSettled"
        );
        assert_eq!(
            solve_status_label(SolveStatus::OuterBudgetExhausted),
            "OuterBudgetExhausted"
        );
        assert_eq!(
            solve_status_label(SolveStatus::OuterOscillation),
            "OuterOscillation"
        );
    }

    #[test]
    fn solve_input_selectors_default_and_cover_every_core_variant() {
        let make_request = |selectors: &str| {
            serde_json::from_str::<SppRequest>(&format!(
                r#"{{"observations":[{{"satelliteId":"G01","pseudorangeM":22000000.0}}],"tRxJ2000S":0.0,"tRxSecondOfDayS":0.0,"dayOfYear":1.0{selectors}}}"#
            ))
            .expect("valid SPP request")
        };
        let (defaults, _) = build_solve_inputs(&make_request(""), None, &no_satellites())
            .expect("SPP default selector choices are valid");
        assert_eq!(defaults.corrections, Corrections::default());
        assert_eq!(defaults.klobuchar, KlobucharCoeffs::UNSTATED);
        assert_eq!(defaults.qzss_clock, QzssClock::default());
        assert_eq!(defaults.troposphere_model, TroposphereModel::default());

        let (selected, _) = build_solve_inputs(
            &make_request(r#", "qzssClock":"separate","troposphereModel":"saastamoinenNiell","corrections":{"troposphere":true}"#),
            None,
            &no_satellites(),
        )
        .expect("every public selector variant maps to its core value");
        assert_eq!(selected.qzss_clock, QzssClock::Separate);
        assert_eq!(
            selected.troposphere_model,
            TroposphereModel::SaastamoinenNiell
        );

        assert!(serde_json::from_str::<SppRequest>(
            r#"{"observations":[{"satelliteId":"G01","pseudorangeM":22000000.0}],"tRxJ2000S":0.0,"tRxSecondOfDayS":0.0,"dayOfYear":1.0,"qzssClock":"own"}"#
        )
        .is_err());
    }
}

/// When to run RTKLIB's ordered leave-one-out fault exclusion search.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum RtklibFaultExclusion {
    /// Run the full solve alone.
    Off,
    /// Run exclusion when the full solve fails, as in `pntpos`.
    OnFailure,
    /// Run exclusion even when the full solve succeeds.
    Always,
}

impl From<RtklibFaultExclusion> for sidereon_core::positioning::RtklibFaultExclusion {
    fn from(value: RtklibFaultExclusion) -> Self {
        match value {
            RtklibFaultExclusion::Off => Self::Off,
            RtklibFaultExclusion::OnFailure => Self::OnFailure,
            RtklibFaultExclusion::Always => Self::Always,
        }
    }
}

impl TryFrom<sidereon_core::positioning::RtklibFaultExclusion> for RtklibFaultExclusion {
    type Error = JsValue;

    fn try_from(value: sidereon_core::positioning::RtklibFaultExclusion) -> Result<Self, JsValue> {
        use sidereon_core::positioning::RtklibFaultExclusion as Core;
        match value {
            Core::Off => Ok(Self::Off),
            Core::OnFailure => Ok(Self::OnFailure),
            Core::Always => Ok(Self::Always),
            _ => Err(range_error("unsupported RtklibFaultExclusion value")),
        }
    }
}

fn parse_rtklib_fault_exclusion(
    value: f64,
) -> Result<sidereon_core::positioning::RtklibFaultExclusion, JsValue> {
    use sidereon_core::positioning::RtklibFaultExclusion as Core;
    const VALUES: [Core; 3] = [Core::Off, Core::OnFailure, Core::Always];
    VALUES
        .get(index_arg(value, "faultExclusion")?)
        .copied()
        .ok_or_else(|| range_error("faultExclusion must be an RtklibFaultExclusion value"))
}

/// Options for RTKLIB's single-frequency broadcast SPP estimator.
#[wasm_bindgen]
#[derive(Clone, Copy)]
pub struct RtklibSppOptions(sidereon_core::positioning::RtklibSppOptions);

#[wasm_bindgen]
impl RtklibSppOptions {
    #[wasm_bindgen(js_name = __cloneHandle, skip_typescript)]
    pub fn clone_handle(&self) -> Self {
        *self
    }

    /// Build RTKLIB SPP options, using core defaults for any omitted argument.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_optional_param_type = "number | null")] elevation_mask_rad: Option<
            f64,
        >,
        #[wasm_bindgen(unchecked_optional_param_type = "RtklibFaultExclusion | null")]
        fault_exclusion: Option<f64>,
    ) -> Result<Self, JsValue> {
        let mut inner = sidereon_core::positioning::RtklibSppOptions::default();
        if let Some(mask) = elevation_mask_rad {
            inner.elevation_mask_rad = mask;
        }
        if let Some(exclusion) = fault_exclusion {
            inner.fault_exclusion = parse_rtklib_fault_exclusion(exclusion)?;
        }
        Ok(Self(inner))
    }

    /// Core default options.
    #[wasm_bindgen(js_name = default)]
    pub fn default_value() -> Self {
        Self(sidereon_core::positioning::RtklibSppOptions::default())
    }

    /// Inclusive elevation cutoff in radians.
    #[wasm_bindgen(getter, js_name = elevationMaskRad)]
    pub fn elevation_mask_rad(&self) -> f64 {
        self.0.elevation_mask_rad
    }

    /// Policy for trying one-satellite exclusions.
    #[wasm_bindgen(getter, js_name = faultExclusion)]
    pub fn fault_exclusion(&self) -> Result<RtklibFaultExclusion, JsValue> {
        self.0.fault_exclusion.try_into()
    }
}

/// Single-frequency broadcast SPP estimate and diagnostics from RTKLIB's estimator.
#[wasm_bindgen]
#[derive(Clone)]
pub struct RtklibSppSolution(sidereon_core::positioning::RtklibSppSolution);

#[wasm_bindgen]
impl RtklibSppSolution {
    /// Receiver ECEF position in metres as a length-3 `Float64Array`, after the last update.
    #[wasm_bindgen(getter, js_name = positionM)]
    pub fn position_m(&self) -> Vec<f64> {
        self.0.position_m.to_vec()
    }

    /// GPS clock offset in seconds.
    #[wasm_bindgen(getter, js_name = gpsClockS)]
    pub fn gps_clock_s(&self) -> f64 {
        self.0.gps_clock_s
    }

    /// Inter-system clock offsets in seconds (GLONASS, Galileo, BeiDou, NavIC, QZSS).
    #[wasm_bindgen(getter, js_name = interSystemClockS)]
    pub fn inter_system_clock_s(&self) -> Vec<f64> {
        self.0.inter_system_clock_s.to_vec()
    }

    /// Count of least-squares updates in the selected solve.
    #[wasm_bindgen(getter)]
    pub fn iterations(&self) -> usize {
        self.0.iterations
    }

    /// Reverse-order dot product of the pre-update whitened residuals.
    #[wasm_bindgen(getter, js_name = chiSquare)]
    pub fn chi_square(&self) -> f64 {
        self.0.chi_square
    }

    /// Satellites retained at the last pre-update iterate, in observation order.
    #[wasm_bindgen(getter, js_name = usedSatellites)]
    pub fn used_satellites(&self) -> Vec<String> {
        self.0
            .used_satellites
            .iter()
            .map(ToString::to_string)
            .collect()
    }

    /// Unweighted residuals in metres at the last pre-update iterate.
    #[wasm_bindgen(getter, js_name = residualsM)]
    pub fn residuals_m(&self) -> Vec<f64> {
        self.0.residuals_m.clone()
    }

    /// Pseudorange variances in square metres at the last pre-update iterate.
    #[wasm_bindgen(getter, js_name = variancesM2)]
    pub fn variances_m2(&self) -> Vec<f64> {
        self.0.variances_m2.clone()
    }

    /// Satellite dropped by a successful fault exclusion, if any.
    #[wasm_bindgen(getter)]
    pub fn excluded(&self) -> Option<String> {
        self.0.excluded.map(|sat| sat.to_string())
    }

    /// Single-clock geometry at the last pre-update iterate.
    #[wasm_bindgen(getter)]
    pub fn dop(&self) -> Dop {
        self.0.dop.clone().into()
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RtklibSppRequestInput {
    observations: Vec<ObservationInput>,
    #[serde(default)]
    initial_position_m: Option<Vec<f64>>,
    #[serde(default)]
    corrections: CorrectionsInput,
    klobuchar: Option<KlobucharInput>,
    #[serde(default)]
    pseudorange_code: PseudorangeCodeInput,
    #[serde(default, rename = "nequickGArithmetic")]
    _nequick_g_arithmetic: crate::ionosphere::MisplacedNequickGArithmetic,
}

fn rtklib_spp_error(error: sidereon_core::positioning::RtklibSppError) -> JsValue {
    use sidereon_core::positioning::RtklibSppError as E;
    let kind = match error {
        E::InvalidInput => "invalidInput",
        E::Singular => "singular",
        E::IterationLimit => "iterationLimit",
        E::Gdop => "gdop",
        E::MissingGroupDelay => "missingGroupDelay",
        _ => "unknown",
    };
    typed_error(
        "RtklibSppError",
        &error.to_string(),
        serde_json::json!({"kind": kind}),
    )
}

/// Solve a single-frequency broadcast epoch with RTKLIB's iterative normal equations.
///
/// `receiveEpoch` in GPST supplies reception time for ephemeris selection, light time
/// and ionosphere corrections. `request` carries only the fields this solver reads:
/// `observations`, optional `initialPositionM`, `corrections`, `klobuchar`, and
/// `pseudorangeCode` (must be `"singleFrequency"`). Both corrections are on unless
/// `corrections` states one as `false`. `klobuchar` corrects every system; without it
/// the solve takes the GPS coefficients of `source`, and throws `invalidInput` if
/// there are none. It takes no `sbasIono`: assemble the rows for it over the
/// navigation product and not over an `SbasCorrectedEphemeris`.
#[wasm_bindgen(js_name = solveRtklib)]
pub fn solve_rtklib(
    source: &BroadcastEphemeris,
    #[wasm_bindgen(unchecked_param_type = "RtklibSppRequest")] request: JsValue,
    receive_epoch: &RtklibEpoch,
    options: Option<RtklibSppOptions>,
) -> Result<RtklibSppSolution, JsValue> {
    reject_unknown_keys(
        &request,
        "RTKLIB SPP request",
        &[
            "observations",
            "initialPositionM",
            "corrections",
            "klobuchar",
            "pseudorangeCode",
        ],
    )?;
    if let Ok(corrections) = js_sys::Reflect::get(&request, &JsValue::from_str("corrections")) {
        if !corrections.is_null() && !corrections.is_undefined() {
            reject_unknown_keys(&corrections, "corrections", &["ionosphere", "troposphere"])?;
        }
    }
    if let Ok(klobuchar) = js_sys::Reflect::get(&request, &JsValue::from_str("klobuchar")) {
        if !klobuchar.is_null() && !klobuchar.is_undefined() {
            reject_unknown_keys(&klobuchar, "klobuchar", &["alpha", "beta"])?;
        }
    }
    let input: RtklibSppRequestInput = crate::decode::part_from_value(request)
        .map_err(|error| type_error(&format!("invalid RTKLIB SPP request: {error}")))?;
    let initial_position = match input.initial_position_m {
        Some(values) => crate::marshal::vec3("initialPositionM", &values)?,
        None => [0.0; 3],
    };
    let observations: Vec<Observation> = input
        .observations
        .iter()
        .map(|obs| {
            let satellite_id = GnssSatelliteId::from_str(&obs.satellite_id).map_err(|e| {
                type_error(&format!("invalid satelliteId {:?}: {e}", obs.satellite_id))
            })?;
            Ok(Observation {
                satellite_id,
                pseudorange_m: obs.pseudorange_m,
            })
        })
        .collect::<Result<Vec<_>, JsValue>>()?;
    let corrections = input.corrections.to_core();
    let solve_inputs = SolveInputs {
        observations,
        t_rx_j2000_s: 0.0,
        t_rx_second_of_day_s: 0.0,
        day_of_year: 1.0,
        initial_guess: [
            initial_position[0],
            initial_position[1],
            initial_position[2],
            0.0,
        ],
        corrections,
        klobuchar: gps_set(input.klobuchar),
        beidou_klobuchar: None,
        galileo_nequick: None,
        sbas_iono: None,
        glonass_channels: BTreeMap::new(),
        met: SurfaceMet::default(),
        robust: None,
        pseudorange_code: input.pseudorange_code.into(),
        qzss_clock: QzssClock::Gps,
        troposphere_model: TroposphereModel::Rtklib,
    };
    let opts = options.map(|opt| opt.0).unwrap_or_default();
    sidereon_core::positioning::solve_rtklib(&source.inner, &solve_inputs, receive_epoch.0, opts)
        .map(RtklibSppSolution)
        .map_err(rtklib_spp_error)
}

#[wasm_bindgen(typescript_custom_section)]
const RTKLIB_SPP_TYPES: &str = r#"
/** Input request for `solveRtklib`, carrying only the fields the estimator reads. */
export interface RtklibSppRequest {
    observations: SppObservation[];
    initialPositionM?: Vec3 | null;
    corrections?: SppCorrections | null;
    /** GPS coefficients, for every system. Left out, those of the navigation product. */
    klobuchar?: { alpha: Vec4; beta: Vec4 } | null;
    /** Defaults to "singleFrequency"; any other code is refused with RtklibSppError("invalidInput"). */
    pseudorangeCode?: PseudorangeCode | null;
}

/** Details returned by `RtklibSppError`. */
export type RtklibSppErrorDetail =
    | { kind: "invalidInput" }
    | { kind: "singular" }
    | { kind: "iterationLimit" }
    | { kind: "gdop" }
    | { kind: "missingGroupDelay" }
    | { kind: "unknown" };

/** Error thrown by `solveRtklib`. */
export interface RtklibSppError extends Error {
    readonly name: "RtklibSppError";
    readonly kind: RtklibSppErrorDetail["kind"];
    readonly detail: RtklibSppErrorDetail;
}
"#;
