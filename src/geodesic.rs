//! Geodesic direct, inverse, ellipsoid, polygon-area, and polyline bindings.
//!
//! All numerical work is delegated to `sidereon_core::geodesic`, which follows
//! GeographicLib 2.2's order-6 series for Karney's geodesic algorithms on any
//! ellipsoid of revolution.

use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

use sidereon_core::geodesic::{
    geodesic_direct as core_geodesic_direct,
    geodesic_direct_detailed as core_geodesic_direct_detailed,
    geodesic_inverse as core_geodesic_inverse,
    geodesic_inverse_detailed as core_geodesic_inverse_detailed,
    geodesic_polygon_area_perimeter as core_geodesic_polygon_area_perimeter,
    geodesic_polygon_area_perimeter_with as core_geodesic_polygon_area_perimeter_with,
    geodesic_polygon_with_holes_area_perimeter as core_geodesic_polygon_with_holes_area_perimeter,
    geodesic_polygon_with_holes_area_perimeter_with as core_geodesic_polygon_with_holes_area_perimeter_with,
    geodesic_polyline_length as core_geodesic_polyline_length,
    GeodesicDirectResult as CoreGeodesicDirectResult, GeodesicEllipsoid as CoreGeodesicEllipsoid,
    GeodesicError as CoreGeodesicError, GeodesicInverseResult as CoreGeodesicInverseResult,
    GeodesicPolygon as CoreGeodesicPolygon, GeodesicPolygonOptions as CoreGeodesicPolygonOptions,
    GeodesicPolygonResult as CoreGeodesicPolygonResult,
    GeodesicPolygonWithHolesResult as CoreGeodesicPolygonWithHolesResult,
};

use crate::error::{engine_error, range_error, reject_unknown_keys, type_error};

fn to_js<T: Serialize>(value: &T) -> Result<JsValue, JsValue> {
    value
        .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
        .map_err(|e| engine_error(format!("failed to serialize result: {e}")))
}

fn geodesic_error(error: CoreGeodesicError) -> JsValue {
    match error {
        CoreGeodesicError::InvalidInput { .. } => range_error(&error.to_string()),
    }
}

