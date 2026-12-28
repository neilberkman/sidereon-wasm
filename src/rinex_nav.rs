//! RINEX navigation parsing: typed broadcast records, broadcast-orbit/clock
//! evaluation, GLONASS state vectors, header ionosphere coefficients, and the
//! default broadcast ephemeris store. Mirrors the core `rinex::nav` surface.

use serde::Serialize;
use wasm_bindgen::prelude::*;

use sidereon_core::ephemeris::{
    cnav_ura_ned_m as core_cnav_ura_ned_m, cnav_ura_nominal_m as core_cnav_ura_nominal_m,
    is_beidou_geo, satellite_position_ecef, satellite_state, satellite_state_cnav,
    BeidouSppSignal as CoreBeidouSppSignal, BroadcastEphemeris as CoreBroadcastStore,
    BroadcastGroupDelayTerm, BroadcastGroupDelays, BroadcastIssue, BroadcastRecord,
    BroadcastSelectionPolicy as CoreBroadcastSelectionPolicy, ClockPolynomial, CnavParameters,
    CnavRates, CnavSignal as CoreCnavSignal, GlonassRecord, IonoCorrections, KeplerianElements,
    KlobucharAlphaBeta, NavMessage as CoreNavMessage, SatelliteState,
};
use sidereon_core::positioning::RinexSppAssemblySource;
use sidereon_core::prelude::EphemerisSource;
use sidereon_core::rinex::nav::{
    encode_nav, parse_glonass, parse_iono_corrections, parse_leap_seconds, parse_nav,
    parse_nav_lenient, parse_sbas, BeidouCnavFields as CoreBeidouCnavFields,
    BeidouSatelliteType as CoreBeidouSatelliteType,
    ModernBroadcastRecord as CoreModernBroadcastRecord, ModernNavMessage as CoreModernNavMessage,
    ModernNavParameters as CoreModernNavParameters, NavEntry, NavEpoch as CoreNavEpoch, NavFile,
    NavHeader, NavItem, NavMessagePreference as CoreNavMessagePreference, NavParse as CoreNavParse,
    NavVersion, NavicL1Fields as CoreNavicL1Fields, SbasRecord,
    SkippedNavBlock as CoreSkippedNavBlock,
};
use sidereon_core::sbas::IssueAwareBroadcast;
use sidereon_core::{
    astro::time::{GnssWeekTow, TimeScale as CoreTimeScale},
    constants::C_M_S,
    GnssSatelliteId,
};
use std::{str::FromStr, sync::Arc};

use crate::core_error::core_error_js;
use crate::ephemeris_source::parse_satellite;
use crate::error::{
    engine_error, enum_arg, i32_arg, index_arg, range_error, reject_unknown_keys, require_finite,
    to_plain_js, type_error, u16_arg, u32_arg, u8_arg, utf8_text,
};
use crate::frames::{time_scale_arg, ExactEpochQueryValue, RtklibEpoch, TimeScale};
use crate::gnss::GnssSystem;

#[wasm_bindgen(typescript_custom_section)]
const TS_RINEX_NAV_V47: &str = r#"
export interface SbasPositionClock {
  positionM: [number, number, number];
  clockS: number;
}

export interface RinexNavEpoch {
  year: number;
  month: number;
  day: number;
  hour: number;
  minute: number;
  second: number;
}

export interface RinexSystemTimeOffset {
  /** `null` where the frame states only the system. */
  satellite: string | null;
  /** The letter of the system. */
  system: string;
  messageToken: string;
  referenceEpoch: RinexNavEpoch;
  offsetCode: string;
  sbasId: string | null;
  utcId: string | null;
  transmissionTimeSow: number;
  knownTransmissionTimeSow: number | null;
  a0S: number;
  a1SS: number | null;
  a2SS2: number | null;
}

export interface RinexEarthOrientation {
  /** `null` where the frame states only the system. */
  satellite: string | null;
  /** The letter of the system. */
  system: string;
  messageToken: string;
  referenceEpoch: RinexNavEpoch;
  xp: [number | null, number | null, number | null];
  yp: [number | null, number | null, number | null];
  transmissionTimeSow: number;
  knownTransmissionTimeSow: number | null;
  dut1: [number | null, number | null, number | null];
}

export interface ModernNavWeekTowInput {
  scale?: TimeScale | null;
  week: number;
  towS: number;
}

export interface ModernNavWeekTow {
  readonly scale: TimeScale;
  readonly week: number;
  readonly towS: number;
}

export interface KeplerianElementsInput {
  sqrtA: number;
  e: number;
  i0: number;
  omega0: number;
  omega: number;
  m0: number;
  deltaN: number;
  idot: number;
  omegaDot: number;
  cuc: number;
  cus: number;
  crc: number;
  crs: number;
  cic: number;
  cis: number;
  toeSow: number;
}

export interface ClockPolynomialInput {
  af0: number;
  af1: number;
  af2: number;
  tocSow: number;
}

export interface BeidouCnavParametersInput {
  kind: "beidou";
  satelliteType?: BeidouSatelliteType | null;
  topSow?: number | null;
  sisai?: [number | null, number | null, number | null, number | null] | null;
  sismai?: number | null;
  integrity?: number | null;
  iscB1cdS?: number | null;
  iscB2adS?: number | null;
  tgdB1cpS?: number | null;
  tgdB2apS?: number | null;
  tgdB2biS?: number | null;
  iode?: number | null;
  iodc?: number | null;
}

export interface NavicL1ParametersInput {
  kind: "navic";
  iodec?: number | null;
  urai?: number | null;
  rsf?: number | null;
  tgdL1pL5S?: number | null;
  tgdSL5S?: number | null;
  iscSL1pS?: number | null;
  iscL1dL1pS?: number | null;
  iscL1pSS?: number | null;
  iscL1dSS?: number | null;
}

export type ModernNavParametersInput = BeidouCnavParametersInput | NavicL1ParametersInput;

export interface BeidouCnavParametersValue {
  readonly kind: "beidou";
  readonly satelliteType: BeidouSatelliteType | null;
  readonly topSow: number | null;
  readonly sisai: [number | null, number | null, number | null, number | null];
  readonly sismai: number | null;
  readonly integrity: number | null;
  readonly iscB1cdS: number | null;
  readonly iscB2adS: number | null;
  readonly tgdB1cpS: number | null;
  readonly tgdB2apS: number | null;
  readonly tgdB2biS: number | null;
  readonly iode: number | null;
  readonly iodc: number | null;
}

export interface NavicL1ParametersValue {
  readonly kind: "navic";
  readonly iodec: number | null;
  readonly urai: number | null;
  readonly rsf: number | null;
  readonly tgdL1pL5S: number | null;
  readonly tgdSL5S: number | null;
  readonly iscSL1pS: number | null;
  readonly iscL1dL1pS: number | null;
  readonly iscL1pSS: number | null;
  readonly iscL1dSS: number | null;
}

export type ModernNavParametersValue = BeidouCnavParametersValue | NavicL1ParametersValue;

export interface ModernBroadcastRecordInput {
  satellite: string;
  message: ModernNavMessage;
  clockEpoch: RinexNavEpoch;
  toc: ModernNavWeekTowInput;
  toe: ModernNavWeekTowInput;
  elements: KeplerianElementsInput;
  clock: ClockPolynomialInput;
  adotMS?: number | null;
  deltaNDotRadS2?: number | null;
  health?: number | null;
  statedTransmissionTimeSow?: number | null;
  parameters: ModernNavParametersInput;
}
"#;

/// Policy selecting which broadcast record [`BroadcastEphemeris`] uses for a
/// satellite at a query epoch.
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BroadcastSelectionPolicy {
    /// RTKLIB nearest-reference selection (`seleph` / `selgeph` / `selseph`).
    RtklibNearestReference = 0,
    /// Skip unusable records and prefer the latest usable record transmitted by
    /// the query epoch (the default).
    LatestUsable = 1,
}

impl From<BroadcastSelectionPolicy> for CoreBroadcastSelectionPolicy {
    fn from(policy: BroadcastSelectionPolicy) -> Self {
        match policy {
            BroadcastSelectionPolicy::RtklibNearestReference => Self::RtklibNearestReference,
            BroadcastSelectionPolicy::LatestUsable => Self::LatestUsable,
        }
    }
}

impl From<CoreBroadcastSelectionPolicy> for BroadcastSelectionPolicy {
    fn from(policy: CoreBroadcastSelectionPolicy) -> Self {
        match policy {
            CoreBroadcastSelectionPolicy::RtklibNearestReference => Self::RtklibNearestReference,
            CoreBroadcastSelectionPolicy::LatestUsable => Self::LatestUsable,
            _ => Self::RtklibNearestReference,
        }
    }
}

const BROADCAST_SELECTION_POLICIES: &[BroadcastSelectionPolicy] = &[
    BroadcastSelectionPolicy::RtklibNearestReference,
    BroadcastSelectionPolicy::LatestUsable,
];

fn parse_selection_policy(value: f64) -> Result<BroadcastSelectionPolicy, JsValue> {
    enum_arg(
        value,
        "policy",
        "BroadcastSelectionPolicy",
        BROADCAST_SELECTION_POLICIES,
    )
}

/// Stable camelCase string label for a [`BroadcastSelectionPolicy`] value.
#[wasm_bindgen(js_name = broadcastSelectionPolicyLabel)]
pub fn broadcast_selection_policy_label(
    #[wasm_bindgen(unchecked_param_type = "BroadcastSelectionPolicy")] policy: f64,
) -> Result<String, JsValue> {
    Ok(match parse_selection_policy(policy)? {
        BroadcastSelectionPolicy::RtklibNearestReference => "rtklibNearestReference",
        BroadcastSelectionPolicy::LatestUsable => "latestUsable",
    }
    .to_owned())
}

/// BeiDou carrier signal selector for broadcast group delays and SPP.
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BeidouSppSignal {
    /// B1I (`C2I` / 3.02 `C1I`).
    B1i = 0,
    /// B2I (`C7I`).
    B2i = 1,
    /// B3I (`C6I`), broadcast clock datum.
    B3i = 2,
    /// B1C (legacy fallback with zero D1/D2 delay).
    B1c = 3,
    /// B1C data (`C1D`, requires BeiDou CNAV-1).
    B1cData = 4,
    /// B1C pilot (`C1P`, requires BeiDou CNAV-1 or CNAV-2).
    B1cPilot = 5,
    /// B2a data (`C5D`, requires BeiDou CNAV-2).
    B2aData = 6,
    /// B2a pilot (`C5P`, requires BeiDou CNAV-1 or CNAV-2).
    B2aPilot = 7,
    /// B2b I (`C7D`, requires BeiDou CNAV-3).
    B2bI = 8,
}

impl From<BeidouSppSignal> for CoreBeidouSppSignal {
    fn from(signal: BeidouSppSignal) -> Self {
        match signal {
            BeidouSppSignal::B1i => Self::B1i,
            BeidouSppSignal::B2i => Self::B2i,
            BeidouSppSignal::B3i => Self::B3i,
            BeidouSppSignal::B1c => Self::B1c,
            BeidouSppSignal::B1cData => Self::B1cData,
            BeidouSppSignal::B1cPilot => Self::B1cPilot,
            BeidouSppSignal::B2aData => Self::B2aData,
            BeidouSppSignal::B2aPilot => Self::B2aPilot,
            BeidouSppSignal::B2bI => Self::B2bI,
        }
    }
}

impl From<CoreBeidouSppSignal> for BeidouSppSignal {
    fn from(signal: CoreBeidouSppSignal) -> Self {
        match signal {
            CoreBeidouSppSignal::B1i => Self::B1i,
            CoreBeidouSppSignal::B2i => Self::B2i,
            CoreBeidouSppSignal::B3i => Self::B3i,
            CoreBeidouSppSignal::B1c => Self::B1c,
            CoreBeidouSppSignal::B1cData => Self::B1cData,
            CoreBeidouSppSignal::B1cPilot => Self::B1cPilot,
            CoreBeidouSppSignal::B2aData => Self::B2aData,
            CoreBeidouSppSignal::B2aPilot => Self::B2aPilot,
            CoreBeidouSppSignal::B2bI => Self::B2bI,
            _ => Self::B1i,
        }
    }
}

const BEIDOU_SPP_SIGNALS: &[BeidouSppSignal] = &[
    BeidouSppSignal::B1i,
    BeidouSppSignal::B2i,
    BeidouSppSignal::B3i,
    BeidouSppSignal::B1c,
    BeidouSppSignal::B1cData,
    BeidouSppSignal::B1cPilot,
    BeidouSppSignal::B2aData,
    BeidouSppSignal::B2aPilot,
    BeidouSppSignal::B2bI,
];

fn parse_beidou_spp_signal(value: f64, field: &str) -> Result<BeidouSppSignal, JsValue> {
    enum_arg(value, field, "BeidouSppSignal", BEIDOU_SPP_SIGNALS)
}

/// Stable label for a [`BeidouSppSignal`].
#[wasm_bindgen(js_name = beidouSppSignalLabel)]
pub fn beidou_spp_signal_label(
    #[wasm_bindgen(unchecked_param_type = "BeidouSppSignal")] signal: f64,
) -> Result<String, JsValue> {
    Ok(match parse_beidou_spp_signal(signal, "signal")? {
        BeidouSppSignal::B1i => "b1i",
        BeidouSppSignal::B2i => "b2i",
        BeidouSppSignal::B3i => "b3i",
        BeidouSppSignal::B1c => "b1c",
        BeidouSppSignal::B1cData => "b1cData",
        BeidouSppSignal::B1cPilot => "b1cPilot",
        BeidouSppSignal::B2aData => "b2aData",
        BeidouSppSignal::B2aPilot => "b2aPilot",
        BeidouSppSignal::B2bI => "b2bI",
    }
    .to_owned())
}

/// Carrier frequency in hertz for a [`BeidouSppSignal`].
#[wasm_bindgen(js_name = beidouSppSignalFrequencyHz)]
pub fn beidou_spp_signal_frequency_hz(
    #[wasm_bindgen(unchecked_param_type = "BeidouSppSignal")] signal: f64,
) -> Result<f64, JsValue> {
    Ok(CoreBeidouSppSignal::from(parse_beidou_spp_signal(signal, "signal")?).frequency_hz())
}

/// Which navigation-message generation a [`BroadcastEphemeris`] store prefers
/// when a satellite carries both legacy and modern records.
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum NavMessagePreference {
    /// Prefer legacy records and use modern CNAV/L1 records only as fallback.
    PreferLegacy = 0,
    /// Prefer modern CNAV/L1 records and use legacy records as fallback.
    PreferModern = 1,
}

const NAV_MESSAGE_PREFERENCES: &[NavMessagePreference] = &[
    NavMessagePreference::PreferLegacy,
    NavMessagePreference::PreferModern,
];

impl From<NavMessagePreference> for CoreNavMessagePreference {
    fn from(p: NavMessagePreference) -> Self {
        match p {
            NavMessagePreference::PreferLegacy => Self::PreferLegacy,
            NavMessagePreference::PreferModern => Self::PreferModern,
        }
    }
}

impl From<CoreNavMessagePreference> for NavMessagePreference {
    fn from(p: CoreNavMessagePreference) -> Self {
        match p {
            CoreNavMessagePreference::PreferLegacy => Self::PreferLegacy,
            CoreNavMessagePreference::PreferModern => Self::PreferModern,
        }
    }
}

fn parse_nav_message_preference(value: f64) -> Result<NavMessagePreference, JsValue> {
    enum_arg(
        value,
        "preference",
        "NavMessagePreference",
        NAV_MESSAGE_PREFERENCES,
    )
}

/// Stable camelCase label for a [`NavMessagePreference`].
#[wasm_bindgen(js_name = navMessagePreferenceLabel)]
pub fn nav_message_preference_label(
    #[wasm_bindgen(unchecked_param_type = "NavMessagePreference")] preference: f64,
) -> Result<String, JsValue> {
    Ok(match parse_nav_message_preference(preference)? {
        NavMessagePreference::PreferLegacy => "preferLegacy",
        NavMessagePreference::PreferModern => "preferModern",
    }
    .to_owned())
}

/// Modern RINEX 4 navigation message family (BeiDou CNAV-1/2/3 and NavIC L1).
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ModernNavMessage {
    /// BeiDou B-CNAV1 on B1C (`CNV1`).
    BeidouCnav1 = 0,
    /// BeiDou B-CNAV2 on B2a (`CNV2`).
    BeidouCnav2 = 1,
    /// BeiDou B-CNAV3 on B2b (`CNV3`).
    BeidouCnav3 = 2,
    /// NavIC L1 SPS (`L1NV`).
    NavicL1 = 3,
}

const MODERN_NAV_MESSAGES: &[ModernNavMessage] = &[
    ModernNavMessage::BeidouCnav1,
    ModernNavMessage::BeidouCnav2,
    ModernNavMessage::BeidouCnav3,
    ModernNavMessage::NavicL1,
];

