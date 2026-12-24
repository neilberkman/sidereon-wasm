//! Geoid undulation binding.
//!
//! Thin wrappers over `sidereon_core::geoid`. The free functions resolve against
//! the COARSE built-in 30-degree global grid and the embedded genuine EGM96
//! 1-degree grid; [`GeoidGrid`] wraps real grids loaded from PROJ `.gtx`, NOAA
//! NGS `.bin`, ISG 2.0 `.isg`, EGM96 `WW15MGH.DAC`, EGM2008 rasters, text
//! grids, or caller-supplied sample arrays, with bilinear, NOAA NOS NGS 84
//! nine-point biquadratic, and NOAA NGS `INTG` v3.4 bicubic-spline
//! interpolation, explicit no-data handling, and reference-frame-checked height
//! conversions.

use serde::{Deserialize, Serialize};
use serde_json::json;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

use sidereon_core::geoid::{
    egm96_ellipsoidal_height_m as core_egm96_ellipsoidal_height_m, egm96_grid as core_egm96_grid,
    egm96_orthometric_height_m as core_egm96_orthometric_height_m,
    egm96_undulation as core_egm96_undulation, egm96_undulations_deg as core_egm96_undulations_deg,
    egm96_undulations_rad as core_egm96_undulations_rad,
    ellipsoidal_height_m as core_ellipsoidal_height_m, geoid_undulation as core_geoid_undulation,
    geoid_undulations_deg as core_geoid_undulations_deg,
    geoid_undulations_rad as core_geoid_undulations_rad,
    orthometric_height_m as core_orthometric_height_m,
    Egm2008GridSpacing as CoreEgm2008GridSpacing, Egm2008RasterWindow,
    GeoidError as CoreGeoidError, GeoidGrid as CoreGeoidGrid, GeoidGridSpec as CoreGeoidGridSpec,
    GeoidInterpolation as CoreGeoidInterpolation, GeoidLengthUnit as CoreGeoidLengthUnit,
    GeoidLookupError as CoreGeoidLookupError, GeoidReference as CoreGeoidReference,
    GeoidReferenceFrame as CoreGeoidReferenceFrame, GridRegistration as CoreGridRegistration,
    GridRowOrder as CoreGridRowOrder, ProjVgridshiftArithmetic as CoreProjVgridshiftArithmetic,
    ProjVgridshiftError as CoreProjVgridshiftError, VerticalDatum as CoreGeoidVerticalDatum,
    NGS_BIN_NODATA, NGS_BIN_NODATA_NEG, PROJ_GTX_NODATA,
};

use crate::error::{
    enum_arg, index_arg, range_error, reject_unknown_keys, to_plain_js, type_error, typed_error,
};
use sidereon_core::frame_catalog::TerrestrialFrame as CoreTerrestrialFrame;

fn points_from_flat(name: &str, values: &[f64]) -> Result<Vec<(f64, f64)>, JsValue> {
    if !values.len().is_multiple_of(2) {
        return Err(type_error(&format!(
            "{name} length ({}) must be a multiple of 2 (flat lat/lon pairs)",
            values.len()
        )));
    }
    Ok(values
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| (pair[0], pair[1]))
        .collect())
}

/// Official PROJ / NOAA `.gtx` binary32 no-data sentinel (`-88.8888`).
#[wasm_bindgen(js_name = projGtxNodata)]
pub fn proj_gtx_nodata() -> f32 {
    PROJ_GTX_NODATA
}

/// Positive NOAA NGS `.bin` binary32 no-data sentinel (`999.0`).
#[wasm_bindgen(js_name = ngsBinNodata)]
pub fn ngs_bin_nodata() -> f32 {
    NGS_BIN_NODATA
}

/// Negative NOAA NGS `.bin` binary32 no-data sentinel (`-999.0`).
#[wasm_bindgen(js_name = ngsBinNodataNeg)]
pub fn ngs_bin_nodata_neg() -> f32 {
    NGS_BIN_NODATA_NEG
}

/// Return a [`GeoidGrid`] handle wrapping the embedded genuine EGM96 1-degree
/// global grid (with `GeoidReference.egm96()` metadata attached).
#[wasm_bindgen(js_name = egm96Grid)]
pub fn egm96_grid() -> GeoidGrid {
    GeoidGrid {
        inner: core_egm96_grid().clone(),
    }
}

/// EGM2008 raster spacing for NGA row-framed interpolation grids.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Egm2008GridSpacing {
    /// The 1-arcminute EGM2008 grid.
    OneMinute,
    /// The 2.5-arcminute EGM2008 grid.
    TwoPointFiveMinute,
}

impl From<Egm2008GridSpacing> for CoreEgm2008GridSpacing {
    fn from(spacing: Egm2008GridSpacing) -> Self {
        match spacing {
            Egm2008GridSpacing::OneMinute => Self::OneMinute,
            Egm2008GridSpacing::TwoPointFiveMinute => Self::TwoPointFiveMinute,
        }
    }
}

const EGM2008_GRID_SPACINGS: &[CoreEgm2008GridSpacing] = &[
    CoreEgm2008GridSpacing::OneMinute,
    CoreEgm2008GridSpacing::TwoPointFiveMinute,
];

fn parse_egm2008_spacing(spacing: f64) -> Result<CoreEgm2008GridSpacing, JsValue> {
    enum_arg(
        spacing,
        "spacing",
        "Egm2008GridSpacing",
        EGM2008_GRID_SPACINGS,
    )
}

const TERRESTRIAL_FRAMES: &[CoreTerrestrialFrame] = &[
    CoreTerrestrialFrame::Itrf2020,
    CoreTerrestrialFrame::Itrf2014,
    CoreTerrestrialFrame::Itrf2008,
    CoreTerrestrialFrame::Etrf2020,
];

/// Floating-point evaluation recipe for PROJ vertical-grid interpolation.
#[wasm_bindgen]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjVgridshiftArithmetic {
    /// Round every multiplication and addition separately. This matches the
    /// reviewed x86-64 PROJ 9.3.0 build with contraction disabled.
    SeparateMultiplyAdd,
    /// Evaluate each accumulation with a fused multiply-add and one rounding.
    /// This matches the contracted AArch64 PROJ 9.3.0 reference build.
    FusedMultiplyAdd,
}

impl From<ProjVgridshiftArithmetic> for CoreProjVgridshiftArithmetic {
    fn from(arithmetic: ProjVgridshiftArithmetic) -> Self {
        match arithmetic {
            ProjVgridshiftArithmetic::SeparateMultiplyAdd => Self::SeparateMultiplyAdd,
            ProjVgridshiftArithmetic::FusedMultiplyAdd => Self::FusedMultiplyAdd,
        }
    }
}

/// Error category reported by PROJ vertical-grid coordinate lookup.
#[wasm_bindgen]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjVgridshiftError {
    /// Latitude or longitude was not finite.
    NonFiniteCoordinate,
    /// Latitude or longitude was outside the loaded grid.
    CoordinateOutsideGrid,
}

/// Interpolation method for evaluating a [`GeoidGrid`].
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GeoidInterpolation {
    /// Bilinear interpolation (`2x2`), PROJ separate multiply-add.
    Bilinear,
    /// Bilinear interpolation (`2x2`), PROJ fused multiply-add.
    BilinearProjFused,
    /// Nine-point (`3x3`) biquadratic fit (NOAA Technical Memorandum NOS NGS 84).
    NgsBiquadratic,
    /// NOAA NGS `INTG` v3.4 natural bicubic spline (`6x6` / `4x4` with bilinear border fallback).
    NgsIntgSpline,
}

impl From<GeoidInterpolation> for CoreGeoidInterpolation {
    fn from(value: GeoidInterpolation) -> Self {
        match value {
            GeoidInterpolation::Bilinear => Self::Bilinear,
            GeoidInterpolation::BilinearProjFused => Self::BilinearProjFused,
            GeoidInterpolation::NgsBiquadratic => Self::NgsBiquadratic,
            GeoidInterpolation::NgsIntgSpline => Self::NgsIntgSpline,
        }
    }
}

impl From<CoreGeoidInterpolation> for GeoidInterpolation {
    fn from(value: CoreGeoidInterpolation) -> Self {
        match value {
            CoreGeoidInterpolation::Bilinear => Self::Bilinear,
            CoreGeoidInterpolation::BilinearProjFused => Self::BilinearProjFused,
            CoreGeoidInterpolation::NgsBiquadratic => Self::NgsBiquadratic,
            CoreGeoidInterpolation::NgsIntgSpline => Self::NgsIntgSpline,
            _ => unreachable!("unsupported GeoidInterpolation variant"),
        }
    }
}

fn parse_interpolation_enum(value: f64) -> Result<CoreGeoidInterpolation, JsValue> {
    match index_arg(value, "method")? {
        0 => Ok(CoreGeoidInterpolation::Bilinear),
        1 => Ok(CoreGeoidInterpolation::BilinearProjFused),
        2 => Ok(CoreGeoidInterpolation::NgsBiquadratic),
        3 => Ok(CoreGeoidInterpolation::NgsIntgSpline),
        other => Err(range_error(&format!(
            "invalid GeoidInterpolation value {other}"
        ))),
    }
}

fn parse_interpolation_js(value: &JsValue) -> Result<CoreGeoidInterpolation, JsValue> {
    if let Some(num) = value.as_f64() {
        return parse_interpolation_enum(num);
    }
    if let Some(label) = value.as_string() {
        return match label.as_str() {
            "bilinear" | "Bilinear" => Ok(CoreGeoidInterpolation::Bilinear),
            "bilinearProjFused" | "bilinear_proj_fused" | "BilinearProjFused" => {
                Ok(CoreGeoidInterpolation::BilinearProjFused)
            }
            "ngsBiquadratic" | "ngs_biquadratic" | "NgsBiquadratic" => {
                Ok(CoreGeoidInterpolation::NgsBiquadratic)
            }
            "ngsIntgSpline" | "ngs_intg_spline" | "NgsIntgSpline" => {
                Ok(CoreGeoidInterpolation::NgsIntgSpline)
            }
            other => Err(type_error(&format!(
                "invalid GeoidInterpolation {other:?}: expected GeoidInterpolation enum or label"
            ))),
        };
    }
    Err(type_error(
        "method must be a GeoidInterpolation enum value or label",
    ))
}

/// Display label for a [`GeoidInterpolation`] enum value.
#[wasm_bindgen(js_name = geoidInterpolationLabel)]
pub fn geoid_interpolation_label(
    #[wasm_bindgen(unchecked_param_type = "GeoidInterpolation")] method: f64,
) -> Result<String, JsValue> {
    Ok(parse_interpolation_enum(method)?.to_string())
}

/// Grid sample registration convention.
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GridRegistration {
    /// Node-centred (`PixelIsPoint`).
    NodeCentered,
    /// Cell-centred (`PixelIsArea`).
    CellCentered,
}

