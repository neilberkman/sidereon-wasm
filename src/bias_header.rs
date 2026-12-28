//! The header and the lines of a bias product, and the biases of a receiver.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use sidereon_core::bias::{
    ionosphere_free_coefficients as core_ionosphere_free_coefficients, BiasEpoch, BiasInfoRow,
    BiasLineRole, BiasLineTerminator, BiasRecord, BiasSetHeader, BiasSinexHeader,
    BiasSlopeReference, BiasSourceLine, CodeDcbOptions,
};
use sidereon_core::{GnssSatelliteId, GnssSystem};
use wasm_bindgen::prelude::*;

use crate::bias::{
    bias_error, epoch_from_j2000, lookup_to_js, time_scale_label, BiasSet, CodeDcbOptionsInput,
};
use crate::error::{range_error, to_plain_js, type_error};
use crate::spp::parse_gnss_system;

#[wasm_bindgen(typescript_custom_section)]
const TYPES: &str = r#"
/** A time of a bias product. The day counts from 1. */
export interface BiasEpoch {
  year: number;
  dayOfYear: number;
  secondOfDay: number;
}

/** A row of the block `FILE/REFERENCE` or `BIAS/DESCRIPTION`. */
export interface BiasInfoRow {
  keyword: string;
  value: string;
  /** Counts from 1. */
  line: number;
}

/** The first line of a Bias-SINEX file. The times are as written, `YYYY:DDD:SSSSS`. */
export interface BiasSinexHeader {
  version: string;
  fileAgency: string | null;
  creationTime: string | null;
  /** `null` when the creation time is undefined or malformed. */
  creationEpoch: BiasEpoch | null;
  dataAgency: string | null;
  start: string | null;
  end: string | null;
  /** `"A"` for absolute and `"R"` for relative biases. */
  mode: string | null;
  /** The number of estimates the line states. */
  estimateCount: number | null;
}

/** The first line for a set that was not read from Bias-SINEX. */
export interface BiasSinexHeaderInput {
  /** Three characters. */
  fileAgency: string;
  creationEpoch: BiasEpoch;
  /** Three characters. */
  dataAgency: string;
  /** Written as undefined when left out. */
  start?: BiasEpoch | null;
  /** Written as undefined when left out. */
  end?: BiasEpoch | null;
}

/** The header of a bias product. The rows are in the order of the file, with repeated ones. */
export interface BiasSetHeader {
  /** `null` for a set that was not read from Bias-SINEX, until `setSinexHeader`. */
  sinex: BiasSinexHeader | null;
  fileReference: BiasInfoRow[];
  description: BiasInfoRow[];
  /** The options of a CODE DCB product, or those of `setDcbMeta`. */
  dcbMeta: CodeDcbOptions | null;
}

/** One line of a bias product as it was read. */
export interface BiasSourceLine {
  /** Counts from 1. */
  number: number;
  /** Without its ending. Bytes that are not UTF-8 are replaced; `raw` has them. */
  text: string;
  /** The bytes of a line that is not UTF-8. `null` where `text` is exact. */
  raw: number[] | null;
  /** Empty for a last line without one. */
  terminator: "\n" | "\r\n" | "";
  role:
    | "header" | "footer" | "comment" | "blank" | "blockStart" | "blockEnd"
    | "fileReference" | "description" | "record" | "skipped" | "blockBody" | "outside" | "text";
  /** The place of a record in `records`, or of a row in `fileReference` or `description`. */
  index: number | null;
}

/** A line of a bias that was not read as a record, with the reason. */
export type BiasSkippedLine = BiasSourceLine & { reason: string } & NmeaSkipReason;
"#;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct EpochJs {
    year: i32,
    day_of_year: u16,
    second_of_day: u32,
}

impl From<BiasEpoch> for EpochJs {
    fn from(epoch: BiasEpoch) -> Self {
        Self {
            year: epoch.year,
            day_of_year: epoch.day_of_year,
            second_of_day: epoch.second_of_day,
        }
    }
}

impl EpochJs {
    fn to_core(&self) -> Result<BiasEpoch, JsValue> {
        BiasEpoch::new(self.year, self.day_of_year, self.second_of_day).map_err(bias_error)
    }
}

/// The time a value with a slope refers to: the middle of the two, or the one that is set.
#[derive(Serialize)]
pub(crate) struct SlopeReferenceJs {
    at: &'static str,
    start: Option<EpochJs>,
    end: Option<EpochJs>,
}