impl From<ModernNavMessage> for CoreModernNavMessage {
    fn from(m: ModernNavMessage) -> Self {
        match m {
            ModernNavMessage::BeidouCnav1 => Self::BeidouCnav1,
            ModernNavMessage::BeidouCnav2 => Self::BeidouCnav2,
            ModernNavMessage::BeidouCnav3 => Self::BeidouCnav3,
            ModernNavMessage::NavicL1 => Self::NavicL1,
        }
    }
}

impl From<CoreModernNavMessage> for ModernNavMessage {
    fn from(m: CoreModernNavMessage) -> Self {
        match m {
            CoreModernNavMessage::BeidouCnav1 => Self::BeidouCnav1,
            CoreModernNavMessage::BeidouCnav2 => Self::BeidouCnav2,
            CoreModernNavMessage::BeidouCnav3 => Self::BeidouCnav3,
            CoreModernNavMessage::NavicL1 => Self::NavicL1,
            _ => Self::BeidouCnav1,
        }
    }
}

const GNSS_SYSTEMS: &[GnssSystem] = &[
    GnssSystem::Gps,
    GnssSystem::Glonass,
    GnssSystem::Galileo,
    GnssSystem::BeiDou,
    GnssSystem::Qzss,
    GnssSystem::Navic,
    GnssSystem::Sbas,
];

fn parse_gnss_system_arg(value: f64, field: &str) -> Result<GnssSystem, JsValue> {
    enum_arg(value, field, "GnssSystem", GNSS_SYSTEMS)
}

fn parse_modern_nav_message(value: f64, field: &str) -> Result<ModernNavMessage, JsValue> {
    enum_arg(value, field, "ModernNavMessage", MODERN_NAV_MESSAGES)
}

/// Recognize a RINEX 4 modern navigation message from constellation and token (`"CNV1"`, `"CNV2"`, `"CNV3"`, `"L1NV"`).
#[wasm_bindgen(js_name = modernNavMessageFromRinex)]
pub fn modern_nav_message_from_rinex(
    #[wasm_bindgen(unchecked_param_type = "GnssSystem")] system: f64,
    token: &str,
) -> Result<Option<ModernNavMessage>, JsValue> {
    let system = parse_gnss_system_arg(system, "system")?;
    Ok(CoreModernNavMessage::from_rinex(system.into(), token).map(Into::into))
}

/// RINEX 4 EPH message token (`"CNV1"`, `"CNV2"`, `"CNV3"`, or `"L1NV"`).
#[wasm_bindgen(js_name = modernNavMessageRinexToken)]
pub fn modern_nav_message_rinex_token(
    #[wasm_bindgen(unchecked_param_type = "ModernNavMessage")] message: f64,
) -> Result<String, JsValue> {
    Ok(
        CoreModernNavMessage::from(parse_modern_nav_message(message, "message")?)
            .rinex_token()
            .to_owned(),
    )
}

/// Stable camelCase label for a [`ModernNavMessage`].
#[wasm_bindgen(js_name = modernNavMessageLabel)]
pub fn modern_nav_message_label(
    #[wasm_bindgen(unchecked_param_type = "ModernNavMessage")] message: f64,
) -> Result<String, JsValue> {
    Ok(match parse_modern_nav_message(message, "message")? {
        ModernNavMessage::BeidouCnav1 => "beidouCnav1",
        ModernNavMessage::BeidouCnav2 => "beidouCnav2",
        ModernNavMessage::BeidouCnav3 => "beidouCnav3",
        ModernNavMessage::NavicL1 => "navicL1",
    }
    .to_owned())
}

/// Satellite orbit type in a BeiDou civilian navigation message (RINEX 4.02 Tables A24-A26).
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BeidouSatelliteType {
    /// Geostationary (broadcast SatType code 1).
    Geo = 0,
    /// Inclined geosynchronous (broadcast SatType code 2).
    Igso = 1,
    /// Medium Earth orbit (broadcast SatType code 3).
    Meo = 2,
}

const BEIDOU_SATELLITE_TYPES: &[BeidouSatelliteType] = &[
    BeidouSatelliteType::Geo,
    BeidouSatelliteType::Igso,
    BeidouSatelliteType::Meo,
];

impl From<BeidouSatelliteType> for CoreBeidouSatelliteType {
    fn from(t: BeidouSatelliteType) -> Self {
        match t {
            BeidouSatelliteType::Geo => Self::Geo,
            BeidouSatelliteType::Igso => Self::Igso,
            BeidouSatelliteType::Meo => Self::Meo,
        }
    }
}

impl From<CoreBeidouSatelliteType> for BeidouSatelliteType {
    fn from(t: CoreBeidouSatelliteType) -> Self {
        match t {
            CoreBeidouSatelliteType::Geo => Self::Geo,
            CoreBeidouSatelliteType::Igso => Self::Igso,
            CoreBeidouSatelliteType::Meo => Self::Meo,
            _ => Self::Meo,
        }
    }
}

fn parse_beidou_satellite_type(value: f64, field: &str) -> Result<BeidouSatelliteType, JsValue> {
    enum_arg(value, field, "BeidouSatelliteType", BEIDOU_SATELLITE_TYPES)
}

/// Decode a broadcast BeiDou `SatType` integer code (`1` = Geo, `2` = Igso, `3` = Meo).
#[wasm_bindgen(js_name = beidouSatelliteTypeFromCode)]
pub fn beidou_satellite_type_from_code(code: f64) -> Result<Option<BeidouSatelliteType>, JsValue> {
    let code = u8_arg(code, "code")?;
    Ok(CoreBeidouSatelliteType::from_code(code).map(Into::into))
}

/// Broadcast BeiDou `SatType` integer code (`1`, `2`, or `3`).
#[wasm_bindgen(js_name = beidouSatelliteTypeCode)]
pub fn beidou_satellite_type_code(
    #[wasm_bindgen(unchecked_param_type = "BeidouSatelliteType")] sat_type: f64,
) -> Result<u8, JsValue> {
    Ok(
        CoreBeidouSatelliteType::from(parse_beidou_satellite_type(sat_type, "satelliteType")?)
            as u8,
    )
}

/// Reference semi-major axis in metres for a [`BeidouSatelliteType`].
#[wasm_bindgen(js_name = beidouSatelliteTypeReferenceAxisM)]
pub fn beidou_satellite_type_reference_axis_m(
    #[wasm_bindgen(unchecked_param_type = "BeidouSatelliteType")] sat_type: f64,
) -> Result<f64, JsValue> {
    Ok(
        CoreBeidouSatelliteType::from(parse_beidou_satellite_type(sat_type, "satelliteType")?)
            .reference_axis_m(),
    )
}

/// Stable lower-case label (`"geo"`, `"igso"`, `"meo"`) for a [`BeidouSatelliteType`].
#[wasm_bindgen(js_name = beidouSatelliteTypeLabel)]
pub fn beidou_satellite_type_label(
    #[wasm_bindgen(unchecked_param_type = "BeidouSatelliteType")] sat_type: f64,
) -> Result<String, JsValue> {
    Ok(
        match parse_beidou_satellite_type(sat_type, "satelliteType")? {
            BeidouSatelliteType::Geo => "geo",
            BeidouSatelliteType::Igso => "igso",
            BeidouSatelliteType::Meo => "meo",
        }
        .to_owned(),
    )
}

/// Which supported RINEX NAV message a broadcast record carries.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum NavMessage {
    /// GPS legacy LNAV.
    GpsLnav,
    /// GPS CNAV.
    GpsCnav,
    /// GPS CNAV-2.
    GpsCnav2,
    /// QZSS CNAV.
    QzssCnav,
    /// QZSS CNAV-2.
    QzssCnav2,
    /// QZSS LNAV.
    QzssLnav,
    /// Galileo I/NAV.
    GalileoInav,
    /// Galileo F/NAV.
    GalileoFnav,
    /// BeiDou D1.
    BeidouD1,
    /// BeiDou D2.
    BeidouD2,
    /// NavIC (IRNSS) LNAV.
    NavicLnav,
    /// A Galileo record whose data-source word names no message (RINEX 3.05
    /// Table A8), used with the BGD E5b/E1 as RTKLIB's default selection
    /// uses it.
    GalileoUnclassified,
}

/// GPS/QZSS signal used for CNAV inter-signal correction accessors.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CnavSignal {
    L1Ca,
    L2C,
    L5I5,
    L5Q5,
    L1Cp,
    L1Cd,
}

fn core_cnav_signal(signal: CnavSignal) -> CoreCnavSignal {
    match signal {
        CnavSignal::L1Ca => CoreCnavSignal::L1Ca,
        CnavSignal::L2C => CoreCnavSignal::L2C,
        CnavSignal::L5I5 => CoreCnavSignal::L5I5,
        CnavSignal::L5Q5 => CoreCnavSignal::L5Q5,
        CnavSignal::L1Cp => CoreCnavSignal::L1Cp,
        CnavSignal::L1Cd => CoreCnavSignal::L1Cd,
    }
}

/// Broadcast group-delay term selector.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BroadcastDelayTerm {
    GpsTgd,
    GalileoBgdE5aE1,
    GalileoBgdE5bE1,
    BeidouTgd1,
    BeidouTgd2,
    CnavIscL1Ca,
    CnavIscL2C,
    CnavIscL5I5,
    CnavIscL5Q5,
    CnavIscL1Cd,
    CnavIscL1Cp,
}

fn core_delay_term(term: BroadcastDelayTerm) -> BroadcastGroupDelayTerm {
    match term {
        BroadcastDelayTerm::GpsTgd => BroadcastGroupDelayTerm::GpsTgd,
        BroadcastDelayTerm::GalileoBgdE5aE1 => BroadcastGroupDelayTerm::GalileoBgdE5aE1,
        BroadcastDelayTerm::GalileoBgdE5bE1 => BroadcastGroupDelayTerm::GalileoBgdE5bE1,
        BroadcastDelayTerm::BeidouTgd1 => BroadcastGroupDelayTerm::BeidouTgd1,
        BroadcastDelayTerm::BeidouTgd2 => BroadcastGroupDelayTerm::BeidouTgd2,
        BroadcastDelayTerm::CnavIscL1Ca => BroadcastGroupDelayTerm::CnavIscL1Ca,
        BroadcastDelayTerm::CnavIscL2C => BroadcastGroupDelayTerm::CnavIscL2C,
        BroadcastDelayTerm::CnavIscL5I5 => BroadcastGroupDelayTerm::CnavIscL5I5,
        BroadcastDelayTerm::CnavIscL5Q5 => BroadcastGroupDelayTerm::CnavIscL5Q5,
        BroadcastDelayTerm::CnavIscL1Cd => BroadcastGroupDelayTerm::CnavIscL1Cd,
        BroadcastDelayTerm::CnavIscL1Cp => BroadcastGroupDelayTerm::CnavIscL1Cp,
    }
}

/// Nominal GPS/QZSS CNAV URA meters for an ED/NED0 index.
#[wasm_bindgen(js_name = cnavUraNominalM)]
pub fn cnav_ura_nominal_m(index: f64) -> Result<Option<f64>, JsValue> {
    let index = crate::error::i8_arg(index, "index")?;
    Ok(core_cnav_ura_nominal_m(index))
}

pub(crate) fn map_nav_message(message: sidereon_core::ephemeris::NavMessage) -> NavMessage {
    use sidereon_core::ephemeris::NavMessage as Core;
    match message {
        Core::GpsLnav => NavMessage::GpsLnav,
        Core::GpsCnav => NavMessage::GpsCnav,
        Core::GpsCnav2 => NavMessage::GpsCnav2,
        Core::QzssCnav => NavMessage::QzssCnav,
        Core::QzssCnav2 => NavMessage::QzssCnav2,
        Core::QzssLnav => NavMessage::QzssLnav,
        Core::GalileoInav => NavMessage::GalileoInav,
        Core::GalileoFnav => NavMessage::GalileoFnav,
        Core::BeidouD1 => NavMessage::BeidouD1,
        Core::BeidouD2 => NavMessage::BeidouD2,
        Core::NavicLnav => NavMessage::NavicLnav,
        Core::GalileoUnclassified => NavMessage::GalileoUnclassified,
    }
}

/// The core message that a `NavMessage` value names.
fn nav_message_arg(value: f64) -> Result<CoreNavMessage, JsValue> {
    use CoreNavMessage as Core;
    const MESSAGES: &[CoreNavMessage] = &[
        Core::GpsLnav,
        Core::GpsCnav,
        Core::GpsCnav2,
        Core::QzssCnav,
        Core::QzssCnav2,
        Core::QzssLnav,
        Core::GalileoInav,
        Core::GalileoFnav,
        Core::GalileoUnclassified,
        Core::BeidouD1,
        Core::BeidouD2,
        Core::NavicLnav,
    ];
    let wanted = index_arg(value, "message")?;
    MESSAGES
        .iter()
        .copied()
        .find(|message| map_nav_message(*message) as usize == wanted)
        .ok_or_else(|| range_error(&format!("invalid NavMessage value {wanted} for message")))
}

/// Stable lower-case selector for a NAV message, e.g. `"gps_lnav"`.
#[wasm_bindgen(js_name = navMessageLabel)]
pub fn nav_message_label(message: NavMessage) -> String {
    match message {
        NavMessage::GpsLnav => "gps_lnav",
        NavMessage::GpsCnav => "gps_cnav",
        NavMessage::GpsCnav2 => "gps_cnav2",
        NavMessage::QzssCnav => "qzss_cnav",
        NavMessage::QzssCnav2 => "qzss_cnav2",
        NavMessage::QzssLnav => "qzss_lnav",
        NavMessage::GalileoInav => "galileo_inav",
        NavMessage::GalileoFnav => "galileo_fnav",
        NavMessage::BeidouD1 => "beidou_d1",
        NavMessage::BeidouD2 => "beidou_d2",
        NavMessage::NavicLnav => "navic_lnav",
        NavMessage::GalileoUnclassified => "galileo_unclassified",
    }
    .to_string()
}

/// Broadcast Keplerian orbital elements. Units are SI: angles in radians,
/// correction terms in radians or metres, `toeSow` in seconds of week.
#[wasm_bindgen]
pub struct KeplerianElementsJs {
    inner: KeplerianElements,
}

#[wasm_bindgen]
impl KeplerianElementsJs {
    #[wasm_bindgen(getter, js_name = sqrtA)]
    pub fn sqrt_a(&self) -> f64 {
        self.inner.sqrt_a
    }
    #[wasm_bindgen(getter)]
    pub fn e(&self) -> f64 {
        self.inner.e
    }
    #[wasm_bindgen(getter)]
    pub fn m0(&self) -> f64 {
        self.inner.m0
    }
    #[wasm_bindgen(getter, js_name = deltaN)]
    pub fn delta_n(&self) -> f64 {
        self.inner.delta_n
    }
    #[wasm_bindgen(getter)]
    pub fn omega0(&self) -> f64 {
        self.inner.omega0
    }
    #[wasm_bindgen(getter)]
    pub fn i0(&self) -> f64 {
        self.inner.i0
    }
    #[wasm_bindgen(getter)]
    pub fn omega(&self) -> f64 {
        self.inner.omega
    }
    #[wasm_bindgen(getter, js_name = omegaDot)]
    pub fn omega_dot(&self) -> f64 {
        self.inner.omega_dot
    }
    #[wasm_bindgen(getter)]
    pub fn idot(&self) -> f64 {
        self.inner.idot
    }
    #[wasm_bindgen(getter)]
    pub fn cuc(&self) -> f64 {
        self.inner.cuc
    }
    #[wasm_bindgen(getter)]
    pub fn cus(&self) -> f64 {
        self.inner.cus
    }
    #[wasm_bindgen(getter)]
    pub fn crc(&self) -> f64 {
        self.inner.crc
    }
    #[wasm_bindgen(getter)]
    pub fn crs(&self) -> f64 {
        self.inner.crs
    }
    #[wasm_bindgen(getter)]
    pub fn cic(&self) -> f64 {
        self.inner.cic
    }
    #[wasm_bindgen(getter)]
    pub fn cis(&self) -> f64 {
        self.inner.cis
    }
    #[wasm_bindgen(getter, js_name = toeSow)]
    pub fn toe_sow(&self) -> f64 {
        self.inner.toe_sow
    }
}

/// Broadcast satellite-clock polynomial. `af0`/`af1`/`af2` are s, s/s, s/s^2;
/// `tocSow` is seconds of week.
#[wasm_bindgen]
pub struct ClockPolynomialJs {
    inner: ClockPolynomial,
}

