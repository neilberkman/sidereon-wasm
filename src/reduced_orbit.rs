//! Compact reduced-orbit (mean-element) model: fit, evaluate, and drift.
//!
//! Thin wrapper over the `sidereon_core::orbit` public API. The plane fit,
//! secular element refinement, frame transforms, and drift evaluation all live
//! in the crate; this layer only decodes the JS sample objects and calendar
//! epochs, calls the core entry points, and re-encodes the results. Mirrors the
//! Elixir `Sidereon.ReducedOrbit` fit/eval/drift surface.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

use sidereon_core::astro::math::least_squares::{NetlibNumerics, SolveOptions};
use sidereon_core::astro::sgp4::Satellite;
use sidereon_core::astro::time::civil::j2000_seconds;
use sidereon_core::astro::time::model::TimeScale as CoreTimeScale;
use sidereon_core::astro::time::{Validated, ValidityMode};
use sidereon_core::ephemeris::Sp3 as CoreSp3;
use sidereon_core::orbit::{
    self as orbit, CalendarEpoch, DriftReport, EcefSample, Elements, Frame, Model,
    PiecewiseOrbit as CorePiecewiseOrbit, PiecewiseOrbitError, PiecewiseOrbitSourceFitOptions,
    ReducedOrbit as CoreReducedOrbit, ReducedOrbitError, ReducedOrbitSource,
    ReducedOrbitSourceDriftOptions, ReducedOrbitSourceError, ReducedOrbitSourceFitOptions,
    ReducedOrbitSourceSampling, ReducedOrbitSourceStep, ReducedOrbitSourceStepError,
    DEFAULT_MAX_SOURCE_STEPS,
};
use sidereon_core::GnssSatelliteId;

use crate::ephemeris_source::EphemerisSource;
use crate::error::{
    engine_error, limit_arg, range_error, reject_unknown_keys, steps_fit, to_plain_js, type_error,
    typed_error, ut1_validity, validated_object,
};
use crate::frames::{time_scale_arg, TimeScale};
use crate::satellites::satellite_of;

#[wasm_bindgen(typescript_custom_section)]
const REDUCED_ORBIT_INPUT_TYPES: &str = r#"
/** An ECEF position in metres. Further properties are ignored. */
export interface ReducedOrbitEcefSample {
  epoch: ReducedOrbitCalendarEpoch;
  xM: number;
  yM: number;
  zM: number;
}

/** How a product is sampled between two epochs, and the model to fit. */
export interface ReducedOrbitSourceFitOptions extends ReducedOrbitSourceSampling {
  model: "circular_secular" | "eccentric_secular";
}

/** The steps at which a source is read, in its time scale. */
export interface ReducedOrbitSourceSampling {
  t0: ReducedOrbitCalendarEpoch;
  t1: ReducedOrbitCalendarEpoch;
  cadenceS: number;
  /** The satellite of an `Sp3`. Another source has one satellite and takes none. */
  satellite?: string | null;
  /** Most steps, 2^25 by default. A window with more throws before the source is read. */
  maxSteps?: number | null;
}

/**
 * What a reduced orbit is fitted to or compared with: a product, whose times are in its own
 * scale, or a satellite for SGP4, whose times are UTC. The caller frees it.
 */
export type ReducedOrbitSourceInput = Sp3 | Sgp4SatelliteInput;

/** One step of `sampleReducedOrbitSource`. */
export interface ReducedOrbitSourceStep {
  epoch: ReducedOrbitCalendarEpoch;
  /** Earth-fixed position in metres, null for a step without one. */
  positionM: [number, number, number] | null;
  error:
    | { kind: "noInstant" | "sp3"; message: string }
    | { kind: "sgp4"; message: string; cause: Sgp4ErrorCause }
    | { kind: "frame"; message: string }
    | null;
}

/** One segment of a `PiecewiseOrbit`. The caller frees `orbit`. */
export interface PiecewiseOrbitSegment {
  t0: ReducedOrbitCalendarEpoch;
  t1: ReducedOrbitCalendarEpoch;
  orbit: ReducedOrbit;
}

export interface PiecewiseOrbitSourceFitOptions extends ReducedOrbitSourceFitOptions {
  segmentSeconds: number;
}

export interface ReducedOrbitSourceDriftOptions extends ReducedOrbitSourceSampling {
  thresholdM: number;
}
"#;

/// A civil calendar epoch `{ year, month, day, hour, minute, second }`,
/// interpreted in the model's time scale.
#[derive(Deserialize, Serialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
struct CalendarEpochInput {
    year: i32,
    month: i32,
    day: i32,
    hour: i32,
    minute: i32,
    second: f64,
}

/// An epoch inside an options object, where an unknown property is refused.
fn option_epoch<'de, const N: usize, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<CalendarEpochInput, D::Error> {
    const KEYS: &[&str] = &["year", "month", "day", "hour", "minute", "second"];
    let value = crate::decode::kept(deserializer)?;
    if value.is_object() {
        if crate::decode::is_array(&value)
            .map_err(|e| serde::de::Error::custom(crate::decode::diagnostic(e.into())))?
        {
            return Err(serde::de::Error::custom(format!(
                "t{N} must be an object, got an array"
            )));
        }
        if let Some(key) =
            crate::decode::unknown_key(&value, if N == 0 { "t0" } else { "t1" }, KEYS)
                .map_err(|e| serde::de::Error::custom(crate::decode::diagnostic(e.into())))?
        {
            return Err(serde::de::Error::custom(crate::decode::unknown_text(
                "", &key, KEYS,
            )));
        }
    }
    crate::decode::from_value(value).map_err(serde::de::Error::custom)
}

impl CalendarEpochInput {
    fn from_core(epoch: CalendarEpoch) -> Self {
        Self {
            year: epoch.year,
            month: epoch.month,
            day: epoch.day,
            hour: epoch.hour,
            minute: epoch.minute,
            second: epoch.second,
        }
    }

    fn j2000_seconds(&self) -> f64 {
        j2000_seconds(
            self.year,
            self.month,
            self.day,
            self.hour,
            self.minute,
            self.second,
        )
    }

    fn to_core(&self) -> CalendarEpoch {
        CalendarEpoch::new(
            self.year,
            self.month,
            self.day,
            self.hour,
            self.minute,
            self.second,
        )
    }
}

/// One ECEF position sample `{ epoch, xM, yM, zM }`.
#[derive(Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
struct EcefSampleInput {
    epoch: CalendarEpochInput,
    x_m: f64,
    y_m: f64,
    z_m: f64,
}

impl EcefSampleInput {
    fn to_core(&self) -> EcefSample {
        EcefSample::new(self.epoch.to_core(), self.x_m, self.y_m, self.z_m)
    }
}

fn decode_samples(samples: JsValue) -> Result<Vec<EcefSample>, JsValue> {
    let input: Vec<EcefSampleInput> = crate::decode::from_value(samples)
        .map_err(|e| type_error(&format!("invalid samples: {e}")))?;
    Ok(input.iter().map(EcefSampleInput::to_core).collect())
}

fn parse_satellite(token: &str) -> Result<GnssSatelliteId, JsValue> {
    token
        .parse::<GnssSatelliteId>()
        .map_err(|e| type_error(&format!("invalid satellite token {token:?}: {e}")))
}

/// The fields of `ReducedOrbitSourceSampling` that every options object has.
struct Sampling {
    steps: ReducedOrbitSourceSampling,
    satellite: Option<String>,
    max_steps: u64,
}

fn source_sampling(
    t0: &CalendarEpochInput,
    t1: &CalendarEpochInput,
    cadence_s: f64,
    satellite: Option<String>,
    max_steps: Option<f64>,
) -> Result<Sampling, JsValue> {
    let max_steps = limit_arg(max_steps, "maxSteps", DEFAULT_MAX_SOURCE_STEPS)?;
    let span_s = t1.j2000_seconds() - t0.j2000_seconds();
    let steps = (span_s / cadence_s).trunc() + 1.0;
    // A span or a cadence that is not positive and finite is refused by the engine.
    if span_s > 0.0 && cadence_s > 0.0 && steps.is_finite() && steps > max_steps as f64 {
        return Err(range_error(&format!(
            "the span over cadenceS gives {steps} steps, above maxSteps {max_steps}"
        )));
    }
    steps_fit::<[f64; 8]>(span_s, cadence_s, "the span over cadenceS")?;
    Ok(Sampling {
        steps: ReducedOrbitSourceSampling::new(t0.to_core(), t1.to_core(), cadence_s),
        satellite,
        max_steps,
    })
}

