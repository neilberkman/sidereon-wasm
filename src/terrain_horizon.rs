//! Terrain horizon masks over memory-mapped terrain stores from
//! `sidereon::terrain_horizon`.

use serde::{Deserialize, Serialize};
use serde_json::json;
use sidereon_core::frame::{ItrfPositionM as CoreItrfPositionM, Wgs84Geodetic as CoreWgs84};
use sidereon_core::geoid::GeoidGrid as CoreGeoidGrid;
use sidereon_core::terrain::DtedInterpolation;
use sidereon_core::terrain_horizon::{
    horizon_mask as core_horizon_mask, HorizonCoveragePolicy as CoreHorizonCoveragePolicy,
    HorizonEarthModel as CoreHorizonEarthModel, HorizonLimitingPoint as CoreHorizonLimitingPoint,
    HorizonMask as CoreHorizonMask, HorizonMaskError as CoreHorizonMaskError,
    HorizonMaskOptions as CoreHorizonMaskOptions, HorizonSector as CoreHorizonSector,
    HorizonSectorStatus as CoreHorizonSectorStatus, HorizonStation as CoreHorizonStation,
    HorizonVerdict as CoreHorizonVerdict, UnknownHorizonReason as CoreUnknownHorizonReason,
};
use sidereon_core::terrain_store::Egm96FifteenMinuteGeoid as CoreEgm96FifteenMinuteGeoid;
use wasm_bindgen::prelude::*;

use crate::dop::Wgs84Geodetic;
use crate::error::{
    index_arg, range_error, reject_unknown_keys, to_plain_js, type_error, typed_error,
};
use crate::frames::ItrfPositionM;
use crate::geoid::GeoidGrid;
use crate::marshal::vec3;
use crate::terrain::TerrainLookupErrorDetailJs;
use crate::terrain_store::{Egm96FifteenMinuteGeoid, MmapTerrain, TerrainGeoidModel};

/// How [`HorizonMask.compute`] handles samples hitting missing terrain tiles or
/// geoid no-data cells.
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum HorizonCoveragePolicy {
    /// Refuse any missing terrain tile or geoid no-data cell with a typed
    /// `HorizonMaskError`.
    RequireComplete,
    /// Mark sectors touching missing terrain tiles or geoid no-data cells as
    /// unknown while returning exact horizons for covered sectors.
    AllowPartial,
}

impl From<HorizonCoveragePolicy> for CoreHorizonCoveragePolicy {
    fn from(value: HorizonCoveragePolicy) -> Self {
        match value {
            HorizonCoveragePolicy::RequireComplete => Self::RequireComplete,
            HorizonCoveragePolicy::AllowPartial => Self::AllowPartial,
        }
    }
}

/// Three-valued terrain blockage verdict for a look direction.
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum HorizonVerdict {
    /// Terrain blocks the direction (`elevation < horizon`).
    Blocked,
    /// The direction clears the sampled terrain (`elevation >= horizon`).
    Clear,
    /// The horizon in this direction is unknown.
    Unknown,
}

impl From<CoreHorizonVerdict> for HorizonVerdict {
    fn from(value: CoreHorizonVerdict) -> Self {
        match value {
            CoreHorizonVerdict::Blocked => Self::Blocked,
            CoreHorizonVerdict::Clear => Self::Clear,
            CoreHorizonVerdict::Unknown => Self::Unknown,
            _ => unreachable!("unsupported HorizonVerdict variant"),
        }
    }
}

#[derive(Clone)]
enum HorizonEarthModelInner {
    Wgs84Egm96OneDegree,
    Wgs84Egm96FifteenMinute(Box<CoreEgm96FifteenMinuteGeoid>),
    Wgs84GeoidGrid(Box<CoreGeoidGrid>),
}

/// Earth reference and vertical-datum model converting orthometric terrain
/// heights `H` to WGS84 ellipsoidal heights `h = H + N`.
#[wasm_bindgen]
#[derive(Clone)]
pub struct HorizonEarthModel {
    inner: HorizonEarthModelInner,
}

impl HorizonEarthModel {
    fn as_core(&self) -> CoreHorizonEarthModel<'_> {
        match &self.inner {
            HorizonEarthModelInner::Wgs84Egm96OneDegree => {
                CoreHorizonEarthModel::Wgs84Egm96OneDegree
            }
            HorizonEarthModelInner::Wgs84Egm96FifteenMinute(geoid) => {
                CoreHorizonEarthModel::Wgs84Egm96FifteenMinute(geoid.as_ref())
            }
            HorizonEarthModelInner::Wgs84GeoidGrid(grid) => {
                CoreHorizonEarthModel::Wgs84GeoidGrid(grid.as_ref())
            }
        }
    }
}

#[wasm_bindgen]
impl HorizonEarthModel {
    #[wasm_bindgen(js_name = __cloneHandle, skip_typescript)]
    pub fn clone_handle(&self) -> Self {
        self.clone()
    }

