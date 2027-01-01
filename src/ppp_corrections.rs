//! Static-arc PPP correction precompute binding.
//!
//! Thin marshaling over [`sidereon_core::ppp_corrections`]: for a precise-orbit
//! arc and a fixed receiver, precompute the per-epoch solid-earth tide, solid-earth
//! pole tide, and ocean tide loading displacements, the per-satellite carrier-phase
//! wind-up, and the satellite antenna PCO/PCV projection. No tide, wind-up, or
//! antenna algebra lives here; the numbers are exactly what `sidereon-core`
//! produces. The pole tide and ocean loading need caller-supplied data the engine
//! does not embed (IERS polar motion; the per-station Bos-Scherneck / HARDISP BLQ
//! block), supplied through the options object exactly like the Python/Elixir
//! interfaces.

use std::str::FromStr;

use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

use sidereon_core::bias::ClockReferenceObservables;
use sidereon_core::positioning::EphemerisSource;
use sidereon_core::ppp_corrections::{
    build_with_validity_and_tide_constants, CivilDateTime, CodeBiasOptions, OceanLoadingBlq,
    PoleTideOptions, PppCorrectionEpoch, PppCorrectionObservation, PppCorrectionsError,
    PppCorrectionsOptions, SatelliteAntenna, SatelliteAntennaFrequency, SatelliteAntennaOptions,
    NUM_OCEAN_CONSTITUENTS,
};
use sidereon_core::{GnssSatelliteId, GnssSystem};

use crate::bias::{clone_bias_set_from_js, BiasSet};
use crate::error::{
    engine_error, error_with_detail, range_error, reject_unknown_keys, stated, type_error,
};
use crate::marshal::vec3_finite;
use crate::sp3::Sp3;
use crate::tides::StationTideConstants;

/// Preserve the core failure's complete typed cause while retaining the old
/// JavaScript Error versus RangeError class and message.
pub(crate) fn ppp_err(err: PppCorrectionsError) -> JsValue {
    let message = err.to_string();
    let name = match &err {
        PppCorrectionsError::InvalidInput { .. }
        | PppCorrectionsError::WindupFrequency { .. }
        | PppCorrectionsError::SatelliteAntennaFrequency { .. }
        | PppCorrectionsError::CodeBiasObservable { .. } => "RangeError",
        PppCorrectionsError::Epoch { .. }
        | PppCorrectionsError::Tide { .. }
        | PppCorrectionsError::PoleTide { .. }
        | PppCorrectionsError::OceanLoading { .. }
        | PppCorrectionsError::Bias { .. } => "Error",
    };
    error_with_detail(name, &message, &ppp_error_detail(&err))
}

fn ppp_error_detail(err: &PppCorrectionsError) -> serde_json::Value {
    use sidereon_core::astro::time::CoverageError;
    use PppCorrectionsError as Error;

    let message = err.to_string();
    match err {
        Error::InvalidInput { field, reason } => serde_json::json!({
            "family": "PppCorrectionsError", "kind": "INVALID_INPUT",
            "field": field, "reason": reason, "message": message,
        }),
        Error::Epoch {
            epoch_index,
            source,
        } => {
            let cause = match source {
                CoverageError::InvalidInput { field, kind } => serde_json::json!({
                    "kind": "INVALID_INPUT", "field": field,
                    "reason": crate::tides::time_input_kind(kind),
                }),
                CoverageError::OutsideCoverage(reason) => serde_json::json!({
                    "kind": "OUTSIDE_COVERAGE",
                    "reason": crate::tides::degrade_reason(*reason),
                }),
            };
            serde_json::json!({
                "family": "PppCorrectionsError", "kind": "EPOCH",
                "epochIndex": epoch_index, "cause": cause, "message": message,
            })
        }
        Error::Tide {
            epoch_index,
            source,
        } => serde_json::json!({
            "family": "PppCorrectionsError", "kind": "TIDE",
            "epochIndex": epoch_index, "cause": crate::tides::tide_error_json(source),
            "message": message,
        }),
        Error::PoleTide {
            epoch_index,
            source,
        } => serde_json::json!({
            "family": "PppCorrectionsError", "kind": "POLE_TIDE",
            "epochIndex": epoch_index, "cause": crate::tides::tide_error_json(source),
            "message": message,
        }),
        Error::OceanLoading {
            epoch_index,
            source,
        } => serde_json::json!({
            "family": "PppCorrectionsError", "kind": "OCEAN_LOADING",
            "epochIndex": epoch_index, "cause": crate::tides::tide_error_json(source),
            "message": message,
        }),
        Error::WindupFrequency {
            epoch_index,
            sat,
            field,
            reason,
        } => serde_json::json!({
            "family": "PppCorrectionsError", "kind": "WINDUP_FREQUENCY",
            "epochIndex": epoch_index, "satellite": sat.to_string(),
            "field": field, "reason": reason, "message": message,
        }),
        Error::SatelliteAntennaFrequency { field, reason } => serde_json::json!({
            "family": "PppCorrectionsError", "kind": "SATELLITE_ANTENNA_FREQUENCY",
            "field": field, "reason": reason, "message": message,
        }),
        Error::Bias { source } => serde_json::json!({
            "family": "PppCorrectionsError", "kind": "BIAS",
            "cause": crate::bias::bias_error_payload(source), "message": message,
        }),
        Error::CodeBiasObservable {
            epoch_index,
            sat,
            field,
            reason,
        } => serde_json::json!({
            "family": "PppCorrectionsError", "kind": "CODE_BIAS_OBSERVABLE",
            "epochIndex": epoch_index, "satellite": sat.to_string(),
            "field": field, "reason": reason, "message": message,
        }),
    }
}

