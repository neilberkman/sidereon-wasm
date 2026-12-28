//! What a precise product covers, its records without a position, and its comparison
//! with other states.

use serde::{Deserialize, Serialize};
use sidereon_core::ephemeris::{
    assess_continuity, compare_position_series as core_compare_position_series,
    sp3_ecef_state_to_eci as core_sp3_ecef_state_to_eci, ReferenceState, Sp3ChannelCoverage,
    Sp3ClockRecord,
};
use wasm_bindgen::prelude::*;

use crate::core_error::{core_error_js, observables_error_js, ObservablesErrorDetail};
use crate::earth_orientation::EarthOrientation;
use crate::ephemeris_source::{parse_satellite, EphemerisSource};
use crate::error::{engine_error, index_arg, range_error, to_plain_js, type_error};
use crate::orbit_state::CartesianState;
use crate::precise_samples::{decode_core_samples, instant_to_js, InstantJs};
use crate::sp3::{continuity_options, continuity_options_error_js, ContinuityReportJs, Sp3};

#[wasm_bindgen(typescript_custom_section)]
const TYPES: &str = r#"
/** An SP3 record with a clock but without a position. */
export interface Sp3ClockRecord {
  satellite: string;
  clockS: number;
  /** The number of the file, in microseconds. */
  clockUs: number;
  velocityMS: [number, number, number] | null;
  clockRateSS: number | null;
  /** The number of the file, in 1e-4 microseconds per second. */
  clockRateRaw: number | null;
  clockEvent: boolean;
  clockPredicted: boolean;
  maneuver: boolean;
  orbitPredicted: boolean;
}

/** Epochs one after the other at which a satellite has the value. Indices count the epochs of the product. */
export interface Sp3CoverageSpan {
  firstIndex: number;
  lastIndex: number;
  epochs: number;
  firstInstant: Sp3SampleInstant;
  lastInstant: Sp3SampleInstant;
}

/** Epochs without the value, before, between or after the spans. */
export interface Sp3CoverageGap {
  /** The last epoch with the value before the gap. `null` at the start of the product. */
  afterIndex: number | null;
  /** The first epoch with the value after the gap. `null` at the end of the product. */
  beforeIndex: number | null;
  /** 0 where the product itself has no epoch between the two. */
  missingEpochs: number;
}

/** Where a satellite has positions, or clocks. */
export interface Sp3ChannelCoverage {
  epochs: number;
  /** At every epoch, without a break. */
  isComplete: boolean;
  spans: Sp3CoverageSpan[];
  gaps: Sp3CoverageGap[];
}

export interface Sp3SatelliteCoverage {
  satellite: string;
  /** Whether the header lists it. */
  declared: boolean;
  positions: Sp3ChannelCoverage;
  /** Also the clocks of records without a position. */
  clocks: Sp3ChannelCoverage;
}

/** What each satellite of a product has, and the grid of its epochs. */
export interface Sp3Coverage {
  grid: {
    /** The step of the epochs, or `null` where they have none. */
    intervalS: number | null;
    agreesWithHeader: boolean;
    /** Epochs that are not after the one before them. */
    outOfOrder: number[];
    /** Epochs that an SP3 record cannot state exactly. */
    unplaced: number[];
  };
  satellites: Sp3SatelliteCoverage[];
}

/** One state to compare an ephemeris with. */
export interface ReferenceStateInput {
  /** Seconds past J2000 in the time scale of the ephemeris. */
  tJ2000S: number;
  /** Earth-fixed. */
  positionEcefM: Vec3;
  clockS?: number | null;
}

/** An ephemeris less a reference at one epoch. */
export interface PositionSeriesDifference {
  tJ2000S: number;
  positionM: [number, number, number];
  referencePositionM: [number, number, number];
  positionDifferenceM: [number, number, number];
  distanceM: number;
  clockS: number | null;
  referenceClockS: number | null;
  /** `null` unless both have a clock. */
  clockDifferenceS: number | null;
}

export interface PositionSeriesComparison {
  /** In the order of the reference. */
  epochs: PositionSeriesDifference[];
  maxDistanceM: number;
  rmsDistanceM: number;
  /** The largest without its sign. `null` unless both have a clock at an epoch. */
  maxClockDifferenceS: number | null;
}
"#;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ClockRecordJs {
    satellite: String,
    clock_s: f64,
    clock_us: f64,
    #[serde(rename = "velocityMS")]
    velocity_m_s: Option<[f64; 3]>,
    #[serde(rename = "clockRateSS")]
    clock_rate_s_s: Option<f64>,
    clock_rate_raw: Option<f64>,
    clock_event: bool,
    clock_predicted: bool,
    maneuver: bool,
    orbit_predicted: bool,
}

