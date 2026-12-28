//! Time-of-closest-approach (TCA) finding, screening, and collision probability.
//!
//! Thin wrappers over `sidereon_core::astro::tca`. The SGP4 propagation, the
//! event-finder bracketing/refinement, and the collision-probability evaluation
//! all live in the crate; this layer parses TLE line pairs, marshals the search
//! window and finder/Pc options, and re-encodes the candidate / conjunction
//! results as plain JS objects. Only the serial screening path is used, so no
//! thread pool is spawned under wasm32.
//!
//! Search-window times cross as unix-microsecond UTC stamps (`bigint`), the same
//! time convention as the rest of the binding, and are converted to the SGP4
//! UTC Julian date the finder consumes.

use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

use sidereon::tle::{parse_with_policy as parse_tle_with_policy, TlePolicy};
use sidereon_core::astro::conjunction::{ConjunctionError, PcMethod};
use sidereon_core::astro::covariance::Covariance6;
use sidereon_core::astro::sgp4::{ElementSet, JulianDate, OpsMode, Satellite};
use sidereon_core::astro::tca::{
    find_tca_candidates as core_find_tca_candidates,
    find_tca_conjunctions as core_find_tca_conjunctions,
    find_tca_conjunctions_with_propagated_covariance as core_find_conjunctions_propagated,
    screen_catalog_pairs as core_screen_catalog_pairs,
    screen_state_vector_catalog as core_screen_state_vector_catalog, screen_tca_candidates_serial,
    screen_tca_catalog_serial, screen_tca_conjunctions_serial,
    screen_tca_conjunctions_with_propagated_covariance_serial,
    tca_collision_probability as core_tca_collision_probability,
    tca_collision_probability_with_propagated_covariance as core_tca_probability_propagated,
    teme_to_gcrs_position_covariance as core_teme_to_gcrs_position_covariance,
    CatalogScreeningOptions, CatalogScreeningResult, CatalogStateVector, TcaCandidate,
    TcaCatalogEntry, TcaCatalogHit, TcaCatalogSatelliteError, TcaCatalogScreeningOptions,
    TcaCatalogStageCounts, TcaConjunction, TcaError, TcaFinderOptions, TcaObject, TcaPcOptions,
    TcaPropagatedCovarianceOptions, TcaPropagatedCovariancePcOptions, TcaSatelliteWithCovariance,
    TcaScreeningConjunctionHit, TcaScreeningHit, TcaWindow, DEFAULT_CATALOG_GRID_MEMORY_BYTES,
};
use sidereon_core::astro::tle::TleError;

use crate::astro_error::event_finder_cause;
use crate::error::{
    index_arg, range_error, reject_unknown_keys, to_plain_js, type_error, typed_error, u32_arg,
};
use crate::force_model_input::{
    force_model_kind, integrator_kind, parse_force_model_js, reject_integrator_options_property,
    stated_mu, IntegratorOptionsInput,
};
use crate::marshal::{carry_split_jd, covariance6_from_flat};
use crate::satellites::satellite_of;
use crate::sgp4_error::{sgp4_cause, tle_cause};

#[wasm_bindgen(typescript_custom_section)]
const TS_TCA: &str = r#"
export interface TcaFinderOptions {
  coarseStepSeconds?: number | null;
  timeToleranceSeconds?: number | null;
}
export type TcaPcMethod = "foster_equal_area" | "foster_numerical" | "alfano_2005";
/**
 * Collision-probability options for close-approach evaluation.
 *
 * `primaryCovarianceKm2` and `secondaryCovarianceKm2` must be expressed in
 * **GCRS** (km^2), matching the frame to which collision-probability evaluation
 * rotates the TEME relative state. Rotate TEME position covariances with
 * `temeToGcrsPositionCovariance` (or `temeToGcrsMatrix`) before passing them here.
 */
export interface TcaPcOptions {
  hardBodyRadiusKm: number;
  method?: TcaPcMethod | null;
  /** Primary-object **GCRS** position covariance, flat row-major 3x3, km^2. */
  primaryCovarianceKm2?: number[] | Float64Array | null;
  /** Secondary-object **GCRS** position covariance, flat row-major 3x3, km^2. */
  secondaryCovarianceKm2?: number[] | Float64Array | null;
}
export interface TcaTle { line1: string; line2: string; }
/** A satellite of a search for close approaches. The calls copy a handle. */
export type TcaSatelliteInput = Sgp4SatelliteInput | TcaTle;
/** A secondary with its own covariance. */
export interface TcaSatelliteWithCovariance {
  satellite: TcaSatelliteInput;
  /** 6x6 covariance of the TEME state at the epoch of the elements, row-major, km and km/s. */
  covariance0: number[] | Float64Array;
}
/**
 * The probability of collision with covariances that are propagated to each closest
 * approach. The covariances are those of the TEME states at the epochs of the elements,
 * 6x6, row-major, km and km/s. The defaults are gravity with J2, the method and the
 * tolerances of `propagateCovariance`, and no process noise.
 */
export interface TcaPropagatedCovarianceScreeningOptions {
  hardBodyRadiusKm: number;
  method?: TcaPcMethod | null;
  primaryCovariance0: number[] | Float64Array;
  forceModel?: NumericalForceModel | null;
  muKm3S2?: number | null;
  integrator?: "dp54" | "rk4" | null;
  integratorOptions?: IntegratorOptions | null;
  /** All three components together; without the object there is no process noise. */
  processNoise?: { qRadialKm2S3: number; qTransverseKm2S3: number; qNormalKm2S3: number } | null;
}
export interface TcaPropagatedCovariancePcOptions extends TcaPropagatedCovarianceScreeningOptions {
  secondaryCovariance0: number[] | Float64Array;
}
/** An object of a catalog at one epoch. All states and covariances are in one inertial frame. */
export interface CatalogStateVector {
  id?: string | null;
  positionKm: Vec3;
  velocityKmS: Vec3;
  /** Covariance of the position, flat row-major 3x3, km^2. */
  covarianceKm2: number[] | Float64Array;
  hardBodyRadiusKm: number;
}
export interface CatalogScreeningOptions {
  /** Largest distance of a pair, 50 km by default. */
  missThresholdKm?: number | null;
  /** Smallest probability of collision of a listed pair, 0 by default. */
  pcThreshold?: number | null;
  method?: TcaPcMethod | null;
}
export interface CatalogScreeningPair { firstIndex: number; secondIndex: number; missKm: number; }
export interface CatalogScreeningResult extends CatalogScreeningPair {
  firstId: string | null;
  secondId: string | null;
  /** Null where the probability could not be computed, which `error` explains. */
  collision: {
    pc: number;
    missKm: number;
    relativeSpeedKmS: number;
    sigmaXKm: number;
    sigmaZKm: number;
  } | null;
  error: { message: string; cause: ConjunctionErrorCause } | null;
}
export interface TcaCandidate {
  tcaJdWhole: number;
  tcaJdFraction: number;
  tcaJd: number;
  tcaSecondsSinceWindowStart: number;
  missDistanceKm: number;
  relativePositionKm: number[];
  relativeVelocityKmS: number[];
}
export interface TcaConjunction {
  candidate: TcaCandidate;
  pc: number;
  missKm: number;
  relativeSpeedKmS: number;
  sigmaXKm: number;
  sigmaZKm: number;
}
export interface TcaScreeningHit { secondaryIndex: number; candidate: TcaCandidate; }
export interface TcaScreeningConjunctionHit {
  secondaryIndex: number;
  conjunction: TcaConjunction;
}
export type TcaCatalogEntryInput =
  | NamedTle
  | Tle
  | Sgp4Satellite
  | { name: string; line1: string; line2: string; opsMode?: OpsMode | null }
  | { name: string; elements: ElementSet; opsMode?: OpsMode | null }
  | { name: string; tle: Tle; opsMode?: OpsMode | null }
  | { name: string; satellite: Sgp4Satellite; opsMode?: OpsMode | null };
export type TcaWindowInput =
  | { startUnixUs: bigint; endUnixUs: bigint }
  | { startJd: [number, number] | Float64Array; endJd: [number, number] | Float64Array }
  | { startJd: [number, number] | Float64Array; durationSeconds: number };
export interface TcaCatalogScreeningOptions {
  finder?: TcaFinderOptions | null;
  maxGridMemoryBytes?: number | null;
}
export interface TcaCatalogHit {
  primaryIndex: number;
  primaryName: string;
  secondaryIndex: number;
  secondaryName: string;
  candidate: TcaCandidate;
}
export interface TcaCatalogSatelliteError {
  index: number;
  name: string;
  message: string;
  /** Why the lines cannot be read, or the error of SGP4. */
  cause: TleErrorCause | Sgp4ErrorCause;
}
/** The counts are over the satellites that could be read. */
export interface TcaCatalogStageCounts {
  pairsTotal: number;
  discardedRadial: number;
  discardedOrbitGeometry: number;
  discardedTimeWindow: number;
  discardedGrid: number;
  searchedPairs: number;
  unboundedSatellites: number;
  timeTiles: number;
}
export interface TcaCatalogScreeningReport {
  hits: TcaCatalogHit[];
  errors: TcaCatalogSatelliteError[];
  stats: TcaCatalogStageCounts;
}
export type ConjunctionErrorCause =
  | { kind: "nonFinite"; field: string }
  | { kind: "notPositive"; field: string }
  | { kind: "undefinedFrame" };
