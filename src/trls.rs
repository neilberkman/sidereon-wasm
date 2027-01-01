//! Generic data-driven trust-region least squares binding.
//!
//! Thin wrapper over the `trust-region-least-squares` crate's data path: the JS
//! caller selects a built-in residual kind (`linear`, `polynomial`,
//! `exponential`), hands over the data arrays, and the whole trust-region
//! iteration runs in Rust through [`solve_model_with_options`]. The residual and
//! Jacobian for every iteration are evaluated Rust-side, so the call pays one
//! boundary crossing in and one out, not one per function evaluation.
//!
//! Under wasm the default in-crate `NalgebraThinSvd` backend is used (the
//! bit-exact host-LAPACK seam needs `dlopen`, which wasm has no equivalent for),
//! so results are tolerance-close to SciPy rather than bit-for-bit; the
//! Linux-x86_64 native bit-exact bar lives in the core crate's own suite.
//!
//! The leave-one-out helper drives the same trust-region engine **serially**:
//! the core `solve_data_problem_drop_one` fans its re-solves across a rayon
//! pool, which wasm cannot enter, so this binding solves again with one masked
//! row at a time.

use serde::Deserialize;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

use trust_region_least_squares::batch::DropOneReport;
use trust_region_least_squares::data::{BuiltinResidual, DataProblem};
use trust_region_least_squares::loss::Loss;
use trust_region_least_squares::model::{solve_model_with_options, ResidualModel};
use trust_region_least_squares::trf::{
    DiffStep, FiniteDiffScaling as CoreFiniteDiffScaling, TrfError, TrfResult, TrfSolveOptions,
    TrustRegionSubproblem as CoreTrustRegionSubproblem, XScale,
};

use crate::error::{
    engine_error, enum_arg, index_arg, range_error, reject_unknown_keys, stated, type_error,
};

#[wasm_bindgen(typescript_custom_section)]
const TS_TRLS_V47: &str = r#"
export type TrustRegionSubproblemLike =
  | TrustRegionSubproblem
  | "scipy"
  | "minpackLmpar";

export type FiniteDiffScalingLike =
  | FiniteDiffScaling
  | "unscaled"
  | "fromXScale";

export type DiffStepInput = number | number[] | Float64Array;

export interface LeastSquaresRequest {
  kind: "linear" | "polynomial" | "exponential";
  x0: number[] | Float64Array;
  a?: number[] | Float64Array;
  b?: number[] | Float64Array;
  m?: number;
  n?: number;
  degree?: number;
  t?: number[] | Float64Array;
  y?: number[] | Float64Array;
  loss?: "linear" | "soft_l1" | "huber" | "cauchy" | "arctan" | null;
  fScale?: number | null;
  xScale?: "unit" | "jac" | null;
  xScaleValues?: number[] | Float64Array | null;
  maxNfev?: number | null;
  ftol?: number | null;
  xtol?: number | null;
  gtol?: number | null;
  subproblem?: TrustRegionSubproblemLike | null;
  diffStep?: DiffStepInput | null;
  diffStepScaling?: FiniteDiffScalingLike | null;
}
"#;

/// Method of the trust-region step in [`leastSquares`], [`leastSquaresDropOne`]
/// and every fit with a `subproblem` option. `MinpackLmpar` is the default.
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TrustRegionSubproblem {
    /// The step of SciPy's `solve_lsq_trust_region`. With the option
    /// `"scipy"`, a solve has the iterates of SciPy's `least_squares`.
    SciPy = 0,
    /// Moré (1977) / MINPACK `lmpar` safeguarded subproblem solver.
    MinpackLmpar = 1,
}

impl From<TrustRegionSubproblem> for CoreTrustRegionSubproblem {
    fn from(v: TrustRegionSubproblem) -> Self {
        match v {
            TrustRegionSubproblem::SciPy => Self::SciPy,
            TrustRegionSubproblem::MinpackLmpar => Self::MinpackLmpar,
        }
    }
}

