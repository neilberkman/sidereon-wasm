//! Direct broadcast ionosphere models: GPS Klobuchar and Galileo NeQuick-G.
//!
//! Thin wrapper over `sidereon_core::atmosphere::ionosphere`. The model kernels
//! (the Klobuchar L1 polynomial and frequency scaling, and the Galileo
//! coefficient-driven NeQuick-G correction) live in the crate; this layer only
//! assembles the coefficient structs, builds the receiver geodetic and the epoch
//! (the epoch via the core `instant_from_calendar` function, so no date arithmetic
//! lives here), and returns the engine's positive-metre delay. The IONEX
//! vertical-TEC grid product and its slant delay are wrapped separately in
//! [`crate::ionex`].

use std::f64::consts::PI;

use serde::de::{Error as _, IgnoredAny};
use serde::{Deserialize, Deserializer};
use wasm_bindgen::prelude::*;

use sidereon_core::atmosphere::ionosphere::{
    galileo_effective_ionisation_level as core_effective_ionisation_level, ionosphere_delay,
    klobuchar_native, nequick_g_delay_m_with_arithmetic, nequick_g_stec_tecu_with_arithmetic,
    GalileoNequickCoeffs, IonoModel, KlobucharParams, NequickGArithmetic, NequickGRayEval,
};
use sidereon_core::Wgs84Geodetic;

use crate::error::{engine_error, range_error, type_error};
use crate::marshal::{instant_from_civil_fields, time_input_error};

/// pi/180 as a single rounded constant, matching the engine's other bindings.
const DEG_TO_RAD: f64 = PI / 180.0;

/// Read a length-4 coefficient row, rejecting a wrong length (`TypeError`).
fn coeffs4(name: &str, values: &[f64]) -> Result<[f64; 4], JsValue> {
    if values.len() != 4 {
        return Err(type_error(&format!(
            "{name} must have length 4, got {}",
            values.len()
        )));
    }
    Ok([values[0], values[1], values[2], values[3]])
}

/// GPS broadcast Klobuchar ionospheric group delay in the model's native units
/// (positive metres).
///
/// `alpha` and `beta` are the eight transmitted GPS Klobuchar coefficients, each
/// a length-4 `Float64Array` (`a0..a3`, `b0..b3`). Receiver latitude/longitude
/// and satellite azimuth/elevation are degrees (latitude positive north,
/// longitude positive east, azimuth clockwise from north). `tGpsS` is the GPS
/// second-of-day in `[0, 86400)`. `frequencyHz` is the carrier the dispersive
/// delay is reported on; the model evaluates the L1 delay and scales it by the
/// dispersive `(f_l1 / f)^2` factor. Delegates to
/// `sidereon_core::atmosphere::ionosphere::klobuchar_native`. Throws an `Error`
/// on an out-of-domain coefficient, angle, time, or frequency.
#[wasm_bindgen(js_name = klobucharDelay)]
#[allow(clippy::too_many_arguments)]
pub fn klobuchar_delay(
    alpha: &[f64],
    beta: &[f64],
    lat_deg: f64,
    lon_deg: f64,
    azimuth_deg: f64,
    elevation_deg: f64,
    t_gps_s: f64,
    frequency_hz: f64,
) -> Result<f64, JsValue> {
    let params = KlobucharParams {
        alpha: coeffs4("alpha", alpha)?,
        beta: coeffs4("beta", beta)?,
    };
    klobuchar_native(
        &params,
        lat_deg,
        lon_deg,
        azimuth_deg,
        elevation_deg,
        t_gps_s,
        frequency_hz,
    )
    .map_err(engine_error)
}

#[wasm_bindgen(typescript_custom_section)]
const TS_BROADCAST_IONOSPHERE: &str = r#"
/** The coefficients that a navigation message states for a model of the ionosphere. */
export type BroadcastIonosphereModel =
  | { kind: "klobuchar"; alpha: ArrayLike<number>; beta: ArrayLike<number> }
  | { kind: "galileoNequickG"; ai0: number; ai1: number; ai2: number };
"#;

#[derive(serde::Deserialize)]
struct BroadcastModelInput {
    kind: String,
    alpha: Option<Vec<f64>>,
    beta: Option<Vec<f64>>,
    ai0: Option<f64>,
    ai1: Option<f64>,
    ai2: Option<f64>,
}

