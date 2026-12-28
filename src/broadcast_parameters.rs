//! Orbit and clock of broadcast parameters that are not part of a record.

use serde::Serialize;
use sidereon_core::ephemeris::{
    eccentric_anomaly as core_eccentric_anomaly, is_beidou_geo as core_is_beidou_geo,
    relativistic_clock_correction_s as core_relativistic_clock_correction_s,
    satellite_clock_bias_s as core_satellite_clock_bias_s, satellite_position_ecef,
    satellite_position_ecef_cnav, satellite_state, satellite_state_cnav, ClockOffset, CnavRates,
    ConstellationConstants, OrbitState,
};
use sidereon_core::{GnssSatelliteId, GnssSystem};
use wasm_bindgen::prelude::*;

use crate::ephemeris_source::parse_satellite;
use crate::error::{engine_error, range_error, reject_unknown_keys, require_finite, to_plain_js};
use crate::rinex_nav::{opt_f64_prop, parse_clock_poly_js, parse_keplerian_js, req_f64_prop};

#[wasm_bindgen(typescript_custom_section)]
const TYPES: &str = r#"
/** The constants with which the broadcast orbit of a satellite is evaluated. */
export interface BroadcastConstants {
  gmM3S2: number;
  earthRotationRadS: number;
  /** `-2 sqrt(GM) / c²` as the interface document of the system states it, in s/√m. */
  relativisticClockSSqrtM: number;
}

/** What the orbit of a broadcast ephemeris is evaluated from. */
export interface BroadcastOrbitParameters {
  /** Gives the constants of the system, and the rotation of a geostationary BeiDou satellite. */
  satellite: string;
  /** The `elements` of a broadcast record, or an object. */
  elements: KeplerianElementsJs | KeplerianElementsInput;
  /**
   * The rates of CNAV and CNAV-2. The `cnav` of a record, or an object. Refused for a
   * geostationary BeiDou satellite.
   */
  cnav?: CnavParametersJs | { adotMS: number; deltaN0DotRadS2: number } | null;
  /** In place of the constants of the system. */
  constants?: BroadcastConstants | null;
}

/** What the clock of a broadcast ephemeris is evaluated from. The orbit gives its relativistic term. */
export interface BroadcastClockParameters extends BroadcastOrbitParameters {
  /** The `clock` of a broadcast record, or an object. */
  clock: ClockPolynomialJs | ClockPolynomialInput;
  /** Subtracted from the clock. Defaults to 0. */
  groupDelayS?: number | null;
}

/** The orbit of a broadcast ephemeris at an instant, with the values on the way to it. */
export interface BroadcastOrbitState {
  /** Earth-fixed. */
  positionM: [number, number, number];
  semiMajorAxisM: number;
  computedMeanMotionRadS: number;
  meanMotionRadS: number;
  /** From the reference time, at most half a week. */
  timeFromReferenceS: number;
  meanAnomalyRad: number;
  eccentricAnomalyRad: number;
  keplerIterations: number;
  trueAnomalyRad: number;
  /** Before its correction. */
  argumentOfLatitudeRad: number;
  argumentOfLatitudeCorrectionRad: number;
  radiusCorrectionM: number;
  inclinationCorrectionRad: number;
  correctedArgumentOfLatitudeRad: number;
  correctedRadiusM: number;
  correctedInclinationRad: number;
  /** In the plane of the orbit, x toward the ascending node. */
  orbitalPlaneM: [number, number];
  longitudeOfAscendingNodeRad: number;
}

/** The parts of a satellite clock offset in seconds. */
export interface BroadcastClockOffset {
  polynomialS: number;
  relativisticS: number;
  /** Subtracted. */
  groupDelayS: number;
  clockS: number;
}
"#;

/// The constants of the system of `satellite`, as its records are evaluated with.
fn system_constants(satellite: GnssSatelliteId) -> ConstellationConstants {
    match satellite.system {
        GnssSystem::Galileo => ConstellationConstants::GALILEO,
        GnssSystem::BeiDou => ConstellationConstants::BEIDOU,
        _ => ConstellationConstants::GPS,
    }
}

