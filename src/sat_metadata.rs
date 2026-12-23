//! IGS satellite metadata SINEX reader and dated satellite identity lookups
//! from `sidereon::sat_metadata`.

use std::cmp::Ordering;
use std::str::FromStr;

use serde::Serialize;
use serde_json::json;
use sidereon::sat_metadata::{
    CenterOfMass, Eccentricity, FrequencyChannel, MetadataEpoch as CoreMetadataEpoch, OrbitalSlot,
    PrnAssignment, PrnReassignment, RawBlock, SatMetadataError as CoreSatMetadataError,
    SatelliteIdentifier, SatelliteIdentity, SatelliteMass, SatelliteMetadata as CoreMetadata,
    SinexHeader, Svn as CoreSvn, Technique as CoreTechnique, TransmitPower,
    Validity as CoreValidity,
};
use sidereon_core::astro::passes::UtcInstant;
use sidereon_core::GnssSatelliteId;
use wasm_bindgen::prelude::*;

use crate::error::{engine_error, error_with_detail, type_error, u32_arg};
use crate::frames::Instant;
use crate::gnss::GnssSystem;

fn to_js<T: Serialize>(value: &T) -> Result<JsValue, JsValue> {
    value
        .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
        .map_err(|e| engine_error(format!("failed to serialize satellite metadata: {e}")))
}

fn parse_prn(token: &str) -> Result<GnssSatelliteId, JsValue> {
    GnssSatelliteId::from_str(token)
        .map_err(|e| type_error(&format!("invalid satellite token {token:?}: {e}")))
}

fn sat_metadata_error(error: CoreSatMetadataError) -> JsValue {
    let message = error.to_string();
    let detail = match error {
        CoreSatMetadataError::MissingHeader => json!({
            "kind": "MISSING_HEADER",
            "message": message,
        }),
        CoreSatMetadataError::InvalidHeader { field, reason } => json!({
            "kind": "INVALID_HEADER",
            "field": field,
            "reason": reason,
            "message": message,
        }),
        CoreSatMetadataError::InvalidLineStart { line } => json!({
            "kind": "INVALID_LINE_START",
            "line": line,
            "message": message,
        }),
        CoreSatMetadataError::UnexpectedControlLine { line } => json!({
            "kind": "UNEXPECTED_CONTROL_LINE",
            "line": line,
            "message": message,
        }),
        CoreSatMetadataError::DataOutsideBlock { line } => json!({
            "kind": "DATA_OUTSIDE_BLOCK",
            "line": line,
            "message": message,
        }),
        CoreSatMetadataError::MissingBlockName { line } => json!({
            "kind": "MISSING_BLOCK_NAME",
            "line": line,
            "message": message,
        }),
        CoreSatMetadataError::NestedBlock { line, open, found } => json!({
            "kind": "NESTED_BLOCK",
            "line": line,
            "open": open,
            "found": found,
            "message": message,
        }),
        CoreSatMetadataError::UnmatchedBlockEnd { line, found, open } => json!({
            "kind": "UNMATCHED_BLOCK_END",
            "line": line,
            "found": found,
            "open": open,
            "message": message,
        }),
        CoreSatMetadataError::UnterminatedBlock { line, block } => json!({
            "kind": "UNTERMINATED_BLOCK",
            "line": line,
            "block": block,
            "message": message,
        }),
        CoreSatMetadataError::DuplicateBlock { line, block } => json!({
            "kind": "DUPLICATE_BLOCK",
            "line": line,
            "block": block,
            "message": message,
        }),
        CoreSatMetadataError::MissingFooter => json!({
            "kind": "MISSING_FOOTER",
            "message": message,
        }),
        CoreSatMetadataError::ContentAfterFooter { line } => json!({
            "kind": "CONTENT_AFTER_FOOTER",
            "line": line,
            "message": message,
        }),
        CoreSatMetadataError::InvalidField {
            line,
            block,
            field,
            reason,
        } => json!({
            "kind": "INVALID_FIELD",
            "line": line,
            "block": block,
            "field": field,
            "reason": reason,
            "message": message,
        }),
        CoreSatMetadataError::OverlappingValidity {
            line,
            other_line,
            block,
        } => json!({
            "kind": "OVERLAPPING_VALIDITY",
            "line": line,
            "otherLine": other_line,
            "block": block,
            "message": message,
        }),
        CoreSatMetadataError::OverlappingPrn {
            line,
            other_line,
            prn,
        } => json!({
            "kind": "OVERLAPPING_PRN",
            "line": line,
            "otherLine": other_line,
            "prn": prn.to_string(),
            "message": message,
        }),
        CoreSatMetadataError::DuplicateIdentifier {
            line,
            other_line,
            field,
        } => json!({
            "kind": "DUPLICATE_IDENTIFIER",
            "line": line,
            "otherLine": other_line,
            "field": field,
            "message": message,
        }),
        CoreSatMetadataError::InvalidEpoch { reason } => json!({
            "kind": "INVALID_EPOCH",
            "reason": reason,
            "message": message,
        }),
        CoreSatMetadataError::InvalidSvn { reason } => json!({
            "kind": "INVALID_SVN",
            "reason": reason,
            "message": message,
        }),
        other => json!({
            "kind": "UNKNOWN",
            "message": other.to_string(),
        }),
    };
    error_with_detail("SatMetadataError", &message, &detail)
}

