//! Shared decoding for numerical force-model request objects.
//!
//! This module contains no exported WASM surface. It turns the binding's serde
//! request payloads into `sidereon-core` propagator and force-model types so
//! propagation and orbit determination accept the same selectors.

use serde::Deserialize;
use wasm_bindgen::prelude::*;

use sidereon_core::astro::constants::{J2_EARTH, MU_EARTH, RE_EARTH};
use sidereon_core::astro::error::PropagationError;
use sidereon_core::astro::events::eclipse::ShadowFunction as CoreShadowFunction;
use sidereon_core::astro::forces::{
    DragForce as CoreDragForce, DragParameters, EarthRadiationPressure, SchwarzschildRelativity,
    SolarRadiationPressure, SolidEarthPoleTideGravity, SolidEarthTideGravity, SpaceWeather,
    SpaceWeatherSource, SphericalHarmonicGravityConfig, ThirdBodyBodies, ThirdBodyGravity,
    TideSystem, ZonalCoefficients, ZonalDegrees, ZonalGravity,
};
use sidereon_core::astro::propagator::{
    ForceModelComponents, ForceModelKind, IntegrationMethod as CoreIntegrationMethod,
    IntegratorKind, IntegratorOptions,
};

use crate::domain_error::propagation_error;
use crate::error::{
    agrees, index_arg, one_value, range_error, reject_unknown_keys, reject_unused, stated,
    type_error, u16_arg, u32_arg, u8_arg, Rounded,
};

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

#[derive(Clone)]
pub(crate) enum ForceModelInput {
    Label(String),
    Object(Box<ForceModelObject>),
}

crate::decode::decode_by_type!(ForceModelInput, "a string or an object", Text => Label, Object => Object);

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
    solid_earth_pole_tide: Option<ComponentInput<PoleTideInput>>,
    solar_radiation_pressure: Option<ComponentInput<SolarRadiationPressureInput>>,
    srp: Option<ComponentInput<SolarRadiationPressureInput>>,
    relativity: Option<ComponentInput<RelativityInput>>,
    earth_radiation_pressure: Option<EarthRadiationPressureInput>,
}

#[derive(Clone)]
enum ComponentInput<T> {
    Enabled(bool),
    Label(String),
    Object(T),
}

crate::decode::decode_by_type!(ComponentInput<T>, "a boolean, a string or an object", Flag => Enabled, Text => Label, Object => Object);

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
        let mut model = EarthRadiationPressure::new(self.cr, self.area_to_mass_m2_kg)
            .map_err(propagation_error)?;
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
pub(crate) struct TideInput {
    tide_system: Option<TideSystemInput>,
    mu_earth_km3_s2: Option<f64>,
    reference_radius_km: Option<f64>,
    gm_sun_km3_s2: Option<f64>,
    gm_moon_km3_s2: Option<f64>,
    frequency_dependent: Option<bool>,
}

impl TideInput {
    /// The constants that are not stated are those of the engine.
    fn to_core(&self) -> SolidEarthTideGravity {
        let default = SolidEarthTideGravity::default();
        SolidEarthTideGravity {
            mu_earth_km3_s2: self.mu_earth_km3_s2.unwrap_or(default.mu_earth_km3_s2),
            reference_radius_km: self
                .reference_radius_km
                .unwrap_or(default.reference_radius_km),
            gm_sun_km3_s2: self.gm_sun_km3_s2.unwrap_or(default.gm_sun_km3_s2),
            gm_moon_km3_s2: self.gm_moon_km3_s2.unwrap_or(default.gm_moon_km3_s2),
            frequency_dependent: self
                .frequency_dependent
                .unwrap_or(default.frequency_dependent),
            tide_system: self.tide_system.map_or(default.tide_system, Into::into),
        }
    }
}

#[derive(Clone, Copy, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct PoleTideInput {
    mu_earth_km3_s2: Option<f64>,
    reference_radius_km: Option<f64>,
}

impl PoleTideInput {
    fn to_core(self) -> SolidEarthPoleTideGravity {
        let default = SolidEarthPoleTideGravity::default();
        SolidEarthPoleTideGravity {
            mu_earth_km3_s2: self.mu_earth_km3_s2.unwrap_or(default.mu_earth_km3_s2),
            reference_radius_km: self
                .reference_radius_km
                .unwrap_or(default.reference_radius_km),
        }
    }
}

/// The solid tide of the Earth that the options of a call state.
pub(crate) fn solid_earth_tide_arg(options: JsValue) -> Result<SolidEarthTideGravity, JsValue> {
    if options.is_undefined() || options.is_null() {
        return Ok(SolidEarthTideGravity::default());
    }
    crate::decode::from_value::<TideInput>(options)
        .map(|input| input.to_core())
        .map_err(|error| type_error(&format!("invalid tide: {error}")))
}

/// The pole tide of the Earth that the options of a call state.
pub(crate) fn pole_tide_arg(options: JsValue) -> Result<SolidEarthPoleTideGravity, JsValue> {
    if options.is_undefined() || options.is_null() {
        return Ok(SolidEarthPoleTideGravity::default());
    }
    crate::decode::from_value::<PoleTideInput>(options)
        .map(PoleTideInput::to_core)
        .map_err(|error| type_error(&format!("invalid tide: {error}")))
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
const SOLID_EARTH_TIDE_KEYS: &[&str] = &[
    "tideSystem",
    "muEarthKm3S2",
    "referenceRadiusKm",
    "gmSunKm3S2",
    "gmMoonKm3S2",
    "frequencyDependent",
];
const SOLID_EARTH_POLE_TIDE_KEYS: &[&str] = &["muEarthKm3S2", "referenceRadiusKm"];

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
        SOLID_EARTH_POLE_TIDE_KEYS,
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
  j2?: number | null; j3?: number | null; j4?: number | null; j5?: number | null; j6?: number | null;
  tideSystem?: TideSystem | null;
};
/**
 * The solid tides of the Earth. A constant that is left out is the one of the engine.
 * `frequencyDependent`, true by default, adds the corrections of the tables 6.5a to 6.5c of
 * the IERS Conventions (2010). `tideSystem` is the one of the gravity field.
 */