const CONSTANT_KEYS: &[&str] = &["gmM3S2", "earthRotationRadS", "relativisticClockSSqrtM"];

#[derive(Serialize)]
struct ConstantsJs {
    #[serde(rename = "gmM3S2")]
    gm: f64,
    #[serde(rename = "earthRotationRadS")]
    earth_rotation: f64,
    #[serde(rename = "relativisticClockSSqrtM")]
    relativistic_clock: f64,
}

/// The constants with which the broadcast orbit and clock of `satellite` are evaluated:
/// those of its system, of GPS for QZSS and NavIC.
#[wasm_bindgen(js_name = broadcastConstants, unchecked_return_type = "BroadcastConstants")]
pub fn broadcast_constants(satellite: &str) -> Result<JsValue, JsValue> {
    let constants = system_constants(keplerian(satellite)?);
    to_plain_js(
        &ConstantsJs {
            gm: constants.gm_m3_s2,
            earth_rotation: constants.omega_e_rad_s,
            relativistic_clock: constants.dtr_f,
        },
        "BroadcastConstants",
    )
}

/// A satellite whose broadcast ephemeris has Keplerian elements.
fn keplerian(satellite: &str) -> Result<GnssSatelliteId, JsValue> {
    let satellite = parse_satellite(satellite)?;
    match satellite.system {
        GnssSystem::Glonass | GnssSystem::Sbas => Err(range_error(&format!(
            "the broadcast ephemeris of {satellite} is a state vector without orbital elements"
        ))),
        _ => Ok(satellite),
    }
}

fn property(object: &JsValue, name: &str) -> Result<JsValue, JsValue> {
    js_sys::Reflect::get(object, &JsValue::from_str(name))
}

fn finite_property(object: &JsValue, name: &str, container: &str) -> Result<f64, JsValue> {
    require_finite(
        req_f64_prop(object, name, container)?,
        &format!("{container}.{name}"),
    )
}

/// The parts that orbit and clock share.
struct Parameters {
    satellite: GnssSatelliteId,
    elements: sidereon_core::ephemeris::KeplerianElements,
    rates: Option<CnavRates>,
    constants: ConstellationConstants,
}

const ORBIT_KEYS: &[&str] = &["satellite", "elements", "cnav", "constants"];
const CLOCK_KEYS: &[&str] = &[
    "satellite",
    "elements",
    "cnav",
    "constants",
    "clock",
    "groupDelayS",
];

