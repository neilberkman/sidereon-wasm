//! The header, the blocks and the ionosphere frames of a whole navigation file, and
//! files that are built or edited.

use serde::{Deserialize, Serialize};
use sidereon_core::ephemeris::KlobucharAlphaBeta;
use sidereon_core::rinex::nav::{
    encode_nav_file, EarthOrientation, GalileoNequickCoeffs, HeaderIonoRow, IonosphereFrame,
    IonosphereModel, NavEntry, NavEntryKind, NavEpoch, NavFile, NavHeader, NavItem, NavVersion,
    NavicNequick, NavicNequickRegion, SystemTimeOffset, TimeSystemCorrection, UndecodedReason,
};
use sidereon_core::rinex::observations::{ObsLeapSeconds, PgmRunByDate};
use sidereon_core::{GnssSatelliteId, GnssSystem};
use wasm_bindgen::prelude::*;

use crate::ephemeris_source::parse_satellite;
use crate::error::{engine_error, range_error, to_plain_js, type_error};
use crate::gnss::parse_gnss_system;
use crate::rinex_nav::{BroadcastRecordJs, GlonassRecordJs, RinexNavFile, SbasRecordJs};

#[wasm_bindgen(typescript_custom_section)]
const TYPES: &str = r#"
/** One `IONOSPHERIC CORR` record of a navigation header. */
export interface RinexNavIonoRow {
  /** `"GPSA"`, `"GPSB"`, `"GAL"`, `"QZSA"`, `"QZSB"`, `"BDSA"`, `"BDSB"`, `"IRNA"` or `"IRNB"`. */
  label: string;
  /** `null` where the field is blank. */
  values: [number | null, number | null, number | null, number | null];
  /** The transmission time mark of RINEX 3.04. */
  timeMark?: string | null;
  /** The satellite of RINEX 3.04. */
  satellite?: string | null;
}

/** One `TIME SYSTEM CORR` record of a navigation header. */
export interface RinexNavTimeSystemCorrection {
  /** `"GPUT"`, `"GAUT"`, `"GAGP"` and so on. */
  code: string;
  a0S: number;
  a1SS?: number | null;
  /** Seconds of `referenceWeek`. */
  referenceTimeS?: number | null;
  referenceWeek?: number | null;
  source?: string | null;
  utcId?: string | null;
}

/** The `LEAP SECONDS` record of a RINEX header. */
export interface RinexNavLeapSeconds {
  current: number;
  deltaFuture?: number | null;
  week?: number | null;
  day?: number | null;
  /** `"GPS"`, `"BDS"` or `"BDT"` where the record names it. */
  timeSystem?: string | null;
}

/** The values of a navigation header that can be stated. */
export interface RinexNavHeaderValues {
  version: { major: number; minor: number };
  /** `"N"`, or `"G"` for GLONASS and `"H"` for SBAS in RINEX 2. */
  fileType: string;
  /** `"M"` for a file of several systems. */
  satelliteSystem: string | null;
  program: { program: string; runBy: string; date: string } | null;
  comments: string[];
  /** Every ionosphere record in order, also a repeated one. */
  ionoRows: RinexNavIonoRow[];
  timeSystemCorrections: RinexNavTimeSystemCorrection[];
  leapSeconds: RinexNavLeapSeconds | null;
  /** The records of every other label, and those whose values could not be read, as lines. */
  otherRecords: string[];
}

/**
 * Values of a navigation header to state. `null` removes `satelliteSystem`, `program` or
 * `leapSeconds`; for the others it is the same as leaving them out.
 */
export type RinexNavHeaderInput = {
  [Name in keyof RinexNavHeaderValues]?: RinexNavHeaderValues[Name] | null;
};

/** The header of a navigation file. */
export interface RinexNavHeader extends RinexNavHeaderValues {
  /** The lines as read, through `END OF HEADER`. Empty for a header that was built or changed. */
  text: string[];
}

/** One block of a navigation file. */
export interface RinexNavEntry {
  /** One-based number of its first line. 0 for a block that was added. */
  line: number;
  /** The part of the format it is. `"stray"` lines belong to no record or frame. */
  kind: "ephemeris" | "systemTimeOffset" | "earthOrientation" | "ionosphere" | "stray";
  /** The letter of the system. */
  system: string | null;
  /** `null` where the block names no satellite, or only its system. */
  satellite: string | null;
  /** The message of a RINEX 4 frame. */
  messageToken: string | null;
  /** What it was decoded into. A `"text"` block is held as its lines. */
  content: "record" | "glonass" | "sbas" | "systemTimeOffset" | "earthOrientation" | "ionosphere" | "text";
  /**
   * Why a `"text"` block was not decoded. `"notDecoded"` is a message of the format without a
   * plain record; `modernEphemerides` and `navicNequickFrames` read some of them.
   */
  undecodedReason: "notDecoded" | "malformed" | "stray" | null;
  /** What makes a `"malformed"` block unreadable. */
  message: string | null;
  /** Departures from the format that were read through. */
  departures: string[];
  /** Its lines as read, with the marker of a frame. Empty for a block that was added. */
  text: string[];
}

/** Who sent a RINEX 4 frame: a satellite, or a system where the frame names no satellite. */
export interface RinexNavFrameSender {
  satellite?: string | null;
  /** The letter of the system. Required without a satellite; with one it has to be its system. */
  system?: string | null;
}

/** A system time offset frame of RINEX 4, as it can be stated. */
export type RinexSystemTimeOffsetInput = RinexNavFrameSender &
  Omit<
    RinexSystemTimeOffset,
    "satellite" | "system" | "sbasId" | "utcId" | "knownTransmissionTimeSow" | "a1SS" | "a2SS2"
  > &
  Partial<Pick<RinexSystemTimeOffset, "sbasId" | "utcId" | "a1SS" | "a2SS2">>;

