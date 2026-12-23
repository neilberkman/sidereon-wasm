//! Dense bounded-variable linear least squares (`lsqLinearBvls`), non-negative
//! least squares (`nnls`, `nnlsWithOptions`), warm-start inputs, and dense
//! strictly-convex quadratic programming (`solveDenseQp`).
//!
//! Thin wrapper over `trust_region_least_squares::{lsq_linear, nnls, qp}`.
//! Vectors and matrices cross as typed arrays (`Float64Array`, `Int8Array`).

use serde::{Deserialize, Serialize};
use serde_json::json;
use wasm_bindgen::prelude::*;

use trust_region_least_squares::lsq_linear::{
    lsq_linear_bvls as core_lsq_linear_bvls, BvlsOptions as CoreBvlsOptions,
    BvlsResult as CoreBvlsResult, BvlsStatus as CoreBvlsStatus,
    LeastSquaresStart as CoreLeastSquaresStart, LinearLeastSquaresError,
};
use trust_region_least_squares::nnls::{
    nnls as core_nnls, nnls_with_options as core_nnls_with_options, NnlsOptions as CoreNnlsOptions,
    NnlsResult as CoreNnlsResult,
};
use trust_region_least_squares::qp::{
    solve_dense_qp as core_solve_dense_qp, QpConstraint as CoreQpConstraint,
    QpError as CoreQpError, QpOptions as CoreQpOptions, QpResult as CoreQpResult,
    QpStatus as CoreQpStatus,
};

use crate::error::{
    enum_arg, index_arg, range_error, reject_unknown_keys, to_plain_js, type_error, typed_error,
};
use crate::label::upper_snake_variant;

#[wasm_bindgen(typescript_custom_section)]
const TS_LINEAR_LEAST_SQUARES: &str = r#"
export type LeastSquaresStart =
  | { kind: "parameters"; values: Float64Array | number[] }
  | { kind: "activeMask"; active: Int8Array | number[] };

export interface BvlsOptions {
  tol?: number | null;
  maxIter?: number | null;
  start?: LeastSquaresStart | null;
}

export interface NnlsOptions {
  maxIter?: number | null;
  start?: LeastSquaresStart | null;
}

export interface QpConstraintBlock {
  matrix: Float64Array | number[];
  rhs: Float64Array | number[];
}

export interface QpOptions {
  /**
   * If the equalities, inequalities and bounds have no common point, the right-hand
   * sides of all equalities and inequalities are relaxed by this tolerance, relative
   * to the size of their numbers. Bounds stay as they are. It is at least zero and
   * below one, and `64 * Number.EPSILON` by default. Zero refuses every
   * contradiction. It changes no result of a feasible problem.
   */
  tolerance?: number | null;
  /**
   * Maximum number of active-set changes across all phases, a positive integer,
   * 10000 by default. Nearly singular Hessians with hundreds of variables can take
   * more, which throws a `QpError` with `detail.kind` `"STEP_LIMIT"`.
   */
  maxSteps?: number | null;
}

export type QpConstraint =
  | { kind: "equality"; index: number }
  | { kind: "inequality"; index: number }
  | { kind: "lowerBound"; index: number }
  | { kind: "upperBound"; index: number }
  | { kind: "fixedBound"; index: number };

export type LinearLeastSquaresErrorDetail =
  | { kind: "INVALID_ARGUMENT"; argument: string; reason: string }
  | { kind: "NUMERICAL_FAILURE"; operation: string }
  | { kind: "ITERATION_LIMIT"; limit: number }
  | { kind: string };

export type QpErrorDetail =
  | { kind: "INVALID_ARGUMENT"; argument: string; reason: string }
  | { kind: "INFEASIBLE" }
  | { kind: "UNBOUNDED" }
  | { kind: "NON_CONVEX" }
  | { kind: "SEMIDEFINITE_HESSIAN" }
  | { kind: "CYCLING" }
  | { kind: "STEP_LIMIT"; limit: number }
  | { kind: "NUMERICAL_FAILURE" }
  | { kind: string };
"#;