impl From<CoreGridRegistration> for GridRegistration {
    fn from(value: CoreGridRegistration) -> Self {
        match value {
            CoreGridRegistration::NodeCentered => Self::NodeCentered,
            CoreGridRegistration::CellCentered => Self::CellCentered,
            _ => unreachable!("unsupported GridRegistration variant"),
        }
    }
}

fn parse_registration_js(value: &JsValue) -> Result<CoreGridRegistration, JsValue> {
    if let Some(num) = value.as_f64() {
        return match index_arg(num, "registration")? {
            0 => Ok(CoreGridRegistration::NodeCentered),
            1 => Ok(CoreGridRegistration::CellCentered),
            other => Err(range_error(&format!(
                "invalid GridRegistration value {other}"
            ))),
        };
    }
    if let Some(label) = value.as_string() {
        return match label.as_str() {
            "nodeCentered" | "node_centered" | "NodeCentered" => {
                Ok(CoreGridRegistration::NodeCentered)
            }
            "cellCentered" | "cell_centered" | "CellCentered" => {
                Ok(CoreGridRegistration::CellCentered)
            }
            other => Err(type_error(&format!(
                "invalid GridRegistration {other:?}: expected \"nodeCentered\" or \"cellCentered\""
            ))),
        };
    }
    Err(type_error(
        "registration must be a GridRegistration enum value or label",
    ))
}

/// Row ordering of input samples supplied when constructing a [`GeoidGrid`].
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GridRowOrder {
    /// Row 0 is the southernmost latitude (`latMinDeg`) and rows ascend north.
    SouthToNorth,
    /// Row 0 is the northernmost latitude and rows descend south.
    NorthToSouth,
}

fn parse_row_order_js(value: &JsValue) -> Result<CoreGridRowOrder, JsValue> {
    if let Some(num) = value.as_f64() {
        return match index_arg(num, "rowOrder")? {
            0 => Ok(CoreGridRowOrder::SouthToNorth),
            1 => Ok(CoreGridRowOrder::NorthToSouth),
            other => Err(range_error(&format!("invalid GridRowOrder value {other}"))),
        };
    }
    if let Some(label) = value.as_string() {
        return match label.as_str() {
            "southToNorth" | "south_to_north" | "SouthToNorth" => {
                Ok(CoreGridRowOrder::SouthToNorth)
            }
            "northToSouth" | "north_to_south" | "NorthToSouth" => {
                Ok(CoreGridRowOrder::NorthToSouth)
            }
            other => Err(type_error(&format!(
                "invalid GridRowOrder {other:?}: expected \"southToNorth\" or \"northToSouth\""
            ))),
        };
    }
    Err(type_error(
        "rowOrder must be a GridRowOrder enum value or label",
    ))
}

/// Length unit of undulation samples stored in a source grid file.
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GeoidLengthUnit {
    /// SI metres (`1.0` m).
    Meters,
    /// Millimetres (`1e-3` m).
    Millimeters,
    /// Centimetres (`1e-2` m).
    Centimeters,
    /// International feet (`0.3048` m).
    Feet,
    /// U.S. survey feet (`1200.0 / 3937.0` m).
    UsSurveyFeet,
}

fn parse_length_unit_enum(value: f64) -> Result<CoreGeoidLengthUnit, JsValue> {
    match index_arg(value, "unit")? {
        0 => Ok(CoreGeoidLengthUnit::Meters),
        1 => Ok(CoreGeoidLengthUnit::Millimeters),
        2 => Ok(CoreGeoidLengthUnit::Centimeters),
        3 => Ok(CoreGeoidLengthUnit::Feet),
        4 => Ok(CoreGeoidLengthUnit::UsSurveyFeet),
        other => Err(range_error(&format!(
            "invalid GeoidLengthUnit value {other}"
        ))),
    }
}

fn parse_length_unit_js(value: &JsValue) -> Result<CoreGeoidLengthUnit, JsValue> {
    if let Some(num) = value.as_f64() {
        return parse_length_unit_enum(num);
    }
    if let Some(label) = value.as_string() {
        return match label.as_str() {
            "meters" | "Meters" => Ok(CoreGeoidLengthUnit::Meters),
            "millimeters" | "Millimeters" => Ok(CoreGeoidLengthUnit::Millimeters),
            "centimeters" | "Centimeters" => Ok(CoreGeoidLengthUnit::Centimeters),
            "feet" | "Feet" => Ok(CoreGeoidLengthUnit::Feet),
            "usSurveyFeet" | "us_survey_feet" | "UsSurveyFeet" => {
                Ok(CoreGeoidLengthUnit::UsSurveyFeet)
            }
            other => Err(type_error(&format!(
                "invalid GeoidLengthUnit {other:?}: expected meters, millimeters, centimeters, feet, or usSurveyFeet"
            ))),
        };
    }
    Err(type_error(
        "unit must be a GeoidLengthUnit enum value or label",
    ))
}

/// Exact multiplicative factor converting one [`GeoidLengthUnit`] into SI metres.
#[wasm_bindgen(js_name = geoidLengthUnitToMetersFactor)]
pub fn geoid_length_unit_to_meters_factor(
    #[wasm_bindgen(unchecked_param_type = "GeoidLengthUnit")] unit: f64,
) -> Result<f64, JsValue> {
    Ok(parse_length_unit_enum(unit)?.to_meters_factor())
}

// --- Reference frame and vertical datum marshaling --------------------------

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum GeoidReferenceFrameJs {
    Unspecified,
    Wgs84,
    Itrf2008,
    Itrf2014,
    Itrf2020,
    #[serde(rename = "nad83_2011")]
    Nad83_2011,
    Nad83Pa11,
    Nad83Ma11,
    Nad83Csrs,
    Etrs89,
    Etrf2020,
    Gda2020,
    Named {
        name: String,
    },
}

fn frame_to_js(frame: &CoreGeoidReferenceFrame) -> GeoidReferenceFrameJs {
    match frame {
        CoreGeoidReferenceFrame::Unspecified => GeoidReferenceFrameJs::Unspecified,
        CoreGeoidReferenceFrame::Wgs84 => GeoidReferenceFrameJs::Wgs84,
        CoreGeoidReferenceFrame::Itrf2008 => GeoidReferenceFrameJs::Itrf2008,
        CoreGeoidReferenceFrame::Itrf2014 => GeoidReferenceFrameJs::Itrf2014,
        CoreGeoidReferenceFrame::Itrf2020 => GeoidReferenceFrameJs::Itrf2020,
        CoreGeoidReferenceFrame::Nad83_2011 => GeoidReferenceFrameJs::Nad83_2011,
        CoreGeoidReferenceFrame::Nad83Pa11 => GeoidReferenceFrameJs::Nad83Pa11,
        CoreGeoidReferenceFrame::Nad83Ma11 => GeoidReferenceFrameJs::Nad83Ma11,
        CoreGeoidReferenceFrame::Nad83Csrs => GeoidReferenceFrameJs::Nad83Csrs,
        CoreGeoidReferenceFrame::Etrs89 => GeoidReferenceFrameJs::Etrs89,
        CoreGeoidReferenceFrame::Etrf2020 => GeoidReferenceFrameJs::Etrf2020,
        CoreGeoidReferenceFrame::Gda2020 => GeoidReferenceFrameJs::Gda2020,
        CoreGeoidReferenceFrame::Named(name) => GeoidReferenceFrameJs::Named { name: name.clone() },
        other => GeoidReferenceFrameJs::Named {
            name: other.to_string(),
        },
    }
}

fn frame_from_kind_str(kind: &str) -> Option<CoreGeoidReferenceFrame> {
    match kind {
        "unspecified" | "Unspecified" => Some(CoreGeoidReferenceFrame::Unspecified),
        "wgs84" | "Wgs84" => Some(CoreGeoidReferenceFrame::Wgs84),
        "itrf2008" | "Itrf2008" => Some(CoreGeoidReferenceFrame::Itrf2008),
        "itrf2014" | "Itrf2014" => Some(CoreGeoidReferenceFrame::Itrf2014),
        "itrf2020" | "Itrf2020" => Some(CoreGeoidReferenceFrame::Itrf2020),
        "nad83_2011" | "nad832011" | "Nad83_2011" => Some(CoreGeoidReferenceFrame::Nad83_2011),
        "nad83Pa11" | "nad83_pa11" | "Nad83Pa11" => Some(CoreGeoidReferenceFrame::Nad83Pa11),
        "nad83Ma11" | "nad83_ma11" | "Nad83Ma11" => Some(CoreGeoidReferenceFrame::Nad83Ma11),
        "nad83Csrs" | "nad83_csrs" | "Nad83Csrs" => Some(CoreGeoidReferenceFrame::Nad83Csrs),
        "etrs89" | "Etrs89" => Some(CoreGeoidReferenceFrame::Etrs89),
        "etrf2020" | "Etrf2020" => Some(CoreGeoidReferenceFrame::Etrf2020),
        "gda2020" | "Gda2020" => Some(CoreGeoidReferenceFrame::Gda2020),
        _ => None,
    }
}