    /// WGS84 reference ellipsoid with the embedded EGM96 1-degree geoid grid.
    #[wasm_bindgen(js_name = wgs84Egm96OneDegree)]
    pub fn wgs84_egm96_one_degree() -> Self {
        Self {
            inner: HorizonEarthModelInner::Wgs84Egm96OneDegree,
        }
    }

    /// WGS84 reference ellipsoid with a caller-loaded EGM96 15-arcminute
    /// `WW15MGH.DAC` geoid grid.
    #[wasm_bindgen(js_name = wgs84Egm96FifteenMinute)]
    pub fn wgs84_egm96_fifteen_minute(geoid: &Egm96FifteenMinuteGeoid) -> Self {
        Self {
            inner: HorizonEarthModelInner::Wgs84Egm96FifteenMinute(Box::new(geoid.inner.clone())),
        }
    }

    /// WGS84 reference ellipsoid with a caller-supplied [`GeoidGrid`].
    #[wasm_bindgen(js_name = wgs84GeoidGrid)]
    pub fn wgs84_geoid_grid(grid: &GeoidGrid) -> Self {
        Self {
            inner: HorizonEarthModelInner::Wgs84GeoidGrid(Box::new(grid.inner.clone())),
        }
    }

    /// Convert a [`TerrainGeoidModel`] into a [`HorizonEarthModel`].
    #[wasm_bindgen(js_name = fromTerrainGeoidModel)]
    pub fn from_terrain_geoid_model(model: &TerrainGeoidModel) -> Self {
        let inner = match model.as_core() {
            sidereon_core::terrain_store::TerrainGeoidModel::Egm96OneDegree => {
                HorizonEarthModelInner::Wgs84Egm96OneDegree
            }
            sidereon_core::terrain_store::TerrainGeoidModel::Egm96FifteenMinute(geoid) => {
                HorizonEarthModelInner::Wgs84Egm96FifteenMinute(Box::new(geoid.clone()))
            }
        };
        Self { inner }
    }

    /// Model discriminator: `"wgs84Egm96OneDegree"`,
    /// `"wgs84Egm96FifteenMinute"`, or `"wgs84GeoidGrid"`.
    #[wasm_bindgen(getter, unchecked_return_type = "HorizonEarthModelKind")]
    pub fn kind(&self) -> String {
        match self.inner {
            HorizonEarthModelInner::Wgs84Egm96OneDegree => "wgs84Egm96OneDegree",
            HorizonEarthModelInner::Wgs84Egm96FifteenMinute(_) => "wgs84Egm96FifteenMinute",
            HorizonEarthModelInner::Wgs84GeoidGrid(_) => "wgs84GeoidGrid",
        }
        .to_string()
    }
}

/// Station position from which a terrain horizon mask is observed.
#[wasm_bindgen]
#[derive(Clone, Copy)]
pub struct HorizonStation {
    inner: CoreHorizonStation,
}

#[wasm_bindgen]
impl HorizonStation {
    /// Earth-fixed station position in ITRF/WGS84 metres.
    pub fn itrf(x_m: f64, y_m: f64, z_m: f64) -> Result<Self, JsValue> {
        let pos = CoreItrfPositionM::new(x_m, y_m, z_m).map_err(|e| range_error(&e.to_string()))?;
        Ok(Self {
            inner: CoreHorizonStation::Itrf(pos),
        })
    }

    /// Earth-fixed station position from an [`ItrfPositionM`] handle.
    #[wasm_bindgen(js_name = fromItrf)]
    pub fn from_itrf(position: &ItrfPositionM) -> Self {
        Self {
            inner: CoreHorizonStation::Itrf(position.core()),
        }
    }

    /// Station position in WGS84 geodetic coordinates (radians, metres).
    pub fn geodetic(lat_rad: f64, lon_rad: f64, height_m: f64) -> Result<Self, JsValue> {
        let pos =
            CoreWgs84::new(lat_rad, lon_rad, height_m).map_err(|e| range_error(&e.to_string()))?;
        Ok(Self {
            inner: CoreHorizonStation::Geodetic(pos),
        })
    }

    /// Station position from a [`Wgs84Geodetic`] handle.
    #[wasm_bindgen(js_name = fromGeodetic)]
    pub fn from_geodetic(position: &Wgs84Geodetic) -> Result<Self, JsValue> {
        Ok(Self {
            inner: CoreHorizonStation::Geodetic(position.to_core()?),
        })
    }

    /// Station on the terrain surface at geodetic `(latRad, lonRad)`.
    #[wasm_bindgen(js_name = terrainSurfaceRad)]
    pub fn terrain_surface_rad(lat_rad: f64, lon_rad: f64) -> Result<Self, JsValue> {
        let inner = CoreHorizonStation::terrain_surface_rad(lat_rad, lon_rad)
            .map_err(horizon_mask_error)?;
        Ok(Self { inner })
    }

    /// Station on the terrain surface at exact degree coordinates
    /// `(latDeg, lonDeg)`.
    #[wasm_bindgen(js_name = terrainSurfaceDeg)]
    pub fn terrain_surface_deg(lat_deg: f64, lon_deg: f64) -> Result<Self, JsValue> {
        let inner = CoreHorizonStation::terrain_surface_deg(lat_deg, lon_deg)
            .map_err(horizon_mask_error)?;
        Ok(Self { inner })
    }

