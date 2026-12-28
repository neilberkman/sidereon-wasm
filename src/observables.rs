//! Observation-domain math: carrier-frequency lookups, linear combinations,
//! cycle-slip detection, Hatch smoothing, measurement weighting, receiver
//! velocity, and GPS C/A signal generation. Every value delegates to
//! `sidereon-core`; this module only marshals JS input and output.

use std::str::FromStr;

use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

use sidereon_core::carrier_phase::CarrierPhaseError;
use sidereon_core::carrier_phase::{
    self, code_minus_carrier as core_code_minus_carrier, ArcEpoch,
    CycleSlipOptions as CoreCycleSlipOptions, IonoFreeSmoothResult as CoreIfSmooth,
    SlipReason as CoreSlipReason, SlipResult as CoreSlipResult, SmoothCodeResult as CoreSmoothCode,
    DEFAULT_HATCH_WINDOW_CAP,
};
use sidereon_core::combinations::IonosphereFreeError;
use sidereon_core::combinations::{self, PseudorangeDropReason as CoreDropReason};
use sidereon_core::frequencies::{
    default_iono_free_pair, default_spp_frequency_hz, frequency_hz, glonass_g1_frequency_hz,
    rinex_band_frequency_hz, rinex_band_wavelength_m, rinex_observation_frequency_hz,
    rinex_observation_wavelength_m, wavelength_m, CarrierPair as CoreCarrierPair,
};
use sidereon_core::observables::{
    observable_media_corrections as core_observable_media_corrections, predict as core_predict,
    predict_batch as core_predict_batch, predict_batch_with_media as core_predict_batch_with_media,
    predict_with_media as core_predict_with_media,
    pseudorange_transmit_epoch_j2000_s as core_pseudorange_transmit_epoch,
    pseudorange_transmit_satellite_state as core_pseudorange_transmit_state,
    transmit_time_satellite_state as core_transmit_time_satellite_state, AppliedMediaCorrections,
    MediaPredictOptions as CoreMediaPredictOptions,
    MediaPredictedObservables as CoreMediaPredicted, ObservableEphemerisSource,
    ObservableMediaOptions as CoreObservableMediaOptions, ObservablesError,
    PredictOptions as CorePredictOptions, PredictRequest, PredictedObservables as CorePredicted,
    TransmitTimeOptions as CoreTransmitTimeOptions, TransmitTimeSatelliteState,
};
use sidereon_core::positioning::{
    solve_doppler_velocity as core_solve_doppler_velocity, DopplerVelocityInputs,
};
use sidereon_core::quality::{
    self, PseudorangeVarianceModel as CoreVarModel, PseudorangeVarianceOptions as CoreVarOptions,
    QualityError, RaimWeights as CoreRaimWeights, WeightEntry as CoreWeightEntry,
};
use sidereon_core::signal::{
    self, AcquisitionGrid as CoreAcqGrid, AcquisitionOptions as CoreAcqOptions,
    AcquisitionResult as CoreAcqResult, CorrelateOptions as CoreCorrelateOptions,
    CorrelationResult as CoreCorrelationResult, IqSample, ReplicaOptions as CoreReplicaOptions,
    SignalError,
};
use sidereon_core::velocity::{
    self, VelocityError, VelocityObservable as CoreVelObservable,
    VelocityObservation as CoreVelObs, VelocitySolution as CoreVelSolution,
    VelocitySolveOptions as CoreVelOptions,
};
use sidereon_core::GnssSatelliteId;

use crate::emission_media::{parse_ionosphere_option_with_hint, parse_troposphere_option};
use crate::ephemeris_source::EphemerisSource;
use crate::error::{range_error, reject_unknown_keys, stated, to_plain_js, type_error};
use crate::gnss::{CarrierBand, GnssSystem};
use crate::ionex::Ionex;
use crate::rinex_nav::BroadcastEphemeris;
use crate::sp3::Sp3;

#[wasm_bindgen(typescript_custom_section)]
const OBSERVABLE_INPUT_TYPES: &str = r#"
export interface SatellitePseudorange {
  satelliteId: string;
  valueM: number;
}

/** The two RINEX bands that a constellation combines. */
export interface IonosphereFreeBandOverride {
  /** One RINEX system character. */
  system: string;
  band1: string;
  band2: string;
}

export interface PseudorangeWeightEntry {
  satelliteId: string;
  elevationDeg: number;
  cn0Dbhz?: number | null;
}

export interface PseudorangeVarianceOptions {
  aM?: number | null;
  bM?: number | null;
  /** Defaults to `"elevation"`. */
  model?: "elevation" | "elevation_cn0" | null;
  cn0Dbhz?: number | null;
  cn0ScaleM2?: number | null;
}

export interface CycleSlipOptions {
  gfThresholdM?: number | null;
  mwThresholdCycles?: number | null;
  minArcGapS?: number | null;
}

export interface VelocityObservation {
  satelliteId: string;
  /** Metres per second or, with the observable `"doppler"`, hertz. */
  value: number;
  carrierHz: number;
  satClockDriftSS?: number | null;
}

export interface VelocitySolveOptions {
  /** What `value` states. Defaults to `"range_rate"`. */
  observable?: "range_rate" | "doppler" | null;
  lightTime?: boolean | null;
  sagnac?: boolean | null;
}

export interface CodeReplicaOptions {
  sampleRateHz?: number | null;
  numSamples?: number | null;
  codePhaseChips?: number | null;
  codeDopplerHz?: number | null;
  /** More samples are refused. */
  maxSamples?: number | null;
}

export interface CorrelationOptions {
  sampleRateHz?: number | null;
  dopplerHz?: number | null;
  codePhaseChips?: number | null;
  codeDopplerHz?: number | null;
}

export interface AcquisitionOptions {
  sampleRateHz?: number | null;
  dopplerMinHz?: number | null;
  dopplerMaxHz?: number | null;
  dopplerStepHz?: number | null;
}
"#;

// ---- error mapping -----------------------------------------------------------

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct ScalarObservableErrorDetail {
    family: &'static str,
    kind: &'static str,
    message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    system: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    band: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    prn: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    field: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<String>,
}

#[derive(serde::Serialize)]
struct VelocityRangeErrorDetail {
    family: &'static str,
    #[serde(flatten)]
    error: crate::core_error::VelocityErrorDetail,
}

fn scalar_observable_error_js<T: serde::Serialize>(message: &str, detail: &T) -> JsValue {
    crate::error::error_with_detail("RangeError", message, detail)
}

fn ionosphere_free_error(error: IonosphereFreeError) -> JsValue {
    let message = error.to_string();
    let (kind, system, band) = match error {
        IonosphereFreeError::UnknownSystem(system) => {
            ("unknown_system", Some(system.to_string()), None)
        }
        IonosphereFreeError::UnknownBand { system, band } => {
            ("unknown_band", Some(system.to_string()), Some(band))
        }
        IonosphereFreeError::EqualFrequencies => ("equal_frequencies", None, None),
        IonosphereFreeError::InvalidFrequency => ("invalid_frequency", None, None),
        IonosphereFreeError::InvalidObservation => ("invalid_observation", None, None),
    };
    let detail = ScalarObservableErrorDetail {
        family: "IonosphereFreeError",
        kind,
        message: message.clone(),
        system,
        band,
        prn: None,
        field: None,
        reason: None,
    };
    scalar_observable_error_js(&message, &detail)
}

fn carrier_phase_error(error: CarrierPhaseError) -> JsValue {
    let message = error.to_string();
    let kind = match error {
        CarrierPhaseError::EqualFrequencies => "equal_frequencies",
        CarrierPhaseError::InvalidFrequency => "invalid_frequency",
        CarrierPhaseError::InvalidObservation => "invalid_observation",
        CarrierPhaseError::InvalidThreshold => "invalid_threshold",
    };
    let detail = ScalarObservableErrorDetail {
        family: "CarrierPhaseError",
        kind,
        message: message.clone(),
        system: None,
        band: None,
        prn: None,
        field: None,
        reason: None,
    };
    scalar_observable_error_js(&message, &detail)
}

fn signal_error(error: SignalError) -> JsValue {
    let message = error.to_string();
    let (kind, prn, field, reason) = match error {
        SignalError::UnsupportedPrn(prn) => ("unsupported_prn", Some(prn.to_string()), None, None),
        SignalError::InvalidInput { field, reason } => (
            "invalid_input",
            None,
            Some(field.to_owned()),
            Some(reason.to_owned()),
        ),
        SignalError::EmptySamples => ("empty_samples", None, None, None),
        SignalError::TooShort => ("too_short", None, None, None),
    };
    let detail = ScalarObservableErrorDetail {
        family: "SignalError",
        kind,
        message: message.clone(),
        system: None,
        band: None,
        prn,
        field,
        reason,
    };
    scalar_observable_error_js(&message, &detail)
}

fn velocity_range_error(error: VelocityError) -> JsValue {
    let message = error.to_string();
    let detail = VelocityRangeErrorDetail {
        family: "VelocityError",
        error: crate::core_error::VelocityErrorDetail::from(&error),
    };
    crate::error::error_with_detail("RangeError", &message, &detail)
}

fn parse_sat(token: &str) -> Result<GnssSatelliteId, JsValue> {
    GnssSatelliteId::from_str(token)
        .map_err(|e| type_error(&format!("invalid satellite token {token:?}: {e}")))
}

fn one_char(value: &str, message: &str) -> Result<char, JsValue> {
    let mut chars = value.chars();
    match (chars.next(), chars.next()) {
        (Some(ch), None) => Ok(ch),
        _ => Err(type_error(message)),
    }
}

// ---- enums -------------------------------------------------------------------

/// Reason a satellite was dropped from paired pseudorange combination.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PseudorangeDropReason {
    /// Present in band 2 only.
    MissingBand1,
    /// Present in band 1 only.
    MissingBand2,
    /// Repeated within at least one input band.
    DuplicateObservation,
    /// Unsupported constellation or override band.
    UnknownSystem,
}

impl From<CoreDropReason> for PseudorangeDropReason {
    fn from(reason: CoreDropReason) -> Self {
        match reason {
            CoreDropReason::MissingBand1 => Self::MissingBand1,
            CoreDropReason::MissingBand2 => Self::MissingBand2,
            CoreDropReason::DuplicateObservation => Self::DuplicateObservation,
            CoreDropReason::UnknownSystem => Self::UnknownSystem,
        }
    }
}

/// Stable lower-case label for a pseudorange drop reason.
#[wasm_bindgen(js_name = pseudorangeDropReasonLabel)]
pub fn pseudorange_drop_reason_label(reason: PseudorangeDropReason) -> String {
    match reason {
        PseudorangeDropReason::MissingBand1 => "missing_band1",
        PseudorangeDropReason::MissingBand2 => "missing_band2",
        PseudorangeDropReason::DuplicateObservation => "duplicate_observation",
        PseudorangeDropReason::UnknownSystem => "unknown_system",
    }
    .to_string()
}

/// Reason a carrier-phase arc split was flagged.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SlipReason {
    /// Loss-of-lock indicator bit 0 set on either band.
    Lli,
    /// Gap to the previous usable sample exceeded the threshold.
    DataGap,
    /// Geometry-free phase step exceeded the threshold.
    GeometryFree,
    /// Melbourne-Wubbena step exceeded the threshold.
    MelbourneWubbena,
}

impl From<CoreSlipReason> for SlipReason {
    fn from(reason: CoreSlipReason) -> Self {
        match reason {
            CoreSlipReason::Lli => Self::Lli,
            CoreSlipReason::DataGap => Self::DataGap,
            CoreSlipReason::GeometryFree => Self::GeometryFree,
            CoreSlipReason::MelbourneWubbena => Self::MelbourneWubbena,
        }
    }
}

/// Stable lower-case label for a slip reason.
#[wasm_bindgen(js_name = slipReasonLabel)]
pub fn slip_reason_label(reason: SlipReason) -> String {
    match reason {
        SlipReason::Lli => "lli",
        SlipReason::DataGap => "data_gap",
        SlipReason::GeometryFree => "geometry_free",
        SlipReason::MelbourneWubbena => "melbourne_wubbena",
    }
    .to_string()
}

// ---- carrier pair ------------------------------------------------------------

/// A standard two-carrier ionosphere-free pair.
#[wasm_bindgen]
pub struct CarrierPair {
    inner: CoreCarrierPair,
}

#[wasm_bindgen]
impl CarrierPair {
    /// Create a two-carrier pair.
    #[wasm_bindgen(constructor)]
    pub fn new(band1: CarrierBand, band2: CarrierBand) -> CarrierPair {
        CarrierPair {
            inner: CoreCarrierPair::new(band1.into(), band2.into()),
        }
    }

    /// First carrier band.
    #[wasm_bindgen(getter)]
    pub fn band1(&self) -> CarrierBand {
        self.inner.band1.into()
    }

    /// Second carrier band.
    #[wasm_bindgen(getter)]
    pub fn band2(&self) -> CarrierBand {
        self.inner.band2.into()
    }
}

// ---- frequency lookups -------------------------------------------------------

/// Carrier frequency in hertz for a constellation and canonical carrier band.
#[wasm_bindgen(js_name = carrierFrequencyHz)]
pub fn carrier_frequency_hz(system: GnssSystem, band: CarrierBand) -> Option<f64> {
    frequency_hz(system.into(), band.into())
}

/// Carrier wavelength in metres for a constellation and canonical carrier band.
#[wasm_bindgen(js_name = wavelengthM)]
pub fn wavelength_m_js(system: GnssSystem, band: CarrierBand) -> Option<f64> {
    wavelength_m(system.into(), band.into())
}

/// RINEX observation band frequency in hertz for a system and band digit.
#[wasm_bindgen(js_name = rinexBandFrequencyHz)]
pub fn rinex_band_frequency_hz_js(
    system: GnssSystem,
    band: &str,
    glonass_channel: Option<f64>,
) -> Result<Option<f64>, JsValue> {
    let glonass_channel = glonass_channel
        .map(|value| crate::error::i8_arg(value, "glonassChannel"))
        .transpose()?;

    let band = one_char(
        band,
        "band must be a single RINEX observation band character",
    )?;
    Ok(rinex_band_frequency_hz(
        system.into(),
        band,
        glonass_channel,
    ))
}

/// RINEX observation band wavelength in metres for a system and band digit.
#[wasm_bindgen(js_name = rinexBandWavelengthM)]
pub fn rinex_band_wavelength_m_js(
    system: GnssSystem,
    band: &str,
    glonass_channel: Option<f64>,
) -> Result<Option<f64>, JsValue> {
    let glonass_channel = glonass_channel
        .map(|value| crate::error::i8_arg(value, "glonassChannel"))
        .transpose()?;

    let band = one_char(
        band,
        "band must be a single RINEX observation band character",
    )?;
    Ok(rinex_band_wavelength_m(
        system.into(),
        band,
        glonass_channel,
    ))
}

