//! Signals, biases and the ionosphere model of an SSR correction store.

use js_sys::Reflect;
use serde::{Deserialize, Serialize};
use sidereon_core::ssr::{
    GnssSignal, SignalCode, SsrBiasStatus, SsrRawSignal, SsrSignalKey, SsrSource, SsrVtecAgePolicy,
    SsrVtecQuery,
};
use sidereon_core::staleness::StalenessPolicy;
use sidereon_core::GnssSatelliteId;
use wasm_bindgen::prelude::*;

use crate::ephemeris_source::parse_satellite;
use crate::error::{range_error, require_finite, to_plain_js, type_error, u32_arg, u8_arg};
use crate::ppp_ssr::{CodeBiasQueryJs, PhaseBiasQueryJs, PppPhaseContinuity};
use crate::spp::parse_gnss_system;
use crate::ssr::{gnss_week_tow, SsrCorrectionStore, SsrSignalKeyJs};

#[wasm_bindgen(typescript_custom_section)]
const TYPES: &str = r#"
/** Options of `new SsrCorrectionStore`. */
export interface SsrCorrectionStoreOptions {
  /**
   * The longest age of a correction, seconds. It is that of an `SsrCorrectedEphemeris`
   * which states none too, and of the ionosphere model without `maxVtecStalenessS`.
   */
  maxStalenessS?: number | null;
  /**
   * The longest age of the ionosphere model, seconds. Without either option the model holds
   * for the update interval that it announces.
   */
  maxVtecStalenessS?: number | null;
}

/**
 * A signal of an SSR bias: a RINEX 3 band and attribute or observation code (`"1C"`,
 * `"C1C"`), the same with its system (`"GPS 1C"`), the number a stream sends, or the
 * `signal` of an earlier query.
 */
export type SsrSignalInput = string | SsrRawSignal | SsrSignalKey;

/** The delay of the ionosphere model of an SSR store, or why there is none. */
export type SsrVtecQuery =
  | { kind: "noModel" }
  | { kind: "beforeModel"; secondsBeforeModel: number }
  | { kind: "stale"; ageS: number; maxAgeS: number }
  | { kind: "evaluated"; ageS: number; evaluation: RtcmSsrVtecEvaluation };
"#;

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct StoreOptions {
    max_staleness_s: Option<f64>,
    max_vtec_staleness_s: Option<f64>,
}

fn staleness(name: &str, seconds: f64) -> Result<StalenessPolicy, JsValue> {
    if !seconds.is_finite() || seconds < 0.0 {
        return Err(range_error(&format!(
            "{name} must be finite and non-negative"
        )));
    }
    Ok(StalenessPolicy::seconds(seconds))
}

impl StoreOptions {
    pub(crate) fn from_js(options: JsValue) -> Result<Self, JsValue> {
        if options.is_undefined() || options.is_null() {
            return Ok(Self::default());
        }
        crate::decode::from_value(options)
            .map_err(|e| type_error(&format!("invalid SSR correction store options: {e}")))
    }

    pub(crate) fn apply(
        &self,
        mut store: sidereon_core::ssr::SsrCorrectionStore,
    ) -> Result<sidereon_core::ssr::SsrCorrectionStore, JsValue> {
        // The first of the two sets both ages.
        if let Some(seconds) = self.max_staleness_s {
            store = store.with_staleness(staleness("maxStalenessS", seconds)?);
        }
        if let Some(seconds) = self.max_vtec_staleness_s {
            store = store.with_vtec_staleness(staleness("maxVtecStalenessS", seconds)?);
        }
        Ok(store)
    }
}

#[derive(Deserialize)]
struct RawSignalInput {
    source: String,
    system: String,
    index: f64,
}

#[derive(Deserialize)]
struct PhysicalSignalInput {
    #[serde(rename = "kind")]
    _kind: String,
    signal: String,
}

#[derive(Deserialize)]
struct UnknownSignalInput {
    #[serde(rename = "kind")]
    _kind: String,
    signal: RawSignalInput,
}

impl RawSignalInput {
    fn to_core(&self) -> Result<SsrRawSignal, JsValue> {
        let source = match self.source.as_str() {
            "rtcmSsr" => SsrSource::RtcmSsr,
            "galileoHas" => SsrSource::GalileoHas,
            "igsSsr" => SsrSource::IgsSsr,
            other => {
                return Err(type_error(&format!(
                    "signal source {other:?} must be \"rtcmSsr\", \"galileoHas\" or \"igsSsr\""
                )))
            }
        };
        Ok(SsrRawSignal::new(
            source,
            parse_gnss_system(&self.system)?,
            u8_arg(self.index, "index")?,
        ))
    }
}