/**
 * The detail of a TcaError. secondaryIndex is the entry of the secondary that failed
 * in a call of screenTcaCandidates or screenTcaConjunctions.
 */
export type TcaErrorDetail =
  | { kind: "invalidInput"; field: string; reason: string }
  | { kind: "init"; object: "primary" | "secondary"; cause: Sgp4ErrorCause; secondaryIndex?: number }
  | { kind: "propagate"; object: "primary" | "secondary"; cause: Sgp4ErrorCause; secondaryIndex?: number }
  | { kind: "covariancePropagation"; object: "primary" | "secondary"; reason: string; secondaryIndex?: number }
  | { kind: "eventFinder"; message: string; cause: EventFinderCause }
  | { kind: "conjunction"; message: string; cause: ConjunctionErrorCause; secondaryIndex?: number };
"#;

fn tca_object_label(object: TcaObject) -> &'static str {
    match object {
        TcaObject::Primary => "primary",
        TcaObject::Secondary => "secondary",
    }
}

fn conjunction_cause(error: ConjunctionError) -> serde_json::Value {
    match error {
        ConjunctionError::NonFinite { field } => serde_json::json!({
            "kind": "nonFinite",
            "field": field,
        }),
        ConjunctionError::NotPositive { field } => serde_json::json!({
            "kind": "notPositive",
            "field": field,
        }),
        ConjunctionError::UndefinedFrame => serde_json::json!({
            "kind": "undefinedFrame",
        }),
    }
}

fn tca_error_detail(error: &TcaError) -> serde_json::Value {
    match error {
        TcaError::InvalidInput { field, reason } => serde_json::json!({
            "kind": "invalidInput",
            "field": field,
            "reason": reason,
        }),
        TcaError::Init { object, source } => serde_json::json!({
            "kind": "init",
            "object": tca_object_label(*object),
            "cause": sgp4_cause(source),
        }),
        TcaError::Propagate { object, source } => serde_json::json!({
            "kind": "propagate",
            "object": tca_object_label(*object),
            "cause": sgp4_cause(source),
        }),
        TcaError::CovariancePropagation { object, reason } => serde_json::json!({
            "kind": "covariancePropagation",
            "object": tca_object_label(*object),
            "reason": reason,
        }),
        TcaError::EventFinder(err) => serde_json::json!({
            "kind": "eventFinder",
            "message": err.to_string(),
            "cause": event_finder_cause(*err),
        }),
        TcaError::Conjunction(err) => serde_json::json!({
            "kind": "conjunction",
            "message": err.to_string(),
            "cause": conjunction_cause(*err),
        }),
    }
}

fn tca_error(error: TcaError) -> JsValue {
    let message = error.to_string();
    let detail = tca_error_detail(&error);
    typed_error("TcaError", &message, detail)
}

/// Whether one secondary of a screening is the cause of an error, not an option or
/// the primary.
fn is_secondary_error(error: &TcaError) -> bool {
    matches!(
        error,
        TcaError::Init {
            object: TcaObject::Secondary,
            ..
        } | TcaError::Propagate {
            object: TcaObject::Secondary,
            ..
        } | TcaError::CovariancePropagation {
            object: TcaObject::Secondary,
            ..
        } | TcaError::Conjunction(ConjunctionError::UndefinedFrame)
    )
}

/// A satellite of a search, from a handle or from the lines of a `TcaTle`.
enum Stated {
    Satellite(Box<Satellite>),
    /// The lines could not be read, which the search answers with.
    Refused(sidereon_core::astro::sgp4::Error),
}

impl Stated {
    fn read(value: &JsValue, label: &str) -> Result<Self, JsValue> {
        let is_handle = value.is_object()
            && !js_sys::Reflect::get(value, &JsValue::from_str("__wbg_ptr"))?.is_undefined();
        if is_handle {
            return satellite_of(value, label)
                .map(|satellite| Self::Satellite(Box::new(satellite)));
        }
        if !value.is_object() {
            return Err(type_error(&format!(
                "{label} must be a Tle, an Sgp4Satellite or an object with line1 and line2"
            )));
        }
        let lines: TleInput = crate::decode::from_value(value.clone())
            .map_err(|e| type_error(&format!("invalid {label}: {e}")))?;
        Ok(match Satellite::from_tle(&lines.line1, &lines.line2) {
            Ok(satellite) => Self::Satellite(Box::new(satellite)),
            Err(error) => Self::Refused(error),
        })
    }
}

/// One of the two satellites of a search.
fn one_satellite(value: &JsValue, object: TcaObject) -> Result<Satellite, JsValue> {
    match Stated::read(value, tca_object_label(object))? {
        Stated::Satellite(satellite) => Ok(*satellite),
        Stated::Refused(source) => Err(tca_error(TcaError::Init { object, source })),
    }
}

/// The secondaries of a screening up to the first one whose lines cannot be read.
struct Secondaries {
    satellites: Vec<Satellite>,
    refused: Option<sidereon_core::astro::sgp4::Error>,
}

impl Secondaries {
    fn read(values: impl Iterator<Item = JsValue>) -> Result<Self, JsValue> {
        let mut out = Self {
            satellites: Vec::new(),
            refused: None,
        };
        for (index, value) in values.enumerate() {
            match Stated::read(&value, &format!("secondaries[{index}]"))? {
                Stated::Satellite(satellite) if out.refused.is_none() => {
                    out.satellites.push(*satellite);
                }
                Stated::Refused(error) if out.refused.is_none() => out.refused = Some(error),
                _ => {}
            }
        }
        Ok(out)
    }

    /// Screen the secondaries. The error of the first one that fails names its index.
    fn screen<T, H>(
        self,
        secondaries: &[T],
        screen: impl Fn(&[T]) -> Result<Vec<H>, TcaError>,
    ) -> Result<Vec<H>, JsValue> {
        let hits = screen_secondaries(secondaries, screen)?;
        match self.refused {
            Some(source) => Err(secondary_error(
                secondaries.len(),
                &TcaError::Init {
                    object: TcaObject::Secondary,
                    source,
                },
            )),
            None => Ok(hits),
        }
    }
}

fn secondary_error(index: usize, error: &TcaError) -> JsValue {
    let mut detail = tca_error_detail(error);
    detail["secondaryIndex"] = index.into();
    typed_error("TcaError", &format!("secondary {index}: {error}"), detail)
}

/// Screen the secondaries. The error of one of them names its index in the list.
///
/// The core screens a list and does not say which entry failed, so the failing
/// list is halved down to the first one that fails.
fn screen_secondaries<T, H>(
    secondaries: &[T],
    screen: impl Fn(&[T]) -> Result<Vec<H>, TcaError>,
) -> Result<Vec<H>, JsValue> {
    let mut error = match screen(secondaries) {
        Ok(hits) => return Ok(hits),
        Err(error) => error,
    };
    if secondaries.is_empty() || !is_secondary_error(&error) {
        return Err(tca_error(error));
    }
    let mut failing = secondaries;
    let mut index = 0;
    while failing.len() > 1 {
        let (first, second) = failing.split_at(failing.len() / 2);
        match screen(first) {
            Err(cause) => (failing, error) = (first, cause),
            Ok(_) => {
                index += first.len();
                failing = second;
            }
        }
    }
    let error = screen(failing).err().unwrap_or(error);
    Err(secondary_error(index, &error))
}

// --- options ----------------------------------------------------------------

/// Finder sampling controls, mirroring `TcaFinderOptions` (defaults: both zero,
/// selecting Skyfield 1.54 TEME range minima).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct FinderOptionsInput {
    coarse_step_seconds: f64,
    time_tolerance_seconds: f64,
}

impl Default for FinderOptionsInput {
    fn default() -> Self {
        let d = TcaFinderOptions::default();
        Self {
            coarse_step_seconds: d.coarse_step_seconds,
            time_tolerance_seconds: d.time_tolerance_seconds,
        }
    }
}

impl FinderOptionsInput {
    fn to_core(&self) -> TcaFinderOptions {
        TcaFinderOptions::default()
            .with_coarse_step_seconds(self.coarse_step_seconds)
            .with_time_tolerance_seconds(self.time_tolerance_seconds)
    }
}

fn parse_finder_options(value: JsValue) -> Result<TcaFinderOptions, JsValue> {
    if value.is_undefined() || value.is_null() {
        Ok(TcaFinderOptions::default())
    } else {
        let input: FinderOptionsInput = crate::decode::from_value(value)
            .map_err(|e| type_error(&format!("invalid TCA finder options: {e}")))?;
        Ok(input.to_core())
    }
}

fn parse_pc_method(label: Option<&str>) -> Result<PcMethod, JsValue> {
    match label {
        None => Ok(PcMethod::default()),
        Some("foster_equal_area") => Ok(PcMethod::FosterEqualArea),
        Some("foster_numerical") => Ok(PcMethod::FosterNumerical),
        Some("alfano_2005") => Ok(PcMethod::Alfano2005),
        Some(other) => Err(type_error(&format!(
            "unknown Pc method {other:?}; expected \"foster_equal_area\", \"foster_numerical\", or \"alfano_2005\""
        ))),
    }
}

