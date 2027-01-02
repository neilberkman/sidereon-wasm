//! Sample-backed precise-ephemeris source and geometry-only batch range
//! prediction.
//!
//! The canonical precise-ephemeris intermediate representation is a set of
//! per-satellite ECEF position (+ optional clock) samples on a time axis; SP3
//! text is one serialization of it. This module marshals that IR across the JS
//! boundary as plain objects, builds the sample-backed source
//! (`sidereon_core::sp3::PreciseEphemerisSamples`, an
//! `ObservableEphemerisSource`), extracts the samples from a parsed SP3 product,
//! and runs the geometry-only batch predictor
//! (`sidereon_core::observables::predict_ranges`) over either source in one call.
//!
//! Every value delegates to `sidereon-core`; this module only marshals JS input
//! and output. The batch predictor is the serial reference kernel; the binding
//! never spawns the rayon thread pool the parallel variants use.

use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

use sidereon_core::astro::time::{
    instant_from_julian_date_split, split_julian_date_from_binary_j2000_seconds, Instant,
    InstantRepr, JulianDateSplit, TimeModelError, TimeScale,
};
use sidereon_core::ephemeris::PreciseEphemerisStateSample as CoreStateSample;
use sidereon_core::ephemeris::{
    sample_with_limit as core_sample, EphemerisSampleStatus,
    ObservableStateBatch as CoreObservableStateBatch,
    ObservableStateElementStatus as CoreObservableStateElementStatus,
    PreciseEphemerisAccuracySample as CoreAccuracySample,
    PreciseEphemerisInterpolant as CorePreciseEphemerisInterpolant,
    PreciseEphemerisSample as CoreSample, PreciseEphemerisSamples as CoreSamples,
    PreciseSamplesError, Sp3AccuracyValue as CoreAccuracyValue, Sp3InterpolationOptions,
    DEFAULT_MAX_SAMPLE_ROWS, OBSERVABLE_STATE_MISSING_POSITION_ECEF_M,
};
use sidereon_core::observables::{
    observable_states_at_j2000_s as core_observable_states_at_j2000_s,
    observable_states_at_shared_j2000_s as core_observable_states_at_shared_j2000_s,
    ObservableEphemerisSource, ObservablesError as CoreObservablesError,
};
#[cfg(feature = "positioning")]
use sidereon_core::observables::{
    predict_ranges as core_predict_ranges,
    predict_ranges_with_media as core_predict_ranges_with_media, MediaRangePrediction,
    RangePrediction, RangePredictionRequest,
};
use sidereon_core::positioning::EphemerisSource;
use sidereon_core::GnssSatelliteId;

use crate::core_error::{core_error_js, observables_error_js, ObservablesErrorDetail};
use crate::error::{engine_error, error_with_detail, range_error, to_plain_js, type_error};
use crate::frames::{ExactEpochQueryValue, TimeScale as JsTimeScale};
use crate::marshal::{instant_to_j2000_seconds, same_second, time_input_error};
use crate::rinex_nav::BroadcastEphemeris;
use crate::sp3::{
    precise_clock_relativity_at_query, precise_variance_at_queries,
    selected_position_clock_at_queries, sp3_state_from_core, transmit_epoch_clock_at_queries,
    velocity_selected_at_query, Sp3, Sp3State,
};

#[wasm_bindgen(typescript_custom_section)]
const EPHEMERIS_SAMPLE_TYPES: &str = r#"
export interface EphemerisSampleRow {
  sat: string;
  epochJ2000S: number;
  status: "valid" | "gap";
  positionEcefM: [number, number, number] | null;
  clockS: number | null;
}
"#;

#[cfg(feature = "positioning")]
#[wasm_bindgen(typescript_custom_section)]
const RANGE_REQUEST_TYPES: &str = r#"
export interface RangePredictionRequest {
  /** A satellite token such as `"G01"`. */
  sat: string;
  receiverEcefM: Vec3;
  tRxJ2000S: number;
}

export interface RangePrediction {
  geometricRangeM: number;
  satClockS: number | null;
  transmitTimeJ2000S: number;
  satPosEcefM: [number, number, number];
}

/** A range with the media delays added. */
export interface MediaRangePrediction {
  prediction: RangePrediction;
  rangeM: number;
  media: AppliedMediaCorrections;
}
"#;

fn parse_sat(token: &str) -> Result<GnssSatelliteId, JsValue> {
    token
        .parse::<GnssSatelliteId>()
        .map_err(|e| type_error(&format!("invalid satellite token {token:?}: {e}")))
}