macro_rules! sampling_input {
    ($name:ident, $what:literal { $($field:ident: $kind:ty),* }) => {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct $name {
            #[serde(deserialize_with = "option_epoch::<0, _>")]
            t0: CalendarEpochInput,
            #[serde(deserialize_with = "option_epoch::<1, _>")]
            t1: CalendarEpochInput,
            cadence_s: f64,
            satellite: Option<String>,
            max_steps: Option<f64>,
            $($field: $kind,)*
        }

        impl $name {
            fn read(options: JsValue) -> Result<Self, JsValue> {
                crate::decode::from_value(options)
                    .map_err(|e| type_error(&format!(concat!("invalid ", $what, ": {}"), e)))
            }

            fn sampling(&self) -> Result<Sampling, JsValue> {
                source_sampling(
                    &self.t0,
                    &self.t1,
                    self.cadence_s,
                    self.satellite.clone(),
                    self.max_steps,
                )
            }
        }
    };
}

sampling_input!(SourceSamplingInput, "source sampling" {});
sampling_input!(SourceFitOptionsInput, "source fit options" { model: String });
sampling_input!(PiecewiseSourceFitOptionsInput, "piecewise source fit options" {
    model: String,
    segment_seconds: f64
});
sampling_input!(SourceDriftOptionsInput, "source drift options" { threshold_m: f64 });

impl SourceDriftOptionsInput {
    fn to_core(&self, sampling: &Sampling) -> ReducedOrbitSourceDriftOptions {
        ReducedOrbitSourceDriftOptions::new(sampling.steps, self.threshold_m)
            .with_max_steps(sampling.max_steps)
    }
}

/// A source of the caller.
enum Source {
    Sp3(Arc<CoreSp3>),
    Sgp4(Box<Satellite>),
}

impl Source {
    fn read(value: &JsValue) -> Result<Self, JsValue> {
        crate::handles::check_entry(value)?;
        let product = if value.is_object() {
            js_sys::Reflect::get(value, &JsValue::from_str("asEphemerisSource"))?
                .dyn_into::<js_sys::Function>()
                .ok()
        } else {
            None
        };
        let Some(product) = product else {
            return satellite_of(value, "source").map(|satellite| Self::Sgp4(Box::new(satellite)));
        };
        let refused = || type_error("source must be an Sp3, a Tle or an Sgp4Satellite");
        let source: EphemerisSource = crate::handles::take(product.call0(value)?, refused)?;
        source.sp3().map(Self::Sp3).ok_or_else(refused)
    }

    fn scale(&self) -> CoreTimeScale {
        match self {
            Self::Sp3(product) => product.header.time_scale,
            Self::Sgp4(_) => CoreTimeScale::Utc,
        }
    }

    /// The times of a model are in the scale of its fit, and those of a source in its own.
    fn check_scale(&self, orbit: CoreTimeScale) -> Result<(), JsValue> {
        let scale = self.scale();
        if scale == orbit {
            return Ok(());
        }
        Err(range_error(&format!(
            "the times of the source are in {} and those of the orbit in {}: fit the orbit to \
             samples in the time scale of the source, or compare it with samples in its own",
            scale.abbrev(),
            orbit.abbrev()
        )))
    }

    fn core(&self, sampling: &Sampling) -> Result<ReducedOrbitSource<'_>, JsValue> {
        match (self, sampling.satellite.as_deref()) {
            (Self::Sp3(product), Some(satellite)) => Ok(ReducedOrbitSource::Sp3 {
                product,
                satellite: parse_satellite(satellite)?,
            }),
            (Self::Sp3(_), None) => Err(type_error("satellite is required with an Sp3")),
            (Self::Sgp4(satellite), None) => Ok(ReducedOrbitSource::Sgp4 { satellite }),
            (Self::Sgp4(_), Some(_)) => Err(type_error(
                "satellite is the one of an Sp3 to take; this source has one satellite",
            )),
        }
    }
}

/// The options of a call that names the satellite of an `Sp3` in an own argument.
fn with_satellite(options: &JsValue, satellite: &str) -> Result<JsValue, JsValue> {
    if !options.is_object() {
        return Ok(options.clone());
    }
    if crate::decode::is_array(options)? {
        return Err(type_error("options must be an object, got an array"));
    }
    let name = JsValue::from_str("satellite");
    let stated = js_sys::Reflect::get(options, &name)?;
    if !(stated.is_undefined() || stated.is_null()) {
        return Err(type_error("state satellite as an argument or in options"));
    }
    let own = crate::decode::assign(&js_sys::Object::new(), options)?;
    js_sys::Reflect::set(&own, &name, &JsValue::from_str(satellite))?;
    Ok(own)
}

/// The value of a strict call, which has no mark.
fn strict<T>(
    call: impl FnOnce(ValidityMode) -> Result<Validated<T>, JsValue>,
) -> Result<T, JsValue> {
    call(ValidityMode::Strict).map(|validated| validated.value)
}

fn validated_js<T: Into<JsValue>>(validated: Validated<T>) -> Result<JsValue, JsValue> {
    validated_object(&validated.value.into(), validated.degraded)
}

fn map_value<T, U>(validated: Validated<T>, map: impl FnOnce(T) -> U) -> Validated<U> {
    Validated {
        value: map(validated.value),
        degraded: validated.degraded,
    }
}

fn state_js((position_m, velocity_m_s): ([f64; 3], [f64; 3])) -> ReducedOrbitState {
    ReducedOrbitState {
        position_m: position_m.to_vec(),
        velocity_m_s: velocity_m_s.to_vec(),
    }
}

fn query_epoch(query: JsValue) -> Result<CalendarEpoch, JsValue> {
    let query: CalendarEpochInput = crate::decode::from_value(query)
        .map_err(|e| type_error(&format!("invalid query epoch: {e}")))?;
    Ok(query.to_core())
}

fn drift_from_report(report: DriftReport, requested_samples: usize) -> ReducedOrbitDrift {
    let (epochs, errors_m) = report
        .per_epoch
        .iter()
        .map(|entry| (entry.epoch, entry.error_m))
        .unzip();
    let threshold_index = report.threshold_index.map_or(-1, |i| i as i64);
    ReducedOrbitDrift {
        epochs,
        errors_m,
        max_m: report.max_m,
        rms_m: report.rms_m,
        threshold_index,
        requested_samples,
    }
}

fn model_from_str(model: &str) -> Result<Model, JsValue> {
    match model {
        "circular_secular" => Ok(Model::CircularSecular),
        "eccentric_secular" => Ok(Model::EccentricSecular),
        other => Err(type_error(&format!(
            "invalid model {other:?}: expected \"circular_secular\" or \"eccentric_secular\""
        ))),
    }
}

fn frame_from_str(frame: &str) -> Result<Frame, JsValue> {
    match frame {
        "ecef" => Ok(Frame::Ecef),
        "gcrs" => Ok(Frame::Gcrs),
        other => Err(type_error(&format!(
            "invalid frame {other:?}: expected \"ecef\" or \"gcrs\""
        ))),
    }
}

fn model_label(model: Model) -> &'static str {
    match model {
        Model::CircularSecular => "circular_secular",
        Model::EccentricSecular => "eccentric_secular",
    }
}

fn elements_vec(e: &Elements) -> Vec<f64> {
    let mut out = vec![
        e.a_m,
        e.e,
        e.i_rad,
        e.raan_rad,
        e.raan_rate_rad_s,
        e.raan_rate_j2_rad_s,
        e.arg_lat_rad,
        e.mean_motion_rad_s,
    ];
    if matches!(e.model, Model::EccentricSecular) {
        out.push(e.h);
        out.push(e.k);
        out.push(e.arg_perigee_rad);
    }
    out
}

/// Receiver model position and velocity from `positionVelocity`.
#[wasm_bindgen]
pub struct ReducedOrbitState {
    position_m: Vec<f64>,
    velocity_m_s: Vec<f64>,
}

#[wasm_bindgen]
impl ReducedOrbitState {
    /// Model position `[x, y, z]`, metres.
    #[wasm_bindgen(getter, js_name = positionM)]
    pub fn position_m(&self) -> Vec<f64> {
        self.position_m.clone()
    }

    /// Model velocity `[vx, vy, vz]`, metres per second.
    #[wasm_bindgen(getter, js_name = velocityMS)]
    pub fn velocity_m_s(&self) -> Vec<f64> {
        self.velocity_m_s.clone()
    }
}

/// Model-vs-truth drift report from `drift`.
#[wasm_bindgen]
pub struct ReducedOrbitDrift {
    epochs: Vec<CalendarEpoch>,
    errors_m: Vec<f64>,
    max_m: f64,
    rms_m: f64,
    threshold_index: i64,
    requested_samples: usize,
}

#[wasm_bindgen]
impl ReducedOrbitDrift {
    /// Per-epoch position error magnitudes, metres, in input order.
    #[wasm_bindgen(getter, js_name = errorsM)]
    pub fn errors_m(&self) -> Vec<f64> {
        self.errors_m.clone()
    }