/// Collision-probability options, mirroring `TcaPcOptions`. Per-object position
/// covariances are optional flat row-major length-9 (3-by-3, km^2) arrays; when
/// omitted the core's fallback TCA position covariance is used.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PcOptionsInput {
    hard_body_radius_km: f64,
    method: Option<String>,
    primary_covariance_km2: Option<Vec<f64>>,
    secondary_covariance_km2: Option<Vec<f64>>,
}

fn mat3_from_flat(name: &str, values: &[f64]) -> Result<[[f64; 3]; 3], JsValue> {
    if values.len() != 9 {
        return Err(type_error(&format!(
            "{name} must have length 9 (flat row-major 3-by-3), got {}",
            values.len()
        )));
    }
    Ok([
        [values[0], values[1], values[2]],
        [values[3], values[4], values[5]],
        [values[6], values[7], values[8]],
    ])
}

fn parse_pc_options(value: JsValue) -> Result<TcaPcOptions, JsValue> {
    let input: PcOptionsInput = crate::decode::from_value(value)
        .map_err(|e| type_error(&format!("invalid TCA Pc options: {e}")))?;
    let method = parse_pc_method(input.method.as_deref())?;
    let covariance = |name, values: Option<Vec<f64>>| {
        values
            .map(|values| mat3_from_flat(name, &values))
            .transpose()
    };
    Ok(TcaPcOptions::from_optional_covariances(
        input.hard_body_radius_km,
        method,
        covariance("primaryCovarianceKm2", input.primary_covariance_km2)?,
        covariance("secondaryCovarianceKm2", input.secondary_covariance_km2)?,
    ))
}

/// The options of a probability with propagated covariances.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PropagatedPcInput {
    hard_body_radius_km: f64,
    method: Option<String>,
    primary_covariance0: Vec<f64>,
    secondary_covariance0: Option<Vec<f64>>,
    #[serde(rename = "forceModel")]
    _force_model: Option<crate::decode::ReadElsewhere>,
    mu_km3_s2: Option<f64>,
    integrator: Option<String>,
    integrator_options: Option<IntegratorOptionsInput>,
    process_noise: Option<crate::covariance::ProcessNoiseInput>,
}

impl PropagatedPcInput {
    fn read(value: JsValue) -> Result<(Self, TcaPropagatedCovarianceOptions), JsValue> {
        let force_model = if value.is_object() {
            reject_integrator_options_property(&value)?;
            parse_force_model_js(&js_sys::Reflect::get(
                &value,
                &JsValue::from_str("forceModel"),
            )?)?
        } else {
            None
        };
        let mut input: Self = crate::decode::from_value(value)
            .map_err(|e| type_error(&format!("invalid TCA Pc options: {e}")))?;
        let method = parse_pc_method(input.method.as_deref())?;
        let defaults = TcaPropagatedCovarianceOptions::new(input.hard_body_radius_km, method);
        let mu = stated_mu(input.mu_km3_s2)?;
        let force_model = match (&force_model, mu) {
            (None, None) => defaults.force_model,
            (None, Some(_)) => force_model_kind(
                Some(&crate::force_model_input::ForceModelInput::Label(
                    "two_body_j2".to_owned(),
                )),
                mu,
            )?,
            (stated, mu) => force_model_kind(stated.as_ref(), mu)?,
        };
        let integrator = input.integrator.as_deref();
        let integrator_options = input
            .integrator_options
            .take()
            .unwrap_or_default()
            .to_core(integrator)?
            .with_dense_output(false);
        let options = defaults
            .with_covariance_propagator(
                force_model,
                integrator_kind(integrator)?,
                integrator_options,
            )
            .with_process_noise(crate::covariance::process_noise(
                input.process_noise.take(),
            )?);
        Ok((input, options))
    }

    fn primary_covariance(&self) -> Result<Covariance6, JsValue> {
        covariance6_from_flat("primaryCovariance0", &self.primary_covariance0)
    }

    /// The options for two satellites.
    fn of_pair(value: JsValue) -> Result<TcaPropagatedCovariancePcOptions, JsValue> {
        let (input, options) = Self::read(value)?;
        let secondary = input
            .secondary_covariance0
            .as_ref()
            .ok_or_else(|| type_error("secondaryCovariance0 is required"))?;
        Ok(TcaPropagatedCovariancePcOptions::new(
            options.hard_body_radius_km,
            options.method,
            input.primary_covariance()?,
            covariance6_from_flat("secondaryCovariance0", secondary)?,
        )
        .with_covariance_propagator(
            options.force_model,
            options.integrator,
            options.integrator_options,
        )
        .with_process_noise(options.process_noise))
    }

    /// The options of a screening and the covariance of the primary.
    fn of_screening(
        value: JsValue,
    ) -> Result<(TcaPropagatedCovarianceOptions, Covariance6), JsValue> {
        let (input, options) = Self::read(value)?;
        if input.secondary_covariance0.is_some() {
            return Err(type_error(
                "secondaryCovariance0 is not read here: state covariance0 beside each satellite \
                 of secondaries",
            ));
        }
        Ok((options, input.primary_covariance()?))
    }
}

/// A borrowed TLE line pair.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TleInput {
    line1: String,
    line2: String,
}

// --- result objects ---------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CandidateObject {
    tca_jd_whole: f64,
    tca_jd_fraction: f64,
    tca_jd: f64,
    tca_seconds_since_window_start: f64,
    miss_distance_km: f64,
    relative_position_km: Vec<f64>,
    relative_velocity_km_s: Vec<f64>,
}

