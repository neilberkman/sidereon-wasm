use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::sync::Arc;

use serde::Serialize;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

use sidereon_core::astro::time::model::{GnssWeekTow, TimeScale};
use sidereon_core::frame::Wgs84Geodetic;
use sidereon_core::positioning::EphemerisSource;
use sidereon_core::sbas::message::{
    SbasBlock as CoreSbasBlock, SbasDoNotUse, SbasEncodeError as CoreSbasEncodeError,
    SbasFastCorrections, SbasFastDegradation, SbasGeoAlmanac, SbasGeoNav, SbasIgpMask,
    SbasIntegrity, SbasIonoDelays, SbasLongTermCorrections, SbasLongTermHalf, SbasLongTermRecord,
    SbasMessage, SbasMixedCorrections, SbasNetworkTime, SbasPrnMask, SbasUnsupported, SbasWireForm,
    SpareBits,
};
use sidereon_core::sbas::source::{
    SbasCorrectedEphemeris as CoreSbasCorrectedEphemeris, SbasCorrectedEphemerisOwned,
    SbasSolveMode,
};
use sidereon_core::sbas::store::{
    sat_to_sbas_prn as core_sat_to_sbas_prn, sbas_prn_to_sat as core_sbas_prn_to_sat,
    SbasCorrectionStore as CoreSbasCorrectionStore, SbasFastCorrection, SbasGeoState, SbasIgp,
    SbasIonoGrid as CoreSbasIonoGrid, SbasIonoVarianceModel as CoreSbasIonoVarianceModel,
    SbasLongTermCorrection,
};
use sidereon_core::sbas::{
    parse_ems_lines as core_parse_ems_lines, parse_ems_log as core_parse_ems_log,
    parse_rtklib_lines as core_parse_rtklib_lines, parse_rtklib_log as core_parse_rtklib_log,
    SbasDeparture, SbasIgpUnavailableReason, SbasLineRefusal, SbasLog as CoreSbasLog,
    SbasLogBlock as CoreSbasLogBlock, SbasLogOptions, SbasPolicy, SbasSkippedLineKind,
};
use sidereon_core::staleness::StalenessPolicy;
use sidereon_core::GnssSatelliteId;

use crate::dop::Wgs84Geodetic as JsWgs84Geodetic;
use crate::error::{
    engine_error, enum_arg, error_with_detail, range_error, reject_unknown_keys, to_plain_js,
    type_error, u8_arg,
};
use crate::frames::ExactEpochQueryValue;
use crate::label::{lower_camel_variant, Label};
use crate::rinex_nav::BroadcastEphemeris;
use crate::spp::{self, SppSolution};

#[wasm_bindgen(typescript_custom_section)]
const SBAS_MESSAGE_TYPES: &str = r#"
/** Reserved bits of an SBAS message: `width` bits holding `value`. */
export interface SbasReservedBits {
  value: number;
  width: number;
}

export interface SbasLongTermRecord {
  monitoredIndex: number;
  iode: number;
  deltaX: number;
  deltaY: number;
  deltaZ: number;
  deltaXRate: number;
  deltaYRate: number;
  deltaZRate: number;
  deltaAF0: number;
  deltaAF1: number;
  timeOfDayS: number | null;
}

export interface SbasLongTermHalf {
  velocityCode: boolean;
  iodp: number;
  records: SbasLongTermRecord[];
  reserved: SbasReservedBits[];
}

/** The decoded raw fields of an SBAS message, as a union on `kind`. */
export type SbasMessagePayload =
  | { kind: "doNotUse" | "networkTime" | "geoAlmanac"; preamble: number; data: number[] }
  | {
      kind: "prnMask";
      preamble: number;
      iodp: number;
      mask: boolean[];
      reserved: SbasReservedBits[];
    }
  | {
      kind: "fastCorrections";
      preamble: number;
      messageType: number;
      iodf: number;
      iodp: number;
      prc: number[];
      udrei: number[];
      reserved: SbasReservedBits[];
    }
  | {
      kind: "integrity";
      preamble: number;
      iodf: number[];
      udrei: number[];
      reserved: SbasReservedBits[];
    }
  | {
      kind: "fastDegradation";
      preamble: number;
      systemLatencyS: number;
      iodp: number;
      ai: number[];
      reserved: SbasReservedBits[];
    }
  | {
      kind: "geoNav";
      preamble: number;
      timeOfDayS: number;
      ura: number;
      xM: number;
      yM: number;
      zM: number;
      xRateMS: number;
      yRateMS: number;
      zRateMS: number;
      xAccelMS2: number;
      yAccelMS2: number;
      zAccelMS2: number;
      aGf0S: number;
      aGf1SS: number;
      reserved: SbasReservedBits[];
    }
  | {
      kind: "mixedCorrections";
      preamble: number;
      fast: {
        iodf: number;
        iodp: number;
        blockId: number;
        prc: number[];
        udrei: number[];
        reserved: SbasReservedBits[];
      };
      longTerm: SbasLongTermHalf;
    }
  | { kind: "longTermCorrections"; preamble: number; halves: SbasLongTermHalf[] }
  | {
      kind: "igpMask";
      preamble: number;
      bandNumber: number;
      iodi: number;
      mask: boolean[];
      reserved: SbasReservedBits[];
    }
  | {
      kind: "ionoDelays";
      preamble: number;
      bandNumber: number;
      blockId: number;
      iodi: number;
      entries: Array<{ verticalDelay: number; givei: number }>;
      reserved: SbasReservedBits[];
    }
  | { kind: "unsupported"; preamble: number; messageType: number; data: number[] };

/** A decoded SBAS message. */
export interface SbasDecodedMessage {
  messageType: number;
  form: "framed250" | "body226";
  /** Debug text of the decoded message; read `message.kind` instead. */
  kind: string;
  message: SbasMessagePayload;
  padBits: number;
  departures: SbasDeparture[];
}

export interface SbasFastCorrection {
  prcM: number;
  rrcMS: number;
  udrei: number;
  tOfJ2000S: number;
  iodf: number;
}

export interface SbasLongTermCorrection {
  iode: number;
  deltaEcefM: [number, number, number];
  deltaEcefRateMS: [number, number, number];
  deltaAf0S: number;
  deltaAf1SS: number;
  t0J2000S: number;
}

export interface SbasGeoNavState {
  positionEcefM: [number, number, number];
  velocityEcefMS: [number, number, number];
  accelerationEcefMS2: [number, number, number];
  clockOffsetS: number;
  clockDriftSS: number;
  t0J2000S: number;
}
"#;

/// Ionospheric slant-delay variance model for [`SbasIonoGrid`].
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SbasIonoVarianceModel {
    /// Variance of RTKLIB `sbsioncorr`, the one of DO-229D times `9e-8 * |t - t0|`.
    /// It is 0 for a grid point without age.
    RtklibAgeScaled = 0,
    /// RTCA DO-229D Appendix A §A.4.4.10.2 variance (`F_pp^2 * (f_L1/f)^4 * sum(W_k * sigma^2_GIVE,k)`),
    /// the default. A satellite whose cell has no finite GIVE variance is left out.
    Do229 = 1,
}

impl From<SbasIonoVarianceModel> for CoreSbasIonoVarianceModel {
    fn from(model: SbasIonoVarianceModel) -> Self {
        match model {
            SbasIonoVarianceModel::RtklibAgeScaled => Self::RtklibAgeScaled,
            SbasIonoVarianceModel::Do229 => Self::Do229,
        }
    }
}

impl From<CoreSbasIonoVarianceModel> for SbasIonoVarianceModel {
    fn from(model: CoreSbasIonoVarianceModel) -> Self {
        match model {
            CoreSbasIonoVarianceModel::RtklibAgeScaled => Self::RtklibAgeScaled,
            CoreSbasIonoVarianceModel::Do229 => Self::Do229,
            _ => Self::Do229,
        }
    }
}

pub(crate) fn variance_model_str(model: CoreSbasIonoVarianceModel) -> &'static str {
    match model {
        CoreSbasIonoVarianceModel::RtklibAgeScaled => "rtklibAgeScaled",
        CoreSbasIonoVarianceModel::Do229 => "do229",
        _ => "rtklibAgeScaled",
    }
}

const SBAS_IONO_VARIANCE_MODELS: &[CoreSbasIonoVarianceModel] = &[
    CoreSbasIonoVarianceModel::RtklibAgeScaled,
    CoreSbasIonoVarianceModel::Do229,
];

fn parse_variance_model_num(value: f64, field: &str) -> Result<CoreSbasIonoVarianceModel, JsValue> {
    enum_arg(
        value,
        field,
        "SbasIonoVarianceModel",
        SBAS_IONO_VARIANCE_MODELS,
    )
}

/// Stable camelCase string label for an [`SbasIonoVarianceModel`].
#[wasm_bindgen(js_name = sbasIonoVarianceModelLabel)]
pub fn sbas_iono_variance_model_label(
    #[wasm_bindgen(unchecked_param_type = "SbasIonoVarianceModel")] model: f64,
) -> Result<String, JsValue> {
    Ok(variance_model_str(parse_variance_model_num(model, "model")?).to_owned())
}

pub(crate) fn parse_variance_model_js(
    value: JsValue,
) -> Result<Option<CoreSbasIonoVarianceModel>, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(None);
    }
    if let Some(num) = value.as_f64() {
        return Ok(Some(parse_variance_model_num(num, "varianceModel")?));
    }
    if let Some(label) = value.as_string() {
        return match label.as_str() {
            "rtklibAgeScaled" | "rtklib_age_scaled" => {
                Ok(Some(CoreSbasIonoVarianceModel::RtklibAgeScaled))
            }
            "do229" | "DO229" => Ok(Some(CoreSbasIonoVarianceModel::Do229)),
            other => Err(type_error(&format!(
                "invalid SbasIonoVarianceModel {other:?}: expected \"rtklibAgeScaled\" or \"do229\""
            ))),
        };
    }
    Err(type_error(
        "varianceModel must be an SbasIonoVarianceModel, \"rtklibAgeScaled\", or \"do229\"",
    ))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SbasMessageJs {
    message_type: u8,
    form: &'static str,
    kind: String,
    message: serde_json::Value,
    /// The six bits that complete the last byte of either wire form, as read.
    pad_bits: u8,
    /// Departures read under the lenient policy.
    departures: Vec<SbasDepartureJs>,
}

/// A departure from the SBAS format, as `{ kind, message, ... }`.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SbasDepartureJs {
    /// `"unrecognizedPreamble"`, `"declaredMessageType"`, or, for a departure
    /// this binding does not name yet, the engine variant's name in the same
    /// case.
    kind: Label,
    message: String,
    preamble: Option<u8>,
    declared: Option<u8>,
    carried: Option<u8>,
    /// One-based log line, for a departure read from a log.
    line: Option<usize>,
}