export type SolidEarthTideGravityInput = {
  tideSystem?: TideSystem | null;
  muEarthKm3S2?: number | null;
  referenceRadiusKm?: number | null;
  gmSunKm3S2?: number | null;
  gmMoonKm3S2?: number | null;
  frequencyDependent?: boolean | null;
};
/** The pole tide of the Earth. A constant that is left out is the one of the engine. */
export type SolidEarthPoleTideGravityInput = {
  muEarthKm3S2?: number | null;
  referenceRadiusKm?: number | null;
};

/** Parameters and eclipse settings for cannonball solar radiation pressure. */
export type SolarRadiationPressureInput = {
  cr: number;
  pressureNM2?: number | null;
  auKm?: number | null;
  shadowFunction?: ShadowFunction | null;
  earthShadowModel?: EarthShadowModel | null;
  /**
   * Whether the Moon shadows the satellite too. Defaults to true, and to false
   * with `ShadowFunction.Conical`, which has no shadow of the Moon and refuses
   * true.
   */
  moonEclipse?: boolean | null;
} & ({ areaToMassM2Kg: number } | { areaM2: number; massKg: number });

/** Parameters for Earth albedo and thermal radiation pressure. */
export interface EarthRadiationPressureInput {
  cr: number;
  areaToMassM2Kg: number;
  moonEclipse?: boolean | null;
}

/** Degree and order limits for the embedded EGM96 field. */
export interface SphericalHarmonicInput {
  model?: "earth" | "egm96" | "EGM96" | null;
  maxDegree?: number | null;
  maxOrder?: number | null;
  degree?: number | null;
  order?: number | null;
}

/** Options for the embedded zonal gravity model. */
export interface ZonalGravityInput {
  maxDegree?: number | null;
  j2?: boolean | null;
  j3?: boolean | null;
  j4?: boolean | null;
  j5?: boolean | null;
  j6?: boolean | null;
  muKm3S2?: number | null;
  reKm?: number | null;
  coefficients?: ZonalCoefficientsInput | null;
}

/** Built-in force configuration for numerical propagation and orbit fitting. */
export type NumericalForceModel =
  | "two_body" | "two_body_j2" | "earth_phase_a" | "earthPhaseA" | "earth_phase_b" | "earthPhaseB" | "composite"
  | { kind: "two_body"; muKm3S2?: number | null; twoBodyMuKm3S2?: number | null }
  | { kind: "two_body_j2"; muKm3S2?: number | null; twoBodyMuKm3S2?: number | null; reKm?: number | null; j2?: number | null }
  | { kind: "earth_phase_a" | "earthPhaseA"; solarRadiationPressure?: false | "none" | SolarRadiationPressureInput | null; srp?: false | "none" | SolarRadiationPressureInput | null }
  | { kind: "earth_phase_b" | "earthPhaseB"; maxDegree?: number | null; maxOrder?: number | null; degree?: number | null; order?: number | null; solarRadiationPressure?: false | "none" | SolarRadiationPressureInput | null; srp?: false | "none" | SolarRadiationPressureInput | null }
  | {
      kind?: "composite" | null;
      twoBody?: boolean | null;
      twoBodyMuKm3S2?: number | null;
      muKm3S2?: number | null;
      zonal?: boolean | "none" | "j2" | "J2" | "j2_j6" | "j2ThroughJ6" | "J2ThroughJ6" | ZonalGravityInput | null;
      sphericalHarmonic?: boolean | "none" | "earth" | "egm96" | SphericalHarmonicInput | null;
      geopotential?: boolean | "none" | "earth" | "egm96" | SphericalHarmonicInput | null;
      thirdBody?: boolean | "none" | "sun" | "moon" | "sun_moon" | "sunMoon" | "sun_and_moon" | { sun?: boolean | null; moon?: boolean | null; gmSunKm3S2?: number | null; gmMoonKm3S2?: number | null } | null;
      solidEarthTide?: boolean | "none" | "default" | "solidEarthTide" | "solid_earth_tide" | SolidEarthTideGravityInput | null;
      solidEarthPoleTide?: boolean | "none" | "default" | "solidEarthPoleTide" | "solid_earth_pole_tide" | SolidEarthPoleTideGravityInput | null;
      solarRadiationPressure?: false | "none" | SolarRadiationPressureInput | null;
      srp?: false | "none" | SolarRadiationPressureInput | null;
      earthRadiationPressure?: EarthRadiationPressureInput | null;
      relativity?: boolean | "none" | "schwarzschild" | { muKm3S2?: number | null; cKmS?: number | null } | null;
    };

/** Drag configuration with fixed space weather unless a table is supplied. */
export type NumericalDragOptions = {
  cutoffAltitudeKm?: number | null;
  spaceWeather?: { f107?: number | null; f107a?: number | null; ap?: number | null } | null;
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
    /// Refuse fixed values beside the separate source that replaces them.
    pub(crate) fn reject_space_weather(&self, source: &SpaceWeatherSource) -> Result<(), JsValue> {
        let mut happens = vec![SpaceWeather::default()];
        if let SpaceWeatherSource::Fixed(values) = source {
            happens.push(*values);
        }
        reject_unused(
            "a separate space weather source",
            &[stated(
                "drag.spaceWeather",
                Some(self.space_weather.to_core()),
                &happens,
            )],
        )
    }

    pub(crate) fn to_core(&self) -> Result<DragParameters, JsValue> {
        DragForms {
            bc_factor_m2_kg: self.bc_factor_m2_kg,
            ballistic_coefficient_kg_m2: self.ballistic_coefficient_kg_m2,
            cd: self.cd,
            area_m2: self.area_m2,
            mass_kg: self.mass_kg,
        }
        .parameters(
            self.space_weather.to_core(),
            self.cutoff_altitude_km,
            propagation_error,
        )
    }
}

/// The three ways to state the drag coefficient of a request.
pub(crate) struct DragForms {
    pub(crate) bc_factor_m2_kg: Option<f64>,
    pub(crate) ballistic_coefficient_kg_m2: Option<f64>,
    pub(crate) cd: Option<f64>,
    pub(crate) area_m2: Option<f64>,
    pub(crate) mass_kg: Option<f64>,
}