#[wasm_bindgen]
impl ClockPolynomialJs {
    #[wasm_bindgen(getter)]
    pub fn af0(&self) -> f64 {
        self.inner.af0
    }
    #[wasm_bindgen(getter)]
    pub fn af1(&self) -> f64 {
        self.inner.af1
    }
    #[wasm_bindgen(getter)]
    pub fn af2(&self) -> f64 {
        self.inner.af2
    }
    #[wasm_bindgen(getter, js_name = tocSow)]
    pub fn toc_sow(&self) -> f64 {
        self.inner.toc_sow
    }
}

/// Evaluated broadcast orbit and satellite clock at one seconds-of-week epoch.
#[wasm_bindgen]
pub struct BroadcastEvaluation {
    inner: SatelliteState,
    t_sow_s: f64,
    kepler_iterations: usize,
}

#[wasm_bindgen]
impl BroadcastEvaluation {
    /// Query epoch, seconds of week in the record's broadcast time scale.
    #[wasm_bindgen(getter, js_name = tSowS)]
    pub fn t_sow_s(&self) -> f64 {
        self.t_sow_s
    }

    /// ITRF/ECEF satellite position `[x, y, z]`, metres.
    #[wasm_bindgen(getter, js_name = positionM)]
    pub fn position_m(&self) -> Result<Vec<f64>, JsValue> {
        let position = self.inner.orbit.position().map_err(engine_error)?;
        Ok(position.as_array().to_vec())
    }

    /// ITRF/ECEF X, metres.
    #[wasm_bindgen(getter, js_name = xM)]
    pub fn x_m(&self) -> f64 {
        self.inner.orbit.x_m
    }

    /// ITRF/ECEF Y, metres.
    #[wasm_bindgen(getter, js_name = yM)]
    pub fn y_m(&self) -> f64 {
        self.inner.orbit.y_m
    }

    /// ITRF/ECEF Z, metres.
    #[wasm_bindgen(getter, js_name = zM)]
    pub fn z_m(&self) -> f64 {
        self.inner.orbit.z_m
    }

    /// The orbit with the intermediate values of its evaluation.
    #[wasm_bindgen(getter, unchecked_return_type = "BroadcastOrbitState")]
    pub fn orbit(&self) -> Result<JsValue, JsValue> {
        crate::broadcast_parameters::orbit_state_to_js(&self.inner.orbit)
    }

    /// Total satellite clock offset, seconds.
    #[wasm_bindgen(getter, js_name = clockS)]
    pub fn clock_s(&self) -> f64 {
        self.inner.clock.dt_clock_total_s
    }

    /// Broadcast clock-polynomial component, seconds.
    #[wasm_bindgen(getter, js_name = clockPolynomialS)]
    pub fn clock_polynomial_s(&self) -> f64 {
        self.inner.clock.dt_clock_poly_s
    }

    /// Relativistic eccentricity clock component, seconds.
    #[wasm_bindgen(getter, js_name = relativisticClockS)]
    pub fn relativistic_clock_s(&self) -> f64 {
        self.inner.clock.dt_rel_s
    }

    /// Broadcast group delay subtracted from the clock offset, seconds.
    #[wasm_bindgen(getter, js_name = groupDelayS)]
    pub fn group_delay_s(&self) -> f64 {
        self.inner.clock.tgd_s
    }

    /// Iterations of the legacy broadcast Kepler solver at this epoch.
    /// For CNAV and CNAV-2 this remains the legacy orbit's count, or zero if
    /// the legacy orbit cannot be evaluated.
    #[wasm_bindgen(getter, js_name = keplerIterations)]
    pub fn kepler_iterations(&self) -> usize {
        self.kepler_iterations
    }
}

/// One GPS, Galileo, or BeiDou broadcast ephemeris record from RINEX NAV.
#[wasm_bindgen]
pub struct BroadcastRecordJs {
    pub(crate) inner: BroadcastRecord,
}

impl BroadcastRecordJs {
    pub(crate) fn from_core(inner: BroadcastRecord) -> Self {
        Self { inner }
    }
}

/// CNAV/CNAV-2 fields with no legacy LNAV counterpart.
#[wasm_bindgen]
pub struct CnavParametersJs {
    inner: CnavParameters,
}

#[wasm_bindgen]
impl CnavParametersJs {
    #[wasm_bindgen(getter, js_name = adotMS)]
    pub fn adot_m_s(&self) -> f64 {
        self.inner.adot_m_s
    }

    #[wasm_bindgen(getter, js_name = deltaN0DotRadS2)]
    pub fn delta_n0_dot_rad_s2(&self) -> f64 {
        self.inner.delta_n0_dot_rad_s2
    }

    #[wasm_bindgen(getter, js_name = topWeek)]
    pub fn top_week(&self) -> u32 {
        self.inner.top.week
    }

    #[wasm_bindgen(getter, js_name = topTowS)]
    pub fn top_tow_s(&self) -> f64 {
        self.inner.top.tow_s
    }

    #[wasm_bindgen(getter, js_name = uraEdIndex)]
    pub fn ura_ed_index(&self) -> i8 {
        self.inner.ura_ed_index
    }

    #[wasm_bindgen(getter, js_name = uraNed0Index)]
    pub fn ura_ned0_index(&self) -> i8 {
        self.inner.ura_ned0_index
    }

    #[wasm_bindgen(getter, js_name = uraNed1Index)]
    pub fn ura_ned1_index(&self) -> u8 {
        self.inner.ura_ned1_index
    }

    #[wasm_bindgen(getter, js_name = uraNed2Index)]
    pub fn ura_ned2_index(&self) -> u8 {
        self.inner.ura_ned2_index
    }

    #[wasm_bindgen(getter, js_name = transmissionTimeSow)]
    pub fn transmission_time_sow(&self) -> f64 {
        self.inner.transmission_time_sow
    }

    #[wasm_bindgen(getter)]
    pub fn flags(&self) -> Option<u32> {
        self.inner.flags
    }

    #[wasm_bindgen(js_name = uraNedM)]
    pub fn ura_ned_m(&self, week: f64, tow_s: f64) -> Result<Option<f64>, JsValue> {
        let week = crate::error::u32_arg(week, "week")?;

        let t = GnssWeekTow::new(self.inner.top.system, week, tow_s).map_err(engine_error)?;
        Ok(core_cnav_ura_ned_m(&self.inner, t))
    }
}

/// Per-signal broadcast group-delay terms retained from a NAV record.
#[wasm_bindgen]
pub struct BroadcastGroupDelaysJs {
    inner: BroadcastGroupDelays,
}

#[wasm_bindgen]
impl BroadcastGroupDelaysJs {
    #[wasm_bindgen(js_name = get)]
    pub fn get(&self, term: BroadcastDelayTerm) -> Option<f64> {
        self.inner.get(core_delay_term(term))
    }

    #[wasm_bindgen(js_name = cnavSingleFrequencyCorrectionS)]
    pub fn cnav_single_frequency_correction_s(&self, signal: CnavSignal) -> Option<f64> {
        self.inner
            .cnav_single_frequency_correction_s(core_cnav_signal(signal))
    }

    /// BeiDou code delay relative to B3I, in metres (0 when unstated for legacy
    /// D1/D2 signals). Refuses modern CNAV-only signals and non-finite or
    /// overflowing delays with a typed `MISSING_BROADCAST_GROUP_DELAY` error.
    #[wasm_bindgen(js_name = beidouCodeDelayM)]
    pub fn beidou_code_delay_m(
        &self,
        #[wasm_bindgen(unchecked_param_type = "BeidouSppSignal")] signal: f64,
    ) -> Result<f64, JsValue> {
        let signal = parse_beidou_spp_signal(signal, "signal")?;
        let core_signal: CoreBeidouSppSignal = signal.into();
        let delay_m = self.inner.beidou_code_delay_m(core_signal);
        if !delay_m.is_finite() {
            return Err(core_error_js(
                &sidereon_core::Error::MissingBroadcastGroupDelay(format!(
                    "D1/D2 lacks a finite clock correction for {core_signal:?}"
                )),
            ));
        }
        Ok(delay_m)
    }

    /// Checked legacy BeiDou code delay relative to B3I, in metres. Refuses
    /// modern CNAV-only signals, unstated B1I/B2I delays, and non-finite
    /// results with a typed `MISSING_BROADCAST_GROUP_DELAY` error.
    #[wasm_bindgen(js_name = tryBeidouCodeDelayM)]
    pub fn try_beidou_code_delay_m(
        &self,
        #[wasm_bindgen(unchecked_param_type = "BeidouSppSignal")] signal: f64,
    ) -> Result<f64, JsValue> {
        let signal = parse_beidou_spp_signal(signal, "signal")?;
        self.inner
            .try_beidou_code_delay_m(signal.into())
            .map_err(|e| core_error_js(&e))
    }

    /// Delay (metres) to subtract from an already combined BeiDou
    /// ionosphere-free code, or `undefined` when carriers are equal.
    #[wasm_bindgen(js_name = beidouIonosphereFreeDelayM)]
    pub fn beidou_ionosphere_free_delay_m(
        &self,
        #[wasm_bindgen(unchecked_param_type = "BeidouSppSignal")] first: f64,
        #[wasm_bindgen(unchecked_param_type = "BeidouSppSignal")] second: f64,
    ) -> Result<Option<f64>, JsValue> {
        let first = parse_beidou_spp_signal(first, "first")?;
        let second = parse_beidou_spp_signal(second, "second")?;
        Ok(self
            .inner
            .beidou_ionosphere_free_delay_m(first.into(), second.into()))
    }

    /// Bias-corrected ionosphere-free code (metres) from two raw BeiDou
    /// pseudoranges, or `undefined` when undefined / non-finite.
    #[wasm_bindgen(js_name = beidouIonosphereFreeCodeM)]
    pub fn beidou_ionosphere_free_code_m(
        &self,
        #[wasm_bindgen(unchecked_param_type = "BeidouSppSignal")] first: f64,
        #[wasm_bindgen(unchecked_param_type = "BeidouSppSignal")] second: f64,
        p1_m: f64,
        p2_m: f64,
    ) -> Result<Option<f64>, JsValue> {
        let first = parse_beidou_spp_signal(first, "first")?;
        let second = parse_beidou_spp_signal(second, "second")?;
        Ok(self
            .inner
            .beidou_ionosphere_free_code_m(first.into(), second.into(), p1_m, p2_m))
    }
}

#[wasm_bindgen]
impl BroadcastRecordJs {
    /// RINEX satellite token such as `"G01"`.
    #[wasm_bindgen(getter)]
    pub fn satellite(&self) -> String {
        self.inner.satellite_id.to_string()
    }

    /// Broadcast message type.
    #[wasm_bindgen(getter)]
    pub fn message(&self) -> NavMessage {
        map_nav_message(self.inner.message)
    }

    /// Native issue-of-data value, or `undefined` for a RINEX 4 CNAV or
    /// CNAV-2 record, which states none.
    #[wasm_bindgen(getter)]
    pub fn issue(&self) -> Option<u32> {
        self.inner.issue_of_data.map(|issue| issue.issue)
    }

    /// Message family attached to the issue-of-data value, or `undefined`
    /// when the record states no issue of data.
    #[wasm_bindgen(getter, js_name = issueMessage)]
    pub fn issue_message(&self) -> Option<NavMessage> {
        self.inner
            .issue_of_data
            .map(|issue| map_nav_message(issue.message))
    }

    /// Continuous constellation week number from the broadcast record.
    #[wasm_bindgen(getter)]
    pub fn week(&self) -> u32 {
        self.inner.week
    }

    /// Ephemeris reference epoch (`toe`) as a [`GnssWeekTow`].
    #[wasm_bindgen(getter)]
    pub fn toe(&self) -> crate::frames::GnssWeekTow {
        crate::frames::GnssWeekTow::from_core(self.inner.toe)
    }

    /// Clock reference epoch (`toc`) as a [`GnssWeekTow`].
    #[wasm_bindgen(getter)]
    pub fn toc(&self) -> crate::frames::GnssWeekTow {
        crate::frames::GnssWeekTow::from_core(self.inner.toc)
    }

    /// Compare this broadcast record by value.
    pub fn equals(&self, other: &BroadcastRecordJs) -> bool {
        self.inner == other.inner
    }

    /// Keplerian orbital elements in SI units.
    #[wasm_bindgen(getter)]
    pub fn elements(&self) -> KeplerianElementsJs {
        KeplerianElementsJs {
            inner: self.inner.elements,
        }
    }

    /// Satellite clock polynomial.
    #[wasm_bindgen(getter)]
    pub fn clock(&self) -> ClockPolynomialJs {
        ClockPolynomialJs {
            inner: self.inner.clock,
        }
    }

    /// Broadcast group delay, seconds.
    #[wasm_bindgen(getter, js_name = groupDelayS)]
    pub fn group_delay_s(&self) -> f64 {
        self.inner.broadcast_clock_group_delay_s()
    }

    /// Satellite health word; 0 is healthy for nominal GPS/Galileo.
    #[wasm_bindgen(getter, js_name = svHealth)]
    pub fn sv_health(&self) -> f64 {
        self.inner.sv_health
    }

    /// Signal-in-space accuracy, metres, or `undefined` when the record
    /// states none: a blank or unreadable field, or a CNAV URA_ED index of no
    /// prediction.
    #[wasm_bindgen(getter, js_name = svAccuracyM)]
    pub fn sv_accuracy_m(&self) -> Option<f64> {
        self.inner.sv_accuracy_m
    }

    /// GPS and QZSS IODC as the record states it, or `undefined`.
    #[wasm_bindgen(getter)]
    pub fn iodc(&self) -> Option<f64> {
        self.inner.iodc()
    }

    /// GPS "codes on L2" as stated, or `undefined`.
    #[wasm_bindgen(getter, js_name = l2Codes)]
    pub fn l2_codes(&self) -> Option<f64> {
        self.inner.l2_codes()
    }

    /// GPS "L2 P data flag" as stated, or `undefined`.
    #[wasm_bindgen(getter, js_name = l2pDataFlag)]
    pub fn l2p_data_flag(&self) -> Option<f64> {
        self.inner.l2p_data_flag()
    }

    /// Galileo data-source word as the nearest integer, or `undefined`.
    #[wasm_bindgen(getter, js_name = galileoDataSources)]
    pub fn galileo_data_sources(&self) -> Option<u32> {
        self.inner.galileo_data_sources()
    }

    /// BeiDou AODC as stated, or `undefined`.
    #[wasm_bindgen(getter, js_name = beidouAodc)]
    pub fn beidou_aodc(&self) -> Option<f64> {
        self.inner.beidou_aodc()
    }

    /// Transmission time of message, seconds of week, or `undefined` when
    /// blank or stated as not known (`.9999E+09`).
    #[wasm_bindgen(getter, js_name = transmissionTimeSow)]
    pub fn transmission_time_sow(&self) -> Option<f64> {
        self.inner.transmission_time_sow()
    }

    /// Raw transmission time of message field as stated in the RINEX record
    /// (including `.9999E+09` unknown sentinels), or `undefined` when blank.
    #[wasm_bindgen(getter, js_name = statedTransmissionTimeSow)]
    pub fn stated_transmission_time_sow(&self) -> Option<f64> {
        self.inner
            .cnav
            .map(|c| c.transmission_time_sow)
            .or(self.inner.stated.transmission_time_sow)
    }

    /// GPS curve-fit interval, seconds, or `undefined` when not broadcast.
    #[wasm_bindgen(getter, js_name = fitIntervalS)]
    pub fn fit_interval_s(&self) -> Option<f64> {
        self.inner.fit_interval_s
    }

    /// Broadcast group-delay terms carried by this record.
    #[wasm_bindgen(getter, js_name = groupDelays)]
    pub fn group_delays(&self) -> BroadcastGroupDelaysJs {
        BroadcastGroupDelaysJs {
            inner: self.inner.group_delays,
        }
    }

    /// CNAV-family extension fields, or `undefined` for legacy records.
    #[wasm_bindgen(getter)]
    pub fn cnav(&self) -> Option<CnavParametersJs> {
        self.inner.cnav.map(|inner| CnavParametersJs { inner })
    }

    /// Evaluate the broadcast record at a seconds-of-week epoch. `tSowS` is in
    /// the record's broadcast time scale. Throws a `RangeError` on a non-finite
    /// epoch and an `Error` if the orbit cannot be evaluated.
    pub fn evaluate(&self, t_sow_s: f64) -> Result<BroadcastEvaluation, JsValue> {
        if !t_sow_s.is_finite() {
            return Err(range_error("tSowS must be a finite number"));
        }
        let record = &self.inner;
        let constants = record.constants();
        let group_delay = record.broadcast_clock_group_delay_s();
        let inner = if let Some(cnav) = record.cnav {
            let rates = CnavRates {
                adot_m_s: cnav.adot_m_s,
                delta_n0_dot_rad_s2: cnav.delta_n0_dot_rad_s2,
            };
            satellite_state_cnav(
                &record.elements,
                &rates,
                &record.clock,
                &constants,
                t_sow_s,
                group_delay,
            )
        } else {
            satellite_state(
                &record.elements,
                &record.clock,
                &constants,
                t_sow_s,
                group_delay,
                is_beidou_geo(record.satellite_id),
            )
        }
        .map_err(engine_error)?;
        let kepler_iterations = if record.cnav.is_some() {
            satellite_position_ecef(&record.elements, &constants, t_sow_s, false)
                .map_or(0, |orbit| orbit.kepler_iterations)
        } else {
            inner.orbit.kepler_iterations
        };
        Ok(BroadcastEvaluation {
            inner,
            t_sow_s,
            kepler_iterations,
        })
    }
}