impl From<&SbasDeparture> for SbasDepartureJs {
    fn from(departure: &SbasDeparture) -> Self {
        let (kind, preamble, declared, carried) = match departure {
            SbasDeparture::UnrecognizedPreamble { preamble } => (
                Label::Borrowed("unrecognizedPreamble"),
                Some(*preamble),
                None,
                None,
            ),
            SbasDeparture::DeclaredMessageType { declared, carried } => (
                Label::Borrowed("declaredMessageType"),
                None,
                Some(*declared),
                Some(*carried),
            ),
            other => (lower_camel_variant(other), None, None, None),
        };
        Self {
            kind,
            message: departure.to_string(),
            preamble,
            declared,
            carried,
            line: None,
        }
    }
}

/// Read an SBAS policy: `"strict"` (the default) refuses a preamble other
/// than `0x53`, `0x9A` and `0xC6` and a declared message type that differs
/// from the one the message carries; `"lenient"` reads them and reports each.
fn sbas_policy(value: Option<&str>) -> Result<SbasPolicy, JsValue> {
    match value {
        None | Some("strict") => Ok(SbasPolicy::Strict),
        Some("lenient") => Ok(SbasPolicy::Lenient),
        Some(other) => Err(type_error(&format!(
            "invalid SBAS policy {other:?}: expected \"strict\" or \"lenient\""
        ))),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CorrectedStateJs {
    position_ecef_m: [f64; 3],
    clock_s: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ReservedBitsJs {
    value: u64,
    width: u8,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FastCorrectionJs {
    prc_m: f64,
    rrc_m_s: f64,
    udrei: u8,
    t_of_j2000_s: f64,
    iodf: u8,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LongTermCorrectionJs {
    iode: u8,
    delta_ecef_m: [f64; 3],
    delta_ecef_rate_m_s: [f64; 3],
    delta_af0_s: f64,
    delta_af1_s_s: f64,
    t0_j2000_s: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct IgpJs {
    lat_deg: f64,
    lon_deg: f64,
    vertical_delay_m: f64,
    give_variance_m2: Option<f64>,
    t0_j2000_s: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct IonoGridJs {
    iodi: u8,
    variance_model: &'static str,
    igps: Vec<IgpJs>,
    unavailable_igps: Vec<UnavailableIgpJs>,
}

/// A grid point whose latest entry DO-229 marks unavailable.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct UnavailableIgpJs {
    lat_deg: f64,
    lon_deg: f64,
    vertical_delay: u16,
    givei: u8,
    /// `"doNotUse"` (vertical delay 511) or `"notMonitored"` (GIVEI 15).
    reason: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GeoStateJs {
    position_ecef_m: [f64; 3],
    velocity_ecef_m_s: [f64; 3],
    acceleration_ecef_m_s2: [f64; 3],
    clock_offset_s: f64,
    clock_drift_s_s: f64,
    t0_j2000_s: f64,
}

fn to_js<T: Serialize>(value: &T) -> Result<JsValue, JsValue> {
    value
        .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
        .map_err(|e| engine_error(format!("failed to serialize result: {e}")))
}

fn parse_form(value: Option<String>) -> Result<SbasWireForm, JsValue> {
    match value.as_deref().unwrap_or("framed250") {
        "framed250" => Ok(SbasWireForm::Framed250),
        "body226" => Ok(SbasWireForm::Body226),
        other => Err(type_error(&format!(
            "invalid SBAS wire form {other:?}: expected \"framed250\" or \"body226\""
        ))),
    }
}

fn form_label(value: SbasWireForm) -> &'static str {
    match value {
        SbasWireForm::Framed250 => "framed250",
        SbasWireForm::Body226 => "body226",
    }
}

fn parse_sat(token: &str) -> Result<GnssSatelliteId, JsValue> {
    token
        .parse::<GnssSatelliteId>()
        .map_err(|e| type_error(&format!("invalid satellite token {token:?}: {e}")))
}

fn parse_time_scale(value: Option<String>) -> Result<TimeScale, JsValue> {
    match value.as_deref().unwrap_or("gpst") {
        "gpst" => Ok(TimeScale::Gpst),
        "gst" => Ok(TimeScale::Gst),
        "bdt" => Ok(TimeScale::Bdt),
        other => Err(type_error(&format!("invalid GNSS time scale {other:?}"))),
    }
}

fn parse_mode(value: Option<String>) -> Result<SbasSolveMode, JsValue> {
    match value.as_deref().unwrap_or("mixedAugmentation") {
        "mixedAugmentation" => Ok(SbasSolveMode::MixedAugmentation),
        "sbasOnly" => Ok(SbasSolveMode::SbasOnly),
        other => Err(type_error(&format!(
            "invalid SBAS solve mode {other:?}: expected \"mixedAugmentation\" or \"sbasOnly\""
        ))),
    }
}

fn decode_block(bytes: &[u8], form: Option<String>) -> Result<CoreSbasBlock, JsValue> {
    CoreSbasBlock::decode(bytes, parse_form(form)?).map_err(engine_error)
}

fn reserved_bits(bits: &SpareBits) -> Vec<ReservedBitsJs> {
    bits.0
        .iter()
        .map(|&(value, width)| ReservedBitsJs { value, width })
        .collect()
}

fn raw_message(kind: &str, preamble: u8, data: &[u8]) -> serde_json::Value {
    serde_json::json!({
        "kind": kind,
        "preamble": preamble,
        "data": data,
    })
}

fn long_record_message(record: &SbasLongTermRecord) -> serde_json::Value {
    serde_json::json!({
        "monitoredIndex": record.monitored_index,
        "iode": record.iode,
        "deltaX": record.delta_x,
        "deltaY": record.delta_y,
        "deltaZ": record.delta_z,
        "deltaXRate": record.delta_x_rate,
        "deltaYRate": record.delta_y_rate,
        "deltaZRate": record.delta_z_rate,
        "deltaAF0": record.delta_a_f0,
        "deltaAF1": record.delta_a_f1,
        "timeOfDayS": record.time_of_day_s,
    })
}

fn long_half_message(half: &SbasLongTermHalf) -> serde_json::Value {
    serde_json::json!({
        "velocityCode": half.velocity_code,
        "iodp": half.iodp,
        "records": half.records.iter().map(long_record_message).collect::<Vec<_>>(),
        "reserved": reserved_bits(&half.reserved),
    })
}

fn message_payload(message: &SbasMessage) -> serde_json::Value {
    match message {
        SbasMessage::DoNotUse(SbasDoNotUse { preamble, data }) => {
            raw_message("doNotUse", *preamble, data)
        }
        SbasMessage::PrnMask(SbasPrnMask {
            preamble,
            iodp,
            mask,
            reserved,
        }) => serde_json::json!({
            "kind": "prnMask",
            "preamble": preamble,
            "iodp": iodp,
            "mask": mask.to_vec(),
            "reserved": reserved_bits(reserved),
        }),
        SbasMessage::FastCorrections(SbasFastCorrections {
            preamble,
            message_type,
            iodf,
            iodp,
            prc,
            udrei,
            reserved,
        }) => serde_json::json!({
            "kind": "fastCorrections",
            "preamble": preamble,
            "messageType": message_type,
            "iodf": iodf,
            "iodp": iodp,
            "prc": prc.to_vec(),
            "udrei": udrei.to_vec(),
            "reserved": reserved_bits(reserved),
        }),
        SbasMessage::Integrity(SbasIntegrity {
            preamble,
            iodf,
            udrei,
            reserved,
        }) => serde_json::json!({
            "kind": "integrity",
            "preamble": preamble,
            "iodf": iodf.to_vec(),
            "udrei": udrei.to_vec(),
            "reserved": reserved_bits(reserved),
        }),
        SbasMessage::FastDegradation(SbasFastDegradation {
            preamble,
            system_latency_s,
            iodp,
            ai,
            reserved,
        }) => serde_json::json!({
            "kind": "fastDegradation",
            "preamble": preamble,
            "systemLatencyS": system_latency_s,
            "iodp": iodp,
            "ai": ai.to_vec(),
            "reserved": reserved_bits(reserved),
        }),
        SbasMessage::GeoNav(SbasGeoNav {
            preamble,
            time_of_day_s,
            ura,
            x_m,
            y_m,
            z_m,
            x_rate_m_s,
            y_rate_m_s,
            z_rate_m_s,
            x_accel_m_s2,
            y_accel_m_s2,
            z_accel_m_s2,
            a_gf0_s,
            a_gf1_s_s,
            reserved,
        }) => serde_json::json!({
            "kind": "geoNav",
            "preamble": preamble,
            "timeOfDayS": time_of_day_s,
            "ura": ura,
            "xM": x_m,
            "yM": y_m,
            "zM": z_m,
            "xRateMS": x_rate_m_s,
            "yRateMS": y_rate_m_s,
            "zRateMS": z_rate_m_s,
            "xAccelMS2": x_accel_m_s2,
            "yAccelMS2": y_accel_m_s2,
            "zAccelMS2": z_accel_m_s2,
            "aGf0S": a_gf0_s,
            "aGf1SS": a_gf1_s_s,
            "reserved": reserved_bits(reserved),
        }),
        SbasMessage::NetworkTime(SbasNetworkTime { preamble, data }) => {
            raw_message("networkTime", *preamble, data)
        }
        SbasMessage::GeoAlmanac(SbasGeoAlmanac { preamble, data }) => {
            raw_message("geoAlmanac", *preamble, data)
        }
        SbasMessage::MixedCorrections(SbasMixedCorrections {
            preamble,
            fast,
            long_term,
        }) => serde_json::json!({
            "kind": "mixedCorrections",
            "preamble": preamble,
            "fast": {
                "iodf": fast.iodf,
                "iodp": fast.iodp,
                "blockId": fast.block_id,
                "prc": fast.prc.to_vec(),
                "udrei": fast.udrei.to_vec(),
                "reserved": reserved_bits(&fast.reserved),
            },
            "longTerm": long_half_message(long_term),
        }),
        SbasMessage::LongTermCorrections(SbasLongTermCorrections { preamble, halves }) => {
            serde_json::json!({
                "kind": "longTermCorrections",
                "preamble": preamble,
                "halves": halves.iter().map(long_half_message).collect::<Vec<_>>(),
            })
        }
        SbasMessage::IgpMask(SbasIgpMask {
            preamble,
            band_number,
            iodi,
            mask,
            reserved,
        }) => serde_json::json!({
            "kind": "igpMask",
            "preamble": preamble,
            "bandNumber": band_number,
            "iodi": iodi,
            "mask": mask.to_vec(),
            "reserved": reserved_bits(reserved),
        }),
        SbasMessage::IonoDelays(SbasIonoDelays {
            preamble,
            band_number,
            block_id,
            iodi,
            entries,
            reserved,
        }) => serde_json::json!({
            "kind": "ionoDelays",
            "preamble": preamble,
            "bandNumber": band_number,
            "blockId": block_id,
            "iodi": iodi,
            "entries": entries.iter().map(|entry| serde_json::json!({
                "verticalDelay": entry.vertical_delay,
                "givei": entry.givei,
            })).collect::<Vec<_>>(),
            "reserved": reserved_bits(reserved),
        }),
        SbasMessage::Unsupported(SbasUnsupported {
            preamble,
            message_type,
            data,
        }) => serde_json::json!({
            "kind": "unsupported",
            "preamble": preamble,
            "messageType": message_type,
            "data": data,
        }),
    }
}

fn fast_correction(value: &SbasFastCorrection) -> FastCorrectionJs {
    FastCorrectionJs {
        prc_m: value.prc_m,
        rrc_m_s: value.rrc_m_s,
        udrei: value.udrei,
        t_of_j2000_s: value.t_of_j2000_s,
        iodf: value.iodf,
    }
}

fn long_term_correction(value: &SbasLongTermCorrection) -> LongTermCorrectionJs {
    LongTermCorrectionJs {
        iode: value.iode,
        delta_ecef_m: value.delta_ecef_m,
        delta_ecef_rate_m_s: value.delta_ecef_rate_m_s,
        delta_af0_s: value.delta_af0_s,
        delta_af1_s_s: value.delta_af1_s_s,
        t0_j2000_s: value.t0_j2000_s,
    }
}

fn igp(value: &SbasIgp) -> IgpJs {
    IgpJs {
        lat_deg: value.lat_deg,
        lon_deg: value.lon_deg,
        vertical_delay_m: value.vertical_delay_m,
        give_variance_m2: value.give_variance_m2,
        t0_j2000_s: value.t0_j2000_s,
    }
}

fn iono_grid(value: &CoreSbasIonoGrid) -> IonoGridJs {
    IonoGridJs {
        iodi: value.iodi,
        variance_model: variance_model_str(value.variance_model()),
        igps: value.igps().iter().map(igp).collect(),
        unavailable_igps: value
            .unavailable_igps()
            .iter()
            .map(|point| UnavailableIgpJs {
                lat_deg: point.lat_deg,
                lon_deg: point.lon_deg,
                vertical_delay: point.vertical_delay,
                givei: point.givei,
                reason: match point.reason {
                    SbasIgpUnavailableReason::DoNotUse => "doNotUse",
                    SbasIgpUnavailableReason::NotMonitored => "notMonitored",
                },
            })
            .collect(),
    }
}

fn geo_state(value: &SbasGeoState) -> GeoStateJs {
    GeoStateJs {
        position_ecef_m: value.position_ecef_m,
        velocity_ecef_m_s: value.velocity_ecef_m_s,
        acceleration_ecef_m_s2: value.acceleration_ecef_m_s2,
        clock_offset_s: value.clock_offset_s,
        clock_drift_s_s: value.clock_drift_s_s,
        t0_j2000_s: value.t0_j2000_s,
    }
}

fn nullable<T: Serialize>(value: Option<T>) -> Result<JsValue, JsValue> {
    match value {
        Some(value) => to_js(&value),
        None => Ok(JsValue::NULL),
    }
}

/// One timestamped SBAS message row parsed from an EMS or RTKLIB text log.
#[wasm_bindgen]
pub struct SbasLogBlock {
    inner: CoreSbasLogBlock,
}

impl From<CoreSbasLogBlock> for SbasLogBlock {
    fn from(inner: CoreSbasLogBlock) -> Self {
        Self { inner }
    }
}

#[wasm_bindgen]
impl SbasLogBlock {
    /// SBAS satellite token, such as `"S20"`.
    #[wasm_bindgen(getter)]
    pub fn satellite(&self) -> String {
        self.inner.satellite_id.to_string()
    }

    /// SBAS satellite token, such as `"S20"`.
    #[wasm_bindgen(getter, js_name = satelliteId)]
    pub fn satellite_id(&self) -> String {
        self.inner.satellite_id.to_string()
    }

    /// GPS week of the parsed message epoch.
    #[wasm_bindgen(getter)]
    pub fn week(&self) -> u32 {
        self.inner.epoch.week
    }

    /// Seconds of GPS week of the parsed message epoch.
    #[wasm_bindgen(getter, js_name = towS)]
    pub fn tow_s(&self) -> f64 {
        self.inner.epoch.tow_s
    }

    /// Core-selected wire form: `"framed250"` or `"body226"`.
    #[wasm_bindgen(getter)]
    pub fn form(&self) -> String {
        form_label(self.inner.form).to_string()
    }

    /// Raw SBAS bytes in the form selected by the core parser.
    #[wasm_bindgen(getter)]
    pub fn bytes(&self) -> Vec<u8> {
        self.inner.bytes.clone()
    }

    /// The message type the record's own field states (the EMS message-type
    /// field or RTKLIB's fourth header field), or `undefined` for an
    /// eight-field comma line, which carries none.
    #[wasm_bindgen(getter, js_name = declaredMessageType)]
    pub fn declared_message_type(&self) -> Option<u8> {
        self.inner.declared_message_type
    }

    /// The six-bit message type the bytes carry, or `undefined` when they are
    /// shorter than two bytes.
    #[wasm_bindgen(getter, js_name = messageType)]
    pub fn message_type(&self) -> Option<u8> {
        self.inner.message_type()
    }

    /// Decode this raw message using its parsed wire form, under `policy`
    /// (`"strict"` by default, or `"lenient"`).
    #[wasm_bindgen(unchecked_return_type = "SbasDecodedMessage")]
    pub fn decode(&self, policy: Option<String>) -> Result<JsValue, JsValue> {
        let (block, departures) = CoreSbasBlock::decode_with_policy(
            &self.inner.bytes,
            self.inner.form,
            sbas_policy(policy.as_deref())?,
        )
        .map_err(engine_error)?;
        decoded_sbas_block(block, &departures)
    }
}

fn decoded_sbas_block(
    block: CoreSbasBlock,
    departures: &[SbasDeparture],
) -> Result<JsValue, JsValue> {
    let out = SbasMessageJs {
        message_type: block.message.message_type(),
        form: form_label(block.form),
        kind: format!("{:?}", block.message),
        message: message_payload(&block.message),
        pad_bits: block.pad_bits,
        departures: departures.iter().map(SbasDepartureJs::from).collect(),
    };
    to_js(&out)
}

#[derive(serde::Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct SbasLogOptionsInput {
    policy: Option<String>,
    reference_week: Option<u32>,
}

fn log_options(options: JsValue) -> Result<SbasLogOptions, JsValue> {
    let input: SbasLogOptionsInput = if options.is_undefined() || options.is_null() {
        SbasLogOptionsInput::default()
    } else {
        crate::error::reject_unknown_keys(
            &options,
            "SBAS log options",
            &["policy", "referenceWeek"],
        )?;
        crate::decode::part_from_value(options)
            .map_err(|e| type_error(&format!("invalid SBAS log options: {e}")))?
    };
    let mut out = SbasLogOptions::default().with_policy(sbas_policy(input.policy.as_deref())?);
    if let Some(week) = input.reference_week {
        out = out.with_reference_week(week);
    }
    Ok(out)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SbasSkippedLineJs {
    line: usize,
    /// `"blank"`, `"comment"` or `"nonRecord"`.
    kind: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SbasRefusedLineJs {
    line: usize,
    /// `"ambiguousWeek"`, `"checksumMismatch"`, or, for a reason this binding
    /// does not name yet, the engine variant's name in the same case.
    reason: Label,
    week: Option<u32>,
    written: Option<u32>,
    computed: Option<u32>,
}

/// Everything a log reader read: `blocks`, `skippedLines` (read as no record),
/// `refusedLines` (record lines left unread) and `departures`.
#[wasm_bindgen]
pub struct SbasLog {
    inner: CoreSbasLog,
}

#[wasm_bindgen]
impl SbasLog {
    /// Records in input order.
    #[wasm_bindgen(getter)]
    pub fn blocks(&self) -> Vec<SbasLogBlock> {
        self.inner.blocks.iter().cloned().map(Into::into).collect()
    }

    /// Lines read as no record, as `{ line, kind }`.
    #[wasm_bindgen(getter, js_name = skippedLines, unchecked_return_type = "SbasSkippedLine[]")]
    pub fn skipped_lines(&self) -> Result<JsValue, JsValue> {
        let rows: Vec<SbasSkippedLineJs> = self
            .inner
            .skipped_lines
            .iter()
            .map(|line| SbasSkippedLineJs {
                line: line.line,
                kind: match line.kind {
                    SbasSkippedLineKind::Blank => "blank",
                    SbasSkippedLineKind::Comment => "comment",
                    SbasSkippedLineKind::NonRecord => "nonRecord",
                },
            })
            .collect();
        to_js(&rows)
    }

    /// Record lines left unread while the rest of the log was read, as
    /// `{ line, reason, week, written, computed }`.
    #[wasm_bindgen(getter, js_name = refusedLines, unchecked_return_type = "SbasRefusedLine[]")]
    pub fn refused_lines(&self) -> Result<JsValue, JsValue> {
        let rows: Vec<SbasRefusedLineJs> = self
            .inner
            .refused_lines
            .iter()
            .map(|line| {
                let mut row = SbasRefusedLineJs {
                    line: line.line,
                    reason: lower_camel_variant(&line.reason),
                    week: None,
                    written: None,
                    computed: None,
                };
                match line.reason {
                    SbasLineRefusal::AmbiguousWeek { week } => {
                        row.reason = Label::Borrowed("ambiguousWeek");
                        row.week = Some(week);
                    }
                    SbasLineRefusal::ChecksumMismatch { written, computed } => {
                        row.reason = Label::Borrowed("checksumMismatch");
                        row.written = written;
                        row.computed = Some(computed);
                    }
                    _ => {}
                }
                row
            })
            .collect();
        to_js(&rows)
    }

    /// Departures read under the lenient policy, each with its `line`.
    #[wasm_bindgen(getter, unchecked_return_type = "SbasDeparture[]")]
    pub fn departures(&self) -> Result<JsValue, JsValue> {
        let rows: Vec<SbasDepartureJs> = self
            .inner
            .departures
            .iter()
            .map(|entry| SbasDepartureJs {
                line: Some(entry.line),
                ..SbasDepartureJs::from(&entry.departure)
            })
            .collect();
        to_js(&rows)
    }
}

/// Decode a raw SBAS message.
///
/// `form` is `"framed250"` for a 32-byte message with CRC or `"body226"` for a
/// 29-byte body. The result contains `messageType`, `form`, legacy debug
/// `kind`, and `message`, a structured decoded payload. Parse failures are
/// thrown as `Error`. `policy` is `"strict"` (the default), which refuses a
/// preamble other than `0x53`, `0x9A` and `0xC6`, or `"lenient"`, which reads
/// it and reports it in `departures`. A framed block whose CRC does not match
/// is refused under both.
#[wasm_bindgen(js_name = decodeSbasMessage, unchecked_return_type = "SbasDecodedMessage")]
pub fn decode_sbas_message(
    bytes: &[u8],
    form: Option<String>,
    policy: Option<String>,
) -> Result<JsValue, JsValue> {
    let (block, departures) = CoreSbasBlock::decode_with_policy(
        bytes,
        parse_form(form)?,
        sbas_policy(policy.as_deref())?,
    )
    .map_err(engine_error)?;
    decoded_sbas_block(block, &departures)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SbasReencodedMessageJs {
    bytes: Vec<u8>,
    departures: Vec<SbasDepartureJs>,
}

/// Re-encode an SBAS body or framed block under `policy` (`"strict"` by
/// default, or `"lenient"`). The input is decoded leniently so an unknown
/// preamble is refused by the encoder with a typed `SbasEncodeError` in strict
/// mode, or preserved and reported in lenient mode. Returns `{ bytes,
/// departures }`.
#[wasm_bindgen(
    js_name = encodeSbasMessage,
    unchecked_return_type = "SbasReencodedMessage"
)]
pub fn encode_sbas_message(
    bytes: &[u8],
    form: Option<String>,
    policy: Option<String>,
) -> Result<JsValue, JsValue> {
    let form = parse_form(form)?;
    let policy = sbas_policy(policy.as_deref())?;
    let (block, _) = CoreSbasBlock::decode_with_policy(bytes, form, SbasPolicy::Lenient)
        .map_err(engine_error)?;
    let (bytes, departures) = block
        .encode_with_policy(policy)
        .map_err(sbas_encode_error)?;
    to_js(&SbasReencodedMessageJs {
        bytes,
        departures: departures.iter().map(SbasDepartureJs::from).collect(),
    })
}

fn sbas_encode_error(error: sidereon_core::Error) -> JsValue {
    let message = error.to_string();
    let detail = match error {
        sidereon_core::Error::SbasEncode(error) => serde_json::json!({
            "kind": "SBAS_ENCODE",
            "core": sbas_encode_error_payload(&error),
            "message": message.clone(),
        }),
        _ => serde_json::json!({ "kind": "UNKNOWN", "message": message.clone() }),
    };
    error_with_detail("SbasEncodeError", &message, &detail)
}

fn sbas_encode_error_payload(error: &CoreSbasEncodeError) -> serde_json::Value {
    use CoreSbasEncodeError as EncodeError;
    match error {
        EncodeError::FieldOutOfRange {
            message_type,
            field,
            index,
            value,
            width,
            signed,
        } => serde_json::json!({
            "kind": "fieldOutOfRange",
            "messageType": *message_type,
            "field": field,
            "index": index,
            "value": value.to_string(),
            "width": width,
            "signed": signed,
        }),
        EncodeError::UnrecognizedPreamble { preamble } => serde_json::json!({
            "kind": "unrecognizedPreamble",
            "preamble": preamble,
        }),
        EncodeError::MessageType {
            message_type,
            reason,
        } => serde_json::json!({
            "kind": "messageType",
            "messageType": *message_type,
            "reason": reason,
        }),
        EncodeError::RawPayload {
            message_type,
            bytes,
            bits_past_payload,
        } => serde_json::json!({
            "kind": "rawPayload",
            "messageType": *message_type,
            "bytes": bytes,
            "bitsPastPayload": bits_past_payload,
        }),
        EncodeError::ReservedLayout {
            message_type,
            part,
            expected,
            found,
        } => serde_json::json!({
            "kind": "reservedLayout",
            "messageType": *message_type,
            "part": part,
            "expected": expected,
            "found": found,
        }),
        EncodeError::LongTermRecordCount {
            message_type,
            half,
            velocity_code,
            expected,
            found,
        } => serde_json::json!({
            "kind": "longTermRecordCount",
            "messageType": *message_type,
            "half": half,
            "velocityCode": velocity_code,
            "expected": expected,
            "found": found,
        }),
        EncodeError::LongTermFieldNotCarried {
            message_type,
            half,
            record,
            field,
        } => serde_json::json!({
            "kind": "longTermFieldNotCarried",
            "messageType": *message_type,
            "half": half,
            "record": record,
            "field": field,
        }),
        EncodeError::LongTermMissingTimeOfDay { message_type, half } => serde_json::json!({
            "kind": "longTermMissingTimeOfDay",
            "messageType": *message_type,
            "half": half,
        }),
        EncodeError::PadBits { value } => serde_json::json!({
            "kind": "padBits",
            "value": value,
        }),
        other => serde_json::json!({
            "kind": "unrecognizedSbasEncodeError",
            "message": other.to_string(),
        }),
    }
}

#[wasm_bindgen(typescript_custom_section)]
const TS_SBAS_ENCODE_ERROR: &str = r#"
export type SbasEncodeErrorDetail =
  | { kind: "SBAS_ENCODE"; core: SbasEncodeCoreDetail; message: string }
  | { kind: "UNKNOWN"; message: string };

export interface SbasReencodedMessage {
  bytes: number[];
  departures: SbasDeparture[];
}

export type SbasEncodeCoreDetail =
  | { kind: "fieldOutOfRange"; messageType: number; field: string; index: number | null; value: string; width: number; signed: boolean }
  | { kind: "unrecognizedPreamble"; preamble: number }
  | { kind: "messageType"; messageType: number; reason: string }
  | { kind: "rawPayload"; messageType: number; bytes: number; bitsPastPayload: boolean }
  | { kind: "reservedLayout"; messageType: number; part: string; expected: number[]; found: number[] }
  | { kind: "longTermRecordCount"; messageType: number; half: number; velocityCode: boolean; expected: number; found: number }
  | { kind: "longTermFieldNotCarried"; messageType: number; half: number; record: number; field: string }
  | { kind: "longTermMissingTimeOfDay"; messageType: number; half: number }
  | { kind: "padBits"; value: number }
  | { kind: "unrecognizedSbasEncodeError"; message: string };
"#;

/// Read an EMS log under `options` (`{ policy?, referenceWeek? }`): the
/// records, every line read as no record, every record line left unread and
/// every departure read under the lenient policy. NovAtel OEM4
/// `#RAWWAASFRAMEA` and OEM3 `$FRMA` lines are read as RTKLIB `readmsgs`
/// reads them; `referenceWeek` resolves an OEM3 10-bit week.
#[wasm_bindgen(js_name = parseSbasEmsLog)]
pub fn parse_sbas_ems_log(
    text: &str,
    #[wasm_bindgen(unchecked_optional_param_type = "SbasLogOptions")] options: JsValue,
) -> Result<SbasLog, JsValue> {
    Ok(SbasLog {
        inner: core_parse_ems_log(text, log_options(options)?).map_err(engine_error)?,
    })
}

/// Read an RTKLIB SBAS log under `options`, as `parseSbasEmsLog` does.
#[wasm_bindgen(js_name = parseSbasRtklibLog)]
pub fn parse_sbas_rtklib_log(
    text: &str,
    #[wasm_bindgen(unchecked_optional_param_type = "SbasLogOptions")] options: JsValue,
) -> Result<SbasLog, JsValue> {
    Ok(SbasLog {
        inner: core_parse_rtklib_log(text, log_options(options)?).map_err(engine_error)?,
    })
}

/// Parse timestamped SBAS EMS log lines into raw message blocks.
#[wasm_bindgen(js_name = parseSbasEmsLines)]
pub fn parse_sbas_ems_lines(text: &str) -> Result<Vec<SbasLogBlock>, JsValue> {
    core_parse_ems_lines(text)
        .map(|blocks| blocks.into_iter().map(Into::into).collect())
        .map_err(engine_error)
}

/// Parse timestamped RTKLIB SBAS log lines into raw message blocks.
#[wasm_bindgen(js_name = parseSbasRtklibLines)]
pub fn parse_sbas_rtklib_lines(text: &str) -> Result<Vec<SbasLogBlock>, JsValue> {
    core_parse_rtklib_lines(text)
        .map(|blocks| blocks.into_iter().map(Into::into).collect())
        .map_err(engine_error)
}

#[wasm_bindgen]
/// Mutable SBAS correction store.
///
/// Ingest raw SBAS messages with a source GEO and GNSS time, then query decoded
/// fast, long-term, ionospheric, and GEO navigation correction records.
pub struct SbasCorrectionStore {
    pub(crate) inner: CoreSbasCorrectionStore,
    staleness_s: Option<f64>,
    allow_partial: bool,
    ingested: Vec<(SbasMessage, GnssSatelliteId, GnssWeekTow)>,
}

impl Default for SbasCorrectionStore {
    fn default() -> Self {
        Self::new()
    }
}

impl SbasCorrectionStore {
    pub(crate) fn snapshot_core(&self) -> CoreSbasCorrectionStore {
        let mut store = CoreSbasCorrectionStore::new();
        if let Some(seconds) = self.staleness_s {
            store = store.with_policy(StalenessPolicy::seconds(seconds));
        }
        store = store.allow_partial(self.allow_partial);
        for (message, geo, epoch) in &self.ingested {
            let _ = store.ingest(message, *geo, *epoch);
        }
        store
    }
}

#[wasm_bindgen]
impl SbasCorrectionStore {
    /// Create an empty SBAS correction store.
    #[wasm_bindgen(constructor)]
    pub fn new() -> SbasCorrectionStore {
        SbasCorrectionStore {
            inner: CoreSbasCorrectionStore::new(),
            staleness_s: None,
            allow_partial: false,
            ingested: Vec::new(),
        }
    }

    /// Ingest one decoded SBAS message into the correction store.
    ///
    /// `geo` is the SBAS source satellite token such as `"S29"`. `week` and
    /// `towS` are in the selected GNSS time scale. `form` is `"framed250"` or
    /// `"body226"`.
    #[wasm_bindgen(js_name = ingest)]
    pub fn ingest(
        &mut self,
        bytes: &[u8],
        form: Option<String>,
        geo: &str,
        week: f64,
        tow_s: f64,
        time_scale: Option<String>,
    ) -> Result<(), JsValue> {
        let week = crate::error::u32_arg(week, "week")?;

        let block = decode_block(bytes, form)?;
        let geo = parse_sat(geo)?;
        let epoch = GnssWeekTow::new(parse_time_scale(time_scale)?, week, tow_s)
            .and_then(GnssWeekTow::normalized)
            .map_err(engine_error)?;
        self.inner
            .ingest(&block.message, geo, epoch)
            .map_err(engine_error)?;
        self.ingested.push((block.message, geo, epoch));
        Ok(())
    }

    /// Ready SBAS GEO source satellites at `tJ2000S`.
    ///
    /// The time is seconds since J2000. Returned tokens are strings such as
    /// `"S29"`, sorted by most recent update first.
    #[wasm_bindgen(js_name = readyGeos)]
    pub fn ready_geos(&self, t_j2000_s: f64) -> Vec<String> {
        self.inner
            .ready_geos(t_j2000_s)
            .into_iter()
            .map(|sat| sat.to_string())
            .collect()
    }

    /// Set the maximum staleness for fresh SBAS corrections, in seconds.
    #[wasm_bindgen(js_name = setStalenessSeconds)]
    pub fn set_staleness_seconds(&mut self, seconds: f64) -> Result<(), JsValue> {
        if !seconds.is_finite() || seconds < 0.0 {
            return Err(range_error("seconds must be finite and non-negative"));
        }
        let inner = std::mem::replace(&mut self.inner, CoreSbasCorrectionStore::new())
            .with_policy(StalenessPolicy::seconds(seconds));
        self.inner = inner;
        self.staleness_s = Some(seconds);
        Ok(())
    }

    /// Allow or disallow partial SBAS corrections when building corrected
    /// ephemeris states.
    #[wasm_bindgen(js_name = setAllowPartial)]
    pub fn set_allow_partial(&mut self, yes: bool) {
        let inner =
            std::mem::replace(&mut self.inner, CoreSbasCorrectionStore::new()).allow_partial(yes);
        self.inner = inner;
        self.allow_partial = yes;
    }

    /// Fast pseudorange correction for `(geo, sat)`, or `null`.
    ///
    /// `prcM` is meters, `rrcMS` is meters per second, and `tOfJ2000S` is
    /// seconds since J2000.
    #[wasm_bindgen(js_name = fastCorrection, unchecked_return_type = "SbasFastCorrection | null")]
    pub fn fast_correction(&self, geo: &str, sat: &str) -> Result<JsValue, JsValue> {
        let geo = parse_sat(geo)?;
        let sat = parse_sat(sat)?;
        nullable(self.inner.fast(geo, sat).map(fast_correction))
    }

    /// Long-term orbit and clock correction for `(geo, sat)`, or `null`.
    ///
    /// Position deltas are ECEF meters, rates are ECEF meters per second, clock
    /// deltas are seconds and seconds per second, and `t0J2000S` is seconds
    /// since J2000.
    #[wasm_bindgen(js_name = longTermCorrection, unchecked_return_type = "SbasLongTermCorrection | null")]
    pub fn long_term_correction(&self, geo: &str, sat: &str) -> Result<JsValue, JsValue> {
        let geo = parse_sat(geo)?;
        let sat = parse_sat(sat)?;
        nullable(self.inner.long_term(geo, sat).map(long_term_correction))
    }

    /// SBAS ionospheric grid for `geo`, or `null`.
    ///
    /// Grid point latitudes and longitudes are degrees, vertical delays are
    /// meters, GIVE variances are square meters when present, `t0J2000S` is
    /// seconds since J2000, and `varianceModel` is `"do229"` (default)
    /// or `"rtklibAgeScaled"`.
    #[wasm_bindgen(js_name = ionoGrid, unchecked_return_type = "SbasIonoGridPlain | null")]
    pub fn iono_grid(&self, geo: &str) -> Result<JsValue, JsValue> {
        let geo = parse_sat(geo)?;
        nullable(self.inner.iono_grid(geo).map(iono_grid))
    }

    /// Owned [`SbasIonoGrid`] handle for `geo`, preserving band tables, IGP
    /// timestamps (`t0J2000S`), unavailable IGPs, and variance model, or `undefined`.
    #[wasm_bindgen(js_name = ionoGridHandle)]
    pub fn iono_grid_handle(&self, geo: &str) -> Result<Option<SbasIonoGrid>, JsValue> {
        let geo = parse_sat(geo)?;
        Ok(self
            .inner
            .iono_grid(geo)
            .cloned()
            .map(SbasIonoGrid::from_core))
    }

    /// Evaluate SBAS slant ionospheric delay variance (m^2) using `geo`'s grid
    /// active variance model. The grid points and the cases without a variance are those of
    /// `SbasIonoGrid.slantVarianceM2`; it is `undefined` without a grid of `geo` as well.
    #[allow(clippy::too_many_arguments)]
    #[wasm_bindgen(js_name = ionoSlantVarianceM2)]
    pub fn iono_slant_variance_m2(
        &self,
        geo: &str,
        receiver_lat_rad: f64,
        receiver_lon_rad: f64,
        receiver_height_m: f64,
        elevation_rad: f64,
        azimuth_rad: f64,
        frequency_hz: f64,
        t_j2000_s: f64,
    ) -> Result<Option<f64>, JsValue> {
        let geo = parse_sat(geo)?;
        let rx = Wgs84Geodetic::new(receiver_lat_rad, receiver_lon_rad, receiver_height_m)
            .map_err(|e| range_error(&e.to_string()))?;
        Ok(self.inner.iono_grid(geo).and_then(|g| {
            g.slant_variance_m2(rx, elevation_rad, azimuth_rad, frequency_hz, t_j2000_s)
        }))
    }

    /// Evaluate SBAS slant ionospheric delay variance (m^2) under an explicit
    /// [`SbasIonoVarianceModel`]. The grid points and the cases without a variance are those
    /// of `SbasIonoGrid.slantVarianceWithModelM2`; it is `undefined` without a grid of `geo`
    /// as well.
    #[allow(clippy::too_many_arguments)]
    #[wasm_bindgen(js_name = ionoSlantVarianceWithModelM2)]
    pub fn iono_slant_variance_with_model_m2(
        &self,
        geo: &str,
        receiver_lat_rad: f64,
        receiver_lon_rad: f64,
        receiver_height_m: f64,
        elevation_rad: f64,
        azimuth_rad: f64,
        frequency_hz: f64,
        t_j2000_s: f64,
        #[wasm_bindgen(unchecked_param_type = "SbasIonoVarianceModel")] model: f64,
    ) -> Result<Option<f64>, JsValue> {
        let geo = parse_sat(geo)?;
        let model = parse_variance_model_num(model, "model")?;
        let rx = Wgs84Geodetic::new(receiver_lat_rad, receiver_lon_rad, receiver_height_m)
            .map_err(|e| range_error(&e.to_string()))?;
        Ok(self.inner.iono_grid(geo).and_then(|g| {
            g.slant_variance_m2_with_model(
                rx,
                elevation_rad,
                azimuth_rad,
                frequency_hz,
                t_j2000_s,
                model,
            )
        }))
    }

    /// Evaluate RTCA DO-229D slant ionospheric delay variance (m^2). The grid points and the
    /// cases without a variance are those of `SbasIonoGrid.slantVarianceDo229M2`; it is
    /// `undefined` without a grid of `geo` as well.
    #[allow(clippy::too_many_arguments)]
    #[wasm_bindgen(js_name = ionoSlantVarianceDo229M2)]
    pub fn iono_slant_variance_do229_m2(
        &self,
        geo: &str,
        receiver_lat_rad: f64,
        receiver_lon_rad: f64,
        receiver_height_m: f64,
        elevation_rad: f64,
        azimuth_rad: f64,
        frequency_hz: f64,
    ) -> Result<Option<f64>, JsValue> {
        let geo = parse_sat(geo)?;
        let rx = Wgs84Geodetic::new(receiver_lat_rad, receiver_lon_rad, receiver_height_m)
            .map_err(|e| range_error(&e.to_string()))?;
        Ok(self
            .inner
            .iono_grid(geo)
            .and_then(|g| g.slant_variance_do229_m2(rx, elevation_rad, azimuth_rad, frequency_hz)))
    }

    /// SBAS GEO navigation state for `geo`, or `null`.
    ///
    /// Positions are ECEF meters, velocities are ECEF meters per second,
    /// accelerations are ECEF meters per second squared, clock fields are
    /// seconds and seconds per second, and `t0J2000S` is seconds since J2000.
    #[wasm_bindgen(js_name = geoNavState, unchecked_return_type = "SbasGeoNavState | null")]
    pub fn geo_nav_state(&self, geo: &str) -> Result<JsValue, JsValue> {
        let geo = parse_sat(geo)?;
        nullable(self.inner.geo_nav(geo).map(geo_state))
    }

    /// Corrections a source GEO addressed to active PRN-mask bits that name no
    /// satellite held here, per 1-based PRN mask number, or `null` when the
    /// GEO has no mask partition.
    ///
    /// The mask follows the RTCA DO-229 layout: numbers 1..37 are GPS, 38..61
    /// GLONASS slots 1..24, 120..158 SBAS, and the rest name no satellite. An
    /// unassigned bit keeps its place among the active bits, so the corrections
    /// after it still reach their own satellites; the corrections addressed to
    /// it are applied to no satellite and counted here. Each entry is
    /// `{ maskNumber, count }` in ascending `maskNumber`, with `count` an exact
    /// `bigint`.
    #[wasm_bindgen(
        js_name = unassignedMaskCorrections,
        unchecked_return_type = "SbasUnassignedMaskCorrections[] | null"
    )]
    pub fn unassigned_mask_corrections(&self, geo: &str) -> Result<JsValue, JsValue> {
        let geo = parse_sat(geo)?;
        let Some(counts) = self.inner.unassigned_mask_corrections(geo) else {
            return Ok(JsValue::NULL);
        };
        let out = js_sys::Array::new();
        for (&mask_number, &count) in counts {
            let entry = js_sys::Object::new();
            js_sys::Reflect::set(
                &entry,
                &JsValue::from_str("maskNumber"),
                &JsValue::from_f64(f64::from(mask_number)),
            )?;
            js_sys::Reflect::set(
                &entry,
                &JsValue::from_str("count"),
                &js_sys::BigInt::from(count).into(),
            )?;
            out.push(&entry);
        }
        Ok(out.into())
    }

    /// SBAS ionospheric slant delay in meters, or `undefined`.
    ///
    /// Receiver latitude, longitude, elevation, and azimuth are radians.
    /// `frequencyHz` is the carrier frequency for the reported group delay. The grid
    /// points and the cases without a delay are those of `SbasIonoGrid.slantDelayM`.
    #[wasm_bindgen(js_name = ionoSlantDelayM)]
    #[allow(clippy::too_many_arguments)]
    pub fn iono_slant_delay_m(
        &self,
        geo: &str,
        receiver_lat_rad: f64,
        receiver_lon_rad: f64,
        receiver_height_m: f64,
        elevation_rad: f64,
        azimuth_rad: f64,
        frequency_hz: f64,
    ) -> Result<Option<f64>, JsValue> {
        let geo = parse_sat(geo)?;
        let receiver = Wgs84Geodetic {
            lat_rad: receiver_lat_rad,
            lon_rad: receiver_lon_rad,
            height_m: receiver_height_m,
        };
        Ok(self.inner.iono_grid(geo).and_then(|grid| {
            grid.slant_delay_m(receiver, elevation_rad, azimuth_rad, frequency_hz)
                .filter(|v| v.is_finite())
        }))
    }
}

impl SbasCorrectionStore {
    pub(crate) fn core(&self) -> &CoreSbasCorrectionStore {
        &self.inner
    }
}

#[wasm_bindgen]
impl BroadcastEphemeris {
    /// Evaluate SBAS-selected broadcast state using distinct exact state and
    /// record-selection epochs.
    #[wasm_bindgen(js_name = sbasPositionClockAtExactQueries, unchecked_return_type = "Ut1Validated<SelectedPositionClock> | null")]
    pub fn sbas_position_clock_at_exact_queries(
        &self,
        store: &SbasCorrectionStore,
        geo: &str,
        satellite: &str,
        state_epoch: &ExactEpochQueryValue,
        selection_epoch: &ExactEpochQueryValue,
        mode: Option<String>,
    ) -> Result<JsValue, JsValue> {
        let geo = parse_sat(geo)?;
        let satellite = parse_sat(satellite)?;
        let source = CoreSbasCorrectedEphemeris::new(self.inner.as_ref(), store.core(), geo)
            .with_mode(parse_mode(mode)?);
        crate::sp3::selected_position_clock_at_queries(
            &source,
            satellite,
            state_epoch,
            selection_epoch,
        )
    }

    /// Evaluate the SBAS-selected satellite clock at an exact transmission
    /// epoch while selecting the broadcast record at a separate exact epoch.
    #[wasm_bindgen(js_name = sbasTransmitEpochClockAtExactQueries, unchecked_return_type = "Ut1Validated<number> | null")]
    pub fn sbas_transmit_epoch_clock_at_exact_queries(
        &self,
        store: &SbasCorrectionStore,
        geo: &str,
        satellite: &str,
        state_epoch: &ExactEpochQueryValue,
        selection_epoch: &ExactEpochQueryValue,
        mode: Option<String>,
    ) -> Result<JsValue, JsValue> {
        let geo = parse_sat(geo)?;
        let satellite = parse_sat(satellite)?;
        let source = CoreSbasCorrectedEphemeris::new(self.inner.as_ref(), store.core(), geo)
            .with_mode(parse_mode(mode)?);
        crate::sp3::transmit_epoch_clock_at_queries(
            &source,
            satellite,
            state_epoch,
            selection_epoch,
        )
    }

    /// Return SBAS source variance in square metres at an exact state epoch,
    /// using the exact selection epoch for broadcast-record selection.
    #[wasm_bindgen(js_name = sbasEphemerisVarianceAtExactQueries)]
    pub fn sbas_ephemeris_variance_at_exact_queries(
        &self,
        store: &SbasCorrectionStore,
        geo: &str,
        satellite: &str,
        state_epoch: &ExactEpochQueryValue,
        selection_epoch: &ExactEpochQueryValue,
        mode: Option<String>,
    ) -> Result<f64, JsValue> {
        let geo = parse_sat(geo)?;
        let satellite = parse_sat(satellite)?;
        let source = CoreSbasCorrectedEphemeris::new(self.inner.as_ref(), store.core(), geo)
            .with_mode(parse_mode(mode)?);
        Ok(crate::sp3::precise_variance_at_queries(
            &source,
            satellite,
            state_epoch,
            selection_epoch,
        ))
    }

    /// Evaluate the state-dependent SBAS clock relativity term at an exact
    /// epoch and supplied satellite position in ECEF metres.
    #[wasm_bindgen(js_name = sbasClockRelativityAtExactQuery, unchecked_return_type = "ClockRelativity")]
    pub fn sbas_clock_relativity_at_exact_query(
        &self,
        store: &SbasCorrectionStore,
        geo: &str,
        satellite: &str,
        state_epoch: &ExactEpochQueryValue,
        position_ecef_m: Vec<f64>,
        mode: Option<String>,
    ) -> Result<JsValue, JsValue> {
        let geo = parse_sat(geo)?;
        let satellite = parse_sat(satellite)?;
        let position_ecef_m: [f64; 3] = position_ecef_m
            .try_into()
            .map_err(|_| type_error("positionEcefM must contain exactly three coordinates"))?;
        let source = CoreSbasCorrectedEphemeris::new(self.inner.as_ref(), store.core(), geo)
            .with_mode(parse_mode(mode)?);
        crate::sp3::precise_clock_relativity_at_query(
            &source,
            satellite,
            state_epoch,
            position_ecef_m,
        )
    }

    /// Return the time scale the SBAS-corrected source is queried in, or `undefined` if undeclared.
    #[wasm_bindgen(js_name = sbasQueryTimeScale)]
    pub fn sbas_query_time_scale(
        &self,
        store: &SbasCorrectionStore,
        geo: &str,
        mode: Option<String>,
    ) -> Result<Option<crate::frames::TimeScale>, JsValue> {
        let geo = parse_sat(geo)?;
        let source = CoreSbasCorrectedEphemeris::new(self.inner.as_ref(), store.core(), geo)
            .with_mode(parse_mode(mode)?);
        Ok(EphemerisSource::query_time_scale(&source).map(Into::into))
    }

    /// Position in ECEF metres and optional clock offset in seconds for an
    /// SBAS-corrected broadcast source at `tJ2000S` selected at `selectionJ2000S`.
    #[wasm_bindgen(
        js_name = sbasPositionOptionalClockSelectedAtJ2000S,
        unchecked_return_type = "Ut1Validated<SelectedPositionOptionalClock> | null"
    )]
    pub fn sbas_position_optional_clock_selected_at_j2000_s(
        &self,
        store: &SbasCorrectionStore,
        geo: &str,
        satellite: &str,
        t_j2000_s: f64,
        selection_j2000_s: f64,
        mode: Option<String>,
    ) -> Result<JsValue, JsValue> {
        let geo = parse_sat(geo)?;
        let satellite = parse_sat(satellite)?;
        let source = CoreSbasCorrectedEphemeris::new(self.inner.as_ref(), store.core(), geo)
            .with_mode(parse_mode(mode)?);
        crate::sp3::position_optional_clock_selected_at_j2000_s(
            &source,
            satellite,
            t_j2000_s,
            selection_j2000_s,
        )
    }

    /// Evaluate SBAS-corrected satellite ECEF velocity in m/s at a split transmission epoch
    /// for the record selected at reception.
    #[wasm_bindgen(js_name = sbasVelocitySelectedAtExactQuery)]
    pub fn sbas_velocity_selected_at_exact_query(
        &self,
        store: &SbasCorrectionStore,
        geo: &str,
        satellite: &str,
        state_epoch: &ExactEpochQueryValue,
        selection_j2000_s: f64,
        mode: Option<String>,
    ) -> Result<Vec<f64>, JsValue> {
        let geo = parse_sat(geo)?;
        let satellite = parse_sat(satellite)?;
        let source = CoreSbasCorrectedEphemeris::new(self.inner.as_ref(), store.core(), geo)
            .with_mode(parse_mode(mode)?);
        crate::sp3::velocity_selected_at_query(&source, satellite, state_epoch, selection_j2000_s)
    }
}

/// Owned SBAS-corrected broadcast ephemeris source for one GEO.
///
/// Retains a reference to the broadcast store and a snapshot of the SBAS
/// correction store at construction time so callers can pass it to any
/// ephemeris-source or observable-source entry point.
#[wasm_bindgen]
pub struct SbasCorrectedEphemeris {
    pub(crate) inner: Arc<SbasCorrectedEphemerisOwned>,
    broadcast: Arc<sidereon_core::ephemeris::BroadcastEphemeris>,
}

#[wasm_bindgen]
impl SbasCorrectedEphemeris {
    /// Construct an owned SBAS-corrected broadcast source for `geo`.
    #[wasm_bindgen(constructor)]
    pub fn new(
        broadcast: &BroadcastEphemeris,
        store: &SbasCorrectionStore,
        geo: &str,
        mode: Option<String>,
    ) -> Result<SbasCorrectedEphemeris, JsValue> {
        let geo = parse_sat(geo)?;
        let issues: Arc<dyn sidereon_core::sbas::IssueAwareBroadcast + Send + Sync> =
            broadcast.inner.clone();
        let owned = SbasCorrectedEphemerisOwned::new(issues, Arc::new(store.snapshot_core()), geo)
            .with_mode(parse_mode(mode)?);
        Ok(Self {
            inner: Arc::new(owned),
            broadcast: Arc::clone(&broadcast.inner),
        })
    }

    /// Time scale this source's epochs are queried in.
    #[wasm_bindgen(getter, js_name = queryTimeScale)]
    pub fn query_time_scale(&self) -> Option<crate::frames::TimeScale> {
        EphemerisSource::query_time_scale(self.inner.as_ref()).map(Into::into)
    }

    /// Group delay, seconds, that a single-frequency model subtracts from the clock of this
    /// source: that of the broadcast record which the state at `tJ2000S` starts from.
    /// `undefined` for the SBAS satellite itself and where the source gives no state.
    #[wasm_bindgen(js_name = singleFrequencyGroupDelayS)]
    pub fn single_frequency_group_delay_s(
        &self,
        satellite: &str,
        t_j2000_s: f64,
    ) -> Result<Option<f64>, JsValue> {
        let satellite = parse_sat(satellite)?;
        crate::error::require_finite(t_j2000_s, "tJ2000S")?;
        Ok(EphemerisSource::single_frequency_group_delay_s(
            self.inner.as_ref(),
            satellite,
            t_j2000_s,
        ))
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
        crate::sp3::position_optional_clock_selected_at_j2000_s(
            self.inner.as_ref(),
            parse_sat(satellite)?,
            t_j2000_s,
            selection_j2000_s,
        )
    }

    /// Selected position, clock and group delay at exact queries.
    #[wasm_bindgen(
        js_name = selectedPositionClockAtExactQueries,
        unchecked_return_type = "Ut1Validated<SelectedPositionClock> | null"
    )]
    pub fn selected_position_clock_at_exact_queries(
        &self,
        satellite: &str,
        state_epoch: &ExactEpochQueryValue,
        selection_epoch: &ExactEpochQueryValue,
    ) -> Result<JsValue, JsValue> {
        crate::sp3::selected_position_clock_at_queries(
            self.inner.as_ref(),
            parse_sat(satellite)?,
            state_epoch,
            selection_epoch,
        )
    }

    /// Satellite ECEF velocity in m/s at a split transmission epoch for the
    /// record selected at reception.
    #[wasm_bindgen(js_name = velocitySelectedAtExactQuery)]
    pub fn velocity_selected_at_exact_query(
        &self,
        satellite: &str,
        state_epoch: &ExactEpochQueryValue,
        selection_j2000_s: f64,
    ) -> Result<Vec<f64>, JsValue> {
        crate::sp3::velocity_selected_at_query(
            self.inner.as_ref(),
            parse_sat(satellite)?,
            state_epoch,
            selection_j2000_s,
        )
    }

    /// Current SBAS ionospheric grid for this source's GEO, or `null`.
    #[wasm_bindgen(getter, js_name = ionoGrid, unchecked_return_type = "SbasIonoGridPlain | null")]
    pub fn iono_grid(&self) -> Result<JsValue, JsValue> {
        nullable(self.inner.iono_grid().map(iono_grid))
    }

    /// View this SBAS-corrected source as a polymorphic [`EphemerisSource`] handle.
    #[wasm_bindgen(js_name = asEphemerisSource)]
    pub fn as_ephemeris_source(&self) -> crate::ephemeris_source::EphemerisSource {
        crate::ephemeris_source::EphemerisSource::from_sbas(
            Arc::clone(&self.inner),
            Arc::clone(&self.broadcast),
        )
    }
}