impl From<&TcaCandidate> for CandidateObject {
    fn from(c: &TcaCandidate) -> Self {
        Self {
            tca_jd_whole: c.tca_time.0,
            tca_jd_fraction: c.tca_time.1,
            tca_jd: c.tca_time.0 + c.tca_time.1,
            tca_seconds_since_window_start: c.tca_seconds_since_window_start,
            miss_distance_km: c.miss_distance_km,
            relative_position_km: c.relative_position_km.to_vec(),
            relative_velocity_km_s: c.relative_velocity_km_s.to_vec(),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ConjunctionObject {
    candidate: CandidateObject,
    pc: f64,
    miss_km: f64,
    relative_speed_km_s: f64,
    sigma_x_km: f64,
    sigma_z_km: f64,
}

impl From<&TcaConjunction> for ConjunctionObject {
    fn from(c: &TcaConjunction) -> Self {
        Self {
            candidate: CandidateObject::from(&c.candidate),
            pc: c.collision_probability.pc,
            miss_km: c.collision_probability.miss_km,
            relative_speed_km_s: c.collision_probability.relative_speed_km_s,
            sigma_x_km: c.collision_probability.sigma_x_km,
            sigma_z_km: c.collision_probability.sigma_z_km,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ScreeningHitObject {
    secondary_index: usize,
    candidate: CandidateObject,
}

impl From<&TcaScreeningHit> for ScreeningHitObject {
    fn from(h: &TcaScreeningHit) -> Self {
        Self {
            secondary_index: h.secondary_index,
            candidate: CandidateObject::from(&h.candidate),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ScreeningConjunctionObject {
    secondary_index: usize,
    conjunction: ConjunctionObject,
}

impl From<&TcaScreeningConjunctionHit> for ScreeningConjunctionObject {
    fn from(h: &TcaScreeningConjunctionHit) -> Self {
        Self {
            secondary_index: h.secondary_index,
            conjunction: ConjunctionObject::from(&h.conjunction),
        }
    }
}

fn to_js<T: Serialize>(value: &T) -> Result<JsValue, JsValue> {
    serde_wasm_bindgen::to_value(value).map_err(|e| type_error(&e.to_string()))
}

// --- entry points -----------------------------------------------------------

/// The window between two Unix times in microseconds.
fn window(start: js_sys::BigInt, end: js_sys::BigInt) -> Result<TcaWindow, JsValue> {
    let date =
        |value, name| crate::error::i64_arg(value, name).map(JulianDate::from_unix_microseconds);
    Ok(TcaWindow::new(
        date(start, "windowStartUnixMicros")?,
        date(end, "windowEndUnixMicros")?,
    ))
}

/// Find local TCA candidates between two satellites over a UTC window.
///
/// `primary` and `secondary` are a `Tle`, an `Sgp4Satellite` or an object with `line1` and
/// `line2`; `windowStartUnixMicros` / `windowEndUnixMicros` are the window bounds as
/// unix-microsecond UTC stamps (`bigint`); `options` is an optional `TcaFinderOptions`
/// object. Returns an array of `TcaCandidate` objects.
#[wasm_bindgen(
    js_name = findTcaCandidates,
    unchecked_return_type = "TcaCandidate[]"
)]
pub fn find_tca_candidates(
    #[wasm_bindgen(unchecked_param_type = "TcaSatelliteInput")] primary: &JsValue,
    #[wasm_bindgen(unchecked_param_type = "TcaSatelliteInput")] secondary: &JsValue,
    window_start_unix_micros: js_sys::BigInt,
    window_end_unix_micros: js_sys::BigInt,
    #[wasm_bindgen(unchecked_param_type = "TcaFinderOptions | undefined | null")] options: JsValue,
) -> Result<JsValue, JsValue> {
    let window = window(window_start_unix_micros, window_end_unix_micros)?;
    let options = parse_finder_options(options)?;
    let candidates = core_find_tca_candidates(
        &one_satellite(primary, TcaObject::Primary)?,
        &one_satellite(secondary, TcaObject::Secondary)?,
        window.start,
        window.end,
        options,
    )
    .map_err(tca_error)?;
    let objects: Vec<CandidateObject> = candidates.iter().map(CandidateObject::from).collect();
    to_js(&objects)
}

/// Find local TCA candidates between two satellites and evaluate collision
/// probability in **GCRS** at each.
///
/// Like `findTcaCandidates`, plus `pcOptions` (a `TcaPcOptions` object with the
/// hard-body radius, Pc method, and optional per-object **GCRS** position
/// covariances in km^2). Caller-supplied covariances must be in **GCRS**, not
/// TEME; rotate TEME position covariances with
/// [`temeToGcrsPositionCovariance`] before passing them here. Returns an array
/// of `TcaConjunction` objects.
#[wasm_bindgen(
    js_name = findTcaConjunctions,
    unchecked_return_type = "TcaConjunction[]"
)]
pub fn find_tca_conjunctions(
    #[wasm_bindgen(unchecked_param_type = "TcaSatelliteInput")] primary: &JsValue,
    #[wasm_bindgen(unchecked_param_type = "TcaSatelliteInput")] secondary: &JsValue,
    window_start_unix_micros: js_sys::BigInt,
    window_end_unix_micros: js_sys::BigInt,
    #[wasm_bindgen(unchecked_param_type = "TcaPcOptions")] pc_options: JsValue,
    #[wasm_bindgen(unchecked_param_type = "TcaFinderOptions | undefined | null")] options: JsValue,
) -> Result<JsValue, JsValue> {
    let window = window(window_start_unix_micros, window_end_unix_micros)?;
    let options = parse_finder_options(options)?;
    let pc_options = parse_pc_options(pc_options)?;
    conjunctions_to_js(core_find_tca_conjunctions(
        &one_satellite(primary, TcaObject::Primary)?,
        &one_satellite(secondary, TcaObject::Secondary)?,
        window.start,
        window.end,
        options,
        pc_options,
    ))
}

/// Find local TCA candidates between two satellites and evaluate the collision probability
/// at each, with the covariance of each state propagated from the epoch of its elements.
///
/// Arguments and result are those of `findTcaConjunctions`; `pcOptions` has the 6x6
/// covariances of both states and the settings of their propagation.
#[wasm_bindgen(
    js_name = findTcaConjunctionsWithPropagatedCovariance,
    unchecked_return_type = "TcaConjunction[]"
)]
pub fn find_tca_conjunctions_with_propagated_covariance(
    #[wasm_bindgen(unchecked_param_type = "TcaSatelliteInput")] primary: &JsValue,
    #[wasm_bindgen(unchecked_param_type = "TcaSatelliteInput")] secondary: &JsValue,
    window_start_unix_micros: js_sys::BigInt,
    window_end_unix_micros: js_sys::BigInt,
    #[wasm_bindgen(unchecked_param_type = "TcaPropagatedCovariancePcOptions")] pc_options: JsValue,
    #[wasm_bindgen(unchecked_param_type = "TcaFinderOptions | undefined | null")] options: JsValue,
) -> Result<JsValue, JsValue> {
    let window = window(window_start_unix_micros, window_end_unix_micros)?;
    let options = parse_finder_options(options)?;
    let pc_options = PropagatedPcInput::of_pair(pc_options)?;
    conjunctions_to_js(core_find_conjunctions_propagated(
        &one_satellite(primary, TcaObject::Primary)?,
        &one_satellite(secondary, TcaObject::Secondary)?,
        window.start,
        window.end,
        options,
        pc_options,
    ))
}

fn conjunctions_to_js(found: Result<Vec<TcaConjunction>, TcaError>) -> Result<JsValue, JsValue> {
    let found = found.map_err(tca_error)?;
    let objects: Vec<ConjunctionObject> = found.iter().map(ConjunctionObject::from).collect();
    to_js(&objects)
}

/// Screen a primary satellite against a list of secondaries for threshold TCAs.
///
/// `primary` and each of `secondaries` are a `Tle`, an `Sgp4Satellite` or an object with
/// `line1` and `line2`; `missDistanceThresholdKm` is the miss-distance cutoff.
/// Returns one `TcaScreeningHit` (`{ secondaryIndex, candidate }`) per local TCA
/// at or below the threshold, in catalog then time order. Throws a `TcaError` for
/// the first secondary that fails, with its `secondaryIndex` in `detail`;
/// `screenTcaCatalog`, which screens all pairs of its catalog, keeps the hits of the
/// others for a satellite that SGP4 refuses.
#[wasm_bindgen(
    js_name = screenTcaCandidates,
    unchecked_return_type = "TcaScreeningHit[]"
)]
pub fn screen_tca_candidates(
    #[wasm_bindgen(unchecked_param_type = "TcaSatelliteInput")] primary: &JsValue,
    #[wasm_bindgen(unchecked_param_type = "readonly TcaSatelliteInput[]")] secondaries: Vec<
        JsValue,
    >,
    window_start_unix_micros: js_sys::BigInt,
    window_end_unix_micros: js_sys::BigInt,
    miss_distance_threshold_km: f64,
    #[wasm_bindgen(unchecked_param_type = "TcaFinderOptions | undefined | null")] options: JsValue,
) -> Result<JsValue, JsValue> {
    let window = window(window_start_unix_micros, window_end_unix_micros)?;
    let options = parse_finder_options(options)?;
    let mut secondaries = Secondaries::read(secondaries.into_iter())?;
    let primary = one_satellite(primary, TcaObject::Primary)?;
    let satellites = std::mem::take(&mut secondaries.satellites);
    let hits = secondaries.screen(&satellites, |satellites| {
        screen_tca_candidates_serial(
            &primary,
            satellites,
            window.start,
            window.end,
            miss_distance_threshold_km,
            options,
        )
    })?;
    let objects: Vec<ScreeningHitObject> = hits.iter().map(ScreeningHitObject::from).collect();
    to_js(&objects)
}

/// Screen a primary against a list of secondaries and evaluate collision
/// probability in **GCRS** at each threshold TCA.
///
/// Like `screenTcaCandidates`, plus `pcOptions`. Caller-supplied covariances in
/// `pcOptions` (`primaryCovarianceKm2`, `secondaryCovarianceKm2`) must be in
/// **GCRS** (km^2), not TEME; rotate TEME position covariances with
/// [`temeToGcrsPositionCovariance`] before passing them here. Returns an array
/// of `TcaScreeningConjunctionHit` (`{ secondaryIndex, conjunction }`). Throws as
/// `screenTcaCandidates`.
#[wasm_bindgen(
    js_name = screenTcaConjunctions,
    unchecked_return_type = "TcaScreeningConjunctionHit[]"
)]
pub fn screen_tca_conjunctions(
    #[wasm_bindgen(unchecked_param_type = "TcaSatelliteInput")] primary: &JsValue,
    #[wasm_bindgen(unchecked_param_type = "readonly TcaSatelliteInput[]")] secondaries: Vec<
        JsValue,
    >,
    window_start_unix_micros: js_sys::BigInt,
    window_end_unix_micros: js_sys::BigInt,
    miss_distance_threshold_km: f64,
    #[wasm_bindgen(unchecked_param_type = "TcaPcOptions")] pc_options: JsValue,
    #[wasm_bindgen(unchecked_param_type = "TcaFinderOptions | undefined | null")] options: JsValue,
) -> Result<JsValue, JsValue> {
    let window = window(window_start_unix_micros, window_end_unix_micros)?;
    let options = parse_finder_options(options)?;
    let pc_options = parse_pc_options(pc_options)?;
    let mut secondaries = Secondaries::read(secondaries.into_iter())?;
    let primary = one_satellite(primary, TcaObject::Primary)?;
    let satellites = std::mem::take(&mut secondaries.satellites);
    let hits = secondaries.screen(&satellites, |satellites| {
        screen_tca_conjunctions_serial(
            &primary,
            satellites,
            window.start,
            window.end,
            miss_distance_threshold_km,
            options,
            pc_options,
        )
    })?;
    screening_conjunctions_to_js(&hits)
}

fn screening_conjunctions_to_js(hits: &[TcaScreeningConjunctionHit]) -> Result<JsValue, JsValue> {
    let objects: Vec<ScreeningConjunctionObject> =
        hits.iter().map(ScreeningConjunctionObject::from).collect();
    to_js(&objects)
}