/// Stopping condition for bounded-variable linear least squares, matching
/// SciPy's numeric status codes.
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BvlsStatus {
    /// Exhausted `maxIter` before reaching optimality.
    IterationLimit = 0,
    /// The minimum is reached and at least one parameter is at a bound.
    Optimality = 1,
    /// Not returned by `lsqLinearBvls`.
    CostChange = 2,
    /// The minimum is reached and no parameter is at a bound.
    Unconstrained = 3,
}

impl From<CoreBvlsStatus> for BvlsStatus {
    fn from(status: CoreBvlsStatus) -> Self {
        match status {
            CoreBvlsStatus::IterationLimit => Self::IterationLimit,
            CoreBvlsStatus::Optimality => Self::Optimality,
            CoreBvlsStatus::CostChange => Self::CostChange,
            CoreBvlsStatus::Unconstrained => Self::Unconstrained,
            _ => Self::IterationLimit,
        }
    }
}

/// Stable camelCase string label for a [`BvlsStatus`] value.
#[wasm_bindgen(js_name = bvlsStatusLabel)]
pub fn bvls_status_label(
    #[wasm_bindgen(unchecked_param_type = "BvlsStatus")] status: f64,
) -> Result<String, JsValue> {
    let status = enum_arg(
        status,
        "status",
        "BvlsStatus",
        &[
            BvlsStatus::IterationLimit,
            BvlsStatus::Optimality,
            BvlsStatus::CostChange,
            BvlsStatus::Unconstrained,
        ],
    )?;
    Ok(match status {
        BvlsStatus::IterationLimit => "iterationLimit",
        BvlsStatus::Optimality => "optimality",
        BvlsStatus::CostChange => "costChange",
        BvlsStatus::Unconstrained => "unconstrained",
    }
    .to_owned())
}

/// Termination status of a dense strictly-convex quadratic program.
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum QpStatus {
    /// A finite optimal point was found.
    Optimal = 0,
    /// The constraints have no common point. The result is optimal with all equalities and
    /// inequalities relaxed by `QpOptions.tolerance`.
    Relaxed = 1,
}

impl TryFrom<CoreQpStatus> for QpStatus {
    type Error = JsValue;

    fn try_from(status: CoreQpStatus) -> Result<Self, JsValue> {
        match status {
            CoreQpStatus::Optimal => Ok(Self::Optimal),
            CoreQpStatus::Relaxed => Ok(Self::Relaxed),
            _ => Err(range_error("unsupported QpStatus value")),
        }
    }
}

/// Stable camelCase string label for a [`QpStatus`] value.
#[wasm_bindgen(js_name = qpStatusLabel)]
pub fn qp_status_label(
    #[wasm_bindgen(unchecked_param_type = "QpStatus")] status: f64,
) -> Result<String, JsValue> {
    let status = enum_arg(
        status,
        "status",
        "QpStatus",
        &[QpStatus::Optimal, QpStatus::Relaxed],
    )?;
    Ok(match status {
        QpStatus::Optimal => "optimal",
        QpStatus::Relaxed => "relaxed",
    }
    .to_owned())
}

fn lls_error(error: LinearLeastSquaresError) -> JsValue {
    let detail = match &error {
        LinearLeastSquaresError::InvalidArgument { argument, reason } => json!({
            "kind": "INVALID_ARGUMENT",
            "argument": argument,
            "reason": reason,
        }),
        LinearLeastSquaresError::NumericalFailure { operation } => json!({
            "kind": "NUMERICAL_FAILURE",
            "operation": operation,
        }),
        LinearLeastSquaresError::IterationLimit { limit } => json!({
            "kind": "ITERATION_LIMIT",
            "limit": limit,
        }),
        other => json!({ "kind": upper_snake_variant(other) }),
    };
    typed_error("LinearLeastSquaresError", &error.to_string(), detail)
}