/// Convert an SBAS broadcast PRN number such as `129` to an SBAS satellite
/// token such as `"S29"`. Returns `null` when the PRN is outside the SBAS range.
#[wasm_bindgen(js_name = sbasPrnToSat, unchecked_return_type = "string | null")]
pub fn sbas_prn_to_sat(broadcast_prn: f64) -> Result<JsValue, JsValue> {
    let broadcast_prn = crate::error::u16_arg(broadcast_prn, "broadcastPrn")?;
    Ok(core_sbas_prn_to_sat(broadcast_prn)
        .map(|sat| JsValue::from_str(&sat.to_string()))
        .unwrap_or(JsValue::NULL))
}

/// Convert an SBAS satellite token such as `"S29"` to broadcast PRN number
/// such as `129`. Only the slots a broadcast PRN exists for convert, `S20`
/// through `S58` (PRN 120 through 158); returns `null` for any other SBAS slot
/// and for a satellite of another constellation.
#[wasm_bindgen(js_name = satToSbasPrn, unchecked_return_type = "number | null")]
pub fn sat_to_sbas_prn(sat: &str) -> Result<JsValue, JsValue> {
    let sat = parse_sat(sat)?;
    Ok(core_sat_to_sbas_prn(sat)
        .map(|prn| JsValue::from_f64(f64::from(prn)))
        .unwrap_or(JsValue::NULL))
}