impl DragForms {
    /// The drag of the stated form. Several forms have to give the same
    /// coefficient.
    pub(crate) fn parameters(
        &self,
        weather: SpaceWeather,
        cutoff_altitude_km: Option<f64>,
        error: impl Fn(PropagationError) -> JsValue,
    ) -> Result<DragParameters, JsValue> {
        let cutoff = cutoff_altitude_km.unwrap_or(CoreDragForce::DEFAULT_REENTRY_ALTITUDE_KM);
        let mut forms = Vec::new();
        if let Some(factor) = self.bc_factor_m2_kg {
            forms.push(DragParameters::from_bc_factor_m2_kg(
                factor, weather, cutoff,
            ));
        }
        if let Some(coefficient) = self.ballistic_coefficient_kg_m2 {
            forms.push(DragParameters::from_ballistic_coefficient(
                coefficient,
                weather,
                cutoff,
            ));
        }
        let incomplete = match (self.cd, self.area_m2, self.mass_kg) {
            (Some(cd), Some(area_m2), Some(mass_kg)) => {
                forms.push(DragParameters::from_area_mass(
                    cd, area_m2, mass_kg, weather, cutoff,
                ));
                false
            }
            (None, None, None) => false,
            _ => true,
        };
        let mut forms = forms
            .into_iter()
            .collect::<Result<Vec<_>, _>>()
            .map_err(error)?
            .into_iter();
        let Some(first) = forms.next() else {
            return Err(type_error(
                "drag requires bcFactorM2Kg, ballisticCoefficientKgM2, or cd/areaM2/massKg",
            ));
        };
        let same = [Rounded(first.bc_factor_m2_kg())];
        if incomplete || !forms.all(|form| agrees(&Some(Rounded(form.bc_factor_m2_kg())), &same)) {
            return Err(type_error(
                "state one of bcFactorM2Kg, ballisticCoefficientKgM2, or cd/areaM2/massKg for drag",
            ));
        }
        Ok(first)
    }
}

pub(crate) fn is_plain_js_object(value: &JsValue) -> bool {
    value.is_object() && !value.is_null() && matches!(crate::decode::is_array(value), Ok(false))
}

pub(crate) fn get_js_prop(object: &JsValue, key: &str, context: &str) -> Result<JsValue, JsValue> {
    js_sys::Reflect::get(object, &JsValue::from_str(key))
        .map_err(|_| type_error(&format!("could not read {context}.{key}")))
}

pub(crate) fn opt_f64_prop(
    object: &JsValue,
    key: &str,
    path: &str,
) -> Result<Option<f64>, JsValue> {
    let value = get_js_prop(object, key, path)?;
    if value.is_undefined() || value.is_null() {
        return Ok(None);
    }
    value
        .as_f64()
        .map(Some)
        .ok_or_else(|| type_error(&format!("{path} must be a number")))
}

pub(crate) fn opt_bool_prop(
    object: &JsValue,
    key: &str,
    path: &str,
) -> Result<Option<bool>, JsValue> {
    let value = get_js_prop(object, key, path)?;
    if value.is_undefined() || value.is_null() {
        return Ok(None);
    }
    value
        .as_bool()
        .map(Some)
        .ok_or_else(|| type_error(&format!("{path} must be a boolean")))
}

pub(crate) fn opt_string_prop(
    object: &JsValue,
    key: &str,
    path: &str,
) -> Result<Option<String>, JsValue> {
    let value = get_js_prop(object, key, path)?;
    if value.is_undefined() || value.is_null() {
        return Ok(None);
    }
    value
        .as_string()
        .map(Some)
        .ok_or_else(|| type_error(&format!("{path} must be a string")))
}

pub(crate) fn opt_u8_prop(object: &JsValue, key: &str, path: &str) -> Result<Option<u8>, JsValue> {
    let Some(number) = opt_f64_prop(object, key, path)? else {
        return Ok(None);
    };
    u8_arg(number, path).map(Some)
}

pub(crate) fn opt_u16_prop(
    object: &JsValue,
    key: &str,
    path: &str,
) -> Result<Option<u16>, JsValue> {
    let Some(number) = opt_f64_prop(object, key, path)? else {
        return Ok(None);
    };
    u16_arg(number, path).map(Some)
}

pub(crate) fn opt_u32_prop(
    object: &JsValue,
    key: &str,
    path: &str,
) -> Result<Option<u32>, JsValue> {
    let Some(number) = opt_f64_prop(object, key, path)? else {
        return Ok(None);
    };
    u32_arg(number, path).map(Some)
}

pub(crate) fn opt_usize_prop(
    object: &JsValue,
    key: &str,
    path: &str,
) -> Result<Option<usize>, JsValue> {
    let Some(number) = opt_f64_prop(object, key, path)? else {
        return Ok(None);
    };
    index_arg(number, path).map(Some)
}

pub(crate) fn parse_integrator_options_js(
    value: &JsValue,
    defaults: IntegratorOptions,
) -> Result<IntegratorOptions, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(defaults);
    }
    if !is_plain_js_object(value) {
        return Err(type_error("integratorOptions must be an object"));
    }
    reject_integrator_option_keys(value)?;
    let method_val = get_js_prop(value, "method", "integratorOptions")?;
    let method = if method_val.is_undefined() || method_val.is_null() {
        None
    } else if let Some(number) = method_val.as_f64() {
        Some(number)
    } else {
        return Err(type_error(
            "integratorOptions.method must be an IntegrationMethod value or null",
        ));
    };
    let input = IntegratorOptionsInput {
        abs_tol: opt_f64_prop(value, "absTol", "integratorOptions.absTol")?,
        rel_tol: opt_f64_prop(value, "relTol", "integratorOptions.relTol")?,
        initial_step_s: opt_f64_prop(value, "initialStepS", "integratorOptions.initialStepS")?,
        min_step_s: opt_f64_prop(value, "minStepS", "integratorOptions.minStepS")?,
        max_step_s: opt_f64_prop(value, "maxStepS", "integratorOptions.maxStepS")?,
        max_steps: opt_u32_prop(value, "maxSteps", "integratorOptions.maxSteps")?,
        method,
        integration_selector: opt_f64_prop(
            value,
            "integrationSelector",
            "integratorOptions.integrationSelector",
        )?,
    };
    input.apply_to(defaults)
}