    /// Station form discriminator.
    #[wasm_bindgen(getter, unchecked_return_type = "HorizonStationKind")]
    pub fn kind(&self) -> String {
        match self.inner {
            CoreHorizonStation::Itrf(_) => "itrf",
            CoreHorizonStation::Geodetic(_) => "geodetic",
            CoreHorizonStation::TerrainSurface { .. } => "terrainSurface",
            CoreHorizonStation::TerrainSurfaceDeg { .. } => "terrainSurfaceDeg",
            _ => unreachable!("unsupported HorizonStation variant"),
        }
        .to_string()
    }

    #[wasm_bindgen(js_name = __toPlain, skip_typescript)]
    pub fn to_plain(&self) -> Result<JsValue, JsValue> {
        let payload = match self.inner {
            CoreHorizonStation::Itrf(pos) => json!({
                "kind": "itrf",
                "xM": pos.x_m,
                "yM": pos.y_m,
                "zM": pos.z_m,
            }),
            CoreHorizonStation::Geodetic(pos) => json!({
                "kind": "geodetic",
                "latRad": pos.lat_rad,
                "lonRad": pos.lon_rad,
                "heightM": pos.height_m,
            }),
            CoreHorizonStation::TerrainSurface { lat_rad, lon_rad } => json!({
                "kind": "terrainSurface",
                "latRad": lat_rad,
                "lonRad": lon_rad,
            }),
            CoreHorizonStation::TerrainSurfaceDeg { lat_deg, lon_deg } => json!({
                "kind": "terrainSurfaceDeg",
                "latDeg": lat_deg,
                "lonDeg": lon_deg,
            }),
            _ => unreachable!("unsupported HorizonStation variant"),
        };
        to_plain_js(&payload, "horizon station")
    }
}

