//! Shared decoding for numerical force-model request objects.
//!
//! This module contains no exported WASM surface. It turns the binding's serde
//! request payloads into `sidereon-core` propagator and force-model types so
//! propagation and orbit determination accept the same selectors.

use serde::Deserialize;
use wasm_bindgen::prelude::*;

use sidereon_core::astro::constants::{J2_EARTH, MU_EARTH, RE_EARTH};
use sidereon_core::astro::forces::{
    DragForce as CoreDragForce, DragParameters, EarthRadiationPressure, SchwarzschildRelativity,
    SolarRadiationPressure, SolidEarthPoleTideGravity, SolidEarthTideGravity, SpaceWeather,
    SphericalHarmonicGravityConfig, ThirdBodyBodies, ThirdBodyGravity, TideSystem,
    ZonalCoefficients, ZonalDegrees, ZonalGravity,
};
use sidereon_core::astro::propagator::{
    ForceModelComponents, ForceModelKind, IntegrationMethod as CoreIntegrationMethod,
    IntegratorKind, IntegratorOptions,
};

use crate::error::{engine_error, index_arg, range_error, reject_unknown_keys, type_error};

/// Explicit integration methods.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum IntegrationMethod {
    /// Fixed-step classical Runge-Kutta 4.
    RungeKutta4,
    /// Adaptive Dormand-Prince 5(4).
    DormandPrince54,
    /// Adaptive Dormand-Prince 8(5,3) with automatic initial step selection.
    DormandPrince853,
}

impl From<IntegrationMethod> for CoreIntegrationMethod {
    fn from(value: IntegrationMethod) -> Self {
        match value {
            IntegrationMethod::RungeKutta4 => Self::RungeKutta4,
            IntegrationMethod::DormandPrince54 => Self::DormandPrince54,
            IntegrationMethod::DormandPrince853 => Self::DormandPrince853,
        }
    }
}

impl TryFrom<CoreIntegrationMethod> for IntegrationMethod {
    type Error = JsValue;

    fn try_from(value: CoreIntegrationMethod) -> Result<Self, JsValue> {
        match value {
            CoreIntegrationMethod::RungeKutta4 => Ok(Self::RungeKutta4),
            CoreIntegrationMethod::DormandPrince54 => Ok(Self::DormandPrince54),
            CoreIntegrationMethod::DormandPrince853 => Ok(Self::DormandPrince853),
            _ => Err(range_error("unsupported IntegrationMethod value")),
        }
    }
}

/// Automatic integrator selection through `IntegratorOptions.integrationSelector`.
#[wasm_bindgen]
#[non_exhaustive]
pub enum IntegrationSelector {
    /// Select the propagation or estimation method for the entry point.
    Automatic = 3,
}

pub(crate) fn parse_integration_method(value: f64) -> Result<CoreIntegrationMethod, JsValue> {
    const VALUES: [CoreIntegrationMethod; 4] = [
        CoreIntegrationMethod::RungeKutta4,
        CoreIntegrationMethod::DormandPrince54,
        CoreIntegrationMethod::DormandPrince853,
        CoreIntegrationMethod::Automatic,
    ];
    VALUES
        .get(index_arg(value, "method")?)
        .copied()
        .ok_or_else(|| range_error("method must be an IntegrationMethod value"))
}

const DEFAULT_SPHERICAL_HARMONIC_DEGREE: u16 = 8;

#[derive(Clone, Deserialize)]
#[serde(untagged)]
pub(crate) enum ForceModelInput {
    Label(String),
    Object(Box<ForceModelObject>),
}

#[derive(Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct ForceModelObject {
    kind: Option<String>,
    two_body: Option<bool>,
    two_body_mu_km3_s2: Option<f64>,
    mu_km3_s2: Option<f64>,
    re_km: Option<f64>,
    j2: Option<f64>,
    max_degree: Option<u16>,
    max_order: Option<u16>,
    degree: Option<u16>,
    order: Option<u16>,
    zonal: Option<ComponentInput<ZonalInput>>,
    spherical_harmonic: Option<ComponentInput<SphericalHarmonicInput>>,
    geopotential: Option<ComponentInput<SphericalHarmonicInput>>,
    third_body: Option<ComponentInput<ThirdBodyInput>>,
    solid_earth_tide: Option<ComponentInput<TideInput>>,
    solid_earth_pole_tide: Option<ComponentInput<TideInput>>,
    solar_radiation_pressure: Option<ComponentInput<SolarRadiationPressureInput>>,
    srp: Option<ComponentInput<SolarRadiationPressureInput>>,
    relativity: Option<ComponentInput<RelativityInput>>,
    earth_radiation_pressure: Option<EarthRadiationPressureInput>,
}

#[derive(Clone, Deserialize)]
#[serde(untagged)]
enum ComponentInput<T> {
    Enabled(bool),
    Label(String),
    Object(T),
}

#[derive(Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct SolarRadiationPressureInput {
    cr: Option<f64>,
    area_to_mass_m2_kg: Option<f64>,
    area_m2: Option<f64>,
    mass_kg: Option<f64>,
    pressure_n_m2: Option<f64>,
    au_km: Option<f64>,
    shadow_function: Option<f64>,
    earth_shadow_model: Option<f64>,
    moon_eclipse: Option<bool>,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct EarthRadiationPressureInput {
    cr: f64,
    area_to_mass_m2_kg: f64,
    moon_eclipse: Option<bool>,
}