/// One GLONASS broadcast state-vector record. `toeUtcJ2000S` is UTC seconds past
/// J2000; position is PZ-90.11 ECEF metres, velocity m/s, acceleration m/s^2.
#[wasm_bindgen]
pub struct GlonassRecordJs {
    pub(crate) inner: GlonassRecord,
}

impl GlonassRecordJs {
    pub(crate) fn from_core(inner: GlonassRecord) -> Self {
        Self { inner }
    }
}

#[wasm_bindgen]
impl GlonassRecordJs {
    /// RINEX satellite token such as `"R10"`.
    #[wasm_bindgen(getter)]
    pub fn satellite(&self) -> String {
        self.inner.satellite_id.to_string()
    }

    /// Reference epoch, UTC seconds past J2000.
    #[wasm_bindgen(getter, js_name = toeUtcJ2000S)]
    pub fn toe_utc_j2000_s(&self) -> f64 {
        self.inner.toe_utc_j2000_s
    }

    /// PZ-90.11 ECEF position `[x, y, z]`, metres.
    #[wasm_bindgen(getter, js_name = positionM)]
    pub fn position_m(&self) -> Vec<f64> {
        self.inner.pos_m.to_vec()
    }

    /// PZ-90.11 ECEF velocity `[vx, vy, vz]`, metres per second.
    #[wasm_bindgen(getter, js_name = velocityMS)]
    pub fn velocity_m_s(&self) -> Vec<f64> {
        self.inner.vel_m_s.to_vec()
    }

    /// Lunisolar acceleration `[ax, ay, az]`, metres per second squared.
    #[wasm_bindgen(getter, js_name = accelerationMS2)]
    pub fn acceleration_m_s2(&self) -> Vec<f64> {
        self.inner.acc_m_s2.to_vec()
    }

    /// Broadcast clock bias, seconds.
    #[wasm_bindgen(getter, js_name = clockBiasS)]
    pub fn clock_bias_s(&self) -> f64 {
        self.inner.clk_bias
    }

    /// Relative frequency offset.
    #[wasm_bindgen(getter, js_name = gammaN)]
    pub fn gamma_n(&self) -> f64 {
        self.inner.gamma_n
    }

    /// Satellite health; 0 is healthy.
    #[wasm_bindgen(getter, js_name = svHealth)]
    pub fn sv_health(&self) -> f64 {
        self.inner.sv_health
    }

    /// FDMA frequency-channel number. A stated channel above 128 reads as that
    /// value less 256, as RTKLIB reads it.
    #[wasm_bindgen(getter, js_name = freqChannel)]
    pub fn freq_channel(&self) -> i32 {
        self.inner.freq_channel
    }

    /// The frequency channel as the record states it.
    #[wasm_bindgen(getter, js_name = statedFreqChannel)]
    pub fn stated_freq_channel(&self) -> i32 {
        self.inner.stated_freq_channel
    }

    /// The record epoch as stated, UTC seconds past J2000 (`toeUtcJ2000S` is
    /// that epoch rounded to the 15-minute grid, as RTKLIB rounds `tb`).
    #[wasm_bindgen(getter, js_name = epochUtcJ2000S)]
    pub fn epoch_utc_j2000_s(&self) -> f64 {
        self.inner.epoch_utc_j2000_s
    }

    /// The reference epoch in GPS time, seconds past J2000, converted with the
    /// leap-second table at that instant, as RTKLIB `utc2gpst` converts it.
    #[wasm_bindgen(getter, js_name = toeGpstJ2000S)]
    pub fn toe_gpst_j2000_s(&self) -> f64 {
        self.inner.toe_gpst_j2000_s()
    }

    /// Message frame time, seconds, as stated, or `undefined`.
    #[wasm_bindgen(getter, js_name = messageFrameTimeS)]
    pub fn message_frame_time_s(&self) -> Option<f64> {
        self.inner.message_frame_time_s
    }

    /// Message frame time, seconds, or `undefined` when blank or stated as not
    /// known (`.9999E+09`).
    #[wasm_bindgen(getter, js_name = knownMessageFrameTimeS)]
    pub fn known_message_frame_time_s(&self) -> Option<f64> {
        self.inner.known_message_frame_time_s()
    }

    /// Age of operation information, days, or `undefined`.
    #[wasm_bindgen(getter, js_name = ageDays)]
    pub fn age_days(&self) -> Option<f64> {
        self.inner.age_days
    }

    /// Status flags (RINEX 3.05 fourth orbit line) as stated, or `undefined`.
    #[wasm_bindgen(getter, js_name = statusFlags)]
    pub fn status_flags(&self) -> Option<f64> {
        self.inner.status_flags
    }

    /// L1/L2 group delay difference field as stated, seconds, or `undefined`.
    #[wasm_bindgen(getter, js_name = l1L2GroupDelayFieldS)]
    pub fn l1_l2_group_delay_field_s(&self) -> Option<f64> {
        self.inner.l1_l2_group_delay_field_s
    }

    /// Raw accuracy index URAI as stated, or `undefined`.
    #[wasm_bindgen(getter)]
    pub fn urai(&self) -> Option<f64> {
        self.inner.urai
    }

    /// Health flags as stated, or `undefined`.
    #[wasm_bindgen(getter, js_name = healthFlags)]
    pub fn health_flags(&self) -> Option<f64> {
        self.inner.health_flags
    }

    /// The L1/L2 group delay difference `ΔτN`, seconds, or `undefined` when
    /// blank or stated as not known.
    #[wasm_bindgen(getter, js_name = l1L2GroupDelayS)]
    pub fn l1_l2_group_delay_s(&self) -> Option<f64> {
        self.inner.l1_l2_group_delay_s()
    }

    /// The status flags as a word, or `undefined`.
    #[wasm_bindgen(getter, js_name = statusFlagsWord)]
    pub fn status_flags_word(&self) -> Option<u32> {
        self.inner.status_flags_word()
    }

    /// The health flags as a word, or `undefined`.
    #[wasm_bindgen(getter, js_name = healthFlagsWord)]
    pub fn health_flags_word(&self) -> Option<u32> {
        self.inner.health_flags_word()
    }

    /// Whether the record reports the satellite healthy by the RINEX 3.05
    /// Table A10 health fields.
    #[wasm_bindgen(getter, js_name = isHealthy)]
    pub fn is_healthy(&self) -> bool {
        self.inner.is_healthy()
    }

    /// RTKLIB `prange`'s G1 single-frequency group delay `-ΔτN / (γ - 1)`,
    /// seconds, or `undefined` when `ΔτN` is not known.
    #[wasm_bindgen(getter, js_name = singleFrequencyGroupDelayS)]
    pub fn single_frequency_group_delay_s(&self) -> Option<f64> {
        self.inner.single_frequency_group_delay_s()
    }

    /// RTKLIB `geph2clk`: the clock bias at a satellite clock time, GPST
    /// seconds past J2000.
    #[wasm_bindgen(js_name = clockBiasAtS)]
    pub fn clock_bias_at_s(&self, t_sv_gpst_j2000_s: f64) -> f64 {
        self.inner.clock_bias_s(t_sv_gpst_j2000_s)
    }
}

/// One SBAS (geostationary) broadcast record from a RINEX NAV file.
#[wasm_bindgen]
#[derive(Clone, PartialEq)]
pub struct SbasRecordJs {
    pub(crate) inner: SbasRecord,
}

impl SbasRecordJs {
    pub(crate) fn from_core(inner: SbasRecord) -> Self {
        Self { inner }
    }
}

#[wasm_bindgen]
impl SbasRecordJs {
    /// Compare two SBAS records for equality.
    pub fn equals(&self, other: &SbasRecordJs) -> bool {
        self.inner == other.inner
    }

    /// RINEX satellite token such as `"S20"`.
    #[wasm_bindgen(getter)]
    pub fn satellite(&self) -> String {
        self.inner.satellite_id.to_string()
    }

    /// Reference epoch `t0`, GPST seconds past J2000.
    #[wasm_bindgen(getter, js_name = t0J2000S)]
    pub fn t0_j2000_s(&self) -> f64 {
        self.inner.t0_j2000_s()
    }

    /// Clock bias `aGf0`, seconds.
    #[wasm_bindgen(getter, js_name = af0S)]
    pub fn af0_s(&self) -> f64 {
        self.inner.af0_s
    }

    /// Relative frequency bias `aGf1`, seconds per second.
    #[wasm_bindgen(getter, js_name = af1SS)]
    pub fn af1_s_s(&self) -> f64 {
        self.inner.af1_s_s
    }

    /// Transmission time of message as stated, seconds of GPS week, or `undefined`.
    #[wasm_bindgen(getter, js_name = messageFrameTimeS)]
    pub fn message_frame_time_s(&self) -> Option<f64> {
        self.inner.message_frame_time_s
    }

    /// Transmission time of message in seconds of GPS week, or `undefined` when
    /// blank or stated as not known (`.9999E+09`).
    #[wasm_bindgen(getter, js_name = knownMessageFrameTimeS)]
    pub fn known_message_frame_time_s(&self) -> Option<f64> {
        self.inner.known_message_frame_time_s()
    }

    /// ECEF position `[x, y, z]` at `t0`, metres.
    #[wasm_bindgen(getter, js_name = positionM)]
    pub fn position_m(&self) -> Vec<f64> {
        self.inner.pos_m.to_vec()
    }

    /// ECEF velocity `[vx, vy, vz]` at `t0`, metres per second.
    #[wasm_bindgen(getter, js_name = velocityMS)]
    pub fn velocity_m_s(&self) -> Vec<f64> {
        self.inner.vel_m_s.to_vec()
    }

    /// ECEF acceleration `[ax, ay, az]`, metres per second squared.
    #[wasm_bindgen(getter, js_name = accelerationMS2)]
    pub fn acceleration_m_s2(&self) -> Vec<f64> {
        self.inner.acc_m_s2.to_vec()
    }

    /// Satellite health (0 is healthy).
    #[wasm_bindgen(getter)]
    pub fn health(&self) -> f64 {
        self.inner.health
    }

    /// Accuracy code (URA, metres) as stated, or `undefined`.
    #[wasm_bindgen(getter, js_name = uraM)]
    pub fn ura_m(&self) -> Option<f64> {
        self.inner.ura_m
    }

    /// Issue of data navigation (IODN) as stated, or `undefined`.
    #[wasm_bindgen(getter)]
    pub fn iodn(&self) -> Option<f64> {
        self.inner.iodn
    }

    /// Evaluate ECEF position (metres) and clock bias (seconds) at `tJ2000S`
    /// (GPS time), matching RTKLIB `seph2pos`.
    #[wasm_bindgen(js_name = positionClockAtJ2000S, unchecked_return_type = "SbasPositionClock")]
    pub fn position_clock_at_j2000_s(&self, t_j2000_s: f64) -> Result<JsValue, JsValue> {
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct SbasPositionClockJs {
            position_m: [f64; 3],
            clock_s: f64,
        }

        if !t_j2000_s.is_finite() {
            return Err(range_error("tJ2000S must be finite"));
        }
        let (position_m, clock_s) = self.inner.position_clock_at_j2000_s(t_j2000_s);
        if !position_m.iter().all(|v| v.is_finite()) || !clock_s.is_finite() {
            return Err(range_error(
                "SBAS position/clock evaluation overflowed to a non-finite value",
            ));
        }
        to_plain_js(
            &SbasPositionClockJs {
                position_m,
                clock_s,
            },
            "SbasPositionClock",
        )
    }
}

/// Klobuchar alpha and beta ionosphere coefficients (each a 4-element array).
#[wasm_bindgen]
pub struct KlobucharAlphaBetaJs {
    inner: KlobucharAlphaBeta,
}

#[wasm_bindgen]
impl KlobucharAlphaBetaJs {
    /// Alpha coefficients as a `Float64Array` of length 4.
    #[wasm_bindgen(getter)]
    pub fn alpha(&self) -> Vec<f64> {
        self.inner.alpha.to_vec()
    }

    /// Beta coefficients as a `Float64Array` of length 4.
    #[wasm_bindgen(getter)]
    pub fn beta(&self) -> Vec<f64> {
        self.inner.beta.to_vec()
    }
}

/// Broadcast ionosphere coefficients parsed from a RINEX NAV header.
#[wasm_bindgen]
pub struct IonoCorrectionsJs {
    inner: IonoCorrections,
}

impl IonoCorrectionsJs {
    pub(crate) fn from_core(inner: IonoCorrections) -> Self {
        Self { inner }
    }
}

#[wasm_bindgen]
impl IonoCorrectionsJs {
    /// GPS Klobuchar coefficients (`GPSA`/`GPSB` or a RINEX 4 frame). Eight zeros count
    /// as not transmitted, for every Klobuchar set here.
    #[wasm_bindgen(getter)]
    pub fn gps(&self) -> Option<KlobucharAlphaBetaJs> {
        self.inner.gps.map(|inner| KlobucharAlphaBetaJs { inner })
    }

    /// BeiDou Klobuchar coefficients (`BDSA`/`BDSB` or a RINEX 4 frame).
    #[wasm_bindgen(getter)]
    pub fn beidou(&self) -> Option<KlobucharAlphaBetaJs> {
        self.inner
            .beidou
            .map(|inner| KlobucharAlphaBetaJs { inner })
    }

    /// QZSS Klobuchar coefficients (`QZSA`/`QZSB` or a RINEX 4 frame).
    #[wasm_bindgen(getter)]
    pub fn qzss(&self) -> Option<KlobucharAlphaBetaJs> {
        self.inner.qzss.map(|inner| KlobucharAlphaBetaJs { inner })
    }

    /// NavIC Klobuchar coefficients (`IRNA`/`IRNB` or a RINEX 4 frame).
    #[wasm_bindgen(getter)]
    pub fn navic(&self) -> Option<KlobucharAlphaBetaJs> {
        self.inner.navic.map(|inner| KlobucharAlphaBetaJs { inner })
    }

    /// Galileo NeQuick G coefficients `[ai0, ai1, ai2]`, or `undefined`.
    #[wasm_bindgen(getter, js_name = galileoNequick)]
    pub fn galileo_nequick(&self) -> Option<Vec<f64>> {
        self.inner
            .galileo
            .map(|coeffs| vec![coeffs.ai0, coeffs.ai1, coeffs.ai2])
    }

    /// Galileo ionospheric disturbance flags word as stated, or `undefined`.
    #[wasm_bindgen(getter, js_name = galileoDisturbanceFlags)]
    pub fn galileo_disturbance_flags(&self) -> Option<f64> {
        self.inner.galileo_disturbance_flags
    }

    /// BeiDou BDGIM coefficients (nine), or `undefined`.
    #[wasm_bindgen(getter, js_name = beidouBdgim)]
    pub fn beidou_bdgim(&self) -> Option<Vec<f64>> {
        self.inner.beidou_bdgim.map(|coeffs| coeffs.to_vec())
    }
}

/// A parsed broadcast ephemeris store from a RINEX NAV file. `records` are the
/// usable GPS/Galileo/BeiDou records selected by the core default SPP policy.
#[wasm_bindgen]
pub struct BroadcastEphemeris {
    pub(crate) inner: Arc<CoreBroadcastStore>,
    leap_seconds: Option<f64>,
}

impl BroadcastEphemeris {
    /// Change the store. A source or a copy that shares it keeps the store it has.
    fn store_mut(&mut self) -> &mut CoreBroadcastStore {
        Arc::make_mut(&mut self.inner)
    }
}

/// Evaluation of a [`ModernBroadcastRecord`] (ECEF position, code-independent
/// clock, relativistic correction, and ECEF velocity).
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq)]
pub struct ModernBroadcastEvaluation {
    position_m: [f64; 3],
    clock_s: f64,
    clock_poly_s: f64,
    relativity_s: f64,
    velocity_m_s: [f64; 3],
}

#[wasm_bindgen]
impl ModernBroadcastEvaluation {
    /// Earth-fixed position `[x, y, z]` in metres.
    #[wasm_bindgen(getter, js_name = positionM)]
    pub fn position_m(&self) -> Vec<f64> {
        self.position_m.to_vec()
    }

    /// Code-independent satellite clock offset in seconds (including relativity).
    #[wasm_bindgen(getter, js_name = clockS)]
    pub fn clock_s(&self) -> f64 {
        self.clock_s
    }