fn qp_error(error: CoreQpError) -> JsValue {
    let detail = match &error {
        CoreQpError::InvalidArgument { argument, reason } => json!({
            "kind": "INVALID_ARGUMENT",
            "argument": argument,
            "reason": reason,
        }),
        CoreQpError::Infeasible => json!({ "kind": "INFEASIBLE" }),
        CoreQpError::Unbounded => json!({ "kind": "UNBOUNDED" }),
        CoreQpError::NonConvex => json!({ "kind": "NON_CONVEX" }),
        CoreQpError::SemidefiniteHessian => json!({ "kind": "SEMIDEFINITE_HESSIAN" }),
        CoreQpError::Cycling => json!({ "kind": "CYCLING" }),
        CoreQpError::StepLimit { limit } => json!({
            "kind": "STEP_LIMIT",
            "limit": limit,
        }),
        CoreQpError::NumericalFailure => json!({ "kind": "NUMERICAL_FAILURE" }),
        other => json!({ "kind": upper_snake_variant(other) }),
    };
    typed_error("QpError", &error.to_string(), detail)
}

fn parse_start(value: JsValue) -> Result<CoreLeastSquaresStart, JsValue> {
    if !value.is_object() || value.is_null() {
        return Err(type_error(
            "start must be { kind: \"parameters\", values } or { kind: \"activeMask\", active }",
        ));
    }
    let kind = js_sys::Reflect::get(&value, &JsValue::from_str("kind"))?
        .as_string()
        .ok_or_else(|| type_error("start.kind must be \"parameters\" or \"activeMask\""))?;
    match kind.as_str() {
        "parameters" => {
            reject_unknown_keys(&value, "LeastSquaresStart", &["kind", "values"])?;
            let raw = js_sys::Reflect::get(&value, &JsValue::from_str("values"))?;
            let values: Vec<f64> = serde_wasm_bindgen::from_value(raw)
                .map_err(|e| type_error(&format!("invalid start.values: {e}")))?;
            Ok(CoreLeastSquaresStart::Parameters(values))
        }
        "activeMask" | "active_mask" => {
            reject_unknown_keys(&value, "LeastSquaresStart", &["kind", "active"])?;
            let raw = js_sys::Reflect::get(&value, &JsValue::from_str("active"))?;
            let floats: Vec<f64> = serde_wasm_bindgen::from_value(raw)
                .map_err(|e| type_error(&format!("invalid start.active: {e}")))?;
            let mut active = Vec::with_capacity(floats.len());
            for (idx, v) in floats.into_iter().enumerate() {
                if !v.is_finite() || v.fract() != 0.0 || !(-128.0..=127.0).contains(&v) {
                    return Err(range_error(&format!(
                        "start.active[{idx}] must be an integer in [-128, 127]"
                    )));
                }
                active.push(v as i8);
            }
            Ok(CoreLeastSquaresStart::ActiveMask(active))
        }
        other => Err(type_error(&format!(
            "unknown start kind {other:?}: expected \"parameters\" or \"activeMask\""
        ))),
    }
}

fn parse_bvls_options(value: JsValue) -> Result<CoreBvlsOptions, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(CoreBvlsOptions::default());
    }
    reject_unknown_keys(&value, "BvlsOptions", &["tol", "maxIter", "start"])?;
    let mut opts = CoreBvlsOptions::default();
    let tol_val = js_sys::Reflect::get(&value, &JsValue::from_str("tol"))?;
    if !tol_val.is_undefined() && !tol_val.is_null() {
        let tol = tol_val
            .as_f64()
            .ok_or_else(|| type_error("BvlsOptions.tol must be a number"))?;
        opts = opts.with_tol(tol);
    }
    let max_iter_val = js_sys::Reflect::get(&value, &JsValue::from_str("maxIter"))?;
    if !max_iter_val.is_undefined() && !max_iter_val.is_null() {
        let num = max_iter_val
            .as_f64()
            .ok_or_else(|| type_error("BvlsOptions.maxIter must be a number"))?;
        opts = opts.with_max_iter(Some(index_arg(num, "maxIter")?));
    }
    let start_val = js_sys::Reflect::get(&value, &JsValue::from_str("start"))?;
    if !start_val.is_undefined() && !start_val.is_null() {
        opts = opts.with_start(Some(parse_start(start_val)?));
    }
    Ok(opts)
}

