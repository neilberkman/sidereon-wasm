//! Code and phase biases of an SSR store in a precise point position.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sidereon_core::precise_positioning::{
    PppCorrectionLookup as CoreLookup, SsrBiasExclusion, SsrIfCombinationStatus,
    SsrObsApplicationReport, SsrObsSignalReport, SsrPppAggregateStatus,
    SsrPppBiasApplicationReport, SsrPppBiasOptions, SsrTransmitTimeFailure,
};
use sidereon_core::ssr::{
    PhaseContinuityToken, PhaseDiscontinuityIndicator, SignalCode, SsrBiasResolutionDetails,
    SsrBiasStatus, SsrCodeBiasQueryResult, SsrDiscontinuityDetails, SsrLifetime,
    SsrPhaseBiasQueryResult,
};
use sidereon_core::GnssSatelliteId;
use wasm_bindgen::prelude::*;

use crate::ephemeris_source::parse_satellite;
use crate::error::{range_error, refuse_empty, to_plain_js, type_error};
use crate::ppp::epochs_from_js;
use crate::ppp_range::PppCorrectionLookup;
use crate::ssr::{
    PhaseContinuityTokenJs, SsrCorrectedEphemeris, SsrRawSignalJs, SsrSignalKeyJs, SsrSolutionJs,
};

#[wasm_bindgen(typescript_custom_section)]
const TYPES: &str = r#"
export type SsrBiasStatus =
  | "available"
  | "missing"
  | "unavailable"
  | "notYetValid"
  | "expired"
  | "excluded"
  | "invalidEpoch"
  | "phaseDiscontinuityNeedsReset"
  | "unknownSignal"
  | "unknown";

/** What the comparison of a phase bias with the arc before it gave. */
export type SsrDiscontinuityDetails =
  | { kind: "initialTokenEstablished" | "continuous" | "staleToken" | "futureToken" | "mismatchedToken" | "unknown" }
  | { kind: "hasPdiChanged" | "rtcmDiscontinuityCounterChanged"; previous: number; current: number }
  | { kind: "solutionChanged"; previous: SsrSolution; current: SsrSolution };

/** Why a bias query has its status. */
export type SsrBiasResolutionDetails =
  | { kind: "available" | "noRecord" | "transmittedUnavailable" | "conversionUnavailable" | "invalidEpoch" | "unknown" }
  | { kind: "epochBeforeReference"; refEpochJ2000S: number; queryEpochJ2000S: number }
  | { kind: "epochExpired"; expiryEpochJ2000S: number; queryEpochJ2000S: number }
  | { kind: "excludedByDoNotUse"; refEpochJ2000S: number; validityIntervalS: number }
  | { kind: "phaseDiscontinuity"; discontinuity: SsrDiscontinuityDetails }
  | { kind: "unknownSignal"; signal: SsrRawSignal };

/** The code bias of a signal at one time. `biasM` applies only with the status `"available"`. */
export interface SsrCodeBiasQuery {
  satellite: string;
  signal: SsrSignalKey;
  /** The signal number of the record, as it was sent. */
  sourceSignal: SsrRawSignal | null;
  status: SsrBiasStatus;
  biasM: number | null;
  solution: SsrSolution | null;
  iodSsr: number | null;
  refEpochJ2000S: number | null;
  lifetime: { kind: "galileoHasValidityInterval" | "rtcmUpdateInterval" | "unknown"; seconds: number } | null;
  details: SsrBiasResolutionDetails;
}

/** The phase bias of a signal at one time. */
export interface SsrPhaseBiasQuery extends SsrCodeBiasQuery {
  biasCycles: number | null;
  continuityToken: PhaseContinuityToken | null;
  discontinuityIndicator: { kind: "galileoHasPdi" | "rtcmDiscontinuityCounter"; value: number } | null;
  discontinuityDetails: SsrDiscontinuityDetails | null;
}