    /// Polynomial clock offset `af0 + af1*dt + af2*dt^2` in seconds (excluding relativity).
    #[wasm_bindgen(getter, js_name = clockPolyS)]
    pub fn clock_poly_s(&self) -> f64 {
        self.clock_poly_s
    }

    /// Relativistic clock correction term in seconds.
    #[wasm_bindgen(getter, js_name = relativityS)]
    pub fn relativity_s(&self) -> f64 {
        self.relativity_s
    }

    /// Earth-fixed velocity `[vx, vy, vz]` in metres per second.
    #[wasm_bindgen(getter, js_name = velocityMS)]
    pub fn velocity_m_s(&self) -> Vec<f64> {
        self.velocity_m_s.to_vec()
    }

    pub fn equals(&self, other: &ModernBroadcastEvaluation) -> bool {
        self == other
    }
}

const MODERN_RECORD_KEYS: &[&str] = &[
    "satellite",
    "message",
    "clockEpoch",
    "toc",
    "toe",
    "elements",
    "clock",
    "adotMS",
    "deltaNDotRadS2",
    "health",
    "statedTransmissionTimeSow",
    "parameters",
];
const NAV_EPOCH_KEYS: &[&str] = &["year", "month", "day", "hour", "minute", "second"];
const WEEK_TOW_KEYS: &[&str] = &["scale", "week", "towS"];
const KEPLERIAN_KEYS: &[&str] = &[
    "sqrtA", "e", "i0", "omega0", "omega", "m0", "deltaN", "idot", "omegaDot", "cuc", "cus", "crc",
    "crs", "cic", "cis", "toeSow",
];
const CLOCK_POLY_KEYS: &[&str] = &["af0", "af1", "af2", "tocSow"];
const BEIDOU_CNAV_PARAM_KEYS: &[&str] = &[
    "kind",
    "satelliteType",
    "topSow",
    "sisai",
    "sismai",
    "integrity",
    "iscB1cdS",
    "iscB2adS",
    "tgdB1cpS",
    "tgdB2apS",
    "tgdB2biS",
    "iode",
    "iodc",
];
const NAVIC_L1_PARAM_KEYS: &[&str] = &[
    "kind",
    "iodec",
    "urai",
    "rsf",
    "tgdL1pL5S",
    "tgdSL5S",
    "iscSL1pS",
    "iscL1dL1pS",
    "iscL1pSS",
    "iscL1dSS",
];

pub(crate) fn req_f64_prop(obj: &JsValue, key: &str, container: &str) -> Result<f64, JsValue> {
    let val = js_sys::Reflect::get(obj, &JsValue::from_str(key))?;
    val.as_f64()
        .ok_or_else(|| type_error(&format!("{container}.{key} must be a number")))
}

pub(crate) fn opt_f64_prop(
    obj: &JsValue,
    key: &str,
    container: &str,
) -> Result<Option<f64>, JsValue> {
    let val = js_sys::Reflect::get(obj, &JsValue::from_str(key))?;
    if val.is_undefined() || val.is_null() {
        return Ok(None);
    }
    val.as_f64()
        .map(Some)
        .ok_or_else(|| type_error(&format!("{container}.{key} must be a number")))
}

fn i8_arg(value: f64, field: &str) -> Result<i8, JsValue> {
    if !value.is_finite()
        || value.fract() != 0.0
        || !(f64::from(i8::MIN)..=f64::from(i8::MAX)).contains(&value)
    {
        return Err(range_error(&format!(
            "{field} must be an integer between -128 and 127"
        )));
    }
    Ok(value as i8)
}

fn opt_i8_prop(obj: &JsValue, key: &str, container: &str) -> Result<Option<i8>, JsValue> {
    match opt_f64_prop(obj, key, container)? {
        Some(v) => Ok(Some(i8_arg(v, &format!("{container}.{key}"))?)),
        None => Ok(None),
    }
}

fn opt_u8_prop(obj: &JsValue, key: &str, container: &str) -> Result<Option<u8>, JsValue> {
    match opt_f64_prop(obj, key, container)? {
        Some(v) => Ok(Some(u8_arg(v, &format!("{container}.{key}"))?)),
        None => Ok(None),
    }
}

fn opt_u16_prop(obj: &JsValue, key: &str, container: &str) -> Result<Option<u16>, JsValue> {
    match opt_f64_prop(obj, key, container)? {
        Some(v) => Ok(Some(u16_arg(v, &format!("{container}.{key}"))?)),
        None => Ok(None),
    }
}

fn parse_nav_epoch_js(val: &JsValue, container: &str) -> Result<CoreNavEpoch, JsValue> {
    reject_unknown_keys(val, container, NAV_EPOCH_KEYS)?;
    Ok(CoreNavEpoch {
        year: i32_arg(
            req_f64_prop(val, "year", container)?,
            &format!("{container}.year"),
        )?,
        month: u8_arg(
            req_f64_prop(val, "month", container)?,
            &format!("{container}.month"),
        )?,
        day: u8_arg(
            req_f64_prop(val, "day", container)?,
            &format!("{container}.day"),
        )?,
        hour: u8_arg(
            req_f64_prop(val, "hour", container)?,
            &format!("{container}.hour"),
        )?,
        minute: u8_arg(
            req_f64_prop(val, "minute", container)?,
            &format!("{container}.minute"),
        )?,
        second: crate::error::require_finite(
            req_f64_prop(val, "second", container)?,
            &format!("{container}.second"),
        )?,
    })
}

fn parse_week_tow_js(
    val: &JsValue,
    default_scale: CoreTimeScale,
    container: &str,
) -> Result<GnssWeekTow, JsValue> {
    reject_unknown_keys(val, container, WEEK_TOW_KEYS)?;
    let scale = match opt_f64_prop(val, "scale", container)? {
        Some(s) => time_scale_arg(s)?.into(),
        None => default_scale,
    };
    let week = u32_arg(
        req_f64_prop(val, "week", container)?,
        &format!("{container}.week"),
    )?;
    let tow_s = req_f64_prop(val, "towS", container)?;
    GnssWeekTow::new(scale, week, tow_s).map_err(crate::tropo::time_model_error)
}

pub(crate) fn parse_keplerian_js(
    val: &JsValue,
    container: &str,
) -> Result<KeplerianElements, JsValue> {
    reject_unknown_keys(val, container, KEPLERIAN_KEYS)?;
    Ok(KeplerianElements {
        sqrt_a: req_f64_prop(val, "sqrtA", container)?,
        e: req_f64_prop(val, "e", container)?,
        i0: req_f64_prop(val, "i0", container)?,
        omega0: req_f64_prop(val, "omega0", container)?,
        omega: req_f64_prop(val, "omega", container)?,
        m0: req_f64_prop(val, "m0", container)?,
        delta_n: req_f64_prop(val, "deltaN", container)?,
        idot: req_f64_prop(val, "idot", container)?,
        omega_dot: req_f64_prop(val, "omegaDot", container)?,
        cuc: req_f64_prop(val, "cuc", container)?,
        cus: req_f64_prop(val, "cus", container)?,
        crc: req_f64_prop(val, "crc", container)?,
        crs: req_f64_prop(val, "crs", container)?,
        cic: req_f64_prop(val, "cic", container)?,
        cis: req_f64_prop(val, "cis", container)?,
        toe_sow: req_f64_prop(val, "toeSow", container)?,
    })
}

pub(crate) fn parse_clock_poly_js(
    val: &JsValue,
    container: &str,
) -> Result<ClockPolynomial, JsValue> {
    reject_unknown_keys(val, container, CLOCK_POLY_KEYS)?;
    Ok(ClockPolynomial {
        af0: req_f64_prop(val, "af0", container)?,
        af1: req_f64_prop(val, "af1", container)?,
        af2: req_f64_prop(val, "af2", container)?,
        toc_sow: req_f64_prop(val, "tocSow", container)?,
    })
}

fn parse_modern_parameters_js(val: &JsValue) -> Result<CoreModernNavParameters, JsValue> {
    use wasm_bindgen::JsCast;
    if !val.is_object() || val.is_null() || js_sys::Array::is_array(val) {
        return Err(type_error("parameters must be a tagged object"));
    }
    let kind = js_sys::Reflect::get(val, &JsValue::from_str("kind"))?
        .as_string()
        .ok_or_else(|| type_error("parameters.kind must be \"beidou\" or \"navic\""))?;
    match kind.as_str() {
        "beidou" => {
            reject_unknown_keys(val, "parameters", BEIDOU_CNAV_PARAM_KEYS)?;
            let mut f = CoreBeidouCnavFields::new();
            if let Some(st) = opt_f64_prop(val, "satelliteType", "parameters")? {
                f.satellite_type =
                    Some(parse_beidou_satellite_type(st, "parameters.satelliteType")?.into());
            }
            f.top_sow = opt_f64_prop(val, "topSow", "parameters")?;
            let sisai_val = js_sys::Reflect::get(val, &JsValue::from_str("sisai"))?;
            if !sisai_val.is_undefined() && !sisai_val.is_null() {
                if !js_sys::Array::is_array(&sisai_val) {
                    return Err(type_error("parameters.sisai must be a 4-element array"));
                }
                let arr = sisai_val.unchecked_ref::<js_sys::Array>();
                if arr.length() != 4 {
                    return Err(type_error(&format!(
                        "parameters.sisai must have length 4, got {}",
                        arr.length()
                    )));
                }
                for i in 0..4 {
                    let elem = arr.get(i);
                    if !elem.is_undefined() && !elem.is_null() {
                        let num = elem.as_f64().ok_or_else(|| {
                            type_error(&format!("parameters.sisai[{i}] must be a number or null"))
                        })?;
                        f.sisai[i as usize] = Some(i8_arg(num, &format!("parameters.sisai[{i}]"))?);
                    }
                }
            }
            f.sismai = opt_i8_prop(val, "sismai", "parameters")?;
            f.integrity = opt_u8_prop(val, "integrity", "parameters")?;
            f.isc_b1cd_s = opt_f64_prop(val, "iscB1cdS", "parameters")?;
            f.isc_b2ad_s = opt_f64_prop(val, "iscB2adS", "parameters")?;
            f.tgd_b1cp_s = opt_f64_prop(val, "tgdB1cpS", "parameters")?;
            f.tgd_b2ap_s = opt_f64_prop(val, "tgdB2apS", "parameters")?;
            f.tgd_b2bi_s = opt_f64_prop(val, "tgdB2biS", "parameters")?;
            f.iode = opt_u8_prop(val, "iode", "parameters")?;
            f.iodc = opt_u16_prop(val, "iodc", "parameters")?;
            Ok(CoreModernNavParameters::Beidou(f))
        }
        "navic" => {
            reject_unknown_keys(val, "parameters", NAVIC_L1_PARAM_KEYS)?;
            let mut f = CoreNavicL1Fields::new();
            f.iodec = opt_u8_prop(val, "iodec", "parameters")?;
            f.urai = opt_i8_prop(val, "urai", "parameters")?;
            f.rsf = opt_u8_prop(val, "rsf", "parameters")?;
            f.tgd_l1p_l5_s = opt_f64_prop(val, "tgdL1pL5S", "parameters")?;
            f.tgd_s_l5_s = opt_f64_prop(val, "tgdSL5S", "parameters")?;
            f.isc_s_l1p_s = opt_f64_prop(val, "iscSL1pS", "parameters")?;
            f.isc_l1d_l1p_s = opt_f64_prop(val, "iscL1dL1pS", "parameters")?;
            f.isc_l1p_s_s = opt_f64_prop(val, "iscL1pSS", "parameters")?;
            f.isc_l1d_s_s = opt_f64_prop(val, "iscL1dSS", "parameters")?;
            Ok(CoreModernNavParameters::Navic(f))
        }
        other => Err(type_error(&format!(
            "invalid parameters.kind {other:?}: expected \"beidou\" or \"navic\""
        ))),
    }
}

/// A BeiDou CNAV-1/2/3 or NavIC L1 RINEX 4 ephemeris and clock record.
#[wasm_bindgen]
#[derive(Clone, PartialEq)]
pub struct ModernBroadcastRecord {
    inner: CoreModernBroadcastRecord,
}