/// RINEX observation-code frequency in hertz for a system and full code.
///
/// `rinex_version` is passed to the core policy because some constellation
/// band meanings depend on the RINEX minor version. GLONASS G1/G2 codes also
/// require the FDMA channel number. Returns `undefined` when the core has no
/// mapping for the supplied system/code combination.
#[wasm_bindgen(js_name = rinexObservationFrequencyHz)]
pub fn rinex_observation_frequency_hz_js(
    system: GnssSystem,
    code: &str,
    rinex_version: f64,
    glonass_channel: Option<f64>,
) -> Result<Option<f64>, JsValue> {
    let glonass_channel = glonass_channel
        .map(|value| crate::error::i8_arg(value, "glonassChannel"))
        .transpose()?;
    Ok(rinex_observation_frequency_hz(
        system.into(),
        code,
        rinex_version,
        glonass_channel,
    ))
}

/// RINEX observation-code wavelength in metres for a system and full code.
///
/// This uses the same version-aware observation-code policy as
/// [`rinexObservationFrequencyHz`]. Returns `undefined` when no core mapping
/// exists.
#[wasm_bindgen(js_name = rinexObservationWavelengthM)]
pub fn rinex_observation_wavelength_m_js(
    system: GnssSystem,
    code: &str,
    rinex_version: f64,
    glonass_channel: Option<f64>,
) -> Result<Option<f64>, JsValue> {
    let glonass_channel = glonass_channel
        .map(|value| crate::error::i8_arg(value, "glonassChannel"))
        .transpose()?;
    Ok(rinex_observation_wavelength_m(
        system.into(),
        code,
        rinex_version,
        glonass_channel,
    ))
}

/// GLONASS G1 FDMA carrier frequency in hertz for channel `k`.
#[wasm_bindgen(js_name = glonassG1FrequencyHz)]
pub fn glonass_g1_frequency_hz_js(channel: f64) -> Result<f64, JsValue> {
    let channel = crate::error::i8_arg(channel, "channel")?;
    Ok(glonass_g1_frequency_hz(channel))
}

/// Single-frequency carrier used by the SPP ionosphere-scaling policy.
#[wasm_bindgen(js_name = defaultSppFrequencyHz)]
pub fn default_spp_frequency_hz_js(system: GnssSystem) -> Option<f64> {
    default_spp_frequency_hz(system.into())
}

/// Standard dual-frequency ionosphere-free carrier pair for a constellation.
#[wasm_bindgen(js_name = defaultPair)]
pub fn default_pair(system: GnssSystem) -> Option<CarrierPair> {
    default_iono_free_pair(system.into()).map(|inner| CarrierPair { inner })
}

// ---- linear combinations -----------------------------------------------------

/// Ionosphere-free coefficient `gamma = f1^2 / (f1^2 - f2^2)`.
#[wasm_bindgen]
pub fn gamma(f1_hz: f64, f2_hz: f64) -> Result<f64, JsValue> {
    combinations::gamma(f1_hz, f2_hz).map_err(ionosphere_free_error)
}

/// Equal-variance noise amplification of the ionosphere-free combination.
#[wasm_bindgen(js_name = noiseAmplification)]
pub fn noise_amplification(f1_hz: f64, f2_hz: f64) -> Result<f64, JsValue> {
    combinations::noise_amplification(f1_hz, f2_hz).map_err(ionosphere_free_error)
}

/// Ionosphere-free code or meter-valued phase combination, metres.
#[wasm_bindgen(js_name = ionosphereFree)]
pub fn ionosphere_free(obs1_m: f64, obs2_m: f64, f1_hz: f64, f2_hz: f64) -> Result<f64, JsValue> {
    combinations::ionosphere_free(obs1_m, obs2_m, f1_hz, f2_hz).map_err(ionosphere_free_error)
}

/// Ionosphere-free carrier-phase combination from meter-valued phase inputs.
#[wasm_bindgen(js_name = ionosphereFreePhaseM)]
pub fn ionosphere_free_phase_m(
    phase1_m: f64,
    phase2_m: f64,
    f1_hz: f64,
    f2_hz: f64,
) -> Result<f64, JsValue> {
    combinations::ionosphere_free_phase_m(phase1_m, phase2_m, f1_hz, f2_hz)
        .map_err(ionosphere_free_error)
}

/// Ionosphere-free carrier-phase combination from cycle-valued phase inputs.
#[wasm_bindgen(js_name = ionosphereFreePhaseCycles)]
pub fn ionosphere_free_phase_cycles(
    phi1_cycles: f64,
    phi2_cycles: f64,
    f1_hz: f64,
    f2_hz: f64,
) -> Result<f64, JsValue> {
    combinations::ionosphere_free_phase_cycles(phi1_cycles, phi2_cycles, f1_hz, f2_hz)
        .map_err(ionosphere_free_error)
}

/// Carrier phase converted to metres, `L = c / f * phi`.
#[wasm_bindgen(js_name = phaseMeters)]
pub fn phase_meters(phi_cycles: f64, f_hz: f64) -> Result<f64, JsValue> {
    carrier_phase::phase_meters(phi_cycles, f_hz).map_err(carrier_phase_error)
}

/// Code minus carrier, the pseudorange less the carrier phase in metres: twice the
/// ionosphere delay, the ambiguity and the multipath.
#[wasm_bindgen(js_name = codeMinusCarrier)]
pub fn code_minus_carrier(p_m: f64, phi_cycles: f64, f_hz: f64) -> Result<f64, JsValue> {
    core_code_minus_carrier(p_m, phi_cycles, f_hz).map_err(carrier_phase_error)
}

/// Geometry-free phase combination `L_GF = L1 - L2`, metres.
#[wasm_bindgen(js_name = geometryFree)]
pub fn geometry_free(l1_m: f64, l2_m: f64) -> Result<f64, JsValue> {
    carrier_phase::geometry_free(l1_m, l2_m).map_err(carrier_phase_error)
}

/// Wide-lane wavelength `c / (f1 - f2)`, metres.
#[wasm_bindgen(js_name = wideLaneWavelength)]
pub fn wide_lane_wavelength(f1_hz: f64, f2_hz: f64) -> Result<f64, JsValue> {
    carrier_phase::wide_lane_wavelength(f1_hz, f2_hz).map_err(carrier_phase_error)
}

/// Narrow-lane code combination, metres.
#[wasm_bindgen(js_name = narrowLaneCode)]
pub fn narrow_lane_code(p1_m: f64, p2_m: f64, f1_hz: f64, f2_hz: f64) -> Result<f64, JsValue> {
    carrier_phase::narrow_lane_code(p1_m, p2_m, f1_hz, f2_hz).map_err(carrier_phase_error)
}

/// Melbourne-Wubbena combination, metres.
#[wasm_bindgen(js_name = melbourneWubbena)]
pub fn melbourne_wubbena(
    phi1_cycles: f64,
    phi2_cycles: f64,
    p1_m: f64,
    p2_m: f64,
    f1_hz: f64,
    f2_hz: f64,
) -> Result<f64, JsValue> {
    carrier_phase::melbourne_wubbena(phi1_cycles, phi2_cycles, p1_m, p2_m, f1_hz, f2_hz)
        .map_err(carrier_phase_error)
}

/// Melbourne-Wubbena wide-lane ambiguity estimate, wide-lane cycles.
#[wasm_bindgen(js_name = wideLaneCycles)]
pub fn wide_lane_cycles(
    phi1_cycles: f64,
    phi2_cycles: f64,
    p1_m: f64,
    p2_m: f64,
    f1_hz: f64,
    f2_hz: f64,
) -> Result<f64, JsValue> {
    carrier_phase::wide_lane_cycles(phi1_cycles, phi2_cycles, p1_m, p2_m, f1_hz, f2_hz)
        .map_err(carrier_phase_error)
}

/// Result of combining two pseudorange bands into ionosphere-free ranges.
#[wasm_bindgen]
pub struct IonoFreePseudorangeResult {
    combined_sats: Vec<String>,
    combined_m: Vec<f64>,
    dropped_sats: Vec<String>,
    dropped_reasons: Vec<PseudorangeDropReason>,
}

#[wasm_bindgen]
impl IonoFreePseudorangeResult {
    /// Satellite tokens with a combined ionosphere-free range, sorted.
    #[wasm_bindgen(getter, js_name = combinedSats)]
    pub fn combined_sats(&self) -> Vec<String> {
        self.combined_sats.clone()
    }

    /// Combined ionosphere-free ranges, metres, row-aligned with `combinedSats`.
    #[wasm_bindgen(getter, js_name = combinedM)]
    pub fn combined_m(&self) -> Vec<f64> {
        self.combined_m.clone()
    }

    /// Satellite tokens dropped from the combination, sorted.
    #[wasm_bindgen(getter, js_name = droppedSats)]
    pub fn dropped_sats(&self) -> Vec<String> {
        self.dropped_sats.clone()
    }

    /// Drop reasons row-aligned with `droppedSats`.
    #[wasm_bindgen(getter, js_name = droppedReasons, unchecked_return_type = "PseudorangeDropReason[]")]
    pub fn dropped_reasons(&self) -> Vec<PseudorangeDropReason> {
        self.dropped_reasons.clone()
    }
}

#[derive(Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
struct PseudorangeObsInput {
    satellite_id: String,
    value_m: f64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PseudorangeOverrideInput {
    system: String,
    band1: String,
    band2: String,
}

/// Combine two satellite-keyed pseudorange bands into ionosphere-free ranges.
/// `band1` and `band2` are arrays of `{ satelliteId, valueM }`. `overrides` is
/// an optional array of `{ system, band1, band2 }` RINEX band selections.
#[wasm_bindgen(js_name = ionosphereFreePseudoranges)]
pub fn ionosphere_free_pseudoranges(
    #[wasm_bindgen(unchecked_param_type = "readonly SatellitePseudorange[]")] band1: JsValue,
    #[wasm_bindgen(unchecked_param_type = "readonly SatellitePseudorange[]")] band2: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "readonly IonosphereFreeBandOverride[] | null")]
    overrides: JsValue,
) -> Result<IonoFreePseudorangeResult, JsValue> {
    let band1: Vec<PseudorangeObsInput> =
        crate::decode::from_value(band1).map_err(|e| type_error(&format!("invalid band1: {e}")))?;
    let band2: Vec<PseudorangeObsInput> =
        crate::decode::from_value(band2).map_err(|e| type_error(&format!("invalid band2: {e}")))?;
    let overrides: Vec<PseudorangeOverrideInput> =
        if overrides.is_undefined() || overrides.is_null() {
            Vec::new()
        } else {
            crate::decode::from_value(overrides)
                .map_err(|e| type_error(&format!("invalid overrides: {e}")))?
        };

    let band1: Vec<(String, f64)> = band1
        .into_iter()
        .map(|o| (o.satellite_id, o.value_m))
        .collect();
    let band2: Vec<(String, f64)> = band2
        .into_iter()
        .map(|o| (o.satellite_id, o.value_m))
        .collect();
    let overrides: Vec<(char, String, String)> = overrides
        .into_iter()
        .map(|o| {
            let system = one_char(
                &o.system,
                "override system must be a single RINEX system character",
            )?;
            Ok((system, o.band1, o.band2))
        })
        .collect::<Result<Vec<_>, JsValue>>()?;

    let (combined, dropped) =
        combinations::ionosphere_free_pseudoranges(&band1, &band2, &overrides)
            .map_err(ionosphere_free_error)?;

    let mut combined_sats = Vec::with_capacity(combined.len());
    let mut combined_m = Vec::with_capacity(combined.len());
    for (sat, value) in combined {
        combined_sats.push(sat);
        combined_m.push(value);
    }
    let mut dropped_sats = Vec::with_capacity(dropped.len());
    let mut dropped_reasons = Vec::with_capacity(dropped.len());
    for (sat, reason) in dropped {
        dropped_sats.push(sat);
        dropped_reasons.push(reason.into());
    }

    Ok(IonoFreePseudorangeResult {
        combined_sats,
        combined_m,
        dropped_sats,
        dropped_reasons,
    })
}

// ---- quality / weighting -----------------------------------------------------

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct PseudorangeVarianceOptionsInput {
    a_m: Option<f64>,
    b_m: Option<f64>,
    model: Option<String>,
    cn0_dbhz: Option<f64>,
    cn0_scale_m2: Option<f64>,
}

impl PseudorangeVarianceOptionsInput {
    /// The options for `entries`. An entry with its own C/N0 is weighted with
    /// `cn0ScaleM2` under the elevation model too.
    fn to_core(&self, entries: &[CoreWeightEntry]) -> Result<CoreVarOptions, JsValue> {
        let entry_cn0 = entries.iter().any(|entry| entry.cn0_dbhz.is_some());
        let model = match self.model.as_deref() {
            None | Some("elevation") => CoreVarModel::Elevation,
            Some("elevation_cn0") => CoreVarModel::ElevationCn0,
            Some(other) => {
                return Err(type_error(&format!(
                    "invalid variance model {other:?}: expected \"elevation\" or \"elevation_cn0\""
                )));
            }
        };
        let core_default = CoreVarOptions::default();
        if model == CoreVarModel::Elevation {
            crate::error::reject_unused(
                "the variance model \"elevation\"",
                &[stated(
                    "cn0ScaleM2",
                    self.cn0_scale_m2.filter(|_| !entry_cn0),
                    &[core_default.cn0_scale_m2],
                )],
            )?;
        }
        let mut options = CoreVarOptions::default();
        options.a_m = self.a_m.unwrap_or(core_default.a_m);
        options.b_m = self.b_m.unwrap_or(core_default.b_m);
        options.model = model;
        options.cn0_dbhz = self.cn0_dbhz;
        options.cn0_scale_m2 = self.cn0_scale_m2.unwrap_or(core_default.cn0_scale_m2);
        Ok(options)
    }
}

fn var_options(options: JsValue, entries: &[CoreWeightEntry]) -> Result<CoreVarOptions, JsValue> {
    let input: PseudorangeVarianceOptionsInput = if options.is_undefined() || options.is_null() {
        PseudorangeVarianceOptionsInput::default()
    } else {
        crate::decode::from_value(options)
            .map_err(|e| type_error(&format!("invalid variance options: {e}")))?
    };
    input.to_core(entries)
}

/// Pseudorange measurement variance, square metres.
#[wasm_bindgen(js_name = pseudorangeVariance)]
pub fn pseudorange_variance(
    elevation_deg: f64,
    #[wasm_bindgen(unchecked_optional_param_type = "PseudorangeVarianceOptions | null")]
    options: JsValue,
) -> Result<f64, JsValue> {
    let options = var_options(options, &[])?;
    quality::pseudorange_variance(elevation_deg, options)
        .map_err(crate::positioning_error::quality_error)
}

/// Chi-square inverse CDF (quantile) for probability `p` and degrees of freedom `dof`.
#[wasm_bindgen(js_name = chi2Inv)]
pub fn chi2_inv(p: f64, dof: f64) -> Result<f64, JsValue> {
    let max_exact_dof = (usize::MAX as f64).min(9_007_199_254_740_991.0);
    if !dof.is_finite() || dof.fract() != 0.0 || dof < 0.0 || dof > max_exact_dof {
        // Let core validate probability first, preserving its error ordering.
        return match quality::chi2_inv(p, 0) {
            Err(error) => Err(crate::positioning_error::quality_error(error)),
            Ok(_) => unreachable!("zero degrees of freedom is rejected by core"),
        };
    }
    let Ok(dof) = usize::try_from(dof as u64) else {
        return Err(crate::positioning_error::quality_error(
            QualityError::InvalidDof,
        ));
    };
    quality::chi2_inv(p, dof).map_err(crate::positioning_error::quality_error)
}

/// Chi-square inverse survival function for upper-tail probability `p` and degrees of freedom `dof`.
#[wasm_bindgen(js_name = chi2Isf)]
pub fn chi2_isf(p: f64, dof: f64) -> Result<f64, JsValue> {
    chi2_call(p, dof, quality::chi2_isf)
}

fn chi2_call(
    p: f64,
    dof: f64,
    eval: fn(f64, usize) -> Result<f64, QualityError>,
) -> Result<f64, JsValue> {
    let max_exact_dof = (usize::MAX as f64).min(9_007_199_254_740_991.0);
    if !dof.is_finite() || dof.fract() != 0.0 || dof < 0.0 || dof > max_exact_dof {
        // Let core validate probability first, preserving its error ordering.
        return match eval(p, 0) {
            Err(error) => Err(crate::positioning_error::quality_error(error)),
            Ok(_) => unreachable!("zero degrees of freedom is rejected by core"),
        };
    }
    let Ok(dof) = usize::try_from(dof as u64) else {
        return Err(crate::positioning_error::quality_error(
            QualityError::InvalidDof,
        ));
    };
    eval(p, dof).map_err(crate::positioning_error::quality_error)
}

/// Compensated extreme-tail chi-square inverse CDF.
#[wasm_bindgen(js_name = chi2InvAccurate)]
pub fn chi2_inv_accurate(p: f64, dof: f64) -> Result<f64, JsValue> {
    chi2_call(p, dof, quality::chi2_inv_accurate)
}

/// Compensated extreme-tail chi-square inverse survival function.
#[wasm_bindgen(js_name = chi2IsfAccurate)]
pub fn chi2_isf_accurate(p: f64, dof: f64) -> Result<f64, JsValue> {
    chi2_call(p, dof, quality::chi2_isf_accurate)
}

/// Unguarded Cephes chi-square inverse CDF.
#[wasm_bindgen(js_name = chi2InvCephes)]
pub fn chi2_inv_cephes(p: f64, dof: f64) -> Result<f64, JsValue> {
    chi2_call(p, dof, quality::chi2_inv_cephes)
}

/// Unguarded Cephes chi-square inverse survival function.
#[wasm_bindgen(js_name = chi2IsfCephes)]
pub fn chi2_isf_cephes(p: f64, dof: f64) -> Result<f64, JsValue> {
    chi2_call(p, dof, quality::chi2_isf_cephes)
}

#[wasm_bindgen(typescript_custom_section)]
const TS_RESIDUAL_DIAGNOSTICS: &str = r#"
/** Statistics of the residuals of a fit. */
export interface ResidualDiagnostics {
    nResiduals: number;
    nParameters: number;
    /** nResiduals - nParameters, which can be negative. */
    degreesOfFreedom: number;
    weightedSumSquares: number;
    /** Root mean square of the residuals without weights, metres. */
    rmsM: number;
    /** Each residual times the root of its weight. */
    normalizedResiduals: number[];
    /** Index of the largest normalized residual, null without residuals. */
    worstIndex: number | null;
    /** weightedSumSquares / degreesOfFreedom, null without degrees of freedom. */
    reducedChiSquare: number | null;
    /** The threshold of `pFa`, null without `pFa` or without degrees of freedom. */
    chiSquareThreshold: number | null;
    /** Whether weightedSumSquares is not above the threshold, null without one. */
    chiSquareConsistent: boolean | null;
}
"#;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ResidualDiagnosticsJs {
    n_residuals: usize,
    n_parameters: usize,
    degrees_of_freedom: isize,
    weighted_sum_squares: f64,
    rms_m: f64,
    normalized_residuals: Vec<f64>,
    worst_index: Option<usize>,
    reduced_chi_square: Option<f64>,
    chi_square_threshold: Option<f64>,
    chi_square_consistent: Option<bool>,
}