fn vertices_from_flat(name: &str, values: &[f64]) -> Result<Vec<(f64, f64)>, JsValue> {
    if !values.len().is_multiple_of(2) {
        return Err(type_error(&format!(
            "{name} length ({}) must be a multiple of 2 (flat [latDeg, lonDeg, ...] pairs)",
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

fn parse_flat_ring_js(value: &JsValue, name: &str) -> Result<Vec<(f64, f64)>, JsValue> {
    if let Some(typed) = value.dyn_ref::<js_sys::Float64Array>() {
        return vertices_from_flat(name, &typed.to_vec());
    }
    if js_sys::Array::is_array(value) {
        let arr = value.unchecked_ref::<js_sys::Array>();
        let len = arr.length() as usize;
        let mut flat = Vec::with_capacity(len);
        for i in 0..arr.length() {
            let elem = arr.get(i);
            let num = elem
                .as_f64()
                .ok_or_else(|| type_error(&format!("{name}[{i}] must be a number")))?;
            flat.push(num);
        }
        return vertices_from_flat(name, &flat);
    }
    Err(type_error(&format!(
        "{name} must be a Float64Array or number[] of flat [latDeg, lonDeg, ...] pairs"
    )))
}

fn parse_holes_js(holes: JsValue) -> Result<Vec<Vec<(f64, f64)>>, JsValue> {
    if !js_sys::Array::is_array(&holes) {
        return Err(type_error(
            "holesDeg must be an array of flat [latDeg, lonDeg, ...] rings",
        ));
    }
    let arr = holes.unchecked_into::<js_sys::Array>();
    let mut out = Vec::with_capacity(arr.length() as usize);
    for i in 0..arr.length() {
        let ring = arr.get(i);
        out.push(parse_flat_ring_js(&ring, &format!("holesDeg[{i}]"))?);
    }
    Ok(out)
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct GeodesicPolygonOptionsInput {
    reverse: Option<bool>,
    signed: Option<bool>,
}

const POLYGON_OPTION_KEYS: &[&str] = &["reverse", "signed"];

fn parse_polygon_options(value: JsValue) -> Result<CoreGeodesicPolygonOptions, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(CoreGeodesicPolygonOptions::default());
    }
    if !value.is_object() {
        return Err(type_error(
            "options must be a GeodesicPolygonOptions object",
        ));
    }
    reject_unknown_keys(&value, "GeodesicPolygonOptions", POLYGON_OPTION_KEYS)?;
    let input: GeodesicPolygonOptionsInput = crate::decode::part_from_value(value)
        .map_err(|e| type_error(&format!("invalid GeodesicPolygonOptions: {e}")))?;
    let mut opts = CoreGeodesicPolygonOptions::default();
    if let Some(reverse) = input.reverse {
        opts = opts.with_reverse(reverse);
    }
    if let Some(signed) = input.signed {
        opts = opts.with_signed(signed);
    }
    Ok(opts)
}

/// WGS84 geodesic input failure class exposed as a stable enum symbol.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum GeodesicError {
    /// A latitude, longitude, azimuth, or distance was outside the accepted
    /// numeric domain.
    InvalidInput,
}

/// Stable string label for a [`GeodesicError`] enum value.
#[wasm_bindgen(js_name = geodesicErrorLabel)]
pub fn geodesic_error_label(error: GeodesicError) -> String {
    match error {
        GeodesicError::InvalidInput => "InvalidInput",
    }
    .to_string()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GeodesicInverseJs {
    distance_m: f64,
    initial_azimuth_deg: f64,
    final_azimuth_deg: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GeodesicDirectJs {
    lat2_deg: f64,
    lon2_deg: f64,
    final_azimuth_deg: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GeodesicPolygonResultJs {
    vertices: usize,
    perimeter_m: f64,
    area_m2: Option<f64>,
}

impl From<CoreGeodesicPolygonResult> for GeodesicPolygonResultJs {
    fn from(r: CoreGeodesicPolygonResult) -> Self {
        Self {
            vertices: r.vertices,
            perimeter_m: r.perimeter_m,
            area_m2: r.area_m2,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GeodesicPolygonWithHolesResultJs {
    exterior_area_m2: f64,
    holes_area_m2: f64,
    area_m2: f64,
    perimeter_m: f64,
    hole_count: usize,
}

impl From<CoreGeodesicPolygonWithHolesResult> for GeodesicPolygonWithHolesResultJs {
    fn from(r: CoreGeodesicPolygonWithHolesResult) -> Self {
        Self {
            exterior_area_m2: r.exterior_area_m2,
            holes_area_m2: r.holes_area_m2,
            area_m2: r.area_m2,
            perimeter_m: r.perimeter_m,
            hole_count: r.hole_count,
        }
    }
}

fn direct_detailed_to_js(r: CoreGeodesicDirectResult) -> Result<JsValue, JsValue> {
    to_js(&serde_json::json!({
        "lat2Deg": r.lat2_deg, "lon2Deg": r.lon2_deg, "azi2Deg": r.azi2_deg,
        "s12M": r.s12_m, "a12Deg": r.a12_deg, "m12M": r.m12_m,
        "scale12": r.scale12, "scale21": r.scale21,
    }))
}

fn inverse_detailed_to_js(r: CoreGeodesicInverseResult) -> Result<JsValue, JsValue> {
    to_js(&serde_json::json!({
        "s12M": r.s12_m, "azi1Deg": r.azi1_deg, "azi2Deg": r.azi2_deg,
        "a12Deg": r.a12_deg, "m12M": r.m12_m, "scale12": r.scale12, "scale21": r.scale21,
    }))
}

/// Solve the WGS84 inverse geodesic problem.
#[wasm_bindgen(js_name = geodesicInverse, unchecked_return_type = "{ distanceM: number; initialAzimuthDeg: number; finalAzimuthDeg: number }")]
pub fn geodesic_inverse(
    lat1_deg: f64,
    lon1_deg: f64,
    lat2_deg: f64,
    lon2_deg: f64,
) -> Result<JsValue, JsValue> {
    let (distance_m, initial_azimuth_deg, final_azimuth_deg) =
        core_geodesic_inverse(lat1_deg, lon1_deg, lat2_deg, lon2_deg).map_err(geodesic_error)?;
    to_js(&GeodesicInverseJs {
        distance_m,
        initial_azimuth_deg,
        final_azimuth_deg,
    })
}

/// Solve the WGS84 direct geodesic problem.
#[wasm_bindgen(js_name = geodesicDirect, unchecked_return_type = "{ lat2Deg: number; lon2Deg: number; finalAzimuthDeg: number }")]
pub fn geodesic_direct(
    lat1_deg: f64,
    lon1_deg: f64,
    initial_azimuth_deg: f64,
    distance_m: f64,
) -> Result<JsValue, JsValue> {
    let (lat2_deg, lon2_deg, final_azimuth_deg) =
        core_geodesic_direct(lat1_deg, lon1_deg, initial_azimuth_deg, distance_m)
            .map_err(geodesic_error)?;
    to_js(&GeodesicDirectJs {
        lat2_deg,
        lon2_deg,
        final_azimuth_deg,
    })
}

#[wasm_bindgen(typescript_custom_section)]
const GEODESIC_TYPES: &str = r#"
export interface GeodesicInverseResult {
    s12M: number;
    azi1Deg: number;
    azi2Deg: number;
    a12Deg: number;
    m12M: number;
    scale12: number;
    scale21: number;
}
export interface GeodesicDirectResult extends Omit<GeodesicInverseResult, "azi1Deg"> {
    lat2Deg: number;
    lon2Deg: number;
}
export interface GeodesicPolygonOptions {
    reverse?: boolean | null;
    signed?: boolean | null;
}
export interface GeodesicPolygonResult {
    vertices: number;
    perimeterM: number;
    areaM2: number | null;
}
export interface GeodesicPolygonWithHolesResult {
    exteriorAreaM2: number;
    holesAreaM2: number;
    areaM2: number;
    perimeterM: number;
    holeCount: number;
}
export type GeodesicRingInput = Float64Array | number[];
"#;

/// WGS84 shortest path with auxiliary arc, reduced length and both scales.
#[wasm_bindgen(js_name = geodesicInverseDetailed, unchecked_return_type = "GeodesicInverseResult")]
pub fn geodesic_inverse_detailed(
    lat1_deg: f64,
    lon1_deg: f64,
    lat2_deg: f64,
    lon2_deg: f64,
) -> Result<JsValue, JsValue> {
    let r = core_geodesic_inverse_detailed(lat1_deg, lon1_deg, lat2_deg, lon2_deg)
        .map_err(geodesic_error)?;
    inverse_detailed_to_js(r)
}

/// WGS84 endpoint with signed distance, auxiliary arc, reduced length and both scales.
#[wasm_bindgen(js_name = geodesicDirectDetailed, unchecked_return_type = "GeodesicDirectResult")]
pub fn geodesic_direct_detailed(
    lat1_deg: f64,
    lon1_deg: f64,
    azi1_deg: f64,
    distance_m: f64,
) -> Result<JsValue, JsValue> {
    let r = core_geodesic_direct_detailed(lat1_deg, lon1_deg, azi1_deg, distance_m)
        .map_err(geodesic_error)?;
    direct_detailed_to_js(r)
}

/// An ellipsoid of revolution configured for Karney's geodesic algorithms.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq)]
pub struct GeodesicEllipsoid {
    inner: CoreGeodesicEllipsoid,
}

#[wasm_bindgen]
impl GeodesicEllipsoid {
    /// Construct an ellipsoid from equatorial radius (metres) and flattening.
    #[wasm_bindgen(constructor)]
    pub fn new(equatorial_radius_m: f64, flattening: f64) -> Result<GeodesicEllipsoid, JsValue> {
        let inner =
            CoreGeodesicEllipsoid::new(equatorial_radius_m, flattening).map_err(geodesic_error)?;
        Ok(Self { inner })
    }

    /// Return the WGS84 reference ellipsoid.
    pub fn wgs84() -> GeodesicEllipsoid {
        Self {
            inner: CoreGeodesicEllipsoid::wgs84(),
        }
    }

    /// Return the GRS80 reference ellipsoid.
    pub fn grs80() -> GeodesicEllipsoid {
        Self {
            inner: CoreGeodesicEllipsoid::grs80(),
        }
    }

    /// Construct a sphere (`flattening = 0`) with the given radius in metres.
    pub fn sphere(radius_m: f64) -> Result<GeodesicEllipsoid, JsValue> {
        let inner = CoreGeodesicEllipsoid::sphere(radius_m).map_err(geodesic_error)?;
        Ok(Self { inner })
    }

    /// Equatorial radius `a` in metres.
    #[wasm_bindgen(getter, js_name = equatorialRadiusM)]
    pub fn equatorial_radius_m(&self) -> f64 {
        self.inner.equatorial_radius_m()
    }

    /// Flattening `f = (a - b) / a`.
    #[wasm_bindgen(getter)]
    pub fn flattening(&self) -> f64 {
        self.inner.flattening()
    }

    /// Polar semi-axis `b = a * (1 - f)` in metres.
    #[wasm_bindgen(getter, js_name = polarRadiusM)]
    pub fn polar_radius_m(&self) -> f64 {
        self.inner.polar_radius_m()
    }

    /// Total surface area of the ellipsoid in square metres.
    #[wasm_bindgen(getter, js_name = totalAreaM2)]
    pub fn total_area_m2(&self) -> f64 {
        self.inner.total_area_m2()
    }

    /// Compare two ellipsoids for exact equality.
    pub fn equals(&self, other: &GeodesicEllipsoid) -> bool {
        self.inner == other.inner
    }

    /// Solve the direct geodesic problem on this ellipsoid.
    #[wasm_bindgen(unchecked_return_type = "GeodesicDirectResult")]
    pub fn direct(
        &self,
        lat1_deg: f64,
        lon1_deg: f64,
        azi1_deg: f64,
        s12_m: f64,
    ) -> Result<JsValue, JsValue> {
        let r = self
            .inner
            .direct(lat1_deg, lon1_deg, azi1_deg, s12_m)
            .map_err(geodesic_error)?;
        direct_detailed_to_js(r)
    }

    /// Solve the inverse geodesic problem on this ellipsoid.
    #[wasm_bindgen(unchecked_return_type = "GeodesicInverseResult")]
    pub fn inverse(
        &self,
        lat1_deg: f64,
        lon1_deg: f64,
        lat2_deg: f64,
        lon2_deg: f64,
    ) -> Result<JsValue, JsValue> {
        let r = self
            .inner
            .inverse(lat1_deg, lon1_deg, lat2_deg, lon2_deg)
            .map_err(geodesic_error)?;
        inverse_detailed_to_js(r)
    }

    /// Create an empty incremental closed-polygon accumulator on this ellipsoid.
    pub fn polygon(&self) -> GeodesicPolygon {
        GeodesicPolygon {
            inner: self.inner.polygon(),
        }
    }

    /// Create an empty incremental open-polyline accumulator on this ellipsoid.
    pub fn polyline(&self) -> GeodesicPolygon {
        GeodesicPolygon {
            inner: self.inner.polyline(),
        }
    }

    /// Signed area and perimeter of a closed geodesic polygon from flat
    /// `[latDeg, lonDeg, ...]` vertices.
    #[wasm_bindgen(
        js_name = polygonAreaPerimeter,
        unchecked_return_type = "GeodesicPolygonResult"
    )]
    pub fn polygon_area_perimeter(&self, vertices_deg: &[f64]) -> Result<JsValue, JsValue> {
        let verts = vertices_from_flat("verticesDeg", vertices_deg)?;
        let res = self
            .inner
            .polygon_area_perimeter(&verts)
            .map_err(geodesic_error)?;
        to_js(&GeodesicPolygonResultJs::from(res))
    }

    /// Area and perimeter of a closed geodesic polygon with explicit reduction
    /// options.
    #[wasm_bindgen(
        js_name = polygonAreaPerimeterWith,
        unchecked_return_type = "GeodesicPolygonResult"
    )]
    pub fn polygon_area_perimeter_with(
        &self,
        vertices_deg: &[f64],
        #[wasm_bindgen(unchecked_optional_param_type = "GeodesicPolygonOptions | null")]
        options: JsValue,
    ) -> Result<JsValue, JsValue> {
        let verts = vertices_from_flat("verticesDeg", vertices_deg)?;
        let opts = parse_polygon_options(options)?;
        let res = self
            .inner
            .polygon_area_perimeter_with(&verts, opts)
            .map_err(geodesic_error)?;
        to_js(&GeodesicPolygonResultJs::from(res))
    }

    /// Length of an open geodesic polyline from flat `[latDeg, lonDeg, ...]`
    /// vertices.
    #[wasm_bindgen(
        js_name = polylineLength,
        unchecked_return_type = "GeodesicPolygonResult"
    )]
    pub fn polyline_length(&self, vertices_deg: &[f64]) -> Result<JsValue, JsValue> {
        let verts = vertices_from_flat("verticesDeg", vertices_deg)?;
        let res = self.inner.polyline_length(&verts).map_err(geodesic_error)?;
        to_js(&GeodesicPolygonResultJs::from(res))
    }

    /// Net area and combined perimeter of a closed polygon with zero or more
    /// hole rings.
    #[wasm_bindgen(
        js_name = polygonWithHolesAreaPerimeter,
        unchecked_return_type = "GeodesicPolygonWithHolesResult"
    )]
    pub fn polygon_with_holes_area_perimeter(
        &self,
        exterior_deg: &[f64],
        #[wasm_bindgen(unchecked_param_type = "GeodesicRingInput[]")] holes_deg: JsValue,
    ) -> Result<JsValue, JsValue> {
        let exterior = vertices_from_flat("exteriorDeg", exterior_deg)?;
        let holes = parse_holes_js(holes_deg)?;
        let hole_slices: Vec<&[(f64, f64)]> = holes.iter().map(Vec::as_slice).collect();
        let res = self
            .inner
            .polygon_with_holes_area_perimeter(&exterior, &hole_slices)
            .map_err(geodesic_error)?;
        to_js(&GeodesicPolygonWithHolesResultJs::from(res))
    }

    /// Net area and combined perimeter of a closed polygon with hole rings and
    /// explicit exterior reduction options.
    #[wasm_bindgen(
        js_name = polygonWithHolesAreaPerimeterWith,
        unchecked_return_type = "GeodesicPolygonWithHolesResult"
    )]
    pub fn polygon_with_holes_area_perimeter_with(
        &self,
        exterior_deg: &[f64],
        #[wasm_bindgen(unchecked_param_type = "GeodesicRingInput[]")] holes_deg: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "GeodesicPolygonOptions | null")]
        options: JsValue,
    ) -> Result<JsValue, JsValue> {
        let exterior = vertices_from_flat("exteriorDeg", exterior_deg)?;
        let holes = parse_holes_js(holes_deg)?;
        let opts = parse_polygon_options(options)?;
        let hole_slices: Vec<&[(f64, f64)]> = holes.iter().map(Vec::as_slice).collect();
        let res = self
            .inner
            .polygon_with_holes_area_perimeter_with(&exterior, &hole_slices, opts)
            .map_err(geodesic_error)?;
        to_js(&GeodesicPolygonWithHolesResultJs::from(res))
    }
}