/// Serialize a value to a plain JS object/array, mapping `None` to `null` and
/// Rust arrays to JS arrays.
fn to_js<T: Serialize>(value: &T) -> Result<JsValue, JsValue> {
    value
        .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
        .map_err(|e| engine_error(format!("failed to serialize result: {e}")))
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum InstantRepresentationJs {
    JulianDate {
        #[serde(rename = "jdWhole")]
        jd_whole: f64,
        fraction: f64,
    },
    Nanos {
        nanos: String,
    },
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
pub(crate) struct InstantJs {
    pub(crate) scale: String,
    pub(crate) representation: InstantRepresentationJs,
}

pub(crate) fn instant_to_js(epoch: &Instant) -> InstantJs {
    let representation = match epoch.repr {
        InstantRepr::JulianDate(split) => InstantRepresentationJs::JulianDate {
            jd_whole: split.jd_whole,
            fraction: split.fraction,
        },
        InstantRepr::Nanos(nanos) => InstantRepresentationJs::Nanos {
            nanos: nanos.to_string(),
        },
    };
    InstantJs {
        scale: epoch.scale.abbrev().to_owned(),
        representation,
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TimeModelErrorDetailJs {
    kind: &'static str,
    field: &'static str,
    reason: &'static str,
    message: String,
}

fn time_model_error_to_js(error: TimeModelError) -> JsValue {
    let (field, reason) = match error {
        TimeModelError::InvalidInput { field, reason } => (field, reason),
    };
    let message = error.to_string();
    let detail = TimeModelErrorDetailJs {
        kind: "INVALID_INPUT",
        field,
        reason,
        message: message.clone(),
    };
    error_with_detail("Error", &message, &detail)
}

pub(crate) fn instant_from_js(value: InstantJs) -> Result<Instant, JsValue> {
    let scale = match value.scale.as_str() {
        "UTC" => TimeScale::Utc,
        "TAI" => TimeScale::Tai,
        "TT" => TimeScale::Tt,
        "TCG" => TimeScale::Tcg,
        "TDB" => TimeScale::Tdb,
        "TCB" => TimeScale::Tcb,
        "GPST" => TimeScale::Gpst,
        "GST" => TimeScale::Gst,
        "BDT" => TimeScale::Bdt,
        "GLONASST" => TimeScale::Glonasst,
        "QZSST" => TimeScale::Qzsst,
        _ => return Err(type_error("instant scale is not recognized")),
    };
    match value.representation {
        InstantRepresentationJs::JulianDate { jd_whole, fraction } => {
            instant_from_julian_date_split(scale, jd_whole, fraction)
                .map_err(|error| time_model_error_to_js(time_input_error(error)))
        }
        InstantRepresentationJs::Nanos { nanos } => nanos
            .parse::<i128>()
            .map(|nanos| Instant::from_nanos(scale, nanos))
            .map_err(|_| range_error("instant nanos must be a signed 128-bit decimal integer")),
    }
}

/// The Julian-date split of a J2000 second: the opening civil midnight and the
/// nearest fraction of the day.
pub(crate) fn j2000_to_split(t_j2000_s: f64) -> Result<JulianDateSplit, JsValue> {
    if !t_j2000_s.is_finite() {
        return Err(range_error("sample epoch must be a finite number"));
    }
    split_julian_date_from_binary_j2000_seconds(t_j2000_s)
        .map_err(|error| time_model_error_to_js(time_input_error(error)))
}

/// One precise-ephemeris sample crossing the JS boundary: a satellite's ECEF
/// position (and optional clock) at one epoch, in SI units.
///
/// `epoch` is seconds since J2000 in the source's own time scale (the scale is
/// not carried: the geometry-only prediction and interpolation are scale-free,
/// keyed purely on J2000 seconds, mirroring the SP3 module's epoch numbers).
/// `positionEcefM` is the ITRF/IGS ECEF position `[x, y, z]` in meters, `clockS`
/// the satellite clock offset in seconds (`null` when the source carried none),
/// and `clockEvent` mirrors the SP3 `E` clock-event flag (defaults `false`): a
/// `true` splits the clock interpolation arc at a clock reset.
#[derive(Serialize, Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
struct SampleJs {
    sat: String,
    #[serde(default)]
    epoch: Option<f64>,
    #[serde(default)]
    instant: Option<InstantJs>,
    #[serde(deserialize_with = "crate::exact::vec3")]
    position_ecef_m: [f64; 3],
    #[serde(default)]
    clock_s: Option<f64>,
    #[serde(default)]
    clock_event: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
enum AccuracyValueJs {
    Known(f64),
    Unknown,
    TooLarge,
    InvalidBase,
    Overflow,
}

impl From<AccuracyValueJs> for CoreAccuracyValue {
    fn from(value: AccuracyValueJs) -> Self {
        match value {
            AccuracyValueJs::Known(value) => Self::Known(value),
            AccuracyValueJs::Unknown => Self::Unknown,
            AccuracyValueJs::TooLarge => Self::TooLarge,
            AccuracyValueJs::InvalidBase => Self::InvalidBase,
            AccuracyValueJs::Overflow => Self::Overflow,
        }
    }
}

impl From<CoreAccuracyValue> for AccuracyValueJs {
    fn from(value: CoreAccuracyValue) -> Self {
        match value {
            CoreAccuracyValue::Known(value) => Self::Known(value),
            CoreAccuracyValue::Unknown => Self::Unknown,
            CoreAccuracyValue::TooLarge => Self::TooLarge,
            CoreAccuracyValue::InvalidBase => Self::InvalidBase,
            CoreAccuracyValue::Overflow => Self::Overflow,
            _ => Self::Unknown,
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
struct AccuracySampleJs {
    sat: String,
    #[serde(default)]
    epoch: Option<f64>,
    #[serde(default)]
    instant: Option<InstantJs>,
    position_variance_m2: [AccuracyValueJs; 3],
    clock_variance_m2: AccuracyValueJs,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AccuracySampleErrorJs {
    kind: &'static str,
    satellite: Option<String>,
    message: String,
}

/// The time of a sample: its `instant` or, without one, the GPS time of `epoch`.
/// Stated together they have to be the same instant.
pub(crate) fn sample_epoch(
    epoch: Option<f64>,
    instant: Option<InstantJs>,
    what: &str,
) -> Result<Instant, JsValue> {
    let Some(instant) = instant else {
        let seconds = epoch.ok_or_else(|| {
            type_error(&format!(
                "{what} requires either epoch seconds or an exact instant"
            ))
        })?;
        return Ok(Instant::from_julian_date(
            TimeScale::Gpst,
            j2000_to_split(seconds)?,
        ));
    };
    let instant = instant_from_js(instant)?;
    if let Some(epoch) = epoch {
        let stated = instant_to_j2000_seconds(&instant);
        if !same_second(stated, epoch) {
            return Err(range_error(&format!(
                "{what} epoch {epoch} is not the second {stated} of its instant"
            )));
        }
    }
    Ok(instant)
}

pub(crate) fn decode_core_samples(samples: JsValue) -> Result<Vec<CoreSample>, JsValue> {
    let samples: Vec<SampleJs> = crate::decode::from_value(samples)
        .map_err(|e| type_error(&format!("invalid samples: {e}")))?;

    let mut core_samples = Vec::with_capacity(samples.len());
    for sample in samples {
        let sat = parse_sat(&sample.sat)?;
        let epoch = sample_epoch(sample.epoch, sample.instant, "sample")?;
        core_samples.push(CoreSample {
            sat,
            epoch,
            position_ecef_m: sample.position_ecef_m,
            clock_s: sample.clock_s,
            clock_event: sample.clock_event,
        });
    }
    Ok(core_samples)
}

fn decode_accuracy_samples(samples: JsValue) -> Result<Vec<CoreAccuracySample>, JsValue> {
    let samples: Vec<AccuracySampleJs> = crate::decode::from_value(samples)
        .map_err(|e| type_error(&format!("invalid accuracy samples: {e}")))?;
    samples
        .into_iter()
        .map(|sample| {
            let sat = parse_sat(&sample.sat)?;
            let epoch = sample_epoch(sample.epoch, sample.instant, "accuracy sample")?;
            Ok(CoreAccuracySample::new(
                sat,
                epoch,
                sample.position_variance_m2.map(Into::into),
                sample.clock_variance_m2.into(),
            ))
        })
        .collect()
}

/// Map a sample-source validation failure to the JS exception a caller expects.
fn samples_error(err: PreciseSamplesError) -> JsValue {
    let (kind, satellite, uses_typed_error) = match &err {
        PreciseSamplesError::Empty => ("EMPTY", None, false),
        PreciseSamplesError::SingleSampleSatellite(satellite) => (
            "SINGLE_SAMPLE_SATELLITE",
            Some(satellite.to_string()),
            false,
        ),
        PreciseSamplesError::NonMonotonicEpochs(satellite) => {
            ("NON_MONOTONIC_EPOCHS", Some(satellite.to_string()), false)
        }
        PreciseSamplesError::MixedTimeScales => ("MIXED_TIME_SCALES", None, false),
        PreciseSamplesError::EpochNotRepresentable(satellite) => (
            "EPOCH_NOT_REPRESENTABLE",
            Some(satellite.to_string()),
            false,
        ),
        PreciseSamplesError::NonFiniteSample(satellite) => {
            ("NON_FINITE_SAMPLE", Some(satellite.to_string()), false)
        }
        PreciseSamplesError::AccuracySamplesMismatch => ("ACCURACY_SAMPLES_MISMATCH", None, true),
        PreciseSamplesError::InvalidAccuracyValue(satellite) => {
            ("INVALID_ACCURACY_VALUE", Some(satellite.to_string()), true)
        }
        _ => ("UNKNOWN", None, false),
    };
    let details = AccuracySampleErrorJs {
        kind,
        satellite,
        message: err.to_string(),
    };
    if uses_typed_error {
        return error_with_detail("PreciseSamplesError", &details.message, &details);
    }
    let detail_value = match to_plain_js(&details, "precise sample error detail") {
        Ok(value) => value,
        Err(error) => return error,
    };
    let range_error: JsValue = js_sys::RangeError::new(&details.message).into();
    match js_sys::Reflect::set(&range_error, &JsValue::from_str("detail"), &detail_value) {
        Ok(true) => range_error,
        Ok(false) => engine_error(format!(
            "{} (the typed detail could not be attached to the error)",
            details.message
        )),
        Err(_) => engine_error(format!(
            "{} (attaching the typed detail threw)",
            details.message
        )),
    }
}

/// A precise-ephemeris source built from samples rather than parsed SP3 text.
///
/// Implements the same `ObservableEphemerisSource` contract as a parsed [`Sp3`]
/// product and shares its interpolation substrate, so `predictRanges` accepts
/// either handle. Build one with `preciseEphemerisSamplesFromSamples`.
#[wasm_bindgen]
pub struct PreciseEphemerisSampleSource {
    pub(crate) inner: CoreSamples,
}

#[wasm_bindgen]
impl PreciseEphemerisSampleSource {
    /// The satellites this source can interpolate (e.g. `"G01"`), ascending.
    #[wasm_bindgen(getter)]
    pub fn satellites(&self) -> Vec<String> {
        self.inner.satellites().map(|sat| sat.to_string()).collect()
    }

    /// Evaluate one satellite state at an exact epoch query.
    #[wasm_bindgen(js_name = stateAtExactQuery)]
    pub fn state_at_exact_query(
        &self,
        satellite: &str,
        query: &ExactEpochQueryValue,
    ) -> Result<Sp3State, JsValue> {
        let satellite = parse_sat(satellite)?;
        CorePreciseEphemerisInterpolant::from_precise_ephemeris_samples(&self.inner)
            .position_at_epoch_query(satellite, &query.core())
            .map(sp3_state_from_core)
            .map_err(|error| core_error_js(&error))
    }

    #[wasm_bindgen(js_name = ephemerisVarianceAtExactQuery)]
    pub fn ephemeris_variance_at_exact_query(
        &self,
        satellite: &str,
        state_epoch: &ExactEpochQueryValue,
        selection_epoch: &ExactEpochQueryValue,
    ) -> Result<f64, JsValue> {
        let satellite = parse_sat(satellite)?;
        let interpolant =
            CorePreciseEphemerisInterpolant::from_precise_ephemeris_samples(&self.inner);
        Ok(precise_variance_at_queries(
            &interpolant,
            satellite,
            state_epoch,
            selection_epoch,
        ))
    }

    #[wasm_bindgen(js_name = selectedPositionClockAtExactQueries, unchecked_return_type = "Ut1Validated<SelectedPositionClock> | null")]
    pub fn selected_position_clock_at_exact_queries(
        &self,
        satellite: &str,
        state_epoch: &ExactEpochQueryValue,
        selection_epoch: &ExactEpochQueryValue,
    ) -> Result<JsValue, JsValue> {
        let satellite = parse_sat(satellite)?;
        let interpolant =
            CorePreciseEphemerisInterpolant::from_precise_ephemeris_samples(&self.inner);
        selected_position_clock_at_queries(&interpolant, satellite, state_epoch, selection_epoch)
    }

    #[wasm_bindgen(js_name = transmitEpochClockAtExactQueries, unchecked_return_type = "Ut1Validated<number> | null")]
    pub fn transmit_epoch_clock_at_exact_queries(
        &self,
        satellite: &str,
        state_epoch: &ExactEpochQueryValue,
        selection_epoch: &ExactEpochQueryValue,
    ) -> Result<JsValue, JsValue> {
        let satellite = parse_sat(satellite)?;
        let interpolant =
            CorePreciseEphemerisInterpolant::from_precise_ephemeris_samples(&self.inner);
        transmit_epoch_clock_at_queries(&interpolant, satellite, state_epoch, selection_epoch)
    }

    #[wasm_bindgen(
        js_name = clockRelativityAtExactQuery,
        unchecked_return_type = "ClockRelativity"
    )]
    pub fn clock_relativity_at_exact_query(
        &self,
        satellite: &str,
        state_epoch: &ExactEpochQueryValue,
        position_ecef_m: Vec<f64>,
    ) -> Result<JsValue, JsValue> {
        let satellite = parse_sat(satellite)?;
        let position_ecef_m: [f64; 3] = position_ecef_m
            .try_into()
            .map_err(|_| type_error("positionEcefM must contain exactly three coordinates"))?;
        let interpolant =
            CorePreciseEphemerisInterpolant::from_precise_ephemeris_samples(&self.inner);
        precise_clock_relativity_at_query(&interpolant, satellite, state_epoch, position_ecef_m)
    }

    /// Time scale this source's epochs are queried in, or `undefined` if undeclared.
    #[wasm_bindgen(getter, js_name = queryTimeScale)]
    pub fn query_time_scale(&self) -> Option<JsTimeScale> {
        let interpolant =
            CorePreciseEphemerisInterpolant::from_precise_ephemeris_samples(&self.inner);
        EphemerisSource::query_time_scale(&interpolant).map(Into::into)
    }

    /// Position in ECEF metres and optional clock offset in seconds at `tJ2000S`
    /// for the record selected at `selectionJ2000S`, returning `null` when no
    /// position is available.
    #[wasm_bindgen(
        js_name = positionOptionalClockSelectedAtJ2000S,
        unchecked_return_type = "Ut1Validated<SelectedPositionOptionalClock> | null"
    )]
    pub fn position_optional_clock_selected_at_j2000_s(
        &self,
        satellite: &str,
        t_j2000_s: f64,
        selection_j2000_s: f64,
    ) -> Result<JsValue, JsValue> {
        let satellite = parse_sat(satellite)?;
        let interpolant =
            CorePreciseEphemerisInterpolant::from_precise_ephemeris_samples(&self.inner);
        crate::sp3::position_optional_clock_selected_at_j2000_s(
            &interpolant,
            satellite,
            t_j2000_s,
            selection_j2000_s,
        )
    }

    /// View this sample source as a polymorphic [`EphemerisSource`] handle.
    #[wasm_bindgen(js_name = asEphemerisSource)]
    pub fn as_ephemeris_source(&self) -> crate::ephemeris_source::EphemerisSource {
        crate::ephemeris_source::EphemerisSource::from_precise_samples(self.inner.clone())
    }

    /// Satellite ECEF velocity in m/s at a split transmission epoch for the record selected at reception.
    #[wasm_bindgen(js_name = velocitySelectedAtExactQuery)]
    pub fn velocity_selected_at_exact_query(
        &self,
        satellite: &str,
        state_epoch: &ExactEpochQueryValue,
        selection_j2000_s: f64,
    ) -> Result<Vec<f64>, JsValue> {
        let satellite = parse_sat(satellite)?;
        velocity_selected_at_query(&self.inner, satellite, state_epoch, selection_j2000_s)
    }

    /// Predict geometric ranges for many requests in one call. See the shared
    /// `predictRanges` contract;
    /// this is the sample-source entry point.
    #[cfg(feature = "positioning")]
    #[wasm_bindgen(js_name = predictRanges, unchecked_return_type = "RangePrediction[]")]
    pub fn predict_ranges(
        &self,
        #[wasm_bindgen(unchecked_param_type = "readonly RangePredictionRequest[]")]
        requests: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "PredictOptions | null")] options: JsValue,
    ) -> Result<JsValue, JsValue> {
        predict_ranges_over(&self.inner, requests, options)
    }

    /// Query ECEF position and optional clock for parallel satellite and epoch
    /// arrays against this sample-backed precise source.
    ///
    /// `satellites[i]` is evaluated at `epochsJ2000S[i]`, where epochs are
    /// seconds since J2000 on the source time scale. The returned plain object
    /// has aligned `positionsEcefM`, `clocksS`, `statuses`, and
    /// `elementResults` arrays. Failed elements use the core missing-position
    /// sentinel and carry the scalar engine error in `elementResults[i].error`
    /// plus structured detail in `elementResults[i].detail`.
    #[wasm_bindgen(
        js_name = observableStatesAtJ2000S,
        unchecked_return_type = "PreciseObservableStateBatch"
    )]
    pub fn observable_states_at_j2000_s(
        &self,
        #[wasm_bindgen(unchecked_param_type = "readonly string[]")] satellites: JsValue,
        #[wasm_bindgen(unchecked_param_type = "NumberArray")] epochs_j2000_s: JsValue,
    ) -> Result<JsValue, JsValue> {
        observable_states_at_j2000_s_over(&self.inner, satellites, epochs_j2000_s)
    }

    /// Query ECEF position and optional clock for many satellites at one epoch
    /// against this sample-backed precise source.
    ///
    /// `epochJ2000S` is seconds since J2000 on the source time scale. The
    /// returned plain object follows the same contract as
    /// [`observableStatesAtJ2000S`](Self::observable_states_at_j2000_s).
    #[wasm_bindgen(
        js_name = observableStatesAtSharedJ2000S,
        unchecked_return_type = "PreciseObservableStateBatch"
    )]
    pub fn observable_states_at_shared_j2000_s(
        &self,
        #[wasm_bindgen(unchecked_param_type = "readonly string[]")] satellites: JsValue,
        epoch_j2000_s: f64,
    ) -> Result<JsValue, JsValue> {
        observable_states_at_shared_j2000_s_over(&self.inner, satellites, epoch_j2000_s)
    }
    /// Whether the functions that return a state extrapolate past the records
    /// of a satellite; see `withExtrapolate`.
    #[wasm_bindgen(getter)]
    pub fn extrapolate(&self) -> bool {
        self.inner.interpolation_options().extrapolate()
    }

    /// Return a copy whose state functions extrapolate past the records of a
    /// satellite, as far as the interpolation reaches: 900 s by the default gap
    /// threshold factor. The orbit error can reach decimetres there. Without it
    /// such an epoch throws. Positioning solves extrapolate in either case and
    /// name the satellites in `extrapolatedSats`.
    #[wasm_bindgen(js_name = withExtrapolate)]
    pub fn with_extrapolate(&self, extrapolate: bool) -> PreciseEphemerisSampleSource {
        PreciseEphemerisSampleSource {
            inner: self.inner.clone().with_interpolation_options(
                self.inner
                    .interpolation_options()
                    .with_extrapolate(extrapolate),
            ),
        }
    }

    /// SP3 interpolation gap threshold factor carried by this source.
    #[wasm_bindgen(getter, js_name = gapThresholdFactor)]
    pub fn gap_threshold_factor(&self) -> f64 {
        self.inner.interpolation_options().gap_threshold_factor()
    }

    /// Return a copy of these samples with an explicit gap threshold factor.
    #[wasm_bindgen(js_name = withInterpolationOptions)]
    pub fn with_interpolation_options(
        &self,
        gap_threshold_factor: f64,
    ) -> Result<PreciseEphemerisSampleSource, JsValue> {
        let options = Sp3InterpolationOptions::new(gap_threshold_factor)
            .map_err(|error| core_error_js(&error))?
            .with_extrapolate(self.extrapolate());
        Ok(PreciseEphemerisSampleSource {
            inner: self.inner.clone().with_interpolation_options(options),
        })
    }
}