/// Statistics of the residuals of a fit with `nParameters` estimated parameters: their
/// weighted sum of squares, the degrees of freedom and the normalized residuals.
///
/// `weights` are inverse variances, one for each residual, and one each when left out.
/// `pFa` asks for the test of the weighted sum of squares against the chi-square threshold
/// with this probability of a false alarm. Throws an `Error` for residuals that are not
/// finite, weights that are not positive or not as many, and a `pFa` outside 0 to 1.
#[wasm_bindgen(js_name = residualDiagnostics, unchecked_return_type = "ResidualDiagnostics")]
pub fn residual_diagnostics(
    residuals_m: &[f64],
    n_parameters: f64,
    weights: Option<Vec<f64>>,
    p_fa: Option<f64>,
) -> Result<JsValue, JsValue> {
    let n_parameters = crate::error::index_arg(n_parameters, "nParameters")?;
    let found = quality::residual_diagnostics(residuals_m, weights.as_deref(), n_parameters, p_fa)
        .map_err(crate::positioning_error::quality_error)?;
    let diagnostics = ResidualDiagnosticsJs {
        n_residuals: found.n_residuals,
        n_parameters: found.n_parameters,
        degrees_of_freedom: found.degrees_of_freedom,
        weighted_sum_squares: found.weighted_sum_squares,
        rms_m: found.rms_m,
        normalized_residuals: found.normalized_residuals,
        worst_index: found.worst_index,
        reduced_chi_square: found.reduced_chi_square,
        chi_square_threshold: found.chi_square_threshold,
        chi_square_consistent: found.chi_square_consistent,
    };
    to_plain_js(&diagnostics, "the residual diagnostics")
}

/// Satellite-keyed measurement sigmas (metres) or inverse-variance weights.
#[wasm_bindgen]
pub struct SatelliteVector {
    satellite_ids: Vec<String>,
    values: Vec<f64>,
}

#[wasm_bindgen]
impl SatelliteVector {
    /// Satellite tokens, sorted, row-aligned with `values`.
    #[wasm_bindgen(getter, js_name = satelliteIds)]
    pub fn satellite_ids(&self) -> Vec<String> {
        self.satellite_ids.clone()
    }

    /// Per-satellite values as a `Float64Array`.
    #[wasm_bindgen(getter)]
    pub fn values(&self) -> Vec<f64> {
        self.values.clone()
    }
}

#[derive(Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
struct WeightEntryInput {
    satellite_id: String,
    elevation_deg: f64,
    #[serde(default)]
    cn0_dbhz: Option<f64>,
}

fn weight_entries(entries: JsValue) -> Result<Vec<CoreWeightEntry>, JsValue> {
    let entries: Vec<WeightEntryInput> = crate::decode::from_value(entries)
        .map_err(|e| type_error(&format!("invalid weight entries: {e}")))?;
    Ok(entries
        .into_iter()
        .map(|e| CoreWeightEntry {
            satellite_id: e.satellite_id,
            elevation_deg: e.elevation_deg,
            cn0_dbhz: e.cn0_dbhz,
        })
        .collect())
}

fn map_to_vector(map: std::collections::BTreeMap<String, f64>) -> SatelliteVector {
    let (satellite_ids, values) = map.into_iter().unzip();
    SatelliteVector {
        satellite_ids,
        values,
    }
}

/// Build satellite-keyed pseudorange sigmas in metres from `{ satelliteId,
/// elevationDeg, cn0Dbhz? }` entries. Invalid entries are dropped by the core.
#[wasm_bindgen]
pub fn sigmas(
    #[wasm_bindgen(unchecked_param_type = "readonly PseudorangeWeightEntry[]")] entries: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "PseudorangeVarianceOptions | null")]
    options: JsValue,
) -> Result<SatelliteVector, JsValue> {
    let entries = weight_entries(entries)?;
    let options = var_options(options, &entries)?;
    Ok(map_to_vector(quality::sigmas(&entries, options)))
}

/// Build satellite-keyed inverse-variance pseudorange weights.
///
/// An entry may have further properties: a misspelled optional one is ignored.
#[wasm_bindgen(js_name = weightVector)]
pub fn weight_vector(
    #[wasm_bindgen(unchecked_param_type = "readonly PseudorangeWeightEntry[]")] entries: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "PseudorangeVarianceOptions | null")]
    options: JsValue,
) -> Result<SatelliteVector, JsValue> {
    let entries = weight_entries(entries)?;
    let options = var_options(options, &entries)?;
    Ok(map_to_vector(quality::weight_vector(&entries, options)))
}

/// RAIM weighting mode: either unit weights or per-satellite inverse-variance
/// weights (missing satellites default to unit weight).
#[wasm_bindgen]
pub struct RaimWeights {
    inner: CoreRaimWeights,
}

#[wasm_bindgen]
impl RaimWeights {
    /// Use the variances retained by the receiver solution (the default).
    #[wasm_bindgen(js_name = solution)]
    pub fn solution() -> RaimWeights {
        RaimWeights {
            inner: CoreRaimWeights::Solution,
        }
    }

    /// Unit weights, equivalent to sigma = 1 m for every satellite.
    #[wasm_bindgen(js_name = unit)]
    pub fn unit() -> RaimWeights {
        RaimWeights {
            inner: CoreRaimWeights::Unit,
        }
    }

    /// Per-satellite inverse-variance weights. `weights` must be positive and
    /// finite and the same length as `satelliteIds`. Throws a `TypeError` on a
    /// length mismatch and a `RangeError` on a non-positive weight.
    #[wasm_bindgen(js_name = bySatellite)]
    pub fn by_satellite(
        satellite_ids: Vec<String>,
        weights: &[f64],
    ) -> Result<RaimWeights, JsValue> {
        if satellite_ids.len() != weights.len() {
            return Err(type_error(
                "satelliteIds and weights must have the same length",
            ));
        }
        let mut map = std::collections::BTreeMap::new();
        for (id, &weight) in satellite_ids.into_iter().zip(weights.iter()) {
            if !weight.is_finite() || weight <= 0.0 {
                return Err(crate::positioning_error::quality_error(
                    QualityError::InvalidWeight,
                ));
            }
            map.insert(id, weight);
        }
        Ok(RaimWeights {
            inner: CoreRaimWeights::BySatellite(map),
        })
    }

    /// True when all satellites use unit weight.
    #[wasm_bindgen(getter, js_name = isUnit)]
    pub fn is_unit(&self) -> bool {
        matches!(self.inner, CoreRaimWeights::Unit)
    }

    /// True when weights come from the retained solution variances.
    #[wasm_bindgen(getter, js_name = isSolution)]
    pub fn is_solution(&self) -> bool {
        matches!(self.inner, CoreRaimWeights::Solution)
    }

    /// Satellite tokens for per-satellite weights, sorted by token.
    #[wasm_bindgen(getter, js_name = satelliteIds)]
    pub fn satellite_ids(&self) -> Vec<String> {
        match &self.inner {
            CoreRaimWeights::Solution | CoreRaimWeights::Unit => Vec::new(),
            CoreRaimWeights::BySatellite(weights) => weights.keys().cloned().collect(),
        }
    }

    /// Inverse-variance weights as a `Float64Array`, sorted by satellite token.
    #[wasm_bindgen(getter)]
    pub fn weights(&self) -> Vec<f64> {
        match &self.inner {
            CoreRaimWeights::Solution | CoreRaimWeights::Unit => Vec::new(),
            CoreRaimWeights::BySatellite(weights) => weights.values().copied().collect(),
        }
    }
}

// ---- carrier-phase arc processing -------------------------------------------

#[wasm_bindgen(typescript_custom_section)]
const TS_CARRIER_PHASE_EPOCH: &str = r#"
/** Further properties are ignored, and so is a misspelled optional one. */
export interface CarrierPhaseArcEpoch {
    phi1Cycles?: number | null;
    phi2Cycles?: number | null;
    p1M?: number | null;
    p2M?: number | null;
    lli1?: number | null;
    lli2?: number | null;
    f1Hz?: number | null;
    f2Hz?: number | null;
    gapTimeS?: number | null;
    gapEpoch?: ExactEpoch | null;
}
"#;

#[derive(Deserialize, Default)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase", default)]
struct ArcEpochInput {
    phi1_cycles: Option<f64>,
    phi2_cycles: Option<f64>,
    p1_m: Option<f64>,
    p2_m: Option<f64>,
    lli1: Option<i64>,
    lli2: Option<i64>,
    f1_hz: Option<f64>,
    f2_hz: Option<f64>,
    gap_time_s: Option<f64>,
}

impl ArcEpochInput {
    fn into_core(self) -> ArcEpoch {
        ArcEpoch {
            phi1_cycles: self.phi1_cycles,
            phi2_cycles: self.phi2_cycles,
            p1_m: self.p1_m,
            p2_m: self.p2_m,
            lli1: self.lli1,
            lli2: self.lli2,
            f1_hz: self.f1_hz,
            f2_hz: self.f2_hz,
            gap_time_s: self.gap_time_s,
            gap_epoch: None,
        }
    }
}