/// Screen a primary against a list of secondaries and evaluate the collision probability at
/// each threshold TCA, with the covariance of each state propagated from the epoch of its
/// elements.
///
/// Each of `secondaries` is `{ satellite, covariance0 }`; `pcOptions` has the covariance of
/// the primary and the settings of the propagation. The rest is as for
/// `screenTcaConjunctions`.
#[wasm_bindgen(
    js_name = screenTcaConjunctionsWithPropagatedCovariance,
    unchecked_return_type = "TcaScreeningConjunctionHit[]"
)]
pub fn screen_tca_conjunctions_with_propagated_covariance(
    #[wasm_bindgen(unchecked_param_type = "TcaSatelliteInput")] primary: &JsValue,
    #[wasm_bindgen(unchecked_param_type = "readonly TcaSatelliteWithCovariance[]")]
    secondaries: Vec<JsValue>,
    window_start_unix_micros: js_sys::BigInt,
    window_end_unix_micros: js_sys::BigInt,
    miss_distance_threshold_km: f64,
    #[wasm_bindgen(unchecked_param_type = "TcaPropagatedCovarianceScreeningOptions")]
    pc_options: JsValue,
    #[wasm_bindgen(unchecked_param_type = "TcaFinderOptions | undefined | null")] options: JsValue,
) -> Result<JsValue, JsValue> {
    let window = window(window_start_unix_micros, window_end_unix_micros)?;
    let options = parse_finder_options(options)?;
    let (pc_options, primary_covariance) = PropagatedPcInput::of_screening(pc_options)?;
    let mut covariances = Vec::with_capacity(secondaries.len());
    let mut handles = Vec::with_capacity(secondaries.len());
    for (index, secondary) in secondaries.iter().enumerate() {
        let label = format!("secondaries[{index}]");
        if !secondary.is_object() {
            return Err(type_error(&format!(
                "{label} must be an object with satellite and covariance0"
            )));
        }
        reject_unknown_keys(secondary, &label, &["satellite", "covariance0"])?;
        let member = |name: &str| js_sys::Reflect::get(secondary, &JsValue::from_str(name));
        let covariance: Vec<f64> = crate::decode::from_value(member("covariance0")?)
            .map_err(|e| type_error(&format!("invalid {label}.covariance0: {e}")))?;
        covariances.push(covariance6_from_flat(
            &format!("{label}.covariance0"),
            &covariance,
        )?);
        handles.push(member("satellite")?);
    }
    let mut secondaries = Secondaries::read(handles.into_iter())?;
    let primary = one_satellite(primary, TcaObject::Primary)?;
    let satellites = std::mem::take(&mut secondaries.satellites);
    let with_covariance: Vec<_> = satellites
        .iter()
        .zip(covariances)
        .map(|(satellite, covariance)| TcaSatelliteWithCovariance::new(satellite, covariance))
        .collect();
    let hits = secondaries.screen(&with_covariance, |secondaries| {
        screen_tca_conjunctions_with_propagated_covariance_serial(
            TcaSatelliteWithCovariance::new(&primary, primary_covariance),
            secondaries,
            window,
            miss_distance_threshold_km,
            options,
            pc_options,
        )
    })?;
    screening_conjunctions_to_js(&hits)
}

fn check_miss_threshold(miss_threshold_km: f64) -> Result<(), JsValue> {
    if miss_threshold_km.is_finite() && miss_threshold_km >= 0.0 {
        return Ok(());
    }
    Err(range_error(
        "missThresholdKm must be finite and not negative",
    ))
}

/// The pairs of positions at one epoch that are at most `missThresholdKm` apart, by the
/// index of the first and then of the second. `positionsKm` is flat, three numbers for each
/// object, in one frame.
#[wasm_bindgen(
    js_name = screenCatalogPairs,
    unchecked_return_type = "CatalogScreeningPair[]"
)]
pub fn screen_catalog_pairs(
    positions_km: &[f64],
    miss_threshold_km: f64,
) -> Result<JsValue, JsValue> {
    check_miss_threshold(miss_threshold_km)?;
    let positions = crate::marshal::rows3("positionsKm", positions_km, true)?;
    let pairs: Vec<_> = core_screen_catalog_pairs(&positions, miss_threshold_km)
        .into_iter()
        .map(|(first, second, miss_km)| {
            serde_json::json!({ "firstIndex": first, "secondIndex": second, "missKm": miss_km })
        })
        .collect();
    to_plain_js(&pairs, "CatalogScreeningPair[]")
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CatalogStateVectorInput {
    id: Option<String>,
    #[serde(deserialize_with = "crate::exact::vec3")]
    position_km: [f64; 3],
    #[serde(deserialize_with = "crate::exact::vec3")]
    velocity_km_s: [f64; 3],
    covariance_km2: Vec<f64>,
    hard_body_radius_km: f64,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct CatalogScreeningOptionsInput {
    miss_threshold_km: Option<f64>,
    pc_threshold: Option<f64>,
    method: Option<String>,
}

fn catalog_screening_result(result: &CatalogScreeningResult) -> serde_json::Value {
    let candidate = &result.candidate;
    serde_json::json!({
        "firstIndex": candidate.i,
        "secondIndex": candidate.j,
        "firstId": candidate.id1,
        "secondId": candidate.id2,
        "missKm": candidate.miss_km,
        "collision": result.collision.map(|collision| serde_json::json!({
            "pc": collision.probability.pc,
            "missKm": collision.probability.miss_km,
            "relativeSpeedKmS": collision.probability.relative_speed_km_s,
            "sigmaXKm": collision.probability.sigma_x_km,
            "sigmaZKm": collision.probability.sigma_z_km,
        })),
        "error": result.error.map(|error| serde_json::json!({
            "message": error.to_string(),
            "cause": conjunction_cause(error),
        })),
    })
}

/// The pairs of a catalog at one epoch that are at most `missThresholdKm` apart, with their
/// probability of collision.
///
/// A pair with a probability below `pcThreshold` is left out. One whose probability cannot
/// be computed stays, with its `error`, after the others. The most probable collision is
/// first.
#[wasm_bindgen(
    js_name = screenStateVectorCatalog,
    unchecked_return_type = "CatalogScreeningResult[]"
)]
pub fn screen_state_vector_catalog(
    #[wasm_bindgen(unchecked_param_type = "readonly CatalogStateVector[]")] objects: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "CatalogScreeningOptions | null")]
    options: JsValue,
) -> Result<JsValue, JsValue> {
    let objects: Vec<CatalogStateVectorInput> = crate::decode::from_value(objects)
        .map_err(|e| type_error(&format!("invalid catalog objects: {e}")))?;
    let input: Option<CatalogScreeningOptionsInput> = crate::decode::from_value(options)
        .map_err(|e| type_error(&format!("invalid catalog screening options: {e}")))?;
    let input = input.unwrap_or_default();
    let objects = objects
        .into_iter()
        .enumerate()
        .map(|(index, object)| {
            let name = |field: &str| format!("objects[{index}].{field}");
            for (field, values) in [
                ("positionKm", &object.position_km[..]),
                ("velocityKmS", &object.velocity_km_s[..]),
                ("covarianceKm2", &object.covariance_km2[..]),
            ] {
                if !values.iter().all(|value| value.is_finite()) {
                    return Err(range_error(&format!("{} must be finite", name(field))));
                }
            }
            if !(object.hard_body_radius_km.is_finite() && object.hard_body_radius_km >= 0.0) {
                return Err(range_error(&format!(
                    "{} must be finite and not negative",
                    name("hardBodyRadiusKm")
                )));
            }
            Ok(CatalogStateVector {
                id: object.id,
                position_km: object.position_km,
                velocity_km_s: object.velocity_km_s,
                covariance_km2: mat3_from_flat(&name("covarianceKm2"), &object.covariance_km2)?,
                hard_body_radius_km: object.hard_body_radius_km,
            })
        })
        .collect::<Result<Vec<_>, JsValue>>()?;
    let mut options = CatalogScreeningOptions::default();
    if let Some(miss_threshold_km) = input.miss_threshold_km {
        check_miss_threshold(miss_threshold_km)?;
        options.miss_threshold_km = miss_threshold_km;
    }
    if let Some(pc_threshold) = input.pc_threshold {
        if !(0.0..=1.0).contains(&pc_threshold) {
            return Err(range_error("pcThreshold must be from 0 to 1"));
        }
        options.pc_threshold = pc_threshold;
    }
    options.method = parse_pc_method(input.method.as_deref())?;
    let results: Vec<_> = core_screen_state_vector_catalog(&objects, options)
        .iter()
        .map(catalog_screening_result)
        .collect();
    to_plain_js(&results, "CatalogScreeningResult[]")
}

/// Rotate a 3x3 Cartesian TEME position covariance matrix (km^2, flat row-major
/// length 9) into **GCRS** at split Julian date `(jdWhole, jdFraction)` via
/// `P_gcrs = R * P_teme * R^T`.
///
/// Uses the same TEME-to-GCRS rotation matrix `R` that close-approach collision
/// probability applies to the TEME relative state. Call this before supplying
/// TEME position covariances to `TcaPcOptions`.
#[wasm_bindgen(js_name = temeToGcrsPositionCovariance)]
pub fn teme_to_gcrs_position_covariance(
    covariance_teme_km2: &[f64],
    jd_whole: f64,
    jd_fraction: f64,
) -> Result<Vec<f64>, JsValue> {
    let cov = mat3_from_flat("covarianceTemeKm2", covariance_teme_km2)?;
    let rotated = core_teme_to_gcrs_position_covariance(cov, JulianDate(jd_whole, jd_fraction))
        .map_err(tca_error)?;
    Ok(crate::marshal::mat3_flat(&rotated))
}

