//! Standalone tropospheric delay: Saastamoinen zenith delays, Niell mapping
//! factors, and the composed slant delay.
//!
//! Every number is produced by `sidereon_core::atmosphere::troposphere`
//! (`tropo_zenith` / `tropo_mapping` / `tropo_slant`); no formula lives here.
//! Latitude, longitude, and elevation arrive in degrees and are converted with a
//! single multiply by the precomputed `PI / 180` constant (one rounding), the
//! same conversion the Elixir/Python bindings use, so the results are bit-exact
//! across bindings. Height is the WGS84 ellipsoidal height in metres; the epoch
//! is a split Julian date (`jdWhole` + `jdFraction`) used for the Niell seasonal
//! day-of-year term.

use serde::Deserialize;
use wasm_bindgen::prelude::*;

use sidereon_core::astro::time::{
    instant_from_julian_date_split, Instant, TimeModelError, TimeScale,
};
use sidereon_core::atmosphere::troposphere::{
    tropo_mapping, tropo_mapping_at_rtklib_epoch, tropo_slant, tropo_slant_at_rtklib_epoch,
    tropo_zenith, tropo_zwd_delay_xyz as core_tropo_zwd_delay_xyz,
    zwd_zenith_wet_delay as core_zwd_zenith_wet_delay, AltitudeClamp, MappingModel, Met,
    TropoModel, ZwdEpoch, ZwdProfile, ZwdSlantOptions,
};
use sidereon_core::{Error as CoreError, FrameValueError, Wgs84Geodetic};

use crate::core_error::CoreErrorDetail;
use crate::error::{
    error_with_detail, range_error, reject_unknown_keys, require_finite, type_error, u16_arg,
};
use crate::marshal::vec3;

/// One rounding, matching the core/Python `math.radians` and Elixir's constant.
const DEG_TO_RAD: f64 = core::f64::consts::PI / 180.0;

fn deg_to_rad(deg: f64) -> f64 {
    deg * DEG_TO_RAD
}

fn tropo_error(error: CoreError) -> JsValue {
    let name = if matches!(&error, CoreError::InvalidInput(_)) {
        "RangeError"
    } else {
        "Error"
    };
    let message = error.to_string();
    let detail = CoreErrorDetail::from(&error);
    error_with_detail(name, &message, &detail)
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct TroposphereInputErrorDetail<'a> {
    family: &'static str,
    kind: &'static str,
    message: String,
    field: &'a str,
    reason: &'a str,
}

fn frame_value_error(error: FrameValueError) -> JsValue {
    let message = error.to_string();
    match error {
        FrameValueError::InvalidInput { field, reason } => error_with_detail(
            "RangeError",
            &message,
            &TroposphereInputErrorDetail {
                family: "FrameValueError",
                kind: "FRAME_VALUE_INVALID_INPUT",
                message: message.clone(),
                field,
                reason,
            },
        ),
    }
}

pub(crate) fn time_model_error(error: TimeModelError) -> JsValue {
    let message = error.to_string();
    time_model_error_with(error, "RangeError", &message)
}

pub(crate) fn time_model_error_with(
    error: TimeModelError,
    js_error_name: &str,
    message: &str,
) -> JsValue {
    match error {
        TimeModelError::InvalidInput { field, reason } => error_with_detail(
            js_error_name,
            message,
            &TroposphereInputErrorDetail {
                family: "TimeModelError",
                kind: "TIME_MODEL_INVALID_INPUT",
                message: error.to_string(),
                field,
                reason,
            },
        ),
    }
}

#[wasm_bindgen(typescript_custom_section)]
const TROPOSPHERE_ERROR_TYPES: &'static str = r#"
/** An Error thrown by troposphere APIs with the complete refusal attached. */
export interface TroposphereCoreError extends Error {
  readonly detail: CoreErrorDetail | TroposphereFrameValueErrorDetail | TimeModelCoreErrorDetail;
}
export interface TimeModelCoreErrorDetail {
  readonly family: "TimeModelError";
  readonly kind: "TIME_MODEL_INVALID_INPUT";
  readonly message: string;
  readonly field: string;
  readonly reason: string;
}
export interface TroposphereFrameValueErrorDetail {
  readonly family: "FrameValueError";
  readonly kind: "FRAME_VALUE_INVALID_INPUT";
  readonly message: string;
  readonly field: string;
  readonly reason: string;
}
export interface TroposphereTimeModelErrorDetail extends TimeModelCoreErrorDetail {}