impl BroadcastModelInput {
    fn to_core(&self) -> Result<IonoModel, JsValue> {
        let kind = &self.kind;
        let series = [
            ("alpha", self.alpha.is_some()),
            ("beta", self.beta.is_some()),
        ];
        let levels = [
            ("ai0", self.ai0.is_some()),
            ("ai1", self.ai1.is_some()),
            ("ai2", self.ai2.is_some()),
        ];
        let (own, others): (&[_], &[_]) = match kind.as_str() {
            "klobuchar" => (&series, &levels),
            "galileoNequickG" => (&levels, &series),
            _ => {
                return Err(type_error(
                    "model.kind must be \"klobuchar\" or \"galileoNequickG\"",
                ))
            }
        };
        if let Some((name, _)) = own.iter().find(|(_, stated)| !stated) {
            return Err(type_error(&format!("model.{name} is required for {kind}")));
        }
        if let Some((name, _)) = others.iter().find(|(_, stated)| *stated) {
            return Err(type_error(&format!(
                "model.{name} has no effect for {kind}"
            )));
        }
        Ok(
            match (&self.alpha, &self.beta, self.ai0, self.ai1, self.ai2) {
                (Some(alpha), Some(beta), ..) => IonoModel::Klobuchar(KlobucharParams {
                    alpha: coeffs4("alpha", alpha)?,
                    beta: coeffs4("beta", beta)?,
                }),
                (_, _, ai0, ai1, ai2) => IonoModel::GalileoNequickG(GalileoNequickCoeffs {
                    ai0: ai0.unwrap_or_default(),
                    ai1: ai1.unwrap_or_default(),
                    ai2: ai2.unwrap_or_default(),
                }),
            },
        )
    }
}

/// The delay of the ionosphere on a carrier by the model of a navigation message, in metres,
/// positive for a longer code range.
///
/// The angles are degrees, the azimuth from north to east. `epoch` is a `ClockInstant` in
/// any time scale; GPS time and Galileo time are taken from it. `"galileoNequickG"` is the
/// compact formula of `galileoNequickDelay`; `nequickGDelayM` has the full model along the
/// ray.
#[wasm_bindgen(js_name = broadcastIonosphereDelay)]
pub fn broadcast_ionosphere_delay(
    #[wasm_bindgen(unchecked_param_type = "BroadcastIonosphereModel")] model: JsValue,
    lat_deg: f64,
    lon_deg: f64,
    azimuth_deg: f64,
    elevation_deg: f64,
    epoch: &crate::rinex_clock::ClockInstant,
    frequency_hz: f64,
) -> Result<f64, JsValue> {
    let model: BroadcastModelInput = crate::decode::from_value(model)
        .map_err(|error| type_error(&format!("invalid model: {error}")))?;
    let model = model.to_core()?;
    let receiver = Wgs84Geodetic::new(lat_deg * DEG_TO_RAD, lon_deg * DEG_TO_RAD, 0.0)
        .map_err(engine_error)?;
    ionosphere_delay(
        receiver,
        elevation_deg * DEG_TO_RAD,
        azimuth_deg * DEG_TO_RAD,
        epoch.0,
        frequency_hz,
        &model,
    )
    .map_err(engine_error)
}

/// The effective ionisation level Az that the Galileo model takes from its broadcast
/// coefficients at a modified dip latitude, in solar flux units.
///
/// It is `ai0 + ai1 * mu + ai2 * mu^2` within 0 to 400, and 63.7 with three zero
/// coefficients. A value that is not finite and a latitude outside -90 to 90 degrees throw a
/// `RangeError`.
#[wasm_bindgen(js_name = galileoEffectiveIonisationLevel)]
pub fn galileo_effective_ionisation_level(
    ai0: f64,
    ai1: f64,
    ai2: f64,
    modified_dip_latitude_deg: f64,
) -> Result<f64, JsValue> {
    if ![ai0, ai1, ai2].iter().all(|value| value.is_finite()) {
        return Err(range_error("ai0, ai1 and ai2 must be finite"));
    }
    if !(-90.0..=90.0).contains(&modified_dip_latitude_deg) {
        return Err(range_error(
            "modifiedDipLatitudeDeg must be within -90 to 90",
        ));
    }
    Ok(core_effective_ionisation_level(
        &GalileoNequickCoeffs { ai0, ai1, ai2 },
        modified_dip_latitude_deg,
    ))
}

