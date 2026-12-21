//! SP3-anchored numerical orbit fitting and residual ledgers.
//!
//! The functions in this module decode existing SP3 handles or precise-sample
//! arrays, call `sidereon_core::orbit_determination`, and serialize the report.

use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

use sidereon_core::astro::frames::orientation::TdbEarthOrientationProvider;
use sidereon_core::astro::math::least_squares::{SolveOptions, TrustRegionSolve};
use sidereon_core::astro::propagator::{
    ForceModelKind, IntegrationMethod as CoreIntegrationMethod, IntegratorKind, IntegratorOptions,
    StatePropagator as CoreStatePropagator,
};
use sidereon_core::astro::state::CartesianState as CoreCartesianState;
use sidereon_core::astro::time::model::{Instant as CoreInstant, InstantRepr, TimeScale};
use sidereon_core::ephemeris::{
    fit_all_sp3_ecef_precise_orbits as core_fit_all_sp3_ecef_precise_orbits,
    fit_precise_ephemeris_sample_orbit as core_fit_precise_ephemeris_sample_orbit,
    fit_sp3_ecef_precise_orbit as core_fit_sp3_ecef_precise_orbit,
    fit_sp3_ecef_precise_orbits as core_fit_sp3_ecef_precise_orbits,
    fit_sp3_precise_orbit as core_fit_sp3_precise_orbit, OrbitArcSpan, OrbitFitCovariance,
    OrbitFitOptions, OrbitFitReport, OrbitFitSolution, OrbitResidualLedger, OrbitResidualStats,
    OrientedPreciseEphemerisStateSample as CoreOrientedStateSample,
    PreciseEphemerisStateSample as CoreStateSample,
};
use sidereon_core::geometry_quality::GeometryQualityThresholds;
use sidereon_core::orbit_determination::{
    self as core_od, OrbitFitEstimator as CoreOrbitFitEstimator,
};
use sidereon_core::{GnssSatelliteId, GnssSystem};

use crate::domain_error::propagation_error;
use crate::earth_orientation::EarthOrientation;
use crate::error::{
    engine_error, index_arg, range_error, reject_unknown_keys, type_error, ut1_validity,
    validated_object,
};
use crate::force_model_input::{
    force_model_kind, get_js_prop, integrator_kind, is_plain_js_object, opt_f64_prop,
    opt_string_prop, opt_usize_prop, parse_drag_js, parse_force_model_js,
    parse_integrator_options_js, INTEGRATOR_OPTION_KEYS,
};
use crate::geometry_quality::GeometryQualityJs;
use crate::orbit_state::CartesianState;
use crate::precise_samples::{
    decode_core_samples, instant_from_js, instant_to_js, j2000_to_split, InstantJs,
};
use crate::sp3::{instant_to_j2000_seconds, Sp3};

/// Least-squares estimator for a state-only precise-orbit fit.
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum OrbitFitEstimator {
    /// Try normalized QR and recover with trust region if it fails.
    Auto,
    /// Orekit normalized Gauss–Newton QR with six Cartesian drivers.
    NormalizedQr,
    /// Levenberg-damped solver with a finite-difference Jacobian.
    TrustRegion,
}

impl From<OrbitFitEstimator> for CoreOrbitFitEstimator {
    fn from(value: OrbitFitEstimator) -> Self {
        match value {
            OrbitFitEstimator::Auto => Self::Auto,
            OrbitFitEstimator::NormalizedQr => Self::NormalizedQr,
            OrbitFitEstimator::TrustRegion => Self::TrustRegion,
        }
    }
}

impl TryFrom<CoreOrbitFitEstimator> for OrbitFitEstimator {
    type Error = JsValue;

    fn try_from(value: CoreOrbitFitEstimator) -> Result<Self, JsValue> {
        match value {
            CoreOrbitFitEstimator::Auto => Ok(Self::Auto),
            CoreOrbitFitEstimator::NormalizedQr => Ok(Self::NormalizedQr),
            CoreOrbitFitEstimator::TrustRegion => Ok(Self::TrustRegion),
            _ => Err(range_error("unsupported OrbitFitEstimator value")),
        }
    }
}

#[wasm_bindgen(typescript_custom_section)]
const TS_ORBIT_FIT: &str = r#"
export type OrbitFitLinearSolve =
  | "nalgebraLu"
  | "nalgebra_lu"
  | "ownedGaussianFirstTie"
  | "owned_gaussian_first_tie";
export type OrbitFitEstimatorInput =
  | OrbitFitEstimator
  | "auto"
  | "normalizedQr"
  | "normalized_qr"
  | "trustRegion"
  | "trust_region";
export type OrbitFitSpaceWeatherInput = SpaceWeatherSourceInput;
export interface OrbitFitOptions {
  estimator?: OrbitFitEstimatorInput;
  forceModel?: unknown;
  muKm3S2?: number;
  integrator?: string;
  /** Numerical integration overrides. */
  integratorOptions?:
    | IntegratorOptions
    | (Record<string, number> & {
        /** Accepted for compatibility and ignored. */
        denseOutput?: number;
      });
  solverOptions?: { gtol?: number; ftol?: number; xtol?: number; maxNfev?: number };
  linearSolve?: OrbitFitLinearSolve;
  /** Finite positive cutoffs; unknown names are refused. */
  geometryThresholds?: GeometryQualityThresholdsInput | null;
  minLedgerSamples?: number;
  drag?: unknown;
  /** Optional per-epoch space-weather table (with optional policy) or fixed values for drag. */
  spaceWeather?: OrbitFitSpaceWeatherInput | null;
  /** Optional propagation context (e.g. custom EOP/body-fixed provider or DE ephemeris). */
  propagationContext?: PropagationContext | null;
}
export type OrbitFitCovariance =
  | { kind: "estimated"; matrix: number[][] }
  | { kind: "unbounded" };
export interface OrbitResidualStats {
  radialRmsM: number; alongRmsM: number; crossRmsM: number; rms3dM: number;
  n: number; lowSampleCount: boolean;
}
export interface OrbitArcSpan {
  timeScale: string; startJ2000S: number; endJ2000S: number; durationS: number;
}
export interface OrbitFitSolution {
  satellite: string; initialEpochS: number; initialPositionKm: number[];
  initialVelocityKmS: number[]; covariance: OrbitFitCovariance;
  geometryQuality: Record<string, unknown>; seedRms3dM: number; fitRms3dM: number;
  iterations: number;
}
export interface OrbitFitReport {
  fits: OrbitFitSolution[];
  ledger: {
    perSatellite: Array<{ satellite: string; stats: OrbitResidualStats }>;
    perConstellation: Array<{ system: string; stats: OrbitResidualStats }>;
    arcSpan: OrbitArcSpan;
  };
}
"#;

fn to_js<T: Serialize>(value: &T) -> Result<JsValue, JsValue> {
    value
        .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
        .map_err(|e| engine_error(format!("failed to serialize result: {e}")))
}

fn parse_satellite(token: &str) -> Result<GnssSatelliteId, JsValue> {
    token
        .parse::<GnssSatelliteId>()
        .map_err(|e| type_error(&format!("invalid satellite token {token:?}: {e}")))
}

fn parse_satellites(value: JsValue) -> Result<Vec<GnssSatelliteId>, JsValue> {
    let tokens: Vec<String> = serde_wasm_bindgen::from_value(value)
        .map_err(|e| type_error(&format!("invalid satellites: {e}")))?;
    tokens.iter().map(|token| parse_satellite(token)).collect()
}