/** Altitude clamp interval applied before evaluating an exponential ZWD wet profile. */
export interface ZwdAltitudeClampInput {
  minM?: number | null;
  maxM?: number | null;
}

/** Exponential zenith wet-delay profile for `TropoModel::ZwdAltitudeScaled` and ZWD helpers. */
export interface ZwdProfileInput {
  altitudeClamp?: ZwdAltitudeClampInput | null;
  seaLevelZenithWetDelayM?: number | null;
  wetScaleHeightM?: number | null;
}

/** Zenith tropospheric delay model selector. Defaults to `"saastamoinen"`. */
export type TropoModelInput =
  | "saastamoinen"
  | "zwdAltitudeScaled"
  | "zwd_altitude_scaled"
  | { kind: "saastamoinen" }
  | { kind: "zwdAltitudeScaled" | "zwd_altitude_scaled"; profile?: ZwdProfileInput | null };

/** Tropospheric mapping-function selector. Defaults to `"niell"`. */
export type MappingModelInput =
  | "niell"
  | { kind: "niell" }
  | { kind: "vmf1"; ah: number; aw: number };

/** Time input for the XYZ ZWD slant-delay helper (`dayOfYear` in `1..=366`). */
export interface ZwdEpochInput {
  dayOfYear: number;
  unixNanos?: number | bigint | null;
}

/** Options controlling `tropoZwdDelayXyz`. */
export interface ZwdSlantOptionsInput {
  epoch: ZwdEpochInput;
  profile?: ZwdProfileInput | null;
}
"#;

const MET_KEYS: &[&str] = &["pressureHpa", "temperatureK", "relativeHumidity"];
const ZWD_CLAMP_KEYS: &[&str] = &["minM", "maxM"];
const ZWD_PROFILE_KEYS: &[&str] = &[
    "altitudeClamp",
    "seaLevelZenithWetDelayM",
    "wetScaleHeightM",
];
const ZWD_EPOCH_KEYS: &[&str] = &["dayOfYear", "unixNanos"];
const ZWD_SLANT_OPTIONS_KEYS: &[&str] = &["epoch", "profile"];

/// Surface meteorology: `{ pressureHpa, temperatureK, relativeHumidity }`.
/// Pressure in hectopascals, temperature in kelvin, humidity a `[0, 1]` fraction.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MetInput {
    pressure_hpa: f64,
    temperature_k: f64,
    relative_humidity: f64,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct ZwdAltitudeClampInput {
    min_m: Option<f64>,
    max_m: Option<f64>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct ZwdProfileInput {
    altitude_clamp: Option<ZwdAltitudeClampInput>,
    sea_level_zenith_wet_delay_m: Option<f64>,
    wet_scale_height_m: Option<f64>,
}

pub(crate) fn met_from_js(met: JsValue) -> Result<Met, JsValue> {
    reject_unknown_keys(&met, "meteorology", MET_KEYS)?;
    let input: MetInput = crate::decode::part_from_value(met)
        .map_err(|e| type_error(&format!("invalid meteorology: {e}")))?;
    Met::new(
        input.pressure_hpa,
        input.temperature_k,
        input.relative_humidity,
    )
    .map_err(tropo_error)
}

fn parse_zwd_profile(value: &JsValue) -> Result<ZwdProfile, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(ZwdProfile::default());
    }
    reject_unknown_keys(value, "ZwdProfile", ZWD_PROFILE_KEYS)?;
    let clamp_val = js_sys::Reflect::get(value, &JsValue::from_str("altitudeClamp"))?;
    if !clamp_val.is_undefined() && !clamp_val.is_null() {
        reject_unknown_keys(&clamp_val, "ZwdAltitudeClamp", ZWD_CLAMP_KEYS)?;
    }
    let input: ZwdProfileInput = crate::decode::part_from_value(value.clone())
        .map_err(|e| type_error(&format!("invalid ZwdProfile: {e}")))?;
    let defaults = ZwdProfile::default();
    let altitude_clamp = match input.altitude_clamp {
        Some(clamp) => AltitudeClamp {
            min_m: clamp.min_m.unwrap_or(defaults.altitude_clamp.min_m),
            max_m: clamp.max_m.unwrap_or(defaults.altitude_clamp.max_m),
        },
        None => defaults.altitude_clamp,
    };
    Ok(ZwdProfile {
        altitude_clamp,
        sea_level_zenith_wet_delay_m: input
            .sea_level_zenith_wet_delay_m
            .unwrap_or(defaults.sea_level_zenith_wet_delay_m),
        wet_scale_height_m: input
            .wet_scale_height_m
            .unwrap_or(defaults.wet_scale_height_m),
    })
}