const TCA_CANDIDATE_KEYS: &[&str] = &[
    "tcaJdWhole",
    "tcaJdFraction",
    "tcaJd",
    "tcaSecondsSinceWindowStart",
    "missDistanceKm",
    "relativePositionKm",
    "relativeVelocityKmS",
];

const TCA_PC_OPTIONS_KEYS: &[&str] = &[
    "hardBodyRadiusKm",
    "method",
    "primaryCovarianceKm2",
    "secondaryCovarianceKm2",
];

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CandidateInput {
    tca_jd_whole: f64,
    tca_jd_fraction: f64,
    tca_seconds_since_window_start: f64,
    miss_distance_km: f64,
    #[serde(deserialize_with = "crate::exact::vec3")]
    relative_position_km: [f64; 3],
    #[serde(deserialize_with = "crate::exact::vec3")]
    relative_velocity_km_s: [f64; 3],
}

/// Evaluate collision probability in **GCRS** for a refined TEME TCA candidate.
///
/// `pcOptions` (`primaryCovarianceKm2`, `secondaryCovarianceKm2`) must carry
/// **GCRS** position covariances in km^2, matching the frame to which the
/// candidate's TEME relative state is rotated. Rotate TEME position covariances
/// at `(candidate.tcaJdWhole, candidate.tcaJdFraction)` with
/// [`temeToGcrsPositionCovariance`] before calling this function.
#[wasm_bindgen(
    js_name = tcaCollisionProbability,
    unchecked_return_type = "TcaConjunction"
)]
pub fn tca_collision_probability(
    #[wasm_bindgen(unchecked_param_type = "TcaCandidate")] candidate: JsValue,
    #[wasm_bindgen(unchecked_param_type = "TcaPcOptions")] pc_options: JsValue,
) -> Result<JsValue, JsValue> {
    let candidate = parse_candidate(candidate)?;
    reject_unknown_keys(&pc_options, "TcaPcOptions", TCA_PC_OPTIONS_KEYS)?;
    let pc_options = parse_pc_options(pc_options)?;
    let conj = core_tca_collision_probability(candidate, pc_options).map_err(tca_error)?;
    to_plain_js(&ConjunctionObject::from(&conj), "TcaConjunction")
}

fn parse_candidate(candidate: JsValue) -> Result<TcaCandidate, JsValue> {
    reject_unknown_keys(&candidate, "TcaCandidate", TCA_CANDIDATE_KEYS)?;
    let input: CandidateInput = crate::decode::part_from_value(candidate)
        .map_err(|e| type_error(&format!("invalid TcaCandidate: {e}")))?;
    Ok(TcaCandidate {
        tca_time: JulianDate(input.tca_jd_whole, input.tca_jd_fraction),
        tca_seconds_since_window_start: input.tca_seconds_since_window_start,
        miss_distance_km: input.miss_distance_km,
        relative_position_km: input.relative_position_km,
        relative_velocity_km_s: input.relative_velocity_km_s,
    })
}

/// The collision probability of one TCA candidate of two satellites, with the covariance of
/// each state propagated from the epoch of its elements. `pcOptions` is that of
/// `findTcaConjunctionsWithPropagatedCovariance`.
#[wasm_bindgen(
    js_name = tcaCollisionProbabilityWithPropagatedCovariance,
    unchecked_return_type = "TcaConjunction"
)]
pub fn tca_collision_probability_with_propagated_covariance(
    #[wasm_bindgen(unchecked_param_type = "TcaSatelliteInput")] primary: &JsValue,
    #[wasm_bindgen(unchecked_param_type = "TcaSatelliteInput")] secondary: &JsValue,
    #[wasm_bindgen(unchecked_param_type = "TcaCandidate")] candidate: JsValue,
    #[wasm_bindgen(unchecked_param_type = "TcaPropagatedCovariancePcOptions")] pc_options: JsValue,
) -> Result<JsValue, JsValue> {
    let candidate = parse_candidate(candidate)?;
    let pc_options = PropagatedPcInput::of_pair(pc_options)?;
    let conjunction = core_tca_probability_propagated(
        &one_satellite(primary, TcaObject::Primary)?,
        &one_satellite(secondary, TcaObject::Secondary)?,
        candidate,
        pc_options,
    )
    .map_err(tca_error)?;
    to_plain_js(&ConjunctionObject::from(&conjunction), "TcaConjunction")
}

/// Default memory budget in bytes for the shared per-satellite grid in
/// [`screenTcaCatalog`] (64 MiB).
#[wasm_bindgen(js_name = defaultCatalogGridMemoryBytes)]
pub fn default_catalog_grid_memory_bytes() -> usize {
    DEFAULT_CATALOG_GRID_MEMORY_BYTES
}

const ELEMENT_SET_KEYS: &[&str] = &[
    "epoch",
    "bstar",
    "meanMotionDot",
    "meanMotionDoubleDot",
    "eccentricity",
    "argumentOfPerigeeDeg",
    "inclinationDeg",
    "meanAnomalyDeg",
    "meanMotionRevPerDay",
    "rightAscensionDeg",
    "catalogNumber",
    "ommEpochDays",
];

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ElementSetInput {
    epoch: [f64; 2],
    bstar: f64,
    #[serde(default)]
    mean_motion_dot: Option<f64>,
    #[serde(default)]
    mean_motion_double_dot: Option<f64>,
    eccentricity: f64,
    argument_of_perigee_deg: f64,
    inclination_deg: f64,
    mean_anomaly_deg: f64,
    mean_motion_rev_per_day: f64,
    right_ascension_deg: f64,
    #[serde(default)]
    catalog_number: Option<f64>,
    #[serde(default)]
    omm_epoch_days: Option<f64>,
}

impl ElementSetInput {
    fn into_core(self) -> Result<ElementSet, JsValue> {
        let catalog_number = self
            .catalog_number
            .map(|v| u32_arg(v, "elements.catalogNumber"))
            .transpose()?;
        Ok(ElementSet {
            epoch: JulianDate(self.epoch[0], self.epoch[1]),
            bstar: self.bstar,
            mean_motion_dot: self.mean_motion_dot,
            mean_motion_double_dot: self.mean_motion_double_dot,
            eccentricity: self.eccentricity,
            argument_of_perigee_deg: self.argument_of_perigee_deg,
            inclination_deg: self.inclination_deg,
            mean_anomaly_deg: self.mean_anomaly_deg,
            mean_motion_rev_per_day: self.mean_motion_rev_per_day,
            right_ascension_deg: self.right_ascension_deg,
            catalog_number,
            omm_epoch_days: self.omm_epoch_days,
        })
    }
}

pub(crate) fn parse_element_set(value: JsValue, label: &str) -> Result<ElementSet, JsValue> {
    reject_unknown_keys(&value, label, ELEMENT_SET_KEYS)?;
    let parsed: ElementSetInput = crate::decode::part_from_value(value)
        .map_err(|e| type_error(&format!("invalid {label}: {e}")))?;
    parsed.into_core()
}

fn parse_ops_mode_opt(value: JsValue) -> Result<Option<OpsMode>, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(None);
    }
    match value.as_string().as_deref() {
        Some(label) => crate::sgp4::ops_mode_from_label(label).map(Some),
        None => Err(type_error("opsMode must be \"improved\" or \"afspc\"")),
    }
}

fn read_handle_elements_and_mode(
    handle: &JsValue,
    label: &str,
) -> Result<(ElementSet, OpsMode), JsValue> {
    let ptr = js_sys::Reflect::get(handle, &JsValue::from_str("__wbg_ptr"))?;
    match ptr.as_f64() {
        Some(raw) if raw != 0.0 => {}
        Some(_) => return Err(type_error(&format!("{label} handle has been freed"))),
        None => {
            return Err(type_error(&format!(
                "{label} must be a Tle or Sgp4Satellite handle"
            )));
        }
    }
    let element_set_val = js_sys::Reflect::get(handle, &JsValue::from_str("elementSet"))?;
    let elements_val = if !element_set_val.is_undefined() && !element_set_val.is_null() {
        element_set_val
    } else {
        js_sys::Reflect::get(handle, &JsValue::from_str("elements"))?
    };
    let elements_in: ElementSetInput = crate::decode::from_value(elements_val)
        .map_err(|e| type_error(&format!("invalid {label}.elementSet: {e}")))?;
    let mode_val = js_sys::Reflect::get(handle, &JsValue::from_str("opsmode"))?;
    let mode = parse_ops_mode_opt(mode_val)?.unwrap_or_default();
    Ok((elements_in.into_core()?, mode))
}

/// The entries of a catalog that can be read, each with its index in the catalog, and
/// the errors of the others.
#[derive(Default)]
struct CatalogInput {
    entries: Vec<TcaCatalogEntry>,
    indices: Vec<usize>,
    unreadable: Vec<CatalogErrorJs>,
}

impl CatalogInput {
    fn push(&mut self, index: usize, entry: TcaCatalogEntry) {
        self.entries.push(entry);
        self.indices.push(index);
    }
}

