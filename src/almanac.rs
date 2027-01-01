use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

use sidereon::almanac::{
    lunar_solar_eclipses as core_lunar_solar_eclipses,
    lunar_solar_eclipses_jd as core_lunar_solar_eclipses_jd,
    meridian_transits as core_meridian_transits,
    meridian_transits_with_validity as core_meridian_transits_with_validity,
    moon_phase_deg as core_moon_phase_deg, moon_phase_deg_jd as core_moon_phase_deg_jd,
    moon_phases as core_moon_phases, moon_phases_jd as core_moon_phases_jd,
    planetary_events as core_planetary_events, seasons as core_seasons,
    seasons_jd as core_seasons_jd, AlmanacTimeScale as CoreAlmanacTimeScale, CulminationKind,
    EclipseKind, EphemerisSource, MoonPhaseKind, Planet, PlanetaryEventKind, SeasonKind,
    TransitBody,
};
use sidereon_core::astro::almanac::{
    DEFAULT_STEP_SECONDS, DEFAULT_TIME_TOLERANCE_SECONDS, DEFAULT_TRANSIT_STEP_SECONDS,
};
use sidereon_core::astro::apparent;
use sidereon_core::astro::frames::transforms::GeodeticStationKm;
use sidereon_core::astro::time::JulianDateSplit;

use crate::astro_error::almanac_error;
use crate::error::{
    enum_arg, reject_unknown_keys, to_plain_js, type_error, ut1_validity, validated_object,
};
use crate::frames::epoch_arg;
use crate::label::{lower_camel_variant, Label};
use crate::marshal::{carry_split_jd, utc_instant};
use crate::spk::Spk;

#[wasm_bindgen(typescript_custom_section)]
const ALMANAC_EVENT_TYPES: &str = r#"
export interface SeasonEvent {
  timeUnixUs: number;
  kind: AlmanacSeasonKind;
}

export interface MoonPhaseEvent {
  timeUnixUs: number;
  kind: AlmanacMoonPhaseKind;
}

export interface PlanetaryEvent {
  timeUnixUs: number;
  planet:
    | "mercury"
    | "venus"
    | "mars"
    | "jupiter"
    | "saturn"
    | "uranus"
    | "neptune"
    | (string & {});
  kind: "conjunction" | "opposition" | (string & {});
  elongationDeg: number;
}

export interface LunarSolarEclipseEvent {
  timeMaximumUnixUs: number;
  kind: AlmanacEclipseKind;
  magnitude: number;
  moonLatitudeDeg: number;
  gamma: number;
  uncertain: boolean;
}
"#;

#[wasm_bindgen(typescript_custom_section)]
const TS_ALMANAC_JD: &str = r#"
/** Ecliptic longitude and latitude of date. */
export interface EclipticLonLat {
  longitudeDeg: number;
  latitudeDeg: number;
}

/** An apparent place from a station, on the true equator and equinox of date. */
export interface TopocentricApparent {
  rightAscensionDeg: number;
  declinationDeg: number;
  distanceKm: number;
  hourAngleDeg: number;
  altitudeDeg: number;
}

export interface AlmanacSplitJd {
  jdWhole: number;
  fraction: number;
}

export type AlmanacSplitJdInput = AlmanacSplitJd | [number, number] | JulianDate;

export type AlmanacSeasonKind =
  | "marchEquinox"
  | "juneSolstice"
  | "septemberEquinox"
  | "decemberSolstice";

export type AlmanacMoonPhaseKind = "new" | "firstQuarter" | "full" | "lastQuarter";

export type AlmanacEclipseKind =
  | "lunarPenumbral"
  | "lunarPartial"
  | "lunarTotal"
  | "solarPartial"
  | "solarAnnular"
  | "solarTotal"
  | "solarHybrid";

export interface SeasonEventJd {
  time: AlmanacSplitJd;
  scale: AlmanacTimeScale;
  scaleLabel: "tt" | "tdb";
  kind: AlmanacSeasonKind;
}

export interface MoonPhaseEventJd {
  time: AlmanacSplitJd;
  scale: AlmanacTimeScale;
  scaleLabel: "tt" | "tdb";
  kind: AlmanacMoonPhaseKind;
}

export interface EclipseEventJd {
  timeMaximum: AlmanacSplitJd;
  scale: AlmanacTimeScale;
  scaleLabel: "tt" | "tdb";
  kind: AlmanacEclipseKind;
  magnitude: number;
  moonLatitudeDeg: number;
  gamma: number;
  uncertain: boolean;
}
"#;

/// Dynamical time scale for split-Julian-date almanac windows and results.
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum AlmanacTimeScale {
    /// Terrestrial Time (TT).
    Tt = 0,
    /// Barycentric Dynamical Time (TDB).
    Tdb = 1,
}

impl From<AlmanacTimeScale> for CoreAlmanacTimeScale {
    fn from(scale: AlmanacTimeScale) -> Self {
        match scale {
            AlmanacTimeScale::Tt => Self::Tt,
            AlmanacTimeScale::Tdb => Self::Tdb,
        }
    }
}

impl From<CoreAlmanacTimeScale> for AlmanacTimeScale {
    fn from(scale: CoreAlmanacTimeScale) -> Self {
        match scale {
            CoreAlmanacTimeScale::Tt => Self::Tt,
            CoreAlmanacTimeScale::Tdb => Self::Tdb,
            _ => Self::Tt,
        }
    }
}

fn almanac_scale_str(scale: CoreAlmanacTimeScale) -> &'static str {
    match scale {
        CoreAlmanacTimeScale::Tt => "tt",
        CoreAlmanacTimeScale::Tdb => "tdb",
        _ => "tt",
    }
}

const ALMANAC_TIME_SCALES: &[CoreAlmanacTimeScale] =
    &[CoreAlmanacTimeScale::Tt, CoreAlmanacTimeScale::Tdb];

fn parse_almanac_time_scale(scale: f64) -> Result<CoreAlmanacTimeScale, JsValue> {
    enum_arg(scale, "scale", "AlmanacTimeScale", ALMANAC_TIME_SCALES)
}