/// SBAS-corrected broadcast satellite position and clock.
///
/// Position is ECEF meters and clock is seconds at `tJ2000S`, seconds since
/// J2000. Returns `null` when the selected SBAS mode cannot provide a state.
#[wasm_bindgen(js_name = sbasCorrectedState, unchecked_return_type = "{ positionEcefM: [number, number, number]; clockS: number } | null")]
pub fn sbas_corrected_state(
    broadcast: &BroadcastEphemeris,
    store: &SbasCorrectionStore,
    geo: &str,
    sat: &str,
    t_j2000_s: f64,
    mode: Option<String>,
) -> Result<JsValue, JsValue> {
    let geo = parse_sat(geo)?;
    let sat = parse_sat(sat)?;
    let eph = CoreSbasCorrectedEphemeris::new(broadcast.inner.as_ref(), store.core(), geo)
        .with_mode(parse_mode(mode)?);
    let Some((position_ecef_m, clock_s)) = eph.position_clock_at_j2000_s(sat, t_j2000_s) else {
        return Ok(JsValue::NULL);
    };
    serde_wasm_bindgen::to_value(&CorrectedStateJs {
        position_ecef_m,
        clock_s,
    })
    .map_err(|e| type_error(&e.to_string()))
}

/// Solve SPP using an SBAS-corrected broadcast source.
///
/// Where the store holds a usable ionosphere grid of `geo` at the receive time and the
/// request states neither ionosphere coefficients nor `sbasIono`, that grid gives the
/// ionosphere delay, and satellites outside of it are left out. Stated coefficients keep
/// the broadcast models, and `corrections.ionosphere: false` leaves the delay out. The
/// `ionosphereModels` of the solution show what was taken. The result is that of
/// `solveSpp` over an `SbasCorrectedEphemeris`.
///
/// The returned solution uses the same units as `solveSpp`: ECEF meters,
/// receiver clock seconds, residual meters, and optional geodetic radians plus
/// ellipsoidal height meters.
///
/// The call is synchronous and blocks its thread; see `SppRequest`.
#[wasm_bindgen(js_name = solveSppSbas)]
pub fn solve_spp_sbas(
    broadcast: &BroadcastEphemeris,
    store: &SbasCorrectionStore,
    geo: &str,
    #[wasm_bindgen(unchecked_param_type = "SppRequestArgument")] request: JsValue,
    mode: Option<String>,
) -> Result<SppSolution, JsValue> {
    let geo = parse_sat(geo)?;
    let eph = CoreSbasCorrectedEphemeris::new(broadcast.inner.as_ref(), store.core(), geo)
        .with_mode(parse_mode(mode)?);
    spp::solve(&eph, request)
}