/// Build a sample-backed precise-ephemeris source from an array of samples.
///
/// `samples` is an array of `{ sat, epoch, positionEcefM, clockS?, clockEvent? }`
/// objects (see the sample field docs). Samples are grouped by satellite in their
/// supplied order with strictly increasing epochs. The source uses the shared
/// epoch grid and linear clocks. Throws a `TypeError` for a malformed object or bad satellite token
/// and a `RangeError` for a non-finite epoch or a source validation failure
/// (empty input, no satellite with two samples, non-monotonic epochs, a non-finite
/// sample). Delegates to `sidereon_core::sp3::PreciseEphemerisSamples::from_samples`.
#[wasm_bindgen(js_name = preciseEphemerisSamplesFromSamples)]
pub fn precise_ephemeris_samples_from_samples(
    #[wasm_bindgen(unchecked_param_type = "Sp3PreciseEphemerisSampleInput[]")] samples: JsValue,
    gap_threshold_factor: Option<f64>,
) -> Result<PreciseEphemerisSampleSource, JsValue> {
    let core_samples = decode_core_samples(samples)?;
    let mut inner = CoreSamples::from_samples(core_samples).map_err(samples_error)?;
    if let Some(factor) = gap_threshold_factor {
        let options =
            Sp3InterpolationOptions::new(factor).map_err(|error| core_error_js(&error))?;
        inner = inner.with_interpolation_options(options);
    }
    Ok(PreciseEphemerisSampleSource { inner })
}

