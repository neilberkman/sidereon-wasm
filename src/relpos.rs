//! RTKLIB relative positioning with one persistent filter per baseline.

use serde::{Deserialize, Serialize};
use sidereon::rtk_filter as core;
use sidereon_core::astro::time::RtklibEpoch;
use wasm_bindgen::prelude::*;

use crate::error::{
    error_with_detail, index_arg, range_error, reject_unknown_keys, to_plain_js, type_error,
};
use crate::label::{lower_camel_variant, upper_snake_variant};
use crate::spp::parse_gnss_system;

fn relpos_error(error: core::RelposError) -> JsValue {
    use core::RelposError::*;
    let mut detail = serde_json::json!({ "kind": upper_snake_variant(&error) });
    match &error {
        InvalidOptions(reason) => detail["reason"] = (*reason).into(),
        UnknownSatellite { system, prn } | NonFiniteObservation { system, prn, .. } => {
            detail["system"] = system.letter().to_string().into();
            detail["prn"] = (*prn).into();
            if let NonFiniteObservation { receiver, .. } = &error {
                detail["receiver"] = lower_camel_variant(receiver).into_owned().into();
            }
        }
        RoverAngles { expected, found } => {
            detail["expected"] = (*expected).into();
            detail["found"] = (*found).into();
        }
        _ => {}
    }
    error_with_detail("RelposError", &error.to_string(), &detail)
}

/// Number of satellites in RTKLIB's full constellation table.
#[wasm_bindgen(js_name = rtklibMaxsat)]
pub fn rtklib_maxsat() -> usize {
    core::RTKLIB_MAXSAT
}

/// One-based satellite number for a RINEX system letter and RTKLIB PRN.
#[wasm_bindgen(js_name = rtklibSatelliteNumber)]
pub fn rtklib_satellite_number(system: &str, prn: f64) -> Result<Option<usize>, JsValue> {
    let system = parse_gnss_system(system)?;
    let prn = index_arg(prn, "prn")?;
    Ok(u16::try_from(prn)
        .ok()
        .and_then(|n| core::rtklib_satellite_number(system, n)))
}

/// Return the RINEX letter and PRN, or undefined for integers outside the table.
/// Non-integer or non-finite satellite numbers throw RangeError.
#[wasm_bindgen(js_name = rtklibSatelliteSystem, unchecked_return_type = "{ system: string; prn: number } | undefined")]
pub fn rtklib_satellite_system(sat: f64) -> Result<JsValue, JsValue> {
    if sat.fract() == 0.0 && !(1.0..=rtklib_maxsat() as f64).contains(&sat) {
        return Ok(JsValue::UNDEFINED);
    }
    match core::rtklib_satellite_system(index_arg(sat, "sat")?) {
        Some((system, prn)) => to_plain_js(
            &serde_json::json!({
                "system": system.letter().to_string(), "prn": prn
            }),
            "satellite",
        ),
        None => Ok(JsValue::UNDEFINED),
    }
}

// Keep the optional overrides and the reported defaults on one field list.
macro_rules! relpos_options {
    ($($name:ident, $setter:ident: $ty:ty),* $(,)?) => {
        #[derive(Serialize, Deserialize)]
        #[serde(rename_all = "camelCase", deny_unknown_fields)]
        struct Options {
            mode: Option<String>,
            systems: Option<Vec<String>>,
            ambiguity_mode: Option<String>,
            glonass_ambiguity_mode: Option<String>,
            $($name: Option<$ty>,)*
        }

        impl Options {
            fn defaults() -> Self {
                let d = core::RelposOptions::default();
                Self {
                    mode: Some(lower_camel_variant(&d.mode).into_owned()),
                    systems: Some(d.systems.iter().map(|s| s.letter().to_string()).collect()),
                    ambiguity_mode: Some(lower_camel_variant(&d.ambiguity_mode).into_owned()),
                    glonass_ambiguity_mode: Some(lower_camel_variant(&d.glonass_ambiguity_mode).into_owned()),
                    $($name: Some(d.$name),)*
                }
            }

            fn into_core(self) -> Result<core::RelposOptions, JsValue> {
                let mut options = core::RelposOptions::default();
                $(if let Some(value) = self.$name { options = options.$setter(value); })*
                if let Some(systems) = self.systems {
                    crate::error::refuse_empty("systems", systems.is_empty(), "the default systems")?;
                    options = options.with_systems(systems.iter().map(|s| parse_gnss_system(s)).collect::<Result<_, _>>()?);
                }
                if let Some(mode) = self.mode {
                    options = options.with_mode(match mode.as_str() {
                        "static" => core::RelposMode::Static,
                        "kinematic" => core::RelposMode::Kinematic,
                        _ => return Err(type_error("invalid RelposMode")),
                    });
                }
                if let Some(mode) = self.ambiguity_mode {
                    options = options.with_ambiguity_mode(match mode.as_str() {
                        "off" => core::RelposAmbiguityMode::Off,
                        "continuous" => core::RelposAmbiguityMode::Continuous,
                        "instantaneous" => core::RelposAmbiguityMode::Instantaneous,
                        "fixAndHold" => core::RelposAmbiguityMode::FixAndHold,
                        _ => return Err(type_error("invalid RelposAmbiguityMode")),
                    });
                }
                if let Some(mode) = self.glonass_ambiguity_mode {
                    options = options.with_glonass_ambiguity_mode(match mode.as_str() {
                        "off" => core::RelposGlonassAmbiguityMode::Off,
                        "on" => core::RelposGlonassAmbiguityMode::On,
                        "autocal" => core::RelposGlonassAmbiguityMode::Autocal,
                        "fixAndHold" => core::RelposGlonassAmbiguityMode::FixAndHold,
                        _ => return Err(type_error("invalid RelposGlonassAmbiguityMode")),
                    });
                }
                Ok(options)
            }
        }
    };
}