    /// The epoch of each error, in the time scale of the orbit. An epoch of the samples
    /// that the model does not cover is not there.
    #[wasm_bindgen(getter, unchecked_return_type = "ReducedOrbitCalendarEpoch[]")]
    pub fn epochs(&self) -> Result<JsValue, JsValue> {
        let epochs: Vec<_> = self
            .epochs
            .iter()
            .copied()
            .map(CalendarEpochInput::from_core)
            .collect();
        to_plain_js(&epochs, "calendar epochs")
    }

    /// Maximum error over the horizon, metres.
    #[wasm_bindgen(getter, js_name = maxM)]
    pub fn max_m(&self) -> f64 {
        self.max_m
    }

    /// Root-mean-square error over the horizon, metres.
    #[wasm_bindgen(getter, js_name = rmsM)]
    pub fn rms_m(&self) -> f64 {
        self.rms_m
    }

    /// Index of the first epoch whose error exceeds the threshold, or `-1`.
    #[wasm_bindgen(getter, js_name = thresholdIndex)]
    pub fn threshold_index(&self) -> i64 {
        self.threshold_index
    }

    /// Number of samples requested from the source or supplied by the caller.
    #[wasm_bindgen(getter, js_name = requestedSamples)]
    pub fn requested_samples(&self) -> usize {
        self.requested_samples
    }

    /// Number of samples evaluated in the drift report.
    #[wasm_bindgen(getter, js_name = usedSamples)]
    pub fn used_samples(&self) -> usize {
        self.errors_m.len()
    }
}

/// A fitted compact reduced-orbit model. Carries the fitted elements and the
/// time scale they were fitted in; evaluate and drift queries reuse that scale.
#[wasm_bindgen]
pub struct ReducedOrbit {
    inner: CoreReducedOrbit,
    scale: CoreTimeScale,
}

#[wasm_bindgen]
impl ReducedOrbit {
    /// Model label, `"circular_secular"` or `"eccentric_secular"`.
    #[wasm_bindgen(getter)]
    pub fn model(&self) -> String {
        model_label(self.inner.elements.model).to_string()
    }

    /// Fitted mean elements as a `Float64Array`:
    /// `[a_m, e, i, raan, raanRate, raanRateJ2, argLat, n]` for the circular
    /// model, with `[h, k, argPerigee]` appended for the eccentric model.
    #[wasm_bindgen(getter)]
    pub fn elements(&self) -> Vec<f64> {
        elements_vec(&self.inner.elements)
    }

    /// Fitted secular elements as a structured `ReducedOrbitElements` object.
    #[wasm_bindgen(getter, js_name = orbitElements)]
    pub fn orbit_elements(&self) -> ReducedOrbitElements {
        ReducedOrbitElements(self.inner.elements)
    }

    /// Fit residual RMS over the samples, metres.
    #[wasm_bindgen(getter, js_name = rmsM)]
    pub fn rms_m(&self) -> f64 {
        self.inner.stats.rms_m
    }

    /// Fit residual maximum over the samples, metres.
    #[wasm_bindgen(getter, js_name = maxM)]
    pub fn max_m(&self) -> f64 {
        self.inner.stats.max_m
    }

    /// Number of samples used in the fit.
    #[wasm_bindgen(getter, js_name = nSamples)]
    pub fn n_samples(&self) -> usize {
        self.inner.stats.n_samples
    }

    /// The time scale of the epochs that the orbit was fitted to. Queries and samples are
    /// in it too.
    #[wasm_bindgen(getter, js_name = timeScale)]
    pub fn time_scale(&self) -> TimeScale {
        self.scale.into()
    }

    /// The position at `query` in `frame` (`"ecef"` or `"gcrs"`), metres. An instant
    /// outside the UT1 table throws in `"ecef"`; `positionWithValidity` can accept it.
    pub fn position(
        &self,
        #[wasm_bindgen(unchecked_param_type = "ReducedOrbitCalendarEpoch")] query: JsValue,
        frame: &str,
    ) -> Result<Vec<f64>, JsValue> {
        strict(|mode| self.position_at(query, frame, mode))
    }

    /// `position` under a UT1 validity policy, `"strict"` (the default) or `"permissive"`.
    #[wasm_bindgen(js_name = positionWithValidity, unchecked_return_type = "Ut1Validated<Float64Array>")]
    pub fn position_with_validity(
        &self,
        #[wasm_bindgen(unchecked_param_type = "ReducedOrbitCalendarEpoch")] query: JsValue,
        frame: &str,
        ut1: Option<String>,
    ) -> Result<JsValue, JsValue> {
        self.position_at(query, frame, ut1_validity(ut1)?)
            .map(|found| map_value(found, |r| js_sys::Float64Array::from(&r[..])))
            .and_then(validated_js)
    }

    /// The position and velocity at `query` in `frame`, as `position`.
    #[wasm_bindgen(js_name = positionVelocity)]
    pub fn position_velocity(
        &self,
        #[wasm_bindgen(unchecked_param_type = "ReducedOrbitCalendarEpoch")] query: JsValue,
        frame: &str,
    ) -> Result<ReducedOrbitState, JsValue> {
        strict(|mode| self.state_at(query, frame, mode))
    }

    /// `positionVelocity` under a UT1 validity policy.
    #[wasm_bindgen(
        js_name = positionVelocityWithValidity,
        unchecked_return_type = "Ut1Validated<ReducedOrbitState>"
    )]
    pub fn position_velocity_with_validity(
        &self,
        #[wasm_bindgen(unchecked_param_type = "ReducedOrbitCalendarEpoch")] query: JsValue,
        frame: &str,
        ut1: Option<String>,
    ) -> Result<JsValue, JsValue> {
        validated_js(self.state_at(query, frame, ut1_validity(ut1)?)?)
    }

    /// Compare the model with `truth`, Earth-fixed samples, and find the first epoch whose
    /// error exceeds `thresholdM`.
    pub fn drift(
        &self,
        #[wasm_bindgen(unchecked_param_type = "readonly ReducedOrbitEcefSample[]")] truth: JsValue,
        threshold_m: f64,
    ) -> Result<ReducedOrbitDrift, JsValue> {
        strict(|mode| self.drift_from(truth, threshold_m, mode))
    }

    /// `drift` under a UT1 validity policy.
    #[wasm_bindgen(
        js_name = driftWithValidity,
        unchecked_return_type = "Ut1Validated<ReducedOrbitDrift>"
    )]
    pub fn drift_with_validity(
        &self,
        #[wasm_bindgen(unchecked_param_type = "readonly ReducedOrbitEcefSample[]")] truth: JsValue,
        threshold_m: f64,
        ut1: Option<String>,
    ) -> Result<JsValue, JsValue> {
        validated_js(self.drift_from(truth, threshold_m, ut1_validity(ut1)?)?)
    }

    /// Sample a product or a satellite and compare the model with those positions. The
    /// source has to be in the time scale of the orbit: UTC for a satellite, that of its
    /// header for an `Sp3`.
    #[wasm_bindgen(js_name = driftSource)]
    pub fn drift_source(
        &self,
        #[wasm_bindgen(unchecked_param_type = "ReducedOrbitSourceInput")] source: &JsValue,
        #[wasm_bindgen(unchecked_param_type = "ReducedOrbitSourceDriftOptions")] options: JsValue,
    ) -> Result<ReducedOrbitDrift, JsValue> {
        strict(|mode| self.drift_from_source(source, options, mode))
    }

    /// `driftSource` under a UT1 validity policy.
    #[wasm_bindgen(
        js_name = driftSourceWithValidity,
        unchecked_return_type = "Ut1Validated<ReducedOrbitDrift>"
    )]
    pub fn drift_source_with_validity(
        &self,
        #[wasm_bindgen(unchecked_param_type = "ReducedOrbitSourceInput")] source: &JsValue,
        #[wasm_bindgen(unchecked_param_type = "ReducedOrbitSourceDriftOptions")] options: JsValue,
        ut1: Option<String>,
    ) -> Result<JsValue, JsValue> {
        validated_js(self.drift_from_source(source, options, ut1_validity(ut1)?)?)
    }

    /// `driftSource` of one satellite of an `Sp3`.
    #[wasm_bindgen(js_name = driftSp3)]
    pub fn drift_sp3(
        &self,
        #[wasm_bindgen(unchecked_param_type = "Sp3")] sp3: &JsValue,
        satellite: &str,
        #[wasm_bindgen(unchecked_param_type = "ReducedOrbitSourceDriftOptions")] options: JsValue,
    ) -> Result<ReducedOrbitDrift, JsValue> {
        self.drift_source(sp3, with_satellite(&options, satellite)?)
    }

    /// `driftSource` of a satellite for SGP4.
    #[wasm_bindgen(js_name = driftTle)]
    pub fn drift_tle(
        &self,
        #[wasm_bindgen(unchecked_param_type = "Sgp4SatelliteInput")] tle: &JsValue,
        #[wasm_bindgen(unchecked_param_type = "ReducedOrbitSourceDriftOptions")] options: JsValue,
    ) -> Result<ReducedOrbitDrift, JsValue> {
        self.drift_source(tle, options)
    }
}