fn parse_estimator_js(
    value: &JsValue,
    default: CoreOrbitFitEstimator,
) -> Result<CoreOrbitFitEstimator, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(default);
    }
    if let Some(number) = value.as_f64() {
        const VALUES: [CoreOrbitFitEstimator; 3] = [
            CoreOrbitFitEstimator::Auto,
            CoreOrbitFitEstimator::NormalizedQr,
            CoreOrbitFitEstimator::TrustRegion,
        ];
        return VALUES
            .get(index_arg(number, "estimator")?)
            .copied()
            .ok_or_else(|| range_error("estimator must be an OrbitFitEstimator value"));
    }
    if let Some(label) = value.as_string() {
        return match label.as_str() {
            "auto" => Ok(CoreOrbitFitEstimator::Auto),
            "normalizedQr" | "normalized_qr" => Ok(CoreOrbitFitEstimator::NormalizedQr),
            "trustRegion" | "trust_region" => Ok(CoreOrbitFitEstimator::TrustRegion),
            other => Err(type_error(&format!(
                "invalid orbit estimator {other:?}: expected \"auto\", \"normalizedQr\", or \"trustRegion\""
            ))),
        };
    }
    Err(type_error(
        "estimator must be an OrbitFitEstimator value or string label",
    ))
}

fn parse_solver_options_js(
    value: &JsValue,
    defaults: SolveOptions,
    strict_keys: bool,
) -> Result<SolveOptions, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(defaults);
    }
    if !is_plain_js_object(value) {
        return Err(type_error("solverOptions must be an object"));
    }
    if strict_keys {
        reject_unknown_keys(
            value,
            "solver options",
            &["gtol", "ftol", "xtol", "maxNfev"],
        )?;
    }
    let mut options = defaults;
    if let Some(gtol) = opt_f64_prop(value, "gtol", "solverOptions.gtol")? {
        options.gtol = gtol;
    }
    if let Some(ftol) = opt_f64_prop(value, "ftol", "solverOptions.ftol")? {
        options.ftol = ftol;
    }
    if let Some(xtol) = opt_f64_prop(value, "xtol", "solverOptions.xtol")? {
        options.xtol = xtol;
    }
    if let Some(max_nfev) = opt_usize_prop(value, "maxNfev", "solverOptions.maxNfev")? {
        options.max_nfev = max_nfev;
    }
    Ok(options)
}

fn linear_solve(
    label: Option<String>,
    default: TrustRegionSolve,
) -> Result<TrustRegionSolve, JsValue> {
    match label.as_deref() {
        None => Ok(default),
        Some("nalgebraLu" | "nalgebra_lu") => Ok(TrustRegionSolve::NalgebraLu),
        Some("ownedGaussianFirstTie" | "owned_gaussian_first_tie") => {
            Ok(TrustRegionSolve::OwnedGaussianFirstTie)
        }
        Some(other) => Err(type_error(&format!(
            "invalid orbit linearSolve {other:?}: expected \"nalgebraLu\" or \"ownedGaussianFirstTie\""
        ))),
    }
}

const ORBIT_FIT_OPTION_KEYS: &[&str] = &[
    "estimator",
    "forceModel",
    "muKm3S2",
    "integrator",
    "integratorOptions",
    "solverOptions",
    "linearSolve",
    "geometryThresholds",
    "minLedgerSamples",
    "drag",
    "spaceWeather",
    "propagationContext",
];

fn parse_geometry_thresholds(
    value: &JsValue,
    defaults: GeometryQualityThresholds,
) -> Result<GeometryQualityThresholds, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(defaults);
    }
    if let Ok(ptr) = js_sys::Reflect::get(value, &JsValue::from_str("__wbg_ptr")) {
        if ptr.as_f64() == Some(0.0) {
            return Err(type_error("geometryThresholds handle has been freed"));
        }
    }
    reject_unknown_keys(value, "geometryThresholds", &["condCutoff", "gdopCutoff"])?;
    let cond_val = js_sys::Reflect::get(value, &JsValue::from_str("condCutoff"))?;
    let cond_cutoff = if cond_val.is_undefined() || cond_val.is_null() {
        defaults.cond_cutoff
    } else {
        let v = cond_val
            .as_f64()
            .ok_or_else(|| type_error("geometryThresholds.condCutoff must be a number"))?;
        if !(v.is_finite() && v > 0.0) {
            return Err(range_error(
                "geometryThresholds.condCutoff must be finite and positive",
            ));
        }
        v
    };
    let gdop_val = js_sys::Reflect::get(value, &JsValue::from_str("gdopCutoff"))?;
    let gdop_cutoff = if gdop_val.is_undefined() || gdop_val.is_null() {
        defaults.gdop_cutoff
    } else {
        let v = gdop_val
            .as_f64()
            .ok_or_else(|| type_error("geometryThresholds.gdopCutoff must be a number"))?;
        if !(v.is_finite() && v > 0.0) {
            return Err(range_error(
                "geometryThresholds.gdopCutoff must be finite and positive",
            ));
        }
        v
    };
    Ok(GeometryQualityThresholds {
        cond_cutoff,
        gdop_cutoff,
    })
}

fn require_pos_finite(value: f64, path: &str) -> Result<(), JsValue> {
    if value.is_finite() && value > 0.0 {
        Ok(())
    } else {
        Err(range_error(&format!(
            "{path} must be a finite positive number"
        )))
    }
}

fn require_finite_val(value: f64, path: &str) -> Result<(), JsValue> {
    if value.is_finite() {
        Ok(())
    } else {
        Err(range_error(&format!("{path} must be a finite number")))
    }
}

fn validate_gap_fit_force_model(
    force_model: &ForceModelKind,
    has_body_fixed_provider: bool,
) -> Result<(), JsValue> {
    match force_model {
        ForceModelKind::TwoBody { mu_km3_s2 } => {
            require_finite_val(*mu_km3_s2, "gapFit.fit.forceModel.muKm3S2")?;
        }
        ForceModelKind::TwoBodyJ2 {
            mu_km3_s2,
            re_km,
            j2,
        } => {
            require_finite_val(*mu_km3_s2, "gapFit.fit.forceModel.muKm3S2")?;
            require_finite_val(*re_km, "gapFit.fit.forceModel.reKm")?;
            require_finite_val(*j2, "gapFit.fit.forceModel.j2")?;
        }
        ForceModelKind::Composite { components } => {
            if let Some(mu) = components.two_body_mu_km3_s2 {
                require_finite_val(mu, "gapFit.fit.forceModel.twoBodyMuKm3S2")?;
            }
            if let Some(zonal) = &components.zonal {
                require_finite_val(zonal.mu_km3_s2, "gapFit.fit.forceModel.zonal.muKm3S2")?;
                require_finite_val(zonal.re_km, "gapFit.fit.forceModel.zonal.reKm")?;
                if zonal.degrees.j2 {
                    require_finite_val(zonal.coefficients.j2, "gapFit.fit.forceModel.zonal.j2")?;
                }
                if zonal.degrees.j3 {
                    require_finite_val(zonal.coefficients.j3, "gapFit.fit.forceModel.zonal.j3")?;
                }
                if zonal.degrees.j4 {
                    require_finite_val(zonal.coefficients.j4, "gapFit.fit.forceModel.zonal.j4")?;
                }
                if zonal.degrees.j5 {
                    require_finite_val(zonal.coefficients.j5, "gapFit.fit.forceModel.zonal.j5")?;
                }
                if zonal.degrees.j6 {
                    require_finite_val(zonal.coefficients.j6, "gapFit.fit.forceModel.zonal.j6")?;
                }
            }
            if let Some(tb) = &components.third_body {
                if tb.bodies.sun {
                    require_finite_val(
                        tb.gm_sun_km3_s2,
                        "gapFit.fit.forceModel.thirdBody.gmSunKm3S2",
                    )?;
                }
                if tb.bodies.moon {
                    require_finite_val(
                        tb.gm_moon_km3_s2,
                        "gapFit.fit.forceModel.thirdBody.gmMoonKm3S2",
                    )?;
                }
            }
            if let Some(rel) = &components.relativity {
                require_finite_val(rel.mu_km3_s2, "gapFit.fit.forceModel.relativity.muKm3S2")?;
                if rel.c_km_s != f64::INFINITY {
                    require_pos_finite(rel.c_km_s, "gapFit.fit.forceModel.relativity.cKmS")?;
                }
            }
            if !has_body_fixed_provider {
                if components
                    .spherical_harmonic
                    .is_some_and(|cfg| cfg.max_order > 0)
                {
                    return Err(propagation_error(
                        sidereon_core::astro::error::PropagationError::InvalidInput(
                            "non-zonal spherical-harmonic gravity requires a body-fixed frame provider"
                                .to_string(),
                        ),
                    ));
                }
                if components.solid_earth_tide.is_some()
                    || components.solid_earth_pole_tide.is_some()
                {
                    return Err(propagation_error(
                        sidereon_core::astro::error::PropagationError::InvalidInput(
                            "solid Earth tide geopotential forces require a body-fixed frame provider"
                                .to_string(),
                        ),
                    ));
                }
            }
        }
    }
    Ok(())
}