fn integer_u16(value: f64, reason: &'static str) -> Result<u16, CoreSatMetadataError> {
    if !value.is_finite() || value.fract() != 0.0 || value < 0.0 || value > f64::from(u16::MAX) {
        return Err(CoreSatMetadataError::InvalidEpoch { reason });
    }
    Ok(value as u16)
}

fn integer_u8(value: f64, reason: &'static str) -> Result<u8, CoreSatMetadataError> {
    if !value.is_finite() || value.fract() != 0.0 || value < 0.0 || value > f64::from(u8::MAX) {
        return Err(CoreSatMetadataError::InvalidEpoch { reason });
    }
    Ok(value as u8)
}

fn integer_u32(value: f64, reason: &'static str) -> Result<u32, CoreSatMetadataError> {
    if !value.is_finite() || value.fract() != 0.0 || value < 0.0 || value > f64::from(u32::MAX) {
        return Err(CoreSatMetadataError::InvalidEpoch { reason });
    }
    Ok(value as u32)
}

/// Space Vehicle Number: constellation plus three-digit spacecraft number
/// (`G074`, `R802`).
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Svn {
    pub(crate) inner: CoreSvn,
}

impl Svn {
    pub(crate) fn from_core(inner: CoreSvn) -> Self {
        Self { inner }
    }
}

#[wasm_bindgen]
impl Svn {
    /// Construct an SVN from a constellation and a number in `0..=999`.
    #[wasm_bindgen(constructor)]
    pub fn new(system: GnssSystem, number: f64) -> Result<Svn, JsValue> {
        if !number.is_finite()
            || number.fract() != 0.0
            || number < 0.0
            || number > f64::from(u16::MAX)
        {
            return Err(sat_metadata_error(CoreSatMetadataError::InvalidSvn {
                reason: "number outside 0..=999",
            }));
        }
        CoreSvn::new(system.into(), number as u16)
            .map(Self::from_core)
            .map_err(sat_metadata_error)
    }

    /// Parse a four-character SVN string such as `"G074"`.
    pub fn parse(text: &str) -> Result<Svn, JsValue> {
        CoreSvn::from_str(text)
            .map(Self::from_core)
            .map_err(sat_metadata_error)
    }

    /// Constellation of this spacecraft.
    #[wasm_bindgen(getter)]
    pub fn system(&self) -> GnssSystem {
        self.inner.system().into()
    }

    /// Spacecraft number after the constellation letter (`74` for `G074`).
    #[wasm_bindgen(getter)]
    pub fn number(&self) -> u16 {
        self.inner.number()
    }

    /// Four-character canonical representation (`"G074"`).
    #[wasm_bindgen(js_name = toString)]
    pub fn to_string_js(&self) -> String {
        self.inner.to_string()
    }

    /// Value equality comparison.
    pub fn equals(&self, other: &Svn) -> bool {
        self.inner == other.inner
    }

    /// Three-way ordering (`-1`, `0`, or `1`).
    pub fn compare(&self, other: &Svn) -> i32 {
        match self.inner.cmp(&other.inner) {
            Ordering::Less => -1,
            Ordering::Equal => 0,
            Ordering::Greater => 1,
        }
    }
}

/// UTC date and second-of-day in SINEX metadata form (`YYYY:DDD:SSSSS`).
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct MetadataEpoch {
    pub(crate) inner: CoreMetadataEpoch,
}

impl MetadataEpoch {
    pub(crate) fn from_core(inner: CoreMetadataEpoch) -> Self {
        Self { inner }
    }
}

#[wasm_bindgen]
impl MetadataEpoch {
    /// Construct an epoch from `year` (`1..=9999`), one-based `dayOfYear`, and
    /// `secondOfDay` (`0..=86400`).
    #[wasm_bindgen(constructor)]
    pub fn new(year: f64, day_of_year: f64, second_of_day: f64) -> Result<MetadataEpoch, JsValue> {
        let year = integer_u16(year, "year outside 1..=9999").map_err(sat_metadata_error)?;
        let day_of_year =
            integer_u16(day_of_year, "day of year outside the year").map_err(sat_metadata_error)?;
        let second_of_day =
            integer_u32(second_of_day, "second of day above 86400").map_err(sat_metadata_error)?;
        CoreMetadataEpoch::new(year, day_of_year, second_of_day)
            .map(Self::from_core)
            .map_err(sat_metadata_error)
    }