impl EarthRadiationPressureInput {
    fn to_core(&self) -> Result<EarthRadiationPressure, JsValue> {
        let mut model =
            EarthRadiationPressure::new(self.cr, self.area_to_mass_m2_kg).map_err(engine_error)?;
        if let Some(enabled) = self.moon_eclipse {
            model = model.with_moon_eclipse(enabled);
        }
        Ok(model)
    }
}

#[derive(Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct ZonalInput {
    max_degree: Option<u8>,
    j2: Option<bool>,
    j3: Option<bool>,
    j4: Option<bool>,
    j5: Option<bool>,
    j6: Option<bool>,
    mu_km3_s2: Option<f64>,
    re_km: Option<f64>,
    coefficients: Option<ZonalCoefficientsInput>,
}

#[derive(Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct ZonalCoefficientsInput {
    j2: Option<f64>,
    j3: Option<f64>,
    j4: Option<f64>,
    j5: Option<f64>,
    j6: Option<f64>,
    tide_system: Option<TideSystemInput>,
}

#[derive(Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct SphericalHarmonicInput {
    model: Option<String>,
    max_degree: Option<u16>,
    max_order: Option<u16>,
    degree: Option<u16>,
    order: Option<u16>,
}

#[derive(Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct ThirdBodyInput {
    sun: Option<bool>,
    moon: Option<bool>,
    gm_sun_km3_s2: Option<f64>,
    gm_moon_km3_s2: Option<f64>,
}

#[derive(Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct RelativityInput {
    mu_km3_s2: Option<f64>,
    c_km_s: Option<f64>,
}

#[derive(Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct TideInput {
    tide_system: Option<TideSystemInput>,
}

const FORCE_MODEL_OBJECT_KEYS: &[&str] = &[
    "kind",
    "twoBody",
    "twoBodyMuKm3S2",
    "muKm3S2",
    "reKm",
    "j2",
    "maxDegree",
    "maxOrder",
    "degree",
    "order",
    "zonal",
    "sphericalHarmonic",
    "geopotential",
    "thirdBody",
    "solidEarthTide",
    "solidEarthPoleTide",
    "solarRadiationPressure",
    "srp",
    "relativity",
    "earthRadiationPressure",
];
const ZONAL_INPUT_KEYS: &[&str] = &[
    "maxDegree",
    "j2",
    "j3",
    "j4",
    "j5",
    "j6",
    "muKm3S2",
    "reKm",
    "coefficients",
];
const ZONAL_COEFFICIENT_KEYS: &[&str] = &["j2", "j3", "j4", "j5", "j6", "tideSystem"];
const SPHERICAL_HARMONIC_KEYS: &[&str] = &["model", "maxDegree", "maxOrder", "degree", "order"];
const THIRD_BODY_KEYS: &[&str] = &["sun", "moon", "gmSunKm3S2", "gmMoonKm3S2"];
const SRP_KEYS: &[&str] = &[
    "cr",
    "areaToMassM2Kg",
    "areaM2",
    "massKg",
    "pressureNM2",
    "auKm",
    "shadowFunction",
    "earthShadowModel",
    "moonEclipse",
];
const RELATIVITY_KEYS: &[&str] = &["muKm3S2", "cKmS"];
const SOLID_EARTH_TIDE_KEYS: &[&str] = &["tideSystem"];

pub(crate) fn reject_object_property_keys(
    parent: &JsValue,
    key: &str,
    context: &str,
    known: &[&str],
) -> Result<(), JsValue> {
    let value = js_sys::Reflect::get(parent, &JsValue::from_str(key))
        .map_err(|_| type_error(&format!("could not read {context}")))?;
    if !value.is_null() && value.is_object() {
        reject_unknown_keys(&value, context, known)?;
    }
    Ok(())
}

fn reject_force_model_object(value: &JsValue) -> Result<(), JsValue> {
    if value.is_null() || !value.is_object() {
        return Ok(());
    }
    reject_unknown_keys(value, "force model", FORCE_MODEL_OBJECT_KEYS)?;
    reject_object_property_keys(value, "zonal", "zonal gravity", ZONAL_INPUT_KEYS)?;
    let zonal = js_sys::Reflect::get(value, &JsValue::from_str("zonal"))
        .map_err(|_| type_error("could not read zonal gravity"))?;
    if !zonal.is_null() && zonal.is_object() {
        reject_object_property_keys(
            &zonal,
            "coefficients",
            "zonal coefficients",
            ZONAL_COEFFICIENT_KEYS,
        )?;
    }
    reject_object_property_keys(
        value,
        "sphericalHarmonic",
        "spherical-harmonic gravity",
        SPHERICAL_HARMONIC_KEYS,
    )?;
    reject_object_property_keys(
        value,
        "geopotential",
        "geopotential gravity",
        SPHERICAL_HARMONIC_KEYS,
    )?;
    reject_object_property_keys(value, "thirdBody", "third-body gravity", THIRD_BODY_KEYS)?;
    reject_object_property_keys(
        value,
        "solidEarthTide",
        "solid-earth tide gravity",
        SOLID_EARTH_TIDE_KEYS,
    )?;
    reject_object_property_keys(
        value,
        "solidEarthPoleTide",
        "solid-earth pole-tide gravity",
        &[],
    )?;
    reject_object_property_keys(
        value,
        "solarRadiationPressure",
        "solar-radiation pressure",
        SRP_KEYS,
    )?;
    reject_object_property_keys(value, "srp", "solar-radiation pressure", SRP_KEYS)?;
    reject_object_property_keys(value, "relativity", "relativity", RELATIVITY_KEYS)?;
    reject_object_property_keys(
        value,
        "earthRadiationPressure",
        "Earth radiation pressure",
        &["cr", "areaToMassM2Kg", "moonEclipse"],
    )
}