const TRUST_REGION_SUBPROBLEMS: &[CoreTrustRegionSubproblem] = &[
    CoreTrustRegionSubproblem::SciPy,
    CoreTrustRegionSubproblem::MinpackLmpar,
];

/// Stable camelCase label for a [`TrustRegionSubproblem`] value.
#[wasm_bindgen(js_name = trustRegionSubproblemLabel)]
pub fn trust_region_subproblem_label(
    #[wasm_bindgen(unchecked_param_type = "TrustRegionSubproblem")] subproblem: f64,
) -> Result<String, JsValue> {
    let subproblem = enum_arg(
        subproblem,
        "subproblem",
        "TrustRegionSubproblem",
        TRUST_REGION_SUBPROBLEMS,
    )?;
    Ok(subproblem_label(subproblem)?.to_owned())
}

pub(crate) fn subproblem_label(
    subproblem: CoreTrustRegionSubproblem,
) -> Result<&'static str, JsValue> {
    match subproblem {
        CoreTrustRegionSubproblem::SciPy => Ok("scipy"),
        CoreTrustRegionSubproblem::MinpackLmpar => Ok("minpackLmpar"),
        other => Err(type_error(&format!("unknown subproblem {other:?}"))),
    }
}

/// Finite-difference step scaling mode for two-point Jacobians.
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FiniteDiffScaling {
    /// SciPy's default: ignores `xScale`.
    Unscaled = 0,
    /// Uses `max(scale_j, |x_j|)` from `xScale` as the step floor.
    FromXScale = 1,
}

impl From<FiniteDiffScaling> for CoreFiniteDiffScaling {
    fn from(v: FiniteDiffScaling) -> Self {
        match v {
            FiniteDiffScaling::Unscaled => Self::Unscaled,
            FiniteDiffScaling::FromXScale => Self::FromXScale,
        }
    }
}

const FINITE_DIFF_SCALINGS: &[CoreFiniteDiffScaling] = &[
    CoreFiniteDiffScaling::Unscaled,
    CoreFiniteDiffScaling::FromXScale,
];

/// Stable camelCase label for a [`FiniteDiffScaling`] value.
#[wasm_bindgen(js_name = finiteDiffScalingLabel)]
pub fn finite_diff_scaling_label(
    #[wasm_bindgen(unchecked_param_type = "FiniteDiffScaling")] scaling: f64,
) -> Result<String, JsValue> {
    let scaling = enum_arg(
        scaling,
        "scaling",
        "FiniteDiffScaling",
        FINITE_DIFF_SCALINGS,
    )?;
    Ok(match scaling {
        CoreFiniteDiffScaling::Unscaled => "unscaled",
        CoreFiniteDiffScaling::FromXScale => "fromXScale",
        _ => "unscaled",
    }
    .to_owned())
}

/// Map a solver error onto the JS exception class a developer expects: caller
/// shape/budget mistakes become `TypeError`, out-of-domain numbers become
/// `RangeError`, and a genuine solve failure carries the engine message.
fn trf_err(err: TrfError) -> JsValue {
    match err {
        TrfError::EmptyResidual
        | TrfError::EmptyParameters
        | TrfError::InsufficientRows { .. }
        | TrfError::SizeOverflow { .. }
        | TrfError::DegreeOverflow { .. }
        | TrfError::InvalidMaxNfev
        | TrfError::InvalidXScaleLength { .. }
        | TrfError::InvalidSliceLength { .. }
        | TrfError::InvalidJacobianLength { .. }
        | TrfError::InvalidResidualLength { .. } => type_error(&err.to_string()),
        TrfError::NonFiniteParameters
        | TrfError::NonFiniteInitialResidual
        | TrfError::InvalidFScale { .. }
        | TrfError::InvalidXScaleValue { .. } => range_error(&err.to_string()),
        TrfError::InvalidSvdOutput(_) | TrfError::Backend(_) => engine_error(err),
    }
}

