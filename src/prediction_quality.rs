//! Orbit and clock prediction quality and continuity assessment over a
//! receiver grid from `sidereon::prediction_quality`.

use std::str::FromStr;

use serde::{Deserialize, Serialize};
use serde_json::json;
use sidereon::prediction_quality::{
    self as core_pq, ComparedSource as CoreComparedSource, LineOfSightErrorStats,
    PredictionContinuity, PredictionContinuityReport as CoreContinuityReport, PredictionCoverage,
    PredictionEpochQuality, PredictionQualityError as CorePredictionQualityError,
    PredictionQualityOptions, PredictionQualityReport as CoreQualityReport,
    PredictionSpan as CorePredictionSpan, ReceiverGrid as CoreReceiverGrid,
    SatellitePredictionQuality,
};
use sidereon_core::orbit_scoring::{
    ClockDatum as CoreClockDatum, ErrorStats as CoreErrorStats, OrbitRegime as CoreOrbitRegime,
    RtnComponents as CoreRtnComponents, SisreWeightSelection as CoreSisreWeightSelection,
    SisreWeights as CoreSisreWeights, TriadVelocity as CoreTriadVelocity,
};
use sidereon_core::GnssSatelliteId;
use wasm_bindgen::prelude::*;

use crate::ephemeris_source::EphemerisSource;
use crate::error::{engine_error, error_with_detail, range_error, type_error};
use crate::orbit_scoring::OrbitRegime;

fn to_js<T: Serialize>(value: &T) -> Result<JsValue, JsValue> {
    value
        .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
        .map_err(|e| {
            engine_error(format!(
                "failed to serialize prediction-quality result: {e}"
            ))
        })
}

/// Largest number of epochs a [`PredictionSpan`] holds (`1_000_000`).
#[wasm_bindgen(js_name = MAX_SPAN_EPOCHS)]
pub fn max_span_epochs() -> usize {
    core_pq::MAX_SPAN_EPOCHS
}

/// Latitude bands of the default [`ReceiverGrid`] (`36`).
#[wasm_bindgen(js_name = DEFAULT_GRID_LATITUDE_BANDS)]
pub fn default_grid_latitude_bands() -> usize {
    core_pq::DEFAULT_GRID_LATITUDE_BANDS
}

/// Longitudes per latitude band of the default [`ReceiverGrid`] (`72`).
#[wasm_bindgen(js_name = DEFAULT_GRID_LONGITUDES)]
pub fn default_grid_longitudes() -> usize {
    core_pq::DEFAULT_GRID_LONGITUDES
}

/// Largest number of receivers a [`ReceiverGrid`] holds (`1_000_000`).
#[wasm_bindgen(js_name = MAX_GRID_RECEIVERS)]
pub fn max_grid_receivers() -> usize {
    core_pq::MAX_GRID_RECEIVERS
}

/// Which of the two compared sources a finding concerns.
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ComparedSource {
    /// The predicted source (or later prediction in continuity checks).
    Predicted,
    /// The truth source (or earlier prediction in continuity checks).
    Truth,
}

impl From<CoreComparedSource> for ComparedSource {
    fn from(value: CoreComparedSource) -> Self {
        match value {
            CoreComparedSource::Predicted => Self::Predicted,
            CoreComparedSource::Truth => Self::Truth,
            _ => unreachable!("unknown ComparedSource variant"),
        }
    }
}

impl From<ComparedSource> for CoreComparedSource {
    fn from(value: ComparedSource) -> Self {
        match value {
            ComparedSource::Predicted => Self::Predicted,
            ComparedSource::Truth => Self::Truth,
        }
    }
}

/// Display label of a [`ComparedSource`] (`"predicted source"` or `"truth source"`).
#[wasm_bindgen(js_name = comparedSourceToString)]
pub fn compared_source_to_string(source: ComparedSource) -> String {
    CoreComparedSource::from(source).to_string()
}

