//! Classical orbital element conversions.
//!
//! Thin wrappers over `sidereon_core::astro::elements::{rv2coe, coe2rv}`. The
//! two-body classical element conversions live in the crate (evaluated from the
//! published equations and compared with Orekit and high-precision arithmetic);
//! this layer only reshapes the position/velocity vectors, maps the orbit-type
//! discriminant onto a stable JS string, and marshals the `ClassicalElements`
//! value object to and from an idiomatic plain object. All lengths are
//! kilometres, speeds kilometres per second, and angles radians.

use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

use sidereon_core::astro::elements::{
    coe2rv as core_coe2rv, rv2coe as core_rv2coe, ClassicalElements, OrbitType,
};

use crate::domain_error::elements_error;
use crate::error::type_error;
use crate::marshal::vec3_finite;

#[wasm_bindgen(typescript_custom_section)]
const ELEMENT_TYPES: &str = r#"
export type ClassicalOrbitType =
  | "ellipticalInclined"
  | "ellipticalEquatorial"
  | "circularInclined"
  | "circularEquatorial";

/** Classical elements. Lengths are kilometres and angles radians; an angle that the orbit type does not define is `NaN`. */
export interface ClassicalElements {
  p: number;
  a: number;
  ecc: number;
  incl: number;
  raan: number;
  argp: number;
  nu: number;
  arglat: number;
  truelon: number;
  lonper: number;
  orbitType: ClassicalOrbitType;
}

/**
 * Classical elements as an argument. An angle left out counts as `NaN`, which is
 * refused where the orbit type reads it: `"ellipticalInclined"`, the default,
 * reads `raan`, `argp` and `nu`.
 */
export interface ClassicalElementsInput {
  p: number;
  /** Not read by `coe2rv` and `coe2mee`. */
  a?: number | null;
  ecc: number;
  incl: number;
  raan?: number | null;
  argp?: number | null;
  nu?: number | null;
  arglat?: number | null;
  truelon?: number | null;
  lonper?: number | null;
  orbitType?: ClassicalOrbitType | null;
}
"#;

/// The element set crossing to JS as a plain object. Angles are radians; `a` and
/// `p` are kilometres. The auxiliary angles (`arglat`, `truelon`, `lonper`) and
/// the undefined primary angles are `NaN` per the orbit type, exactly as the
/// core value object reports them.
#[derive(Serialize, Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
struct ElementsObject {
    p: f64,
    a: f64,
    ecc: f64,
    incl: f64,
    raan: f64,
    argp: f64,
    nu: f64,
    arglat: f64,
    truelon: f64,
    lonper: f64,
    orbit_type: String,
}

/// Input element set for `coe2rv`. The auxiliary angles and `orbitType` default
/// so an ordinary (elliptical inclined) orbit can be built from the six primary
/// elements alone; round-tripping a `rv2coe` result supplies the full object.
#[derive(Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase", default)]
struct ElementsInput {
    p: f64,
    ecc: f64,
    incl: f64,
    raan: f64,
    argp: f64,
    nu: f64,
    arglat: f64,
    truelon: f64,
    lonper: f64,
    orbit_type: String,
}

impl Default for ElementsInput {
    fn default() -> Self {
        Self {
            p: f64::NAN,
            ecc: f64::NAN,
            incl: f64::NAN,
            raan: f64::NAN,
            argp: f64::NAN,
            nu: f64::NAN,
            arglat: f64::NAN,
            truelon: f64::NAN,
            lonper: f64::NAN,
            orbit_type: "ellipticalInclined".to_string(),
        }
    }
}

fn orbit_type_label(orbit_type: OrbitType) -> &'static str {
    match orbit_type {
        OrbitType::EllipticalInclined => "ellipticalInclined",
        OrbitType::EllipticalEquatorial => "ellipticalEquatorial",
        OrbitType::CircularInclined => "circularInclined",
        OrbitType::CircularEquatorial => "circularEquatorial",
    }
}

fn parse_orbit_type(value: &str) -> Result<OrbitType, JsValue> {
    match value {
        "ellipticalInclined" => Ok(OrbitType::EllipticalInclined),
        "ellipticalEquatorial" => Ok(OrbitType::EllipticalEquatorial),
        "circularInclined" => Ok(OrbitType::CircularInclined),
        "circularEquatorial" => Ok(OrbitType::CircularEquatorial),
        other => Err(type_error(&format!(
            "unknown orbitType {other:?}; expected \"ellipticalInclined\", \
             \"ellipticalEquatorial\", \"circularInclined\", or \"circularEquatorial\""
        ))),
    }
}