fn validate_gap_fit_integrator(
    integ: &IntegratorOptions,
    method: CoreIntegrationMethod,
    scale_abs_tol_to_m: bool,
) -> Result<(), JsValue> {
    require_pos_finite(
        integ.initial_step,
        "gapFit.fit.integratorOptions.initialStepS",
    )?;
    require_pos_finite(integ.max_step, "gapFit.fit.integratorOptions.maxStepS")?;
    match method {
        CoreIntegrationMethod::DormandPrince853 => {
            if !(integ.min_step.is_finite() && integ.min_step >= 0.0) {
                return Err(range_error(
                    "gapFit.fit.integratorOptions.minStepS must be a finite non-negative number",
                ));
            }
            if integ.min_step > integ.max_step {
                return Err(range_error(
                    "gapFit.fit.integratorOptions.minStepS must not exceed maxStepS",
                ));
            }
            require_pos_finite(integ.abs_tol, "gapFit.fit.integratorOptions.absTol")?;
            if scale_abs_tol_to_m && !(integ.abs_tol * 1.0e3).is_finite() {
                return Err(range_error(
                    "gapFit.fit.integratorOptions.absTol must be finite when scaled to metres",
                ));
            }
            require_pos_finite(integ.rel_tol, "gapFit.fit.integratorOptions.relTol")?;
        }
        CoreIntegrationMethod::DormandPrince54 => {
            require_pos_finite(integ.min_step, "gapFit.fit.integratorOptions.minStepS")?;
            require_pos_finite(integ.abs_tol, "gapFit.fit.integratorOptions.absTol")?;
            if scale_abs_tol_to_m && !(integ.abs_tol * 1.0e3).is_finite() {
                return Err(range_error(
                    "gapFit.fit.integratorOptions.absTol must be finite when scaled to metres",
                ));
            }
            require_pos_finite(integ.rel_tol, "gapFit.fit.integratorOptions.relTol")?;
        }
        CoreIntegrationMethod::RungeKutta4 => {
            require_pos_finite(integ.min_step, "gapFit.fit.integratorOptions.minStepS")?;
        }
        _ => {}
    }
    Ok(())
}

fn validate_gap_fit_normalized_qr(options: &OrbitFitOptions) -> Result<(), JsValue> {
    let legacy = IntegratorOptions::default();
    let qr_default = core_od::OrbitParameterFitOptions::default().integrator_options;
    let mut integ = options.integrator_options;
    if integ.method.is_none() {
        integ.method = Some(CoreIntegrationMethod::Automatic);
    }
    if integ.abs_tol == legacy.abs_tol {
        integ.abs_tol = qr_default.abs_tol;
    }
    if integ.min_step == legacy.min_step {
        integ.min_step = qr_default.min_step;
    }
    if integ.max_step == legacy.max_step {
        integ.max_step = qr_default.max_step;
    }
    let method = match integ
        .method
        .filter(|&m| m != CoreIntegrationMethod::Automatic)
    {
        Some(m) => m,
        None => match options.integrator {
            IntegratorKind::Rk4 => CoreIntegrationMethod::RungeKutta4,
            IntegratorKind::Dp54 => CoreIntegrationMethod::DormandPrince853,
        },
    };
    validate_gap_fit_integrator(&integ, method, true)?;

    let central_mu_km3_s2 = match options.force_model {
        ForceModelKind::TwoBody { mu_km3_s2 } | ForceModelKind::TwoBodyJ2 { mu_km3_s2, .. } => {
            mu_km3_s2
        }
        ForceModelKind::Composite { components } => components
            .two_body_mu_km3_s2
            .unwrap_or(sidereon_core::astro::constants::MU_EARTH),
    };
    let central_mu_m3_s2 = central_mu_km3_s2 * 1.0e9;
    if !(central_mu_m3_s2.is_finite() && central_mu_m3_s2 > 0.0) {
        return Err(range_error(
            "gapFit.fit.forceModel central gravitational parameter must be finite and positive for normalizedQr",
        ));
    }
    Ok(())
}

fn validate_gap_fit_trust_region(options: &OrbitFitOptions) -> Result<(), JsValue> {
    let solver = &options.solver_options;
    require_pos_finite(solver.gtol, "gapFit.fit.solverOptions.gtol")?;
    require_pos_finite(solver.ftol, "gapFit.fit.solverOptions.ftol")?;
    require_pos_finite(solver.xtol, "gapFit.fit.solverOptions.xtol")?;
    let integ = &options.integrator_options;
    let method = match integ
        .method
        .filter(|&m| m != CoreIntegrationMethod::Automatic)
    {
        Some(m) => m,
        None => match options.integrator {
            IntegratorKind::Rk4 => CoreIntegrationMethod::RungeKutta4,
            IntegratorKind::Dp54 => CoreIntegrationMethod::DormandPrince54,
        },
    };
    validate_gap_fit_integrator(integ, method, false)
}

fn validate_gap_fit_options(options: &OrbitFitOptions) -> Result<(), JsValue> {
    if options.min_ledger_samples == 0 {
        return Err(range_error("gapFit.fit.minLedgerSamples must be positive"));
    }
    if options.solver_options.max_nfev == 0 {
        return Err(range_error(
            "gapFit.fit.solverOptions.maxNfev must be positive",
        ));
    }
    if options.integrator_options.max_steps == 0 {
        return Err(range_error(
            "gapFit.fit.integratorOptions.maxSteps must be positive",
        ));
    }

    validate_gap_fit_force_model(
        &options.force_model,
        options
            .propagation_context
            .body_fixed_frame_provider()
            .is_some(),
    )?;
    // The engine assembles the forces from the force model, the drag and the
    // space weather together. The initial state plays no part in it.
    CoreStatePropagator {
        initial: CoreCartesianState::new(0.0, [0.0; 3], [0.0; 3]),
        force_model: options.force_model,
        integrator: options.integrator,
        options: options.integrator_options,
        drag: options.drag,
        space_weather: options.space_weather.clone(),
    }
    .force_model_with_drag()
    .map_err(propagation_error)?;

    let defaults = OrbitFitOptions::default();
    let solver = &options.solver_options;
    let custom_tr = options.linear_solve != defaults.linear_solve
        || solver.gtol != defaults.solver_options.gtol
        || solver.ftol != defaults.solver_options.ftol
        || solver.xtol != defaults.solver_options.xtol;
    match options.estimator {
        CoreOrbitFitEstimator::NormalizedQr => validate_gap_fit_normalized_qr(options)?,
        CoreOrbitFitEstimator::TrustRegion => validate_gap_fit_trust_region(options)?,
        CoreOrbitFitEstimator::Auto if custom_tr => validate_gap_fit_trust_region(options)?,
        CoreOrbitFitEstimator::Auto => {
            if let Err(qr_err) = validate_gap_fit_normalized_qr(options) {
                if validate_gap_fit_trust_region(options).is_err() {
                    return Err(qr_err);
                }
            }
        }
        _ => {}
    }
    Ok(())
}