/// The `drag` of a fit, which may have a `separate_source` of space weather.
pub(crate) fn parse_drag_js(
    value: &JsValue,
    separate_source: Option<&SpaceWeatherSource>,
) -> Result<Option<DragParameters>, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(None);
    }
    if !is_plain_js_object(value) {
        return Err(type_error("drag must be an object"));
    }
    reject_unknown_keys(
        value,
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
        value,
        "spaceWeather",
        "space weather",
        &["f107", "f107a", "ap"],
    )?;
    let sw_val = get_js_prop(value, "spaceWeather", "drag")?;
    let space_weather = if sw_val.is_undefined() || sw_val.is_null() {
        SpaceWeatherInput::default()
    } else if is_plain_js_object(&sw_val) {
        SpaceWeatherInput {
            f107: opt_f64_prop(&sw_val, "f107", "drag.spaceWeather.f107")?,
            f107a: opt_f64_prop(&sw_val, "f107a", "drag.spaceWeather.f107a")?,
            ap: opt_f64_prop(&sw_val, "ap", "drag.spaceWeather.ap")?,
        }
    } else {
        return Err(type_error("drag.spaceWeather must be an object"));
    };
    let input = DragInput {
        bc_factor_m2_kg: opt_f64_prop(value, "bcFactorM2Kg", "drag.bcFactorM2Kg")?,
        ballistic_coefficient_kg_m2: opt_f64_prop(
            value,
            "ballisticCoefficientKgM2",
            "drag.ballisticCoefficientKgM2",
        )?,
        cd: opt_f64_prop(value, "cd", "drag.cd")?,
        area_m2: opt_f64_prop(value, "areaM2", "drag.areaM2")?,
        mass_kg: opt_f64_prop(value, "massKg", "drag.massKg")?,
        cutoff_altitude_km: opt_f64_prop(value, "cutoffAltitudeKm", "drag.cutoffAltitudeKm")?,
        space_weather,
    };
    if let Some(source) = separate_source {
        input.reject_space_weather(source)?;
    }
    input.to_core().map(Some)
}

fn parse_component_js<T>(
    value: &JsValue,
    path: &str,
    parse_obj: impl FnOnce(&JsValue, &str) -> Result<T, JsValue>,
) -> Result<Option<ComponentInput<T>>, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(None);
    }
    if let Some(enabled) = value.as_bool() {
        return Ok(Some(ComponentInput::Enabled(enabled)));
    }
    if let Some(label) = value.as_string() {
        return Ok(Some(ComponentInput::Label(label)));
    }
    if is_plain_js_object(value) {
        return Ok(Some(ComponentInput::Object(parse_obj(value, path)?)));
    }
    Err(type_error(&format!(
        "{path} must be a boolean, string, or object"
    )))
}

fn parse_tide_system_js(value: &JsValue, path: &str) -> Result<Option<TideSystemInput>, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(None);
    }
    let label = value
        .as_string()
        .ok_or_else(|| type_error(&format!("{path} must be a string")))?;
    match label.as_str() {
        "tideFree" => Ok(Some(TideSystemInput::TideFree)),
        "zeroTide" => Ok(Some(TideSystemInput::ZeroTide)),
        "meanTide" => Ok(Some(TideSystemInput::MeanTide)),
        other => Err(type_error(&format!(
            "invalid {path} {other:?}: expected \"tideFree\", \"zeroTide\", or \"meanTide\""
        ))),
    }
}

fn parse_zonal_js(value: &JsValue, path: &str) -> Result<ZonalInput, JsValue> {
    let coeff_val = get_js_prop(value, "coefficients", path)?;
    let coefficients = if coeff_val.is_undefined() || coeff_val.is_null() {
        None
    } else if is_plain_js_object(&coeff_val) {
        let cpath = format!("{path}.coefficients");
        Some(ZonalCoefficientsInput {
            j2: opt_f64_prop(&coeff_val, "j2", &format!("{cpath}.j2"))?,
            j3: opt_f64_prop(&coeff_val, "j3", &format!("{cpath}.j3"))?,
            j4: opt_f64_prop(&coeff_val, "j4", &format!("{cpath}.j4"))?,
            j5: opt_f64_prop(&coeff_val, "j5", &format!("{cpath}.j5"))?,
            j6: opt_f64_prop(&coeff_val, "j6", &format!("{cpath}.j6"))?,
            tide_system: parse_tide_system_js(
                &get_js_prop(&coeff_val, "tideSystem", &cpath)?,
                &format!("{cpath}.tideSystem"),
            )?,
        })
    } else {
        return Err(type_error(&format!(
            "{path}.coefficients must be an object"
        )));
    };
    Ok(ZonalInput {
        max_degree: opt_u8_prop(value, "maxDegree", &format!("{path}.maxDegree"))?,
        j2: opt_bool_prop(value, "j2", &format!("{path}.j2"))?,
        j3: opt_bool_prop(value, "j3", &format!("{path}.j3"))?,
        j4: opt_bool_prop(value, "j4", &format!("{path}.j4"))?,
        j5: opt_bool_prop(value, "j5", &format!("{path}.j5"))?,
        j6: opt_bool_prop(value, "j6", &format!("{path}.j6"))?,
        mu_km3_s2: opt_f64_prop(value, "muKm3S2", &format!("{path}.muKm3S2"))?,
        re_km: opt_f64_prop(value, "reKm", &format!("{path}.reKm"))?,
        coefficients,
    })
}

fn parse_spherical_harmonic_js(
    value: &JsValue,
    path: &str,
) -> Result<SphericalHarmonicInput, JsValue> {
    Ok(SphericalHarmonicInput {
        model: opt_string_prop(value, "model", &format!("{path}.model"))?,
        max_degree: opt_u16_prop(value, "maxDegree", &format!("{path}.maxDegree"))?,
        max_order: opt_u16_prop(value, "maxOrder", &format!("{path}.maxOrder"))?,
        degree: opt_u16_prop(value, "degree", &format!("{path}.degree"))?,
        order: opt_u16_prop(value, "order", &format!("{path}.order"))?,
    })
}

