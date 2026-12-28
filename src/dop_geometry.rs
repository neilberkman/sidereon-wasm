//! The accuracy of a geometry without a solve, and the rotation of the Earth during the
//! flight of a signal.

use serde::Serialize;
use sidereon_core::constants::{C_M_S, OMEGA_E_DOT_RAD_S};
use sidereon_core::dop::{
    ecef_to_enu_rotation as core_enu_rotation,
    geometry_cofactor_from_design_rows as core_cofactor_from_rows,
};
use sidereon_core::geometry::{
    error_ellipse_from_geometry as core_error_ellipse_from_geometry,
    geometry_cofactor_with_convention as core_cofactor, line_of_sight_from_az_el_deg as core_los,
    position_covariance_from_geometry_m2 as core_position_covariance,
    rotate_covariance_ecef_to_enu_m2 as core_rotate_covariance,
    sagnac_range_first_order_m_with_rate as core_sagnac_range,
    sagnac_rotate_ecef_m_with_rate as core_sagnac_rotate, LineOfSight,
};
use wasm_bindgen::prelude::*;

use crate::dop::{dop_err, parse_convention, weights_or_unit, Wgs84Geodetic};
use crate::error::{range_error, require_finite, to_plain_js, type_error};
use crate::marshal::{mat3_flat, mat3_from_flat, rows3, vec3_finite};

#[wasm_bindgen(typescript_custom_section)]
const TYPES: &str = r#"
/** The cofactor matrix of a geometry with one receiver clock. */
export interface GeometryCofactor {
  /** For x, y, z in the earth-fixed frame and the clock. */
  state: number[][];
  positionEcef: number[][];
  /** For east, north and up. */
  positionEnu: number[][];
}

/** The cofactor matrix of stated design rows. */
export interface DesignGeometryCofactor {
  /** In the order of the columns of the rows. */
  state: number[][];
  /** The position block, zero for an axis without a column. */
  position: number[][];
  /** The position block after the stated rotation. */
  positionRotated: number[][];
}

/** The covariance of a position in square metres. */
export interface GeometryPositionCovariance {
  ecefM2: number[][];
  /** For east, north and up. */
  enuM2: number[][];
}

/** A horizontal confidence ellipse. */
export interface HorizontalErrorEllipse {
  confidence: number;
  /** `-2 ln(1 - confidence)`. */
  chiSquareScale: number;
  semiMajorM: number;
  semiMinorM: number;
  /** Direction of the semi-major axis from east toward north, radians. */
  azimuthRad: number;
}
"#;