fn parse_reference_frame_js(value: &JsValue) -> Result<CoreGeoidReferenceFrame, JsValue> {
    if let Some(label) = value.as_string() {
        return frame_from_kind_str(&label).ok_or_else(|| {
            type_error(&format!(
                "unknown GeoidReferenceFrame {label:?}; use a canonical frame name, {{ kind: \"named\", name: ... }}, or geoidReferenceFrameParseLabel"
            ))
        });
    }
    if value.is_object() && !value.is_null() {
        let kind = js_sys::Reflect::get(value, &JsValue::from_str("kind"))?
            .as_string()
            .ok_or_else(|| type_error("GeoidReferenceFrame object requires string 'kind'"))?;
        if kind == "named" || kind == "Named" {
            reject_unknown_keys(value, "GeoidReferenceFrame", &["kind", "name"])?;
            let name = js_sys::Reflect::get(value, &JsValue::from_str("name"))?
                .as_string()
                .ok_or_else(|| {
                    type_error("GeoidReferenceFrame { kind: \"named\" } requires string 'name'")
                })?;
            return Ok(CoreGeoidReferenceFrame::Named(name));
        }
        reject_unknown_keys(value, "GeoidReferenceFrame", &["kind"])?;
        return frame_from_kind_str(&kind)
            .ok_or_else(|| type_error(&format!("unknown GeoidReferenceFrame kind {kind:?}")));
    }
    Err(type_error(
        "GeoidReferenceFrame must be a canonical frame name string or tagged object",
    ))
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum GeoidVerticalDatumJs {
    Unspecified,
    Egm96,
    Egm2008,
    Navd88,
    Prvd02,
    Vivd09,
    Asvd02,
    Guvd04,
    Nmvd03,
    Cgvd2013,
    Cgvd28,
    Named { name: String },
}

fn vertical_datum_to_js(datum: &CoreGeoidVerticalDatum) -> GeoidVerticalDatumJs {
    match datum {
        CoreGeoidVerticalDatum::Unspecified => GeoidVerticalDatumJs::Unspecified,
        CoreGeoidVerticalDatum::Egm96 => GeoidVerticalDatumJs::Egm96,
        CoreGeoidVerticalDatum::Egm2008 => GeoidVerticalDatumJs::Egm2008,
        CoreGeoidVerticalDatum::Navd88 => GeoidVerticalDatumJs::Navd88,
        CoreGeoidVerticalDatum::Prvd02 => GeoidVerticalDatumJs::Prvd02,
        CoreGeoidVerticalDatum::Vivd09 => GeoidVerticalDatumJs::Vivd09,
        CoreGeoidVerticalDatum::Asvd02 => GeoidVerticalDatumJs::Asvd02,
        CoreGeoidVerticalDatum::Guvd04 => GeoidVerticalDatumJs::Guvd04,
        CoreGeoidVerticalDatum::Nmvd03 => GeoidVerticalDatumJs::Nmvd03,
        CoreGeoidVerticalDatum::Cgvd2013 => GeoidVerticalDatumJs::Cgvd2013,
        CoreGeoidVerticalDatum::Cgvd28 => GeoidVerticalDatumJs::Cgvd28,
        CoreGeoidVerticalDatum::Named(name) => GeoidVerticalDatumJs::Named { name: name.clone() },
        other => GeoidVerticalDatumJs::Named {
            name: other.to_string(),
        },
    }
}

fn vertical_datum_from_kind_str(kind: &str) -> Option<CoreGeoidVerticalDatum> {
    match kind {
        "unspecified" | "Unspecified" => Some(CoreGeoidVerticalDatum::Unspecified),
        "egm96" | "Egm96" => Some(CoreGeoidVerticalDatum::Egm96),
        "egm2008" | "Egm2008" => Some(CoreGeoidVerticalDatum::Egm2008),
        "navd88" | "Navd88" => Some(CoreGeoidVerticalDatum::Navd88),
        "prvd02" | "Prvd02" => Some(CoreGeoidVerticalDatum::Prvd02),
        "vivd09" | "Vivd09" => Some(CoreGeoidVerticalDatum::Vivd09),
        "asvd02" | "Asvd02" => Some(CoreGeoidVerticalDatum::Asvd02),
        "guvd04" | "Guvd04" => Some(CoreGeoidVerticalDatum::Guvd04),
        "nmvd03" | "Nmvd03" => Some(CoreGeoidVerticalDatum::Nmvd03),
        "cgvd2013" | "Cgvd2013" => Some(CoreGeoidVerticalDatum::Cgvd2013),
        "cgvd28" | "Cgvd28" => Some(CoreGeoidVerticalDatum::Cgvd28),
        _ => None,
    }
}

fn parse_vertical_datum_js(value: &JsValue) -> Result<CoreGeoidVerticalDatum, JsValue> {
    if let Some(label) = value.as_string() {
        return vertical_datum_from_kind_str(&label).ok_or_else(|| {
            type_error(&format!(
                "unknown GeoidVerticalDatum {label:?}; use a canonical datum name, {{ kind: \"named\", name: ... }}, or geoidVerticalDatumParseLabel"
            ))
        });
    }
    if value.is_object() && !value.is_null() {
        let kind = js_sys::Reflect::get(value, &JsValue::from_str("kind"))?
            .as_string()
            .ok_or_else(|| type_error("GeoidVerticalDatum object requires string 'kind'"))?;
        if kind == "named" || kind == "Named" {
            reject_unknown_keys(value, "GeoidVerticalDatum", &["kind", "name"])?;
            let name = js_sys::Reflect::get(value, &JsValue::from_str("name"))?
                .as_string()
                .ok_or_else(|| {
                    type_error("GeoidVerticalDatum { kind: \"named\" } requires string 'name'")
                })?;
            return Ok(CoreGeoidVerticalDatum::Named(name));
        }
        reject_unknown_keys(value, "GeoidVerticalDatum", &["kind"])?;
        return vertical_datum_from_kind_str(&kind)
            .ok_or_else(|| type_error(&format!("unknown GeoidVerticalDatum kind {kind:?}")));
    }
    Err(type_error(
        "GeoidVerticalDatum must be a canonical datum name string or tagged object",
    ))
}

/// Parse a reference-frame header label (such as an ISG 2.0 `ref frame` field)
/// into a [`GeoidReferenceFrame`].
#[wasm_bindgen(
    js_name = geoidReferenceFrameParseLabel,
    unchecked_return_type = "GeoidReferenceFrame"
)]
pub fn geoid_reference_frame_parse_label(label: &str) -> Result<JsValue, JsValue> {
    let frame = CoreGeoidReferenceFrame::parse_label(label);
    to_plain_js(&frame_to_js(&frame), "GeoidReferenceFrame")
}

/// Format a [`GeoidReferenceFrame`] with its canonical engine display string.
#[wasm_bindgen(js_name = geoidReferenceFrameDisplay)]
pub fn geoid_reference_frame_display(
    #[wasm_bindgen(unchecked_param_type = "GeoidReferenceFrameInput")] frame: JsValue,
) -> Result<String, JsValue> {
    Ok(parse_reference_frame_js(&frame)?.to_string())
}

/// Whether two [`GeoidReferenceFrame`] designations refer to the same frame
/// (comparing `named` labels case-insensitively after trimming).
#[wasm_bindgen(js_name = geoidReferenceFrameMatches)]
pub fn geoid_reference_frame_matches(
    #[wasm_bindgen(unchecked_param_type = "GeoidReferenceFrameInput")] a: JsValue,
    #[wasm_bindgen(unchecked_param_type = "GeoidReferenceFrameInput")] b: JsValue,
) -> Result<bool, JsValue> {
    let a = parse_reference_frame_js(&a)?;
    let b = parse_reference_frame_js(&b)?;
    Ok(a.matches(&b))
}

/// Convert a [`TerrestrialFrame`] enum value into its [`GeoidReferenceFrame`].
#[wasm_bindgen(
    js_name = geoidReferenceFrameFromTerrestrialFrame,
    unchecked_return_type = "GeoidReferenceFrame"
)]
pub fn geoid_reference_frame_from_terrestrial_frame(
    #[wasm_bindgen(unchecked_param_type = "TerrestrialFrame")] frame: f64,
) -> Result<JsValue, JsValue> {
    let core_tf = enum_arg(frame, "frame", "TerrestrialFrame", TERRESTRIAL_FRAMES)?;
    let gf = CoreGeoidReferenceFrame::from(core_tf);
    to_plain_js(&frame_to_js(&gf), "GeoidReferenceFrame")
}

/// Parse a vertical-datum header label (such as an ISG 2.0 `height datum`
/// field) into a [`GeoidVerticalDatum`].
#[wasm_bindgen(
    js_name = geoidVerticalDatumParseLabel,
    unchecked_return_type = "GeoidVerticalDatum"
)]
pub fn geoid_vertical_datum_parse_label(label: &str) -> Result<JsValue, JsValue> {
    let datum = CoreGeoidVerticalDatum::parse_label(label);
    to_plain_js(&vertical_datum_to_js(&datum), "GeoidVerticalDatum")
}

/// Format a [`GeoidVerticalDatum`] with its canonical engine display string.
#[wasm_bindgen(js_name = geoidVerticalDatumDisplay)]
pub fn geoid_vertical_datum_display(
    #[wasm_bindgen(unchecked_param_type = "GeoidVerticalDatumInput")] datum: JsValue,
) -> Result<String, JsValue> {
    Ok(parse_vertical_datum_js(&datum)?.to_string())
}

// --- GeoidReference ---------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GeoidReferencePlainJs {
    reference_frame: GeoidReferenceFrameJs,
    vertical_datum: GeoidVerticalDatumJs,
    model_name: Option<String>,
    model_year: Option<String>,
    reference_ellipsoid: Option<String>,
    tide_system: Option<String>,
    epsg_code: Option<String>,
    prescribed_interpolation: Option<u32>,
}

fn reference_to_plain_struct(reference: &CoreGeoidReference) -> GeoidReferencePlainJs {
    GeoidReferencePlainJs {
        reference_frame: frame_to_js(&reference.reference_frame),
        vertical_datum: vertical_datum_to_js(&reference.vertical_datum),
        model_name: reference.model_name.clone(),
        model_year: reference.model_year.clone(),
        reference_ellipsoid: reference.reference_ellipsoid.clone(),
        tide_system: reference.tide_system.clone(),
        epsg_code: reference.epsg_code.clone(),
        prescribed_interpolation: reference
            .prescribed_interpolation
            .map(|m| GeoidInterpolation::from(m) as u32),
    }
}

const GEOID_REFERENCE_KEYS: &[&str] = &[
    "referenceFrame",
    "verticalDatum",
    "modelName",
    "modelYear",
    "referenceEllipsoid",
    "tideSystem",
    "epsgCode",
    "prescribedInterpolation",
];

fn opt_string_prop(obj: &JsValue, key: &str) -> Result<Option<String>, JsValue> {
    let val = js_sys::Reflect::get(obj, &JsValue::from_str(key))?;
    if val.is_undefined() || val.is_null() {
        return Ok(None);
    }
    val.as_string()
        .map(Some)
        .ok_or_else(|| type_error(&format!("GeoidReference.{key} must be a string or null")))
}

fn parse_geoid_reference_js(value: &JsValue) -> Result<CoreGeoidReference, JsValue> {
    if !value.is_object() || value.is_null() {
        return Err(type_error(
            "reference must be a GeoidReference handle or plain object",
        ));
    }
    if let Ok(ptr) = js_sys::Reflect::get(value, &JsValue::from_str("__wbg_ptr")) {
        if let Some(raw_ptr) = ptr.as_f64() {
            if raw_ptr == 0.0 {
                return Err(type_error("GeoidReference handle has been freed"));
            }
            if let Ok(to_plain_fn) =
                js_sys::Reflect::get(value, &JsValue::from_str("__toGeoidRefPlain"))
            {
                if let Some(func) = to_plain_fn.dyn_ref::<js_sys::Function>() {
                    let plain = func.call0(value)?;
                    return parse_geoid_reference_plain(&plain);
                }
            }
            return Err(type_error(
                "reference must be a GeoidReference handle or plain object",
            ));
        }
    }
    parse_geoid_reference_plain(value)
}