fn pq_error(error: CorePredictionQualityError) -> JsValue {
    let message = error.to_string();
    let detail = match error {
        CorePredictionQualityError::InvalidInput { field, reason } => json!({
            "kind": "INVALID_INPUT",
            "field": field,
            "reason": reason,
            "message": message,
        }),
        CorePredictionQualityError::TimeScaleMismatch { predicted, truth } => json!({
            "kind": "TIME_SCALE_MISMATCH",
            "predicted": predicted.abbrev(),
            "truth": truth.abbrev(),
            "message": message,
        }),
        CorePredictionQualityError::SourceRefused {
            product,
            satellite,
            epoch_index,
            error: source,
        } => json!({
            "kind": "SOURCE_REFUSED",
            "product": match product {
                CoreComparedSource::Predicted => "predicted",
                CoreComparedSource::Truth => "truth",
                _ => "unknown",
            },
            "satellite": satellite.to_string(),
            "epochIndex": epoch_index,
            "source": source.to_string(),
            "message": message,
        }),
        CorePredictionQualityError::NonFiniteState {
            product,
            satellite,
            epoch_index,
        } => json!({
            "kind": "NON_FINITE_STATE",
            "product": match product {
                CoreComparedSource::Predicted => "predicted",
                CoreComparedSource::Truth => "truth",
                _ => "unknown",
            },
            "satellite": satellite.to_string(),
            "epochIndex": epoch_index,
            "message": message,
        }),
        CorePredictionQualityError::DegenerateTruthState {
            satellite,
            epoch_index,
        } => json!({
            "kind": "DEGENERATE_TRUTH_STATE",
            "satellite": satellite.to_string(),
            "epochIndex": epoch_index,
            "message": message,
        }),
        CorePredictionQualityError::NoSisreWeights { satellite, regime } => json!({
            "kind": "NO_SISRE_WEIGHTS",
            "satellite": satellite.to_string(),
            "regime": regime.to_string(),
            "message": message,
        }),
        CorePredictionQualityError::UndeterminedOrbitRegime { satellite } => json!({
            "kind": "UNDETERMINED_ORBIT_REGIME",
            "satellite": satellite.to_string(),
            "message": message,
        }),
        CorePredictionQualityError::NonFiniteResult { satellite } => json!({
            "kind": "NON_FINITE_RESULT",
            "satellite": satellite.to_string(),
            "message": message,
        }),
        other => json!({
            "kind": "UNKNOWN",
            "message": other.to_string(),
        }),
    };
    error_with_detail("PredictionQualityError", &message, &detail)
}

fn usize_arg(value: f64, field: &'static str) -> Result<usize, JsValue> {
    if !value.is_finite() || value.fract() != 0.0 || value < 0.0 || value > usize::MAX as f64 {
        return Err(pq_error(CorePredictionQualityError::InvalidInput {
            field,
            reason: "must be a non-negative integer",
        }));
    }
    Ok(value as usize)
}

/// Regularly sampled time span on the compared sources' J2000 seconds axis.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq)]
pub struct PredictionSpan {
    inner: CorePredictionSpan,
}

#[wasm_bindgen]
impl PredictionSpan {
    /// Construct a span from `startJ2000S` through `endJ2000S` in steps of `stepS`.
    #[wasm_bindgen(constructor)]
    pub fn new(start_j2000_s: f64, end_j2000_s: f64, step_s: f64) -> Result<Self, JsValue> {
        CorePredictionSpan::new(start_j2000_s, end_j2000_s, step_s)
            .map(|inner| Self { inner })
            .map_err(pq_error)
    }

    /// Construct a single-epoch span at `tJ2000S`.
    pub fn instant(t_j2000_s: f64) -> Result<Self, JsValue> {
        CorePredictionSpan::instant(t_j2000_s)
            .map(|inner| Self { inner })
            .map_err(pq_error)
    }

    /// First epoch, seconds since J2000.
    #[wasm_bindgen(getter, js_name = startJ2000S)]
    pub fn start_j2000_s(&self) -> f64 {
        self.inner.start_j2000_s()
    }

    /// Last epoch, seconds since J2000.
    #[wasm_bindgen(getter, js_name = endJ2000S)]
    pub fn end_j2000_s(&self) -> f64 {
        self.inner.end_j2000_s()
    }

    /// Step between epochs, seconds.
    #[wasm_bindgen(getter, js_name = stepS)]
    pub fn step_s(&self) -> f64 {
        self.inner.step_s()
    }

    /// Strictly increasing epochs of the span as a `Float64Array`, seconds since J2000.
    #[wasm_bindgen(js_name = epochsJ2000S)]
    pub fn epochs_j2000_s(&self) -> Vec<f64> {
        self.inner.epochs_j2000_s()
    }

    /// Value equality comparison.
    pub fn equals(&self, other: &PredictionSpan) -> bool {
        self.inner == other.inner
    }
}

/// Grid of Earth-fixed receivers over which line-of-sight errors are evaluated.
#[wasm_bindgen]
#[derive(Clone, PartialEq)]
pub struct ReceiverGrid {
    inner: CoreReceiverGrid,
}