/** An Earth orientation frame of RINEX 4, as it can be stated. */
export type RinexEarthOrientationInput = RinexNavFrameSender &
  Omit<RinexEarthOrientation, "satellite" | "system" | "knownTransmissionTimeSow">;

/** An ionosphere frame of RINEX 4, as it can be stated. */
export interface RinexNavIonosphereFrameInput extends RinexNavFrameSender {
  /** `"LNAV"`, `"CNVX"`, `"D1D2"`, `"IFNV"` or `"L1NV"`. */
  messageToken: string;
  /** In the time scale of the system. */
  transmissionEpoch: RinexNavEpoch;
  /** The values of the frame in order, `null` for a blank one. */
  values: Array<number | null>;
  /**
   * The area of a QZSS set: 0 is wide, 1 is Japan. Up to RINEX 4.01 a frame without a code is
   * for the wide area. From 4.02 on only a `"CNVX"` frame has a code, and a frame without one,
   * such as every `"LNAV"` frame, states no area and is used by no solve.
   */
  regionCode?: number | null;
}

/** An ionosphere frame of a RINEX 4 navigation file. */
export interface RinexNavIonosphereFrame extends RinexNavIonosphereFrameInput {
  /** `null` where the frame states only the system. */
  satellite: string | null;
  system: string;
  /** `null` where the frame states none, as a QZSS frame of RINEX 4.02 without a subtype. */
  regionCode: number | null;
  transmissionGpstJ2000S: number;
  model: "klobuchar" | "nequickG" | "bdgim";
  /** Four values each, of a Klobuchar set. */
  klobuchar: { alpha: number[]; beta: number[] } | null;
  /** `ai0`, `ai1`, `ai2`. */
  galileoNequick: [number, number, number] | null;
  galileoDisturbanceFlags: number | null;
  /** The nine coefficients of the BeiDou global model. */
  beidouBdgim: number[] | null;
  /** Where the set of a NavIC L1 frame holds. */
  area: { longitudeDeg: [number, number]; latitudeDeg: [number, number] } | null;
  /** Of a NavIC L1 frame. */
  issueOfData: number | null;
}

/** One region of a NavIC NeQuick-N ionosphere frame. */
export interface RinexNavicNequickRegion {
  /** `a0`, `a1` and `a2` of the effective ionisation level over the modified dip latitude in degrees. */
  coefficients: [number, number, number];
  /** 0 warns of a large error of the coefficients. */
  disturbanceFlag: number | null;
  longitudeDeg: [number, number];
  modipDeg: [number, number];
}

/** A NavIC NeQuick-N ionosphere frame of a RINEX 4 navigation file. */
export interface RinexNavicNequickFrame {
  /** `null` where the frame states only the system. */
  satellite: string | null;
  transmissionEpoch: RinexNavEpoch;
  issueOfData: number | null;
  regions: [RinexNavicNequickRegion, RinexNavicNequickRegion, RinexNavicNequickRegion];
}
"#;

// --- header -----------------------------------------------------------------