fn orbit_options_impl(
    input: JsValue,
    strict_keys: bool,
    default_earth_phase_a: bool,
) -> Result<OrbitFitOptions, JsValue> {
    let defaults = OrbitFitOptions::default();
    let mut options = OrbitFitOptions::default();
    if input.is_undefined() || input.is_null() {
        if !default_earth_phase_a {
            options.force_model = force_model_kind(None, None)?;
        }
        return Ok(options);
    }
    if !is_plain_js_object(&input) {
        return Err(type_error(if strict_keys {
            "gapFit.fit must be an object"
        } else {
            "orbit-fit options must be an object"
        }));
    }
    let ctx_name = if strict_keys {
        "gapFit.fit"
    } else {
        "orbit-fit options"
    };
    if strict_keys {
        reject_unknown_keys(&input, "gapFit.fit", ORBIT_FIT_OPTION_KEYS)?;
    }

    let sw_val = get_js_prop(&input, "spaceWeather", ctx_name)?;
    let space_weather = if sw_val.is_undefined() || sw_val.is_null() {
        None
    } else {
        Some(crate::space_weather::clone_space_weather_source_from_js(
            &sw_val,
        )?)
    };
    let ctx_val = get_js_prop(&input, "propagationContext", ctx_name)?;
    let propagation_context = if ctx_val.is_undefined() || ctx_val.is_null() {
        None
    } else {
        Some(crate::earth_orientation::clone_propagation_context_from_js(
            &ctx_val,
        )?)
    };
    let gt_val = get_js_prop(&input, "geometryThresholds", ctx_name)?;
    let geometry_thresholds = parse_geometry_thresholds(&gt_val, defaults.geometry_thresholds)?;

    let estimator = parse_estimator_js(
        &get_js_prop(&input, "estimator", ctx_name)?,
        defaults.estimator,
    )?;
    let mu_km3_s2 = opt_f64_prop(&input, "muKm3S2", "muKm3S2")?;
    let force_model_input = parse_force_model_js(&get_js_prop(&input, "forceModel", ctx_name)?)?;
    let integrator_label = opt_string_prop(&input, "integrator", "integrator")?;
    // `OrbitFitOptions` declares `denseOutput` as accepted and ignored.
    let integrator_keys = [INTEGRATOR_OPTION_KEYS, &["denseOutput"]].concat();
    let integrator_options: IntegratorOptions = parse_integrator_options_js(
        &get_js_prop(&input, "integratorOptions", ctx_name)?,
        defaults.integrator_options,
        strict_keys.then_some(integrator_keys.as_slice()),
    )?;
    if !(integrator_options.initial_step.is_finite() && integrator_options.initial_step > 0.0) {
        return Err(range_error(
            "integratorOptions.initialStepS must be a finite positive number",
        ));
    }
    let solver_opts = parse_solver_options_js(
        &get_js_prop(&input, "solverOptions", ctx_name)?,
        defaults.solver_options,
        strict_keys,
    )?;
    let linear_solve_label = opt_string_prop(&input, "linearSolve", "linearSolve")?;
    let min_ledger_samples = opt_usize_prop(&input, "minLedgerSamples", "minLedgerSamples")?;
    let drag = parse_drag_js(&get_js_prop(&input, "drag", ctx_name)?, strict_keys)?;

    options.estimator = estimator;
    options.force_model =
        if default_earth_phase_a && force_model_input.is_none() && mu_km3_s2.is_none() {
            defaults.force_model
        } else {
            force_model_kind(force_model_input.as_ref(), mu_km3_s2)?
        };
    options.integrator = integrator_kind(integrator_label.as_deref())?;
    options.integrator_options = integrator_options;
    options.solver_options = solver_opts;
    options.linear_solve = linear_solve(linear_solve_label, defaults.linear_solve)?;
    options.geometry_thresholds = geometry_thresholds;
    options.min_ledger_samples = min_ledger_samples.unwrap_or(defaults.min_ledger_samples);
    options.drag = drag;
    options.space_weather = space_weather;
    options.propagation_context = propagation_context.unwrap_or(defaults.propagation_context);
    Ok(options)
}

pub(crate) fn orbit_options(input: JsValue) -> Result<OrbitFitOptions, JsValue> {
    orbit_options_impl(input, false, false)
}

pub(crate) fn orbit_options_for_gap_fit(input: JsValue) -> Result<OrbitFitOptions, JsValue> {
    let options = orbit_options_impl(input, true, true)?;
    validate_gap_fit_options(&options)?;
    Ok(options)
}