/// Incremental geodesic polygon or open-polyline accumulator matching
/// GeographicLib 2.2's `PolygonArea` bit for bit.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq)]
pub struct GeodesicPolygon {
    inner: CoreGeodesicPolygon,
}

#[wasm_bindgen]
impl GeodesicPolygon {
    /// Create an empty closed-polygon accumulator on `ellipsoid` (borrowed,
    /// non-consuming).
    #[wasm_bindgen(constructor)]
    pub fn new(ellipsoid: &GeodesicEllipsoid) -> GeodesicPolygon {
        Self {
            inner: CoreGeodesicPolygon::new(ellipsoid.inner),
        }
    }

    /// Create an empty closed-polygon accumulator on WGS84.
    pub fn wgs84() -> GeodesicPolygon {
        Self {
            inner: CoreGeodesicPolygon::wgs84(),
        }
    }

    /// Create an empty open-polyline accumulator on `ellipsoid`.
    pub fn polyline(ellipsoid: &GeodesicEllipsoid) -> GeodesicPolygon {
        Self {
            inner: CoreGeodesicPolygon::polyline(ellipsoid.inner),
        }
    }

    /// Create an empty open-polyline accumulator on WGS84.
    #[wasm_bindgen(js_name = wgs84Polyline)]
    pub fn wgs84_polyline() -> GeodesicPolygon {
        Self {
            inner: CoreGeodesicPolygon::wgs84_polyline(),
        }
    }