// --- input objects ----------------------------------------------------------

/// Civil UTC date/time `{ year, month, day, hour, minute, second }`.
#[derive(Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
struct CivilInput {
    year: i32,
    month: u8,
    day: u8,
    hour: u8,
    minute: u8,
    second: f64,
}

impl CivilInput {
    fn to_core(&self) -> CivilDateTime {
        CivilDateTime {
            year: self.year,
            month: self.month,
            day: self.day,
            hour: self.hour,
            minute: self.minute,
            second: self.second,
        }
    }
}

/// One satellite observation row (carrier frequencies) for the precompute.
#[derive(Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
struct ObservationInput {
    satellite_id: String,
    freq1_hz: f64,
    freq2_hz: f64,
    #[serde(default)]
    glonass_channel: Option<i8>,
}

impl ObservationInput {
    fn to_core(&self) -> Result<PppCorrectionObservation, JsValue> {
        Ok(PppCorrectionObservation {
            sat: parse_sat(&self.satellite_id)?,
            freq1_hz: self.freq1_hz,
            freq2_hz: self.freq2_hz,
            glonass_channel: self.glonass_channel,
        })
    }
}

/// One receiver epoch: civil date/time fields, the receive time as continuous
/// seconds since J2000, and the visible-satellite rows.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EpochInput {
    year: i32,
    month: u8,
    day: u8,
    hour: u8,
    minute: u8,
    second: f64,
    t_rx_j2000_s: f64,
    observations: Vec<ObservationInput>,
}

impl EpochInput {
    fn to_core(&self, index: usize, sp3: &Sp3) -> Result<PppCorrectionEpoch, JsValue> {
        let epoch = CivilDateTime {
            year: self.year,
            month: self.month,
            day: self.day,
            hour: self.hour,
            minute: self.minute,
            second: self.second,
        };
        crate::spp::check_ppp_civil(
            epoch,
            &format!("epochs[{index}]"),
            self.t_rx_j2000_s,
            sp3.inner.query_time_scale(),
        )?;
        Ok(PppCorrectionEpoch {
            epoch,
            t_rx_j2000_s: self.t_rx_j2000_s,
            observations: self
                .observations
                .iter()
                .map(ObservationInput::to_core)
                .collect::<Result<_, _>>()?,
        })
    }
}

/// Frequency-dependent satellite antenna calibration.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SatelliteAntennaFrequencyInput {
    label: String,
    #[serde(deserialize_with = "crate::exact::vec3")]
    pco_m: [f64; 3],
    /// `[nadirDeg, pcvM]` pairs.
    noazi_pcv_m: Vec<(f64, f64)>,
}

impl From<&SatelliteAntennaFrequencyInput> for SatelliteAntennaFrequency {
    fn from(f: &SatelliteAntennaFrequencyInput) -> Self {
        SatelliteAntennaFrequency {
            label: f.label.clone(),
            pco_m: f.pco_m,
            noazi_pcv_m: f.noazi_pcv_m.clone(),
        }
    }
}

/// One satellite's antenna block, selected by PRN and an optional validity window.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SatelliteAntennaInput {
    sat: String,
    #[serde(default)]
    valid_from: Option<CivilInput>,
    #[serde(default)]
    valid_until: Option<CivilInput>,
    frequencies: Vec<SatelliteAntennaFrequencyInput>,
}

impl SatelliteAntennaInput {
    fn to_core(&self) -> Result<SatelliteAntenna, JsValue> {
        Ok(SatelliteAntenna {
            sat: parse_sat(&self.sat)?,
            valid_from: self.valid_from.as_ref().map(CivilInput::to_core),
            valid_until: self.valid_until.as_ref().map(CivilInput::to_core),
            frequencies: self.frequencies.iter().map(Into::into).collect(),
        })
    }
}