/// Stable string label for an [`AlmanacTimeScale`] value (`"tt"` or `"tdb"`).
#[wasm_bindgen(js_name = almanacTimeScaleLabel)]
pub fn almanac_time_scale_label(
    #[wasm_bindgen(unchecked_param_type = "AlmanacTimeScale")] scale: f64,
) -> Result<String, JsValue> {
    Ok(almanac_scale_str(parse_almanac_time_scale(scale)?).to_owned())
}

#[derive(Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
struct StationInput {
    latitude_deg: f64,
    longitude_deg: f64,
    altitude_km: f64,
}

impl StationInput {
    fn to_core(&self) -> GeodeticStationKm {
        GeodeticStationKm {
            latitude_deg: self.latitude_deg,
            longitude_deg: self.longitude_deg,
            altitude_km: self.altitude_km,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TimedKindJs {
    time_unix_us: i64,
    kind: Label,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PlanetaryEventJs {
    time_unix_us: i64,
    planet: Label,
    kind: Label,
    elongation_deg: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TransitEventJs {
    time_unix_us: i64,
    kind: Label,
    altitude_deg: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct EclipseEventJs {
    time_maximum_unix_us: i64,
    kind: Label,
    magnitude: f64,
    moon_latitude_deg: f64,
    gamma: f64,
    uncertain: bool,
}

fn instant(name: &str, us: i64) -> Result<sidereon::passes::UtcInstant, JsValue> {
    utc_instant(name, us)
}

fn season_label(kind: SeasonKind) -> Label {
    Label::Borrowed(match kind {
        SeasonKind::MarchEquinox => "marchEquinox",
        SeasonKind::JuneSolstice => "juneSolstice",
        SeasonKind::SeptemberEquinox => "septemberEquinox",
        SeasonKind::DecemberSolstice => "decemberSolstice",
        other => return lower_camel_variant(&other),
    })
}

fn phase_label(kind: MoonPhaseKind) -> Label {
    Label::Borrowed(match kind {
        MoonPhaseKind::New => "new",
        MoonPhaseKind::FirstQuarter => "firstQuarter",
        MoonPhaseKind::Full => "full",
        MoonPhaseKind::LastQuarter => "lastQuarter",
        other => return lower_camel_variant(&other),
    })
}

fn planet_label(planet: Planet) -> Label {
    Label::Borrowed(match planet {
        Planet::Mercury => "mercury",
        Planet::Venus => "venus",
        Planet::Mars => "mars",
        Planet::Jupiter => "jupiter",
        Planet::Saturn => "saturn",
        Planet::Uranus => "uranus",
        Planet::Neptune => "neptune",
        other => return lower_camel_variant(&other),
    })
}

fn parse_planet(value: &str) -> Result<Planet, JsValue> {
    match value {
        "mercury" => Ok(Planet::Mercury),
        "venus" => Ok(Planet::Venus),
        "mars" => Ok(Planet::Mars),
        "jupiter" => Ok(Planet::Jupiter),
        "saturn" => Ok(Planet::Saturn),
        "uranus" => Ok(Planet::Uranus),
        "neptune" => Ok(Planet::Neptune),
        other => Err(type_error(&format!("invalid planet {other:?}"))),
    }
}

fn parse_planet_event_kind(value: &str) -> Result<PlanetaryEventKind, JsValue> {
    match value {
        "conjunction" => Ok(PlanetaryEventKind::Conjunction),
        "opposition" => Ok(PlanetaryEventKind::Opposition),
        other => Err(type_error(&format!(
            "invalid planetary event kind {other:?}: expected \"conjunction\" or \"opposition\""
        ))),
    }
}

fn planetary_kind_label(kind: PlanetaryEventKind) -> Label {
    Label::Borrowed(match kind {
        PlanetaryEventKind::Conjunction => "conjunction",
        PlanetaryEventKind::Opposition => "opposition",
        other => return lower_camel_variant(&other),
    })
}

fn culmination_label(kind: CulminationKind) -> Label {
    Label::Borrowed(match kind {
        CulminationKind::Upper => "upper",
        CulminationKind::Lower => "lower",
        other => return lower_camel_variant(&other),
    })
}

fn eclipse_label(kind: EclipseKind) -> Label {
    Label::Borrowed(match kind {
        EclipseKind::LunarPenumbral => "lunarPenumbral",
        EclipseKind::LunarPartial => "lunarPartial",
        EclipseKind::LunarTotal => "lunarTotal",
        EclipseKind::SolarPartial => "solarPartial",
        EclipseKind::SolarAnnular => "solarAnnular",
        EclipseKind::SolarTotal => "solarTotal",
        EclipseKind::SolarHybrid => "solarHybrid",
        other => return lower_camel_variant(&other),
    })
}

fn source_spk(spk: &Spk) -> EphemerisSource<'_> {
    EphemerisSource::Spk(spk.core())
}

fn seasons_with_source(
    source: EphemerisSource<'_>,
    start_unix_us: i64,
    end_unix_us: i64,
    step_s: Option<f64>,
    tolerance_s: Option<f64>,
) -> Result<JsValue, JsValue> {
    let events = core_seasons(
        source,
        instant("startUnixUs", start_unix_us)?,
        instant("endUnixUs", end_unix_us)?,
        step_s.unwrap_or(DEFAULT_STEP_SECONDS),
        tolerance_s.unwrap_or(DEFAULT_TIME_TOLERANCE_SECONDS),
    )
    .map_err(almanac_error)?;
    let out: Vec<TimedKindJs> = events
        .into_iter()
        .map(|event| TimedKindJs {
            time_unix_us: event.time.unix_microseconds(),
            kind: season_label(event.kind),
        })
        .collect();
    serde_wasm_bindgen::to_value(&out).map_err(|e| type_error(&e.to_string()))
}

/// `stepS` is the spacing of the samples, 1 day by default, and `toleranceS` the
/// accuracy of the time of an event, 1 s by default.
#[wasm_bindgen(js_name = seasons, unchecked_return_type = "SeasonEvent[]")]
pub fn seasons(
    start_unix_us: js_sys::BigInt,
    end_unix_us: js_sys::BigInt,
    step_s: Option<f64>,
    tolerance_s: Option<f64>,
) -> Result<JsValue, JsValue> {
    let start_unix_us = crate::error::i64_arg(start_unix_us, "startUnixUs")?;
    let end_unix_us = crate::error::i64_arg(end_unix_us, "endUnixUs")?;

    seasons_with_source(
        EphemerisSource::Analytic,
        start_unix_us,
        end_unix_us,
        step_s,
        tolerance_s,
    )
}

/// `stepS` is the spacing of the samples, 1 day by default, and `toleranceS` the
/// accuracy of the time of an event, 1 s by default.
#[wasm_bindgen(js_name = seasonsSpk, unchecked_return_type = "SeasonEvent[]")]
pub fn seasons_spk(
    spk: &Spk,
    start_unix_us: js_sys::BigInt,
    end_unix_us: js_sys::BigInt,
    step_s: Option<f64>,
    tolerance_s: Option<f64>,
) -> Result<JsValue, JsValue> {
    let start_unix_us = crate::error::i64_arg(start_unix_us, "startUnixUs")?;
    let end_unix_us = crate::error::i64_arg(end_unix_us, "endUnixUs")?;

    seasons_with_source(
        source_spk(spk),
        start_unix_us,
        end_unix_us,
        step_s,
        tolerance_s,
    )
}

fn moon_phases_with_source(
    source: EphemerisSource<'_>,
    start_unix_us: i64,
    end_unix_us: i64,
    step_s: Option<f64>,
    tolerance_s: Option<f64>,
) -> Result<JsValue, JsValue> {
    let events = core_moon_phases(
        source,
        instant("startUnixUs", start_unix_us)?,
        instant("endUnixUs", end_unix_us)?,
        step_s.unwrap_or(DEFAULT_STEP_SECONDS),
        tolerance_s.unwrap_or(DEFAULT_TIME_TOLERANCE_SECONDS),
    )
    .map_err(almanac_error)?;
    let out: Vec<TimedKindJs> = events
        .into_iter()
        .map(|event| TimedKindJs {
            time_unix_us: event.time.unix_microseconds(),
            kind: phase_label(event.kind),
        })
        .collect();
    serde_wasm_bindgen::to_value(&out).map_err(|e| type_error(&e.to_string()))
}

/// `stepS` is the spacing of the samples, 1 day by default, and `toleranceS` the
/// accuracy of the time of an event, 1 s by default.
#[wasm_bindgen(js_name = moonPhases, unchecked_return_type = "MoonPhaseEvent[]")]
pub fn moon_phases(
    start_unix_us: js_sys::BigInt,
    end_unix_us: js_sys::BigInt,
    step_s: Option<f64>,
    tolerance_s: Option<f64>,
) -> Result<JsValue, JsValue> {
    let start_unix_us = crate::error::i64_arg(start_unix_us, "startUnixUs")?;
    let end_unix_us = crate::error::i64_arg(end_unix_us, "endUnixUs")?;

    moon_phases_with_source(
        EphemerisSource::Analytic,
        start_unix_us,
        end_unix_us,
        step_s,
        tolerance_s,
    )
}

/// `stepS` is the spacing of the samples, 1 day by default, and `toleranceS` the
/// accuracy of the time of an event, 1 s by default.
#[wasm_bindgen(js_name = moonPhasesSpk, unchecked_return_type = "MoonPhaseEvent[]")]
pub fn moon_phases_spk(
    spk: &Spk,
    start_unix_us: js_sys::BigInt,
    end_unix_us: js_sys::BigInt,
    step_s: Option<f64>,
    tolerance_s: Option<f64>,
) -> Result<JsValue, JsValue> {
    let start_unix_us = crate::error::i64_arg(start_unix_us, "startUnixUs")?;
    let end_unix_us = crate::error::i64_arg(end_unix_us, "endUnixUs")?;

    moon_phases_with_source(
        source_spk(spk),
        start_unix_us,
        end_unix_us,
        step_s,
        tolerance_s,
    )
}

/// `stepS` is the spacing of the samples, 1 day by default, and `toleranceS` the
/// accuracy of the time of an event, 1 s by default.
#[wasm_bindgen(js_name = planetaryEvents, unchecked_return_type = "PlanetaryEvent[]")]
pub fn planetary_events(
    spk: &Spk,
    planet: &str,
    kind: &str,
    start_unix_us: js_sys::BigInt,
    end_unix_us: js_sys::BigInt,
    step_s: Option<f64>,
    tolerance_s: Option<f64>,
) -> Result<JsValue, JsValue> {
    let start_unix_us = crate::error::i64_arg(start_unix_us, "startUnixUs")?;
    let end_unix_us = crate::error::i64_arg(end_unix_us, "endUnixUs")?;

    let planet = parse_planet(planet)?;
    let kind = parse_planet_event_kind(kind)?;
    let events = core_planetary_events(
        source_spk(spk),
        planet,
        kind,
        instant("startUnixUs", start_unix_us)?,
        instant("endUnixUs", end_unix_us)?,
        step_s.unwrap_or(DEFAULT_STEP_SECONDS),
        tolerance_s.unwrap_or(DEFAULT_TIME_TOLERANCE_SECONDS),
    )
    .map_err(almanac_error)?;
    let out: Vec<PlanetaryEventJs> = events
        .into_iter()
        .map(|event| PlanetaryEventJs {
            time_unix_us: event.time.unix_microseconds(),
            planet: planet_label(event.planet),
            kind: planetary_kind_label(event.kind),
            elongation_deg: event.elongation_deg,
        })
        .collect();
    serde_wasm_bindgen::to_value(&out).map_err(|e| type_error(&e.to_string()))
}

fn parse_transit_body(value: &str) -> Result<TransitBody, JsValue> {
    match value {
        "sun" => Ok(TransitBody::Sun),
        "moon" => Ok(TransitBody::Moon),
        other => parse_planet(other).map(TransitBody::Planet),
    }
}

fn transits_with_source(
    source: EphemerisSource<'_>,
    body: &str,
    station: JsValue,
    start_unix_us: i64,
    end_unix_us: i64,
    step_s: Option<f64>,
    tolerance_s: Option<f64>,
) -> Result<JsValue, JsValue> {
    let station: StationInput = crate::decode::from_value(station)
        .map_err(|e| type_error(&format!("invalid station: {e}")))?;
    let events = core_meridian_transits(
        source,
        parse_transit_body(body)?,
        &station.to_core(),
        instant("startUnixUs", start_unix_us)?,
        instant("endUnixUs", end_unix_us)?,
        step_s.unwrap_or(DEFAULT_TRANSIT_STEP_SECONDS),
        tolerance_s.unwrap_or(DEFAULT_TIME_TOLERANCE_SECONDS),
    )
    .map_err(almanac_error)?;
    let out: Vec<TransitEventJs> = events
        .into_iter()
        .map(|event| TransitEventJs {
            time_unix_us: event.time.unix_microseconds(),
            kind: culmination_label(event.kind),
            altitude_deg: event.altitude_deg,
        })
        .collect();
    serde_wasm_bindgen::to_value(&out).map_err(|e| type_error(&e.to_string()))
}

#[allow(clippy::too_many_arguments)]
fn transits_with_source_validity(
    source: EphemerisSource<'_>,
    body: &str,
    station: JsValue,
    start_unix_us: i64,
    end_unix_us: i64,
    step_s: Option<f64>,
    tolerance_s: Option<f64>,
    ut1: Option<String>,
) -> Result<JsValue, JsValue> {
    let station: StationInput = crate::decode::from_value(station)
        .map_err(|e| type_error(&format!("invalid station: {e}")))?;
    let validated = core_meridian_transits_with_validity(
        source,
        parse_transit_body(body)?,
        &station.to_core(),
        instant("startUnixUs", start_unix_us)?,
        instant("endUnixUs", end_unix_us)?,
        step_s.unwrap_or(DEFAULT_TRANSIT_STEP_SECONDS),
        tolerance_s.unwrap_or(DEFAULT_TIME_TOLERANCE_SECONDS),
        ut1_validity(ut1)?,
    )
    .map_err(almanac_error)?;
    let out: Vec<TransitEventJs> = validated
        .value
        .into_iter()
        .map(|event| TransitEventJs {
            time_unix_us: event.time.unix_microseconds(),
            kind: culmination_label(event.kind),
            altitude_deg: event.altitude_deg,
        })
        .collect();
    let value = serde_wasm_bindgen::to_value(&out).map_err(|e| type_error(&e.to_string()))?;
    validated_object(&value, validated.degraded)
}

/// [`meridianTransits`] under a UT1 validity policy: `"strict"` (the default)
/// refuses a window reaching past the UT1 table, `"permissive"` accepts it.
/// Returns `{ value, ut1Degraded }` with `value` the transit events.
///
/// `stepS` is the spacing of the samples, 1800 s by default, and `toleranceS` the
/// accuracy of the time of an event, 1 s by default.
#[wasm_bindgen(
    js_name = meridianTransitsWithValidity,
    unchecked_return_type = "Ut1Validated<MeridianTransitEvent[]>"
)]
#[allow(clippy::too_many_arguments)]
pub fn meridian_transits_with_validity(
    body: &str,
    #[wasm_bindgen(unchecked_param_type = "ObserveStation")] station: JsValue,
    start_unix_us: js_sys::BigInt,
    end_unix_us: js_sys::BigInt,
    step_s: Option<f64>,
    tolerance_s: Option<f64>,
    ut1: Option<String>,
) -> Result<JsValue, JsValue> {
    let start_unix_us = crate::error::i64_arg(start_unix_us, "startUnixUs")?;
    let end_unix_us = crate::error::i64_arg(end_unix_us, "endUnixUs")?;

    transits_with_source_validity(
        EphemerisSource::Analytic,
        body,
        station,
        start_unix_us,
        end_unix_us,
        step_s,
        tolerance_s,
        ut1,
    )
}

/// [`meridianTransitsSpk`] under a UT1 validity policy, as
/// [`meridianTransitsWithValidity`].
///
/// `stepS` is the spacing of the samples, 1800 s by default, and `toleranceS` the
/// accuracy of the time of an event, 1 s by default.
#[wasm_bindgen(
    js_name = meridianTransitsSpkWithValidity,
    unchecked_return_type = "Ut1Validated<MeridianTransitEvent[]>"
)]
#[allow(clippy::too_many_arguments)]
pub fn meridian_transits_spk_with_validity(
    spk: &Spk,
    body: &str,
    #[wasm_bindgen(unchecked_param_type = "ObserveStation")] station: JsValue,
    start_unix_us: js_sys::BigInt,
    end_unix_us: js_sys::BigInt,
    step_s: Option<f64>,
    tolerance_s: Option<f64>,
    ut1: Option<String>,
) -> Result<JsValue, JsValue> {
    let start_unix_us = crate::error::i64_arg(start_unix_us, "startUnixUs")?;
    let end_unix_us = crate::error::i64_arg(end_unix_us, "endUnixUs")?;

    transits_with_source_validity(
        source_spk(spk),
        body,
        station,
        start_unix_us,
        end_unix_us,
        step_s,
        tolerance_s,
        ut1,
    )
}

/// `stepS` is the spacing of the samples, 1800 s by default, and `toleranceS` the
/// accuracy of the time of an event, 1 s by default.
#[wasm_bindgen(js_name = meridianTransits, unchecked_return_type = "MeridianTransitEvent[]")]
pub fn meridian_transits(
    body: &str,
    #[wasm_bindgen(unchecked_param_type = "ObserveStation")] station: JsValue,
    start_unix_us: js_sys::BigInt,
    end_unix_us: js_sys::BigInt,
    step_s: Option<f64>,
    tolerance_s: Option<f64>,
) -> Result<JsValue, JsValue> {
    let start_unix_us = crate::error::i64_arg(start_unix_us, "startUnixUs")?;
    let end_unix_us = crate::error::i64_arg(end_unix_us, "endUnixUs")?;

    transits_with_source(
        EphemerisSource::Analytic,
        body,
        station,
        start_unix_us,
        end_unix_us,
        step_s,
        tolerance_s,
    )
}

/// `stepS` is the spacing of the samples, 1800 s by default, and `toleranceS` the
/// accuracy of the time of an event, 1 s by default.
#[wasm_bindgen(js_name = meridianTransitsSpk, unchecked_return_type = "MeridianTransitEvent[]")]
pub fn meridian_transits_spk(
    spk: &Spk,
    body: &str,
    #[wasm_bindgen(unchecked_param_type = "ObserveStation")] station: JsValue,
    start_unix_us: js_sys::BigInt,
    end_unix_us: js_sys::BigInt,
    step_s: Option<f64>,
    tolerance_s: Option<f64>,
) -> Result<JsValue, JsValue> {
    let start_unix_us = crate::error::i64_arg(start_unix_us, "startUnixUs")?;
    let end_unix_us = crate::error::i64_arg(end_unix_us, "endUnixUs")?;

    transits_with_source(
        source_spk(spk),
        body,
        station,
        start_unix_us,
        end_unix_us,
        step_s,
        tolerance_s,
    )
}

fn eclipses_with_source(
    source: EphemerisSource<'_>,
    start_unix_us: i64,
    end_unix_us: i64,
    step_s: Option<f64>,
    tolerance_s: Option<f64>,
) -> Result<JsValue, JsValue> {
    let events = core_lunar_solar_eclipses(
        source,
        instant("startUnixUs", start_unix_us)?,
        instant("endUnixUs", end_unix_us)?,
        step_s.unwrap_or(DEFAULT_STEP_SECONDS),
        tolerance_s.unwrap_or(DEFAULT_TIME_TOLERANCE_SECONDS),
    )
    .map_err(almanac_error)?;
    let out: Vec<EclipseEventJs> = events
        .into_iter()
        .map(|event| EclipseEventJs {
            time_maximum_unix_us: event.time_maximum.unix_microseconds(),
            kind: eclipse_label(event.kind),
            magnitude: event.magnitude,
            moon_latitude_deg: event.moon_latitude_deg,
            gamma: event.gamma,
            uncertain: event.uncertain,
        })
        .collect();
    serde_wasm_bindgen::to_value(&out).map_err(|e| type_error(&e.to_string()))
}

/// `stepS` is the spacing of the samples, 1 day by default, and `toleranceS` the
/// accuracy of the time of an event, 1 s by default.
#[wasm_bindgen(js_name = lunarSolarEclipses, unchecked_return_type = "LunarSolarEclipseEvent[]")]
pub fn lunar_solar_eclipses(
    start_unix_us: js_sys::BigInt,
    end_unix_us: js_sys::BigInt,
    step_s: Option<f64>,
    tolerance_s: Option<f64>,
) -> Result<JsValue, JsValue> {
    let start_unix_us = crate::error::i64_arg(start_unix_us, "startUnixUs")?;
    let end_unix_us = crate::error::i64_arg(end_unix_us, "endUnixUs")?;

    eclipses_with_source(
        EphemerisSource::Analytic,
        start_unix_us,
        end_unix_us,
        step_s,
        tolerance_s,
    )
}

/// `stepS` is the spacing of the samples, 1 day by default, and `toleranceS` the
/// accuracy of the time of an event, 1 s by default.
#[wasm_bindgen(js_name = lunarSolarEclipsesSpk, unchecked_return_type = "LunarSolarEclipseEvent[]")]
pub fn lunar_solar_eclipses_spk(
    spk: &Spk,
    start_unix_us: js_sys::BigInt,
    end_unix_us: js_sys::BigInt,
    step_s: Option<f64>,
    tolerance_s: Option<f64>,
) -> Result<JsValue, JsValue> {
    let start_unix_us = crate::error::i64_arg(start_unix_us, "startUnixUs")?;
    let end_unix_us = crate::error::i64_arg(end_unix_us, "endUnixUs")?;

    eclipses_with_source(
        source_spk(spk),
        start_unix_us,
        end_unix_us,
        step_s,
        tolerance_s,
    )
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SplitJdJs {
    jd_whole: f64,
    fraction: f64,
}

impl From<JulianDateSplit> for SplitJdJs {
    fn from(jd: JulianDateSplit) -> Self {
        Self {
            jd_whole: jd.jd_whole,
            fraction: jd.fraction,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TimedKindJdJs {
    time: SplitJdJs,
    scale: u32,
    scale_label: &'static str,
    kind: Label,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct EclipseEventJdJs {
    time_maximum: SplitJdJs,
    scale: u32,
    scale_label: &'static str,
    kind: Label,
    magnitude: f64,
    moon_latitude_deg: f64,
    gamma: f64,
    uncertain: bool,
}

fn parse_split_jd(value: JsValue, name: &str) -> Result<JulianDateSplit, JsValue> {
    if crate::decode::is_array(&value)? || value.is_instance_of::<js_sys::Float64Array>() {
        let pair: Vec<f64> = crate::decode::from_value(value)
            .map_err(|e| type_error(&format!("invalid {name}: {e}")))?;
        if pair.len() != 2 {
            return Err(type_error(&format!(
                "{name} array must have length 2 as [jdWhole, fraction], got {}",
                pair.len()
            )));
        }
        return Ok(carry_split_jd(pair[0], pair[1]));
    }
    if !value.is_object() || value.is_null() {
        return Err(type_error(&format!(
            "{name} must be {{ jdWhole, fraction }}, [jdWhole, fraction], or a JulianDate"
        )));
    }
    if let Ok(ptr) = js_sys::Reflect::get(&value, &JsValue::from_str("__wbg_ptr")) {
        if let Some(raw_ptr) = ptr.as_f64() {
            if raw_ptr == 0.0 {
                return Err(type_error(&format!("{name} handle has been freed")));
            }
            reject_unknown_keys(&value, name, &[])?;
            let whole = js_sys::Reflect::get(&value, &JsValue::from_str("whole"))?
                .as_f64()
                .ok_or_else(|| type_error(&format!("{name} must be a JulianDate handle")))?;
            let fraction = js_sys::Reflect::get(&value, &JsValue::from_str("fraction"))?
                .as_f64()
                .ok_or_else(|| type_error(&format!("{name} must be a JulianDate handle")))?;
            return Ok(carry_split_jd(whole, fraction));
        }
    }
    reject_unknown_keys(&value, name, &["jdWhole", "fraction"])?;
    let jd_whole = js_sys::Reflect::get(&value, &JsValue::from_str("jdWhole"))?
        .as_f64()
        .ok_or_else(|| type_error(&format!("{name}.jdWhole must be a number")))?;
    let fraction = js_sys::Reflect::get(&value, &JsValue::from_str("fraction"))?
        .as_f64()
        .ok_or_else(|| type_error(&format!("{name}.fraction must be a number")))?;
    Ok(carry_split_jd(jd_whole, fraction))
}

fn seasons_jd_with_source(
    source: EphemerisSource<'_>,
    scale: f64,
    start: JsValue,
    end: JsValue,
    step_s: Option<f64>,
    tolerance_s: Option<f64>,
) -> Result<JsValue, JsValue> {
    let scale = parse_almanac_time_scale(scale)?;
    let start = parse_split_jd(start, "start")?;
    let end = parse_split_jd(end, "end")?;
    let events = core_seasons_jd(
        source,
        scale,
        start,
        end,
        step_s.unwrap_or(DEFAULT_STEP_SECONDS),
        tolerance_s.unwrap_or(DEFAULT_TIME_TOLERANCE_SECONDS),
    )
    .map_err(almanac_error)?;
    let out: Vec<TimedKindJdJs> = events
        .into_iter()
        .map(|event| TimedKindJdJs {
            time: SplitJdJs::from(event.time),
            scale: AlmanacTimeScale::from(event.scale) as u32,
            scale_label: almanac_scale_str(event.scale),
            kind: season_label(event.kind),
        })
        .collect();
    to_plain_js(&out, "SeasonEventJd[]")
}

/// Find seasonal equinoxes and solstices over a split-Julian-date window in TT or TDB.
///
/// The analytic Sun and Moon series cover two centuries on each side of
/// J2000.0, TT Julian dates 2378495.0 to 2524595.0. A window that reaches
/// beyond them throws an `Error`; use the SPK variant for it.
///
/// `stepS` is the spacing of the samples, 1 day by default, and `toleranceS` the
/// accuracy of the time of an event, 1 s by default.
#[wasm_bindgen(js_name = seasonsJd, unchecked_return_type = "SeasonEventJd[]")]
pub fn seasons_jd(
    #[wasm_bindgen(unchecked_param_type = "AlmanacTimeScale")] scale: f64,
    #[wasm_bindgen(unchecked_param_type = "AlmanacSplitJdInput")] start: JsValue,
    #[wasm_bindgen(unchecked_param_type = "AlmanacSplitJdInput")] end: JsValue,
    step_s: Option<f64>,
    tolerance_s: Option<f64>,
) -> Result<JsValue, JsValue> {
    seasons_jd_with_source(
        EphemerisSource::Analytic,
        scale,
        start,
        end,
        step_s,
        tolerance_s,
    )
}

/// SPK-backed variant of [`seasonsJd`].
///
/// `stepS` is the spacing of the samples, 1 day by default, and `toleranceS` the
/// accuracy of the time of an event, 1 s by default.
#[wasm_bindgen(js_name = seasonsSpkJd, unchecked_return_type = "SeasonEventJd[]")]
pub fn seasons_spk_jd(
    spk: &Spk,
    #[wasm_bindgen(unchecked_param_type = "AlmanacTimeScale")] scale: f64,
    #[wasm_bindgen(unchecked_param_type = "AlmanacSplitJdInput")] start: JsValue,
    #[wasm_bindgen(unchecked_param_type = "AlmanacSplitJdInput")] end: JsValue,
    step_s: Option<f64>,
    tolerance_s: Option<f64>,
) -> Result<JsValue, JsValue> {
    seasons_jd_with_source(source_spk(spk), scale, start, end, step_s, tolerance_s)
}

fn moon_phases_jd_with_source(
    source: EphemerisSource<'_>,
    scale: f64,
    start: JsValue,
    end: JsValue,
    step_s: Option<f64>,
    tolerance_s: Option<f64>,
) -> Result<JsValue, JsValue> {
    let scale = parse_almanac_time_scale(scale)?;
    let start = parse_split_jd(start, "start")?;
    let end = parse_split_jd(end, "end")?;
    let events = core_moon_phases_jd(
        source,
        scale,
        start,
        end,
        step_s.unwrap_or(DEFAULT_STEP_SECONDS),
        tolerance_s.unwrap_or(DEFAULT_TIME_TOLERANCE_SECONDS),
    )
    .map_err(almanac_error)?;
    let out: Vec<TimedKindJdJs> = events
        .into_iter()
        .map(|event| TimedKindJdJs {
            time: SplitJdJs::from(event.time),
            scale: AlmanacTimeScale::from(event.scale) as u32,
            scale_label: almanac_scale_str(event.scale),
            kind: phase_label(event.kind),
        })
        .collect();
    to_plain_js(&out, "MoonPhaseEventJd[]")
}

/// Find principal lunar phases over a split-Julian-date window in TT or TDB.
///
/// The analytic Sun and Moon series cover two centuries on each side of
/// J2000.0, TT Julian dates 2378495.0 to 2524595.0. A window that reaches
/// beyond them throws an `Error`; use the SPK variant for it.
///
/// `stepS` is the spacing of the samples, 1 day by default, and `toleranceS` the
/// accuracy of the time of an event, 1 s by default.
#[wasm_bindgen(js_name = moonPhasesJd, unchecked_return_type = "MoonPhaseEventJd[]")]
pub fn moon_phases_jd(
    #[wasm_bindgen(unchecked_param_type = "AlmanacTimeScale")] scale: f64,
    #[wasm_bindgen(unchecked_param_type = "AlmanacSplitJdInput")] start: JsValue,
    #[wasm_bindgen(unchecked_param_type = "AlmanacSplitJdInput")] end: JsValue,
    step_s: Option<f64>,
    tolerance_s: Option<f64>,
) -> Result<JsValue, JsValue> {
    moon_phases_jd_with_source(
        EphemerisSource::Analytic,
        scale,
        start,
        end,
        step_s,
        tolerance_s,
    )
}

/// SPK-backed variant of [`moonPhasesJd`].
///
/// `stepS` is the spacing of the samples, 1 day by default, and `toleranceS` the
/// accuracy of the time of an event, 1 s by default.
#[wasm_bindgen(js_name = moonPhasesSpkJd, unchecked_return_type = "MoonPhaseEventJd[]")]
pub fn moon_phases_spk_jd(
    spk: &Spk,
    #[wasm_bindgen(unchecked_param_type = "AlmanacTimeScale")] scale: f64,
    #[wasm_bindgen(unchecked_param_type = "AlmanacSplitJdInput")] start: JsValue,
    #[wasm_bindgen(unchecked_param_type = "AlmanacSplitJdInput")] end: JsValue,
    step_s: Option<f64>,
    tolerance_s: Option<f64>,
) -> Result<JsValue, JsValue> {
    moon_phases_jd_with_source(source_spk(spk), scale, start, end, step_s, tolerance_s)
}

/// The phase angle of the Moon at a unix-microsecond UTC instant, degrees on `[0, 360)`:
/// ecliptic longitude of the Moon less that of the Sun, 0 at new Moon and 180 at full Moon.
/// Without an SPK the time has to lie in the two centuries on each side of J2000.0.
#[wasm_bindgen(js_name = moonPhaseDeg)]
pub fn moon_phase_deg(epoch_unix_us: js_sys::BigInt) -> Result<f64, JsValue> {
    moon_phase_with_source(EphemerisSource::Analytic, epoch_unix_us)
}

/// SPK-backed variant of [`moonPhaseDeg`].
#[wasm_bindgen(js_name = moonPhaseDegSpk)]
pub fn moon_phase_deg_spk(spk: &Spk, epoch_unix_us: js_sys::BigInt) -> Result<f64, JsValue> {
    moon_phase_with_source(source_spk(spk), epoch_unix_us)
}

fn moon_phase_with_source(
    source: EphemerisSource<'_>,
    epoch_unix_us: js_sys::BigInt,
) -> Result<f64, JsValue> {
    let epoch_unix_us = crate::error::i64_arg(epoch_unix_us, "epochUnixUs")?;
    core_moon_phase_deg(source, utc_instant("epochUnixUs", epoch_unix_us)?).map_err(almanac_error)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct EclipticLonLatJs {
    longitude_deg: f64,
    latitude_deg: f64,
}

/// The ecliptic longitude and latitude of date, degrees, of a geocentric position in metres
/// on the true equator and equinox of date, as from `apparentGeocentric`.
#[wasm_bindgen(js_name = geocentricEcliptic, unchecked_return_type = "EclipticLonLat")]
pub fn geocentric_ecliptic(
    #[wasm_bindgen(js_name = positionTrueOfDateM)] position_true_of_date_m: &[f64],
    #[wasm_bindgen(unchecked_param_type = "EpochInput")] epoch: &JsValue,
) -> Result<JsValue, JsValue> {
    let position = crate::marshal::vec3("positionTrueOfDateM", position_true_of_date_m)?;
    let ecliptic =
        sidereon_core::astro::almanac::geocentric_ecliptic(position, &epoch_arg(epoch, "epoch")?)
            .map_err(almanac_error)?;
    to_plain_js(
        &EclipticLonLatJs {
            longitude_deg: ecliptic.longitude_deg,
            latitude_deg: ecliptic.latitude_deg,
        },
        "ecliptic coordinates",
    )
}

fn apparent_with_source(
    source: EphemerisSource<'_>,
    naif_id: f64,
    epoch: &JsValue,
) -> Result<Vec<f64>, JsValue> {
    let naif_id = crate::error::i32_arg(naif_id, "naifId")?;
    apparent::apparent_geocentric(naif_id, &epoch_arg(epoch, "epoch")?, source)
        .map(|position| position.to_vec())
        .map_err(almanac_error)
}

/// The geocentric apparent position of the Sun (NAIF id 10) or the Moon (301), `[x, y, z]`
/// in metres on the true equator and equinox of date. Other bodies need an SPK.
#[wasm_bindgen(js_name = apparentGeocentric)]
pub fn apparent_geocentric(
    naif_id: f64,
    #[wasm_bindgen(unchecked_param_type = "EpochInput")] epoch: &JsValue,
) -> Result<Vec<f64>, JsValue> {
    apparent_with_source(EphemerisSource::Analytic, naif_id, epoch)
}

/// SPK-backed variant of [`apparentGeocentric`], for every body of the kernel.
#[wasm_bindgen(js_name = apparentGeocentricSpk)]
pub fn apparent_geocentric_spk(
    spk: &Spk,
    naif_id: f64,
    #[wasm_bindgen(unchecked_param_type = "EpochInput")] epoch: &JsValue,
) -> Result<Vec<f64>, JsValue> {
    apparent_with_source(source_spk(spk), naif_id, epoch)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TopocentricApparentJs {
    right_ascension_deg: f64,
    declination_deg: f64,
    distance_km: f64,
    hour_angle_deg: f64,
    altitude_deg: f64,
}

fn topocentric_with_source(
    source: EphemerisSource<'_>,
    naif_id: f64,
    [latitude_deg, longitude_deg, altitude_km]: [f64; 3],
    epoch: &JsValue,
) -> Result<JsValue, JsValue> {
    let naif_id = crate::error::i32_arg(naif_id, "naifId")?;
    let station = GeodeticStationKm {
        latitude_deg,
        longitude_deg,
        altitude_km,
    };
    let place =
        apparent::topocentric_apparent(naif_id, &station, &epoch_arg(epoch, "epoch")?, source)
            .map_err(almanac_error)?;
    to_plain_js(
        &TopocentricApparentJs {
            right_ascension_deg: place.radec.right_ascension_deg,
            declination_deg: place.radec.declination_deg,
            distance_km: place.radec.distance_km,
            hour_angle_deg: place.hour_angle_deg,
            altitude_deg: place.altitude_deg,
        },
        "an apparent place",
    )
}

/// The apparent place of the Sun (NAIF id 10) or the Moon (301) from a station, without
/// refraction. Other bodies need an SPK.
#[wasm_bindgen(js_name = topocentricApparent, unchecked_return_type = "TopocentricApparent")]
pub fn topocentric_apparent(
    naif_id: f64,
    latitude_deg: f64,
    longitude_deg: f64,
    altitude_km: f64,
    #[wasm_bindgen(unchecked_param_type = "EpochInput")] epoch: &JsValue,
) -> Result<JsValue, JsValue> {
    let station = [latitude_deg, longitude_deg, altitude_km];
    topocentric_with_source(EphemerisSource::Analytic, naif_id, station, epoch)
}

/// SPK-backed variant of [`topocentricApparent`], for every body of the kernel.
#[wasm_bindgen(js_name = topocentricApparentSpk, unchecked_return_type = "TopocentricApparent")]
pub fn topocentric_apparent_spk(
    spk: &Spk,
    naif_id: f64,
    latitude_deg: f64,
    longitude_deg: f64,
    altitude_km: f64,
    #[wasm_bindgen(unchecked_param_type = "EpochInput")] epoch: &JsValue,
) -> Result<JsValue, JsValue> {
    let station = [latitude_deg, longitude_deg, altitude_km];
    topocentric_with_source(source_spk(spk), naif_id, station, epoch)
}

/// Continuous Moon phase angle (`wrap360(L_moon - L_sun)`, degrees) at a split
/// Julian date in TT or TDB.
///
/// The analytic Sun and Moon series cover two centuries on each side of
/// J2000.0, TT Julian dates 2378495.0 to 2524595.0. A date beyond them throws
/// an `Error`; use the SPK variant for it.
#[wasm_bindgen(js_name = moonPhaseDegJd)]
pub fn moon_phase_deg_jd(
    #[wasm_bindgen(unchecked_param_type = "AlmanacTimeScale")] scale: f64,
    #[wasm_bindgen(unchecked_param_type = "AlmanacSplitJdInput")] at: JsValue,
) -> Result<f64, JsValue> {
    let scale = parse_almanac_time_scale(scale)?;
    let at = parse_split_jd(at, "at")?;
    core_moon_phase_deg_jd(EphemerisSource::Analytic, scale, at).map_err(almanac_error)
}

/// SPK-backed variant of [`moonPhaseDegJd`].
#[wasm_bindgen(js_name = moonPhaseDegSpkJd)]
pub fn moon_phase_deg_spk_jd(
    spk: &Spk,
    #[wasm_bindgen(unchecked_param_type = "AlmanacTimeScale")] scale: f64,
    #[wasm_bindgen(unchecked_param_type = "AlmanacSplitJdInput")] at: JsValue,
) -> Result<f64, JsValue> {
    let scale = parse_almanac_time_scale(scale)?;
    let at = parse_split_jd(at, "at")?;
    core_moon_phase_deg_jd(source_spk(spk), scale, at).map_err(almanac_error)
}

fn eclipses_jd_with_source(
    source: EphemerisSource<'_>,
    scale: f64,
    start: JsValue,
    end: JsValue,
    step_s: Option<f64>,
    tolerance_s: Option<f64>,
) -> Result<JsValue, JsValue> {
    let scale = parse_almanac_time_scale(scale)?;
    let start = parse_split_jd(start, "start")?;
    let end = parse_split_jd(end, "end")?;
    let events = core_lunar_solar_eclipses_jd(
        source,
        scale,
        start,
        end,
        step_s.unwrap_or(DEFAULT_STEP_SECONDS),
        tolerance_s.unwrap_or(DEFAULT_TIME_TOLERANCE_SECONDS),
    )
    .map_err(almanac_error)?;
    let out: Vec<EclipseEventJdJs> = events
        .into_iter()
        .map(|event| EclipseEventJdJs {
            time_maximum: SplitJdJs::from(event.time_maximum),
            scale: AlmanacTimeScale::from(event.scale) as u32,
            scale_label: almanac_scale_str(event.scale),
            kind: eclipse_label(event.kind),
            magnitude: event.magnitude,
            moon_latitude_deg: event.moon_latitude_deg,
            gamma: event.gamma,
            uncertain: event.uncertain,
        })
        .collect();
    to_plain_js(&out, "EclipseEventJd[]")
}

/// Find lunar and solar eclipses over a split-Julian-date window in TT or TDB.
///
/// The analytic Sun and Moon series cover two centuries on each side of
/// J2000.0, TT Julian dates 2378495.0 to 2524595.0. A window that reaches
/// beyond them throws an `Error`; use the SPK variant for it.
///
/// `stepS` is the spacing of the samples, 1 day by default, and `toleranceS` the
/// accuracy of the time of an event, 1 s by default.
#[wasm_bindgen(js_name = lunarSolarEclipsesJd, unchecked_return_type = "EclipseEventJd[]")]
pub fn lunar_solar_eclipses_jd(
    #[wasm_bindgen(unchecked_param_type = "AlmanacTimeScale")] scale: f64,
    #[wasm_bindgen(unchecked_param_type = "AlmanacSplitJdInput")] start: JsValue,
    #[wasm_bindgen(unchecked_param_type = "AlmanacSplitJdInput")] end: JsValue,
    step_s: Option<f64>,
    tolerance_s: Option<f64>,
) -> Result<JsValue, JsValue> {
    eclipses_jd_with_source(
        EphemerisSource::Analytic,
        scale,
        start,
        end,
        step_s,
        tolerance_s,
    )
}

/// SPK-backed variant of [`lunarSolarEclipsesJd`].
///
/// `stepS` is the spacing of the samples, 1 day by default, and `toleranceS` the
/// accuracy of the time of an event, 1 s by default.
#[wasm_bindgen(js_name = lunarSolarEclipsesSpkJd, unchecked_return_type = "EclipseEventJd[]")]
pub fn lunar_solar_eclipses_spk_jd(
    spk: &Spk,
    #[wasm_bindgen(unchecked_param_type = "AlmanacTimeScale")] scale: f64,
    #[wasm_bindgen(unchecked_param_type = "AlmanacSplitJdInput")] start: JsValue,
    #[wasm_bindgen(unchecked_param_type = "AlmanacSplitJdInput")] end: JsValue,
    step_s: Option<f64>,
    tolerance_s: Option<f64>,
) -> Result<JsValue, JsValue> {
    eclipses_jd_with_source(source_spk(spk), scale, start, end, step_s, tolerance_s)
}