fn parse_nnls_options(value: JsValue) -> Result<CoreNnlsOptions, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(CoreNnlsOptions::default());
    }
    reject_unknown_keys(&value, "NnlsOptions", &["maxIter", "start"])?;
    let mut opts = CoreNnlsOptions::default();
    let max_iter_val = js_sys::Reflect::get(&value, &JsValue::from_str("maxIter"))?;
    if !max_iter_val.is_undefined() && !max_iter_val.is_null() {
        let num = max_iter_val
            .as_f64()
            .ok_or_else(|| type_error("NnlsOptions.maxIter must be a number"))?;
        opts = opts.with_max_iter(Some(index_arg(num, "maxIter")?));
    }
    let start_val = js_sys::Reflect::get(&value, &JsValue::from_str("start"))?;
    if !start_val.is_undefined() && !start_val.is_null() {
        opts = opts.with_start(Some(parse_start(start_val)?));
    }
    Ok(opts)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct QpConstraintBlockInput {
    matrix: Vec<f64>,
    rhs: Vec<f64>,
}

type QpBlockData = (Vec<f64>, Vec<f64>);

fn parse_qp_block(value: JsValue, name: &str) -> Result<Option<QpBlockData>, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(None);
    }
    reject_unknown_keys(&value, name, &["matrix", "rhs"])?;
    let block: QpConstraintBlockInput = serde_wasm_bindgen::from_value(value)
        .map_err(|e| type_error(&format!("invalid {name}: {e}")))?;
    Ok(Some((block.matrix, block.rhs)))
}

fn parse_qp_options(value: JsValue) -> Result<CoreQpOptions, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(CoreQpOptions::default());
    }
    reject_unknown_keys(&value, "QpOptions", &["tolerance", "maxSteps"])?;
    let mut opts = CoreQpOptions::default();
    let tol_val = js_sys::Reflect::get(&value, &JsValue::from_str("tolerance"))?;
    if !tol_val.is_undefined() && !tol_val.is_null() {
        let tol = tol_val
            .as_f64()
            .ok_or_else(|| type_error("QpOptions.tolerance must be a number"))?;
        opts = opts.with_tolerance(tol);
    }
    let max_steps_val = js_sys::Reflect::get(&value, &JsValue::from_str("maxSteps"))?;
    if !max_steps_val.is_undefined() && !max_steps_val.is_null() {
        let num = max_steps_val
            .as_f64()
            .ok_or_else(|| type_error("QpOptions.maxSteps must be a number"))?;
        opts = opts.with_max_steps(index_arg(num, "maxSteps")?);
    }
    Ok(opts)
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum QpConstraintJs {
    Equality { index: usize },
    Inequality { index: usize },
    LowerBound { index: usize },
    UpperBound { index: usize },
    FixedBound { index: usize },
}

impl From<CoreQpConstraint> for QpConstraintJs {
    fn from(c: CoreQpConstraint) -> Self {
        match c {
            CoreQpConstraint::Equality(index) => Self::Equality { index },
            CoreQpConstraint::Inequality(index) => Self::Inequality { index },
            CoreQpConstraint::LowerBound(index) => Self::LowerBound { index },
            CoreQpConstraint::UpperBound(index) => Self::UpperBound { index },
            CoreQpConstraint::FixedBound(index) => Self::FixedBound { index },
            _ => Self::Equality { index: 0 },
        }
    }
}

/// Solution and diagnostics from [`lsqLinearBvls`].
#[wasm_bindgen]
#[derive(Clone, PartialEq)]
pub struct BvlsResult {
    inner: CoreBvlsResult,
}

#[wasm_bindgen]
impl BvlsResult {
    /// Compare two BVLS results for exact equality.
    pub fn equals(&self, other: &BvlsResult) -> bool {
        self.inner == other.inner
    }

    /// Fitted parameter vector (`Float64Array`).
    #[wasm_bindgen(getter)]
    pub fn x(&self) -> Vec<f64> {
        self.inner.x.clone()
    }

    /// Half the sum of squares of the residuals (`0.5 * ||A x - b||^2`).
    #[wasm_bindgen(getter)]
    pub fn cost(&self) -> f64 {
        self.inner.cost
    }