fn lines_of_sight(values: &[f64]) -> Result<Vec<LineOfSight>, JsValue> {
    let rows = rows3("lineOfSight", values, true)?;
    if rows.is_empty() {
        return Err(type_error("lineOfSight must not be empty"));
    }
    Ok(rows
        .iter()
        .map(|row| LineOfSight::new(row[0], row[1], row[2]))
        .collect())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GeometryCofactorJs {
    state: [[f64; 4]; 4],
    position_ecef: [[f64; 3]; 3],
    position_enu: [[f64; 3]; 3],
}

/// The cofactor matrix that `gnssDop` takes its values from.
///
/// `lineOfSight` is a flat row-major `(n, 3)` `Float64Array` of earth-fixed unit vectors.
/// `weights` are one when left out. `convention` is that of `positionEnu`:
/// `"geodeticNormal"`, the default, or `"geocentricRadial"`.
#[wasm_bindgen(js_name = geometryCofactor, unchecked_return_type = "GeometryCofactor")]
pub fn geometry_cofactor(
    line_of_sight: &[f64],
    receiver: &Wgs84Geodetic,
    #[wasm_bindgen(unchecked_optional_param_type = "Float64Array | null")] weights: Option<
        Vec<f64>,
    >,
    #[wasm_bindgen(
        unchecked_optional_param_type = "\"geodeticNormal\" | \"geocentricRadial\" | null"
    )]
    convention: Option<String>,
) -> Result<JsValue, JsValue> {
    let los = lines_of_sight(line_of_sight)?;
    let weights = weights_or_unit(weights, los.len())?;
    let convention = parse_convention(convention.as_deref().unwrap_or("geodeticNormal"))?;
    let cofactor =
        core_cofactor(&los, &weights, receiver.to_core()?, convention).map_err(dop_err)?;
    to_plain_js(
        &GeometryCofactorJs {
            state: cofactor.state,
            position_ecef: cofactor.position_ecef,
            position_enu: cofactor.position_enu,
        },
        "GeometryCofactor",
    )
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DesignGeometryCofactorJs {
    state: Vec<Vec<f64>>,
    position: [[f64; 3]; 3],
    position_rotated: [[f64; 3]; 3],
}

/// The cofactor matrix of the rows of a design matrix.
///
/// The first `positionDimension` columns, one to three, are for the position and the
/// others for clocks and further states. `positionRotation`, flat row-major with nine
/// values, gives `positionRotated`: the identity for rows in a local frame, or
/// `ecefToEnuRotation` for earth-fixed rows. `weights` are one when left out.
#[wasm_bindgen(
    js_name = geometryCofactorFromDesignRows,
    unchecked_return_type = "DesignGeometryCofactor"
)]
pub fn geometry_cofactor_from_design_rows(
    #[wasm_bindgen(unchecked_param_type = "readonly NumberArray[]")] rows: JsValue,
    position_dimension: f64,
    position_rotation: &[f64],
    weights: Option<Vec<f64>>,
) -> Result<JsValue, JsValue> {
    let rows: Vec<Vec<f64>> =
        crate::decode::from_value(rows).map_err(|e| type_error(&format!("invalid rows: {e}")))?;
    let position_dimension = crate::error::index_arg(position_dimension, "positionDimension")?;
    let weights = weights_or_unit(weights, rows.len())?;
    let rotation = mat3_from_flat("positionRotation", position_rotation)?;
    let cofactor =
        core_cofactor_from_rows(&rows, &weights, position_dimension, rotation).map_err(dop_err)?;
    to_plain_js(
        &DesignGeometryCofactorJs {
            state: cofactor.state,
            position: cofactor.position,
            position_rotated: cofactor.position_rotated,
        },
        "DesignGeometryCofactor",
    )
}

#[derive(Serialize)]
struct PositionCovarianceJs {
    #[serde(rename = "ecefM2")]
    ecef_m2: [[f64; 3]; 3],
    #[serde(rename = "enuM2")]
    enu_m2: [[f64; 3]; 3],
}

/// The covariance of a position from a geometry, without a solve.
///
/// `rangeVarianceScaleM2` is the variance of the ranges for a weight of one:
/// `sigma ** 2` without `weights`, 1 for weights that are inverse variances.
#[wasm_bindgen(
    js_name = positionCovarianceFromGeometry,
    unchecked_return_type = "GeometryPositionCovariance"
)]
pub fn position_covariance_from_geometry(
    line_of_sight: &[f64],
    receiver: &Wgs84Geodetic,
    range_variance_scale_m2: f64,
    weights: Option<Vec<f64>>,
) -> Result<JsValue, JsValue> {
    let los = lines_of_sight(line_of_sight)?;
    let weights = weights_or_unit(weights, los.len())?;
    let covariance =
        core_position_covariance(&los, &weights, receiver.to_core()?, range_variance_scale_m2)
            .map_err(dop_err)?;
    to_plain_js(
        &PositionCovarianceJs {
            ecef_m2: covariance.ecef_m2,
            enu_m2: covariance.enu_m2,
        },
        "GeometryPositionCovariance",
    )
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct HorizontalErrorEllipseJs {
    confidence: f64,
    chi_square_scale: f64,
    semi_major_m: f64,
    semi_minor_m: f64,
    azimuth_rad: f64,
}

/// The horizontal confidence ellipse of a geometry, without a solve.
///
/// `rangeVarianceScaleM2` and `weights` are those of `positionCovarianceFromGeometry`,
/// `confidence` is between 0 and 1.
#[wasm_bindgen(
    js_name = errorEllipseFromGeometry,
    unchecked_return_type = "HorizontalErrorEllipse"
)]
pub fn error_ellipse_from_geometry(
    line_of_sight: &[f64],
    receiver: &Wgs84Geodetic,
    range_variance_scale_m2: f64,
    confidence: f64,
    weights: Option<Vec<f64>>,
) -> Result<JsValue, JsValue> {
    let los = lines_of_sight(line_of_sight)?;
    let weights = weights_or_unit(weights, los.len())?;
    let ellipse = core_error_ellipse_from_geometry(
        &los,
        &weights,
        receiver.to_core()?,
        range_variance_scale_m2,
        confidence,
    )
    .map_err(dop_err)?;
    to_plain_js(
        &HorizontalErrorEllipseJs {
            confidence: ellipse.confidence,
            chi_square_scale: ellipse.chi_square_scale,
            semi_major_m: ellipse.semi_major_m,
            semi_minor_m: ellipse.semi_minor_m,
            azimuth_rad: ellipse.azimuth_rad,
        },
        "HorizontalErrorEllipse",
    )
}

