//! RINEX navigation parsing: typed broadcast records, broadcast-orbit/clock
//! evaluation, GLONASS state vectors, header ionosphere coefficients, and the
//! default broadcast ephemeris store. Mirrors the core `rinex::nav` surface.

use serde::Serialize;
use wasm_bindgen::prelude::*;

use sidereon_core::ephemeris::{
    cnav_ura_ned_m as core_cnav_ura_ned_m, cnav_ura_nominal_m as core_cnav_ura_nominal_m,
    is_beidou_geo, satellite_position_ecef, satellite_state, satellite_state_cnav,
    BeidouSppSignal as CoreBeidouSppSignal, BroadcastEphemeris as CoreBroadcastStore,
    BroadcastGroupDelayTerm, BroadcastGroupDelays, BroadcastRecord,
    BroadcastSelectionPolicy as CoreBroadcastSelectionPolicy, ClockPolynomial, CnavParameters,
    CnavRates, CnavSignal as CoreCnavSignal, GlonassRecord, IonoCorrections, KeplerianElements,
    KlobucharAlphaBeta, SatelliteState,
};
use sidereon_core::positioning::RinexSppAssemblySource;
use sidereon_core::prelude::EphemerisSource;
use sidereon_core::rinex::nav::{
    encode_nav, parse_glonass, parse_iono_corrections, parse_leap_seconds, parse_nav,
    parse_nav_lenient, parse_sbas, NavItem, NavParse as CoreNavParse, SbasRecord,
    SkippedNavBlock as CoreSkippedNavBlock,
};
use sidereon_core::sbas::IssueAwareBroadcast;
use sidereon_core::{astro::time::GnssWeekTow, GnssSatelliteId};
use std::{str::FromStr, sync::Arc};

use crate::error::{
    engine_error, enum_arg, index_arg, range_error, to_plain_js, type_error, utf8_text,
};
use crate::frames::{ExactEpochQueryValue, RtklibEpoch, TimeScale};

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
  satellite: string;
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
  satellite: string;
  messageToken: string;
  referenceEpoch: RinexNavEpoch;
  xp: [number | null, number | null, number | null];
  yp: [number | null, number | null, number | null];
  transmissionTimeSow: number;
  knownTransmissionTimeSow: number | null;
  dut1: [number | null, number | null, number | null];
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
    /// the query epoch.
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
    /// B1C.
    B1c = 3,
}

impl From<BeidouSppSignal> for CoreBeidouSppSignal {
    fn from(signal: BeidouSppSignal) -> Self {
        match signal {
            BeidouSppSignal::B1i => Self::B1i,
            BeidouSppSignal::B2i => Self::B2i,
            BeidouSppSignal::B3i => Self::B3i,
            BeidouSppSignal::B1c => Self::B1c,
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
            _ => Self::B1i,
        }
    }
}

const BEIDOU_SPP_SIGNALS: &[BeidouSppSignal] = &[
    BeidouSppSignal::B1i,
    BeidouSppSignal::B2i,
    BeidouSppSignal::B3i,
    BeidouSppSignal::B1c,
];

fn parse_beidou_spp_signal(value: f64, field: &str) -> Result<BeidouSppSignal, JsValue> {
    enum_arg(value, field, "BeidouSppSignal", BEIDOU_SPP_SIGNALS)
}