fn elements_to_object(coe: &ClassicalElements) -> Result<JsValue, JsValue> {
    let object = ElementsObject {
        p: coe.p,
        a: coe.a,
        ecc: coe.ecc,
        incl: coe.incl,
        raan: coe.raan,
        argp: coe.argp,
        nu: coe.nu,
        arglat: coe.arglat,
        truelon: coe.truelon,
        lonper: coe.lonper,
        orbit_type: orbit_type_label(coe.orbit_type).to_string(),
    };
    serde_wasm_bindgen::to_value(&object).map_err(|e| type_error(&e.to_string()))
}

/// Convert an inertial Cartesian state to classical orbital elements.
///
/// `r` is the ECI position (km), `v` the ECI velocity (km/s), and `mu` the
/// gravitational parameter (km^3/s^2). Returns a `ClassicalElements` object;
/// undefined primary angles and the inapplicable auxiliary angles are `NaN` per
/// the orbit type. Delegates to `sidereon_core::astro::elements::rv2coe`. Throws
/// a `TypeError` for a wrong-length vector and an `Error` for a degenerate or
/// non-finite state.
///
/// Every result is the double nearest to the exact value for the given inputs.
///
/// Input range: `r` length in `[1e-9, 1e15]` km, `v` length in `[1e-9, 1e9]`
/// km/s, and `mu` in `[1e-9, 1e15]` km^3/s^2. Position and velocity within
/// `1e-15` rad of one line are a rectilinear trajectory and are refused.
/// Refusals throw an `Error` with `detail.family` `"elements"`.
///
/// `a` comes from the orbital energy, positive for an ellipse and negative for
/// a hyperbola. It is `Infinity` only where the energy is exactly zero.
#[wasm_bindgen(js_name = rv2coe, unchecked_return_type = "ClassicalElements")]
pub fn rv2coe(r: &[f64], v: &[f64], mu: f64) -> Result<JsValue, JsValue> {
    let r = vec3_finite("r", r)?;
    let v = vec3_finite("v", v)?;
    let coe = core_rv2coe(r, v, mu).map_err(elements_error)?;
    elements_to_object(&coe)
}

/// Convert classical orbital elements to an inertial Cartesian state.
///
/// `coe` is a `ClassicalElements` object (see `rv2coe`); only `p`, `ecc`,
/// `incl`, `raan`, `argp`, and `nu` are required for an ordinary orbit, with
/// `orbitType` and the auxiliary angles defaulting so the six primary elements
/// suffice. `mu` is the gravitational parameter (km^3/s^2). Returns
/// `{ positionKm, velocityKmS }`, each an array of three numbers. Delegates to
/// `sidereon_core::astro::elements::coe2rv`.
///
/// Every result is the double nearest to the exact value for the given inputs.
///
/// Input range: `p` in `[1e-9, 1e15]` km, `mu` in `[1e-9, 1e15]` km^3/s^2,
/// eccentricity in `[0, 1e6]`, and angles up to `1e9` rad. With an eccentricity
/// of 1 or more the true anomaly must lie short of the asymptote, and
/// `1 + ecc * cos(nu)` must not be below `5e-31`, which refuses parabolas within
/// about `1e-15` rad of it. `a` is not read. Anything else throws an `Error` with `detail.family` `"elements"`, a
/// circular orbit type with an eccentricity of `1e-10` or more with
/// `detail.cause.kind` `"degenerateOrbit"`.
///
/// The elements may have further properties: a misspelled optional one is
/// ignored.
#[wasm_bindgen(js_name = coe2rv, unchecked_return_type = "{ positionKm: number[]; velocityKmS: number[] }")]
pub fn coe2rv(
    #[wasm_bindgen(unchecked_param_type = "ClassicalElementsInput")] coe: JsValue,
    mu: f64,
) -> Result<JsValue, JsValue> {
    let input: ElementsInput = crate::decode::from_value(coe)
        .map_err(|e| type_error(&format!("invalid ClassicalElements: {e}")))?;
    let orbit_type = parse_orbit_type(&input.orbit_type)?;
    let mut elements = ClassicalElements::new(
        input.p, input.ecc, input.incl, input.raan, input.argp, input.nu,
    );
    elements.arglat = input.arglat;
    elements.truelon = input.truelon;
    elements.lonper = input.lonper;
    elements.orbit_type = orbit_type;

    let (r, v) = core_coe2rv(&elements, mu).map_err(elements_error)?;

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct State {
        position_km: Vec<f64>,
        velocity_km_s: Vec<f64>,
    }
    serde_wasm_bindgen::to_value(&State {
        position_km: r.to_vec(),
        velocity_km_s: v.to_vec(),
    })
    .map_err(|e| type_error(&e.to_string()))
}
