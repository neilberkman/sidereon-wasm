//! NMEA 0183 parsing, epoch accumulation, extended sentences (GNS, HDT, THS,
//! ROT, proprietary passthrough), and sentence writers.

use serde::{Deserialize, Serialize};
use serde_json::json;
use wasm_bindgen::prelude::*;

use sidereon_core::nmea::{
    group_epochs as core_group_epochs,
    parse_message_with_options as core_parse_message_with_options,
    parse_messages_with_options as core_parse_messages_with_options, parse_nmea as core_parse_nmea,
    write_gga as core_write_gga, write_gns as core_write_gns, write_gst as core_write_gst,
    write_hdt as core_write_hdt, write_proprietary as core_write_proprietary,
    write_rot as core_write_rot, write_ths as core_write_ths, write_vtg as core_write_vtg,
    Diagnostics, EpochSnapshot, FieldError, Gga, GgaQuality, Gll, Gns, GnsMode, Gsa, GsaFixMode,
    GsaSelectionMode, Gst, Gsv, GsvGroup, GsvSatellite, Hdt,
    NmeaAccumulator as CoreNmeaAccumulator, NmeaBody, NmeaChecksumState, NmeaCoordinate, NmeaDate,
    NmeaError, NmeaLog, NmeaMessage, NmeaMessageBody, NmeaMessageLog,
    NmeaParseOptions as CoreNmeaParseOptions, NmeaSatNumber, NmeaSentence, NmeaSignalId,
    NmeaTalker, NmeaTime, ProprietarySentence, Rmc, RmcStatus, Rot, SkipReason, Ths, ThsMode, Vtg,
    WarningKind, Zda,
};
use sidereon_core::GnssSystem;

use crate::error::{
    engine_error, index_arg, range_error, reject_unknown_keys, to_plain_js, type_error,
    typed_error, u16_arg, u32_arg, u8_arg,
};
use crate::spp::parse_gnss_system;

#[wasm_bindgen(typescript_custom_section)]
const NMEA_RECORD_TYPES: &str = r#"
export interface NmeaDateObject {
  year: number;
  month: number;
  day: number;
}

export interface NmeaSatNumber {
  raw: number;
  resolved: string | null | undefined;
}

export interface NmeaSignal {
  system: string | null | undefined;
  id: number;
}

export interface NmeaGga {
  time: NmeaTimeObject | null | undefined;
  latitude: NmeaCoordinateObject | null | undefined;
  longitude: NmeaCoordinateObject | null | undefined;
  quality: number | null | undefined;
  satellitesUsed: number | null | undefined;
  hdop: number | null | undefined;
  altitudeMslM: number | null | undefined;
  geoidSeparationM: number | null | undefined;
  differentialAgeS: number | null | undefined;
  differentialStationId: number | null | undefined;
}

export interface NmeaRmc {
  time: NmeaTimeObject | null | undefined;
  status: string | null | undefined;
  latitude: NmeaCoordinateObject | null | undefined;
  longitude: NmeaCoordinateObject | null | undefined;
  speedOverGroundKn: number | null | undefined;
  courseOverGroundDeg: number | null | undefined;
  date: NmeaDateObject | null | undefined;
  magneticVariationDeg: number | null | undefined;
  faaMode: string | null | undefined;
  navigationalStatus: string | null | undefined;
}

export interface NmeaGsa {
  selectionMode: string | null | undefined;
  fixMode: string | null | undefined;
  satellites: NmeaSatNumber[];
  pdop: number | null | undefined;
  hdop: number | null | undefined;
  vdop: number | null | undefined;
  systemId: number | null | undefined;
  system: string | null | undefined;
}

export interface NmeaGsvSatellite {
  satNumber: NmeaSatNumber | null | undefined;
  elevationDeg: number | null | undefined;
  azimuthDeg: number | null | undefined;
  cn0DbHz: number | null | undefined;
}

export interface NmeaGsv {
  totalMessages: number;
  messageNumber: number;
  satellitesInView: number | null | undefined;
  satellites: NmeaGsvSatellite[];
  signal: NmeaSignal | null | undefined;
}

export interface NmeaGst {
  time: NmeaTimeObject | null | undefined;
  rmsRangeResidualM: number | null | undefined;
  semiMajorErrorM: number | null | undefined;
  semiMinorErrorM: number | null | undefined;
  orientationDeg: number | null | undefined;
  latitudeSigmaM: number | null | undefined;
  longitudeSigmaM: number | null | undefined;
  altitudeSigmaM: number | null | undefined;
}

export interface NmeaVtg {
  courseTrueDeg: number | null | undefined;
  courseMagneticDeg: number | null | undefined;
  speedKn: number | null | undefined;
  speedKmh: number | null | undefined;
  faaMode: string | null | undefined;
}

export interface NmeaGll {
  latitude: NmeaCoordinateObject | null | undefined;
  longitude: NmeaCoordinateObject | null | undefined;
  time: NmeaTimeObject | null | undefined;
  status: string | null | undefined;
  faaMode: string | null | undefined;
}

export interface NmeaZda {
  time: NmeaTimeObject | null | undefined;
  date: NmeaDateObject | null | undefined;
  localZoneHours: number | null | undefined;
  localZoneMinutes: number | null | undefined;
}

export type NmeaSentenceBody =
  | { kind: "gga"; body: NmeaGga }
  | { kind: "rmc"; body: NmeaRmc }
  | { kind: "gsa"; body: NmeaGsa }
  | { kind: "gsv"; body: NmeaGsv }
  | { kind: "gst"; body: NmeaGst }
  | { kind: "vtg"; body: NmeaVtg }
  | { kind: "gll"; body: NmeaGll }
  | { kind: "zda"; body: NmeaZda };

export interface NmeaSentence {
  talker: string;
  body: NmeaSentenceBody;
}

export interface NmeaGsvGroup {
  talker: string;
  signal: NmeaSignal | undefined;
  claimedInView: number | undefined;
  satellites: NmeaGsvSatellite[];
  complete: boolean;
}

/** The sentences of one epoch, with the values that they give together. */
export interface NmeaEpochSnapshot {
  timeOfDay: NmeaTimeObject | undefined;
  date: NmeaDateObject | undefined;
  position: { latDeg: number; lonDeg: number; heightM: number } | undefined;
  instantUtcJ2000S: number | undefined;
  pdop: number | undefined;
  hdop: number | undefined;
  vdop: number | undefined;
  usedSatellites: NmeaSatNumber[];
  satellitesInView: number;
  sentenceCount: number;
  diagnostics: NmeaDiagnostics;
  gga: NmeaGga | undefined;
  rmc: NmeaRmc | undefined;
  gll: NmeaGll | undefined;
  gst: NmeaGst | undefined;
  vtg: NmeaVtg | undefined;
  zda: NmeaZda | undefined;
  gsa: Array<{ system: string | undefined; gsa: NmeaGsa }>;
  gsv: NmeaGsvGroup[];
}

export interface NmeaAccumulatorOptions {
  /** The UTC date of the first sentence. */
  date?: NmeaDateObject | null;
  maxSentencesPerEpoch?: number | null;
}

export interface NmeaGgaWriteRequest {
  talker?: string | null;
  timeSecondsOfDay: number;
  latDeg: number;
  lonDeg: number;
  /** Decimals of the minutes. Defaults to 3. */
  coordinateDecimals?: number | null;
  quality?: number | null;
  satellitesUsed?: number | null;
  hdop?: number | null;
  altitudeMslM?: number | null;
  geoidSeparationM?: number | null;
  differentialAgeS?: number | null;
  differentialStationId?: number | null;
}
"#;

#[wasm_bindgen(typescript_custom_section)]
const NMEA_DIAGNOSTIC_TYPESCRIPT: &'static str = r#"
export interface NmeaRecordRef {
  line: number | null | undefined;
  recordIndex: number | null | undefined;
  satellite: string | null | undefined;
}

export type NmeaFieldError =
  | { kind: "missing" | "nonFinite" | "notPositive" | "negative"; field: string }
  | { kind: "outOfRange"; field: string; min: number; max: number; upperInclusive: boolean }
  | { kind: "floatParse" | "intParse"; field: string; value: string }
  | { kind: "invalidCivilDate"; field: string; year: string; month: string; day: string }
  | { kind: "invalidCivilTime"; field: string; hour: string; minute: string; second: number };

export type NmeaSkipReason =
  | { reasonKind: "unrepresentableSatellite" }
  | { reasonKind: "unsupportedRecordType"; recordType: string }
  | { reasonKind: "malformedField"; cause: NmeaFieldError }
  | { reasonKind: "outOfRangeEpoch" }
  | { reasonKind: "truncated" }
  | { reasonKind: "unsupportedUnit"; unit: string }
  | { reasonKind: "unknownBlock"; block: string }
  | { reasonKind: "inconsistentRecord"; reasonDetail: string };

export type NmeaSkipDiagnostic = { at: NmeaRecordRef; reason: string } & NmeaSkipReason;
export type NmeaWarningKind = "checksum" | "clamped" | "degraded" | "mismatch" | "overlap" | "missingMetadata";
export interface NmeaWarningDiagnostic {
  at: NmeaRecordRef;
  reason: string;
  kind: NmeaWarningKind;
}
export interface NmeaDiagnostics {
  skipCount: number;
  warningCount: number;
  skips: NmeaSkipDiagnostic[];
  warnings: NmeaWarningDiagnostic[];
}
export interface NmeaAccumulatorOutput {
  sentences: NmeaSentence[];
  epochs: NmeaEpochSnapshot[];
  diagnostics: NmeaDiagnostics;
  retainedLength: number;
}
"#;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RecordRefJs {
    line: Option<usize>,
    record_index: Option<usize>,
    satellite: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DiagnosticEntryJs {
    at: RecordRefJs,
    reason: String,
    #[serde(flatten)]
    reason_detail: SkipReasonJs,
}