    /// Reset the accumulator to empty while preserving ellipsoid and mode.
    pub fn clear(&mut self) {
        self.inner.clear();
    }

    /// Number of vertices added so far.
    #[wasm_bindgen(getter)]
    pub fn count(&self) -> usize {
        self.inner.count()
    }

    /// Whether this accumulator measures an open polyline (`true`) or a closed
    /// polygon (`false`).
    #[wasm_bindgen(getter, js_name = isPolyline)]
    pub fn is_polyline(&self) -> bool {
        self.inner.is_polyline()
    }

    /// Ellipsoid used by this accumulator.
    #[wasm_bindgen(getter)]
    pub fn ellipsoid(&self) -> GeodesicEllipsoid {
        GeodesicEllipsoid {
            inner: self.inner.ellipsoid(),
        }
    }

    /// Current vertex `[latDeg, lonDeg]` (`Float64Array`), or `undefined` if
    /// empty.
    #[wasm_bindgen(getter, js_name = currentPointDeg)]
    pub fn current_point_deg(&self) -> Option<Vec<f64>> {
        self.inner
            .current_point_deg()
            .map(|(lat, lon)| vec![lat, lon])
    }

    /// Compare two accumulator states for equality.
    pub fn equals(&self, other: &GeodesicPolygon) -> bool {
        self.inner == other.inner
    }