/// Satellite-antenna correction options.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SatelliteAntennaOptionsInput {
    freq1_label: String,
    freq1_hz: f64,
    freq2_label: String,
    freq2_hz: f64,
    antennas: Vec<SatelliteAntennaInput>,
}

impl SatelliteAntennaOptionsInput {
    fn to_core(&self) -> Result<SatelliteAntennaOptions, JsValue> {
        Ok(SatelliteAntennaOptions::new(
            self.freq1_label.clone(),
            self.freq1_hz,
            self.freq2_label.clone(),
            self.freq2_hz,
            self.antennas
                .iter()
                .map(SatelliteAntennaInput::to_core)
                .collect::<Result<_, _>>()?,
        ))
    }
}

/// Solid-earth pole-tide options: the IERS polar motion of the date (arcsec).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PoleTideInput {
    xp_arcsec: f64,
    yp_arcsec: f64,
}

impl PoleTideInput {
    fn to_core(&self) -> Result<PoleTideOptions, JsValue> {
        if !self.xp_arcsec.is_finite() {
            return Err(range_error("poleTide.xpArcsec must be finite"));
        }
        if !self.yp_arcsec.is_finite() {
            return Err(range_error("poleTide.ypArcsec must be finite"));
        }
        Ok(PoleTideOptions::new(self.xp_arcsec, self.yp_arcsec))
    }
}

/// Per-station ocean-loading BLQ coefficients. `amplitudeM` (metres) and
/// `phaseDeg` (degrees, positive lag) are each a `3 x 11` nested array indexed
/// `[component][constituent]`: component order radial/up (0), tangential EW/west
/// (1), tangential NS/south (2); constituent order M2 S2 N2 K2 K1 O1 P1 Q1 Mf Mm
/// Ssa.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OceanLoadingInput {
    amplitude_m: Vec<Vec<f64>>,
    phase_deg: Vec<Vec<f64>>,
}

fn blq_rows(name: &str, rows: &[Vec<f64>]) -> Result<[[f64; NUM_OCEAN_CONSTITUENTS]; 3], JsValue> {
    if rows.len() != 3 {
        return Err(type_error(&format!(
            "{name} must have 3 component rows (radial, EW, NS), got {}",
            rows.len()
        )));
    }
    let mut out = [[0.0; NUM_OCEAN_CONSTITUENTS]; 3];
    for (i, row) in rows.iter().enumerate() {
        if row.len() != NUM_OCEAN_CONSTITUENTS {
            return Err(type_error(&format!(
                "{name} row {i} must have {NUM_OCEAN_CONSTITUENTS} constituents, got {}",
                row.len()
            )));
        }
        for (j, &value) in row.iter().enumerate() {
            if !value.is_finite() {
                return Err(range_error(&format!("{name}[{i}][{j}] must be finite")));
            }
        }
        out[i].copy_from_slice(row);
    }
    Ok(out)
}

impl OceanLoadingInput {
    fn to_core(&self) -> Result<OceanLoadingBlq, JsValue> {
        Ok(OceanLoadingBlq {
            amplitude_m: blq_rows("oceanLoading.amplitudeM", &self.amplitude_m)?,
            phase_deg: blq_rows("oceanLoading.phaseDeg", &self.phase_deg)?,
        })
    }
}