pub(crate) fn reject_force_model_property(parent: &JsValue, key: &str) -> Result<(), JsValue> {
    let value = js_sys::Reflect::get(parent, &JsValue::from_str(key))
        .map_err(|_| type_error(&format!("could not read {key}")))?;
    reject_force_model_object(&value)
}

#[wasm_bindgen(typescript_custom_section)]
const FORCE_MODEL_TYPES: &str = r#"
export type TideSystem = "tideFree" | "zeroTide" | "meanTide";
export type ZonalCoefficientsInput = {
  j2?: number; j3?: number; j4?: number; j5?: number; j6?: number;
  tideSystem?: TideSystem;
};
export type SolidEarthTideGravityInput = { tideSystem?: TideSystem };

/** Parameters and eclipse settings for cannonball solar radiation pressure. */
export type SolarRadiationPressureInput = {
  cr: number;
  pressureNM2?: number;
  auKm?: number;
  shadowFunction?: ShadowFunction;
  earthShadowModel?: EarthShadowModel;
  moonEclipse?: boolean;
} & ({ areaToMassM2Kg: number } | { areaM2: number; massKg: number });

/** Parameters for Earth albedo and thermal radiation pressure. */
export interface EarthRadiationPressureInput {
  cr: number;
  areaToMassM2Kg: number;
  moonEclipse?: boolean;
}

/** Degree and order limits for the embedded EGM96 field. */
export interface SphericalHarmonicInput {
  model?: "earth" | "egm96" | "EGM96";
  maxDegree?: number;
  maxOrder?: number;
  degree?: number;
  order?: number;
}

/** Options for the embedded zonal gravity model. */
export interface ZonalGravityInput {
  maxDegree?: number;
  j2?: boolean;
  j3?: boolean;
  j4?: boolean;
  j5?: boolean;
  j6?: boolean;
  muKm3S2?: number;
  reKm?: number;
  coefficients?: ZonalCoefficientsInput;
}

/** Built-in force configuration for numerical propagation and orbit fitting. */
export type NumericalForceModel =
  | "two_body" | "two_body_j2" | "earth_phase_a" | "earthPhaseA" | "earth_phase_b" | "earthPhaseB" | "composite"
  | { kind: "two_body"; muKm3S2?: number; twoBodyMuKm3S2?: number }
  | { kind: "two_body_j2"; muKm3S2?: number; twoBodyMuKm3S2?: number; reKm?: number; j2?: number }
  | { kind: "earth_phase_a" | "earthPhaseA"; solarRadiationPressure?: false | "none" | SolarRadiationPressureInput; srp?: false | "none" | SolarRadiationPressureInput }
  | { kind: "earth_phase_b" | "earthPhaseB"; maxDegree?: number; maxOrder?: number; degree?: number; order?: number; solarRadiationPressure?: false | "none" | SolarRadiationPressureInput; srp?: false | "none" | SolarRadiationPressureInput }
  | {
      kind?: "composite";
      twoBody?: boolean;
      twoBodyMuKm3S2?: number;
      muKm3S2?: number;
      zonal?: boolean | "none" | "j2" | "J2" | "j2_j6" | "j2ThroughJ6" | "J2ThroughJ6" | ZonalGravityInput;
      sphericalHarmonic?: boolean | "none" | "earth" | "egm96" | SphericalHarmonicInput;
      geopotential?: boolean | "none" | "earth" | "egm96" | SphericalHarmonicInput;
      thirdBody?: boolean | "none" | "sun" | "moon" | "sun_moon" | "sunMoon" | "sun_and_moon" | { sun?: boolean; moon?: boolean; gmSunKm3S2?: number; gmMoonKm3S2?: number };
      solidEarthTide?: boolean | "none" | "default" | "solidEarthTide" | "solid_earth_tide" | SolidEarthTideGravityInput;
      solidEarthPoleTide?: boolean | "none" | "default" | "solidEarthPoleTide" | "solid_earth_pole_tide" | Record<string, never>;
      solarRadiationPressure?: false | "none" | SolarRadiationPressureInput;
      srp?: false | "none" | SolarRadiationPressureInput;
      earthRadiationPressure?: EarthRadiationPressureInput;
      relativity?: boolean | "none" | "schwarzschild" | { muKm3S2?: number; cKmS?: number };
    };

/** Drag configuration with fixed space weather unless a table is supplied. */
export type NumericalDragOptions = {
  cutoffAltitudeKm?: number;
  spaceWeather?: { f107?: number; f107a?: number; ap?: number };
} & (
  | { bcFactorM2Kg: number }
  | { ballisticCoefficientKgM2: number }
  | { cd: number; areaM2: number; massKg: number }
);
"#;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
enum TideSystemInput {
    TideFree,
    ZeroTide,
    MeanTide,
}