/// The data-driven least-squares request: the residual kind, its data, the
/// starting point, and the SciPy `least_squares` options.
///
/// `kind` selects the residual and which data fields are read:
/// - `"linear"`: `a` (row-major `m`-by-`n` design matrix), `b` (length `m`),
///   `m`, `n`. `residual_i = (sum_j a[i*n+j] x[j]) - b[i]`.
/// - `"polynomial"`: `degree`, `t`, `y`. Fits `n = degree + 1` coefficients
///   (lowest order first); `residual_i = horner(x, t_i) - y_i`.
/// - `"exponential"`: `t`, `y`. Three parameters `[amp, rate, offset]`;
///   `residual_i = (x[0] exp(x[1] t_i) + x[2]) - y_i`.
///
/// Options default to the SciPy `least_squares` defaults (`linear` loss,
/// `fScale = 1`, unit `xScale`, `ftol = xtol = 1e-8`, `gtol = 1e-10`,
/// `maxNfev = 100 * n`). `xScale` is `"unit"` or `"jac"`; for per-parameter
/// scales pass a positive `xScaleValues` `Float64Array` of length `n` instead
/// of `xScale`; both together throw.
#[derive(Deserialize)]
#[serde(untagged)]
pub(crate) enum EnumOrLabel {
    Enum(f64),
    Label(String),
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DataProblemInput {
    kind: String,
    x0: Vec<f64>,
    a: Option<Vec<f64>>,
    b: Option<Vec<f64>>,
    m: Option<f64>,
    n: Option<f64>,
    degree: Option<f64>,
    t: Option<Vec<f64>>,
    y: Option<Vec<f64>>,
    loss: Option<String>,
    f_scale: Option<f64>,
    x_scale: Option<String>,
    x_scale_values: Option<Vec<f64>>,
    max_nfev: Option<f64>,
    ftol: Option<f64>,
    xtol: Option<f64>,
    gtol: Option<f64>,
    subproblem: Option<EnumOrLabel>,
    diff_step_scaling: Option<EnumOrLabel>,
}

const LINEAR_REQUEST_KEYS: &[&str] = &[
    "kind",
    "x0",
    "a",
    "b",
    "m",
    "n",
    "loss",
    "fScale",
    "xScale",
    "xScaleValues",
    "maxNfev",
    "ftol",
    "xtol",
    "gtol",
    "subproblem",
    "diffStep",
    "diffStepScaling",
];

const POLYNOMIAL_REQUEST_KEYS: &[&str] = &[
    "kind",
    "x0",
    "degree",
    "t",
    "y",
    "loss",
    "fScale",
    "xScale",
    "xScaleValues",
    "maxNfev",
    "ftol",
    "xtol",
    "gtol",
    "subproblem",
    "diffStep",
    "diffStepScaling",
];

const EXPONENTIAL_REQUEST_KEYS: &[&str] = &[
    "kind",
    "x0",
    "t",
    "y",
    "loss",
    "fScale",
    "xScale",
    "xScaleValues",
    "maxNfev",
    "ftol",
    "xtol",
    "gtol",
    "subproblem",
    "diffStep",
    "diffStepScaling",
];

fn parse_loss(value: Option<&str>) -> Result<Loss, JsValue> {
    let Some(label) = value else {
        return Ok(Loss::default());
    };
    Loss::from_label(label).ok_or_else(|| {
        type_error(&format!(
            "unknown loss {label:?}; expected one of linear, soft_l1, huber, cauchy, arctan"
        ))
    })
}

/// The loss with this label. `softL1` is a second spelling of `soft_l1`.
pub(crate) fn loss_from_label(label: &str) -> Option<Loss> {
    match label {
        "softL1" => Some(Loss::SoftL1),
        other => Loss::from_label(other),
    }
}

fn parse_x_scale(input: &DataProblemInput) -> Result<XScale, JsValue> {
    if input.x_scale.is_some() && input.x_scale_values.is_some() {
        return Err(type_error("pass either xScale or xScaleValues, not both"));
    }
    if let Some(values) = &input.x_scale_values {
        return Ok(XScale::Values(values.clone()));
    }
    match input.x_scale.as_deref().unwrap_or("unit") {
        "unit" => Ok(XScale::Unit),
        "jac" => Ok(XScale::Jac),
        other => Err(type_error(&format!(
            "unknown xScale {other:?}; expected \"unit\", \"jac\", or an xScaleValues array"
        ))),
    }
}

fn build_residual(input: &DataProblemInput) -> Result<BuiltinResidual, JsValue> {
    match input.kind.as_str() {
        "linear" => {
            let a = input
                .a
                .clone()
                .ok_or_else(|| type_error("linear kind requires a (design matrix)"))?;
            let b = input
                .b
                .clone()
                .ok_or_else(|| type_error("linear kind requires b (right-hand side)"))?;
            let m = index_arg(
                input
                    .m
                    .ok_or_else(|| type_error("linear kind requires m (row count)"))?,
                "m",
            )?;
            let n = index_arg(
                input
                    .n
                    .ok_or_else(|| type_error("linear kind requires n (column count)"))?,
                "n",
            )?;
            Ok(BuiltinResidual::Linear { a, b, m, n })
        }
        "polynomial" => {
            let degree = index_arg(
                input
                    .degree
                    .ok_or_else(|| type_error("polynomial kind requires degree"))?,
                "degree",
            )?;
            let t = input
                .t
                .clone()
                .ok_or_else(|| type_error("polynomial kind requires t (sample abscissae)"))?;
            let y = input
                .y
                .clone()
                .ok_or_else(|| type_error("polynomial kind requires y (sample ordinates)"))?;
            Ok(BuiltinResidual::Polynomial { degree, t, y })
        }
        "exponential" => {
            let t = input
                .t
                .clone()
                .ok_or_else(|| type_error("exponential kind requires t (sample abscissae)"))?;
            let y = input
                .y
                .clone()
                .ok_or_else(|| type_error("exponential kind requires y (sample ordinates)"))?;
            Ok(BuiltinResidual::Exponential { t, y })
        }
        other => Err(type_error(&format!(
            "unknown kind {other:?}; expected one of linear, polynomial, exponential"
        ))),
    }
}

struct BuiltProblem {
    problem: DataProblem,
    subproblem: Option<CoreTrustRegionSubproblem>,
    diff_step: Option<DiffStep>,
    diff_step_scaling: Option<CoreFiniteDiffScaling>,
}

impl BuiltProblem {
    fn solve_options(&self) -> TrfSolveOptions {
        let mut opts = TrfSolveOptions::from_trf(self.problem.options());
        if let Some(sub) = self.subproblem {
            opts = opts.with_subproblem(sub);
        }
        if let Some(step) = &self.diff_step {
            opts = opts.with_diff_step(step.clone());
        }
        if let Some(scaling) = self.diff_step_scaling {
            opts = opts.with_diff_step_scaling(scaling);
        }
        opts
    }
}

/// The stated trust-region step, or `None` for the default of the engine.
pub(crate) fn parse_subproblem(
    input: Option<EnumOrLabel>,
) -> Result<Option<CoreTrustRegionSubproblem>, JsValue> {
    match input {
        None => Ok(None),
        Some(EnumOrLabel::Enum(num)) => Ok(Some(enum_arg(
            num,
            "subproblem",
            "TrustRegionSubproblem",
            TRUST_REGION_SUBPROBLEMS,
        )?)),
        Some(EnumOrLabel::Label(label)) => match label.as_str() {
            "scipy" | "sciPy" | "SciPy" => Ok(Some(CoreTrustRegionSubproblem::SciPy)),
            "minpackLmpar" | "minpack_lmpar" => Ok(Some(CoreTrustRegionSubproblem::MinpackLmpar)),
            other => Err(type_error(&format!(
                "unknown subproblem {other:?}; expected \"scipy\" or \"minpackLmpar\""
            ))),
        },
    }
}

fn parse_diff_step_scaling(
    input: Option<EnumOrLabel>,
) -> Result<Option<CoreFiniteDiffScaling>, JsValue> {
    match input {
        None => Ok(None),
        Some(EnumOrLabel::Enum(num)) => Ok(Some(enum_arg(
            num,
            "diffStepScaling",
            "FiniteDiffScaling",
            FINITE_DIFF_SCALINGS,
        )?)),
        Some(EnumOrLabel::Label(label)) => match label.as_str() {
            "unscaled" => Ok(Some(CoreFiniteDiffScaling::Unscaled)),
            "fromXScale" | "from_x_scale" => Ok(Some(CoreFiniteDiffScaling::FromXScale)),
            other => Err(type_error(&format!(
                "unknown diffStepScaling {other:?}; expected \"unscaled\" or \"fromXScale\""
            ))),
        },
    }
}

fn parse_diff_step_js(value: JsValue) -> Result<Option<DiffStep>, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(None);
    }
    if let Some(scalar) = value.as_f64() {
        return Ok(Some(DiffStep::Scalar(scalar)));
    }
    if let Some(typed) = value.dyn_ref::<js_sys::Float64Array>() {
        return Ok(Some(DiffStep::PerParameter(crate::decode::numbers(typed)?)));
    }
    if crate::decode::is_array(&value)? {
        let values: Vec<f64> = crate::decode::from_value(value)
            .map_err(|e| type_error(&format!("invalid diffStep: {e}")))?;
        return Ok(Some(DiffStep::PerParameter(values)));
    }
    Err(type_error(
        "invalid diffStep: expected a number, number[], or Float64Array",
    ))
}