fn signal_code(code: &str) -> Result<SignalCode, JsValue> {
    SignalCode::parse(code).ok_or_else(|| {
        type_error(&format!(
            "signal {code:?} is not a RINEX 3 band and attribute or observation code"
        ))
    })
}

fn named_signal(satellite: GnssSatelliteId, name: &str) -> Result<SsrSignalKey, JsValue> {
    let (system, code) = match name.split_once(' ') {
        Some((system, code)) => (parse_gnss_system(system)?, code),
        None => (satellite.system, name),
    };
    Ok(GnssSignal::new(system, signal_code(code)?).into())
}

fn signal_key(satellite: GnssSatelliteId, value: JsValue) -> Result<SsrSignalKey, JsValue> {
    let invalid = |e: serde_wasm_bindgen::Error| type_error(&format!("invalid signal: {e}"));
    let key = if let Some(name) = value.as_string() {
        named_signal(satellite, &name)?
    } else if !value.is_object() {
        return Err(type_error(
            "signal must be a string, an SsrRawSignal or an SsrSignalKey",
        ));
    } else {
        match Reflect::get(&value, &"kind".into())?.as_string().as_deref() {
            None => crate::decode::from_value::<RawSignalInput>(value)
                .map_err(invalid)?
                .to_core()?
                .key(),
            Some("physical") => {
                let input: PhysicalSignalInput =
                    crate::decode::from_value(value).map_err(invalid)?;
                named_signal(satellite, &input.signal)?
            }
            Some("unknown") => crate::decode::from_value::<UnknownSignalInput>(value)
                .map_err(invalid)?
                .signal
                .to_core()?
                .key(),
            Some(other) => {
                return Err(type_error(&format!(
                    "signal kind {other:?} is neither \"physical\" nor \"unknown\""
                )))
            }
        }
    };
    if key.system() != satellite.system {
        return Err(type_error(&format!(
            "the signal is one of {}, not of the system of {satellite}",
            key.system()
        )));
    }
    Ok(key)
}

#[wasm_bindgen]
impl SsrCorrectionStore {
    /// The longest age of a correction, seconds.
    #[wasm_bindgen(getter, js_name = maxStalenessS)]
    pub fn max_staleness_s(&self) -> f64 {
        self.core().staleness().max_staleness_s
    }

    /// The longest age of the ionosphere model, seconds, or `undefined` where it is the
    /// update interval that the model announces.
    #[wasm_bindgen(getter, js_name = maxVtecStalenessS)]
    pub fn max_vtec_staleness_s(&self) -> Option<f64> {
        match self.core().vtec_age_policy() {
            SsrVtecAgePolicy::AdvertisedUpdateInterval => None,
            SsrVtecAgePolicy::MaxAge(policy) => Some(policy.max_staleness_s),
        }
    }

    /// The latest code bias of a signal, metres, whatever its age. `undefined` when the
    /// store has none. `queryCodeBias` checks its time.
    #[wasm_bindgen(js_name = codeBiasM)]
    pub fn code_bias_m(
        &self,
        satellite: &str,
        #[wasm_bindgen(unchecked_param_type = "SsrSignalInput")] signal: JsValue,
    ) -> Result<Option<f64>, JsValue> {
        let satellite = parse_satellite(satellite)?;
        Ok(self
            .core()
            .code_bias(satellite, signal_key(satellite, signal)?))
    }

    /// The latest phase bias of a signal, metres, whatever its age. `undefined` when the
    /// store has none. `queryPhaseBias` checks its time.
    #[wasm_bindgen(js_name = phaseBiasM)]
    pub fn phase_bias_m(
        &self,
        satellite: &str,
        #[wasm_bindgen(unchecked_param_type = "SsrSignalInput")] signal: JsValue,
    ) -> Result<Option<f64>, JsValue> {
        let satellite = parse_satellite(satellite)?;
        Ok(self
            .core()
            .phase_bias(satellite, signal_key(satellite, signal)?))
    }