fn parse_geoid_reference_plain(value: &JsValue) -> Result<CoreGeoidReference, JsValue> {
    reject_unknown_keys(value, "GeoidReference", GEOID_REFERENCE_KEYS)?;
    let mut reference = CoreGeoidReference::unspecified();

    let rf = js_sys::Reflect::get(value, &JsValue::from_str("referenceFrame"))?;
    if !rf.is_undefined() && !rf.is_null() {
        reference.reference_frame = parse_reference_frame_js(&rf)?;
    }

    let vd = js_sys::Reflect::get(value, &JsValue::from_str("verticalDatum"))?;
    if !vd.is_undefined() && !vd.is_null() {
        reference.vertical_datum = parse_vertical_datum_js(&vd)?;
    }

    reference.model_name = opt_string_prop(value, "modelName")?;
    reference.model_year = opt_string_prop(value, "modelYear")?;
    reference.reference_ellipsoid = opt_string_prop(value, "referenceEllipsoid")?;
    reference.tide_system = opt_string_prop(value, "tideSystem")?;
    reference.epsg_code = opt_string_prop(value, "epsgCode")?;

    let pi = js_sys::Reflect::get(value, &JsValue::from_str("prescribedInterpolation"))?;
    if !pi.is_undefined() && !pi.is_null() {
        reference.prescribed_interpolation = Some(parse_interpolation_js(&pi)?);
    }

    Ok(reference)
}

/// Datum, reference frame, and agency metadata carried by a [`GeoidGrid`].
#[wasm_bindgen]
#[derive(Clone, PartialEq, Eq)]
pub struct GeoidReference {
    inner: CoreGeoidReference,
}

#[wasm_bindgen]
impl GeoidReference {
    /// Build a reference metadata record from a reference frame and vertical datum.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_param_type = "GeoidReferenceFrameInput")] reference_frame: JsValue,
        #[wasm_bindgen(unchecked_param_type = "GeoidVerticalDatumInput")] vertical_datum: JsValue,
    ) -> Result<GeoidReference, JsValue> {
        let frame = parse_reference_frame_js(&reference_frame)?;
        let datum = parse_vertical_datum_js(&vertical_datum)?;
        Ok(Self {
            inner: CoreGeoidReference::new(frame, datum),
        })
    }

    /// Build a [`GeoidReference`] from a plain metadata object.
    #[wasm_bindgen(js_name = fromPlain)]
    pub fn from_plain(
        #[wasm_bindgen(unchecked_param_type = "GeoidReferenceInput")] input: JsValue,
    ) -> Result<GeoidReference, JsValue> {
        Ok(Self {
            inner: parse_geoid_reference_js(&input)?,
        })
    }

    /// An empty metadata record with unspecified reference frame and vertical datum.
    pub fn unspecified() -> GeoidReference {
        Self {
            inner: CoreGeoidReference::unspecified(),
        }
    }

    /// Metadata for NGA EGM96 (`WGS 84` / `EGM96`).
    pub fn egm96() -> GeoidReference {
        Self {
            inner: CoreGeoidReference::egm96(),
        }
    }

    /// Metadata for NGA EGM2008 (`WGS 84` / `EGM2008`).
    pub fn egm2008() -> GeoidReference {
        Self {
            inner: CoreGeoidReference::egm2008(),
        }
    }

    /// Metadata for NOAA NGS GEOID18 CONUS (`NAD 83(2011)` / `NAVD 88`).
    #[wasm_bindgen(js_name = geoid18Conus)]
    pub fn geoid18_conus() -> GeoidReference {
        Self {
            inner: CoreGeoidReference::geoid18_conus(),
        }
    }

    /// Metadata for NOAA NGS GEOID18 Puerto Rico / USVI (`NAD 83(2011)` / `PRVD02`).
    #[wasm_bindgen(js_name = geoid18Prvi)]
    pub fn geoid18_prvi() -> GeoidReference {
        Self {
            inner: CoreGeoidReference::geoid18_prvi(),
        }
    }

    /// Metadata for NOAA NGS GEOID12B CONUS (`NAD 83(2011)` / `NAVD 88`).
    #[wasm_bindgen(js_name = geoid12bConus)]
    pub fn geoid12b_conus() -> GeoidReference {
        Self {
            inner: CoreGeoidReference::geoid12b_conus(),
        }
    }

    /// Metadata for NOAA NGS GEOID12B Alaska (`NAD 83(2011)` / `NAVD 88`).
    #[wasm_bindgen(js_name = geoid12bAlaska)]
    pub fn geoid12b_alaska() -> GeoidReference {
        Self {
            inner: CoreGeoidReference::geoid12b_alaska(),
        }
    }

    /// Metadata for NOAA NGS GEOID12B Hawaii (`NAD 83(PA11)` / Local Tidal).
    #[wasm_bindgen(js_name = geoid12bHawaii)]
    pub fn geoid12b_hawaii() -> GeoidReference {
        Self {
            inner: CoreGeoidReference::geoid12b_hawaii(),
        }
    }

    /// Metadata for NOAA NGS GEOID12B American Samoa (`NAD 83(PA11)` / `ASVD02`).
    #[wasm_bindgen(js_name = geoid12bSamoa)]
    pub fn geoid12b_samoa() -> GeoidReference {
        Self {
            inner: CoreGeoidReference::geoid12b_samoa(),
        }
    }

    /// Metadata for NOAA NGS GEOID12B Guam and Northern Mariana Islands (`NAD 83(MA11)` / `GUVD04`).
    #[wasm_bindgen(js_name = geoid12bGuam)]
    pub fn geoid12b_guam() -> GeoidReference {
        Self {
            inner: CoreGeoidReference::geoid12b_guam(),
        }
    }

    #[wasm_bindgen(getter, js_name = referenceFrame, unchecked_return_type = "GeoidReferenceFrame")]
    pub fn reference_frame(&self) -> Result<JsValue, JsValue> {
        to_plain_js(&frame_to_js(&self.inner.reference_frame), "referenceFrame")
    }

    #[wasm_bindgen(getter, js_name = verticalDatum, unchecked_return_type = "GeoidVerticalDatum")]
    pub fn vertical_datum(&self) -> Result<JsValue, JsValue> {
        to_plain_js(
            &vertical_datum_to_js(&self.inner.vertical_datum),
            "verticalDatum",
        )
    }

    #[wasm_bindgen(getter, js_name = modelName)]
    pub fn model_name(&self) -> Option<String> {
        self.inner.model_name.clone()
    }

    #[wasm_bindgen(getter, js_name = modelYear)]
    pub fn model_year(&self) -> Option<String> {
        self.inner.model_year.clone()
    }

    #[wasm_bindgen(getter, js_name = referenceEllipsoid)]
    pub fn reference_ellipsoid(&self) -> Option<String> {
        self.inner.reference_ellipsoid.clone()
    }

    #[wasm_bindgen(getter, js_name = tideSystem)]
    pub fn tide_system(&self) -> Option<String> {
        self.inner.tide_system.clone()
    }

    #[wasm_bindgen(getter, js_name = epsgCode)]
    pub fn epsg_code(&self) -> Option<String> {
        self.inner.epsg_code.clone()
    }

    #[wasm_bindgen(getter, js_name = prescribedInterpolation)]
    pub fn prescribed_interpolation(&self) -> Option<GeoidInterpolation> {
        self.inner
            .prescribed_interpolation
            .map(GeoidInterpolation::from)
    }

    /// Compare two [`GeoidReference`] values for exact structural equality.
    pub fn equals(&self, other: &GeoidReference) -> bool {
        self.inner == other.inner
    }

    /// Convert to a plain serializable metadata object.
    #[wasm_bindgen(js_name = toPlain, unchecked_return_type = "GeoidReferenceData")]
    pub fn to_plain(&self) -> Result<JsValue, JsValue> {
        to_plain_js(&reference_to_plain_struct(&self.inner), "GeoidReference")
    }

    #[wasm_bindgen(js_name = __toGeoidRefPlain, skip_typescript)]
    pub fn to_geoid_ref_plain(&self) -> Result<JsValue, JsValue> {
        self.to_plain()
    }
}

// --- Error mappers ----------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ProjVgridshiftErrorDetail {
    name: &'static str,
    message: String,
    coordinate: &'static str,
}

fn proj_vgridshift_error(error: CoreProjVgridshiftError) -> JsValue {
    let (kind, coordinate) = match error {
        CoreProjVgridshiftError::NonFiniteCoordinate { field } => {
            (ProjVgridshiftError::NonFiniteCoordinate, field)
        }
        CoreProjVgridshiftError::CoordinateOutsideGrid { field } => {
            (ProjVgridshiftError::CoordinateOutsideGrid, field)
        }
    };
    let name = match kind {
        ProjVgridshiftError::NonFiniteCoordinate => "NonFiniteCoordinate",
        ProjVgridshiftError::CoordinateOutsideGrid => "CoordinateOutsideGrid",
    };
    let detail = ProjVgridshiftErrorDetail {
        name,
        message: error.to_string(),
        coordinate,
    };
    let js_error = js_sys::RangeError::new(&detail.message);
    js_error.set_name(name);
    let value: JsValue = js_error.into();
    js_sys::Reflect::set(&value, &JsValue::from_str("kind"), &JsValue::from_str(name))
        .expect("attach PROJ vertical-grid error kind");
    js_sys::Reflect::set(
        &value,
        &JsValue::from_str("coordinate"),
        &JsValue::from_str(coordinate),
    )
    .expect("attach PROJ vertical-grid error coordinate");
    let detail_value = serde_wasm_bindgen::to_value(&detail)
        .expect("serialize typed PROJ vertical-grid error detail");
    js_sys::Reflect::set(&value, &JsValue::from_str("detail"), &detail_value)
        .expect("attach typed PROJ vertical-grid error detail");
    value
}

fn geoid_error(error: CoreGeoidError) -> JsValue {
    let message = error.to_string();
    let detail = match &error {
        CoreGeoidError::InvalidDimensions { expected, found } => json!({
            "kind": "invalidDimensions",
            "expected": expected,
            "found": found,
        }),
        CoreGeoidError::InvalidSpacing { field } => json!({
            "kind": "invalidSpacing",
            "field": field,
        }),
        CoreGeoidError::NonFiniteValue { index } => json!({
            "kind": "nonFiniteValue",
            "index": index,
        }),
        CoreGeoidError::Parse { reason } => json!({
            "kind": "parse",
            "reason": reason,
        }),
    };
    typed_error("GeoidError", &message, detail)
}

