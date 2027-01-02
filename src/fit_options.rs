//! Solver options shared by orbit fits and position solutions.
use crate::error::{enum_arg, type_error};
use serde::Deserialize;
use trust_region_least_squares::loss::Loss;
use trust_region_least_squares::trf::TrustRegionSubproblem as CoreTrustRegionSubproblem;
use wasm_bindgen::prelude::*;

#[wasm_bindgen(typescript_custom_section)]
const SUBPROBLEM_TYPES: &str = r#"
export type TrustRegionSubproblemLike =
  | TrustRegionSubproblem
  | "scipy"
  | "minpackLmpar";
"#;

/// Method of the trust-region step in `leastSquares`, `leastSquaresDropOne`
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

#[derive(Deserialize)]
#[serde(untagged)]
pub(crate) enum EnumOrLabel {
    Enum(f64),
    Label(String),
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

/// The loss with this label. `softL1` is a second spelling of `soft_l1`.
pub(crate) fn loss_from_label(label: &str) -> Option<Loss> {
    match label {
        "softL1" => Some(Loss::SoftL1),
        other => Loss::from_label(other),
    }
}
