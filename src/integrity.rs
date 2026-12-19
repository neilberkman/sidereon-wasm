//! Shared covariance-ellipse, gain-row, and special-function primitives from
//! `sidereon::integrity`.

use serde_json::json;
use sidereon::integrity::{self as core_integrity, IntegrityError as CoreIntegrityError};
use wasm_bindgen::prelude::*;

use crate::dop::ErrorEllipse2;
use crate::error::{error_with_detail, type_error};

fn integrity_error_message(error: CoreIntegrityError) -> String {
    match error {
        CoreIntegrityError::NonFinite => "integrity input is not finite".to_string(),
        CoreIntegrityError::NotPositiveSemidefinite => {
            "covariance matrix is not positive semidefinite".to_string()
        }
        CoreIntegrityError::InvalidProbability { reason } => {
            format!("invalid probability: {reason}")
        }
        CoreIntegrityError::InvalidInput { field, reason } => {
            format!("invalid integrity input {field}: {reason}")
        }
        CoreIntegrityError::Singular => "weighted design matrix is singular".to_string(),
    }
}

pub(crate) fn integrity_error(error: CoreIntegrityError) -> JsValue {
    let message = integrity_error_message(error);
    let detail = match error {
        CoreIntegrityError::NonFinite => json!({ "kind": "NON_FINITE", "message": message }),
        CoreIntegrityError::NotPositiveSemidefinite => {
            json!({ "kind": "NOT_POSITIVE_SEMIDEFINITE", "message": message })
        }
        CoreIntegrityError::InvalidProbability { reason } => {
            json!({ "kind": "INVALID_PROBABILITY", "reason": reason, "message": message })
        }
        CoreIntegrityError::InvalidInput { field, reason } => {
            json!({ "kind": "INVALID_INPUT", "field": field, "reason": reason, "message": message })
        }
        CoreIntegrityError::Singular => json!({ "kind": "SINGULAR", "message": message }),
    };
    error_with_detail("IntegrityError", &message, &detail)
}

fn cov2x2(covariance: &[f64]) -> Result<[[f64; 2]; 2], JsValue> {
    if covariance.len() != 4 {
        return Err(type_error(&format!(
            "covariance must have length 4 (flat row-major 2-by-2), got {}",
            covariance.len()
        )));
    }
    Ok([
        [covariance[0], covariance[1]],
        [covariance[2], covariance[3]],
    ])
}

/// Confidence ellipse for a symmetric 2x2 covariance block.
///
/// `covariance` is a flat row-major length-4 `Float64Array` (`[c00, c01, c10,
/// c11]`); `confidence` lies in `[0, 1)`. Throws a typed `IntegrityError` on
/// non-finite entries, a non-positive-semidefinite block, or a probability
/// outside `[0, 1)`.
#[wasm_bindgen(js_name = errorEllipse2x2)]
pub fn error_ellipse_2x2(covariance: &[f64], confidence: f64) -> Result<ErrorEllipse2, JsValue> {
    let block = cov2x2(covariance)?;
    core_integrity::error_ellipse_2x2(block, confidence)
        .map(ErrorEllipse2::from)
        .map_err(integrity_error)
}

/// One-sigma (unit chi-square scale) ellipse for a symmetric 2x2 covariance
/// block.
///
/// `covariance` is a flat row-major length-4 `Float64Array` (`[c00, c01, c10,
/// c11]`). Throws a typed `IntegrityError` on non-finite entries or a
/// non-positive-semidefinite block.
#[wasm_bindgen(js_name = errorEllipse2x2Unit)]
pub fn error_ellipse_2x2_unit(covariance: &[f64]) -> Result<ErrorEllipse2, JsValue> {
    let block = cov2x2(covariance)?;
    core_integrity::error_ellipse_2x2_unit(block)
        .map(ErrorEllipse2::from)
        .map_err(integrity_error)
}

/// Standard deviation for one gain row and per-measurement sigmas.
#[wasm_bindgen(js_name = metricSigma)]
pub fn metric_sigma(gain_row: &[f64], sigmas_m: &[f64]) -> f64 {
    core_integrity::metric_sigma(gain_row, sigmas_m)
}

/// Covariance cross term for two gain rows and per-measurement sigmas.
#[wasm_bindgen(js_name = metricCross)]
pub fn metric_cross(gain_row_a: &[f64], gain_row_b: &[f64], sigmas_m: &[f64]) -> f64 {
    core_integrity::metric_cross(gain_row_a, gain_row_b, sigmas_m)
}

/// Inverse complementary error function `erfc^{-1}(y)`, or `undefined` outside `(0, 2)`.
#[wasm_bindgen(js_name = erfcInv)]
pub fn erfc_inv(y: f64) -> Option<f64> {
    core_integrity::erfc_inv(y)
}

/// Standard normal upper-tail probability `Q(x) = P(Z > x)`.
#[wasm_bindgen(js_name = normalQ)]
pub fn normal_q(x: f64) -> f64 {
    core_integrity::normal_q(x)
}

/// Inverse standard normal upper-tail probability `Q^{-1}(p)`, or `undefined` outside `(0, 1)`.
#[wasm_bindgen(js_name = normalQInv)]
pub fn normal_q_inv(p: f64) -> Option<f64> {
    core_integrity::normal_q_inv(p)
}

#[wasm_bindgen(typescript_custom_section)]
const TS_INTEGRITY: &str = r#"
export type IntegrityErrorDetail =
    | { kind: "NON_FINITE"; message: string }
    | { kind: "NOT_POSITIVE_SEMIDEFINITE"; message: string }
    | { kind: "INVALID_PROBABILITY"; reason: string; message: string }
    | { kind: "INVALID_INPUT"; field: string; reason: string; message: string }
    | { kind: "SINGULAR"; message: string };

export interface IntegrityError extends Error {
    readonly name: "IntegrityError";
    readonly detail: IntegrityErrorDetail;
}
"#;