#[derive(Serialize, Deserialize)]
struct VersionJs {
    major: u8,
    minor: u8,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProgramJs {
    program: String,
    run_by: String,
    date: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct IonoRowJs {
    label: String,
    values: [Option<f64>; 4],
    #[serde(default)]
    time_mark: Option<char>,
    #[serde(default)]
    satellite: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TimeSystemCorrectionJs {
    code: String,
    #[serde(rename = "a0S")]
    a0_s: f64,
    #[serde(rename = "a1SS", default)]
    a1_s_s: Option<f64>,
    #[serde(default)]
    reference_time_s: Option<f64>,
    #[serde(default)]
    reference_week: Option<f64>,
    #[serde(default)]
    source: Option<String>,
    #[serde(default)]
    utc_id: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LeapSecondsJs {
    current: i64,
    #[serde(default)]
    delta_future: Option<i64>,
    #[serde(default)]
    week: Option<i64>,
    #[serde(default)]
    day: Option<i64>,
    #[serde(default)]
    time_system: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct HeaderJs<'a> {
    version: VersionJs,
    file_type: char,
    satellite_system: Option<char>,
    program: Option<ProgramJs>,
    comments: &'a [String],
    iono_rows: Vec<IonoRowJs>,
    time_system_corrections: Vec<TimeSystemCorrectionJs>,
    leap_seconds: Option<LeapSecondsJs>,
    other_records: &'a [String],
    text: &'a [String],
}

pub(crate) fn header_to_js(header: &NavHeader) -> Result<JsValue, JsValue> {
    to_plain_js(
        &HeaderJs {
            version: VersionJs {
                major: header.version.major,
                minor: header.version.minor,
            },
            file_type: header.file_type,
            satellite_system: header.satellite_system,
            program: header.program.as_ref().map(|found| ProgramJs {
                program: found.program.clone(),
                run_by: found.run_by.clone(),
                date: found.date.clone(),
            }),
            comments: &header.comments,
            iono_rows: header
                .iono_rows
                .iter()
                .map(|row| IonoRowJs {
                    label: row.label.clone(),
                    values: row.values,
                    time_mark: row.time_mark,
                    satellite: row.satellite.clone(),
                })
                .collect(),
            time_system_corrections: header
                .time_system_corrections
                .iter()
                .map(|row| TimeSystemCorrectionJs {
                    code: row.code.clone(),
                    a0_s: row.a0_s,
                    a1_s_s: row.a1_s_s,
                    reference_time_s: row.reference_time_s,
                    reference_week: row.reference_week,
                    source: row.source.clone(),
                    utc_id: row.utc_id.clone(),
                })
                .collect(),
            leap_seconds: header.leap_seconds.as_ref().map(|leap| LeapSecondsJs {
                current: leap.current,
                delta_future: leap.delta_future,
                week: leap.week,
                day: leap.day,
                time_system: leap.time_system.clone(),
            }),
            other_records: &header.other_records,
            text: &header.text,
        },
        "RinexNavHeader",
    )
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct HeaderInput {
    version: Option<VersionJs>,
    file_type: Option<char>,
    satellite_system: Option<char>,
    program: Option<ProgramJs>,
    comments: Option<Vec<String>>,
    iono_rows: Option<Vec<IonoRowJs>>,
    time_system_corrections: Option<Vec<TimeSystemCorrectionJs>>,
    leap_seconds: Option<LeapSecondsJs>,
    other_records: Option<Vec<String>>,
    /// The lines of a header that was read. The values state it.
    #[serde(rename = "text")]
    _text: Option<crate::decode::ReadElsewhere>,
    /// The properties stated as `null`.
    #[serde(skip)]
    removed: Vec<&'static str>,
}

impl HeaderInput {
    fn from_js(value: JsValue) -> Result<Self, JsValue> {
        let mut removed = Vec::new();
        if value.is_object() {
            for name in ["satelliteSystem", "program", "leapSeconds"] {
                if js_sys::Reflect::get(&value, &JsValue::from_str(name))?.is_null() {
                    removed.push(name);
                }
            }
        }
        let values: Self = crate::decode::from_value(value)
            .map_err(|e| type_error(&format!("invalid navigation header: {e}")))?;
        Ok(Self { removed, ..values })
    }

    /// Set the stated values in `header`. The writer has to accept the header.
    fn apply(self, header: &NavHeader) -> Result<NavHeader, JsValue> {
        let mut out = NavHeader {
            text: Vec::new(),
            ..header.clone()
        };
        if let Some(version) = self.version {
            out.version = NavVersion::new(version.major, version.minor);
        }
        if let Some(file_type) = self.file_type {
            out.file_type = file_type;
        }
        for name in &self.removed {
            match *name {
                "satelliteSystem" => out.satellite_system = None,
                "program" => out.program = None,
                _ => out.leap_seconds = None,
            }
        }
        if let Some(system) = self.satellite_system {
            out.satellite_system = Some(system);
        }
        if let Some(given) = self.program {
            out.program = Some(PgmRunByDate {
                program: given.program.trim().to_string(),
                run_by: given.run_by.trim().to_string(),
                date: given.date.trim().to_string(),
            });
        }
        if let Some(comments) = self.comments {
            out.comments = comments
                .iter()
                .map(|text| text.trim_end().to_string())
                .collect();
        }
        if let Some(rows) = self.iono_rows {
            let rows = rows
                .into_iter()
                .map(|row| HeaderIonoRow {
                    label: row.label,
                    values: row.values,
                    time_mark: row.time_mark,
                    satellite: row.satellite,
                })
                .collect();
            out.set_iono_rows(rows).map_err(engine_error)?;
        }
        if let Some(rows) = self.time_system_corrections {
            out.time_system_corrections = rows
                .into_iter()
                .map(|row| TimeSystemCorrection {
                    code: row.code,
                    a0_s: row.a0_s,
                    a1_s_s: row.a1_s_s,
                    reference_time_s: row.reference_time_s,
                    reference_week: row.reference_week,
                    source: row.source,
                    utc_id: row.utc_id,
                })
                .collect();
        }
        if let Some(given) = self.leap_seconds {
            out.leap_seconds = Some(ObsLeapSeconds {
                current: given.current,
                delta_future: given.delta_future,
                week: given.week,
                day: given.day,
                time_system: given.time_system,
            });
        }
        if let Some(records) = self.other_records {
            out.other_records = records;
        }
        encode_nav_file(&NavFile::new(out.clone())).map_err(engine_error)?;
        Ok(out)
    }
}

// --- blocks and frames --------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct EntryJs<'a> {
    line: usize,
    kind: &'static str,
    system: Option<String>,
    satellite: Option<String>,
    message_token: Option<&'a str>,
    content: &'static str,
    undecoded_reason: Option<&'static str>,
    message: Option<String>,
    departures: Vec<String>,
    text: &'a [String],
}

impl<'a> From<&'a NavEntry> for EntryJs<'a> {
    fn from(entry: &'a NavEntry) -> Self {
        let id = |id: Option<GnssSatelliteId>| id.map(|id| id.to_string());
        let mut undecoded_reason = None;
        let mut message = None;
        let (content, satellite, message_token) = match &entry.item {
            NavItem::Ephemeris(record) => ("record", id(Some(record.satellite_id)), None),
            NavItem::Glonass(record) => ("glonass", id(Some(record.satellite_id)), None),
            NavItem::Sbas(record) => ("sbas", id(Some(record.satellite_id)), None),
            NavItem::SystemTimeOffset(frame) => (
                "systemTimeOffset",
                id(frame.satellite()),
                Some(frame.message_token.as_str()),
            ),
            NavItem::EarthOrientation(frame) => (
                "earthOrientation",
                id(frame.satellite()),
                Some(frame.message_token.as_str()),
            ),
            NavItem::Ionosphere(frame) => (
                "ionosphere",
                id(frame.satellite()),
                Some(frame.message_token.as_str()),
            ),
            NavItem::Undecoded(block) => {
                undecoded_reason = Some(match &block.reason {
                    UndecodedReason::NotDecoded => "notDecoded",
                    UndecodedReason::Malformed(error) => {
                        message = Some(error.to_string());
                        "malformed"
                    }
                    UndecodedReason::Stray => "stray",
                });
                let satellite = Some(block.satellite.clone()).filter(|text| !text.is_empty());
                ("text", satellite, block.message_token.as_deref())
            }
        };
        Self {
            line: entry.line,
            kind: match entry.kind {
                NavEntryKind::Ephemeris => "ephemeris",
                NavEntryKind::SystemTimeOffset => "systemTimeOffset",
                NavEntryKind::EarthOrientation => "earthOrientation",
                NavEntryKind::Ionosphere => "ionosphere",
                NavEntryKind::Stray => "stray",
            },
            system: entry.system.map(|system| system.letter().to_string()),
            satellite,
            message_token,
            content,
            undecoded_reason,
            message,
            departures: entry.departures.iter().map(ToString::to_string).collect(),
            text: &entry.text,
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename(deserialize = "record"))]
struct EpochJs {
    year: i32,
    month: u8,
    day: u8,
    hour: u8,
    minute: u8,
    second: f64,
}

impl From<NavEpoch> for EpochJs {
    fn from(epoch: NavEpoch) -> Self {
        Self {
            year: epoch.year,
            month: epoch.month,
            day: epoch.day,
            hour: epoch.hour,
            minute: epoch.minute,
            second: epoch.second,
        }
    }
}

impl From<EpochJs> for NavEpoch {
    fn from(epoch: EpochJs) -> Self {
        Self {
            year: epoch.year,
            month: epoch.month,
            day: epoch.day,
            hour: epoch.hour,
            minute: epoch.minute,
            second: epoch.second,
        }
    }
}

#[derive(Serialize)]
struct KlobucharJs {
    alpha: [f64; 4],
    beta: [f64; 4],
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AreaJs {
    longitude_deg: [f64; 2],
    latitude_deg: [f64; 2],
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct IonosphereFrameJs<'a> {
    satellite: Option<String>,
    system: String,
    message_token: &'a str,
    transmission_epoch: EpochJs,
    values: &'a [Option<f64>],
    region_code: Option<f64>,
    #[serde(rename = "transmissionGpstJ2000S")]
    transmission_gpst_j2000_s: f64,
    model: &'static str,
    klobuchar: Option<KlobucharJs>,
    galileo_nequick: Option<[f64; 3]>,
    galileo_disturbance_flags: Option<f64>,
    beidou_bdgim: Option<[f64; 9]>,
    area: Option<AreaJs>,
    issue_of_data: Option<f64>,
}

impl<'a> From<&'a IonosphereFrame> for IonosphereFrameJs<'a> {
    fn from(frame: &'a IonosphereFrame) -> Self {
        let mut out = Self {
            satellite: frame.satellite().map(|id| id.to_string()),
            system: frame.satellite_id.system.letter().to_string(),
            message_token: &frame.message_token,
            transmission_epoch: frame.transmission_epoch.into(),
            values: &frame.values,
            region_code: None,
            transmission_gpst_j2000_s: frame.transmission_gpst_j2000_s(),
            model: "klobuchar",
            klobuchar: None,
            galileo_nequick: None,
            galileo_disturbance_flags: None,
            beidou_bdgim: None,
            area: frame.area().map(|area| AreaJs {
                longitude_deg: area.longitude_deg,
                latitude_deg: area.latitude_deg,
            }),
            issue_of_data: frame.issue_of_data(),
        };
        match frame.model {
            IonosphereModel::Klobuchar {
                coefficients: KlobucharAlphaBeta { alpha, beta },
                region_code,
            } => {
                out.klobuchar = Some(KlobucharJs { alpha, beta });
                out.region_code = region_code;
            }
            IonosphereModel::NequickG {
                coefficients: GalileoNequickCoeffs { ai0, ai1, ai2 },
                disturbance_flags,
            } => {
                out.model = "nequickG";
                out.galileo_nequick = Some([ai0, ai1, ai2]);
                out.galileo_disturbance_flags = disturbance_flags;
            }
            IonosphereModel::Bdgim(coefficients) => {
                out.model = "bdgim";
                out.beidou_bdgim = Some(coefficients);
            }
        }
        out
    }
}

/// A frame as `ionosphereFrames` gives it has more properties than are read here.
#[derive(Deserialize)]
#[serde(rename(deserialize = "record"), rename_all = "camelCase")]
struct IonosphereFrameInput {
    #[serde(default)]
    satellite: Option<String>,
    #[serde(default)]
    system: Option<String>,
    message_token: String,
    transmission_epoch: EpochJs,
    values: Vec<Option<f64>>,
    #[serde(default)]
    region_code: Option<f64>,
}

impl IonosphereFrameInput {
    fn into_core(mut self) -> Result<IonosphereFrame, JsValue> {
        let satellite_id = frame_satellite(self.satellite.as_deref(), self.system.as_deref())?;
        while self.values.last().is_some_and(Option::is_none) {
            self.values.pop();
        }
        let model = self.model(satellite_id.system)?;
        Ok(IonosphereFrame {
            satellite_id,
            message_token: self.message_token,
            transmission_epoch: self.transmission_epoch.into(),
            values: self.values,
            model,
        })
    }

    fn model(&self, system: GnssSystem) -> Result<IonosphereModel, JsValue> {
        let value = |place: usize| self.values.get(place).copied().flatten();
        let need = |place: usize| {
            value(place).ok_or_else(|| {
                range_error(&format!("values[{place}] of the frame must be a number"))
            })
        };
        let klobuchar = |first: usize| -> Result<KlobucharAlphaBeta, JsValue> {
            let four = |first: usize| -> Result<[f64; 4], JsValue> {
                Ok([
                    need(first)?,
                    need(first + 1)?,
                    need(first + 2)?,
                    need(first + 3)?,
                ])
            };
            Ok(KlobucharAlphaBeta {
                alpha: four(first)?,
                beta: four(first + 4)?,
            })
        };
        let (count, model) = match (system, self.message_token.as_str()) {
            (GnssSystem::Gps | GnssSystem::Qzss, "LNAV" | "CNVX")
            | (GnssSystem::BeiDou, "D1D2")
            | (GnssSystem::Navic, "LNAV") => (
                9,
                IonosphereModel::Klobuchar {
                    coefficients: klobuchar(0)?,
                    region_code: self.region_code.or(value(8)),
                },
            ),
            // The issue of data and two blanks come first, the limits of the area last.
            (GnssSystem::Navic, "L1NV") => (
                15,
                IonosphereModel::Klobuchar {
                    coefficients: klobuchar(3)?,
                    region_code: self.region_code,
                },
            ),
            (GnssSystem::Galileo, "IFNV") => (
                4,
                IonosphereModel::NequickG {
                    coefficients: GalileoNequickCoeffs {
                        ai0: need(0)?,
                        ai1: need(1)?,
                        ai2: need(2)?,
                    },
                    disturbance_flags: value(3),
                },
            ),
            (GnssSystem::BeiDou, "CNVX") => {
                let mut coefficients = [0.0; 9];
                for (place, coefficient) in coefficients.iter_mut().enumerate() {
                    *coefficient = need(place)?;
                }
                (9, IonosphereModel::Bdgim(coefficients))
            }
            (_, token) => {
                return Err(range_error(&format!(
                    "{system} transmits no ionosphere frame {token:?}"
                )))
            }
        };
        if self.values.len() > count {
            return Err(range_error(&format!(
                "values of the frame must have at most {count} numbers"
            )));
        }
        if self.region_code.is_some() && !matches!(model, IonosphereModel::Klobuchar { .. }) {
            return Err(range_error("regionCode is for the Klobuchar frames"));
        }
        Ok(model)
    }
}

/// The satellite of a frame, with the number 0 where the frame states only the system.
fn frame_satellite(
    satellite: Option<&str>,
    system: Option<&str>,
) -> Result<GnssSatelliteId, JsValue> {
    let system = system.map(parse_gnss_system).transpose()?;
    match (satellite, system) {
        (Some(token), system) => {
            let satellite = parse_satellite(token)?;
            if system.is_some_and(|system| system != satellite.system) {
                return Err(range_error(&format!(
                    "satellite {satellite} of the frame is not of the stated system"
                )));
            }
            Ok(satellite)
        }
        (None, Some(system)) => Ok(GnssSatelliteId { system, prn: 0 }),
        (None, None) => Err(type_error(
            "a frame without a satellite has to state its system",
        )),
    }
}

#[derive(Deserialize)]
#[serde(rename(deserialize = "record"), rename_all = "camelCase")]
struct SystemTimeOffsetInput {
    #[serde(default)]
    satellite: Option<String>,
    #[serde(default)]
    system: Option<String>,
    message_token: String,
    reference_epoch: EpochJs,
    offset_code: String,
    #[serde(default)]
    sbas_id: Option<String>,
    #[serde(default)]
    utc_id: Option<String>,
    transmission_time_sow: f64,
    #[serde(rename = "a0S")]
    a0_s: f64,
    #[serde(rename = "a1SS", default)]
    a1_s_s: Option<f64>,
    #[serde(rename = "a2SS2", default)]
    a2_s_s2: Option<f64>,
}

#[derive(Deserialize)]
#[serde(rename(deserialize = "record"), rename_all = "camelCase")]
struct EarthOrientationInput {
    #[serde(default)]
    satellite: Option<String>,
    #[serde(default)]
    system: Option<String>,
    message_token: String,
    reference_epoch: EpochJs,
    xp: [Option<f64>; 3],
    yp: [Option<f64>; 3],
    transmission_time_sow: f64,
    dut1: [Option<f64>; 3],
}

#[derive(Serialize, Deserialize)]
#[serde(rename(deserialize = "record"), rename_all = "camelCase")]
struct NequickRegionJs {
    coefficients: [f64; 3],
    #[serde(default)]
    disturbance_flag: Option<f64>,
    longitude_deg: [f64; 2],
    modip_deg: [f64; 2],
}

#[derive(Serialize, Deserialize)]
#[serde(rename(deserialize = "record"), rename_all = "camelCase")]
struct NequickFrameJs {
    #[serde(default)]
    satellite: Option<String>,
    transmission_epoch: EpochJs,
    #[serde(default)]
    issue_of_data: Option<f64>,
    regions: [NequickRegionJs; 3],
}

impl From<NavicNequick> for NequickFrameJs {
    fn from(frame: NavicNequick) -> Self {
        Self {
            satellite: frame.satellite.map(|id| id.to_string()),
            transmission_epoch: frame.transmission_epoch.into(),
            issue_of_data: frame.issue_of_data,
            regions: frame.regions.map(|region| NequickRegionJs {
                coefficients: region.coefficients,
                disturbance_flag: region.disturbance_flag,
                longitude_deg: region.longitude_deg,
                modip_deg: region.modip_deg,
            }),
        }
    }
}

#[wasm_bindgen]
impl RinexNavFile {
    /// A file without blocks. `header` states the version and any other value of the
    /// header; by default the file is a mixed navigation file.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(
            unchecked_param_type = "Pick<RinexNavHeaderValues, \"version\"> & RinexNavHeaderInput"
        )]
        header: JsValue,
    ) -> Result<RinexNavFile, JsValue> {
        let values = HeaderInput::from_js(header)?;
        let Some(version) = &values.version else {
            return Err(type_error("header.version is required"));
        };
        let start = NavHeader::new(NavVersion::new(version.major, version.minor));
        Ok(Self {
            inner: NavFile::new(values.apply(&start)?),
        })
    }

    /// The header.
    #[wasm_bindgen(getter, unchecked_return_type = "RinexNavHeader")]
    pub fn header(&self) -> Result<JsValue, JsValue> {
        header_to_js(&self.inner.header)
    }

    /// Change values of the header; those left out stay, and `null` removes
    /// `satelliteSystem`, `program` or `leapSeconds`. The header is then written from its
    /// values. Throws, and leaves the file as it was, for a header that cannot be written as
    /// stated.
    #[wasm_bindgen(js_name = setHeader)]
    pub fn set_header(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "RinexNavHeaderInput")] values: JsValue,
    ) -> Result<(), JsValue> {
        self.inner.header = HeaderInput::from_js(values)?.apply(&self.inner.header)?;
        Ok(())
    }

    /// Every block in file order, decoded or not, with its lines.
    #[wasm_bindgen(getter, unchecked_return_type = "RinexNavEntry[]")]
    pub fn entries(&self) -> Result<JsValue, JsValue> {
        let rows: Vec<EntryJs> = self.inner.entries.iter().map(EntryJs::from).collect();
        to_plain_js(&rows, "RinexNavEntry[]")
    }

    /// Keep the blocks for which `keep` returns `true`. An exception it throws ends the
    /// call and leaves the file as it was.
    #[wasm_bindgen(js_name = retainEntries)]
    pub fn retain_entries(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "(entry: RinexNavEntry) => boolean")]
        keep: &js_sys::Function,
    ) -> Result<(), JsValue> {
        let kept = self
            .inner
            .entries
            .iter()
            .map(|entry| {
                let entry = to_plain_js(&EntryJs::from(entry), "RinexNavEntry")?;
                crate::error::kept(&keep.call1(&JsValue::UNDEFINED, &entry)?)
            })
            .collect::<Result<Vec<bool>, JsValue>>()?;
        let mut kept = kept.into_iter();
        self.inner.entries.retain(|_| kept.next() == Some(true));
        Ok(())
    }

    /// The GPS, QZSS, Galileo, BeiDou and NavIC records in file order. The caller frees
    /// them.
    #[wasm_bindgen(getter)]
    pub fn records(&self) -> Vec<BroadcastRecordJs> {
        self.inner
            .keplerian_records()
            .map(BroadcastRecordJs::from_core)
            .collect()
    }

    /// The GLONASS records in file order. The caller frees them.
    #[wasm_bindgen(getter, js_name = glonassRecords)]
    pub fn glonass_records(&self) -> Vec<GlonassRecordJs> {
        self.inner
            .glonass_records()
            .map(GlonassRecordJs::from_core)
            .collect()
    }

    /// The SBAS records in file order. The caller frees them.
    #[wasm_bindgen(getter, js_name = sbasRecords)]
    pub fn sbas_records(&self) -> Vec<SbasRecordJs> {
        self.inner
            .sbas_records()
            .map(SbasRecordJs::from_core)
            .collect()
    }

    /// The RINEX 4 ionosphere frames in file order.
    #[wasm_bindgen(
        getter,
        js_name = ionosphereFrames,
        unchecked_return_type = "RinexNavIonosphereFrame[]"
    )]
    pub fn ionosphere_frames(&self) -> Result<JsValue, JsValue> {
        let rows: Vec<IonosphereFrameJs> = self
            .inner
            .ionosphere_frames()
            .map(IonosphereFrameJs::from)
            .collect();
        to_plain_js(&rows, "RinexNavIonosphereFrame[]")
    }

    /// The NavIC NeQuick-N ionosphere frames in file order. Throws for one that cannot be
    /// read.
    #[wasm_bindgen(
        getter,
        js_name = navicNequickFrames,
        unchecked_return_type = "RinexNavicNequickFrame[]"
    )]
    pub fn navic_nequick_frames(&self) -> Result<JsValue, JsValue> {
        let rows = self
            .inner
            .entries
            .iter()
            .filter_map(|entry| entry.navic_nequick().transpose())
            .map(|frame| frame.map(NequickFrameJs::from).map_err(engine_error))
            .collect::<Result<Vec<_>, _>>()?;
        to_plain_js(&rows, "RinexNavicNequickFrame[]")
    }

    /// Append a GPS, QZSS, Galileo, BeiDou or NavIC record. Throws, and adds nothing, where
    /// the version of the file has no place for a field that the record states; the message
    /// names the field. `record.without([...])` gives the record without it. The other
    /// functions that append do the same. A version that `setHeader` changes afterwards is
    /// checked by `toRinexString`.
    #[wasm_bindgen(js_name = pushRecord)]
    pub fn push_record(&mut self, record: &BroadcastRecordJs) -> Result<(), JsValue> {
        self.push(NavEntry::new(NavItem::Ephemeris(record.inner)))
    }

    /// Append a GLONASS record. Throws where a field has no place, as `pushRecord` does.
    #[wasm_bindgen(js_name = pushGlonassRecord)]
    pub fn push_glonass_record(&mut self, record: &GlonassRecordJs) -> Result<(), JsValue> {
        self.push(NavEntry::new(NavItem::Glonass(record.inner)))
    }

    /// Append an SBAS record. Throws where a field has no place, as `pushRecord` does.
    #[wasm_bindgen(js_name = pushSbasRecord)]
    pub fn push_sbas_record(&mut self, record: &SbasRecordJs) -> Result<(), JsValue> {
        self.push(NavEntry::new(NavItem::Sbas(record.inner)))
    }

    /// Append a system time offset frame of RINEX 4.
    #[wasm_bindgen(js_name = pushSystemTimeOffset)]
    pub fn push_system_time_offset(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "RinexSystemTimeOffsetInput")] frame: JsValue,
    ) -> Result<(), JsValue> {
        let frame: SystemTimeOffsetInput = crate::decode::from_value(frame)
            .map_err(|e| type_error(&format!("invalid system time offset: {e}")))?;
        self.push(NavEntry::new(NavItem::SystemTimeOffset(SystemTimeOffset {
            satellite_id: frame_satellite(frame.satellite.as_deref(), frame.system.as_deref())?,
            message_token: frame.message_token,
            reference_epoch: frame.reference_epoch.into(),
            offset_code: frame.offset_code,
            sbas_id: frame.sbas_id,
            utc_id: frame.utc_id,
            transmission_time_sow: frame.transmission_time_sow,
            a0_s: frame.a0_s,
            a1_s_s: frame.a1_s_s,
            a2_s_s2: frame.a2_s_s2,
        })))
    }

    /// Append an Earth orientation frame of RINEX 4.
    #[wasm_bindgen(js_name = pushEarthOrientation)]
    pub fn push_earth_orientation(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "RinexEarthOrientationInput")] frame: JsValue,
    ) -> Result<(), JsValue> {
        let frame: EarthOrientationInput = crate::decode::from_value(frame)
            .map_err(|e| type_error(&format!("invalid Earth orientation: {e}")))?;
        self.push(NavEntry::new(NavItem::EarthOrientation(EarthOrientation {
            satellite_id: frame_satellite(frame.satellite.as_deref(), frame.system.as_deref())?,
            message_token: frame.message_token,
            reference_epoch: frame.reference_epoch.into(),
            xp: frame.xp,
            yp: frame.yp,
            transmission_time_sow: frame.transmission_time_sow,
            dut1: frame.dut1,
        })))
    }

    /// Append an ionosphere frame of RINEX 4.
    #[wasm_bindgen(js_name = pushIonosphereFrame)]
    pub fn push_ionosphere_frame(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "RinexNavIonosphereFrameInput")] frame: JsValue,
    ) -> Result<(), JsValue> {
        let frame: IonosphereFrameInput = crate::decode::from_value(frame)
            .map_err(|e| type_error(&format!("invalid ionosphere frame: {e}")))?;
        self.push(NavEntry::new(NavItem::Ionosphere(frame.into_core()?)))
    }

    /// Append a NavIC NeQuick-N ionosphere frame of RINEX 4.
    #[wasm_bindgen(js_name = pushNavicNequickFrame)]
    pub fn push_navic_nequick_frame(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "RinexNavicNequickFrame")] frame: JsValue,
    ) -> Result<(), JsValue> {
        let frame: NequickFrameJs = crate::decode::from_value(frame)
            .map_err(|e| type_error(&format!("invalid NeQuick-N frame: {e}")))?;
        let mut core = NavicNequick::new(
            frame.transmission_epoch.into(),
            frame.regions.map(|region| {
                let mut core = NavicNequickRegion::new(
                    region.coefficients,
                    region.longitude_deg,
                    region.modip_deg,
                );
                core.disturbance_flag = region.disturbance_flag;
                core
            }),
        );
        core.satellite = frame
            .satellite
            .as_deref()
            .map(parse_satellite)
            .transpose()?;
        core.issue_of_data = frame.issue_of_data;
        self.push(NavEntry::from_navic_nequick(&core).map_err(engine_error)?)
    }
}