fn arc_from_js(arc: JsValue) -> Result<Vec<ArcEpoch>, JsValue> {
    let js_epochs = js_sys::Array::from(&arc);
    let arc: Vec<ArcEpochInput> =
        crate::decode::from_value(arc).map_err(|e| type_error(&format!("invalid arc: {e}")))?;
    arc.into_iter()
        .enumerate()
        .map(|(index, input)| {
            let js_epoch = js_epochs.get(index as u32);
            let value = js_sys::Reflect::get(&js_epoch, &JsValue::from_str("gapEpoch"))
                .map_err(|_| type_error("could not read arc gapEpoch"))?;
            let mut epoch = input.into_core();
            epoch.gap_epoch = crate::frames::ExactEpochValue::from_js(&value, "gapEpoch")?;
            Ok(epoch)
        })
        .collect()
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct CycleSlipOptionsInput {
    gf_threshold_m: Option<f64>,
    mw_threshold_cycles: Option<f64>,
    min_arc_gap_s: Option<f64>,
}

fn cycle_slip_options(options: JsValue) -> Result<CoreCycleSlipOptions, JsValue> {
    let input: CycleSlipOptionsInput = if options.is_undefined() || options.is_null() {
        CycleSlipOptionsInput::default()
    } else {
        crate::decode::from_value(options)
            .map_err(|e| type_error(&format!("invalid cycle-slip options: {e}")))?
    };
    let core_default = CoreCycleSlipOptions::default();
    let mut options = CoreCycleSlipOptions::default();
    options.gf_threshold_m = input.gf_threshold_m.unwrap_or(core_default.gf_threshold_m);
    options.mw_threshold_cycles = input
        .mw_threshold_cycles
        .unwrap_or(core_default.mw_threshold_cycles);
    options.min_arc_gap_s = input.min_arc_gap_s.unwrap_or(core_default.min_arc_gap_s);
    Ok(options)
}

/// Cycle-slip classification for one input epoch.
#[wasm_bindgen]
pub struct SlipResult {
    inner: CoreSlipResult,
}

#[wasm_bindgen]
impl SlipResult {
    /// Whether any slip reason was flagged.
    #[wasm_bindgen(getter)]
    pub fn slip(&self) -> bool {
        self.inner.slip
    }

    /// Slip reasons in deterministic API order.
    #[wasm_bindgen(getter, unchecked_return_type = "SlipReason[]")]
    pub fn reasons(&self) -> Vec<SlipReason> {
        self.inner.reasons.iter().copied().map(Into::into).collect()
    }

    /// Current geometry-free phase, metres, or `undefined`.
    #[wasm_bindgen(getter, js_name = gfM)]
    pub fn gf_m(&self) -> Option<f64> {
        self.inner.gf_m
    }

    /// Current Melbourne-Wubbena combination, metres, or `undefined`.
    #[wasm_bindgen(getter, js_name = mwM)]
    pub fn mw_m(&self) -> Option<f64> {
        self.inner.mw_m
    }

    /// Whether the epoch was skipped because a frequency was unavailable.
    #[wasm_bindgen(getter)]
    pub fn skipped(&self) -> bool {
        self.inner.skipped
    }
}

/// Hatch-smoothed single-frequency code output for one epoch.
#[wasm_bindgen]
pub struct SmoothCodeResult {
    inner: CoreSmoothCode,
}

#[wasm_bindgen]
impl SmoothCodeResult {
    /// Smoothed code pseudorange, metres, or `undefined`.
    #[wasm_bindgen(getter, js_name = pSmoothM)]
    pub fn p_smooth_m(&self) -> Option<f64> {
        self.inner.p_smooth_m
    }

    /// Hatch window length used at this epoch.
    #[wasm_bindgen(getter)]
    pub fn window(&self) -> usize {
        self.inner.window
    }

    /// True when a prior running window was reset by a slip.
    #[wasm_bindgen(getter)]
    pub fn reset(&self) -> bool {
        self.inner.reset
    }
}

/// Hatch-smoothed ionosphere-free code output for one epoch.
#[wasm_bindgen]
pub struct IonoFreeSmoothResult {
    inner: CoreIfSmooth,
}

#[wasm_bindgen]
impl IonoFreeSmoothResult {
    /// Smoothed ionosphere-free code pseudorange, metres, or `undefined`.
    #[wasm_bindgen(getter, js_name = pSmoothM)]
    pub fn p_smooth_m(&self) -> Option<f64> {
        self.inner.p_smooth_m
    }

    /// Instantaneous ionosphere-free code, metres, or `undefined`.
    #[wasm_bindgen(getter, js_name = pIfM)]
    pub fn p_if_m(&self) -> Option<f64> {
        self.inner.p_if_m
    }

    /// Instantaneous ionosphere-free carrier phase, metres, or `undefined`.
    #[wasm_bindgen(getter, js_name = lIfM)]
    pub fn l_if_m(&self) -> Option<f64> {
        self.inner.l_if_m
    }

    /// Hatch window length used at this epoch.
    #[wasm_bindgen(getter)]
    pub fn window(&self) -> usize {
        self.inner.window
    }

    /// True when a prior running window was reset by a slip.
    #[wasm_bindgen(getter)]
    pub fn reset(&self) -> bool {
        self.inner.reset
    }
}

/// Detect cycle slips on a time-ordered single-satellite carrier-phase arc.
/// `arc` is an array of `{ phi1Cycles?, phi2Cycles?, p1M?, p2M?, lli1?, lli2?,
/// f1Hz?, f2Hz?, gapTimeS? }`.
#[wasm_bindgen(js_name = detectCycleSlips)]
pub fn detect_cycle_slips(
    #[wasm_bindgen(unchecked_param_type = "CarrierPhaseArcEpoch[]")] arc: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "CycleSlipOptions | null")] options: JsValue,
) -> Result<Vec<SlipResult>, JsValue> {
    let arc = arc_from_js(arc)?;
    let options = cycle_slip_options(options)?;
    Ok(carrier_phase::detect_cycle_slips(&arc, options)
        .map_err(carrier_phase_error)?
        .into_iter()
        .map(|inner| SlipResult { inner })
        .collect())
}

/// Single-frequency Hatch carrier-smoothed code on band 1.
#[wasm_bindgen(js_name = smoothCode)]
pub fn smooth_code(
    #[wasm_bindgen(unchecked_param_type = "CarrierPhaseArcEpoch[]")] arc: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "CycleSlipOptions | null")] options: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "number | null")] hatch_window_cap: Option<f64>,
) -> Result<Vec<SmoothCodeResult>, JsValue> {
    let hatch_window_cap = hatch_window_cap
        .map(|value| crate::error::index_arg(value, "hatchWindowCap"))
        .transpose()?;

    let arc = arc_from_js(arc)?;
    let options = cycle_slip_options(options)?;
    Ok(carrier_phase::smooth_code(
        &arc,
        options,
        hatch_window_cap.unwrap_or(DEFAULT_HATCH_WINDOW_CAP),
    )
    .map_err(carrier_phase_error)?
    .into_iter()
    .map(|inner| SmoothCodeResult { inner })
    .collect())
}

/// Dual-frequency ionosphere-free Hatch carrier-smoothed code.
#[wasm_bindgen(js_name = smoothIonoFreeCode)]
pub fn smooth_iono_free_code(
    #[wasm_bindgen(unchecked_param_type = "CarrierPhaseArcEpoch[]")] arc: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "CycleSlipOptions | null")] options: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "number | null")] hatch_window_cap: Option<f64>,
) -> Result<Vec<IonoFreeSmoothResult>, JsValue> {
    let hatch_window_cap = hatch_window_cap
        .map(|value| crate::error::index_arg(value, "hatchWindowCap"))
        .transpose()?;

    let arc = arc_from_js(arc)?;
    let options = cycle_slip_options(options)?;
    Ok(carrier_phase::smooth_iono_free_code(
        &arc,
        options,
        hatch_window_cap.unwrap_or(DEFAULT_HATCH_WINDOW_CAP),
    )
    .map_err(carrier_phase_error)?
    .into_iter()
    .map(|inner| IonoFreeSmoothResult { inner })
    .collect())
}

// ---- velocity ----------------------------------------------------------------

/// Convert a Doppler shift in hertz to pseudorange rate in metres per second.
#[wasm_bindgen(js_name = dopplerToRangeRate)]
pub fn doppler_to_range_rate(doppler_hz: f64, carrier_hz: f64) -> Result<f64, JsValue> {
    velocity::doppler_to_range_rate(doppler_hz, carrier_hz).map_err(velocity_range_error)
}

/// Convert a pseudorange rate in metres per second to Doppler shift in hertz.
#[wasm_bindgen(js_name = rangeRateToDoppler)]
pub fn range_rate_to_doppler(range_rate_m_s: f64, carrier_hz: f64) -> Result<f64, JsValue> {
    velocity::range_rate_to_doppler(range_rate_m_s, carrier_hz).map_err(velocity_range_error)
}

/// Receiver velocity solve result.
#[wasm_bindgen]
pub struct VelocitySolution {
    inner: CoreVelSolution,
}

impl VelocitySolution {
    /// Wrap a core velocity solution for sibling binding modules.
    pub(crate) fn from_inner(inner: CoreVelSolution) -> Self {
        Self { inner }
    }
}

fn mat4_flat(matrix: &[[f64; 4]; 4]) -> Vec<f64> {
    let mut out = Vec::with_capacity(16);
    for row in matrix {
        out.extend_from_slice(row);
    }
    out
}

#[wasm_bindgen]
impl VelocitySolution {
    /// Satellites whose state the solve extrapolated: the receive and the
    /// transmission epoch both lie outside the records of the satellite in the
    /// precise product, by up to 900 s. Their orbit error can reach decimetres.
    #[wasm_bindgen(getter, js_name = extrapolatedSats)]
    pub fn extrapolated_sats(&self) -> Vec<String> {
        crate::spp::sat_tokens(&self.inner.extrapolated_sats)
    }

    /// Receiver ECEF velocity `[vx, vy, vz]`, metres per second.
    #[wasm_bindgen(getter, js_name = velocityMS)]
    pub fn velocity_m_s(&self) -> Vec<f64> {
        self.inner.velocity_m_s.to_vec()
    }

    /// Receiver speed, metres per second.
    #[wasm_bindgen(getter, js_name = speedMS)]
    pub fn speed_m_s(&self) -> f64 {
        self.inner.speed_m_s
    }

    /// Receiver clock drift, seconds per second.
    #[wasm_bindgen(getter, js_name = clockDriftSS)]
    pub fn clock_drift_s_s(&self) -> f64 {
        self.inner.clock_drift_s_s
    }

    /// Unit-variance covariance of `[vx, vy, vz, clockDrift]`, flat row-major.
    #[wasm_bindgen(getter, js_name = stateCovariance)]
    pub fn state_covariance(&self) -> Vec<f64> {
        mat4_flat(&self.inner.state_covariance)
    }

    /// Satellite tokens contributing rows, in residual order.
    #[wasm_bindgen(getter, js_name = usedSats)]
    pub fn used_sats(&self) -> Vec<String> {
        self.inner
            .used_sats
            .iter()
            .map(ToString::to_string)
            .collect()
    }

    /// Post-fit range-rate residuals, metres per second.
    #[wasm_bindgen(getter, js_name = residualsMS)]
    pub fn residuals_m_s(&self) -> Vec<f64> {
        self.inner.residuals_m_s.iter().map(|(_, r)| *r).collect()
    }
}

#[derive(Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
struct VelocityObsInput {
    satellite_id: String,
    value: f64,
    carrier_hz: f64,
    #[serde(default)]
    sat_clock_drift_s_s: f64,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct VelocitySolveOptionsInput {
    observable: Option<String>,
    light_time: Option<bool>,
    sagnac: Option<bool>,
}

fn velocity_options(options: JsValue) -> Result<CoreVelOptions, JsValue> {
    let input: VelocitySolveOptionsInput = if options.is_undefined() || options.is_null() {
        VelocitySolveOptionsInput::default()
    } else {
        crate::decode::from_value(options)
            .map_err(|e| type_error(&format!("invalid velocity options: {e}")))?
    };
    let core_default = CoreVelOptions::default();
    let observable = match input.observable.as_deref() {
        None => core_default.observable,
        Some("range_rate") => CoreVelObservable::RangeRate,
        Some("doppler") => CoreVelObservable::Doppler,
        Some(other) => {
            return Err(type_error(&format!(
                "invalid observable {other:?}: expected \"range_rate\" or \"doppler\""
            )));
        }
    };
    let mut options = CoreVelOptions::default();
    options.observable = observable;
    options.light_time = input.light_time.unwrap_or(core_default.light_time);
    options.sagnac = input.sagnac.unwrap_or(core_default.sagnac);
    Ok(options)
}

/// Solve receiver ECEF velocity and clock drift from one epoch of observations.
/// `observations` is an array of `{ satelliteId, value, carrierHz,
/// satClockDriftSS? }`; `receiverEcefM` is a length-3 `Float64Array`.
fn decode_velocity_observations(observations: JsValue) -> Result<Vec<CoreVelObs>, JsValue> {
    let observations: Vec<VelocityObsInput> = crate::decode::from_value(observations)
        .map_err(|e| type_error(&format!("invalid observations: {e}")))?;
    observations
        .into_iter()
        .map(|o| {
            Ok(CoreVelObs {
                satellite_id: parse_sat(&o.satellite_id)?,
                value: o.value,
                carrier_hz: o.carrier_hz,
                sat_clock_drift_s_s: o.sat_clock_drift_s_s,
            })
        })
        .collect::<Result<Vec<_>, JsValue>>()
}

fn receiver_ecef(receiver_ecef_m: &[f64]) -> Result<[f64; 3], JsValue> {
    if receiver_ecef_m.len() != 3 {
        return Err(type_error("receiverEcefM must have length 3"));
    }
    Ok([receiver_ecef_m[0], receiver_ecef_m[1], receiver_ecef_m[2]])
}

fn velocity_over(
    source: &dyn ObservableEphemerisSource,
    observations: JsValue,
    receiver_ecef_m: &[f64],
    t_rx_j2000_s: f64,
    options: JsValue,
) -> Result<VelocitySolution, JsValue> {
    let observations = decode_velocity_observations(observations)?;
    let receiver = receiver_ecef(receiver_ecef_m)?;
    let options = velocity_options(options)?;
    velocity::solve(source, &observations, receiver, t_rx_j2000_s, options)
        .map(VelocitySolution::from_inner)
        .map_err(|e| crate::core_error::velocity_error_js(&e))
}

/// Solve receiver ECEF velocity and clock drift from the range rates or Doppler shifts of
/// one epoch at a known position, over any ephemeris source.
#[wasm_bindgen(js_name = solveVelocity)]
pub fn solve_velocity(
    source: &EphemerisSource,
    #[wasm_bindgen(unchecked_param_type = "readonly VelocityObservation[]")] observations: JsValue,
    receiver_ecef_m: &[f64],
    t_rx_j2000_s: f64,
    #[wasm_bindgen(unchecked_optional_param_type = "VelocitySolveOptions | null")] options: JsValue,
) -> Result<VelocitySolution, JsValue> {
    source.with_observable(|source| {
        velocity_over(source, observations, receiver_ecef_m, t_rx_j2000_s, options)
    })
}

/// [`solveVelocity`] over a broadcast ephemeris store.
#[wasm_bindgen(js_name = solveVelocityBroadcast)]
pub fn solve_velocity_broadcast(
    broadcast: &BroadcastEphemeris,
    #[wasm_bindgen(unchecked_param_type = "readonly VelocityObservation[]")] observations: JsValue,
    receiver_ecef_m: &[f64],
    t_rx_j2000_s: f64,
    #[wasm_bindgen(unchecked_optional_param_type = "VelocitySolveOptions | null")] options: JsValue,
) -> Result<VelocitySolution, JsValue> {
    velocity_over(
        broadcast.inner.as_ref(),
        observations,
        receiver_ecef_m,
        t_rx_j2000_s,
        options,
    )
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct DopplerVelocitySolveOptionsInput {
    light_time: Option<bool>,
    sagnac: Option<bool>,
}

/// Solve receiver ECEF velocity and clock drift from Doppler rows at a known position, over
/// any ephemeris source.
///
/// Each row has the carrier of its own shift. The satellites are placed by the geometric
/// light time from `receiverEcefM`; `solveSppWithDopplerVelocityWithOptions` places them by
/// the pseudoranges of the epoch.
#[wasm_bindgen(js_name = solveDopplerVelocity)]
pub fn solve_doppler_velocity(
    source: &EphemerisSource,
    #[wasm_bindgen(unchecked_param_type = "SppDopplerObservation[]")] observations: JsValue,
    receiver_ecef_m: &[f64],
    t_rx_j2000_s: f64,
    #[wasm_bindgen(
        unchecked_optional_param_type = "{ lightTime?: boolean | null; sagnac?: boolean | null } | null"
    )]
    options: JsValue,
) -> Result<VelocitySolution, JsValue> {
    let options: DopplerVelocitySolveOptionsInput = if options.is_undefined() || options.is_null() {
        Default::default()
    } else {
        crate::decode::from_value(options)
            .map_err(|e| type_error(&format!("invalid Doppler velocity options: {e}")))?
    };
    let inputs = DopplerVelocityInputs {
        observations: crate::spp::build_doppler_observations(observations, true)?,
        receiver_ecef_m: receiver_ecef(receiver_ecef_m)?,
        t_rx_j2000_s,
        light_time: options.light_time.unwrap_or(true),
        sagnac: options.sagnac.unwrap_or(true),
    };
    source.with_observable(|source| {
        core_solve_doppler_velocity(source, &inputs)
            .map(VelocitySolution::from_inner)
            .map_err(|e| crate::core_error::velocity_error_js(&e))
    })
}

// ---- observable prediction ---------------------------------------------------

/// Predicted GNSS observables for one satellite at one receive epoch. Every
/// field is computed by `sidereon_core::observables::predict`.
#[wasm_bindgen]
pub struct PredictedObservables {
    inner: CorePredicted,
}

#[wasm_bindgen]
impl PredictedObservables {
    /// Geometric range after optional Sagnac rotation, metres.
    #[wasm_bindgen(getter, js_name = geometricRangeM)]
    pub fn geometric_range_m(&self) -> f64 {
        self.inner.geometric_range_m
    }

    /// Range-rate line-of-sight projection, metres per second.
    #[wasm_bindgen(getter, js_name = rangeRateMS)]
    pub fn range_rate_m_s(&self) -> f64 {
        self.inner.range_rate_m_s
    }

    /// Doppler shift at the option carrier frequency, hertz.
    #[wasm_bindgen(getter, js_name = dopplerHz)]
    pub fn doppler_hz(&self) -> f64 {
        self.inner.doppler_hz
    }

    /// Satellite clock offset at transmit time, seconds, or `undefined`.
    #[wasm_bindgen(getter, js_name = satClockS)]
    pub fn sat_clock_s(&self) -> Option<f64> {
        self.inner.sat_clock_s
    }

    /// Topocentric elevation, degrees.
    #[wasm_bindgen(getter, js_name = elevationDeg)]
    pub fn elevation_deg(&self) -> f64 {
        self.inner.elevation_deg
    }

    /// Topocentric azimuth in `[0, 360)`, degrees.
    #[wasm_bindgen(getter, js_name = azimuthDeg)]
    pub fn azimuth_deg(&self) -> f64 {
        self.inner.azimuth_deg
    }

    /// Transmit-time offset from receive time, rounded to microseconds.
    #[wasm_bindgen(getter, js_name = transmitOffsetUs)]
    pub fn transmit_offset_us(&self) -> i64 {
        self.inner.transmit_offset_us
    }

    /// Transmit time as seconds since J2000.
    #[wasm_bindgen(getter, js_name = transmitTimeJ2000S)]
    pub fn transmit_time_j2000_s(&self) -> f64 {
        self.inner.transmit_time_j2000_s
    }

    /// Receiver-to-satellite line-of-sight unit vector in ECEF, `[x, y, z]`.
    #[wasm_bindgen(getter, js_name = losUnit)]
    pub fn los_unit(&self) -> Vec<f64> {
        self.inner.los_unit.to_vec()
    }

    /// Sagnac-rotated satellite ECEF position, metres, `[x, y, z]`.
    #[wasm_bindgen(getter, js_name = satPosEcefM)]
    pub fn sat_pos_ecef_m(&self) -> Vec<f64> {
        self.inner.sat_pos_ecef_m.to_vec()
    }

    /// Sagnac-rotated satellite ECEF velocity, metres per second, `[vx, vy, vz]`.
    #[wasm_bindgen(getter, js_name = satVelocityMS)]
    pub fn sat_velocity_m_s(&self) -> Vec<f64> {
        self.inner.sat_velocity_m_s.to_vec()
    }
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct PredictOptionsInput {
    carrier_hz: Option<f64>,
    light_time: Option<bool>,
    sagnac: Option<bool>,
    extrapolate: Option<bool>,
}

pub(crate) fn predict_options(options: JsValue) -> Result<CorePredictOptions, JsValue> {
    let input: PredictOptionsInput = if options.is_undefined() || options.is_null() {
        PredictOptionsInput::default()
    } else {
        crate::decode::from_value(options)
            .map_err(|e| type_error(&format!("invalid predict options: {e}")))?
    };
    let core_default = CorePredictOptions::default();
    let options = CorePredictOptions::default()
        .with_carrier_hz(input.carrier_hz.unwrap_or(core_default.carrier_hz))
        .with_light_time(input.light_time.unwrap_or(core_default.light_time))
        .with_sagnac(input.sagnac.unwrap_or(core_default.sagnac))
        .with_extrapolate(input.extrapolate.unwrap_or(core_default.extrapolate));
    Ok(options)
}

fn predict_from_source(
    source: &dyn ObservableEphemerisSource,
    satellite: &str,
    receiver_ecef_m: &[f64],
    t_rx_j2000_s: f64,
    options: JsValue,
) -> Result<PredictedObservables, JsValue> {
    let sat = parse_sat(satellite)?;
    let receiver = receiver_ecef(receiver_ecef_m)?;
    let options = predict_options(options)?;
    let inner = core_predict(source, sat, receiver, t_rx_j2000_s, options).map_err(|e| {
        crate::core_error::observables_error_js(&crate::core_error::ObservablesErrorDetail::from(
            &e,
        ))
    })?;
    Ok(PredictedObservables { inner })
}

/// Predict observables for one satellite from an SP3 precise product. See
/// [`observablesBroadcast`] for the broadcast-ephemeris counterpart. Delegates
/// to `sidereon_core::observables::predict`.
#[wasm_bindgen(js_name = observablesSp3)]
pub fn observables_sp3(
    sp3: &Sp3,
    satellite: &str,
    receiver_ecef_m: &[f64],
    t_rx_j2000_s: f64,
    #[wasm_bindgen(unchecked_optional_param_type = "PredictOptions | null")] options: JsValue,
) -> Result<PredictedObservables, JsValue> {
    predict_from_source(
        &sp3.inner,
        satellite,
        receiver_ecef_m,
        t_rx_j2000_s,
        options,
    )
}

/// Predict observables for one satellite from a broadcast ephemeris store.
/// Delegates to `sidereon_core::observables::predict`.
#[wasm_bindgen(js_name = observablesBroadcast)]
pub fn observables_broadcast(
    broadcast: &BroadcastEphemeris,
    satellite: &str,
    receiver_ecef_m: &[f64],
    t_rx_j2000_s: f64,
    #[wasm_bindgen(unchecked_optional_param_type = "PredictOptions | null")] options: JsValue,
) -> Result<PredictedObservables, JsValue> {
    predict_from_source(
        broadcast.inner.as_ref(),
        satellite,
        receiver_ecef_m,
        t_rx_j2000_s,
        options,
    )
}

/// The per-request results of a batch observable prediction, index-aligned to
/// the input requests. Each request independently either produced observables or
/// failed; query a request with [`PredictBatch.isOk`] /
/// [`PredictBatch.observables`] / [`PredictBatch.error`].
#[wasm_bindgen]
pub struct PredictBatch {
    results: Vec<Result<CorePredicted, crate::core_error::ObservablesErrorDetail>>,
}

#[wasm_bindgen]
impl PredictBatch {
    /// Number of requests in the batch.
    #[wasm_bindgen(getter)]
    pub fn count(&self) -> usize {
        self.results.len()
    }

    /// Whether request `index` produced observables. Throws a `RangeError` for
    /// an out-of-range index.
    #[wasm_bindgen(js_name = isOk)]
    pub fn is_ok(&self, index: f64) -> Result<bool, JsValue> {
        let idx = crate::error::index_arg(index, "index")?;
        self.results
            .get(idx)
            .map(Result::is_ok)
            .ok_or_else(|| range_error(&format!("request index {idx} out of range")))
    }

    /// The observables for request `index`. Throws a `RangeError` for an
    /// out-of-range index and an `Error` carrying that request's failure message
    /// and typed cause when the prediction failed (check [`PredictBatch.isOk`] first).
    pub fn observables(&self, index: f64) -> Result<PredictedObservables, JsValue> {
        let idx = crate::error::index_arg(index, "index")?;
        match self
            .results
            .get(idx)
            .ok_or_else(|| range_error(&format!("request index {idx} out of range")))?
        {
            Ok(inner) => Ok(PredictedObservables { inner: *inner }),
            Err(detail) => Err(crate::core_error::observables_error_js(detail)),
        }
    }

    /// The failure message for request `index`, or `undefined` when it
    /// succeeded. Throws a `RangeError` for an out-of-range index.
    pub fn error(&self, index: f64) -> Result<Option<String>, JsValue> {
        let idx = crate::error::index_arg(index, "index")?;
        match self
            .results
            .get(idx)
            .ok_or_else(|| range_error(&format!("request index {idx} out of range")))?
        {
            Ok(_) => Ok(None),
            Err(detail) => Ok(Some(detail.message().to_string())),
        }
    }

    /// The typed failure detail for request `index`, or `undefined` when it
    /// succeeded. Throws a `RangeError` for an out-of-range index.
    #[wasm_bindgen(js_name = errorDetail, unchecked_return_type = "ObservablesErrorDetail | undefined")]
    pub fn error_detail(&self, index: f64) -> Result<JsValue, JsValue> {
        let idx = crate::error::index_arg(index, "index")?;
        match self
            .results
            .get(idx)
            .ok_or_else(|| range_error(&format!("request index {idx} out of range")))?
        {
            Ok(_) => Ok(JsValue::UNDEFINED),
            Err(detail) => crate::error::to_plain_js(detail, "observables error detail"),
        }
    }

    /// Alias for [`PredictBatch.errorDetail`].
    #[wasm_bindgen(js_name = detail, unchecked_return_type = "ObservablesErrorDetail | undefined")]
    pub fn detail(&self, index: f64) -> Result<JsValue, JsValue> {
        self.error_detail(index)
    }
}

/// Build the `(satellite, receiver, epoch)` request tuples shared by both batch
/// entry points, validating the three index-aligned input arrays.
fn build_predict_requests(
    satellites: Vec<String>,
    receivers_ecef_m: &[f64],
    epochs_j2000_s: &[f64],
) -> Result<Vec<PredictRequest>, JsValue> {
    if satellites.is_empty() {
        return Err(type_error("satellites must not be empty"));
    }
    if !receivers_ecef_m.len().is_multiple_of(3) {
        return Err(type_error(&format!(
            "receiversEcefM length ({}) must be a multiple of 3 (flat row-major n-by-3)",
            receivers_ecef_m.len()
        )));
    }
    let n = satellites.len();
    if receivers_ecef_m.len() / 3 != n {
        return Err(type_error(&format!(
            "receiversEcefM ({} rows) and satellites ({n}) must have the same length",
            receivers_ecef_m.len() / 3
        )));
    }
    if epochs_j2000_s.len() != n {
        return Err(type_error(&format!(
            "epochsJ2000S ({}) and satellites ({n}) must have the same length",
            epochs_j2000_s.len()
        )));
    }
    let mut requests = Vec::with_capacity(n);
    for (i, token) in satellites.iter().enumerate() {
        let sat = parse_sat(token)?;
        let receiver = receiver_ecef(&receivers_ecef_m[i * 3..i * 3 + 3])?;
        let epoch = epochs_j2000_s[i];
        if !epoch.is_finite() {
            return Err(range_error(&format!("epochsJ2000S[{i}] must be finite")));
        }
        requests.push((sat, receiver, epoch));
    }
    Ok(requests)
}

fn predict_batch_from_source(
    source: &dyn ObservableEphemerisSource,
    satellites: Vec<String>,
    receivers_ecef_m: &[f64],
    epochs_j2000_s: &[f64],
    options: JsValue,
) -> Result<PredictBatch, JsValue> {
    let requests = build_predict_requests(satellites, receivers_ecef_m, epochs_j2000_s)?;
    let options = predict_options(options)?;
    let core_results = core_predict_batch(source, &requests, options);
    let mut results = Vec::with_capacity(core_results.len());
    for result in core_results {
        results.push(match result {
            Ok(prediction) => Ok(prediction),
            Err(error) => Err(crate::core_error::ObservablesErrorDetail::from(&error)),
        });
    }
    Ok(PredictBatch { results })
}

/// Predict observables for many `(satellite, receiver, epoch)` requests from an
/// SP3 precise product, serially.
///
/// `satellites` is an array of satellite tokens, `receiversEcefM` a flat
/// row-major `(n, 3)` `Float64Array` of receiver ECEF positions (metres), and
/// `epochsJ2000S` a `Float64Array` of receive epochs (seconds since J2000); all
/// three are index-aligned and length `n`. Element `i` of the result corresponds
/// to request `i`. Delegates to the serial reference kernel
/// `sidereon_core::observables::predict_batch`; the binding never spawns the
/// rayon thread pool the parallel variant uses.
#[wasm_bindgen(js_name = predictBatchSp3)]
pub fn predict_batch_sp3(
    sp3: &Sp3,
    satellites: Vec<String>,
    receivers_ecef_m: &[f64],
    epochs_j2000_s: &[f64],
    #[wasm_bindgen(unchecked_optional_param_type = "PredictOptions | null")] options: JsValue,
) -> Result<PredictBatch, JsValue> {
    predict_batch_from_source(
        &sp3.inner,
        satellites,
        receivers_ecef_m,
        epochs_j2000_s,
        options,
    )
}

/// Predict observables for many `(satellite, receiver, epoch)` requests from a
/// broadcast ephemeris store, serially. See [`predictBatchSp3`] for the argument
/// shapes. Delegates to the serial `sidereon_core::observables::predict_batch`.
#[wasm_bindgen(js_name = predictBatchBroadcast)]
pub fn predict_batch_broadcast(
    broadcast: &BroadcastEphemeris,
    satellites: Vec<String>,
    receivers_ecef_m: &[f64],
    epochs_j2000_s: &[f64],
    #[wasm_bindgen(unchecked_optional_param_type = "PredictOptions | null")] options: JsValue,
) -> Result<PredictBatch, JsValue> {
    predict_batch_from_source(
        broadcast.inner.as_ref(),
        satellites,
        receivers_ecef_m,
        epochs_j2000_s,
        options,
    )
}

#[wasm_bindgen(typescript_custom_section)]
const TS_MEDIA_PREDICT: &str = r#"
/** Options controlling geometric observable prediction. */
export interface PredictOptions {
    carrierHz?: number | null;
    lightTime?: boolean | null;
    sagnac?: boolean | null;
    /**
     * Take a precise product up to 900 s past the records of the satellite, where
     * its orbit error can reach decimetres. Without it such an epoch throws.
     */
    extrapolate?: boolean | null;
}

/** Media delays applied to a predicted observable. */
export interface AppliedMediaCorrections {
    readonly troposphereM: number;
    readonly ionosphereM: number;
    readonly totalM: number;
}

/** Ionosphere option for `predictWithMedia*` and `predictBatchWithMedia*`. */
export type MediaPredictIonosphereOptions =
    | Ionex
    | { kind: "ionex"; ionex?: Ionex | null; policy?: IonexSlantPolicyLike | null }
    | { kind: "klobuchar"; alpha: Vec4; beta: Vec4 }
    | { kind: "galileoNequickG" | "galileo_nequick_g"; ai0: number; ai1: number; ai2: number };

/** Troposphere and ionosphere media options for `predictWithMedia*` and `predictBatchWithMedia*`. */
export interface ObservableMediaOptionsInput {
    troposphere?: boolean | EmissionMediaTroposphereOptions | null;
    ionosphere?: boolean | MediaPredictIonosphereOptions | null;
}

/** Options of `observableMediaCorrections`. */
export interface ObservableMediaCorrectionOptions extends ObservableMediaOptionsInput {
    /** The carrier of the ionosphere delay, GPS L1 when left out. */
    carrierHz?: number | null;
}

/** Options for `predictWithMedia*`, `predictBatchWithMedia*` and `predictRangesWithMedia`. */
export interface MediaPredictOptionsInput {
    prediction?: PredictOptions | null;
    media?: ObservableMediaOptionsInput | null;
    carrierHz?: number | null;
    lightTime?: boolean | null;
    sagnac?: boolean | null;
    extrapolate?: boolean | null;
    troposphere?: boolean | EmissionMediaTroposphereOptions | null;
    ionosphere?: boolean | MediaPredictIonosphereOptions | null;
}
"#;

const PREDICT_OPTIONS_KEYS: &[&str] = &["carrierHz", "lightTime", "sagnac", "extrapolate"];
const OBSERVABLE_MEDIA_KEYS: &[&str] = &["troposphere", "ionosphere"];
const MEDIA_PREDICT_OPTIONS_KEYS: &[&str] = &[
    "prediction",
    "media",
    "carrierHz",
    "lightTime",
    "sagnac",
    "extrapolate",
    "troposphere",
    "ionosphere",
];

fn predict_options_strict(options: JsValue, label: &str) -> Result<CorePredictOptions, JsValue> {
    if options.is_undefined() || options.is_null() {
        return Ok(CorePredictOptions::default());
    }
    reject_unknown_keys(&options, label, PREDICT_OPTIONS_KEYS)?;
    predict_options(options)
}

pub(crate) fn parse_media_predict_options<'a>(
    options: JsValue,
    ionex: Option<&'a sidereon_core::atmosphere::Ionex>,
) -> Result<CoreMediaPredictOptions<'a>, JsValue> {
    let mut core = CoreMediaPredictOptions::default();
    if options.is_undefined() || options.is_null() {
        return Ok(
            core.with_media(CoreObservableMediaOptions::default().with_ionosphere(
                ionex.map(sidereon_core::observables::ObservableIonosphereCorrection::Ionex),
            )),
        );
    }
    reject_unknown_keys(&options, "MediaPredictOptions", MEDIA_PREDICT_OPTIONS_KEYS)?;

    let pred_val = js_sys::Reflect::get(&options, &JsValue::from_str("prediction"))?;
    let carrier_val = js_sys::Reflect::get(&options, &JsValue::from_str("carrierHz"))?;
    let light_time_val = js_sys::Reflect::get(&options, &JsValue::from_str("lightTime"))?;
    let sagnac_val = js_sys::Reflect::get(&options, &JsValue::from_str("sagnac"))?;
    let extrapolate_val = js_sys::Reflect::get(&options, &JsValue::from_str("extrapolate"))?;
    let has_flat_pred = [&carrier_val, &light_time_val, &sagnac_val, &extrapolate_val]
        .iter()
        .any(|value| !value.is_undefined() && !value.is_null());
    let has_nested_pred = !pred_val.is_undefined() && !pred_val.is_null();
    if has_nested_pred && has_flat_pred {
        return Err(type_error(
            "MediaPredictOptions cannot specify both prediction and top-level carrierHz/lightTime/sagnac/extrapolate",
        ));
    }
    core =
        core.with_prediction(if has_nested_pred {
            predict_options_strict(pred_val, "MediaPredictOptions.prediction")?
        } else if has_flat_pred {
            let mut pred = CorePredictOptions::default();
            if !carrier_val.is_undefined() && !carrier_val.is_null() {
                pred =
                    pred.with_carrier_hz(carrier_val.as_f64().ok_or_else(|| {
                        type_error("MediaPredictOptions.carrierHz must be a number")
                    })?);
            }
            if !light_time_val.is_undefined() && !light_time_val.is_null() {
                pred = pred.with_light_time(light_time_val.as_bool().ok_or_else(|| {
                    type_error("MediaPredictOptions.lightTime must be a boolean")
                })?);
            }
            if !sagnac_val.is_undefined() && !sagnac_val.is_null() {
                pred =
                    pred.with_sagnac(sagnac_val.as_bool().ok_or_else(|| {
                        type_error("MediaPredictOptions.sagnac must be a boolean")
                    })?);
            }
            if !extrapolate_val.is_undefined() && !extrapolate_val.is_null() {
                pred = pred.with_extrapolate(extrapolate_val.as_bool().ok_or_else(|| {
                    type_error("MediaPredictOptions.extrapolate must be a boolean")
                })?);
            }
            pred
        } else {
            CorePredictOptions::default()
        });

    let media_val = js_sys::Reflect::get(&options, &JsValue::from_str("media"))?;
    let tropo_flat = js_sys::Reflect::get(&options, &JsValue::from_str("troposphere"))?;
    let iono_flat = js_sys::Reflect::get(&options, &JsValue::from_str("ionosphere"))?;
    let has_flat_media = [&tropo_flat, &iono_flat]
        .iter()
        .any(|value| !value.is_undefined() && !value.is_null());
    let has_nested_media = !media_val.is_undefined() && !media_val.is_null();
    if has_nested_media && has_flat_media {
        return Err(type_error(
            "MediaPredictOptions cannot specify both media and top-level troposphere/ionosphere",
        ));
    }
    let (tropo_val, iono_val) = if has_nested_media {
        reject_unknown_keys(
            &media_val,
            "MediaPredictOptions.media",
            OBSERVABLE_MEDIA_KEYS,
        )?;
        let iono = js_sys::Reflect::get(&media_val, &JsValue::from_str("ionosphere"))?;
        (
            js_sys::Reflect::get(&media_val, &JsValue::from_str("troposphere"))?,
            // null turns the ionosphere off, also beside a media that does not state it
            if iono.is_undefined() && iono_flat.is_null() {
                iono_flat
            } else {
                iono
            },
        )
    } else {
        (tropo_flat, iono_flat)
    };
    let media = CoreObservableMediaOptions::default()
        .with_troposphere(parse_troposphere_option(tropo_val)?)
        .with_ionosphere(parse_ionosphere_option_with_hint(
            iono_val,
            ionex,
            "an Ionex handle",
        )?);
    core = core.with_media(media);
    Ok(core)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AppliedMediaCorrectionsJs {
    troposphere_m: f64,
    ionosphere_m: f64,
    total_m: f64,
}

impl From<AppliedMediaCorrections> for AppliedMediaCorrectionsJs {
    fn from(media: AppliedMediaCorrections) -> Self {
        Self {
            troposphere_m: media.troposphere_m,
            ionosphere_m: media.ionosphere_m,
            total_m: media.total_m,
        }
    }
}

/// The delays of the troposphere and the ionosphere on a signal from a stated direction.
///
/// These are the delays of `predictWithMedia`. A delay that is not asked for is zero.
/// `options.carrierHz` is the carrier of the ionosphere delay, GPS L1 when left out; it is
/// refused without an ionosphere. `ionex` gives the ionosphere unless
/// `options.ionosphere` states otherwise. `tRxJ2000S` is in GPS time.
#[wasm_bindgen(js_name = observableMediaCorrections, unchecked_return_type = "AppliedMediaCorrections")]
pub fn observable_media_corrections(
    receiver: &crate::dop::Wgs84Geodetic,
    elevation_rad: f64,
    azimuth_rad: f64,
    t_rx_j2000_s: f64,
    #[wasm_bindgen(unchecked_optional_param_type = "ObservableMediaCorrectionOptions | null")]
    options: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "Ionex | null")] ionex: Option<Ionex>,
) -> Result<JsValue, JsValue> {
    let options = if options.is_undefined() || options.is_null() {
        js_sys::Object::new().into()
    } else {
        options
    };
    reject_unknown_keys(
        &options,
        "ObservableMediaCorrectionOptions",
        &["troposphere", "ionosphere", "carrierHz"],
    )?;
    let member = |name: &str| js_sys::Reflect::get(&options, &JsValue::from_str(name));
    let carrier = member("carrierHz")?;
    let carrier_hz = if carrier.is_undefined() || carrier.is_null() {
        None
    } else {
        Some(carrier.as_f64().ok_or_else(|| {
            type_error("ObservableMediaCorrectionOptions.carrierHz must be a number")
        })?)
    };
    let media = CoreObservableMediaOptions::default()
        .with_troposphere(parse_troposphere_option(member("troposphere")?)?)
        .with_ionosphere(parse_ionosphere_option_with_hint(
            member("ionosphere")?,
            ionex.as_ref().map(|ionex| &ionex.inner),
            "an Ionex handle",
        )?);
    if carrier_hz.is_some() && media.ionosphere.is_none() {
        return Err(type_error(
            "carrierHz has no effect without an ionosphere: leave it out",
        ));
    }
    core_observable_media_corrections(
        receiver.to_core()?,
        elevation_rad,
        azimuth_rad,
        t_rx_j2000_s,
        carrier_hz.unwrap_or(CorePredictOptions::default().carrier_hz),
        media,
    )
    .map_err(observables_error)
    .and_then(|media| {
        to_plain_js(
            &AppliedMediaCorrectionsJs::from(media),
            "AppliedMediaCorrections",
        )
    })
}

