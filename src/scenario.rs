//! Deterministic GNSS scenario simulator binding.
//!
//! The scenario schema is owned by `sidereon_core::scenario`; this module only
//! accepts JS values or JSON text, calls the core simulator, and returns arrays
//! plus the term ledger.

use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

use sidereon_core::scenario::{
    ionex_content_fingerprint as core_ionex_content_fingerprint,
    scenario_source_transcript_fingerprint_with_limit, simulate_scenario_with_media_and_limit,
    simulate_scenario_with_source_media_and_limit, DeclaredIonexSource, DeclaredScenarioSource,
    Scenario, ScenarioExternalProduct, ScenarioMediaSources, SyntheticObservableArrays,
    SyntheticObservationSet, SyntheticReceiverTruth, SyntheticTermArrays,
    DEFAULT_MAX_SCENARIO_EPOCHS, DEFAULT_SCENARIO_SEED, SCENARIO_ENGINE_VERSION,
    SCENARIO_SCHEMA_VERSION,
};

use crate::domain_error::scenario_error;
use crate::ephemeris_source::{sized, EphemerisSource};
use crate::error::{engine_error, index_arg, type_error};
use crate::ionex::Ionex;
use crate::rinex_obs::{rinex_obs_write_error, RinexObs};

#[wasm_bindgen(typescript_custom_section)]
const SCENARIO_TYPES: &str = r#"
export type ScenarioSystem = "Gps" | "Glonass" | "Galileo" | "BeiDou" | "Qzss" | "Navic" | "Sbas";

export interface ScenarioSatelliteId {
  system: ScenarioSystem;
  prn: number;
}

export interface ScenarioGeodeticPosition {
  lat_rad: number;
  lon_rad: number;
  height_m: number;
}

export interface ScenarioExternalProduct {
  kind: "sp3" | "broadcast" | "tle" | "ionex";
  product_id: string;
  content_digest: string;
}

export interface ScenarioClockModel {
  enabled: boolean;
  bias_s: number;
  drift_s_s: number;
  /** `[h_-2, h_-1, h_0, h_1, h_2]`. */
  power_law_coefficients: [number, number, number, number, number];
}

/** A scenario of schema version 1, with the property names of its JSON form. */
export interface Scenario {
  schema_version: number;
  seed: number | bigint;
  epochs: { start_j2000_s: number; count: number; cadence_s: number };
  receiver:
    | { kind: "static_geodetic"; position: ScenarioGeodeticPosition }
    | {
        kind: "kinematic_waypoints";
        waypoints: ReadonlyArray<{
          offset_s: number;
          position: ScenarioGeodeticPosition;
          velocity_ecef_m_s?: Vec3 | null;
        }>;
      };
  constellation:
    | {
        kind: "external_products";
        source: ScenarioExternalProduct;
        satellites: readonly ScenarioSatelliteId[];
      }
    | {
        kind: "synthetic_keplerian";
        satellites: ReadonlyArray<{
          satellite_id: ScenarioSatelliteId;
          semi_major_axis_m: number;
          eccentricity: number;
          inclination_rad: number;
          raan_rad: number;
          arg_perigee_rad: number;
          mean_anomaly_rad: number;
          epoch_j2000_s: number;
          clock_bias_s: number;
          clock_drift_s_s: number;
        }>;
      };
  signals: ReadonlyArray<{
    system: ScenarioSystem;
    code_observable: string;
    phase_observable: string;
    doppler_observable: string;
    carrier_hz: number;
    carrier_phase_bias_cycles: number;
  }>;
  error_budget: {
    receiver_clock: ScenarioClockModel;
    satellite_clock: ScenarioClockModel;
    ionosphere:
      | { kind: "off" }
      /**
       * One set for the satellites of every system. A solve of the observations over a
       * broadcast product with a BeiDou set of its own takes that set for BeiDou, unless
       * the request states this one as beidouKlobuchar too.
       */
      | { kind: "klobuchar"; alpha: Vec4; beta: Vec4 }
      | { kind: "supplied_ionex"; source: ScenarioExternalProduct };
    troposphere:
      | { kind: "off" }
      | {
          kind: "saastamoinen_niell";
          pressure_hpa: number;
          temperature_k: number;
          relative_humidity: number;
        };
    thermal_noise: {
      enabled: boolean;
      pseudorange_sigma_m: number;
      carrier_phase_sigma_m: number;
      doppler_sigma_hz: number;
    };
    multipath: {
      enabled: boolean;
      amplitude_m: number;
      reflector_height_m: number;
      phase_rad: number;
    };
    elevation_mask_deg: number;
  };
}

