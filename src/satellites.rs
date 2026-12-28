//! What the calls take as a satellite for SGP4, and the lines and catalog numbers of
//! two-line element sets.

use wasm_bindgen::prelude::*;

use sidereon::sgp4::Satellite;
use sidereon::tle::{self, TlePolicy};

use crate::error::u32_arg;
use crate::handles::copy_of;
use crate::sgp4::Sgp4Satellite;
use crate::sgp4_error::tle_error;

#[wasm_bindgen(typescript_custom_section)]
const TS_SATELLITES: &str = r#"
/** A satellite for SGP4. The calls copy it, and the caller frees it. */
export type Sgp4SatelliteInput = Tle | Sgp4Satellite;
"#;

/// The satellite of a `Tle` or an `Sgp4Satellite`, whose handle stays with the caller.
pub(crate) fn satellite_of(value: &JsValue, label: &str) -> Result<Satellite, JsValue> {
    copy_of::<Sgp4Satellite>(value, label, "a Tle or an Sgp4Satellite", "satellite")
        .map(|satellite| satellite.satellite)
}

/// The satellites of a list. An error names the index of the one it is about.
pub(crate) fn satellites_of(values: &[JsValue]) -> Result<Vec<Satellite>, JsValue> {
    values
        .iter()
        .enumerate()
        .map(|(index, value)| satellite_of(value, &format!("satellites[{index}]")))
        .collect()
}

/// The catalog number of a satellite as text: the field of its lines, or the number of its
/// elements. Empty for elements without one.
pub(crate) fn catalog_number_text(satellite: &Satellite) -> String {
    tle::parse_with_policy(satellite.line1(), satellite.line2(), TlePolicy::Lenient)
        .map(|parsed| parsed.elements.catalog_number)
        .unwrap_or_else(|_| {
            satellite
                .elements()
                .catalog_number
                .map_or_else(String::new, |number| number.to_string())
        })
}

/// The two lines of a two-line element set with their checksums, from its elements. Throws
/// an `Error` for a value that its field cannot hold.
#[wasm_bindgen(js_name = encodeTle, unchecked_return_type = "[string, string]")]
pub fn encode_tle(
    #[wasm_bindgen(unchecked_param_type = "TleElements")] elements: JsValue,
) -> Result<Vec<String>, JsValue> {
    let elements = crate::celestrak::tle_elements(elements)?;
    let (line1, line2) = tle::encode(&elements).map_err(tle_error)?;
    Ok(vec![line1, line2])
}

/// The checksum of columns 1 to 68 of a line of a two-line element set, which column 69
/// states: the sum of the digits and of 1 for each minus sign, modulo 10.
#[wasm_bindgen(js_name = tleLineChecksum)]
pub fn tle_line_checksum(line: &str) -> u8 {
    tle::line_checksum(line)
}

/// The five characters of a catalog number in a two-line element set: digits up to 99999,
/// and a letter with four digits up to 339999. Throws an `Error` for a larger number.
#[wasm_bindgen(js_name = encodeTleCatalogNumber)]
pub fn encode_tle_catalog_number(catalog_number: f64) -> Result<String, JsValue> {
    tle::encode_catalog_number(u32_arg(catalog_number, "catalogNumber")?).map_err(tle_error)
}

/// The catalog number of the five characters of a two-line element set.
#[wasm_bindgen(js_name = decodeTleCatalogNumber)]
pub fn decode_tle_catalog_number(field: &str) -> Result<u32, JsValue> {
    tle::decode_catalog_number(field).map_err(tle_error)
}