    /// Add a vertex `(latDeg, lonDeg)` in degrees.
    #[wasm_bindgen(js_name = addPoint)]
    pub fn add_point(&mut self, lat_deg: f64, lon_deg: f64) -> Result<(), JsValue> {
        self.inner
            .add_point(lat_deg, lon_deg)
            .map_err(geodesic_error)
    }

    /// Add an edge from the current vertex along `aziDeg` for `lengthM` metres.
    #[wasm_bindgen(js_name = addEdge)]
    pub fn add_edge(&mut self, azi_deg: f64, length_m: f64) -> Result<(), JsValue> {
        self.inner
            .add_edge(azi_deg, length_m)
            .map_err(geodesic_error)
    }

    /// Compute the current perimeter and area using default options.
    #[wasm_bindgen(unchecked_return_type = "GeodesicPolygonResult")]
    pub fn compute(&self) -> Result<JsValue, JsValue> {
        let res = self.inner.compute().map_err(geodesic_error)?;
        to_js(&GeodesicPolygonResultJs::from(res))
    }

    /// Compute the current perimeter and area using explicit options.
    #[wasm_bindgen(js_name = computeWith, unchecked_return_type = "GeodesicPolygonResult")]
    pub fn compute_with(
        &self,
        #[wasm_bindgen(unchecked_optional_param_type = "GeodesicPolygonOptions | null")]
        options: JsValue,
    ) -> Result<JsValue, JsValue> {
        let opts = parse_polygon_options(options)?;
        let res = self.inner.compute_with(opts).map_err(geodesic_error)?;
        to_js(&GeodesicPolygonResultJs::from(res))
    }