fn build_problem(request: JsValue) -> Result<BuiltProblem, JsValue> {
    if !request.is_object() || request.is_null() || crate::decode::is_array(&request)? {
        return Err(type_error(
            "invalid least-squares request: expected a plain object",
        ));
    }
    let kind_str = js_sys::Reflect::get(&request, &JsValue::from_str("kind"))?
        .as_string()
        .ok_or_else(|| {
            type_error("invalid least-squares request: kind must be \"linear\", \"polynomial\", or \"exponential\"")
        })?;
    match kind_str.as_str() {
        "linear" => reject_unknown_keys(
            &request,
            "LeastSquaresRequest (linear)",
            LINEAR_REQUEST_KEYS,
        )?,
        "polynomial" => reject_unknown_keys(
            &request,
            "LeastSquaresRequest (polynomial)",
            POLYNOMIAL_REQUEST_KEYS,
        )?,
        "exponential" => reject_unknown_keys(
            &request,
            "LeastSquaresRequest (exponential)",
            EXPONENTIAL_REQUEST_KEYS,
        )?,
        other => {
            return Err(type_error(&format!(
                "unknown kind {other:?}; expected one of linear, polynomial, exponential"
            )))
        }
    }
    let diff_step = parse_diff_step_js(js_sys::Reflect::get(
        &request,
        &JsValue::from_str("diffStep"),
    )?)?;
    let input: DataProblemInput = crate::decode::part_from_value(request)
        .map_err(|e| type_error(&format!("invalid least-squares request: {e}")))?;
    let kind = build_residual(&input)?;
    let mut problem = DataProblem::new(kind, input.x0.clone());
    problem.loss = parse_loss(input.loss.as_deref())?;
    problem.x_scale = parse_x_scale(&input)?;
    if problem.loss == Loss::Linear {
        crate::error::reject_unused(
            "the linear loss",
            &[stated(
                "fScale",
                crate::error::loss_scale(input.f_scale),
                &[problem.f_scale],
            )],
        )?;
    }
    if let Some(f_scale) = input.f_scale {
        problem.f_scale = f_scale;
    }
    if let Some(max_nfev) = input.max_nfev {
        problem.max_nfev = Some(index_arg(max_nfev, "maxNfev")?);
    }
    if let Some(ftol) = input.ftol {
        problem.ftol = ftol;
    }
    if let Some(xtol) = input.xtol {
        problem.xtol = xtol;
    }
    if let Some(gtol) = input.gtol {
        problem.gtol = gtol;
    }
    Ok(BuiltProblem {
        problem,
        subproblem: parse_subproblem(input.subproblem)?,
        diff_step,
        diff_step_scaling: parse_diff_step_scaling(input.diff_step_scaling)?,
    })
}