fn geoid_lookup_error(error: CoreGeoidLookupError) -> JsValue {
    let message = error.to_string();
    let detail = match &error {
        CoreGeoidLookupError::NonFiniteCoordinate { field } => json!({
            "kind": "nonFiniteCoordinate",
            "field": field,
        }),
        CoreGeoidLookupError::CoordinateOutsideGrid { field } => json!({
            "kind": "coordinateOutsideGrid",
            "field": field,
        }),
        CoreGeoidLookupError::NoData => json!({
            "kind": "noData",
        }),
        CoreGeoidLookupError::InsufficientGridSize {
            min_rows,
            min_cols,
            rows,
            cols,
        } => json!({
            "kind": "insufficientGridSize",
            "minRows": min_rows,
            "minCols": min_cols,
            "rows": rows,
            "cols": cols,
        }),
        CoreGeoidLookupError::ReferenceFrameMismatch {
            grid_frame,
            coordinate_frame,
        } => json!({
            "kind": "referenceFrameMismatch",
            "gridFrame": frame_to_js(grid_frame),
            "coordinateFrame": frame_to_js(coordinate_frame),
        }),
        CoreGeoidLookupError::UnspecifiedGridFrame { coordinate_frame } => json!({
            "kind": "unspecifiedGridFrame",
            "coordinateFrame": frame_to_js(coordinate_frame),
        }),
        _ => json!({
            "kind": "unknown",
            "message": message,
        }),
    };
    typed_error("GeoidLookupError", &message, detail)
}

// --- GeoidGridSpec parsing --------------------------------------------------

const GEOID_GRID_SPEC_KEYS: &[&str] = &[
    "latMinDeg",
    "lonMinDeg",
    "dlatDeg",
    "dlonDeg",
    "nLat",
    "nLon",
    "registration",
    "rowOrder",
    "unit",
    "reference",
];

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GeoidGridSpecScalars {
    lat_min_deg: f64,
    lon_min_deg: f64,
    dlat_deg: f64,
    dlon_deg: f64,
    n_lat: f64,
    n_lon: f64,
}

fn parse_grid_spec(value: JsValue) -> Result<CoreGeoidGridSpec, JsValue> {
    if !value.is_object() || value.is_null() {
        return Err(type_error("spec must be a GeoidGridSpec object"));
    }
    reject_unknown_keys(&value, "GeoidGridSpec", GEOID_GRID_SPEC_KEYS)?;
    let scalars: GeoidGridSpecScalars = crate::decode::part_from_value(value.clone())
        .map_err(|e| type_error(&format!("invalid GeoidGridSpec: {e}")))?;
    let n_lat = index_arg(scalars.n_lat, "spec.nLat")?;
    let n_lon = index_arg(scalars.n_lon, "spec.nLon")?;

    let mut spec = CoreGeoidGridSpec::new(
        scalars.lat_min_deg,
        scalars.lon_min_deg,
        scalars.dlat_deg,
        scalars.dlon_deg,
        n_lat,
        n_lon,
    );

    let reg = js_sys::Reflect::get(&value, &JsValue::from_str("registration"))?;
    if !reg.is_undefined() && !reg.is_null() {
        spec = spec.with_registration(parse_registration_js(&reg)?);
    }

    let order = js_sys::Reflect::get(&value, &JsValue::from_str("rowOrder"))?;
    if !order.is_undefined() && !order.is_null() {
        spec = spec.with_row_order(parse_row_order_js(&order)?);
    }

    let unit = js_sys::Reflect::get(&value, &JsValue::from_str("unit"))?;
    if !unit.is_undefined() && !unit.is_null() {
        spec = spec.with_unit(parse_length_unit_js(&unit)?);
    }

    let reference = js_sys::Reflect::get(&value, &JsValue::from_str("reference"))?;
    if !reference.is_undefined() && !reference.is_null() {
        spec = spec.with_reference(parse_geoid_reference_js(&reference)?);
    }

    Ok(spec)
}

// --- Zero-setup free functions ----------------------------------------------

/// Geoid undulation `N` (metres above the WGS84 ellipsoid) at a geodetic
/// position in radians, from the embedded EGM96 1-degree global grid.
/// `coarseGeoidUndulation` has the 30-degree grid without that data.
#[wasm_bindgen(js_name = geoidUndulation)]
pub fn geoid_undulation(lat_rad: f64, lon_rad: f64) -> f64 {
    core_geoid_undulation(lat_rad, lon_rad)
}

/// Orthometric height `H = h - N` (metres above mean sea level) from an
/// ellipsoidal height and a geodetic position in radians, using the built-in
/// grid's undulation.
#[wasm_bindgen(js_name = orthometricHeightM)]
pub fn orthometric_height_m(ellipsoidal_height_m: f64, lat_rad: f64, lon_rad: f64) -> f64 {
    core_orthometric_height_m(ellipsoidal_height_m, lat_rad, lon_rad)
}

/// Ellipsoidal height `h = H + N` (metres above the WGS84 ellipsoid) from an
/// orthometric height and a geodetic position in radians, using the built-in
/// grid's undulation.
#[wasm_bindgen(js_name = ellipsoidalHeightM)]
pub fn ellipsoidal_height_m(orthometric_height_m: f64, lat_rad: f64, lon_rad: f64) -> f64 {
    core_ellipsoidal_height_m(orthometric_height_m, lat_rad, lon_rad)
}

/// Geoid undulation `N` in metres at a geodetic position in radians, from the
/// built-in 30-degree grid. Its error against EGM96 is 20.3 m RMS and up to
/// 78.1 m; `geoidUndulation` takes the 1-degree grid.
#[wasm_bindgen(js_name = coarseGeoidUndulation)]
pub fn coarse_geoid_undulation(lat_rad: f64, lon_rad: f64) -> f64 {
    sidereon_core::geoid::coarse_geoid_undulation(lat_rad, lon_rad)
}

/// `coarseGeoidUndulation` for flat `[latRad, lonRad, ...]` pairs.
#[wasm_bindgen(js_name = coarseGeoidUndulationsRad)]
pub fn coarse_geoid_undulations_rad(points_rad: &[f64]) -> Result<Vec<f64>, JsValue> {
    let points = points_from_flat("pointsRad", points_rad)?;
    Ok(sidereon_core::geoid::coarse_geoid_undulations_rad(&points))
}

/// `coarseGeoidUndulation` for flat `[latDeg, lonDeg, ...]` pairs.
#[wasm_bindgen(js_name = coarseGeoidUndulationsDeg)]
pub fn coarse_geoid_undulations_deg(points_deg: &[f64]) -> Result<Vec<f64>, JsValue> {
    let points = points_from_flat("pointsDeg", points_deg)?;
    Ok(sidereon_core::geoid::coarse_geoid_undulations_deg(&points))
}

/// Orthometric height `H = h - N` in metres with the 30-degree grid.
#[wasm_bindgen(js_name = coarseOrthometricHeightM)]
pub fn coarse_orthometric_height_m(ellipsoidal_height_m: f64, lat_rad: f64, lon_rad: f64) -> f64 {
    sidereon_core::geoid::coarse_orthometric_height_m(ellipsoidal_height_m, lat_rad, lon_rad)
}

/// Ellipsoidal height `h = H + N` in metres with the 30-degree grid.
#[wasm_bindgen(js_name = coarseEllipsoidalHeightM)]
pub fn coarse_ellipsoidal_height_m(orthometric_height_m: f64, lat_rad: f64, lon_rad: f64) -> f64 {
    sidereon_core::geoid::coarse_ellipsoidal_height_m(orthometric_height_m, lat_rad, lon_rad)
}

/// Geoid undulation `N` (metres above the WGS84 ellipsoid) at a geodetic
/// position in radians, from the embedded GENUINE EGM96 1-degree global grid.
#[wasm_bindgen(js_name = egm96Undulation)]
pub fn egm96_undulation(lat_rad: f64, lon_rad: f64) -> f64 {
    core_egm96_undulation(lat_rad, lon_rad)
}

/// Batch EGM96 undulation lookup for flat `[latRad, lonRad, ...]` pairs.
#[wasm_bindgen(js_name = egm96UndulationsRad)]
pub fn egm96_undulations_rad(points_rad: &[f64]) -> Result<Vec<f64>, JsValue> {
    Ok(core_egm96_undulations_rad(&points_from_flat(
        "pointsRad",
        points_rad,
    )?))
}

/// Batch EGM96 undulation lookup for flat `[latDeg, lonDeg, ...]` pairs.
#[wasm_bindgen(js_name = egm96UndulationsDeg)]
pub fn egm96_undulations_deg(points_deg: &[f64]) -> Result<Vec<f64>, JsValue> {
    Ok(core_egm96_undulations_deg(&points_from_flat(
        "pointsDeg",
        points_deg,
    )?))
}

/// Batch EGM96 undulation lookup for flat `[latRad, lonRad, ...]`
/// pairs.
#[wasm_bindgen(js_name = geoidUndulationsRad)]
pub fn geoid_undulations_rad(points_rad: &[f64]) -> Result<Vec<f64>, JsValue> {
    Ok(core_geoid_undulations_rad(&points_from_flat(
        "pointsRad",
        points_rad,
    )?))
}

/// Batch EGM96 undulation lookup for flat `[latDeg, lonDeg, ...]`
/// pairs.
#[wasm_bindgen(js_name = geoidUndulationsDeg)]
pub fn geoid_undulations_deg(points_deg: &[f64]) -> Result<Vec<f64>, JsValue> {
    Ok(core_geoid_undulations_deg(&points_from_flat(
        "pointsDeg",
        points_deg,
    )?))
}

/// Orthometric height `H = h - N` (metres above mean sea level) from an
/// ellipsoidal height and a geodetic position in radians, using the embedded
/// genuine EGM96 1-degree model.
#[wasm_bindgen(js_name = egm96OrthometricHeightM)]
pub fn egm96_orthometric_height_m(ellipsoidal_height_m: f64, lat_rad: f64, lon_rad: f64) -> f64 {
    core_egm96_orthometric_height_m(ellipsoidal_height_m, lat_rad, lon_rad)
}

/// Ellipsoidal height `h = H + N` (metres above the WGS84 ellipsoid) from an
/// orthometric height and a geodetic position in radians, using the embedded
/// genuine EGM96 1-degree model.
#[wasm_bindgen(js_name = egm96EllipsoidalHeightM)]
pub fn egm96_ellipsoidal_height_m(orthometric_height_m: f64, lat_rad: f64, lon_rad: f64) -> f64 {
    core_egm96_ellipsoidal_height_m(orthometric_height_m, lat_rad, lon_rad)
}

// --- GeoidGrid --------------------------------------------------------------

/// A regular latitude/longitude grid of geoid undulation samples, wrapping a
/// real (loaded) geoid model.
#[wasm_bindgen]
#[derive(Clone)]
pub struct GeoidGrid {
    pub(crate) inner: CoreGeoidGrid,
}