/** Options of a scenario simulation. */
export interface ScenarioOptions {
  /** A scenario with more epochs is refused. */
  maxEpochs?: number | null;
}

/** The arrays of one simulation. The arrays of `observations` and of `truthTerms` have one entry for each observation. */
export interface ScenarioObservationSet {
  schemaVersion: number;
  engineVersion: string;
  seedHex: string;
  receiverTruth: Array<{
    tRxJ2000S: number;
    positionEcefM: [number, number, number];
    velocityEcefMS: [number, number, number];
    clockM: number;
    clockRateMS: number;
  }>;
  observations: {
    epochOffsets: number[];
    epochIndex: number[];
    satelliteId: string[];
    codeObservable: string[];
    phaseObservable: string[];
    dopplerObservable: string[];
    carrierHz: number[];
    pseudorangeM: number[];
    carrierPhaseCycles: number[];
    dopplerHz: number[];
  };
  truthTerms: {
    geometricRangeM: number[];
    satelliteClockM: number[];
    receiverClockM: number[];
    satelliteClockErrorM: number[];
    ionosphereM: number[];
    troposphereM: number[];
    thermalNoiseM: number[];
    multipathM: number[];
    quantizationM: number[];
    carrierPhaseGeometricCycles: number[];
    carrierPhaseReceiverClockCycles: number[];
    carrierPhaseSatelliteClockCycles: number[];
    carrierPhaseSatelliteClockErrorCycles: number[];
    carrierPhaseIonosphereCycles: number[];
    carrierPhaseTroposphereCycles: number[];
    carrierPhaseThermalNoiseCycles: number[];
    carrierPhaseBiasCycles: number[];
    carrierPhaseQuantizationCycles: number[];
    dopplerSatelliteMotionHz: number[];
    dopplerReceiverMotionHz: number[];
    dopplerSatelliteClockHz: number[];
    dopplerReceiverClockHz: number[];
    dopplerSatelliteClockErrorHz: number[];
    dopplerThermalNoiseHz: number[];
    dopplerQuantizationHz: number[];
  };
  observationCount: number;
  /**
   * The fingerprint of the result. engineVersion is part of it, so equal
   * observations of two engine versions have different fingerprints.
   */
  determinismFingerprintHex: string;
}
"#;

fn to_js<T: Serialize>(value: &T) -> Result<JsValue, JsValue> {
    value
        .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
        .map_err(|e| engine_error(format!("failed to serialize scenario result: {e}")))
}

fn parse_scenario_value(value: JsValue) -> Result<Scenario, JsValue> {
    if let Some(text) = value.as_string() {
        return parse_scenario_json_value(&text);
    }
    // A scenario is a data record of the engine; see `crate::decode`.
    serde_wasm_bindgen::from_value(value)
        .map_err(|e| type_error(&format!("invalid scenario schema: {e}")))
}