struct DropRow<'a> {
    inner: &'a BuiltinResidual,
    drop: usize,
}

impl ResidualModel for DropRow<'_> {
    fn residual(&self, x: &[f64], out: &mut Vec<f64>) {
        let mut full = Vec::new();
        self.inner.residual(x, &mut full);
        out.clear();
        for (i, value) in full.into_iter().enumerate() {
            if i != self.drop {
                out.push(value);
            }
        }
    }
}

/// The outcome of one trust-region least-squares solve, mirroring the fields of
/// `scipy.optimize.least_squares`'s `OptimizeResult`.
#[wasm_bindgen]
pub struct LeastSquaresResult {
    inner: TrfResult,
}

#[wasm_bindgen]
impl LeastSquaresResult {
    /// Solution parameter vector, `Float64Array` of length `n`.
    #[wasm_bindgen(getter)]
    pub fn x(&self) -> Vec<f64> {
        self.inner.x.clone()
    }

    /// Optimal cost `0.5 * sum(residual^2)` (after robust reweighting when a
    /// non-linear loss is used).
    #[wasm_bindgen(getter)]
    pub fn cost(&self) -> f64 {
        self.inner.cost
    }

    /// Residual vector at the solution, `Float64Array` of length `m`.
    #[wasm_bindgen(getter)]
    pub fn fun(&self) -> Vec<f64> {
        self.inner.fun.clone()
    }