fn horizon_mask_error(error: CoreHorizonMaskError) -> JsValue {
    let message = error.to_string();
    let detail = match &error {
        CoreHorizonMaskError::InvalidInput { field, reason } => json!({
            "kind": "invalidInput",
            "field": field,
            "reason": reason,
        }),
        CoreHorizonMaskError::UndefinedLocalFrame => json!({
            "kind": "undefinedLocalFrame",
        }),
        CoreHorizonMaskError::MissingTile {
            lat_index,
            lon_index,
            azimuth_deg,
            horizontal_range_m,
        } => json!({
            "kind": "missingTile",
            "latIndex": lat_index,
            "lonIndex": lon_index,
            "azimuthDeg": azimuth_deg,
            "horizontalRangeM": horizontal_range_m,
        }),
        CoreHorizonMaskError::Terrain(inner) => json!({
            "kind": "terrain",
            "cause": TerrainLookupErrorDetailJs::from_core(inner),
        }),
        CoreHorizonMaskError::StationElevationUnavailable(inner) => json!({
            "kind": "stationElevationUnavailable",
            "cause": TerrainLookupErrorDetailJs::from_core(inner),
        }),
        CoreHorizonMaskError::GeoidNoData {
            lat_deg,
            lon_deg,
            azimuth_deg,
            horizontal_range_m,
        } => json!({
            "kind": "geoidNoData",
            "latDeg": lat_deg,
            "lonDeg": lon_deg,
            "azimuthDeg": azimuth_deg,
            "horizontalRangeM": horizontal_range_m,
        }),
        CoreHorizonMaskError::StationGeoidNoData { lat_deg, lon_deg } => json!({
            "kind": "stationGeoidNoData",
            "latDeg": lat_deg,
            "lonDeg": lon_deg,
        }),
        CoreHorizonMaskError::SampleCountOverflow {
            sector_count,
            range_count,
        } => json!({
            "kind": "sampleCountOverflow",
            "sectorCount": sector_count,
            "rangeCount": range_count,
        }),
        CoreHorizonMaskError::CoincidentSample {
            azimuth_deg,
            horizontal_range_m,
        } => json!({
            "kind": "coincidentSample",
            "azimuthDeg": azimuth_deg,
            "horizontalRangeM": horizontal_range_m,
        }),
        CoreHorizonMaskError::NonFiniteSample {
            azimuth_deg,
            horizontal_range_m,
            reason,
        } => json!({
            "kind": "nonFiniteSample",
            "azimuthDeg": azimuth_deg,
            "horizontalRangeM": horizontal_range_m,
            "reason": reason,
        }),
        _ => json!({
            "kind": "unknown",
            "message": message,
        }),
    };
    typed_error("HorizonMaskError", &message, detail)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StationObjectInput {
    position_m: Option<Vec<f64>>,
    x_m: Option<f64>,
    y_m: Option<f64>,
    z_m: Option<f64>,
    lat_rad: Option<f64>,
    lon_rad: Option<f64>,
    height_m: Option<f64>,
    lat_deg: Option<f64>,
    lon_deg: Option<f64>,
}

fn parse_station(value: JsValue) -> Result<CoreHorizonStation, JsValue> {
    if !value.is_object() || value.is_null() {
        return Err(type_error(
            "station must be a HorizonStation, ItrfPositionM, Wgs84Geodetic, or station object",
        ));
    }
    let kind = js_sys::Reflect::get(&value, &JsValue::from_str("kind"))?
        .as_string()
        .ok_or_else(|| type_error("station.kind must be a string"))?;
    match kind.as_str() {
        "itrf" => {
            let has_position_m =
                js_sys::Reflect::has(&value, &JsValue::from_str("positionM")).unwrap_or(false);
            if has_position_m {
                reject_unknown_keys(&value, "itrf station", &["kind", "positionM"])?;
            } else {
                reject_unknown_keys(&value, "itrf station", &["kind", "xM", "yM", "zM"])?;
            }
            let input: StationObjectInput = crate::decode::part_from_value(value)
                .map_err(|e| type_error(&format!("invalid itrf station: {e}")))?;
            let coords = match (input.position_m, input.x_m, input.y_m, input.z_m) {
                (Some(pos), None, None, None) => vec3("station.positionM", &pos)?,
                (None, Some(x), Some(y), Some(z)) => [x, y, z],
                (Some(_), _, _, _) => {
                    return Err(type_error(
                        "itrf station must specify either positionM or xM/yM/zM, not both",
                    ))
                }
                _ => {
                    return Err(type_error(
                        "itrf station requires positionM or xM, yM, and zM",
                    ))
                }
            };
            let pos = CoreItrfPositionM::new(coords[0], coords[1], coords[2])
                .map_err(|e| range_error(&e.to_string()))?;
            Ok(CoreHorizonStation::Itrf(pos))
        }
        "geodetic" => {
            reject_unknown_keys(
                &value,
                "geodetic station",
                &["kind", "latRad", "lonRad", "heightM"],
            )?;
            let input: StationObjectInput = crate::decode::part_from_value(value)
                .map_err(|e| type_error(&format!("invalid geodetic station: {e}")))?;
            let lat_rad = input
                .lat_rad
                .ok_or_else(|| type_error("geodetic station requires latRad"))?;
            let lon_rad = input
                .lon_rad
                .ok_or_else(|| type_error("geodetic station requires lonRad"))?;
            let height_m = input
                .height_m
                .ok_or_else(|| type_error("geodetic station requires heightM"))?;
            let pos = CoreWgs84::new(lat_rad, lon_rad, height_m)
                .map_err(|e| range_error(&e.to_string()))?;
            Ok(CoreHorizonStation::Geodetic(pos))
        }
        "terrainSurface" | "terrain_surface" => {
            reject_unknown_keys(
                &value,
                "terrainSurface station",
                &["kind", "latRad", "lonRad"],
            )?;
            let input: StationObjectInput = crate::decode::part_from_value(value)
                .map_err(|e| type_error(&format!("invalid terrainSurface station: {e}")))?;
            let lat_rad = input
                .lat_rad
                .ok_or_else(|| type_error("terrainSurface station requires latRad"))?;
            let lon_rad = input
                .lon_rad
                .ok_or_else(|| type_error("terrainSurface station requires lonRad"))?;
            CoreHorizonStation::terrain_surface_rad(lat_rad, lon_rad).map_err(horizon_mask_error)
        }
        "terrainSurfaceDeg" | "terrain_surface_deg" => {
            reject_unknown_keys(
                &value,
                "terrainSurfaceDeg station",
                &["kind", "latDeg", "lonDeg"],
            )?;
            let input: StationObjectInput = crate::decode::part_from_value(value)
                .map_err(|e| type_error(&format!("invalid terrainSurfaceDeg station: {e}")))?;
            let lat_deg = input
                .lat_deg
                .ok_or_else(|| type_error("terrainSurfaceDeg station requires latDeg"))?;
            let lon_deg = input
                .lon_deg
                .ok_or_else(|| type_error("terrainSurfaceDeg station requires lonDeg"))?;
            CoreHorizonStation::terrain_surface_deg(lat_deg, lon_deg).map_err(horizon_mask_error)
        }
        other => Err(type_error(&format!(
            "unknown station kind {other:?}: expected \"itrf\", \"geodetic\", \"terrainSurface\", or \"terrainSurfaceDeg\""
        ))),
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum CoverageInput {
    Enum(f64),
    Label(String),
}

fn parse_coverage(input: CoverageInput) -> Result<CoreHorizonCoveragePolicy, JsValue> {
    match input {
        CoverageInput::Enum(value) => match index_arg(value, "coverage")? {
            0 => Ok(CoreHorizonCoveragePolicy::RequireComplete),
            1 => Ok(CoreHorizonCoveragePolicy::AllowPartial),
            other => Err(range_error(&format!(
                "invalid HorizonCoveragePolicy enum value {other}"
            ))),
        },
        CoverageInput::Label(label) => match label.as_str() {
            "requireComplete" | "RequireComplete" => Ok(CoreHorizonCoveragePolicy::RequireComplete),
            "allowPartial" | "AllowPartial" => Ok(CoreHorizonCoveragePolicy::AllowPartial),
            other => CoreHorizonCoveragePolicy::from_label(other).ok_or_else(|| {
                type_error(&format!(
                    "invalid coverage policy {other:?}: expected \"requireComplete\" or \"allowPartial\""
                ))
            }),
        },
    }
}

fn parse_interpolation(label: &str) -> Result<DtedInterpolation, JsValue> {
    crate::terrain::interpolation_from_label(label).ok_or_else(|| {
        type_error(&format!(
            "invalid interpolation {label:?}: expected \"bilinear\" or \"nearestPosting\""
        ))
    })
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct HorizonMaskOptionsInput {
    azimuth_step_deg: Option<f64>,
    min_range_m: Option<f64>,
    max_range_m: Option<f64>,
    range_step_m: Option<f64>,
    antenna_height_m: Option<f64>,
    interpolation: Option<String>,
    coverage: Option<CoverageInput>,
}

const HORIZON_MASK_OPTION_KEYS: &[&str] = &[
    "azimuthStepDeg",
    "minRangeM",
    "maxRangeM",
    "rangeStepM",
    "antennaHeightM",
    "interpolation",
    "coverage",
    "earthModel",
];

fn parse_options<'a>(
    options: JsValue,
    earth_model: Option<&'a HorizonEarthModel>,
) -> Result<CoreHorizonMaskOptions<'a>, JsValue> {
    let mut out = CoreHorizonMaskOptions::default();
    if let Some(model) = earth_model {
        out = out.with_earth_model(model.as_core());
    }
    if options.is_undefined() || options.is_null() {
        return Ok(out);
    }
    reject_unknown_keys(&options, "HorizonMaskOptions", HORIZON_MASK_OPTION_KEYS)?;
    if let Ok(raw_earth) = js_sys::Reflect::get(&options, &JsValue::from_str("earthModel")) {
        if !raw_earth.is_undefined() && !raw_earth.is_null() {
            if let Some(label) = raw_earth.as_string() {
                if label != "wgs84Egm96OneDegree" && label != "wgs84_egm96_one_degree" {
                    return Err(type_error(&format!(
                        "invalid earthModel {label:?}: pass a HorizonEarthModel handle or \"wgs84Egm96OneDegree\""
                    )));
                }
                if earth_model.is_none() {
                    out = out.with_earth_model(CoreHorizonEarthModel::Wgs84Egm96OneDegree);
                }
            } else {
                return Err(type_error(
                    "options.earthModel must be a HorizonEarthModel, TerrainGeoidModel, GeoidGrid, Egm96FifteenMinuteGeoid, or \"wgs84Egm96OneDegree\"",
                ));
            }
        }
    }
    let input: HorizonMaskOptionsInput = crate::decode::part_from_value(options)
        .map_err(|e| type_error(&format!("invalid HorizonMaskOptions: {e}")))?;
    if let Some(v) = input.azimuth_step_deg {
        out = out.with_azimuth_step_deg(v);
    }
    if let Some(v) = input.min_range_m {
        out = out.with_min_range_m(v);
    }
    if let Some(v) = input.max_range_m {
        out = out.with_max_range_m(v);
    }
    if let Some(v) = input.range_step_m {
        out = out.with_range_step_m(v);
    }
    if let Some(v) = input.antenna_height_m {
        out = out.with_antenna_height_m(v);
    }
    if let Some(label) = input.interpolation.as_deref() {
        out = out.with_interpolation(parse_interpolation(label)?);
    }
    if let Some(cov) = input.coverage {
        out = out.with_coverage(parse_coverage(cov)?);
    }
    Ok(out)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LimitingPointJs {
    elevation_rad: f64,
    elevation_deg: f64,
    range_m: f64,
    horizontal_range_m: f64,
}

impl From<CoreHorizonLimitingPoint> for LimitingPointJs {
    fn from(point: CoreHorizonLimitingPoint) -> Self {
        Self {
            elevation_rad: point.elevation_rad,
            elevation_deg: point.elevation_deg(),
            range_m: point.range_m,
            horizontal_range_m: point.horizontal_range_m,
        }
    }
}

#[derive(Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum UnknownReasonJs {
    AllSamplesVoid,
    MissingTile { lat_index: i32, lon_index: i32 },
    GeoidNoData,
}

impl From<CoreUnknownHorizonReason> for UnknownReasonJs {
    fn from(reason: CoreUnknownHorizonReason) -> Self {
        match reason {
            CoreUnknownHorizonReason::AllSamplesVoid => Self::AllSamplesVoid,
            CoreUnknownHorizonReason::MissingTile {
                lat_index,
                lon_index,
            } => Self::MissingTile {
                lat_index,
                lon_index,
            },
            CoreUnknownHorizonReason::GeoidNoData => Self::GeoidNoData,
            _ => unreachable!("unsupported UnknownHorizonReason variant"),
        }
    }
}

#[derive(Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum SectorStatusJs {
    Known { limiting_point: LimitingPointJs },
    Unknown { reason: UnknownReasonJs },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct HorizonSectorJs {
    azimuth_rad: f64,
    azimuth_deg: f64,
    status: SectorStatusJs,
    is_known: bool,
    limiting_point: Option<LimitingPointJs>,
    elevation_rad: Option<f64>,
    elevation_deg: Option<f64>,
    range_m: Option<f64>,
    horizontal_range_m: Option<f64>,
    unknown_reason: Option<UnknownReasonJs>,
}

fn sector_to_js(sector: &CoreHorizonSector) -> HorizonSectorJs {
    let status = match sector.status {
        CoreHorizonSectorStatus::Known(point) => SectorStatusJs::Known {
            limiting_point: LimitingPointJs::from(point),
        },
        CoreHorizonSectorStatus::Unknown(reason) => SectorStatusJs::Unknown {
            reason: UnknownReasonJs::from(reason),
        },
        _ => unreachable!("unsupported HorizonSectorStatus variant"),
    };
    HorizonSectorJs {
        azimuth_rad: sector.azimuth_rad,
        azimuth_deg: sector.azimuth_deg,
        status,
        is_known: sector.status.is_known(),
        limiting_point: sector.status.limiting_point().map(LimitingPointJs::from),
        elevation_rad: sector.status.elevation_rad(),
        elevation_deg: sector.status.elevation_deg(),
        range_m: sector.status.range_m(),
        horizontal_range_m: sector.status.limiting_point().map(|p| p.horizontal_range_m),
        unknown_reason: sector.status.unknown_reason().map(UnknownReasonJs::from),
    }
}

/// Terrain horizon mask around a single ground station.
#[wasm_bindgen]
#[derive(Clone)]
pub struct HorizonMask {
    inner: CoreHorizonMask,
}

#[wasm_bindgen]
impl HorizonMask {
    /// Compute a terrain horizon mask around `station` from an [`MmapTerrain`].
    #[wasm_bindgen(js_name = compute)]
    pub fn compute(
        terrain: &MmapTerrain,
        #[wasm_bindgen(unchecked_param_type = "HorizonStationInput")] station: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "HorizonMaskOptions | null")]
        options: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "HorizonEarthModelInput | null")]
        earth_model: Option<HorizonEarthModel>,
    ) -> Result<HorizonMask, JsValue> {
        let station = parse_station(station)?;
        let opts = parse_options(options, earth_model.as_ref())?;
        let inner =
            CoreHorizonMask::compute(&terrain.inner, station, &opts).map_err(horizon_mask_error)?;
        Ok(HorizonMask { inner })
    }

    /// All azimuth sectors in ascending azimuth order starting at `0°`.
    #[wasm_bindgen(getter, unchecked_return_type = "HorizonSector[]")]
    pub fn sectors(&self) -> Result<JsValue, JsValue> {
        let sectors: Vec<HorizonSectorJs> = self.inner.sectors().iter().map(sector_to_js).collect();
        to_plain_js(&sectors, "horizon mask sectors")
    }

    /// Sector centreline azimuths in degrees (`Float64Array`).
    #[wasm_bindgen(getter, js_name = azimuthsDeg)]
    pub fn azimuths_deg(&self) -> Vec<f64> {
        self.inner.sectors().iter().map(|s| s.azimuth_deg).collect()
    }

    /// Sector centreline azimuths in radians (`Float64Array`).
    #[wasm_bindgen(getter, js_name = azimuthsRad)]
    pub fn azimuths_rad(&self) -> Vec<f64> {
        self.inner.sectors().iter().map(|s| s.azimuth_rad).collect()
    }

    /// Horizon elevation angles in radians (`Float64Array`), with `NaN` for
    /// sectors whose status is unknown.
    #[wasm_bindgen(getter, js_name = elevationsRad)]
    pub fn elevations_rad(&self) -> Vec<f64> {
        self.inner
            .sectors()
            .iter()
            .map(|s| s.status.elevation_rad().unwrap_or(f64::NAN))
            .collect()
    }

    /// Horizon elevation angles in degrees (`Float64Array`), with `NaN` for
    /// sectors whose status is unknown.
    #[wasm_bindgen(getter, js_name = elevationsDeg)]
    pub fn elevations_deg(&self) -> Vec<f64> {
        self.inner
            .sectors()
            .iter()
            .map(|s| s.status.elevation_deg().unwrap_or(f64::NAN))
            .collect()
    }

    /// Return the azimuth sector at `index`, throwing `RangeError` if out of range.
    #[wasm_bindgen(js_name = sectorAt, unchecked_return_type = "HorizonSector")]
    pub fn sector_at(&self, index: f64) -> Result<JsValue, JsValue> {
        let idx = index_arg(index, "index")?;
        let sector = self.inner.sectors().get(idx).ok_or_else(|| {
            range_error(&format!(
                "sector index {idx} out of range (len {})",
                self.inner.len()
            ))
        })?;
        to_plain_js(&sector_to_js(sector), "horizon sector")
    }

    /// 3D geometric ranges to limiting points in metres (`Float64Array`), with
    /// `NaN` for sectors whose status is unknown.
    #[wasm_bindgen(getter, js_name = rangesM)]
    pub fn ranges_m(&self) -> Vec<f64> {
        self.inner
            .sectors()
            .iter()
            .map(|s| s.status.range_m().unwrap_or(f64::NAN))
            .collect()
    }

    /// Horizontal tangent-plane ranges to limiting points in metres
    /// (`Float64Array`), with `NaN` for sectors whose status is unknown.
    #[wasm_bindgen(getter, js_name = horizontalRangesM)]
    pub fn horizontal_ranges_m(&self) -> Vec<f64> {
        self.inner
            .sectors()
            .iter()
            .map(|s| {
                s.status
                    .limiting_point()
                    .map_or(f64::NAN, |p| p.horizontal_range_m)
            })
            .collect()
    }

    /// Number of azimuth sectors in this mask.
    #[wasm_bindgen(getter)]
    pub fn length(&self) -> usize {
        self.inner.len()
    }

    /// Whether this mask has no sectors.
    #[wasm_bindgen(getter, js_name = isEmpty)]
    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    /// Observer antenna position in ITRF/WGS84 ECEF metres (`Float64Array`,
    /// length 3).
    #[wasm_bindgen(getter, js_name = observerEcefM)]
    pub fn observer_ecef_m(&self) -> Vec<f64> {
        self.inner.observer_ecef_m().as_array().to_vec()
    }

    /// Observer antenna geodetic coordinates from RTKLIB `ecef2pos`.
    #[wasm_bindgen(getter, js_name = observerGeodetic)]
    pub fn observer_geodetic(&self) -> Wgs84Geodetic {
        Wgs84Geodetic::from_core(self.inner.observer_geodetic())
    }

    /// Configured azimuth step in degrees.
    #[wasm_bindgen(getter, js_name = azimuthStepDeg)]
    pub fn azimuth_step_deg(&self) -> f64 {
        self.inner.azimuth_step_deg()
    }

    /// Configured minimum horizontal sampling range in metres.
    #[wasm_bindgen(getter, js_name = minRangeM)]
    pub fn min_range_m(&self) -> f64 {
        self.inner.min_range_m()
    }

    /// Configured maximum horizontal sampling range in metres.
    #[wasm_bindgen(getter, js_name = maxRangeM)]
    pub fn max_range_m(&self) -> f64 {
        self.inner.max_range_m()
    }

    /// Configured horizontal range step in metres.
    #[wasm_bindgen(getter, js_name = rangeStepM)]
    pub fn range_step_m(&self) -> f64 {
        self.inner.range_step_m()
    }

    /// Configured antenna height in metres.
    #[wasm_bindgen(getter, js_name = antennaHeightM)]
    pub fn antenna_height_m(&self) -> f64 {
        self.inner.antenna_height_m()
    }

    /// Look up the nearest azimuth sector to `azimuthDeg`.
    #[wasm_bindgen(js_name = sectorAtAzimuthDeg, unchecked_return_type = "HorizonSector")]
    pub fn sector_at_azimuth_deg(&self, azimuth_deg: f64) -> Result<JsValue, JsValue> {
        let sector = self
            .inner
            .sector_at_azimuth_deg(azimuth_deg)
            .map_err(horizon_mask_error)?;
        to_plain_js(&sector_to_js(sector), "horizon sector")
    }

    /// Look up the nearest azimuth sector to `azimuthRad`.
    #[wasm_bindgen(js_name = sectorAtAzimuthRad, unchecked_return_type = "HorizonSector")]
    pub fn sector_at_azimuth_rad(&self, azimuth_rad: f64) -> Result<JsValue, JsValue> {
        let sector = self
            .inner
            .sector_at_azimuth_rad(azimuth_rad)
            .map_err(horizon_mask_error)?;
        to_plain_js(&sector_to_js(sector), "horizon sector")
    }

    /// Classify a topocentric direction `(azimuthRad, elevationRad)`.
    #[wasm_bindgen(js_name = verdictRad)]
    pub fn verdict_rad(
        &self,
        azimuth_rad: f64,
        elevation_rad: f64,
    ) -> Result<HorizonVerdict, JsValue> {
        self.inner
            .verdict_rad(azimuth_rad, elevation_rad)
            .map(HorizonVerdict::from)
            .map_err(horizon_mask_error)
    }

    /// Classify a topocentric direction `(azimuthDeg, elevationDeg)`.
    #[wasm_bindgen(js_name = verdictDeg)]
    pub fn verdict_deg(
        &self,
        azimuth_deg: f64,
        elevation_deg: f64,
    ) -> Result<HorizonVerdict, JsValue> {
        self.inner
            .verdict_deg(azimuth_deg, elevation_deg)
            .map(HorizonVerdict::from)
            .map_err(horizon_mask_error)
    }

    /// Compute RTKLIB look angles to an Earth-fixed target `[xM, yM, zM]` (or
    /// `ItrfPositionM`) and classify it against this horizon mask.
    #[wasm_bindgen(js_name = verdictForTarget)]
    pub fn verdict_for_target(&self, target: &[f64]) -> Result<HorizonVerdict, JsValue> {
        let coords = vec3("target", target)?;
        let target_pos = CoreItrfPositionM::new(coords[0], coords[1], coords[2]).map_err(|_| {
            horizon_mask_error(CoreHorizonMaskError::InvalidInput {
                field: "target",
                reason: "must be finite",
            })
        })?;
        self.inner
            .verdict_for_target(target_pos)
            .map(HorizonVerdict::from)
            .map_err(horizon_mask_error)
    }
}

