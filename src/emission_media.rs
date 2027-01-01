//! Emission-time satellite state and media-correction batch binding.
//!
//! The core evaluates satellite state, elevation cutoff, ionosphere delay, and
//! troposphere delay in one serial pass. This module only marshals the
//! index-aligned JS arrays and exposes the contiguous result arrays.

use serde::Serialize;
use wasm_bindgen::prelude::*;

use sidereon_core::atmosphere::ionosphere::{GalileoNequickCoeffs, IonoModel, KlobucharParams};
use sidereon_core::atmosphere::troposphere::MappingModel;
use sidereon_core::observables::{
    emission_media_batch_at_j2000_s as core_emission_media_batch,
    EmissionMediaBatch as CoreEmissionMediaBatch,
    EmissionMediaBatchOptions as CoreEmissionMediaBatchOptions,
    EmissionMediaStatus as CoreEmissionMediaStatus, ObservableEphemerisSource,
    ObservableIonosphereCorrection, ObservableMediaOptions, ObservableTroposphereCorrection,
};
use sidereon_core::GnssSatelliteId;

use crate::ephemeris_source::EphemerisSource;
use crate::error::{engine_error, range_error, reject_unknown_keys, require_finite, type_error};
use crate::ionex::{parse_slant_policy, Ionex};
use crate::marshal::vec3_finite;
use crate::tropo::{met_from_js, parse_mapping_model};

#[wasm_bindgen(typescript_custom_section)]
const TS_EMISSION_MEDIA: &str = r#"
/** Troposphere settings for `emissionMediaBatch`. */
export interface EmissionMediaTroposphereOptions {
    /** Left out, the values at sea level: 1013.25 hPa, 288.15 K, relative humidity 0.5. */
    met?: SurfaceMetInput | null;
    mapping?: MappingModelInput | null;
}

/** Ionosphere model settings for `emissionMediaBatch`. */
export type EmissionMediaIonosphereOptions =
    | { kind: "ionex"; policy?: IonexSlantPolicyLike | null }
    | { kind: "klobuchar"; alpha: Vec4; beta: Vec4 }
    | { kind: "galileoNequickG" | "galileo_nequick_g"; ai0: number; ai1: number; ai2: number };

/** Options for `emissionMediaBatch`. */
export interface EmissionMediaOptions {
    carrierHz?: number | null;
    ionosphere?: boolean | EmissionMediaIonosphereOptions | null;
    troposphere?: boolean | EmissionMediaTroposphereOptions | null;
    minElevationRad?: number | null;
}
"#;

const EMISSION_MEDIA_OPTIONS_KEYS: &[&str] =
    &["carrierHz", "ionosphere", "troposphere", "minElevationRad"];
const EMISSION_TROPO_KEYS: &[&str] = &["met", "mapping"];

fn parse_sat(token: &str) -> Result<GnssSatelliteId, JsValue> {
    token
        .parse::<GnssSatelliteId>()
        .map_err(|e| type_error(&format!("invalid satellite token {token:?}: {e}")))
}

fn status_from_core(status: CoreEmissionMediaStatus) -> EmissionMediaStatus {
    match status {
        CoreEmissionMediaStatus::Valid => EmissionMediaStatus::Valid,
        CoreEmissionMediaStatus::Gap => EmissionMediaStatus::Gap,
        CoreEmissionMediaStatus::BelowElevationCutoff => EmissionMediaStatus::BelowElevationCutoff,
        CoreEmissionMediaStatus::Error => EmissionMediaStatus::Error,
    }
}

fn status_label(status: EmissionMediaStatus) -> &'static str {
    match status {
        EmissionMediaStatus::Valid => "valid",
        EmissionMediaStatus::Gap => "gap",
        EmissionMediaStatus::BelowElevationCutoff => "belowElevationCutoff",
        EmissionMediaStatus::Error => "error",
    }
}

fn option_to_nan(value: Option<f64>) -> f64 {
    value.unwrap_or(f64::NAN)
}

