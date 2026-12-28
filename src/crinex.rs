//! Compact RINEX (Hatanaka) observation-file decoding and encoding. Mirrors the
//! core `rinex::crinex` surface: decode CRINEX text back to plain RINEX OBS text,
//! and encode plain RINEX OBS text into a CRINEX stream.

use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

use sidereon_core::rinex::crinex::{
    decode as core_decode, decode_to as core_decode_to, encode_crinex as core_encode_crinex,
    encode_stream, parse_stream, CrinexVersion, EpochRecord, ObsEpoch, ObsStream, SatRecord,
};

use crate::error::{engine_error, range_error, to_plain_js, type_error, utf8_text};

#[wasm_bindgen(typescript_custom_section)]
const TYPES: &str = r#"
/** The values of one satellite at one epoch of a Compact RINEX file. */
export interface CrinexSatellite {
  /** The token of the epoch line. */
  satellite: string;
  /** In thousandths, as the file holds them, in the order of the header. `null` for a blank field. */
  values: Array<number | null>;
  /** The loss-of-lock and signal-strength characters, two for each value. */
  flags: string;
}

/** An epoch with observations. */
export interface CrinexEpoch {
  kind: "observations";
  /** The whole epoch line with its list of satellites. */
  descriptor: string;
  satellites: CrinexSatellite[];
  /** The receiver clock offset as the integer the file holds. */
  clock?: number | null;
  /** The five digits that an epoch line of RINEX 4.02 has after the clock. */
  picoseconds?: string | null;
}

/** An event record with the lines that follow it. */
export interface CrinexEvent {
  kind: "event";
  descriptor: string;
  lines: string[];
}

/** A Compact RINEX file with its differences undone. */
export interface CrinexStream {
  /** 1 for RINEX 2 files, 3 for RINEX 3 and 4 files. */
  version: 1 | 3;
  /** The lines of the RINEX header through `END OF HEADER`. */
  header: string[];
  epochs: Array<CrinexEpoch | CrinexEvent>;
}
"#;

/// Decode Compact RINEX (Hatanaka) bytes into plain RINEX OBS text. Throws a
/// `TypeError` on non-UTF-8 input and an `Error` on a decode failure.
#[wasm_bindgen(js_name = decodeCrinex)]
pub fn decode_crinex(bytes: &[u8]) -> Result<String, JsValue> {
    let text = utf8_text(bytes, "CRINEX source")?;
    core_decode(&text).map_err(engine_error)
}

/// Decode Compact RINEX bytes into plain RINEX OBS lines (each without its
/// trailing newline). Throws a `TypeError` on non-UTF-8 input and an `Error` on
/// a decode failure.
#[wasm_bindgen(js_name = decodeCrinexLines)]
pub fn decode_crinex_lines(bytes: &[u8]) -> Result<Vec<String>, JsValue> {
    let text = utf8_text(bytes, "CRINEX source")?;
    let mut lines = Vec::new();
    core_decode_to(&text, |line| lines.push(line.to_owned())).map_err(engine_error)?;
    Ok(lines)
}

/// Alias of [`decodeCrinex`] for callers that read a file as bytes.
#[wasm_bindgen(js_name = loadCrinex)]
pub fn load_crinex(bytes: &[u8]) -> Result<String, JsValue> {
    decode_crinex(bytes)
}

/// Encode plain RINEX observation text into a Compact RINEX (Hatanaka) stream,
/// the inverse of [`decodeCrinex`]. RINEX 2 is emitted as CRINEX 1.0 and RINEX 3
/// as CRINEX 3.0, selected from the embedded `RINEX VERSION / TYPE` header. The
/// output is the canonical all-reset compression form, so it round-trips
/// (`decodeCrinex(encodeCrinex(rinex)) == rinex`) but is not byte-identical to an
/// arbitrary `RNX2CRX` stream. Throws an `Error` on malformed input. Delegates to
/// `sidereon_core::rinex::crinex::encode_crinex`.
#[wasm_bindgen(js_name = encodeCrinex)]
pub fn encode_crinex(rinex_text: &str) -> Result<String, JsValue> {
    core_encode_crinex(rinex_text).map_err(engine_error)
}