fn parse_tropo_model(value: JsValue) -> Result<TropoModel, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(TropoModel::Saastamoinen);
    }
    if let Some(label) = value.as_string() {
        return match label.as_str() {
            "saastamoinen" => Ok(TropoModel::Saastamoinen),
            "zwdAltitudeScaled" | "zwd_altitude_scaled" => {
                Ok(TropoModel::ZwdAltitudeScaled(ZwdProfile::default()))
            }
            other => Err(type_error(&format!(
                "invalid TropoModel {other:?}: expected \"saastamoinen\" or \"zwdAltitudeScaled\""
            ))),
        };
    }
    if !value.is_object() || crate::decode::is_array(&value)? {
        return Err(type_error(
            "TropoModel must be \"saastamoinen\", \"zwdAltitudeScaled\", or a tagged object",
        ));
    }
    let kind_val = js_sys::Reflect::get(&value, &JsValue::from_str("kind"))?;
    let kind = kind_val.as_string().ok_or_else(|| {
        type_error("TropoModel.kind must be \"saastamoinen\" or \"zwdAltitudeScaled\"")
    })?;
    match kind.as_str() {
        "saastamoinen" => {
            reject_unknown_keys(&value, "TropoModel", &["kind"])?;
            Ok(TropoModel::Saastamoinen)
        }
        "zwdAltitudeScaled" | "zwd_altitude_scaled" => {
            reject_unknown_keys(&value, "TropoModel", &["kind", "profile"])?;
            let profile_val = js_sys::Reflect::get(&value, &JsValue::from_str("profile"))?;
            Ok(TropoModel::ZwdAltitudeScaled(parse_zwd_profile(
                &profile_val,
            )?))
        }
        other => Err(type_error(&format!(
            "invalid TropoModel.kind {other:?}: expected \"saastamoinen\" or \"zwdAltitudeScaled\""
        ))),
    }
}

pub(crate) fn parse_mapping_model(value: JsValue) -> Result<MappingModel, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(MappingModel::Niell);
    }
    if let Some(label) = value.as_string() {
        return match label.as_str() {
            "niell" => Ok(MappingModel::Niell),
            other => Err(type_error(&format!(
                "invalid MappingModel {other:?}: expected \"niell\" or {{ kind: \"vmf1\", ah, aw }}"
            ))),
        };
    }
    if !value.is_object() || crate::decode::is_array(&value)? {
        return Err(type_error(
            "MappingModel must be \"niell\" or a tagged object",
        ));
    }
    let kind_val = js_sys::Reflect::get(&value, &JsValue::from_str("kind"))?;
    let kind = kind_val
        .as_string()
        .ok_or_else(|| type_error("MappingModel.kind must be \"niell\" or \"vmf1\""))?;
    match kind.as_str() {
        "niell" => {
            reject_unknown_keys(&value, "MappingModel", &["kind"])?;
            Ok(MappingModel::Niell)
        }
        "vmf1" => {
            reject_unknown_keys(&value, "MappingModel", &["kind", "ah", "aw"])?;
            let ah_val = js_sys::Reflect::get(&value, &JsValue::from_str("ah"))?;
            let aw_val = js_sys::Reflect::get(&value, &JsValue::from_str("aw"))?;
            let ah = ah_val
                .as_f64()
                .ok_or_else(|| type_error("MappingModel.ah must be a number"))?;
            let aw = aw_val
                .as_f64()
                .ok_or_else(|| type_error("MappingModel.aw must be a number"))?;
            Ok(MappingModel::Vmf1 { ah, aw })
        }
        other => Err(type_error(&format!(
            "invalid MappingModel.kind {other:?}: expected \"niell\" or \"vmf1\""
        ))),
    }
}