/// PPP correction precompute switches.
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct OptionsInput {
    solid_earth_tide: Option<bool>,
    phase_windup: bool,
    satellite_antenna: Option<SatelliteAntennaOptionsInput>,
    pole_tide: Option<PoleTideInput>,
    ocean_loading: Option<OceanLoadingInput>,
    /// UT1 validity policy of the tide evaluation: `"strict"` (the default)
    /// refuses an epoch outside the UT1 table, `"permissive"` accepts it and
    /// reports the departure in the result's `ut1Degraded`.
    ut1_validity: Option<String>,
    station_tide_constants: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SatObservablePairInput {
    sat: String,
    obs1: String,
    obs2: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SystemObservablePairInput {
    system: String,
    obs1: String,
    obs2: String,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct CodeBiasInput {
    used_observables_per_sat: Vec<SatObservablePairInput>,
    used_observables_default: Vec<SystemObservablePairInput>,
    clock_reference: Option<Vec<SystemObservablePairInput>>,
}

const CODE_BIAS_KEYS: &[&str] = &[
    "usedObservablesPerSat",
    "usedObservablesDefault",
    "clockReference",
];

const CODE_BIAS_OPTION_KEYS: &[&str] = &[
    "biasSet",
    "usedObservablesPerSat",
    "usedObservablesDefault",
    "clockReference",
];

const PPP_CORRECTION_OPTIONS_KEYS: &[&str] = &[
    "solidEarthTide",
    "phaseWindup",
    "satelliteAntenna",
    "poleTide",
    "oceanLoading",
    "ut1Validity",
    "stationTideConstants",
    "codeBias",
];

const PPP_LOOKUP_OPTIONS_KEYS: &[&str] = &[
    "solidEarthTide",
    "phaseWindup",
    "satelliteAntenna",
    "poleTide",
    "oceanLoading",
    "ut1Validity",
    "stationTideConstants",
    "codeBias",
    "codeBiasEnabled",
];

const PPP_BUILD_LOOKUP_OPTIONS_KEYS: &[&str] = &[
    "solidEarthTide",
    "phaseWindup",
    "satelliteAntenna",
    "poleTide",
    "oceanLoading",
    "codeBias",
];

fn validate_object_array_keys(
    container: &JsValue,
    prop: &str,
    entry_label: &str,
    known: &[&str],
) -> Result<(), JsValue> {
    let val = js_sys::Reflect::get(container, &JsValue::from_str(prop))?;
    if val.is_undefined() || val.is_null() {
        return Ok(());
    }
    if !crate::decode::is_array(&val)? {
        return Err(type_error(&format!("{prop} must be an array")));
    }
    let arr = crate::decode::array_from(&val)?;
    for i in 0..arr.length() {
        reject_unknown_keys(&arr.get(i), entry_label, known)?;
    }
    Ok(())
}

fn validate_code_bias_nested_keys(value: &JsValue) -> Result<(), JsValue> {
    validate_object_array_keys(
        value,
        "usedObservablesPerSat",
        "codeBias.usedObservablesPerSat entry",
        &["sat", "obs1", "obs2"],
    )?;
    validate_object_array_keys(
        value,
        "usedObservablesDefault",
        "codeBias.usedObservablesDefault entry",
        &["system", "obs1", "obs2"],
    )?;
    validate_object_array_keys(
        value,
        "clockReference",
        "codeBias.clockReference entry",
        &["system", "obs1", "obs2"],
    )?;
    Ok(())
}

fn validate_optional_subobject_keys(
    container: &JsValue,
    prop: &str,
    label: &str,
    known: &[&str],
) -> Result<Option<JsValue>, JsValue> {
    let val = js_sys::Reflect::get(container, &JsValue::from_str(prop))?;
    if val.is_undefined() || val.is_null() {
        return Ok(None);
    }
    reject_unknown_keys(&val, label, known)?;
    Ok(Some(val))
}

fn validate_ppp_nested_option_keys(options: &JsValue) -> Result<(), JsValue> {
    validate_optional_subobject_keys(
        options,
        "poleTide",
        "poleTide options",
        &["xpArcsec", "ypArcsec"],
    )?;
    validate_optional_subobject_keys(
        options,
        "oceanLoading",
        "oceanLoading options",
        &["amplitudeM", "phaseDeg"],
    )?;
    if let Some(ant_opts) = validate_optional_subobject_keys(
        options,
        "satelliteAntenna",
        "satelliteAntenna options",
        &["freq1Label", "freq1Hz", "freq2Label", "freq2Hz", "antennas"],
    )? {
        let antennas = js_sys::Reflect::get(&ant_opts, &JsValue::from_str("antennas"))?;
        if !antennas.is_undefined() && !antennas.is_null() && crate::decode::is_array(&antennas)? {
            let arr = crate::decode::array_from(&antennas)?;
            for i in 0..arr.length() {
                let ant = arr.get(i);
                reject_unknown_keys(
                    &ant,
                    "satelliteAntenna.antennas entry",
                    &["sat", "validFrom", "validUntil", "frequencies"],
                )?;
                for civil_prop in ["validFrom", "validUntil"] {
                    validate_optional_subobject_keys(
                        &ant,
                        civil_prop,
                        "civil date-time",
                        &["year", "month", "day", "hour", "minute", "second"],
                    )?;
                }
                validate_object_array_keys(
                    &ant,
                    "frequencies",
                    "satelliteAntenna frequency",
                    &["label", "pcoM", "noaziPcvM"],
                )?;
            }
        }
    }
    Ok(())
}

fn parse_system(value: &str) -> Result<GnssSystem, JsValue> {
    match value {
        "gps" => Ok(GnssSystem::Gps),
        "glonass" => Ok(GnssSystem::Glonass),
        "galileo" => Ok(GnssSystem::Galileo),
        "beidou" => Ok(GnssSystem::BeiDou),
        "qzss" => Ok(GnssSystem::Qzss),
        "navic" => Ok(GnssSystem::Navic),
        "sbas" => Ok(GnssSystem::Sbas),
        other => Err(type_error(&format!("invalid GNSS system label {other:?}"))),
    }
}

impl CodeBiasInput {
    fn to_core(&self, bias_set: sidereon_core::bias::BiasSet) -> Result<CodeBiasOptions, JsValue> {
        let options = CodeBiasOptions::new(bias_set)
            .with_used_observables_per_sat(
                self.used_observables_per_sat
                    .iter()
                    .map(|entry| {
                        Ok((
                            parse_sat(&entry.sat)?,
                            (entry.obs1.clone(), entry.obs2.clone()),
                        ))
                    })
                    .collect::<Result<_, JsValue>>()?,
            )
            .with_used_observables_default(
                self.used_observables_default
                    .iter()
                    .map(|entry| {
                        Ok((
                            parse_system(&entry.system)?,
                            (entry.obs1.clone(), entry.obs2.clone()),
                        ))
                    })
                    .collect::<Result<_, JsValue>>()?,
            )
            .with_clock_reference(match &self.clock_reference {
                None => None,
                Some(entries) => Some(ClockReferenceObservables {
                    per_system: entries
                        .iter()
                        .map(|entry| {
                            Ok((
                                parse_system(&entry.system)?,
                                (entry.obs1.clone(), entry.obs2.clone()),
                            ))
                        })
                        .collect::<Result<_, JsValue>>()?,
                }),
            });
        Ok(options)
    }
}

pub(crate) fn parse_explicit_code_bias(
    bias_set: &BiasSet,
    code_bias: JsValue,
) -> Result<CodeBiasOptions, JsValue> {
    reject_unknown_keys(&code_bias, "codeBias options", CODE_BIAS_KEYS)?;
    validate_code_bias_nested_keys(&code_bias)?;
    let input: CodeBiasInput = crate::decode::part_from_value(code_bias)
        .map_err(|e| type_error(&format!("invalid code-bias options: {e}")))?;
    input.to_core(bias_set.core())
}

fn parse_code_bias_option(value: &JsValue) -> Result<CodeBiasOptions, JsValue> {
    reject_unknown_keys(value, "codeBias options", CODE_BIAS_OPTION_KEYS)?;
    validate_code_bias_nested_keys(value)?;
    let bias_set_val = js_sys::Reflect::get(value, &JsValue::from_str("biasSet"))?;
    let bias_set = clone_bias_set_from_js(&bias_set_val)?;
    let input: CodeBiasInput = crate::decode::part_from_value(value.clone())
        .map_err(|e| type_error(&format!("invalid code-bias options: {e}")))?;
    input.to_core(bias_set)
}

#[derive(Copy, Clone, Eq, PartialEq)]
pub(crate) enum PppOptionsMode {
    Precompute,
    PrecomputeWithExplicitCodeBias,
    BuildLookup,
    BuildLookupWithExplicitCodeBias,
    FromCorrections,
}

pub(crate) struct ParsedPppOptions {
    pub(crate) core: PppCorrectionsOptions,
    pub(crate) ut1_validity: Option<String>,
    pub(crate) station_tide_constants: Option<u32>,
    pub(crate) code_bias_enabled: Option<bool>,
}

pub(crate) fn parse_ppp_options(
    options: &JsValue,
    mode: PppOptionsMode,
) -> Result<ParsedPppOptions, JsValue> {
    if options.is_undefined() || options.is_null() {
        return Ok(ParsedPppOptions {
            core: PppCorrectionsOptions::new(),
            ut1_validity: None,
            station_tide_constants: None,
            code_bias_enabled: None,
        });
    }
    let allowed = match mode {
        PppOptionsMode::Precompute | PppOptionsMode::PrecomputeWithExplicitCodeBias => {
            PPP_CORRECTION_OPTIONS_KEYS
        }
        PppOptionsMode::BuildLookup | PppOptionsMode::BuildLookupWithExplicitCodeBias => {
            PPP_BUILD_LOOKUP_OPTIONS_KEYS
        }
        PppOptionsMode::FromCorrections => PPP_LOOKUP_OPTIONS_KEYS,
    };
    reject_unknown_keys(options, "PPP correction options", allowed)?;
    validate_ppp_nested_option_keys(options)?;

    let code_bias_val = js_sys::Reflect::get(options, &JsValue::from_str("codeBias"))?;
    let has_code_bias = !(code_bias_val.is_undefined() || code_bias_val.is_null());
    if has_code_bias
        && matches!(
            mode,
            PppOptionsMode::PrecomputeWithExplicitCodeBias
                | PppOptionsMode::BuildLookupWithExplicitCodeBias
        )
    {
        return Err(type_error(
            "pass codeBias either via options.codeBias or via the explicit biasSet and codeBias arguments, not both",
        ));
    }

    let code_bias_enabled = if mode == PppOptionsMode::FromCorrections {
        let enabled_val = js_sys::Reflect::get(options, &JsValue::from_str("codeBiasEnabled"))?;
        if enabled_val.is_undefined() || enabled_val.is_null() {
            None
        } else {
            let flag = enabled_val
                .as_bool()
                .ok_or_else(|| type_error("codeBiasEnabled must be a boolean"))?;
            Some(flag)
        }
    } else {
        None
    };

    if has_code_bias && code_bias_enabled.is_some() {
        return Err(type_error(
            "specify either codeBias or codeBiasEnabled, not both",
        ));
    }

    let code_bias = if has_code_bias {
        Some(parse_code_bias_option(&code_bias_val)?)
    } else {
        None
    };

    let opts: OptionsInput = crate::decode::part_from_value(options.clone())
        .map_err(|e| type_error(&format!("invalid PPP correction options: {e}")))?;
    if mode == PppOptionsMode::FromCorrections {
        let _ = crate::error::ut1_validity(opts.ut1_validity.clone())?;
        let _ = station_tide_constants_from_input(opts.station_tide_constants)?;
    }
    crate::error::reject_correction_data(
        "solidEarthTide",
        opts.solid_earth_tide,
        opts.solid_earth_tide == Some(true),
        &[stated(
            "stationTideConstants",
            opts.station_tide_constants
                .map(|_| station_tide_constants_from_input(opts.station_tide_constants))
                .transpose()?,
            &[sidereon_core::tides::StationTideConstants::default()],
        )],
    )?;
    let mut core = opts.to_core()?;
    core.code_bias = code_bias;
    Ok(ParsedPppOptions {
        core,
        ut1_validity: opts.ut1_validity,
        station_tide_constants: opts.station_tide_constants,
        code_bias_enabled,
    })
}

impl OptionsInput {
    fn to_core(&self) -> Result<PppCorrectionsOptions, JsValue> {
        let options = PppCorrectionsOptions::new()
            .with_solid_earth_tide(self.solid_earth_tide.unwrap_or(false))
            .with_pole_tide(
                self.pole_tide
                    .as_ref()
                    .map(PoleTideInput::to_core)
                    .transpose()?,
            )
            .with_ocean_loading(
                self.ocean_loading
                    .as_ref()
                    .map(OceanLoadingInput::to_core)
                    .transpose()?,
            )
            .with_phase_windup(self.phase_windup)
            .with_satellite_antenna(
                self.satellite_antenna
                    .as_ref()
                    .map(SatelliteAntennaOptionsInput::to_core)
                    .transpose()?,
            )
            .with_code_bias(None);
        Ok(options)
    }
}

fn station_tide_constants_from_input(
    value: Option<u32>,
) -> Result<sidereon_core::tides::StationTideConstants, JsValue> {
    match value {
        None => Ok(sidereon_core::tides::StationTideConstants::default()),
        Some(value) if value == StationTideConstants::Conventions as u32 => {
            Ok(sidereon_core::tides::StationTideConstants::Conventions)
        }
        Some(value) if value == StationTideConstants::IersRoutine as u32 => {
            Ok(sidereon_core::tides::StationTideConstants::IersRoutine)
        }
        Some(other) => Err(type_error(&format!(
            "stationTideConstants has unknown tag {other}"
        ))),
    }
}

fn parse_sat(token: &str) -> Result<GnssSatelliteId, JsValue> {
    GnssSatelliteId::from_str(token)
        .map_err(|_| type_error(&format!("invalid satellite token: {token}")))
}

// --- result objects ---------------------------------------------------------

/// `{ epochIndex, vectorM: [dx, dy, dz] }` (metres).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct EpochVectorJs {
    epoch_index: usize,
    vector_m: [f64; 3],
}

/// `{ sat, epochIndex, valueM }` (metres).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SatScalarJs {
    sat: String,
    epoch_index: usize,
    value_m: f64,
}

/// `{ sat, epochIndex, vectorM: [dx, dy, dz] }` (metres).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SatVectorJs {
    sat: String,
    epoch_index: usize,
    vector_m: [f64; 3],
}