/// Galileo NeQuick-G single-frequency ionospheric group delay (positive metres).
///
/// `ai0`/`ai1`/`ai2` are the three Galileo broadcast NeQuick-G coefficients.
/// `latDeg`/`lonDeg` are the receiver geodetic coordinates, `azimuthDeg` /
/// `elevationDeg` the satellite topocentric angles (degrees). The receive epoch
/// is the civil time `year`/`month`/`day`/`hour`/`minute`/`second` in
/// `timeScale`, which has no default. It is converted to Galileo System Time, in
/// which the model takes the date and the second of the day. `frequencyHz` is the
/// reporting carrier. Delegates to
/// `sidereon_core::atmosphere::ionosphere::ionosphere_delay` with
/// `IonoModel::GalileoNequickG`, which dispatches to the Galileo arm. Throws an
/// `Error` on an out-of-domain input.
#[wasm_bindgen(js_name = galileoNequickDelay)]
#[allow(clippy::too_many_arguments)]
pub fn galileo_nequick_delay(
    ai0: f64,
    ai1: f64,
    ai2: f64,
    lat_deg: f64,
    lon_deg: f64,
    azimuth_deg: f64,
    elevation_deg: f64,
    year: f64,
    month: f64,
    day: f64,
    hour: f64,
    minute: f64,
    second: f64,
    #[wasm_bindgen(unchecked_param_type = "TimeScale")] time_scale: f64,
    frequency_hz: f64,
) -> Result<f64, JsValue> {
    let scale = crate::frames::parse_time_scale_arg(time_scale, "timeScale")?;
    let year = crate::error::i32_arg(year, "year")?;
    let month = crate::error::i32_arg(month, "month")?;
    let day = crate::error::i32_arg(day, "day")?;
    let hour = crate::error::i32_arg(hour, "hour")?;
    let minute = crate::error::i32_arg(minute, "minute")?;

    let receiver = Wgs84Geodetic::new(lat_deg * DEG_TO_RAD, lon_deg * DEG_TO_RAD, 0.0)
        .map_err(engine_error)?;
    let epoch = instant_from_civil_fields(scale, year, month, day, hour, minute, second).map_err(
        |error| {
            let error = time_input_error(error);
            let message = error.to_string();
            crate::tropo::time_model_error_with(error, "Error", &message)
        },
    )?;
    let model = IonoModel::GalileoNequickG(GalileoNequickCoeffs { ai0, ai1, ai2 });
    ionosphere_delay(
        receiver,
        elevation_deg * DEG_TO_RAD,
        azimuth_deg * DEG_TO_RAD,
        epoch,
        frequency_hz,
        &model,
    )
    .map_err(engine_error)
}

// --- NeQuick-G full three-dimensional slant model ---------------------------

/// The JS spelling of the core [`NequickGArithmetic`], shared by the direct
/// calls and every solve that can evaluate NeQuick-G.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum NequickGArithmeticInput {
    #[default]
    Exact,
    Fast,
}

impl From<NequickGArithmeticInput> for NequickGArithmetic {
    fn from(value: NequickGArithmeticInput) -> Self {
        match value {
            NequickGArithmeticInput::Exact => Self::Exact,
            NequickGArithmeticInput::Fast => Self::Fast,
        }
    }
}

/// Only the two strings name an arithmetic: the derived form of an enum would
/// also take an object with the name as its key.
impl<'de> Deserialize<'de> for NequickGArithmeticInput {
    fn deserialize<D: Deserializer<'de>>(value: D) -> Result<Self, D::Error> {
        match String::deserialize(value)?.as_str() {
            "exact" => Ok(Self::Exact),
            "fast" => Ok(Self::Fast),
            other => Err(D::Error::unknown_variant(other, &["exact", "fast"])),
        }
    }
}

/// The field of an options object that has no use for `nequickGArithmetic`:
/// the name is refused there, so that the choice is never dropped unseen.
#[derive(Clone, Copy, Default)]
pub(crate) struct MisplacedNequickGArithmetic;

const MISPLACED_NEQUICK_G_ARITHMETIC: &str =
    "nequickGArithmetic has no effect here; set it on the request of a solve that evaluates NeQuick-G";

impl<'de> Deserialize<'de> for MisplacedNequickGArithmetic {
    fn deserialize<D: Deserializer<'de>>(value: D) -> Result<Self, D::Error> {
        match Option::<IgnoredAny>::deserialize(value)? {
            None => Ok(Self),
            Some(_) => Err(D::Error::custom(MISPLACED_NEQUICK_G_ARITHMETIC)),
        }
    }
}

/// [`MisplacedNequickGArithmetic`] for an object that is read key by key.
pub(crate) fn refuse_misplaced_nequick_g_arithmetic(value: &JsValue) -> Result<(), JsValue> {
    if !value.is_object() {
        return Ok(());
    }
    let choice = js_sys::Reflect::get(value, &JsValue::from_str("nequickGArithmetic"))?;
    if choice.is_undefined() || choice.is_null() {
        return Ok(());
    }
    Err(type_error(MISPLACED_NEQUICK_G_ARITHMETIC))
}

/// An arithmetic given as `undefined` or `null` is the default one.
pub(crate) fn nequick_g_arithmetic_or_exact<'de, D: Deserializer<'de>>(
    value: D,
) -> Result<NequickGArithmeticInput, D::Error> {
    Ok(Option::deserialize(value)?.unwrap_or_default())
}