/// The elements of two TLE lines. A mean motion that SGP4 refuses is kept, so that
/// the screening names it.
fn elements_of_lines(line1: &str, line2: &str) -> Result<ElementSet, TleError> {
    let parsed = parse_tle_with_policy(line1.trim(), line2.trim(), TlePolicy::Strict)?;
    match parsed.elements.to_element_set() {
        Err(TleError::InvalidField {
            field: "mean_motion",
            ..
        }) => {
            let mut probe = parsed.elements.clone();
            probe.mean_motion = 1.0;
            let mut elements = probe.to_element_set()?;
            elements.mean_motion_rev_per_day = parsed.elements.mean_motion;
            Ok(elements)
        }
        elements => elements,
    }
}

fn parse_catalog_entries(value: JsValue) -> Result<CatalogInput, JsValue> {
    if !js_sys::Array::is_array(&value) {
        return Err(type_error(
            "catalog must be an array of TcaCatalogEntryInput",
        ));
    }
    let array = value.unchecked_into::<js_sys::Array>();
    let mut catalog = CatalogInput::default();
    for i in 0..array.length() {
        let item = array.get(i);
        if !item.is_object() || item.is_null() {
            return Err(type_error(&format!(
                "catalog[{i}] must be a TcaCatalogEntryInput object or handle"
            )));
        }
        if let Ok(ptr) = js_sys::Reflect::get(&item, &JsValue::from_str("__wbg_ptr")) {
            if let Some(raw) = ptr.as_f64() {
                if raw == 0.0 {
                    return Err(type_error(&format!("catalog[{i}] handle has been freed")));
                }
                let tle_prop = js_sys::Reflect::get(&item, &JsValue::from_str("tle"))?;
                if !tle_prop.is_undefined() && !tle_prop.is_null() {
                    let name = js_sys::Reflect::get(&item, &JsValue::from_str("name"))?
                        .as_string()
                        .unwrap_or_default();
                    let (elements, mode) =
                        read_handle_elements_and_mode(&tle_prop, &format!("catalog[{i}].tle"))?;
                    // NamedTle.tle getter returns a fresh cloned Tle handle; free it cleanly.
                    if let Ok(free_fn) = js_sys::Reflect::get(&tle_prop, &JsValue::from_str("free"))
                    {
                        if let Some(f) = free_fn.dyn_ref::<js_sys::Function>() {
                            let _ = f.call0(&tle_prop);
                        }
                    }
                    catalog.push(
                        i as usize,
                        TcaCatalogEntry::new(name, elements).with_opsmode(mode),
                    );
                    continue;
                }
                let (elements, mode) =
                    read_handle_elements_and_mode(&item, &format!("catalog[{i}]"))?;
                let name = js_sys::Reflect::get(&item, &JsValue::from_str("catalogNumber"))
                    .ok()
                    .and_then(|v| v.as_string())
                    .or_else(|| elements.catalog_number.map(|n| n.to_string()))
                    .unwrap_or_default();
                catalog.push(
                    i as usize,
                    TcaCatalogEntry::new(name, elements).with_opsmode(mode),
                );
                continue;
            }
        }
        let has_line1 = js_sys::Reflect::has(&item, &JsValue::from_str("line1")).unwrap_or(false);
        let has_line2 = js_sys::Reflect::has(&item, &JsValue::from_str("line2")).unwrap_or(false);
        let has_lines = has_line1 || has_line2;
        let has_elements =
            js_sys::Reflect::has(&item, &JsValue::from_str("elements")).unwrap_or(false);
        let has_tle = js_sys::Reflect::has(&item, &JsValue::from_str("tle")).unwrap_or(false);
        let has_sat = js_sys::Reflect::has(&item, &JsValue::from_str("satellite")).unwrap_or(false);
        let count = usize::from(has_lines)
            + usize::from(has_elements)
            + usize::from(has_tle)
            + usize::from(has_sat);
        if count != 1 {
            return Err(type_error(&format!(
                "catalog[{i}] must provide exactly one of (line1+line2), elements, tle, or satellite"
            )));
        }

        if has_lines {
            reject_unknown_keys(
                &item,
                &format!("catalog[{i}]"),
                &["name", "line1", "line2", "opsMode"],
            )?;
        } else if has_elements {
            reject_unknown_keys(
                &item,
                &format!("catalog[{i}]"),
                &["name", "elements", "opsMode"],
            )?;
        } else if has_tle {
            reject_unknown_keys(&item, &format!("catalog[{i}]"), &["name", "tle", "opsMode"])?;
        } else {
            reject_unknown_keys(
                &item,
                &format!("catalog[{i}]"),
                &["name", "satellite", "opsMode"],
            )?;
        }

        let name = js_sys::Reflect::get(&item, &JsValue::from_str("name"))?
            .as_string()
            .ok_or_else(|| type_error(&format!("catalog[{i}].name must be a string")))?;
        let ops_override =
            parse_ops_mode_opt(js_sys::Reflect::get(&item, &JsValue::from_str("opsMode"))?)?;

        if has_lines {
            let line1 = js_sys::Reflect::get(&item, &JsValue::from_str("line1"))?;
            let line2 = js_sys::Reflect::get(&item, &JsValue::from_str("line2"))?;
            let l1 = line1
                .as_string()
                .ok_or_else(|| type_error(&format!("catalog[{i}].line1 must be a string")))?;
            let l2 = line2
                .as_string()
                .ok_or_else(|| type_error(&format!("catalog[{i}].line2 must be a string")))?;
            let mode = ops_override.unwrap_or_default();
            let elements = match elements_of_lines(&l1, &l2) {
                Ok(elements) => elements,
                Err(error) => {
                    catalog.unreadable.push(CatalogErrorJs {
                        index: i as usize,
                        name,
                        message: error.to_string(),
                        cause: tle_cause(&error),
                    });
                    continue;
                }
            };
            catalog.push(
                i as usize,
                TcaCatalogEntry::new(name, elements).with_opsmode(mode),
            );
        } else if has_elements {
            let elements_val = js_sys::Reflect::get(&item, &JsValue::from_str("elements"))?;
            reject_unknown_keys(
                &elements_val,
                &format!("catalog[{i}].elements"),
                ELEMENT_SET_KEYS,
            )?;
            let parsed: ElementSetInput = crate::decode::part_from_value(elements_val)
                .map_err(|e| type_error(&format!("invalid catalog[{i}].elements: {e}")))?;
            let mode = ops_override.unwrap_or_default();
            catalog.push(
                i as usize,
                TcaCatalogEntry::new(name, parsed.into_core()?).with_opsmode(mode),
            );
        } else if has_tle {
            let tle_val = js_sys::Reflect::get(&item, &JsValue::from_str("tle"))?;
            let (elements, mode) =
                read_handle_elements_and_mode(&tle_val, &format!("catalog[{i}].tle"))?;
            catalog.push(
                i as usize,
                TcaCatalogEntry::new(name, elements).with_opsmode(ops_override.unwrap_or(mode)),
            );
        } else {
            let sat_val = js_sys::Reflect::get(&item, &JsValue::from_str("satellite"))?;
            let (elements, mode) =
                read_handle_elements_and_mode(&sat_val, &format!("catalog[{i}].satellite"))?;
            catalog.push(
                i as usize,
                TcaCatalogEntry::new(name, elements).with_opsmode(ops_override.unwrap_or(mode)),
            );
        }
    }
    Ok(catalog)
}

fn parse_jd_pair(value: JsValue, name: &str) -> Result<JulianDate, JsValue> {
    let pair: Vec<f64> = crate::decode::from_value(value)
        .map_err(|e| type_error(&format!("invalid {name}: {e}")))?;
    if pair.len() != 2 {
        return Err(type_error(&format!(
            "{name} must have length 2 as [jdWhole, jdFraction], got {}",
            pair.len()
        )));
    }
    let split = carry_split_jd(pair[0], pair[1]);
    Ok(JulianDate(split.jd_whole, split.fraction))
}

fn parse_i64_bigint(value: JsValue, name: &str) -> Result<i64, JsValue> {
    if !value.is_bigint() {
        return Err(type_error(&format!("{name} must be a bigint")));
    }
    i64::try_from(value)
        .map_err(|_| range_error(&format!("{name} must fit in signed 64-bit integer")))
}

