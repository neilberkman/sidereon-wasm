//! Shared geometry observability diagnostics.
//!
//! The core solver returns these diagnostics on solution structs so callers can
//! tell whether the final design had residual degrees of freedom, whether RAIM
//! can check residuals, and whether covariance bounds were validated. This module
//! only maps that public core value across the WASM boundary.

use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

use sidereon_core::geometry_quality::{
    classify as core_classify, GeometryQuality as CoreGeometryQuality,
    GeometryQualityThresholds as CoreGeometryQualityThresholds,
    ObservabilityTier as CoreObservabilityTier,
};

use crate::error::{i32_arg, index_arg, type_error};

/// Observability and validation tier for an estimation design.
///
/// `ZeroRedundancy` means the design is full rank but has no residual degrees of
/// freedom, so snapshot-solve covariance bounds are unvalidated unless a
/// propagated prior is present. `Weak` means the design exceeded the configured
/// condition-number or GDOP cutoff; the returned bounds are reported as computed
/// and are not clamped.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ObservabilityTier {
    /// At least one estimated parameter is not observable.
    RankDeficient,
    /// Full rank with no residual degrees of freedom.
    ZeroRedundancy,
    /// Full rank with residual degrees of freedom, but above a cutoff.
    Weak,
    /// Full rank and within the configured cutoffs.
    Nominal,
}

impl From<CoreObservabilityTier> for ObservabilityTier {
    fn from(value: CoreObservabilityTier) -> Self {
        match value {
            CoreObservabilityTier::RankDeficient => Self::RankDeficient,
            CoreObservabilityTier::ZeroRedundancy => Self::ZeroRedundancy,
            CoreObservabilityTier::Weak => Self::Weak,
            CoreObservabilityTier::Nominal => Self::Nominal,
        }
    }
}

fn tier_label_core(value: CoreObservabilityTier) -> &'static str {
    match value {
        CoreObservabilityTier::RankDeficient => "RankDeficient",
        CoreObservabilityTier::ZeroRedundancy => "ZeroRedundancy",
        CoreObservabilityTier::Weak => "Weak",
        CoreObservabilityTier::Nominal => "Nominal",
    }
}

fn tier_label(value: ObservabilityTier) -> &'static str {
    match value {
        ObservabilityTier::RankDeficient => "RankDeficient",
        ObservabilityTier::ZeroRedundancy => "ZeroRedundancy",
        ObservabilityTier::Weak => "Weak",
        ObservabilityTier::Nominal => "Nominal",
    }
}

/// Stable string label for an [`ObservabilityTier`] enum value.
#[wasm_bindgen(js_name = observabilityTierLabel)]
pub fn observability_tier_label(tier: ObservabilityTier) -> String {
    tier_label(tier).to_string()
}

/// Geometry observability and covariance-validation diagnostics.
#[wasm_bindgen]
#[derive(Clone, Copy)]
pub struct GeometryQuality {
    inner: CoreGeometryQuality,
}

impl From<CoreGeometryQuality> for GeometryQuality {
    fn from(inner: CoreGeometryQuality) -> Self {
        Self { inner }
    }
}

#[wasm_bindgen]
impl GeometryQuality {
    /// Observability and validation tier.
    #[wasm_bindgen(getter)]
    pub fn tier(&self) -> ObservabilityTier {
        self.inner.tier.into()
    }

    /// Observation redundancy, `nObs - nParams`.
    #[wasm_bindgen(getter)]
    pub fn redundancy(&self) -> i32 {
        self.inner.redundancy
    }

    /// Rank of the design matrix used by the solve.
    #[wasm_bindgen(getter)]
    pub fn rank(&self) -> usize {
        self.inner.rank
    }

    /// Singular-value condition number of the design matrix.
    #[wasm_bindgen(getter, js_name = conditionNumber)]
    pub fn condition_number(&self) -> f64 {
        self.inner.condition_number
    }

    /// Geometric dilution of precision for the solved state.
    #[wasm_bindgen(getter)]
    pub fn gdop(&self) -> f64 {
        self.inner.gdop
    }

    /// Whether residual-based RAIM can test the solve.
    #[wasm_bindgen(getter, js_name = raimCheckable)]
    pub fn raim_checkable(&self) -> bool {
        self.inner.raim_checkable
    }

    /// Whether residuals or a propagated prior validated the covariance bound.
    #[wasm_bindgen(getter, js_name = covarianceValidated)]
    pub fn covariance_validated(&self) -> bool {
        self.inner.covariance_validated
    }

    /// Value equality comparison.
    pub fn equals(&self, other: &GeometryQuality) -> bool {
        self.inner == other.inner
    }
}

/// Configurable condition-number and GDOP cutoffs for [`classifyGeometryQuality`].
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq)]
pub struct GeometryQualityThresholds {
    pub(crate) inner: CoreGeometryQualityThresholds,
}