/// The earth-fixed unit vector toward an azimuth and an elevation in degrees, as a
/// `Float64Array` of length 3.
#[wasm_bindgen(js_name = lineOfSightFromAzElDeg)]
pub fn line_of_sight_from_az_el_deg(
    azimuth_deg: f64,
    elevation_deg: f64,
    receiver: &Wgs84Geodetic,
) -> Result<Vec<f64>, JsValue> {
    require_finite(azimuth_deg, "azimuthDeg")?;
    require_finite(elevation_deg, "elevationDeg")?;
    let los = core_los(azimuth_deg, elevation_deg, receiver.to_core()?).map_err(dop_err)?;
    Ok(vec![los.e_x, los.e_y, los.e_z])
}

/// The rotation from the earth-fixed frame to east, north and up, flat row-major with
/// nine values. Its rows are these unit vectors.
#[wasm_bindgen(js_name = ecefToEnuRotation)]
pub fn ecef_to_enu_rotation(lat_rad: f64, lon_rad: f64) -> Result<Vec<f64>, JsValue> {
    let receiver = Wgs84Geodetic::new(lat_rad, lon_rad, None)?;
    Ok(mat3_flat(&core_enu_rotation(
        receiver.lat_rad(),
        receiver.lon_rad(),
    )))
}

/// Rotate an earth-fixed covariance to east, north and up. Both are flat row-major with
/// nine values in square metres.
#[wasm_bindgen(js_name = rotateCovarianceEcefToEnuM2)]
pub fn rotate_covariance_ecef_to_enu_m2(
    covariance_ecef_m2: &[f64],
    receiver: &Wgs84Geodetic,
) -> Result<Vec<f64>, JsValue> {
    let covariance = mat3_from_flat("covarianceEcefM2", covariance_ecef_m2)?;
    core_rotate_covariance(covariance, receiver.to_core()?)
        .map(|rotated| mat3_flat(&rotated))
        .map_err(dop_err)
}

fn earth_rate(stated: Option<f64>) -> Result<f64, JsValue> {
    require_finite(stated.unwrap_or(OMEGA_E_DOT_RAD_S), "earthRateRadS")
}

/// Turn an earth-fixed position at the emission of a signal into the earth-fixed frame of
/// its reception, `signalFlightTimeS` later.
///
/// `earthRateRadS` is the rotation rate, that of WGS84 when left out.
#[wasm_bindgen(js_name = sagnacRotateEcefM)]
pub fn sagnac_rotate_ecef_m(
    position_ecef_m: &[f64],
    signal_flight_time_s: f64,
    earth_rate_rad_s: Option<f64>,
) -> Result<Vec<f64>, JsValue> {
    let position = vec3_finite("positionEcefM", position_ecef_m)?;
    if !signal_flight_time_s.is_finite() {
        return Err(range_error("signalFlightTimeS must be finite"));
    }
    Ok(core_sagnac_rotate(
        position,
        signal_flight_time_s,
        earth_rate(earth_rate_rad_s)?,
    )
    .to_vec())
}

/// The range between a satellite at the emission and a receiver at the reception, with the
/// rotation of the Earth to first order, in metres. This is the range of the position
/// solves. `earthRateRadS` is the rotation rate, that of WGS84 when left out.
#[wasm_bindgen(js_name = sagnacRangeFirstOrderM)]
pub fn sagnac_range_first_order_m(
    satellite_ecef_m: &[f64],
    receiver_ecef_m: &[f64],
    earth_rate_rad_s: Option<f64>,
) -> Result<f64, JsValue> {
    Ok(core_sagnac_range(
        vec3_finite("satelliteEcefM", satellite_ecef_m)?,
        vec3_finite("receiverEcefM", receiver_ecef_m)?,
        earth_rate(earth_rate_rad_s)?,
        C_M_S,
    ))
}