    /// Row-major `m`-by-`n` Jacobian at the solution, flat `Float64Array` of
    /// length `m * n`.
    #[wasm_bindgen(getter)]
    pub fn jac(&self) -> Vec<f64> {
        self.inner.jac.clone()
    }

    /// Gradient `J^T f` at the solution, `Float64Array` of length `n`.
    #[wasm_bindgen(getter)]
    pub fn grad(&self) -> Vec<f64> {
        self.inner.grad.clone()
    }

    /// First-order optimality `||J^T f||_inf` at the solution.
    #[wasm_bindgen(getter)]
    pub fn optimality(&self) -> f64 {
        self.inner.optimality
    }

    /// Number of residual evaluations.
    #[wasm_bindgen(getter)]
    pub fn nfev(&self) -> usize {
        self.inner.nfev
    }

    /// Number of Jacobian evaluations.
    #[wasm_bindgen(getter)]
    pub fn njev(&self) -> usize {
        self.inner.njev
    }

    /// SciPy-compatible termination status: `0` max evaluations, `1` gtol,
    /// `2` ftol, `3` xtol, `4` both ftol and xtol.
    #[wasm_bindgen(getter)]
    pub fn status(&self) -> i32 {
        self.inner.status
    }

    /// Whether the solve converged (`status > 0`).
    #[wasm_bindgen(getter)]
    pub fn success(&self) -> bool {
        self.inner.success()
    }

    /// Residual row count `m`.
    #[wasm_bindgen(getter)]
    pub fn m(&self) -> usize {
        self.inner.fun.len()
    }

    /// Parameter count `n`.
    #[wasm_bindgen(getter)]
    pub fn n(&self) -> usize {
        self.inner.x.len()
    }
}