/// The precomputed correction tables.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PppCorrectionsJs {
    tide: Vec<EpochVectorJs>,
    pole_tide: Vec<EpochVectorJs>,
    ocean_loading: Vec<EpochVectorJs>,
    windup_m: Vec<SatScalarJs>,
    sat_pco_ecef: Vec<SatVectorJs>,
    sat_pcv_m: Vec<SatScalarJs>,
    code_bias_m: Vec<SatScalarJs>,
    /// The first UT1 departure accepted under the `"permissive"` policy, or
    /// `null`.
    ut1_degraded: Option<&'static str>,
    /// Non-fatal findings of the build, each as the engine states it: an
    /// observation whose code bias could not be placed on the product's time
    /// scale, conflicting bias records, and the like.
    warnings: Vec<String>,
    /// Structured equivalent of the legacy warning strings, with every record
    /// reference and format diagnostic field retained.
    diagnostics: crate::nmea::DiagnosticsJs,
}

// --- entry point ------------------------------------------------------------

/// Precompute static PPP correction tables for a precise-orbit arc.
///
/// `epochs` is an array of `PppCorrectionEpoch` objects, `receiverEcefM` is the
/// fixed receiver position (`Float64Array` of length 3, metres), and `options`
/// selects which corrections to compute: `solidEarthTide` / `phaseWindup`
/// booleans, plus optional `satelliteAntenna` (a `PppSatelliteAntennaOptions`),
/// `poleTide` (a `PoleTideOptions`, the IERS polar motion of the date), and
/// `oceanLoading` (an `OceanLoadingBlq`, the station's BLQ block). `ut1Validity`
/// selects strict or permissive UT1 coverage handling, and
/// `stationTideConstants` selects the station-tide convention used by the core
/// (default `Conventions`). Returns a `PppCorrections` whose fields are keyed by
/// input epoch and whose `ut1Degraded` reports permissive coverage departures.
/// Throws a `TypeError` on malformed input and an `Error` on an invalid epoch or
/// a tide/coverage failure.
#[wasm_bindgen(js_name = pppCorrections)]
pub fn ppp_corrections(
    sp3: &Sp3,
    epochs: JsValue,
    receiver_ecef_m: &[f64],
    options: JsValue,
) -> Result<JsValue, JsValue> {
    let epochs: Vec<EpochInput> = crate::decode::from_value(epochs)
        .map_err(|e| type_error(&format!("invalid PPP correction epochs: {e}")))?;
    let parsed = parse_ppp_options(&options, PppOptionsMode::Precompute)?;

    let receiver = vec3_finite("receiverEcefM", receiver_ecef_m)?;
    let core_epochs: Vec<PppCorrectionEpoch> = epochs
        .iter()
        .enumerate()
        .map(|(index, epoch)| epoch.to_core(index, sp3))
        .collect::<Result<_, _>>()?;
    let mode = crate::error::ut1_validity(parsed.ut1_validity)?;
    let tide_constants = station_tide_constants_from_input(parsed.station_tide_constants)?;

    build_to_js(
        sp3,
        &core_epochs,
        receiver,
        parsed.core,
        mode,
        tide_constants,
    )
}