fn parse_third_body_js(value: &JsValue, path: &str) -> Result<ThirdBodyInput, JsValue> {
    Ok(ThirdBodyInput {
        sun: opt_bool_prop(value, "sun", &format!("{path}.sun"))?,
        moon: opt_bool_prop(value, "moon", &format!("{path}.moon"))?,
        gm_sun_km3_s2: opt_f64_prop(value, "gmSunKm3S2", &format!("{path}.gmSunKm3S2"))?,
        gm_moon_km3_s2: opt_f64_prop(value, "gmMoonKm3S2", &format!("{path}.gmMoonKm3S2"))?,
    })
}

fn parse_tide_js(value: &JsValue, path: &str) -> Result<TideInput, JsValue> {
    Ok(TideInput {
        tide_system: parse_tide_system_js(
            &get_js_prop(value, "tideSystem", path)?,
            &format!("{path}.tideSystem"),
        )?,
        mu_earth_km3_s2: opt_f64_prop(value, "muEarthKm3S2", &format!("{path}.muEarthKm3S2"))?,
        reference_radius_km: opt_f64_prop(
            value,
            "referenceRadiusKm",
            &format!("{path}.referenceRadiusKm"),
        )?,
        gm_sun_km3_s2: opt_f64_prop(value, "gmSunKm3S2", &format!("{path}.gmSunKm3S2"))?,
        gm_moon_km3_s2: opt_f64_prop(value, "gmMoonKm3S2", &format!("{path}.gmMoonKm3S2"))?,
        frequency_dependent: opt_bool_prop(
            value,
            "frequencyDependent",
            &format!("{path}.frequencyDependent"),
        )?,
    })
}

fn parse_pole_tide_js(value: &JsValue, path: &str) -> Result<PoleTideInput, JsValue> {
    Ok(PoleTideInput {
        mu_earth_km3_s2: opt_f64_prop(value, "muEarthKm3S2", &format!("{path}.muEarthKm3S2"))?,
        reference_radius_km: opt_f64_prop(
            value,
            "referenceRadiusKm",
            &format!("{path}.referenceRadiusKm"),
        )?,
    })
}

fn parse_srp_js(value: &JsValue, path: &str) -> Result<SolarRadiationPressureInput, JsValue> {
    Ok(SolarRadiationPressureInput {
        cr: opt_f64_prop(value, "cr", &format!("{path}.cr"))?,
        area_to_mass_m2_kg: opt_f64_prop(
            value,
            "areaToMassM2Kg",
            &format!("{path}.areaToMassM2Kg"),
        )?,
        area_m2: opt_f64_prop(value, "areaM2", &format!("{path}.areaM2"))?,
        mass_kg: opt_f64_prop(value, "massKg", &format!("{path}.massKg"))?,
        pressure_n_m2: opt_f64_prop(value, "pressureNM2", &format!("{path}.pressureNM2"))?,
        au_km: opt_f64_prop(value, "auKm", &format!("{path}.auKm"))?,
        shadow_function: opt_f64_prop(value, "shadowFunction", &format!("{path}.shadowFunction"))?,
        earth_shadow_model: opt_f64_prop(
            value,
            "earthShadowModel",
            &format!("{path}.earthShadowModel"),
        )?,
        moon_eclipse: opt_bool_prop(value, "moonEclipse", &format!("{path}.moonEclipse"))?,
    })
}

fn parse_relativity_js(value: &JsValue, path: &str) -> Result<RelativityInput, JsValue> {
    Ok(RelativityInput {
        mu_km3_s2: opt_f64_prop(value, "muKm3S2", &format!("{path}.muKm3S2"))?,
        c_km_s: opt_f64_prop(value, "cKmS", &format!("{path}.cKmS"))?,
    })
}

fn parse_erp_js(value: &JsValue) -> Result<Option<EarthRadiationPressureInput>, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(None);
    }
    if !is_plain_js_object(value) {
        return Err(type_error(
            "forceModel.earthRadiationPressure must be an object",
        ));
    }
    let cr = opt_f64_prop(value, "cr", "forceModel.earthRadiationPressure.cr")?
        .ok_or_else(|| type_error("forceModel.earthRadiationPressure requires cr"))?;
    let area_to_mass_m2_kg = opt_f64_prop(
        value,
        "areaToMassM2Kg",
        "forceModel.earthRadiationPressure.areaToMassM2Kg",
    )?
    .ok_or_else(|| type_error("forceModel.earthRadiationPressure requires areaToMassM2Kg"))?;
    let moon_eclipse = opt_bool_prop(
        value,
        "moonEclipse",
        "forceModel.earthRadiationPressure.moonEclipse",
    )?;
    Ok(Some(EarthRadiationPressureInput {
        cr,
        area_to_mass_m2_kg,
        moon_eclipse,
    }))
}

pub(crate) fn parse_force_model_js(value: &JsValue) -> Result<Option<ForceModelInput>, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(None);
    }
    if let Some(label) = value.as_string() {
        return Ok(Some(ForceModelInput::Label(label)));
    }
    if !is_plain_js_object(value) {
        return Err(type_error(
            "forceModel must be a force-model name or object",
        ));
    }
    reject_force_model_object(value)?;
    Ok(Some(ForceModelInput::Object(Box::new(ForceModelObject {
        kind: opt_string_prop(value, "kind", "forceModel.kind")?,
        two_body: opt_bool_prop(value, "twoBody", "forceModel.twoBody")?,
        two_body_mu_km3_s2: opt_f64_prop(value, "twoBodyMuKm3S2", "forceModel.twoBodyMuKm3S2")?,
        mu_km3_s2: opt_f64_prop(value, "muKm3S2", "forceModel.muKm3S2")?,
        re_km: opt_f64_prop(value, "reKm", "forceModel.reKm")?,
        j2: opt_f64_prop(value, "j2", "forceModel.j2")?,
        max_degree: opt_u16_prop(value, "maxDegree", "forceModel.maxDegree")?,
        max_order: opt_u16_prop(value, "maxOrder", "forceModel.maxOrder")?,
        degree: opt_u16_prop(value, "degree", "forceModel.degree")?,
        order: opt_u16_prop(value, "order", "forceModel.order")?,
        zonal: parse_component_js(
            &get_js_prop(value, "zonal", "forceModel")?,
            "forceModel.zonal",
            parse_zonal_js,
        )?,
        spherical_harmonic: parse_component_js(
            &get_js_prop(value, "sphericalHarmonic", "forceModel")?,
            "forceModel.sphericalHarmonic",
            parse_spherical_harmonic_js,
        )?,
        geopotential: parse_component_js(
            &get_js_prop(value, "geopotential", "forceModel")?,
            "forceModel.geopotential",
            parse_spherical_harmonic_js,
        )?,
        third_body: parse_component_js(
            &get_js_prop(value, "thirdBody", "forceModel")?,
            "forceModel.thirdBody",
            parse_third_body_js,
        )?,
        solid_earth_tide: parse_component_js(
            &get_js_prop(value, "solidEarthTide", "forceModel")?,
            "forceModel.solidEarthTide",
            parse_tide_js,
        )?,
        solid_earth_pole_tide: parse_component_js(
            &get_js_prop(value, "solidEarthPoleTide", "forceModel")?,
            "forceModel.solidEarthPoleTide",
            parse_pole_tide_js,
        )?,
        solar_radiation_pressure: parse_component_js(
            &get_js_prop(value, "solarRadiationPressure", "forceModel")?,
            "forceModel.solarRadiationPressure",
            parse_srp_js,
        )?,
        srp: parse_component_js(
            &get_js_prop(value, "srp", "forceModel")?,
            "forceModel.srp",
            parse_srp_js,
        )?,
        relativity: parse_component_js(
            &get_js_prop(value, "relativity", "forceModel")?,
            "forceModel.relativity",
            parse_relativity_js,
        )?,
        earth_radiation_pressure: parse_erp_js(&get_js_prop(
            value,
            "earthRadiationPressure",
            "forceModel",
        )?)?,
    }))))
}