fn parse_satellites(tokens: Vec<String>) -> Result<Vec<GnssSatelliteId>, JsValue> {
    if tokens.is_empty() {
        return Err(type_error("satellites must not be empty"));
    }
    tokens
        .iter()
        .map(|sat| parse_sat(sat))
        .collect::<Result<Vec<_>, _>>()
}

fn check_lengths(satellites: &[GnssSatelliteId], epochs_j2000_s: &[f64]) -> Result<(), JsValue> {
    if satellites.len() != epochs_j2000_s.len() {
        return Err(type_error(&format!(
            "satellites ({}) and emissionEpochsJ2000S ({}) must have the same length",
            satellites.len(),
            epochs_j2000_s.len()
        )));
    }
    for (index, epoch) in epochs_j2000_s.iter().enumerate() {
        if !epoch.is_finite() {
            return Err(range_error(&format!(
                "emissionEpochsJ2000S[{index}] must be finite"
            )));
        }
    }
    Ok(())
}

fn parse_vec4_finite(value: JsValue, name: &str) -> Result<[f64; 4], JsValue> {
    let values: Vec<f64> = if let Some(arr) = value.dyn_ref::<js_sys::Float64Array>() {
        crate::decode::numbers(arr)?
    } else if crate::decode::is_array(&value)? {
        let arr: crate::decode::InputArray = value.unchecked_into();
        let mut out = Vec::new();
        for index in 0..arr.length()? {
            let elem = arr
                .get(index)?
                .as_f64()
                .ok_or_else(|| type_error(&format!("{name}[{index}] must be a number")))?;
            out.push(elem);
        }
        out
    } else {
        return Err(type_error(&format!(
            "{name} must be an array or Float64Array of length 4"
        )));
    };
    if values.len() != 4 {
        return Err(type_error(&format!(
            "{name} must have length 4, got {}",
            values.len()
        )));
    }
    for (index, &x) in values.iter().enumerate() {
        require_finite(x, &format!("{name}[{index}]"))?;
    }
    Ok([values[0], values[1], values[2], values[3]])
}

pub(crate) fn parse_troposphere_option(
    value: JsValue,
) -> Result<Option<ObservableTroposphereCorrection>, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(None);
    }
    if let Some(enabled) = value.as_bool() {
        return Ok(enabled.then_some(ObservableTroposphereCorrection::default()));
    }
    reject_unknown_keys(&value, "options.troposphere", EMISSION_TROPO_KEYS)?;
    let defaults = ObservableTroposphereCorrection::default();
    let met_val = js_sys::Reflect::get(&value, &JsValue::from_str("met"))?;
    let met = if met_val.is_undefined() || met_val.is_null() {
        defaults.met
    } else {
        met_from_js(met_val)?
    };
    let mapping_val = js_sys::Reflect::get(&value, &JsValue::from_str("mapping"))?;
    let mapping = parse_mapping_model(mapping_val)?;
    if let MappingModel::Vmf1 { ah, aw } = mapping {
        if !(ah.is_finite() && ah > 0.0) {
            return Err(range_error(
                "options.troposphere.mapping.ah must be finite and positive",
            ));
        }
        if !(aw.is_finite() && aw > 0.0) {
            return Err(range_error(
                "options.troposphere.mapping.aw must be finite and positive",
            ));
        }
    }
    Ok(Some(ObservableTroposphereCorrection { met, mapping }))
}

pub(crate) fn parse_ionosphere_option<'a>(
    value: JsValue,
    ionex: Option<&'a sidereon_core::atmosphere::Ionex>,
) -> Result<Option<ObservableIonosphereCorrection<'a>>, JsValue> {
    parse_ionosphere_option_with_hint(value, ionex, "an Ionex handle")
}