#[wasm_bindgen(js_name = pppCorrectionsWithCodeBias)]
pub fn ppp_corrections_with_code_bias(
    sp3: &Sp3,
    epochs: JsValue,
    receiver_ecef_m: &[f64],
    options: JsValue,
    bias_set: &BiasSet,
    code_bias: JsValue,
) -> Result<JsValue, JsValue> {
    let epochs: Vec<EpochInput> = crate::decode::from_value(epochs)
        .map_err(|e| type_error(&format!("invalid PPP correction epochs: {e}")))?;
    let mut parsed = parse_ppp_options(&options, PppOptionsMode::PrecomputeWithExplicitCodeBias)?;
    let code_bias = parse_explicit_code_bias(bias_set, code_bias)?;
    let receiver = vec3_finite("receiverEcefM", receiver_ecef_m)?;
    let core_epochs: Vec<PppCorrectionEpoch> = epochs
        .iter()
        .enumerate()
        .map(|(index, epoch)| epoch.to_core(index, sp3))
        .collect::<Result<_, _>>()?;
    let mode = crate::error::ut1_validity(parsed.ut1_validity)?;
    parsed.core.code_bias = Some(code_bias);
    let tide_constants = station_tide_constants_from_input(parsed.station_tide_constants)?;
    build_to_js(
        sp3,
        &core_epochs,
        receiver,
        parsed.core,
        mode,
        tide_constants,
    )
}