fn parse_unix_nanos_i64(value: &JsValue) -> Result<i64, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(0);
    }
    if value.is_bigint() {
        let bi: js_sys::BigInt = value.clone().unchecked_into();
        return i64::try_from(bi)
            .map_err(|_| range_error("epoch.unixNanos must fit in a signed 64-bit integer"));
    }
    let Some(num) = value.as_f64() else {
        return Err(type_error(
            "epoch.unixNanos must be an integer number or BigInt",
        ));
    };
    const MAX_SAFE_INT: f64 = 9_007_199_254_740_991.0;
    if !num.is_finite() || num.fract() != 0.0 || !(-MAX_SAFE_INT..=MAX_SAFE_INT).contains(&num) {
        return Err(range_error(
            "epoch.unixNanos must be a finite safe integer (use BigInt for values beyond 2^53 - 1)",
        ));
    }
    Ok(num as i64)
}

fn parse_zwd_slant_options(value: JsValue) -> Result<ZwdSlantOptions, JsValue> {
    reject_unknown_keys(&value, "ZwdSlantOptions", ZWD_SLANT_OPTIONS_KEYS)?;
    let epoch_val = js_sys::Reflect::get(&value, &JsValue::from_str("epoch"))?;
    reject_unknown_keys(&epoch_val, "ZwdEpoch", ZWD_EPOCH_KEYS)?;
    let doy_val = js_sys::Reflect::get(&epoch_val, &JsValue::from_str("dayOfYear"))?;
    let doy_f64 = doy_val
        .as_f64()
        .ok_or_else(|| type_error("epoch.dayOfYear must be a number"))?;
    let day_of_year = u16_arg(doy_f64, "epoch.dayOfYear")?;
    let nanos_val = js_sys::Reflect::get(&epoch_val, &JsValue::from_str("unixNanos"))?;
    let unix_nanos = parse_unix_nanos_i64(&nanos_val)?;
    let epoch = ZwdEpoch::new(unix_nanos, day_of_year).map_err(tropo_error)?;
    let profile_val = js_sys::Reflect::get(&value, &JsValue::from_str("profile"))?;
    let profile = parse_zwd_profile(&profile_val)?;
    ZwdSlantOptions::new(epoch, profile).map_err(tropo_error)
}

fn receiver(lat_deg: f64, lon_deg: f64, height_m: f64) -> Result<Wgs84Geodetic, JsValue> {
    Wgs84Geodetic::new(deg_to_rad(lat_deg), deg_to_rad(lon_deg), height_m)
        .map_err(frame_value_error)
}

fn epoch(jd_whole: f64, jd_fraction: f64) -> Result<Instant, JsValue> {
    instant_from_julian_date_split(TimeScale::Gpst, jd_whole, jd_fraction)
        .map_err(|error| time_model_error(crate::marshal::time_input_error(error)))
}

/// Zenith hydrostatic and wet tropospheric delays, positive metres.
#[wasm_bindgen]
pub struct ZenithDelay {
    dry_m: f64,
    wet_m: f64,
}

#[wasm_bindgen]
impl ZenithDelay {
    /// Zenith hydrostatic (dry) delay, positive metres.
    #[wasm_bindgen(getter, js_name = dryM)]
    pub fn dry_m(&self) -> f64 {
        self.dry_m
    }

    /// Zenith wet delay, positive metres.
    #[wasm_bindgen(getter, js_name = wetM)]
    pub fn wet_m(&self) -> f64 {
        self.wet_m
    }
}

/// Niell hydrostatic and wet mapping factors, dimensionless.
#[wasm_bindgen]
pub struct MappingFactors {
    dry: f64,
    wet: f64,
}