/// Build `OrbitFitOptions` matching core `OrbitFitOptions::trust_region(linearSolve)`.
#[wasm_bindgen(js_name = orbitFitOptionsTrustRegion, unchecked_return_type = "OrbitFitOptions")]
pub fn orbit_fit_options_trust_region(
    #[wasm_bindgen(unchecked_optional_param_type = "OrbitFitLinearSolve | null")]
    linear_solve_label: Option<String>,
) -> Result<JsValue, JsValue> {
    let solve = linear_solve(linear_solve_label, OrbitFitOptions::default().linear_solve)?;
    let core = OrbitFitOptions::trust_region(solve);
    let estimator: OrbitFitEstimator = core.estimator.try_into()?;
    let linear_solve_str = match core.linear_solve {
        TrustRegionSolve::NalgebraLu => "nalgebraLu",
        TrustRegionSolve::OwnedGaussianFirstTie => "ownedGaussianFirstTie",
    };
    let integrator = match core.integrator {
        sidereon_core::astro::propagator::IntegratorKind::Dp54 => "dp54",
        sidereon_core::astro::propagator::IntegratorKind::Rk4 => "rk4",
    };
    let options = serde_json::json!({
        "estimator": estimator as u32,
        "forceModel": "earthPhaseA",
        "integrator": integrator,
        "solverOptions": {
            "gtol": core.solver_options.gtol,
            "ftol": core.solver_options.ftol,
            "xtol": core.solver_options.xtol,
            "maxNfev": core.solver_options.max_nfev,
        },
        "linearSolve": linear_solve_str,
        "minLedgerSamples": core.min_ledger_samples,
    });
    to_js(&options)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct OrbitFitCovarianceJs {
    kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    matrix: Option<[[f64; 6]; 6]>,
}

impl From<OrbitFitCovariance> for OrbitFitCovarianceJs {
    fn from(value: OrbitFitCovariance) -> Self {
        match value {
            OrbitFitCovariance::Estimated { matrix } => Self {
                kind: "estimated",
                matrix: Some(*matrix),
            },
            OrbitFitCovariance::Unbounded => Self {
                kind: "unbounded",
                matrix: None,
            },
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct OrbitFitSolutionJs {
    satellite: String,
    initial_epoch_s: f64,
    initial_position_km: [f64; 3],
    initial_velocity_km_s: [f64; 3],
    covariance: OrbitFitCovarianceJs,
    geometry_quality: GeometryQualityJs,
    seed_rms_3d_m: f64,
    fit_rms_3d_m: f64,
    iterations: usize,
}

impl From<OrbitFitSolution> for OrbitFitSolutionJs {
    fn from(value: OrbitFitSolution) -> Self {
        Self {
            satellite: value.satellite.to_string(),
            initial_epoch_s: value.initial_state.epoch_tdb_seconds,
            initial_position_km: value.initial_state.position_array(),
            initial_velocity_km_s: value.initial_state.velocity_array(),
            covariance: value.covariance.into(),
            geometry_quality: value.geometry_quality.into(),
            seed_rms_3d_m: value.seed_rms_3d_m,
            fit_rms_3d_m: value.fit_rms_3d_m,
            iterations: value.iterations,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct OrbitArcSpanJs {
    time_scale: String,
    start_j2000_s: f64,
    end_j2000_s: f64,
    duration_s: f64,
}

impl From<OrbitArcSpan> for OrbitArcSpanJs {
    fn from(value: OrbitArcSpan) -> Self {
        Self {
            time_scale: value.time_scale.abbrev().to_string(),
            start_j2000_s: value.start_j2000_s,
            end_j2000_s: value.end_j2000_s,
            duration_s: value.duration_s,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OrbitResidualStatsJs {
    radial_rms_m: f64,
    along_rms_m: f64,
    cross_rms_m: f64,
    rms_3d_m: f64,
    n: usize,
    low_sample_count: bool,
}

impl From<OrbitResidualStats> for OrbitResidualStatsJs {
    fn from(value: OrbitResidualStats) -> Self {
        Self {
            radial_rms_m: value.radial_rms_m,
            along_rms_m: value.along_rms_m,
            cross_rms_m: value.cross_rms_m,
            rms_3d_m: value.rms_3d_m,
            n: value.n,
            low_sample_count: value.low_sample_count,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SatelliteResidualStatsJs {
    satellite: String,
    stats: OrbitResidualStatsJs,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ConstellationResidualStatsJs {
    system: String,
    stats: OrbitResidualStatsJs,
}

fn system_label(system: GnssSystem) -> &'static str {
    system.as_str()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct OrbitResidualLedgerJs {
    per_satellite: Vec<SatelliteResidualStatsJs>,
    per_constellation: Vec<ConstellationResidualStatsJs>,
    arc_span: OrbitArcSpanJs,
}

impl From<OrbitResidualLedger> for OrbitResidualLedgerJs {
    fn from(value: OrbitResidualLedger) -> Self {
        Self {
            per_satellite: value
                .per_sat
                .into_iter()
                .map(|(satellite, stats)| SatelliteResidualStatsJs {
                    satellite: satellite.to_string(),
                    stats: stats.into(),
                })
                .collect(),
            per_constellation: value
                .per_constellation
                .into_iter()
                .map(|(system, stats)| ConstellationResidualStatsJs {
                    system: system_label(system).to_string(),
                    stats: stats.into(),
                })
                .collect(),
            arc_span: value.arc_span.into(),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct OrbitFitReportJs {
    fits: Vec<OrbitFitSolutionJs>,
    ledger: OrbitResidualLedgerJs,
}

impl From<OrbitFitReport> for OrbitFitReportJs {
    fn from(value: OrbitFitReport) -> Self {
        Self {
            fits: value
                .fits
                .into_values()
                .map(OrbitFitSolutionJs::from)
                .collect(),
            ledger: value.ledger.into(),
        }
    }
}

/// Fit one satellite orbit from a parsed SP3 precise product.
///
/// `satellite` is an IGS token such as `"G01"`. `options` may set
/// `estimator`, `forceModel`, `integrator`, `integratorOptions`,
/// `solverOptions`, `linearSolve`, `minLedgerSamples`, and `drag`.
#[wasm_bindgen(js_name = fitSp3PreciseOrbit, unchecked_return_type = "OrbitFitReport")]
pub fn fit_sp3_precise_orbit(
    sp3: &Sp3,
    satellite: &str,
    #[wasm_bindgen(unchecked_param_type = "OrbitFitOptions | undefined | null")] options: JsValue,
) -> Result<JsValue, JsValue> {
    let sat = parse_satellite(satellite)?;
    let options = orbit_options(options)?;
    let report = core_fit_sp3_precise_orbit(&sp3.inner, sat, &options)
        .map_err(crate::orbit_fit_error::js)?;
    to_js(&OrbitFitReportJs::from(report))
}

/// Fit one satellite orbit from a parsed ECEF SP3 precise product.
///
/// `satellite` is an IGS token such as `"G01"`. SP3 position and optional
/// velocity records are transformed from Earth-fixed coordinates through the
/// core `TdbEarthOrientationProvider` before fitting.
#[wasm_bindgen(js_name = fitSp3EcefPreciseOrbit, unchecked_return_type = "OrbitFitReport")]
pub fn fit_sp3_ecef_precise_orbit(
    sp3: &Sp3,
    satellite: &str,
    #[wasm_bindgen(unchecked_param_type = "OrbitFitOptions | undefined | null")] options: JsValue,
) -> Result<JsValue, JsValue> {
    let sat = parse_satellite(satellite)?;
    let options = orbit_options(options)?;
    let provider = TdbEarthOrientationProvider::new();
    let report = core_fit_sp3_ecef_precise_orbit(&sp3.inner, sat, &provider, &options)
        .map_err(crate::orbit_fit_error::js)?;
    to_js(&OrbitFitReportJs::from(report))
}

/// Fit selected satellite orbits from a parsed ECEF SP3 precise product.
///
/// `satellites` is a string array of IGS tokens such as `["G01", "G02"]`.
/// The Earth-fixed to inertial conversion is handled by the core provider.
#[wasm_bindgen(js_name = fitSp3EcefPreciseOrbits, unchecked_return_type = "OrbitFitReport")]
pub fn fit_sp3_ecef_precise_orbits(
    sp3: &Sp3,
    #[wasm_bindgen(unchecked_param_type = "string[]")] satellites: JsValue,
    #[wasm_bindgen(unchecked_param_type = "OrbitFitOptions | undefined | null")] options: JsValue,
) -> Result<JsValue, JsValue> {
    let sats = parse_satellites(satellites)?;
    let options = orbit_options(options)?;
    let provider = TdbEarthOrientationProvider::new();
    let report = core_fit_sp3_ecef_precise_orbits(&sp3.inner, &sats, &provider, &options)
        .map_err(crate::orbit_fit_error::js)?;
    to_js(&OrbitFitReportJs::from(report))
}

/// Fit every satellite declared in a parsed ECEF SP3 precise product.
///
/// The residual ledger is computed against the original Earth-fixed SP3
/// observations by the core fit path.
#[wasm_bindgen(js_name = fitAllSp3EcefPreciseOrbits, unchecked_return_type = "OrbitFitReport")]
pub fn fit_all_sp3_ecef_precise_orbits(
    sp3: &Sp3,
    #[wasm_bindgen(unchecked_param_type = "OrbitFitOptions | undefined | null")] options: JsValue,
) -> Result<JsValue, JsValue> {
    let options = orbit_options(options)?;
    let provider = TdbEarthOrientationProvider::new();
    let report = core_fit_all_sp3_ecef_precise_orbits(&sp3.inner, &provider, &options)
        .map_err(crate::orbit_fit_error::js)?;
    to_js(&OrbitFitReportJs::from(report))
}

/// Fit one satellite orbit from caller-supplied precise ephemeris samples.
///
/// `samples` is the same array accepted by `preciseEphemerisSamplesFromSamples`:
/// `{ sat, epoch, positionEcefM, clockS?, clockEvent? }` with epochs in seconds
/// since J2000.
#[wasm_bindgen(js_name = fitPreciseEphemerisSampleOrbit, unchecked_return_type = "OrbitFitReport")]
pub fn fit_precise_ephemeris_sample_orbit(
    #[wasm_bindgen(unchecked_param_type = "Sp3PreciseEphemerisSample[]")] samples: JsValue,
    satellite: &str,
    #[wasm_bindgen(unchecked_param_type = "OrbitFitOptions | undefined | null")] options: JsValue,
) -> Result<JsValue, JsValue> {
    let samples = decode_core_samples(samples)?;
    let sat = parse_satellite(satellite)?;
    let options = orbit_options(options)?;
    let report = core_fit_precise_ephemeris_sample_orbit(&samples, sat, &options)
        .map_err(crate::orbit_fit_error::js)?;
    to_js(&OrbitFitReportJs::from(report))
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StateSampleInputJs {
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
        let sat = parse_satellite(&self.sat)?;
        let epoch = match (&self.instant, self.epoch) {
            (Some(inst), _) => instant_from_js(inst.clone())?,
            (None, Some(t)) => CoreInstant {
                scale: TimeScale::Gpst,
                repr: InstantRepr::JulianDate(j2000_to_split(t)?),
            },
            (None, None) => {
                return Err(type_error(
                    "state sample must provide either epoch or instant",
                ))
            }
        };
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

    fn from_core(sample: &CoreStateSample) -> Self {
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

/// ECEF SP3 position and velocity sample paired with its evaluated Earth orientation.
#[wasm_bindgen]
#[derive(Clone)]
pub struct OrientedPreciseEphemerisStateSample {
    inner: CoreOrientedStateSample,
}

#[wasm_bindgen]
impl OrientedPreciseEphemerisStateSample {
    /// Pair an SP3 ECEF state sample with its evaluated [`EarthOrientation`].
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_param_type = "Sp3PreciseEphemerisStateSample")] sample: JsValue,
        orientation: &EarthOrientation,
    ) -> Result<OrientedPreciseEphemerisStateSample, JsValue> {
        let parsed: StateSampleInputJs = serde_wasm_bindgen::from_value(sample)
            .map_err(|e| type_error(&format!("invalid state sample: {e}")))?;
        let sample = parsed.to_core()?;
        Ok(Self {
            inner: CoreOrientedStateSample::new(sample, orientation.0),
        })
    }

    /// Underlying ECEF state sample.
    #[wasm_bindgen(getter, unchecked_return_type = "Sp3PreciseEphemerisStateSample")]
    pub fn sample(&self) -> Result<JsValue, JsValue> {
        to_js(&StateSampleInputJs::from_core(&self.inner.sample))
    }

    /// Evaluated Earth orientation at the sample epoch.
    #[wasm_bindgen(getter)]
    pub fn orientation(&self) -> EarthOrientation {
        EarthOrientation(self.inner.orientation)
    }

    /// Compare sample and orientation by value.
    pub fn equals(&self, other: &OrientedPreciseEphemerisStateSample) -> bool {
        self.inner == other.inner
    }

    #[wasm_bindgen(js_name = __cloneHandle, skip_typescript)]
    pub fn clone_handle(&self) -> OrientedPreciseEphemerisStateSample {
        self.clone()
    }
}

fn validated_report(
    validated: sidereon_core::astro::time::Validated<OrbitFitReport>,
) -> Result<JsValue, JsValue> {
    let report = to_js(&OrbitFitReportJs::from(validated.value))?;
    validated_object(&report, validated.degraded)
}

/// Fit one satellite from a parsed SP3 product under an explicit UT1 validity mode.
#[wasm_bindgen(
    js_name = fitSp3PreciseOrbitWithValidity,
    unchecked_return_type = "Ut1Validated<OrbitFitReport>"
)]
pub fn fit_sp3_precise_orbit_with_validity(
    sp3: &Sp3,
    satellite: &str,
    #[wasm_bindgen(unchecked_param_type = "OrbitFitOptions | undefined | null")] options: JsValue,
    #[wasm_bindgen(unchecked_param_type = "Ut1Validity")] mode: String,
) -> Result<JsValue, JsValue> {
    let sat = parse_satellite(satellite)?;
    let options = orbit_options(options)?;
    let mode = ut1_validity(Some(mode))?;
    let report = core_od::fit_sp3_precise_orbit_with_validity(&sp3.inner, sat, &options, mode)
        .map_err(crate::orbit_fit_error::js)?;
    validated_report(report)
}

/// Fit one satellite from a parsed SP3 product with a caller-supplied initial state seed.
#[wasm_bindgen(
    js_name = fitSp3PreciseOrbitWithInitialState,
    unchecked_return_type = "OrbitFitReport"
)]
pub fn fit_sp3_precise_orbit_with_initial_state(
    sp3: &Sp3,
    satellite: &str,
    initial_state: &CartesianState,
    #[wasm_bindgen(unchecked_param_type = "OrbitFitOptions | undefined | null")] options: JsValue,
) -> Result<JsValue, JsValue> {
    let sat = parse_satellite(satellite)?;
    let options = orbit_options(options)?;
    let report = core_od::fit_sp3_precise_orbit_with_initial_state(
        &sp3.inner,
        sat,
        initial_state.0,
        &options,
    )
    .map_err(crate::orbit_fit_error::js)?;
    to_js(&OrbitFitReportJs::from(report))
}

/// Fit one satellite from a parsed SP3 product with a caller-supplied initial state seed
/// under an explicit UT1 validity mode.
#[wasm_bindgen(
    js_name = fitSp3PreciseOrbitWithInitialStateWithValidity,
    unchecked_return_type = "Ut1Validated<OrbitFitReport>"
)]
pub fn fit_sp3_precise_orbit_with_initial_state_with_validity(
    sp3: &Sp3,
    satellite: &str,
    initial_state: &CartesianState,
    #[wasm_bindgen(unchecked_param_type = "OrbitFitOptions | undefined | null")] options: JsValue,
    #[wasm_bindgen(unchecked_param_type = "Ut1Validity")] mode: String,
) -> Result<JsValue, JsValue> {
    let sat = parse_satellite(satellite)?;
    let options = orbit_options(options)?;
    let mode = ut1_validity(Some(mode))?;
    let report = core_od::fit_sp3_precise_orbit_with_initial_state_with_validity(
        &sp3.inner,
        sat,
        initial_state.0,
        &options,
        mode,
    )
    .map_err(crate::orbit_fit_error::js)?;
    validated_report(report)
}

/// Fit selected satellites from a parsed SP3 product.
#[wasm_bindgen(js_name = fitSp3PreciseOrbits, unchecked_return_type = "OrbitFitReport")]
pub fn fit_sp3_precise_orbits(
    sp3: &Sp3,
    #[wasm_bindgen(unchecked_param_type = "string[]")] satellites: JsValue,
    #[wasm_bindgen(unchecked_param_type = "OrbitFitOptions | undefined | null")] options: JsValue,
) -> Result<JsValue, JsValue> {
    let sats = parse_satellites(satellites)?;
    let options = orbit_options(options)?;
    let report = core_od::fit_sp3_precise_orbits(&sp3.inner, &sats, &options)
        .map_err(crate::orbit_fit_error::js)?;
    to_js(&OrbitFitReportJs::from(report))
}

/// Fit selected satellites from a parsed SP3 product under an explicit UT1 validity mode.
#[wasm_bindgen(
    js_name = fitSp3PreciseOrbitsWithValidity,
    unchecked_return_type = "Ut1Validated<OrbitFitReport>"
)]
pub fn fit_sp3_precise_orbits_with_validity(
    sp3: &Sp3,
    #[wasm_bindgen(unchecked_param_type = "string[]")] satellites: JsValue,
    #[wasm_bindgen(unchecked_param_type = "OrbitFitOptions | undefined | null")] options: JsValue,
    #[wasm_bindgen(unchecked_param_type = "Ut1Validity")] mode: String,
) -> Result<JsValue, JsValue> {
    let sats = parse_satellites(satellites)?;
    let options = orbit_options(options)?;
    let mode = ut1_validity(Some(mode))?;
    let report = core_od::fit_sp3_precise_orbits_with_validity(&sp3.inner, &sats, &options, mode)
        .map_err(crate::orbit_fit_error::js)?;
    validated_report(report)
}

/// Fit every satellite declared in a parsed SP3 product.
#[wasm_bindgen(js_name = fitAllSp3PreciseOrbits, unchecked_return_type = "OrbitFitReport")]
pub fn fit_all_sp3_precise_orbits(
    sp3: &Sp3,
    #[wasm_bindgen(unchecked_param_type = "OrbitFitOptions | undefined | null")] options: JsValue,
) -> Result<JsValue, JsValue> {
    let options = orbit_options(options)?;
    let report = core_od::fit_all_sp3_precise_orbits(&sp3.inner, &options)
        .map_err(crate::orbit_fit_error::js)?;
    to_js(&OrbitFitReportJs::from(report))
}

/// Fit every satellite declared in a parsed SP3 product under an explicit UT1 validity mode.
#[wasm_bindgen(
    js_name = fitAllSp3PreciseOrbitsWithValidity,
    unchecked_return_type = "Ut1Validated<OrbitFitReport>"
)]
pub fn fit_all_sp3_precise_orbits_with_validity(
    sp3: &Sp3,
    #[wasm_bindgen(unchecked_param_type = "OrbitFitOptions | undefined | null")] options: JsValue,
    #[wasm_bindgen(unchecked_param_type = "Ut1Validity")] mode: String,
) -> Result<JsValue, JsValue> {
    let options = orbit_options(options)?;
    let mode = ut1_validity(Some(mode))?;
    let report = core_od::fit_all_sp3_precise_orbits_with_validity(&sp3.inner, &options, mode)
        .map_err(crate::orbit_fit_error::js)?;
    validated_report(report)
}

/// Fit one satellite from a parsed ECEF SP3 product under an explicit UT1 validity mode.
#[wasm_bindgen(
    js_name = fitSp3EcefPreciseOrbitWithValidity,
    unchecked_return_type = "Ut1Validated<OrbitFitReport>"
)]
pub fn fit_sp3_ecef_precise_orbit_with_validity(
    sp3: &Sp3,
    satellite: &str,
    #[wasm_bindgen(unchecked_param_type = "OrbitFitOptions | undefined | null")] options: JsValue,
    #[wasm_bindgen(unchecked_param_type = "Ut1Validity")] mode: String,
) -> Result<JsValue, JsValue> {
    let sat = parse_satellite(satellite)?;
    let options = orbit_options(options)?;
    let mode = ut1_validity(Some(mode))?;
    let provider = TdbEarthOrientationProvider::new().with_validity(mode);
    let report = core_od::fit_sp3_ecef_precise_orbit_with_validity(
        &sp3.inner, sat, &provider, &options, mode,
    )
    .map_err(crate::orbit_fit_error::js)?;
    validated_report(report)
}

/// Fit selected satellites from a parsed ECEF SP3 product under an explicit UT1 validity mode.
#[wasm_bindgen(
    js_name = fitSp3EcefPreciseOrbitsWithValidity,
    unchecked_return_type = "Ut1Validated<OrbitFitReport>"
)]
pub fn fit_sp3_ecef_precise_orbits_with_validity(
    sp3: &Sp3,
    #[wasm_bindgen(unchecked_param_type = "string[]")] satellites: JsValue,
    #[wasm_bindgen(unchecked_param_type = "OrbitFitOptions | undefined | null")] options: JsValue,
    #[wasm_bindgen(unchecked_param_type = "Ut1Validity")] mode: String,
) -> Result<JsValue, JsValue> {
    let sats = parse_satellites(satellites)?;
    let options = orbit_options(options)?;
    let mode = ut1_validity(Some(mode))?;
    let provider = TdbEarthOrientationProvider::new().with_validity(mode);
    let report = core_od::fit_sp3_ecef_precise_orbits_with_validity(
        &sp3.inner, &sats, &provider, &options, mode,
    )
    .map_err(crate::orbit_fit_error::js)?;
    validated_report(report)
}

/// Fit every satellite from a parsed ECEF SP3 product under an explicit UT1 validity mode.
#[wasm_bindgen(
    js_name = fitAllSp3EcefPreciseOrbitsWithValidity,
    unchecked_return_type = "Ut1Validated<OrbitFitReport>"
)]
pub fn fit_all_sp3_ecef_precise_orbits_with_validity(
    sp3: &Sp3,
    #[wasm_bindgen(unchecked_param_type = "OrbitFitOptions | undefined | null")] options: JsValue,
    #[wasm_bindgen(unchecked_param_type = "Ut1Validity")] mode: String,
) -> Result<JsValue, JsValue> {
    let options = orbit_options(options)?;
    let mode = ut1_validity(Some(mode))?;
    let provider = TdbEarthOrientationProvider::new().with_validity(mode);
    let report = core_od::fit_all_sp3_ecef_precise_orbits_with_validity(
        &sp3.inner, &provider, &options, mode,
    )
    .map_err(crate::orbit_fit_error::js)?;
    validated_report(report)
}

/// Fit one satellite from precise ephemeris samples under an explicit UT1 validity mode.
#[wasm_bindgen(
    js_name = fitPreciseEphemerisSampleOrbitWithValidity,
    unchecked_return_type = "Ut1Validated<OrbitFitReport>"
)]
pub fn fit_precise_ephemeris_sample_orbit_with_validity(
    #[wasm_bindgen(unchecked_param_type = "Sp3PreciseEphemerisSample[]")] samples: JsValue,
    satellite: &str,
    #[wasm_bindgen(unchecked_param_type = "OrbitFitOptions | undefined | null")] options: JsValue,
    #[wasm_bindgen(unchecked_param_type = "Ut1Validity")] mode: String,
) -> Result<JsValue, JsValue> {
    let samples = decode_core_samples(samples)?;
    let sat = parse_satellite(satellite)?;
    let options = orbit_options(options)?;
    let mode = ut1_validity(Some(mode))?;
    let report =
        core_od::fit_precise_ephemeris_sample_orbit_with_validity(&samples, sat, &options, mode)
            .map_err(crate::orbit_fit_error::js)?;
    validated_report(report)
}

