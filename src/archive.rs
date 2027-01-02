//! Names and locations of Earth orientation and space weather files.
use crate::error::{engine_error, enum_arg, to_plain_js, type_error};
use sidereon_core::data::{
    self, ArchiveCompression, ArchiveProtocol,
    EarthOrientationProduct as CoreEarthOrientationProduct, SpaceWeatherProduct,
};
use wasm_bindgen::prelude::*;

/// Earth-orientation and leap-second product served by the sans-IO data catalog.
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EarthOrientationProduct {
    /// IERS `finals2000A.all`: full IAU 2000A Bulletin A + B series with predictions.
    Finals2000AAll = 0,
    /// USNO `finals2000A.daily`: rolling daily IAU 2000A Bulletin A + B update.
    Finals2000ADaily = 1,
    /// IERS `finals.all`: full IAU 1980 (`dPsi`/`dEps`) Bulletin A + B series.
    FinalsAll = 2,
    /// IERS EOP 20 C04 (`eopc04.1962-now`): ITRF 2020 combined final series.
    Eop20C04 = 3,
    /// IERS EOP 14 C04 (`224_EOP_C04_14.62-NOW.IAU2000A224.txt`): archived ITRF 2014 series.
    Eop14C04 = 4,
    /// IERS `leap-seconds.list`: NTP-format leap-second table with SHA-1 checksum.
    IersLeapSecondsList = 5,
    /// IANA `leap-seconds.list`: IETF/IANA distribution with SHA-1 checksum.
    IanaLeapSecondsList = 6,
    /// IERS Bulletin C `Leap_Second.dat`.
    IersLeapSecondDat = 7,
    /// USNO `tai-utc.dat` (1961 linear drift through post-1972 leap steps).
    UsnoTaiUtcDat = 8,
}

impl From<EarthOrientationProduct> for CoreEarthOrientationProduct {
    fn from(product: EarthOrientationProduct) -> Self {
        match product {
            EarthOrientationProduct::Finals2000AAll => Self::Finals2000AAll,
            EarthOrientationProduct::Finals2000ADaily => Self::Finals2000ADaily,
            EarthOrientationProduct::FinalsAll => Self::FinalsAll,
            EarthOrientationProduct::Eop20C04 => Self::Eop20C04,
            EarthOrientationProduct::Eop14C04 => Self::Eop14C04,
            EarthOrientationProduct::IersLeapSecondsList => Self::IersLeapSecondsList,
            EarthOrientationProduct::IanaLeapSecondsList => Self::IanaLeapSecondsList,
            EarthOrientationProduct::IersLeapSecondDat => Self::IersLeapSecondDat,
            EarthOrientationProduct::UsnoTaiUtcDat => Self::UsnoTaiUtcDat,
        }
    }
}

fn earth_orientation_product_from_core(
    product: CoreEarthOrientationProduct,
) -> Result<EarthOrientationProduct, JsValue> {
    match product {
        CoreEarthOrientationProduct::Finals2000AAll => Ok(EarthOrientationProduct::Finals2000AAll),
        CoreEarthOrientationProduct::Finals2000ADaily => {
            Ok(EarthOrientationProduct::Finals2000ADaily)
        }
        CoreEarthOrientationProduct::FinalsAll => Ok(EarthOrientationProduct::FinalsAll),
        CoreEarthOrientationProduct::Eop20C04 => Ok(EarthOrientationProduct::Eop20C04),
        CoreEarthOrientationProduct::Eop14C04 => Ok(EarthOrientationProduct::Eop14C04),
        CoreEarthOrientationProduct::IersLeapSecondsList => {
            Ok(EarthOrientationProduct::IersLeapSecondsList)
        }
        CoreEarthOrientationProduct::IanaLeapSecondsList => {
            Ok(EarthOrientationProduct::IanaLeapSecondsList)
        }
        CoreEarthOrientationProduct::IersLeapSecondDat => {
            Ok(EarthOrientationProduct::IersLeapSecondDat)
        }
        CoreEarthOrientationProduct::UsnoTaiUtcDat => Ok(EarthOrientationProduct::UsnoTaiUtcDat),
        _ => Err(engine_error(
            "the core returned an EarthOrientationProduct not exposed by this WASM interface",
        )),
    }
}

const EARTH_ORIENTATION_PRODUCTS: &[CoreEarthOrientationProduct] = &[
    CoreEarthOrientationProduct::Finals2000AAll,
    CoreEarthOrientationProduct::Finals2000ADaily,
    CoreEarthOrientationProduct::FinalsAll,
    CoreEarthOrientationProduct::Eop20C04,
    CoreEarthOrientationProduct::Eop14C04,
    CoreEarthOrientationProduct::IersLeapSecondsList,
    CoreEarthOrientationProduct::IanaLeapSecondsList,
    CoreEarthOrientationProduct::IersLeapSecondDat,
    CoreEarthOrientationProduct::UsnoTaiUtcDat,
];

fn parse_earth_orientation_product(product: f64) -> Result<CoreEarthOrientationProduct, JsValue> {
    enum_arg(
        product,
        "product",
        "EarthOrientationProduct",
        EARTH_ORIENTATION_PRODUCTS,
    )
}