/** Whether the ionosphere-free bias of an observation was applied, or why not. */
export type PppSsrBiasStatus =
  | "applied"
  | "optedOut"
  | "signalUnavailable"
  | "invalidFrequencies"
  | "observationSignalsUnknown"
  | "carrierUnresolved"
  | "observationFrequencyMismatch"
  | "incompatibleSourceOrSolution"
  | "incompatibleIod"
  | "orbitClockSolutionUnavailable"
  | "orbitClockSolutionMismatch"
  | "satelliteExcluded"
  | "transmitTimeUnavailable"
  | "phaseDiscontinuityNeedsReset"
  | "ut1OutsideCoverage"
  | "unknown";

/** What the biases of one observation came to. */
export interface PppSsrObservationBias {
  epochIndex: number;
  satelliteId: string;
  ambiguityId: string;
  transmitTimeJ2000S: number | null;
  /** The solution of the orbit and clock the source applies at that time. */
  appliedOrbitClockSolution: SsrSolution | null;
  observationSignals: { code1: string; code2: string; phase1: string; phase2: string } | null;
  codeStatus: PppSsrBiasStatus;
  /** Added to the modeled code. */
  appliedCodeIfM: number | null;
  code1: SsrCodeBiasQuery | null;
  code2: SsrCodeBiasQuery | null;
  phaseStatus: PppSsrBiasStatus;
  /** Added to the phase residual. */
  appliedPhaseIfM: number | null;
  phase1: SsrPhaseBiasQuery | null;
  phase2: SsrPhaseBiasQuery | null;
}

/** What `withSsrBiases` applied, over all observations and for each of them. */
export interface PppSsrBiasReport {
  status: "allApplied" | "partiallyApplied" | "noneApplied" | "emptyOrOptedOut" | "unknown";
  codeAppliedCount: number;
  codeFailedCount: number;
  phaseAppliedCount: number;
  phaseFailedCount: number;
  /** Observations whose ambiguity the caller has to start again. */
  phaseDiscontinuityResetsNeeded: number;
  observations: PppSsrObservationBias[];
}

/** Why the biases of a lookup do not hold when an observation left the satellite. */
export type PppSsrTransmitTimeFailure =
  | { kind: "sourceWithoutSsrCorrections" | "transmitTimeUnavailable" | "unknown" }
  | { kind: "orbitClockSolution"; transmitTimeJ2000S: number; applied: SsrSolution | null }
  | { kind: "biasRecord"; transmitTimeJ2000S: number; signal: SsrSignalKey; status: SsrBiasStatus }
  | { kind: "source"; transmitTimeJ2000S: number; message: string };

/** An observation a precise point position left out because a bias it requires is missing. */
export interface PppSsrBiasExclusion {
  epochIndex: number;
  satelliteId: string;
  ambiguityId: string;
  codeBiasMissing: boolean;
  phaseBiasMissing: boolean;
  /** Set when the lookup has the biases but they do not hold at the emission. */
  transmitTimeFailure: PppSsrTransmitTimeFailure | null;
  /** The entry of the report of `withSsrBiases`, where the lookup has one. */
  application: PppSsrObservationBias | null;
}

/** Options of `PppCorrectionLookup.withSsrBiases`. Both default to `true`. */
export interface PppSsrBiasOptions {
  applyCodeBiases?: boolean | null;
  applyPhaseBiases?: boolean | null;
}

/** A bias of one observation, in metres. */
export interface PppObservationBias {
  satelliteId: string;
  epochIndex: number;
  ambiguityId: string;
  valueM: number;
}
"#;

pub(crate) fn bias_status_label(status: SsrBiasStatus) -> &'static str {
    match status {
        SsrBiasStatus::Available => "available",
        SsrBiasStatus::Missing => "missing",
        SsrBiasStatus::Unavailable => "unavailable",
        SsrBiasStatus::NotYetValid => "notYetValid",
        SsrBiasStatus::Expired => "expired",
        SsrBiasStatus::Excluded => "excluded",
        SsrBiasStatus::InvalidEpoch => "invalidEpoch",
        SsrBiasStatus::PhaseDiscontinuityNeedsReset => "phaseDiscontinuityNeedsReset",
        SsrBiasStatus::UnknownSignal => "unknownSignal",
        _ => "unknown",
    }
}