/// Fit one satellite from precise ephemeris samples with a caller-supplied initial state seed.
#[wasm_bindgen(
    js_name = fitPreciseEphemerisSampleOrbitWithInitialState,
    unchecked_return_type = "OrbitFitReport"
)]
pub fn fit_precise_ephemeris_sample_orbit_with_initial_state(
    #[wasm_bindgen(unchecked_param_type = "Sp3PreciseEphemerisSample[]")] samples: JsValue,
    satellite: &str,
    initial_state: &CartesianState,
    #[wasm_bindgen(unchecked_param_type = "OrbitFitOptions | undefined | null")] options: JsValue,
) -> Result<JsValue, JsValue> {
    let samples = decode_core_samples(samples)?;
    let sat = parse_satellite(satellite)?;
    let options = orbit_options(options)?;
    let report = core_od::fit_precise_ephemeris_sample_orbit_with_initial_state(
        &samples,
        sat,
        initial_state.0,
        &options,
    )
    .map_err(crate::orbit_fit_error::js)?;
    to_js(&OrbitFitReportJs::from(report))
}

/// Fit one satellite from precise ephemeris samples with a caller-supplied initial state seed
/// under an explicit UT1 validity mode.
#[wasm_bindgen(
    js_name = fitPreciseEphemerisSampleOrbitWithInitialStateWithValidity,
    unchecked_return_type = "Ut1Validated<OrbitFitReport>"
)]
pub fn fit_precise_ephemeris_sample_orbit_with_initial_state_with_validity(
    #[wasm_bindgen(unchecked_param_type = "Sp3PreciseEphemerisSample[]")] samples: JsValue,
    satellite: &str,
    initial_state: &CartesianState,
    #[wasm_bindgen(unchecked_param_type = "OrbitFitOptions | undefined | null")] options: JsValue,
    #[wasm_bindgen(unchecked_param_type = "Ut1Validity")] mode: String,
) -> Result<JsValue, JsValue> {
    let samples = decode_core_samples(samples)?;
    let sat = parse_satellite(satellite)?;
    let options = orbit_options(options)?;
    let mode = ut1_validity(Some(mode))?;
    let report = core_od::fit_precise_ephemeris_sample_orbit_with_initial_state_with_validity(
        &samples,
        sat,
        initial_state.0,
        &options,
        mode,
    )
    .map_err(crate::orbit_fit_error::js)?;
    validated_report(report)
}