#[wasm_bindgen]
impl ReceiverGrid {
    /// Default equal-area grid (36 latitude bands by 72 longitudes = 2592 receivers).
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self {
            inner: CoreReceiverGrid::default(),
        }
    }

    /// Default equal-area grid (36 latitude bands by 72 longitudes = 2592 receivers).
    #[wasm_bindgen(js_name = defaultGrid)]
    pub fn default_grid() -> Self {
        Self::new()
    }

    /// Equal-area grid on the WGS 84 ellipsoid at zero height.
    #[wasm_bindgen(js_name = equalArea)]
    pub fn equal_area(latitude_bands: f64, longitudes: f64) -> Result<Self, JsValue> {
        let bands = usize_arg(latitude_bands, "grid.latitude_bands")?;
        let lons = usize_arg(longitudes, "grid.longitudes")?;
        CoreReceiverGrid::equal_area(bands, lons)
            .map(|inner| Self { inner })
            .map_err(pq_error)
    }

    /// Receiver grid from flat row-major `(n, 3)` Earth-fixed positions in metres.
    #[wasm_bindgen(js_name = fromEcefM)]
    pub fn from_ecef_m(positions_ecef_m: &[f64]) -> Result<Self, JsValue> {
        let (chunks, remainder) = positions_ecef_m.as_chunks::<3>();
        if !remainder.is_empty() {
            return Err(type_error(&format!(
                "positionsEcefM length must be a multiple of 3, got {}",
                positions_ecef_m.len()
            )));
        }
        CoreReceiverGrid::from_ecef_m(chunks.iter().copied())
            .map(|inner| Self { inner })
            .map_err(pq_error)
    }

    /// Number of receivers in the grid.
    #[wasm_bindgen(getter, js_name = receiverCount)]
    pub fn receiver_count(&self) -> usize {
        self.inner.receiver_count()
    }

    /// Flat row-major `(receiverCount, 3)` `Float64Array` of receiver ECEF positions, metres.
    #[wasm_bindgen(js_name = positionsEcefM)]
    pub fn positions_ecef_m(&self) -> Vec<f64> {
        let mut out = Vec::with_capacity(self.inner.receiver_count() * 3);
        for p in self.inner.positions_ecef_m() {
            out.extend_from_slice(&p);
        }
        out
    }

    /// Value equality comparison.
    pub fn equals(&self, other: &ReceiverGrid) -> bool {
        self.inner == other.inner
    }

    #[wasm_bindgen(js_name = __cloneHandle, skip_typescript)]
    pub fn clone_handle(&self) -> Self {
        self.clone()
    }
}

impl Default for ReceiverGrid {
    fn default() -> Self {
        Self::new()
    }
}

// ── options decoding ────────────────────────────────────────────────────────

#[derive(Deserialize)]
#[serde(untagged)]
enum TriadInput {
    Enum(u32),
    Label(String),
}

#[derive(Deserialize)]
#[serde(untagged)]
enum ClockDatumInput {
    Enum(u32),
    Label(String),
}

enum SisreWeightsInput {
    Label(String),
    Fixed(FixedSisreWeightsInput),
}