    /// Residual vector `A x - b` (`Float64Array`).
    #[wasm_bindgen(getter)]
    pub fn fun(&self) -> Vec<f64> {
        self.inner.fun.clone()
    }

    /// Maximum violation of the first-order optimality conditions. It is zero unless
    /// `maxIter` ended the solve.
    #[wasm_bindgen(getter)]
    pub fn optimality(&self) -> f64 {
        self.inner.optimality
    }

    /// Active-bound mask (`Int8Array`): `-1` lower/fixed, `0` free, `+1` upper.
    #[wasm_bindgen(getter, js_name = activeMask)]
    pub fn active_mask(&self) -> Vec<i8> {
        self.inner.active_mask.clone()
    }

    /// Iteration count, including initialization, with the SciPy convention.
    #[wasm_bindgen(getter)]
    pub fn nit(&self) -> usize {
        self.inner.nit
    }

    /// Number of least-squares factorizations performed.
    #[wasm_bindgen(getter)]
    pub fn factorizations(&self) -> usize {
        self.inner.factorizations
    }

    /// Termination status code (`BvlsStatus`).
    #[wasm_bindgen(getter)]
    pub fn status(&self) -> BvlsStatus {
        self.inner.status.into()
    }

    /// Whether the solver stopped before exhausting the iteration budget.
    #[wasm_bindgen(getter)]
    pub fn success(&self) -> bool {
        self.inner.success()
    }
}

/// Parameter estimates and residual norm from [`nnls`] / [`nnlsWithOptions`].
#[wasm_bindgen]
#[derive(Clone, PartialEq)]
pub struct NnlsResult {
    inner: CoreNnlsResult,
}

#[wasm_bindgen]
impl NnlsResult {
    /// Compare two NNLS results for exact equality.
    pub fn equals(&self, other: &NnlsResult) -> bool {
        self.inner == other.inner
    }

    /// Fitted non-negative parameter vector (`Float64Array`).
    #[wasm_bindgen(getter)]
    pub fn x(&self) -> Vec<f64> {
        self.inner.x.clone()
    }

    /// Euclidean residual norm `||A x - b||_2`.
    #[wasm_bindgen(getter, js_name = residualNorm)]
    pub fn residual_norm(&self) -> f64 {
        self.inner.residual_norm
    }

    /// Active-bound mask (`Int8Array`): `-1` lower bound (`x_i == 0`), `0` free.
    #[wasm_bindgen(getter, js_name = activeMask)]
    pub fn active_mask(&self) -> Vec<i8> {
        self.inner.active_mask.clone()
    }

    /// Number of active-set factorization updates or free-set factorizations.
    #[wasm_bindgen(getter)]
    pub fn factorizations(&self) -> usize {
        self.inner.factorizations
    }
}

/// Solution and dual multipliers from [`solveDenseQp`].
#[wasm_bindgen]
#[derive(Clone, PartialEq)]
pub struct QpResult {
    inner: CoreQpResult,
}

#[wasm_bindgen]
impl QpResult {
    /// Compare two QP results for exact equality.
    pub fn equals(&self, other: &QpResult) -> bool {
        self.inner == other.inner
    }

    /// Optimal primal vector (`Float64Array`).
    #[wasm_bindgen(getter)]
    pub fn x(&self) -> Vec<f64> {
        self.inner.x.clone()
    }

    /// Optimal objective value `0.5 * x^T H x + c^T x`.
    #[wasm_bindgen(getter)]
    pub fn objective(&self) -> f64 {
        self.inner.objective
    }

    /// Signed Lagrange multipliers for equality constraints (`Float64Array`).
    #[wasm_bindgen(getter, js_name = equalityMultipliers)]
    pub fn equality_multipliers(&self) -> Vec<f64> {
        self.inner.equality_multipliers.clone()
    }

    /// Non-negative Lagrange multipliers for inequality constraints (`Float64Array`).
    #[wasm_bindgen(getter, js_name = inequalityMultipliers)]
    pub fn inequality_multipliers(&self) -> Vec<f64> {
        self.inner.inequality_multipliers.clone()
    }