fn parse_scenario_json_value(text: &str) -> Result<Scenario, JsValue> {
    serde_json::from_str(text).map_err(|e| type_error(&format!("invalid scenario JSON: {e}")))
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct ScenarioOptions {
    max_epochs: Option<usize>,
}

/// The largest number of epochs, once the memory holds the epochs of the scenario.
fn epoch_limit(scenario: &Scenario, options: JsValue) -> Result<u64, JsValue> {
    let options: ScenarioOptions = if options.is_undefined() || options.is_null() {
        ScenarioOptions::default()
    } else {
        crate::decode::from_value(options)
            .map_err(|e| type_error(&format!("invalid scenario options: {e}")))?
    };
    crate::error::fits_memory::<[f64; 8]>(scenario.epochs.count, "epochs.count")?;
    Ok(options
        .max_epochs
        .map_or(DEFAULT_MAX_SCENARIO_EPOCHS, |limit| limit as u64))
}

fn simulate(scenario: &Scenario, options: JsValue) -> Result<SyntheticObservationSet, JsValue> {
    simulate_with_media(scenario, &ScenarioMediaSources::default(), options)
}

fn simulate_with_media(
    scenario: &Scenario,
    media: &ScenarioMediaSources<'_>,
    options: JsValue,
) -> Result<SyntheticObservationSet, JsValue> {
    let max_epochs = epoch_limit(scenario, options)?;
    simulate_scenario_with_media_and_limit(scenario, media, max_epochs).map_err(scenario_error)
}

fn simulate_value(value: JsValue, options: JsValue) -> Result<ScenarioObservationSetJs, JsValue> {
    simulate(&parse_scenario_value(value)?, options).map(ScenarioObservationSetJs::from)
}

fn simulate_json_value(text: &str, options: JsValue) -> Result<ScenarioObservationSetJs, JsValue> {
    simulate(&parse_scenario_json_value(text)?, options).map(ScenarioObservationSetJs::from)
}

/// What a scenario declares of a product.
fn parse_identity(value: JsValue, name: &str) -> Result<ScenarioExternalProduct, JsValue> {
    // It is a part of the scenario, a data record of the engine; see `crate::decode`.
    serde_wasm_bindgen::from_value(value).map_err(|e| type_error(&format!("invalid {name}: {e}")))
}

/// The IONEX product of a caller with what the scenario declares of it.
fn declared_ionex(
    ionex: Option<Ionex>,
    identity: JsValue,
) -> Result<Option<(Ionex, ScenarioExternalProduct)>, JsValue> {
    let stated = !identity.is_undefined() && !identity.is_null();
    match (ionex, stated) {
        (None, false) => Ok(None),
        (Some(ionex), true) => Ok(Some((ionex, parse_identity(identity, "ionexIdentity")?))),
        (Some(_), false) => Err(type_error("ionexIdentity is required with ionex")),
        (None, true) => Err(type_error("ionexIdentity has no effect without ionex")),
    }
}

fn media(ionex: &Option<(Ionex, ScenarioExternalProduct)>) -> ScenarioMediaSources<'_> {
    ScenarioMediaSources {
        ionex: ionex
            .as_ref()
            .map(|(ionex, identity)| DeclaredIonexSource::new(&ionex.inner, identity)),
    }
}

fn deterministic_bytes(set: &ScenarioObservationSetJs) -> Result<Vec<u8>, JsValue> {
    serde_json::to_vec(set)
        .map_err(|e| engine_error(format!("failed to encode scenario bytes: {e}")))
}

fn hex_u64(value: u64) -> String {
    format!("0x{value:016x}")
}

/// Core scenario schema version accepted by the binding.
#[wasm_bindgen(js_name = scenarioSchemaVersion)]
pub fn scenario_schema_version() -> u32 {
    SCENARIO_SCHEMA_VERSION
}

/// Core scenario engine version string used in deterministic outputs.
#[wasm_bindgen(js_name = scenarioEngineVersion)]
pub fn scenario_engine_version() -> String {
    SCENARIO_ENGINE_VERSION.to_string()
}

/// Default scenario seed as a hexadecimal string.
#[wasm_bindgen(js_name = defaultScenarioSeedHex)]
pub fn default_scenario_seed_hex() -> String {
    hex_u64(DEFAULT_SCENARIO_SEED)
}