impl From<TideSystemInput> for TideSystem {
    fn from(value: TideSystemInput) -> Self {
        match value {
            TideSystemInput::TideFree => Self::TideFree,
            TideSystemInput::ZeroTide => Self::ZeroTide,
            TideSystemInput::MeanTide => Self::MeanTide,
        }
    }
}

#[derive(Clone, Copy, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct SpaceWeatherInput {
    f107: Option<f64>,
    f107a: Option<f64>,
    ap: Option<f64>,
}

impl SpaceWeatherInput {
    pub(crate) fn to_core(self) -> SpaceWeather {
        let defaults = SpaceWeather::default();
        SpaceWeather {
            f107: self.f107.unwrap_or(defaults.f107),
            f107a: self.f107a.unwrap_or(defaults.f107a),
            ap: self.ap.unwrap_or(defaults.ap),
        }
    }
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DragInput {
    #[serde(default)]
    bc_factor_m2_kg: Option<f64>,
    #[serde(default)]
    ballistic_coefficient_kg_m2: Option<f64>,
    #[serde(default)]
    cd: Option<f64>,
    #[serde(default)]
    area_m2: Option<f64>,
    #[serde(default)]
    mass_kg: Option<f64>,
    #[serde(default)]
    cutoff_altitude_km: Option<f64>,
    #[serde(default)]
    space_weather: SpaceWeatherInput,
}

impl DragInput {
    pub(crate) fn to_core(&self) -> Result<DragParameters, JsValue> {
        let cutoff = self
            .cutoff_altitude_km
            .unwrap_or(CoreDragForce::DEFAULT_REENTRY_ALTITUDE_KM);
        let sw = self.space_weather.to_core();
        if let Some(bc_factor) = self.bc_factor_m2_kg {
            return DragParameters::from_bc_factor_m2_kg(bc_factor, sw, cutoff)
                .map_err(engine_error);
        }
        if let Some(bc) = self.ballistic_coefficient_kg_m2 {
            return DragParameters::from_ballistic_coefficient(bc, sw, cutoff)
                .map_err(engine_error);
        }
        match (self.cd, self.area_m2, self.mass_kg) {
            (Some(cd), Some(area_m2), Some(mass_kg)) => {
                DragParameters::from_area_mass(cd, area_m2, mass_kg, sw, cutoff)
                    .map_err(engine_error)
            }
            _ => Err(type_error(
                "drag requires bcFactorM2Kg, ballisticCoefficientKgM2, or cd/areaM2/massKg",
            )),
        }
    }
}

const INTEGRATOR_OPTION_KEYS: &[&str] = &[
    "absTol",
    "relTol",
    "initialStepS",
    "minStepS",
    "maxStepS",
    "maxSteps",
    "method",
    "integrationSelector",
];

pub(crate) fn reject_integrator_option_keys(input: &JsValue) -> Result<(), JsValue> {
    if input.is_null() || input.is_undefined() {
        return Ok(());
    }
    reject_unknown_keys(input, "integrator options", INTEGRATOR_OPTION_KEYS)
}

pub(crate) fn reject_integrator_options_property(input: &JsValue) -> Result<(), JsValue> {
    reject_object_property_keys(
        input,
        "integratorOptions",
        "integrator options",
        INTEGRATOR_OPTION_KEYS,
    )
}

pub(crate) fn reject_drag_property(input: &JsValue) -> Result<(), JsValue> {
    let drag = js_sys::Reflect::get(input, &JsValue::from_str("drag"))?;
    if drag.is_object() {
        reject_unknown_keys(
            &drag,
            "drag",
            &[
                "bcFactorM2Kg",
                "ballisticCoefficientKgM2",
                "cd",
                "areaM2",
                "massKg",
                "cutoffAltitudeKm",
                "spaceWeather",
            ],
        )?;
        reject_object_property_keys(
            &drag,
            "spaceWeather",
            "space weather",
            &["f107", "f107a", "ap"],
        )?;
    }
    Ok(())
}

fn deserialize_optional_nullable_f64<'de, D>(
    deserializer: D,
) -> Result<Option<Option<f64>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value: JsValue = serde_wasm_bindgen::preserve::deserialize(deserializer)?;
    if value.is_undefined() {
        Ok(None)
    } else if value.is_null() {
        Ok(Some(None))
    } else {
        value
            .as_f64()
            .map(|method| Some(Some(method)))
            .ok_or_else(|| serde::de::Error::custom("method must be a number or null"))
    }
}

#[derive(Clone, Copy, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct IntegratorOptionsInput {
    pub(crate) abs_tol: Option<f64>,
    pub(crate) rel_tol: Option<f64>,
    pub(crate) initial_step_s: Option<f64>,
    pub(crate) min_step_s: Option<f64>,
    pub(crate) max_step_s: Option<f64>,
    pub(crate) max_steps: Option<u32>,
    #[serde(default, deserialize_with = "deserialize_optional_nullable_f64")]
    pub(crate) method: Option<Option<f64>>,
    pub(crate) integration_selector: Option<f64>,
}