/// Fit selected satellites from precise ephemeris samples.
#[wasm_bindgen(
    js_name = fitPreciseEphemerisSampleOrbits,
    unchecked_return_type = "OrbitFitReport"
)]
pub fn fit_precise_ephemeris_sample_orbits(
    #[wasm_bindgen(unchecked_param_type = "Sp3PreciseEphemerisSample[]")] samples: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string[]")] satellites: JsValue,
    #[wasm_bindgen(unchecked_param_type = "OrbitFitOptions | undefined | null")] options: JsValue,
) -> Result<JsValue, JsValue> {
    let samples = decode_core_samples(samples)?;
    let sats = parse_satellites(satellites)?;
    let options = orbit_options(options)?;
    let report = core_od::fit_precise_ephemeris_sample_orbits(&samples, &sats, &options)
        .map_err(crate::orbit_fit_error::js)?;
    to_js(&OrbitFitReportJs::from(report))
}

/// Fit selected satellites from precise ephemeris samples under an explicit UT1 validity mode.
#[wasm_bindgen(
    js_name = fitPreciseEphemerisSampleOrbitsWithValidity,
    unchecked_return_type = "Ut1Validated<OrbitFitReport>"
)]
pub fn fit_precise_ephemeris_sample_orbits_with_validity(
    #[wasm_bindgen(unchecked_param_type = "Sp3PreciseEphemerisSample[]")] samples: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string[]")] satellites: JsValue,
    #[wasm_bindgen(unchecked_param_type = "OrbitFitOptions | undefined | null")] options: JsValue,
    #[wasm_bindgen(unchecked_param_type = "Ut1Validity")] mode: String,
) -> Result<JsValue, JsValue> {
    let samples = decode_core_samples(samples)?;
    let sats = parse_satellites(satellites)?;
    let options = orbit_options(options)?;
    let mode = ut1_validity(Some(mode))?;
    let report =
        core_od::fit_precise_ephemeris_sample_orbits_with_validity(&samples, &sats, &options, mode)
            .map_err(crate::orbit_fit_error::js)?;
    validated_report(report)
}