/// Compute a terrain horizon mask around `station` from an [`MmapTerrain`].
#[wasm_bindgen(js_name = horizonMask)]
pub fn horizon_mask(
    terrain: &MmapTerrain,
    #[wasm_bindgen(unchecked_param_type = "HorizonStationInput")] station: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "HorizonMaskOptions | null")] options: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "HorizonEarthModelInput | null")]
    earth_model: Option<HorizonEarthModel>,
) -> Result<HorizonMask, JsValue> {
    let station = parse_station(station)?;
    let opts = parse_options(options, earth_model.as_ref())?;
    let inner = core_horizon_mask(&terrain.inner, station, &opts).map_err(horizon_mask_error)?;
    Ok(HorizonMask { inner })
}

#[wasm_bindgen(typescript_custom_section)]
const TS_TERRAIN_HORIZON: &str = r#"
export type HorizonEarthModelKind =
  | "wgs84Egm96OneDegree"
  | "wgs84Egm96FifteenMinute"
  | "wgs84GeoidGrid";

export type HorizonStationKind =
  | "itrf"
  | "geodetic"
  | "terrainSurface"
  | "terrainSurfaceDeg";

export type HorizonStationObject =
  | { kind: "itrf"; positionM: Vec3 }
  | { kind: "itrf"; xM: number; yM: number; zM: number }
  | { kind: "geodetic"; latRad: number; lonRad: number; heightM: number }
  | { kind: "terrainSurface"; latRad: number; lonRad: number }
  | { kind: "terrainSurfaceDeg"; latDeg: number; lonDeg: number };