impl IntegratorOptionsInput {
    pub(crate) fn apply_to(
        self,
        mut options: IntegratorOptions,
    ) -> Result<IntegratorOptions, JsValue> {
        if let Some(abs_tol) = self.abs_tol {
            options.abs_tol = abs_tol;
        }
        if let Some(rel_tol) = self.rel_tol {
            options.rel_tol = rel_tol;
        }
        if let Some(initial_step_s) = self.initial_step_s {
            options.initial_step = initial_step_s;
        }
        if let Some(min_step_s) = self.min_step_s {
            options.min_step = min_step_s;
        }
        if let Some(max_step_s) = self.max_step_s {
            options.max_step = max_step_s;
        }
        if let Some(max_steps) = self.max_steps {
            options.max_steps = max_steps;
        }
        if let Some(selector) = self.integration_selector {
            if selector != IntegrationSelector::Automatic as u32 as f64 {
                return Err(range_error(
                    "integrationSelector must be IntegrationSelector.Automatic",
                ));
            }
            if self.method.is_some() {
                return Err(type_error("specify method or integrationSelector"));
            }
            options.method = Some(CoreIntegrationMethod::Automatic);
        } else if let Some(method) = self.method {
            options.method = method.map(parse_integration_method).transpose()?;
        }
        Ok(options)
    }

    pub(crate) fn to_core(self) -> Result<IntegratorOptions, JsValue> {
        self.apply_to(IntegratorOptions::default())
    }
}

pub(crate) fn integrator_kind(label: Option<&str>) -> Result<IntegratorKind, JsValue> {
    match label.unwrap_or("dp54") {
        "dp54" => Ok(IntegratorKind::Dp54),
        "rk4" => Ok(IntegratorKind::Rk4),
        other => Err(type_error(&format!(
            "invalid integrator {other:?}: expected \"dp54\" or \"rk4\""
        ))),
    }
}

pub(crate) fn force_model_kind(
    input: Option<&ForceModelInput>,
    mu_override_km3_s2: Option<f64>,
) -> Result<ForceModelKind, JsValue> {
    match input {
        None => Ok(ForceModelKind::TwoBody {
            mu_km3_s2: mu_override_km3_s2.unwrap_or(MU_EARTH),
        }),
        Some(ForceModelInput::Label(label)) => force_model_label(label, mu_override_km3_s2),
        Some(ForceModelInput::Object(object)) => force_model_object(object, mu_override_km3_s2),
    }
}

pub(crate) fn force_model_requires_body_fixed_frame(kind: &ForceModelKind) -> bool {
    match kind {
        ForceModelKind::Composite { components } => {
            components.spherical_harmonic.is_some()
                || components.solid_earth_tide.is_some()
                || components.solid_earth_pole_tide.is_some()
        }
        _ => false,
    }
}

fn force_model_label(
    label: &str,
    mu_override_km3_s2: Option<f64>,
) -> Result<ForceModelKind, JsValue> {
    let mu = mu_override_km3_s2.unwrap_or(MU_EARTH);
    match label {
        "two_body" => Ok(ForceModelKind::TwoBody { mu_km3_s2: mu }),
        "two_body_j2" => Ok(ForceModelKind::TwoBodyJ2 {
            mu_km3_s2: mu,
            re_km: RE_EARTH,
            j2: J2_EARTH,
        }),
        "earth_phase_a" | "earthPhaseA" => Ok(ForceModelKind::earth_phase_a(None)),
        "earth_phase_b" | "earthPhaseB" => ForceModelKind::earth_phase_b(
            DEFAULT_SPHERICAL_HARMONIC_DEGREE,
            DEFAULT_SPHERICAL_HARMONIC_DEGREE,
            None,
        )
        .map_err(engine_error),
        "composite" => Ok(ForceModelKind::composite(
            ForceModelComponents::earth_two_body().with_two_body_mu(mu),
        )),
        other => Err(type_error(&format!(
            "invalid forceModel {other:?}: expected \"two_body\", \"two_body_j2\", \"composite\", \"earth_phase_a\", or \"earth_phase_b\""
        ))),
    }
}

fn force_model_object(
    object: &ForceModelObject,
    mu_override_km3_s2: Option<f64>,
) -> Result<ForceModelKind, JsValue> {
    let kind = object.kind.as_deref().unwrap_or("composite");
    let mu = object
        .two_body_mu_km3_s2
        .or(object.mu_km3_s2)
        .or(mu_override_km3_s2)
        .unwrap_or(MU_EARTH);
    if object.earth_radiation_pressure.is_some() && kind != "composite" {
        return Err(type_error(
            "earthRadiationPressure requires a composite force model",
        ));
    }
    match kind {
        "two_body" => Ok(ForceModelKind::TwoBody { mu_km3_s2: mu }),
        "two_body_j2" => Ok(ForceModelKind::TwoBodyJ2 {
            mu_km3_s2: mu,
            re_km: object.re_km.unwrap_or(RE_EARTH),
            j2: object.j2.unwrap_or(J2_EARTH),
        }),
        "earth_phase_a" | "earthPhaseA" => {
            let srp = match object
                .solar_radiation_pressure
                .as_ref()
                .or(object.srp.as_ref())
            {
                None => None,
                Some(input) => component_srp(input)?,
            };
            Ok(ForceModelKind::earth_phase_a(srp))
        }
        "earth_phase_b" | "earthPhaseB" => {
            let (max_degree, max_order) = spherical_degree_order(
                object.max_degree,
                object.degree,
                object.max_order,
                object.order,
            );
            let srp = match object
                .solar_radiation_pressure
                .as_ref()
                .or(object.srp.as_ref())
            {
                None => None,
                Some(input) => component_srp(input)?,
            };
            ForceModelKind::earth_phase_b(max_degree, max_order, srp).map_err(engine_error)
        }
        "composite" => composite_object(object, mu),
        other => Err(type_error(&format!(
            "invalid forceModel.kind {other:?}: expected \"two_body\", \"two_body_j2\", \"composite\", \"earth_phase_a\", or \"earth_phase_b\""
        ))),
    }
}