#[wasm_bindgen]
impl ModernBroadcastRecord {
    /// Construct and validate a modern broadcast record from a plain JS object
    /// covering every required and optional field.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_param_type = "ModernBroadcastRecordInput")] input: JsValue,
    ) -> Result<ModernBroadcastRecord, JsValue> {
        reject_unknown_keys(&input, "ModernBroadcastRecordInput", MODERN_RECORD_KEYS)?;
        let sat_str = js_sys::Reflect::get(&input, &JsValue::from_str("satellite"))?
            .as_string()
            .ok_or_else(|| type_error("satellite must be a string"))?;
        let satellite_id = GnssSatelliteId::from_str(&sat_str)
            .map_err(|e| type_error(&format!("invalid satellite token {sat_str:?}: {e}")))?;
        let msg_num = req_f64_prop(&input, "message", "ModernBroadcastRecordInput")?;
        let message: CoreModernNavMessage = parse_modern_nav_message(msg_num, "message")?.into();
        let default_scale = match message {
            CoreModernNavMessage::NavicL1 => CoreTimeScale::Gpst,
            _ => CoreTimeScale::Bdt,
        };
        let clock_epoch = parse_nav_epoch_js(
            &js_sys::Reflect::get(&input, &JsValue::from_str("clockEpoch"))?,
            "clockEpoch",
        )?;
        let toc = parse_week_tow_js(
            &js_sys::Reflect::get(&input, &JsValue::from_str("toc"))?,
            default_scale,
            "toc",
        )?;
        let toe = parse_week_tow_js(
            &js_sys::Reflect::get(&input, &JsValue::from_str("toe"))?,
            default_scale,
            "toe",
        )?;
        let elements = parse_keplerian_js(
            &js_sys::Reflect::get(&input, &JsValue::from_str("elements"))?,
            "elements",
        )?;
        let clock = parse_clock_poly_js(
            &js_sys::Reflect::get(&input, &JsValue::from_str("clock"))?,
            "clock",
        )?;
        let parameters = parse_modern_parameters_js(&js_sys::Reflect::get(
            &input,
            &JsValue::from_str("parameters"),
        )?)?;
        let mut record = CoreModernBroadcastRecord::new(
            satellite_id,
            message,
            clock_epoch,
            toc,
            toe,
            elements,
            clock,
            parameters,
        )
        .map_err(|e| core_error_js(&e))?;
        record.adot_m_s = opt_f64_prop(&input, "adotMS", "ModernBroadcastRecordInput")?;
        record.delta_n_dot_rad_s2 =
            opt_f64_prop(&input, "deltaNDotRadS2", "ModernBroadcastRecordInput")?;
        record.health = opt_u8_prop(&input, "health", "ModernBroadcastRecordInput")?;
        record.stated_transmission_time_sow = opt_f64_prop(
            &input,
            "statedTransmissionTimeSow",
            "ModernBroadcastRecordInput",
        )?;
        // Run core's full record validation (including optional fields set above).
        let mut validator = CoreBroadcastStore::new(Vec::new()).map_err(|e| core_error_js(&e))?;
        validator
            .extend_modern_records(core::iter::once(record.clone()))
            .map_err(|e| core_error_js(&e))?;
        Ok(Self { inner: record })
    }

    /// Parse a single RINEX 4 frame starting with its `> EPH ...` marker line.
    #[wasm_bindgen(js_name = fromRinex)]
    pub fn from_rinex(frame: &str) -> Result<ModernBroadcastRecord, JsValue> {
        let inner = CoreModernBroadcastRecord::from_rinex(frame).map_err(engine_error)?;
        Ok(Self { inner })
    }

    #[wasm_bindgen(skip_typescript, js_name = __cloneModernBroadcastRecordHandle)]
    pub fn __clone_handle(&self) -> ModernBroadcastRecord {
        self.clone()
    }

    #[wasm_bindgen(getter)]
    pub fn satellite(&self) -> String {
        self.inner.satellite_id.to_string()
    }

    #[wasm_bindgen(getter)]
    pub fn message(&self) -> ModernNavMessage {
        self.inner.message.into()
    }

    #[wasm_bindgen(getter, js_name = clockEpoch, unchecked_return_type = "RinexNavEpoch")]
    pub fn clock_epoch(&self) -> Result<JsValue, JsValue> {
        let e = self.inner.clock_epoch;
        to_plain_js(
            &serde_json::json!({
                "year": e.year,
                "month": e.month,
                "day": e.day,
                "hour": e.hour,
                "minute": e.minute,
                "second": e.second,
            }),
            "RinexNavEpoch",
        )
    }

    #[wasm_bindgen(getter, unchecked_return_type = "ModernNavWeekTow")]
    pub fn toc(&self) -> Result<JsValue, JsValue> {
        to_plain_js(
            &serde_json::json!({
                "scale": TimeScale::from(self.inner.toc.system) as u32,
                "week": self.inner.toc.week,
                "towS": self.inner.toc.tow_s,
            }),
            "ModernNavWeekTow",
        )
    }

    #[wasm_bindgen(getter, unchecked_return_type = "ModernNavWeekTow")]
    pub fn toe(&self) -> Result<JsValue, JsValue> {
        to_plain_js(
            &serde_json::json!({
                "scale": TimeScale::from(self.inner.toe.system) as u32,
                "week": self.inner.toe.week,
                "towS": self.inner.toe.tow_s,
            }),
            "ModernNavWeekTow",
        )
    }

    #[wasm_bindgen(getter)]
    pub fn elements(&self) -> KeplerianElementsJs {
        KeplerianElementsJs {
            inner: self.inner.elements,
        }
    }

    #[wasm_bindgen(getter)]
    pub fn clock(&self) -> ClockPolynomialJs {
        ClockPolynomialJs {
            inner: self.inner.clock,
        }
    }

    #[wasm_bindgen(getter, js_name = adotMS)]
    pub fn adot_m_s(&self) -> Option<f64> {
        self.inner.adot_m_s
    }

    #[wasm_bindgen(getter, js_name = deltaNDotRadS2)]
    pub fn delta_n_dot_rad_s2(&self) -> Option<f64> {
        self.inner.delta_n_dot_rad_s2
    }

    #[wasm_bindgen(getter)]
    pub fn health(&self) -> Option<u8> {
        self.inner.health
    }

    #[wasm_bindgen(getter, js_name = statedTransmissionTimeSow)]
    pub fn stated_transmission_time_sow(&self) -> Option<f64> {
        self.inner.stated_transmission_time_sow
    }

    #[wasm_bindgen(getter, js_name = transmissionTimeSow)]
    pub fn transmission_time_sow(&self) -> Option<f64> {
        self.inner.transmission_time_sow()
    }

    #[wasm_bindgen(getter, unchecked_return_type = "ModernNavParametersValue")]
    pub fn parameters(&self) -> Result<JsValue, JsValue> {
        let val = match self.inner.parameters {
            CoreModernNavParameters::Beidou(f) => serde_json::json!({
                "kind": "beidou",
                "satelliteType": f.satellite_type.map(|t| BeidouSatelliteType::from(t) as u32),
                "topSow": f.top_sow,
                "sisai": f.sisai,
                "sismai": f.sismai,
                "integrity": f.integrity,
                "iscB1cdS": f.isc_b1cd_s,
                "iscB2adS": f.isc_b2ad_s,
                "tgdB1cpS": f.tgd_b1cp_s,
                "tgdB2apS": f.tgd_b2ap_s,
                "tgdB2biS": f.tgd_b2bi_s,
                "iode": f.iode,
                "iodc": f.iodc,
            }),
            CoreModernNavParameters::Navic(f) => serde_json::json!({
                "kind": "navic",
                "iodec": f.iodec,
                "urai": f.urai,
                "rsf": f.rsf,
                "tgdL1pL5S": f.tgd_l1p_l5_s,
                "tgdSL5S": f.tgd_s_l5_s,
                "iscSL1pS": f.isc_s_l1p_s,
                "iscL1dL1pS": f.isc_l1d_l1p_s,
                "iscL1pSS": f.isc_l1p_s_s,
                "iscL1dSS": f.isc_l1d_s_s,
            }),
            _ => serde_json::json!({ "kind": "unknown" }),
        };
        to_plain_js(&val, "ModernNavParametersValue")
    }

    #[wasm_bindgen(getter)]
    pub fn issue(&self) -> Option<u8> {
        self.inner.issue()
    }

    #[wasm_bindgen(getter, js_name = validityLimitS)]
    pub fn validity_limit_s(&self) -> Option<f64> {
        self.inner.validity_limit_s()
    }

    #[wasm_bindgen(getter, js_name = isUsable)]
    pub fn is_usable(&self) -> bool {
        self.inner.is_usable()
    }

    #[wasm_bindgen(getter, js_name = deltaAM)]
    pub fn delta_a_m(&self) -> Option<f64> {
        self.inner.delta_a_m()
    }

    /// Evaluate Earth-fixed orbit, code-independent clock, and velocity at
    /// offsets `(toeOffsetS, tocOffsetS)` from `toe` and `toc` in seconds.
    pub fn evaluate(
        &self,
        toe_offset_s: f64,
        toc_offset_s: f64,
    ) -> Result<ModernBroadcastEvaluation, JsValue> {
        let (state, velocity_m_s) = self
            .inner
            .evaluate(toe_offset_s, toc_offset_s)
            .map_err(|e| core_error_js(&e))?;
        Ok(ModernBroadcastEvaluation {
            position_m: [state.orbit.x_m, state.orbit.y_m, state.orbit.z_m],
            clock_s: state.clock.dt_clock_total_s,
            clock_poly_s: state.clock.dt_clock_poly_s,
            relativity_s: state.clock.dt_rel_s,
            velocity_m_s,
        })
    }

    /// Code-specific BeiDou group delay in seconds relative to B3I. Throws a
    /// typed `MISSING_BROADCAST_GROUP_DELAY` error if missing or inapplicable.
    #[wasm_bindgen(js_name = beidouCodeDelayS)]
    pub fn beidou_code_delay_s(
        &self,
        #[wasm_bindgen(unchecked_param_type = "BeidouSppSignal")] signal: f64,
    ) -> Result<f64, JsValue> {
        let signal = parse_beidou_spp_signal(signal, "signal")?;
        self.inner
            .beidou_code_delay_s(signal.into())
            .map_err(|e| core_error_js(&e))
    }

    /// Code-specific BeiDou group delay in metres relative to B3I. Refuses
    /// missing, inapplicable, or overflowing/non-finite delays with a typed
    /// `MISSING_BROADCAST_GROUP_DELAY` error.
    #[wasm_bindgen(js_name = beidouCodeDelayM)]
    pub fn beidou_code_delay_m(
        &self,
        #[wasm_bindgen(unchecked_param_type = "BeidouSppSignal")] signal: f64,
    ) -> Result<f64, JsValue> {
        let signal = parse_beidou_spp_signal(signal, "signal")?;
        let core_signal: CoreBeidouSppSignal = signal.into();
        let delay_s = self
            .inner
            .beidou_code_delay_s(core_signal)
            .map_err(|e| core_error_js(&e))?;
        let delay_m = delay_s * C_M_S;
        if !delay_m.is_finite() {
            return Err(core_error_js(
                &sidereon_core::Error::MissingBroadcastGroupDelay(format!(
                    "{} {} group delay in metres for {core_signal:?} is not finite",
                    self.inner.satellite_id,
                    self.inner.message.rinex_token()
                )),
            ));
        }
        Ok(delay_m)
    }

    /// Ionosphere-free BeiDou code delay in seconds for `(first, second)`.
    #[wasm_bindgen(js_name = beidouIonosphereFreeDelayS)]
    pub fn beidou_ionosphere_free_delay_s(
        &self,
        #[wasm_bindgen(unchecked_param_type = "BeidouSppSignal")] first: f64,
        #[wasm_bindgen(unchecked_param_type = "BeidouSppSignal")] second: f64,
    ) -> Result<f64, JsValue> {
        let first = parse_beidou_spp_signal(first, "first")?;
        let second = parse_beidou_spp_signal(second, "second")?;
        self.inner
            .beidou_ionosphere_free_delay_s(first.into(), second.into())
            .map_err(|e| core_error_js(&e))
    }

    /// NavIC L1 pilot (`data = false`) or data (`data = true`) group delay in seconds.
    #[wasm_bindgen(js_name = navicL1CodeDelayS)]
    pub fn navic_l1_code_delay_s(&self, data: bool) -> Result<f64, JsValue> {
        self.inner
            .navic_l1_code_delay_s(data)
            .map_err(|e| core_error_js(&e))
    }

    /// NavIC L5 group delay in seconds converted from the L1 message's reference signal.
    #[wasm_bindgen(js_name = navicL5CodeDelayS)]
    pub fn navic_l5_code_delay_s(&self) -> Result<f64, JsValue> {
        self.inner
            .navic_l5_code_delay_s()
            .map_err(|e| core_error_js(&e))
    }

    /// Serialize this record as a single RINEX 4 ephemeris frame.
    #[wasm_bindgen(js_name = toRinex)]
    pub fn to_rinex(&self) -> Result<String, JsValue> {
        self.inner.to_rinex().map_err(engine_error)
    }

    /// Compare two modern broadcast records for exact equality.
    pub fn equals(&self, other: &ModernBroadcastRecord) -> bool {
        self.inner == other.inner
    }
}

/// One supported RINEX NAV block that the core parser could not represent.
///
/// The diagnostic is retained by [`parseRinexNavLenient`] instead of turning a
/// malformed supported block into a fatal whole-file error.
#[wasm_bindgen]
pub struct SkippedNavBlock {
    inner: CoreSkippedNavBlock,
}

#[wasm_bindgen]
impl SkippedNavBlock {
    /// Satellite token from the skipped block, such as `"G01"`.
    #[wasm_bindgen(getter)]
    pub fn satellite(&self) -> String {
        self.inner.satellite.clone()
    }

    /// Core parser diagnostic explaining why the block was skipped.
    #[wasm_bindgen(getter)]
    pub fn message(&self) -> String {
        self.inner.message.clone()
    }

    /// One-based line number of the block's first line.
    #[wasm_bindgen(getter)]
    pub fn line(&self) -> usize {
        self.inner.line
    }
}

/// A departure from the format read through, with its line.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct NavDiagnosticJs {
    line: usize,
    satellite: String,
    message: String,
}

fn diagnostics_to_js(
    diagnostics: &[sidereon_core::rinex::nav::NavDiagnostic],
) -> Result<JsValue, JsValue> {
    let rows: Vec<NavDiagnosticJs> = diagnostics
        .iter()
        .map(|diagnostic| NavDiagnosticJs {
            line: diagnostic.line,
            satellite: diagnostic.satellite.clone(),
            message: diagnostic.error.to_string(),
        })
        .collect();
    crate::error::to_plain_js(&rows, "RINEX NAV departures")
}

/// A navigation block of a kind `parseRinexNavLenient` does not return as a
/// broadcast record: GLONASS, SBAS, system time offset, Earth orientation,
/// ionosphere, and the BeiDou CNAV-1/2/3 and NavIC L1 frames.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct OtherNavBlockJs {
    line: usize,
    satellite: String,
    message_token: Option<String>,
    kind: String,
}

/// Result of lenient RINEX NAV parsing.
///
/// `records` contains the supported records in file order and `skipped`
/// contains malformed supported blocks reported by the core parser.
#[wasm_bindgen]
pub struct RinexNavParse {
    inner: CoreNavParse,
}

#[wasm_bindgen]
impl RinexNavParse {
    /// Supported broadcast records in file order.
    #[wasm_bindgen(getter)]
    pub fn records(&self) -> Vec<BroadcastRecordJs> {
        self.inner
            .records
            .iter()
            .cloned()
            .map(BroadcastRecordJs::from_core)
            .collect()
    }

    /// Supported blocks skipped by the lenient core parser, in file order.
    #[wasm_bindgen(getter)]
    pub fn skipped(&self) -> Vec<SkippedNavBlock> {
        self.inner
            .skipped
            .iter()
            .cloned()
            .map(|inner| SkippedNavBlock { inner })
            .collect()
    }

    /// Number of supported records returned by the parser.
    #[wasm_bindgen(getter, js_name = recordCount)]
    pub fn record_count(&self) -> usize {
        self.inner.records.len()
    }

    /// Number of supported blocks skipped by the parser.
    #[wasm_bindgen(getter, js_name = skippedCount)]
    pub fn skipped_count(&self) -> usize {
        self.inner.skipped.len()
    }

    /// Departures from the format read through, as `{ line, satellite,
    /// message }`.
    #[wasm_bindgen(getter, unchecked_return_type = "RinexNavDiagnostic[]")]
    pub fn departures(&self) -> Result<JsValue, JsValue> {
        diagnostics_to_js(&self.inner.departures)
    }

    /// Blocks of kinds this reader does not return as broadcast records, as
    /// `{ line, satellite, messageToken, kind }`.
    #[wasm_bindgen(getter, unchecked_return_type = "RinexNavOtherBlock[]")]
    pub fn other(&self) -> Result<JsValue, JsValue> {
        let rows: Vec<OtherNavBlockJs> = self
            .inner
            .other
            .iter()
            .map(|block| OtherNavBlockJs {
                line: block.line,
                satellite: block.satellite.clone(),
                message_token: block.message_token.clone(),
                kind: format!("{:?}", block.kind),
            })
            .collect();
        crate::error::to_plain_js(&rows, "other RINEX NAV blocks")
    }
}

/// Store-level broadcast ephemeris evaluation at a J2000 query epoch.
#[wasm_bindgen]
pub struct BroadcastStoreEvaluation {
    satellite: String,
    t_j2000_s: f64,
    position_m: [f64; 3],
    clock_s: f64,
}

#[wasm_bindgen]
impl BroadcastStoreEvaluation {
    #[wasm_bindgen(getter)]
    pub fn satellite(&self) -> String {
        self.satellite.clone()
    }

    #[wasm_bindgen(getter, js_name = tJ2000S)]
    pub fn t_j2000_s(&self) -> f64 {
        self.t_j2000_s
    }

    #[wasm_bindgen(getter, js_name = positionM)]
    pub fn position_m(&self) -> Vec<f64> {
        self.position_m.to_vec()
    }

    #[wasm_bindgen(getter, js_name = clockS)]
    pub fn clock_s(&self) -> f64 {
        self.clock_s
    }
}

#[wasm_bindgen]
impl BroadcastEphemeris {
    #[wasm_bindgen(js_name = selectedPositionClockAtExactQueries, unchecked_return_type = "Ut1Validated<SelectedPositionClock> | null")]
    pub fn selected_position_clock_at_exact_queries(
        &self,
        satellite: &str,
        state_epoch: &ExactEpochQueryValue,
        selection_epoch: &ExactEpochQueryValue,
    ) -> Result<JsValue, JsValue> {
        let satellite = GnssSatelliteId::from_str(satellite)
            .map_err(|_| type_error("invalid satellite token"))?;
        crate::sp3::selected_position_clock_at_queries(
            self.inner.as_ref(),
            satellite,
            state_epoch,
            selection_epoch,
        )
    }

    #[wasm_bindgen(js_name = transmitEpochClockAtExactQueries, unchecked_return_type = "Ut1Validated<number> | null")]
    pub fn transmit_epoch_clock_at_exact_queries(
        &self,
        satellite: &str,
        state_epoch: &ExactEpochQueryValue,
        selection_epoch: &ExactEpochQueryValue,
    ) -> Result<JsValue, JsValue> {
        let satellite = GnssSatelliteId::from_str(satellite)
            .map_err(|_| type_error("invalid satellite token"))?;
        crate::sp3::transmit_epoch_clock_at_queries(
            self.inner.as_ref(),
            satellite,
            state_epoch,
            selection_epoch,
        )
    }

    #[wasm_bindgen(js_name = ephemerisVarianceAtExactQuery)]
    pub fn ephemeris_variance_at_exact_query(
        &self,
        satellite: &str,
        state_epoch: &ExactEpochQueryValue,
        selection_epoch: &ExactEpochQueryValue,
    ) -> Result<f64, JsValue> {
        let satellite = GnssSatelliteId::from_str(satellite)
            .map_err(|_| type_error("invalid satellite token"))?;
        Ok(crate::sp3::precise_variance_at_queries(
            self.inner.as_ref(),
            satellite,
            state_epoch,
            selection_epoch,
        ))
    }

    #[wasm_bindgen(js_name = clockRelativityAtExactQuery, unchecked_return_type = "ClockRelativity")]
    pub fn clock_relativity_at_exact_query(
        &self,
        satellite: &str,
        state_epoch: &ExactEpochQueryValue,
        position_ecef_m: Vec<f64>,
    ) -> Result<JsValue, JsValue> {
        let satellite = GnssSatelliteId::from_str(satellite)
            .map_err(|_| type_error("invalid satellite token"))?;
        let position_ecef_m: [f64; 3] = position_ecef_m
            .try_into()
            .map_err(|_| type_error("positionEcefM must contain exactly three coordinates"))?;
        crate::sp3::precise_clock_relativity_at_query(
            self.inner.as_ref(),
            satellite,
            state_epoch,
            position_ecef_m,
        )
    }

    /// Time scale this source's epochs are queried in, or `undefined` if undeclared.
    #[wasm_bindgen(getter, js_name = queryTimeScale)]
    pub fn query_time_scale(&self) -> Option<TimeScale> {
        EphemerisSource::query_time_scale(self.inner.as_ref()).map(Into::into)
    }