impl RinexNavFile {
    /// Append an entry that the writer accepts under the header of the file.
    pub(crate) fn push(&mut self, entry: NavEntry) -> Result<(), JsValue> {
        self.inner.check_entry(&entry).map_err(engine_error)?;
        self.inner.entries.push(entry);
        Ok(())
    }
}

// --- records without a field ----------------------------------------------------

#[wasm_bindgen(typescript_custom_section)]
const FIELD_TYPES: &str = r#"
/** A field of a `BroadcastRecordJs` that can be absent, named as the message of the writer names it. */
export type BroadcastRecordField =
  | "issue_of_data"
  | "cnav"
  | "cnav.flags"
  | "fit_interval_s"
  | "sv_accuracy_m"
  | "group_delays.gps_tgd_s"
  | "group_delays.galileo_bgd_e5a_e1_s"
  | "group_delays.galileo_bgd_e5b_e1_s"
  | "group_delays.beidou_tgd1_s"
  | "group_delays.beidou_tgd2_s"
  | "group_delays.cnav_isc_l1ca_s"
  | "group_delays.cnav_isc_l2c_s"
  | "group_delays.cnav_isc_l5i5_s"
  | "group_delays.cnav_isc_l5q5_s"
  | "group_delays.cnav_isc_l1cd_s"
  | "group_delays.cnav_isc_l1cp_s"
  | "stated.orbit5_field2"
  | "stated.orbit5_field4"
  | "stated.orbit6_field4"
  | "stated.transmission_time_sow"
  | "stated.orbit7_field2"
  | "stated.orbit7_field3"
  | "stated.orbit7_field4";