pub(crate) fn parse_ionosphere_option_with_hint<'a>(
    value: JsValue,
    ionex: Option<&'a sidereon_core::atmosphere::Ionex>,
    ionex_hint: &str,
) -> Result<Option<ObservableIonosphereCorrection<'a>>, JsValue> {
    if value.is_undefined() {
        return Ok(ionex.map(ObservableIonosphereCorrection::Ionex));
    }
    if value.is_null() {
        return Ok(None);
    }
    if let Some(enabled) = value.as_bool() {
        if !enabled {
            return Ok(None);
        }
        return match ionex {
            Some(grid) => Ok(Some(ObservableIonosphereCorrection::Ionex(grid))),
            None => Err(type_error(&format!(
                "options.ionosphere requires an Ionex product; pass it via {ionex_hint}"
            ))),
        };
    }
    if !value.is_object() || crate::decode::is_array(&value)? {
        return Err(type_error(
            "options.ionosphere must be a boolean, null, or a tagged ionosphere model object",
        ));
    }
    let kind_val = js_sys::Reflect::get(&value, &JsValue::from_str("kind"))?;
    let kind = kind_val.as_string().ok_or_else(|| {
        type_error(
            "options.ionosphere.kind must be \"ionex\", \"klobuchar\", or \"galileoNequickG\"",
        )
    })?;
    match kind.as_str() {
        "ionex" => {
            reject_unknown_keys(&value, "options.ionosphere", &["kind", "policy"])?;
            let grid = ionex.ok_or_else(|| {
                type_error(&format!(
                    "options.ionosphere kind \"ionex\" requires an Ionex product; pass it via {ionex_hint}"
                ))
            })?;
            let policy_val = js_sys::Reflect::get(&value, &JsValue::from_str("policy"))?;
            if policy_val.is_undefined() || policy_val.is_null() {
                Ok(Some(ObservableIonosphereCorrection::Ionex(grid)))
            } else {
                let policy = parse_slant_policy(policy_val)?;
                Ok(Some(ObservableIonosphereCorrection::IonexWithPolicy(
                    grid, policy,
                )))
            }
        }
        "klobuchar" => {
            if ionex.is_some() {
                return Err(type_error(
                    "broadcast ionosphere options cannot be combined with an Ionex handle",
                ));
            }
            reject_unknown_keys(&value, "options.ionosphere", &["kind", "alpha", "beta"])?;
            let alpha = parse_vec4_finite(
                js_sys::Reflect::get(&value, &JsValue::from_str("alpha"))?,
                "options.ionosphere.alpha",
            )?;
            let beta = parse_vec4_finite(
                js_sys::Reflect::get(&value, &JsValue::from_str("beta"))?,
                "options.ionosphere.beta",
            )?;
            Ok(Some(ObservableIonosphereCorrection::Broadcast(
                IonoModel::Klobuchar(KlobucharParams { alpha, beta }),
            )))
        }
        "galileoNequickG" | "galileo_nequick_g" => {
            if ionex.is_some() {
                return Err(type_error(
                    "broadcast ionosphere options cannot be combined with an Ionex handle",
                ));
            }
            reject_unknown_keys(&value, "options.ionosphere", &["kind", "ai0", "ai1", "ai2"])?;
            let read_coeff = |field: &str| -> Result<f64, JsValue> {
                let raw = js_sys::Reflect::get(&value, &JsValue::from_str(field))?;
                let num = raw.as_f64().ok_or_else(|| {
                    type_error(&format!("options.ionosphere.{field} must be a number"))
                })?;
                require_finite(num, &format!("options.ionosphere.{field}"))?;
                Ok(num)
            };
            let ai0 = read_coeff("ai0")?;
            let ai1 = read_coeff("ai1")?;
            let ai2 = read_coeff("ai2")?;
            Ok(Some(ObservableIonosphereCorrection::Broadcast(
                IonoModel::GalileoNequickG(GalileoNequickCoeffs { ai0, ai1, ai2 }),
            )))
        }
        other => Err(type_error(&format!(
            "invalid options.ionosphere.kind {other:?}: expected \"ionex\", \"klobuchar\", or \"galileoNequickG\""
        ))),
    }
}