    /// Construct an epoch from a UTC calendar date and `secondOfDay` in `0..=86400`.
    #[wasm_bindgen(js_name = fromCalendar)]
    pub fn from_calendar(
        year: f64,
        month: f64,
        day: f64,
        second_of_day: f64,
    ) -> Result<MetadataEpoch, JsValue> {
        let year = integer_u16(year, "year outside 1..=9999").map_err(sat_metadata_error)?;
        let month = integer_u8(month, "no such calendar date").map_err(sat_metadata_error)?;
        let day = integer_u8(day, "no such calendar date").map_err(sat_metadata_error)?;
        let second_of_day =
            integer_u32(second_of_day, "second of day above 86400").map_err(sat_metadata_error)?;
        CoreMetadataEpoch::from_calendar(year, month, day, second_of_day)
            .map(Self::from_core)
            .map_err(sat_metadata_error)
    }

    /// Construct an epoch from an [`Instant`] (dropping any fractional second).
    #[wasm_bindgen(js_name = fromUtcInstant)]
    pub fn from_utc_instant(instant: &Instant) -> Result<MetadataEpoch, JsValue> {
        let utc = UtcInstant::from_unix_microseconds(instant.unix_micros());
        CoreMetadataEpoch::from_utc_instant(utc)
            .map(Self::from_core)
            .map_err(sat_metadata_error)
    }

    /// Parse a `YYYY:DDD:SSSSS` epoch string.
    pub fn parse(text: &str) -> Result<MetadataEpoch, JsValue> {
        CoreMetadataEpoch::from_str(text)
            .map(Self::from_core)
            .map_err(sat_metadata_error)
    }

    /// Convert to a UTC [`Instant`].
    #[wasm_bindgen(js_name = toUtcInstant)]
    pub fn to_utc_instant(&self) -> Instant {
        Instant {
            unix_micros: self.inner.to_utc_instant().unix_microseconds(),
        }
    }

    /// Four-digit year.
    #[wasm_bindgen(getter)]
    pub fn year(&self) -> u16 {
        self.inner.year()
    }

    /// One-based day of year.
    #[wasm_bindgen(getter, js_name = dayOfYear)]
    pub fn day_of_year(&self) -> u16 {
        self.inner.day_of_year()
    }

    /// Second of day in `0..=86399`.
    #[wasm_bindgen(getter, js_name = secondOfDay)]
    pub fn second_of_day(&self) -> u32 {
        self.inner.second_of_day()
    }

    /// Calendar date tuple `[year, month, day]`.
    #[wasm_bindgen(js_name = calendarDate, unchecked_return_type = "[number, number, number]")]
    pub fn calendar_date(&self) -> Result<JsValue, JsValue> {
        let (y, m, d) = self.inner.calendar_date();
        to_js(&(y, m, d))
    }

    /// Canonical `YYYY:DDD:SSSSS` string form.
    #[wasm_bindgen(js_name = toString)]
    pub fn to_string_js(&self) -> String {
        self.inner.to_string()
    }

    /// Value equality comparison.
    pub fn equals(&self, other: &MetadataEpoch) -> bool {
        self.inner == other.inner
    }

    /// Three-way chronological ordering (`-1`, `0`, or `1`).
    pub fn compare(&self, other: &MetadataEpoch) -> i32 {
        match self.inner.cmp(&other.inner) {
            Ordering::Less => -1,
            Ordering::Equal => 0,
            Ordering::Greater => 1,
        }
    }
}

/// Half-open validity interval `[start, end)` from a satellite metadata row.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Validity {
    inner: CoreValidity,
}

#[wasm_bindgen]
impl Validity {
    /// First epoch the row holds for (`Valid_From`), or `undefined` if open.
    #[wasm_bindgen(getter)]
    pub fn start(&self) -> Option<MetadataEpoch> {
        self.inner.start().map(MetadataEpoch::from_core)
    }

    /// First epoch the row no longer holds for (`Valid_To`), or `undefined` if open.
    #[wasm_bindgen(getter)]
    pub fn end(&self) -> Option<MetadataEpoch> {
        self.inner.end().map(MetadataEpoch::from_core)
    }

    /// Whether this half-open interval contains `epoch`.
    pub fn contains(&self, epoch: &MetadataEpoch) -> bool {
        self.inner.contains(epoch.inner)
    }

    /// Value equality comparison.
    pub fn equals(&self, other: &Validity) -> bool {
        self.inner == other.inner
    }
}

/// SINEX technique code of a `SATELLITE/ECCENTRICITY` row.
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Technique {
    /// `D`: DORIS.
    Doris,
    /// `L`: satellite laser ranging.
    Slr,
    /// `P`: GNSS.
    Gnss,
}

fn technique_label(technique: CoreTechnique) -> &'static str {
    match technique {
        CoreTechnique::Doris => "doris",
        CoreTechnique::Slr => "slr",
        CoreTechnique::Gnss => "gnss",
        _ => "unknown",
    }
}

/// SINEX single-letter technique code (`"D"`, `"L"`, or `"P"`).
#[wasm_bindgen(js_name = techniqueCode)]
pub fn technique_code(technique: Technique) -> String {
    match technique {
        Technique::Doris => "D",
        Technique::Slr => "L",
        Technique::Gnss => "P",
    }
    .to_string()
}

// ── serialized row mirrors ──────────────────────────────────────────────────

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ValidityJs {
    start: Option<String>,
    end: Option<String>,
}