impl ReducedOrbit {
    fn position_at(
        &self,
        query: JsValue,
        frame: &str,
        mode: ValidityMode,
    ) -> Result<Validated<Vec<f64>>, JsValue> {
        orbit::position_with_validity(
            &self.inner.elements,
            query_epoch(query)?,
            self.scale,
            frame_from_str(frame)?,
            mode,
        )
        .map(|found| map_value(found, |r| r.to_vec()))
        .map_err(reduced_orbit_error)
    }

    fn state_at(
        &self,
        query: JsValue,
        frame: &str,
        mode: ValidityMode,
    ) -> Result<Validated<ReducedOrbitState>, JsValue> {
        orbit::position_velocity_with_validity(
            &self.inner.elements,
            query_epoch(query)?,
            self.scale,
            frame_from_str(frame)?,
            mode,
        )
        .map(|found| map_value(found, state_js))
        .map_err(reduced_orbit_error)
    }

    fn drift_from(
        &self,
        truth: JsValue,
        threshold_m: f64,
        mode: ValidityMode,
    ) -> Result<Validated<ReducedOrbitDrift>, JsValue> {
        let truth = decode_samples(truth)?;
        orbit::drift_with_validity(&self.inner.elements, &truth, self.scale, threshold_m, mode)
            .map(|found| map_value(found, |report| drift_from_report(report, truth.len())))
            .map_err(reduced_orbit_error)
    }

    fn drift_from_source(
        &self,
        source: &JsValue,
        options: JsValue,
        mode: ValidityMode,
    ) -> Result<Validated<ReducedOrbitDrift>, JsValue> {
        let options = SourceDriftOptionsInput::read(options)?;
        let sampling = options.sampling()?;
        let source = Source::read(source)?;
        source.check_scale(self.scale)?;
        orbit::drift_reduced_orbit_source_with_validity(
            &self.inner.elements,
            source.core(&sampling)?,
            options.to_core(&sampling),
            mode,
        )
        .map(|found| {
            map_value(found, |found| {
                drift_from_report(found.report, found.requested_samples)
            })
        })
        .map_err(source_error)
    }
}

/// Fit a reduced-orbit model to ECEF position samples.
///
/// `samples` is an array of `{ epoch, xM, yM, zM }` (ECEF metres), `scale` the
/// time scale the epochs are expressed in, and `model` is `"circular_secular"`
/// or `"eccentric_secular"`. A sample outside the UT1 table throws;
/// `fitReducedOrbitWithValidity` can accept it.
#[wasm_bindgen(js_name = fitReducedOrbit)]
pub fn fit_reduced_orbit(
    #[wasm_bindgen(unchecked_param_type = "readonly ReducedOrbitEcefSample[]")] samples: JsValue,
    scale: TimeScale,
    model: &str,
) -> Result<ReducedOrbit, JsValue> {
    strict(|mode| fit_samples(samples, scale, model, mode))
}

/// `fitReducedOrbit` under a UT1 validity policy, `"strict"` (the default) or
/// `"permissive"`.
#[wasm_bindgen(
    js_name = fitReducedOrbitWithValidity,
    unchecked_return_type = "Ut1Validated<ReducedOrbit>"
)]
pub fn fit_reduced_orbit_with_validity(
    #[wasm_bindgen(unchecked_param_type = "readonly ReducedOrbitEcefSample[]")] samples: JsValue,
    scale: TimeScale,
    model: &str,
    ut1: Option<String>,
) -> Result<JsValue, JsValue> {
    validated_js(fit_samples(samples, scale, model, ut1_validity(ut1)?)?)
}

fn fit_samples(
    samples: JsValue,
    scale: TimeScale,
    model: &str,
    mode: ValidityMode,
) -> Result<Validated<ReducedOrbit>, JsValue> {
    let samples = decode_samples(samples)?;
    let scale: CoreTimeScale = scale.into();
    orbit::fit_with_validity(&samples, scale, model_from_str(model)?, mode)
        .map(|found| map_value(found, |inner| ReducedOrbit { inner, scale }))
        .map_err(reduced_orbit_error)
}

/// Source-backed reduced-orbit fit result.
#[wasm_bindgen]
pub struct ReducedOrbitSourceFit {
    inner: CoreReducedOrbit,
    scale: CoreTimeScale,
    requested_samples: usize,
}

#[wasm_bindgen]
impl ReducedOrbitSourceFit {
    /// The fitted reduced-orbit model.
    #[wasm_bindgen(getter)]
    pub fn orbit(&self) -> ReducedOrbit {
        ReducedOrbit {
            inner: self.inner,
            scale: self.scale,
        }
    }

    /// Number of samples requested from the source.
    #[wasm_bindgen(getter, js_name = requestedSamples)]
    pub fn requested_samples(&self) -> usize {
        self.requested_samples
    }

    /// Number of source samples used by the fit.
    #[wasm_bindgen(getter, js_name = usedSamples)]
    pub fn used_samples(&self) -> usize {
        self.inner.stats.n_samples
    }
}

fn fit_source(
    source: &JsValue,
    options: JsValue,
    mode: ValidityMode,
) -> Result<Validated<ReducedOrbitSourceFit>, JsValue> {
    let options = SourceFitOptionsInput::read(options)?;
    let sampling = options.sampling()?;
    let source = Source::read(source)?;
    let core = ReducedOrbitSourceFitOptions::new(sampling.steps, model_from_str(&options.model)?)
        .with_max_steps(sampling.max_steps);
    orbit::fit_reduced_orbit_source_with_validity(source.core(&sampling)?, core, mode)
        .map(|found| {
            map_value(found, |found| ReducedOrbitSourceFit {
                inner: found.orbit,
                scale: source.scale(),
                requested_samples: found.requested_samples,
            })
        })
        .map_err(source_error)
}

/// Sample a product or a satellite for SGP4 and fit a reduced orbit.
///
/// The epochs of `options` are in the time scale of the source, UTC for a satellite, and so
/// are those of the fitted orbit. An epoch outside the UT1 table throws;
/// `fitReducedOrbitSourceWithValidity` can accept it.
#[wasm_bindgen(js_name = fitReducedOrbitSource)]
pub fn fit_reduced_orbit_source(
    #[wasm_bindgen(unchecked_param_type = "ReducedOrbitSourceInput")] source: &JsValue,
    #[wasm_bindgen(unchecked_param_type = "ReducedOrbitSourceFitOptions")] options: JsValue,
) -> Result<ReducedOrbitSourceFit, JsValue> {
    strict(|mode| fit_source(source, options, mode))
}

/// `fitReducedOrbitSource` under a UT1 validity policy, `"strict"` (the default) or
/// `"permissive"`.
#[wasm_bindgen(
    js_name = fitReducedOrbitSourceWithValidity,
    unchecked_return_type = "Ut1Validated<ReducedOrbitSourceFit>"
)]
pub fn fit_reduced_orbit_source_with_validity(
    #[wasm_bindgen(unchecked_param_type = "ReducedOrbitSourceInput")] source: &JsValue,
    #[wasm_bindgen(unchecked_param_type = "ReducedOrbitSourceFitOptions")] options: JsValue,
    ut1: Option<String>,
) -> Result<JsValue, JsValue> {
    validated_js(fit_source(source, options, ut1_validity(ut1)?)?)
}

/// `fitReducedOrbitSource` of one satellite of an `Sp3`.
#[wasm_bindgen(js_name = fitReducedOrbitSp3)]
pub fn fit_reduced_orbit_sp3(
    #[wasm_bindgen(unchecked_param_type = "Sp3")] sp3: &JsValue,
    satellite: &str,
    #[wasm_bindgen(unchecked_param_type = "ReducedOrbitSourceFitOptions")] options: JsValue,
) -> Result<ReducedOrbitSourceFit, JsValue> {
    fit_reduced_orbit_source(sp3, with_satellite(&options, satellite)?)
}

/// `fitReducedOrbitSource` of a satellite for SGP4.
#[wasm_bindgen(js_name = fitReducedOrbitTle)]
pub fn fit_reduced_orbit_tle(
    #[wasm_bindgen(unchecked_param_type = "Sgp4SatelliteInput")] tle: &JsValue,
    #[wasm_bindgen(unchecked_param_type = "ReducedOrbitSourceFitOptions")] options: JsValue,
) -> Result<ReducedOrbitSourceFit, JsValue> {
    fit_reduced_orbit_source(tle, options)
}