impl ClockRecordJs {
    fn new(satellite: sidereon_core::GnssSatelliteId, record: &Sp3ClockRecord) -> Self {
        Self {
            satellite: satellite.to_string(),
            clock_s: record.clock_s,
            clock_us: record.clock_us,
            velocity_m_s: record.velocity.map(|velocity| velocity.as_array()),
            clock_rate_s_s: record.clock_rate_s_s,
            clock_rate_raw: record.clock_rate_raw,
            clock_event: record.flags.clock_event,
            clock_predicted: record.flags.clock_predicted,
            maneuver: record.flags.maneuver,
            orbit_predicted: record.flags.orbit_predicted,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SpanJs {
    first_index: usize,
    last_index: usize,
    epochs: usize,
    first_instant: InstantJs,
    last_instant: InstantJs,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GapJs {
    after_index: Option<usize>,
    before_index: Option<usize>,
    missing_epochs: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ChannelJs {
    epochs: usize,
    is_complete: bool,
    spans: Vec<SpanJs>,
    gaps: Vec<GapJs>,
}

impl From<&Sp3ChannelCoverage> for ChannelJs {
    fn from(channel: &Sp3ChannelCoverage) -> Self {
        Self {
            epochs: channel.epochs,
            is_complete: channel.is_complete(),
            spans: channel
                .spans
                .iter()
                .map(|span| SpanJs {
                    first_index: span.first_index,
                    last_index: span.last_index,
                    epochs: span.epochs(),
                    first_instant: instant_to_js(&span.first_epoch),
                    last_instant: instant_to_js(&span.last_epoch),
                })
                .collect(),
            gaps: channel
                .gaps
                .iter()
                .map(|gap| GapJs {
                    after_index: gap.after_index,
                    before_index: gap.before_index,
                    missing_epochs: gap.missing_epochs,
                })
                .collect(),
        }
    }
}

#[derive(Serialize)]
struct SatelliteJs {
    satellite: String,
    declared: bool,
    positions: ChannelJs,
    clocks: ChannelJs,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GridJs {
    interval_s: Option<f64>,
    agrees_with_header: bool,
    out_of_order: Vec<usize>,
    unplaced: Vec<usize>,
}

#[derive(Serialize)]
struct CoverageJs {
    grid: GridJs,
    satellites: Vec<SatelliteJs>,
}

#[wasm_bindgen]
impl Sp3 {
    /// The record of a satellite with a clock but without a position at an epoch of the
    /// product. Throws where there is none.
    #[wasm_bindgen(js_name = clockRecord, unchecked_return_type = "Sp3ClockRecord")]
    pub fn clock_record(&self, satellite: &str, epoch_index: f64) -> Result<JsValue, JsValue> {
        let satellite = parse_satellite(satellite)?;
        let record = self
            .inner
            .clock_record(satellite, index_arg(epoch_index, "epochIndex")?)
            .map_err(|error| core_error_js(&error))?;
        to_plain_js(&ClockRecordJs::new(satellite, &record), "Sp3ClockRecord")
    }

    /// The records with a clock but without a position at an epoch of the product, by
    /// satellite. `state` and `states` do not hold them.
    #[wasm_bindgen(js_name = clockRecordsAt, unchecked_return_type = "Sp3ClockRecord[]")]
    pub fn clock_records_at(&self, epoch_index: f64) -> Result<JsValue, JsValue> {
        let rows: Vec<ClockRecordJs> = self
            .inner
            .clock_records_at(index_arg(epoch_index, "epochIndex")?)
            .map_err(|error| core_error_js(&error))?
            .iter()
            .map(|(satellite, record)| ClockRecordJs::new(*satellite, record))
            .collect();
        to_plain_js(&rows, "Sp3ClockRecord[]")
    }

    /// The epochs at which each satellite has positions and clocks, and the gaps between
    /// them.
    ///
    /// Satellites of the header without a record are listed too. The coverage is that of
    /// the records: a position can still be refused near the end of a span.
    #[wasm_bindgen(js_name = satelliteCoverage, unchecked_return_type = "Sp3Coverage")]
    pub fn satellite_coverage(&self) -> Result<JsValue, JsValue> {
        let coverage = self.inner.satellite_coverage();
        to_plain_js(
            &CoverageJs {
                grid: GridJs {
                    interval_s: coverage.grid.interval_s,
                    agrees_with_header: coverage.grid.agrees_with_header,
                    out_of_order: coverage.grid.out_of_order,
                    unplaced: coverage.grid.unplaced,
                },
                satellites: coverage
                    .satellites
                    .iter()
                    .map(|found| SatelliteJs {
                        satellite: found.satellite.to_string(),
                        declared: found.declared,
                        positions: (&found.positions).into(),
                        clocks: (&found.clocks).into(),
                    })
                    .collect(),
            },
            "Sp3Coverage",
        )
    }
}

/// Check the continuity of samples that are not in an SP3 product.
///
/// The further arguments and the result are those of `Sp3.checkContinuity`. The samples of
/// a satellite are taken in the order of their epochs, which are in one time scale.
#[wasm_bindgen(js_name = checkSampleContinuity, unchecked_return_type = "ContinuityReport")]
pub fn check_sample_continuity(
    #[wasm_bindgen(unchecked_param_type = "Sp3PreciseEphemerisSampleInput[]")] samples: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "Sp3SpeedBoundInput | null")]
    orbit_class: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "number | null")] residual_tolerance_m: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "number | null")] gap_threshold_factor: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "Sp3OrbitResidualTolerance | null")]
    orbit_residual_tolerance: JsValue,
) -> Result<JsValue, JsValue> {
    let samples = decode_core_samples(samples)?;
    let Some(first) = samples.first() else {
        return Err(type_error("samples must not be empty"));
    };
    if samples
        .iter()
        .any(|sample| sample.epoch.scale != first.epoch.scale)
    {
        return Err(range_error("samples must have one time scale"));
    }
    let options = continuity_options(
        orbit_class,
        residual_tolerance_m,
        gap_threshold_factor,
        orbit_residual_tolerance,
    )?;
    let assessment = assess_continuity(&samples, &options).map_err(continuity_options_error_js)?;
    serde_wasm_bindgen::to_value(&ContinuityReportJs::new(
        &assessment.report,
        &assessment.untested,
    ))
    .map_err(|error| engine_error(error.to_string()))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReferenceStateJs {
    t_j2000_s: f64,
    #[serde(deserialize_with = "crate::exact::vec3")]
    position_ecef_m: [f64; 3],
    #[serde(default)]
    clock_s: Option<f64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DifferenceJs {
    t_j2000_s: f64,
    position_m: [f64; 3],
    reference_position_m: [f64; 3],
    position_difference_m: [f64; 3],
    distance_m: f64,
    clock_s: Option<f64>,
    reference_clock_s: Option<f64>,
    clock_difference_s: Option<f64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ComparisonJs {
    epochs: Vec<DifferenceJs>,
    max_distance_m: f64,
    rms_distance_m: f64,
    max_clock_difference_s: Option<f64>,
}

/// The positions and clocks of a satellite in any ephemeris source less those of a
/// reference, epoch by epoch.
///
/// Throws at the first epoch for which the source has no state. An epoch before the first or
/// after the last record of the satellite is one, unless the source extrapolates, as after
/// `withExtrapolate(true)`.
#[wasm_bindgen(
    js_name = comparePositionSeries,
    unchecked_return_type = "PositionSeriesComparison"
)]
pub fn compare_position_series(
    source: &EphemerisSource,
    satellite: &str,
    #[wasm_bindgen(unchecked_param_type = "ReferenceStateInput[]")] reference: JsValue,
) -> Result<JsValue, JsValue> {
    let satellite = parse_satellite(satellite)?;
    let reference: Vec<ReferenceStateJs> = crate::decode::from_value(reference)
        .map_err(|e| type_error(&format!("invalid reference states: {e}")))?;
    if reference.is_empty() {
        return Err(type_error("reference must not be empty"));
    }
    if let Some(index) = reference
        .iter()
        .position(|state| state.clock_s.is_some_and(|clock_s| !clock_s.is_finite()))
    {
        return Err(range_error(&format!(
            "reference[{index}].clockS must be finite, or null for none"
        )));
    }
    let reference: Vec<ReferenceState> = reference
        .into_iter()
        .map(|state| ReferenceState {
            query_j2000_s: state.t_j2000_s,
            position_ecef_m: state.position_ecef_m,
            clock_s: state.clock_s,
        })
        .collect();
    let found = source.with_observable(|source| {
        core_compare_position_series(source, satellite, &reference)
            .map_err(|error| observables_error_js(&ObservablesErrorDetail::from(&error)))
    })?;
    to_plain_js(
        &ComparisonJs {
            epochs: found
                .per_epoch
                .iter()
                .map(|epoch| DifferenceJs {
                    t_j2000_s: epoch.query_j2000_s,
                    position_m: epoch.interpolated_position_m,
                    reference_position_m: epoch.reference_position_m,
                    position_difference_m: epoch.position_diff_m,
                    distance_m: epoch.position_norm_m,
                    clock_s: epoch.interpolated_clock_s,
                    reference_clock_s: epoch.reference_clock_s,
                    clock_difference_s: epoch.clock_diff_s,
                })
                .collect(),
            max_distance_m: found.max_position_norm_m,
            rms_distance_m: found.rms_position_norm_m,
            max_clock_difference_s: found.max_abs_clock_diff_s,
        },
        "PositionSeriesComparison",
    )
}

/// The inertial (GCRF) state of an Earth-fixed state sample, with the Earth orientation at
/// its epoch. The velocity includes the rotation of the Earth. The epoch of the result is in
/// TDB.
#[wasm_bindgen(js_name = sp3EcefStateToEci)]
pub fn sp3_ecef_state_to_eci(
    #[wasm_bindgen(unchecked_param_type = "Sp3PreciseEphemerisStateSampleInput")] sample: JsValue,
    orientation: &EarthOrientation,
) -> Result<CartesianState, JsValue> {
    let sample = crate::orbit_determination::state_sample(sample)?;
    core_sp3_ecef_state_to_eci(&sample, &orientation.0)
        .map(CartesianState)
        .map_err(crate::domain_error::frame_error)
}