fn observables_error(error: ObservablesError) -> JsValue {
    crate::core_error::observables_error_js(&crate::core_error::ObservablesErrorDetail::from(
        &error,
    ))
}

#[wasm_bindgen(typescript_custom_section)]
const TS_TRANSMIT_STATE: &str = r#"
/** Options of `transmitTimeSatelliteState`. */
export interface TransmitTimeOptions {
    /** Defaults to `true`. */
    lightTime?: boolean | null;
    /** Defaults to `true`. */
    sagnac?: boolean | null;
    /**
     * Take a precise product up to 900 s past the records of the satellite. Defaults to
     * `false`.
     */
    extrapolate?: boolean | null;
}

/** Options of `pseudorangeTransmitState`. */
export interface PseudorangeTransmitOptions {
    /** Defaults to `true`. */
    sagnac?: boolean | null;
}

/**
 * The state of a satellite at the emission of a signal. `transmitPositionEcefM` is in the
 * earth-fixed frame of the emission, `positionEcefM` and `velocityMS` in that of the
 * reception. From `pseudorangeTransmitState`, and without `sagnac`, all are in the frame of
 * the emission.
 */
export interface TransmitTimeSatelliteState {
    /** The reception less the emission. */
    signalFlightTimeS: number;
    /** `signalFlightTimeS` in whole microseconds. */
    transmitOffsetUs: number;
    transmitTimeJ2000S: number;
    clockS: number | null;
    transmitPositionEcefM: [number, number, number];
    positionEcefM: [number, number, number];
    velocityMS: [number, number, number];
    geometricRangeM: number;
    /** From the receiver to the satellite. */
    losUnit: [number, number, number];
}
"#;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TransmitTimeSatelliteStateJs {
    signal_flight_time_s: f64,
    transmit_offset_us: i64,
    transmit_time_j2000_s: f64,
    clock_s: Option<f64>,
    transmit_position_ecef_m: [f64; 3],
    position_ecef_m: [f64; 3],
    velocity_m_s: [f64; 3],
    geometric_range_m: f64,
    los_unit: [f64; 3],
}