    /// The code bias of a signal at a time, with its status and the reason for it.
    ///
    /// Throws a `TypeError` for a signal of another system than that of the satellite.
    #[wasm_bindgen(js_name = queryCodeBias, unchecked_return_type = "SsrCodeBiasQuery")]
    pub fn query_code_bias(
        &self,
        satellite: &str,
        #[wasm_bindgen(unchecked_param_type = "SsrSignalInput")] signal: JsValue,
        t_j2000_s: f64,
    ) -> Result<JsValue, JsValue> {
        let satellite = parse_satellite(satellite)?;
        let signal = signal_key(satellite, signal)?;
        require_finite(t_j2000_s, "tJ2000S")?;
        let query = self.core().query_code_bias(satellite, signal, t_j2000_s);
        to_plain_js(&CodeBiasQueryJs::from(&query), "SsrCodeBiasQuery")
    }

    /// The phase bias of a signal at a time, with its status and the reason for it.
    ///
    /// An arc starts with this bias: a discontinuity before it does not change the status.
    /// `PppPhaseContinuity.queryPhaseBias` compares the bias with an arc in use.
    #[wasm_bindgen(js_name = queryPhaseBias, unchecked_return_type = "SsrPhaseBiasQuery")]
    pub fn query_phase_bias(
        &self,
        satellite: &str,
        #[wasm_bindgen(unchecked_param_type = "SsrSignalInput")] signal: JsValue,
        t_j2000_s: f64,
    ) -> Result<JsValue, JsValue> {
        let satellite = parse_satellite(satellite)?;
        let signal = signal_key(satellite, signal)?;
        require_finite(t_j2000_s, "tJ2000S")?;
        let query = self
            .core()
            .query_phase_bias(satellite, signal, t_j2000_s, None);
        to_plain_js(&PhaseBiasQueryJs::from(&query), "SsrPhaseBiasQuery")
    }

    /// The latest ionosphere model, whatever its age.
    #[wasm_bindgen(getter, unchecked_return_type = "RtcmSsrVtecMessage | null")]
    pub fn vtec(&self) -> Result<JsValue, JsValue> {
        self.core()
            .vtec()
            .map_or(Ok(JsValue::NULL), crate::rtcm::vtec_message_to_js)
    }

    /// Take an ionosphere model that `decodeRtcm` read. `week` and `towS` are the time of
    /// its reception in `timeScale`, `"gpst"` when left out. A model older than that in the
    /// store is not taken.
    #[wasm_bindgen(js_name = ingestVtec)]
    pub fn ingest_vtec(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "RtcmSsrVtecMessage")] message: JsValue,
        week: f64,
        tow_s: f64,
        #[wasm_bindgen(unchecked_optional_param_type = "\"gpst\" | \"gst\" | \"bdt\" | null")]
        time_scale: Option<String>,
    ) -> Result<(), JsValue> {
        let message = crate::rtcm::vtec_message_from_js(message)?;
        let epoch = gnss_week_tow(u32_arg(week, "week")?, tow_s, time_scale)?;
        self.core_mut()
            .ingest_vtec(&message, epoch)
            .map_err(|error| crate::core_error::core_error_js(&error))
    }

    /// The delay of the ionosphere model between a receiver and a satellite at a time, with
    /// a check of the age of the model. The position of the satellite is that at the
    /// transmission of the signal. `evaluateRtcmSsrVtec` describes the delay.
    #[wasm_bindgen(js_name = evaluateVtec, unchecked_return_type = "SsrVtecQuery")]
    #[allow(clippy::too_many_arguments)]
    pub fn evaluate_vtec(
        &self,
        #[wasm_bindgen(unchecked_param_type = "readonly [number, number, number]")]
        receiver_ecef_m: JsValue,
        #[wasm_bindgen(unchecked_param_type = "readonly [number, number, number]")]
        satellite_transmit_ecef_m: JsValue,
        week: f64,
        tow_s: f64,
        frequency_hz: f64,
        #[wasm_bindgen(unchecked_optional_param_type = "\"gpst\" | \"gst\" | \"bdt\" | null")]
        time_scale: Option<String>,
    ) -> Result<JsValue, JsValue> {
        let receiver = crate::rtcm::ecef_triplet(receiver_ecef_m, "receiverEcefM")?;
        let satellite =
            crate::rtcm::ecef_triplet(satellite_transmit_ecef_m, "satelliteTransmitEcefM")?;
        let epoch = gnss_week_tow(u32_arg(week, "week")?, tow_s, time_scale)?;
        let query = self
            .core()
            .evaluate_vtec(receiver, satellite, epoch, frequency_hz)
            .map_err(crate::rtcm::rtcm_conversion_error)?;
        to_plain_js(&VtecQueryJs::from(&query), "SsrVtecQuery")
    }
}