/// Validate that every numeric field of an SBAS IGP entry is finite.
pub(crate) fn validate_sbas_igp(context: &str, igp: &SbasIgp) -> Result<(), JsValue> {
    if !igp.lat_deg.is_finite() {
        return Err(range_error(&format!("{context}.latDeg must be finite")));
    }
    if !igp.lon_deg.is_finite() {
        return Err(range_error(&format!("{context}.lonDeg must be finite")));
    }
    if !igp.vertical_delay_m.is_finite() {
        return Err(range_error(&format!(
            "{context}.verticalDelayM must be finite"
        )));
    }
    if !igp.t0_j2000_s.is_finite() {
        return Err(range_error(&format!("{context}.t0J2000S must be finite")));
    }
    if let Some(give_variance_m2) = igp.give_variance_m2 {
        if !give_variance_m2.is_finite() {
            return Err(range_error(&format!(
                "{context}.giveVarianceM2 must be finite"
            )));
        }
    }
    Ok(())
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct SbasIgpCtorInput {
    lat_deg: f64,
    lon_deg: f64,
    vertical_delay_m: f64,
    #[serde(default)]
    give_variance_m2: Option<f64>,
    t0_j2000_s: f64,
}

thread_local! {
    static NEXT_SBAS_IONO_GRID_ID: Cell<u64> = const { Cell::new(1) };
    static SBAS_IONO_GRID_REGISTRY: RefCell<HashMap<u64, Weak<RefCell<CoreSbasIonoGrid>>>> =
        RefCell::new(HashMap::new());
}

/// Owned SBAS ionospheric grid with configurable [`SbasIonoVarianceModel`].
#[wasm_bindgen]
pub struct SbasIonoGrid {
    id: u64,
    inner: Rc<RefCell<CoreSbasIonoGrid>>,
}

impl SbasIonoGrid {
    pub(crate) fn from_core(grid: CoreSbasIonoGrid) -> Self {
        let id = NEXT_SBAS_IONO_GRID_ID.with(|next| {
            let current = next.get();
            next.set(current.wrapping_add(1).max(1));
            current
        });
        let inner = Rc::new(RefCell::new(grid));
        let weak = Rc::downgrade(&inner);
        SBAS_IONO_GRID_REGISTRY.with(|reg| {
            reg.borrow_mut().insert(id, weak);
        });
        Self { id, inner }
    }
}

impl Clone for SbasIonoGrid {
    fn clone(&self) -> Self {
        Self::from_core(self.inner.borrow().clone())
    }
}

impl PartialEq for SbasIonoGrid {
    fn eq(&self, other: &Self) -> bool {
        *self.inner.borrow() == *other.inner.borrow()
    }
}

impl Drop for SbasIonoGrid {
    fn drop(&mut self) {
        SBAS_IONO_GRID_REGISTRY.with(|reg| {
            reg.borrow_mut().remove(&self.id);
        });
    }
}

/// If `value` is a live [`SbasIonoGrid`] handle, clone its full core grid
/// (preserving band tables, unavailable IGPs, `t0_j2000_s`, and variance model)
/// without consuming the JS handle. Refuses freed or unrelated wasm handles.
pub(crate) fn clone_sbas_iono_grid_from_js(
    value: &JsValue,
) -> Result<Option<CoreSbasIonoGrid>, JsValue> {
    if !value.is_object() || value.is_null() {
        return Ok(None);
    }
    let ptr = js_sys::Reflect::get(value, &JsValue::from_str("__wbg_ptr"))?;
    let Some(raw_ptr) = ptr.as_f64() else {
        return Ok(None);
    };
    if raw_ptr == 0.0 {
        return Err(type_error("SbasIonoGrid handle has been freed"));
    }
    let token_fn = js_sys::Reflect::get(value, &JsValue::from_str("__sbasIonoGridToken"))?;
    let func = token_fn
        .dyn_into::<js_sys::Function>()
        .map_err(|_| type_error("sbasIono wasm handle is not an SbasIonoGrid"))?;
    let token_val = func.call0(value)?;
    let Some(token_num) = token_val.as_f64() else {
        return Err(type_error("sbasIono wasm handle is not an SbasIonoGrid"));
    };
    let id = token_num as u64;
    let found = SBAS_IONO_GRID_REGISTRY.with(|reg| {
        reg.borrow()
            .get(&id)
            .and_then(Weak::upgrade)
            .map(|rc| rc.borrow().clone())
    });
    found
        .map(Some)
        .ok_or_else(|| type_error("SbasIonoGrid handle has been freed"))
}

#[wasm_bindgen]
impl SbasIonoGrid {
    #[wasm_bindgen(js_name = __sbasIonoGridToken, skip_typescript)]
    pub fn __sbas_iono_grid_token(&self) -> f64 {
        self.id as f64
    }

    /// Construct an SBAS ionospheric grid from IGP entries, IODI, and an
    /// optional [`SbasIonoVarianceModel`].
    ///
    /// For the interpolation the entries are the points of the IGP mask. A grid made from
    /// the points of another one does not know that grid's points that are not monitored or
    /// "do not use", so it can give a delay and a variance where the other gives none. Of
    /// several entries for one point the first is taken.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_param_type = "SbasIgpInput[]")] igps: JsValue,
        iodi: f64,
        #[wasm_bindgen(unchecked_optional_param_type = "SbasIonoVarianceModelLike | null")]
        variance_model: JsValue,
    ) -> Result<SbasIonoGrid, JsValue> {
        let iodi = u8_arg(iodi, "iodi")?;
        if !js_sys::Array::is_array(&igps) {
            return Err(type_error("igps must be an array of SbasIgpInput"));
        }
        let array = igps.unchecked_into::<js_sys::Array>();
        let mut parsed = Vec::with_capacity(array.length() as usize);
        for i in 0..array.length() {
            let item = array.get(i);
            reject_unknown_keys(
                &item,
                &format!("igps[{i}]"),
                &[
                    "latDeg",
                    "lonDeg",
                    "verticalDelayM",
                    "giveVarianceM2",
                    "t0J2000S",
                ],
            )?;
            let row: SbasIgpCtorInput = crate::decode::part_from_value(item)
                .map_err(|e| type_error(&format!("invalid igps[{i}]: {e}")))?;
            let igp = SbasIgp {
                lat_deg: row.lat_deg,
                lon_deg: row.lon_deg,
                vertical_delay_m: row.vertical_delay_m,
                give_variance_m2: row.give_variance_m2,
                t0_j2000_s: row.t0_j2000_s,
            };
            validate_sbas_igp(&format!("igps[{i}]"), &igp)?;
            parsed.push(igp);
        }
        let mut grid = CoreSbasIonoGrid::new(parsed, iodi);
        if let Some(model) = parse_variance_model_js(variance_model)? {
            grid = grid.with_variance_model(model);
        }
        Ok(Self::from_core(grid))
    }

    /// Compare two SBAS ionospheric grids for equality.
    pub fn equals(&self, other: &SbasIonoGrid) -> bool {
        *self.inner.borrow() == *other.inner.borrow()
    }

    /// Active variance model (`RtklibAgeScaled` or `Do229`).
    #[wasm_bindgen(getter, js_name = varianceModel)]
    pub fn variance_model(&self) -> SbasIonoVarianceModel {
        self.inner.borrow().variance_model().into()
    }

    /// Mutate the active variance model used by [`slantVarianceM2`].
    #[wasm_bindgen(js_name = setVarianceModel)]
    pub fn set_variance_model(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "SbasIonoVarianceModel")] model: f64,
    ) -> Result<(), JsValue> {
        let model = parse_variance_model_num(model, "model")?;
        self.inner.borrow_mut().set_variance_model(model);
        Ok(())
    }

    /// Return a cloned grid configured to use `model`.
    #[wasm_bindgen(js_name = withVarianceModel)]
    pub fn with_variance_model(
        &self,
        #[wasm_bindgen(unchecked_param_type = "SbasIonoVarianceModel")] model: f64,
    ) -> Result<SbasIonoGrid, JsValue> {
        let model = parse_variance_model_num(model, "model")?;
        Ok(Self::from_core(
            self.inner.borrow().clone().with_variance_model(model),
        ))
    }

    /// Issue of data ionosphere (`IODI`).
    #[wasm_bindgen(getter)]
    pub fn iodi(&self) -> u8 {
        self.inner.borrow().iodi
    }

    /// Stored ionospheric grid points including `t0J2000S`.
    #[wasm_bindgen(getter, unchecked_return_type = "SbasIgpRecord[]")]
    pub fn igps(&self) -> Result<JsValue, JsValue> {
        let guard = self.inner.borrow();
        let rows: Vec<IgpJs> = guard.igps().iter().map(igp).collect();
        to_plain_js(&rows, "SbasIgp[]")
    }

    /// Unavailable grid points marked DO-229 "doNotUse" or "notMonitored".
    #[wasm_bindgen(getter, js_name = unavailableIgps, unchecked_return_type = "SbasUnavailableIgpRecord[]")]
    pub fn unavailable_igps(&self) -> Result<JsValue, JsValue> {
        let guard = self.inner.borrow();
        to_plain_js(&iono_grid(&guard).unavailable_igps, "UnavailableIgp[]")
    }

    /// Convert to a plain object (`{ iodi, varianceModel, igps, unavailableIgps }`).
    /// For store-decoded grids that carry band tables or `unavailableIgps`, pass
    /// the [`SbasIonoGrid`] handle directly to `SppRequest.sbasIono` or
    /// `FdeRequest.sbasIono` to preserve all internal grid state.
    #[wasm_bindgen(js_name = toPlain, unchecked_return_type = "SbasIonoGridPlain")]
    pub fn to_plain(&self) -> Result<JsValue, JsValue> {
        let guard = self.inner.borrow();
        to_plain_js(&iono_grid(&guard), "SbasIonoGrid")
    }

    /// Slant ionospheric delay (m) at a receiver look direction scaled to `frequencyHz`.
    ///
    /// The grid points are those that ICAO Annex 10 (Volume I, Appendix B, 3.5.5.5.4) and
    /// DO-229 select from the IGP mask, and not always those of RTKLIB `sbsioncorr`. The
    /// variances of the grid and `SbasErrorModel.fromStore` take the same points and
    /// weights.
    ///
    /// `undefined` where no points are selected, where a selected point is "do not use" or
    /// had no delay so far, where a selected point is not monitored and the other three
    /// cannot be used, for a receiver at or above the shell, for a frequency that is not
    /// positive and finite, or where the delay is beyond the range of a double.
    #[wasm_bindgen(js_name = slantDelayM)]
    pub fn slant_delay_m(
        &self,
        receiver: &JsWgs84Geodetic,
        elevation_rad: f64,
        azimuth_rad: f64,
        frequency_hz: f64,
    ) -> Result<Option<f64>, JsValue> {
        let rx = receiver.to_core()?;
        Ok(self
            .inner
            .borrow()
            .slant_delay_m(rx, elevation_rad, azimuth_rad, frequency_hz)
            .filter(|v| v.is_finite()))
    }

    /// Slant ionospheric delay variance (m^2) at `tJ2000S`, seconds since J2000 in GPS time,
    /// using `varianceModel`. The grid points and weights are those of `slantDelayM`.
    ///
    /// `undefined` where `slantDelayM` gives no delay for another reason than its size, for
    /// an epoch that is not finite, where a point that is used has no GIVE variance, or where
    /// the variance is beyond the range of a double. With `RtklibAgeScaled` a point without a
    /// GIVE variance adds nothing instead. `Do229`, the default, does not depend on the epoch.
    #[wasm_bindgen(js_name = slantVarianceM2)]
    pub fn slant_variance_m2(
        &self,
        receiver: &JsWgs84Geodetic,
        elevation_rad: f64,
        azimuth_rad: f64,
        frequency_hz: f64,
        t_j2000_s: f64,
    ) -> Result<Option<f64>, JsValue> {
        let rx = receiver.to_core()?;
        Ok(self.inner.borrow().slant_variance_m2(
            rx,
            elevation_rad,
            azimuth_rad,
            frequency_hz,
            t_j2000_s,
        ))
    }

    /// Slant ionospheric delay variance (m^2) at `tJ2000S` under an explicit
    /// [`SbasIonoVarianceModel`]. The grid points, the weights and the cases without a
    /// variance are those of `slantVarianceM2`.
    #[wasm_bindgen(js_name = slantVarianceWithModelM2)]
    pub fn slant_variance_with_model_m2(
        &self,
        receiver: &JsWgs84Geodetic,
        elevation_rad: f64,
        azimuth_rad: f64,
        frequency_hz: f64,
        t_j2000_s: f64,
        #[wasm_bindgen(unchecked_param_type = "SbasIonoVarianceModel")] model: f64,
    ) -> Result<Option<f64>, JsValue> {
        let rx = receiver.to_core()?;
        let model = parse_variance_model_num(model, "model")?;
        Ok(self.inner.borrow().slant_variance_m2_with_model(
            rx,
            elevation_rad,
            azimuth_rad,
            frequency_hz,
            t_j2000_s,
            model,
        ))
    }

    /// RTCA DO-229D Appendix A §A.4.4.10.2 slant ionospheric delay variance (m^2), without an
    /// epoch and whatever `varianceModel` is. The grid points and weights are those of
    /// `slantDelayM`.
    ///
    /// `undefined` where `slantDelayM` gives no delay for another reason than its size, where
    /// a point that is used has no GIVE variance, or where the variance is beyond the range of
    /// a double.
    #[wasm_bindgen(js_name = slantVarianceDo229M2)]
    pub fn slant_variance_do229_m2(
        &self,
        receiver: &JsWgs84Geodetic,
        elevation_rad: f64,
        azimuth_rad: f64,
        frequency_hz: f64,
    ) -> Result<Option<f64>, JsValue> {
        let rx = receiver.to_core()?;
        Ok(self.inner.borrow().slant_variance_do229_m2(
            rx,
            elevation_rad,
            azimuth_rad,
            frequency_hz,
        ))
    }
}