/// The Earth-fixed positions of a product or a satellite at equal steps, with the reason
/// for each step without one. `ut1` is the policy for an epoch outside the UT1 table,
/// `"strict"` by default, under which it throws, or `"permissive"`.
#[wasm_bindgen(
    js_name = sampleReducedOrbitSource,
    unchecked_return_type = "Ut1Validated<ReducedOrbitSourceStep[]>"
)]
pub fn sample_reduced_orbit_source(
    #[wasm_bindgen(unchecked_param_type = "ReducedOrbitSourceInput")] source: &JsValue,
    #[wasm_bindgen(unchecked_param_type = "ReducedOrbitSourceSampling")] sampling: JsValue,
    ut1: Option<String>,
) -> Result<JsValue, JsValue> {
    let sampling = SourceSamplingInput::read(sampling)?.sampling()?;
    let source = Source::read(source)?;
    let sampled = orbit::sample_reduced_orbit_source_steps(
        source.core(&sampling)?,
        sampling.steps,
        sampling.max_steps,
        ut1_validity(ut1)?,
    )
    .map_err(source_error)?;
    let steps: Vec<_> = sampled.value.iter().map(step_value).collect();
    validated_object(
        &to_plain_js(&steps, "ReducedOrbitSourceStep[]")?,
        sampled.degraded,
    )
}

fn step_value(step: &ReducedOrbitSourceStep) -> serde_json::Value {
    use ReducedOrbitSourceStepError as E;
    let epoch = CalendarEpochInput::from_core(step.epoch);
    let (position, error) = match &step.outcome {
        Ok(sample) => (Some([sample.x_m, sample.y_m, sample.z_m]), None),
        Err(error) => {
            let message = error.to_string();
            let error = match error {
                E::NoInstant => serde_json::json!({ "kind": "noInstant", "message": message }),
                E::Sp3(_) => serde_json::json!({ "kind": "sp3", "message": message }),
                E::Sgp4(cause) => serde_json::json!({
                    "kind": "sgp4",
                    "message": message,
                    "cause": crate::sgp4_error::sgp4_cause(cause),
                }),
                _ => serde_json::json!({ "kind": "frame", "message": message }),
            };
            (None, Some(error))
        }
    };
    serde_json::json!({ "epoch": epoch, "positionM": position, "error": error })
}

fn reduced_orbit_error(error: ReducedOrbitError) -> JsValue {
    use serde_json::json;
    use ReducedOrbitError as E;
    let detail = match &error {
        E::TooFewSamples { got, required } => {
            json!({"kind":"tooFewSamples","got":got,"required":required})
        }
        E::InvalidWindow => json!({"kind":"invalidWindow"}),
        E::SingularPlaneFit => json!({"kind":"singularPlaneFit"}),
        E::RaanAmbiguous => json!({"kind":"raanAmbiguous"}),
        E::Singular(source) => {
            json!({"kind":"singular","source":crate::orbit_fit_error::solve_source(source)})
        }
        E::FitDidNotConverge => json!({"kind":"fitDidNotConverge"}),
        E::InvalidInput { field, reason } => {
            json!({"kind":"invalidInput","field":field,"reason":reason})
        }
        E::Ut1OutsideCoverage(reason) => {
            json!({"kind":"ut1OutsideCoverage","reason":crate::time_labels::degrade_reason_label(*reason)})
        }
    };
    typed_error("ReducedOrbitError", &error.to_string(), detail)
}

fn source_error(error: ReducedOrbitSourceError) -> JsValue {
    match error {
        ReducedOrbitSourceError::Reduced(inner)
        | ReducedOrbitSourceError::Piecewise(PiecewiseOrbitError::Reduced(inner)) => {
            reduced_orbit_error(inner)
        }
        other => engine_error(other),
    }
}

/// Preserve the typed reduced-orbit error inside a piecewise failure.
fn piecewise_err(error: PiecewiseOrbitError) -> JsValue {
    let message = match error {
        PiecewiseOrbitError::InvalidSegment => {
            "piecewise segment length is missing, non-positive, or rounds below one second"
                .to_string()
        }
        PiecewiseOrbitError::OutOfRange => {
            "query epoch is outside the piecewise model coverage".to_string()
        }
        PiecewiseOrbitError::TooFewSamples { got, required } => {
            format!("only {got} usable samples; need at least {required}")
        }
        PiecewiseOrbitError::Reduced(inner) => return reduced_orbit_error(inner),
    };
    engine_error(message)
}

/// A long span represented by contiguous independently-fitted reduced-orbit
/// segments. Carries the fitted segments and the time scale they were fitted in;
/// evaluate and drift queries reuse that scale.
#[wasm_bindgen]
pub struct PiecewiseOrbit {
    inner: CorePiecewiseOrbit,
    scale: CoreTimeScale,
}

#[wasm_bindgen]
impl PiecewiseOrbit {
    /// Model label, `"circular_secular"` or `"eccentric_secular"`.
    #[wasm_bindgen(getter)]
    pub fn model(&self) -> String {
        model_label(self.inner.model).to_string()
    }

    /// Rounded segment length used to tile the requested window, seconds.
    #[wasm_bindgen(getter, js_name = segmentSeconds)]
    pub fn segment_seconds(&self) -> i64 {
        self.inner.segment_s
    }

    /// Number of contiguous fitted segments.
    #[wasm_bindgen(getter, js_name = segmentCount)]
    pub fn segment_count(&self) -> usize {
        self.inner.segments.len()
    }

    /// Zero-based index of the segment covering `query`. Delegates to
    /// `sidereon_core::orbit::select_piecewise_segment`. Throws an `Error` when
    /// the epoch is outside coverage.
    #[wasm_bindgen(js_name = segmentIndexAt)]
    pub fn segment_index_at(
        &self,
        #[wasm_bindgen(unchecked_param_type = "ReducedOrbitCalendarEpoch")] query: JsValue,
    ) -> Result<usize, JsValue> {
        let query: CalendarEpochInput = crate::decode::from_value(query)
            .map_err(|e| type_error(&format!("invalid query epoch: {e}")))?;
        let seg =
            orbit::select_piecewise_segment(&self.inner, query.to_core()).map_err(piecewise_err)?;
        Ok(self
            .inner
            .segments
            .iter()
            .position(|s| std::ptr::eq(s, seg))
            .expect("selected segment belongs to this piecewise model"))
    }

    /// The segments in time order, each with its own model.
    #[wasm_bindgen(getter, unchecked_return_type = "PiecewiseOrbitSegment[]")]
    pub fn segments(&self) -> Result<js_sys::Array, JsValue> {
        self.inner
            .segments
            .iter()
            .map(|segment| {
                let epoch =
                    |epoch| to_plain_js(&CalendarEpochInput::from_core(epoch), "calendar epoch");
                let orbit = ReducedOrbit {
                    inner: segment.orbit,
                    scale: self.scale,
                };
                let object = js_sys::Object::new();
                for (name, value) in [
                    ("t0", epoch(segment.t0)?),
                    ("t1", epoch(segment.t1)?),
                    ("orbit", orbit.into()),
                ] {
                    js_sys::Reflect::set(&object, &JsValue::from_str(name), &value)?;
                }
                Ok(object)
            })
            .collect()
    }

    /// The time scale of the epochs that the orbit was fitted to. Queries and samples are
    /// in it too.
    #[wasm_bindgen(getter, js_name = timeScale)]
    pub fn time_scale(&self) -> TimeScale {
        self.scale.into()
    }

    /// The position at `query` in `frame` (`"ecef"` or `"gcrs"`), metres. An instant
    /// outside the UT1 table throws in `"ecef"`; `positionWithValidity` can accept it.
    pub fn position(
        &self,
        #[wasm_bindgen(unchecked_param_type = "ReducedOrbitCalendarEpoch")] query: JsValue,
        frame: &str,
    ) -> Result<Vec<f64>, JsValue> {
        strict(|mode| self.position_at(query, frame, mode))
    }

    /// `position` under a UT1 validity policy, `"strict"` (the default) or `"permissive"`.
    #[wasm_bindgen(js_name = positionWithValidity, unchecked_return_type = "Ut1Validated<Float64Array>")]
    pub fn position_with_validity(
        &self,
        #[wasm_bindgen(unchecked_param_type = "ReducedOrbitCalendarEpoch")] query: JsValue,
        frame: &str,
        ut1: Option<String>,
    ) -> Result<JsValue, JsValue> {
        self.position_at(query, frame, ut1_validity(ut1)?)
            .map(|found| map_value(found, |r| js_sys::Float64Array::from(&r[..])))
            .and_then(validated_js)
    }

    /// The position and velocity at `query` in `frame`, as `position`.
    #[wasm_bindgen(js_name = positionVelocity)]
    pub fn position_velocity(
        &self,
        #[wasm_bindgen(unchecked_param_type = "ReducedOrbitCalendarEpoch")] query: JsValue,
        frame: &str,
    ) -> Result<ReducedOrbitState, JsValue> {
        strict(|mode| self.state_at(query, frame, mode))
    }