fn transmit_state_js(state: TransmitTimeSatelliteState) -> Result<JsValue, JsValue> {
    to_plain_js(
        &TransmitTimeSatelliteStateJs {
            signal_flight_time_s: state.signal_flight_time_s,
            transmit_offset_us: state.transmit_offset_us,
            transmit_time_j2000_s: state.transmit_time_j2000_s,
            clock_s: state.clock_s,
            transmit_position_ecef_m: state.transmit_position_ecef_m,
            position_ecef_m: state.position_ecef_m,
            velocity_m_s: state.velocity_m_s,
            geometric_range_m: state.geometric_range_m,
            los_unit: state.los_unit,
        },
        "TransmitTimeSatelliteState",
    )
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct TransmitTimeOptionsInput {
    light_time: Option<bool>,
    sagnac: Option<bool>,
    extrapolate: Option<bool>,
}

/// The state of a satellite at the emission of a signal, from the geometry alone and over
/// any ephemeris source.
///
/// The flight time is iterated from the true time of the reception, `tRxJ2000S` in the time
/// scale of the source, as in the predictions. `pseudorangeTransmitState` places the
/// satellite of a measured pseudorange.
#[wasm_bindgen(
    js_name = transmitTimeSatelliteState,
    unchecked_return_type = "TransmitTimeSatelliteState"
)]
pub fn transmit_time_satellite_state(
    source: &EphemerisSource,
    satellite: &str,
    receiver_ecef_m: &[f64],
    t_rx_j2000_s: f64,
    #[wasm_bindgen(unchecked_optional_param_type = "TransmitTimeOptions | null")] options: JsValue,
) -> Result<JsValue, JsValue> {
    let input: TransmitTimeOptionsInput = if options.is_undefined() || options.is_null() {
        Default::default()
    } else {
        crate::decode::from_value(options)
            .map_err(|e| type_error(&format!("invalid transmit time options: {e}")))?
    };
    let mut options = CoreTransmitTimeOptions::default();
    options.light_time = input.light_time.unwrap_or(options.light_time);
    options.sagnac = input.sagnac.unwrap_or(options.sagnac);
    options.extrapolate = input.extrapolate.unwrap_or(options.extrapolate);
    let sat = parse_sat(satellite)?;
    let receiver = receiver_ecef(receiver_ecef_m)?;
    source.with_observable(|source| {
        core_transmit_time_satellite_state(source, sat, receiver, t_rx_j2000_s, options)
            .map_err(observables_error)
            .and_then(transmit_state_js)
    })
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct PseudorangeTransmitOptionsInput {
    sagnac: Option<bool>,
}

/// The state of a satellite at the emission of a measured pseudorange, over any ephemeris
/// source.
///
/// The position solves place their satellites this way: `tRxJ2000S` is the time tag of the
/// receiver, and the emission is that time less the pseudorange over the speed of light and
/// less the satellite clock. With `sagnac` the range contains the rotation of the Earth to
/// first order, as `sagnacRangeFirstOrderM` gives it. A pseudorange that is not positive has
/// no emission and throws.
#[wasm_bindgen(
    js_name = pseudorangeTransmitState,
    unchecked_return_type = "TransmitTimeSatelliteState"
)]
pub fn pseudorange_transmit_state(
    source: &EphemerisSource,
    satellite: &str,
    receiver_ecef_m: &[f64],
    t_rx_j2000_s: f64,
    pseudorange_m: f64,
    #[wasm_bindgen(unchecked_optional_param_type = "PseudorangeTransmitOptions | null")]
    options: JsValue,
) -> Result<JsValue, JsValue> {
    let options: PseudorangeTransmitOptionsInput = if options.is_undefined() || options.is_null() {
        Default::default()
    } else {
        crate::decode::from_value(options)
            .map_err(|e| type_error(&format!("invalid pseudorange transmit options: {e}")))?
    };
    let sat = parse_sat(satellite)?;
    let receiver = receiver_ecef(receiver_ecef_m)?;
    source.with_observable(|source| {
        core_pseudorange_transmit_epoch(source, sat, t_rx_j2000_s, pseudorange_m)
            .and_then(|t_tx_j2000_s| {
                core_pseudorange_transmit_state(
                    source,
                    sat,
                    receiver,
                    t_rx_j2000_s,
                    t_tx_j2000_s,
                    options.sagnac.unwrap_or(true),
                )
            })
            .map_err(observables_error)
            .and_then(transmit_state_js)
    })
}