/// Build a sample-backed source with identity-aligned SP3 accuracy sidecars.
#[wasm_bindgen(js_name = preciseEphemerisSamplesFromSamplesWithAccuracy)]
pub fn precise_ephemeris_samples_from_samples_with_accuracy(
    #[wasm_bindgen(unchecked_param_type = "Sp3PreciseEphemerisSampleInput[]")] samples: JsValue,
    #[wasm_bindgen(unchecked_param_type = "Sp3PreciseEphemerisAccuracySampleInput[]")]
    accuracy: JsValue,
    gap_threshold_factor: Option<f64>,
) -> Result<PreciseEphemerisSampleSource, JsValue> {
    let core_samples = decode_core_samples(samples)?;
    let core_accuracy = decode_accuracy_samples(accuracy)?;
    let mut inner = CoreSamples::from_samples_with_accuracy(core_samples, core_accuracy)
        .map_err(samples_error)?;
    if let Some(factor) = gap_threshold_factor {
        let options =
            Sp3InterpolationOptions::new(factor).map_err(|error| core_error_js(&error))?;
        inner = inner.with_interpolation_options(options);
    }
    Ok(PreciseEphemerisSampleSource { inner })
}

/// Build a sample-backed source with per-arc cubic clock splines.
///
/// Takes the same `samples` as `preciseEphemerisSamplesFromSamples`. Each satellite's clock arc runs from one clock
/// event to the next and is evaluated as SciPy `CubicSpline` (not-a-knot)
/// through the samples that carry a clock. A sample without a clock adds no
/// clock node and does not split the arc, so the spline spans an interval
/// where the linear default gives no clock. Every satellite needs at least two
/// samples. Throws a `TypeError` for a malformed object or bad satellite token
/// and a `RangeError` for a source validation failure. Delegates to
/// `sidereon_core::sp3::PreciseEphemerisSamples::from_cubic_clock_samples`.
#[wasm_bindgen(js_name = preciseEphemerisSamplesFromCubicClockSamples)]
pub fn precise_ephemeris_samples_from_cubic_clock_samples(
    #[wasm_bindgen(unchecked_param_type = "Sp3PreciseEphemerisSampleInput[]")] samples: JsValue,
    gap_threshold_factor: Option<f64>,
) -> Result<PreciseEphemerisSampleSource, JsValue> {
    let core_samples = decode_core_samples(samples)?;
    let mut inner = CoreSamples::from_cubic_clock_samples(core_samples).map_err(samples_error)?;
    if let Some(factor) = gap_threshold_factor {
        let options =
            Sp3InterpolationOptions::new(factor).map_err(|error| core_error_js(&error))?;
        inner = inner.with_interpolation_options(options);
    }
    Ok(PreciseEphemerisSampleSource { inner })
}

/// Build a cubic-clock sample source with identity-aligned SP3 accuracy
/// sidecars.
///
/// Positions and clocks follow `preciseEphemerisSamplesFromCubicClockSamples`.
/// `accuracy` must have the same length and `(sat, epoch)` order as `samples`;
/// a mismatch or an invalid variance throws a `PreciseSamplesError`. Delegates
/// to `sidereon_core::sp3::PreciseEphemerisSamples::from_cubic_clock_samples_with_accuracy`.
#[wasm_bindgen(js_name = preciseEphemerisSamplesFromCubicClockSamplesWithAccuracy)]
pub fn precise_ephemeris_samples_from_cubic_clock_samples_with_accuracy(
    #[wasm_bindgen(unchecked_param_type = "Sp3PreciseEphemerisSampleInput[]")] samples: JsValue,
    #[wasm_bindgen(unchecked_param_type = "Sp3PreciseEphemerisAccuracySampleInput[]")]
    accuracy: JsValue,
    gap_threshold_factor: Option<f64>,
) -> Result<PreciseEphemerisSampleSource, JsValue> {
    let core_samples = decode_core_samples(samples)?;
    let core_accuracy = decode_accuracy_samples(accuracy)?;
    let mut inner =
        CoreSamples::from_cubic_clock_samples_with_accuracy(core_samples, core_accuracy)
            .map_err(samples_error)?;
    if let Some(factor) = gap_threshold_factor {
        let options =
            Sp3InterpolationOptions::new(factor).map_err(|error| core_error_js(&error))?;
        inner = inner.with_interpolation_options(options);
    }
    Ok(PreciseEphemerisSampleSource { inner })
}

/// A reusable precise-ephemeris interpolant with cached per-satellite nodes.
///
/// Build this handle once from a parsed [`Sp3`] product, raw precise samples, or
/// a [`PreciseEphemerisSampleSource`], then reuse it for many state or range
/// queries. The handle delegates to
/// `sidereon_core::ephemeris::PreciseEphemerisInterpolant`; ECEF positions are
/// metres, clocks are seconds, and query epochs are seconds since J2000 in the
/// source time scale.
#[wasm_bindgen]
pub struct PreciseEphemerisInterpolant {
    pub(crate) inner: CorePreciseEphemerisInterpolant,
}

#[wasm_bindgen]
impl PreciseEphemerisInterpolant {
    /// Build a cached interpolant from a parsed SP3 precise product.
    ///
    /// Nodes are copied from the product's native SP3 records. Query epochs are
    /// seconds since J2000 in the SP3 product time scale.
    #[wasm_bindgen(js_name = fromSp3)]
    pub fn from_sp3(
        sp3: &Sp3,
        gap_threshold_factor: Option<f64>,
    ) -> Result<PreciseEphemerisInterpolant, JsValue> {
        let mut inner = CorePreciseEphemerisInterpolant::from_sp3(&sp3.inner);
        if let Some(factor) = gap_threshold_factor {
            let options = Sp3InterpolationOptions::new(factor)
                .map_err(|error| core_error_js(&error))?
                .with_extrapolate(inner.interpolation_options().extrapolate());
            inner = inner.with_interpolation_options(options);
        }
        Ok(PreciseEphemerisInterpolant { inner })
    }

    /// Build a cached interpolant directly from precise samples.
    ///
    /// `samples` is the same array accepted by
    /// `preciseEphemerisSamplesFromSamples`: each item has `{ sat, epoch,
    /// positionEcefM, clockS?, clockEvent? }`, with epochs in seconds since
    /// J2000 and positions in ECEF metres. Throws a `TypeError` for malformed
    /// JS input and a `RangeError` for sample validation failures.
    #[wasm_bindgen(js_name = fromSamples)]
    pub fn from_samples(
        #[wasm_bindgen(unchecked_param_type = "Sp3PreciseEphemerisSampleInput[]")] samples: JsValue,
        gap_threshold_factor: Option<f64>,
    ) -> Result<PreciseEphemerisInterpolant, JsValue> {
        let core_samples = decode_core_samples(samples)?;
        let mut inner = CorePreciseEphemerisInterpolant::from_samples(core_samples).map_err(
            |error| match error {
                sidereon_core::ephemeris::PreciseInterpolantError::Samples(error) => {
                    samples_error(error)
                }
            },
        )?;
        if let Some(factor) = gap_threshold_factor {
            let options =
                Sp3InterpolationOptions::new(factor).map_err(|error| core_error_js(&error))?;
            inner = inner.with_interpolation_options(options);
        }
        Ok(PreciseEphemerisInterpolant { inner })
    }

    /// Build a cached interpolant from samples and aligned accuracy sidecars.
    #[wasm_bindgen(js_name = fromSamplesWithAccuracy)]
    pub fn from_samples_with_accuracy(
        #[wasm_bindgen(unchecked_param_type = "Sp3PreciseEphemerisSampleInput[]")] samples: JsValue,
        #[wasm_bindgen(unchecked_param_type = "Sp3PreciseEphemerisAccuracySampleInput[]")]
        accuracy: JsValue,
        gap_threshold_factor: Option<f64>,
    ) -> Result<PreciseEphemerisInterpolant, JsValue> {
        let core_samples = decode_core_samples(samples)?;
        let core_accuracy = decode_accuracy_samples(accuracy)?;
        let mut inner = CorePreciseEphemerisInterpolant::from_samples_with_accuracy(
            core_samples,
            core_accuracy,
        )
        .map_err(|error| match error {
            sidereon_core::ephemeris::PreciseInterpolantError::Samples(error) => {
                samples_error(error)
            }
        })?;
        if let Some(factor) = gap_threshold_factor {
            let options =
                Sp3InterpolationOptions::new(factor).map_err(|error| core_error_js(&error))?;
            inner = inner.with_interpolation_options(options);
        }
        Ok(PreciseEphemerisInterpolant { inner })
    }

