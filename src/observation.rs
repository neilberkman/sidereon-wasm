//! Observational-astronomy geometry binding.
//!
//! Thin wrappers over `sidereon_core::astro::observation`. Each function takes
//! already-resolved geometry (Earth-fixed / inertial vectors, angles in degrees)
//! and returns the core's pure numerical result. Surface points cross to JS as
//! `{ latitudeDeg, longitudeDeg }` plain objects; the engine owns every formula.

use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

use sidereon_core::astro::bodies::{
    observe_with_time_scales, Observation as CoreObservation, ObserveOptions as CoreObserveOptions,
    Refraction as CoreRefraction, Target,
};
use sidereon_core::astro::frames::transforms::{with_ut1_validity, GeodeticStationKm};
use sidereon_core::astro::observation::{
    parallactic_angle_deg as core_parallactic_angle_deg,
    satellite_visual_magnitude as core_satellite_visual_magnitude,
    sub_observer_point as core_sub_observer_point, sub_solar_point as core_sub_solar_point,
    terminator_latitude_deg as core_terminator_latitude_deg, SurfacePoint,
    STANDARD_MAGNITUDE_RANGE_KM,
};
use sidereon_core::astro::time::Validated;

use crate::error::{engine_error, stated, type_error, ut1_validity, validated_object};
use crate::frames::{epoch_arg, PolarMotionInput};
use crate::marshal::vec3_finite;
use crate::spk::Spk;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SurfacePointObject {
    latitude_deg: f64,
    longitude_deg: f64,
}

fn surface_point_to_object(point: SurfacePoint) -> Result<JsValue, JsValue> {
    serde_wasm_bindgen::to_value(&SurfacePointObject {
        latitude_deg: point.latitude_deg,
        longitude_deg: point.longitude_deg,
    })
    .map_err(|e| type_error(&e.to_string()))
}

#[derive(Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
struct StationInput {
    latitude_deg: f64,
    longitude_deg: f64,
    altitude_km: f64,
}