fn parse_tca_window(value: JsValue) -> Result<TcaWindow, JsValue> {
    if !value.is_object() || value.is_null() {
        return Err(type_error("window must be a TcaWindowInput object"));
    }
    let has_start_us =
        js_sys::Reflect::has(&value, &JsValue::from_str("startUnixUs")).unwrap_or(false);
    let has_end_us = js_sys::Reflect::has(&value, &JsValue::from_str("endUnixUs")).unwrap_or(false);
    let has_start_jd = js_sys::Reflect::has(&value, &JsValue::from_str("startJd")).unwrap_or(false);
    let has_end_jd = js_sys::Reflect::has(&value, &JsValue::from_str("endJd")).unwrap_or(false);
    let has_dur =
        js_sys::Reflect::has(&value, &JsValue::from_str("durationSeconds")).unwrap_or(false);

    if has_start_us || has_end_us {
        reject_unknown_keys(&value, "window", &["startUnixUs", "endUnixUs"])?;
        let start_us = js_sys::Reflect::get(&value, &JsValue::from_str("startUnixUs"))?;
        let end_us = js_sys::Reflect::get(&value, &JsValue::from_str("endUnixUs"))?;
        let s = parse_i64_bigint(start_us, "window.startUnixUs")?;
        let e = parse_i64_bigint(end_us, "window.endUnixUs")?;
        return Ok(TcaWindow::new(
            JulianDate::from_unix_microseconds(s),
            JulianDate::from_unix_microseconds(e),
        ));
    }
    if has_dur {
        reject_unknown_keys(&value, "window", &["startJd", "durationSeconds"])?;
        let start_jd = js_sys::Reflect::get(&value, &JsValue::from_str("startJd"))?;
        let dur = js_sys::Reflect::get(&value, &JsValue::from_str("durationSeconds"))?;
        let start = parse_jd_pair(start_jd, "window.startJd")?;
        let duration_s = dur
            .as_f64()
            .ok_or_else(|| type_error("window.durationSeconds must be a number"))?;
        return TcaWindow::from_start_and_duration_seconds(start, duration_s).map_err(tca_error);
    }
    if has_start_jd || has_end_jd {
        reject_unknown_keys(&value, "window", &["startJd", "endJd"])?;
        let start_jd = js_sys::Reflect::get(&value, &JsValue::from_str("startJd"))?;
        let end_jd = js_sys::Reflect::get(&value, &JsValue::from_str("endJd"))?;
        let start = parse_jd_pair(start_jd, "window.startJd")?;
        let end = parse_jd_pair(end_jd, "window.endJd")?;
        return Ok(TcaWindow::new(start, end));
    }
    reject_unknown_keys(
        &value,
        "window",
        &[
            "startUnixUs",
            "endUnixUs",
            "startJd",
            "endJd",
            "durationSeconds",
        ],
    )?;
    Err(type_error(
        "window must specify { startUnixUs, endUnixUs }, { startJd, endJd }, or { startJd, durationSeconds }",
    ))
}

fn parse_catalog_screening_options(value: JsValue) -> Result<TcaCatalogScreeningOptions, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(TcaCatalogScreeningOptions::default());
    }
    reject_unknown_keys(
        &value,
        "TcaCatalogScreeningOptions",
        &["finder", "maxGridMemoryBytes"],
    )?;
    let mut opts = TcaCatalogScreeningOptions::default();
    let finder_val = js_sys::Reflect::get(&value, &JsValue::from_str("finder"))?;
    if !finder_val.is_undefined() && !finder_val.is_null() {
        reject_unknown_keys(
            &finder_val,
            "TcaFinderOptions",
            &["coarseStepSeconds", "timeToleranceSeconds"],
        )?;
        opts = opts.with_finder(parse_finder_options(finder_val)?);
    }
    let mem_val = js_sys::Reflect::get(&value, &JsValue::from_str("maxGridMemoryBytes"))?;
    if !mem_val.is_undefined() && !mem_val.is_null() {
        let mem = mem_val
            .as_f64()
            .ok_or_else(|| type_error("maxGridMemoryBytes must be a number"))?;
        opts = opts.with_max_grid_memory_bytes(index_arg(mem, "maxGridMemoryBytes")?);
    }
    Ok(opts)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CatalogHitJs {
    primary_index: usize,
    primary_name: String,
    secondary_index: usize,
    secondary_name: String,
    candidate: CandidateObject,
}

impl From<&TcaCatalogHit> for CatalogHitJs {
    fn from(h: &TcaCatalogHit) -> Self {
        Self {
            primary_index: h.primary_index,
            primary_name: h.primary_name.clone(),
            secondary_index: h.secondary_index,
            secondary_name: h.secondary_name.clone(),
            candidate: CandidateObject::from(&h.candidate),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CatalogErrorJs {
    index: usize,
    name: String,
    message: String,
    cause: serde_json::Value,
}

impl From<&TcaCatalogSatelliteError> for CatalogErrorJs {
    fn from(e: &TcaCatalogSatelliteError) -> Self {
        Self {
            index: e.index,
            name: e.name.clone(),
            message: e.error.to_string(),
            cause: sgp4_cause(&e.error),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CatalogStageCountsJs {
    pairs_total: u64,
    discarded_radial: u64,
    discarded_orbit_geometry: u64,
    discarded_time_window: u64,
    discarded_grid: u64,
    searched_pairs: u64,
    unbounded_satellites: usize,
    time_tiles: usize,
}

impl From<TcaCatalogStageCounts> for CatalogStageCountsJs {
    fn from(s: TcaCatalogStageCounts) -> Self {
        Self {
            pairs_total: s.pairs_total,
            discarded_radial: s.discarded_radial,
            discarded_orbit_geometry: s.discarded_orbit_geometry,
            discarded_time_window: s.discarded_time_window,
            discarded_grid: s.discarded_grid,
            searched_pairs: s.searched_pairs,
            unbounded_satellites: s.unbounded_satellites,
            time_tiles: s.time_tiles,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CatalogReportJs {
    hits: Vec<CatalogHitJs>,
    errors: Vec<CatalogErrorJs>,
    stats: CatalogStageCountsJs,
}

/// Serially screen every unordered pair `(i, j)` (`i < j`) in a satellite
/// catalog for close approaches within `missDistanceThresholdKm` over `window`.
///
/// A satellite whose TLE lines cannot be read, that SGP4 refuses or that decays in the
/// window is listed in `errors` with its index in `catalog`; the others are screened.
#[wasm_bindgen(
    js_name = screenTcaCatalog,
    unchecked_return_type = "TcaCatalogScreeningReport"
)]
pub fn screen_tca_catalog(
    #[wasm_bindgen(unchecked_param_type = "TcaCatalogEntryInput[]")] catalog: JsValue,
    #[wasm_bindgen(unchecked_param_type = "TcaWindowInput")] window: JsValue,
    miss_distance_threshold_km: f64,
    #[wasm_bindgen(unchecked_optional_param_type = "TcaCatalogScreeningOptions | null")]
    options: JsValue,
) -> Result<JsValue, JsValue> {
    let catalog = parse_catalog_entries(catalog)?;
    let window = parse_tca_window(window)?;
    let opts = parse_catalog_screening_options(options)?;
    let report =
        screen_tca_catalog_serial(&catalog.entries, window, miss_distance_threshold_km, opts)
            .map_err(tca_error)?;
    let indices = catalog.indices;
    let mut errors = catalog.unreadable;
    errors.extend(report.errors.iter().map(|error| CatalogErrorJs {
        index: indices[error.index],
        ..CatalogErrorJs::from(error)
    }));
    errors.sort_by_key(|error| error.index);
    let hits = report.hits.iter().map(|hit| CatalogHitJs {
        primary_index: indices[hit.primary_index],
        secondary_index: indices[hit.secondary_index],
        ..CatalogHitJs::from(hit)
    });
    let out = CatalogReportJs {
        hits: hits.collect(),
        errors,
        stats: CatalogStageCountsJs::from(report.stats),
    };
    to_plain_js(&out, "TcaCatalogScreeningReport")
}

#[cfg(test)]
mod tests {
    use super::tca_error_detail;
    use sidereon_core::astro::conjunction::ConjunctionError;
    use sidereon_core::astro::events::EventFinderError;
    use sidereon_core::astro::tca::TcaError;
    use sidereon_core::astro::time::DegradeReason;

    #[test]
    fn tca_error_detail_preserves_event_finder_and_conjunction_causes() {
        let ef_invalid = TcaError::EventFinder(EventFinderError::InvalidInput {
            field: "step_seconds",
            reason: "too many samples",
        });
        let detail = tca_error_detail(&ef_invalid);
        assert_eq!(detail["kind"], "eventFinder");
        assert!(detail["message"].as_str().is_some_and(|s| !s.is_empty()));
        assert_eq!(detail["cause"]["kind"], "invalidInput");
        assert_eq!(detail["cause"]["field"], "step_seconds");
        assert_eq!(detail["cause"]["reason"], "too many samples");

        let ef_ut1 = TcaError::EventFinder(EventFinderError::Ut1OutsideCoverage(
            DegradeReason::AfterCoverage,
        ));
        let detail = tca_error_detail(&ef_ut1);
        assert_eq!(detail["kind"], "eventFinder");
        assert_eq!(detail["cause"]["kind"], "ut1OutsideCoverage");
        assert_eq!(detail["cause"]["reason"], "afterCoverage");

        let conj_non_finite = TcaError::Conjunction(ConjunctionError::NonFinite {
            field: "hard_body_radius_km",
        });
        let detail = tca_error_detail(&conj_non_finite);
        assert_eq!(detail["kind"], "conjunction");
        assert_eq!(detail["cause"]["kind"], "nonFinite");
        assert_eq!(detail["cause"]["field"], "hard_body_radius_km");

        let conj_not_pos = TcaError::Conjunction(ConjunctionError::NotPositive {
            field: "hard_body_radius_km",
        });
        let detail = tca_error_detail(&conj_not_pos);
        assert_eq!(detail["kind"], "conjunction");
        assert_eq!(detail["cause"]["kind"], "notPositive");
        assert_eq!(detail["cause"]["field"], "hard_body_radius_km");

        let conj_undef = TcaError::Conjunction(ConjunctionError::UndefinedFrame);
        let detail = tca_error_detail(&conj_undef);
        assert_eq!(detail["kind"], "conjunction");
        assert_eq!(detail["cause"]["kind"], "undefinedFrame");
    }
}