    /// Build a cached interpolant from an existing sample-backed precise source.
    #[wasm_bindgen(js_name = fromPreciseEphemerisSamples)]
    pub fn from_precise_ephemeris_samples(
        source: &PreciseEphemerisSampleSource,
        gap_threshold_factor: Option<f64>,
    ) -> Result<PreciseEphemerisInterpolant, JsValue> {
        let mut inner =
            CorePreciseEphemerisInterpolant::from_precise_ephemeris_samples(&source.inner);
        if let Some(factor) = gap_threshold_factor {
            let options = Sp3InterpolationOptions::new(factor)
                .map_err(|error| core_error_js(&error))?
                .with_extrapolate(inner.interpolation_options().extrapolate());
            inner = inner.with_interpolation_options(options);
        }
        Ok(PreciseEphemerisInterpolant { inner })
    }

    /// Whether the functions that return a state extrapolate past the records
    /// of a satellite; see `withExtrapolate`.
    #[wasm_bindgen(getter)]
    pub fn extrapolate(&self) -> bool {
        self.inner.interpolation_options().extrapolate()
    }

    /// Return a copy whose state functions extrapolate past the records of a
    /// satellite, as far as the interpolation reaches: 900 s by the default gap
    /// threshold factor. The orbit error can reach decimetres there. Without it
    /// such an epoch throws. Positioning solves extrapolate in either case and
    /// name the satellites in `extrapolatedSats`.
    #[wasm_bindgen(js_name = withExtrapolate)]
    pub fn with_extrapolate(&self, extrapolate: bool) -> PreciseEphemerisInterpolant {
        PreciseEphemerisInterpolant {
            inner: self.inner.clone().with_interpolation_options(
                self.inner
                    .interpolation_options()
                    .with_extrapolate(extrapolate),
            ),
        }
    }

    /// SP3 interpolation gap threshold factor carried by this interpolant.
    #[wasm_bindgen(getter, js_name = gapThresholdFactor)]
    pub fn gap_threshold_factor(&self) -> f64 {
        self.inner.interpolation_options().gap_threshold_factor()
    }

    /// Return a copy of this interpolant with an explicit gap threshold factor.
    #[wasm_bindgen(js_name = withInterpolationOptions)]
    pub fn with_interpolation_options(
        &self,
        gap_threshold_factor: f64,
    ) -> Result<PreciseEphemerisInterpolant, JsValue> {
        let options = Sp3InterpolationOptions::new(gap_threshold_factor)
            .map_err(|error| core_error_js(&error))?
            .with_extrapolate(self.extrapolate());
        Ok(PreciseEphemerisInterpolant {
            inner: self.inner.clone().with_interpolation_options(options),
        })
    }

    /// Source time-scale abbreviation used by this handle's J2000-second axis,
    /// such as `"GPST"`.
    #[wasm_bindgen(getter, js_name = timeScale)]
    pub fn time_scale(&self) -> String {
        self.inner.time_scale().abbrev().to_string()
    }

    /// Satellite tokens this handle can interpolate, ascending.
    #[wasm_bindgen(getter)]
    pub fn satellites(&self) -> Vec<String> {
        self.inner.satellites().map(|sat| sat.to_string()).collect()
    }

    /// Evaluate one satellite state at an exact epoch query.
    #[wasm_bindgen(js_name = evaluateExact)]
    pub fn evaluate_exact(
        &self,
        satellite: &str,
        query: &ExactEpochQueryValue,
    ) -> Result<Sp3State, JsValue> {
        let satellite = parse_sat(satellite)?;
        self.inner
            .position_at_epoch_query(satellite, &query.core())
            .map(sp3_state_from_core)
            .map_err(|error| core_error_js(&error))
    }

    #[wasm_bindgen(js_name = ephemerisVarianceAtExactQuery)]
    pub fn ephemeris_variance_at_exact_query(
        &self,
        satellite: &str,
        state_epoch: &ExactEpochQueryValue,
        selection_epoch: &ExactEpochQueryValue,
    ) -> Result<f64, JsValue> {
        let satellite = parse_sat(satellite)?;
        Ok(precise_variance_at_queries(
            &self.inner,
            satellite,
            state_epoch,
            selection_epoch,
        ))
    }

    #[wasm_bindgen(js_name = selectedPositionClockAtExactQueries, unchecked_return_type = "Ut1Validated<SelectedPositionClock> | null")]
    pub fn selected_position_clock_at_exact_queries(
        &self,
        satellite: &str,
        state_epoch: &ExactEpochQueryValue,
        selection_epoch: &ExactEpochQueryValue,
    ) -> Result<JsValue, JsValue> {
        let satellite = parse_sat(satellite)?;
        selected_position_clock_at_queries(&self.inner, satellite, state_epoch, selection_epoch)
    }

    #[wasm_bindgen(js_name = transmitEpochClockAtExactQueries, unchecked_return_type = "Ut1Validated<number> | null")]
    pub fn transmit_epoch_clock_at_exact_queries(
        &self,
        satellite: &str,
        state_epoch: &ExactEpochQueryValue,
        selection_epoch: &ExactEpochQueryValue,
    ) -> Result<JsValue, JsValue> {
        let satellite = parse_sat(satellite)?;
        transmit_epoch_clock_at_queries(&self.inner, satellite, state_epoch, selection_epoch)
    }

    #[wasm_bindgen(
        js_name = clockRelativityAtExactQuery,
        unchecked_return_type = "ClockRelativity"
    )]
    pub fn clock_relativity_at_exact_query(
        &self,
        satellite: &str,
        state_epoch: &ExactEpochQueryValue,
        position_ecef_m: Vec<f64>,
    ) -> Result<JsValue, JsValue> {
        let satellite = parse_sat(satellite)?;
        let position_ecef_m: [f64; 3] = position_ecef_m
            .try_into()
            .map_err(|_| type_error("positionEcefM must contain exactly three coordinates"))?;
        precise_clock_relativity_at_query(&self.inner, satellite, state_epoch, position_ecef_m)
    }

    /// Time scale this source's epochs are queried in, or `undefined` if undeclared.
    #[wasm_bindgen(getter, js_name = queryTimeScale)]
    pub fn query_time_scale(&self) -> Option<JsTimeScale> {
        EphemerisSource::query_time_scale(&self.inner).map(Into::into)
    }

    /// Position in ECEF metres and optional clock offset in seconds at `tJ2000S`
    /// for the record selected at `selectionJ2000S`, returning `null` when no
    /// position is available.
    #[wasm_bindgen(
        js_name = positionOptionalClockSelectedAtJ2000S,
        unchecked_return_type = "Ut1Validated<SelectedPositionOptionalClock> | null"
    )]
    pub fn position_optional_clock_selected_at_j2000_s(
        &self,
        satellite: &str,
        t_j2000_s: f64,
        selection_j2000_s: f64,
    ) -> Result<JsValue, JsValue> {
        let satellite = parse_sat(satellite)?;
        crate::sp3::position_optional_clock_selected_at_j2000_s(
            &self.inner,
            satellite,
            t_j2000_s,
            selection_j2000_s,
        )
    }

    /// View this interpolant as a polymorphic [`EphemerisSource`] handle.
    #[wasm_bindgen(js_name = asEphemerisSource)]
    pub fn as_ephemeris_source(&self) -> crate::ephemeris_source::EphemerisSource {
        crate::ephemeris_source::EphemerisSource::from_precise_interpolant(self.inner.clone())
    }

    /// Satellite ECEF velocity in m/s at a split transmission epoch for the record selected at reception.
    #[wasm_bindgen(js_name = velocitySelectedAtExactQuery)]
    pub fn velocity_selected_at_exact_query(
        &self,
        satellite: &str,
        state_epoch: &ExactEpochQueryValue,
        selection_j2000_s: f64,
    ) -> Result<Vec<f64>, JsValue> {
        let satellite = parse_sat(satellite)?;
        velocity_selected_at_query(&self.inner, satellite, state_epoch, selection_j2000_s)
    }

    /// Predict geometric ranges for many `(satellite, receiver, epoch)`
    /// requests using this cached interpolant.
    ///
    /// `requests` is an array of `{ sat, receiverEcefM, tRxJ2000S }` objects.
    /// Positions are ECEF metres and epochs are seconds since J2000 on this
    /// handle's time scale. The output matches `Sp3.predictRanges`.
    #[cfg(feature = "positioning")]
    #[wasm_bindgen(js_name = predictRanges, unchecked_return_type = "RangePrediction[]")]
    pub fn predict_ranges(
        &self,
        #[wasm_bindgen(unchecked_param_type = "readonly RangePredictionRequest[]")]
        requests: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "PredictOptions | null")] options: JsValue,
    ) -> Result<JsValue, JsValue> {
        predict_ranges_over(&self.inner, requests, options)
    }

    /// Query ECEF position and optional clock for parallel satellite and epoch
    /// arrays using this cached interpolant.
    ///
    /// `satellites[i]` is evaluated at `epochsJ2000S[i]`, where epochs are
    /// seconds since J2000 on this handle's time scale. The returned plain
    /// object has aligned `positionsEcefM`, `clocksS`, `statuses`, and
    /// `elementResults` arrays.
    #[wasm_bindgen(
        js_name = observableStatesAtJ2000S,
        unchecked_return_type = "PreciseObservableStateBatch"
    )]
    pub fn observable_states_at_j2000_s(
        &self,
        #[wasm_bindgen(unchecked_param_type = "readonly string[]")] satellites: JsValue,
        #[wasm_bindgen(unchecked_param_type = "NumberArray")] epochs_j2000_s: JsValue,
    ) -> Result<JsValue, JsValue> {
        observable_states_at_j2000_s_over(&self.inner, satellites, epochs_j2000_s)
    }

    /// Query ECEF position and optional clock for many satellites at one epoch
    /// using this cached interpolant.
    ///
    /// `epochJ2000S` is seconds since J2000 on this handle's time scale. The
    /// returned object follows the same contract as
    /// [`observableStatesAtJ2000S`](Self::observable_states_at_j2000_s).
    #[wasm_bindgen(
        js_name = observableStatesAtSharedJ2000S,
        unchecked_return_type = "PreciseObservableStateBatch"
    )]
    pub fn observable_states_at_shared_j2000_s(
        &self,
        #[wasm_bindgen(unchecked_param_type = "readonly string[]")] satellites: JsValue,
        epoch_j2000_s: f64,
    ) -> Result<JsValue, JsValue> {
        observable_states_at_shared_j2000_s_over(&self.inner, satellites, epoch_j2000_s)
    }
}