#[wasm_bindgen]
impl MappingFactors {
    /// Hydrostatic mapping factor (includes the height correction).
    #[wasm_bindgen(getter)]
    pub fn dry(&self) -> f64 {
        self.dry
    }

    /// Wet mapping factor.
    #[wasm_bindgen(getter)]
    pub fn wet(&self) -> f64 {
        self.wet
    }
}

/// Zenith tropospheric delays from supplied meteorology.
///
/// `latDeg` is the receiver geodetic latitude in degrees, `heightM` the WGS84
/// ellipsoidal height in metres, `met` a `{ pressureHpa, temperatureK,
/// relativeHumidity }` object, and optional `model` selects `"saastamoinen"`
/// (default) or `{ kind: "zwdAltitudeScaled", profile? }`. Throws a
/// `RangeError`/`Error` for out-of-domain input.
#[wasm_bindgen(js_name = tropoZenithDelay)]
pub fn tropo_zenith_delay(
    lat_deg: f64,
    height_m: f64,
    #[wasm_bindgen(unchecked_param_type = "SurfaceMetInput")] met: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "TropoModelInput | null")] model: JsValue,
) -> Result<ZenithDelay, JsValue> {
    let receiver = receiver(lat_deg, 0.0, height_m)?;
    let met = met_from_js(met)?;
    let model = parse_tropo_model(model)?;
    let z = tropo_zenith(model, receiver, met).map_err(tropo_error)?;
    Ok(ZenithDelay {
        dry_m: z.dry_m,
        wet_m: z.wet_m,
    })
}

/// Hydrostatic and wet mapping factors at an elevation.
///
/// `elevationDeg` and `latDeg` are degrees, `heightM` the WGS84 ellipsoidal
/// height in metres, (`jdWhole`, `jdFraction`) a split Julian date, and
/// optional `model` selects `"niell"` (default) or `{ kind: "vmf1", ah, aw }`.
/// VMF1 factors are the exact values of the published equations, rounded once.
#[wasm_bindgen(js_name = tropoMappingFactors)]
pub fn tropo_mapping_factors(
    elevation_deg: f64,
    lat_deg: f64,
    height_m: f64,
    jd_whole: f64,
    jd_fraction: f64,
    #[wasm_bindgen(unchecked_optional_param_type = "MappingModelInput | null")] model: JsValue,
) -> Result<MappingFactors, JsValue> {
    let receiver = receiver(lat_deg, 0.0, height_m)?;
    let epoch = epoch(jd_whole, jd_fraction)?;
    let model = parse_mapping_model(model)?;
    let m =
        tropo_mapping(model, deg_to_rad(elevation_deg), receiver, epoch).map_err(tropo_error)?;
    Ok(MappingFactors {
        dry: m.dry,
        wet: m.wet,
    })
}

/// Full slant tropospheric delay, positive metres.
///
/// Composes the Saastamoinen zenith delays with the Niell mapping at
/// `elevationDeg`. The receiver is `latDeg` / `lonDeg` / `heightM`; `met` is the
/// `{ pressureHpa, temperatureK, relativeHumidity }` object; (`jdWhole`,
/// `jdFraction`) the split Julian date. All inputs are validated before
/// returning `0` at or below the horizon, matching `sidereon_core::tropo_slant`.
#[wasm_bindgen(js_name = tropoSlantDelay)]
pub fn tropo_slant_delay(
    elevation_deg: f64,
    lat_deg: f64,
    lon_deg: f64,
    height_m: f64,
    #[wasm_bindgen(unchecked_param_type = "SurfaceMetInput")] met: JsValue,
    jd_whole: f64,
    jd_fraction: f64,
) -> Result<f64, JsValue> {
    let met = met_from_js(met)?;
    require_finite(elevation_deg, "elevationDeg")?;
    let receiver = receiver(lat_deg, lon_deg, height_m)?;
    let epoch = epoch(jd_whole, jd_fraction)?;
    tropo_slant(deg_to_rad(elevation_deg), receiver, met, epoch).map_err(tropo_error)
}