relpos_options! {
    dynamics, with_dynamics: bool,
    frequencies, with_frequencies: usize,
    elevation_mask_rad, with_elevation_mask_rad: f64,
    beidou_ambiguities, with_beidou_ambiguities: bool,
    ambiguity_filter, with_ambiguity_filter: bool,
    max_outage, with_max_outage: u32,
    min_lock, with_min_lock: i32,
    min_fix_satellites, with_min_fix_satellites: i32,
    min_hold_satellites, with_min_hold_satellites: i32,
    min_drop_satellites, with_min_drop_satellites: i32,
    min_fix, with_min_fix: i32,
    code_phase_ratio, with_code_phase_ratio: [f64; 3],
    phase_error_m, with_phase_error_m: f64,
    phase_error_elevation_m, with_phase_error_elevation_m: f64,
    phase_error_baseline_m, with_phase_error_baseline_m: f64,
    satellite_clock_stability, with_satellite_clock_stability: f64,
    initial_bias_std_cycles, with_initial_bias_std_cycles: f64,
    bias_process_noise, with_bias_process_noise: f64,
    ratio_threshold, with_ratio_threshold: f64,
    max_position_variance_m2, with_max_position_variance_m2: f64,
    min_ratio_threshold, with_min_ratio_threshold: f64,
    max_ratio_threshold, with_max_ratio_threshold: f64,
    ambiguity_elevation_mask_rad, with_ambiguity_elevation_mask_rad: f64,
    hold_elevation_mask_rad, with_hold_elevation_mask_rad: f64,
    slip_threshold_m, with_slip_threshold_m: f64,
    hold_variance_cycles2, with_hold_variance_cycles2: f64,
    max_age_s, with_max_age_s: f64,
    max_innovation_m, with_max_innovation_m: [f64; 2],
    iterations, with_iterations: usize,
    base_ecef_m, with_base_ecef_m: [f64; 3],
    solid_earth_tide, with_solid_earth_tide: bool,
    hydrostatic_troposphere, with_hydrostatic_troposphere: bool,
    antenna_offset_enu_m, with_antenna_offset_enu_m: [[[f64; 3]; 3]; 2],
    antenna_delta_enu_m, with_antenna_delta_enu_m: [[f64; 3]; 2],
}

