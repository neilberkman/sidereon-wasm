//! Named numerical tolerances of the GNSS modeling kernels.
//!
//! Each entry exposes the exact binary64 constant from `sidereon::tolerances`.

use sidereon::tolerances;
use wasm_bindgen::prelude::*;

/// Linear-system pivot threshold.
#[wasm_bindgen(js_name = PIVOT_EPSILON)]
pub fn pivot_epsilon() -> f64 {
    tolerances::PIVOT_EPSILON
}

/// Frequency difference accepted when checking that two observations use the
/// same configured carrier frequency, in hertz.
#[cfg(feature = "positioning")]
#[wasm_bindgen(js_name = FREQUENCY_MATCH_EPS_HZ)]
pub fn frequency_match_eps_hz() -> f64 {
    tolerances::FREQUENCY_MATCH_EPS_HZ
}

/// Frequency denominator threshold below which carrier combinations are
/// considered degenerate, in hertz.
#[cfg(feature = "positioning")]
#[wasm_bindgen(js_name = FREQUENCY_DENOMINATOR_EPS_HZ)]
pub fn frequency_denominator_eps_hz() -> f64 {
    tolerances::FREQUENCY_DENOMINATOR_EPS_HZ
}

/// Tolerance for comparing SP3 epoch instants carried as `f64` seconds.
#[wasm_bindgen(js_name = WHOLE_SECOND_EPS_S)]
pub fn whole_second_eps_s() -> f64 {
    tolerances::WHOLE_SECOND_EPS_S
}

/// Threshold below which a fitted eccentricity uses the circular fast path.
#[cfg(feature = "orbits")]
#[wasm_bindgen(js_name = ECCENTRICITY_ZERO_EPS)]
pub fn eccentricity_zero_eps() -> f64 {
    tolerances::ECCENTRICITY_ZERO_EPS
}

/// Degenerate vector-norm threshold for geometry setup.
#[wasm_bindgen(js_name = VECTOR_NORM_ZERO_EPS)]
pub fn vector_norm_zero_eps() -> f64 {
    tolerances::VECTOR_NORM_ZERO_EPS
}

/// Satellite-yaw singularity threshold in radians.
#[cfg(feature = "orbits")]
#[wasm_bindgen(js_name = YAW_SINGULARITY_EPS_RAD)]
pub fn yaw_singularity_eps_rad() -> f64 {
    tolerances::YAW_SINGULARITY_EPS_RAD
}

/// GLONASS fixed-step residual-time loop tolerance, in seconds.
#[wasm_bindgen(js_name = GLONASS_TIME_EPS_S)]
pub fn glonass_time_eps_s() -> f64 {
    tolerances::GLONASS_TIME_EPS_S
}

/// Signal Doppler-grid endpoint tolerance, in hertz.
#[cfg(feature = "full")]
#[wasm_bindgen(js_name = DOPPLER_GRID_EDGE_EPS_HZ)]
pub fn doppler_grid_edge_eps_hz() -> f64 {
    tolerances::DOPPLER_GRID_EDGE_EPS_HZ
}

/// SBAS IGP coordinate equality tolerance in degrees for grid merge and lookups.
#[cfg(feature = "positioning")]
#[wasm_bindgen(js_name = SBAS_IGP_COORD_EPS_DEG)]
pub fn sbas_igp_coord_eps_deg() -> f64 {
    tolerances::SBAS_IGP_COORD_EPS_DEG
}

/// Relative carrier-frequency tolerance for PPP code-bias observable checks.
#[cfg(feature = "positioning")]
#[wasm_bindgen(js_name = PPP_FREQUENCY_REL_EPS)]
pub fn ppp_frequency_rel_eps() -> f64 {
    tolerances::PPP_FREQUENCY_REL_EPS
}

/// Absolute carrier-frequency tolerance floor for PPP observable matching and
/// GLONASS channel inference, in hertz.
#[cfg(feature = "positioning")]
#[wasm_bindgen(js_name = PPP_FREQUENCY_ABS_EPS_HZ)]
pub fn ppp_frequency_abs_eps_hz() -> f64 {
    tolerances::PPP_FREQUENCY_ABS_EPS_HZ
}

/// RTKLIB LAMBDA reduction permutation hysteresis.
#[cfg(feature = "positioning")]
#[wasm_bindgen(js_name = LAMBDA_REDUCTION_EPS)]
pub fn lambda_reduction_eps() -> f64 {
    tolerances::LAMBDA_REDUCTION_EPS
}

/// Reduced-orbit trust-region solve convergence tolerance.
#[cfg(feature = "orbits")]
#[wasm_bindgen(js_name = REDUCED_ORBIT_SOLVER_TOL)]
pub fn reduced_orbit_solver_tol() -> f64 {
    tolerances::REDUCED_ORBIT_SOLVER_TOL
}

/// Reduced-orbit eccentric-anomaly Newton-step convergence threshold, in radians.
#[cfg(feature = "orbits")]
#[wasm_bindgen(js_name = REDUCED_ORBIT_KEPLER_STEP_EPS_RAD)]
pub fn reduced_orbit_kepler_step_eps_rad() -> f64 {
    tolerances::REDUCED_ORBIT_KEPLER_STEP_EPS_RAD
}