fn composite_object(object: &ForceModelObject, mu: f64) -> Result<ForceModelKind, JsValue> {
    let include_two_body = object.two_body.unwrap_or(true);
    let zonal = object
        .zonal
        .as_ref()
        .map(component_zonal)
        .transpose()?
        .filter(|zonal| zonal.degrees != ZonalDegrees::NONE);
    let spherical_harmonic = object
        .spherical_harmonic
        .as_ref()
        .or(object.geopotential.as_ref())
        .map(component_spherical_harmonic)
        .transpose()?
        .flatten();
    let third_body = object
        .third_body
        .as_ref()
        .map(component_third_body)
        .transpose()?
        .flatten();
    let solid_earth_tide = object
        .solid_earth_tide
        .as_ref()
        .map(component_solid_earth_tide)
        .transpose()?
        .flatten();
    let solid_earth_pole_tide = object
        .solid_earth_pole_tide
        .as_ref()
        .map(component_solid_earth_pole_tide)
        .transpose()?
        .flatten();
    let srp = object
        .solar_radiation_pressure
        .as_ref()
        .or(object.srp.as_ref())
        .map(component_srp)
        .transpose()?
        .flatten();
    let relativity = object
        .relativity
        .as_ref()
        .map(component_relativity)
        .transpose()?
        .flatten();

    let earth_radiation_pressure = object
        .earth_radiation_pressure
        .as_ref()
        .map(EarthRadiationPressureInput::to_core)
        .transpose()?;

    if earth_radiation_pressure.is_none()
        && third_body.is_none()
        && solid_earth_tide.is_none()
        && solid_earth_pole_tide.is_none()
        && srp.is_none()
        && relativity.is_none()
        && spherical_harmonic.is_none()
    {
        if include_two_body && zonal.is_none() {
            return Ok(ForceModelKind::TwoBody { mu_km3_s2: mu });
        }
        if include_two_body && zonal.as_ref().is_some_and(|z| is_default_j2_only(z, mu)) {
            let zonal = zonal.expect("checked");
            return Ok(ForceModelKind::TwoBodyJ2 {
                mu_km3_s2: mu,
                re_km: zonal.re_km,
                j2: zonal.coefficients.j2,
            });
        }
    }

    let mut components = ForceModelComponents::EMPTY;
    if include_two_body {
        components = components.with_two_body_mu(mu);
    }
    if let Some(zonal) = zonal {
        components = components.with_zonal(zonal);
    }
    if let Some(spherical_harmonic) = spherical_harmonic {
        components = components.with_spherical_harmonic(spherical_harmonic);
    }
    if let Some(third_body) = third_body {
        components = components.with_third_body(third_body);
    }
    if let Some(tide) = solid_earth_tide {
        components = components.with_solid_earth_tide(tide);
    }
    if let Some(tide) = solid_earth_pole_tide {
        components = components.with_solid_earth_pole_tide(tide);
    }
    if let Some(srp) = srp {
        components = components.with_solar_radiation_pressure(srp);
    }
    if let Some(model) = earth_radiation_pressure {
        components = components.with_earth_radiation_pressure(model);
    }
    if let Some(relativity) = relativity {
        components = components.with_relativity(relativity);
    }
    Ok(ForceModelKind::composite(components))
}

fn spherical_degree_order(
    max_degree: Option<u16>,
    degree: Option<u16>,
    max_order: Option<u16>,
    order: Option<u16>,
) -> (u16, u16) {
    let degree = max_degree
        .or(degree)
        .unwrap_or(DEFAULT_SPHERICAL_HARMONIC_DEGREE);
    let order = max_order.or(order).unwrap_or(degree);
    (degree, order)
}

fn component_spherical_harmonic(
    input: &ComponentInput<SphericalHarmonicInput>,
) -> Result<Option<SphericalHarmonicGravityConfig>, JsValue> {
    match input {
        ComponentInput::Enabled(false) => Ok(None),
        ComponentInput::Enabled(true) => Ok(Some(spherical_harmonic_config(
            "earth",
            DEFAULT_SPHERICAL_HARMONIC_DEGREE,
            DEFAULT_SPHERICAL_HARMONIC_DEGREE,
        )?)),
        ComponentInput::Label(label) => match label.as_str() {
            "none" => Ok(None),
            "earth" | "egm96" => Ok(Some(spherical_harmonic_config(
                label,
                DEFAULT_SPHERICAL_HARMONIC_DEGREE,
                DEFAULT_SPHERICAL_HARMONIC_DEGREE,
            )?)),
            other => Err(type_error(&format!(
                "invalid sphericalHarmonic selector {other:?}: expected \"none\", \"earth\", \"egm96\", or an object"
            ))),
        },
        ComponentInput::Object(input) => Ok(Some(spherical_harmonic_from_object(input)?)),
    }
}

