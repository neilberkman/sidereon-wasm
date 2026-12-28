//! Galileo HAS MT1 correction payload codec, validated mask context, sentinels,
//! and timing helpers from `sidereon::has`.

use std::str::FromStr;

use serde::{Deserialize, Serialize};
use sidereon::has::{
    self as core_has, HasClockBlock, HasClockCorrection, HasClockSystem, HasCodeBias,
    HasCodeBiasBlock, HasGnssMask, HasMaskBlock, HasMt1Context as CoreHasMt1Context, HasMt1Header,
    HasMt1Message, HasOrbitBlock, HasOrbitCorrection, HasPhaseBias, HasPhaseBiasBlock,
    HasPhaseBiasConversion,
};
use sidereon_core::{GnssSatelliteId, GnssSystem};
use wasm_bindgen::prelude::*;

use crate::error::{engine_error, type_error, u16_arg, u8_arg};
use crate::frames::GnssWeekTow;

fn to_js<T: Serialize>(value: &T) -> Result<JsValue, JsValue> {
    value
        .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
        .map_err(|e| engine_error(format!("failed to serialize HAS value: {e}")))
}

fn system_label(system: GnssSystem) -> &'static str {
    system.as_str()
}

fn parse_system(label: &str) -> Result<GnssSystem, JsValue> {
    match label.trim().to_ascii_uppercase().as_str() {
        "G" | "GPS" => Ok(GnssSystem::Gps),
        "R" | "GLO" | "GLONASS" => Ok(GnssSystem::Glonass),
        "E" | "GAL" | "GALILEO" => Ok(GnssSystem::Galileo),
        "C" | "BDS" | "BEIDOU" => Ok(GnssSystem::BeiDou),
        "J" | "QZSS" => Ok(GnssSystem::Qzss),
        "I" | "IRNSS" | "NAVIC" => Ok(GnssSystem::Navic),
        "S" | "SBAS" => Ok(GnssSystem::Sbas),
        other => Err(type_error(&format!("unknown GNSS system {other:?}"))),
    }
}

fn parse_sat(token: &str) -> Result<GnssSatelliteId, JsValue> {
    GnssSatelliteId::from_str(token)
        .map_err(|e| type_error(&format!("invalid satellite token {token:?}: {e}")))
}

fn core_err(error: sidereon_core::Error) -> JsValue {
    crate::core_error::core_error_js(&error)
}

// ── sentinels and helper functions ──────────────────────────────────────────

/// HAS orbit delta radial invalid / not available sentinel (`-4096`).
#[wasm_bindgen(js_name = HAS_ORBIT_RADIAL_INVALID)]
pub fn has_orbit_radial_invalid() -> i16 {
    core_has::HAS_ORBIT_RADIAL_INVALID
}

/// HAS orbit delta along-track and cross-track invalid / not available sentinel (`-2048`).
#[wasm_bindgen(js_name = HAS_ORBIT_ALONG_CROSS_INVALID)]
pub fn has_orbit_along_cross_invalid() -> i16 {
    core_has::HAS_ORBIT_ALONG_CROSS_INVALID
}

/// HAS clock delta data unavailable sentinel (`-4096`).
#[wasm_bindgen(js_name = HAS_CLOCK_INVALID)]
pub fn has_clock_invalid() -> i16 {
    core_has::HAS_CLOCK_INVALID
}

/// HAS clock delta satellite shall not be used sentinel (`+4095`).
#[wasm_bindgen(js_name = HAS_CLOCK_DO_NOT_USE)]
pub fn has_clock_do_not_use() -> i16 {
    core_has::HAS_CLOCK_DO_NOT_USE
}

/// HAS code-bias invalid / not available sentinel (`-1024`).
#[wasm_bindgen(js_name = HAS_CODE_BIAS_INVALID)]
pub fn has_code_bias_invalid() -> i16 {
    core_has::HAS_CODE_BIAS_INVALID
}

/// HAS phase-bias invalid / not available sentinel (`-1024`).
#[wasm_bindgen(js_name = HAS_PHASE_BIAS_INVALID)]
pub fn has_phase_bias_invalid() -> i16 {
    core_has::HAS_PHASE_BIAS_INVALID
}