/// Solve a generic data-driven least-squares problem.
///
/// `request` is a `DataProblemInput` object: a `kind` (`"linear"`,
/// `"polynomial"`, `"exponential"`) carrying its data arrays, the `x0` starting
/// point, and the SciPy `least_squares` options. The whole trust-region
/// iteration runs in Rust through
/// `trust_region_least_squares::model::solve_model_with_options` (serial, the
/// default in-crate SVD backend); no rayon thread pool is entered.
///
/// All numbers of a result are finite. A solve that ends because a number is
/// beyond the double range throws an `Error` whose message names it: the cost, the
/// gradient, the sum of the squares of the parameters or of a step (as they are or
/// divided by `x_scale`, which is `xScaleValues` here), or another number inside a
/// step. Residuals or parameters above about `1e154` can cause that although the
/// minimum is in range, and so can a residual of `1e70` with a start very close to
/// zero, or an extreme scale. Scale the residuals and the parameters of such a
/// problem to ordinary sizes. A Jacobian that is not finite throws an `Error` too,
/// and residuals that are not finite at `x0` throw a `RangeError`.
#[wasm_bindgen(js_name = leastSquares)]
pub fn least_squares(
    #[wasm_bindgen(unchecked_param_type = "LeastSquaresRequest")] request: JsValue,
) -> Result<LeastSquaresResult, JsValue> {
    let built = build_problem(request)?;
    built
        .problem
        .kind
        .validate(&built.problem.x0)
        .map_err(trf_err)?;
    let inner = solve_model_with_options(
        &built.problem.kind,
        &built.problem.x0,
        &built.solve_options(),
    )
    .map_err(trf_err)?;
    Ok(LeastSquaresResult { inner })
}

/// A serial leave-one-out sweep: the base solve over all rows plus one re-solve
/// per masked row, with the per-row optimum-cost shift.
#[wasm_bindgen]
pub struct LeastSquaresDropOneReport {
    inner: DropOneReport,
}

#[wasm_bindgen]
impl LeastSquaresDropOneReport {
    /// The solve over the full residual.
    #[wasm_bindgen(getter)]
    pub fn base(&self) -> LeastSquaresResult {
        LeastSquaresResult {
            inner: self.inner.base.clone(),
        }
    }

    /// Number of masked-row re-solves (equals the residual-row count `m`).
    #[wasm_bindgen(getter)]
    pub fn count(&self) -> usize {
        self.inner.drops.len()
    }

    /// The solve with residual row `index` masked out. Throws a `RangeError` for
    /// an out-of-range index.
    #[wasm_bindgen(js_name = dropAt)]
    pub fn drop_at(&self, index: f64) -> Result<LeastSquaresResult, JsValue> {
        let index = crate::error::index_arg(index, "index")?;

        self.inner
            .drops
            .get(index)
            .map(|inner| LeastSquaresResult {
                inner: inner.clone(),
            })
            .ok_or_else(|| range_error(&format!("drop index {index} out of range")))
    }

    /// `costDeltas[i] = dropAt(i).cost - base.cost`: how much the optimum cost
    /// moves when row `i` is removed. `Float64Array` of length `count`.
    #[wasm_bindgen(getter, js_name = costDeltas)]
    pub fn cost_deltas(&self) -> Vec<f64> {
        self.inner.cost_delta.clone()
    }
}

/// Serial leave-one-out (jackknife) over a data-driven least-squares problem.
///
/// The full problem is solved once, then solved again with each residual row
/// masked in turn, one row at a time. Each solve is that of `leastSquares`: all its
/// numbers are finite, and one that ends because a number is beyond the double
/// range throws the `Error` described there.
#[wasm_bindgen(js_name = leastSquaresDropOne)]
pub fn least_squares_drop_one(
    #[wasm_bindgen(unchecked_param_type = "LeastSquaresRequest")] request: JsValue,
) -> Result<LeastSquaresDropOneReport, JsValue> {
    let built = build_problem(request)?;
    built
        .problem
        .kind
        .validate(&built.problem.x0)
        .map_err(trf_err)?;
    let solve_opts = built.solve_options();
    let base = solve_model_with_options(&built.problem.kind, &built.problem.x0, &solve_opts)
        .map_err(trf_err)?;
    let m = base.fun.len();
    let mut drops = Vec::with_capacity(m);
    for drop in 0..m {
        let masked = DropRow {
            inner: &built.problem.kind,
            drop,
        };
        drops.push(
            solve_model_with_options(&masked, &built.problem.x0, &solve_opts).map_err(trf_err)?,
        );
    }
    // Every cost is finite and not negative, so the differences are finite.
    let cost_delta = drops.iter().map(|d| d.cost - base.cost).collect();
    let inner = DropOneReport {
        base,
        drops,
        cost_delta,
    };
    Ok(LeastSquaresDropOneReport { inner })
}