/// Simulate a scenario from a JS object or JSON string and return JS arrays.
#[wasm_bindgen(js_name = simulateScenario, unchecked_return_type = "ScenarioObservationSet")]
pub fn simulate_scenario(
    #[wasm_bindgen(unchecked_param_type = "Scenario | string")] value: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "ScenarioOptions | null")] options: JsValue,
) -> Result<JsValue, JsValue> {
    to_js(&simulate_value(value, options)?)
}

/// Simulate a scenario from JSON text and return JS arrays.
#[wasm_bindgen(js_name = simulateScenarioJson, unchecked_return_type = "ScenarioObservationSet")]
pub fn simulate_scenario_json(
    text: &str,
    #[wasm_bindgen(unchecked_optional_param_type = "ScenarioOptions | null")] options: JsValue,
) -> Result<JsValue, JsValue> {
    to_js(&simulate_json_value(text, options)?)
}

/// Simulate a scenario from a JS object or JSON string and return deterministic JSON bytes.
#[wasm_bindgen(js_name = simulateScenarioBytes)]
pub fn simulate_scenario_bytes(
    #[wasm_bindgen(unchecked_param_type = "Scenario | string")] value: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "ScenarioOptions | null")] options: JsValue,
) -> Result<Vec<u8>, JsValue> {
    deterministic_bytes(&simulate_value(value, options)?)
}

/// A simulated scenario held on the engine side, for the exports that work on
/// the whole observation set: the RINEX observation product and text, and the
/// SPP observations of one epoch. Built by [`simulateScenarioSet`].
#[wasm_bindgen]
pub struct ScenarioSimulation {
    inner: SyntheticObservationSet,
}

#[wasm_bindgen]
impl ScenarioSimulation {
    /// The arrays and term ledger `simulateScenario` returns for the same
    /// scenario.
    #[wasm_bindgen(getter, unchecked_return_type = "ScenarioObservationSet")]
    pub fn arrays(&self) -> Result<JsValue, JsValue> {
        to_js(&ScenarioObservationSetJs::from(self.inner.clone()))
    }

    /// The determinism fingerprint of the observation set, as a hexadecimal
    /// string (`"0x..."`). The engine version is part of it, so equal observations of
    /// two engine versions have different fingerprints.
    #[wasm_bindgen(getter, js_name = determinismFingerprintHex)]
    pub fn determinism_fingerprint_hex(&self) -> String {
        hex_u64(self.inner.determinism_fingerprint())
    }

    /// The synthetic observations as a RINEX observation product.
    #[wasm_bindgen(js_name = toRinexObservationFile)]
    pub fn to_rinex_observation_file(&self) -> RinexObs {
        RinexObs {
            inner: self.inner.to_rinex_observation_file(),
        }
    }

    /// The synthetic observations as RINEX OBS text. Throws a
    /// `RinexObsWriteError` when the product would not read back as itself,
    /// for example a value its column cannot hold exactly.
    #[wasm_bindgen(js_name = toRinexString)]
    pub fn to_rinex_string(&self) -> Result<String, JsValue> {
        self.inner.to_rinex_string().map_err(rinex_obs_write_error)
    }

    /// The SPP observations of epoch `epochIndex`, each `{ satelliteId,
    /// pseudorangeM }`, in the order the set holds them. An index past the
    /// last epoch gives an empty array. Negative, fractional, non-finite, and
    /// out-of-range indices throw a `RangeError` rather than being wrapped.
    #[wasm_bindgen(js_name = sppObservationsForEpoch, unchecked_return_type = "Array<{ satelliteId: string; pseudorangeM: number }>")]
    pub fn spp_observations_for_epoch(&self, epoch_index: f64) -> Result<JsValue, JsValue> {
        let epoch_index = index_arg(epoch_index, "epochIndex")?;
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct SppObservationJs {
            satellite_id: String,
            pseudorange_m: f64,
        }
        let rows: Vec<SppObservationJs> = self
            .inner
            .spp_observations_for_epoch(epoch_index)
            .into_iter()
            .map(|obs| SppObservationJs {
                satellite_id: obs.satellite_id.to_string(),
                pseudorange_m: obs.pseudorange_m,
            })
            .collect();
        to_js(&rows)
    }
}