pub(crate) const INTEGRATOR_OPTION_KEYS: &[&str] = &[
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

#[derive(Clone, Copy, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct IntegratorOptionsInput {
    pub(crate) abs_tol: Option<f64>,
    pub(crate) rel_tol: Option<f64>,
    pub(crate) initial_step_s: Option<f64>,
    pub(crate) min_step_s: Option<f64>,
    pub(crate) max_step_s: Option<f64>,
    pub(crate) max_steps: Option<u32>,
    pub(crate) method: Option<f64>,
    pub(crate) integration_selector: Option<f64>,
}

impl IntegratorOptionsInput {
    pub(crate) fn apply_to(
        self,
        mut options: IntegratorOptions,
    ) -> Result<IntegratorOptions, JsValue> {
        if let Some(abs_tol) = self.abs_tol {
            options = options.with_abs_tol(abs_tol);
        }
        if let Some(rel_tol) = self.rel_tol {
            options = options.with_rel_tol(rel_tol);
        }
        if let Some(initial_step_s) = self.initial_step_s {
            options = options.with_initial_step(initial_step_s);
        }
        if let Some(min_step_s) = self.min_step_s {
            options = options.with_min_step(min_step_s);
        }
        if let Some(max_step_s) = self.max_step_s {
            options = options.with_max_step(max_step_s);
        }
        if let Some(max_steps) = self.max_steps {
            options = options.with_max_steps(max_steps);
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
            options = options.with_method(Some(CoreIntegrationMethod::Automatic));
        } else if let Some(method) = self.method {
            options = options.with_method(Some(parse_integration_method(method)?));
        }
        Ok(options)
    }

    pub(crate) fn to_core(self, integrator: Option<&str>) -> Result<IntegratorOptions, JsValue> {
        self.apply_to(integrator_base(integrator, IntegratorOptions::default()))
    }
}

/// The options a stated integrator label starts from. `"dp54"` is
/// Dormand-Prince 5(4); without it `defaults` keeps its own method.
pub(crate) fn integrator_base(
    label: Option<&str>,
    defaults: IntegratorOptions,
) -> IntegratorOptions {
    if label == Some("dp54") {
        defaults.with_method(IntegratorOptions::for_kind(IntegratorKind::Dp54).method)
    } else {
        defaults
    }
}

pub(crate) fn integrator_kind(label: Option<&str>) -> Result<IntegratorKind, JsValue> {
    match label {
        None | Some("dp54") => Ok(IntegratorKind::Dp54),
        Some("rk4") => Ok(IntegratorKind::Rk4),
        Some(other) => Err(type_error(&format!(
            "invalid integrator {other:?}: expected \"dp54\" or \"rk4\""
        ))),
    }
}

/// The `muKm3S2` of a propagation request, which has to be positive.
pub(crate) fn stated_mu(mu_km3_s2: Option<f64>) -> Result<Option<f64>, JsValue> {
    if mu_km3_s2.is_some_and(|mu| !(mu.is_finite() && mu > 0.0)) {
        return Err(range_error("muKm3S2 must be finite and positive"));
    }
    Ok(mu_km3_s2)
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

/// Refuse a gravitational parameter for a force model that has its own.
fn refuse_mu(model: &str, mu_km3_s2: Option<f64>) -> Result<(), JsValue> {
    if agrees(&mu_km3_s2, &[MU_EARTH]) {
        return Ok(());
    }
    Err(type_error(&format!(
        "muKm3S2 is unsupported with forceModel {model:?}, which has its own gravitational parameter"
    )))
}

fn force_model_label(
    label: &str,
    mu_override_km3_s2: Option<f64>,
) -> Result<ForceModelKind, JsValue> {
    if label.starts_with("earth") {
        refuse_mu(label, mu_override_km3_s2)?;
    }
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
        .map_err(propagation_error),
        "composite" => Ok(ForceModelKind::composite(
            ForceModelComponents::earth_two_body().with_two_body_mu(mu),
        )),
        other => Err(type_error(&format!(
            "invalid forceModel {other:?}: expected \"two_body\", \"two_body_j2\", \"composite\", \"earth_phase_a\", or \"earth_phase_b\""
        ))),
    }
}

/// A component as the caller states it: `None` where it is not stated,
/// `Some(None)` where it is switched off.
type StatedComponent<C> = Option<Option<C>>;

fn read_component<T, C>(
    input: &Option<ComponentInput<T>>,
    read: impl Fn(&ComponentInput<T>) -> Result<Option<C>, JsValue>,
) -> Result<StatedComponent<C>, JsValue> {
    input.as_ref().map(read).transpose()
}