fn parse_options<'a>(
    options: JsValue,
    ionex: Option<&'a sidereon_core::atmosphere::Ionex>,
) -> Result<CoreEmissionMediaBatchOptions<'a>, JsValue> {
    let mut core = CoreEmissionMediaBatchOptions::default();
    if options.is_undefined() || options.is_null() {
        return Ok(core.with_media(
            ObservableMediaOptions::default()
                .with_ionosphere(ionex.map(ObservableIonosphereCorrection::Ionex)),
        ));
    }
    reject_unknown_keys(
        &options,
        "emission media options",
        EMISSION_MEDIA_OPTIONS_KEYS,
    )?;

    let carrier_val = js_sys::Reflect::get(&options, &JsValue::from_str("carrierHz"))?;
    if !carrier_val.is_undefined() && !carrier_val.is_null() {
        let carrier_hz = carrier_val
            .as_f64()
            .ok_or_else(|| type_error("carrierHz must be a number"))?;
        if !(carrier_hz.is_finite() && carrier_hz > 0.0) {
            return Err(range_error("carrierHz must be finite and positive"));
        }
        core = core.with_carrier_hz(carrier_hz);
    }

    let min_el_val = js_sys::Reflect::get(&options, &JsValue::from_str("minElevationRad"))?;
    if !min_el_val.is_undefined() && !min_el_val.is_null() {
        let min_el = min_el_val
            .as_f64()
            .ok_or_else(|| type_error("minElevationRad must be a number"))?;
        if !min_el.is_finite() {
            return Err(range_error("minElevationRad must be finite"));
        }
        core = core.with_min_elevation_rad(Some(min_el));
    }

    let tropo_val = js_sys::Reflect::get(&options, &JsValue::from_str("troposphere"))?;
    let iono_val = js_sys::Reflect::get(&options, &JsValue::from_str("ionosphere"))?;
    let media = ObservableMediaOptions::default()
        .with_troposphere(parse_troposphere_option(tropo_val)?)
        .with_ionosphere(parse_ionosphere_option(iono_val, ionex)?);
    core = core.with_media(media);
    Ok(core)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct EmissionMediaElementResultJs {
    ok: bool,
    error: Option<String>,
}

/// Per-satellite status for an emission media batch row.
#[wasm_bindgen]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmissionMediaStatus {
    /// State, clock, and requested media corrections were produced.
    Valid,
    /// The ephemeris product has no usable state for this satellite and epoch.
    Gap,
    /// A state was available, but elevation was below the requested cutoff.
    BelowElevationCutoff,
    /// A non-gap scalar evaluation error occurred.
    Error,
}

/// Stable string label for an [`EmissionMediaStatus`] enum value.
#[wasm_bindgen(js_name = emissionMediaStatusLabel)]
pub fn emission_media_status_label(status: EmissionMediaStatus) -> String {
    status_label(status).to_string()
}

/// Contiguous state and media-correction arrays from one emission batch.
#[wasm_bindgen]
pub struct EmissionMediaBatch {
    inner: CoreEmissionMediaBatch,
}

impl EmissionMediaBatch {
    pub(crate) fn from_inner(inner: CoreEmissionMediaBatch) -> Self {
        Self { inner }
    }
}

#[wasm_bindgen]
impl EmissionMediaBatch {
    /// Number of satellite rows in the batch.
    #[wasm_bindgen(getter)]
    pub fn count(&self) -> usize {
        self.inner.len()
    }

    /// Satellite ECEF positions as flat `[x0, y0, z0, ...]`, metres.
    ///
    /// Rows without a usable position are filled with `NaN`; check `statuses`
    /// before consuming the corresponding row.
    #[wasm_bindgen(getter, js_name = positionEcefM)]
    pub fn position_ecef_m(&self) -> Vec<f64> {
        let mut out = Vec::with_capacity(self.inner.positions_ecef_m.len() * 3);
        for position in &self.inner.positions_ecef_m {
            out.extend_from_slice(&position.unwrap_or([f64::NAN; 3]));
        }
        out
    }

    /// Satellite clock offsets in seconds, with `NaN` for unavailable rows.
    #[wasm_bindgen(getter, js_name = clockS)]
    pub fn clock_s(&self) -> Vec<f64> {
        self.inner
            .clocks_s
            .iter()
            .copied()
            .map(option_to_nan)
            .collect()
    }

    /// Ionospheric slant group delays in metres, with `NaN` for unavailable rows.
    #[wasm_bindgen(getter, js_name = ionosphereSlantDelayM)]
    pub fn ionosphere_slant_delay_m(&self) -> Vec<f64> {
        self.inner
            .ionosphere_slant_delays_m
            .iter()
            .copied()
            .map(option_to_nan)
            .collect()
    }