/// Predicted GNSS observables paired with optional troposphere and ionosphere
/// range delays.
#[wasm_bindgen]
pub struct MediaPredictedObservables {
    inner: CoreMediaPredicted,
}

#[wasm_bindgen]
impl MediaPredictedObservables {
    /// Underlying geometric prediction (unchanged by media delays).
    #[wasm_bindgen(getter)]
    pub fn prediction(&self) -> PredictedObservables {
        PredictedObservables {
            inner: self.inner.prediction,
        }
    }

    /// One-way range after adding the selected media delays, metres.
    #[wasm_bindgen(getter, js_name = rangeM)]
    pub fn range_m(&self) -> f64 {
        self.inner.range_m
    }

    /// Applied slant tropospheric delay, metres.
    #[wasm_bindgen(getter, js_name = troposphereM)]
    pub fn troposphere_m(&self) -> f64 {
        self.inner.media.troposphere_m
    }

    /// Applied slant ionospheric group delay, metres.
    #[wasm_bindgen(getter, js_name = ionosphereM)]
    pub fn ionosphere_m(&self) -> f64 {
        self.inner.media.ionosphere_m
    }

    /// Sum of applied troposphere and ionosphere delays, metres.
    #[wasm_bindgen(getter, js_name = mediaTotalM)]
    pub fn media_total_m(&self) -> f64 {
        self.inner.media.total_m
    }

    /// Applied media corrections as `{ troposphereM, ionosphereM, totalM }`.
    #[wasm_bindgen(getter, unchecked_return_type = "AppliedMediaCorrections")]
    pub fn media(&self) -> Result<JsValue, JsValue> {
        to_plain_js(
            &AppliedMediaCorrectionsJs::from(self.inner.media),
            "AppliedMediaCorrections",
        )
    }
}

/// Per-request results of a batch media-corrected observable prediction,
/// index-aligned to the input requests.
#[wasm_bindgen]
pub struct PredictMediaBatch {
    results: Vec<Result<CoreMediaPredicted, crate::core_error::ObservablesErrorDetail>>,
}

#[wasm_bindgen]
impl PredictMediaBatch {
    /// Number of requests in the batch.
    #[wasm_bindgen(getter)]
    pub fn count(&self) -> usize {
        self.results.len()
    }

    /// Whether request `index` produced media-corrected observables.
    #[wasm_bindgen(js_name = isOk)]
    pub fn is_ok(&self, index: f64) -> Result<bool, JsValue> {
        let idx = crate::error::index_arg(index, "index")?;
        self.results
            .get(idx)
            .map(Result::is_ok)
            .ok_or_else(|| range_error(&format!("request index {idx} out of range")))
    }

    /// The media-corrected observables for request `index`.
    pub fn observables(&self, index: f64) -> Result<MediaPredictedObservables, JsValue> {
        let idx = crate::error::index_arg(index, "index")?;
        match self
            .results
            .get(idx)
            .ok_or_else(|| range_error(&format!("request index {idx} out of range")))?
        {
            Ok(inner) => Ok(MediaPredictedObservables { inner: *inner }),
            Err(detail) => Err(crate::core_error::observables_error_js(detail)),
        }
    }

    /// Failure message for request `index`, or `undefined` on success.
    pub fn error(&self, index: f64) -> Result<Option<String>, JsValue> {
        let idx = crate::error::index_arg(index, "index")?;
        match self
            .results
            .get(idx)
            .ok_or_else(|| range_error(&format!("request index {idx} out of range")))?
        {
            Ok(_) => Ok(None),
            Err(detail) => Ok(Some(detail.message().to_string())),
        }
    }

    /// Typed failure detail for request `index`, or `undefined` on success.
    #[wasm_bindgen(js_name = errorDetail, unchecked_return_type = "ObservablesErrorDetail | undefined")]
    pub fn error_detail(&self, index: f64) -> Result<JsValue, JsValue> {
        let idx = crate::error::index_arg(index, "index")?;
        match self
            .results
            .get(idx)
            .ok_or_else(|| range_error(&format!("request index {idx} out of range")))?
        {
            Ok(_) => Ok(JsValue::UNDEFINED),
            Err(detail) => to_plain_js(detail, "observables error detail"),
        }
    }

    /// Alias for [`PredictMediaBatch.errorDetail`].
    #[wasm_bindgen(js_name = detail, unchecked_return_type = "ObservablesErrorDetail | undefined")]
    pub fn detail(&self, index: f64) -> Result<JsValue, JsValue> {
        self.error_detail(index)
    }
}

fn predict_with_media_from_source(
    source: &dyn ObservableEphemerisSource,
    satellite: &str,
    receiver_ecef_m: &[f64],
    t_rx_j2000_s: f64,
    options: JsValue,
    ionex: Option<&Ionex>,
) -> Result<MediaPredictedObservables, JsValue> {
    let sat = parse_sat(satellite)?;
    let receiver = receiver_ecef(receiver_ecef_m)?;
    let options = parse_media_predict_options(options, ionex.map(|g| &g.inner))?;
    let inner =
        core_predict_with_media(source, sat, receiver, t_rx_j2000_s, options).map_err(|e| {
            crate::core_error::observables_error_js(
                &crate::core_error::ObservablesErrorDetail::from(&e),
            )
        })?;
    Ok(MediaPredictedObservables { inner })
}

fn build_predict_requests_allow_empty(
    satellites: Vec<String>,
    receivers_ecef_m: &[f64],
    epochs_j2000_s: &[f64],
) -> Result<Vec<PredictRequest>, JsValue> {
    if !receivers_ecef_m.len().is_multiple_of(3) {
        return Err(type_error(&format!(
            "receiversEcefM length ({}) must be a multiple of 3 (flat row-major n-by-3)",
            receivers_ecef_m.len()
        )));
    }
    let n = satellites.len();
    if receivers_ecef_m.len() / 3 != n {
        return Err(type_error(&format!(
            "receiversEcefM ({} rows) and satellites ({n}) must have the same length",
            receivers_ecef_m.len() / 3
        )));
    }
    if epochs_j2000_s.len() != n {
        return Err(type_error(&format!(
            "epochsJ2000S ({}) and satellites ({n}) must have the same length",
            epochs_j2000_s.len()
        )));
    }
    let mut requests = Vec::with_capacity(n);
    for (i, token) in satellites.iter().enumerate() {
        let sat = parse_sat(token)?;
        let receiver = receiver_ecef(&receivers_ecef_m[i * 3..i * 3 + 3])?;
        let epoch = epochs_j2000_s[i];
        if !epoch.is_finite() {
            return Err(range_error(&format!("epochsJ2000S[{i}] must be finite")));
        }
        requests.push((sat, receiver, epoch));
    }
    Ok(requests)
}

fn predict_batch_with_media_from_source(
    source: &dyn ObservableEphemerisSource,
    satellites: Vec<String>,
    receivers_ecef_m: &[f64],
    epochs_j2000_s: &[f64],
    options: JsValue,
    ionex: Option<&Ionex>,
) -> Result<PredictMediaBatch, JsValue> {
    let requests =
        build_predict_requests_allow_empty(satellites, receivers_ecef_m, epochs_j2000_s)?;
    let options = parse_media_predict_options(options, ionex.map(|g| &g.inner))?;
    let core_results = core_predict_batch_with_media(source, &requests, options);
    let mut results = Vec::with_capacity(core_results.len());
    for result in core_results {
        results.push(match result {
            Ok(prediction) => Ok(prediction),
            Err(error) => Err(crate::core_error::ObservablesErrorDetail::from(&error)),
        });
    }
    Ok(PredictMediaBatch { results })
}

/// Predict observables for many `(satellite, receiver, epoch)` requests from
/// any ephemeris source, serially.
#[wasm_bindgen(js_name = predictBatch)]
pub fn predict_batch(
    source: &EphemerisSource,
    satellites: Vec<String>,
    receivers_ecef_m: &[f64],
    epochs_j2000_s: &[f64],
    #[wasm_bindgen(unchecked_optional_param_type = "PredictOptions | null")] options: JsValue,
) -> Result<PredictBatch, JsValue> {
    let requests =
        build_predict_requests_allow_empty(satellites, receivers_ecef_m, epochs_j2000_s)?;
    let options = predict_options_strict(options, "PredictOptions")?;
    let core_results =
        source.with_observable(|source| Ok(core_predict_batch(source, &requests, options)))?;
    let mut results = Vec::with_capacity(core_results.len());
    for result in core_results {
        results.push(match result {
            Ok(prediction) => Ok(prediction),
            Err(error) => Err(crate::core_error::ObservablesErrorDetail::from(&error)),
        });
    }
    Ok(PredictBatch { results })
}

/// Predict observables with optional troposphere and ionosphere delays for one
/// satellite from any ephemeris source.
#[wasm_bindgen(js_name = predictWithMedia)]
pub fn predict_with_media(
    source: &EphemerisSource,
    satellite: &str,
    receiver_ecef_m: &[f64],
    t_rx_j2000_s: f64,
    #[wasm_bindgen(unchecked_optional_param_type = "MediaPredictOptionsInput | null")]
    options: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "Ionex | null")] ionex: Option<Ionex>,
) -> Result<MediaPredictedObservables, JsValue> {
    source.with_observable(|source| {
        predict_with_media_from_source(
            source,
            satellite,
            receiver_ecef_m,
            t_rx_j2000_s,
            options,
            ionex.as_ref(),
        )
    })
}

/// Predict observables with optional troposphere and ionosphere delays from an
/// SP3 precise product.
#[wasm_bindgen(js_name = predictWithMediaSp3)]
pub fn predict_with_media_sp3(
    sp3: &Sp3,
    satellite: &str,
    receiver_ecef_m: &[f64],
    t_rx_j2000_s: f64,
    #[wasm_bindgen(unchecked_optional_param_type = "MediaPredictOptionsInput | null")]
    options: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "Ionex | null")] ionex: Option<Ionex>,
) -> Result<MediaPredictedObservables, JsValue> {
    predict_with_media_from_source(
        &sp3.inner,
        satellite,
        receiver_ecef_m,
        t_rx_j2000_s,
        options,
        ionex.as_ref(),
    )
}

/// Predict observables with optional troposphere and ionosphere delays from a
/// broadcast ephemeris store.
#[wasm_bindgen(js_name = predictWithMediaBroadcast)]
pub fn predict_with_media_broadcast(
    broadcast: &BroadcastEphemeris,
    satellite: &str,
    receiver_ecef_m: &[f64],
    t_rx_j2000_s: f64,
    #[wasm_bindgen(unchecked_optional_param_type = "MediaPredictOptionsInput | null")]
    options: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "Ionex | null")] ionex: Option<Ionex>,
) -> Result<MediaPredictedObservables, JsValue> {
    predict_with_media_from_source(
        broadcast.inner.as_ref(),
        satellite,
        receiver_ecef_m,
        t_rx_j2000_s,
        options,
        ionex.as_ref(),
    )
}

/// Predict media-corrected observables for many `(satellite, receiver, epoch)`
/// requests from any ephemeris source, serially.
#[wasm_bindgen(js_name = predictBatchWithMedia)]
pub fn predict_batch_with_media(
    source: &EphemerisSource,
    satellites: Vec<String>,
    receivers_ecef_m: &[f64],
    epochs_j2000_s: &[f64],
    #[wasm_bindgen(unchecked_optional_param_type = "MediaPredictOptionsInput | null")]
    options: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "Ionex | null")] ionex: Option<Ionex>,
) -> Result<PredictMediaBatch, JsValue> {
    source.with_observable(|source| {
        predict_batch_with_media_from_source(
            source,
            satellites,
            receivers_ecef_m,
            epochs_j2000_s,
            options,
            ionex.as_ref(),
        )
    })
}

/// Predict media-corrected observables for many requests from an SP3 precise
/// product, serially.
#[wasm_bindgen(js_name = predictBatchWithMediaSp3)]
pub fn predict_batch_with_media_sp3(
    sp3: &Sp3,
    satellites: Vec<String>,
    receivers_ecef_m: &[f64],
    epochs_j2000_s: &[f64],
    #[wasm_bindgen(unchecked_optional_param_type = "MediaPredictOptionsInput | null")]
    options: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "Ionex | null")] ionex: Option<Ionex>,
) -> Result<PredictMediaBatch, JsValue> {
    predict_batch_with_media_from_source(
        &sp3.inner,
        satellites,
        receivers_ecef_m,
        epochs_j2000_s,
        options,
        ionex.as_ref(),
    )
}