/// Extract a parsed SP3 product as the canonical precise-ephemeris samples, one
/// per real position record in ascending epoch order.
///
/// Returns an array of `{ sat, epoch, positionEcefM, clockS, clockEvent }`
/// objects. The extraction omits clock-only records, records with a
/// `±999999.999999` coordinate sentinel and epochs without positions. A
/// sentinel record stays in the parsed product, where `state` and
/// `recordAccuracy` still read it, and contributes no orbit node to its
/// interpolation. Passing the result back to
/// `preciseEphemerisSamplesFromSamples` rebuilds an interpolatable source that
/// reproduces the parsed product's state and range interpolation when the
/// samples contain every contributing record and epoch and both sources use
/// the same interpolation options. Use the parsed product or its artifact
/// when interpolation depends on omitted records or epochs, since they can
/// change clock intervals, orbit stencils or scalar query resolution.
/// `sp3PreciseEphemerisAccuracySamples` omits the same records. Delegates to
/// `sidereon_core::sp3::Sp3::precise_ephemeris_samples`.
#[wasm_bindgen(js_name = sp3PreciseEphemerisSamples, unchecked_return_type = "Sp3PreciseEphemerisSample[]")]
pub fn sp3_precise_ephemeris_samples(sp3: &Sp3) -> Result<JsValue, JsValue> {
    let samples: Vec<SampleJs> = sp3
        .inner
        .precise_ephemeris_samples()
        .into_iter()
        .map(|s| SampleJs {
            sat: s.sat.to_string(),
            epoch: Some(instant_to_j2000_seconds(&s.epoch)),
            instant: Some(instant_to_js(&s.epoch)),
            position_ecef_m: s.position_ecef_m,
            clock_s: s.clock_s,
            clock_event: s.clock_event,
        })
        .collect();
    to_js(&samples)
}

/// Extract identity-aligned position and clock variance sidecars from SP3.
///
/// Holds one sidecar for each sample `sp3PreciseEphemerisSamples` returns, in
/// the same `(sat, epoch)` order, and omits the same records.
#[wasm_bindgen(js_name = sp3PreciseEphemerisAccuracySamples, unchecked_return_type = "Sp3PreciseEphemerisAccuracySample[]")]
pub fn sp3_precise_ephemeris_accuracy_samples(sp3: &Sp3) -> Result<JsValue, JsValue> {
    accuracy_samples_to_js(sp3.inner.precise_ephemeris_accuracy_samples())
}

/// The variances with which a position solve weights the satellites of a product, one for
/// each sample of `sp3PreciseEphemerisSamples`.
///
/// They differ from those of `sp3PreciseEphemerisAccuracySamples` where a code is zero or
/// negative, which gives a variance of 0, and for the codes 99 and 999, which are taken as
/// exponents.
#[wasm_bindgen(js_name = sp3PreciseEphemerisPositioningAccuracySamples, unchecked_return_type = "Sp3PreciseEphemerisAccuracySample[]")]
pub fn sp3_precise_ephemeris_positioning_accuracy_samples(sp3: &Sp3) -> Result<JsValue, JsValue> {
    accuracy_samples_to_js(sp3.inner.precise_ephemeris_positioning_accuracy_samples())
}

fn accuracy_samples_to_js(samples: Vec<CoreAccuracySample>) -> Result<JsValue, JsValue> {
    let samples: Vec<AccuracySampleJs> = samples
        .into_iter()
        .map(|sample| AccuracySampleJs {
            sat: sample.sat.to_string(),
            epoch: Some(instant_to_j2000_seconds(&sample.epoch)),
            instant: Some(instant_to_js(&sample.epoch)),
            position_variance_m2: sample.position_variance_m2.map(Into::into),
            clock_variance_m2: sample.clock_variance_m2.into(),
        })
        .collect();
    to_js(&samples)
}

#[cfg(feature = "positioning")]
/// One batch range-prediction request crossing the JS boundary: the satellite
/// token, the static receiver ECEF position `[x, y, z]` in meters, and the
/// receive epoch in seconds since J2000.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RangeRequestJs {
    sat: String,
    #[serde(deserialize_with = "crate::exact::vec3")]
    receiver_ecef_m: [f64; 3],
    t_rx_j2000_s: f64,
}

#[cfg(feature = "positioning")]
/// The geometry-only result of one [`predictRanges`] request.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RangePredictionJs {
    geometric_range_m: f64,
    sat_clock_s: Option<f64>,
    transmit_time_j2000_s: f64,
    sat_pos_ecef_m: [f64; 3],
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct EphemerisSampleRowJs {
    sat: String,
    epoch_j2000_s: f64,
    status: &'static str,
    position_ecef_m: Option<[f64; 3]>,
    clock_s: Option<f64>,
}

fn sample_status_label(status: EphemerisSampleStatus) -> &'static str {
    match status {
        EphemerisSampleStatus::Valid => "valid",
        EphemerisSampleStatus::Gap => "gap",
    }
}

