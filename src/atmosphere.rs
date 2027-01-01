//! Neutral-atmosphere density (NRLMSISE-00).
//!
//! Thin wrapper over `sidereon_core::astro::atmosphere` (Picone, Hedin, Drob,
//! and Aikin 2002; Hedin 1987). The model evaluation, local-solar-time helper,
//! and default variation switches all live in the crate; this layer only
//! assembles the input struct and unpacks the result. The model runs under the
//! core default flags (metric output, daily Ap), or with switch 9 at -1 when
//! the caller supplies the 3-hour Ap history.

use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

use sidereon_core::astro::atmosphere::{
    gtd7d, local_solar_time, nrlmsise00_with_lst, ApArray, AtmosphereError, Flags, NrlmsiseInput,
    DEFAULT_AP, DEFAULT_F107, DEFAULT_F107A,
};

use crate::error::{error_with_detail, i32_arg, reject_unknown_keys, type_error};
use crate::satellite_events::read_f64_series;

fn atmosphere_error(error: AtmosphereError) -> JsValue {
    let detail = match error {
        AtmosphereError::MissingApArray => serde_json::json!({ "kind": "missingApArray" }),
        AtmosphereError::NonFiniteInput(field) => {
            serde_json::json!({ "kind": "nonFiniteInput", "field": field })
        }
        AtmosphereError::OutOfDomain(field) => {
            serde_json::json!({ "kind": "outOfDomain", "field": field })
        }
    };
    error_with_detail("Error", &error.to_string(), &detail)
}

/// The error of [`AtmosphereError::OutOfDomain`] with the limit in its message.
fn out_of_domain(field: &str, limit: &str) -> JsValue {
    error_with_detail(
        "Error",
        &format!("input out of domain: {field} {limit}"),
        &serde_json::json!({ "kind": "outOfDomain", "field": field }),
    )
}

/// Read `year` or `doy` without truncating it.
fn integer_input(value: f64, field: &'static str) -> Result<i32, JsValue> {
    if !value.is_finite() {
        return Err(atmosphere_error(AtmosphereError::NonFiniteInput(field)));
    }
    i32_arg(value, field).map_err(|_| out_of_domain(field, "must be a 32-bit integer"))
}

/// Read the 3-hour Ap history from an array or from the object that
/// `SpaceWeatherTable.apHistoryAt` returns. The core checks the values.
fn ap_array_input(value: JsValue) -> Result<Option<ApArray>, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(None);
    }
    let is_array =
        crate::decode::is_array(&value)? || value.is_instance_of::<js_sys::Float64Array>();
    let values = if value.is_object() && !is_array {
        reject_unknown_keys(
            &value,
            "apArray",
            &["ap", "class", "apDefaulted", "binsFromDailyAp"],
        )?;
        js_sys::Reflect::get(&value, &JsValue::from_str("ap"))
            .map_err(|_| type_error("could not read apArray.ap"))?
    } else {
        value
    };
    let values = read_f64_series(values, "apArray")?;
    ApArray::try_from(values.as_slice())
        .map(Some)
        .map_err(|_| out_of_domain("ap_array", "must hold seven values"))
}

/// Canonical quiet-Sun space-weather indices for NRLMSISE-00, mirrored from the
/// core so a JS caller can pass moderate-activity defaults to [`atmosphereDensity`]
/// without re-deriving the magic numbers.
#[wasm_bindgen]
pub struct SpaceWeatherDefaults;

#[wasm_bindgen]
impl SpaceWeatherDefaults {
    /// Daily F10.7 solar radio flux.
    #[wasm_bindgen(getter)]
    pub fn f107(&self) -> f64 {
        DEFAULT_F107
    }

    /// 81-day centred F10.7 average.
    #[wasm_bindgen(getter)]
    pub fn f107a(&self) -> f64 {
        DEFAULT_F107A
    }

    /// Daily magnetic Ap index.
    #[wasm_bindgen(getter)]
    pub fn ap(&self) -> f64 {
        DEFAULT_AP
    }
}

/// The canonical quiet-Sun space-weather defaults for NRLMSISE-00. Delegates to
/// `sidereon_core::astro::atmosphere::{DEFAULT_F107, DEFAULT_F107A, DEFAULT_AP}`.
#[wasm_bindgen(js_name = atmosphereSpaceWeatherDefaults)]
pub fn atmosphere_space_weather_defaults() -> SpaceWeatherDefaults {
    SpaceWeatherDefaults
}

/// Total mass density and temperature at altitude from NRLMSISE-00.
#[wasm_bindgen]
pub struct AtmosphereDensity {
    density_kg_m3: f64,
    temperature_k: f64,
}