/// One receiver-to-satellite ray for the full NeQuick-G slant evaluation.
///
/// This is the JS object marshalled into `sidereon_core::atmosphere::ionosphere::
/// NequickGRayEval`. The three Galileo broadcast effective-ionisation
/// coefficients (`ai0`/`ai1`/`ai2`) are carried alongside the ray geometry and
/// epoch. Geodetic longitudes and latitudes are degrees; heights are metres
/// above the reference sphere. `month` is `1..=12` and `utcHours` is the UTC time
/// of day in `[0, 24]`. `nequickGArithmetic` is `"exact"` (default) or `"fast"`.
#[derive(Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
struct NequickGEvalInput {
    ai0: f64,
    ai1: f64,
    ai2: f64,
    month: u8,
    utc_hours: f64,
    station_lon_deg: f64,
    station_lat_deg: f64,
    station_height_m: f64,
    satellite_lon_deg: f64,
    satellite_lat_deg: f64,
    satellite_height_m: f64,
    #[serde(default, deserialize_with = "nequick_g_arithmetic_or_exact")]
    nequick_g_arithmetic: NequickGArithmeticInput,
}

impl NequickGEvalInput {
    fn split(&self) -> (GalileoNequickCoeffs, NequickGRayEval, NequickGArithmetic) {
        let coeffs = GalileoNequickCoeffs {
            ai0: self.ai0,
            ai1: self.ai1,
            ai2: self.ai2,
        };
        let ray = NequickGRayEval {
            month: self.month,
            utc_hours: self.utc_hours,
            station_lon_deg: self.station_lon_deg,
            station_lat_deg: self.station_lat_deg,
            station_height_m: self.station_height_m,
            satellite_lon_deg: self.satellite_lon_deg,
            satellite_lat_deg: self.satellite_lat_deg,
            satellite_height_m: self.satellite_height_m,
        };
        (coeffs, ray, self.nequick_g_arithmetic.into())
    }
}

fn nequick_g_eval(
    eval: JsValue,
) -> Result<(GalileoNequickCoeffs, NequickGRayEval, NequickGArithmetic), JsValue> {
    let input: NequickGEvalInput = crate::decode::from_value(eval)
        .map_err(|e| type_error(&format!("invalid NeQuick-G evaluation: {e}")))?;
    Ok(input.split())
}

/// Full NeQuick-G slant total electron content along the ray, in TECU.
///
/// Unlike the compact broadcast-driven [`galileo_nequick_delay`], this evaluates
/// the complete three-dimensional NeQuick 2 electron-density profiler integrated
/// along the receiver-to-satellite ray with the reference adaptive
/// Gauss-Kronrod quadrature. `eval` is a plain object; see the `NequickGEval`
/// TypeScript type.
///
/// By default the result is the exact value of the model's equations for the
/// given numbers, rounded once. `eval.nequickGArithmetic: "fast"` evaluates them
/// in double arithmetic, in about half of the time; see the `NequickGArithmetic`
/// TypeScript type for its errors. Delegates to
/// `sidereon_core::atmosphere::ionosphere::nequick_g_stec_tecu_with_arithmetic`.
/// Throws a `TypeError` for a malformed object and an `Error` for an out-of-domain month,
/// UTC, latitude, or a geometrically invalid ray.
#[wasm_bindgen(js_name = nequickGStecTecu)]
pub fn nequick_g_stec_tecu_js(
    #[wasm_bindgen(unchecked_param_type = "NequickGEval")] eval: JsValue,
) -> Result<f64, JsValue> {
    let (coeffs, ray, arithmetic) = nequick_g_eval(eval)?;
    nequick_g_stec_tecu_with_arithmetic(&coeffs, &ray, arithmetic).map_err(engine_error)
}

/// Full NeQuick-G slant ionospheric group delay (positive metres) on
/// `frequencyHz`.
///
/// The slant TEC from [`nequick_g_stec_tecu_js`] mapped to a group delay with the
/// dispersive `40.3e16 / f^2` relation. `eval` is a plain object; see the
/// `NequickGEval` TypeScript type. By default the delay is formed from the exact
/// slant TEC and rounded once; `eval.nequickGArithmetic: "fast"` uses double
/// arithmetic. Delegates to
/// `sidereon_core::atmosphere::ionosphere::nequick_g_delay_m_with_arithmetic`. Throws a
/// `TypeError` for a malformed object and an `Error` for an out-of-domain input
/// or non-positive frequency.
#[wasm_bindgen(js_name = nequickGDelayM)]
pub fn nequick_g_delay_m_js(
    #[wasm_bindgen(unchecked_param_type = "NequickGEval")] eval: JsValue,
    frequency_hz: f64,
) -> Result<f64, JsValue> {
    let (coeffs, ray, arithmetic) = nequick_g_eval(eval)?;
    nequick_g_delay_m_with_arithmetic(&coeffs, &ray, frequency_hz, arithmetic).map_err(engine_error)
}