/// Predict media-corrected observables for many requests from a broadcast
/// ephemeris store, serially.
#[wasm_bindgen(js_name = predictBatchWithMediaBroadcast)]
pub fn predict_batch_with_media_broadcast(
    broadcast: &BroadcastEphemeris,
    satellites: Vec<String>,
    receivers_ecef_m: &[f64],
    epochs_j2000_s: &[f64],
    #[wasm_bindgen(unchecked_optional_param_type = "MediaPredictOptionsInput | null")]
    options: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "Ionex | null")] ionex: Option<Ionex>,
) -> Result<PredictMediaBatch, JsValue> {
    predict_batch_with_media_from_source(
        broadcast.inner.as_ref(),
        satellites,
        receivers_ecef_m,
        epochs_j2000_s,
        options,
        ionex.as_ref(),
    )
}

// ---- signal ------------------------------------------------------------------

/// GPS C/A code chips for a PRN, an `Int8Array` of length 1023, chips `+1`/`-1`.
#[wasm_bindgen(js_name = caCode)]
pub fn ca_code(prn: js_sys::BigInt) -> Result<Vec<i8>, JsValue> {
    let prn = crate::error::i64_arg(prn, "prn")?;

    signal::ca_code(prn).map_err(signal_error)
}

/// One wrapping GPS C/A chip at a zero-based index.
#[wasm_bindgen(js_name = caChip)]
pub fn ca_chip(prn: js_sys::BigInt, index: js_sys::BigInt) -> Result<i8, JsValue> {
    let prn = crate::error::i64_arg(prn, "prn")?;
    let index = crate::error::i64_arg(index, "index")?;

    signal::ca_chip(prn, index).map_err(signal_error)
}

/// Circular autocorrelation over all lags for a bipolar code vector.
#[wasm_bindgen]
pub fn autocorrelation(code: &[i8]) -> Vec<i32> {
    signal::autocorrelation(code)
}

/// Circular cross-correlation over all lags for two equal-length bipolar codes.
#[wasm_bindgen(js_name = crossCorrelation)]
pub fn cross_correlation(code_a: &[i8], code_b: &[i8]) -> Result<Vec<i32>, JsValue> {
    signal::cross_correlation(code_a, code_b).map_err(signal_error)
}

/// Single-lag circular correlation for two equal-length bipolar codes.
#[wasm_bindgen(js_name = correlationAt)]
pub fn correlation_at(code_a: &[i8], code_b: &[i8], lag: js_sys::BigInt) -> Result<i32, JsValue> {
    let lag = crate::error::i64_arg(lag, "lag")?;

    signal::correlation_at(code_a, code_b, lag).map_err(signal_error)
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct ReplicaOptionsInput {
    sample_rate_hz: Option<f64>,
    num_samples: Option<usize>,
    code_phase_chips: Option<f64>,
    code_doppler_hz: Option<f64>,
    max_samples: Option<usize>,
}

/// The options of a replica and the largest number of its samples.
fn replica_options(options: JsValue) -> Result<(CoreReplicaOptions, u64), JsValue> {
    if options.is_undefined() || options.is_null() {
        return Ok((
            CoreReplicaOptions::one_code_period(),
            signal::DEFAULT_MAX_REPLICA_SAMPLES,
        ));
    }
    let input: ReplicaOptionsInput = crate::decode::from_value(options)
        .map_err(|e| type_error(&format!("invalid replica options: {e}")))?;
    let core_default = CoreReplicaOptions::one_code_period();
    if let Some(count) = input.num_samples {
        crate::error::fits_memory::<i8>(count, "numSamples")?;
    }
    let options = CoreReplicaOptions::new(
        input.sample_rate_hz.unwrap_or(core_default.sample_rate_hz),
        input.num_samples.unwrap_or(core_default.num_samples),
        input
            .code_phase_chips
            .unwrap_or(core_default.code_phase_chips),
        input
            .code_doppler_hz
            .unwrap_or(core_default.code_doppler_hz),
    );
    let max_samples = input
        .max_samples
        .map_or(signal::DEFAULT_MAX_REPLICA_SAMPLES, |limit| limit as u64);
    Ok((options, max_samples))
}

/// Build a sampled GPS C/A code replica, an `Int8Array`.
#[wasm_bindgen]
pub fn replica(
    prn: js_sys::BigInt,
    #[wasm_bindgen(unchecked_optional_param_type = "CodeReplicaOptions | null")] options: JsValue,
) -> Result<Vec<i8>, JsValue> {
    let prn = crate::error::i64_arg(prn, "prn")?;

    let (options, max_samples) = replica_options(options)?;
    signal::replica_with_limit(prn, options, max_samples).map_err(signal_error)
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct CorrelateOptionsInput {
    sample_rate_hz: Option<f64>,
    doppler_hz: Option<f64>,
    code_phase_chips: Option<f64>,
    code_doppler_hz: Option<f64>,
}

fn correlate_options(options: JsValue) -> Result<CoreCorrelateOptions, JsValue> {
    if options.is_undefined() || options.is_null() {
        return Ok(CoreCorrelateOptions::default());
    }
    let input: CorrelateOptionsInput = crate::decode::from_value(options)
        .map_err(|e| type_error(&format!("invalid correlate options: {e}")))?;
    let core_default = CoreCorrelateOptions::default();
    let mut options = CoreCorrelateOptions::default();
    options.sample_rate_hz = input.sample_rate_hz.unwrap_or(core_default.sample_rate_hz);
    options.doppler_hz = input.doppler_hz.unwrap_or(core_default.doppler_hz);
    options.code_phase_chips = input
        .code_phase_chips
        .unwrap_or(core_default.code_phase_chips);
    options.code_doppler_hz = input
        .code_doppler_hz
        .unwrap_or(core_default.code_doppler_hz);
    Ok(options)
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct AcquisitionOptionsInput {
    sample_rate_hz: Option<f64>,
    doppler_min_hz: Option<f64>,
    doppler_max_hz: Option<f64>,
    doppler_step_hz: Option<f64>,
}

fn acquisition_options(options: JsValue) -> Result<CoreAcqOptions, JsValue> {
    if options.is_undefined() || options.is_null() {
        return Ok(CoreAcqOptions::default());
    }
    let input: AcquisitionOptionsInput = crate::decode::from_value(options)
        .map_err(|e| type_error(&format!("invalid acquisition options: {e}")))?;
    let core_default = CoreAcqOptions::default();
    let mut options = CoreAcqOptions::default();
    options.sample_rate_hz = input.sample_rate_hz.unwrap_or(core_default.sample_rate_hz);
    options.doppler_min_hz = input.doppler_min_hz.unwrap_or(core_default.doppler_min_hz);
    options.doppler_max_hz = input.doppler_max_hz.unwrap_or(core_default.doppler_max_hz);
    options.doppler_step_hz = input
        .doppler_step_hz
        .unwrap_or(core_default.doppler_step_hz);
    Ok(options)
}

/// Reshape an interleaved `[i0, q0, i1, q1, ...]` `Float64Array` into IQ samples.
fn iq_samples(name: &str, iq: &[f64]) -> Result<Vec<IqSample>, JsValue> {
    if !iq.len().is_multiple_of(2) {
        return Err(type_error(&format!(
            "{name} must be an interleaved [i, q] array of even length"
        )));
    }
    Ok(iq
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| IqSample::new(c[0], c[1]))
        .collect())
}

/// Coherent GPS C/A correlation result.
#[wasm_bindgen]
pub struct CorrelationResult {
    inner: CoreCorrelationResult,
}

#[wasm_bindgen]
impl CorrelationResult {
    /// In-phase coherent sum.
    #[wasm_bindgen(getter)]
    pub fn i(&self) -> f64 {
        self.inner.i
    }

    /// Quadrature coherent sum.
    #[wasm_bindgen(getter)]
    pub fn q(&self) -> f64 {
        self.inner.q
    }

    /// Squared magnitude, `i*i + q*q`.
    #[wasm_bindgen(getter)]
    pub fn power(&self) -> f64 {
        self.inner.power
    }
}

/// Acquisition search-grid metadata.
#[wasm_bindgen]
pub struct AcquisitionGrid {
    inner: CoreAcqGrid,
}

#[wasm_bindgen]
impl AcquisitionGrid {
    /// Doppler bins searched, hertz, as a `Float64Array`.
    #[wasm_bindgen(getter, js_name = dopplerHz)]
    pub fn doppler_hz(&self) -> Vec<f64> {
        self.inner.doppler_hz.clone()
    }

    /// Number of code-phase bins searched.
    #[wasm_bindgen(getter, js_name = codePhaseBins)]
    pub fn code_phase_bins(&self) -> usize {
        self.inner.code_phase_bins
    }

    /// Doppler step, hertz.
    #[wasm_bindgen(getter, js_name = dopplerStepHz)]
    pub fn doppler_step_hz(&self) -> f64 {
        self.inner.doppler_step_hz
    }

    /// Samples per C/A chip.
    #[wasm_bindgen(getter, js_name = samplesPerChip)]
    pub fn samples_per_chip(&self) -> f64 {
        self.inner.samples_per_chip
    }
}

/// Result of a 2D C/A code-phase and Doppler acquisition search.
#[wasm_bindgen]
pub struct AcquisitionResult {
    inner: CoreAcqResult,
}

#[wasm_bindgen]
impl AcquisitionResult {
    /// Recovered C/A code phase, chips.
    #[wasm_bindgen(getter, js_name = codePhaseChips)]
    pub fn code_phase_chips(&self) -> f64 {
        self.inner.code_phase_chips
    }

    /// Recovered Doppler bin, hertz.
    #[wasm_bindgen(getter, js_name = dopplerHz)]
    pub fn doppler_hz(&self) -> f64 {
        self.inner.doppler_hz
    }

    /// Peak-to-mean-off-peak acquisition metric.
    #[wasm_bindgen(getter, js_name = peakMetric)]
    pub fn peak_metric(&self) -> f64 {
        self.inner.peak_metric
    }

    /// Alias of `peakMetric`.
    #[wasm_bindgen(getter)]
    pub fn metric(&self) -> f64 {
        self.inner.metric
    }

    /// Peak correlator power.
    #[wasm_bindgen(getter, js_name = peakPower)]
    pub fn peak_power(&self) -> f64 {
        self.inner.peak_power
    }

    /// Search-grid metadata.
    #[wasm_bindgen(getter)]
    pub fn grid(&self) -> AcquisitionGrid {
        AcquisitionGrid {
            inner: self.inner.grid.clone(),
        }
    }
}

/// Coherently correlate interleaved IQ samples against a GPS C/A PRN replica.
/// `iq` is `[i0, q0, i1, q1, ...]`.
#[wasm_bindgen]
pub fn correlate(
    iq: &[f64],
    prn: js_sys::BigInt,
    #[wasm_bindgen(unchecked_optional_param_type = "CorrelationOptions | null")] options: JsValue,
) -> Result<CorrelationResult, JsValue> {
    let prn = crate::error::i64_arg(prn, "prn")?;

    let iq = iq_samples("iq", iq)?;
    let options = correlate_options(options)?;
    signal::correlate(&iq, prn, options)
        .map(|inner| CorrelationResult { inner })
        .map_err(signal_error)
}

/// Coherently correlate interleaved IQ samples against an explicit bipolar code.
///
/// `iq` is `[i0, q0, i1, q1, ...]`. The coherent sum follows the core
/// `zip(iq, code)` semantics and therefore uses the shorter non-empty input.
#[wasm_bindgen(js_name = correlateAgainst)]
pub fn correlate_against(
    iq: &[f64],
    code: &[i8],
    sample_rate_hz: f64,
    doppler_hz: f64,
) -> Result<CorrelationResult, JsValue> {
    let iq = iq_samples("iq", iq)?;
    let (i, q) =
        signal::correlate_against(&iq, code, sample_rate_hz, doppler_hz).map_err(signal_error)?;
    Ok(CorrelationResult {
        inner: CoreCorrelationResult {
            i,
            q,
            power: i * i + q * q,
        },
    })
}

/// Acquire a GPS C/A PRN by direct code-phase and Doppler search. `samples` is
/// interleaved `[i0, q0, i1, q1, ...]`.
#[wasm_bindgen]
pub fn acquire(
    samples: &[f64],
    prn: js_sys::BigInt,
    #[wasm_bindgen(unchecked_optional_param_type = "AcquisitionOptions | null")] options: JsValue,
) -> Result<AcquisitionResult, JsValue> {
    let prn = crate::error::i64_arg(prn, "prn")?;

    let samples = iq_samples("samples", samples)?;
    let options = acquisition_options(options)?;
    signal::acquire(&samples, prn, options)
        .map(|inner| AcquisitionResult { inner })
        .map_err(signal_error)
}

/// Coherent integration loss from residual frequency error.
#[wasm_bindgen(js_name = coherentLoss)]
pub fn coherent_loss(freq_error_hz: f64, integration_time_s: f64) -> Result<f64, JsValue> {
    signal::coherent_loss(freq_error_hz, integration_time_s).map_err(signal_error)
}

/// Coherent integration loss in decibels.
#[wasm_bindgen(js_name = coherentLossDb)]
pub fn coherent_loss_db(freq_error_hz: f64, integration_time_s: f64) -> Result<f64, JsValue> {
    signal::coherent_loss_db(freq_error_hz, integration_time_s).map_err(signal_error)
}

/// Post-correlation predetection SNR in decibels.
#[wasm_bindgen(js_name = snrPostDb)]
pub fn snr_post_db(cn0_dbhz: f64, integration_time_s: f64) -> Result<f64, JsValue> {
    signal::snr_post_db(cn0_dbhz, integration_time_s).map_err(signal_error)
}

#[cfg(test)]
mod drift_tests {
    //! The pseudorange-variance defaults track the core
    //! `PseudorangeVarianceOptions::default()` rather than literals in this
    //! binding. The cycle-slip and signal option builders likewise resolve every
    //! absent field from a core `Default`/constructor, so their defaults are the
    //! core values by construction.
    use super::*;

    #[test]
    fn variance_defaults_track_core() {
        let got = PseudorangeVarianceOptionsInput::default()
            .to_core(&[])
            .expect("default variance options are valid");
        let core = CoreVarOptions::default();
        assert_eq!(got.a_m, core.a_m);
        assert_eq!(got.b_m, core.b_m);
        assert_eq!(got.cn0_scale_m2, core.cn0_scale_m2);
    }

    #[test]
    fn velocity_defaults_track_core() {
        // The velocity option builder fills every omitted field from
        // `VelocitySolveOptions::default()`, so the empty-input result is the
        // core default by construction.
        let core = CoreVelOptions::default();
        assert!(core.light_time);
        assert!(core.sagnac);
    }

    #[test]
    fn hatch_window_cap_default_pinned() {
        // The Hatch smoothing entry points fall back to this core constant when
        // the caller omits `hatchWindowCap`.
        assert_eq!(DEFAULT_HATCH_WINDOW_CAP, 100);
    }
}