fn time((whole, fraction): (i64, f64)) -> Result<RtklibEpoch, JsValue> {
    RtklibEpoch::new(whole, fraction)
        .ok_or_else(|| range_error("fractional second must be in [0, 1)"))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Receiver {
    Rover,
    Base,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Observation {
    system: String,
    prn: u16,
    receiver: Receiver,
    time: (i64, f64),
    codes: [u8; 3],
    lli: [u8; 3],
    frequency_hz: [f64; 3],
    carrier_phase_cycles: [f64; 3],
    pseudorange_m: [f64; 3],
    satellite_position_m: [f64; 3],
    satellite_clock_s: f64,
    ephemeris_variance_m2: f64,
    satellite_health: i32,
}

impl Observation {
    fn into_core(self) -> Result<core::RelposObservation, JsValue> {
        let receiver = match self.receiver {
            Receiver::Rover => core::RelposReceiver::Rover,
            Receiver::Base => core::RelposReceiver::Base,
        };
        let mut o = core::RelposObservation::new(
            parse_gnss_system(&self.system)?,
            self.prn,
            receiver,
            time(self.time)?,
        );
        o.codes = self.codes;
        o.lli = self.lli;
        o.frequency_hz = self.frequency_hz;
        o.carrier_phase_cycles = self.carrier_phase_cycles;
        o.pseudorange_m = self.pseudorange_m;
        o.satellite_position_m = self.satellite_position_m;
        o.satellite_clock_s = self.satellite_clock_s;
        o.ephemeris_variance_m2 = self.ephemeris_variance_m2;
        o.satellite_health = self.satellite_health;
        Ok(o)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RoverFix {
    solved: bool,
    time: (i64, f64),
    ecef_m: [f64; 3],
    status: Option<u8>,
    satellites: Option<u8>,
    ratio: Option<f32>,
    azimuth_elevation_rad: Vec<[f64; 2]>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Epoch {
    observations: Vec<Observation>,
    rover_fix: RoverFix,
}

impl Epoch {
    fn into_core(self) -> Result<core::RelposEpoch, JsValue> {
        let fix = self.rover_fix;
        let mut rover = core::RelposRoverFix::new(fix.solved, time(fix.time)?, fix.ecef_m);
        if let Some(status) = fix.status {
            rover.status = core::RelposStatus::from_rtklib_code(status)
                .ok_or_else(|| range_error("invalid RelposStatus"))?;
        }
        if let Some(count) = fix.satellites {
            rover.satellites = count;
        }
        if let Some(ratio) = fix.ratio {
            rover.ratio = ratio;
        }
        rover.azimuth_elevation_rad = fix.azimuth_elevation_rad;
        let observations = self
            .observations
            .into_iter()
            .map(Observation::into_core)
            .collect::<Result<_, _>>()?;
        Ok(core::RelposEpoch::new(observations, rover))
    }
}

// Fixed-size sequences consume only the requested prefix during deserialization.
// Check every dimension, including each antenna offset and rover angle pair.
fn check_row(row: &JsValue, field: &str, dimensions: &[u32]) -> Result<(), JsValue> {
    let length = js_sys::Reflect::get(row, &"length".into())?.as_f64();
    if length != Some(f64::from(dimensions[0])) {
        return Err(type_error(&format!(
            "{field} must have length {}",
            dimensions[0]
        )));
    }
    if dimensions.len() > 1 {
        for item in crate::decode::array_from(row)? {
            check_row(&item, field, &dimensions[1..])?;
        }
    }
    Ok(())
}

fn check_dimensions(value: &JsValue, field: &str, dimensions: &[u32]) -> Result<(), JsValue> {
    let array = js_sys::Reflect::get(value, &field.into())?;
    if array.is_null() || array.is_undefined() {
        return Ok(());
    }
    check_row(&array, field, dimensions)
}

fn check_options(value: &JsValue) -> Result<(), JsValue> {
    let Ok(serde_json::Value::Object(defaults)) = serde_json::to_value(Options::defaults()) else {
        return Err(crate::error::engine_error("invalid RelposOptions defaults"));
    };
    let fields: Vec<_> = defaults.keys().map(String::as_str).collect();
    reject_unknown_keys(value, "RelposOptions", &fields)?;
    check_dimensions(value, "baseEcefM", &[3])?;
    check_dimensions(value, "codePhaseRatio", &[3])?;
    check_dimensions(value, "maxInnovationM", &[2])?;
    check_dimensions(value, "antennaDeltaEnuM", &[2, 3])?;
    check_dimensions(value, "antennaOffsetEnuM", &[2, 3, 3])
}

fn check_epoch(value: &JsValue) -> Result<(), JsValue> {
    reject_unknown_keys(value, "RelposEpoch", &["observations", "roverFix"])?;
    let fix = js_sys::Reflect::get(value, &"roverFix".into())?;
    reject_unknown_keys(
        &fix,
        "RelposRoverFix",
        &[
            "solved",
            "time",
            "ecefM",
            "status",
            "satellites",
            "ratio",
            "azimuthElevationRad",
        ],
    )?;
    check_dimensions(&fix, "time", &[2])?;
    check_dimensions(&fix, "ecefM", &[3])?;
    let angles = js_sys::Reflect::get(&fix, &"azimuthElevationRad".into())?;
    let rows = js_sys::Reflect::get(value, &"observations".into())?;
    let expected = "azimuthElevationRad and observations must be arrays";
    let angles = crate::decode::array(&angles, expected)?;
    let rows = crate::decode::array(&rows, expected)?;
    for index in 0..angles.length()? {
        let pair = angles.get(index)?;
        check_row(&pair, "azimuthElevationRad", &[2])?;
    }
    for index in 0..rows.length()? {
        let row = rows.get(index)?;
        reject_unknown_keys(
            &row,
            "RelposObservation",
            &[
                "system",
                "prn",
                "receiver",
                "time",
                "codes",
                "lli",
                "frequencyHz",
                "carrierPhaseCycles",
                "pseudorangeM",
                "satellitePositionM",
                "satelliteClockS",
                "ephemerisVarianceM2",
                "satelliteHealth",
            ],
        )?;
        check_dimensions(&row, "time", &[2])?;
        for field in [
            "codes",
            "lli",
            "frequencyHz",
            "carrierPhaseCycles",
            "pseudorangeM",
            "satellitePositionM",
        ] {
            check_dimensions(&row, field, &[3])?;
        }
    }
    Ok(())
}

/// Solution codes reported by RTKLIB.
#[wasm_bindgen]
#[non_exhaustive]
pub enum RelposStatus {
    None = 0,
    Fixed = 1,
    Float = 2,
    Differential = 4,
    Single = 5,
}

/// Relative positioning filter for one rover and base.
#[wasm_bindgen]
pub struct RtklibRelpos(core::RtklibRelpos);

#[wasm_bindgen]
impl RtklibRelpos {
    /// The defaults of RTKLIB, except that receiver dynamics are off and GLONASS
    /// ambiguities stay float.
    #[wasm_bindgen(js_name = defaultOptions, unchecked_return_type = "Stated<RelposOptions>")]
    pub fn default_options() -> Result<JsValue, JsValue> {
        to_plain_js(&Options::defaults(), "RelposOptions")
    }

    /// `dynamics: true` and the GLONASS ambiguity modes that the filter lacks throw.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_param_type = "RelposOptions")] options: JsValue,
    ) -> Result<Self, JsValue> {
        check_options(&options)?;
        let input: Options = crate::decode::from_value(options)
            .map_err(|e| type_error(&format!("invalid RelposOptions: {e}")))?;
        core::RtklibRelpos::new(input.into_core()?)
            .map(Self)
            .map_err(relpos_error)
    }

    /// Process rover observations followed by base observations, each in satellite order.
    pub fn update(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "RelposEpoch")] epoch: JsValue,
    ) -> Result<bool, JsValue> {
        check_epoch(&epoch)?;
        let input: Epoch = crate::decode::from_value(epoch)
            .map_err(|e| type_error(&format!("invalid RelposEpoch: {e}")))?;
        self.0.update(&input.into_core()?).map_err(relpos_error)
    }

    #[wasm_bindgen(getter)]
    pub fn state(&self) -> Vec<f64> {
        self.0.state().to_vec()
    }

    /// Column-major float covariance.
    #[wasm_bindgen(getter)]
    pub fn covariance(&self) -> Vec<f64> {
        self.0.covariance().to_vec()
    }

    #[wasm_bindgen(getter, js_name = fixedState)]
    pub fn fixed_state(&self) -> Vec<f64> {
        self.0.fixed_state().to_vec()
    }

    #[wasm_bindgen(getter, js_name = fixedCovariance)]
    pub fn fixed_covariance(&self) -> Vec<f64> {
        self.0.fixed_covariance().to_vec()
    }

    #[wasm_bindgen(getter, js_name = positionEcefM)]
    pub fn position_ecef_m(&self) -> Vec<f64> {
        self.0.position_ecef_m().to_vec()
    }

    #[wasm_bindgen(getter, js_name = baseEcefM)]
    pub fn base_ecef_m(&self) -> Vec<f64> {
        self.0.base_ecef_m().to_vec()
    }

    #[wasm_bindgen(getter, unchecked_return_type = "RelposStatus")]
    pub fn status(&self) -> u8 {
        self.0.status().rtklib_code()
    }

    #[wasm_bindgen(getter)]
    pub fn satellites(&self) -> u8 {
        self.0.satellites()
    }

    #[wasm_bindgen(getter)]
    pub fn ratio(&self) -> f32 {
        self.0.ratio()
    }

    #[wasm_bindgen(getter, js_name = fixCount)]
    pub fn fix_count(&self) -> i32 {
        self.0.fix_count()
    }

    #[wasm_bindgen(getter, js_name = relativeEpochs)]
    pub fn relative_epochs(&self) -> u64 {
        self.0.relative_epochs()
    }

    /// Satellite numbers start at one and carrier slots start at zero.
    #[wasm_bindgen(js_name = validSatellite)]
    pub fn valid_satellite(&self, sat: f64, frequency: f64) -> Result<bool, JsValue> {
        Ok(self
            .0
            .valid_satellite(index_arg(sat, "sat")?, index_arg(frequency, "frequency")?))
    }
}

#[wasm_bindgen(typescript_custom_section)]
const RELPOS_TYPES: &str = r#"
export type RelposMode = "static" | "kinematic";
export type RelposAmbiguityMode = "off" | "continuous" | "instantaneous" | "fixAndHold";
export type RelposGlonassAmbiguityMode = "off" | "on" | "autocal" | "fixAndHold";
export type RelposReceiver = "rover" | "base";
type RelposTriple = [number, number, number];
type RelposOffsets = [RelposTriple, RelposTriple, RelposTriple];
export interface RelposOptions {
    mode?: RelposMode | null;
    /** Without it the systems of the default options are used. An empty list is refused. */
    systems?: string[] | null;
    dynamics?: boolean | null;
    frequencies?: number | null;
    elevationMaskRad?: number | null;
    ambiguityMode?: RelposAmbiguityMode | null;
    glonassAmbiguityMode?: RelposGlonassAmbiguityMode | null;
    beidouAmbiguities?: boolean | null;
    ambiguityFilter?: boolean | null;
    maxOutage?: number | null;
    minLock?: number | null;
    minFixSatellites?: number | null;
    minHoldSatellites?: number | null;
    minDropSatellites?: number | null;
    minFix?: number | null;
    codePhaseRatio?: RelposTriple | null;
    phaseErrorM?: number | null;
    phaseErrorElevationM?: number | null;
    phaseErrorBaselineM?: number | null;
    satelliteClockStability?: number | null;
    initialBiasStdCycles?: number | null;
    biasProcessNoise?: number | null;
    ratioThreshold?: number | null;
    maxPositionVarianceM2?: number | null;
    minRatioThreshold?: number | null;
    maxRatioThreshold?: number | null;
    ambiguityElevationMaskRad?: number | null;
    holdElevationMaskRad?: number | null;
    slipThresholdM?: number | null;
    holdVarianceCycles2?: number | null;
    maxAgeS?: number | null;
    maxInnovationM?: [number, number] | null;
    iterations?: number | null;
    baseEcefM?: RelposTriple | null;
    solidEarthTide?: boolean | null;
    hydrostaticTroposphere?: boolean | null;
    antennaOffsetEnuM?: [RelposOffsets, RelposOffsets] | null;
    antennaDeltaEnuM?: [RelposTriple, RelposTriple] | null;
}
export interface RelposObservation {
    system: string;
    prn: number;
    receiver: RelposReceiver;
    /** GPST as returned by RtklibEpoch.parts(). */
    time: [bigint, number];
    codes: RelposTriple;
    lli: RelposTriple;
    frequencyHz: RelposTriple;
    carrierPhaseCycles: RelposTriple;
    pseudorangeM: RelposTriple;
    satellitePositionM: RelposTriple;
    satelliteClockS: number;
    ephemerisVarianceM2: number;
    satelliteHealth: number;
}
export interface RelposRoverFix {
    solved: boolean;
    time: [bigint, number];
    ecefM: RelposTriple;
    status?: RelposStatus | null;
    satellites?: number | null;
    ratio?: number | null;
    azimuthElevationRad: [number, number][];
}
export interface RelposEpoch {
    observations: RelposObservation[];
    roverFix: RelposRoverFix;
}
export type RelposErrorDetail =
    | { kind: "INVALID_OPTIONS"; reason: string }
    | { kind: "UNKNOWN_SATELLITE"; system: string; prn: number }
    | { kind: "OBSERVATION_ORDER" }
    | { kind: "ROVER_ANGLES"; expected: number; found: number }
    | { kind: "NON_FINITE_OBSERVATION"; system: string; prn: number; receiver: RelposReceiver }
    | { kind: "NON_FINITE_ROVER_FIX" | "NON_FINITE_STATE" };
"#;