// The unassigned PRN-mask correction counts `SbasCorrectionStore` reports.
// `wasm-pack` writes this into both `sidereon.d.ts` targets;
// `types/sidereon-extra.d.ts` re-exports it.
#[wasm_bindgen(typescript_custom_section)]
const TS_SBAS_DEFINITIONS: &str = r#"
export type SbasIonoVarianceModelLike =
  | SbasIonoVarianceModel
  | "rtklibAgeScaled"
  | "do229";

export interface SbasIgpRecord {
  latDeg: number;
  lonDeg: number;
  verticalDelayM: number;
  giveVarianceM2: number | null;
  t0J2000S: number;
}

export interface SbasUnavailableIgpRecord {
  latDeg: number;
  lonDeg: number;
  verticalDelay: number;
  givei: number;
  reason: "doNotUse" | "notMonitored";
}

export interface SbasIonoGridPlain {
  iodi: number;
  varianceModel: "rtklibAgeScaled" | "do229";
  igps: SbasIgpRecord[];
  unavailableIgps: SbasUnavailableIgpRecord[];
}

/**
 * Corrections a GEO addressed to one PRN-mask number that names no satellite
 * held here. `count` is exact.
 */
export interface SbasUnassignedMaskCorrections {
  maskNumber: number;
  count: bigint;
}
"#;