/// Simulate a scenario from a JS object or JSON string and keep the
/// observation set, for its RINEX and SPP exports.
#[wasm_bindgen(js_name = simulateScenarioSet)]
pub fn simulate_scenario_set(
    #[wasm_bindgen(unchecked_param_type = "Scenario | string")] value: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "ScenarioOptions | null")] options: JsValue,
) -> Result<ScenarioSimulation, JsValue> {
    let inner = simulate(&parse_scenario_value(value)?, options)?;
    Ok(ScenarioSimulation { inner })
}

/// Simulate a scenario whose ionosphere is an IONEX product (`supplied_ionex`).
/// `ionexIdentity` is what the scenario declares of the product, with
/// `ionexContentFingerprint(ionex)` as its `content_digest`.
#[wasm_bindgen(js_name = simulateScenarioWithIonex)]
pub fn simulate_scenario_with_ionex(
    #[wasm_bindgen(unchecked_param_type = "Scenario | string")] value: JsValue,
    ionex: &Ionex,
    #[wasm_bindgen(unchecked_param_type = "ScenarioExternalProduct")] ionex_identity: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "ScenarioOptions | null")] options: JsValue,
) -> Result<ScenarioSimulation, JsValue> {
    let scenario = parse_scenario_value(value)?;
    let identity = parse_identity(ionex_identity, "ionexIdentity")?;
    let media = ScenarioMediaSources {
        ionex: Some(DeclaredIonexSource::new(&ionex.inner, &identity)),
    };
    let inner = simulate_with_media(&scenario, &media, options)?;
    Ok(ScenarioSimulation { inner })
}

/// Simulate a scenario of `external_products` over an ephemeris source.
///
/// `sourceIdentity` is what the scenario declares of the source, with the result of
/// `scenarioSourceTranscriptFingerprint` as its `content_digest`. The call throws a
/// `ScenarioError` where the states that the source gives have another digest. `ionex` and
/// `ionexIdentity` are for a scenario with a `supplied_ionex` ionosphere.
#[wasm_bindgen(js_name = simulateScenarioWithSource)]
pub fn simulate_scenario_with_source(
    #[wasm_bindgen(unchecked_param_type = "Scenario | string")] value: JsValue,
    source: &EphemerisSource,
    #[wasm_bindgen(unchecked_param_type = "ScenarioExternalProduct")] source_identity: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "ScenarioOptions | null")] options: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "Ionex | null")] ionex: Option<Ionex>,
    #[wasm_bindgen(unchecked_optional_param_type = "ScenarioExternalProduct | null")]
    ionex_identity: JsValue,
) -> Result<ScenarioSimulation, JsValue> {
    let scenario = parse_scenario_value(value)?;
    let identity = parse_identity(source_identity, "sourceIdentity")?;
    let ionex = declared_ionex(ionex, ionex_identity)?;
    let max_epochs = epoch_limit(&scenario, options)?;
    source.with(|source| {
        let source = sized(source);
        let declared = DeclaredScenarioSource::new(&source, identity);
        simulate_scenario_with_source_media_and_limit(
            &scenario,
            &declared,
            &media(&ionex),
            max_epochs,
        )
        .map(|inner| ScenarioSimulation { inner })
        .map_err(scenario_error)
    })
}