#[derive(Serialize)]
#[serde(
    tag = "reasonKind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum SkipReasonJs {
    UnrepresentableSatellite,
    UnsupportedRecordType { record_type: &'static str },
    MalformedField { cause: FieldErrorJs },
    OutOfRangeEpoch,
    Truncated,
    UnsupportedUnit { unit: String },
    UnknownBlock { block: String },
    InconsistentRecord { reason_detail: &'static str },
}

#[derive(Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub(crate) enum FieldErrorJs {
    Missing {
        field: &'static str,
    },
    NonFinite {
        field: &'static str,
    },
    NotPositive {
        field: &'static str,
    },
    Negative {
        field: &'static str,
    },
    OutOfRange {
        field: &'static str,
        min: f64,
        max: f64,
        upper_inclusive: bool,
    },
    FloatParse {
        field: &'static str,
        value: String,
    },
    IntParse {
        field: &'static str,
        value: String,
    },
    InvalidCivilDate {
        field: &'static str,
        year: String,
        month: String,
        day: String,
    },
    InvalidCivilTime {
        field: &'static str,
        hour: String,
        minute: String,
        second: f64,
    },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WarningEntryJs {
    at: RecordRefJs,
    reason: String,
    kind: WarningKindJs,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
enum WarningKindJs {
    Checksum,
    Clamped,
    Degraded,
    Mismatch,
    Overlap,
    MissingMetadata,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DiagnosticsJs {
    skip_count: usize,
    warning_count: usize,
    skips: Vec<DiagnosticEntryJs>,
    warnings: Vec<WarningEntryJs>,
}

pub(crate) fn field_error_js(error: &FieldError) -> FieldErrorJs {
    match error {
        FieldError::Missing { field } => FieldErrorJs::Missing { field },
        FieldError::NonFinite { field } => FieldErrorJs::NonFinite { field },
        FieldError::NotPositive { field } => FieldErrorJs::NotPositive { field },
        FieldError::Negative { field } => FieldErrorJs::Negative { field },
        FieldError::OutOfRange {
            field,
            min,
            max,
            upper_inclusive,
        } => FieldErrorJs::OutOfRange {
            field,
            min: *min,
            max: *max,
            upper_inclusive: *upper_inclusive,
        },
        FieldError::FloatParse { field, value } => FieldErrorJs::FloatParse {
            field,
            value: value.clone(),
        },
        FieldError::IntParse { field, value } => FieldErrorJs::IntParse {
            field,
            value: value.clone(),
        },
        FieldError::InvalidCivilDate {
            field,
            year,
            month,
            day,
        } => FieldErrorJs::InvalidCivilDate {
            field,
            year: year.to_string(),
            month: month.to_string(),
            day: day.to_string(),
        },
        FieldError::InvalidCivilTime {
            field,
            hour,
            minute,
            second,
        } => FieldErrorJs::InvalidCivilTime {
            field,
            hour: hour.to_string(),
            minute: minute.to_string(),
            second: *second,
        },
    }
}

fn skip_reason_js(reason: &SkipReason) -> SkipReasonJs {
    match reason {
        SkipReason::UnrepresentableSatellite => SkipReasonJs::UnrepresentableSatellite,
        SkipReason::UnsupportedRecordType(record_type) => {
            SkipReasonJs::UnsupportedRecordType { record_type }
        }
        SkipReason::MalformedField(error) => SkipReasonJs::MalformedField {
            cause: field_error_js(error),
        },
        SkipReason::OutOfRangeEpoch => SkipReasonJs::OutOfRangeEpoch,
        SkipReason::Truncated => SkipReasonJs::Truncated,
        SkipReason::UnsupportedUnit(unit) => SkipReasonJs::UnsupportedUnit { unit: unit.clone() },
        SkipReason::UnknownBlock(block) => SkipReasonJs::UnknownBlock {
            block: block.clone(),
        },
        SkipReason::InconsistentRecord(reason) => SkipReasonJs::InconsistentRecord {
            reason_detail: reason,
        },
    }
}

fn warning_kind_js(kind: WarningKind) -> WarningKindJs {
    match kind {
        WarningKind::Checksum => WarningKindJs::Checksum,
        WarningKind::Clamped => WarningKindJs::Clamped,
        WarningKind::Degraded => WarningKindJs::Degraded,
        WarningKind::Mismatch => WarningKindJs::Mismatch,
        WarningKind::Overlap => WarningKindJs::Overlap,
        WarningKind::MissingMetadata => WarningKindJs::MissingMetadata,
    }
}

#[cfg(test)]
mod diagnostic_mapping_tests {
    use super::*;

    #[test]
    fn absent_record_reference_components_remain_absent() {
        let record_ref = RecordRefJs {
            line: None,
            record_index: None,
            satellite: None,
        };
        assert!(record_ref.line.is_none());
        assert!(record_ref.record_index.is_none());
        assert!(record_ref.satellite.is_none());
    }

    #[test]
    fn signed_civil_components_are_exported_without_number_precision_loss() {
        let date = field_error_js(&FieldError::InvalidCivilDate {
            field: "date",
            year: i64::MAX,
            month: i64::MIN,
            day: 9_007_199_254_740_993,
        });
        match date {
            FieldErrorJs::InvalidCivilDate {
                year, month, day, ..
            } => {
                assert_eq!(year, i64::MAX.to_string());
                assert_eq!(month, i64::MIN.to_string());
                assert_eq!(day, "9007199254740993");
            }
            _ => panic!("civil-date error retained its variant"),
        }

        let time = field_error_js(&FieldError::InvalidCivilTime {
            field: "time",
            hour: i64::MAX,
            minute: i64::MIN,
            second: f64::INFINITY,
        });
        match time {
            FieldErrorJs::InvalidCivilTime {
                hour,
                minute,
                second,
                ..
            } => {
                assert_eq!(hour, i64::MAX.to_string());
                assert_eq!(minute, i64::MIN.to_string());
                assert!(second.is_infinite());
            }
            _ => panic!("civil-time error retained its variant"),
        }
    }

    #[test]
    fn out_of_range_float_bounds_keep_non_finite_values() {
        let mapped = field_error_js(&FieldError::OutOfRange {
            field: "range",
            min: f64::NAN,
            max: f64::INFINITY,
            upper_inclusive: false,
        });
        match mapped {
            FieldErrorJs::OutOfRange {
                min,
                max,
                upper_inclusive,
                ..
            } => {
                assert!(min.is_nan());
                assert!(max.is_infinite());
                assert!(!upper_inclusive);
            }
            _ => panic!("range error retained its variant"),
        }
    }
}

/// Why a line was not read, for the reports of other readers.
#[derive(Serialize)]
pub(crate) struct SkipJs {
    reason: String,
    #[serde(flatten)]
    detail: SkipReasonJs,
}

impl From<&SkipReason> for SkipJs {
    fn from(reason: &SkipReason) -> Self {
        Self {
            reason: format!("{reason:?}"),
            detail: skip_reason_js(reason),
        }
    }
}

pub(crate) fn diagnostics_js(diagnostics: &Diagnostics) -> DiagnosticsJs {
    DiagnosticsJs {
        skip_count: diagnostics.skips.len(),
        warning_count: diagnostics.warnings.len(),
        skips: diagnostics
            .skips
            .iter()
            .map(|skip| DiagnosticEntryJs {
                at: RecordRefJs {
                    line: skip.at.line,
                    record_index: skip.at.record_index,
                    satellite: skip.at.satellite.clone(),
                },
                reason: format!("{:?}", skip.reason),
                reason_detail: skip_reason_js(&skip.reason),
            })
            .collect(),
        warnings: diagnostics
            .warnings
            .iter()
            .map(|warning| WarningEntryJs {
                at: RecordRefJs {
                    line: warning.at.line,
                    record_index: warning.at.record_index,
                    satellite: warning.at.satellite.clone(),
                },
                reason: format!("{:?}", warning.kind),
                kind: warning_kind_js(warning.kind),
            })
            .collect(),
    }
}

fn to_value<T: Serialize>(value: &T) -> Result<JsValue, JsValue> {
    value
        .serialize(&serde_wasm_bindgen::Serializer::new().serialize_maps_as_objects(true))
        .map_err(|e| type_error(&e.to_string()))
}

fn system_label(system: GnssSystem) -> &'static str {
    match system {
        GnssSystem::Gps => "GPS",
        GnssSystem::Glonass => "GLONASS",
        GnssSystem::Galileo => "Galileo",
        GnssSystem::BeiDou => "BeiDou",
        GnssSystem::Qzss => "QZSS",
        GnssSystem::Sbas => "SBAS",
        GnssSystem::Navic => "NavIC",
    }
}

fn talker_code(talker: NmeaTalker) -> String {
    talker
        .code()
        .map(|code| String::from_utf8_lossy(&code).into_owned())
        .unwrap_or_else(|_| "??".to_string())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct NmeaTimeJs {
    hour: u8,
    minute: u8,
    second: u8,
    nanos: u32,
    decimals: u8,
}

impl From<NmeaTime> for NmeaTimeJs {
    fn from(time: NmeaTime) -> Self {
        Self {
            hour: time.hour,
            minute: time.minute,
            second: time.second,
            nanos: time.nanos,
            decimals: time.decimals,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct NmeaDateJs {
    year: u16,
    month: u8,
    day: u8,
}

impl From<NmeaDate> for NmeaDateJs {
    fn from(date: NmeaDate) -> Self {
        Self {
            year: date.year,
            month: date.month,
            day: date.day,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CoordinateJs {
    degrees: f64,
    radians: f64,
}

fn coordinate_js(value: Option<NmeaCoordinate>) -> Option<CoordinateJs> {
    value.map(|coord| CoordinateJs {
        degrees: coord.degrees_f64(),
        radians: coord.radians(),
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SatNumberJs {
    raw: u16,
    resolved: Option<String>,
}

fn sat_number_js(value: NmeaSatNumber) -> SatNumberJs {
    SatNumberJs {
        raw: value.raw,
        resolved: value.resolved.map(|sat| sat.to_string()),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SignalIdJs {
    system: Option<&'static str>,
    id: u8,
}

fn signal_id_js(value: NmeaSignalId) -> SignalIdJs {
    SignalIdJs {
        system: value.system.map(system_label),
        id: value.id,
    }
}

fn rmc_status_label(status: RmcStatus) -> String {
    match status {
        RmcStatus::Valid => "valid".to_string(),
        RmcStatus::Warning => "warning".to_string(),
        RmcStatus::Other(value) => value.to_string(),
    }
}

fn gsa_selection_label(value: GsaSelectionMode) -> String {
    match value {
        GsaSelectionMode::Manual => "manual".to_string(),
        GsaSelectionMode::Automatic => "automatic".to_string(),
        GsaSelectionMode::Other(value) => value.to_string(),
    }
}

fn gsa_fix_label(value: GsaFixMode) -> String {
    match value {
        GsaFixMode::None => "none".to_string(),
        GsaFixMode::TwoD => "2d".to_string(),
        GsaFixMode::ThreeD => "3d".to_string(),
        GsaFixMode::Other(value) => value.to_string(),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GgaJs {
    time: Option<NmeaTimeJs>,
    latitude: Option<CoordinateJs>,
    longitude: Option<CoordinateJs>,
    quality: Option<u8>,
    satellites_used: Option<u8>,
    hdop: Option<f64>,
    altitude_msl_m: Option<f64>,
    geoid_separation_m: Option<f64>,
    differential_age_s: Option<f64>,
    differential_station_id: Option<u16>,
}

fn gga_js(gga: &Gga) -> GgaJs {
    GgaJs {
        time: gga.time.map(NmeaTimeJs::from),
        latitude: coordinate_js(gga.latitude),
        longitude: coordinate_js(gga.longitude),
        quality: gga.quality.map(GgaQuality::value),
        satellites_used: gga.satellites_used,
        hdop: gga.hdop,
        altitude_msl_m: gga.altitude_msl_m,
        geoid_separation_m: gga.geoid_separation_m,
        differential_age_s: gga.differential_age_s,
        differential_station_id: gga.differential_station_id,
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RmcJs {
    time: Option<NmeaTimeJs>,
    status: Option<String>,
    latitude: Option<CoordinateJs>,
    longitude: Option<CoordinateJs>,
    speed_over_ground_kn: Option<f64>,
    course_over_ground_deg: Option<f64>,
    date: Option<NmeaDateJs>,
    magnetic_variation_deg: Option<f64>,
    faa_mode: Option<char>,
    navigational_status: Option<char>,
}

fn rmc_js(rmc: &Rmc) -> RmcJs {
    RmcJs {
        time: rmc.time.map(NmeaTimeJs::from),
        status: rmc.status.map(rmc_status_label),
        latitude: coordinate_js(rmc.latitude),
        longitude: coordinate_js(rmc.longitude),
        speed_over_ground_kn: rmc.speed_over_ground_kn,
        course_over_ground_deg: rmc.course_over_ground_deg,
        date: rmc.date.map(NmeaDateJs::from),
        magnetic_variation_deg: rmc.magnetic_variation_deg,
        faa_mode: rmc.faa_mode,
        navigational_status: rmc.navigational_status,
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GsaJs {
    selection_mode: Option<String>,
    fix_mode: Option<String>,
    satellites: Vec<SatNumberJs>,
    pdop: Option<f64>,
    hdop: Option<f64>,
    vdop: Option<f64>,
    system_id: Option<u8>,
    system: Option<&'static str>,
}

fn gsa_js(gsa: &Gsa) -> GsaJs {
    GsaJs {
        selection_mode: gsa.selection_mode.map(gsa_selection_label),
        fix_mode: gsa.fix_mode.map(gsa_fix_label),
        satellites: gsa.satellites.iter().copied().map(sat_number_js).collect(),
        pdop: gsa.pdop,
        hdop: gsa.hdop,
        vdop: gsa.vdop,
        system_id: gsa.system_id,
        system: gsa.system.map(system_label),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GsvSatelliteJs {
    sat_number: Option<SatNumberJs>,
    elevation_deg: Option<i16>,
    azimuth_deg: Option<u16>,
    cn0_db_hz: Option<u8>,
}

fn gsv_satellite_js(sat: &GsvSatellite) -> GsvSatelliteJs {
    GsvSatelliteJs {
        sat_number: sat.sat_number.map(sat_number_js),
        elevation_deg: sat.elevation_deg,
        azimuth_deg: sat.azimuth_deg,
        cn0_db_hz: sat.cn0_db_hz,
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GsvJs {
    total_messages: u8,
    message_number: u8,
    satellites_in_view: Option<u16>,
    satellites: Vec<GsvSatelliteJs>,
    signal: Option<SignalIdJs>,
}

fn gsv_js(gsv: &Gsv) -> GsvJs {
    GsvJs {
        total_messages: gsv.total_messages,
        message_number: gsv.message_number,
        satellites_in_view: gsv.satellites_in_view,
        satellites: gsv.satellites.iter().map(gsv_satellite_js).collect(),
        signal: gsv.signal.map(signal_id_js),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GstJs {
    time: Option<NmeaTimeJs>,
    rms_range_residual_m: Option<f64>,
    semi_major_error_m: Option<f64>,
    semi_minor_error_m: Option<f64>,
    orientation_deg: Option<f64>,
    latitude_sigma_m: Option<f64>,
    longitude_sigma_m: Option<f64>,
    altitude_sigma_m: Option<f64>,
}

fn gst_js(gst: &Gst) -> GstJs {
    GstJs {
        time: gst.time.map(NmeaTimeJs::from),
        rms_range_residual_m: gst.rms_range_residual_m,
        semi_major_error_m: gst.semi_major_error_m,
        semi_minor_error_m: gst.semi_minor_error_m,
        orientation_deg: gst.orientation_deg,
        latitude_sigma_m: gst.latitude_sigma_m,
        longitude_sigma_m: gst.longitude_sigma_m,
        altitude_sigma_m: gst.altitude_sigma_m,
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct VtgJs {
    course_true_deg: Option<f64>,
    course_magnetic_deg: Option<f64>,
    speed_kn: Option<f64>,
    speed_kmh: Option<f64>,
    faa_mode: Option<char>,
}

fn vtg_js(vtg: &Vtg) -> VtgJs {
    VtgJs {
        course_true_deg: vtg.course_true_deg,
        course_magnetic_deg: vtg.course_magnetic_deg,
        speed_kn: vtg.speed_kn,
        speed_kmh: vtg.speed_kmh,
        faa_mode: vtg.faa_mode,
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GllJs {
    latitude: Option<CoordinateJs>,
    longitude: Option<CoordinateJs>,
    time: Option<NmeaTimeJs>,
    status: Option<String>,
    faa_mode: Option<char>,
}

fn gll_js(gll: &Gll) -> GllJs {
    GllJs {
        latitude: coordinate_js(gll.latitude),
        longitude: coordinate_js(gll.longitude),
        time: gll.time.map(NmeaTimeJs::from),
        status: gll.status.map(rmc_status_label),
        faa_mode: gll.faa_mode,
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ZdaJs {
    time: Option<NmeaTimeJs>,
    date: Option<NmeaDateJs>,
    local_zone_hours: Option<i8>,
    local_zone_minutes: Option<u8>,
}

fn zda_js(zda: &Zda) -> ZdaJs {
    ZdaJs {
        time: zda.time.map(NmeaTimeJs::from),
        date: zda.date.map(NmeaDateJs::from),
        local_zone_hours: zda.local_zone_hours,
        local_zone_minutes: zda.local_zone_minutes,
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
#[serde(tag = "kind", content = "body")]
enum NmeaBodyJs {
    Gga(GgaJs),
    Rmc(RmcJs),
    Gsa(GsaJs),
    Gsv(GsvJs),
    Gst(GstJs),
    Vtg(VtgJs),
    Gll(GllJs),
    Zda(ZdaJs),
}

fn body_js(body: &NmeaBody) -> NmeaBodyJs {
    match body {
        NmeaBody::Gga(gga) => NmeaBodyJs::Gga(gga_js(gga)),
        NmeaBody::Rmc(rmc) => NmeaBodyJs::Rmc(rmc_js(rmc)),
        NmeaBody::Gsa(gsa) => NmeaBodyJs::Gsa(gsa_js(gsa)),
        NmeaBody::Gsv(gsv) => NmeaBodyJs::Gsv(gsv_js(gsv)),
        NmeaBody::Gst(gst) => NmeaBodyJs::Gst(gst_js(gst)),
        NmeaBody::Vtg(vtg) => NmeaBodyJs::Vtg(vtg_js(vtg)),
        NmeaBody::Gll(gll) => NmeaBodyJs::Gll(gll_js(gll)),
        NmeaBody::Zda(zda) => NmeaBodyJs::Zda(zda_js(zda)),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct NmeaSentenceJs {
    talker: String,
    body: NmeaBodyJs,
}

fn sentence_js(sentence: &NmeaSentence) -> NmeaSentenceJs {
    NmeaSentenceJs {
        talker: talker_code(sentence.talker),
        body: body_js(&sentence.body),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PositionJs {
    lat_deg: f64,
    lon_deg: f64,
    height_m: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GsaEntryJs {
    system: Option<&'static str>,
    gsa: GsaJs,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GsvGroupJs {
    talker: String,
    signal: Option<SignalIdJs>,
    claimed_in_view: Option<u16>,
    satellites: Vec<GsvSatelliteJs>,
    complete: bool,
}

fn gsv_group_js(group: &GsvGroup) -> GsvGroupJs {
    GsvGroupJs {
        talker: talker_code(group.talker),
        signal: group.signal.map(signal_id_js),
        claimed_in_view: group.claimed_in_view,
        satellites: group.satellites.iter().map(gsv_satellite_js).collect(),
        complete: group.complete,
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct EpochSnapshotJs {
    time_of_day: Option<NmeaTimeJs>,
    date: Option<NmeaDateJs>,
    position: Option<PositionJs>,
    instant_utc_j2000_s: Option<f64>,
    pdop: Option<f64>,
    hdop: Option<f64>,
    vdop: Option<f64>,
    used_satellites: Vec<SatNumberJs>,
    satellites_in_view: usize,
    sentence_count: usize,
    diagnostics: DiagnosticsJs,
    gga: Option<GgaJs>,
    rmc: Option<RmcJs>,
    gll: Option<GllJs>,
    gst: Option<GstJs>,
    vtg: Option<VtgJs>,
    zda: Option<ZdaJs>,
    gsa: Vec<GsaEntryJs>,
    gsv: Vec<GsvGroupJs>,
}

fn epoch_js(epoch: &EpochSnapshot) -> EpochSnapshotJs {
    EpochSnapshotJs {
        time_of_day: epoch.time_of_day.map(NmeaTimeJs::from),
        date: epoch.date.map(NmeaDateJs::from),
        position: epoch.position().map(|position| PositionJs {
            lat_deg: position.lat_rad.to_degrees(),
            lon_deg: position.lon_rad.to_degrees(),
            height_m: position.height_m,
        }),
        instant_utc_j2000_s: epoch
            .instant_utc()
            .as_ref()
            .map(crate::marshal::instant_to_j2000_seconds),
        pdop: epoch.pdop(),
        hdop: epoch.hdop(),
        vdop: epoch.vdop(),
        used_satellites: epoch
            .used_satellites()
            .copied()
            .map(sat_number_js)
            .collect(),
        satellites_in_view: epoch.satellites_in_view(),
        sentence_count: epoch.sentence_count,
        diagnostics: diagnostics_js(&epoch.diagnostics),
        gga: epoch.gga.as_ref().map(gga_js),
        rmc: epoch.rmc.as_ref().map(rmc_js),
        gll: epoch.gll.as_ref().map(gll_js),
        gst: epoch.gst.as_ref().map(gst_js),
        vtg: epoch.vtg.as_ref().map(vtg_js),
        zda: epoch.zda.as_ref().map(zda_js),
        gsa: epoch
            .gsa
            .iter()
            .map(|entry| GsaEntryJs {
                system: entry.system.map(system_label),
                gsa: gsa_js(&entry.gsa),
            })
            .collect(),
        gsv: epoch.gsv.iter().map(gsv_group_js).collect(),
    }
}

/// Parsed NMEA log.
#[wasm_bindgen]
pub struct NmeaParseResult {
    log: NmeaLog,
    epochs: Vec<EpochSnapshot>,
    diagnostics: Diagnostics,
}

#[wasm_bindgen]
impl NmeaParseResult {
    #[wasm_bindgen(getter, js_name = sentenceCount)]
    pub fn sentence_count(&self) -> usize {
        self.log.sentences.len()
    }

    #[wasm_bindgen(getter, js_name = epochCount)]
    pub fn epoch_count(&self) -> usize {
        self.epochs.len()
    }

    #[wasm_bindgen(getter, unchecked_return_type = "NmeaSentence[]")]
    pub fn sentences(&self) -> Result<JsValue, JsValue> {
        let sentences: Vec<_> = self.log.sentences.iter().map(sentence_js).collect();
        to_value(&sentences)
    }

    #[wasm_bindgen(getter, unchecked_return_type = "NmeaEpochSnapshot[]")]
    pub fn epochs(&self) -> Result<JsValue, JsValue> {
        let epochs: Vec<_> = self.epochs.iter().map(epoch_js).collect();
        to_value(&epochs)
    }

    #[wasm_bindgen(getter, unchecked_return_type = "NmeaDiagnostics")]
    pub fn diagnostics(&self) -> Result<JsValue, JsValue> {
        to_value(&diagnostics_js(&self.diagnostics))
    }
}

/// Parse NMEA sentences from bytes.
#[wasm_bindgen(js_name = parseNmea)]
pub fn parse_nmea(bytes: &[u8]) -> NmeaParseResult {
    let parsed = core_parse_nmea(bytes);
    let epochs = core_group_epochs(&parsed.value);
    NmeaParseResult {
        log: parsed.value,
        epochs,
        diagnostics: parsed.diagnostics,
    }
}

/// Parse bytes and return grouped epoch snapshots directly.
#[wasm_bindgen(js_name = nmeaEpochs, unchecked_return_type = "NmeaEpochSnapshot[]")]
pub fn nmea_epochs(bytes: &[u8]) -> Result<JsValue, JsValue> {
    let parsed = parse_nmea(bytes);
    parsed.epochs()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AccumulatorOutputJs {
    sentences: Vec<NmeaSentenceJs>,
    epochs: Vec<EpochSnapshotJs>,
    diagnostics: DiagnosticsJs,
    retained_length: usize,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct AccumulatorOptions {
    date: Option<DateInput>,
    max_sentences_per_epoch: Option<usize>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DateInput {
    year: u16,
    month: u8,
    day: u8,
}

impl DateInput {
    fn to_core(&self) -> Result<NmeaDate, JsValue> {
        NmeaDate::new(self.year, self.month, self.day).map_err(engine_error)
    }
}

/// Streaming NMEA epoch accumulator.
#[wasm_bindgen]
pub struct NmeaAccumulator {
    inner: CoreNmeaAccumulator,
}

#[wasm_bindgen]
impl NmeaAccumulator {
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_optional_param_type = "NmeaAccumulatorOptions | null")]
        options: JsValue,
    ) -> Result<NmeaAccumulator, JsValue> {
        let options: AccumulatorOptions = if options.is_null() || options.is_undefined() {
            AccumulatorOptions::default()
        } else {
            crate::decode::from_value(options)
                .map_err(|e| type_error(&format!("invalid NMEA accumulator options: {e}")))?
        };
        let mut inner = match options.date {
            Some(date) => CoreNmeaAccumulator::with_date(date.to_core()?),
            None => CoreNmeaAccumulator::new(),
        };
        if let Some(max) = options.max_sentences_per_epoch {
            inner = inner.with_max_sentences_per_epoch(max);
        }
        Ok(NmeaAccumulator { inner })
    }

    #[wasm_bindgen(getter, js_name = retainedLength)]
    pub fn retained_length(&self) -> usize {
        self.inner.retained_len()
    }

    #[wasm_bindgen(unchecked_return_type = "NmeaAccumulatorOutput")]
    pub fn push(&mut self, bytes: &[u8]) -> Result<JsValue, JsValue> {
        let output = self.inner.push_bytes(bytes);
        let out = AccumulatorOutputJs {
            sentences: output.sentences.iter().map(sentence_js).collect(),
            epochs: output.snapshots.iter().map(epoch_js).collect(),
            diagnostics: diagnostics_js(&output.diagnostics),
            retained_length: self.inner.retained_len(),
        };
        to_value(&out)
    }

    #[wasm_bindgen(unchecked_return_type = "NmeaAccumulatorOutput")]
    pub fn finish(&mut self) -> Result<JsValue, JsValue> {
        let output = self.inner.finish_with_output();
        let out = AccumulatorOutputJs {
            sentences: output.sentences.iter().map(sentence_js).collect(),
            epochs: output.snapshots.iter().map(epoch_js).collect(),
            diagnostics: diagnostics_js(&output.diagnostics),
            retained_length: self.inner.retained_len(),
        };
        to_value(&out)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GgaInput {
    #[serde(default)]
    talker: Option<String>,
    time_seconds_of_day: f64,
    lat_deg: f64,
    lon_deg: f64,
    #[serde(default)]
    coordinate_decimals: Option<u8>,
    #[serde(default)]
    quality: Option<u8>,
    #[serde(default)]
    satellites_used: Option<u8>,
    #[serde(default)]
    hdop: Option<f64>,
    #[serde(default)]
    altitude_msl_m: Option<f64>,
    #[serde(default)]
    geoid_separation_m: Option<f64>,
    #[serde(default)]
    differential_age_s: Option<f64>,
    #[serde(default)]
    differential_station_id: Option<u16>,
}

fn quality(value: u8) -> GgaQuality {
    match value {
        0 => GgaQuality::Invalid,
        1 => GgaQuality::GpsSps,
        2 => GgaQuality::Differential,
        3 => GgaQuality::Pps,
        4 => GgaQuality::RtkFixed,
        5 => GgaQuality::RtkFloat,
        6 => GgaQuality::Estimated,
        7 => GgaQuality::Manual,
        8 => GgaQuality::Simulator,
        other => GgaQuality::Other(other),
    }
}

/// Write a GGA sentence from a JS object.
#[wasm_bindgen(js_name = nmeaWriteGga)]
pub fn nmea_write_gga(
    #[wasm_bindgen(unchecked_param_type = "NmeaGgaWriteRequest")] request: JsValue,
) -> Result<String, JsValue> {
    let input: GgaInput = crate::decode::from_value(request)
        .map_err(|e| type_error(&format!("invalid GGA request: {e}")))?;
    let decimals = input.coordinate_decimals.unwrap_or(3);
    if decimals > 9 {
        return Err(crate::error::range_error(
            "coordinateDecimals must be at most 9",
        ));
    }
    let coordinate = |field: &'static str, degrees: f64, is_latitude: bool| {
        NmeaCoordinate::from_degrees(degrees, is_latitude, decimals).map_err(|error| {
            nmea_error(match error {
                NmeaError::InvalidInput { reason, .. } if degrees.is_finite() => {
                    NmeaError::InvalidInput { field, reason }
                }
                NmeaError::InvalidInput { .. } => NmeaError::InvalidInput {
                    field,
                    reason: "must be finite",
                },
                other => other,
            })
        })
    };
    let gga = Gga {
        time: Some(
            NmeaTime::from_seconds_of_day_floor_centis(input.time_seconds_of_day)
                .map_err(engine_error)?,
        ),
        latitude: Some(coordinate("latDeg", input.lat_deg, true)?),
        longitude: Some(coordinate("lonDeg", input.lon_deg, false)?),
        quality: Some(quality(input.quality.unwrap_or(1))),
        satellites_used: input.satellites_used,
        hdop: input.hdop,
        altitude_msl_m: input.altitude_msl_m,
        geoid_separation_m: input.geoid_separation_m,
        differential_age_s: input.differential_age_s,
        differential_station_id: input.differential_station_id,
    };
    let talker = NmeaTalker::parse(input.talker.as_deref().unwrap_or("GP"));
    core_write_gga(talker, &gga).map_err(engine_error)
}

// --- Extended NMEA 0183 messages (GNS, HDT, THS, ROT, proprietary) ----------

fn nmea_error(error: NmeaError) -> JsValue {
    let message = error.to_string();
    let detail = match &error {
        NmeaError::NotFramed { reason } => json!({
            "kind": "notFramed",
            "reason": reason,
        }),
        NmeaError::ChecksumMismatch { computed, stated } => json!({
            "kind": "checksumMismatch",
            "computed": computed,
            "stated": stated,
        }),
        NmeaError::UnsupportedType { address } => json!({
            "kind": "unsupportedType",
            "address": address,
        }),
        NmeaError::Proprietary { address } => json!({
            "kind": "proprietary",
            "address": address,
        }),
        NmeaError::MalformedField(cause) => json!({
            "kind": "malformedField",
            "cause": field_error_js(cause),
        }),
        NmeaError::InvalidInput { field, reason } => json!({
            "kind": "invalidInput",
            "field": field,
            "reason": reason,
        }),
    };
    typed_error("NmeaError", &message, detail)
}

fn gns_mode_label(mode: GnsMode) -> String {
    match mode {
        GnsMode::NoFix => "noFix".to_string(),
        GnsMode::Autonomous => "autonomous".to_string(),
        GnsMode::Differential => "differential".to_string(),
        GnsMode::Precise => "precise".to_string(),
        GnsMode::RtkFixed => "rtkFixed".to_string(),
        GnsMode::RtkFloat => "rtkFloat".to_string(),
        GnsMode::Estimated => "estimated".to_string(),
        GnsMode::Manual => "manual".to_string(),
        GnsMode::Simulator => "simulator".to_string(),
        GnsMode::Other(ch) => ch.to_string(),
        other => other.as_char().to_string(),
    }
}

fn parse_gns_mode_token(token: &str) -> Result<GnsMode, JsValue> {
    match token {
        "noFix" | "no_fix" => Ok(GnsMode::NoFix),
        "autonomous" => Ok(GnsMode::Autonomous),
        "differential" => Ok(GnsMode::Differential),
        "precise" => Ok(GnsMode::Precise),
        "rtkFixed" | "rtk_fixed" => Ok(GnsMode::RtkFixed),
        "rtkFloat" | "rtk_float" => Ok(GnsMode::RtkFloat),
        "estimated" => Ok(GnsMode::Estimated),
        "manual" => Ok(GnsMode::Manual),
        "simulator" => Ok(GnsMode::Simulator),
        other => {
            let mut chars = other.chars();
            match (chars.next(), chars.next()) {
                (Some(ch), None) => Ok(GnsMode::from_char(ch)),
                _ => Err(type_error(&format!(
                    "invalid GNS mode {other:?}: expected a mode label or single mode character"
                ))),
            }
        }
    }
}

fn ths_mode_label(mode: ThsMode) -> String {
    match mode {
        ThsMode::Autonomous => "autonomous".to_string(),
        ThsMode::Estimated => "estimated".to_string(),
        ThsMode::Manual => "manual".to_string(),
        ThsMode::Simulator => "simulator".to_string(),
        ThsMode::Invalid => "invalid".to_string(),
        ThsMode::Other(ch) => ch.to_string(),
        other => other.as_char().to_string(),
    }
}

fn parse_ths_mode_token(token: &str) -> Result<ThsMode, JsValue> {
    match token {
        "autonomous" => Ok(ThsMode::Autonomous),
        "estimated" => Ok(ThsMode::Estimated),
        "manual" => Ok(ThsMode::Manual),
        "simulator" => Ok(ThsMode::Simulator),
        "invalid" => Ok(ThsMode::Invalid),
        other => {
            let mut chars = other.chars();
            match (chars.next(), chars.next()) {
                (Some(ch), None) => Ok(ThsMode::from_char(ch)),
                _ => Err(type_error(&format!(
                    "invalid THS mode {other:?}: expected a mode label or single character"
                ))),
            }
        }
    }
}

fn parse_rmc_status_token(token: &str) -> Result<RmcStatus, JsValue> {
    match token {
        "valid" => Ok(RmcStatus::Valid),
        "warning" => Ok(RmcStatus::Warning),
        other => {
            let mut chars = other.chars();
            match (chars.next(), chars.next()) {
                (Some('A'), None) => Ok(RmcStatus::Valid),
                (Some('V'), None) => Ok(RmcStatus::Warning),
                (Some(ch), None) => Ok(RmcStatus::Other(ch)),
                _ => Err(type_error(&format!(
                    "invalid status {other:?}: expected \"valid\", \"warning\", or a single character"
                ))),
            }
        }
    }
}

fn parse_single_char(token: &str, field: &str) -> Result<char, JsValue> {
    let mut chars = token.chars();
    match (chars.next(), chars.next()) {
        (Some(ch), None) => Ok(ch),
        _ => Err(type_error(&format!("{field} must be a single character"))),
    }
}

fn parse_talker_strict(raw: Option<&str>, default_code: &str) -> Result<NmeaTalker, JsValue> {
    let token = raw.unwrap_or(default_code);
    if token.len() != 2 || !token.is_ascii() {
        return Err(nmea_error(NmeaError::InvalidInput {
            field: "talker",
            reason: "talker must be a 2-character ASCII code",
        }));
    }
    Ok(NmeaTalker::parse(token))
}

#[derive(Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum ChecksumStateJs {
    Valid {
        value: u8,
        is_present: bool,
        checksum_byte: u8,
    },
    Missing {
        computed: u8,
        is_present: bool,
        checksum_byte: u8,
    },
}

fn checksum_state_js(state: NmeaChecksumState) -> ChecksumStateJs {
    match state {
        NmeaChecksumState::Valid(value) => ChecksumStateJs::Valid {
            value,
            is_present: state.is_present(),
            checksum_byte: state.checksum_byte(),
        },
        NmeaChecksumState::Missing { computed } => ChecksumStateJs::Missing {
            computed,
            is_present: state.is_present(),
            checksum_byte: state.checksum_byte(),
        },
        _ => ChecksumStateJs::Missing {
            computed: state.checksum_byte(),
            is_present: state.is_present(),
            checksum_byte: state.checksum_byte(),
        },
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GnsJs {
    time: Option<NmeaTimeJs>,
    latitude: Option<CoordinateJs>,
    longitude: Option<CoordinateJs>,
    mode_indicator: Vec<String>,
    mode_indicator_chars: String,
    satellites_used: Option<u8>,
    hdop: Option<f64>,
    altitude_msl_m: Option<f64>,
    geoid_separation_m: Option<f64>,
    differential_age_s: Option<f64>,
    differential_station_id: Option<u16>,
    navigational_status: Option<char>,
}

fn gns_js(gns: &Gns) -> GnsJs {
    let mode_indicator: Vec<String> = gns
        .mode_indicator
        .iter()
        .copied()
        .map(gns_mode_label)
        .collect();
    let mode_indicator_chars: String = gns
        .mode_indicator
        .iter()
        .copied()
        .map(GnsMode::as_char)
        .collect();
    GnsJs {
        time: gns.time.map(NmeaTimeJs::from),
        latitude: coordinate_js(gns.latitude),
        longitude: coordinate_js(gns.longitude),
        mode_indicator,
        mode_indicator_chars,
        satellites_used: gns.satellites_used,
        hdop: gns.hdop,
        altitude_msl_m: gns.altitude_msl_m,
        geoid_separation_m: gns.geoid_separation_m,
        differential_age_s: gns.differential_age_s,
        differential_station_id: gns.differential_station_id,
        navigational_status: gns.navigational_status,
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct HdtJs {
    heading_true_deg: Option<f64>,
}

fn hdt_js(hdt: &Hdt) -> HdtJs {
    HdtJs {
        heading_true_deg: hdt.heading_true_deg,
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ThsJs {
    heading_true_deg: Option<f64>,
    mode: Option<String>,
    mode_char: Option<char>,
}

fn ths_js(ths: &Ths) -> ThsJs {
    ThsJs {
        heading_true_deg: ths.heading_true_deg,
        mode: ths.mode.map(ths_mode_label),
        mode_char: ths.mode.map(ThsMode::as_char),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RotJs {
    rate_of_turn_deg_min: Option<f64>,
    status: Option<String>,
}

fn rot_js(rot: &Rot) -> RotJs {
    RotJs {
        rate_of_turn_deg_min: rot.rate_of_turn_deg_min,
        status: rot.status.map(rmc_status_label),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ProprietarySentenceJs {
    talker: String,
    manufacturer_id: Option<String>,
    sentence_code: String,
    fields: Vec<String>,
    checksum: ChecksumStateJs,
}

fn proprietary_js(p: &ProprietarySentence) -> ProprietarySentenceJs {
    ProprietarySentenceJs {
        talker: p.talker.clone(),
        manufacturer_id: p.manufacturer_id().map(str::to_owned),
        sentence_code: p.sentence_code().to_owned(),
        fields: p.fields.clone(),
        checksum: checksum_state_js(p.checksum),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
#[serde(tag = "kind", content = "body")]
enum NmeaMessageBodyJs {
    Gga(GgaJs),
    Rmc(RmcJs),
    Gsa(GsaJs),
    Gsv(GsvJs),
    Gst(GstJs),
    Vtg(VtgJs),
    Gll(GllJs),
    Zda(ZdaJs),
    Gns(GnsJs),
    Hdt(HdtJs),
    Ths(ThsJs),
    Rot(RotJs),
    Proprietary(ProprietarySentenceJs),
}

fn message_body_js(body: &NmeaMessageBody) -> NmeaMessageBodyJs {
    match body {
        NmeaMessageBody::Gga(v) => NmeaMessageBodyJs::Gga(gga_js(v)),
        NmeaMessageBody::Rmc(v) => NmeaMessageBodyJs::Rmc(rmc_js(v)),
        NmeaMessageBody::Gsa(v) => NmeaMessageBodyJs::Gsa(gsa_js(v)),
        NmeaMessageBody::Gsv(v) => NmeaMessageBodyJs::Gsv(gsv_js(v)),
        NmeaMessageBody::Gst(v) => NmeaMessageBodyJs::Gst(gst_js(v)),
        NmeaMessageBody::Vtg(v) => NmeaMessageBodyJs::Vtg(vtg_js(v)),
        NmeaMessageBody::Gll(v) => NmeaMessageBodyJs::Gll(gll_js(v)),
        NmeaMessageBody::Zda(v) => NmeaMessageBodyJs::Zda(zda_js(v)),
        NmeaMessageBody::Gns(v) => NmeaMessageBodyJs::Gns(gns_js(v)),
        NmeaMessageBody::Hdt(v) => NmeaMessageBodyJs::Hdt(hdt_js(v)),
        NmeaMessageBody::Ths(v) => NmeaMessageBodyJs::Ths(ths_js(v)),
        NmeaMessageBody::Rot(v) => NmeaMessageBodyJs::Rot(rot_js(v)),
        NmeaMessageBody::Proprietary(v) => NmeaMessageBodyJs::Proprietary(proprietary_js(v)),
        _ => unreachable!("unsupported NmeaMessageBody variant"),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct NmeaMessageJs {
    talker: Option<String>,
    checksum: ChecksumStateJs,
    body: NmeaMessageBodyJs,
}

fn message_js(msg: &NmeaMessage) -> NmeaMessageJs {
    NmeaMessageJs {
        talker: msg.talker.map(talker_code),
        checksum: checksum_state_js(msg.checksum),
        body: message_body_js(&msg.body),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ParsedMessageJs {
    message: NmeaMessageJs,
    diagnostics: DiagnosticsJs,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct NmeaParseOptionsInput {
    allow_proprietary: Option<bool>,
    require_checksum: Option<bool>,
}

fn parse_nmea_options(value: JsValue) -> Result<CoreNmeaParseOptions, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(CoreNmeaParseOptions::default());
    }
    if !value.is_object() {
        return Err(type_error("options must be an NmeaParseOptions object"));
    }
    reject_unknown_keys(
        &value,
        "NmeaParseOptions",
        &["allowProprietary", "requireChecksum"],
    )?;
    let input: NmeaParseOptionsInput = crate::decode::part_from_value(value)
        .map_err(|e| type_error(&format!("invalid NmeaParseOptions: {e}")))?;
    let mut opts = CoreNmeaParseOptions::default();
    if let Some(allow) = input.allow_proprietary {
        opts = opts.with_proprietary(allow);
    }
    if let Some(require) = input.require_checksum {
        opts = opts.with_require_checksum(require);
    }
    Ok(opts)
}

/// Parsed extended NMEA 0183 message log (including `GNS`, `HDT`, `THS`,
/// `ROT`, and proprietary `$P` passthrough sentences).
#[wasm_bindgen]
pub struct NmeaMessageParseResult {
    log: NmeaMessageLog,
    diagnostics: Diagnostics,
}

#[wasm_bindgen]
impl NmeaMessageParseResult {
    #[wasm_bindgen(getter, js_name = messageCount)]
    pub fn message_count(&self) -> usize {
        self.log.messages.len()
    }

    #[wasm_bindgen(getter, unchecked_return_type = "NmeaMessage[]")]
    pub fn messages(&self) -> Result<JsValue, JsValue> {
        let messages: Vec<NmeaMessageJs> = self.log.messages.iter().map(message_js).collect();
        to_plain_js(&messages, "NMEA messages")
    }

    #[wasm_bindgen(getter, unchecked_return_type = "NmeaDiagnostics")]
    pub fn diagnostics(&self) -> Result<JsValue, JsValue> {
        to_plain_js(&diagnostics_js(&self.diagnostics), "NMEA diagnostics")
    }
}

/// Parse one NMEA 0183 sentence into an extended [`NmeaMessage`] (supporting
/// `GNS`, `HDT`, `THS`, `ROT`, the 8 core types, and proprietary `$P`
/// passthrough). Throws a typed `NmeaError` on framing, checksum, or field
/// failure.
#[wasm_bindgen(
    js_name = parseNmeaMessage,
    unchecked_return_type = "ParsedNmeaMessage"
)]
pub fn parse_nmea_message(
    line: &str,
    #[wasm_bindgen(unchecked_optional_param_type = "NmeaParseOptions | null")] options: JsValue,
) -> Result<JsValue, JsValue> {
    let opts = parse_nmea_options(options)?;
    let parsed = core_parse_message_with_options(line, opts).map_err(nmea_error)?;
    to_plain_js(
        &ParsedMessageJs {
            message: message_js(&parsed.value),
            diagnostics: diagnostics_js(&parsed.diagnostics),
        },
        "NMEA message",
    )
}

/// Parse an LF-delimited byte stream into extended NMEA 0183 messages.
#[wasm_bindgen(js_name = parseNmeaMessages)]
pub fn parse_nmea_messages(
    bytes: &[u8],
    #[wasm_bindgen(unchecked_optional_param_type = "NmeaParseOptions | null")] options: JsValue,
) -> Result<NmeaMessageParseResult, JsValue> {
    let opts = parse_nmea_options(options)?;
    let parsed = core_parse_messages_with_options(bytes, opts);
    Ok(NmeaMessageParseResult {
        log: parsed.value,
        diagnostics: parsed.diagnostics,
    })
}

/// Parse UTF-8 NMEA 0183 text into extended NMEA 0183 messages.
#[wasm_bindgen(js_name = parseNmeaMessagesStr)]
pub fn parse_nmea_messages_str(
    text: &str,
    #[wasm_bindgen(unchecked_optional_param_type = "NmeaParseOptions | null")] options: JsValue,
) -> Result<NmeaMessageParseResult, JsValue> {
    parse_nmea_messages(text.as_bytes(), options)
}

#[derive(Deserialize)]
#[serde(untagged)]
enum GnsModeListInput {
    Chars(String),
    Tokens(Vec<String>),
}

fn parse_gns_modes(input: GnsModeListInput) -> Result<Vec<GnsMode>, JsValue> {
    match input {
        GnsModeListInput::Chars(s) => Ok(s.chars().map(GnsMode::from_char).collect()),
        GnsModeListInput::Tokens(tokens) => {
            tokens.iter().map(|t| parse_gns_mode_token(t)).collect()
        }
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum GnssSystemLikeInput {
    Enum(f64),
    Label(String),
}

fn parse_gnss_system_for_nmea(value: JsValue) -> Result<GnssSystem, JsValue> {
    let parsed: GnssSystemLikeInput = crate::decode::from_value(value)
        .map_err(|e| type_error(&format!("invalid system: {e}")))?;
    match parsed {
        GnssSystemLikeInput::Enum(num) => match index_arg(num, "system")? {
            0 => Ok(GnssSystem::Gps),
            1 => Ok(GnssSystem::Glonass),
            2 => Ok(GnssSystem::Galileo),
            3 => Ok(GnssSystem::BeiDou),
            4 => Ok(GnssSystem::Qzss),
            5 => Ok(GnssSystem::Navic),
            6 => Ok(GnssSystem::Sbas),
            _ => Err(range_error("system must be a GnssSystem value")),
        },
        GnssSystemLikeInput::Label(label) => parse_gnss_system(&label),
    }
}

/// Look up the GNS mode indicator for a GNSS constellation following NMEA 0183
/// v4.11 index order (`0=GPS, 1=GLONASS, 2=Galileo, 3=BeiDou, 4=QZSS, 5=NavIC`).
#[wasm_bindgen(js_name = nmeaGnsModeForSystem)]
pub fn nmea_gns_mode_for_system(
    #[wasm_bindgen(unchecked_param_type = "string | string[]")] mode_indicator: JsValue,
    #[wasm_bindgen(unchecked_param_type = "GnssSystem | string")] system: JsValue,
) -> Result<Option<String>, JsValue> {
    let list: GnsModeListInput = crate::decode::from_value(mode_indicator)
        .map_err(|e| type_error(&format!("invalid modeIndicator: {e}")))?;
    let system = parse_gnss_system_for_nmea(system)?;
    let mut gns = Gns::new();
    gns.mode_indicator = parse_gns_modes(list)?;
    Ok(gns.mode_for_system(system).map(gns_mode_label))
}

enum NmeaTimeInput {
    Text(String),
    Fields(NmeaTimeFieldsInput),
}

crate::decode::decode_by_type!(NmeaTimeInput, "a string or an object", is_text => Text, is_object => Fields);

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NmeaTimeFieldsInput {
    hour: f64,
    minute: f64,
    second: f64,
    #[serde(default)]
    nanos: Option<f64>,
    #[serde(default)]
    decimals: Option<f64>,
}

const NMEA_TIME_FIELD_KEYS: &[&str] = &["hour", "minute", "second", "nanos", "decimals"];

fn validate_optional_time_object(request: &JsValue) -> Result<(), JsValue> {
    let time_val = js_sys::Reflect::get(request, &JsValue::from_str("time"))?;
    if time_val.is_undefined() || time_val.is_null() || time_val.as_string().is_some() {
        return Ok(());
    }
    reject_unknown_keys(&time_val, "NmeaTimeInput", NMEA_TIME_FIELD_KEYS)
}

fn parse_optional_time(
    time: Option<NmeaTimeInput>,
    time_seconds_of_day: Option<f64>,
) -> Result<Option<NmeaTime>, JsValue> {
    match (time, time_seconds_of_day) {
        (Some(_), Some(_)) => Err(type_error(
            "supply either time or timeSecondsOfDay, not both",
        )),
        (None, None) => Ok(None),
        (None, Some(s)) => NmeaTime::from_seconds_of_day_floor_centis(s)
            .map(Some)
            .map_err(nmea_error),
        (Some(NmeaTimeInput::Text(text)), None) => NmeaTime::parse(&text)
            .map(Some)
            .map_err(|err| nmea_error(NmeaError::MalformedField(err))),
        (Some(NmeaTimeInput::Fields(f)), None) => Ok(Some(NmeaTime {
            hour: u8_arg(f.hour, "time.hour")?,
            minute: u8_arg(f.minute, "time.minute")?,
            second: u8_arg(f.second, "time.second")?,
            nanos: f
                .nanos
                .map(|v| u32_arg(v, "time.nanos"))
                .transpose()?
                .unwrap_or(0),
            decimals: f
                .decimals
                .map(|v| u8_arg(v, "time.decimals"))
                .transpose()?
                .unwrap_or(0),
        })),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GnsWriteInput {
    #[serde(default)]
    talker: Option<String>,
    #[serde(default)]
    time: Option<NmeaTimeInput>,
    #[serde(default)]
    time_seconds_of_day: Option<f64>,
    #[serde(default)]
    lat_deg: Option<f64>,
    #[serde(default)]
    lon_deg: Option<f64>,
    #[serde(default)]
    coordinate_decimals: Option<f64>,
    #[serde(default)]
    mode_indicator: Option<GnsModeListInput>,
    #[serde(default)]
    satellites_used: Option<f64>,
    #[serde(default)]
    hdop: Option<f64>,
    #[serde(default)]
    altitude_msl_m: Option<f64>,
    #[serde(default)]
    geoid_separation_m: Option<f64>,
    #[serde(default)]
    differential_age_s: Option<f64>,
    #[serde(default)]
    differential_station_id: Option<f64>,
    #[serde(default)]
    navigational_status: Option<String>,
}

const GNS_WRITE_KEYS: &[&str] = &[
    "talker",
    "time",
    "timeSecondsOfDay",
    "latDeg",
    "lonDeg",
    "coordinateDecimals",
    "modeIndicator",
    "satellitesUsed",
    "hdop",
    "altitudeMslM",
    "geoidSeparationM",
    "differentialAgeS",
    "differentialStationId",
    "navigationalStatus",
];

/// Serialize a multi-constellation `GNS` sentence (`$<talker>GNS,...*HH\r\n`).
#[wasm_bindgen(js_name = nmeaWriteGns)]
pub fn nmea_write_gns(
    #[wasm_bindgen(unchecked_param_type = "NmeaGnsWriteRequest")] request: JsValue,
) -> Result<String, JsValue> {
    if !request.is_object() || request.is_null() {
        return Err(type_error("GNS request must be an object"));
    }
    reject_unknown_keys(&request, "NmeaGnsWriteRequest", GNS_WRITE_KEYS)?;
    validate_optional_time_object(&request)?;
    let input: GnsWriteInput = crate::decode::part_from_value(request)
        .map_err(|e| type_error(&format!("invalid GNS request: {e}")))?;
    let talker = parse_talker_strict(input.talker.as_deref(), "GN")?;
    let decimals = input
        .coordinate_decimals
        .map(|v| u8_arg(v, "coordinateDecimals"))
        .transpose()?
        .unwrap_or(4);
    let mut gns = Gns::new();
    gns.time = parse_optional_time(input.time, input.time_seconds_of_day)?;
    gns.latitude = input
        .lat_deg
        .map(|d| NmeaCoordinate::from_degrees(d, true, decimals))
        .transpose()
        .map_err(nmea_error)?;
    gns.longitude = input
        .lon_deg
        .map(|d| NmeaCoordinate::from_degrees(d, false, decimals))
        .transpose()
        .map_err(nmea_error)?;
    if let Some(modes) = input.mode_indicator {
        gns.mode_indicator = parse_gns_modes(modes)?;
    }
    gns.satellites_used = input
        .satellites_used
        .map(|v| u8_arg(v, "satellitesUsed"))
        .transpose()?;
    gns.hdop = input.hdop;
    gns.altitude_msl_m = input.altitude_msl_m;
    gns.geoid_separation_m = input.geoid_separation_m;
    gns.differential_age_s = input.differential_age_s;
    gns.differential_station_id = input
        .differential_station_id
        .map(|v| u16_arg(v, "differentialStationId"))
        .transpose()?;
    gns.navigational_status = input
        .navigational_status
        .as_deref()
        .map(|s| parse_single_char(s, "navigationalStatus"))
        .transpose()?;
    core_write_gns(talker, &gns).map_err(nmea_error)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HdtWriteInput {
    #[serde(default)]
    talker: Option<String>,
    #[serde(default)]
    heading_true_deg: Option<f64>,
}

/// Serialize a true-heading `HDT` sentence (`$<talker>HDT,<heading>,T*HH\r\n`).
#[wasm_bindgen(js_name = nmeaWriteHdt)]
pub fn nmea_write_hdt(
    #[wasm_bindgen(unchecked_param_type = "NmeaHdtWriteRequest")] request: JsValue,
) -> Result<String, JsValue> {
    if !request.is_object() || request.is_null() {
        return Err(type_error("HDT request must be an object"));
    }
    reject_unknown_keys(
        &request,
        "NmeaHdtWriteRequest",
        &["talker", "headingTrueDeg"],
    )?;
    let input: HdtWriteInput = crate::decode::part_from_value(request)
        .map_err(|e| type_error(&format!("invalid HDT request: {e}")))?;
    let talker = parse_talker_strict(input.talker.as_deref(), "GP")?;
    let hdt = Hdt::new(input.heading_true_deg).map_err(nmea_error)?;
    core_write_hdt(talker, &hdt).map_err(nmea_error)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ThsWriteInput {
    #[serde(default)]
    talker: Option<String>,
    #[serde(default)]
    heading_true_deg: Option<f64>,
    #[serde(default)]
    mode: Option<String>,
}

/// Serialize a true-heading-and-status `THS` sentence (`$<talker>THS,<heading>,<mode>*HH\r\n`).
#[wasm_bindgen(js_name = nmeaWriteThs)]
pub fn nmea_write_ths(
    #[wasm_bindgen(unchecked_param_type = "NmeaThsWriteRequest")] request: JsValue,
) -> Result<String, JsValue> {
    if !request.is_object() || request.is_null() {
        return Err(type_error("THS request must be an object"));
    }
    reject_unknown_keys(
        &request,
        "NmeaThsWriteRequest",
        &["talker", "headingTrueDeg", "mode"],
    )?;
    let input: ThsWriteInput = crate::decode::part_from_value(request)
        .map_err(|e| type_error(&format!("invalid THS request: {e}")))?;
    let talker = parse_talker_strict(input.talker.as_deref(), "GN")?;
    let mode = input
        .mode
        .as_deref()
        .map(parse_ths_mode_token)
        .transpose()?;
    let ths = Ths::new(input.heading_true_deg, mode).map_err(nmea_error)?;
    core_write_ths(talker, &ths).map_err(nmea_error)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RotWriteInput {
    #[serde(default)]
    talker: Option<String>,
    #[serde(default)]
    rate_of_turn_deg_min: Option<f64>,
    #[serde(default)]
    status: Option<String>,
}

/// Serialize a rate-of-turn `ROT` sentence (`$<talker>ROT,<rate>,<status>*HH\r\n`).
#[wasm_bindgen(js_name = nmeaWriteRot)]
pub fn nmea_write_rot(
    #[wasm_bindgen(unchecked_param_type = "NmeaRotWriteRequest")] request: JsValue,
) -> Result<String, JsValue> {
    if !request.is_object() || request.is_null() {
        return Err(type_error("ROT request must be an object"));
    }
    reject_unknown_keys(
        &request,
        "NmeaRotWriteRequest",
        &["talker", "rateOfTurnDegMin", "status"],
    )?;
    let input: RotWriteInput = crate::decode::part_from_value(request)
        .map_err(|e| type_error(&format!("invalid ROT request: {e}")))?;
    let talker = parse_talker_strict(input.talker.as_deref(), "GP")?;
    let status = input
        .status
        .as_deref()
        .map(parse_rmc_status_token)
        .transpose()?;
    let rot = Rot::new(input.rate_of_turn_deg_min, status).map_err(nmea_error)?;
    core_write_rot(talker, &rot).map_err(nmea_error)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct VtgWriteInput {
    #[serde(default)]
    talker: Option<String>,
    #[serde(default)]
    course_true_deg: Option<f64>,
    #[serde(default)]
    course_magnetic_deg: Option<f64>,
    #[serde(default)]
    speed_kn: Option<f64>,
    #[serde(default)]
    speed_kmh: Option<f64>,
    #[serde(default)]
    faa_mode: Option<String>,
}

/// Serialize a course-and-speed `VTG` sentence.
#[wasm_bindgen(js_name = nmeaWriteVtg)]
pub fn nmea_write_vtg(
    #[wasm_bindgen(unchecked_param_type = "NmeaVtgWriteRequest")] request: JsValue,
) -> Result<String, JsValue> {
    if !request.is_object() || request.is_null() {
        return Err(type_error("VTG request must be an object"));
    }
    reject_unknown_keys(
        &request,
        "NmeaVtgWriteRequest",
        &[
            "talker",
            "courseTrueDeg",
            "courseMagneticDeg",
            "speedKn",
            "speedKmh",
            "faaMode",
        ],
    )?;
    let input: VtgWriteInput = crate::decode::part_from_value(request)
        .map_err(|e| type_error(&format!("invalid VTG request: {e}")))?;
    let talker = parse_talker_strict(input.talker.as_deref(), "GP")?;
    let faa_mode = input
        .faa_mode
        .as_deref()
        .map(|s| parse_single_char(s, "faaMode"))
        .transpose()?;
    let vtg = Vtg {
        course_true_deg: input.course_true_deg,
        course_magnetic_deg: input.course_magnetic_deg,
        speed_kn: input.speed_kn,
        speed_kmh: input.speed_kmh,
        faa_mode,
    };
    core_write_vtg(talker, &vtg).map_err(nmea_error)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GstWriteInput {
    #[serde(default)]
    talker: Option<String>,
    #[serde(default)]
    time: Option<NmeaTimeInput>,
    #[serde(default)]
    time_seconds_of_day: Option<f64>,
    #[serde(default)]
    rms_range_residual_m: Option<f64>,
    #[serde(default)]
    semi_major_error_m: Option<f64>,
    #[serde(default)]
    semi_minor_error_m: Option<f64>,
    #[serde(default)]
    orientation_deg: Option<f64>,
    #[serde(default)]
    latitude_sigma_m: Option<f64>,
    #[serde(default)]
    longitude_sigma_m: Option<f64>,
    #[serde(default)]
    altitude_sigma_m: Option<f64>,
}

const GST_WRITE_KEYS: &[&str] = &[
    "talker",
    "time",
    "timeSecondsOfDay",
    "rmsRangeResidualM",
    "semiMajorErrorM",
    "semiMinorErrorM",
    "orientationDeg",
    "latitudeSigmaM",
    "longitudeSigmaM",
    "altitudeSigmaM",
];

/// Serialize a pseudorange-error-statistics `GST` sentence.
#[wasm_bindgen(js_name = nmeaWriteGst)]
pub fn nmea_write_gst(
    #[wasm_bindgen(unchecked_param_type = "NmeaGstWriteRequest")] request: JsValue,
) -> Result<String, JsValue> {
    if !request.is_object() || request.is_null() {
        return Err(type_error("GST request must be an object"));
    }
    reject_unknown_keys(&request, "NmeaGstWriteRequest", GST_WRITE_KEYS)?;
    validate_optional_time_object(&request)?;
    let input: GstWriteInput = crate::decode::part_from_value(request)
        .map_err(|e| type_error(&format!("invalid GST request: {e}")))?;
    let talker = parse_talker_strict(input.talker.as_deref(), "GN")?;
    let gst = Gst {
        time: parse_optional_time(input.time, input.time_seconds_of_day)?,
        rms_range_residual_m: input.rms_range_residual_m,
        semi_major_error_m: input.semi_major_error_m,
        semi_minor_error_m: input.semi_minor_error_m,
        orientation_deg: input.orientation_deg,
        latitude_sigma_m: input.latitude_sigma_m,
        longitude_sigma_m: input.longitude_sigma_m,
        altitude_sigma_m: input.altitude_sigma_m,
    };
    core_write_gst(talker, &gst).map_err(nmea_error)
}

enum ChecksumWriteInput {
    Flag(bool),
    Tagged(ChecksumTaggedInput),
}

crate::decode::decode_by_type!(ChecksumWriteInput, "a boolean or an object", is_flag => Flag, is_object => Tagged);

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChecksumTaggedInput {
    kind: String,
    #[serde(default)]
    value: Option<f64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProprietaryWriteInput {
    talker: String,
    #[serde(default)]
    fields: Option<Vec<String>>,
    #[serde(default)]
    checksum: Option<ChecksumWriteInput>,
}

/// Serialize a proprietary `$P...` sentence, either with a verified `*HH`
/// checksum or checksumless when `checksum` is `false` / `{ kind: "missing" }`.
#[wasm_bindgen(js_name = nmeaWriteProprietary)]
pub fn nmea_write_proprietary(
    #[wasm_bindgen(unchecked_param_type = "NmeaProprietaryWriteRequest")] request: JsValue,
) -> Result<String, JsValue> {
    if !request.is_object() || request.is_null() {
        return Err(type_error("proprietary sentence request must be an object"));
    }
    reject_unknown_keys(
        &request,
        "NmeaProprietaryWriteRequest",
        &["talker", "fields", "checksum"],
    )?;
    let checksum_val = js_sys::Reflect::get(&request, &JsValue::from_str("checksum"))?;
    if !checksum_val.is_undefined() && !checksum_val.is_null() && checksum_val.as_bool().is_none() {
        if !checksum_val.is_object() || js_sys::Array::is_array(&checksum_val) {
            return Err(type_error(
                "checksum must be a boolean or { kind: \"valid\" | \"missing\" } object",
            ));
        }
        let kind = js_sys::Reflect::get(&checksum_val, &JsValue::from_str("kind"))?
            .as_string()
            .ok_or_else(|| type_error("checksum.kind must be \"valid\" or \"missing\""))?;
        match kind.as_str() {
            "valid" => reject_unknown_keys(&checksum_val, "NmeaChecksumInput", &["kind", "value"])?,
            "missing" => reject_unknown_keys(&checksum_val, "NmeaChecksumInput", &["kind"])?,
            other => {
                return Err(type_error(&format!(
                    "invalid checksum kind {other:?}: expected \"valid\" or \"missing\""
                )));
            }
        }
    }
    let input: ProprietaryWriteInput = crate::decode::part_from_value(request)
        .map_err(|e| type_error(&format!("invalid proprietary sentence request: {e}")))?;
    let fields = input.fields.unwrap_or_default();
    let sentence = match input.checksum {
        None | Some(ChecksumWriteInput::Flag(true)) => {
            ProprietarySentence::new(input.talker, fields).map_err(nmea_error)?
        }
        Some(ChecksumWriteInput::Flag(false)) => {
            ProprietarySentence::without_checksum(input.talker, fields).map_err(nmea_error)?
        }
        Some(ChecksumWriteInput::Tagged(tagged)) => match tagged.kind.as_str() {
            "missing" => {
                ProprietarySentence::without_checksum(input.talker, fields).map_err(nmea_error)?
            }
            "valid" => {
                let mut s = ProprietarySentence::new(input.talker, fields).map_err(nmea_error)?;
                if let Some(stated) = tagged.value {
                    s.checksum = NmeaChecksumState::Valid(u8_arg(stated, "checksum.value")?);
                }
                s
            }
            other => {
                return Err(type_error(&format!(
                    "invalid checksum kind {other:?}: expected \"valid\" or \"missing\""
                )));
            }
        },
    };
    core_write_proprietary(&sentence).map_err(nmea_error)
}

#[wasm_bindgen(typescript_custom_section)]
const NMEA_EXTENDED_TYPESCRIPT: &str = r#"
export interface NmeaParseOptions {
  allowProprietary?: boolean | null;
  requireChecksum?: boolean | null;
}

export type NmeaChecksumState =
  | { kind: "valid"; value: number; isPresent: true; checksumByte: number }
  | { kind: "missing"; computed: number; isPresent: false; checksumByte: number };

export interface NmeaTimeObject {
  hour: number;
  minute: number;
  second: number;
  nanos: number;
  decimals: number;
}

export type NmeaTimeInput =
  | string
  | { hour: number; minute: number; second: number; nanos?: number | null; decimals?: number | null };

export interface NmeaCoordinateObject {
  degrees: number;
  radians: number;
}

export interface NmeaGns {
  time: NmeaTimeObject | null;
  latitude: NmeaCoordinateObject | null;
  longitude: NmeaCoordinateObject | null;
  modeIndicator: string[];
  modeIndicatorChars: string;
  satellitesUsed: number | null;
  hdop: number | null;
  altitudeMslM: number | null;
  geoidSeparationM: number | null;
  differentialAgeS: number | null;
  differentialStationId: number | null;
  navigationalStatus: string | null;
}

export interface NmeaHdt {
  headingTrueDeg: number | null;
}

export interface NmeaThs {
  headingTrueDeg: number | null;
  mode: string | null;
  modeChar: string | null;
}

export interface NmeaRot {
  rateOfTurnDegMin: number | null;
  status: string | null;
}

export interface NmeaProprietarySentence {
  talker: string;
  manufacturerId: string | null;
  sentenceCode: string;
  fields: string[];
  checksum: NmeaChecksumState;
}

export type NmeaMessageBody =
  | { kind: "gga"; body: NmeaGga }
  | { kind: "rmc"; body: NmeaRmc }
  | { kind: "gsa"; body: NmeaGsa }
  | { kind: "gsv"; body: NmeaGsv }
  | { kind: "gst"; body: NmeaGst }
  | { kind: "vtg"; body: NmeaVtg }
  | { kind: "gll"; body: NmeaGll }
  | { kind: "zda"; body: NmeaZda }
  | { kind: "gns"; body: NmeaGns }
  | { kind: "hdt"; body: NmeaHdt }
  | { kind: "ths"; body: NmeaThs }
  | { kind: "rot"; body: NmeaRot }
  | { kind: "proprietary"; body: NmeaProprietarySentence };

export interface NmeaMessage {
  talker: string | null;
  checksum: NmeaChecksumState;
  body: NmeaMessageBody;
}

export interface ParsedNmeaMessage {
  message: NmeaMessage;
  diagnostics: NmeaDiagnostics;
}

export interface NmeaGnsWriteRequest {
  talker?: string | null;
  time?: NmeaTimeInput | null;
  timeSecondsOfDay?: number | null;
  latDeg?: number | null;
  lonDeg?: number | null;
  coordinateDecimals?: number | null;
  modeIndicator?: string | string[] | null;
  satellitesUsed?: number | null;
  hdop?: number | null;
  altitudeMslM?: number | null;
  geoidSeparationM?: number | null;
  differentialAgeS?: number | null;
  differentialStationId?: number | null;
  navigationalStatus?: string | null;
}

export interface NmeaHdtWriteRequest {
  talker?: string | null;
  headingTrueDeg?: number | null;
}

export interface NmeaThsWriteRequest {
  talker?: string | null;
  headingTrueDeg?: number | null;
  mode?: string | null;
}

export interface NmeaRotWriteRequest {
  talker?: string | null;
  rateOfTurnDegMin?: number | null;
  status?: string | null;
}

export interface NmeaVtgWriteRequest {
  talker?: string | null;
  courseTrueDeg?: number | null;
  courseMagneticDeg?: number | null;
  speedKn?: number | null;
  speedKmh?: number | null;
  faaMode?: string | null;
}

export interface NmeaGstWriteRequest {
  talker?: string | null;
  time?: NmeaTimeInput | null;
  timeSecondsOfDay?: number | null;
  rmsRangeResidualM?: number | null;
  semiMajorErrorM?: number | null;
  semiMinorErrorM?: number | null;
  orientationDeg?: number | null;
  latitudeSigmaM?: number | null;
  longitudeSigmaM?: number | null;
  altitudeSigmaM?: number | null;
}

export interface NmeaProprietaryWriteRequest {
  talker: string;
  fields?: string[] | null;
  checksum?: boolean | { kind: "valid"; value?: number | null } | { kind: "missing" } | null;
}

export type NmeaErrorDetail =
  | { kind: "notFramed"; reason: string }
  | { kind: "checksumMismatch"; computed: number; stated: number }
  | { kind: "unsupportedType"; address: string }
  | { kind: "proprietary"; address: string }
  | { kind: "malformedField"; cause: NmeaFieldError }
  | { kind: "invalidInput"; field: string; reason: string };
"#;