    /// Position in ECEF metres and optional clock offset in seconds at `tJ2000S`
    /// for the record selected at `selectionJ2000S`, returning `null` when no
    /// position is available.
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
        let satellite = GnssSatelliteId::from_str(satellite)
            .map_err(|_| type_error("invalid satellite token"))?;
        crate::sp3::position_optional_clock_selected_at_j2000_s(
            self.inner.as_ref(),
            satellite,
            t_j2000_s,
            selection_j2000_s,
        )
    }

    /// Time scale of the receive epochs RINEX SPP assembly supplies to the solver.
    #[wasm_bindgen(getter, js_name = rinexSppReceiveTimeScale)]
    pub fn rinex_spp_receive_time_scale(&self) -> Option<TimeScale> {
        RinexSppAssemblySource::rinex_spp_receive_time_scale(self.inner.as_ref()).map(Into::into)
    }

    /// View this broadcast store as a polymorphic [`EphemerisSource`] handle.
    #[wasm_bindgen(js_name = asEphemerisSource)]
    pub fn as_ephemeris_source(&self) -> crate::ephemeris_source::EphemerisSource {
        crate::ephemeris_source::EphemerisSource::from_broadcast(Arc::clone(&self.inner))
    }

    #[wasm_bindgen(js_name = __cloneHandle, skip_typescript)]
    pub fn clone_handle(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
            leap_seconds: self.leap_seconds,
        }
    }

    /// Create an empty broadcast ephemeris store (useful for populating with
    /// [`extendModernRecords`]).
    pub fn empty() -> Result<BroadcastEphemeris, JsValue> {
        let inner = Arc::new(CoreBroadcastStore::new(Vec::new()).map_err(|e| core_error_js(&e))?);
        Ok(BroadcastEphemeris {
            inner,
            leap_seconds: None,
        })
    }

    /// Active navigation-message generation preference (`PreferLegacy` or `PreferModern`).
    #[wasm_bindgen(getter, js_name = messagePreference)]
    pub fn message_preference(&self) -> NavMessagePreference {
        self.inner.message_preference().into()
    }

    /// Set whether this store prefers legacy or modern (BeiDou CNAV / NavIC L1)
    /// navigation records when both are present.
    #[wasm_bindgen(js_name = setMessagePreference)]
    pub fn set_message_preference(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "NavMessagePreference")] preference: f64,
    ) -> Result<(), JsValue> {
        let core_pref: CoreNavMessagePreference = parse_nav_message_preference(preference)?.into();
        self.store_mut().set_message_preference(core_pref);
        Ok(())
    }

    /// BeiDou CNAV and NavIC L1 modern broadcast records held by this store.
    #[wasm_bindgen(getter, js_name = modernRecords)]
    pub fn modern_records(&self) -> Vec<ModernBroadcastRecord> {
        self.inner
            .modern_records()
            .iter()
            .cloned()
            .map(|inner| ModernBroadcastRecord { inner })
            .collect()
    }

    /// Number of modern broadcast records held by this store.
    #[wasm_bindgen(getter, js_name = modernRecordCount)]
    pub fn modern_record_count(&self) -> usize {
        self.inner.modern_records().len()
    }

    /// Validate and append modern broadcast records to this store.
    #[wasm_bindgen(js_name = extendModernRecords)]
    pub fn extend_modern_records(
        &mut self,
        records: Vec<ModernBroadcastRecord>,
    ) -> Result<(), JsValue> {
        self.store_mut()
            .extend_modern_records(records.into_iter().map(|record| record.inner))
            .map_err(|e| core_error_js(&e))
    }

    /// Selected BeiDou CNAV or NavIC L1 record at GPST J2000 seconds `tJ2000S`
    /// under the store's current message preference and first BeiDou SPP signal,
    /// or `undefined` when a legacy record wins or none covers the epoch.
    #[wasm_bindgen(js_name = selectModernRecordAt)]
    pub fn select_modern_record_at(
        &self,
        satellite: &str,
        t_j2000_s: f64,
    ) -> Result<Option<ModernBroadcastRecord>, JsValue> {
        if !t_j2000_s.is_finite() {
            return Err(range_error("tJ2000S must be a finite number"));
        }
        let sat = GnssSatelliteId::from_str(satellite)
            .map_err(|_| type_error(&format!("invalid satellite token: {satellite}")))?;
        Ok(self
            .inner
            .select_modern_record_at(sat, t_j2000_s)
            .cloned()
            .map(|inner| ModernBroadcastRecord { inner }))
    }

    /// Usable modern ephemeris of `message` and `issue` nearest to `tJ2000S`,
    /// or `undefined` when none matches within validity.
    #[wasm_bindgen(js_name = selectModernByIssueAt)]
    pub fn select_modern_by_issue_at(
        &self,
        satellite: &str,
        #[wasm_bindgen(unchecked_param_type = "ModernNavMessage")] message: f64,
        issue: f64,
        t_j2000_s: f64,
    ) -> Result<Option<ModernBroadcastRecord>, JsValue> {
        if !t_j2000_s.is_finite() {
            return Err(range_error("tJ2000S must be a finite number"));
        }
        let sat = GnssSatelliteId::from_str(satellite)
            .map_err(|_| type_error(&format!("invalid satellite token: {satellite}")))?;
        let message: CoreModernNavMessage = parse_modern_nav_message(message, "message")?.into();
        let issue = u8_arg(issue, "issue")?;
        Ok(self
            .inner
            .select_modern_by_issue_at(sat, message, issue, t_j2000_s)
            .cloned()
            .map(|inner| ModernBroadcastRecord { inner }))
    }

    /// Nominal single-frequency group delay (seconds) of the record selected
    /// for `satellite` at `tJ2000S`, or `undefined` when unavailable.
    #[wasm_bindgen(js_name = singleFrequencyGroupDelayS)]
    pub fn single_frequency_group_delay_s(
        &self,
        satellite: &str,
        t_j2000_s: f64,
    ) -> Result<Option<f64>, JsValue> {
        if !t_j2000_s.is_finite() {
            return Err(range_error("tJ2000S must be a finite number"));
        }
        let sat = GnssSatelliteId::from_str(satellite)
            .map_err(|_| type_error(&format!("invalid satellite token: {satellite}")))?;
        Ok(self.inner.single_frequency_group_delay_s(sat, t_j2000_s))
    }

    /// Active record selection policy (`RtklibNearestReference` or `LatestUsable`).
    #[wasm_bindgen(getter, js_name = selectionPolicy)]
    pub fn selection_policy(&self) -> BroadcastSelectionPolicy {
        self.inner.selection_policy().into()
    }

    /// Set the broadcast record selection policy.
    #[wasm_bindgen(js_name = setSelectionPolicy)]
    pub fn set_selection_policy(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "BroadcastSelectionPolicy")] policy: f64,
    ) -> Result<(), JsValue> {
        let core_policy: CoreBroadcastSelectionPolicy = parse_selection_policy(policy)?.into();
        self.store_mut().set_selection_policy(core_policy);
        Ok(())
    }

    /// Configured BeiDou SPP carrier pair `[first, second]` (defaults to `[B1i, B3i]`).
    #[wasm_bindgen(getter, js_name = beidouSppSignals, unchecked_return_type = "[BeidouSppSignal, BeidouSppSignal]")]
    pub fn beidou_spp_signals(&self) -> Result<JsValue, JsValue> {
        let (first, second) = self.inner.beidou_spp_signals();
        let first = BeidouSppSignal::from(first) as u32;
        let second = BeidouSppSignal::from(second) as u32;
        to_plain_js(&[first, second], "[BeidouSppSignal, BeidouSppSignal]")
    }

    /// Select the BeiDou carriers for SPP and differential code pseudoranges.
    /// Both carriers must be distinct.
    #[wasm_bindgen(js_name = setBeidouSppSignals)]
    pub fn set_beidou_spp_signals(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "BeidouSppSignal")] first: f64,
        #[wasm_bindgen(unchecked_param_type = "BeidouSppSignal")] second: f64,
    ) -> Result<(), JsValue> {
        let first_core: CoreBeidouSppSignal = parse_beidou_spp_signal(first, "first")?.into();
        let second_core: CoreBeidouSppSignal = parse_beidou_spp_signal(second, "second")?.into();
        self.store_mut()
            .set_beidou_spp_signals(first_core, second_core)
            .map_err(engine_error)
    }

    /// Bias-corrected ionosphere-free code (metres) from two raw BeiDou
    /// pseudoranges at `receiveEpoch`, using the configured carriers and the
    /// selected navigation record's group delays.
    #[wasm_bindgen(js_name = beidouIonosphereFreeCodeAt)]
    pub fn beidou_ionosphere_free_code_at(
        &self,
        satellite: &str,
        receive_epoch: &RtklibEpoch,
        first_m: f64,
        second_m: f64,
    ) -> Result<Option<f64>, JsValue> {
        let sat = GnssSatelliteId::from_str(satellite)
            .map_err(|_| type_error(&format!("invalid satellite token: {satellite}")))?;
        Ok(self
            .inner
            .beidou_ionosphere_free_code_at(sat, receive_epoch.0, first_m, second_m))
    }

    /// SBAS broadcast records held by this store, in file order.
    #[wasm_bindgen(getter, js_name = sbasRecords)]
    pub fn sbas_records(&self) -> Vec<SbasRecordJs> {
        self.inner
            .sbas_records()
            .iter()
            .copied()
            .map(SbasRecordJs::from_core)
            .collect()
    }

    /// Number of SBAS broadcast records held by this store.
    #[wasm_bindgen(getter, js_name = sbasRecordCount)]
    pub fn sbas_record_count(&self) -> usize {
        self.inner.sbas_records().len()
    }

    /// Solve SPP against this broadcast store using separate raw pseudoranges
    /// for satellite placement (`SppPlacementOptions`).
    ///
    /// The call is synchronous and blocks its thread; see `SppRequest`.
    #[wasm_bindgen(js_name = solveSppWithPlacementPseudoranges)]
    pub fn solve_spp_with_placement_pseudoranges(
        &self,
        #[wasm_bindgen(unchecked_param_type = "SppRequest")] request: JsValue,
        #[wasm_bindgen(unchecked_param_type = "SppPlacementOptions")] placement: JsValue,
    ) -> Result<crate::spp::SppSolution, JsValue> {
        crate::spp::solve_with_placement_pseudoranges_for_eph(
            self.inner.as_ref(),
            request,
            placement,
        )
    }

    /// Solve SPP and Doppler velocity against this broadcast store with
    /// explicit [`DopplerVelocityOptions`].
    ///
    /// The call is synchronous and blocks its thread; see `SppRequest`.
    #[wasm_bindgen(js_name = solveSppWithDopplerVelocityWithOptions)]
    pub fn solve_spp_with_doppler_velocity_with_options(
        &self,
        #[wasm_bindgen(unchecked_param_type = "SppRequest")] request: JsValue,
        #[wasm_bindgen(unchecked_param_type = "SppDopplerObservation[]")]
        doppler_observations: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "DopplerVelocityOptions | null")]
        options: JsValue,
    ) -> Result<crate::spp::SppDopplerSolution, JsValue> {
        crate::spp::solve_with_doppler_velocity_with_options_for_eph(
            self.inner.as_ref(),
            request,
            doppler_observations,
            options,
        )
    }

    /// Satellite ECEF velocity in m/s at a split transmission epoch for the record selected at reception.
    #[wasm_bindgen(js_name = velocitySelectedAtExactQuery)]
    pub fn velocity_selected_at_exact_query(
        &self,
        satellite: &str,
        state_epoch: &ExactEpochQueryValue,
        selection_j2000_s: f64,
    ) -> Result<Vec<f64>, JsValue> {
        let satellite = GnssSatelliteId::from_str(satellite)
            .map_err(|_| type_error("invalid satellite token"))?;
        crate::sp3::velocity_selected_at_query(
            self.inner.as_ref(),
            satellite,
            state_epoch,
            selection_j2000_s,
        )
    }

    /// Broadcast velocity in m/s at a split transmission epoch for the record selected
    /// at `selectionEpoch` and, when supplied, by GPS `iode`.
    #[wasm_bindgen(js_name = recordVelocityAtExactQueries)]
    pub fn record_velocity_at_exact_queries(
        &self,
        satellite: &str,
        iode: Option<f64>,
        state_epoch: &ExactEpochQueryValue,
        selection_epoch: &ExactEpochQueryValue,
    ) -> Result<Vec<f64>, JsValue> {
        let satellite = GnssSatelliteId::from_str(satellite)
            .map_err(|_| type_error("invalid satellite token"))?;
        let iode = match iode {
            Some(value) => {
                let idx = index_arg(value, "iode")?;
                Some(
                    u8::try_from(idx)
                        .map_err(|_| range_error("iode must be an integer from 0 through 255"))?,
                )
            }
            None => None,
        };
        IssueAwareBroadcast::record_velocity_at_epoch_query(
            self.inner.as_ref(),
            satellite,
            iode,
            &state_epoch.core(),
            &selection_epoch.core(),
        )
        .map(|velocity| velocity.to_vec())
        .map_err(|error| {
            crate::core_error::observables_error_js(
                &crate::core_error::ObservablesErrorDetail::from(&error),
            )
        })
    }

    /// Usable GPS, Galileo, and BeiDou broadcast records in file order.
    #[wasm_bindgen(getter)]
    pub fn records(&self) -> Vec<BroadcastRecordJs> {
        self.inner
            .records()
            .iter()
            .cloned()
            .map(BroadcastRecordJs::from_core)
            .collect()
    }

    /// GLONASS broadcast records in file order, unhealthy ones included; a
    /// query applies the health rule to the record it selects.
    #[wasm_bindgen(getter, js_name = glonassRecords)]
    pub fn glonass_records(&self) -> Vec<GlonassRecordJs> {
        self.inner
            .glonass_records()
            .iter()
            .cloned()
            .map(GlonassRecordJs::from_core)
            .collect()
    }

    /// The FDMA frequency channel of each GLONASS slot, as the records state it.
    #[wasm_bindgen(
        getter,
        js_name = glonassFrequencyChannels,
        unchecked_return_type = "Record<string, number>"
    )]
    pub fn glonass_frequency_channels(&self) -> Result<JsValue, JsValue> {
        let channels: std::collections::BTreeMap<String, i8> = self
            .inner
            .glonass_frequency_channels()
            .into_iter()
            .map(|(slot, channel)| (slot.to_string(), channel))
            .collect();
        to_plain_js(&channels, "glonassFrequencyChannels")
    }

    /// The GPS, QZSS, Galileo, BeiDou or NavIC record that `evaluate` takes for a satellite
    /// at `tJ2000S`, GPS seconds past J2000, or `undefined` where there is none. The caller
    /// frees it. `selectModernRecordAt` gives the messages without a plain record.
    #[wasm_bindgen(js_name = selectRecordAt)]
    pub fn select_record_at(
        &self,
        satellite: &str,
        t_j2000_s: f64,
    ) -> Result<Option<BroadcastRecordJs>, JsValue> {
        let t_j2000_s = require_finite(t_j2000_s, "tJ2000S")?;
        Ok(self
            .inner
            .select_record_at(parse_satellite(satellite)?, t_j2000_s)
            .copied()
            .map(BroadcastRecordJs::from_core))
    }

    /// The record of `message` with this issue of data that is valid at `tJ2000S`, GPS
    /// seconds past J2000, or `undefined`. The issue is the IODE of GPS and QZSS, IODnav of
    /// Galileo, AODE of BeiDou and IODEC of NavIC. The caller frees the record.
    #[wasm_bindgen(js_name = selectByIssueAt)]
    pub fn select_by_issue_at(
        &self,
        satellite: &str,
        #[wasm_bindgen(unchecked_param_type = "NavMessage")] message: f64,
        issue: f64,
        t_j2000_s: f64,
    ) -> Result<Option<BroadcastRecordJs>, JsValue> {
        let t_j2000_s = require_finite(t_j2000_s, "tJ2000S")?;
        let message = nav_message_arg(message)?;
        let issue = BroadcastIssue {
            issue: u32_arg(issue, "issue")?,
            message,
        };
        Ok(self
            .inner
            .select_by_issue_at(parse_satellite(satellite)?, issue, message, t_j2000_s)
            .copied()
            .map(BroadcastRecordJs::from_core))
    }

    /// The position and clock of a GPS satellite from the LNAV record with this IODE at
    /// `tJ2000S`, GPS seconds past J2000, or `undefined` where no valid record has it.
    #[wasm_bindgen(js_name = stateByIodeAt)]
    pub fn state_by_iode_at(
        &self,
        satellite: &str,
        iode: f64,
        t_j2000_s: f64,
    ) -> Result<Option<BroadcastStoreEvaluation>, JsValue> {
        let t_j2000_s = require_finite(t_j2000_s, "tJ2000S")?;
        let satellite = parse_satellite(satellite)?;
        Ok(self
            .inner
            .state_by_iode_at(satellite, u8_arg(iode, "iode")?, t_j2000_s)
            .map(|(position_m, clock_s)| BroadcastStoreEvaluation {
                satellite: satellite.to_string(),
                t_j2000_s,
                position_m,
                clock_s,
            }))
    }

    /// Keep the GPS, QZSS, Galileo, BeiDou and NavIC records for which `keep` returns
    /// `true`. GLONASS, SBAS and modern records stay.
    ///
    /// `keep` frees the record it gets. It can also get Galileo records that `records` does
    /// not list, which group delays are taken from. An exception it throws ends the call and
    /// leaves the store as it was. An `EphemerisSource` made before keeps all records.
    pub fn retain(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "(record: BroadcastRecordJs) => boolean")]
        keep: &js_sys::Function,
    ) -> Result<(), JsValue> {
        let mut store = CoreBroadcastStore::clone(&self.inner);
        let mut failure = None;
        store.retain(|record| {
            if failure.is_some() {
                return true;
            }
            let record = JsValue::from(BroadcastRecordJs::from_core(*record));
            keep.call1(&JsValue::UNDEFINED, &record)
                .and_then(|answer| crate::error::kept(&answer))
                .unwrap_or_else(|error| {
                    failure = Some(error);
                    true
                })
        });
        if let Some(error) = failure {
            return Err(error);
        }
        self.inner = Arc::new(store);
        Ok(())
    }

    /// The header of the file that the store was read from, or `null`.
    #[wasm_bindgen(getter, unchecked_return_type = "RinexNavHeader | null")]
    pub fn header(&self) -> Result<JsValue, JsValue> {
        self.inner
            .header()
            .map_or(Ok(JsValue::NULL), crate::nav_file::header_to_js)
    }

    /// Broadcast ionosphere coefficients parsed from the NAV header.
    #[wasm_bindgen(getter, js_name = ionoCorrections)]
    pub fn iono_corrections(&self) -> IonoCorrectionsJs {
        IonoCorrectionsJs {
            inner: self.inner.iono_corrections(),
        }
    }

    /// GPS minus UTC leap seconds from the NAV header, or `undefined`.
    #[wasm_bindgen(getter, js_name = leapSeconds)]
    pub fn leap_seconds(&self) -> Option<f64> {
        self.leap_seconds
    }

    /// Number of usable GPS, Galileo, and BeiDou records.
    #[wasm_bindgen(getter, js_name = recordCount)]
    pub fn record_count(&self) -> usize {
        self.inner.records().len()
    }

    /// Number of GLONASS records.
    #[wasm_bindgen(getter, js_name = glonassRecordCount)]
    pub fn glonass_record_count(&self) -> usize {
        self.inner.glonass_records().len()
    }

    /// Blocks the store could not read, each with its line; the rest of the
    /// file was read.
    #[wasm_bindgen(getter)]
    pub fn skipped(&self) -> Vec<SkippedNavBlock> {
        self.inner
            .skipped()
            .iter()
            .cloned()
            .map(|inner| SkippedNavBlock { inner })
            .collect()
    }

    /// Departures from the format read through, as `{ line, satellite,
    /// message }`, including a malformed optional header row whose value is
    /// then absent.
    #[wasm_bindgen(getter, unchecked_return_type = "RinexNavDiagnostic[]")]
    pub fn departures(&self) -> Result<JsValue, JsValue> {
        diagnostics_to_js(self.inner.departures())
    }

    /// The broadcast ionosphere coefficients in effect at `tJ2000S`: each
    /// header set replaced by the frame of its system and model transmitted
    /// latest at or before the epoch. A Klobuchar set of eight zeros counts as not
    /// transmitted, so an earlier frame or the header gives the set.
    #[wasm_bindgen(js_name = ionoCorrectionsAt)]
    pub fn iono_corrections_at(&self, t_j2000_s: f64) -> Result<IonoCorrectionsJs, JsValue> {
        if !t_j2000_s.is_finite() {
            return Err(range_error("tJ2000S must be a finite number"));
        }
        Ok(IonoCorrectionsJs {
            inner: self.inner.iono_corrections_at(t_j2000_s),
        })
    }

    /// Evaluate the store-selected broadcast state for `satellite` at GPST-like
    /// J2000 seconds. Returns `undefined` when no usable record covers the query.
    #[wasm_bindgen]
    pub fn evaluate(
        &self,
        satellite: &str,
        t_j2000_s: f64,
    ) -> Result<Option<BroadcastStoreEvaluation>, JsValue> {
        if !t_j2000_s.is_finite() {
            return Err(range_error("tJ2000S must be a finite number"));
        }
        let sat = GnssSatelliteId::from_str(satellite).map_err(|_| {
            crate::error::type_error(&format!("invalid satellite token: {satellite}"))
        })?;
        Ok(self
            .inner
            .position_clock_at_j2000_s(sat, t_j2000_s)
            .map(|(position_m, clock_s)| BroadcastStoreEvaluation {
                satellite: sat.to_string(),
                t_j2000_s,
                position_m,
                clock_s,
            }))
    }

    /// Serialize the Keplerian broadcast records to RINEX navigation text,
    /// with a `PGM / RUN BY / DATE` record. Deterministic: the same record set
    /// always produces byte-identical text. GLONASS state-vector records are
    /// not part of the Keplerian broadcast-orbit grammar this writer emits and
    /// are therefore not included; `parseRinexNavFile` keeps and restates a
    /// whole file. Throws an `Error` for a set holding both a CNAV-family
    /// record (RINEX 4 only) and an unclassified Galileo record (RINEX 3
    /// only), or a CNAV-family record without CNAV parameters.
    #[wasm_bindgen(js_name = toRinexString)]
    pub fn to_rinex_string(&self) -> Result<String, JsValue> {
        encode_nav(self.inner.records()).map_err(engine_error)
    }
}