/// The digest of the states that a scenario takes from an ephemeris source, for the
/// `content_digest` that the scenario declares of it. The parameters are those of
/// `simulateScenarioWithSource`; the digests of the source in `value` and in
/// `sourceIdentity` are not read.
#[wasm_bindgen(js_name = scenarioSourceTranscriptFingerprint)]
pub fn scenario_source_transcript_fingerprint(
    #[wasm_bindgen(unchecked_param_type = "Scenario | string")] value: JsValue,
    source: &EphemerisSource,
    #[wasm_bindgen(unchecked_param_type = "ScenarioExternalProduct")] source_identity: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "ScenarioOptions | null")] options: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "Ionex | null")] ionex: Option<Ionex>,
    #[wasm_bindgen(unchecked_optional_param_type = "ScenarioExternalProduct | null")]
    ionex_identity: JsValue,
) -> Result<String, JsValue> {
    let scenario = parse_scenario_value(value)?;
    let identity = parse_identity(source_identity, "sourceIdentity")?;
    let ionex = declared_ionex(ionex, ionex_identity)?;
    let max_epochs = epoch_limit(&scenario, options)?;
    source.with(|source| {
        let source = sized(source);
        let declared = DeclaredScenarioSource::new(&source, identity);
        scenario_source_transcript_fingerprint_with_limit(
            &scenario,
            &declared,
            &media(&ionex),
            max_epochs,
        )
        .map_err(scenario_error)
    })
}

/// The digest of an IONEX product, for the `content_digest` that a scenario declares of it.
#[wasm_bindgen(js_name = ionexContentFingerprint)]
pub fn ionex_content_fingerprint(ionex: &Ionex) -> Result<String, JsValue> {
    core_ionex_content_fingerprint(&ionex.inner).map_err(scenario_error)
}