export type HorizonStationInput =
  | HorizonStation
  | ItrfPositionM
  | Wgs84Geodetic
  | HorizonStationObject;

export type HorizonEarthModelInput =
  | HorizonEarthModel
  | TerrainGeoidModel
  | GeoidGrid
  | Egm96FifteenMinuteGeoid
  | "wgs84Egm96OneDegree";

export interface HorizonMaskOptions {
  azimuthStepDeg?: number | null;
  minRangeM?: number | null;
  maxRangeM?: number | null;
  rangeStepM?: number | null;
  antennaHeightM?: number | null;
  earthModel?: HorizonEarthModelInput | null;
  interpolation?: "bilinear" | "nearest" | "nearestPosting" | null;
  coverage?: HorizonCoveragePolicy | "requireComplete" | "allowPartial" | null;
}

export interface HorizonLimitingPoint {
  elevationRad: number;
  elevationDeg: number;
  rangeM: number;
  horizontalRangeM: number;
}

export type UnknownHorizonReason =
  | { kind: "allSamplesVoid" }
  | { kind: "missingTile"; latIndex: number; lonIndex: number }
  | { kind: "geoidNoData" };

export type HorizonSectorStatus =
  | { kind: "known"; limitingPoint: HorizonLimitingPoint }
  | { kind: "unknown"; reason: UnknownHorizonReason };

