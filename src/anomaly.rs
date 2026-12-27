use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

use sidereon_core::astro::anomaly::{
    eccentric_to_mean as core_eccentric_to_mean, eccentric_to_true as core_eccentric_to_true,
    mean_to_eccentric as core_mean_to_eccentric, mean_to_true as core_mean_to_true,
    propagate_kepler as core_propagate_kepler, solve_kepler as core_solve_kepler,
    true_to_eccentric as core_true_to_eccentric, true_to_mean as core_true_to_mean,
};
use sidereon_core::astro::elements::{ClassicalElements, OrbitType};

use crate::domain_error::anomaly_error;
use crate::error::type_error;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct KeplerSolutionJs {
    anomaly: f64,
    iterations: usize,
}

#[derive(Serialize)]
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

#[derive(Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase", default)]
struct ElementsInput {
    p: f64,
    a: Option<f64>,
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
            a: None,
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
        other => Err(type_error(&format!("unknown orbitType {other:?}"))),
    }
}

fn coe_from_js(value: JsValue) -> Result<ClassicalElements, JsValue> {
    let input: ElementsInput = crate::decode::from_value(value)
        .map_err(|e| type_error(&format!("invalid ClassicalElements: {e}")))?;
    let mut coe = ClassicalElements::new(
        input.p, input.ecc, input.incl, input.raan, input.argp, input.nu,
    );
    if let Some(a) = input.a {
        coe.a = a;
    }
    coe.arglat = input.arglat;
    coe.truelon = input.truelon;
    coe.lonper = input.lonper;
    coe.orbit_type = parse_orbit_type(&input.orbit_type)?;
    Ok(coe)
}

