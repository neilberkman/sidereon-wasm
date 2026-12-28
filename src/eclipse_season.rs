//! Eclipse seasons, per-revolution shadow crossings, and GNSS yaw-turn seasons
//! from `sidereon::eclipse_season` (serial path).

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sidereon::eclipse_season::{
    self as core_es, BetaLimit, EclipseSeason, EclipseSeasonLimit, GnssTurnLimits, GnssTurnSeasons,
    SatelliteSeasons, SeasonError as CoreSeasonError, SeasonGeometry, SeasonOptions, SeasonSpan,
    ShadowPass, TurnLimit, YawTurnSeason,
};
use sidereon_core::astro::attitude::gnss::AttitudeTrajectory;
use sidereon_core::astro::events::eclipse::EarthShadowModel as CoreEarthShadowModel;
use wasm_bindgen::prelude::*;

use crate::error::{engine_error, error_with_detail, range_error, type_error};
use crate::events::EarthShadowModel;
use crate::gnss_attitude::{
    AttitudeMode, AttitudeSample, GnssAttitudeLaw, OrbitAttitudeTrajectory,
};
use crate::orbit_scoring::score_error;

fn to_js<T: Serialize>(value: &T) -> Result<JsValue, JsValue> {
    value
        .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
        .map_err(|e| engine_error(format!("failed to serialize eclipse-season result: {e}")))
}

fn season_error_detail(error: &CoreSeasonError) -> Value {
    let message = error.to_string();
    match error {
        CoreSeasonError::InvalidInput { field, reason } => json!({
            "kind": "INVALID_INPUT",
            "field": field,
            "reason": reason,
            "message": message,
        }),
        CoreSeasonError::TrajectoryUnavailable { t_s } => json!({
            "kind": "TRAJECTORY_UNAVAILABLE",
            "tS": t_s,
            "message": message,
        }),
        CoreSeasonError::DegenerateGeometry { t_s, reason } => json!({
            "kind": "DEGENERATE_GEOMETRY",
            "tS": t_s,
            "reason": reason,
            "message": message,
        }),
        CoreSeasonError::OpenOrbit { t_s, eccentricity } => json!({
            "kind": "OPEN_ORBIT",
            "tS": t_s,
            "eccentricity": eccentricity,
            "message": message,
        }),
        CoreSeasonError::Shadow { t_s, source } => json!({
            "kind": "SHADOW",
            "tS": t_s,
            "source": source.to_string(),
            "message": message,
        }),
        CoreSeasonError::Law(source) => json!({
            "kind": "LAW",
            "source": source.to_string(),
            "message": message,
        }),
        CoreSeasonError::Finder(source) => json!({
            "kind": "FINDER",
            "source": source.to_string(),
            "message": message,
        }),
        other => json!({
            "kind": "UNKNOWN",
            "message": other.to_string(),
        }),
    }
}

fn season_error(error: CoreSeasonError) -> JsValue {
    let message = error.to_string();
    let detail = season_error_detail(&error);
    error_with_detail("SeasonError", &message, &detail)
}

enum LimitInput {
    Label(String),
    Tagged(LimitTaggedInput),
}

crate::decode::decode_by_type!(LimitInput, "a string or an object", is_text => Label, is_object => Tagged);

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
enum LimitTaggedInput {
    Penumbra {},
    Umbra {},
    #[serde(rename_all = "camelCase")]
    Beta {
        limit_rad: f64,
    },
}

#[derive(Deserialize)]
#[serde(untagged)]
enum EarthInput {
    Enum(u32),
    Label(String),
}