#[derive(Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum VtecQueryJs {
    NoModel,
    BeforeModel {
        seconds_before_model: f64,
    },
    Stale {
        age_s: f64,
        max_age_s: f64,
    },
    Evaluated {
        age_s: f64,
        evaluation: serde_json::Value,
    },
}

impl From<&SsrVtecQuery> for VtecQueryJs {
    fn from(query: &SsrVtecQuery) -> Self {
        match query {
            SsrVtecQuery::NoModel => Self::NoModel,
            SsrVtecQuery::BeforeModel {
                seconds_before_model,
            } => Self::BeforeModel {
                seconds_before_model: *seconds_before_model,
            },
            SsrVtecQuery::Stale { age_s, max_age_s } => Self::Stale {
                age_s: *age_s,
                max_age_s: *max_age_s,
            },
            SsrVtecQuery::Evaluated { age_s, evaluation } => Self::Evaluated {
                age_s: *age_s,
                evaluation: crate::rtcm::vtec_evaluation_value(evaluation),
            },
        }
    }
}

#[wasm_bindgen]
impl PppPhaseContinuity {
    /// The phase bias of a signal in a store at a time, compared with the arc of an
    /// ambiguity.
    ///
    /// An ambiguity without an arc of this signal starts one with an available bias. A bias
    /// that does not continue the arc has the status `"phaseDiscontinuityNeedsReset"` until
    /// the caller starts the ambiguity again and `delete`s it here. Throws a `TypeError`
    /// for a number that names no signal: such a bias is never applied.
    #[wasm_bindgen(js_name = queryPhaseBias, unchecked_return_type = "SsrPhaseBiasQuery")]
    pub fn query_phase_bias(
        &mut self,
        store: &SsrCorrectionStore,
        ambiguity_id: &str,
        satellite: &str,
        #[wasm_bindgen(unchecked_param_type = "SsrSignalInput")] signal: JsValue,
        t_j2000_s: f64,
    ) -> Result<JsValue, JsValue> {
        let satellite = parse_satellite(satellite)?;
        let signal = signal_key(satellite, signal)?;
        require_finite(t_j2000_s, "tJ2000S")?;
        let physical = signal.physical().ok_or_else(|| {
            type_error("the number names no signal in the table of its source: it has no arc")
        })?;
        let arc = (ambiguity_id.to_string(), physical.code());
        let query = store.core().query_phase_bias(
            satellite,
            signal,
            t_j2000_s,
            self.tokens.get(&arc).copied(),
        );
        if query.status == SsrBiasStatus::Available {
            if let Some(token) = query.continuity_token {
                self.tokens.insert(arc, token);
            }
        }
        to_plain_js(&PhaseBiasQueryJs::from(&query), "SsrPhaseBiasQuery")
    }
}

/// The signal that the table of its source gives a transmitted number. The kind is
/// `"unknown"` for a number that the table leaves unassigned.
#[wasm_bindgen(js_name = ssrSignalKey, unchecked_return_type = "SsrSignalKey")]
pub fn ssr_signal_key(
    #[wasm_bindgen(unchecked_param_type = "SsrRawSignal")] raw: JsValue,
) -> Result<JsValue, JsValue> {
    let raw: RawSignalInput = crate::decode::from_value(raw)
        .map_err(|e| type_error(&format!("invalid SsrRawSignal: {e}")))?;
    to_plain_js(&SsrSignalKeyJs::from(raw.to_core()?.key()), "SsrSignalKey")
}

/// The band and attribute, in the bands of RINEX 3.04, of an observation code from a file of
/// `rinexVersion`: `"C1I"` of BeiDou in RINEX 3.02 is `"2I"`. `undefined` for a code of
/// RINEX 2, which has no attribute.
#[wasm_bindgen(js_name = rinexSignalCode)]
pub fn rinex_signal_code(
    system: &str,
    code: &str,
    rinex_version: f64,
) -> Result<Option<String>, JsValue> {
    let system = parse_gnss_system(system)?;
    require_finite(rinex_version, "rinexVersion")?;
    if rinex_version >= 3.0 {
        signal_code(code)?;
    }
    Ok(SignalCode::from_rinex(system, code, rinex_version).map(|code| code.to_string()))
}
