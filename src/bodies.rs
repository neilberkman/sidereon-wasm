//! Bodies binding: analytic Sun and Moon positions over an epoch grid.
//!
//! Each epoch's precise time scales come from the
//! `UtcInstant::try_time_scales` path and the positions are exactly
//! `sun_moon_eci_at` / `sun_moon_ecef`, so the numbers are bit-identical to what
//! `sidereon-core` produces. The per-epoch loop runs inside Rust.

use wasm_bindgen::prelude::*;

use sidereon_core::astro::bodies::{
    sun_moon::sun_moon_ecef_with_polar_motion, sun_moon_ecef, sun_moon_eci_at,
    SunMoon as CoreSunMoon, SunMoonError,
};
use sidereon_core::astro::frames::transforms::PolarMotion;
use sidereon_core::astro::time::TimeScales as CoreTimeScales;

use crate::astro_error::sun_moon_error;
use crate::error::{type_error, ut1_validity, validated_object};
use crate::frames::{at_epochs, epoch_arg, polar_motion, polar_motions, scales_from_epochs};

/// A batch of Sun and Moon positions, one per epoch: flat row-major `sun` and
/// `moon` `Float64Array`s of length `3 * epochCount`, in **metres**.
///
/// The frame (geocentric ECI of date vs Earth-fixed ITRS/ECEF) is fixed by which
/// function produced this object: [`sunMoonEci`] or [`sunMoonEcef`].
#[wasm_bindgen]
pub struct SunMoon {
    sun: Vec<f64>,
    moon: Vec<f64>,
    frame: &'static str,
}

#[wasm_bindgen]
impl SunMoon {
    /// Sun positions, metres, flat row-major `(n, 3)`.
    #[wasm_bindgen(getter)]
    pub fn sun(&self) -> Vec<f64> {
        self.sun.clone()
    }

    /// Moon positions, metres, flat row-major `(n, 3)`.
    #[wasm_bindgen(getter)]
    pub fn moon(&self) -> Vec<f64> {
        self.moon.clone()
    }

    /// The frame these positions are in: `"eci"`, `"ecef"`, or `"gcrs"`.
    #[wasm_bindgen(getter)]
    pub fn frame(&self) -> String {
        self.frame.to_string()
    }

    /// Number of epochs in the batch.
    #[wasm_bindgen(getter, js_name = epochCount)]
    pub fn epoch_count(&self) -> usize {
        self.sun.len() / 3
    }
}

impl SunMoon {
    fn from_core(positions: &[CoreSunMoon], frame: &'static str) -> Self {
        Self {
            sun: positions.iter().flat_map(|bodies| bodies.sun).collect(),
            moon: positions.iter().flat_map(|bodies| bodies.moon).collect(),
            frame,
        }
    }
}

fn stated_epochs(epochs_unix_us: &[i64]) -> Result<Vec<CoreTimeScales>, JsValue> {
    if epochs_unix_us.is_empty() {
        return Err(type_error("epochsUnixUs must not be empty"));
    }
    scales_from_epochs(epochs_unix_us)
}

fn earth_fixed(
    scales: &CoreTimeScales,
    pole: Option<PolarMotion>,
) -> Result<CoreSunMoon, SunMoonError> {
    match pole {
        Some(pole) => sun_moon_ecef_with_polar_motion(scales, pole),
        None => sun_moon_ecef(scales),
    }
}

/// Analytic Sun and Moon positions in the geocentric ECI frame (mean equator and
/// equinox of date), metres, for a `BigInt64Array` of unix-microsecond epochs.
#[wasm_bindgen(js_name = sunMoonEci)]
pub fn sun_moon_eci(epochs_unix_us: &[i64]) -> Result<SunMoon, JsValue> {
    stated_epochs(epochs_unix_us)?
        .iter()
        .map(sun_moon_eci_at)
        .collect::<Result<Vec<_>, _>>()
        .map(|positions| SunMoon::from_core(&positions, "eci"))
        .map_err(sun_moon_error)
}

/// Analytic Sun and Moon positions in the geocentric ECI frame (mean equator and
/// equinox of date), metres, at one epoch.
#[wasm_bindgen(js_name = sunMoonEciAt)]
pub fn sun_moon_eci_at_epoch(
    #[wasm_bindgen(unchecked_param_type = "EpochInput")] epoch: &JsValue,
) -> Result<SunMoon, JsValue> {
    sun_moon_eci_at(&epoch_arg(epoch, "epoch")?)
        .map(|positions| SunMoon::from_core(&[positions], "eci"))
        .map_err(sun_moon_error)
}