export interface HorizonSector {
  azimuthRad: number;
  azimuthDeg: number;
  status: HorizonSectorStatus;
  isKnown: boolean;
  limitingPoint: HorizonLimitingPoint | null;
  elevationRad: number | null;
  elevationDeg: number | null;
  rangeM: number | null;
  horizontalRangeM: number | null;
  unknownReason: UnknownHorizonReason | null;
}

export type HorizonMaskErrorDetail =
  | { kind: "invalidInput"; field: string; reason: string }
  | { kind: "undefinedLocalFrame" }
  | { kind: "missingTile"; latIndex: number; lonIndex: number; azimuthDeg: number; horizontalRangeM: number }
  | { kind: "terrain"; cause: TerrainLookupErrorDetail }
  | { kind: "stationElevationUnavailable"; cause: TerrainLookupErrorDetail }
  | { kind: "geoidNoData"; latDeg: number; lonDeg: number; azimuthDeg: number; horizontalRangeM: number }
  | { kind: "stationGeoidNoData"; latDeg: number; lonDeg: number }
  | { kind: "sampleCountOverflow"; sectorCount: number; rangeCount: number }
  | { kind: "coincidentSample"; azimuthDeg: number; horizontalRangeM: number }
  | { kind: "nonFiniteSample"; azimuthDeg: number; horizontalRangeM: number; reason: string }
  | { kind: "unknown"; message: string };
"#;