    /// `positionVelocity` under a UT1 validity policy.
    #[wasm_bindgen(
        js_name = positionVelocityWithValidity,
        unchecked_return_type = "Ut1Validated<ReducedOrbitState>"
    )]
    pub fn position_velocity_with_validity(
        &self,
        #[wasm_bindgen(unchecked_param_type = "ReducedOrbitCalendarEpoch")] query: JsValue,
        frame: &str,
        ut1: Option<String>,
    ) -> Result<JsValue, JsValue> {
        validated_js(self.state_at(query, frame, ut1_validity(ut1)?)?)
    }

    /// Compare the model with `truth`, Earth-fixed samples, and find the first epoch whose
    /// error exceeds `thresholdM`. Truth samples outside the
    /// model span are skipped.
    pub fn drift(
        &self,
        #[wasm_bindgen(unchecked_param_type = "readonly ReducedOrbitEcefSample[]")] truth: JsValue,
        threshold_m: f64,
    ) -> Result<ReducedOrbitDrift, JsValue> {
        strict(|mode| self.drift_from(truth, threshold_m, mode))
    }

    /// `drift` under a UT1 validity policy.
    #[wasm_bindgen(
        js_name = driftWithValidity,
        unchecked_return_type = "Ut1Validated<ReducedOrbitDrift>"
    )]
    pub fn drift_with_validity(
        &self,
        #[wasm_bindgen(unchecked_param_type = "readonly ReducedOrbitEcefSample[]")] truth: JsValue,
        threshold_m: f64,
        ut1: Option<String>,
    ) -> Result<JsValue, JsValue> {
        validated_js(self.drift_from(truth, threshold_m, ut1_validity(ut1)?)?)
    }

    /// Sample a product or a satellite and compare the model with those positions. The
    /// source has to be in the time scale of the orbit: UTC for a satellite, that of its
    /// header for an `Sp3`.
    #[wasm_bindgen(js_name = driftSource)]
    pub fn drift_source(
        &self,
        #[wasm_bindgen(unchecked_param_type = "ReducedOrbitSourceInput")] source: &JsValue,
        #[wasm_bindgen(unchecked_param_type = "ReducedOrbitSourceDriftOptions")] options: JsValue,
    ) -> Result<ReducedOrbitDrift, JsValue> {
        strict(|mode| self.drift_from_source(source, options, mode))
    }

    /// `driftSource` under a UT1 validity policy.
    #[wasm_bindgen(
        js_name = driftSourceWithValidity,
        unchecked_return_type = "Ut1Validated<ReducedOrbitDrift>"
    )]
    pub fn drift_source_with_validity(
        &self,
        #[wasm_bindgen(unchecked_param_type = "ReducedOrbitSourceInput")] source: &JsValue,
        #[wasm_bindgen(unchecked_param_type = "ReducedOrbitSourceDriftOptions")] options: JsValue,
        ut1: Option<String>,
    ) -> Result<JsValue, JsValue> {
        validated_js(self.drift_from_source(source, options, ut1_validity(ut1)?)?)
    }

    /// `driftSource` of one satellite of an `Sp3`.
    #[wasm_bindgen(js_name = driftSp3)]
    pub fn drift_sp3(
        &self,
        #[wasm_bindgen(unchecked_param_type = "Sp3")] sp3: &JsValue,
        satellite: &str,
        #[wasm_bindgen(unchecked_param_type = "ReducedOrbitSourceDriftOptions")] options: JsValue,
    ) -> Result<ReducedOrbitDrift, JsValue> {
        self.drift_source(sp3, with_satellite(&options, satellite)?)
    }

    /// `driftSource` of a satellite for SGP4.
    #[wasm_bindgen(js_name = driftTle)]
    pub fn drift_tle(
        &self,
        #[wasm_bindgen(unchecked_param_type = "Sgp4SatelliteInput")] tle: &JsValue,
        #[wasm_bindgen(unchecked_param_type = "ReducedOrbitSourceDriftOptions")] options: JsValue,
    ) -> Result<ReducedOrbitDrift, JsValue> {
        self.drift_source(tle, options)
    }
}

impl PiecewiseOrbit {
    fn position_at(
        &self,
        query: JsValue,
        frame: &str,
        mode: ValidityMode,
    ) -> Result<Validated<Vec<f64>>, JsValue> {
        orbit::piecewise_position_with_validity(
            &self.inner,
            query_epoch(query)?,
            self.scale,
            frame_from_str(frame)?,
            mode,
        )
        .map(|found| map_value(found, |r| r.to_vec()))
        .map_err(piecewise_err)
    }

    fn state_at(
        &self,
        query: JsValue,
        frame: &str,
        mode: ValidityMode,
    ) -> Result<Validated<ReducedOrbitState>, JsValue> {
        orbit::piecewise_position_velocity_with_validity(
            &self.inner,
            query_epoch(query)?,
            self.scale,
            frame_from_str(frame)?,
            mode,
        )
        .map(|found| map_value(found, state_js))
        .map_err(piecewise_err)
    }

    fn drift_from(
        &self,
        truth: JsValue,
        threshold_m: f64,
        mode: ValidityMode,
    ) -> Result<Validated<ReducedOrbitDrift>, JsValue> {
        let truth = decode_samples(truth)?;
        orbit::piecewise_drift_with_validity(&self.inner, &truth, self.scale, threshold_m, mode)
            .map(|found| map_value(found, |report| drift_from_report(report, truth.len())))
            .map_err(piecewise_err)
    }

    fn drift_from_source(
        &self,
        source: &JsValue,
        options: JsValue,
        mode: ValidityMode,
    ) -> Result<Validated<ReducedOrbitDrift>, JsValue> {
        let options = SourceDriftOptionsInput::read(options)?;
        let sampling = options.sampling()?;
        let source = Source::read(source)?;
        source.check_scale(self.scale)?;
        orbit::drift_piecewise_reduced_orbit_source_with_validity(
            &self.inner,
            source.core(&sampling)?,
            options.to_core(&sampling),
            mode,
        )
        .map(|found| {
            map_value(found, |found| {
                drift_from_report(found.report, found.requested_samples)
            })
        })
        .map_err(source_error)
    }
}

/// Fit a piecewise reduced-orbit model: tile `[t0, t1]` into segments of
/// `segmentSeconds` and fit each independently.
///
/// `samples` is an array of `{ epoch, xM, yM, zM }` (ECEF metres), `scale` the
/// time scale the epochs are expressed in, and `model` is `"circular_secular"`
/// or `"eccentric_secular"`. `t0` / `t1` are `{ year, month, day, hour, minute,
/// second }` calendar epochs in that scale. A sample outside the UT1 table throws;
/// `fitPiecewiseReducedOrbitWithValidity` can accept it.
#[wasm_bindgen(js_name = fitPiecewiseReducedOrbit)]
pub fn fit_piecewise_reduced_orbit(
    #[wasm_bindgen(unchecked_param_type = "readonly ReducedOrbitEcefSample[]")] samples: JsValue,
    scale: TimeScale,
    model: &str,
    #[wasm_bindgen(unchecked_param_type = "ReducedOrbitCalendarEpoch")] t0: JsValue,
    #[wasm_bindgen(unchecked_param_type = "ReducedOrbitCalendarEpoch")] t1: JsValue,
    segment_seconds: f64,
) -> Result<PiecewiseOrbit, JsValue> {
    strict(|mode| fit_piecewise_samples(samples, scale, model, [t0, t1], segment_seconds, mode))
}

/// `fitPiecewiseReducedOrbit` under a UT1 validity policy, `"strict"` (the default) or
/// `"permissive"`.
#[wasm_bindgen(
    js_name = fitPiecewiseReducedOrbitWithValidity,
    unchecked_return_type = "Ut1Validated<PiecewiseOrbit>"
)]
pub fn fit_piecewise_reduced_orbit_with_validity(
    #[wasm_bindgen(unchecked_param_type = "readonly ReducedOrbitEcefSample[]")] samples: JsValue,
    scale: TimeScale,
    model: &str,
    #[wasm_bindgen(unchecked_param_type = "ReducedOrbitCalendarEpoch")] t0: JsValue,
    #[wasm_bindgen(unchecked_param_type = "ReducedOrbitCalendarEpoch")] t1: JsValue,
    segment_seconds: f64,
    ut1: Option<String>,
) -> Result<JsValue, JsValue> {
    let mode = ut1_validity(ut1)?;
    validated_js(fit_piecewise_samples(
        samples,
        scale,
        model,
        [t0, t1],
        segment_seconds,
        mode,
    )?)
}