pub(crate) fn slope_reference(record: &BiasRecord) -> Option<SlopeReferenceJs> {
    let (at, start, end) = match record.slope_reference() {
        BiasSlopeReference::Midpoint { start, end } => ("midpoint", Some(start), Some(end)),
        BiasSlopeReference::Start(start) => ("start", Some(start), None),
        BiasSlopeReference::End(end) => ("end", None, Some(end)),
        BiasSlopeReference::Undefined => return None,
    };
    Some(SlopeReferenceJs {
        at,
        start: start.map(Into::into),
        end: end.map(Into::into),
    })
}

#[derive(Serialize)]
struct InfoRowJs<'a> {
    keyword: &'a str,
    value: &'a str,
    line: usize,
}

fn info_rows(rows: &[BiasInfoRow]) -> Vec<InfoRowJs<'_>> {
    rows.iter()
        .map(|row| InfoRowJs {
            keyword: &row.keyword,
            value: &row.value,
            line: row.line,
        })
        .collect()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SinexHeaderJs<'a> {
    version: &'a str,
    file_agency: Option<&'a str>,
    creation_time: Option<&'a str>,
    creation_epoch: Option<EpochJs>,
    data_agency: Option<&'a str>,
    start: Option<&'a str>,
    end: Option<&'a str>,
    mode: Option<&'a str>,
    estimate_count: Option<f64>,
}

impl<'a> From<&'a BiasSinexHeader> for SinexHeaderJs<'a> {
    fn from(header: &'a BiasSinexHeader) -> Self {
        Self {
            version: &header.version,
            file_agency: header.file_agency.as_deref(),
            creation_time: header.creation_time.as_deref(),
            creation_epoch: header.creation_epoch().map(Into::into),
            data_agency: header.data_agency.as_deref(),
            start: header.start.as_deref(),
            end: header.end.as_deref(),
            mode: header.mode.as_deref(),
            estimate_count: header.estimate_count_value().map(|count| count as f64),
        }
    }
}

fn system_label(system: GnssSystem) -> &'static str {
    match system {
        GnssSystem::Gps => "gps",
        GnssSystem::Glonass => "glonass",
        GnssSystem::Galileo => "galileo",
        GnssSystem::BeiDou => "beidou",
        GnssSystem::Qzss => "qzss",
        GnssSystem::Navic => "navic",
        GnssSystem::Sbas => "sbas",
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DcbOptionsJs<'a> {
    obs1: &'a str,
    obs2: &'a str,
    year: i32,
    month: u8,
    time_scale: &'static str,
    receiver_system: Option<&'static str>,
}

impl<'a> From<&'a CodeDcbOptions> for DcbOptionsJs<'a> {
    fn from(options: &'a CodeDcbOptions) -> Self {
        Self {
            obs1: &options.pair.0,
            obs2: &options.pair.1,
            year: options.year,
            month: options.month,
            time_scale: time_scale_label(options.time_scale),
            receiver_system: options.receiver_system.map(system_label),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct HeaderJs<'a> {
    sinex: Option<SinexHeaderJs<'a>>,
    file_reference: Vec<InfoRowJs<'a>>,
    description: Vec<InfoRowJs<'a>>,
    dcb_meta: Option<DcbOptionsJs<'a>>,
}

impl<'a> From<&'a BiasSetHeader> for HeaderJs<'a> {
    fn from(header: &'a BiasSetHeader) -> Self {
        Self {
            sinex: header.sinex.as_ref().map(Into::into),
            file_reference: info_rows(&header.file_reference),
            description: info_rows(&header.description),
            dcb_meta: header.dcb_meta.as_ref().map(Into::into),
        }
    }
}

#[derive(Serialize)]
struct SourceLineJs<'a> {
    number: usize,
    text: &'a str,
    raw: Option<&'a [u8]>,
    terminator: &'static str,
    role: &'static str,
    index: Option<usize>,
}