#[wasm_bindgen]
impl GeoidGrid {
    /// Build a grid from its origin, spacing, dimensions, and row-major samples
    /// (metres, latitude ascending outer, longitude ascending inner).
    #[wasm_bindgen(constructor)]
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        lat_min_deg: f64,
        lon_min_deg: f64,
        dlat_deg: f64,
        dlon_deg: f64,
        n_lat: f64,
        n_lon: f64,
        values_m: Vec<f64>,
    ) -> Result<GeoidGrid, JsValue> {
        let n_lat = index_arg(n_lat, "nLat")?;
        let n_lon = index_arg(n_lon, "nLon")?;
        let inner = CoreGeoidGrid::new(
            lat_min_deg,
            lon_min_deg,
            dlat_deg,
            dlon_deg,
            n_lat,
            n_lon,
            values_m,
        )
        .map_err(geoid_error)?;
        Ok(GeoidGrid { inner })
    }

    /// Build a cell-centred (`PixelIsArea`) geoid grid in SI metres from
    /// south-to-north row-major samples.
    #[wasm_bindgen(js_name = newCellCentered)]
    #[allow(clippy::too_many_arguments)]
    pub fn new_cell_centered(
        south_edge_deg: f64,
        west_edge_deg: f64,
        dlat_deg: f64,
        dlon_deg: f64,
        n_lat: f64,
        n_lon: f64,
        values_m: Vec<f64>,
    ) -> Result<GeoidGrid, JsValue> {
        let n_lat = index_arg(n_lat, "nLat")?;
        let n_lon = index_arg(n_lon, "nLon")?;
        let inner = CoreGeoidGrid::new_cell_centered(
            south_edge_deg,
            west_edge_deg,
            dlat_deg,
            dlon_deg,
            n_lat,
            n_lon,
            values_m,
        )
        .map_err(geoid_error)?;
        Ok(GeoidGrid { inner })
    }

    /// Build a grid from caller-supplied samples with explicit registration,
    /// row order, length unit, optional no-data sentinel, and datum reference
    /// metadata.
    #[wasm_bindgen(js_name = fromSamples)]
    pub fn from_samples(
        #[wasm_bindgen(unchecked_param_type = "GeoidGridSpec")] spec: JsValue,
        values: &[f64],
        nodata_sentinel: Option<f64>,
    ) -> Result<GeoidGrid, JsValue> {
        let spec = parse_grid_spec(spec)?;
        let inner =
            CoreGeoidGrid::from_samples(&spec, values, nodata_sentinel).map_err(geoid_error)?;
        Ok(GeoidGrid { inner })
    }

    /// Parse a grid from the documented whitespace-delimited text format.
    #[wasm_bindgen(js_name = fromText)]
    pub fn from_text(text: &str) -> Result<GeoidGrid, JsValue> {
        let inner = CoreGeoidGrid::from_text(text).map_err(geoid_error)?;
        Ok(GeoidGrid { inner })
    }

    /// Parse an EGM96 `WW15MGH.DAC` byte buffer into a full-resolution grid.
    #[wasm_bindgen(js_name = fromEgm96Dac)]
    pub fn from_egm96_dac(bytes: &[u8]) -> Result<GeoidGrid, JsValue> {
        let inner = CoreGeoidGrid::from_egm96_dac(bytes).map_err(geoid_error)?;
        Ok(GeoidGrid { inner })
    }

    /// Parse PROJ's public EGM96 15-arcminute `egm96_15.gtx` byte stream.
    #[wasm_bindgen(js_name = fromProjEgm96Gtx)]
    pub fn from_proj_egm96_gtx(bytes: &[u8]) -> Result<GeoidGrid, JsValue> {
        let inner = CoreGeoidGrid::from_proj_egm96_gtx(bytes).map_err(geoid_error)?;
        Ok(GeoidGrid { inner })
    }

    /// Parse any global or regional PROJ / NOAA `.gtx` vertical-shift grid
    /// (assuming samples in SI metres) with `-88.8888` and `|N| > 1000` m
    /// no-data masking.
    #[wasm_bindgen(js_name = fromProjGtx)]
    pub fn from_proj_gtx(bytes: &[u8]) -> Result<GeoidGrid, JsValue> {
        let inner = CoreGeoidGrid::from_proj_gtx(bytes).map_err(geoid_error)?;
        Ok(GeoidGrid { inner })
    }

    /// Parse a PROJ / NOAA `.gtx` vertical-shift grid whose samples are stored
    /// in `unit`.
    #[wasm_bindgen(js_name = fromProjGtxWithUnit)]
    pub fn from_proj_gtx_with_unit(
        bytes: &[u8],
        #[wasm_bindgen(unchecked_param_type = "GeoidLengthUnit")] unit: f64,
    ) -> Result<GeoidGrid, JsValue> {
        let unit = parse_length_unit_enum(unit)?;
        let inner = CoreGeoidGrid::from_proj_gtx_with_unit(bytes, unit).map_err(geoid_error)?;
        Ok(GeoidGrid { inner })
    }

    /// Parse a NOAA NGS binary `.bin` geoid grid (GEOID18, GEOID12B, etc.) in
    /// little-endian (`Format_pc`) or big-endian (`Format_unix`) byte order.
    #[wasm_bindgen(js_name = fromNgsBin)]
    pub fn from_ngs_bin(bytes: &[u8]) -> Result<GeoidGrid, JsValue> {
        let inner = CoreGeoidGrid::from_ngs_bin(bytes).map_err(geoid_error)?;
        Ok(GeoidGrid { inner })
    }

    /// Parse a NOAA NGS binary `.bin` geoid grid and attach datum metadata.
    #[wasm_bindgen(js_name = fromNgsBinWithReference)]
    pub fn from_ngs_bin_with_reference(
        bytes: &[u8],
        #[wasm_bindgen(unchecked_param_type = "GeoidReference | GeoidReferenceInput")]
        reference: JsValue,
    ) -> Result<GeoidGrid, JsValue> {
        let reference = parse_geoid_reference_js(&reference)?;
        let inner =
            CoreGeoidGrid::from_ngs_bin_with_reference(bytes, reference).map_err(geoid_error)?;
        Ok(GeoidGrid { inner })
    }

    /// Parse an International Service for the Geoid (ISG) version 2.0 text grid
    /// (`.isg`) from raw bytes.
    #[wasm_bindgen(js_name = fromIsg)]
    pub fn from_isg(bytes: &[u8]) -> Result<GeoidGrid, JsValue> {
        let inner = CoreGeoidGrid::from_isg(bytes).map_err(geoid_error)?;
        Ok(GeoidGrid { inner })
    }

    /// Parse a full NGA EGM2008 row-framed interpolation raster.
    #[wasm_bindgen(js_name = fromEgm2008Raster)]
    pub fn from_egm2008_raster(
        bytes: &[u8],
        #[wasm_bindgen(unchecked_param_type = "Egm2008GridSpacing")] spacing: f64,
    ) -> Result<GeoidGrid, JsValue> {
        let spacing = parse_egm2008_spacing(spacing)?;
        let inner = CoreGeoidGrid::from_egm2008_raster(bytes, spacing).map_err(geoid_error)?;
        Ok(GeoidGrid { inner })
    }

    /// Parse a cropped NGA EGM2008 row-framed interpolation raster window.
    #[wasm_bindgen(js_name = fromEgm2008RasterWindow)]
    pub fn from_egm2008_raster_window(
        bytes: &[u8],
        #[wasm_bindgen(unchecked_param_type = "Egm2008GridSpacing")] spacing: f64,
        lat_min_deg: f64,
        lon_min_deg: f64,
        n_lat: f64,
        n_lon: f64,
    ) -> Result<GeoidGrid, JsValue> {
        let spacing = parse_egm2008_spacing(spacing)?;
        let n_lat = index_arg(n_lat, "nLat")?;
        let n_lon = index_arg(n_lon, "nLon")?;
        let window = Egm2008RasterWindow::new(spacing, lat_min_deg, lon_min_deg, n_lat, n_lon)
            .map_err(geoid_error)?;
        let inner =
            CoreGeoidGrid::from_egm2008_raster_window(bytes, window).map_err(geoid_error)?;
        Ok(GeoidGrid { inner })
    }

    // --- Grid metadata, reference, and no-data accessors --------------------

    /// Number of latitude rows in this grid.
    #[wasm_bindgen(getter, js_name = nLat)]
    pub fn n_lat(&self) -> usize {
        self.inner.n_lat()
    }

    /// Number of longitude columns in this grid.
    #[wasm_bindgen(getter, js_name = nLon)]
    pub fn n_lon(&self) -> usize {
        self.inner.n_lon()
    }

    /// Latitude spacing between adjacent samples, in degrees.
    #[wasm_bindgen(getter, js_name = dlatDeg)]
    pub fn dlat_deg(&self) -> f64 {
        self.inner.dlat_deg()
    }

    /// Longitude spacing between adjacent samples, in degrees.
    #[wasm_bindgen(getter, js_name = dlonDeg)]
    pub fn dlon_deg(&self) -> f64 {
        self.inner.dlon_deg()
    }

    /// Declared southern origin in degrees.
    #[wasm_bindgen(getter, js_name = latMinDeg)]
    pub fn lat_min_deg(&self) -> f64 {
        self.inner.lat_min_deg()
    }

    /// Declared western origin in degrees.
    #[wasm_bindgen(getter, js_name = lonMinDeg)]
    pub fn lon_min_deg(&self) -> f64 {
        self.inner.lon_min_deg()
    }

    /// Effective latitude of row `0` (southmost sample centre) in degrees.
    #[wasm_bindgen(getter, js_name = nodeLatMinDeg)]
    pub fn node_lat_min_deg(&self) -> f64 {
        self.inner.node_lat_min_deg()
    }

    /// Effective longitude of column `0` (westmost sample centre) in degrees.
    #[wasm_bindgen(getter, js_name = nodeLonMinDeg)]
    pub fn node_lon_min_deg(&self) -> f64 {
        self.inner.node_lon_min_deg()
    }

    /// Effective latitude of the northmost sample centre in degrees.
    #[wasm_bindgen(getter, js_name = nodeLatMaxDeg)]
    pub fn node_lat_max_deg(&self) -> f64 {
        self.inner.node_lat_max_deg()
    }

    /// Effective longitude of the eastmost sample centre in degrees.
    #[wasm_bindgen(getter, js_name = nodeLonMaxDeg)]
    pub fn node_lon_max_deg(&self) -> f64 {
        self.inner.node_lon_max_deg()
    }

    /// Sample registration convention of this grid.
    #[wasm_bindgen(getter)]
    pub fn registration(&self) -> GridRegistration {
        self.inner.registration().into()
    }

    /// Datum, reference frame, and agency metadata carried by this grid.
    #[wasm_bindgen(getter)]
    pub fn reference(&self) -> GeoidReference {
        GeoidReference {
            inner: self.inner.reference().clone(),
        }
    }

    /// Return a cloned copy of this grid with updated datum and reference-frame
    /// metadata. Does not consume `this` or `reference`.
    #[wasm_bindgen(js_name = withReference)]
    pub fn with_reference(
        &self,
        #[wasm_bindgen(unchecked_param_type = "GeoidReference | GeoidReferenceInput")]
        reference: JsValue,
    ) -> Result<GeoidGrid, JsValue> {
        let reference = parse_geoid_reference_js(&reference)?;
        Ok(GeoidGrid {
            inner: self.inner.clone().with_reference(reference),
        })
    }

    /// Replace the datum and reference-frame metadata carried by this grid in
    /// place. Does not consume `reference`.
    #[wasm_bindgen(js_name = setReference)]
    pub fn set_reference(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "GeoidReference | GeoidReferenceInput")]
        reference: JsValue,
    ) -> Result<(), JsValue> {
        let reference = parse_geoid_reference_js(&reference)?;
        self.inner.set_reference(reference);
        Ok(())
    }

    /// Whether this grid contains any no-data nodes.
    #[wasm_bindgen(getter, js_name = hasNodata)]
    pub fn has_nodata(&self) -> bool {
        self.inner.has_nodata()
    }

    /// Number of no-data nodes recorded in this grid.
    #[wasm_bindgen(getter, js_name = nodataCount)]
    pub fn nodata_count(&self) -> usize {
        self.inner.nodata_count()
    }

    /// Whether sample `(row, col)` (0-based, south-to-north, west-to-east) is
    /// marked as no-data. Out-of-bounds indices return `false`.
    #[wasm_bindgen(js_name = isNodata)]
    pub fn is_nodata(&self, row: f64, col: f64) -> Result<bool, JsValue> {
        let row = index_arg(row, "row")?;
        let col = index_arg(col, "col")?;
        Ok(self.inner.is_nodata(row, col))
    }

    /// Return the undulation sample (metres) at `(row, col)`, or `undefined` if
    /// out of bounds or marked no-data.
    #[wasm_bindgen(js_name = sampleM)]
    pub fn sample_m(&self, row: f64, col: f64) -> Result<Option<f64>, JsValue> {
        let row = index_arg(row, "row")?;
        let col = index_arg(col, "col")?;
        Ok(self.inner.sample_m(row, col))
    }

    /// Compare two [`GeoidGrid`] values for structural equality (including
    /// datum/reference metadata and no-data mask).
    pub fn equals(&self, other: &GeoidGrid) -> bool {
        self.inner == other.inner
    }

    /// Verify that a caller's `coordinateFrame` matches this grid's recorded
    /// reference frame. Throws a typed `GeoidLookupError` on mismatch or when
    /// the grid's frame is unspecified against a concrete coordinate frame.
    #[wasm_bindgen(js_name = checkFrameCompatibility)]
    pub fn check_frame_compatibility(
        &self,
        #[wasm_bindgen(unchecked_param_type = "GeoidReferenceFrameInput")]
        coordinate_frame: JsValue,
    ) -> Result<(), JsValue> {
        let frame = parse_reference_frame_js(&coordinate_frame)?;
        self.inner
            .check_frame_compatibility(&frame)
            .map_err(geoid_lookup_error)
    }

    // --- Existing bilinear undulation and height methods --------------------

    /// Bilinearly interpolated undulation `N` (metres) at a geodetic position in
    /// radians.
    #[wasm_bindgen(js_name = undulationRad)]
    pub fn undulation_rad(&self, lat_rad: f64, lon_rad: f64) -> f64 {
        self.inner.undulation_rad(lat_rad, lon_rad)
    }

    /// Evaluate PROJ 9.3.0-compatible vertical-grid interpolation at geodetic
    /// radians.
    #[wasm_bindgen(js_name = undulationProjRad)]
    pub fn undulation_proj_rad(
        &self,
        lat_rad: f64,
        lon_rad: f64,
        arithmetic: ProjVgridshiftArithmetic,
    ) -> Result<f64, JsValue> {
        self.inner
            .undulation_proj_rad(lat_rad, lon_rad, arithmetic.into())
            .map_err(proj_vgridshift_error)
    }

    /// Batch undulation lookup for flat `[latRad, lonRad, ...]` pairs.
    #[wasm_bindgen(js_name = undulationsRad)]
    pub fn undulations_rad(&self, points_rad: &[f64]) -> Result<Vec<f64>, JsValue> {
        Ok(self
            .inner
            .undulations_rad(&points_from_flat("pointsRad", points_rad)?))
    }

    /// Bilinearly interpolated undulation `N` (metres) at a geodetic position in
    /// degrees.
    #[wasm_bindgen(js_name = undulationDeg)]
    pub fn undulation_deg(&self, lat_deg: f64, lon_deg: f64) -> f64 {
        self.inner.undulation_deg(lat_deg, lon_deg)
    }

    /// Batch undulation lookup for flat `[latDeg, lonDeg, ...]` pairs.
    #[wasm_bindgen(js_name = undulationsDeg)]
    pub fn undulations_deg(&self, points_deg: &[f64]) -> Result<Vec<f64>, JsValue> {
        Ok(self
            .inner
            .undulations_deg(&points_from_flat("pointsDeg", points_deg)?))
    }

    /// Orthometric height from ellipsoidal height and radians.
    #[wasm_bindgen(js_name = orthometricHeightRad)]
    pub fn orthometric_height_rad(
        &self,
        ellipsoidal_height_m: f64,
        lat_rad: f64,
        lon_rad: f64,
    ) -> f64 {
        self.inner
            .orthometric_height_rad(ellipsoidal_height_m, lat_rad, lon_rad)
    }

    /// Ellipsoidal height from orthometric height and radians.
    #[wasm_bindgen(js_name = ellipsoidalHeightRad)]
    pub fn ellipsoidal_height_rad(
        &self,
        orthometric_height_m: f64,
        lat_rad: f64,
        lon_rad: f64,
    ) -> f64 {
        self.inner
            .ellipsoidal_height_rad(orthometric_height_m, lat_rad, lon_rad)
    }

    /// Orthometric height from ellipsoidal height and degrees.
    #[wasm_bindgen(js_name = orthometricHeightDeg)]
    pub fn orthometric_height_deg(
        &self,
        ellipsoidal_height_m: f64,
        lat_deg: f64,
        lon_deg: f64,
    ) -> f64 {
        self.inner
            .orthometric_height_deg(ellipsoidal_height_m, lat_deg, lon_deg)
    }

    /// Ellipsoidal height from orthometric height and degrees.
    #[wasm_bindgen(js_name = ellipsoidalHeightDeg)]
    pub fn ellipsoidal_height_deg(
        &self,
        orthometric_height_m: f64,
        lat_deg: f64,
        lon_deg: f64,
    ) -> f64 {
        self.inner
            .ellipsoidal_height_deg(orthometric_height_m, lat_deg, lon_deg)
    }

    // --- New interpolation, checked, gap, and frame-checked methods ---------

    /// Nine-point (`3x3`) biquadratic undulation interpolation (metres) in
    /// degrees (NOAA Technical Memorandum NOS NGS 84).
    #[wasm_bindgen(js_name = undulationBiquadraticDeg)]
    pub fn undulation_biquadratic_deg(&self, lat_deg: f64, lon_deg: f64) -> Result<f64, JsValue> {
        self.inner
            .undulation_biquadratic_deg(lat_deg, lon_deg)
            .map_err(geoid_lookup_error)
    }

    /// Nine-point (`3x3`) biquadratic undulation interpolation (metres) in
    /// radians.
    #[wasm_bindgen(js_name = undulationBiquadraticRad)]
    pub fn undulation_biquadratic_rad(&self, lat_rad: f64, lon_rad: f64) -> Result<f64, JsValue> {
        self.inner
            .undulation_biquadratic_rad(lat_rad, lon_rad)
            .map_err(geoid_lookup_error)
    }

    /// NOAA NGS `INTG` v3.4 natural bicubic spline undulation interpolation
    /// (metres) in degrees.
    #[wasm_bindgen(js_name = undulationNgsIntgDeg)]
    pub fn undulation_ngs_intg_deg(&self, lat_deg: f64, lon_deg: f64) -> Result<f64, JsValue> {
        self.inner
            .undulation_ngs_intg_deg(lat_deg, lon_deg)
            .map_err(geoid_lookup_error)
    }

    /// NOAA NGS `INTG` v3.4 natural bicubic spline undulation interpolation
    /// (metres) in radians.
    #[wasm_bindgen(js_name = undulationNgsIntgRad)]
    pub fn undulation_ngs_intg_rad(&self, lat_rad: f64, lon_rad: f64) -> Result<f64, JsValue> {
        self.inner
            .undulation_ngs_intg_rad(lat_rad, lon_rad)
            .map_err(geoid_lookup_error)
    }

    /// Checked undulation lookup (metres) in radians using `method`.
    #[wasm_bindgen(js_name = undulationCheckedRad)]
    pub fn undulation_checked_rad(
        &self,
        lat_rad: f64,
        lon_rad: f64,
        #[wasm_bindgen(unchecked_param_type = "GeoidInterpolation")] method: f64,
    ) -> Result<f64, JsValue> {
        let method = parse_interpolation_enum(method)?;
        self.inner
            .undulation_checked_rad(lat_rad, lon_rad, method)
            .map_err(geoid_lookup_error)
    }

    /// Checked undulation lookup (metres) in degrees using `method`.
    #[wasm_bindgen(js_name = undulationCheckedDeg)]
    pub fn undulation_checked_deg(
        &self,
        lat_deg: f64,
        lon_deg: f64,
        #[wasm_bindgen(unchecked_param_type = "GeoidInterpolation")] method: f64,
    ) -> Result<f64, JsValue> {
        let method = parse_interpolation_enum(method)?;
        self.inner
            .undulation_checked_deg(lat_deg, lon_deg, method)
            .map_err(geoid_lookup_error)
    }

    /// Undulation lookup (metres) in radians returning `undefined` when the
    /// interpolation stencil touches a no-data node.
    #[wasm_bindgen(js_name = undulationOrGapRad)]
    pub fn undulation_or_gap_rad(
        &self,
        lat_rad: f64,
        lon_rad: f64,
        #[wasm_bindgen(unchecked_param_type = "GeoidInterpolation")] method: f64,
    ) -> Result<Option<f64>, JsValue> {
        let method = parse_interpolation_enum(method)?;
        self.inner
            .undulation_or_gap_rad(lat_rad, lon_rad, method)
            .map_err(geoid_lookup_error)
    }

    /// Undulation lookup (metres) in degrees returning `undefined` when the
    /// interpolation stencil touches a no-data node.
    #[wasm_bindgen(js_name = undulationOrGapDeg)]
    pub fn undulation_or_gap_deg(
        &self,
        lat_deg: f64,
        lon_deg: f64,
        #[wasm_bindgen(unchecked_param_type = "GeoidInterpolation")] method: f64,
    ) -> Result<Option<f64>, JsValue> {
        let method = parse_interpolation_enum(method)?;
        self.inner
            .undulation_or_gap_deg(lat_deg, lon_deg, method)
            .map_err(geoid_lookup_error)
    }

    /// Frame-checked orthometric height `H = h - N` (metres) in radians.
    #[wasm_bindgen(js_name = orthometricHeightCheckedRad)]
    pub fn orthometric_height_checked_rad(
        &self,
        ellipsoidal_height_m: f64,
        lat_rad: f64,
        lon_rad: f64,
        #[wasm_bindgen(unchecked_param_type = "GeoidReferenceFrameInput")]
        coordinate_frame: JsValue,
        #[wasm_bindgen(unchecked_param_type = "GeoidInterpolation")] method: f64,
    ) -> Result<f64, JsValue> {
        let frame = parse_reference_frame_js(&coordinate_frame)?;
        let method = parse_interpolation_enum(method)?;
        self.inner
            .orthometric_height_checked_rad(ellipsoidal_height_m, lat_rad, lon_rad, &frame, method)
            .map_err(geoid_lookup_error)
    }

    /// Frame-checked orthometric height `H = h - N` (metres) in degrees.
    #[wasm_bindgen(js_name = orthometricHeightCheckedDeg)]
    pub fn orthometric_height_checked_deg(
        &self,
        ellipsoidal_height_m: f64,
        lat_deg: f64,
        lon_deg: f64,
        #[wasm_bindgen(unchecked_param_type = "GeoidReferenceFrameInput")]
        coordinate_frame: JsValue,
        #[wasm_bindgen(unchecked_param_type = "GeoidInterpolation")] method: f64,
    ) -> Result<f64, JsValue> {
        let frame = parse_reference_frame_js(&coordinate_frame)?;
        let method = parse_interpolation_enum(method)?;
        self.inner
            .orthometric_height_checked_deg(ellipsoidal_height_m, lat_deg, lon_deg, &frame, method)
            .map_err(geoid_lookup_error)
    }

    /// Frame-checked ellipsoidal height `h = H + N` (metres) in radians.
    #[wasm_bindgen(js_name = ellipsoidalHeightCheckedRad)]
    pub fn ellipsoidal_height_checked_rad(
        &self,
        orthometric_height_m: f64,
        lat_rad: f64,
        lon_rad: f64,
        #[wasm_bindgen(unchecked_param_type = "GeoidReferenceFrameInput")]
        coordinate_frame: JsValue,
        #[wasm_bindgen(unchecked_param_type = "GeoidInterpolation")] method: f64,
    ) -> Result<f64, JsValue> {
        let frame = parse_reference_frame_js(&coordinate_frame)?;
        let method = parse_interpolation_enum(method)?;
        self.inner
            .ellipsoidal_height_checked_rad(orthometric_height_m, lat_rad, lon_rad, &frame, method)
            .map_err(geoid_lookup_error)
    }

    /// Frame-checked ellipsoidal height `h = H + N` (metres) in degrees.
    #[wasm_bindgen(js_name = ellipsoidalHeightCheckedDeg)]
    pub fn ellipsoidal_height_checked_deg(
        &self,
        orthometric_height_m: f64,
        lat_deg: f64,
        lon_deg: f64,
        #[wasm_bindgen(unchecked_param_type = "GeoidReferenceFrameInput")]
        coordinate_frame: JsValue,
        #[wasm_bindgen(unchecked_param_type = "GeoidInterpolation")] method: f64,
    ) -> Result<f64, JsValue> {
        let frame = parse_reference_frame_js(&coordinate_frame)?;
        let method = parse_interpolation_enum(method)?;
        self.inner
            .ellipsoidal_height_checked_deg(orthometric_height_m, lat_deg, lon_deg, &frame, method)
            .map_err(geoid_lookup_error)
    }

    /// Frame-checked orthometric height `H = h - N` (metres) in radians,
    /// returning `undefined` on no-data cells.
    #[wasm_bindgen(js_name = orthometricHeightOrGapRad)]
    pub fn orthometric_height_or_gap_rad(
        &self,
        ellipsoidal_height_m: f64,
        lat_rad: f64,
        lon_rad: f64,
        #[wasm_bindgen(unchecked_param_type = "GeoidReferenceFrameInput")]
        coordinate_frame: JsValue,
        #[wasm_bindgen(unchecked_param_type = "GeoidInterpolation")] method: f64,
    ) -> Result<Option<f64>, JsValue> {
        let frame = parse_reference_frame_js(&coordinate_frame)?;
        let method = parse_interpolation_enum(method)?;
        self.inner
            .orthometric_height_or_gap_rad(ellipsoidal_height_m, lat_rad, lon_rad, &frame, method)
            .map_err(geoid_lookup_error)
    }

    /// Frame-checked orthometric height `H = h - N` (metres) in degrees,
    /// returning `undefined` on no-data cells.
    #[wasm_bindgen(js_name = orthometricHeightOrGapDeg)]
    pub fn orthometric_height_or_gap_deg(
        &self,
        ellipsoidal_height_m: f64,
        lat_deg: f64,
        lon_deg: f64,
        #[wasm_bindgen(unchecked_param_type = "GeoidReferenceFrameInput")]
        coordinate_frame: JsValue,
        #[wasm_bindgen(unchecked_param_type = "GeoidInterpolation")] method: f64,
    ) -> Result<Option<f64>, JsValue> {
        let frame = parse_reference_frame_js(&coordinate_frame)?;
        let method = parse_interpolation_enum(method)?;
        self.inner
            .orthometric_height_or_gap_deg(ellipsoidal_height_m, lat_deg, lon_deg, &frame, method)
            .map_err(geoid_lookup_error)
    }

    /// Frame-checked ellipsoidal height `h = H + N` (metres) in radians,
    /// returning `undefined` on no-data cells.
    #[wasm_bindgen(js_name = ellipsoidalHeightOrGapRad)]
    pub fn ellipsoidal_height_or_gap_rad(
        &self,
        orthometric_height_m: f64,
        lat_rad: f64,
        lon_rad: f64,
        #[wasm_bindgen(unchecked_param_type = "GeoidReferenceFrameInput")]
        coordinate_frame: JsValue,
        #[wasm_bindgen(unchecked_param_type = "GeoidInterpolation")] method: f64,
    ) -> Result<Option<f64>, JsValue> {
        let frame = parse_reference_frame_js(&coordinate_frame)?;
        let method = parse_interpolation_enum(method)?;
        self.inner
            .ellipsoidal_height_or_gap_rad(orthometric_height_m, lat_rad, lon_rad, &frame, method)
            .map_err(geoid_lookup_error)
    }

    /// Frame-checked ellipsoidal height `h = H + N` (metres) in degrees,
    /// returning `undefined` on no-data cells.
    #[wasm_bindgen(js_name = ellipsoidalHeightOrGapDeg)]
    pub fn ellipsoidal_height_or_gap_deg(
        &self,
        orthometric_height_m: f64,
        lat_deg: f64,
        lon_deg: f64,
        #[wasm_bindgen(unchecked_param_type = "GeoidReferenceFrameInput")]
        coordinate_frame: JsValue,
        #[wasm_bindgen(unchecked_param_type = "GeoidInterpolation")] method: f64,
    ) -> Result<Option<f64>, JsValue> {
        let frame = parse_reference_frame_js(&coordinate_frame)?;
        let method = parse_interpolation_enum(method)?;
        self.inner
            .ellipsoidal_height_or_gap_deg(orthometric_height_m, lat_deg, lon_deg, &frame, method)
            .map_err(geoid_lookup_error)
    }
}