#[wasm_bindgen]
impl GeometryQualityThresholds {
    /// Construct thresholds, defaulting omitted fields to core defaults
    /// (`condCutoff = 1e8`, `gdopCutoff = 10.0`).
    #[wasm_bindgen(constructor)]
    pub fn new(cond_cutoff: Option<f64>, gdop_cutoff: Option<f64>) -> Self {
        let defaults = CoreGeometryQualityThresholds::default();
        Self {
            inner: CoreGeometryQualityThresholds {
                cond_cutoff: cond_cutoff.unwrap_or(defaults.cond_cutoff),
                gdop_cutoff: gdop_cutoff.unwrap_or(defaults.gdop_cutoff),
            },
        }
    }

    /// Core default thresholds (`condCutoff = 1e8`, `gdopCutoff = 10.0`).
    #[wasm_bindgen(js_name = defaultThresholds)]
    pub fn default_thresholds() -> Self {
        Self {
            inner: CoreGeometryQualityThresholds::default(),
        }
    }

    /// Maximum accepted singular-value condition number for a full-rank solve
    /// with positive redundancy.
    #[wasm_bindgen(getter, js_name = condCutoff)]
    pub fn cond_cutoff(&self) -> f64 {
        self.inner.cond_cutoff
    }

    /// Maximum accepted GDOP for a full-rank solve with positive redundancy.
    #[wasm_bindgen(getter, js_name = gdopCutoff)]
    pub fn gdop_cutoff(&self) -> f64 {
        self.inner.gdop_cutoff
    }

    /// Value equality comparison.
    pub fn equals(&self, other: &GeometryQualityThresholds) -> bool {
        self.inner == other.inner
    }

    #[wasm_bindgen(js_name = __cloneHandle, skip_typescript)]
    pub fn clone_handle(&self) -> Self {
        *self
    }
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct ThresholdsObjectInput {
    cond_cutoff: Option<f64>,
    gdop_cutoff: Option<f64>,
}

/// Classify geometry observability and covariance validation from scalar
/// diagnostics, delegating directly to `sidereon::classify`.
#[allow(clippy::too_many_arguments)]
#[wasm_bindgen(js_name = classifyGeometryQuality)]
pub fn classify_geometry_quality(
    rank: f64,
    n_params: f64,
    redundancy: f64,
    condition_number: f64,
    gdop: f64,
    has_valid_prior: bool,
    #[wasm_bindgen(unchecked_optional_param_type = "GeometryQualityThresholdsInput | null")]
    thresholds_input: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "GeometryQualityThresholds | null")]
    thresholds_handle: Option<GeometryQualityThresholds>,
) -> Result<GeometryQuality, JsValue> {
    let rank = index_arg(rank, "rank")?;
    let n_params = index_arg(n_params, "nParams")?;
    let redundancy = i32_arg(redundancy, "redundancy")?;
    let thresholds = if let Some(handle) = thresholds_handle {
        handle.inner
    } else if thresholds_input.is_undefined() || thresholds_input.is_null() {
        CoreGeometryQualityThresholds::default()
    } else {
        let parsed: ThresholdsObjectInput = crate::decode::from_value(thresholds_input)
            .map_err(|e| type_error(&format!("invalid GeometryQualityThresholds: {e}")))?;
        let defaults = CoreGeometryQualityThresholds::default();
        CoreGeometryQualityThresholds {
            cond_cutoff: parsed.cond_cutoff.unwrap_or(defaults.cond_cutoff),
            gdop_cutoff: parsed.gdop_cutoff.unwrap_or(defaults.gdop_cutoff),
        }
    };
    Ok(GeometryQuality::from(core_classify(
        rank,
        n_params,
        redundancy,
        condition_number,
        gdop,
        has_valid_prior,
        thresholds,
    )))
}

#[wasm_bindgen(typescript_custom_section)]
const TS_GEOMETRY_QUALITY: &str = r#"
export interface GeometryQualityThresholdsObject {
    condCutoff?: number | null;
    gdopCutoff?: number | null;
}

export type GeometryQualityThresholdsInput =
    | GeometryQualityThresholds
    | GeometryQualityThresholdsObject;
"#;

/// Plain-object form used by serde-returning APIs in this binding.
#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct GeometryQualityJs {
    tier: &'static str,
    redundancy: i32,
    rank: usize,
    condition_number: f64,
    gdop: f64,
    raim_checkable: bool,
    covariance_validated: bool,
}

impl From<CoreGeometryQuality> for GeometryQualityJs {
    fn from(value: CoreGeometryQuality) -> Self {
        Self {
            tier: tier_label_core(value.tier),
            redundancy: value.redundancy,
            rank: value.rank,
            condition_number: value.condition_number,
            gdop: value.gdop,
            raim_checkable: value.raim_checkable,
            covariance_validated: value.covariance_validated,
        }
    }
}
