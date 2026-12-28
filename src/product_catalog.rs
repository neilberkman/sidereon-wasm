//! The catalog of the products of analysis centers, the candidates for a request and the
//! names and addresses of terrain tiles, space weather files and station observations.

use serde::Serialize;
use wasm_bindgen::prelude::*;

use sidereon_core::data::{
    self, AnalysisCenter, ArchiveCompression, ArchiveLayout, ArchiveProtocol, CenterCatalogEntry,
    CenterProductConvention, ProductDate, ProductFilenameKind, ProductSpec, ProductTypeConvention,
    SpaceWeatherProduct, UltraIssue,
};

use crate::data_distribution::{
    analysis_center, product_datetime_before, product_type, GnssProductIdentity,
};
use crate::error::{engine_error, i32_arg, to_plain_js, type_error, u32_arg, u8_arg};

#[wasm_bindgen(typescript_custom_section)]
const TS_PRODUCT_CATALOG: &str = r#"
/** The family of a product: orbits, clocks, broadcast navigation or ionosphere maps. */
export type ProductFamily = "sp3" | "clk" | "nav" | "ionex";

/** The date of a product, in the calendar of its file name. */
export interface ProductDate {
  year: number;
  month: number;
  day: number;
}

/** How the files of a product family are named. */
export interface ProductTypeConvention {
  family: ProductFamily;
  /** The code of the content in the file name, such as `"ORB"`. */
  contentCode: string;
  extension: string;
  /** `"nav"` for the names of navigation files, which state no sampling. */
  kind: "sampled" | "nav";
}

/** What a center offers of a product family. */
export interface CenterProductConvention {
  family: ProductFamily;
  /** The first part of the file name, such as `"IGS0OPSFIN"`. */
  token: string;
  /** The directories of the archive. */
  layout:
    | "gfz_rapid_week"
    | "gfz_ultra_week"
    | "gps_week"
    | "bkg_products_week"
    | "bkg_brdc_year_doy"
    | "bkg_obs_year_doy"
    | "aiub_code_mgex_year"
    | "aiub_code_year"
    | "aiub_code_root";
  span: string;
  defaultSample: string;
  compression: ArchiveCompression;
}

export type ArchiveCompression = "gzip" | "unix_compress" | "none";
export type ArchiveProtocol = "http" | "https" | "ftp";

/** A center of the product catalog. */
export interface CenterCatalogEntry {
  center: string;
  publisher: string;
  /** The days ahead that a predicted product of this center covers. */
  predictionHorizonDays: number | undefined;
  protocol: ArchiveProtocol;
  host: string;
  rootUrl: string;
  products: CenterProductConvention[];
  /** The times of the issues of a day as `HHMM`, empty for a center with one a day. */
  issues: string[];
}

/** A product that the catalog leaves out because no open archive offers it. */
export interface NoOpenMirrorProduct {
  center: string;
  family: string;
}

/** Where the files of a source are. */
export interface ArchiveSource {
  protocol: ArchiveProtocol;
  host: string;
  compression: ArchiveCompression;
  rootUrl: string;
}

/** One address of an orbit product with several issues a day. */
export interface UltraSp3Location {
  /** The rule that gave the name, such as `"primary_02D_15M"`. */
  pattern: string;
  span: string;
  sample: string;
  filename: string;
  url: string;
  compression: ArchiveCompression;
}

/** The south-west corner of a terrain tile of one degree, in whole degrees. */
export interface TerrainTileIndex {
  latIndex: number;
  lonIndex: number;
}

/** `SW-All.csv` with the whole history and predictions, or `SW-Last5Years.csv`. */
export type SpaceWeatherProduct = "sw_all" | "sw_last5";

/** The daily observation file of a station. */
export interface StationObservationFile {
  station: string;
  year: number;
  month: number;
  day: number;
  sample: string;
  filename: string;
  url: string;
  protocol: ArchiveProtocol;
}
"#;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TypeJs {
    family: &'static str,
    content_code: &'static str,
    extension: &'static str,
    kind: &'static str,
}