    /// Preview adding `(latDeg, lonDeg)` without mutating this accumulator.
    #[wasm_bindgen(js_name = testPoint, unchecked_return_type = "GeodesicPolygonResult")]
    pub fn test_point(&self, lat_deg: f64, lon_deg: f64) -> Result<JsValue, JsValue> {
        let res = self
            .inner
            .test_point(lat_deg, lon_deg)
            .map_err(geodesic_error)?;
        to_js(&GeodesicPolygonResultJs::from(res))
    }

    /// Preview adding `(latDeg, lonDeg)` with explicit options without mutating
    /// this accumulator.
    #[wasm_bindgen(js_name = testPointWith, unchecked_return_type = "GeodesicPolygonResult")]
    pub fn test_point_with(
        &self,
        lat_deg: f64,
        lon_deg: f64,
        #[wasm_bindgen(unchecked_optional_param_type = "GeodesicPolygonOptions | null")]
        options: JsValue,
    ) -> Result<JsValue, JsValue> {
        let opts = parse_polygon_options(options)?;
        let res = self
            .inner
            .test_point_with(lat_deg, lon_deg, opts)
            .map_err(geodesic_error)?;
        to_js(&GeodesicPolygonResultJs::from(res))
    }

    /// Preview adding edge `(aziDeg, lengthM)` without mutating this
    /// accumulator.
    #[wasm_bindgen(js_name = testEdge, unchecked_return_type = "GeodesicPolygonResult")]
    pub fn test_edge(&self, azi_deg: f64, length_m: f64) -> Result<JsValue, JsValue> {
        let res = self
            .inner
            .test_edge(azi_deg, length_m)
            .map_err(geodesic_error)?;
        to_js(&GeodesicPolygonResultJs::from(res))
    }