fn parse_limit(input: LimitInput) -> Result<EclipseSeasonLimit, JsValue> {
    match input {
        LimitInput::Label(label) => match label.as_str() {
            "penumbra" | "Penumbra" => Ok(EclipseSeasonLimit::Penumbra),
            "umbra" | "Umbra" => Ok(EclipseSeasonLimit::Umbra),
            other => Err(type_error(&format!(
                "invalid eclipse season limit {other:?}: expected \"penumbra\", \"umbra\", or {{ kind: \"beta\", limitRad }}"
            ))),
        },
        LimitInput::Tagged(LimitTaggedInput::Penumbra {}) => Ok(EclipseSeasonLimit::Penumbra),
        LimitInput::Tagged(LimitTaggedInput::Umbra {}) => Ok(EclipseSeasonLimit::Umbra),
        LimitInput::Tagged(LimitTaggedInput::Beta { limit_rad }) => {
            Ok(EclipseSeasonLimit::Beta { limit_rad })
        }
    }
}

fn parse_earth(input: EarthInput) -> Result<CoreEarthShadowModel, JsValue> {
    match input {
        EarthInput::Enum(0) => Ok(EarthShadowModel::Spherical.into()),
        EarthInput::Enum(1) => Ok(EarthShadowModel::Wgs84Oblate.into()),
        EarthInput::Enum(other) => Err(range_error(&format!(
            "invalid EarthShadowModel enum value {other}"
        ))),
        EarthInput::Label(label) => match label.as_str() {
            "spherical" | "Spherical" => Ok(CoreEarthShadowModel::Spherical),
            "wgs84Oblate" | "wgs84_oblate" | "Wgs84Oblate" => Ok(CoreEarthShadowModel::Wgs84Oblate),
            other => Err(type_error(&format!(
                "invalid EarthShadowModel {other:?}: expected EarthShadowModel.Spherical or EarthShadowModel.Wgs84Oblate"
            ))),
        },
    }
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct SeasonOptionsInput {
    limit: Option<LimitInput>,
    earth: Option<EarthInput>,
    scan_step_s: Option<f64>,
    time_tolerance_s: Option<f64>,
    shadow_passes: Option<bool>,
    gm_m3_s2: Option<f64>,
}

fn parse_options(options: JsValue) -> Result<SeasonOptions, JsValue> {
    if options.is_undefined() || options.is_null() {
        return Ok(SeasonOptions::default());
    }
    let input: SeasonOptionsInput = crate::decode::from_value(options)
        .map_err(|e| type_error(&format!("invalid SeasonOptions: {e}")))?;
    let mut out = SeasonOptions::default();
    if let Some(limit) = input.limit {
        out = out.with_limit(parse_limit(limit)?);
    }
    if let Some(earth) = input.earth {
        out = out.with_earth(parse_earth(earth)?);
    }
    if let Some(step) = input.scan_step_s {
        out = out.with_scan_step_s(step);
    }
    if let Some(tol) = input.time_tolerance_s {
        out = out.with_time_tolerance_s(tol);
    }
    if let Some(passes) = input.shadow_passes {
        out = out.with_shadow_passes(passes);
    }
    if let Some(gm) = input.gm_m3_s2 {
        out = out.with_gm_m3_s2(gm);
    }
    Ok(out)
}

// ── serialized output mirrors ───────────────────────────────────────────────

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum BetaLimitJs {
    #[serde(rename_all = "camelCase")]
    Fixed { limit_rad: f64 },
    #[serde(rename_all = "camelCase")]
    YawRate { yaw_rate_rad_s: f64 },
    #[serde(rename_all = "camelCase")]
    Hysteresis { enter_rad: f64, exit_rad: f64 },
}

impl From<BetaLimit> for BetaLimitJs {
    fn from(limit: BetaLimit) -> Self {
        match limit {
            BetaLimit::Fixed { limit_rad } => Self::Fixed { limit_rad },
            BetaLimit::YawRate { yaw_rate_rad_s } => Self::YawRate { yaw_rate_rad_s },
            BetaLimit::Hysteresis {
                enter_rad,
                exit_rad,
            } => Self::Hysteresis {
                enter_rad,
                exit_rad,
            },
            _ => unreachable!("unknown BetaLimit variant"),
        }
    }
}

fn attitude_mode_index(
    mode: sidereon_core::astro::attitude::gnss::AttitudeMode,
) -> Result<u32, JsValue> {
    AttitudeMode::try_from(mode).map(|m| m as u32)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TurnLimitJs {
    mode: u32,
    limit: BetaLimitJs,
}

impl TurnLimitJs {
    fn from_core(turn: TurnLimit) -> Result<Self, JsValue> {
        Ok(Self {
            mode: attitude_mode_index(turn.mode)?,
            limit: BetaLimitJs::from(turn.limit),
        })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GnssTurnLimitsJs {
    noon: Option<TurnLimitJs>,
    midnight: Option<TurnLimitJs>,
    low_beta: Option<TurnLimitJs>,
}

impl GnssTurnLimitsJs {
    fn from_core(limits: GnssTurnLimits) -> Result<Self, JsValue> {
        Ok(Self {
            noon: limits.noon.map(TurnLimitJs::from_core).transpose()?,
            midnight: limits.midnight.map(TurnLimitJs::from_core).transpose()?,
            low_beta: limits.low_beta.map(TurnLimitJs::from_core).transpose()?,
        })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SeasonSpanJs {
    entry_s: f64,
    exit_s: f64,
    entry_in_window: bool,
    exit_in_window: bool,
    entry_beta_rad: f64,
    exit_beta_rad: f64,
    min_abs_beta_rad: f64,
    min_abs_beta_epoch_s: f64,
    duration_s: f64,
}

impl From<SeasonSpan> for SeasonSpanJs {
    fn from(span: SeasonSpan) -> Self {
        Self {
            entry_s: span.entry_s,
            exit_s: span.exit_s,
            entry_in_window: span.entry_in_window,
            exit_in_window: span.exit_in_window,
            entry_beta_rad: span.entry_beta_rad,
            exit_beta_rad: span.exit_beta_rad,
            min_abs_beta_rad: span.min_abs_beta_rad,
            min_abs_beta_epoch_s: span.min_abs_beta_epoch_s,
            duration_s: span.duration_s(),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ShadowPassJs {
    penumbra_entry_s: f64,
    penumbra_exit_s: f64,
    umbra_entry_s: Option<f64>,
    umbra_exit_s: Option<f64>,
    deepest_s: f64,
    beta_rad: f64,
    duration_s: f64,
    umbra_duration_s: f64,
}

impl From<ShadowPass> for ShadowPassJs {
    fn from(pass: ShadowPass) -> Self {
        Self {
            penumbra_entry_s: pass.penumbra_entry_s,
            penumbra_exit_s: pass.penumbra_exit_s,
            umbra_entry_s: pass.umbra_entry_s,
            umbra_exit_s: pass.umbra_exit_s,
            deepest_s: pass.deepest_s,
            beta_rad: pass.beta_rad,
            duration_s: pass.duration_s,
            umbra_duration_s: pass.umbra_duration_s,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct EclipseSeasonJs {
    span: SeasonSpanJs,
    passes: Vec<ShadowPassJs>,
    longest_pass: Option<ShadowPassJs>,
}

impl From<&EclipseSeason> for EclipseSeasonJs {
    fn from(season: &EclipseSeason) -> Self {
        Self {
            span: SeasonSpanJs::from(season.span),
            passes: season
                .passes
                .iter()
                .copied()
                .map(ShadowPassJs::from)
                .collect(),
            longest_pass: season.longest_pass().copied().map(ShadowPassJs::from),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SeasonGeometryJs {
    beta_rad: f64,
    penumbra_function_rad: f64,
    umbra_function_rad: f64,
    penumbra_clearance_rad: f64,
    umbra_clearance_rad: f64,
    eccentricity: f64,
    period_s: f64,
    noon_rate_rad_s: Option<f64>,
    midnight_rate_rad_s: Option<f64>,
}

impl From<SeasonGeometry> for SeasonGeometryJs {
    fn from(g: SeasonGeometry) -> Self {
        Self {
            beta_rad: g.beta_rad,
            penumbra_function_rad: g.penumbra_function_rad,
            umbra_function_rad: g.umbra_function_rad,
            penumbra_clearance_rad: g.penumbra_clearance_rad,
            umbra_clearance_rad: g.umbra_clearance_rad,
            eccentricity: g.eccentricity,
            period_s: g.period_s,
            noon_rate_rad_s: g.noon_rate_rad_s,
            midnight_rate_rad_s: g.midnight_rate_rad_s,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct YawTurnSeasonJs {
    mode: u32,
    limit: BetaLimitJs,
    span: SeasonSpanJs,
}

impl YawTurnSeasonJs {
    fn from_core(turn: YawTurnSeason) -> Result<Self, JsValue> {
        Ok(Self {
            mode: attitude_mode_index(turn.mode)?,
            limit: BetaLimitJs::from(turn.limit),
            span: SeasonSpanJs::from(turn.span),
        })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GnssTurnSeasonsJs {
    noon: Vec<YawTurnSeasonJs>,
    midnight: Vec<YawTurnSeasonJs>,
    low_beta: Vec<YawTurnSeasonJs>,
}

impl GnssTurnSeasonsJs {
    fn from_core(turns: &GnssTurnSeasons) -> Result<Self, JsValue> {
        Ok(Self {
            noon: turns
                .noon
                .iter()
                .copied()
                .map(YawTurnSeasonJs::from_core)
                .collect::<Result<Vec<_>, _>>()?,
            midnight: turns
                .midnight
                .iter()
                .copied()
                .map(YawTurnSeasonJs::from_core)
                .collect::<Result<Vec<_>, _>>()?,
            low_beta: turns
                .low_beta
                .iter()
                .copied()
                .map(YawTurnSeasonJs::from_core)
                .collect::<Result<Vec<_>, _>>()?,
        })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SatelliteSeasonsJs {
    eclipse: Vec<EclipseSeasonJs>,
    turns: GnssTurnSeasonsJs,
}

impl SatelliteSeasonsJs {
    fn from_core(s: &SatelliteSeasons) -> Result<Self, JsValue> {
        Ok(Self {
            eclipse: s.eclipse.iter().map(EclipseSeasonJs::from).collect(),
            turns: GnssTurnSeasonsJs::from_core(&s.turns)?,
        })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SatelliteSeasonsResultJs {
    ok: bool,
    seasons: Option<SatelliteSeasonsJs>,
    error: Option<String>,
    detail: Option<Value>,
}

// ── exported entry points ───────────────────────────────────────────────────

/// Beta limit `atan(orbitalRateRadS / yawRateRadS)` below which nominal yaw
/// steering exceeds a satellite's maximum yaw rate (Kouba 2009), in radians.
#[wasm_bindgen(js_name = yawRateBetaLimitRad)]
pub fn yaw_rate_beta_limit_rad(
    orbital_rate_rad_s: f64,
    yaw_rate_rad_s: f64,
) -> Result<f64, JsValue> {
    core_es::yaw_rate_beta_limit_rad(orbital_rate_rad_s, yaw_rate_rad_s).map_err(season_error)
}

/// Beta limits at which `law` leaves nominal yaw steering.
#[wasm_bindgen(js_name = gnssTurnLimits, unchecked_return_type = "GnssTurnLimits")]
pub fn gnss_turn_limits(law: &GnssAttitudeLaw) -> Result<JsValue, JsValue> {
    let limits = core_es::gnss_turn_limits(&law.0).map_err(season_error)?;
    to_js(&GnssTurnLimitsJs::from_core(limits)?)
}

/// Instantaneous orbit and shadow geometry at one [`AttitudeSample`].
#[wasm_bindgen(js_name = seasonGeometry, unchecked_return_type = "SeasonGeometry")]
pub fn season_geometry(
    sample: &AttitudeSample,
    #[wasm_bindgen(unchecked_param_type = "SeasonOptions | undefined | null")] options: JsValue,
) -> Result<JsValue, JsValue> {
    let options = parse_options(options)?;
    let geometry = core_es::season_geometry(&sample.0, &options).map_err(season_error)?;
    to_js(&SeasonGeometryJs::from(geometry))
}

/// Find the eclipse seasons (and optional per-revolution shadow crossings) of
/// `trajectory` over `[startS, endS]`.
#[wasm_bindgen(js_name = eclipseSeasons, unchecked_return_type = "EclipseSeason[]")]
pub fn eclipse_seasons(
    trajectory: &OrbitAttitudeTrajectory,
    start_s: f64,
    end_s: f64,
    #[wasm_bindgen(unchecked_param_type = "SeasonOptions | undefined | null")] options: JsValue,
) -> Result<JsValue, JsValue> {
    let options = parse_options(options)?;
    let seasons = trajectory
        .evaluate(|traj| core_es::eclipse_seasons(&traj, start_s, end_s, &options))
        .map_err(score_error)?
        .map_err(season_error)?;
    let out: Vec<_> = seasons.iter().map(EclipseSeasonJs::from).collect();
    to_js(&out)
}

/// Find the GNSS yaw-turn seasons of `trajectory` under `law` over `[startS, endS]`.
#[wasm_bindgen(js_name = gnssTurnSeasons, unchecked_return_type = "GnssTurnSeasons")]
pub fn gnss_turn_seasons(
    law: &GnssAttitudeLaw,
    trajectory: &OrbitAttitudeTrajectory,
    start_s: f64,
    end_s: f64,
    #[wasm_bindgen(unchecked_param_type = "SeasonOptions | undefined | null")] options: JsValue,
) -> Result<JsValue, JsValue> {
    let options = parse_options(options)?;
    let turns = trajectory
        .evaluate(|traj| core_es::gnss_turn_seasons(&law.0, &traj, start_s, end_s, &options))
        .map_err(score_error)?
        .map_err(season_error)?;
    to_js(&GnssTurnSeasonsJs::from_core(&turns)?)
}

/// Find eclipse and yaw-turn seasons for every satellite of a constellation
/// serially over `[startS, endS]`. A failure on one satellite is reported in
/// its result entry without stopping the others. An end before the start throws
/// a `SeasonError` for the whole call, also without satellites.
#[wasm_bindgen(
    js_name = constellationSeasonsSerial,
    unchecked_return_type = "SatelliteSeasonsResult[]"
)]
pub fn constellation_seasons_serial(
    law_indices: &[i32],
    laws: Vec<GnssAttitudeLaw>,
    trajectories: Vec<OrbitAttitudeTrajectory>,
    start_s: f64,
    end_s: f64,
    #[wasm_bindgen(unchecked_param_type = "SeasonOptions | undefined | null")] options: JsValue,
) -> Result<JsValue, JsValue> {
    if law_indices.len() != trajectories.len() {
        return Err(type_error(&format!(
            "laws length ({}) must match trajectories length ({})",
            law_indices.len(),
            trajectories.len()
        )));
    }
    let options = parse_options(options)?;
    if end_s < start_s {
        return Err(season_error(CoreSeasonError::InvalidInput {
            field: "end_s",
            reason: "before start_s",
        }));
    }
    let mut results = Vec::with_capacity(trajectories.len());
    for (idx, traj) in trajectories.iter().enumerate() {
        let law_slot = law_indices[idx];
        let law = if law_slot < 0 {
            None
        } else {
            let i =
                usize::try_from(law_slot).map_err(|_| type_error("invalid packed law index"))?;
            Some(
                laws.get(i)
                    .ok_or_else(|| type_error("packed law index out of bounds"))?
                    .0,
            )
        };
        let one = traj
            .evaluate(|t| {
                let t_ref = &t;
                core_es::constellation_seasons_serial(
                    &[law],
                    |_| move |ts| t_ref.sample(ts),
                    start_s,
                    end_s,
                    &options,
                )
            })
            .map_err(score_error)?;
        let item = match one.into_iter().next() {
            Some(Ok(seasons)) => SatelliteSeasonsResultJs {
                ok: true,
                seasons: Some(SatelliteSeasonsJs::from_core(&seasons)?),
                error: None,
                detail: None,
            },
            Some(Err(err)) => SatelliteSeasonsResultJs {
                ok: false,
                seasons: None,
                error: Some(err.to_string()),
                detail: Some(season_error_detail(&err)),
            },
            None => unreachable!("single-satellite slice produces one result"),
        };
        results.push(item);
    }
    to_js(&results)
}

#[wasm_bindgen(typescript_custom_section)]
const TS_ECLIPSE_SEASON: &str = r#"
export type EclipseSeasonLimit =
    | "penumbra"
    | "umbra"
    | { kind: "penumbra" }
    | { kind: "umbra" }
    | { kind: "beta"; limitRad: number };

/**
 * `seasonGeometry` reads `earth` and `gmM3S2` only and refuses any other member that is not at its
 * default.
 */
export interface SeasonOptions {
    limit?: EclipseSeasonLimit | null;
    earth?: EarthShadowModel | "spherical" | "wgs84Oblate" | "wgs84_oblate" | null;
    scanStepS?: number | null;
    timeToleranceS?: number | null;
    shadowPasses?: boolean | null;
    gmM3S2?: number | null;
}

export type BetaLimit =
    | { kind: "fixed"; limitRad: number }
    | { kind: "yawRate"; yawRateRadS: number }
    | { kind: "hysteresis"; enterRad: number; exitRad: number };

export interface TurnLimit {
    mode: AttitudeMode;
    limit: BetaLimit;
}

export interface GnssTurnLimits {
    noon: TurnLimit | null;
    midnight: TurnLimit | null;
    lowBeta: TurnLimit | null;
}

export interface SeasonSpan {
    entryS: number;
    exitS: number;
    entryInWindow: boolean;
    exitInWindow: boolean;
    entryBetaRad: number;
    exitBetaRad: number;
    minAbsBetaRad: number;
    minAbsBetaEpochS: number;
    durationS: number;
}

export interface ShadowPass {
    penumbraEntryS: number;
    penumbraExitS: number;
    umbraEntryS: number | null;
    umbraExitS: number | null;
    deepestS: number;
    betaRad: number;
    durationS: number;
    umbraDurationS: number;
}

export interface EclipseSeason {
    span: SeasonSpan;
    passes: ShadowPass[];
    longestPass: ShadowPass | null;
}

export interface SeasonGeometry {
    betaRad: number;
    penumbraFunctionRad: number;
    umbraFunctionRad: number;
    penumbraClearanceRad: number;
    umbraClearanceRad: number;
    eccentricity: number;
    periodS: number;
    noonRateRadS: number | null;
    midnightRateRadS: number | null;
}

export interface YawTurnSeason {
    mode: AttitudeMode;
    limit: BetaLimit;
    span: SeasonSpan;
}

export interface GnssTurnSeasons {
    noon: YawTurnSeason[];
    midnight: YawTurnSeason[];
    lowBeta: YawTurnSeason[];
}

export interface SatelliteSeasons {
    eclipse: EclipseSeason[];
    turns: GnssTurnSeasons;
}

export type SeasonErrorDetail =
    | { kind: "INVALID_INPUT"; field: string; reason: string; message: string }
    | { kind: "TRAJECTORY_UNAVAILABLE"; tS: number; message: string }
    | { kind: "DEGENERATE_GEOMETRY"; tS: number | null; reason: string; message: string }
    | { kind: "OPEN_ORBIT"; tS: number | null; eccentricity: number; message: string }
    | { kind: "SHADOW"; tS: number | null; source: string; message: string }
    | { kind: "LAW"; source: string; message: string }
    | { kind: "FINDER"; source: string; message: string };

export interface SeasonError extends Error {
    readonly name: "SeasonError";
    readonly detail: SeasonErrorDetail;
}

export type SatelliteSeasonsResult =
    | { ok: true; seasons: SatelliteSeasons; error: null; detail: null }
    | { ok: false; seasons: null; error: string; detail: SeasonErrorDetail };
"#;