/// The component stated under one of two names, with the name that counts. One
/// that is switched off gives way to the other name.
fn one_component<'a, C: PartialEq>(
    first: &'a str,
    first_component: StatedComponent<C>,
    second: &'a str,
    second_component: StatedComponent<C>,
) -> Result<(&'a str, StatedComponent<C>), JsValue> {
    let first_stated = first_component.is_some();
    let is_stated = first_stated || second_component.is_some();
    let first_component = first_component.flatten();
    let name = if first_component.is_some() || (first_stated && second_component.is_none()) {
        first
    } else {
        second
    };
    let component = one_value(first, first_component, second, second_component.flatten())?;
    Ok((name, is_stated.then_some(component)))
}

fn force_model_object(
    object: &ForceModelObject,
    mu_override_km3_s2: Option<f64>,
) -> Result<ForceModelKind, JsValue> {
    let kind = object.kind.as_deref().unwrap_or("composite");
    let object_mu = one_value(
        "twoBodyMuKm3S2",
        object.two_body_mu_km3_s2,
        "muKm3S2",
        object.mu_km3_s2,
    )?;
    let stated_mu = one_value(
        "the gravitational parameter of forceModel",
        object_mu,
        "the muKm3S2 beside it",
        mu_override_km3_s2,
    )?;
    let max_degree = one_value("maxDegree", object.max_degree, "degree", object.degree)?;
    let max_order = one_value("maxOrder", object.max_order, "order", object.order)?;
    let zonal = read_component(&object.zonal, |input| {
        component_zonal(input).map(|zonal| (zonal.degrees != ZonalDegrees::NONE).then_some(zonal))
    })?;
    let (harmonic_name, harmonic) = one_component(
        "sphericalHarmonic",
        read_component(&object.spherical_harmonic, component_spherical_harmonic)?,
        "geopotential",
        read_component(&object.geopotential, component_spherical_harmonic)?,
    )?;
    let (pressure_name, pressure) = one_component(
        "solarRadiationPressure",
        read_component(&object.solar_radiation_pressure, component_srp)?,
        "srp",
        read_component(&object.srp, component_srp)?,
    )?;
    let third_body = read_component(&object.third_body, component_third_body)?;
    let solid_earth_tide = read_component(&object.solid_earth_tide, component_solid_earth_tide)?;
    let pole_tide = read_component(
        &object.solid_earth_pole_tide,
        component_solid_earth_pole_tide,
    )?;
    let relativity = read_component(&object.relativity, component_relativity)?;
    if kind.starts_with("earth") {
        refuse_mu(kind, stated_mu)?;
    }
    if object.two_body == Some(false) && kind == "composite" {
        let name = match object.two_body_mu_km3_s2 {
            Some(_) => "twoBodyMuKm3S2",
            None => "muKm3S2",
        };
        reject_unused("twoBody false", &[stated(name, stated_mu, &[MU_EARTH])])?;
    }
    let mu = stated_mu.unwrap_or(MU_EARTH);
    if object.earth_radiation_pressure.is_some() && kind != "composite" {
        return Err(type_error(
            "earthRadiationPressure requires a composite force model",
        ));
    }
    let two_body = ForceModelComponents::EMPTY.with_two_body_mu(mu);
    // The model of the kind and the components that it has.
    let (model, used) = match kind {
        "two_body" => (ForceModelKind::TwoBody { mu_km3_s2: mu }, two_body),
        "two_body_j2" => {
            let re_km = object.re_km.unwrap_or(RE_EARTH);
            let j2 = object.j2.unwrap_or(J2_EARTH);
            let coefficients = ZonalCoefficients {
                j2,
                ..ZonalCoefficients::default()
            };
            let zonal = ZonalGravity::new(mu, re_km, ZonalDegrees::J2_ONLY, coefficients);
            (
                ForceModelKind::TwoBodyJ2 {
                    mu_km3_s2: mu,
                    re_km,
                    j2,
                },
                two_body.with_zonal(zonal),
            )
        }
        "earth_phase_a" | "earthPhaseA" => {
            let components = ForceModelComponents::earth_phase_a(pressure.flatten());
            (ForceModelKind::composite(components), components)
        }
        "earth_phase_b" | "earthPhaseB" => {
            let (degree, order) = spherical_degree_order(max_degree, max_order);
            let components = ForceModelComponents::earth_phase_b(degree, order, pressure.flatten())
                .map_err(propagation_error)?;
            (ForceModelKind::composite(components), components)
        }
        "composite" => {
            let components = ForceModelComponents {
                two_body_mu_km3_s2: object.two_body.unwrap_or(true).then_some(mu),
                zonal: zonal.flatten(),
                spherical_harmonic: harmonic.flatten(),
                third_body: third_body.flatten(),
                solid_earth_tide: solid_earth_tide.flatten(),
                solid_earth_pole_tide: pole_tide.flatten(),
                solar_radiation_pressure: pressure.flatten(),
                earth_radiation_pressure: object
                    .earth_radiation_pressure
                    .as_ref()
                    .map(EarthRadiationPressureInput::to_core)
                    .transpose()?,
                relativity: relativity.flatten(),
            };
            (composite_model(components), components)
        }
        other => {
            return Err(type_error(&format!(
                "invalid forceModel.kind {other:?}: expected \"two_body\", \"two_body_j2\", \"composite\", \"earth_phase_a\", or \"earth_phase_b\""
            )));
        }
    };

    let mode = format!("the force model {kind:?}");
    if kind != "composite" {
        reject_unused(
            &mode,
            &[
                stated("twoBody", object.two_body, &[true]),
                stated("zonal", zonal, &[used.zonal]),
                stated(harmonic_name, harmonic, &[used.spherical_harmonic]),
                stated("thirdBody", third_body, &[used.third_body]),
                stated("solidEarthTide", solid_earth_tide, &[used.solid_earth_tide]),
                stated(
                    "solidEarthPoleTide",
                    pole_tide,
                    &[used.solid_earth_pole_tide],
                ),
                stated(pressure_name, pressure, &[used.solar_radiation_pressure]),
                stated("relativity", relativity, &[used.relativity]),
            ],
        )?;
    }
    if kind != "two_body_j2" {
        reject_unused(
            &mode,
            &[
                stated("reKm", object.re_km, &[RE_EARTH]),
                stated("j2", object.j2, &[J2_EARTH]),
            ],
        )?;
    }
    if !matches!(kind, "earth_phase_b" | "earthPhaseB") {
        let degree_name = match object.max_degree {
            Some(_) => "maxDegree",
            None => "degree",
        };
        let order_name = match object.max_order {
            Some(_) => "maxOrder",
            None => "order",
        };
        reject_unused(
            &mode,
            &[
                stated(
                    degree_name,
                    max_degree,
                    &[DEFAULT_SPHERICAL_HARMONIC_DEGREE],
                ),
                stated(order_name, max_order, &[DEFAULT_SPHERICAL_HARMONIC_DEGREE]),
            ],
        )?;
    }
    Ok(model)
}