    /// Non-negative lower-bound multipliers (`Float64Array`).
    #[wasm_bindgen(getter, js_name = lowerMultipliers)]
    pub fn lower_multipliers(&self) -> Vec<f64> {
        self.inner.lower_multipliers.clone()
    }

    /// Non-negative upper-bound multipliers (`Float64Array`).
    #[wasm_bindgen(getter, js_name = upperMultipliers)]
    pub fn upper_multipliers(&self) -> Vec<f64> {
        self.inner.upper_multipliers.clone()
    }

    /// The constraints that hold as equations at the exact minimizer: equalities and
    /// fixed bounds first, then inequalities and bounds. Rows without a nonzero
    /// coefficient are left out.
    #[wasm_bindgen(getter, js_name = activeSet, unchecked_return_type = "QpConstraint[]")]
    pub fn active_set(&self) -> Result<JsValue, JsValue> {
        let out: Vec<QpConstraintJs> = self
            .inner
            .active_set
            .iter()
            .copied()
            .map(QpConstraintJs::from)
            .collect();
        to_plain_js(&out, "QpConstraint[]")
    }

    /// Number of active-set changes, including those of attempts in doubles or with
    /// fewer bits that had to be continued with exact decisions.
    #[wasm_bindgen(getter)]
    pub fn steps(&self) -> usize {
        self.inner.steps
    }

    /// Termination status: `QpStatus.Optimal`, or `QpStatus.Relaxed` if the
    /// constraints have no common point and were relaxed by `QpOptions.tolerance`.
    #[wasm_bindgen(getter)]
    pub fn status(&self) -> Result<QpStatus, JsValue> {
        self.inner.status.try_into()
    }
}

/// Minimize `0.5 * ||A x - b||^2` subject to componentwise bounds `lb <= x <= ub`.
///
/// `a` is an `m`-by-`n` row-major `Float64Array`. Pass `-Infinity` / `Infinity`
/// for omitted lower/upper bounds, or equal finite bounds to fix a variable.
/// Supports optional warm starts via `options.start`; a start changes only the
/// work, and whether `maxIter` or the limit of work is reached. Parameters,
/// residuals and cost are those of the exact minimizer for the given doubles, each
/// rounded once. Dependent columns give the minimizer of least norm. If
/// `maxIter` ends the solve, the result holds the values of the last step and
/// the status `BvlsStatus.IterationLimit`.
///
/// A result beyond the double range, or a solve beyond a fixed limit of work,
/// throws a `LinearLeastSquaresError` with `detail.kind` `"NUMERICAL_FAILURE"`.
/// Designs with hundreds of nearly dependent columns, and numbers that differ
/// in size by hundreds of orders of magnitude, can reach that limit. The
/// call blocks the thread; hundreds of parameters can take seconds, and with nearly
/// dependent columns half a minute or more.
#[wasm_bindgen(js_name = lsqLinearBvls)]
pub fn lsq_linear_bvls(
    a: &[f64],
    b: &[f64],
    m: f64,
    n: f64,
    lb: &[f64],
    ub: &[f64],
    #[wasm_bindgen(unchecked_optional_param_type = "BvlsOptions | null")] options: JsValue,
) -> Result<BvlsResult, JsValue> {
    let m = index_arg(m, "m")?;
    let n = index_arg(n, "n")?;
    let options = parse_bvls_options(options)?;
    let inner = core_lsq_linear_bvls(a, b, m, n, lb, ub, &options).map_err(lls_error)?;
    Ok(BvlsResult { inner })
}

/// Minimize `||A x - b||_2` subject to `x >= 0` with the Lawson-Hanson method.
///
/// `a` is an `m`-by-`n` row-major `Float64Array`. A positive `maxIter` that
/// is reached throws a `LinearLeastSquaresError` with `detail.kind`
/// `"ITERATION_LIMIT"`. Omitted or zero sets no limit. Parameters and residual
/// norm are those of the exact minimizer for the given doubles, each rounded
/// once, and dependent columns give the minimizer of least norm. The range, the
/// limit of work and the times stated on `lsqLinearBvls` apply here too.
#[wasm_bindgen(js_name = nnls)]
pub fn nnls(
    a: &[f64],
    b: &[f64],
    m: f64,
    n: f64,
    max_iter: Option<f64>,
) -> Result<NnlsResult, JsValue> {
    let m = index_arg(m, "m")?;
    let n = index_arg(n, "n")?;
    let max_iter = max_iter.map(|v| index_arg(v, "maxIter")).transpose()?;
    let inner = core_nnls(a, b, m, n, max_iter).map_err(lls_error)?;
    Ok(NnlsResult { inner })
}