    /// Tropospheric slant delays in metres, with `NaN` for unavailable rows.
    #[wasm_bindgen(getter, js_name = troposphereDelayM)]
    pub fn troposphere_delay_m(&self) -> Vec<f64> {
        self.inner
            .troposphere_delays_m
            .iter()
            .copied()
            .map(option_to_nan)
            .collect()
    }

    /// Per-row typed status values, index-aligned with the numeric arrays.
    #[wasm_bindgen(getter, unchecked_return_type = "EmissionMediaStatus[]")]
    pub fn statuses(&self) -> Vec<EmissionMediaStatus> {
        self.inner
            .statuses
            .iter()
            .copied()
            .map(status_from_core)
            .collect()
    }

    /// Per-row status labels, index-aligned with the numeric arrays.
    #[wasm_bindgen(getter, js_name = statusLabels)]
    pub fn status_labels(&self) -> Vec<String> {
        self.statuses()
            .iter()
            .map(|status| status_label(*status).to_string())
            .collect()
    }

    /// Per-row success and error messages as `{ ok, error }[]`.
    #[wasm_bindgen(getter, js_name = elementResults, unchecked_return_type = "Array<{ ok: boolean; error: string | undefined }>")]
    pub fn element_results(&self) -> Result<JsValue, JsValue> {
        let rows = self
            .inner
            .element_errors
            .iter()
            .map(|error| EmissionMediaElementResultJs {
                ok: error.is_none(),
                error: error.as_ref().map(ToString::to_string),
            })
            .collect::<Vec<_>>();
        serde_wasm_bindgen::to_value(&rows).map_err(|e| engine_error(e.to_string()))
    }

    /// Error message for row `index`, or `undefined` when the row has no error.
    pub fn error(&self, index: f64) -> Result<Option<String>, JsValue> {
        let index = crate::error::index_arg(index, "index")?;

        self.inner
            .element_errors
            .get(index)
            .map(|error| error.as_ref().map(ToString::to_string))
            .ok_or_else(|| range_error(&format!("row index {index} out of range")))
    }
}

pub(crate) fn emission_media_batch_over(
    source: &dyn ObservableEphemerisSource,
    ionex: Option<&Ionex>,
    satellites: Vec<String>,
    emission_epochs_j2000_s: &[f64],
    receiver_ecef_m: &[f64],
    options: JsValue,
) -> Result<EmissionMediaBatch, JsValue> {
    let satellites = parse_satellites(satellites)?;
    check_lengths(&satellites, emission_epochs_j2000_s)?;
    let receiver = vec3_finite("receiverEcefM", receiver_ecef_m)?;
    let core_opts = parse_options(options, ionex.map(|ionex| &ionex.inner))?;
    let inner = core_emission_media_batch(
        source,
        &satellites,
        emission_epochs_j2000_s,
        receiver,
        core_opts,
    )
    .map_err(engine_error)?;
    Ok(EmissionMediaBatch::from_inner(inner))
}

/// The states and the media delays of satellites at stated times of emission, from any
/// ephemeris source.
///
/// `satellites` and `emissionEpochsJ2000S`, in the time scale of the source, have the same
/// length. `receiverEcefM` is `[x, y, z]` in metres. `ionex` gives the ionosphere delays
/// unless `options.ionosphere` states otherwise.
#[wasm_bindgen(js_name = emissionMediaBatch)]
pub fn emission_media_batch(
    source: &EphemerisSource,
    satellites: Vec<String>,
    emission_epochs_j2000_s: &[f64],
    receiver_ecef_m: &[f64],
    #[wasm_bindgen(unchecked_optional_param_type = "EmissionMediaOptions | null")] options: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "Ionex | null")] ionex: Option<Ionex>,
) -> Result<EmissionMediaBatch, JsValue> {
    source.with_observable(|source| {
        emission_media_batch_over(
            source,
            ionex.as_ref(),
            satellites,
            emission_epochs_j2000_s,
            receiver_ecef_m,
            options,
        )
    })
}