/** A field of a `GlonassRecordJs` that can be absent. */
export type GlonassRecordField =
  | "message_frame_time_s"
  | "age_days"
  | "status_flags"
  | "l1_l2_group_delay_field_s"
  | "urai"
  | "health_flags";

/** A field of an `SbasRecordJs` that can be absent. */
export type SbasRecordField = "message_frame_time_s" | "ura_m" | "iodn";
"#;

/// A field that can be absent, of any type.
trait Clear {
    fn clear(&mut self);
}

impl<T> Clear for Option<T> {
    fn clear(&mut self) {
        *self = None;
    }
}

/// Clear each of the named fields of a record. `place` finds the field of a name.
fn clear_fields<R>(
    mut record: R,
    fields: &[String],
    place: impl for<'a> Fn(&'a mut R, &str) -> Option<&'a mut dyn Clear>,
) -> Result<R, JsValue> {
    if fields.is_empty() {
        return Err(range_error("fields must name at least one field"));
    }
    for name in fields {
        match place(&mut record, name) {
            Some(field) => field.clear(),
            None => {
                return Err(range_error(&format!(
                    "the record has no field {name:?} that can be absent"
                )))
            }
        }
    }
    Ok(record)
}

#[wasm_bindgen]
impl BroadcastRecordJs {
    /// A copy without the values of `fields`, which are then absent. A navigation file of a
    /// version without a place for a field refuses the record; this gives the one to write
    /// without it. The names are those of the message. The caller frees the copy.
    pub fn without(
        &self,
        #[wasm_bindgen(unchecked_param_type = "BroadcastRecordField[]")] fields: Vec<String>,
    ) -> Result<BroadcastRecordJs, JsValue> {
        clear_fields(self.inner, &fields, |record, name| {
            let delays = &mut record.group_delays;
            let stated = &mut record.stated;
            Some(match name {
                "issue_of_data" => &mut record.issue_of_data,
                "cnav" => &mut record.cnav,
                "cnav.flags" => &mut record.cnav.as_mut()?.flags,
                "fit_interval_s" => &mut record.fit_interval_s,
                "sv_accuracy_m" => &mut record.sv_accuracy_m,
                "group_delays.gps_tgd_s" => &mut delays.gps_tgd_s,
                "group_delays.galileo_bgd_e5a_e1_s" => &mut delays.galileo_bgd_e5a_e1_s,
                "group_delays.galileo_bgd_e5b_e1_s" => &mut delays.galileo_bgd_e5b_e1_s,
                "group_delays.beidou_tgd1_s" => &mut delays.beidou_tgd1_s,
                "group_delays.beidou_tgd2_s" => &mut delays.beidou_tgd2_s,
                "group_delays.cnav_isc_l1ca_s" => &mut delays.cnav_isc_l1ca_s,
                "group_delays.cnav_isc_l2c_s" => &mut delays.cnav_isc_l2c_s,
                "group_delays.cnav_isc_l5i5_s" => &mut delays.cnav_isc_l5i5_s,
                "group_delays.cnav_isc_l5q5_s" => &mut delays.cnav_isc_l5q5_s,
                "group_delays.cnav_isc_l1cd_s" => &mut delays.cnav_isc_l1cd_s,
                "group_delays.cnav_isc_l1cp_s" => &mut delays.cnav_isc_l1cp_s,
                "stated.orbit5_field2" => &mut stated.orbit5_field2,
                "stated.orbit5_field4" => &mut stated.orbit5_field4,
                "stated.orbit6_field4" => &mut stated.orbit6_field4,
                "stated.transmission_time_sow" => &mut stated.transmission_time_sow,
                "stated.orbit7_field2" => &mut stated.orbit7_field2,
                "stated.orbit7_field3" => &mut stated.orbit7_field3,
                "stated.orbit7_field4" => &mut stated.orbit7_field4,
                _ => return None,
            })
        })
        .map(BroadcastRecordJs::from_core)
    }
}