impl<'a> From<&'a BiasSourceLine> for SourceLineJs<'a> {
    fn from(line: &'a BiasSourceLine) -> Self {
        let (role, index) = match line.role {
            BiasLineRole::Header => ("header", None),
            BiasLineRole::Footer => ("footer", None),
            BiasLineRole::Comment => ("comment", None),
            BiasLineRole::Blank => ("blank", None),
            BiasLineRole::BlockStart => ("blockStart", None),
            BiasLineRole::BlockEnd => ("blockEnd", None),
            BiasLineRole::FileReference(index) => ("fileReference", Some(index)),
            BiasLineRole::Description(index) => ("description", Some(index)),
            BiasLineRole::Record(index) => ("record", Some(index)),
            BiasLineRole::Skipped => ("skipped", None),
            BiasLineRole::BlockBody => ("blockBody", None),
            BiasLineRole::Outside => ("outside", None),
            BiasLineRole::Text => ("text", None),
        };
        Self {
            number: line.number,
            text: &line.text,
            raw: line.bytes.as_deref(),
            terminator: match line.terminator {
                BiasLineTerminator::Lf => "\n",
                BiasLineTerminator::CrLf => "\r\n",
                BiasLineTerminator::None => "",
            },
            role,
            index,
        }
    }
}

#[derive(Serialize)]
struct SkippedLineJs<'a> {
    #[serde(flatten)]
    line: SourceLineJs<'a>,
    #[serde(flatten)]
    why: Option<crate::nmea::SkipJs>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SinexHeaderInput {
    file_agency: String,
    creation_epoch: EpochJs,
    data_agency: String,
    #[serde(default)]
    start: Option<EpochJs>,
    #[serde(default)]
    end: Option<EpochJs>,
}

/// Whose bias a receiver lookup reads: of a satellite and the receiver, or of the receiver
/// for a whole system.
enum ReceiverBias {
    Satellite(GnssSatelliteId),
    System(GnssSystem),
}

fn receiver_bias(of: &str) -> Result<ReceiverBias, JsValue> {
    if let Ok(satellite) = of.parse() {
        return Ok(ReceiverBias::Satellite(satellite));
    }
    parse_gnss_system(of)
        .map(ReceiverBias::System)
        .map_err(|_| {
            type_error(&format!(
                "satelliteOrSystem {of:?} is neither a satellite nor a system"
            ))
        })
}

#[wasm_bindgen]
impl BiasSet {
    /// The header of the product.
    #[wasm_bindgen(getter, unchecked_return_type = "BiasSetHeader")]
    pub fn header(&self) -> Result<JsValue, JsValue> {
        to_plain_js(&HeaderJs::from(self.inner.header()), "BiasSetHeader")
    }