#[derive(Serialize, Deserialize)]
struct SatelliteJs {
    satellite: String,
    values: Vec<Option<i64>>,
    flags: String,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum RecordJs {
    Observations {
        descriptor: String,
        satellites: Vec<SatelliteJs>,
        clock: Option<i64>,
        picoseconds: Option<String>,
    },
    Event {
        descriptor: String,
        lines: Vec<String>,
    },
}

#[derive(Serialize)]
struct StreamJs {
    version: u8,
    header: Vec<String>,
    epochs: Vec<RecordJs>,
}

impl From<ObsStream> for StreamJs {
    fn from(stream: ObsStream) -> Self {
        Self {
            version: match stream.version {
                CrinexVersion::V1 => 1,
                CrinexVersion::V3 => 3,
            },
            header: stream.header,
            epochs: stream
                .epochs
                .into_iter()
                .map(|record| match record {
                    EpochRecord::Obs(epoch) => RecordJs::Observations {
                        descriptor: epoch.descriptor,
                        satellites: epoch
                            .sats
                            .into_iter()
                            .map(|satellite| SatelliteJs {
                                satellite: satellite.sv,
                                values: satellite.values,
                                flags: satellite.flags,
                            })
                            .collect(),
                        clock: epoch.clock,
                        picoseconds: epoch.picoseconds,
                    },
                    EpochRecord::Event { descriptor, lines } => {
                        RecordJs::Event { descriptor, lines }
                    }
                })
                .collect(),
        }
    }
}

#[derive(Deserialize)]
struct RecordInput {
    kind: String,
    descriptor: String,
    satellites: Option<Vec<SatelliteJs>>,
    clock: Option<i64>,
    picoseconds: Option<String>,
    lines: Option<Vec<String>>,
}

impl RecordInput {
    fn into_core(self, index: usize) -> Result<EpochRecord, JsValue> {
        let misplaced = |name: &str| {
            type_error(&format!(
                "epochs[{index}] is of the kind {:?}, which has no {name}",
                self.kind
            ))
        };
        let missing = |name: &str| type_error(&format!("epochs[{index}].{name} is required"));
        match self.kind.as_str() {
            "observations" => {
                if self.lines.is_some() {
                    return Err(misplaced("lines"));
                }
                let satellites = self.satellites.ok_or_else(|| missing("satellites"))?;
                Ok(EpochRecord::Obs(ObsEpoch {
                    descriptor: self.descriptor,
                    clock: self.clock,
                    picoseconds: self.picoseconds,
                    sats: satellites
                        .into_iter()
                        .map(|satellite| SatRecord {
                            sv: satellite.satellite,
                            values: satellite.values,
                            flags: satellite.flags,
                        })
                        .collect(),
                }))
            }
            "event" => {
                for (name, stated) in [
                    ("satellites", self.satellites.is_some()),
                    ("clock", self.clock.is_some()),
                    ("picoseconds", self.picoseconds.is_some()),
                ] {
                    if stated {
                        return Err(misplaced(name));
                    }
                }
                Ok(EpochRecord::Event {
                    lines: self.lines.ok_or_else(|| missing("lines"))?,
                    descriptor: self.descriptor,
                })
            }
            other => Err(type_error(&format!(
                "epochs[{index}].kind {other:?} is neither \"observations\" nor \"event\""
            ))),
        }
    }
}

#[derive(Deserialize)]
struct StreamInput {
    version: u8,
    header: Vec<String>,
    epochs: Vec<RecordInput>,
}

/// Read a Compact RINEX file as records: the header, and each epoch with the values of its
/// satellites. Throws a `TypeError` on non-UTF-8 input and an `Error` for malformed text.
#[wasm_bindgen(js_name = parseCrinexStream, unchecked_return_type = "CrinexStream")]
pub fn parse_crinex_stream(bytes: &[u8]) -> Result<JsValue, JsValue> {
    let text = utf8_text(bytes, "CRINEX source")?;
    let stream = parse_stream(&text).map_err(engine_error)?;
    to_plain_js(&StreamJs::from(stream), "CrinexStream")
}

/// Write records as Compact RINEX text.
///
/// Every value is written whole, without differences to the epoch before. The text is longer
/// than that of the usual tools and decodes to the same observation file. Throws a
/// `RangeError` for records that the format cannot hold.
#[wasm_bindgen(js_name = encodeCrinexStream)]
pub fn encode_crinex_stream(
    #[wasm_bindgen(unchecked_param_type = "CrinexStream")] stream: JsValue,
) -> Result<String, JsValue> {
    let input: StreamInput = crate::decode::from_value(stream)
        .map_err(|e| type_error(&format!("invalid Compact RINEX records: {e}")))?;
    let stream = ObsStream {
        version: match input.version {
            1 => CrinexVersion::V1,
            3 => CrinexVersion::V3,
            other => {
                return Err(range_error(&format!(
                    "version must be 1 or 3, found {other}"
                )))
            }
        },
        header: input.header,
        epochs: input
            .epochs
            .into_iter()
            .enumerate()
            .map(|(index, record)| record.into_core(index))
            .collect::<Result<_, _>>()?,
    };
    let text = encode_stream(&stream);
    let read = parse_stream(&text).map_err(|error| {
        range_error(&format!("Compact RINEX cannot hold these records: {error}"))
    })?;
    if read != stream {
        return Err(range_error(
            "Compact RINEX cannot hold these records: they read back with other values",
        ));
    }
    Ok(text)
}