/// Hydrostatic and wet mapping factors at an [`RtklibEpoch`].
///
/// Reads the whole seconds and binary64 second fraction of `epoch` directly
/// without projecting through integer nanoseconds or a split Julian date.
/// `elevationDeg` and `latDeg` are degrees, `heightM` the WGS84 ellipsoidal
/// height in metres, and optional `model` selects `"niell"` (default) or
/// `{ kind: "vmf1", ah, aw }`.
#[wasm_bindgen(js_name = tropoMappingFactorsAtRtklibEpoch)]
pub fn tropo_mapping_factors_at_rtklib_epoch(
    elevation_deg: f64,
    lat_deg: f64,
    height_m: f64,
    epoch: &crate::frames::RtklibEpoch,
    #[wasm_bindgen(unchecked_optional_param_type = "MappingModelInput | null")] model: JsValue,
) -> Result<MappingFactors, JsValue> {
    let receiver = receiver(lat_deg, 0.0, height_m)?;
    let model = parse_mapping_model(model)?;
    let m = tropo_mapping_at_rtklib_epoch(model, deg_to_rad(elevation_deg), receiver, epoch.0)
        .map_err(tropo_error)?;
    Ok(MappingFactors {
        dry: m.dry,
        wet: m.wet,
    })
}

/// Full slant tropospheric delay, positive metres, at an [`RtklibEpoch`].
///
/// Reads the whole seconds and binary64 second fraction of `epoch` directly
/// (such as one returned by [`passInstantToUtcEpoch`]), matching
/// [`tropoSlantDelay`].
#[wasm_bindgen(js_name = tropoSlantDelayAtRtklibEpoch)]
pub fn tropo_slant_delay_at_rtklib_epoch(
    elevation_deg: f64,
    lat_deg: f64,
    lon_deg: f64,
    height_m: f64,
    #[wasm_bindgen(unchecked_param_type = "SurfaceMetInput")] met: JsValue,
    epoch: &crate::frames::RtklibEpoch,
) -> Result<f64, JsValue> {
    let met = met_from_js(met)?;
    require_finite(elevation_deg, "elevationDeg")?;
    let receiver = receiver(lat_deg, lon_deg, height_m)?;
    tropo_slant_at_rtklib_epoch(deg_to_rad(elevation_deg), receiver, met, epoch.0)
        .map_err(tropo_error)
}

/// Exponential altitude-scaled zenith wet tropospheric delay, positive metres.
#[wasm_bindgen(js_name = zwdZenithWetDelay)]
pub fn zwd_zenith_wet_delay(
    height_m: f64,
    #[wasm_bindgen(unchecked_optional_param_type = "ZwdProfileInput | null")] profile: JsValue,
) -> Result<f64, JsValue> {
    let profile = parse_zwd_profile(&profile)?;
    core_zwd_zenith_wet_delay(profile, height_m).map_err(tropo_error)
}

/// ZWD-variant slant tropospheric delay from ECEF satellite and receiver vectors, metres.
#[wasm_bindgen(js_name = tropoZwdDelayXyz)]
pub fn tropo_zwd_delay_xyz(
    #[wasm_bindgen(unchecked_param_type = "number[] | Float64Array")] sat_xyz_m: &[f64],
    #[wasm_bindgen(unchecked_param_type = "number[] | Float64Array")] receiver_xyz_m: &[f64],
    #[wasm_bindgen(unchecked_param_type = "ZwdSlantOptionsInput")] options: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "EcefToLla | null")] ecef_to_lla: Option<
        js_sys::Function,
    >,
) -> Result<f64, JsValue> {
    let sat = vec3("satXyzM", sat_xyz_m)?;
    let receiver = vec3("receiverXyzM", receiver_xyz_m)?;
    let options = parse_zwd_slant_options(options)?;
    let (callback, failure) = crate::ionex::make_ecef_callback(ecef_to_lla.as_ref());
    let result = core_tropo_zwd_delay_xyz(options, &sat, &receiver, callback);
    if let Some(thrown) = crate::ionex::callback_failure(&failure) {
        return Err(thrown);
    }
    result.map_err(tropo_error)
}