/// Delta clock multiplier scaling factor (`1`, `2`, `3`, or `4`) for a 2-bit
/// index.
#[wasm_bindgen(js_name = dcmMultiplier)]
pub fn dcm_multiplier(value: f64) -> Result<f64, JsValue> {
    let value = u8_arg(value, "value")?;
    Ok(core_has::dcm_multiplier(value))
}

/// Resolve an HAS MT1 time-of-hour (`tohS`, in `0..=3599`) to a J2000 epoch in
/// seconds using the GST reception week and time of week.
#[wasm_bindgen(js_name = hasMt1ReferenceJ2000S)]
pub fn has_mt1_reference_j2000_s(reception_gst: &GnssWeekTow, toh_s: f64) -> Result<f64, JsValue> {
    let toh_s = u16_arg(toh_s, "tohS")?;
    core_has::has_mt1_reference_j2000_s(reception_gst.core(), toh_s).map_err(core_err)
}

/// HAS validity interval in seconds for a 4-bit validity-interval index, or
/// `undefined` for reserved indices.
#[wasm_bindgen(js_name = hasValidityIntervalS)]
pub fn has_validity_interval_s(index: f64) -> Result<Option<f64>, JsValue> {
    let index = u8_arg(index, "index")?;
    Ok(core_has::has_validity_interval_s(index))
}

// ── serde mirror structs ────────────────────────────────────────────────────

#[derive(Serialize, Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
pub(crate) struct HasMt1HeaderJs {
    toh_s: u16,
    mask: bool,
    orbit: bool,
    clock_full_set: bool,
    clock_subset: bool,
    code_bias: bool,
    phase_bias: bool,
    reserved: u8,
    mask_id: u8,
    iod_set_id: u8,
}

impl From<HasMt1Header> for HasMt1HeaderJs {
    fn from(h: HasMt1Header) -> Self {
        Self {
            toh_s: h.toh_s,
            mask: h.mask,
            orbit: h.orbit,
            clock_full_set: h.clock_full_set,
            clock_subset: h.clock_subset,
            code_bias: h.code_bias,
            phase_bias: h.phase_bias,
            reserved: h.reserved,
            mask_id: h.mask_id,
            iod_set_id: h.iod_set_id,
        }
    }
}