fn fit_piecewise_samples(
    samples: JsValue,
    scale: TimeScale,
    model: &str,
    [t0, t1]: [JsValue; 2],
    segment_seconds: f64,
    mode: ValidityMode,
) -> Result<Validated<PiecewiseOrbit>, JsValue> {
    // `segmentSeconds` is exposed as a JS number; the core takes an `i64`. Guard
    // integrality and range here, then cast, so the value crosses as a plain
    // number rather than a `BigInt` and a degenerate length surfaces as a
    // `RangeError` before the core call. The core still rejects a sub-one-second
    // rounded segment with its own `InvalidSegment`.
    if !segment_seconds.is_finite()
        || segment_seconds.fract() != 0.0
        || segment_seconds.abs() > i64::MAX as f64
    {
        return Err(range_error(
            "segmentSeconds must be an integer number of seconds",
        ));
    }
    let samples = decode_samples(samples)?;
    let model = model_from_str(model)?;
    let scale: CoreTimeScale = scale.into();
    let t0: CalendarEpochInput =
        crate::decode::from_value(t0).map_err(|e| type_error(&format!("invalid t0 epoch: {e}")))?;
    let t1: CalendarEpochInput =
        crate::decode::from_value(t1).map_err(|e| type_error(&format!("invalid t1 epoch: {e}")))?;
    steps_fit::<[f64; 32]>(
        t1.j2000_seconds() - t0.j2000_seconds(),
        segment_seconds,
        "the span over segmentSeconds",
    )?;
    orbit::fit_piecewise_with_validity(
        &samples,
        scale,
        model,
        t0.to_core(),
        t1.to_core(),
        segment_seconds as i64,
        mode,
    )
    .map(|found| map_value(found, |inner| PiecewiseOrbit { inner, scale }))
    .map_err(piecewise_err)
}

/// Source-backed piecewise reduced-orbit fit result.
#[wasm_bindgen]
pub struct PiecewiseOrbitSourceFit {
    inner: CorePiecewiseOrbit,
    scale: CoreTimeScale,
    requested_samples: usize,
}

#[wasm_bindgen]
impl PiecewiseOrbitSourceFit {
    /// The fitted piecewise reduced-orbit model.
    #[wasm_bindgen(getter)]
    pub fn orbit(&self) -> PiecewiseOrbit {
        PiecewiseOrbit {
            inner: self.inner.clone(),
            scale: self.scale,
        }
    }

    /// Number of samples requested from the source.
    #[wasm_bindgen(getter, js_name = requestedSamples)]
    pub fn requested_samples(&self) -> usize {
        self.requested_samples
    }

    /// Number of source samples used by all fitted segments.
    #[wasm_bindgen(getter, js_name = usedSamples)]
    pub fn used_samples(&self) -> usize {
        self.inner
            .segments
            .iter()
            .map(|segment| segment.orbit.stats.n_samples)
            .sum()
    }
}

fn fit_piecewise_source(
    source: &JsValue,
    options: JsValue,
    mode: ValidityMode,
) -> Result<Validated<PiecewiseOrbitSourceFit>, JsValue> {
    let options = PiecewiseSourceFitOptionsInput::read(options)?;
    let sampling = options.sampling()?;
    let source = Source::read(source)?;
    let core = PiecewiseOrbitSourceFitOptions::new(
        sampling.steps,
        model_from_str(&options.model)?,
        options.segment_seconds,
    )
    .with_max_steps(sampling.max_steps);
    orbit::fit_piecewise_reduced_orbit_source_with_validity(source.core(&sampling)?, core, mode)
        .map(|found| {
            map_value(found, |found| PiecewiseOrbitSourceFit {
                inner: found.orbit,
                scale: source.scale(),
                requested_samples: found.requested_samples,
            })
        })
        .map_err(source_error)
}

/// Sample a product or a satellite for SGP4 and fit a piecewise reduced orbit, as
/// `fitReducedOrbitSource` with segments of `segmentSeconds`.
#[wasm_bindgen(js_name = fitPiecewiseReducedOrbitSource)]
pub fn fit_piecewise_reduced_orbit_source(
    #[wasm_bindgen(unchecked_param_type = "ReducedOrbitSourceInput")] source: &JsValue,
    #[wasm_bindgen(unchecked_param_type = "PiecewiseOrbitSourceFitOptions")] options: JsValue,
) -> Result<PiecewiseOrbitSourceFit, JsValue> {
    strict(|mode| fit_piecewise_source(source, options, mode))
}

/// `fitPiecewiseReducedOrbitSource` under a UT1 validity policy, `"strict"` (the default)
/// or `"permissive"`.
#[wasm_bindgen(
    js_name = fitPiecewiseReducedOrbitSourceWithValidity,
    unchecked_return_type = "Ut1Validated<PiecewiseOrbitSourceFit>"
)]
pub fn fit_piecewise_reduced_orbit_source_with_validity(
    #[wasm_bindgen(unchecked_param_type = "ReducedOrbitSourceInput")] source: &JsValue,
    #[wasm_bindgen(unchecked_param_type = "PiecewiseOrbitSourceFitOptions")] options: JsValue,
    ut1: Option<String>,
) -> Result<JsValue, JsValue> {
    validated_js(fit_piecewise_source(source, options, ut1_validity(ut1)?)?)
}

/// `fitPiecewiseReducedOrbitSource` of one satellite of an `Sp3`.
#[wasm_bindgen(js_name = fitPiecewiseReducedOrbitSp3)]
pub fn fit_piecewise_reduced_orbit_sp3(
    #[wasm_bindgen(unchecked_param_type = "Sp3")] sp3: &JsValue,
    satellite: &str,
    #[wasm_bindgen(unchecked_param_type = "PiecewiseOrbitSourceFitOptions")] options: JsValue,
) -> Result<PiecewiseOrbitSourceFit, JsValue> {
    fit_piecewise_reduced_orbit_source(sp3, with_satellite(&options, satellite)?)
}

/// `fitPiecewiseReducedOrbitSource` of a satellite for SGP4.
#[wasm_bindgen(js_name = fitPiecewiseReducedOrbitTle)]
pub fn fit_piecewise_reduced_orbit_tle(
    #[wasm_bindgen(unchecked_param_type = "Sgp4SatelliteInput")] tle: &JsValue,
    #[wasm_bindgen(unchecked_param_type = "PiecewiseOrbitSourceFitOptions")] options: JsValue,
) -> Result<PiecewiseOrbitSourceFit, JsValue> {
    fit_piecewise_reduced_orbit_source(tle, options)
}

#[derive(Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
struct ReducedOrbitElementsInput {
    model: String,
    epoch: CalendarEpochInput,
    a_m: f64,
    e: f64,
    i_rad: f64,
    raan_rad: f64,
    raan_rate_rad_s: f64,
    raan_rate_j2_rad_s: f64,
    arg_lat_rad: f64,
    mean_motion_rad_s: f64,
    h: f64,
    k: f64,
    arg_perigee_rad: f64,
}

/// Mean secular orbital elements for a reduced-orbit model.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq)]
pub struct ReducedOrbitElements(Elements);

#[wasm_bindgen]
impl ReducedOrbitElements {
    /// Compare all element fields by value.
    pub fn equals(&self, other: &ReducedOrbitElements) -> bool {
        self.0 == other.0
    }