#[wasm_bindgen]
impl GlonassRecordJs {
    /// A copy without the values of `fields`, which are then absent, as
    /// `BroadcastRecordJs.without` gives it. The caller frees the copy.
    pub fn without(
        &self,
        #[wasm_bindgen(unchecked_param_type = "GlonassRecordField[]")] fields: Vec<String>,
    ) -> Result<GlonassRecordJs, JsValue> {
        clear_fields(self.inner, &fields, |record, name| {
            Some(match name {
                "message_frame_time_s" => &mut record.message_frame_time_s,
                "age_days" => &mut record.age_days,
                "status_flags" => &mut record.status_flags,
                "l1_l2_group_delay_field_s" => &mut record.l1_l2_group_delay_field_s,
                "urai" => &mut record.urai,
                "health_flags" => &mut record.health_flags,
                _ => return None,
            })
        })
        .map(GlonassRecordJs::from_core)
    }
}

#[wasm_bindgen]
impl SbasRecordJs {
    /// A copy without the values of `fields`, which are then absent, as
    /// `BroadcastRecordJs.without` gives it. The caller frees the copy.
    pub fn without(
        &self,
        #[wasm_bindgen(unchecked_param_type = "SbasRecordField[]")] fields: Vec<String>,
    ) -> Result<SbasRecordJs, JsValue> {
        clear_fields(self.inner, &fields, |record, name| {
            Some(match name {
                "message_frame_time_s" => &mut record.message_frame_time_s,
                "ura_m" => &mut record.ura_m,
                "iodn" => &mut record.iodn,
                _ => return None,
            })
        })
        .map(SbasRecordJs::from_core)
    }
}