/// Lower-case catalog code for an [`EarthOrientationProduct`].
#[wasm_bindgen(js_name = earthOrientationProductCode)]
pub fn earth_orientation_product_code(
    #[wasm_bindgen(unchecked_param_type = "EarthOrientationProduct")] product: f64,
) -> Result<String, JsValue> {
    Ok(parse_earth_orientation_product(product)?.code().to_owned())
}

/// Parse a lower-case catalog code into an [`EarthOrientationProduct`], or `undefined`.
#[wasm_bindgen(js_name = earthOrientationProductFromCode)]
pub fn earth_orientation_product_from_code(
    code: &str,
) -> Result<Option<EarthOrientationProduct>, JsValue> {
    CoreEarthOrientationProduct::from_code(code)
        .map(earth_orientation_product_from_core)
        .transpose()
}

/// Filename for an [`EarthOrientationProduct`].
#[wasm_bindgen(js_name = earthOrientationFilename)]
pub fn earth_orientation_filename(
    #[wasm_bindgen(unchecked_param_type = "EarthOrientationProduct")] product: f64,
) -> Result<String, JsValue> {
    Ok(data::earth_orientation_filename(parse_earth_orientation_product(product)?).to_owned())
}

/// Official HTTPS URL for an [`EarthOrientationProduct`].
#[wasm_bindgen(js_name = earthOrientationArchiveUrl)]
pub fn earth_orientation_archive_url(
    #[wasm_bindgen(unchecked_param_type = "EarthOrientationProduct")] product: f64,
) -> Result<String, JsValue> {
    Ok(data::earth_orientation_archive_url(parse_earth_orientation_product(product)?).to_owned())
}

/// Relative cache path for an [`EarthOrientationProduct`].
#[wasm_bindgen(js_name = earthOrientationCacheRelpath)]
pub fn earth_orientation_cache_relpath(
    #[wasm_bindgen(unchecked_param_type = "EarthOrientationProduct")] product: f64,
) -> Result<String, JsValue> {
    Ok(data::earth_orientation_cache_relpath(
        parse_earth_orientation_product(product)?,
    ))
}

#[wasm_bindgen(typescript_custom_section)]
const ARCHIVE_TYPES: &str = r#"
export type ArchiveCompression = "gzip" | "unix_compress" | "none";
export type ArchiveProtocol = "http" | "https" | "ftp";

/** Where the files of a source are. */
export interface ArchiveSource {
  protocol: ArchiveProtocol;
  host: string;
  compression: ArchiveCompression;
  rootUrl: string;
}

/** `SW-All.csv` with the whole history and predictions, or `SW-Last5Years.csv`. */
export type SpaceWeatherProduct = "sw_all" | "sw_last5";
"#;

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SourceJs {
    protocol: &'static str,
    host: &'static str,
    compression: &'static str,
    root_url: &'static str,
}

impl SourceJs {
    pub(crate) fn new(
        protocol: ArchiveProtocol,
        host: &'static str,
        compression: ArchiveCompression,
        root_url: &'static str,
    ) -> Self {
        Self {
            protocol: protocol.as_str(),
            host,
            compression: compression.as_str(),
            root_url,
        }
    }
}

fn space_weather_product(code: &str) -> Result<SpaceWeatherProduct, JsValue> {
    SpaceWeatherProduct::from_code(code)
        .ok_or_else(|| type_error("product must be sw_all or sw_last5"))
}

/// The file name of a space weather product.
#[wasm_bindgen(js_name = spaceWeatherFilename)]
pub fn space_weather_filename(
    #[wasm_bindgen(unchecked_param_type = "SpaceWeatherProduct")] product: &str,
) -> Result<String, JsValue> {
    Ok(data::space_weather_filename(space_weather_product(product)?).to_owned())
}

/// The address of a space weather product.
#[wasm_bindgen(js_name = spaceWeatherArchiveUrl)]
pub fn space_weather_archive_url(
    #[wasm_bindgen(unchecked_param_type = "SpaceWeatherProduct")] product: &str,
) -> Result<String, JsValue> {
    Ok(data::space_weather_archive_url(space_weather_product(
        product,
    )?))
}

/// The path of a space weather product in the cache directory of the native packages.
#[wasm_bindgen(js_name = spaceWeatherCacheRelpath)]
pub fn space_weather_cache_relpath(
    #[wasm_bindgen(unchecked_param_type = "SpaceWeatherProduct")] product: &str,
) -> Result<String, JsValue> {
    Ok(data::space_weather_cache_relpath(space_weather_product(
        product,
    )?))
}

/// The source of the space weather products.
#[wasm_bindgen(js_name = spaceWeatherSource, unchecked_return_type = "ArchiveSource")]
pub fn space_weather_source() -> Result<JsValue, JsValue> {
    let entry = data::space_weather_source_entry();
    to_plain_js(
        &SourceJs::new(
            entry.protocol,
            entry.host,
            entry.compression,
            entry.root_url,
        ),
        "the product catalog",
    )
}