#[wasm_bindgen(typescript_custom_section)]
const TS_GEOID_V47: &str = r#"
export type GeoidReferenceFrameKind =
  | "unspecified"
  | "wgs84"
  | "itrf2008"
  | "itrf2014"
  | "itrf2020"
  | "nad83_2011"
  | "nad83Pa11"
  | "nad83Ma11"
  | "nad83Csrs"
  | "etrs89"
  | "etrf2020"
  | "gda2020";

export type GeoidReferenceFrame =
  | { kind: GeoidReferenceFrameKind }
  | { kind: "named"; name: string };

export type GeoidReferenceFrameInput = GeoidReferenceFrameKind | GeoidReferenceFrame;

export type GeoidVerticalDatumKind =
  | "unspecified"
  | "egm96"
  | "egm2008"
  | "navd88"
  | "prvd02"
  | "vivd09"
  | "asvd02"
  | "guvd04"
  | "nmvd03"
  | "cgvd2013"
  | "cgvd28";

export type GeoidVerticalDatum =
  | { kind: GeoidVerticalDatumKind }
  | { kind: "named"; name: string };

export type GeoidVerticalDatumInput = GeoidVerticalDatumKind | GeoidVerticalDatum;

export interface GeoidReferenceData {
  referenceFrame: GeoidReferenceFrame;
  verticalDatum: GeoidVerticalDatum;
  modelName: string | null;
  modelYear: string | null;
  referenceEllipsoid: string | null;
  tideSystem: string | null;
  epsgCode: string | null;
  prescribedInterpolation: GeoidInterpolation | null;
}