fn coe_to_js(coe: ClassicalElements) -> Result<JsValue, JsValue> {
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

/// Solve Kepler's equation for the eccentric, parabolic (Barker) or hyperbolic
/// anomaly. `iterations` counts the iterations to convergence and is zero for
/// parabolic and circular orbits.
///
/// Every result is the double nearest to the exact value for the given inputs.
///
/// Input range: eccentricity in `[0, 1e6]`, elliptic mean anomaly up to `1e9`
/// rad, and parabolic or hyperbolic mean anomaly up to `1e60` in magnitude.
/// Anything else throws an `Error` with `detail.family` `"anomaly"`.
#[wasm_bindgen(js_name = solveKepler, unchecked_return_type = "{ anomaly: number; iterations: number }")]
pub fn solve_kepler(mean_anomaly_rad: f64, eccentricity: f64) -> Result<JsValue, JsValue> {
    let solution = core_solve_kepler(mean_anomaly_rad, eccentricity).map_err(anomaly_error)?;
    serde_wasm_bindgen::to_value(&KeplerSolutionJs {
        anomaly: solution.anomaly,
        iterations: solution.iterations,
    })
    .map_err(|e| type_error(&e.to_string()))
}

/// Convert mean anomaly to eccentric, parabolic (Barker) or hyperbolic anomaly.
///
/// Every result is the double nearest to the exact value for the given inputs.
///
/// Input range: eccentricity in `[0, 1e6]`, elliptic mean anomaly up to `1e9`
/// rad, and parabolic or hyperbolic mean anomaly up to `1e60` in magnitude.
/// Anything else throws an `Error` with `detail.family` `"anomaly"`.
#[wasm_bindgen(js_name = meanToEccentric)]
pub fn mean_to_eccentric(mean_anomaly_rad: f64, eccentricity: f64) -> Result<f64, JsValue> {
    core_mean_to_eccentric(mean_anomaly_rad, eccentricity).map_err(anomaly_error)
}

/// Convert eccentric, parabolic (Barker) or hyperbolic anomaly to mean anomaly.
///
/// Every result is the double nearest to the exact value for the given inputs.
///
/// Input range: eccentricity in `[0, 1e6]` and, in magnitude, eccentric anomaly
/// up to `1e9` rad, parabolic (Barker) anomaly up to `1e20`, and hyperbolic
/// anomaly up to `140`. Anything else throws an `Error` with `detail.family`
/// `"anomaly"`.
#[wasm_bindgen(js_name = eccentricToMean)]
pub fn eccentric_to_mean(eccentric_anomaly_rad: f64, eccentricity: f64) -> Result<f64, JsValue> {
    core_eccentric_to_mean(eccentric_anomaly_rad, eccentricity).map_err(anomaly_error)
}

/// Convert eccentric, parabolic (Barker) or hyperbolic anomaly to true anomaly
/// in `[0, 2*pi)`.
///
/// Every result is the double nearest to the exact value for the given inputs.
///
/// Input range: eccentricity in `[0, 1e6]` and, in magnitude, eccentric anomaly
/// up to `1e9` rad, parabolic (Barker) anomaly up to `1e20`, and hyperbolic
/// anomaly up to `140`. Anything else throws an `Error` with `detail.family`
/// `"anomaly"`.
#[wasm_bindgen(js_name = eccentricToTrue)]
pub fn eccentric_to_true(eccentric_anomaly_rad: f64, eccentricity: f64) -> Result<f64, JsValue> {
    core_eccentric_to_true(eccentric_anomaly_rad, eccentricity).map_err(anomaly_error)
}

/// Convert true anomaly to eccentric, parabolic (Barker) or hyperbolic anomaly.
///
/// Every result is the double nearest to the exact value for the given inputs.
///
/// Input range: eccentricity in `[0, 1e6]` and true anomaly up to `1e9` rad in
/// magnitude. A parabolic or hyperbolic true anomaly must lie short of the
/// asymptote; every double short of it is accepted, and the double nearest to
/// `pi` counts as the asymptote of a parabola. At or beyond it the call throws an
/// `Error` with `detail.family` `"anomaly"` and `detail.cause.kind`
/// `"beyondAsymptote"`, and otherwise outside the range with
/// `"inconsistentElements"`.
#[wasm_bindgen(js_name = trueToEccentric)]
pub fn true_to_eccentric(true_anomaly_rad: f64, eccentricity: f64) -> Result<f64, JsValue> {
    core_true_to_eccentric(true_anomaly_rad, eccentricity).map_err(anomaly_error)
}

/// Convert mean anomaly to true anomaly in `[0, 2*pi)`.
///
/// Every result is the double nearest to the exact value for the given inputs.
///
/// Input range: eccentricity in `[0, 1e6]`, elliptic mean anomaly up to `1e9`
/// rad, and parabolic or hyperbolic mean anomaly up to `1e60` in magnitude.
/// Anything else throws an `Error` with `detail.family` `"anomaly"`.
#[wasm_bindgen(js_name = meanToTrue)]
pub fn mean_to_true(mean_anomaly_rad: f64, eccentricity: f64) -> Result<f64, JsValue> {
    core_mean_to_true(mean_anomaly_rad, eccentricity).map_err(anomaly_error)
}

/// Convert true anomaly to mean anomaly.
///
/// Every result is the double nearest to the exact value for the given inputs.
///
/// Input range: eccentricity in `[0, 1e6]` and true anomaly up to `1e9` rad in
/// magnitude. A parabolic or hyperbolic true anomaly must lie short of the
/// asymptote; every double short of it is accepted, and the double nearest to
/// `pi` counts as the asymptote of a parabola. At or beyond it the call throws an
/// `Error` with `detail.family` `"anomaly"` and `detail.cause.kind`
/// `"beyondAsymptote"`, and otherwise outside the range with
/// `"inconsistentElements"`.
#[wasm_bindgen(js_name = trueToMean)]
pub fn true_to_mean(true_anomaly_rad: f64, eccentricity: f64) -> Result<f64, JsValue> {
    core_true_to_mean(true_anomaly_rad, eccentricity).map_err(anomaly_error)
}

/// Propagate classical elements along their two-body orbit by `dt_s` seconds.
///
/// Every result is the double nearest to the exact value for the given inputs.
///
/// Input range: `p` in `[1e-9, 1e15]` km, the magnitude of the semi-major axis
/// in `[1e-21, 1e25]` km (`a` of a parabola is not read), `mu_km3_s2` in
/// `[1e-9, 1e15]` km^3/s^2, `dt_s` zero or of magnitude `[1e-9, 1e15]` s,
/// eccentricity in `[0, 1e6]`, angles up to `1e9` rad, and with an eccentricity
/// of 1 or more a true anomaly short of the asymptote, for which the double
/// nearest to `pi` counts for a parabola. An inclination less than `1e-10` rad
/// outside `[0, pi]` is accepted and returned unchanged; one further outside is
/// refused. The mean anomaly swept by an ellipse must not exceed `1e9` rad, and
/// that reached on an open orbit must not exceed `1e60`. Anything else throws
/// an `Error` with `detail.family` `"anomaly"`.
#[wasm_bindgen(js_name = propagateKepler, unchecked_return_type = "ClassicalElements")]
pub fn propagate_kepler(
    #[wasm_bindgen(unchecked_param_type = "ClassicalElementsInput")] coe: JsValue,
    mu_km3_s2: f64,
    dt_s: f64,
) -> Result<JsValue, JsValue> {
    let coe = coe_from_js(coe)?;
    let propagated = core_propagate_kepler(&coe, mu_km3_s2, dt_s).map_err(anomaly_error)?;
    coe_to_js(propagated)
}