    /// The two code observables that the satellite clocks of the product refer to, by
    /// system. Empty where the product states none.
    #[wasm_bindgen(
        getter,
        js_name = clockReference,
        unchecked_return_type = "Partial<Record<NonNullable<CodeDcbOptions[\"receiverSystem\"]>, [string, string]>>"
    )]
    pub fn clock_reference(&self) -> Result<JsValue, JsValue> {
        let pairs: BTreeMap<&'static str, &(String, String)> = self
            .inner
            .clock_reference()
            .per_system
            .iter()
            .map(|(system, pair)| (system_label(*system), pair))
            .collect();
        to_plain_js(&pairs, "clockReference")
    }

    /// Every line of the text the set was read from. Empty for a set from elsewhere.
    #[wasm_bindgen(getter, js_name = sourceLines, unchecked_return_type = "BiasSourceLine[]")]
    pub fn source_lines(&self) -> Result<JsValue, JsValue> {
        let lines: Vec<SourceLineJs> = self.inner.source_lines().iter().map(Into::into).collect();
        to_plain_js(&lines, "BiasSourceLine[]")
    }

    /// The lines of biases that were not read as records, each with the reason.
    #[wasm_bindgen(getter, js_name = skippedLines, unchecked_return_type = "BiasSkippedLine[]")]
    pub fn skipped_lines(&self) -> Result<JsValue, JsValue> {
        let skips = &self.inner.diagnostics().skips;
        let lines: Vec<SkippedLineJs> = self
            .inner
            .skipped_lines()
            .map(|line| SkippedLineJs {
                line: line.into(),
                why: skips
                    .iter()
                    .find(|skip| skip.at.line == Some(line.number))
                    .map(|skip| (&skip.reason).into()),
            })
            .collect();
        to_plain_js(&lines, "BiasSkippedLine[]")
    }

    /// Give a set that was not read from Bias-SINEX the first line that `toBiasSinex`
    /// writes. The writer adds the mode and the number of estimates.
    ///
    /// Throws a `BiasError`, and changes nothing, for a set read from Bias-SINEX, which
    /// keeps its own, and for a header the line cannot hold.
    #[wasm_bindgen(js_name = setSinexHeader)]
    pub fn set_sinex_header(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "BiasSinexHeaderInput")] header: JsValue,
    ) -> Result<(), JsValue> {
        let input: SinexHeaderInput = crate::decode::from_value(header)
            .map_err(|e| type_error(&format!("invalid Bias-SINEX header: {e}")))?;
        let header = BiasSinexHeader::new(
            &input.file_agency,
            input.creation_epoch.to_core()?,
            &input.data_agency,
            input.start.as_ref().map(EpochJs::to_core).transpose()?,
            input.end.as_ref().map(EpochJs::to_core).transpose()?,
        );
        let mut set = self.core();
        set.set_sinex_header(header).map_err(bias_error)?;
        self.replace(Arc::new(set));
        Ok(())
    }

    /// Give the set the options `toCodeDcb` writes it with.
    ///
    /// Throws a `BiasError`, and changes nothing, when a record is not a code bias between
    /// the two observables for that month, when the time scales differ, and for a set read
    /// from CODE DCB with other options.
    #[wasm_bindgen(js_name = setDcbMeta)]
    pub fn set_dcb_meta(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "CodeDcbOptions")] meta: JsValue,
    ) -> Result<(), JsValue> {
        let input: CodeDcbOptionsInput = crate::decode::from_value(meta)
            .map_err(|e| type_error(&format!("invalid CODE DCB options: {e}")))?;
        let mut set = self.core();
        set.set_dcb_meta(input.to_core()?).map_err(bias_error)?;
        self.replace(Arc::new(set));
        Ok(())
    }

    /// The code bias of a receiver for one observable, seconds, as a `BiasLookup`.
    ///
    /// `satelliteOrSystem` is a system such as `"GPS"` for the bias of the receiver for the
    /// whole system, or a satellite such as `"G01"` for that of the pair of the satellite
    /// and the receiver. A station is found by its name in any case. A four-character code
    /// and the longer names with that code stand for one another where the product does not
    /// have the stated name. `epochJ2000S` counts in `timeScale`, or without it in the time
    /// scale of the product.
    #[wasm_bindgen(js_name = receiverCodeOsbSeconds, unchecked_return_type = "BiasLookup")]
    pub fn receiver_code_osb_seconds(
        &self,
        satellite_or_system: &str,
        station: &str,
        obs: &str,
        epoch_j2000_s: f64,
        time_scale: Option<String>,
    ) -> Result<JsValue, JsValue> {
        let of = receiver_bias(satellite_or_system)?;
        let at = epoch_from_j2000(epoch_j2000_s, self.query_scale(time_scale)?)?;
        lookup_to_js(match of {
            ReceiverBias::Satellite(satellite) => self
                .inner
                .sat_receiver_code_osb_seconds(satellite, station, obs, at),
            ReceiverBias::System(system) => self
                .inner
                .receiver_code_osb_seconds(system, station, obs, at),
        })
    }

    /// The code bias `obs1 - obs2` of a receiver, seconds, as a `BiasLookup`. The other
    /// arguments are those of `receiverCodeOsbSeconds`.
    #[wasm_bindgen(js_name = receiverCodeDsbSeconds, unchecked_return_type = "BiasLookup")]
    pub fn receiver_code_dsb_seconds(
        &self,
        satellite_or_system: &str,
        station: &str,
        obs1: &str,
        obs2: &str,
        epoch_j2000_s: f64,
        time_scale: Option<String>,
    ) -> Result<JsValue, JsValue> {
        let of = receiver_bias(satellite_or_system)?;
        let at = epoch_from_j2000(epoch_j2000_s, self.query_scale(time_scale)?)?;
        lookup_to_js(match of {
            ReceiverBias::Satellite(satellite) => self
                .inner
                .sat_receiver_code_dsb_seconds(satellite, station, obs1, obs2, at),
            ReceiverBias::System(system) => self
                .inner
                .receiver_code_dsb_seconds(system, station, obs1, obs2, at),
        })
    }
}

/// The factors `[alpha, beta]` of two measurements on `f1Hz` and `f2Hz` whose sum is free of
/// the ionosphere. They add up to 1.
#[wasm_bindgen(
    js_name = ionosphereFreeCoefficients,
    unchecked_return_type = "[number, number]"
)]
pub fn ionosphere_free_coefficients(f1_hz: f64, f2_hz: f64) -> Result<Vec<f64>, JsValue> {
    core_ionosphere_free_coefficients(f1_hz, f2_hz)
        .map(|(alpha, beta)| vec![alpha, beta])
        .ok_or_else(|| range_error("f1Hz and f2Hz must be finite, positive and different"))
}