/// Analytic Sun and Moon geocentric positions in the Earth-fixed ITRS (ECEF)
/// frame, metres, for a `BigInt64Array` of unix-microsecond epochs.
///
/// `polarMotion` is the pole of the Earth, one for all epochs or a list with one for each,
/// and zero where it is left out.
#[wasm_bindgen(js_name = sunMoonEcef)]
pub fn sun_moon_ecef_batch(
    epochs_unix_us: &[i64],
    #[wasm_bindgen(
        js_name = polarMotion,
        unchecked_optional_param_type = "PolarMotionInput | readonly PolarMotionInput[] | null"
    )]
    polar_motion: JsValue,
) -> Result<SunMoon, JsValue> {
    let scales = stated_epochs(epochs_unix_us)?;
    let poles = polar_motions(polar_motion, scales.len())?;
    scales
        .iter()
        .zip(poles)
        .map(|(scales, pole)| earth_fixed(scales, pole))
        .collect::<Result<Vec<_>, _>>()
        .map(|positions| SunMoon::from_core(&positions, "ecef"))
        .map_err(sun_moon_error)
}

/// [`sunMoonEcef`] under a UT1 validity policy: `"strict"` (the default) refuses an epoch
/// outside the UT1 table, `"permissive"` accepts it. Returns `{ value, ut1Degraded }`.
#[wasm_bindgen(js_name = sunMoonEcefWithValidity, unchecked_return_type = "Ut1Validated<SunMoon>")]
pub fn sun_moon_ecef_with_validity(
    epochs_unix_us: &[i64],
    #[wasm_bindgen(unchecked_optional_param_type = "Ut1Validity | null")] ut1: Option<String>,
    #[wasm_bindgen(
        js_name = polarMotion,
        unchecked_optional_param_type = "PolarMotionInput | readonly PolarMotionInput[] | null"
    )]
    polar_motion: JsValue,
) -> Result<JsValue, JsValue> {
    let mode = ut1_validity(ut1)?;
    let scales = stated_epochs(epochs_unix_us)?;
    let poles = polar_motions(polar_motion, scales.len())?;
    let (positions, degraded) = at_epochs(&scales, mode, |index, scales| {
        earth_fixed(scales, poles[index])
    })
    .map_err(sun_moon_error)?;
    validated_object(&SunMoon::from_core(&positions, "ecef").into(), degraded)
}

/// Analytic Sun and Moon geocentric positions in the Earth-fixed ITRS (ECEF) frame, metres,
/// at one epoch, with zero polar motion unless it is stated.
#[wasm_bindgen(js_name = sunMoonEcefAt)]
pub fn sun_moon_ecef_at_epoch(
    #[wasm_bindgen(unchecked_param_type = "EpochInput")] epoch: &JsValue,
    #[wasm_bindgen(
        js_name = polarMotion,
        unchecked_optional_param_type = "PolarMotionInput | null"
    )]
    pole: JsValue,
) -> Result<SunMoon, JsValue> {
    earth_fixed(&epoch_arg(epoch, "epoch")?, polar_motion(pole)?)
        .map(|positions| SunMoon::from_core(&[positions], "ecef"))
        .map_err(sun_moon_error)
}

impl SunMoon {
    pub(crate) fn geocentric(positions: sidereon_core::astro::bodies::SunMoon) -> Self {
        Self {
            sun: positions.sun.to_vec(),
            moon: positions.moon.to_vec(),
            frame: "gcrs",
        }
    }
}

/// Analytic GCRS Sun and Moon positions in metres at TT centuries from J2000.
#[wasm_bindgen(js_name = sunMoonGcrs)]
pub fn sun_moon_gcrs(tt_centuries: f64) -> Result<SunMoon, JsValue> {
    sidereon_core::astro::bodies::sun_moon::sun_moon_gcrs(tt_centuries)
        .map(SunMoon::geocentric)
        .map_err(sun_moon_error)
}

/// Analytic GCRS Sun and Moon positions in metres at one epoch.
#[wasm_bindgen(js_name = sunMoonGcrsAt)]
pub fn sun_moon_gcrs_at(
    #[wasm_bindgen(unchecked_param_type = "EpochInput")] epoch: &JsValue,
) -> Result<SunMoon, JsValue> {
    sidereon_core::astro::bodies::sun_moon::sun_moon_gcrs_at(&epoch_arg(epoch, "epoch")?)
        .map(SunMoon::geocentric)
        .map_err(sun_moon_error)
}

/// Analytic GCRS Sun and Moon positions in metres at TDB seconds from J2000.
#[wasm_bindgen(js_name = sunMoonGcrsAtTdbSeconds)]
pub fn sun_moon_gcrs_at_tdb_seconds(epoch_tdb_seconds: f64) -> Result<SunMoon, JsValue> {
    sidereon_core::astro::bodies::sun_moon::sun_moon_gcrs_at_tdb_seconds(epoch_tdb_seconds)
        .map(SunMoon::geocentric)
        .map_err(sun_moon_error)
}