fn spherical_harmonic_from_object(
    input: &SphericalHarmonicInput,
) -> Result<SphericalHarmonicGravityConfig, JsValue> {
    let (max_degree, max_order) =
        spherical_degree_order(input.max_degree, input.degree, input.max_order, input.order);
    spherical_harmonic_config(
        input.model.as_deref().unwrap_or("earth"),
        max_degree,
        max_order,
    )
}

fn spherical_harmonic_config(
    model: &str,
    max_degree: u16,
    max_order: u16,
) -> Result<SphericalHarmonicGravityConfig, JsValue> {
    match model {
        "earth" => SphericalHarmonicGravityConfig::earth(max_degree, max_order),
        "egm96" | "EGM96" => SphericalHarmonicGravityConfig::egm96(max_degree, max_order),
        other => {
            return Err(type_error(&format!(
                "invalid sphericalHarmonic.model {other:?}: expected \"earth\" or \"egm96\""
            )));
        }
    }
    .map_err(engine_error)
}

fn is_default_j2_only(zonal: &ZonalGravity, mu: f64) -> bool {
    zonal.degrees == ZonalDegrees::J2_ONLY
        && zonal.mu_km3_s2.to_bits() == mu.to_bits()
        && zonal.re_km.to_bits() == RE_EARTH.to_bits()
        && zonal.coefficients.j2.to_bits() == J2_EARTH.to_bits()
}

fn component_zonal(input: &ComponentInput<ZonalInput>) -> Result<ZonalGravity, JsValue> {
    match input {
        ComponentInput::Enabled(false) => Ok(ZonalGravity {
            degrees: ZonalDegrees::NONE,
            ..ZonalGravity::default()
        }),
        ComponentInput::Enabled(true) => Ok(ZonalGravity::earth_j2_through_j6()),
        ComponentInput::Label(label) => match label.as_str() {
            "none" => Ok(ZonalGravity {
                degrees: ZonalDegrees::NONE,
                ..ZonalGravity::default()
            }),
            "j2" | "J2" => Ok(ZonalGravity {
                degrees: ZonalDegrees::J2_ONLY,
                ..ZonalGravity::default()
            }),
            "j2_j6" | "j2ThroughJ6" | "J2ThroughJ6" => Ok(ZonalGravity::earth_j2_through_j6()),
            other => Err(type_error(&format!(
                "invalid zonal selector {other:?}: expected \"none\", \"j2\", or \"j2_j6\""
            ))),
        },
        ComponentInput::Object(input) => zonal_from_object(input),
    }
}

fn zonal_from_object(input: &ZonalInput) -> Result<ZonalGravity, JsValue> {
    let degrees = if input.j2.is_some()
        || input.j3.is_some()
        || input.j4.is_some()
        || input.j5.is_some()
        || input.j6.is_some()
    {
        ZonalDegrees {
            j2: input.j2.unwrap_or(false),
            j3: input.j3.unwrap_or(false),
            j4: input.j4.unwrap_or(false),
            j5: input.j5.unwrap_or(false),
            j6: input.j6.unwrap_or(false),
        }
    } else if let Some(max_degree) = input.max_degree {
        ZonalDegrees::through(max_degree).map_err(engine_error)?
    } else {
        ZonalDegrees::J2_THROUGH_J6
    };
    let defaults = ZonalCoefficients::default();
    let coefficients =
        input
            .coefficients
            .clone()
            .map_or(defaults, |coefficients| ZonalCoefficients {
                j2: coefficients.j2.unwrap_or(defaults.j2),
                j3: coefficients.j3.unwrap_or(defaults.j3),
                j4: coefficients.j4.unwrap_or(defaults.j4),
                j5: coefficients.j5.unwrap_or(defaults.j5),
                j6: coefficients.j6.unwrap_or(defaults.j6),
                tide_system: coefficients
                    .tide_system
                    .map(Into::into)
                    .unwrap_or(defaults.tide_system),
            });
    Ok(ZonalGravity::new(
        input.mu_km3_s2.unwrap_or(MU_EARTH),
        input.re_km.unwrap_or(RE_EARTH),
        degrees,
        coefficients,
    ))
}

fn component_third_body(
    input: &ComponentInput<ThirdBodyInput>,
) -> Result<Option<ThirdBodyGravity>, JsValue> {
    match input {
        ComponentInput::Enabled(false) => Ok(None),
        ComponentInput::Enabled(true) => Ok(Some(ThirdBodyGravity::default())),
        ComponentInput::Label(label) => match label.as_str() {
            "none" => Ok(None),
            "sun" => Ok(Some(ThirdBodyGravity::sun())),
            "moon" => Ok(Some(ThirdBodyGravity::moon())),
            "sun_moon" | "sunMoon" | "sun_and_moon" => Ok(Some(ThirdBodyGravity::default())),
            other => Err(type_error(&format!(
                "invalid thirdBody selector {other:?}: expected \"none\", \"sun\", \"moon\", or \"sun_moon\""
            ))),
        },
        ComponentInput::Object(input) => {
            let defaults = ThirdBodyGravity::default();
            let bodies = ThirdBodyBodies {
                sun: input.sun.unwrap_or(true),
                moon: input.moon.unwrap_or(true),
            };
            if !bodies.sun && !bodies.moon {
                return Ok(None);
            }
            Ok(Some(ThirdBodyGravity::new(
                bodies,
                input.gm_sun_km3_s2.unwrap_or(defaults.gm_sun_km3_s2),
                input.gm_moon_km3_s2.unwrap_or(defaults.gm_moon_km3_s2),
            )))
        }
    }
}