fn build_to_js(
    sp3: &Sp3,
    core_epochs: &[PppCorrectionEpoch],
    receiver: [f64; 3],
    core_options: PppCorrectionsOptions,
    mode: sidereon_core::astro::time::ValidityMode,
    tide_constants: sidereon_core::tides::StationTideConstants,
) -> Result<JsValue, JsValue> {
    let validated = build_with_validity_and_tide_constants(
        &sp3.inner,
        core_epochs,
        receiver,
        &core_options,
        mode,
        tide_constants,
    )
    .map_err(ppp_err)?;
    let corrections = validated.value;

    let out = PppCorrectionsJs {
        tide: corrections
            .tide
            .iter()
            .map(|c| EpochVectorJs {
                epoch_index: c.epoch_index,
                vector_m: c.vector_m,
            })
            .collect(),
        pole_tide: corrections
            .pole_tide
            .iter()
            .map(|c| EpochVectorJs {
                epoch_index: c.epoch_index,
                vector_m: c.vector_m,
            })
            .collect(),
        ocean_loading: corrections
            .ocean_loading
            .iter()
            .map(|c| EpochVectorJs {
                epoch_index: c.epoch_index,
                vector_m: c.vector_m,
            })
            .collect(),
        windup_m: corrections
            .windup_m
            .iter()
            .map(|c| SatScalarJs {
                sat: c.sat.to_string(),
                epoch_index: c.epoch_index,
                value_m: c.value_m,
            })
            .collect(),
        sat_pco_ecef: corrections
            .sat_pco_ecef
            .iter()
            .map(|c| SatVectorJs {
                sat: c.sat.to_string(),
                epoch_index: c.epoch_index,
                vector_m: c.vector_m,
            })
            .collect(),
        sat_pcv_m: corrections
            .sat_pcv_m
            .iter()
            .map(|c| SatScalarJs {
                sat: c.sat.to_string(),
                epoch_index: c.epoch_index,
                value_m: c.value_m,
            })
            .collect(),
        code_bias_m: corrections
            .code_bias_m
            .iter()
            .map(|c| SatScalarJs {
                sat: c.sat.to_string(),
                epoch_index: c.epoch_index,
                value_m: c.value_m,
            })
            .collect(),
        ut1_degraded: validated.degraded.map(crate::spp::degrade_reason_label),
        warnings: corrections
            .diagnostics
            .warnings
            .iter()
            .map(|warning| format!("{warning:?}"))
            .chain(
                corrections
                    .diagnostics
                    .skips
                    .iter()
                    .map(|skip| format!("{skip:?}")),
            )
            .collect(),
        diagnostics: crate::nmea::diagnostics_js(&corrections.diagnostics),
    };

    // `ut1Degraded` is documented and declared as `null` when no departure was
    // accepted, so `None` serializes as `null`, not `undefined`.
    out.serialize(
        &serde_wasm_bindgen::Serializer::new()
            .serialize_maps_as_objects(true)
            .serialize_missing_as_null(true),
    )
    .map_err(|e| engine_error(e.to_string()))
}