#[derive(Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum DiscontinuityJs {
    InitialTokenEstablished,
    Continuous,
    HasPdiChanged {
        previous: u8,
        current: u8,
    },
    RtcmDiscontinuityCounterChanged {
        previous: u8,
        current: u8,
    },
    SolutionChanged {
        previous: SsrSolutionJs,
        current: SsrSolutionJs,
    },
    StaleToken,
    FutureToken,
    MismatchedToken,
    Unknown,
}

impl From<SsrDiscontinuityDetails> for DiscontinuityJs {
    fn from(details: SsrDiscontinuityDetails) -> Self {
        use SsrDiscontinuityDetails as D;
        match details {
            D::InitialTokenEstablished => Self::InitialTokenEstablished,
            D::Continuous => Self::Continuous,
            D::HasPdiChanged { previous, current } => Self::HasPdiChanged { previous, current },
            D::RtcmDiscontinuityCounterChanged { previous, current } => {
                Self::RtcmDiscontinuityCounterChanged { previous, current }
            }
            D::SolutionChanged { previous, current } => Self::SolutionChanged {
                previous: previous.into(),
                current: current.into(),
            },
            D::StaleToken => Self::StaleToken,
            D::FutureToken => Self::FutureToken,
            D::MismatchedToken => Self::MismatchedToken,
            _ => Self::Unknown,
        }
    }
}

#[derive(Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum ResolutionJs {
    Available,
    NoRecord,
    TransmittedUnavailable,
    ConversionUnavailable,
    EpochBeforeReference {
        ref_epoch_j2000_s: f64,
        query_epoch_j2000_s: f64,
    },
    EpochExpired {
        expiry_epoch_j2000_s: f64,
        query_epoch_j2000_s: f64,
    },
    ExcludedByDoNotUse {
        ref_epoch_j2000_s: f64,
        validity_interval_s: f64,
    },
    InvalidEpoch,
    PhaseDiscontinuity {
        discontinuity: DiscontinuityJs,
    },
    UnknownSignal {
        signal: SsrRawSignalJs,
    },
    Unknown,
}