impl Parameters {
    fn from_js(value: &JsValue, keys: &[&str]) -> Result<Self, JsValue> {
        reject_unknown_keys(value, "parameters", keys)?;
        let satellite = property(value, "satellite")?
            .as_string()
            .ok_or_else(|| crate::error::type_error("parameters.satellite must be a string"))?;
        let satellite = keplerian(&satellite)?;
        let elements = parse_keplerian_js(&property(value, "elements")?, "parameters.elements")?;
        let cnav = property(value, "cnav")?;
        let rates = if cnav.is_null() || cnav.is_undefined() {
            None
        } else {
            let name = "parameters.cnav";
            if core_is_beidou_geo(satellite) {
                return Err(range_error(&format!(
                    "{name} is not for {satellite}: parameters.satellite is a geostationary \
                     BeiDou satellite, whose orbit is computed in another way than that of CNAV"
                )));
            }
            reject_unknown_keys(&cnav, name, &["adotMS", "deltaN0DotRadS2"])?;
            Some(CnavRates {
                adot_m_s: finite_property(&cnav, "adotMS", name)?,
                delta_n0_dot_rad_s2: finite_property(&cnav, "deltaN0DotRadS2", name)?,
            })
        };
        let constants = property(value, "constants")?;
        let constants = if constants.is_null() || constants.is_undefined() {
            system_constants(satellite)
        } else {
            let name = "parameters.constants";
            reject_unknown_keys(&constants, name, CONSTANT_KEYS)?;
            ConstellationConstants {
                gm_m3_s2: finite_property(&constants, "gmM3S2", name)?,
                omega_e_rad_s: finite_property(&constants, "earthRotationRadS", name)?,
                dtr_f: finite_property(&constants, "relativisticClockSSqrtM", name)?,
            }
        };
        Ok(Self {
            satellite,
            elements,
            rates,
            constants,
        })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct OrbitStateJs {
    position_m: [f64; 3],
    semi_major_axis_m: f64,
    computed_mean_motion_rad_s: f64,
    mean_motion_rad_s: f64,
    time_from_reference_s: f64,
    mean_anomaly_rad: f64,
    eccentric_anomaly_rad: f64,
    kepler_iterations: usize,
    true_anomaly_rad: f64,
    argument_of_latitude_rad: f64,
    argument_of_latitude_correction_rad: f64,
    radius_correction_m: f64,
    inclination_correction_rad: f64,
    corrected_argument_of_latitude_rad: f64,
    corrected_radius_m: f64,
    corrected_inclination_rad: f64,
    orbital_plane_m: [f64; 2],
    longitude_of_ascending_node_rad: f64,
}

pub(crate) fn orbit_state_to_js(orbit: &OrbitState) -> Result<JsValue, JsValue> {
    to_plain_js(
        &OrbitStateJs {
            position_m: [orbit.x_m, orbit.y_m, orbit.z_m],
            semi_major_axis_m: orbit.a,
            computed_mean_motion_rad_s: orbit.n0,
            mean_motion_rad_s: orbit.n,
            time_from_reference_s: orbit.tk,
            mean_anomaly_rad: orbit.mk,
            eccentric_anomaly_rad: orbit.eccentric_anomaly,
            kepler_iterations: orbit.kepler_iterations,
            true_anomaly_rad: orbit.nu,
            argument_of_latitude_rad: orbit.phi,
            argument_of_latitude_correction_rad: orbit.du,
            radius_correction_m: orbit.dr,
            inclination_correction_rad: orbit.di,
            corrected_argument_of_latitude_rad: orbit.u,
            corrected_radius_m: orbit.r,
            corrected_inclination_rad: orbit.i,
            orbital_plane_m: [orbit.xp, orbit.yp],
            longitude_of_ascending_node_rad: orbit.omega_k,
        },
        "BroadcastOrbitState",
    )
}

/// The orbit of broadcast elements at `tSowS`, seconds of week in the time scale of the
/// system, with the intermediate values.
///
/// With `cnav` the semi-major axis and the mean motion change with time, as in CNAV and
/// CNAV-2. Throws a `RangeError` for GLONASS and SBAS, which transmit state vectors, and for
/// `cnav` with a geostationary BeiDou satellite.
#[wasm_bindgen(js_name = evaluateBroadcastOrbit, unchecked_return_type = "BroadcastOrbitState")]
pub fn evaluate_broadcast_orbit(
    #[wasm_bindgen(unchecked_param_type = "BroadcastOrbitParameters")] parameters: JsValue,
    t_sow_s: f64,
) -> Result<JsValue, JsValue> {
    let t_sow_s = require_finite(t_sow_s, "tSowS")?;
    let given = Parameters::from_js(&parameters, ORBIT_KEYS)?;
    let orbit = match &given.rates {
        Some(rates) => {
            satellite_position_ecef_cnav(&given.elements, rates, &given.constants, t_sow_s)
        }
        None => satellite_position_ecef(
            &given.elements,
            &given.constants,
            t_sow_s,
            core_is_beidou_geo(given.satellite),
        ),
    }
    .map_err(engine_error)?;
    orbit_state_to_js(&orbit)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ClockOffsetJs {
    polynomial_s: f64,
    relativistic_s: f64,
    group_delay_s: f64,
    clock_s: f64,
}

/// The satellite clock offset of broadcast parameters at `tSowS`, seconds of week in the
/// time scale of the system.
///
/// `clockS` is the polynomial and the relativistic term less `groupDelayS`. Throws a
/// `RangeError` for `cnav` with a geostationary BeiDou satellite.
#[wasm_bindgen(js_name = evaluateBroadcastClock, unchecked_return_type = "BroadcastClockOffset")]
pub fn evaluate_broadcast_clock(
    #[wasm_bindgen(unchecked_param_type = "BroadcastClockParameters")] parameters: JsValue,
    t_sow_s: f64,
) -> Result<JsValue, JsValue> {
    let t_sow_s = require_finite(t_sow_s, "tSowS")?;
    let given = Parameters::from_js(&parameters, CLOCK_KEYS)?;
    let clock = parse_clock_poly_js(&property(&parameters, "clock")?, "parameters.clock")?;
    let group_delay_s = match opt_f64_prop(&parameters, "groupDelayS", "parameters")? {
        Some(value) => require_finite(value, "parameters.groupDelayS")?,
        None => 0.0,
    };
    let state = match &given.rates {
        Some(rates) => satellite_state_cnav(
            &given.elements,
            rates,
            &clock,
            &given.constants,
            t_sow_s,
            group_delay_s,
        ),
        None => satellite_state(
            &given.elements,
            &clock,
            &given.constants,
            t_sow_s,
            group_delay_s,
            core_is_beidou_geo(given.satellite),
        ),
    }
    .map_err(engine_error)?;
    let ClockOffset {
        dt_clock_poly_s,
        dt_rel_s,
        tgd_s,
        dt_clock_total_s,
    } = state.clock;
    to_plain_js(
        &ClockOffsetJs {
            polynomial_s: dt_clock_poly_s,
            relativistic_s: dt_rel_s,
            group_delay_s: tgd_s,
            clock_s: dt_clock_total_s,
        },
        "BroadcastClockOffset",
    )
}

/// The clock polynomial at a time that the satellite clock shows, `tSvSowS` in seconds of
/// week. `tSvSowS` less this offset is the time in the scale of the system.
#[wasm_bindgen(js_name = broadcastClockBiasS)]
pub fn broadcast_clock_bias_s(
    #[wasm_bindgen(unchecked_param_type = "ClockPolynomialJs | ClockPolynomialInput")]
    clock: JsValue,
    t_sv_sow_s: f64,
) -> Result<f64, JsValue> {
    let t_sv_sow_s = require_finite(t_sv_sow_s, "tSvSowS")?;
    core_satellite_clock_bias_s(&parse_clock_poly_js(&clock, "clock")?, t_sv_sow_s)
        .map_err(engine_error)
}

/// The relativistic clock term `F e sqrt(A) sin E` in seconds, with `F` the
/// `relativisticClockSSqrtM` of `broadcastConstants`.
#[wasm_bindgen(js_name = relativisticClockCorrectionS)]
pub fn relativistic_clock_correction_s(
    relativistic_clock_s_sqrt_m: f64,
    eccentricity: f64,
    sqrt_a: f64,
    eccentric_anomaly_rad: f64,
) -> Result<f64, JsValue> {
    core_relativistic_clock_correction_s(
        relativistic_clock_s_sqrt_m,
        eccentricity,
        sqrt_a,
        eccentric_anomaly_rad.sin(),
    )
    .map_err(engine_error)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct EccentricAnomalyJs {
    value_rad: f64,
    iterations: usize,
}

/// The eccentric anomaly of a mean anomaly in radians, as a broadcast orbit solves
/// Kepler's equation.
#[wasm_bindgen(
    js_name = broadcastEccentricAnomaly,
    unchecked_return_type = "{ valueRad: number; iterations: number }"
)]
pub fn broadcast_eccentric_anomaly(
    mean_anomaly_rad: f64,
    eccentricity: f64,
) -> Result<JsValue, JsValue> {
    let found = core_eccentric_anomaly(mean_anomaly_rad, eccentricity).map_err(engine_error)?;
    to_plain_js(
        &EccentricAnomalyJs {
            value_rad: found.value,
            iterations: found.iterations,
        },
        "the eccentric anomaly",
    )
}

/// Whether a satellite such as `"C01"` is a geostationary BeiDou satellite, whose
/// broadcast orbit has a rotation of its own. Every other satellite gives `false`.
#[wasm_bindgen(js_name = isBeidouGeo)]
pub fn is_beidou_geo(satellite: &str) -> Result<bool, JsValue> {
    Ok(core_is_beidou_geo(parse_satellite(satellite)?))
}