impl From<&ProductTypeConvention> for TypeJs {
    fn from(convention: &ProductTypeConvention) -> Self {
        Self {
            family: convention.product_type.code(),
            content_code: convention.content_code,
            extension: convention.extension,
            kind: match convention.kind {
                ProductFilenameKind::Sampled => "sampled",
                ProductFilenameKind::Nav => "nav",
            },
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ConventionJs {
    family: &'static str,
    token: &'static str,
    layout: &'static str,
    span: &'static str,
    default_sample: &'static str,
    compression: &'static str,
}

impl From<&CenterProductConvention> for ConventionJs {
    fn from(convention: &CenterProductConvention) -> Self {
        Self {
            family: convention.product_type.code(),
            token: convention.token,
            layout: match convention.layout {
                ArchiveLayout::GfzRapidWeek => "gfz_rapid_week",
                ArchiveLayout::GfzUltraWeek => "gfz_ultra_week",
                ArchiveLayout::GpsWeek => "gps_week",
                ArchiveLayout::BkgProductsWeek => "bkg_products_week",
                ArchiveLayout::BkgBrdcYearDoy => "bkg_brdc_year_doy",
                ArchiveLayout::BkgObsYearDoy => "bkg_obs_year_doy",
                ArchiveLayout::AiubCodeMgexYear => "aiub_code_mgex_year",
                ArchiveLayout::AiubCodeYear => "aiub_code_year",
                ArchiveLayout::AiubCodeRoot => "aiub_code_root",
            },
            span: convention.span,
            default_sample: convention.default_sample,
            compression: convention.compression.as_str(),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CenterJs {
    center: &'static str,
    publisher: &'static str,
    prediction_horizon_days: Option<u8>,
    protocol: &'static str,
    host: &'static str,
    root_url: &'static str,
    products: Vec<ConventionJs>,
    issues: &'static [&'static str],
}

impl From<&CenterCatalogEntry> for CenterJs {
    fn from(entry: &CenterCatalogEntry) -> Self {
        Self {
            center: entry.code,
            publisher: entry.center.publisher().code(),
            prediction_horizon_days: entry.center.prediction_horizon_days(),
            protocol: entry.protocol.as_str(),
            host: entry.host,
            root_url: entry.root_url,
            products: entry.products.iter().map(Into::into).collect(),
            issues: entry.issues,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SourceJs {
    protocol: &'static str,
    host: &'static str,
    compression: &'static str,
    root_url: &'static str,
}

impl SourceJs {
    fn new(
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

#[derive(Serialize)]
struct DateJs {
    year: i32,
    month: u8,
    day: u8,
}

impl From<ProductDate> for DateJs {
    fn from(date: ProductDate) -> Self {
        Self {
            year: date.year,
            month: date.month,
            day: date.day,
        }
    }
}

#[derive(Serialize)]
struct IssueJs {
    #[serde(flatten)]
    date: DateJs,
    issue: String,
}

impl From<UltraIssue> for IssueJs {
    fn from(issue: UltraIssue) -> Self {
        Self {
            date: issue.date.into(),
            issue: issue.issue,
        }
    }
}

fn plain<T: Serialize>(value: &T) -> Result<JsValue, JsValue> {
    to_plain_js(value, "the product catalog")
}

fn date_arg(year: f64, month: f64, day: f64) -> Result<ProductDate, JsValue> {
    ProductDate::new(
        i32_arg(year, "year")?,
        u8_arg(month, "month")?,
        u8_arg(day, "day")?,
    )
    .map_err(engine_error)
}

/// The codes of the analysis centers of the product catalog.
#[wasm_bindgen(js_name = analysisCenters)]
pub fn analysis_centers() -> Vec<String> {
    data::centers()
        .iter()
        .map(|center| center.code().to_owned())
        .collect()
}

/// The product catalog: every center with its archive, its products and its issues.
#[wasm_bindgen(js_name = productCatalog, unchecked_return_type = "CenterCatalogEntry[]")]
pub fn product_catalog() -> Result<JsValue, JsValue> {
    let entries: Vec<CenterJs> = data::catalog().iter().map(Into::into).collect();
    plain(&entries)
}

/// The product families of the catalog and how their files are named.
#[wasm_bindgen(js_name = productTypes, unchecked_return_type = "ProductTypeConvention[]")]
pub fn product_types() -> Result<JsValue, JsValue> {
    let types: Vec<TypeJs> = data::product_types().iter().map(Into::into).collect();
    plain(&types)
}

/// What a center offers of a product family. Throws where it offers none.
#[wasm_bindgen(js_name = productConvention, unchecked_return_type = "CenterProductConvention")]
pub fn product_convention(
    center: &str,
    #[wasm_bindgen(unchecked_param_type = "ProductFamily")] family: &str,
) -> Result<JsValue, JsValue> {
    let convention = data::product_convention(analysis_center(center)?, product_type(family)?)
        .map_err(engine_error)?;
    plain(&ConventionJs::from(convention))
}

/// The products that the catalog leaves out because no open archive offers them.
#[wasm_bindgen(js_name = noOpenMirrors, unchecked_return_type = "NoOpenMirrorProduct[]")]
pub fn no_open_mirrors() -> Result<JsValue, JsValue> {
    #[derive(Serialize)]
    struct ProductJs {
        center: &'static str,
        family: &'static str,
    }
    let products: Vec<ProductJs> = data::no_open_mirrors()
        .iter()
        .map(|product| ProductJs {
            center: product.center,
            family: product.product_type,
        })
        .collect();
    plain(&products)
}

/// Throws for a product of `noOpenMirrors`. A center that is in neither list is refused.
#[wasm_bindgen(js_name = requireOpenMirror)]
pub fn require_open_mirror(center: &str, family: &str) -> Result<(), JsValue> {
    data::open_mirror_code(center, family).map_err(engine_error)?;
    product_type(family)?;
    if data::no_open_mirrors()
        .iter()
        .any(|product| product.center == center)
    {
        return Ok(());
    }
    analysis_center(center).map(|_| ())
}

/// The present sampling of a product. `defaultSampleForDate` gives the one of a date.
#[wasm_bindgen(js_name = defaultSample)]
pub fn default_sample(
    center: &str,
    #[wasm_bindgen(unchecked_param_type = "ProductFamily")] family: &str,
) -> Result<String, JsValue> {
    data::default_sample(analysis_center(center)?, product_type(family)?)
        .map(str::to_owned)
        .map_err(engine_error)
}

/// The date of a day of a GPS week, 0 for Sunday to 6 for Saturday.
#[wasm_bindgen(js_name = productDateFromGpsWeek, unchecked_return_type = "ProductDate")]
pub fn product_date_from_gps_week(week: f64, day_of_week: f64) -> Result<JsValue, JsValue> {
    let date =
        ProductDate::from_gps_week_day(u32_arg(week, "week")?, u8_arg(day_of_week, "dayOfWeek")?)
            .map_err(engine_error)?;
    plain(&DateJs::from(date))
}

/// The GPS week of a date and its day in the week, 0 for Sunday to 6 for Saturday.
#[wasm_bindgen(js_name = productGpsWeek, unchecked_return_type = "{ week: number; dayOfWeek: number }")]
pub fn product_gps_week(year: f64, month: f64, day: f64) -> Result<JsValue, JsValue> {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct WeekJs {
        week: u32,
        day_of_week: u8,
    }
    let date = date_arg(year, month, day)?;
    plain(&WeekJs {
        week: date.gps_week().map_err(engine_error)?,
        day_of_week: date.gps_day_of_week().map_err(engine_error)?,
    })
}

fn issues_of(available: JsValue) -> Result<Option<Vec<UltraIssue>>, JsValue> {
    #[derive(serde::Deserialize)]
    #[serde(rename(deserialize = "record"))]
    struct Issue {
        year: i32,
        month: u8,
        day: u8,
        issue: String,
    }
    if available.is_undefined() || available.is_null() {
        return Ok(None);
    }
    let issues: Vec<Issue> = crate::decode::from_value(available)
        .map_err(|error| type_error(&format!("availableIssues: {error}")))?;
    issues
        .into_iter()
        .map(|issue| {
            ProductDate::new(issue.year, issue.month, issue.day)
                .and_then(|date| UltraIssue::new(date, &issue.issue))
                .map_err(engine_error)
        })
        .collect::<Result<_, _>>()
        .map(Some)
}

/// The issues of a center with several a day at or before `target`, the newest first: those
/// of the day of `target` and of the day before.
#[wasm_bindgen(js_name = ultraIssueCandidates, unchecked_return_type = "UltraIssue[]")]
pub fn ultra_issue_candidates(center: &str, target: &js_sys::Date) -> Result<JsValue, JsValue> {
    let issues =
        data::ultra_issue_candidates(analysis_center(center)?, product_datetime_before(target)?)
            .map_err(engine_error)?;
    let issues: Vec<IssueJs> = issues.into_iter().map(Into::into).collect();
    plain(&issues)
}

/// The latest issue of a center with several a day at or before `target`.
///
/// With `availableIssues` it is the latest of these. Throws where there is none.
#[wasm_bindgen(js_name = latestUltraIssue, unchecked_return_type = "UltraIssue")]
pub fn latest_ultra_issue(
    center: &str,
    target: &js_sys::Date,
    #[wasm_bindgen(unchecked_optional_param_type = "readonly UltraIssue[] | null")]
    available_issues: JsValue,
) -> Result<JsValue, JsValue> {
    let available = issues_of(available_issues)?;
    let issue = data::latest_ultra_issue(
        analysis_center(center)?,
        product_datetime_before(target)?,
        available.as_deref(),
    )
    .map_err(engine_error)?;
    plain(&IssueJs::from(issue))
}

/// The orbit product of the issue that `latestUltraIssue` gives.
#[wasm_bindgen(js_name = latestUltraSp3)]
pub fn latest_ultra_sp3(
    center: &str,
    target: &js_sys::Date,
    #[wasm_bindgen(unchecked_optional_param_type = "string | null")] sample: Option<String>,
    #[wasm_bindgen(unchecked_optional_param_type = "readonly UltraIssue[] | null")]
    available_issues: JsValue,
) -> Result<GnssProductIdentity, JsValue> {
    let available = issues_of(available_issues)?;
    let inner = data::latest_ops_ultra_sp3(
        analysis_center(center)?,
        product_datetime_before(target)?,
        sample.as_deref(),
        available.as_deref(),
    )
    .and_then(|product| product.identity())
    .map_err(engine_error)?;
    Ok(GnssProductIdentity { inner })
}

/// The addresses of the orbits of one issue, in the order in which to try them.
///
/// There is a second one where the archive has the issue in two samplings.
#[wasm_bindgen(js_name = ultraSp3Locations, unchecked_return_type = "UltraSp3Location[]")]
pub fn ultra_sp3_locations(
    center: &str,
    year: f64,
    month: f64,
    day: f64,
    issue: &str,
) -> Result<JsValue, JsValue> {
    #[derive(Serialize)]
    struct LocationJs {
        pattern: String,
        span: String,
        sample: String,
        filename: String,
        url: String,
        compression: &'static str,
    }
    let locations =
        data::ultra_sp3_locations(analysis_center(center)?, date_arg(year, month, day)?, issue)
            .map_err(engine_error)?;
    let locations: Vec<LocationJs> = locations
        .into_iter()
        .map(|location| LocationJs {
            pattern: location.pattern,
            span: location.span,
            sample: location.sample,
            filename: location.filename,
            url: location.url,
            compression: location.compression.as_str(),
        })
        .collect();
    plain(&locations)
}

/// The dates to try for the ionosphere map of a day, the newest first: the day itself and
/// `lookback` days before it.
///
/// For a center whose maps are named after the day they were predicted for, the dates are
/// moved by `predictedDayOffset`.
#[wasm_bindgen(js_name = gimDateCandidates, unchecked_return_type = "ProductDate[]")]
pub fn gim_date_candidates(
    center: &str,
    year: f64,
    month: f64,
    day: f64,
    lookback: f64,
) -> Result<JsValue, JsValue> {
    let dates = data::gim_date_candidates(
        analysis_center(center)?,
        date_arg(year, month, day)?,
        u32_arg(lookback, "lookback")?,
    )
    .map_err(engine_error)?;
    let dates: Vec<DateJs> = dates.into_iter().map(Into::into).collect();
    plain(&dates)
}

/// The days between the date of a request and the date in the name of a predicted
/// ionosphere map: 1 for `cod_prd2` and 0 for every other center.
#[wasm_bindgen(js_name = predictedDayOffset)]
pub fn predicted_day_offset(center: &str) -> Result<f64, JsValue> {
    Ok(data::predicted_day_offset(analysis_center(center)?) as f64)
}

/// The product that an identity states. The identity of a center with one issue a day names
/// the issue `0000`, which a product of this center does not take.
fn product_of(identity: &data::ProductIdentity) -> Result<ProductSpec, JsValue> {
    let center: AnalysisCenter = identity.analysis_center;
    let has_issues = data::center_catalog(center).is_some_and(|entry| !entry.issues.is_empty());
    ProductSpec::new(
        center,
        identity.family,
        identity.date,
        &identity.sample,
        identity.issue.as_deref().filter(|_| has_issues),
    )
    .map_err(engine_error)
}

/// The place of the first product in `candidates` whose file is in the text of an archive
/// listing, or `undefined`.
///
/// The candidates can be of any center and family, in the order of preference. A file counts
/// only with the exact name of the product. The call copies the handles; the caller frees
/// them. An empty list is refused.
#[wasm_bindgen(js_name = resolveFirstPublished)]
pub fn resolve_first_published(
    candidates: Vec<GnssProductIdentity>,
    #[wasm_bindgen(js_name = listingBody)] listing_body: &str,
) -> Result<Option<usize>, JsValue> {
    if candidates.is_empty() {
        return Err(type_error("candidates must not be empty"));
    }
    let products = candidates
        .iter()
        .map(|identity| product_of(&identity.inner))
        .collect::<Result<Vec<_>, _>>()?;
    let objects = data::parse_archive_listing(listing_body).map_err(engine_error)?;
    data::resolve_first_published(&products, &objects).map_err(engine_error)
}

/// The daily observation file of a station: its name and its address.
///
/// `station` is the identifier of nine characters, such as `"ESBC00DNK"`. The sampling is
/// `"30S"` where it is not stated.
#[wasm_bindgen(js_name = stationObservationFile, unchecked_return_type = "StationObservationFile")]
pub fn station_observation_file(
    station: &str,
    year: f64,
    month: f64,
    day: f64,
    sample: Option<String>,
) -> Result<JsValue, JsValue> {
    #[derive(Serialize)]
    struct FileJs {
        station: String,
        #[serde(flatten)]
        date: DateJs,
        sample: String,
        filename: String,
        url: String,
        protocol: &'static str,
    }
    let file = data::station_obs(station, date_arg(year, month, day)?, sample.as_deref())
        .map_err(engine_error)?;
    plain(&FileJs {
        filename: file.canonical_filename().map_err(engine_error)?,
        url: file.archive_url().map_err(engine_error)?,
        station: file.station,
        date: file.date.into(),
        sample: file.sample,
        protocol: data::station_obs_protocol().as_str(),
    })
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
    plain(&SourceJs::new(
        entry.protocol,
        entry.host,
        entry.compression,
        entry.root_url,
    ))
}

fn tile_arg(lat_index: f64, lon_index: f64) -> Result<(i32, i32), JsValue> {
    Ok((
        i32_arg(lat_index, "latIndex")?,
        i32_arg(lon_index, "lonIndex")?,
    ))
}

fn tile_to_js((lat_index, lon_index): (i32, i32)) -> Result<JsValue, JsValue> {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct TileJs {
        lat_index: i32,
        lon_index: i32,
    }
    plain(&TileJs {
        lat_index,
        lon_index,
    })
}

/// The terrain tile that contains a coordinate, by its south-west corner.
#[wasm_bindgen(js_name = terrainTileIndex, unchecked_return_type = "TerrainTileIndex")]
pub fn terrain_tile_index(lat_deg: f64, lon_deg: f64) -> Result<JsValue, JsValue> {
    tile_to_js(data::terrain_tile_index(lat_deg, lon_deg).map_err(engine_error)?)
}

/// The name of an SRTM tile in the Skadi archive, such as `"N36W107"`.
#[wasm_bindgen(js_name = skadiTileId)]
pub fn skadi_tile_id(lat_index: f64, lon_index: f64) -> Result<String, JsValue> {
    let (lat, lon) = tile_arg(lat_index, lon_index)?;
    data::skadi_tile_id(lat, lon).map_err(engine_error)
}

/// The tile that a name such as `"N36W107"` states.
#[wasm_bindgen(js_name = parseSkadiTileId, unchecked_return_type = "TerrainTileIndex")]
pub fn parse_skadi_tile_id(id: &str) -> Result<JsValue, JsValue> {
    tile_to_js(data::parse_skadi_tile_id(id).map_err(engine_error)?)
}

/// The directory of the tiles of one latitude in the Skadi archive, such as `"N36"`.
#[wasm_bindgen(js_name = skadiBand)]
pub fn skadi_band(lat_index: f64) -> Result<String, JsValue> {
    data::skadi_band(i32_arg(lat_index, "latIndex")?).map_err(engine_error)
}

/// The address of an SRTM tile in the Skadi archive, a compressed HGT file.
#[wasm_bindgen(js_name = skadiArchiveUrl)]
pub fn skadi_archive_url(lat_index: f64, lon_index: f64) -> Result<String, JsValue> {
    let (lat, lon) = tile_arg(lat_index, lon_index)?;
    data::skadi_archive_url(lat, lon).map_err(engine_error)
}

/// The source of the SRTM tiles.
#[wasm_bindgen(js_name = skadiSource, unchecked_return_type = "ArchiveSource")]
pub fn skadi_source() -> Result<JsValue, JsValue> {
    let entry = data::skadi_source_entry();
    plain(&SourceJs::new(
        entry.protocol,
        entry.host,
        entry.compression,
        entry.root_url,
    ))
}

/// The file name of a DTED tile as a directory of tiles has it.
#[wasm_bindgen(js_name = dtedTileFilename)]
pub fn dted_tile_filename(lat_index: f64, lon_index: f64) -> Result<String, JsValue> {
    let (lat, lon) = tile_arg(lat_index, lon_index)?;
    data::dted_tile_filename(lat, lon).map_err(engine_error)
}

/// The directory of a DTED tile, which holds the tiles of ten degrees by ten degrees.
#[wasm_bindgen(js_name = dtedBlockDir)]
pub fn dted_block_dir(lat_index: f64, lon_index: f64) -> Result<String, JsValue> {
    let (lat, lon) = tile_arg(lat_index, lon_index)?;
    data::dted_block_dir(lat, lon).map_err(engine_error)
}

/// The path of a DTED tile below a directory of tiles: its directory and its file name.
#[wasm_bindgen(js_name = dtedCacheRelpath)]
pub fn dted_cache_relpath(lat_index: f64, lon_index: f64) -> Result<String, JsValue> {
    let (lat, lon) = tile_arg(lat_index, lon_index)?;
    data::dted_cache_relpath(lat, lon).map_err(engine_error)
}

/// Converts an SRTM tile with a posting every arc second into a DTED file.
///
/// `hgt` has the 3601 rows of 3601 heights of the decompressed HGT file, 25934402 bytes. A
/// void stays a void in the DTED file, so that its height is unknown and not sea level.
#[wasm_bindgen(js_name = hgtToDted)]
pub fn hgt_to_dted(lat_index: f64, lon_index: f64, hgt: &[u8]) -> Result<Vec<u8>, JsValue> {
    let (lat, lon) = tile_arg(lat_index, lon_index)?;
    data::hgt_to_dted(lat, lon, hgt).map_err(engine_error)
}