fn observable_state_status_label(status: CoreObservableStateElementStatus) -> &'static str {
    match status {
        CoreObservableStateElementStatus::Valid => "valid",
        CoreObservableStateElementStatus::Gap => "gap",
        CoreObservableStateElementStatus::Error => "error",
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ObservableStateElementResultJs {
    ok: bool,
    error: Option<String>,
    detail: Option<ObservablesErrorDetail>,
}

fn observables_error_to_js(error: CoreObservablesError) -> JsValue {
    let detail = ObservablesErrorDetail::from(&error);
    observables_error_js(&detail)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ObservableStateBatchJs {
    count: usize,
    positions_ecef_m: Vec<[f64; 3]>,
    clocks_s: Vec<Option<f64>>,
    statuses: Vec<&'static str>,
    element_results: Vec<ObservableStateElementResultJs>,
}

fn parse_satellites_value(value: JsValue) -> Result<Vec<GnssSatelliteId>, JsValue> {
    let tokens: Vec<String> = crate::decode::from_value(value)
        .map_err(|e| type_error(&format!("invalid satellites: {e}")))?;
    tokens
        .iter()
        .map(|sat| parse_sat(sat))
        .collect::<Result<Vec<_>, _>>()
}

fn parse_epochs_value(value: JsValue) -> Result<Vec<f64>, JsValue> {
    crate::decode::from_value(value).map_err(|e| type_error(&format!("invalid epochsJ2000S: {e}")))
}

fn observable_state_batch_to_js(batch: CoreObservableStateBatch) -> Result<JsValue, JsValue> {
    let statuses = (0..batch.len())
        .map(|index| {
            observable_state_status_label(
                batch
                    .element_status(index)
                    .unwrap_or(CoreObservableStateElementStatus::Error),
            )
        })
        .collect::<Vec<_>>();
    let element_results = batch
        .element_results
        .iter()
        .map(|result| match result {
            Ok(()) => ObservableStateElementResultJs {
                ok: true,
                error: None,
                detail: None,
            },
            Err(error) => {
                let detail = ObservablesErrorDetail::from(error);
                ObservableStateElementResultJs {
                    ok: false,
                    error: Some(detail.message().to_owned()),
                    detail: Some(detail),
                }
            }
        })
        .collect::<Vec<_>>();
    to_js(&ObservableStateBatchJs {
        count: batch.len(),
        positions_ecef_m: batch.positions_ecef_m,
        clocks_s: batch.clocks_s,
        statuses,
        element_results,
    })
}

#[wasm_bindgen(typescript_custom_section)]
const TS_PRECISE_OBSERVABLE_STATE_BATCH: &str = r#"
export interface PreciseObservableStateElementResult {
  ok: boolean;
  error: string | null;
  detail: ObservablesErrorDetail | null;
}

export interface TimeModelErrorDetail {
  kind: "INVALID_INPUT";
  field: string;
  reason: string;
  message: string;
}

export interface PreciseObservableStateBatch {
  count: number;
  positionsEcefM: [number, number, number][];
  clocksS: (number | null)[];
  statuses: ("valid" | "gap" | "error")[];
  elementResults: PreciseObservableStateElementResult[];
}
"#;

fn observable_states_at_j2000_s_over(
    source: &dyn ObservableEphemerisSource,
    satellites: JsValue,
    epochs_j2000_s: JsValue,
) -> Result<JsValue, JsValue> {
    let satellites = parse_satellites_value(satellites)?;
    let epochs_j2000_s = parse_epochs_value(epochs_j2000_s)?;
    if satellites.len() != epochs_j2000_s.len() {
        return Err(type_error(&format!(
            "satellites ({}) and epochsJ2000S ({}) must have the same length",
            satellites.len(),
            epochs_j2000_s.len()
        )));
    }
    let batch = core_observable_states_at_j2000_s(source, &satellites, &epochs_j2000_s)
        .map_err(observables_error_to_js)?;
    observable_state_batch_to_js(batch)
}

fn observable_states_at_shared_j2000_s_over(
    source: &dyn ObservableEphemerisSource,
    satellites: JsValue,
    epoch_j2000_s: f64,
) -> Result<JsValue, JsValue> {
    let satellites = parse_satellites_value(satellites)?;
    let batch = core_observable_states_at_shared_j2000_s(source, &satellites, epoch_j2000_s);
    observable_state_batch_to_js(batch)
}

fn sample_over(
    source: &dyn ObservableEphemerisSource,
    satellites: Vec<String>,
    start_j2000_s: f64,
    stop_j2000_s: f64,
    step_s: f64,
    max_rows: Option<f64>,
) -> Result<JsValue, JsValue> {
    let max_rows = crate::error::limit_arg(max_rows, "maxRows", DEFAULT_MAX_SAMPLE_ROWS)?;
    let satellites = satellites
        .iter()
        .map(|sat| parse_sat(sat))
        .collect::<Result<Vec<_>, _>>()?;
    crate::error::steps_fit::<[f64; 8]>(
        (stop_j2000_s - start_j2000_s) * satellites.len() as f64,
        step_s,
        "the span over stepS",
    )?;
    let rows = core_sample(
        source,
        &satellites,
        start_j2000_s,
        stop_j2000_s,
        step_s,
        max_rows,
    )
    .map_err(observables_error_to_js)?;
    let out: Vec<EphemerisSampleRowJs> = rows
        .into_iter()
        .map(|row| EphemerisSampleRowJs {
            sat: row.sat.to_string(),
            epoch_j2000_s: row.epoch_j2000_s,
            status: sample_status_label(row.status),
            position_ecef_m: row.position_ecef_m,
            clock_s: row.clock_s,
        })
        .collect();
    to_js(&out)
}

#[wasm_bindgen(js_name = sampleSp3Ephemeris, unchecked_return_type = "EphemerisSampleRow[]")]
pub fn sample_sp3_ephemeris(
    sp3: &Sp3,
    satellites: Vec<String>,
    start_j2000_s: f64,
    stop_j2000_s: f64,
    step_s: f64,
    max_rows: Option<f64>,
) -> Result<JsValue, JsValue> {
    sample_over(
        &sp3.inner,
        satellites,
        start_j2000_s,
        stop_j2000_s,
        step_s,
        max_rows,
    )
}

#[wasm_bindgen(js_name = sampleBroadcastEphemeris, unchecked_return_type = "EphemerisSampleRow[]")]
pub fn sample_broadcast_ephemeris(
    broadcast: &BroadcastEphemeris,
    satellites: Vec<String>,
    start_j2000_s: f64,
    stop_j2000_s: f64,
    step_s: f64,
    max_rows: Option<f64>,
) -> Result<JsValue, JsValue> {
    sample_over(
        broadcast.inner.as_ref(),
        satellites,
        start_j2000_s,
        stop_j2000_s,
        step_s,
        max_rows,
    )
}

/// Missing-position sentinel used in failed observable-state batch elements.
///
/// The returned JS value is `[NaN, NaN, NaN]`, matching
/// `sidereon_core::ephemeris::OBSERVABLE_STATE_MISSING_POSITION_ECEF_M`. Always
/// check `elementResults[i].ok` or `statuses[i]` before using
/// `positionsEcefM[i]`.
#[wasm_bindgen(js_name = observableStateMissingPositionEcefM, unchecked_return_type = "[number, number, number]")]
pub fn observable_state_missing_position_ecef_m() -> Result<JsValue, JsValue> {
    to_js(&OBSERVABLE_STATE_MISSING_POSITION_ECEF_M)
}

#[wasm_bindgen]
impl Sp3 {
    /// Query ECEF position and optional clock for parallel satellite and epoch
    /// arrays against this parsed SP3 product.
    ///
    /// `satellites[i]` is evaluated at `epochsJ2000S[i]`, where epochs are
    /// seconds since J2000 in the product time scale. The returned plain object
    /// has aligned `positionsEcefM`, `clocksS`, `statuses`, and
    /// `elementResults` arrays. Failed elements use the core missing-position
    /// sentinel and carry the scalar engine error in `elementResults[i].error`
    /// plus structured detail in `elementResults[i].detail`.
    #[wasm_bindgen(
        js_name = observableStatesAtJ2000S,
        unchecked_return_type = "PreciseObservableStateBatch"
    )]
    pub fn observable_states_at_j2000_s(
        &self,
        #[wasm_bindgen(unchecked_param_type = "readonly string[]")] satellites: JsValue,
        #[wasm_bindgen(unchecked_param_type = "NumberArray")] epochs_j2000_s: JsValue,
    ) -> Result<JsValue, JsValue> {
        observable_states_at_j2000_s_over(&self.inner, satellites, epochs_j2000_s)
    }

    /// Query ECEF position and optional clock for many satellites at one epoch
    /// against this parsed SP3 product.
    ///
    /// `epochJ2000S` is seconds since J2000 in the product time scale. The
    /// returned object follows the same contract as
    /// [`observableStatesAtJ2000S`](Self::observable_states_at_j2000_s).
    #[wasm_bindgen(
        js_name = observableStatesAtSharedJ2000S,
        unchecked_return_type = "PreciseObservableStateBatch"
    )]
    pub fn observable_states_at_shared_j2000_s(
        &self,
        #[wasm_bindgen(unchecked_param_type = "readonly string[]")] satellites: JsValue,
        epoch_j2000_s: f64,
    ) -> Result<JsValue, JsValue> {
        observable_states_at_shared_j2000_s_over(&self.inner, satellites, epoch_j2000_s)
    }
}

#[wasm_bindgen]
impl BroadcastEphemeris {
    /// Query ECEF position and clock for parallel satellite and epoch arrays
    /// against this parsed broadcast ephemeris store.
    ///
    /// `satellites[i]` is evaluated at `epochsJ2000S[i]`, where epochs are
    /// seconds since J2000 in GPST for GNSS broadcast records. The returned
    /// plain object has aligned `positionsEcefM`, `clocksS`, `statuses`, and
    /// `elementResults` arrays.
    #[wasm_bindgen(
        js_name = observableStatesAtJ2000S,
        unchecked_return_type = "PreciseObservableStateBatch"
    )]
    pub fn observable_states_at_j2000_s(
        &self,
        #[wasm_bindgen(unchecked_param_type = "readonly string[]")] satellites: JsValue,
        #[wasm_bindgen(unchecked_param_type = "NumberArray")] epochs_j2000_s: JsValue,
    ) -> Result<JsValue, JsValue> {
        observable_states_at_j2000_s_over(self.inner.as_ref(), satellites, epochs_j2000_s)
    }

    /// Query ECEF position and clock for many satellites at one epoch against
    /// this parsed broadcast ephemeris store.
    ///
    /// `epochJ2000S` is seconds since J2000 in GPST. The returned object follows
    /// the same contract as
    /// [`observableStatesAtJ2000S`](Self::observable_states_at_j2000_s).
    #[wasm_bindgen(
        js_name = observableStatesAtSharedJ2000S,
        unchecked_return_type = "PreciseObservableStateBatch"
    )]
    pub fn observable_states_at_shared_j2000_s(
        &self,
        #[wasm_bindgen(unchecked_param_type = "readonly string[]")] satellites: JsValue,
        epoch_j2000_s: f64,
    ) -> Result<JsValue, JsValue> {
        observable_states_at_shared_j2000_s_over(self.inner.as_ref(), satellites, epoch_j2000_s)
    }
}