    /// Construct secular reduced-orbit elements from a plain object.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_param_type = "ReducedOrbitElementsInput")] input: JsValue,
    ) -> Result<Self, JsValue> {
        reject_unknown_keys(
            &input,
            "reduced orbit elements",
            &[
                "model",
                "epoch",
                "aM",
                "e",
                "iRad",
                "raanRad",
                "raanRateRadS",
                "raanRateJ2RadS",
                "argLatRad",
                "meanMotionRadS",
                "h",
                "k",
                "argPerigeeRad",
            ],
        )?;
        if let Ok(epoch) = js_sys::Reflect::get(&input, &JsValue::from_str("epoch")) {
            if !epoch.is_null() && !epoch.is_undefined() {
                reject_unknown_keys(
                    &epoch,
                    "epoch",
                    &["year", "month", "day", "hour", "minute", "second"],
                )?;
            }
        }
        let input: ReducedOrbitElementsInput = crate::decode::part_from_value(input)
            .map_err(|error| type_error(&format!("invalid reduced orbit elements: {error}")))?;
        Ok(Self(Elements {
            model: model_from_str(&input.model)?,
            epoch: input.epoch.to_core(),
            a_m: input.a_m,
            e: input.e,
            i_rad: input.i_rad,
            raan_rad: input.raan_rad,
            raan_rate_rad_s: input.raan_rate_rad_s,
            raan_rate_j2_rad_s: input.raan_rate_j2_rad_s,
            arg_lat_rad: input.arg_lat_rad,
            mean_motion_rad_s: input.mean_motion_rad_s,
            h: input.h,
            k: input.k,
            arg_perigee_rad: input.arg_perigee_rad,
        }))
    }

    /// Model label, `"circular_secular"` or `"eccentric_secular"`.
    #[wasm_bindgen(
        getter,
        unchecked_return_type = "\"circular_secular\" | \"eccentric_secular\""
    )]
    pub fn model(&self) -> String {
        model_label(self.0.model).to_owned()
    }

    /// Reference epoch `t0`.
    #[wasm_bindgen(getter, unchecked_return_type = "ReducedOrbitCalendarEpoch")]
    pub fn epoch(&self) -> Result<JsValue, JsValue> {
        to_plain_js(
            &CalendarEpochInput::from_core(self.0.epoch),
            "calendar epoch",
        )
    }

    /// Semi-major axis `a`, metres.
    #[wasm_bindgen(getter, js_name = aM)]
    pub fn a_m(&self) -> f64 {
        self.0.a_m
    }

    /// Eccentricity.
    #[wasm_bindgen(getter)]
    pub fn e(&self) -> f64 {
        self.0.e
    }

    /// Inclination `i`, radians.
    #[wasm_bindgen(getter, js_name = iRad)]
    pub fn i_rad(&self) -> f64 {
        self.0.i_rad
    }

    /// Right ascension of the ascending node at `t0`, radians.
    #[wasm_bindgen(getter, js_name = raanRad)]
    pub fn raan_rad(&self) -> f64 {
        self.0.raan_rad
    }

    /// Nodal regression rate, radians per second.
    #[wasm_bindgen(getter, js_name = raanRateRadS)]
    pub fn raan_rate_rad_s(&self) -> f64 {
        self.0.raan_rate_rad_s
    }

    /// J2 nodal-regression seed, radians per second.
    #[wasm_bindgen(getter, js_name = raanRateJ2RadS)]
    pub fn raan_rate_j2_rad_s(&self) -> f64 {
        self.0.raan_rate_j2_rad_s
    }

    /// Argument of latitude at `t0`, radians.
    #[wasm_bindgen(getter, js_name = argLatRad)]
    pub fn arg_lat_rad(&self) -> f64 {
        self.0.arg_lat_rad
    }

    /// Mean motion `n`, radians per second.
    #[wasm_bindgen(getter, js_name = meanMotionRadS)]
    pub fn mean_motion_rad_s(&self) -> f64 {
        self.0.mean_motion_rad_s
    }

    /// Eccentricity vector component `h = e * sin(omega)`.
    #[wasm_bindgen(getter)]
    pub fn h(&self) -> f64 {
        self.0.h
    }

    /// Eccentricity vector component `k = e * cos(omega)`.
    #[wasm_bindgen(getter)]
    pub fn k(&self) -> f64 {
        self.0.k
    }

    /// Argument of perigee `omega`, radians.
    #[wasm_bindgen(getter, js_name = argPerigeeRad)]
    pub fn arg_perigee_rad(&self) -> f64 {
        self.0.arg_perigee_rad
    }
}

#[derive(Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
struct GcrsSampleInput {
    elapsed_s: f64,
    position_m: Vec<f64>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct TrustRegionOptionsInput {
    gtol: Option<f64>,
    ftol: Option<f64>,
    xtol: Option<f64>,
    max_nfev: Option<usize>,
}

/// Fit secular reduced-orbit elements to inertial GCRS positions
/// `{ elapsedS, positionM }` with caller-supplied diagonal parameter scales using
/// the core-provided `NetlibNumerics` backend.
#[wasm_bindgen(js_name = fitGcrsTrustRegion)]
pub fn fit_gcrs_trust_region(
    #[wasm_bindgen(unchecked_param_type = "GcrsPositionSample[]")] samples: JsValue,
    initial: &ReducedOrbitElements,
    #[wasm_bindgen(unchecked_param_type = "TimeScale")] scale: f64,
    parameter_scales: &[f64],
    #[wasm_bindgen(unchecked_optional_param_type = "TrustRegionFitOptions | null")]
    options: JsValue,
) -> Result<ReducedOrbit, JsValue> {
    let scale: CoreTimeScale = time_scale_arg(scale)?.into();
    if crate::decode::is_array(&samples)? {
        for (index, item) in crate::decode::array_from(&samples)?.iter().enumerate() {
            reject_unknown_keys(
                &item,
                &format!("samples[{index}]"),
                &["elapsedS", "positionM"],
            )?;
        }
    }
    let sample_inputs: Vec<GcrsSampleInput> = crate::decode::from_value(samples)
        .map_err(|error| type_error(&format!("invalid GCRS samples: {error}")))?;
    let samples: Vec<(f64, [f64; 3])> = sample_inputs
        .into_iter()
        .enumerate()
        .map(|(index, sample)| {
            let pos =
                crate::marshal::vec3(&format!("samples[{index}].positionM"), &sample.position_m)?;
            Ok((sample.elapsed_s, pos))
        })
        .collect::<Result<Vec<_>, JsValue>>()?;

    let mut solve_options = SolveOptions::default();
    if !options.is_null() && !options.is_undefined() {
        reject_unknown_keys(
            &options,
            "trust-region options",
            &["gtol", "ftol", "xtol", "maxNfev"],
        )?;
        let opts: TrustRegionOptionsInput = crate::decode::part_from_value(options)
            .map_err(|error| type_error(&format!("invalid trust-region options: {error}")))?;
        if let Some(gtol) = opts.gtol {
            solve_options.gtol = gtol;
        }
        if let Some(ftol) = opts.ftol {
            solve_options.ftol = ftol;
        }
        if let Some(xtol) = opts.xtol {
            solve_options.xtol = xtol;
        }
        if let Some(max_nfev) = opts.max_nfev {
            solve_options.max_nfev = max_nfev;
        }
    }

    let numerics = NetlibNumerics;
    let inner = orbit::fit_gcrs_trust_region(
        &samples,
        &initial.0,
        scale,
        parameter_scales,
        &solve_options,
        &numerics,
    )
    .map_err(reduced_orbit_error)?;
    Ok(ReducedOrbit { inner, scale })
}

/// Evaluate inertial GCRS position (m) and velocity (m/s) directly at an offset
/// in seconds from `elements.epoch`.
#[wasm_bindgen(js_name = positionVelocityGcrsAtOffset)]
pub fn position_velocity_gcrs_at_offset(
    elements: &ReducedOrbitElements,
    elapsed_seconds: f64,
    #[wasm_bindgen(unchecked_param_type = "TimeScale")] scale: f64,
) -> Result<ReducedOrbitState, JsValue> {
    let scale: CoreTimeScale = time_scale_arg(scale)?.into();
    let (r, v) = orbit::position_velocity_gcrs_at_offset(&elements.0, elapsed_seconds, scale)
        .map_err(reduced_orbit_error)?;
    Ok(ReducedOrbitState {
        position_m: r.to_vec(),
        velocity_m_s: v.to_vec(),
    })
}

#[wasm_bindgen(typescript_custom_section)]
const REDUCED_ORBIT_TYPES: &str = r#"
/** Details of a reduced-orbit fit or evaluation failure. */
export type ReducedOrbitErrorDetail =
    | { kind: "tooFewSamples"; got: number; required: number }
    | { kind: "invalidWindow" }
    | { kind: "singularPlaneFit" }
    | { kind: "raanAmbiguous" }
    | { kind: "singular"; source: { kind: "singularJacobian" } | { kind: "invalidInput"; field: string; reason: string } }
    | { kind: "fitDidNotConverge" }
    | { kind: "invalidInput"; field: string; reason: string }
    | { kind: "ut1OutsideCoverage"; reason: Ut1DegradeReason };

/** Error thrown when a reduced-orbit fit or evaluation is refused. */
export interface ReducedOrbitError extends Error {
    readonly name: "ReducedOrbitError";
    readonly kind: ReducedOrbitErrorDetail["kind"];
    readonly detail: ReducedOrbitErrorDetail;
}

/** Calendar epoch for reduced-orbit elements. */
export interface ReducedOrbitCalendarEpoch {
    year: number;
    month: number;
    day: number;
    hour: number;
    minute: number;
    second: number;
}

/** Input fields for constructing `ReducedOrbitElements`. */
export interface ReducedOrbitElementsInput {
    model: "circular_secular" | "eccentric_secular";
    epoch: ReducedOrbitCalendarEpoch;
    aM: number;
    e: number;
    iRad: number;
    raanRad: number;
    raanRateRadS: number;
    raanRateJ2RadS: number;
    argLatRad: number;
    meanMotionRadS: number;
    h: number;
    k: number;
    argPerigeeRad: number;
}

/** Inertial GCRS position sample at an offset in seconds from the reference epoch. */
export interface GcrsPositionSample {
    elapsedS: number;
    positionM: Vec3;
}

/** Optional tolerances and evaluation budget for `fitGcrsTrustRegion`. */
export interface TrustRegionFitOptions {
    gtol?: number | null;
    ftol?: number | null;
    xtol?: number | null;
    maxNfev?: number | null;
}
"#;