    /// Preview adding edge `(aziDeg, lengthM)` with explicit options without
    /// mutating this accumulator.
    #[wasm_bindgen(js_name = testEdgeWith, unchecked_return_type = "GeodesicPolygonResult")]
    pub fn test_edge_with(
        &self,
        azi_deg: f64,
        length_m: f64,
        #[wasm_bindgen(unchecked_optional_param_type = "GeodesicPolygonOptions | null")]
        options: JsValue,
    ) -> Result<JsValue, JsValue> {
        let opts = parse_polygon_options(options)?;
        let res = self
            .inner
            .test_edge_with(azi_deg, length_m, opts)
            .map_err(geodesic_error)?;
        to_js(&GeodesicPolygonResultJs::from(res))
    }
}

/// Signed area and perimeter of a closed geodesic polygon on WGS84 from flat
/// `[latDeg, lonDeg, ...]` vertices.
#[wasm_bindgen(
    js_name = geodesicPolygonAreaPerimeter,
    unchecked_return_type = "GeodesicPolygonResult"
)]
pub fn geodesic_polygon_area_perimeter(vertices_deg: &[f64]) -> Result<JsValue, JsValue> {
    let verts = vertices_from_flat("verticesDeg", vertices_deg)?;
    let res = core_geodesic_polygon_area_perimeter(&verts).map_err(geodesic_error)?;
    to_js(&GeodesicPolygonResultJs::from(res))
}