crate::decode::decode_by_type!(SisreWeightsInput, "a string or an object", is_text => Label, is_object => Fixed);

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FixedSisreWeightsInput {
    radial: f64,
    transverse_normal_squared: f64,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct PredictionQualityOptionsInput {
    triad: Option<TriadInput>,
    velocity_half_step_s: Option<f64>,
    sisre_weights: Option<SisreWeightsInput>,
    clock_datum: Option<ClockDatumInput>,
    elevation_mask_deg: Option<f64>,
    chip_rate_hz: Option<f64>,
    carrier_hz: Option<f64>,
}

fn parse_triad(input: TriadInput) -> Result<CoreTriadVelocity, JsValue> {
    match input {
        TriadInput::Enum(0) => Ok(CoreTriadVelocity::Inertial),
        TriadInput::Enum(1) => Ok(CoreTriadVelocity::EarthFixed),
        TriadInput::Enum(other) => Err(range_error(&format!(
            "invalid TriadVelocity enum value {other}"
        ))),
        TriadInput::Label(label) => match label.as_str() {
            "inertial" | "Inertial" => Ok(CoreTriadVelocity::Inertial),
            "earthFixed" | "earth_fixed" | "EarthFixed" => Ok(CoreTriadVelocity::EarthFixed),
            other => Err(type_error(&format!(
                "invalid triad {other:?}: expected TriadVelocity.Inertial or TriadVelocity.EarthFixed"
            ))),
        },
    }
}

fn parse_clock_datum(input: ClockDatumInput) -> Result<CoreClockDatum, JsValue> {
    match input {
        ClockDatumInput::Enum(0) => Ok(CoreClockDatum::EpochSystemMedian),
        ClockDatumInput::Enum(1) => Ok(CoreClockDatum::Unadjusted),
        ClockDatumInput::Enum(other) => Err(range_error(&format!(
            "invalid ClockDatum enum value {other}"
        ))),
        ClockDatumInput::Label(label) => match label.as_str() {
            "epochSystemMedian" | "epoch_system_median" | "EpochSystemMedian" => {
                Ok(CoreClockDatum::EpochSystemMedian)
            }
            "unadjusted" | "Unadjusted" => Ok(CoreClockDatum::Unadjusted),
            other => Err(type_error(&format!(
                "invalid clockDatum {other:?}: expected ClockDatum.EpochSystemMedian or ClockDatum.Unadjusted"
            ))),
        },
    }
}

fn parse_sisre_weights(input: SisreWeightsInput) -> Result<CoreSisreWeightSelection, JsValue> {
    match input {
        SisreWeightsInput::Label(label) => match label.as_str() {
            "montenbruck2018" | "montenbruck_2018" | "Montenbruck2018" => {
                Ok(CoreSisreWeightSelection::Montenbruck2018)
            }
            other => Err(type_error(&format!(
                "invalid sisreWeights {other:?}: expected \"montenbruck2018\" or {{ radial, transverseNormalSquared }}"
            ))),
        },
        SisreWeightsInput::Fixed(FixedSisreWeightsInput {
            radial,
            transverse_normal_squared,
        }) => {
            let weights = CoreSisreWeights::new(radial, transverse_normal_squared).map_err(|_| {
                pq_error(CorePredictionQualityError::InvalidInput {
                    field: "sisre_weights",
                    reason: "weights must be finite and non-negative",
                })
            })?;
            Ok(CoreSisreWeightSelection::Fixed(weights))
        }
    }
}

fn parse_options(
    options: JsValue,
    grid: Option<ReceiverGrid>,
) -> Result<PredictionQualityOptions, JsValue> {
    let mut out = PredictionQualityOptions::default();
    if let Some(grid) = grid {
        out.grid = grid.inner;
    }
    if options.is_undefined() || options.is_null() {
        return Ok(out);
    }
    let input: PredictionQualityOptionsInput = crate::decode::from_value(options)
        .map_err(|e| type_error(&format!("invalid PredictionQualityOptions: {e}")))?;
    if let Some(triad) = input.triad {
        out.triad = parse_triad(triad)?;
    }
    if let Some(v) = input.velocity_half_step_s {
        out.velocity_half_step_s = v;
    }
    if let Some(w) = input.sisre_weights {
        out.sisre_weights = parse_sisre_weights(w)?;
    }
    if let Some(datum) = input.clock_datum {
        out.clock_datum = parse_clock_datum(datum)?;
    }
    if let Some(v) = input.elevation_mask_deg {
        out.elevation_mask_deg = v;
    }
    if let Some(v) = input.chip_rate_hz {
        out.chip_rate_hz = v;
    }
    if let Some(v) = input.carrier_hz {
        out.carrier_hz = v;
    }
    Ok(out)
}

fn parse_satellites(satellites: JsValue) -> Result<Vec<GnssSatelliteId>, JsValue> {
    let tokens: Vec<String> = crate::decode::from_value(satellites)
        .map_err(|e| type_error(&format!("satellites must be an array of strings: {e}")))?;
    tokens
        .iter()
        .map(|s| {
            GnssSatelliteId::from_str(s)
                .map_err(|e| type_error(&format!("invalid satellite token {s:?}: {e}")))
        })
        .collect()
}

// ── serialized report mirrors ───────────────────────────────────────────────

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RtnComponentsJs {
    radial_m: f64,
    transverse_m: f64,
    normal_m: f64,
}

impl From<CoreRtnComponents> for RtnComponentsJs {
    fn from(c: CoreRtnComponents) -> Self {
        Self {
            radial_m: c.radial_m,
            transverse_m: c.transverse_m,
            normal_m: c.normal_m,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ErrorStatsJs {
    rms_m: f64,
    mean_m: f64,
    max_abs_m: f64,
}

impl From<CoreErrorStats> for ErrorStatsJs {
    fn from(s: CoreErrorStats) -> Self {
        Self {
            rms_m: s.rms_m,
            mean_m: s.mean_m,
            max_abs_m: s.max_abs_m,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SisreWeightsJs {
    radial: f64,
    transverse_normal_squared: f64,
}

impl From<CoreSisreWeights> for SisreWeightsJs {
    fn from(w: CoreSisreWeights) -> Self {
        Self {
            radial: w.radial(),
            transverse_normal_squared: w.transverse_normal_squared(),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LineOfSightErrorStatsJs {
    count: usize,
    range_max_abs_m: f64,
    range_rms_m: f64,
    range_rate_max_abs_m_s: f64,
    range_rate_rms_m_s: f64,
    code_phase_max_abs_chips: f64,
    code_phase_rms_chips: f64,
    doppler_max_abs_hz: f64,
    doppler_rms_hz: f64,
}

impl From<LineOfSightErrorStats> for LineOfSightErrorStatsJs {
    fn from(s: LineOfSightErrorStats) -> Self {
        Self {
            count: s.count,
            range_max_abs_m: s.range_max_abs_m,
            range_rms_m: s.range_rms_m,
            range_rate_max_abs_m_s: s.range_rate_max_abs_m_s,
            range_rate_rms_m_s: s.range_rate_rms_m_s,
            code_phase_max_abs_chips: s.code_phase_max_abs_chips,
            code_phase_rms_chips: s.code_phase_rms_chips,
            doppler_max_abs_hz: s.doppler_max_abs_hz,
            doppler_rms_hz: s.doppler_rms_hz,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PredictionEpochQualityJs {
    epoch_index: usize,
    t_j2000_s: f64,
    components: RtnComponentsJs,
    orbit_3d_m: f64,
    clock_m: Option<f64>,
    clock_rate_m_s: Option<f64>,
    sisre_orbit_m: f64,
    sisre_m: Option<f64>,
    line_of_sight_orbit: Option<LineOfSightErrorStatsJs>,
    line_of_sight: Option<LineOfSightErrorStatsJs>,
}

impl From<&PredictionEpochQuality> for PredictionEpochQualityJs {
    fn from(e: &PredictionEpochQuality) -> Self {
        Self {
            epoch_index: e.epoch_index,
            t_j2000_s: e.t_j2000_s,
            components: RtnComponentsJs::from(e.components),
            orbit_3d_m: e.orbit_3d_m,
            clock_m: e.clock_m,
            clock_rate_m_s: e.clock_rate_m_s,
            sisre_orbit_m: e.sisre_orbit_m,
            sisre_m: e.sisre_m,
            line_of_sight_orbit: e.line_of_sight_orbit.map(LineOfSightErrorStatsJs::from),
            line_of_sight: e.line_of_sight.map(LineOfSightErrorStatsJs::from),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PredictionCoverageJs {
    epochs: usize,
    scored: usize,
    clocked: usize,
    truth_missing: usize,
    predicted_missing: usize,
}

impl From<PredictionCoverage> for PredictionCoverageJs {
    fn from(c: PredictionCoverage) -> Self {
        Self {
            epochs: c.epochs,
            scored: c.scored,
            clocked: c.clocked,
            truth_missing: c.truth_missing,
            predicted_missing: c.predicted_missing,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SatellitePredictionQualityJs {
    satellite: String,
    orbit_regime: Option<u32>,
    sisre_weights: Option<SisreWeightsJs>,
    epochs: Vec<PredictionEpochQualityJs>,
    radial: Option<ErrorStatsJs>,
    transverse: Option<ErrorStatsJs>,
    normal: Option<ErrorStatsJs>,
    orbit_3d: Option<ErrorStatsJs>,
    sisre_orbit: Option<ErrorStatsJs>,
    clock: Option<ErrorStatsJs>,
    sisre: Option<ErrorStatsJs>,
    line_of_sight_orbit: Option<LineOfSightErrorStatsJs>,
    line_of_sight: Option<LineOfSightErrorStatsJs>,
    coverage: PredictionCoverageJs,
}

impl From<&SatellitePredictionQuality> for SatellitePredictionQualityJs {
    fn from(s: &SatellitePredictionQuality) -> Self {
        let orbit_regime = s.orbit_regime.map(|r: CoreOrbitRegime| {
            let mapped: OrbitRegime = r.into();
            mapped as u32
        });
        Self {
            satellite: s.satellite.to_string(),
            orbit_regime,
            sisre_weights: s.sisre_weights.map(SisreWeightsJs::from),
            epochs: s
                .epochs
                .iter()
                .map(PredictionEpochQualityJs::from)
                .collect(),
            radial: s.radial.map(ErrorStatsJs::from),
            transverse: s.transverse.map(ErrorStatsJs::from),
            normal: s.normal.map(ErrorStatsJs::from),
            orbit_3d: s.orbit_3d.map(ErrorStatsJs::from),
            sisre_orbit: s.sisre_orbit.map(ErrorStatsJs::from),
            clock: s.clock.map(ErrorStatsJs::from),
            sisre: s.sisre.map(ErrorStatsJs::from),
            line_of_sight_orbit: s.line_of_sight_orbit.map(LineOfSightErrorStatsJs::from),
            line_of_sight: s.line_of_sight.map(LineOfSightErrorStatsJs::from),
            coverage: PredictionCoverageJs::from(s.coverage),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PredictionContinuityJs {
    satellite: String,
    overlap_epochs: usize,
    overlap_start_j2000_s: Option<f64>,
    overlap_end_j2000_s: Option<f64>,
    orbit_3d_max_m: Option<f64>,
    clock_max_abs_m: Option<f64>,
    line_of_sight_orbit: Option<LineOfSightErrorStatsJs>,
    line_of_sight: Option<LineOfSightErrorStatsJs>,
}

impl From<&PredictionContinuity> for PredictionContinuityJs {
    fn from(c: &PredictionContinuity) -> Self {
        Self {
            satellite: c.satellite.to_string(),
            overlap_epochs: c.overlap_epochs,
            overlap_start_j2000_s: c.overlap_start_j2000_s,
            overlap_end_j2000_s: c.overlap_end_j2000_s,
            orbit_3d_max_m: c.orbit_3d_max_m,
            clock_max_abs_m: c.clock_max_abs_m,
            line_of_sight_orbit: c.line_of_sight_orbit.map(LineOfSightErrorStatsJs::from),
            line_of_sight: c.line_of_sight.map(LineOfSightErrorStatsJs::from),
        }
    }
}

/// Typed-array view of per-epoch prediction quality series for one satellite.
/// Optional clock columns carry `NaN` where an epoch has no clock difference.
#[wasm_bindgen]
pub struct PredictionEpochSeries {
    epoch_indices: Vec<u32>,
    t_j2000_s: Vec<f64>,
    radial_m: Vec<f64>,
    transverse_m: Vec<f64>,
    normal_m: Vec<f64>,
    orbit_3d_m: Vec<f64>,
    sisre_orbit_m: Vec<f64>,
    clock_m: Vec<f64>,
    clock_rate_m_s: Vec<f64>,
    sisre_m: Vec<f64>,
}

#[wasm_bindgen]
impl PredictionEpochSeries {
    /// Scored epoch indices into `report.epochsJ2000S` (`Uint32Array`).
    #[wasm_bindgen(getter, js_name = epochIndices)]
    pub fn epoch_indices(&self) -> Vec<u32> {
        self.epoch_indices.clone()
    }

    /// Scored epoch timestamps, seconds since J2000 (`Float64Array`).
    #[wasm_bindgen(getter, js_name = tJ2000S)]
    pub fn t_j2000_s(&self) -> Vec<f64> {
        self.t_j2000_s.clone()
    }

    /// Radial orbit differences, metres (`Float64Array`).
    #[wasm_bindgen(getter, js_name = radialM)]
    pub fn radial_m(&self) -> Vec<f64> {
        self.radial_m.clone()
    }

    /// Transverse (along-track) orbit differences, metres (`Float64Array`).
    #[wasm_bindgen(getter, js_name = transverseM)]
    pub fn transverse_m(&self) -> Vec<f64> {
        self.transverse_m.clone()
    }

    /// Normal (cross-track) orbit differences, metres (`Float64Array`).
    #[wasm_bindgen(getter, js_name = normalM)]
    pub fn normal_m(&self) -> Vec<f64> {
        self.normal_m.clone()
    }

    /// 3D orbit error magnitudes, metres (`Float64Array`).
    #[wasm_bindgen(getter, js_name = orbit3dM)]
    pub fn orbit_3d_m(&self) -> Vec<f64> {
        self.orbit_3d_m.clone()
    }

    /// Orbit-only SISRE series, metres (`Float64Array`).
    #[wasm_bindgen(getter, js_name = sisreOrbitM)]
    pub fn sisre_orbit_m(&self) -> Vec<f64> {
        self.sisre_orbit_m.clone()
    }

    /// Clock differences, metres (`Float64Array`; `NaN` where unavailable).
    #[wasm_bindgen(getter, js_name = clockM)]
    pub fn clock_m(&self) -> Vec<f64> {
        self.clock_m.clone()
    }

    /// Clock-rate differences, metres per second (`Float64Array`; `NaN` where unavailable).
    #[wasm_bindgen(getter, js_name = clockRateMS)]
    pub fn clock_rate_m_s(&self) -> Vec<f64> {
        self.clock_rate_m_s.clone()
    }

    /// Combined SISRE series, metres (`Float64Array`; `NaN` where unclocked).
    #[wasm_bindgen(getter, js_name = sisreM)]
    pub fn sisre_m(&self) -> Vec<f64> {
        self.sisre_m.clone()
    }
}

/// Result of [`assessPrediction`].
#[wasm_bindgen]
#[derive(Clone, PartialEq)]
pub struct PredictionQualityReport {
    inner: CoreQualityReport,
}

#[wasm_bindgen]
impl PredictionQualityReport {
    /// Span epochs as a `Float64Array`, seconds since J2000.
    #[wasm_bindgen(getter, js_name = epochsJ2000S)]
    pub fn epochs_j2000_s(&self) -> Vec<f64> {
        self.inner.epochs_j2000_s.clone()
    }

    /// Per-satellite quality summaries in the requested satellite order.
    #[wasm_bindgen(
        getter,
        js_name = perSatellite,
        unchecked_return_type = "SatellitePredictionQuality[]"
    )]
    pub fn per_satellite(&self) -> Result<JsValue, JsValue> {
        let items: Vec<_> = self
            .inner
            .per_satellite
            .iter()
            .map(SatellitePredictionQualityJs::from)
            .collect();
        to_js(&items)
    }

    /// Extract the per-epoch orbit/clock series for `satellite` as packed typed arrays,
    /// or `undefined` if `satellite` is not in the report.
    #[wasm_bindgen(js_name = epochSeries)]
    pub fn epoch_series(&self, satellite: &str) -> Result<Option<PredictionEpochSeries>, JsValue> {
        let sat = GnssSatelliteId::from_str(satellite)
            .map_err(|e| type_error(&format!("invalid satellite token {satellite:?}: {e}")))?;
        let Some(entry) = self
            .inner
            .per_satellite
            .iter()
            .find(|item| item.satellite == sat)
        else {
            return Ok(None);
        };
        let n = entry.epochs.len();
        let mut epoch_indices = Vec::with_capacity(n);
        let mut t_j2000_s = Vec::with_capacity(n);
        let mut radial_m = Vec::with_capacity(n);
        let mut transverse_m = Vec::with_capacity(n);
        let mut normal_m = Vec::with_capacity(n);
        let mut orbit_3d_m = Vec::with_capacity(n);
        let mut sisre_orbit_m = Vec::with_capacity(n);
        let mut clock_m = Vec::with_capacity(n);
        let mut clock_rate_m_s = Vec::with_capacity(n);
        let mut sisre_m = Vec::with_capacity(n);
        for ep in &entry.epochs {
            epoch_indices.push(ep.epoch_index as u32);
            t_j2000_s.push(ep.t_j2000_s);
            radial_m.push(ep.components.radial_m);
            transverse_m.push(ep.components.transverse_m);
            normal_m.push(ep.components.normal_m);
            orbit_3d_m.push(ep.orbit_3d_m);
            sisre_orbit_m.push(ep.sisre_orbit_m);
            clock_m.push(ep.clock_m.unwrap_or(f64::NAN));
            clock_rate_m_s.push(ep.clock_rate_m_s.unwrap_or(f64::NAN));
            sisre_m.push(ep.sisre_m.unwrap_or(f64::NAN));
        }
        Ok(Some(PredictionEpochSeries {
            epoch_indices,
            t_j2000_s,
            radial_m,
            transverse_m,
            normal_m,
            orbit_3d_m,
            sisre_orbit_m,
            clock_m,
            clock_rate_m_s,
            sisre_m,
        }))
    }

    /// Value equality comparison.
    pub fn equals(&self, other: &PredictionQualityReport) -> bool {
        self.inner == other.inner
    }
}

/// Result of [`predictionContinuity`].
#[wasm_bindgen]
#[derive(Clone, PartialEq)]
pub struct PredictionContinuityReport {
    inner: CoreContinuityReport,
}

#[wasm_bindgen]
impl PredictionContinuityReport {
    /// Span epochs as a `Float64Array`, seconds since J2000.
    #[wasm_bindgen(getter, js_name = epochsJ2000S)]
    pub fn epochs_j2000_s(&self) -> Vec<f64> {
        self.inner.epochs_j2000_s.clone()
    }

    /// Per-satellite continuity metrics in the requested satellite order.
    #[wasm_bindgen(
        getter,
        js_name = perSatellite,
        unchecked_return_type = "PredictionContinuity[]"
    )]
    pub fn per_satellite(&self) -> Result<JsValue, JsValue> {
        let items: Vec<_> = self
            .inner
            .per_satellite
            .iter()
            .map(PredictionContinuityJs::from)
            .collect();
        to_js(&items)
    }

    /// Value equality comparison.
    pub fn equals(&self, other: &PredictionContinuityReport) -> bool {
        self.inner == other.inner
    }
}

/// Assess a predicted ephemeris source against a truth ephemeris source for
/// `satellites` over `span`.
#[wasm_bindgen(js_name = assessPrediction)]
pub fn assess_prediction(
    predicted: &EphemerisSource,
    truth: &EphemerisSource,
    #[wasm_bindgen(unchecked_param_type = "string[]")] satellites: JsValue,
    span: &PredictionSpan,
    #[wasm_bindgen(unchecked_optional_param_type = "PredictionQualityOptions | null")]
    options: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "ReceiverGrid | null")] grid: Option<
        ReceiverGrid,
    >,
) -> Result<PredictionQualityReport, JsValue> {
    let sats = parse_satellites(satellites)?;
    let options = parse_options(options, grid)?;
    let report = predicted.with(|predicted| {
        truth.with(|truth| {
            core_pq::assess_prediction(predicted, truth, &sats, &span.inner, &options)
                .map_err(pq_error)
        })
    })?;
    Ok(PredictionQualityReport { inner: report })
}

/// Assess orbit, clock, and receiver-grid continuity between two predictions
/// (`earlier` and `later`) for `satellites` over `span`.
#[wasm_bindgen(js_name = predictionContinuity)]
pub fn prediction_continuity(
    earlier: &EphemerisSource,
    later: &EphemerisSource,
    #[wasm_bindgen(unchecked_param_type = "string[]")] satellites: JsValue,
    span: &PredictionSpan,
    #[wasm_bindgen(unchecked_optional_param_type = "PredictionQualityOptions | null")]
    options: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "ReceiverGrid | null")] grid: Option<
        ReceiverGrid,
    >,
) -> Result<PredictionContinuityReport, JsValue> {
    let sats = parse_satellites(satellites)?;
    let options = parse_options(options, grid)?;
    let report = earlier.with(|earlier| {
        later.with(|later| {
            core_pq::prediction_continuity(earlier, later, &sats, &span.inner, &options)
                .map_err(pq_error)
        })
    })?;
    Ok(PredictionContinuityReport { inner: report })
}

#[wasm_bindgen(typescript_custom_section)]
const TS_PREDICTION_QUALITY: &str = r#"
export type PredictionSisreWeightsInput =
    | SisreWeightSelection
    | SisreWeights
    | "montenbruck2018"
    | "montenbruck_2018"
    | { radial: number; transverseNormalSquared: number };

export interface PredictionQualityOptions {
    triad?: TriadVelocity | "inertial" | "earthFixed" | "earth_fixed" | null;
    velocityHalfStepS?: number | null;
    /** Read by `assessPrediction` only; `predictionContinuity` refuses other weights than the default. */
    sisreWeights?: PredictionSisreWeightsInput | null;
    clockDatum?: ClockDatum | "epochSystemMedian" | "epoch_system_median" | "unadjusted" | null;
    grid?: ReceiverGrid | null;
    elevationMaskDeg?: number | null;
    chipRateHz?: number | null;
    carrierHz?: number | null;
}

export interface PredictionRtnComponents {
    radialM: number;
    transverseM: number;
    normalM: number;
}

export interface PredictionErrorStats {
    rmsM: number;
    meanM: number;
    maxAbsM: number;
}

export interface PredictionSisreWeights {
    radial: number;
    transverseNormalSquared: number;
}

export interface LineOfSightErrorStats {
    count: number;
    rangeMaxAbsM: number;
    rangeRmsM: number;
    rangeRateMaxAbsMS: number;
    rangeRateRmsMS: number;
    codePhaseMaxAbsChips: number;
    codePhaseRmsChips: number;
    dopplerMaxAbsHz: number;
    dopplerRmsHz: number;
}

export interface PredictionEpochQuality {
    epochIndex: number;
    tJ2000S: number;
    components: PredictionRtnComponents;
    orbit3dM: number;
    clockM: number | null;
    clockRateMS: number | null;
    sisreOrbitM: number;
    sisreM: number | null;
    lineOfSightOrbit: LineOfSightErrorStats | null;
    lineOfSight: LineOfSightErrorStats | null;
}

export interface PredictionCoverage {
    epochs: number;
    scored: number;
    clocked: number;
    truthMissing: number;
    predictedMissing: number;
}

export interface SatellitePredictionQuality {
    satellite: string;
    orbitRegime: OrbitRegime | null;
    sisreWeights: PredictionSisreWeights | null;
    epochs: PredictionEpochQuality[];
    radial: PredictionErrorStats | null;
    transverse: PredictionErrorStats | null;
    normal: PredictionErrorStats | null;
    orbit3d: PredictionErrorStats | null;
    sisreOrbit: PredictionErrorStats | null;
    clock: PredictionErrorStats | null;
    sisre: PredictionErrorStats | null;
    lineOfSightOrbit: LineOfSightErrorStats | null;
    lineOfSight: LineOfSightErrorStats | null;
    coverage: PredictionCoverage;
}

export interface PredictionContinuity {
    satellite: string;
    overlapEpochs: number;
    overlapStartJ2000S: number | null;
    overlapEndJ2000S: number | null;
    orbit3dMaxM: number | null;
    clockMaxAbsM: number | null;
    lineOfSightOrbit: LineOfSightErrorStats | null;
    lineOfSight: LineOfSightErrorStats | null;
}

export type PredictionQualityErrorDetail =
    | { kind: "INVALID_INPUT"; field: string; reason: string; message: string }
    | { kind: "TIME_SCALE_MISMATCH"; predicted: string; truth: string; message: string }
    | { kind: "SOURCE_REFUSED"; product: "predicted" | "truth"; satellite: string; epochIndex: number; source: string; message: string }
    | { kind: "NON_FINITE_STATE"; product: "predicted" | "truth"; satellite: string; epochIndex: number; message: string }
    | { kind: "DEGENERATE_TRUTH_STATE"; satellite: string; epochIndex: number; message: string }
    | { kind: "NO_SISRE_WEIGHTS"; satellite: string; regime: string; message: string }
    | { kind: "UNDETERMINED_ORBIT_REGIME"; satellite: string; message: string }
    | { kind: "NON_FINITE_RESULT"; satellite: string; message: string };

export interface PredictionQualityError extends Error {
    readonly name: "PredictionQualityError";
    readonly detail: PredictionQualityErrorDetail;
}
"#;