/// A composite as the simpler model that it equals, if there is one.
fn composite_model(components: ForceModelComponents) -> ForceModelKind {
    let ForceModelComponents {
        two_body_mu_km3_s2: Some(mu),
        zonal,
        ..
    } = components
    else {
        return ForceModelKind::composite(components);
    };
    let mut simple = ForceModelComponents::EMPTY.with_two_body_mu(mu);
    if components == simple {
        return ForceModelKind::TwoBody { mu_km3_s2: mu };
    }
    if let Some(zonal) = zonal {
        simple = simple.with_zonal(zonal);
        if components == simple && is_default_j2_only(&zonal, mu) {
            return ForceModelKind::TwoBodyJ2 {
                mu_km3_s2: mu,
                re_km: zonal.re_km,
                j2: zonal.coefficients.j2,
            };
        }
    }
    ForceModelKind::composite(components)
}

fn spherical_degree_order(max_degree: Option<u16>, max_order: Option<u16>) -> (u16, u16) {
    let degree = max_degree.unwrap_or(DEFAULT_SPHERICAL_HARMONIC_DEGREE);
    (degree, max_order.unwrap_or(degree))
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
    let (max_degree, max_order) = spherical_degree_order(
        one_value("maxDegree", input.max_degree, "degree", input.degree)?,
        one_value("maxOrder", input.max_order, "order", input.order)?,
    );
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
    .map_err(propagation_error)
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
    let through = input
        .max_degree
        .map(ZonalDegrees::through)
        .transpose()
        .map_err(propagation_error)?;
    let selected = [input.j2, input.j3, input.j4, input.j5, input.j6];
    let degrees = if selected.iter().any(Option::is_some) {
        let [j2, j3, j4, j5, j6] = selected.map(|degree| degree.unwrap_or(false));
        let degrees = ZonalDegrees { j2, j3, j4, j5, j6 };
        reject_unused(
            "a selection by j2 to j6",
            &[stated(
                "zonal.maxDegree",
                through,
                &[degrees, ZonalDegrees::J2_THROUGH_J6],
            )],
        )?;
        degrees
    } else {
        through.unwrap_or(ZonalDegrees::J2_THROUGH_J6)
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
    reject_unused(
        "a zonal degree that is not selected",
        &[
            stated(
                "zonal.coefficients.j2",
                (!degrees.j2).then_some(coefficients.j2),
                &[defaults.j2],
            ),
            stated(
                "zonal.coefficients.j3",
                (!degrees.j3).then_some(coefficients.j3),
                &[defaults.j3],
            ),
            stated(
                "zonal.coefficients.j4",
                (!degrees.j4).then_some(coefficients.j4),
                &[defaults.j4],
            ),
            stated(
                "zonal.coefficients.j5",
                (!degrees.j5).then_some(coefficients.j5),
                &[defaults.j5],
            ),
            stated(
                "zonal.coefficients.j6",
                (!degrees.j6).then_some(coefficients.j6),
                &[defaults.j6],
            ),
        ],
    )?;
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
                sun: input.sun.unwrap_or(defaults.bodies.sun),
                moon: input.moon.unwrap_or(defaults.bodies.moon),
            };
            reject_unused(
                "a body that is switched off",
                &[
                    stated(
                        "thirdBody.gmSunKm3S2",
                        input.gm_sun_km3_s2.filter(|_| !bodies.sun),
                        &[defaults.gm_sun_km3_s2],
                    ),
                    stated(
                        "thirdBody.gmMoonKm3S2",
                        input.gm_moon_km3_s2.filter(|_| !bodies.moon),
                        &[defaults.gm_moon_km3_s2],
                    ),
                ],
            )?;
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
        ComponentInput::Object(input) => Ok(Some(input.to_core())),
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
    input: &ComponentInput<PoleTideInput>,
) -> Result<Option<SolidEarthPoleTideGravity>, JsValue> {
    match input {
        ComponentInput::Enabled(false) => Ok(None),
        ComponentInput::Enabled(true) => Ok(Some(SolidEarthPoleTideGravity::default())),
        ComponentInput::Object(input) => Ok(Some(input.to_core())),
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
    if let Some(ratio) = input.area_to_mass_m2_kg {
        let options = match (input.area_m2, input.mass_kg) {
            (Some(area_m2), Some(mass_kg)) => [
                stated(
                    "areaM2",
                    Some(Rounded(area_m2 / mass_kg)),
                    &[Rounded(ratio)],
                ),
                stated("massKg", None::<f64>, &[]),
            ],
            (area_m2, mass_kg) => [
                stated("areaM2", area_m2, &[]),
                stated("massKg", mass_kg, &[]),
            ],
        };
        reject_unused("areaToMassM2Kg", &options)?;
    }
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
        (None, None) => SolarRadiationPressure::new(cr, area_to_mass).map_err(propagation_error),
        _ => SolarRadiationPressure::with_pressure(
            cr,
            area_to_mass,
            input
                .pressure_n_m2
                .unwrap_or(sidereon_core::astro::constants::astro::SOLAR_RADIATION_PRESSURE_N_M2),
            input
                .au_km
                .unwrap_or(sidereon_core::astro::constants::astro::AU_KM),
        )
        .map_err(propagation_error),
    }?;
    if let Some(function) = input.shadow_function {
        let function = crate::events::shadow_function(function)?;
        if function == CoreShadowFunction::Conical && input.moon_eclipse == Some(true) {
            return Err(type_error(
                "moonEclipse true contradicts ShadowFunction.Conical, which has no shadow of the Moon",
            ));
        }
        model = model.with_shadow_function(function);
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