/// Fit one satellite from ECEF state samples paired with Earth orientation.
#[wasm_bindgen(
    js_name = fitPreciseEphemerisStateSampleOrbit,
    unchecked_return_type = "OrbitFitReport"
)]
pub fn fit_precise_ephemeris_state_sample_orbit(
    samples: Vec<OrientedPreciseEphemerisStateSample>,
    satellite: &str,
    #[wasm_bindgen(unchecked_param_type = "OrbitFitOptions | undefined | null")] options: JsValue,
) -> Result<JsValue, JsValue> {
    let samples: Vec<_> = samples.into_iter().map(|s| s.inner).collect();
    let sat = parse_satellite(satellite)?;
    let options = orbit_options(options)?;
    let report = core_od::fit_precise_ephemeris_state_sample_orbit(&samples, sat, &options)
        .map_err(crate::orbit_fit_error::js)?;
    to_js(&OrbitFitReportJs::from(report))
}

/// Fit one satellite from ECEF state samples paired with Earth orientation under an explicit
/// UT1 validity mode.
#[wasm_bindgen(
    js_name = fitPreciseEphemerisStateSampleOrbitWithValidity,
    unchecked_return_type = "Ut1Validated<OrbitFitReport>"
)]
pub fn fit_precise_ephemeris_state_sample_orbit_with_validity(
    samples: Vec<OrientedPreciseEphemerisStateSample>,
    satellite: &str,
    #[wasm_bindgen(unchecked_param_type = "OrbitFitOptions | undefined | null")] options: JsValue,
    #[wasm_bindgen(unchecked_param_type = "Ut1Validity")] mode: String,
) -> Result<JsValue, JsValue> {
    let samples: Vec<_> = samples.into_iter().map(|s| s.inner).collect();
    let sat = parse_satellite(satellite)?;
    let options = orbit_options(options)?;
    let mode = ut1_validity(Some(mode))?;
    let report = core_od::fit_precise_ephemeris_state_sample_orbit_with_validity(
        &samples, sat, &options, mode,
    )
    .map_err(crate::orbit_fit_error::js)?;
    validated_report(report)
}

/// Fit selected satellites from ECEF state samples paired with Earth orientation.
#[wasm_bindgen(
    js_name = fitPreciseEphemerisStateSampleOrbits,
    unchecked_return_type = "OrbitFitReport"
)]
pub fn fit_precise_ephemeris_state_sample_orbits(
    samples: Vec<OrientedPreciseEphemerisStateSample>,
    #[wasm_bindgen(unchecked_param_type = "string[]")] satellites: JsValue,
    #[wasm_bindgen(unchecked_param_type = "OrbitFitOptions | undefined | null")] options: JsValue,
) -> Result<JsValue, JsValue> {
    let samples: Vec<_> = samples.into_iter().map(|s| s.inner).collect();
    let sats = parse_satellites(satellites)?;
    let options = orbit_options(options)?;
    let report = core_od::fit_precise_ephemeris_state_sample_orbits(&samples, &sats, &options)
        .map_err(crate::orbit_fit_error::js)?;
    to_js(&OrbitFitReportJs::from(report))
}

/// Fit selected satellites from ECEF state samples paired with Earth orientation under an explicit
/// UT1 validity mode.
#[wasm_bindgen(
    js_name = fitPreciseEphemerisStateSampleOrbitsWithValidity,
    unchecked_return_type = "Ut1Validated<OrbitFitReport>"
)]
pub fn fit_precise_ephemeris_state_sample_orbits_with_validity(
    samples: Vec<OrientedPreciseEphemerisStateSample>,
    #[wasm_bindgen(unchecked_param_type = "string[]")] satellites: JsValue,
    #[wasm_bindgen(unchecked_param_type = "OrbitFitOptions | undefined | null")] options: JsValue,
    #[wasm_bindgen(unchecked_param_type = "Ut1Validity")] mode: String,
) -> Result<JsValue, JsValue> {
    let samples: Vec<_> = samples.into_iter().map(|s| s.inner).collect();
    let sats = parse_satellites(satellites)?;
    let options = orbit_options(options)?;
    let mode = ut1_validity(Some(mode))?;
    let report = core_od::fit_precise_ephemeris_state_sample_orbits_with_validity(
        &samples, &sats, &options, mode,
    )
    .map_err(crate::orbit_fit_error::js)?;
    validated_report(report)
}