impl From<&HasMt1HeaderJs> for HasMt1Header {
    fn from(h: &HasMt1HeaderJs) -> Self {
        Self {
            toh_s: h.toh_s,
            mask: h.mask,
            orbit: h.orbit,
            clock_full_set: h.clock_full_set,
            clock_subset: h.clock_subset,
            code_bias: h.code_bias,
            phase_bias: h.phase_bias,
            reserved: h.reserved,
            mask_id: h.mask_id,
            iod_set_id: h.iod_set_id,
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
pub(crate) struct HasGnssMaskJs {
    system: String,
    satellites: Vec<u8>,
    signals: Vec<u8>,
    #[serde(default)]
    cell_mask: Option<Vec<bool>>,
    nav_message: u8,
}

impl From<&HasGnssMask> for HasGnssMaskJs {
    fn from(m: &HasGnssMask) -> Self {
        Self {
            system: system_label(m.system).to_string(),
            satellites: m.satellites.clone(),
            signals: m.signals.clone(),
            cell_mask: m.cell_mask.clone(),
            nav_message: m.nav_message,
        }
    }
}

impl HasGnssMaskJs {
    fn to_core(&self) -> Result<HasGnssMask, JsValue> {
        Ok(HasGnssMask {
            system: parse_system(&self.system)?,
            satellites: self.satellites.clone(),
            signals: self.signals.clone(),
            cell_mask: self.cell_mask.clone(),
            nav_message: self.nav_message,
        })
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
pub(crate) struct HasMaskBlockJs {
    systems: Vec<HasGnssMaskJs>,
    reserved: u8,
}

impl From<&HasMaskBlock> for HasMaskBlockJs {
    fn from(b: &HasMaskBlock) -> Self {
        Self {
            systems: b.systems.iter().map(HasGnssMaskJs::from).collect(),
            reserved: b.reserved,
        }
    }
}

impl HasMaskBlockJs {
    fn to_core(&self) -> Result<HasMaskBlock, JsValue> {
        Ok(HasMaskBlock {
            systems: self
                .systems
                .iter()
                .map(HasGnssMaskJs::to_core)
                .collect::<Result<Vec<_>, _>>()?,
            reserved: self.reserved,
        })
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
pub(crate) struct HasOrbitCorrectionJs {
    sat: String,
    nav_message: u8,
    iode: u32,
    #[serde(default)]
    radial_m: Option<f64>,
    #[serde(default)]
    along_m: Option<f64>,
    #[serde(default)]
    cross_m: Option<f64>,
}

impl From<&HasOrbitCorrection> for HasOrbitCorrectionJs {
    fn from(r: &HasOrbitCorrection) -> Self {
        Self {
            sat: r.sat.to_string(),
            nav_message: r.nav_message,
            iode: r.iode,
            radial_m: r.radial_m,
            along_m: r.along_m,
            cross_m: r.cross_m,
        }
    }
}

impl HasOrbitCorrectionJs {
    fn to_core(&self) -> Result<HasOrbitCorrection, JsValue> {
        Ok(HasOrbitCorrection {
            sat: parse_sat(&self.sat)?,
            nav_message: self.nav_message,
            iode: self.iode,
            radial_m: self.radial_m,
            along_m: self.along_m,
            cross_m: self.cross_m,
        })
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
pub(crate) struct HasOrbitBlockJs {
    validity_interval: u8,
    records: Vec<HasOrbitCorrectionJs>,
}

impl From<&HasOrbitBlock> for HasOrbitBlockJs {
    fn from(b: &HasOrbitBlock) -> Self {
        Self {
            validity_interval: b.validity_interval,
            records: b.records.iter().map(HasOrbitCorrectionJs::from).collect(),
        }
    }
}

impl HasOrbitBlockJs {
    fn to_core(&self) -> Result<HasOrbitBlock, JsValue> {
        Ok(HasOrbitBlock {
            validity_interval: self.validity_interval,
            records: self
                .records
                .iter()
                .map(HasOrbitCorrectionJs::to_core)
                .collect::<Result<Vec<_>, _>>()?,
        })
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
pub(crate) struct HasClockSystemJs {
    system: String,
    multiplier_index: u8,
}

impl From<&HasClockSystem> for HasClockSystemJs {
    fn from(s: &HasClockSystem) -> Self {
        Self {
            system: system_label(s.system).to_string(),
            multiplier_index: s.multiplier_index,
        }
    }
}

impl HasClockSystemJs {
    fn to_core(&self) -> Result<HasClockSystem, JsValue> {
        Ok(HasClockSystem {
            system: parse_system(&self.system)?,
            multiplier_index: self.multiplier_index,
        })
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
pub(crate) struct HasClockCorrectionJs {
    sat: String,
    nav_message: u8,
    #[serde(default)]
    correction_m: Option<f64>,
    #[serde(default)]
    do_not_use: bool,
}

impl From<&HasClockCorrection> for HasClockCorrectionJs {
    fn from(r: &HasClockCorrection) -> Self {
        Self {
            sat: r.sat.to_string(),
            nav_message: r.nav_message,
            correction_m: r.correction_m,
            do_not_use: r.do_not_use,
        }
    }
}

impl HasClockCorrectionJs {
    fn to_core(&self) -> Result<HasClockCorrection, JsValue> {
        Ok(HasClockCorrection {
            sat: parse_sat(&self.sat)?,
            nav_message: self.nav_message,
            correction_m: self.correction_m,
            do_not_use: self.do_not_use,
        })
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
pub(crate) struct HasClockBlockJs {
    validity_interval: u8,
    systems: Vec<HasClockSystemJs>,
    records: Vec<HasClockCorrectionJs>,
}

impl From<&HasClockBlock> for HasClockBlockJs {
    fn from(b: &HasClockBlock) -> Self {
        Self {
            validity_interval: b.validity_interval,
            systems: b.systems.iter().map(HasClockSystemJs::from).collect(),
            records: b.records.iter().map(HasClockCorrectionJs::from).collect(),
        }
    }
}

impl HasClockBlockJs {
    fn to_core(&self) -> Result<HasClockBlock, JsValue> {
        Ok(HasClockBlock {
            validity_interval: self.validity_interval,
            systems: self
                .systems
                .iter()
                .map(HasClockSystemJs::to_core)
                .collect::<Result<Vec<_>, _>>()?,
            records: self
                .records
                .iter()
                .map(HasClockCorrectionJs::to_core)
                .collect::<Result<Vec<_>, _>>()?,
        })
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
pub(crate) struct HasCodeBiasJs {
    sat: String,
    signal_id: u8,
    #[serde(default)]
    bias_m: Option<f64>,
}

impl From<&HasCodeBias> for HasCodeBiasJs {
    fn from(r: &HasCodeBias) -> Self {
        Self {
            sat: r.sat.to_string(),
            signal_id: r.signal_id,
            bias_m: r.bias_m,
        }
    }
}

impl HasCodeBiasJs {
    fn to_core(&self) -> Result<HasCodeBias, JsValue> {
        Ok(HasCodeBias {
            sat: parse_sat(&self.sat)?,
            signal_id: self.signal_id,
            bias_m: self.bias_m,
        })
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
pub(crate) struct HasCodeBiasBlockJs {
    validity_interval: u8,
    records: Vec<HasCodeBiasJs>,
}

impl From<&HasCodeBiasBlock> for HasCodeBiasBlockJs {
    fn from(b: &HasCodeBiasBlock) -> Self {
        Self {
            validity_interval: b.validity_interval,
            records: b.records.iter().map(HasCodeBiasJs::from).collect(),
        }
    }
}

impl HasCodeBiasBlockJs {
    fn to_core(&self) -> Result<HasCodeBiasBlock, JsValue> {
        Ok(HasCodeBiasBlock {
            validity_interval: self.validity_interval,
            records: self
                .records
                .iter()
                .map(HasCodeBiasJs::to_core)
                .collect::<Result<Vec<_>, _>>()?,
        })
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
pub(crate) struct HasPhaseBiasJs {
    sat: String,
    signal_id: u8,
    #[serde(default)]
    bias_cycles: Option<f64>,
    discontinuity_indicator: u8,
}

impl From<&HasPhaseBias> for HasPhaseBiasJs {
    fn from(r: &HasPhaseBias) -> Self {
        Self {
            sat: r.sat.to_string(),
            signal_id: r.signal_id,
            bias_cycles: r.bias_cycles,
            discontinuity_indicator: r.discontinuity_indicator,
        }
    }
}

impl HasPhaseBiasJs {
    fn to_core(&self) -> Result<HasPhaseBias, JsValue> {
        Ok(HasPhaseBias {
            sat: parse_sat(&self.sat)?,
            signal_id: self.signal_id,
            bias_cycles: self.bias_cycles,
            discontinuity_indicator: self.discontinuity_indicator,
        })
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
pub(crate) struct HasPhaseBiasBlockJs {
    validity_interval: u8,
    records: Vec<HasPhaseBiasJs>,
}

impl From<&HasPhaseBiasBlock> for HasPhaseBiasBlockJs {
    fn from(b: &HasPhaseBiasBlock) -> Self {
        Self {
            validity_interval: b.validity_interval,
            records: b.records.iter().map(HasPhaseBiasJs::from).collect(),
        }
    }
}

impl HasPhaseBiasBlockJs {
    fn to_core(&self) -> Result<HasPhaseBiasBlock, JsValue> {
        Ok(HasPhaseBiasBlock {
            validity_interval: self.validity_interval,
            records: self
                .records
                .iter()
                .map(HasPhaseBiasJs::to_core)
                .collect::<Result<Vec<_>, _>>()?,
        })
    }
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum HasPhaseBiasConversionJs {
    #[serde(rename_all = "camelCase")]
    Available {
        bias_m: f64,
        frequency_hz: f64,
    },
    TransmittedUnavailable,
    UnknownSignal,
    InvalidInput,
}

impl From<HasPhaseBiasConversion> for HasPhaseBiasConversionJs {
    fn from(value: HasPhaseBiasConversion) -> Self {
        match value {
            HasPhaseBiasConversion::Available {
                bias_m,
                frequency_hz,
            } => Self::Available {
                bias_m,
                frequency_hz,
            },
            HasPhaseBiasConversion::TransmittedUnavailable => Self::TransmittedUnavailable,
            HasPhaseBiasConversion::UnknownSignal => Self::UnknownSignal,
            HasPhaseBiasConversion::InvalidInput => Self::InvalidInput,
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
pub(crate) struct HasMt1MessageJs {
    header: HasMt1HeaderJs,
    #[serde(default)]
    mask: Option<HasMaskBlockJs>,
    #[serde(default)]
    orbit: Option<HasOrbitBlockJs>,
    #[serde(default)]
    clock_full_set: Option<HasClockBlockJs>,
    #[serde(default)]
    clock_subset: Option<HasClockBlockJs>,
    #[serde(default)]
    code_bias: Option<HasCodeBiasBlockJs>,
    #[serde(default)]
    phase_bias: Option<HasPhaseBiasBlockJs>,
    #[serde(default)]
    padding_bits: Vec<bool>,
}

impl From<&HasMt1Message> for HasMt1MessageJs {
    fn from(m: &HasMt1Message) -> Self {
        Self {
            header: m.header.into(),
            mask: m.mask.as_ref().map(HasMaskBlockJs::from),
            orbit: m.orbit.as_ref().map(HasOrbitBlockJs::from),
            clock_full_set: m.clock_full_set.as_ref().map(HasClockBlockJs::from),
            clock_subset: m.clock_subset.as_ref().map(HasClockBlockJs::from),
            code_bias: m.code_bias.as_ref().map(HasCodeBiasBlockJs::from),
            phase_bias: m.phase_bias.as_ref().map(HasPhaseBiasBlockJs::from),
            padding_bits: m.padding_bits.clone(),
        }
    }
}

impl HasMt1MessageJs {
    pub(crate) fn to_core(&self) -> Result<HasMt1Message, JsValue> {
        Ok(HasMt1Message {
            header: (&self.header).into(),
            mask: self
                .mask
                .as_ref()
                .map(HasMaskBlockJs::to_core)
                .transpose()?,
            orbit: self
                .orbit
                .as_ref()
                .map(HasOrbitBlockJs::to_core)
                .transpose()?,
            clock_full_set: self
                .clock_full_set
                .as_ref()
                .map(HasClockBlockJs::to_core)
                .transpose()?,
            clock_subset: self
                .clock_subset
                .as_ref()
                .map(HasClockBlockJs::to_core)
                .transpose()?,
            code_bias: self
                .code_bias
                .as_ref()
                .map(HasCodeBiasBlockJs::to_core)
                .transpose()?,
            phase_bias: self
                .phase_bias
                .as_ref()
                .map(HasPhaseBiasBlockJs::to_core)
                .transpose()?,
            padding_bits: self.padding_bits.clone(),
        })
    }
}

pub(crate) fn message_from_js(value: JsValue) -> Result<HasMt1Message, JsValue> {
    let parsed: HasMt1MessageJs = crate::decode::from_value(value)
        .map_err(|e| type_error(&format!("invalid HasMt1Message: {e}")))?;
    parsed.to_core()
}

/// Convert one HAS phase-bias record's cycles to metres using its carrier
/// frequency, reporting conversion status.
#[wasm_bindgen(js_name = hasPhaseBiasConversion, unchecked_return_type = "HasPhaseBiasConversion")]
pub fn has_phase_bias_conversion(
    #[wasm_bindgen(unchecked_param_type = "HasPhaseBias")] phase_bias: JsValue,
) -> Result<JsValue, JsValue> {
    let parsed: HasPhaseBiasJs = crate::decode::from_value(phase_bias)
        .map_err(|e| type_error(&format!("invalid HasPhaseBias: {e}")))?;
    let core = parsed.to_core()?;
    to_js(&HasPhaseBiasConversionJs::from(core.conversion()))
}

/// Convert one HAS phase-bias record to metres, or `undefined` when unavailable,
/// unknown signal, or non-finite.
#[wasm_bindgen(js_name = hasPhaseBiasM)]
pub fn has_phase_bias_m(
    #[wasm_bindgen(unchecked_param_type = "HasPhaseBias")] phase_bias: JsValue,
) -> Result<Option<f64>, JsValue> {
    let parsed: HasPhaseBiasJs = crate::decode::from_value(phase_bias)
        .map_err(|e| type_error(&format!("invalid HasPhaseBias: {e}")))?;
    Ok(parsed.to_core()?.bias_m())
}

/// Immutable validated HAS MT1 mask context yielded by decoding an inline mask
/// block.
#[wasm_bindgen]
#[derive(Clone, PartialEq, Eq)]
pub struct HasMt1Context {
    inner: CoreHasMt1Context,
}

#[wasm_bindgen]
impl HasMt1Context {
    /// Internal clone bridge used by postbuild adapters so calls do not consume
    /// caller handles.
    #[doc(hidden)]
    #[wasm_bindgen(js_name = __cloneHandle, skip_typescript)]
    pub fn __clone_handle(&self) -> Self {
        self.clone()
    }

    /// Mask identifier (5-bit, `0..=31`).
    #[wasm_bindgen(getter, js_name = maskId)]
    pub fn mask_id(&self) -> u8 {
        self.inner.mask_id()
    }

    /// IOD set identifier (5-bit, `0..=31`).
    #[wasm_bindgen(getter, js_name = iodSetId)]
    pub fn iod_set_id(&self) -> u8 {
        self.inner.iod_set_id()
    }

    /// Validated mask block.
    #[wasm_bindgen(getter, unchecked_return_type = "HasMaskBlock")]
    pub fn mask(&self) -> Result<JsValue, JsValue> {
        to_js(&HasMaskBlockJs::from(self.inner.mask()))
    }

    /// Value comparison against another `HasMt1Context`.
    pub fn equals(&self, other: &HasMt1Context) -> bool {
        self.inner == other.inner
    }
}

/// Result of [`decodeHasMt1WithContext`]: the decoded message and any newly
/// validated mask context yielded by an inline mask block.
#[wasm_bindgen]
pub struct HasMt1DecodeResult {
    message: HasMt1Message,
    context: Option<CoreHasMt1Context>,
}

#[wasm_bindgen]
impl HasMt1DecodeResult {
    /// Decoded HAS MT1 message.
    #[wasm_bindgen(getter, unchecked_return_type = "HasMt1Message")]
    pub fn message(&self) -> Result<JsValue, JsValue> {
        to_js(&HasMt1MessageJs::from(&self.message))
    }

    /// Newly validated mask context if the decoded message carried an inline
    /// mask block, or `undefined` otherwise.
    #[wasm_bindgen(getter)]
    pub fn context(&self) -> Option<HasMt1Context> {
        self.context.as_ref().map(|inner| HasMt1Context {
            inner: inner.clone(),
        })
    }
}

/// Decode one recovered Galileo HAS MT1 payload with an inline mask block.
#[wasm_bindgen(js_name = decodeHasMt1, unchecked_return_type = "HasMt1Message")]
pub fn decode_has_mt1(body: &[u8]) -> Result<JsValue, JsValue> {
    let message = HasMt1Message::decode(body).map_err(core_err)?;
    to_js(&HasMt1MessageJs::from(&message))
}

/// Decode one recovered Galileo HAS MT1 payload, using an optional prior
/// validated [`HasMt1Context`] when the message omits an inline mask block.
#[wasm_bindgen(js_name = decodeHasMt1WithContext)]
pub fn decode_has_mt1_with_context(
    body: &[u8],
    context: Option<HasMt1Context>,
) -> Result<HasMt1DecodeResult, JsValue> {
    let ctx_ref = context.as_ref().map(|c| &c.inner);
    let (message, yielded) = HasMt1Message::decode_with_context(body, ctx_ref).map_err(core_err)?;
    Ok(HasMt1DecodeResult {
        message,
        context: yielded,
    })
}

/// Encode a Galileo HAS MT1 message with an inline mask block into payload bytes.
#[wasm_bindgen(js_name = encodeHasMt1)]
pub fn encode_has_mt1(
    #[wasm_bindgen(unchecked_param_type = "HasMt1MessageInput")] message: JsValue,
) -> Result<Vec<u8>, JsValue> {
    let message = message_from_js(message)?;
    message.encode().map_err(core_err)
}

/// Encode a Galileo HAS MT1 message into payload bytes, using an optional prior
/// validated [`HasMt1Context`] when the message omits an inline mask block.
#[wasm_bindgen(js_name = encodeHasMt1WithContext)]
pub fn encode_has_mt1_with_context(
    #[wasm_bindgen(unchecked_param_type = "HasMt1MessageInput")] message: JsValue,
    context: Option<HasMt1Context>,
) -> Result<Vec<u8>, JsValue> {
    let message = message_from_js(message)?;
    let ctx_ref = context.as_ref().map(|c| &c.inner);
    message.encode_with_context(ctx_ref).map_err(core_err)
}

#[wasm_bindgen(typescript_custom_section)]
const TS_HAS: &str = r#"
export interface HasMt1Header {
    tohS: number;
    mask: boolean;
    orbit: boolean;
    clockFullSet: boolean;
    clockSubset: boolean;
    codeBias: boolean;
    phaseBias: boolean;
    reserved: number;
    maskId: number;
    iodSetId: number;
}

export interface HasGnssMask {
    system: string;
    satellites: number[];
    signals: number[];
    cellMask?: boolean[] | null;
    navMessage: number;
}

export interface HasMaskBlock {
    systems: HasGnssMask[];
    reserved: number;
}

export interface HasOrbitCorrection {
    sat: string;
    navMessage: number;
    iode: number;
    radialM?: number | null;
    alongM?: number | null;
    crossM?: number | null;
}

export interface HasOrbitBlock {
    validityInterval: number;
    records: HasOrbitCorrection[];
}

export interface HasClockSystem {
    system: string;
    multiplierIndex: number;
}

export interface HasClockCorrection {
    sat: string;
    navMessage: number;
    correctionM?: number | null;
    doNotUse?: boolean;
}

export interface HasClockBlock {
    validityInterval: number;
    systems: HasClockSystem[];
    records: HasClockCorrection[];
}

export interface HasClockCorrectionInput extends Omit<HasClockCorrection, "doNotUse"> {
    doNotUse?: boolean | null;
}

export interface HasClockBlockInput extends Omit<HasClockBlock, "records"> {
    records: HasClockCorrectionInput[];
}

export interface HasCodeBias {
    sat: string;
    signalId: number;
    biasM?: number | null;
}

export interface HasCodeBiasBlock {
    validityInterval: number;
    records: HasCodeBias[];
}

export interface HasPhaseBias {
    sat: string;
    signalId: number;
    biasCycles?: number | null;
    discontinuityIndicator: number;
}

export interface HasPhaseBiasBlock {
    validityInterval: number;
    records: HasPhaseBias[];
}

export type HasPhaseBiasConversion =
    | { kind: "available"; biasM: number; frequencyHz: number }
    | { kind: "transmittedUnavailable" }
    | { kind: "unknownSignal" }
    | { kind: "invalidInput" };

export interface HasMt1Message {
    header: HasMt1Header;
    mask?: HasMaskBlock | null;
    orbit?: HasOrbitBlock | null;
    clockFullSet?: HasClockBlock | null;
    clockSubset?: HasClockBlock | null;
    codeBias?: HasCodeBiasBlock | null;
    phaseBias?: HasPhaseBiasBlock | null;
    paddingBits?: boolean[];
}

export interface HasMt1MessageInput extends Omit<HasMt1Message, "clockFullSet" | "clockSubset" | "paddingBits"> {
    clockFullSet?: HasClockBlockInput | null;
    clockSubset?: HasClockBlockInput | null;
    paddingBits?: boolean[] | null;
}
"#;