/// Area and perimeter of a closed WGS84 geodesic polygon with explicit
/// reduction options.
#[wasm_bindgen(
    js_name = geodesicPolygonAreaPerimeterWith,
    unchecked_return_type = "GeodesicPolygonResult"
)]
pub fn geodesic_polygon_area_perimeter_with(
    vertices_deg: &[f64],
    #[wasm_bindgen(unchecked_optional_param_type = "GeodesicPolygonOptions | null")]
    options: JsValue,
) -> Result<JsValue, JsValue> {
    let verts = vertices_from_flat("verticesDeg", vertices_deg)?;
    let opts = parse_polygon_options(options)?;
    let res = core_geodesic_polygon_area_perimeter_with(&verts, opts).map_err(geodesic_error)?;
    to_js(&GeodesicPolygonResultJs::from(res))
}

/// Length of an open WGS84 geodesic polyline from flat `[latDeg, lonDeg, ...]`
/// vertices.
#[wasm_bindgen(
    js_name = geodesicPolylineLength,
    unchecked_return_type = "GeodesicPolygonResult"
)]
pub fn geodesic_polyline_length(vertices_deg: &[f64]) -> Result<JsValue, JsValue> {
    let verts = vertices_from_flat("verticesDeg", vertices_deg)?;
    let res = core_geodesic_polyline_length(&verts).map_err(geodesic_error)?;
    to_js(&GeodesicPolygonResultJs::from(res))
}

/// Net area and combined perimeter of a closed WGS84 geodesic polygon with
/// zero or more hole rings.
#[wasm_bindgen(
    js_name = geodesicPolygonWithHolesAreaPerimeter,
    unchecked_return_type = "GeodesicPolygonWithHolesResult"
)]
pub fn geodesic_polygon_with_holes_area_perimeter(
    exterior_deg: &[f64],
    #[wasm_bindgen(unchecked_param_type = "GeodesicRingInput[]")] holes_deg: JsValue,
) -> Result<JsValue, JsValue> {
    let exterior = vertices_from_flat("exteriorDeg", exterior_deg)?;
    let holes = parse_holes_js(holes_deg)?;
    let hole_slices: Vec<&[(f64, f64)]> = holes.iter().map(Vec::as_slice).collect();
    let res = core_geodesic_polygon_with_holes_area_perimeter(&exterior, &hole_slices)
        .map_err(geodesic_error)?;
    to_js(&GeodesicPolygonWithHolesResultJs::from(res))
}

/// Net area and combined perimeter of a closed WGS84 geodesic polygon with
/// hole rings and explicit exterior reduction options.
#[wasm_bindgen(
    js_name = geodesicPolygonWithHolesAreaPerimeterWith,
    unchecked_return_type = "GeodesicPolygonWithHolesResult"
)]
pub fn geodesic_polygon_with_holes_area_perimeter_with(
    exterior_deg: &[f64],
    #[wasm_bindgen(unchecked_param_type = "GeodesicRingInput[]")] holes_deg: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "GeodesicPolygonOptions | null")]
    options: JsValue,
) -> Result<JsValue, JsValue> {
    let exterior = vertices_from_flat("exteriorDeg", exterior_deg)?;
    let holes = parse_holes_js(holes_deg)?;
    let opts = parse_polygon_options(options)?;
    let hole_slices: Vec<&[(f64, f64)]> = holes.iter().map(Vec::as_slice).collect();
    let res = core_geodesic_polygon_with_holes_area_perimeter_with(&exterior, &hole_slices, opts)
        .map_err(geodesic_error)?;
    to_js(&GeodesicPolygonWithHolesResultJs::from(res))
}