#[wasm_bindgen]
impl AtmosphereDensity {
    /// Total mass density, kilograms per cubic metre.
    #[wasm_bindgen(getter, js_name = densityKgM3)]
    pub fn density_kg_m3(&self) -> f64 {
        self.density_kg_m3
    }

    /// Temperature at the requested altitude, kelvin.
    #[wasm_bindgen(getter, js_name = temperatureK)]
    pub fn temperature_k(&self) -> f64 {
        self.temperature_k
    }
}

/// Evaluate NRLMSISE-00 neutral-atmosphere density and temperature (Picone et
/// al. 2002; Hedin 1987).
///
/// `latDeg` / `lonDeg` are geodetic degrees (`latDeg` must lie in `[-90, 90]`),
/// `altKm` geodetic altitude in kilometres (`[0, 1000]`), `year` / `doy` the UT
/// year and day-of-year (integers, `doy` in `1..=366`), `sec` the UT
/// seconds-in-day, and `f107` / `f107a` / `ap` the non-negative finite
/// space-weather indices (daily F10.7, 81-day centred F10.7 average, and daily
/// magnetic Ap). The local solar time is derived in the core from `sec` and
/// `lonDeg`.
///
/// `apArray` is the optional 3-hour magnetic history: seven non-negative finite
/// Ap values in the order daily Ap; 3-hour Ap for the current time; 3-hour Ap
/// 3, 6 and 9 hours before; average of the eight 3-hour values from 12 to 33
/// hours before; average of the eight from 36 to 57 hours before. Pass the
/// result of `SpaceWeatherTable.apArrayAt` or `SpaceWeatherTable.apHistoryAt`,
/// or a number array. With it the density follows the six 3-hour values and
/// averages (`gtd7d` with metric output and switch 9 at -1); the daily values,
/// `ap` and the first of the seven, are checked but not used. Without it the
/// model uses `ap` alone.
///
/// Invalid values throw an `Error` with `detail = { kind, field }`: `kind` is
/// `"nonFiniteInput"` for a value that is not finite and `"outOfDomain"` for
/// one outside the limits above, for a fractional `year` or `doy`, for an
/// `apArray` (`field` `"ap_array"`) that does not hold seven values, and for a
/// result that is not finite. An `apArray` that is not an array of numbers
/// throws `TypeError`. Every finite result of the model is returned, a negative
/// density included.
#[wasm_bindgen(js_name = atmosphereDensity)]
#[allow(clippy::too_many_arguments)]
pub fn atmosphere_density(
    lat_deg: f64,
    lon_deg: f64,
    alt_km: f64,
    year: f64,
    doy: f64,
    sec: f64,
    f107: f64,
    f107a: f64,
    ap: f64,
    #[wasm_bindgen(
        unchecked_optional_param_type = "Float64Array | readonly number[] | SpaceWeatherApHistory | null"
    )]
    ap_array: JsValue,
) -> Result<AtmosphereDensity, JsValue> {
    let input = NrlmsiseInput {
        year: integer_input(year, "year")?,
        doy: integer_input(doy, "doy")?,
        sec,
        alt: alt_km,
        g_lat: lat_deg,
        g_long: lon_deg,
        lst: local_solar_time(sec, lon_deg),
        f107a,
        f107,
        ap,
        ap_array: ap_array_input(ap_array)?,
    };
    let output = if input.ap_array.is_some() {
        let mut switches = Flags::metric().switches;
        switches[9] = -1;
        gtd7d(&input, &Flags::new(switches))
    } else {
        nrlmsise00_with_lst(&input, None)
    }
    .map_err(atmosphere_error)?;
    Ok(AtmosphereDensity {
        density_kg_m3: output.density(),
        temperature_k: output.temperature_alt(),
    })
}

#[cfg(test)]
mod drift_tests {
    //! The exposed quiet-Sun space-weather defaults track the core
    //! `DEFAULT_F107` / `DEFAULT_F107A` / `DEFAULT_AP` constants, pinned to their
    //! documented moderate-activity values.
    use super::*;

    #[test]
    fn space_weather_defaults_track_core() {
        let d = SpaceWeatherDefaults;
        assert_eq!(d.f107(), DEFAULT_F107);
        assert_eq!(d.f107a(), DEFAULT_F107A);
        assert_eq!(d.ap(), DEFAULT_AP);
    }

    #[test]
    fn core_space_weather_constants_pinned() {
        assert_eq!(DEFAULT_F107, 150.0);
        assert_eq!(DEFAULT_F107A, 150.0);
        assert_eq!(DEFAULT_AP, 4.0);
    }
}