impl From<&SsrBiasResolutionDetails> for ResolutionJs {
    fn from(details: &SsrBiasResolutionDetails) -> Self {
        use SsrBiasResolutionDetails as D;
        match *details {
            D::Available => Self::Available,
            D::NoRecord => Self::NoRecord,
            D::TransmittedUnavailable => Self::TransmittedUnavailable,
            D::ConversionUnavailable => Self::ConversionUnavailable,
            D::EpochBeforeReference {
                ref_epoch_j2000_s,
                query_epoch_j2000_s,
            } => Self::EpochBeforeReference {
                ref_epoch_j2000_s,
                query_epoch_j2000_s,
            },
            D::EpochExpired {
                expiry_epoch_j2000_s,
                query_epoch_j2000_s,
            } => Self::EpochExpired {
                expiry_epoch_j2000_s,
                query_epoch_j2000_s,
            },
            D::ExcludedByDoNotUse {
                ref_epoch_j2000_s,
                validity_interval_s,
            } => Self::ExcludedByDoNotUse {
                ref_epoch_j2000_s,
                validity_interval_s,
            },
            D::InvalidEpoch => Self::InvalidEpoch,
            D::PhaseDiscontinuity(details) => Self::PhaseDiscontinuity {
                discontinuity: details.into(),
            },
            D::UnknownSignal(signal) => Self::UnknownSignal {
                signal: signal.into(),
            },
            _ => Self::Unknown,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LifetimeJs {
    kind: &'static str,
    seconds: f64,
}

impl From<SsrLifetime> for LifetimeJs {
    fn from(lifetime: SsrLifetime) -> Self {
        Self {
            kind: match lifetime {
                SsrLifetime::GalileoHasValidityInterval(_) => "galileoHasValidityInterval",
                SsrLifetime::RtcmUpdateInterval(_) => "rtcmUpdateInterval",
                _ => "unknown",
            },
            seconds: lifetime.seconds(),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct IndicatorJs {
    kind: &'static str,
    value: u8,
}

impl From<PhaseDiscontinuityIndicator> for IndicatorJs {
    fn from(indicator: PhaseDiscontinuityIndicator) -> Self {
        Self {
            kind: match indicator {
                PhaseDiscontinuityIndicator::GalileoHasPdi(_) => "galileoHasPdi",
                PhaseDiscontinuityIndicator::RtcmDiscontinuityCounter(_) => {
                    "rtcmDiscontinuityCounter"
                }
            },
            value: indicator.raw_value(),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CodeBiasQueryJs {
    satellite: String,
    signal: SsrSignalKeyJs,
    source_signal: Option<SsrRawSignalJs>,
    status: &'static str,
    bias_m: Option<f64>,
    solution: Option<SsrSolutionJs>,
    iod_ssr: Option<u8>,
    ref_epoch_j2000_s: Option<f64>,
    lifetime: Option<LifetimeJs>,
    details: ResolutionJs,
}

impl From<&SsrCodeBiasQueryResult> for CodeBiasQueryJs {
    fn from(query: &SsrCodeBiasQueryResult) -> Self {
        Self {
            satellite: query.sat.to_string(),
            signal: query.signal.into(),
            source_signal: query.source_signal.map(Into::into),
            status: bias_status_label(query.status),
            bias_m: query.bias_m,
            solution: query.solution.map(Into::into),
            iod_ssr: query.iod_ssr,
            ref_epoch_j2000_s: query.ref_epoch_j2000_s,
            lifetime: query.lifetime.map(Into::into),
            details: (&query.details).into(),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PhaseBiasQueryJs {
    satellite: String,
    signal: SsrSignalKeyJs,
    source_signal: Option<SsrRawSignalJs>,
    status: &'static str,
    bias_m: Option<f64>,
    bias_cycles: Option<f64>,
    solution: Option<SsrSolutionJs>,
    iod_ssr: Option<u8>,
    ref_epoch_j2000_s: Option<f64>,
    lifetime: Option<LifetimeJs>,
    continuity_token: Option<PhaseContinuityTokenJs>,
    discontinuity_indicator: Option<IndicatorJs>,
    discontinuity_details: Option<DiscontinuityJs>,
    details: ResolutionJs,
}

impl From<&SsrPhaseBiasQueryResult> for PhaseBiasQueryJs {
    fn from(query: &SsrPhaseBiasQueryResult) -> Self {
        Self {
            satellite: query.sat.to_string(),
            signal: query.signal.into(),
            source_signal: query.source_signal.map(Into::into),
            status: bias_status_label(query.status),
            bias_m: query.bias_m,
            bias_cycles: query.bias_cycles,
            solution: query.solution.map(Into::into),
            iod_ssr: query.iod_ssr,
            ref_epoch_j2000_s: query.ref_epoch_j2000_s,
            lifetime: query.lifetime.map(Into::into),
            continuity_token: query.continuity_token.map(Into::into),
            discontinuity_indicator: query.discontinuity_indicator.map(Into::into),
            discontinuity_details: query.discontinuity_details.map(Into::into),
            details: (&query.details).into(),
        }
    }
}

fn combination_label(status: SsrIfCombinationStatus) -> &'static str {
    use SsrIfCombinationStatus as S;
    match status {
        S::Applied => "applied",
        S::OptedOut => "optedOut",
        S::SignalUnavailable => "signalUnavailable",
        S::InvalidFrequencies => "invalidFrequencies",
        S::ObservationSignalsUnknown => "observationSignalsUnknown",
        S::CarrierUnresolved => "carrierUnresolved",
        S::ObservationFrequencyMismatch => "observationFrequencyMismatch",
        S::IncompatibleSourceOrSolution => "incompatibleSourceOrSolution",
        S::IncompatibleIod => "incompatibleIod",
        S::OrbitClockSolutionUnavailable => "orbitClockSolutionUnavailable",
        S::OrbitClockSolutionMismatch => "orbitClockSolutionMismatch",
        S::SatelliteExcluded => "satelliteExcluded",
        S::TransmitTimeUnavailable => "transmitTimeUnavailable",
        S::PhaseDiscontinuityNeedsReset => "phaseDiscontinuityNeedsReset",
        S::Ut1OutsideCoverage(_) => "ut1OutsideCoverage",
        _ => "unknown",
    }
}

#[derive(Serialize)]
struct SignalsJs {
    code1: String,
    code2: String,
    phase1: String,
    phase2: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ApplicationJs {
    epoch_index: usize,
    satellite_id: String,
    ambiguity_id: String,
    transmit_time_j2000_s: Option<f64>,
    applied_orbit_clock_solution: Option<SsrSolutionJs>,
    observation_signals: Option<SignalsJs>,
    code_status: &'static str,
    applied_code_if_m: Option<f64>,
    code1: Option<CodeBiasQueryJs>,
    code2: Option<CodeBiasQueryJs>,
    phase_status: &'static str,
    applied_phase_if_m: Option<f64>,
    phase1: Option<PhaseBiasQueryJs>,
    phase2: Option<PhaseBiasQueryJs>,
}

impl From<&SsrObsApplicationReport> for ApplicationJs {
    fn from(row: &SsrObsApplicationReport) -> Self {
        fn query<'a, Q, J: From<&'a Q>>(report: &'a Option<SsrObsSignalReport<Q>>) -> Option<J> {
            report.as_ref().map(|report| (&report.query_result).into())
        }
        Self {
            epoch_index: row.epoch_index,
            satellite_id: row.satellite_id.clone(),
            ambiguity_id: row.ambiguity_id.clone(),
            transmit_time_j2000_s: row.transmit_time_j2000_s,
            applied_orbit_clock_solution: row.applied_orbit_clock_solution.map(Into::into),
            observation_signals: row.observation_signals.map(|signals| SignalsJs {
                code1: signals.code1.to_string(),
                code2: signals.code2.to_string(),
                phase1: signals.phase1.to_string(),
                phase2: signals.phase2.to_string(),
            }),
            code_status: combination_label(row.code_status),
            applied_code_if_m: row.applied_code_if_m,
            code1: query(&row.code1_report),
            code2: query(&row.code2_report),
            phase_status: combination_label(row.phase_status),
            applied_phase_if_m: row.applied_phase_if_m,
            phase1: query(&row.phase1_report),
            phase2: query(&row.phase2_report),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ReportJs {
    status: &'static str,
    code_applied_count: usize,
    code_failed_count: usize,
    phase_applied_count: usize,
    phase_failed_count: usize,
    phase_discontinuity_resets_needed: usize,
    observations: Vec<ApplicationJs>,
}

fn report_js(report: &SsrPppBiasApplicationReport) -> Result<JsValue, JsValue> {
    to_plain_js(
        &ReportJs {
            status: match report.status {
                SsrPppAggregateStatus::AllApplied => "allApplied",
                SsrPppAggregateStatus::PartiallyApplied => "partiallyApplied",
                SsrPppAggregateStatus::NoneApplied => "noneApplied",
                SsrPppAggregateStatus::EmptyOrOptedOut => "emptyOrOptedOut",
                _ => "unknown",
            },
            code_applied_count: report.code_applied_count,
            code_failed_count: report.code_failed_count,
            phase_applied_count: report.phase_applied_count,
            phase_failed_count: report.phase_failed_count,
            phase_discontinuity_resets_needed: report.phase_discontinuity_resets_needed,
            observations: report.observation_reports.iter().map(Into::into).collect(),
        },
        "PppSsrBiasReport",
    )
}

#[derive(Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum TransmitTimeFailureJs {
    SourceWithoutSsrCorrections,
    TransmitTimeUnavailable,
    OrbitClockSolution {
        transmit_time_j2000_s: f64,
        applied: Option<SsrSolutionJs>,
    },
    BiasRecord {
        transmit_time_j2000_s: f64,
        signal: SsrSignalKeyJs,
        status: &'static str,
    },
    Source {
        transmit_time_j2000_s: f64,
        message: String,
    },
    Unknown,
}

impl From<&SsrTransmitTimeFailure> for TransmitTimeFailureJs {
    fn from(failure: &SsrTransmitTimeFailure) -> Self {
        use SsrTransmitTimeFailure as F;
        match failure {
            F::SourceWithoutSsrCorrections => Self::SourceWithoutSsrCorrections,
            F::TransmitTimeUnavailable => Self::TransmitTimeUnavailable,
            F::OrbitClockSolution {
                transmit_time_j2000_s,
                applied,
            } => Self::OrbitClockSolution {
                transmit_time_j2000_s: *transmit_time_j2000_s,
                applied: applied.map(Into::into),
            },
            F::BiasRecord {
                transmit_time_j2000_s,
                signal,
                status,
            } => Self::BiasRecord {
                transmit_time_j2000_s: *transmit_time_j2000_s,
                signal: (*signal).into(),
                status: bias_status_label(*status),
            },
            F::Source {
                transmit_time_j2000_s,
                error,
            } => Self::Source {
                transmit_time_j2000_s: *transmit_time_j2000_s,
                message: error.to_string(),
            },
            _ => Self::Unknown,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ExclusionJs<'a> {
    epoch_index: usize,
    satellite_id: &'a str,
    ambiguity_id: &'a str,
    code_bias_missing: bool,
    phase_bias_missing: bool,
    transmit_time_failure: Option<TransmitTimeFailureJs>,
    application: Option<ApplicationJs>,
}

/// The observations a solve left out for a missing bias, as `PppSsrBiasExclusion[]`.
pub(crate) fn exclusions_js(rows: &[SsrBiasExclusion]) -> Result<JsValue, JsValue> {
    to_plain_js(
        &rows
            .iter()
            .map(|row| ExclusionJs {
                epoch_index: row.epoch_index,
                satellite_id: &row.satellite_id,
                ambiguity_id: &row.ambiguity_id,
                code_bias_missing: row.code_bias_missing,
                phase_bias_missing: row.phase_bias_missing,
                transmit_time_failure: row.transmit_time_failure.as_ref().map(Into::into),
                application: row.application.as_ref().map(Into::into),
            })
            .collect::<Vec<_>>(),
        "PppSsrBiasExclusion[]",
    )
}

/// The phase bias arcs of a precise point position: for each ambiguity and signal the
/// token of the arc its phase bias belongs to.
///
/// `withSsrBiases` of the epochs that follow takes it and tells which ambiguities have to
/// start again. The caller frees it.
#[wasm_bindgen]
#[derive(Clone, Default)]
pub struct PppPhaseContinuity {
    pub(crate) tokens: BTreeMap<(String, SignalCode), PhaseContinuityToken>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ContinuityEntryJs<'a> {
    ambiguity_id: &'a str,
    signal: String,
    token: PhaseContinuityTokenJs,
}

#[wasm_bindgen]
impl PppPhaseContinuity {
    /// No arcs.
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self::default()
    }

    /// Forget the arcs of an ambiguity that the caller has started again. Returns whether
    /// there were any.
    pub fn delete(&mut self, ambiguity_id: &str) -> bool {
        let before = self.tokens.len();
        self.tokens.retain(|(id, _), _| id != ambiguity_id);
        self.tokens.len() < before
    }

    /// The tokens, in the order of the ambiguities.
    #[wasm_bindgen(
        getter,
        unchecked_return_type = "Array<{ ambiguityId: string; signal: string; token: PhaseContinuityToken }>"
    )]
    pub fn tokens(&self) -> Result<JsValue, JsValue> {
        to_plain_js(
            &self
                .tokens
                .iter()
                .map(|((ambiguity_id, signal), token)| ContinuityEntryJs {
                    ambiguity_id,
                    signal: signal.to_string(),
                    token: (*token).into(),
                })
                .collect::<Vec<_>>(),
            "PppPhaseContinuity tokens",
        )
    }
}

/// The result of `PppCorrectionLookup.withSsrBiases`. The caller frees it and what
/// `lookup` and `continuity` return.
#[wasm_bindgen]
pub struct PppSsrBiasApplication {
    lookup: PppCorrectionLookup,
    report: SsrPppBiasApplicationReport,
    continuity: PppPhaseContinuity,
}

#[wasm_bindgen]
impl PppSsrBiasApplication {
    /// The lookup with the biases, for the `ppp` of `PppRangeCorrections`.
    pub fn lookup(&self) -> PppCorrectionLookup {
        self.lookup.clone()
    }

    /// The phase bias arcs after these epochs, for the next call.
    pub fn continuity(&self) -> PppPhaseContinuity {
        self.continuity.clone()
    }

    /// What was applied to each observation, and why where nothing was.
    #[wasm_bindgen(getter, unchecked_return_type = "PppSsrBiasReport")]
    pub fn report(&self) -> Result<JsValue, JsValue> {
        report_js(&self.report)
    }
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct BiasOptionsInput {
    apply_code_biases: Option<bool>,
    apply_phase_biases: Option<bool>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ObservationBias {
    satellite_id: String,
    epoch_index: usize,
    ambiguity_id: String,
    value_m: f64,
}

type BiasTable = BTreeMap<(GnssSatelliteId, usize, String), f64>;

fn bias_table(value: JsValue, name: &str) -> Result<Option<BiasTable>, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(None);
    }
    let rows: Vec<ObservationBias> = crate::decode::from_value(value)
        .map_err(|e| type_error(&format!("invalid {name}: {e}")))?;
    refuse_empty(name, rows.is_empty(), "no such biases")?;
    let mut table = BiasTable::new();
    for row in rows {
        if !row.value_m.is_finite() {
            return Err(range_error(&format!("valueM in {name} must be finite")));
        }
        let satellite = parse_satellite(&row.satellite_id)?;
        let key = (satellite, row.epoch_index, row.ambiguity_id);
        if table.contains_key(&key) {
            return Err(type_error(&format!(
                "{name} has two values for {} of epoch {}",
                key.2, key.1
            )));
        }
        table.insert(key, row.value_m);
    }
    Ok(Some(table))
}

fn bias_rows(table: &BiasTable) -> Result<JsValue, JsValue> {
    to_plain_js(
        &table
            .iter()
            .map(
                |((satellite, epoch_index, ambiguity_id), &value_m)| ObservationBias {
                    satellite_id: satellite.to_string(),
                    epoch_index: *epoch_index,
                    ambiguity_id: ambiguity_id.clone(),
                    value_m,
                },
            )
            .collect::<Vec<_>>(),
        "PppObservationBias[]",
    )
}

#[wasm_bindgen]
impl PppCorrectionLookup {
    /// This lookup with the code and phase biases of the store of an SSR-corrected
    /// ephemeris.
    ///
    /// `epochs` are those of the solve, whose source has to be the same `source`. Each
    /// observation has to state its `signals`: the biases are those of exactly these. A
    /// bias that cannot be applied is never taken as zero: the solve leaves the observation
    /// out and lists it in `ssrBiasExclusions`, and the report says why. State
    /// `applyCodeBiases: false` or `applyPhaseBiases: false` for a solve without them.
    ///
    /// `continuity` is that of the result for the epochs before. An ambiguity whose phase
    /// bias is of another arc has the status `"phaseDiscontinuityNeedsReset"`; start it
    /// again and `delete` it from the continuity: until then it keeps that status. The
    /// phase biases are compared with the arcs of `continuity`, not from one of the
    /// `epochs` to the next. The lookup itself stays as it is.
    #[wasm_bindgen(js_name = withSsrBiases)]
    pub fn with_ssr_biases(
        &self,
        source: &SsrCorrectedEphemeris,
        #[wasm_bindgen(unchecked_param_type = "readonly PppEpoch[]")] epochs: JsValue,
        #[wasm_bindgen(unchecked_param_type = "PppSsrBiasOptions | null | undefined")]
        options: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "PppPhaseContinuity | null")]
        continuity: Option<PppPhaseContinuity>,
    ) -> Result<PppSsrBiasApplication, JsValue> {
        let input: BiasOptionsInput = if options.is_undefined() || options.is_null() {
            Default::default()
        } else {
            crate::decode::from_value(options)
                .map_err(|e| type_error(&format!("invalid SSR bias options: {e}")))?
        };
        if input.apply_phase_biases == Some(false) && continuity.is_some() {
            return Err(type_error(
                "continuity has no effect with applyPhaseBiases false: leave it out",
            ));
        }
        let mut continuity = continuity.unwrap_or_default();
        let mut options = SsrPppBiasOptions::new()
            .with_apply_code_biases(input.apply_code_biases.unwrap_or(true))
            .with_apply_phase_biases(input.apply_phase_biases.unwrap_or(true));
        options.phase_continuity_tokens = continuity.tokens.clone();
        let source = source.inner.as_borrowed();
        let time_scale = sidereon_core::positioning::EphemerisSource::query_time_scale(&source);
        let epochs = epochs_from_js(epochs, time_scale)?;
        let (inner, report) = self
            .inner
            .clone()
            .with_ssr_biases(&source, &epochs, &options);
        for row in &report.observation_reports {
            for phase in [&row.phase1_report, &row.phase2_report]
                .into_iter()
                .flatten()
            {
                // A bias of another arc leaves the token, until the caller deletes it.
                if phase.query_result.status != SsrBiasStatus::Available {
                    continue;
                }
                if let Some(token) = phase.query_result.continuity_token {
                    continuity
                        .tokens
                        .insert((row.ambiguity_id.clone(), phase.signal.code()), token);
                }
            }
        }
        Ok(PppSsrBiasApplication {
            lookup: self.with_inner(inner),
            report,
            continuity,
        })
    }

    /// This lookup with ionosphere-free biases of the caller for single observations.
    ///
    /// `codeBiasM` is added to the modeled code, so that a bias to be added to the
    /// observation has the opposite sign. `phaseBiasM` is added to the phase residual. A
    /// list that is stated has to have every observation: the solve leaves out the others
    /// and lists them in `ssrBiasExclusions`. The lookup itself stays as it is.
    #[wasm_bindgen(js_name = withObservationBiases)]
    pub fn with_observation_biases(
        &self,
        #[wasm_bindgen(unchecked_param_type = "readonly PppObservationBias[] | null | undefined")]
        code_bias_m: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "readonly PppObservationBias[] | null")]
        phase_bias_m: JsValue,
    ) -> Result<PppCorrectionLookup, JsValue> {
        let mut inner = self.inner.clone();
        let code = bias_table(code_bias_m, "codeBiasM")?;
        let phase = bias_table(phase_bias_m, "phaseBiasM")?;
        if code.is_none() && phase.is_none() {
            return Err(type_error("state codeBiasM or phaseBiasM"));
        }
        inner.ssr_bias_report = None;
        if let Some(code) = code {
            inner.ssr_code_bias_m = code;
            inner.ssr_code_bias_records = BTreeMap::new();
            inner.ssr_code_bias_enabled = true;
        }
        if let Some(phase) = phase {
            inner.phase_bias_m = phase;
            inner.phase_bias_records = BTreeMap::new();
            inner.phase_bias_enabled = true;
        }
        Ok(self.with_inner(inner))
    }

    /// Ionosphere-free code biases by observation, added to the modeled code, in metres.
    #[wasm_bindgen(getter, js_name = ssrCodeBiasM, unchecked_return_type = "PppObservationBias[]")]
    pub fn ssr_code_bias_m(&self) -> Result<JsValue, JsValue> {
        bias_rows(&self.inner.ssr_code_bias_m)
    }

    /// Ionosphere-free phase biases by observation, added to the phase residual, in metres.
    #[wasm_bindgen(getter, js_name = phaseBiasM, unchecked_return_type = "PppObservationBias[]")]
    pub fn phase_bias_m(&self) -> Result<JsValue, JsValue> {
        bias_rows(&self.inner.phase_bias_m)
    }

    /// Whether every observation has to have an entry in `ssrCodeBiasM`.
    #[wasm_bindgen(getter, js_name = ssrCodeBiasEnabled)]
    pub fn ssr_code_bias_enabled(&self) -> bool {
        self.inner.ssr_code_bias_enabled
    }

    /// Whether every observation has to have an entry in `phaseBiasM`.
    #[wasm_bindgen(getter, js_name = phaseBiasEnabled)]
    pub fn phase_bias_enabled(&self) -> bool {
        self.inner.phase_bias_enabled
    }
}

impl PppCorrectionLookup {
    fn with_inner(&self, inner: CoreLookup) -> Self {
        Self {
            inner,
            degraded: self.degraded,
        }
    }
}