export interface GeoidReferenceInput {
  referenceFrame?: GeoidReferenceFrameInput | null;
  verticalDatum?: GeoidVerticalDatumInput | null;
  modelName?: string | null;
  modelYear?: string | null;
  referenceEllipsoid?: string | null;
  tideSystem?: string | null;
  epsgCode?: string | null;
  prescribedInterpolation?: GeoidInterpolation | "bilinear" | "bilinearProjFused" | "ngsBiquadratic" | "ngsIntgSpline" | null;
}

export interface GeoidGridSpec {
  latMinDeg: number;
  lonMinDeg: number;
  dlatDeg: number;
  dlonDeg: number;
  nLat: number;
  nLon: number;
  registration?: GridRegistration | "nodeCentered" | "cellCentered" | null;
  rowOrder?: GridRowOrder | "southToNorth" | "northToSouth" | null;
  unit?: GeoidLengthUnit | "meters" | "millimeters" | "centimeters" | "feet" | "usSurveyFeet" | null;
  reference?: GeoidReference | GeoidReferenceInput | null;
}

export type GeoidErrorDetail =
  | { kind: "invalidDimensions"; expected: number; found: number }
  | { kind: "invalidSpacing"; field: string }
  | { kind: "nonFiniteValue"; index: number }
  | { kind: "parse"; reason: string };

export type GeoidLookupErrorDetail =
  | { kind: "nonFiniteCoordinate"; field: string }
  | { kind: "coordinateOutsideGrid"; field: string }
  | { kind: "noData" }
  | { kind: "insufficientGridSize"; minRows: number; minCols: number; rows: number; cols: number }
  | { kind: "referenceFrameMismatch"; gridFrame: GeoidReferenceFrame; coordinateFrame: GeoidReferenceFrame }
  | { kind: "unspecifiedGridFrame"; coordinateFrame: GeoidReferenceFrame }
  | { kind: "unknown"; message: string };
"#;