/// Minimize `||A x - b||_2` subject to `x >= 0`, optionally starting from a
/// prior parameter estimate or active mask (`options.start`). A start changes only
/// the work, and whether `maxIter` or the limit of work is reached.
#[wasm_bindgen(js_name = nnlsWithOptions)]
pub fn nnls_with_options(
    a: &[f64],
    b: &[f64],
    m: f64,
    n: f64,
    #[wasm_bindgen(unchecked_optional_param_type = "NnlsOptions | null")] options: JsValue,
) -> Result<NnlsResult, JsValue> {
    let m = index_arg(m, "m")?;
    let n = index_arg(n, "n")?;
    let options = parse_nnls_options(options)?;
    let inner = core_nnls_with_options(a, b, m, n, &options).map_err(lls_error)?;
    Ok(NnlsResult { inner })
}

/// Minimize `0.5 * x^T H x + c^T x` subject to optional linear equalities
/// `E x = e`, linear inequalities `G x >= g`, and variable bounds `lb <= x <= ub`.
///
/// `h` is symmetric row-major `n`-by-`n`. `eq` and `ineq` are optional
/// `{ matrix, rhs }` objects (or `null`/`undefined`).
///
/// Solution, objective and multipliers are those of the exact minimizer for the
/// given doubles, each rounded once; multipliers that are not unique have the
/// least norm. If the equalities, inequalities and bounds have no common point and
/// `options.tolerance` is not zero, every equality `a x = b` and inequality
/// `a x >= b` is relaxed by `tolerance * (|b| + max |a_j| + sum |a_j| m_j)`, where
/// `m_j` is the least size that the bounds of `x_j` admit: zero if they admit zero,
/// and the size of the value of a fixed variable. Bounds stay as they are. The
/// result then has the status `QpStatus.Relaxed`. Constraints that still contradict
/// each other throw a `QpError` with `detail.kind` `"INFEASIBLE"`.
///
/// A result beyond the double range, or a solve beyond a fixed limit of work,
/// throws a `QpError` with `detail.kind` `"NUMERICAL_FAILURE"`. That limit can be
/// reached for numbers that differ in size by hundreds of orders of magnitude, for
/// hundreds of active constraints that nearly depend on each other, for nearly
/// singular matrices, and for programs with hundreds of variables and thousands of
/// rows whose equalities depend on each other or whose constraints are relaxed.
/// The call blocks the thread; programs with hundreds of variables can take
/// seconds, and those that need exact steps can take minutes.
#[wasm_bindgen(js_name = solveDenseQp)]
pub fn solve_dense_qp(
    h: &[f64],
    c: &[f64],
    #[wasm_bindgen(unchecked_param_type = "QpConstraintBlock | null | undefined")] eq: JsValue,
    #[wasm_bindgen(unchecked_param_type = "QpConstraintBlock | null | undefined")] ineq: JsValue,
    lb: &[f64],
    ub: &[f64],
    #[wasm_bindgen(unchecked_optional_param_type = "QpOptions | null")] options: JsValue,
) -> Result<QpResult, JsValue> {
    let eq_owned = parse_qp_block(eq, "eq")?;
    let ineq_owned = parse_qp_block(ineq, "ineq")?;
    let options = parse_qp_options(options)?;
    let eq_ref = eq_owned.as_ref().map(|(m, r)| (m.as_slice(), r.as_slice()));
    let ineq_ref = ineq_owned
        .as_ref()
        .map(|(m, r)| (m.as_slice(), r.as_slice()));
    let inner = core_solve_dense_qp(h, c, eq_ref, ineq_ref, lb, ub, &options).map_err(qp_error)?;
    Ok(QpResult { inner })
}