/// Stable lower-case label for a [`BeidouSppSignal`] (`"b1i"`, `"b2i"`, `"b3i"`, `"b1c"`).
#[wasm_bindgen(js_name = beidouSppSignalLabel)]
pub fn beidou_spp_signal_label(
    #[wasm_bindgen(unchecked_param_type = "BeidouSppSignal")] signal: f64,
) -> Result<String, JsValue> {
    Ok(match parse_beidou_spp_signal(signal, "signal")? {
        BeidouSppSignal::B1i => "b1i",
        BeidouSppSignal::B2i => "b2i",
        BeidouSppSignal::B3i => "b3i",
        BeidouSppSignal::B1c => "b1c",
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
pub fn cnav_ura_nominal_m(index: i8) -> Option<f64> {
    core_cnav_ura_nominal_m(index)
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
    pub fn ura_ned_m(&self, week: u32, tow_s: f64) -> Result<Option<f64>, JsValue> {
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

    /// BeiDou code delay relative to B3I, in metres (0 when unstated).
    #[wasm_bindgen(js_name = beidouCodeDelayM)]
    pub fn beidou_code_delay_m(
        &self,
        #[wasm_bindgen(unchecked_param_type = "BeidouSppSignal")] signal: f64,
    ) -> Result<f64, JsValue> {
        let signal = parse_beidou_spp_signal(signal, "signal")?;
        Ok(self.inner.beidou_code_delay_m(signal.into()))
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
    inner: GlonassRecord,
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
    inner: SbasRecord,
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
    /// GPS Klobuchar coefficients, if the header has GPSA and GPSB.
    #[wasm_bindgen(getter)]
    pub fn gps(&self) -> Option<KlobucharAlphaBetaJs> {
        self.inner.gps.map(|inner| KlobucharAlphaBetaJs { inner })
    }

    /// BeiDou Klobuchar coefficients, if the header has BDSA and BDSB.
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
    source_text: Option<String>,
    selection_policy: CoreBroadcastSelectionPolicy,
    beidou_spp_signals: (CoreBeidouSppSignal, CoreBeidouSppSignal),
}

impl BroadcastEphemeris {
    fn rebuild_or_mutate<R>(
        &mut self,
        mutate: impl FnOnce(&mut CoreBroadcastStore) -> Result<R, JsValue>,
    ) -> Result<R, JsValue> {
        if let Some(store) = Arc::get_mut(&mut self.inner) {
            return mutate(store);
        }
        let text = self.source_text.as_deref().ok_or_else(|| {
            engine_error("cannot mutate a shared BroadcastEphemeris without source text")
        })?;
        let mut rebuilt = CoreBroadcastStore::from_nav(text).map_err(engine_error)?;
        rebuilt.set_selection_policy(self.selection_policy);
        rebuilt
            .set_beidou_spp_signals(self.beidou_spp_signals.0, self.beidou_spp_signals.1)
            .map_err(engine_error)?;
        let out = mutate(&mut rebuilt)?;
        self.inner = Arc::new(rebuilt);
        Ok(out)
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
            source_text: self.source_text.clone(),
            selection_policy: self.selection_policy,
            beidou_spp_signals: self.beidou_spp_signals,
        }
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
        self.rebuild_or_mutate(|store| {
            store.set_selection_policy(core_policy);
            Ok(())
        })?;
        self.selection_policy = core_policy;
        Ok(())
    }

    /// Configured BeiDou SPP carrier pair `[first, second]` (defaults to `[B1i, B3i]`).
    #[wasm_bindgen(getter, js_name = beidouSppSignals, unchecked_return_type = "[BeidouSppSignal, BeidouSppSignal]")]
    pub fn beidou_spp_signals(&self) -> Result<JsValue, JsValue> {
        let first = BeidouSppSignal::from(self.beidou_spp_signals.0) as u32;
        let second = BeidouSppSignal::from(self.beidou_spp_signals.1) as u32;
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
        self.rebuild_or_mutate(|store| {
            store
                .set_beidou_spp_signals(first_core, second_core)
                .map_err(engine_error)
        })?;
        self.beidou_spp_signals = (first_core, second_core);
        Ok(())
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
    #[wasm_bindgen(js_name = solveSppWithPlacementPseudoranges)]
    pub fn solve_spp_with_placement_pseudoranges(
        &self,
        #[wasm_bindgen(unchecked_param_type = "SppNoPolicyRequest")] request: JsValue,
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
    #[wasm_bindgen(js_name = solveSppWithDopplerVelocityWithOptions)]
    pub fn solve_spp_with_doppler_velocity_with_options(
        &self,
        #[wasm_bindgen(unchecked_param_type = "SppNoPolicyRequest")] request: JsValue,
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
    /// latest at or before the epoch.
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
        source_text: Some(text),
        selection_policy: CoreBroadcastSelectionPolicy::default(),
        beidou_spp_signals: (CoreBeidouSppSignal::B1i, CoreBeidouSppSignal::B3i),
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
    inner: sidereon_core::rinex::nav::NavFile,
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
                    "satellite": sto.satellite_id.to_string(),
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
                    "satellite": eop.satellite_id.to_string(),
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