/// Simulate a scenario from JSON text and return deterministic JSON bytes.
#[wasm_bindgen(js_name = simulateScenarioJsonBytes)]
pub fn simulate_scenario_json_bytes(
    text: &str,
    #[wasm_bindgen(unchecked_optional_param_type = "ScenarioOptions | null")] options: JsValue,
) -> Result<Vec<u8>, JsValue> {
    deterministic_bytes(&simulate_json_value(text, options)?)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ScenarioObservationSetJs {
    schema_version: u32,
    engine_version: String,
    seed_hex: String,
    receiver_truth: Vec<SyntheticReceiverTruthJs>,
    observations: SyntheticObservableArraysJs,
    truth_terms: SyntheticTermArraysJs,
    observation_count: usize,
    determinism_fingerprint_hex: String,
}

impl From<SyntheticObservationSet> for ScenarioObservationSetJs {
    fn from(value: SyntheticObservationSet) -> Self {
        let observation_count = value.observation_count();
        let determinism_fingerprint_hex = hex_u64(value.determinism_fingerprint());
        Self {
            schema_version: value.schema_version,
            engine_version: value.engine_version,
            seed_hex: hex_u64(value.seed),
            receiver_truth: value
                .receiver_truth
                .into_iter()
                .map(SyntheticReceiverTruthJs::from)
                .collect(),
            observations: SyntheticObservableArraysJs::from(value.observations),
            truth_terms: SyntheticTermArraysJs::from(value.truth_terms),
            observation_count,
            determinism_fingerprint_hex,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SyntheticReceiverTruthJs {
    t_rx_j2000_s: f64,
    position_ecef_m: [f64; 3],
    velocity_ecef_m_s: [f64; 3],
    clock_m: f64,
    clock_rate_m_s: f64,
}

impl From<SyntheticReceiverTruth> for SyntheticReceiverTruthJs {
    fn from(value: SyntheticReceiverTruth) -> Self {
        Self {
            t_rx_j2000_s: value.t_rx_j2000_s,
            position_ecef_m: value.position_ecef_m,
            velocity_ecef_m_s: value.velocity_ecef_m_s,
            clock_m: value.clock_m,
            clock_rate_m_s: value.clock_rate_m_s,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SyntheticObservableArraysJs {
    epoch_offsets: Vec<usize>,
    epoch_index: Vec<usize>,
    satellite_id: Vec<String>,
    code_observable: Vec<String>,
    phase_observable: Vec<String>,
    doppler_observable: Vec<String>,
    carrier_hz: Vec<f64>,
    pseudorange_m: Vec<f64>,
    carrier_phase_cycles: Vec<f64>,
    doppler_hz: Vec<f64>,
}

impl From<SyntheticObservableArrays> for SyntheticObservableArraysJs {
    fn from(value: SyntheticObservableArrays) -> Self {
        Self {
            epoch_offsets: value.epoch_offsets,
            epoch_index: value.epoch_index,
            satellite_id: value
                .satellite_id
                .into_iter()
                .map(|sat| sat.to_string())
                .collect(),
            code_observable: value.code_observable,
            phase_observable: value.phase_observable,
            doppler_observable: value.doppler_observable,
            carrier_hz: value.carrier_hz,
            pseudorange_m: value.pseudorange_m,
            carrier_phase_cycles: value.carrier_phase_cycles,
            doppler_hz: value.doppler_hz,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SyntheticTermArraysJs {
    geometric_range_m: Vec<f64>,
    satellite_clock_m: Vec<f64>,
    receiver_clock_m: Vec<f64>,
    satellite_clock_error_m: Vec<f64>,
    ionosphere_m: Vec<f64>,
    troposphere_m: Vec<f64>,
    thermal_noise_m: Vec<f64>,
    multipath_m: Vec<f64>,
    quantization_m: Vec<f64>,
    carrier_phase_geometric_cycles: Vec<f64>,
    carrier_phase_receiver_clock_cycles: Vec<f64>,
    carrier_phase_satellite_clock_cycles: Vec<f64>,
    carrier_phase_satellite_clock_error_cycles: Vec<f64>,
    carrier_phase_ionosphere_cycles: Vec<f64>,
    carrier_phase_troposphere_cycles: Vec<f64>,
    carrier_phase_thermal_noise_cycles: Vec<f64>,
    carrier_phase_bias_cycles: Vec<f64>,
    carrier_phase_quantization_cycles: Vec<f64>,
    doppler_satellite_motion_hz: Vec<f64>,
    doppler_receiver_motion_hz: Vec<f64>,
    doppler_satellite_clock_hz: Vec<f64>,
    doppler_receiver_clock_hz: Vec<f64>,
    doppler_satellite_clock_error_hz: Vec<f64>,
    doppler_thermal_noise_hz: Vec<f64>,
    doppler_quantization_hz: Vec<f64>,
}

impl From<SyntheticTermArrays> for SyntheticTermArraysJs {
    fn from(value: SyntheticTermArrays) -> Self {
        Self {
            geometric_range_m: value.geometric_range_m,
            satellite_clock_m: value.satellite_clock_m,
            receiver_clock_m: value.receiver_clock_m,
            satellite_clock_error_m: value.satellite_clock_error_m,
            ionosphere_m: value.ionosphere_m,
            troposphere_m: value.troposphere_m,
            thermal_noise_m: value.thermal_noise_m,
            multipath_m: value.multipath_m,
            quantization_m: value.quantization_m,
            carrier_phase_geometric_cycles: value.carrier_phase_geometric_cycles,
            carrier_phase_receiver_clock_cycles: value.carrier_phase_receiver_clock_cycles,
            carrier_phase_satellite_clock_cycles: value.carrier_phase_satellite_clock_cycles,
            carrier_phase_satellite_clock_error_cycles: value
                .carrier_phase_satellite_clock_error_cycles,
            carrier_phase_ionosphere_cycles: value.carrier_phase_ionosphere_cycles,
            carrier_phase_troposphere_cycles: value.carrier_phase_troposphere_cycles,
            carrier_phase_thermal_noise_cycles: value.carrier_phase_thermal_noise_cycles,
            carrier_phase_bias_cycles: value.carrier_phase_bias_cycles,
            carrier_phase_quantization_cycles: value.carrier_phase_quantization_cycles,
            doppler_satellite_motion_hz: value.doppler_satellite_motion_hz,
            doppler_receiver_motion_hz: value.doppler_receiver_motion_hz,
            doppler_satellite_clock_hz: value.doppler_satellite_clock_hz,
            doppler_receiver_clock_hz: value.doppler_receiver_clock_hz,
            doppler_satellite_clock_error_hz: value.doppler_satellite_clock_error_hz,
            doppler_thermal_noise_hz: value.doppler_thermal_noise_hz,
            doppler_quantization_hz: value.doppler_quantization_hz,
        }
    }
}