impl From<CoreValidity> for ValidityJs {
    fn from(v: CoreValidity) -> Self {
        Self {
            start: v.start().map(|e| e.to_string()),
            end: v.end().map(|e| e.to_string()),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SinexHeaderJs<'a> {
    version: &'a str,
    file_agency: &'a str,
    created: Option<String>,
    data_agency: &'a str,
    data_start: Option<String>,
    data_end: Option<String>,
    line: &'a str,
}

impl<'a> From<&'a SinexHeader> for SinexHeaderJs<'a> {
    fn from(h: &'a SinexHeader) -> Self {
        Self {
            version: &h.version,
            file_agency: &h.file_agency,
            created: h.created.map(|e| e.to_string()),
            data_agency: &h.data_agency,
            data_start: h.data_start.map(|e| e.to_string()),
            data_end: h.data_end.map(|e| e.to_string()),
            line: &h.line,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SatelliteIdentifierJs<'a> {
    svn: String,
    cospar_id: Option<&'a str>,
    norad_id: Option<u32>,
    block: Option<&'a str>,
    comment: &'a str,
    line: usize,
}

impl<'a> From<&'a SatelliteIdentifier> for SatelliteIdentifierJs<'a> {
    fn from(row: &'a SatelliteIdentifier) -> Self {
        Self {
            svn: row.svn.to_string(),
            cospar_id: row.cospar_id.as_deref(),
            norad_id: row.norad_id,
            block: row.block.as_deref(),
            comment: &row.comment,
            line: row.line,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PrnAssignmentJs<'a> {
    svn: String,
    validity: ValidityJs,
    prn: String,
    comment: &'a str,
    line: usize,
}

impl<'a> From<&'a PrnAssignment> for PrnAssignmentJs<'a> {
    fn from(row: &'a PrnAssignment) -> Self {
        Self {
            svn: row.svn.to_string(),
            validity: ValidityJs::from(row.validity),
            prn: row.prn.to_string(),
            comment: &row.comment,
            line: row.line,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct OrbitalSlotJs<'a> {
    svn: String,
    validity: ValidityJs,
    plane: String,
    slot: &'a str,
    comment: &'a str,
    line: usize,
}

impl<'a> From<&'a OrbitalSlot> for OrbitalSlotJs<'a> {
    fn from(row: &'a OrbitalSlot) -> Self {
        Self {
            svn: row.svn.to_string(),
            validity: ValidityJs::from(row.validity),
            plane: row.plane.to_string(),
            slot: &row.slot,
            comment: &row.comment,
            line: row.line,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FrequencyChannelJs<'a> {
    svn: String,
    validity: ValidityJs,
    channel: i8,
    comment: &'a str,
    line: usize,
}

impl<'a> From<&'a FrequencyChannel> for FrequencyChannelJs<'a> {
    fn from(row: &'a FrequencyChannel) -> Self {
        Self {
            svn: row.svn.to_string(),
            validity: ValidityJs::from(row.validity),
            channel: row.channel,
            comment: &row.comment,
            line: row.line,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SatelliteMassJs<'a> {
    svn: String,
    validity: ValidityJs,
    mass_kg: f64,
    comment: &'a str,
    line: usize,
}

impl<'a> From<&'a SatelliteMass> for SatelliteMassJs<'a> {
    fn from(row: &'a SatelliteMass) -> Self {
        Self {
            svn: row.svn.to_string(),
            validity: ValidityJs::from(row.validity),
            mass_kg: row.mass_kg,
            comment: &row.comment,
            line: row.line,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CenterOfMassJs<'a> {
    svn: String,
    validity: ValidityJs,
    position_m: [f64; 3],
    comment: &'a str,
    line: usize,
}

impl<'a> From<&'a CenterOfMass> for CenterOfMassJs<'a> {
    fn from(row: &'a CenterOfMass) -> Self {
        Self {
            svn: row.svn.to_string(),
            validity: ValidityJs::from(row.validity),
            position_m: row.position_m,
            comment: &row.comment,
            line: row.line,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct EccentricityJs<'a> {
    svn: String,
    equipment: &'a str,
    technique: &'static str,
    position_m: [f64; 3],
    comment: &'a str,
    line: usize,
}

impl<'a> From<&'a Eccentricity> for EccentricityJs<'a> {
    fn from(row: &'a Eccentricity) -> Self {
        Self {
            svn: row.svn.to_string(),
            equipment: &row.equipment,
            technique: technique_label(row.technique),
            position_m: row.position_m,
            comment: &row.comment,
            line: row.line,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TransmitPowerJs<'a> {
    svn: String,
    validity: ValidityJs,
    power_w: u16,
    comment: &'a str,
    line: usize,
}

impl<'a> From<&'a TransmitPower> for TransmitPowerJs<'a> {
    fn from(row: &'a TransmitPower) -> Self {
        Self {
            svn: row.svn.to_string(),
            validity: ValidityJs::from(row.validity),
            power_w: row.power_w,
            comment: &row.comment,
            line: row.line,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RawBlockJs<'a> {
    name: &'a str,
    title: &'a str,
    line: usize,
    lines: &'a [String],
}

impl<'a> From<&'a RawBlock> for RawBlockJs<'a> {
    fn from(row: &'a RawBlock) -> Self {
        Self {
            name: &row.name,
            title: &row.title,
            line: row.line,
            lines: &row.lines,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PrnReassignmentJs {
    prn: String,
    epoch: String,
    from_svn: String,
    from_end: String,
    to_svn: String,
}

impl From<&PrnReassignment> for PrnReassignmentJs {
    fn from(change: &PrnReassignment) -> Self {
        Self {
            prn: change.prn.to_string(),
            epoch: change.epoch.to_string(),
            from_svn: change.from_svn.to_string(),
            from_end: change.from_end.to_string(),
            to_svn: change.to_svn.to_string(),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SatelliteIdentityJs {
    svn: String,
    prn: Option<String>,
    cospar_id: Option<String>,
    norad_id: Option<u32>,
    block: Option<String>,
    launch_date: Option<String>,
    decommission_epoch: Option<String>,
    mass_kg: Option<f64>,
    tx_power_w: Option<u16>,
    frequency_channel: Option<i8>,
}

impl From<SatelliteIdentity> for SatelliteIdentityJs {
    fn from(id: SatelliteIdentity) -> Self {
        Self {
            svn: id.svn.to_string(),
            prn: id.prn.map(|p| p.to_string()),
            cospar_id: id.cospar_id,
            norad_id: id.norad_id,
            block: id.block,
            launch_date: id.launch_date.map(|e| e.to_string()),
            decommission_epoch: id.decommission_epoch.map(|e| e.to_string()),
            mass_kg: id.mass_kg,
            tx_power_w: id.tx_power_w,
            frequency_channel: id.frequency_channel,
        }
    }
}

/// Parsed IGS satellite metadata SINEX file (`igs_satellite_metadata.snx`).
#[wasm_bindgen]
#[derive(Clone, PartialEq)]
pub struct SatelliteMetadata {
    pub(crate) inner: CoreMetadata,
}

#[wasm_bindgen]
impl SatelliteMetadata {
    /// Parse an IGS satellite metadata SINEX document.
    pub fn parse(text: &str) -> Result<SatelliteMetadata, JsValue> {
        CoreMetadata::parse(text)
            .map(|inner| Self { inner })
            .map_err(sat_metadata_error)
    }

    /// `%=SNX` header line fields.
    #[wasm_bindgen(getter, unchecked_return_type = "SinexHeader")]
    pub fn header(&self) -> Result<JsValue, JsValue> {
        to_js(&SinexHeaderJs::from(self.inner.header()))
    }

    /// `SATELLITE/IDENTIFIER` rows in file order.
    #[wasm_bindgen(getter, unchecked_return_type = "SatelliteIdentifier[]")]
    pub fn identifiers(&self) -> Result<JsValue, JsValue> {
        let rows: Vec<_> = self
            .inner
            .identifiers()
            .iter()
            .map(SatelliteIdentifierJs::from)
            .collect();
        to_js(&rows)
    }

    /// `SATELLITE/PLANE` rows in file order.
    #[wasm_bindgen(getter, js_name = orbitalSlots, unchecked_return_type = "OrbitalSlot[]")]
    pub fn orbital_slots(&self) -> Result<JsValue, JsValue> {
        let rows: Vec<_> = self
            .inner
            .orbital_slots()
            .iter()
            .map(OrbitalSlotJs::from)
            .collect();
        to_js(&rows)
    }

    /// `SATELLITE/PRN` rows in file order.
    #[wasm_bindgen(getter, js_name = prnAssignments, unchecked_return_type = "PrnAssignment[]")]
    pub fn prn_assignments(&self) -> Result<JsValue, JsValue> {
        let rows: Vec<_> = self
            .inner
            .prn_assignments()
            .iter()
            .map(PrnAssignmentJs::from)
            .collect();
        to_js(&rows)
    }

    /// `SATELLITE/FREQUENCY_CHANNEL` rows in file order.
    #[wasm_bindgen(getter, js_name = frequencyChannels, unchecked_return_type = "FrequencyChannel[]")]
    pub fn frequency_channels(&self) -> Result<JsValue, JsValue> {
        let rows: Vec<_> = self
            .inner
            .frequency_channels()
            .iter()
            .map(FrequencyChannelJs::from)
            .collect();
        to_js(&rows)
    }

    /// `SATELLITE/MASS` rows in file order.
    #[wasm_bindgen(getter, unchecked_return_type = "SatelliteMass[]")]
    pub fn masses(&self) -> Result<JsValue, JsValue> {
        let rows: Vec<_> = self
            .inner
            .masses()
            .iter()
            .map(SatelliteMassJs::from)
            .collect();
        to_js(&rows)
    }

    /// `SATELLITE/COM` rows in file order.
    #[wasm_bindgen(getter, js_name = centersOfMass, unchecked_return_type = "CenterOfMass[]")]
    pub fn centers_of_mass(&self) -> Result<JsValue, JsValue> {
        let rows: Vec<_> = self
            .inner
            .centers_of_mass()
            .iter()
            .map(CenterOfMassJs::from)
            .collect();
        to_js(&rows)
    }

    /// `SATELLITE/ECCENTRICITY` rows in file order.
    #[wasm_bindgen(getter, unchecked_return_type = "Eccentricity[]")]
    pub fn eccentricities(&self) -> Result<JsValue, JsValue> {
        let rows: Vec<_> = self
            .inner
            .eccentricities()
            .iter()
            .map(EccentricityJs::from)
            .collect();
        to_js(&rows)
    }

    /// `SATELLITE/TX_POWER` rows in file order.
    #[wasm_bindgen(getter, js_name = transmitPowers, unchecked_return_type = "TransmitPower[]")]
    pub fn transmit_powers(&self) -> Result<JsValue, JsValue> {
        let rows: Vec<_> = self
            .inner
            .transmit_powers()
            .iter()
            .map(TransmitPowerJs::from)
            .collect();
        to_js(&rows)
    }

    /// Unmodelled blocks retained verbatim in file order.
    #[wasm_bindgen(getter, js_name = otherBlocks, unchecked_return_type = "RawBlock[]")]
    pub fn other_blocks(&self) -> Result<JsValue, JsValue> {
        let rows: Vec<_> = self
            .inner
            .other_blocks()
            .iter()
            .map(RawBlockJs::from)
            .collect();
        to_js(&rows)
    }

    /// `SATELLITE/IDENTIFIER` row for `svn`, or `null`.
    #[wasm_bindgen(unchecked_return_type = "SatelliteIdentifier | null")]
    pub fn identifier(&self, svn: &Svn) -> Result<JsValue, JsValue> {
        match self.inner.identifier(svn.inner) {
            Some(row) => to_js(&SatelliteIdentifierJs::from(row)),
            None => Ok(JsValue::NULL),
        }
    }

    /// Satellite COSPAR ID, or `undefined`.
    #[wasm_bindgen(js_name = cosparId)]
    pub fn cospar_id(&self, svn: &Svn) -> Option<String> {
        self.inner.cospar_id(svn.inner).map(ToOwned::to_owned)
    }

    /// Satellite catalog (NORAD) number, or `undefined`.
    #[wasm_bindgen(js_name = noradId)]
    pub fn norad_id(&self, svn: &Svn) -> Option<u32> {
        self.inner.norad_id(svn.inner)
    }

    /// Satellite block type, or `undefined`.
    pub fn block(&self, svn: &Svn) -> Option<String> {
        self.inner.block(svn.inner).map(ToOwned::to_owned)
    }

    /// SVN matching a catalog (NORAD) number, or `undefined`.
    #[wasm_bindgen(js_name = svnForNoradId)]
    pub fn svn_for_norad_id(&self, norad_id: f64) -> Result<Option<Svn>, JsValue> {
        let norad_id = u32_arg(norad_id, "noradId")?;
        Ok(self.inner.svn_for_norad_id(norad_id).map(Svn::from_core))
    }

    /// SVN matching a COSPAR ID, or `undefined`.
    #[wasm_bindgen(js_name = svnForCosparId)]
    pub fn svn_for_cospar_id(&self, cospar_id: &str) -> Option<Svn> {
        self.inner.svn_for_cospar_id(cospar_id).map(Svn::from_core)
    }

    /// Launch date parsed from the `SATELLITE/IDENTIFIER` comment, or `undefined`.
    #[wasm_bindgen(js_name = launchDate)]
    pub fn launch_date(&self, svn: &Svn) -> Option<MetadataEpoch> {
        self.inner
            .launch_date(svn.inner)
            .map(MetadataEpoch::from_core)
    }

    /// End epoch of the satellite's latest closed PRN assignment, or `undefined`.
    #[wasm_bindgen(js_name = decommissionEpoch)]
    pub fn decommission_epoch(&self, svn: &Svn) -> Option<MetadataEpoch> {
        self.inner
            .decommission_epoch(svn.inner)
            .map(MetadataEpoch::from_core)
    }

    /// PRN token held by `svn` at `epoch`, or `undefined`.
    #[wasm_bindgen(js_name = prnAt)]
    pub fn prn_at(&self, svn: &Svn, epoch: &MetadataEpoch) -> Option<String> {
        self.inner
            .prn_at(svn.inner, epoch.inner)
            .map(|p| p.to_string())
    }

    /// SVN holding `prn` at `epoch`, or `undefined`.
    #[wasm_bindgen(js_name = svnAt)]
    pub fn svn_at(&self, prn: &str, epoch: &MetadataEpoch) -> Result<Option<Svn>, JsValue> {
        let prn = parse_prn(prn)?;
        Ok(self.inner.svn_at(prn, epoch.inner).map(Svn::from_core))
    }

    /// Validity interval of the `SATELLITE/PRN` row active for `prn` at `epoch`, or `undefined`.
    #[wasm_bindgen(js_name = prnValidityAt)]
    pub fn prn_validity_at(
        &self,
        prn: &str,
        epoch: &MetadataEpoch,
    ) -> Result<Option<Validity>, JsValue> {
        let prn = parse_prn(prn)?;
        Ok(self
            .inner
            .prn_assignments()
            .iter()
            .find(|row| row.prn == prn && row.validity.contains(epoch.inner))
            .map(|row| Validity {
                inner: row.validity,
            }))
    }

    /// Every PRN assignment row for `prn`, earliest first.
    #[wasm_bindgen(js_name = prnHistory, unchecked_return_type = "PrnAssignment[]")]
    pub fn prn_history(&self, prn: &str) -> Result<JsValue, JsValue> {
        let prn = parse_prn(prn)?;
        let rows: Vec<_> = self
            .inner
            .prn_history(prn)
            .into_iter()
            .map(PrnAssignmentJs::from)
            .collect();
        to_js(&rows)
    }

    /// Every change of the satellite behind a PRN in `[start, end)`.
    #[wasm_bindgen(js_name = prnReassignments, unchecked_return_type = "PrnReassignment[]")]
    pub fn prn_reassignments(
        &self,
        start: &MetadataEpoch,
        end: &MetadataEpoch,
    ) -> Result<JsValue, JsValue> {
        let rows: Vec<_> = self
            .inner
            .prn_reassignments(start.inner, end.inner)
            .iter()
            .map(PrnReassignmentJs::from)
            .collect();
        to_js(&rows)
    }

    /// Orbital plane and slot row for `svn` at `epoch`, or `null`.
    #[wasm_bindgen(js_name = orbitalSlotAt, unchecked_return_type = "OrbitalSlot | null")]
    pub fn orbital_slot_at(&self, svn: &Svn, epoch: &MetadataEpoch) -> Result<JsValue, JsValue> {
        match self.inner.orbital_slot_at(svn.inner, epoch.inner) {
            Some(row) => to_js(&OrbitalSlotJs::from(row)),
            None => Ok(JsValue::NULL),
        }
    }

    /// GLONASS frequency channel number for `svn` at `epoch`, or `undefined`.
    #[wasm_bindgen(js_name = frequencyChannelAt)]
    pub fn frequency_channel_at(&self, svn: &Svn, epoch: &MetadataEpoch) -> Option<i8> {
        self.inner.frequency_channel_at(svn.inner, epoch.inner)
    }

    /// Satellite mass in kilograms for `svn` at `epoch`, or `undefined`.
    #[wasm_bindgen(js_name = massKgAt)]
    pub fn mass_kg_at(&self, svn: &Svn, epoch: &MetadataEpoch) -> Option<f64> {
        self.inner.mass_kg_at(svn.inner, epoch.inner)
    }

    /// Satellite centre of mass `[x, y, z]` in metres for `svn` at `epoch`, or `undefined`.
    #[wasm_bindgen(js_name = centerOfMassAt)]
    pub fn center_of_mass_at(&self, svn: &Svn, epoch: &MetadataEpoch) -> Option<Vec<f64>> {
        self.inner
            .center_of_mass_at(svn.inner, epoch.inner)
            .map(|p| p.to_vec())
    }

    /// Satellite total transmit power in watts for `svn` at `epoch`, or `undefined`.
    #[wasm_bindgen(js_name = txPowerWAt)]
    pub fn tx_power_w_at(&self, svn: &Svn, epoch: &MetadataEpoch) -> Option<u16> {
        self.inner.tx_power_w_at(svn.inner, epoch.inner)
    }

    /// Every `SATELLITE/ECCENTRICITY` row of `svn` in file order.
    #[wasm_bindgen(js_name = eccentricitiesOf, unchecked_return_type = "Eccentricity[]")]
    pub fn eccentricities_of(&self, svn: &Svn) -> Result<JsValue, JsValue> {
        let rows: Vec<_> = self
            .inner
            .eccentricities_of(svn.inner)
            .map(EccentricityJs::from)
            .collect();
        to_js(&rows)
    }

    /// Full dated identity summary of `svn` at `epoch`, or `null`.
    #[wasm_bindgen(js_name = identityAt, unchecked_return_type = "SatelliteIdentity | null")]
    pub fn identity_at(&self, svn: &Svn, epoch: &MetadataEpoch) -> Result<JsValue, JsValue> {
        match self.inner.identity_at(svn.inner, epoch.inner) {
            Some(id) => to_js(&SatelliteIdentityJs::from(id)),
            None => Ok(JsValue::NULL),
        }
    }

    /// Full dated identity summary of the satellite holding `prn` at `epoch`, or `null`.
    #[wasm_bindgen(js_name = identityForPrnAt, unchecked_return_type = "SatelliteIdentity | null")]
    pub fn identity_for_prn_at(
        &self,
        prn: &str,
        epoch: &MetadataEpoch,
    ) -> Result<JsValue, JsValue> {
        let prn = parse_prn(prn)?;
        match self.inner.identity_for_prn_at(prn, epoch.inner) {
            Some(id) => to_js(&SatelliteIdentityJs::from(id)),
            None => Ok(JsValue::NULL),
        }
    }

    /// Every satellite holding a PRN at `epoch`, ordered by PRN.
    #[wasm_bindgen(js_name = satellitesAt, unchecked_return_type = "SatelliteIdentity[]")]
    pub fn satellites_at(&self, epoch: &MetadataEpoch) -> Result<JsValue, JsValue> {
        let rows: Vec<_> = self
            .inner
            .satellites_at(epoch.inner)
            .into_iter()
            .map(SatelliteIdentityJs::from)
            .collect();
        to_js(&rows)
    }

    /// Value equality comparison.
    pub fn equals(&self, other: &SatelliteMetadata) -> bool {
        self.inner == other.inner
    }
}

/// Convenience entry point matching [`SatelliteMetadata.parse`].
#[wasm_bindgen(js_name = parseSatMetadata)]
pub fn parse_sat_metadata(text: &str) -> Result<SatelliteMetadata, JsValue> {
    SatelliteMetadata::parse(text)
}

#[wasm_bindgen(typescript_custom_section)]
const TS_SAT_METADATA: &str = r#"
export interface MetadataValidityRange {
    start: string | null;
    end: string | null;
}

export interface SinexHeader {
    version: string;
    fileAgency: string;
    created: string | null;
    dataAgency: string;
    dataStart: string | null;
    dataEnd: string | null;
    line: string;
}

export interface SatelliteIdentifier {
    svn: string;
    cosparId: string | null;
    noradId: number | null;
    block: string | null;
    comment: string;
    line: number;
}

export interface PrnAssignment {
    svn: string;
    validity: MetadataValidityRange;
    prn: string;
    comment: string;
    line: number;
}

export interface OrbitalSlot {
    svn: string;
    validity: MetadataValidityRange;
    plane: string;
    slot: string;
    comment: string;
    line: number;
}

export interface FrequencyChannel {
    svn: string;
    validity: MetadataValidityRange;
    channel: number;
    comment: string;
    line: number;
}

export interface SatelliteMass {
    svn: string;
    validity: MetadataValidityRange;
    massKg: number;
    comment: string;
    line: number;
}

export interface CenterOfMass {
    svn: string;
    validity: MetadataValidityRange;
    positionM: [number, number, number];
    comment: string;
    line: number;
}

export type TechniqueLabel = "doris" | "slr" | "gnss";

export interface Eccentricity {
    svn: string;
    equipment: string;
    technique: TechniqueLabel;
    positionM: [number, number, number];
    comment: string;
    line: number;
}

export interface TransmitPower {
    svn: string;
    validity: MetadataValidityRange;
    powerW: number;
    comment: string;
    line: number;
}

export interface RawBlock {
    name: string;
    title: string;
    line: number;
    lines: string[];
}

export interface PrnReassignment {
    prn: string;
    epoch: string;
    fromSvn: string;
    fromEnd: string;
    toSvn: string;
}

export interface SatelliteIdentity {
    svn: string;
    prn: string | null;
    cosparId: string | null;
    noradId: number | null;
    block: string | null;
    launchDate: string | null;
    decommissionEpoch: string | null;
    massKg: number | null;
    txPowerW: number | null;
    frequencyChannel: number | null;
}

export type SatMetadataErrorDetail =
    | { kind: "MISSING_HEADER"; message: string }
    | { kind: "INVALID_HEADER"; field: string; reason: string; message: string }
    | { kind: "INVALID_LINE_START"; line: number; message: string }
    | { kind: "UNEXPECTED_CONTROL_LINE"; line: number; message: string }
    | { kind: "DATA_OUTSIDE_BLOCK"; line: number; message: string }
    | { kind: "MISSING_BLOCK_NAME"; line: number; message: string }
    | { kind: "NESTED_BLOCK"; line: number; open: string; found: string; message: string }
    | { kind: "UNMATCHED_BLOCK_END"; line: number; found: string; open: string | null; message: string }
    | { kind: "UNTERMINATED_BLOCK"; line: number; block: string; message: string }
    | { kind: "DUPLICATE_BLOCK"; line: number; block: string; message: string }
    | { kind: "MISSING_FOOTER"; message: string }
    | { kind: "CONTENT_AFTER_FOOTER"; line: number; message: string }
    | { kind: "INVALID_FIELD"; line: number; block: string; field: string; reason: string; message: string }
    | { kind: "OVERLAPPING_VALIDITY"; line: number; otherLine: number; block: string; message: string }
    | { kind: "OVERLAPPING_PRN"; line: number; otherLine: number; prn: string; message: string }
    | { kind: "DUPLICATE_IDENTIFIER"; line: number; otherLine: number; field: string; message: string }
    | { kind: "INVALID_EPOCH"; reason: string; message: string }
    | { kind: "INVALID_SVN"; reason: string; message: string };

export interface SatMetadataError extends Error {
    readonly name: "SatMetadataError";
    readonly detail: SatMetadataErrorDetail;
}
"#;