fn component_srp(
    input: &ComponentInput<SolarRadiationPressureInput>,
) -> Result<Option<SolarRadiationPressure>, JsValue> {
    match input {
        ComponentInput::Enabled(false) => Ok(None),
        ComponentInput::Enabled(true) => Err(type_error(
            "solarRadiationPressure requires an object with cr and areaToMassM2Kg or areaM2/massKg",
        )),
        ComponentInput::Label(label) if label == "none" => Ok(None),
        ComponentInput::Label(label) => Err(type_error(&format!(
            "invalid solarRadiationPressure selector {label:?}: expected \"none\" or an object"
        ))),
        ComponentInput::Object(input) => Ok(Some(srp_from_object(input)?)),
    }
}

fn component_solid_earth_tide(
    input: &ComponentInput<TideInput>,
) -> Result<Option<SolidEarthTideGravity>, JsValue> {
    match input {
        ComponentInput::Enabled(false) => Ok(None),
        ComponentInput::Enabled(true) => Ok(Some(SolidEarthTideGravity::default())),
        ComponentInput::Object(input) => {
            let mut model = SolidEarthTideGravity::default();
            if let Some(tide_system) = input.tide_system {
                model.tide_system = tide_system.into();
            }
            Ok(Some(model))
        }
        ComponentInput::Label(label) => match label.as_str() {
            "none" => Ok(None),
            "default" | "solidEarthTide" | "solid_earth_tide" => {
                Ok(Some(SolidEarthTideGravity::default()))
            }
            other => Err(type_error(&format!(
                "invalid solidEarthTide selector {other:?}: expected \"none\", \"default\", true, or an object"
            ))),
        },
    }
}

fn component_solid_earth_pole_tide(
    input: &ComponentInput<TideInput>,
) -> Result<Option<SolidEarthPoleTideGravity>, JsValue> {
    match input {
        ComponentInput::Enabled(false) => Ok(None),
        ComponentInput::Enabled(true) | ComponentInput::Object(_) => {
            Ok(Some(SolidEarthPoleTideGravity::default()))
        }
        ComponentInput::Label(label) => match label.as_str() {
            "none" => Ok(None),
            "default" | "solidEarthPoleTide" | "solid_earth_pole_tide" => {
                Ok(Some(SolidEarthPoleTideGravity::default()))
            }
            other => Err(type_error(&format!(
                "invalid solidEarthPoleTide selector {other:?}: expected \"none\", \"default\", true, or an object"
            ))),
        },
    }
}

pub(crate) fn srp_from_object(
    input: &SolarRadiationPressureInput,
) -> Result<SolarRadiationPressure, JsValue> {
    let cr = input
        .cr
        .ok_or_else(|| type_error("solarRadiationPressure requires cr"))?;
    let area_to_mass = match (input.area_to_mass_m2_kg, input.area_m2, input.mass_kg) {
        (Some(value), _, _) => value,
        (None, Some(area_m2), Some(mass_kg)) => area_m2 / mass_kg,
        _ => {
            return Err(type_error(
                "solarRadiationPressure requires areaToMassM2Kg or areaM2/massKg",
            ));
        }
    };
    let mut model = match (input.pressure_n_m2, input.au_km) {
        (None, None) => SolarRadiationPressure::new(cr, area_to_mass).map_err(engine_error),
        _ => SolarRadiationPressure::with_pressure(
            cr,
            area_to_mass,
            input.pressure_n_m2.unwrap_or(4.56e-6),
            input
                .au_km
                .unwrap_or(sidereon_core::astro::constants::astro::AU_KM),
        )
        .map_err(engine_error),
    }?;
    if let Some(function) = input.shadow_function {
        model = model.with_shadow_function(crate::events::shadow_function(function)?);
    }
    if let Some(figure) = input.earth_shadow_model {
        model = model.with_earth_shadow_model(crate::events::earth_shadow_model(figure)?);
    }
    if let Some(enabled) = input.moon_eclipse {
        model = model.with_moon_eclipse(enabled);
    }
    Ok(model)
}

fn component_relativity(
    input: &ComponentInput<RelativityInput>,
) -> Result<Option<SchwarzschildRelativity>, JsValue> {
    match input {
        ComponentInput::Enabled(false) => Ok(None),
        ComponentInput::Enabled(true) => Ok(Some(SchwarzschildRelativity::default())),
        ComponentInput::Label(label) if label == "none" => Ok(None),
        ComponentInput::Label(label) if label == "schwarzschild" => {
            Ok(Some(SchwarzschildRelativity::default()))
        }
        ComponentInput::Label(label) => Err(type_error(&format!(
            "invalid relativity selector {label:?}: expected \"none\" or \"schwarzschild\""
        ))),
        ComponentInput::Object(input) => {
            let defaults = SchwarzschildRelativity::default();
            Ok(Some(SchwarzschildRelativity::new(
                input.mu_km3_s2.unwrap_or(defaults.mu_km3_s2),
                input.c_km_s.unwrap_or(defaults.c_km_s),
            )))
        }
    }
}