#[cfg(test)]
mod ppp_detail_tests {
    use super::ppp_error_detail;
    use serde_json::json;
    use sidereon_core::astro::time::{CoverageError, DegradeReason};
    use sidereon_core::bias::BiasError;
    use sidereon_core::ppp_corrections::PppCorrectionsError;
    use sidereon_core::tides::TideError;

    #[test]
    fn nested_epoch_tide_and_bias_causes_retain_typed_fields() {
        let epoch = PppCorrectionsError::Epoch {
            epoch_index: 2,
            source: CoverageError::OutsideCoverage(DegradeReason::BeforeCoverage),
        };
        let epoch_detail = ppp_error_detail(&epoch);
        assert_eq!(epoch_detail["kind"], "EPOCH");
        assert_eq!(epoch_detail["epochIndex"], 2);
        assert_eq!(
            epoch_detail["cause"],
            json!({
                "kind": "OUTSIDE_COVERAGE", "reason": "BEFORE_COVERAGE"
            })
        );

        let tide = PppCorrectionsError::Tide {
            epoch_index: 3,
            source: TideError::MissingInput {
                field: "polar motion",
            },
        };
        let tide_detail = ppp_error_detail(&tide);
        assert_eq!(tide_detail["kind"], "TIDE");
        assert_eq!(tide_detail["epochIndex"], 3);
        assert_eq!(tide_detail["cause"]["kind"], "MISSING_INPUT");
        assert_eq!(tide_detail["cause"]["field"], "polar motion");
        assert_eq!(
            tide_detail["cause"]["message"],
            "missing station displacement input polar motion"
        );

        let bias = PppCorrectionsError::Bias {
            source: BiasError::InvalidEpoch,
        };
        let bias_detail = ppp_error_detail(&bias);
        assert_eq!(bias_detail["kind"], "BIAS");
        assert_eq!(bias_detail["cause"], json!({"kind": "invalidEpoch"}));
        assert_eq!(
            bias_detail["message"],
            "code-bias correction failed: invalid bias epoch"
        );
    }
}