/// Parse RINEX NAV bytes into the default broadcast ephemeris store. Throws a
/// `TypeError` on non-UTF-8 input and an `Error` on a parse failure.
#[wasm_bindgen(js_name = parseRinexNav)]
pub fn parse_rinex_nav(bytes: &[u8]) -> Result<BroadcastEphemeris, JsValue> {
    let text = utf8_text(bytes, "RINEX NAV source")?;
    let inner = Arc::new(CoreBroadcastStore::from_nav(&text).map_err(engine_error)?);
    // A malformed LEAP SECONDS row leaves the value absent, as the store
    // leaves every malformed optional header row, and is reported in the
    // store's `departures`.
    let leap_seconds = parse_leap_seconds(&text).ok().flatten();
    Ok(BroadcastEphemeris {
        inner,
        leap_seconds,
    })
}

/// Alias of [`parseRinexNav`] for callers that read a file as bytes.
#[wasm_bindgen(js_name = loadRinexNav)]
pub fn load_rinex_nav(bytes: &[u8]) -> Result<BroadcastEphemeris, JsValue> {
    parse_rinex_nav(bytes)
}

/// Parse all supported GPS, Galileo, and BeiDou broadcast records from NAV
/// bytes, before the store's default health and message-policy filter.
#[wasm_bindgen(js_name = parseRinexNavRecords)]
pub fn parse_rinex_nav_records(bytes: &[u8]) -> Result<Vec<BroadcastRecordJs>, JsValue> {
    let text = utf8_text(bytes, "RINEX NAV source")?;
    Ok(parse_nav(&text)
        .map_err(engine_error)?
        .into_iter()
        .map(BroadcastRecordJs::from_core)
        .collect())
}

/// Parse RINEX NAV bytes leniently through the core parser.
///
/// Header failures remain fatal. Malformed supported record blocks are
/// returned in `skipped` with their satellite token and core diagnostic;
/// unsupported systems and message rosters retain the core parser's skip
/// policy. Non-UTF-8 input throws a `TypeError`.
#[wasm_bindgen(js_name = parseRinexNavLenient)]
pub fn parse_rinex_nav_lenient(bytes: &[u8]) -> Result<RinexNavParse, JsValue> {
    let text = utf8_text(bytes, "RINEX NAV source")?;
    Ok(RinexNavParse {
        inner: parse_nav_lenient(&text).map_err(engine_error)?,
    })
}

/// Encode an arbitrary caller-supplied list of broadcast records as RINEX NAV
/// text. The list is consumed by the WASM boundary and the bytes are produced
/// by the core's deterministic encoder. Throws an `Error` for a record set the
/// writer refuses (see `BroadcastEphemeris.toRinexString`).
#[wasm_bindgen(js_name = encodeRinexNav)]
pub fn encode_rinex_nav(records: Vec<BroadcastRecordJs>) -> Result<String, JsValue> {
    let records: Vec<BroadcastRecord> = records.into_iter().map(|record| record.inner).collect();
    encode_nav(&records).map_err(engine_error)
}

/// A whole RINEX navigation file: every header record and every block,
/// decoded or not, with its text and line number.
#[wasm_bindgen]
pub struct RinexNavFile {
    pub(crate) inner: NavFile,
}

#[wasm_bindgen]
impl RinexNavFile {
    /// Number of body blocks, in file order.
    #[wasm_bindgen(getter, js_name = entryCount)]
    pub fn entry_count(&self) -> usize {
        self.inner.entries.len()
    }

    /// Header and body departures from the format read through, as
    /// `{ line, satellite, message }`.
    #[wasm_bindgen(getter, unchecked_return_type = "RinexNavDiagnostic[]")]
    pub fn departures(&self) -> Result<JsValue, JsValue> {
        diagnostics_to_js(&self.inner.departures())
    }

    /// Write the file back. A file read and written unchanged comes back byte
    /// for byte. Throws an `Error` when the writer refuses the content.
    #[wasm_bindgen(js_name = toRinexString)]
    pub fn to_rinex_string(&self) -> Result<String, JsValue> {
        sidereon_core::rinex::nav::encode_nav_file(&self.inner).map_err(engine_error)
    }

    /// Decode all BeiDou CNAV-1/2/3 and NavIC L1 ephemeris records in file order.
    #[wasm_bindgen(js_name = modernEphemerides)]
    pub fn modern_ephemerides(&self) -> Result<Vec<ModernBroadcastRecord>, JsValue> {
        self.inner
            .modern_ephemerides()
            .map(|res| {
                res.map(|inner| ModernBroadcastRecord { inner })
                    .map_err(engine_error)
            })
            .collect()
    }

    /// Append a modern BeiDou CNAV or NavIC L1 ephemeris entry to this file. Throws where
    /// the version of the file cannot hold it, as `pushRecord` does.
    #[wasm_bindgen(js_name = pushModernEphemeris)]
    pub fn push_modern_ephemeris(&mut self, record: &ModernBroadcastRecord) -> Result<(), JsValue> {
        self.push(NavEntry::from_modern_ephemeris(&record.inner).map_err(engine_error)?)
    }

    /// Construct a RINEX 4.02 navigation file containing `records`.
    #[wasm_bindgen(js_name = fromModernEphemerides)]
    pub fn from_modern_ephemerides(
        records: Vec<ModernBroadcastRecord>,
    ) -> Result<RinexNavFile, JsValue> {
        let mut file = NavFile::new(NavHeader::new(NavVersion::new(4, 2)));
        for record in &records {
            file.entries
                .push(NavEntry::from_modern_ephemeris(&record.inner).map_err(engine_error)?);
        }
        Ok(RinexNavFile { inner: file })
    }

    /// Decoded RINEX 4 `> STO` system time offset frames in file order, each
    /// exposing both `transmissionTimeSow` and `knownTransmissionTimeSow`.
    #[wasm_bindgen(
        getter,
        js_name = systemTimeOffsets,
        unchecked_return_type = "RinexSystemTimeOffset[]"
    )]
    pub fn system_time_offsets(&self) -> Result<JsValue, JsValue> {
        let rows: Vec<serde_json::Value> = self
            .inner
            .entries
            .iter()
            .filter_map(|entry| match &entry.item {
                NavItem::SystemTimeOffset(sto) => Some(serde_json::json!({
                    "satellite": sto.satellite().map(|id| id.to_string()),
                    "system": sto.satellite_id.system.letter().to_string(),
                    "messageToken": sto.message_token,
                    "referenceEpoch": {
                        "year": sto.reference_epoch.year,
                        "month": sto.reference_epoch.month,
                        "day": sto.reference_epoch.day,
                        "hour": sto.reference_epoch.hour,
                        "minute": sto.reference_epoch.minute,
                        "second": sto.reference_epoch.second,
                    },
                    "offsetCode": sto.offset_code,
                    "sbasId": sto.sbas_id,
                    "utcId": sto.utc_id,
                    "transmissionTimeSow": sto.transmission_time_sow,
                    "knownTransmissionTimeSow": sto.known_transmission_time_sow(),
                    "a0S": sto.a0_s,
                    "a1SS": sto.a1_s_s,
                    "a2SS2": sto.a2_s_s2,
                })),
                _ => None,
            })
            .collect();
        to_plain_js(&rows, "RinexSystemTimeOffset[]")
    }

    /// Decoded RINEX 4 `> EOP` Earth orientation frames in file order, each
    /// exposing both `transmissionTimeSow` and `knownTransmissionTimeSow`.
    #[wasm_bindgen(
        getter,
        js_name = earthOrientations,
        unchecked_return_type = "RinexEarthOrientation[]"
    )]
    pub fn earth_orientations(&self) -> Result<JsValue, JsValue> {
        let rows: Vec<serde_json::Value> = self
            .inner
            .entries
            .iter()
            .filter_map(|entry| match &entry.item {
                NavItem::EarthOrientation(eop) => Some(serde_json::json!({
                    "satellite": eop.satellite().map(|id| id.to_string()),
                    "system": eop.satellite_id.system.letter().to_string(),
                    "messageToken": eop.message_token,
                    "referenceEpoch": {
                        "year": eop.reference_epoch.year,
                        "month": eop.reference_epoch.month,
                        "day": eop.reference_epoch.day,
                        "hour": eop.reference_epoch.hour,
                        "minute": eop.reference_epoch.minute,
                        "second": eop.reference_epoch.second,
                    },
                    "xp": eop.xp,
                    "yp": eop.yp,
                    "transmissionTimeSow": eop.transmission_time_sow,
                    "knownTransmissionTimeSow": eop.known_transmission_time_sow(),
                    "dut1": eop.dut1,
                })),
                _ => None,
            })
            .collect();
        to_plain_js(&rows, "RinexEarthOrientation[]")
    }
}

/// Read a whole RINEX 2, 3 or 4 navigation file, keeping every header record
/// and every block, decoded or not, so `toRinexString` restates it. Throws a
/// `TypeError` on non-UTF-8 input and an `Error` on a header failure.
#[wasm_bindgen(js_name = parseRinexNavFile)]
pub fn parse_rinex_nav_file(bytes: &[u8]) -> Result<RinexNavFile, JsValue> {
    let text = utf8_text(bytes, "RINEX NAV source")?;
    Ok(RinexNavFile {
        inner: sidereon_core::rinex::nav::parse_nav_file(&text).map_err(engine_error)?,
    })
}

/// Parse all GLONASS state-vector records from RINEX NAV bytes.
#[wasm_bindgen(js_name = parseRinexGlonassRecords)]
pub fn parse_rinex_glonass_records(bytes: &[u8]) -> Result<Vec<GlonassRecordJs>, JsValue> {
    let text = utf8_text(bytes, "RINEX NAV source")?;
    Ok(parse_glonass(&text)
        .map_err(engine_error)?
        .into_iter()
        .map(GlonassRecordJs::from_core)
        .collect())
}

/// Parse all SBAS geostationary broadcast records from RINEX NAV bytes.
#[wasm_bindgen(js_name = parseRinexSbasRecords)]
pub fn parse_rinex_sbas_records(bytes: &[u8]) -> Result<Vec<SbasRecordJs>, JsValue> {
    let text = utf8_text(bytes, "RINEX NAV source")?;
    Ok(parse_sbas(&text)
        .map_err(engine_error)?
        .into_iter()
        .map(SbasRecordJs::from_core)
        .collect())
}

/// Parse GPS and BeiDou Klobuchar coefficients from a RINEX NAV header.
#[wasm_bindgen(js_name = parseRinexIonoCorrections)]
pub fn parse_rinex_iono_corrections(bytes: &[u8]) -> Result<IonoCorrectionsJs, JsValue> {
    let text = utf8_text(bytes, "RINEX NAV source")?;
    Ok(IonoCorrectionsJs {
        inner: parse_iono_corrections(&text).map_err(engine_error)?,
    })
}

/// Parse the NAV header GPS minus UTC leap seconds, or `undefined`.
#[wasm_bindgen(js_name = parseRinexLeapSeconds)]
pub fn parse_rinex_leap_seconds(bytes: &[u8]) -> Result<Option<f64>, JsValue> {
    let text = utf8_text(bytes, "RINEX NAV source")?;
    parse_leap_seconds(&text).map_err(engine_error)
}