#[cfg(feature = "positioning")]
fn range_requests(requests: JsValue) -> Result<Vec<RangePredictionRequest>, JsValue> {
    let requests: Vec<RangeRequestJs> = crate::decode::from_value(requests)
        .map_err(|e| type_error(&format!("invalid requests: {e}")))?;
    requests
        .iter()
        .enumerate()
        .map(|(i, request)| {
            let sat = parse_sat(&request.sat)?;
            if request.receiver_ecef_m.iter().any(|c| !c.is_finite()) {
                return Err(range_error(&format!(
                    "requests[{i}].receiverEcefM must contain only finite values"
                )));
            }
            if !request.t_rx_j2000_s.is_finite() {
                return Err(range_error(&format!(
                    "requests[{i}].tRxJ2000S must be a finite number"
                )));
            }
            Ok(RangePredictionRequest::new(
                sat,
                request.receiver_ecef_m,
                request.t_rx_j2000_s,
            ))
        })
        .collect()
}

#[cfg(feature = "positioning")]
const NO_RANGE: RangePrediction = RangePrediction {
    geometric_range_m: 0.0,
    sat_clock_s: None,
    transmit_time_j2000_s: 0.0,
    sat_pos_ecef_m: [0.0; 3],
};

#[cfg(feature = "positioning")]
impl From<RangePrediction> for RangePredictionJs {
    fn from(p: RangePrediction) -> Self {
        Self {
            geometric_range_m: p.geometric_range_m,
            sat_clock_s: p.sat_clock_s,
            transmit_time_j2000_s: p.transmit_time_j2000_s,
            sat_pos_ecef_m: p.sat_pos_ecef_m,
        }
    }
}

#[cfg(feature = "positioning")]
pub(crate) fn predict_ranges_over(
    source: &dyn ObservableEphemerisSource,
    requests: JsValue,
    options: JsValue,
) -> Result<JsValue, JsValue> {
    let requests = range_requests(requests)?;
    let options = crate::observables::predict_options(options)?;
    let mut out = vec![NO_RANGE; requests.len()];
    core_predict_ranges(source, &requests, options, &mut out).map_err(observables_error_to_js)?;
    to_js(
        &out.into_iter()
            .map(Into::into)
            .collect::<Vec<RangePredictionJs>>(),
    )
}

/// Geometric ranges of many `(satellite, receiver, epoch)` requests, over any ephemeris
/// source.
///
/// `tRxJ2000S` is in the time scale of the source. The results have the order of
/// `requests`. The first request without an ephemeris or with a malformed value ends the
/// call with its error. `carrierHz` is refused: it has no effect on a range.
#[cfg(feature = "positioning")]
#[wasm_bindgen(js_name = predictRanges, unchecked_return_type = "RangePrediction[]")]
pub fn predict_ranges(
    source: &crate::ephemeris_source::EphemerisSource,
    #[wasm_bindgen(unchecked_param_type = "readonly RangePredictionRequest[]")] requests: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "PredictOptions | null")] options: JsValue,
) -> Result<JsValue, JsValue> {
    source.with_observable(|source| predict_ranges_over(source, requests, options))
}

#[cfg(feature = "positioning")]
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MediaRangePredictionJs {
    prediction: RangePredictionJs,
    range_m: f64,
    media: crate::observables::AppliedMediaCorrectionsJs,
}

/// The ranges of `predictRanges` with the delays of the troposphere and the ionosphere.
///
/// `options` and `ionex` are those of `predictWithMedia`.
#[cfg(feature = "positioning")]
#[wasm_bindgen(js_name = predictRangesWithMedia, unchecked_return_type = "MediaRangePrediction[]")]
pub fn predict_ranges_with_media(
    source: &crate::ephemeris_source::EphemerisSource,
    #[wasm_bindgen(unchecked_param_type = "readonly RangePredictionRequest[]")] requests: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "MediaPredictOptionsInput | null")]
    options: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "Ionex | null")] ionex: Option<
        crate::ionex::Ionex,
    >,
) -> Result<JsValue, JsValue> {
    let requests = range_requests(requests)?;
    let options = crate::observables::parse_media_predict_options(
        options,
        ionex.as_ref().map(|ionex| &ionex.inner),
    )?;
    let mut out = vec![
        MediaRangePrediction {
            prediction: NO_RANGE,
            range_m: 0.0,
            media: Default::default(),
        };
        requests.len()
    ];
    source.with_observable(|source| {
        core_predict_ranges_with_media(source, &requests, options, &mut out)
            .map_err(observables_error_to_js)
    })?;
    to_js(
        &out.into_iter()
            .map(|range| MediaRangePredictionJs {
                prediction: range.prediction.into(),
                range_m: range.range_m,
                media: range.media.into(),
            })
            .collect::<Vec<_>>(),
    )
}

/// Earth-fixed positions and clocks for pairs of a satellite and an epoch, from any
/// ephemeris source.
///
/// `epochsJ2000S[i]`, in the time scale of the source, belongs to `satellites[i]`. An
/// element without a state has its error in `elementResults[i]`.
#[wasm_bindgen(
    js_name = observableStatesAtJ2000S,
    unchecked_return_type = "PreciseObservableStateBatch"
)]
pub fn observable_states_at_j2000_s(
    source: &crate::ephemeris_source::EphemerisSource,
    #[wasm_bindgen(unchecked_param_type = "readonly string[]")] satellites: JsValue,
    #[wasm_bindgen(unchecked_param_type = "NumberArray")] epochs_j2000_s: JsValue,
) -> Result<JsValue, JsValue> {
    source.with_observable(|source| {
        observable_states_at_j2000_s_over(source, satellites, epochs_j2000_s)
    })
}

/// Earth-fixed positions and clocks of many satellites at one epoch, from any ephemeris
/// source. The result is that of `observableStatesAtJ2000S`.
#[wasm_bindgen(
    js_name = observableStatesAtSharedJ2000S,
    unchecked_return_type = "PreciseObservableStateBatch"
)]
pub fn observable_states_at_shared_j2000_s(
    source: &crate::ephemeris_source::EphemerisSource,
    #[wasm_bindgen(unchecked_param_type = "readonly string[]")] satellites: JsValue,
    epoch_j2000_s: f64,
) -> Result<JsValue, JsValue> {
    source.with_observable(|source| {
        observable_states_at_shared_j2000_s_over(source, satellites, epoch_j2000_s)
    })
}

/// Positions and clocks from `startJ2000S` to `stopJ2000S` every `stepS` seconds, from any
/// ephemeris source and in its time scale.
///
/// `satellites` are all of the source when `null` or left out; an
/// `EphemerisFunctionSource` lists none and requires them. A row without a state is a
/// `"gap"`.
#[wasm_bindgen(js_name = sampleEphemeris, unchecked_return_type = "EphemerisSampleRow[]")]
pub fn sample_ephemeris(
    source: &crate::ephemeris_source::EphemerisSource,
    #[wasm_bindgen(unchecked_param_type = "readonly string[] | null | undefined")]
    satellites: Option<Vec<String>>,
    start_j2000_s: f64,
    stop_j2000_s: f64,
    step_s: f64,
    max_rows: Option<f64>,
) -> Result<JsValue, JsValue> {
    let satellites = source
        .satellites_or(satellites)?
        .iter()
        .map(ToString::to_string)
        .collect();
    source.with_observable(|source| {
        sample_over(
            source,
            satellites,
            start_j2000_s,
            stop_j2000_s,
            step_s,
            max_rows,
        )
    })
}

#[derive(Serialize, Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
pub(crate) struct StateSampleInputJs {
    sat: String,
    #[serde(default)]
    epoch: Option<f64>,
    #[serde(default)]
    instant: Option<InstantJs>,
    #[serde(deserialize_with = "crate::exact::vec3")]
    position_ecef_m: [f64; 3],
    #[serde(deserialize_with = "crate::exact::vec3")]
    velocity_ecef_m_s: [f64; 3],
    #[serde(default)]
    clock_s: Option<f64>,
    #[serde(default)]
    clock_rate_s_s: Option<f64>,
    #[serde(default)]
    clock_event: bool,
}

impl StateSampleInputJs {
    fn to_core(&self) -> Result<CoreStateSample, JsValue> {
        let sat = parse_sat(&self.sat)?;
        let epoch = sample_epoch(self.epoch, self.instant.clone(), "state sample")?;
        let mut sample = CoreStateSample::new(
            sat,
            epoch,
            self.position_ecef_m,
            self.velocity_ecef_m_s,
            self.clock_s,
            self.clock_rate_s_s,
        );
        sample.clock_event = self.clock_event;
        Ok(sample)
    }

    #[cfg(feature = "orbits")]
    pub(crate) fn from_core(sample: &CoreStateSample) -> Self {
        Self {
            sat: sample.sat.to_string(),
            epoch: Some(instant_to_j2000_seconds(&sample.epoch)),
            instant: Some(instant_to_js(&sample.epoch)),
            position_ecef_m: sample.position_ecef_m,
            velocity_ecef_m_s: sample.velocity_ecef_m_s,
            clock_s: sample.clock_s,
            clock_rate_s_s: sample.clock_rate_s_s,
            clock_event: sample.clock_event,
        }
    }
}

pub(crate) fn state_sample(sample: JsValue) -> Result<CoreStateSample, JsValue> {
    let sample: StateSampleInputJs = crate::decode::from_value(sample)
        .map_err(|e| type_error(&format!("invalid state sample: {e}")))?;
    sample.to_core()
}