impl StationInput {
    fn to_core(&self) -> GeodeticStationKm {
        GeodeticStationKm {
            latitude_deg: self.latitude_deg,
            longitude_deg: self.longitude_deg,
            altitude_km: self.altitude_km,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RefractionInput {
    pressure_mbar: f64,
    temperature_c: f64,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct ObserveOptionsInput {
    polar_motion: Option<PolarMotionInput>,
    refraction: Option<RefractionInput>,
    deflection: Option<bool>,
    aberration: Option<bool>,
}

impl ObserveOptionsInput {
    fn to_core(&self) -> Result<CoreObserveOptions, JsValue> {
        let defaults = CoreObserveOptions::default();
        let options = CoreObserveOptions::default()
            .with_polar_motion(
                self.polar_motion
                    .as_ref()
                    .map(PolarMotionInput::to_core)
                    .transpose()?,
            )
            .with_refraction(self.refraction.as_ref().map(|r| CoreRefraction {
                pressure_mbar: r.pressure_mbar,
                temperature_c: r.temperature_c,
            }))
            .with_deflection(self.deflection.unwrap_or(defaults.deflection))
            .with_aberration(self.aberration.unwrap_or(defaults.aberration));
        Ok(options)
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct EquatorialJs {
    right_ascension_deg: f64,
    right_ascension_hours: f64,
    declination_deg: f64,
    distance_km: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct HorizontalJs {
    azimuth_deg: f64,
    elevation_deg: f64,
    range_km: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct EclipticJs {
    longitude_deg: f64,
    latitude_deg: f64,
    distance_km: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ObservationJs {
    astrometric: EquatorialJs,
    apparent_icrs: EquatorialJs,
    apparent: EquatorialJs,
    horizontal: HorizontalJs,
    hour_angle_deg: f64,
    hour_angle_hours: f64,
    ecliptic: EclipticJs,
    reduced: bool,
}

fn equatorial_to_js(value: sidereon_core::astro::bodies::Equatorial) -> EquatorialJs {
    EquatorialJs {
        right_ascension_deg: value.right_ascension_deg,
        right_ascension_hours: value.right_ascension_hours,
        declination_deg: value.declination_deg,
        distance_km: value.distance_km,
    }
}

fn observation_to_js(value: CoreObservation) -> Result<JsValue, JsValue> {
    let object = ObservationJs {
        astrometric: equatorial_to_js(value.astrometric),
        apparent_icrs: equatorial_to_js(value.apparent_icrs),
        apparent: equatorial_to_js(value.apparent),
        horizontal: HorizontalJs {
            azimuth_deg: value.horizontal.azimuth_deg,
            elevation_deg: value.horizontal.elevation_deg,
            range_km: value.horizontal.range_km,
        },
        hour_angle_deg: value.hour_angle_deg,
        hour_angle_hours: value.hour_angle_hours,
        ecliptic: EclipticJs {
            longitude_deg: value.ecliptic.longitude_deg,
            latitude_deg: value.ecliptic.latitude_deg,
            distance_km: value.ecliptic.distance_km,
        },
        reduced: value.reduced,
    };
    serde_wasm_bindgen::to_value(&object).map_err(|e| type_error(&e.to_string()))
}

fn parse_options(options: JsValue) -> Result<CoreObserveOptions, JsValue> {
    if options.is_undefined() || options.is_null() {
        return Ok(CoreObserveOptions::default());
    }
    let input: ObserveOptionsInput = crate::decode::from_value(options)
        .map_err(|e| type_error(&format!("invalid observe options: {e}")))?;
    input.to_core()
}

fn parse_station(station: JsValue) -> Result<GeodeticStationKm, JsValue> {
    let station: StationInput = crate::decode::from_value(station)
        .map_err(|e| type_error(&format!("invalid station: {e}")))?;
    Ok(station.to_core())
}

/// Sub-solar point: the geographic point where the Sun is at the zenith.
///
/// `sunEcef` is the geocentric Sun position (length-3 `Float64Array`) in an
/// Earth-fixed (ITRS/ECEF) frame; only its direction matters. Returns
/// `{ latitudeDeg, longitudeDeg }` (geocentric, degrees). Delegates to
/// `sidereon_core::astro::observation::sub_solar_point`.
#[wasm_bindgen(js_name = subSolarPoint, unchecked_return_type = "{ latitudeDeg: number; longitudeDeg: number }")]
pub fn sub_solar_point(sun_ecef: &[f64]) -> Result<JsValue, JsValue> {
    let sun = vec3_finite("sunEcef", sun_ecef)?;
    let point = core_sub_solar_point(sun).map_err(engine_error)?;
    surface_point_to_object(point)
}

/// Latitude (degrees) of the day-night terminator at a query longitude.
///
/// `subSolarLatitudeDeg` / `subSolarLongitudeDeg` are the sub-solar point (see
/// `subSolarPoint`); `longitudeDeg` is the query longitude. Delegates to
/// `sidereon_core::astro::observation::terminator_latitude_deg`.
#[wasm_bindgen(js_name = terminatorLatitudeDeg)]
pub fn terminator_latitude_deg(
    sub_solar_latitude_deg: f64,
    sub_solar_longitude_deg: f64,
    longitude_deg: f64,
) -> Result<f64, JsValue> {
    let sub_solar = SurfacePoint {
        latitude_deg: sub_solar_latitude_deg,
        longitude_deg: sub_solar_longitude_deg,
    };
    core_terminator_latitude_deg(sub_solar, longitude_deg).map_err(engine_error)
}

/// Parallactic angle (degrees) of a target at a station.
///
/// `observerLatitudeDeg` is the observer geodetic latitude, `hourAngleDeg` the
/// local hour angle (positive west of the meridian), and `declinationDeg` the
/// target declination. The result is on `(-180, 180]`. Delegates to
/// `sidereon_core::astro::observation::parallactic_angle_deg`.
#[wasm_bindgen(js_name = parallacticAngleDeg)]
pub fn parallactic_angle_deg(
    observer_latitude_deg: f64,
    hour_angle_deg: f64,
    declination_deg: f64,
) -> Result<f64, JsValue> {
    core_parallactic_angle_deg(observer_latitude_deg, hour_angle_deg, declination_deg)
        .map_err(engine_error)
}

/// Apparent visual magnitude of a sunlit body from a diffuse-sphere phase law.
///
/// `rangeKm` and `referenceRangeKm` (both positive) are the observation range
/// and the reference range at which `standardMagnitude` is defined, 1000 km where
/// it is left out; `phaseAngleDeg` is the solar phase angle (Sun-body-observer), clamped to
/// `[0, 180]`. Delegates to
/// `sidereon_core::astro::observation::satellite_visual_magnitude`.
#[wasm_bindgen(js_name = satelliteVisualMagnitude)]
pub fn satellite_visual_magnitude(
    range_km: f64,
    phase_angle_deg: f64,
    standard_magnitude: f64,
    reference_range_km: Option<f64>,
) -> Result<f64, JsValue> {
    core_satellite_visual_magnitude(
        range_km,
        phase_angle_deg,
        standard_magnitude,
        reference_range_km.unwrap_or(STANDARD_MAGNITUDE_RANGE_KM),
    )
    .map_err(engine_error)
}

/// Sub-observer point (planetary central meridian) on a rotating body.
///
/// `observerFromBody` is the observer position relative to the body center
/// (length-3 `Float64Array`) in an inertial (ICRF/J2000 equatorial) frame, and
/// `poleRaDeg` / `poleDecDeg` / `primeMeridianDeg` are the IAU WGCCRE pole right
/// ascension, declination, and prime-meridian angle. Returns the body-fixed
/// `{ latitudeDeg, longitudeDeg }` (planetocentric, longitude on `(-180, 180]`).
/// Delegates to `sidereon_core::astro::observation::sub_observer_point`.
#[wasm_bindgen(js_name = subObserverPoint, unchecked_return_type = "{ latitudeDeg: number; longitudeDeg: number }")]
pub fn sub_observer_point(
    observer_from_body: &[f64],
    pole_ra_deg: f64,
    pole_dec_deg: f64,
    prime_meridian_deg: f64,
) -> Result<JsValue, JsValue> {
    let observer = vec3_finite("observerFromBody", observer_from_body)?;
    let point = core_sub_observer_point(observer, pole_ra_deg, pole_dec_deg, prime_meridian_deg)
        .map_err(engine_error)?;
    surface_point_to_object(point)
}

/// The options of an observation of the analytic Sun or Moon, which has neither
/// polar motion nor deflection nor aberration.
fn parse_analytic_options(options: JsValue) -> Result<CoreObserveOptions, JsValue> {
    let input: Option<ObserveOptionsInput> = crate::decode::from_value(options)
        .map_err(|e| type_error(&format!("invalid observe options: {e}")))?;
    if let Some(input) = &input {
        crate::error::reject_unused(
            "the analytic Sun and Moon",
            &[stated(
                "polarMotion",
                input
                    .polar_motion
                    .as_ref()
                    .map(|pole| [pole.xp_arcsec, pole.yp_arcsec]),
                &[[0.0; 2]],
            )],
        )?;
    }
    input.unwrap_or_default().to_core()
}

fn sun_or_moon(target: &str) -> Result<Target<'static>, JsValue> {
    match target {
        "sun" => Ok(Target::Sun),
        "moon" => Ok(Target::Moon),
        other => Err(type_error(&format!(
            "invalid target {other:?}: expected \"sun\" or \"moon\""
        ))),
    }
}

/// An observation under a UT1 rule.
fn observed(
    station: JsValue,
    epoch: &JsValue,
    target: Target<'_>,
    options: CoreObserveOptions,
    ut1: Option<String>,
) -> Result<Validated<CoreObservation>, JsValue> {
    let station = parse_station(station)?;
    let scales = epoch_arg(epoch, "epoch")?;
    with_ut1_validity(&scales, ut1_validity(ut1)?, |scales| {
        observe_with_time_scales(&station, scales, target, options)
    })
    .map_err(crate::astro_error::observe_error)
}

fn strict(observation: Validated<CoreObservation>) -> Result<JsValue, JsValue> {
    observation_to_js(observation.value)
}

fn validated(observation: Validated<CoreObservation>) -> Result<JsValue, JsValue> {
    validated_object(&observation_to_js(observation.value)?, observation.degraded)
}

fn spk_target(spk: &Spk, naif_id: f64) -> Result<Target<'_>, JsValue> {
    Ok(Target::Spk {
        kernel: spk.core(),
        naif_id: crate::error::i32_arg(naif_id, "naifId")?,
    })
}

fn barycentric_target<'a>(
    spk: &'a Spk,
    position_km: &[f64],
    velocity_km_s: &[f64],
) -> Result<Target<'a>, JsValue> {
    Ok(Target::BarycentricState {
        kernel: spk.core(),
        position_km: vec3_finite("positionKm", position_km)?,
        velocity_km_s: vec3_finite("velocityKmS", velocity_km_s)?,
    })
}

/// Observe `"sun"` or `"moon"` from a geodetic station.
#[wasm_bindgen(js_name = observe, unchecked_return_type = "ObserveResult")]
pub fn observe(
    #[wasm_bindgen(unchecked_param_type = "ObserveStation")] station: JsValue,
    #[wasm_bindgen(unchecked_param_type = "EpochInput")] epoch: &JsValue,
    target: &str,
    #[wasm_bindgen(unchecked_optional_param_type = "ObserveOptions | null")] options: JsValue,
) -> Result<JsValue, JsValue> {
    let options = parse_analytic_options(options)?;
    strict(observed(
        station,
        epoch,
        sun_or_moon(target)?,
        options,
        None,
    )?)
}

/// [`observe`] under a UT1 validity policy: `"strict"` (the default) refuses
/// an epoch outside the UT1 table, `"permissive"` accepts it. Returns
/// `{ value, ut1Degraded }` with `value` the `observe` result.
#[wasm_bindgen(js_name = observeWithValidity, unchecked_return_type = "Ut1Validated<ObserveResult>")]
pub fn observe_with_validity(
    #[wasm_bindgen(unchecked_param_type = "ObserveStation")] station: JsValue,
    #[wasm_bindgen(unchecked_param_type = "EpochInput")] epoch: &JsValue,
    target: &str,
    #[wasm_bindgen(unchecked_optional_param_type = "ObserveOptions | null")] options: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "string | null")] ut1: Option<String>,
) -> Result<JsValue, JsValue> {
    let options = parse_analytic_options(options)?;
    validated(observed(
        station,
        epoch,
        sun_or_moon(target)?,
        options,
        ut1,
    )?)
}

/// Observe an SPK target body by NAIF id. The options default to the full chain.
#[wasm_bindgen(js_name = observeSpkBody, unchecked_return_type = "ObserveResult")]
pub fn observe_spk_body(
    #[wasm_bindgen(unchecked_param_type = "ObserveStation")] station: JsValue,
    #[wasm_bindgen(unchecked_param_type = "EpochInput")] epoch: &JsValue,
    spk: &Spk,
    naif_id: f64,
    #[wasm_bindgen(unchecked_optional_param_type = "ObserveOptions | null")] options: JsValue,
) -> Result<JsValue, JsValue> {
    let options = parse_options(options)?;
    strict(observed(
        station,
        epoch,
        spk_target(spk, naif_id)?,
        options,
        None,
    )?)
}

/// [`observeSpkBody`] under a UT1 validity policy, as [`observeWithValidity`].
#[wasm_bindgen(js_name = observeSpkBodyWithValidity, unchecked_return_type = "Ut1Validated<ObserveResult>")]
pub fn observe_spk_body_with_validity(
    #[wasm_bindgen(unchecked_param_type = "ObserveStation")] station: JsValue,
    #[wasm_bindgen(unchecked_param_type = "EpochInput")] epoch: &JsValue,
    spk: &Spk,
    naif_id: f64,
    #[wasm_bindgen(unchecked_optional_param_type = "string | null")] ut1: Option<String>,
    #[wasm_bindgen(unchecked_optional_param_type = "ObserveOptions | null")] options: JsValue,
) -> Result<JsValue, JsValue> {
    let options = parse_options(options)?;
    validated(observed(
        station,
        epoch,
        spk_target(spk, naif_id)?,
        options,
        ut1,
    )?)
}

/// Observe a caller-supplied SSB-centered target state using an SPK for Earth and Sun.
#[wasm_bindgen(js_name = observeBarycentricState, unchecked_return_type = "ObserveResult")]
pub fn observe_barycentric_state(
    #[wasm_bindgen(unchecked_param_type = "ObserveStation")] station: JsValue,
    #[wasm_bindgen(unchecked_param_type = "EpochInput")] epoch: &JsValue,
    spk: &Spk,
    position_km: &[f64],
    velocity_km_s: &[f64],
    #[wasm_bindgen(unchecked_optional_param_type = "ObserveOptions | null")] options: JsValue,
) -> Result<JsValue, JsValue> {
    let target = barycentric_target(spk, position_km, velocity_km_s)?;
    strict(observed(
        station,
        epoch,
        target,
        parse_options(options)?,
        None,
    )?)
}

/// [`observeBarycentricState`] under a UT1 validity policy, as [`observeWithValidity`].
#[wasm_bindgen(js_name = observeBarycentricStateWithValidity, unchecked_return_type = "Ut1Validated<ObserveResult>")]
pub fn observe_barycentric_state_with_validity(
    #[wasm_bindgen(unchecked_param_type = "ObserveStation")] station: JsValue,
    #[wasm_bindgen(unchecked_param_type = "EpochInput")] epoch: &JsValue,
    spk: &Spk,
    position_km: &[f64],
    velocity_km_s: &[f64],
    #[wasm_bindgen(unchecked_optional_param_type = "string | null")] ut1: Option<String>,
    #[wasm_bindgen(unchecked_optional_param_type = "ObserveOptions | null")] options: JsValue,
) -> Result<JsValue, JsValue> {
    let target = barycentric_target(spk, position_km, velocity_km_s)?;
    validated(observed(
        station,
        epoch,
        target,
        parse_options(options)?,
        ut1,
    )?)
}
