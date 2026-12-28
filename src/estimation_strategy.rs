//! Named estimation strategies, the operation order they solve with and the solver of a
//! position solve.

use serde::Serialize;
use wasm_bindgen::prelude::*;

use sidereon_core::estimation::{
    AmbiguityIdPolicy, DifferencingMode, EstimateError, EstimateInput, EstimateOptions,
    EstimateOutput, FrameRecipe, NormalRecipe, PartialResolution, RangeRecipe, ReferenceTarget,
    ResidualNormRecipe, ResolvedStrategy, SagnacRecipe, ScreenKind, SolverRecipe, StrategyId,
    Technique,
};

use crate::error::{
    engine_error, index_arg, range_error, stated as option, to_plain_js, type_error,
};

#[wasm_bindgen(typescript_custom_section)]
const TS_ESTIMATION_STRATEGY: &str = r#"
export type EstimationTechnique = "spp" | "rtk" | "ppp";

/**
 * A named way to solve. "reference" is what the solves do without a strategy.
 * "canonical" keeps the measurement models of the RTK and PPP solves and solves their normal
 * equations with square-root factorizations; a position solve takes the light time iterated
 * until it converges, the geodetic frame in closed form and the solver
 * "ownedDeterministicTrf". "ownedDeterministic" is for position solves only: the measurement
 * model of the reference with that solver.
 */
export type EstimationStrategy = "reference" | "canonical";
export type SppEstimationStrategy = EstimationStrategy | "ownedDeterministic";

/**
 * The linear solve and factorization of an estimation.
 *
 * As the solver of solveSpp it selects the trust region that solves each new selection:
 * "nalgebraTrfLegacy" with an LU factorization, "ownedDeterministicTrf" with scalar
 * operations in a fixed order, and "scipyHostLapackReference" with the step of SciPy. The
 * others take SciPy's trust region with the step of MINPACK.
 */
export type SolverRecipe =
    | "nalgebraTrfLegacy"
    | "flatGaussianFirstTie"
    | "denseGaussianLastTie"
    | "scipyHostLapackReference"
    | "ownedDeterministicCholesky"
    | "ownedDeterministicTrf";

export interface SppSolveOptions {
    strategy?: SppEstimationStrategy | null;
    /** Not beside `strategy`, which has a solver of its own. */
    solver?: SolverRecipe | null;
}

/** The operation order of a strategy, one choice for each stage. */
export interface EstimationRecipe {
    /** How the transmission time is placed and the range formed. */
    range:
        | "rtklibSatpossPseudorange"
        | "sppMeasuredPseudorangeFixedIter"
        | "observableRoundedMicrosecondFixedIter"
        | "rtkProvidedTxFirstOrderSagnac"
        | "canonicalLightTimeClosedFormSagnac";
    /** How the rotation of the earth during the flight of the signal is corrected. */
    sagnac: "closedFormZRotation" | "rtklibFirstOrderScalar" | "off";
    /** The local frame. */
    frame: "sppSkyfieldAuThreeIter" | "dopEnuRotation" | "canonicalWgs84";
    /** How the normal equations are formed and reduced. */
    normal:
        | "sppWeightedResidualFiniteDifference"
        | "rtkDoubleDifferenceBlockFirstTie"
        | "pppDenseLastTie"
        | "canonicalSquareRoot";
    /**
     * The solver of the RTK, PPP and trust-region solves. The reference position solve
     * takes the least-squares steps of RTKLIB and does not read it.
     */
    solver: SolverRecipe;
}

/** A test of the residuals that belongs to a technique. */
export interface EstimationScreen {
    kind: "raimChiSquare" | "rtkFixedResidualValidation" | "pppFloatLeaveOneOut";
    /** How the test normalizes single residuals, null for a test of their sum. */
    residualNorm: "rtkInverseSigmaResidual" | "pppInverseSigmaMagnitude" | null;
}

export interface EstimationStrategyDescription {
    technique: EstimationTechnique;
    strategy: SppEstimationStrategy;
    /** What a reference strategy follows, null for "canonical". */
    target: "skyfield" | "rtklib" | "pppOracle" | "ownedDeterministic" | null;
    recipe: EstimationRecipe;
    screens: EstimationScreen[];
}

/** How the integers of a solve are formed and accepted. */
export interface AmbiguityIdPolicy {
    /** Whether the ambiguities are double differences or one per satellite. */
    differencing: "doubleDifferencePerSystemReference" | "undifferenced";
    /** Whether the search leaves out systems whose ambiguities stay float. */
    floatOnlyGating: boolean;
    /** The least number of ambiguities of a subset, null where only the whole set counts. */
    partialMinAmbiguities: number | null;
    ratioThreshold: number;
}
"#;

fn technique_label(technique: Technique) -> &'static str {
    match technique {
        Technique::Spp => "spp",
        Technique::Rtk => "rtk",
        Technique::Ppp => "ppp",
    }
}

fn strategy_id(technique: Technique, strategy: &str) -> Result<StrategyId, JsValue> {
    match (strategy, technique) {
        ("canonical", technique) => Ok(StrategyId::Canonical { technique }),
        ("reference", Technique::Spp) => Ok(StrategyId::spp_reference()),
        ("reference", Technique::Rtk) => Ok(StrategyId::rtk_reference()),
        ("reference", Technique::Ppp) => Ok(StrategyId::ppp_reference()),
        ("ownedDeterministic", Technique::Spp) => Ok(StrategyId::spp_owned_deterministic()),
        (other, Technique::Spp) => Err(type_error(&format!(
            "strategy must be \"reference\", \"canonical\" or \"ownedDeterministic\", got {other:?}"
        ))),
        (other, _) => Err(type_error(&format!(
            "strategy must be \"reference\" or \"canonical\", got {other:?}"
        ))),
    }
}

/// The strategy that a caller states for a solve of `technique`.
pub(crate) fn stated(
    technique: Technique,
    strategy: Option<String>,
) -> Result<Option<StrategyId>, JsValue> {
    strategy
        .map(|strategy| strategy_id(technique, &strategy))
        .transpose()
}

const SOLVERS: [(&str, SolverRecipe); 6] = [
    ("nalgebraTrfLegacy", SolverRecipe::NalgebraTrfLegacy),
    ("flatGaussianFirstTie", SolverRecipe::FlatGaussianFirstTie),
    ("denseGaussianLastTie", SolverRecipe::DenseGaussianLastTie),
    (
        "scipyHostLapackReference",
        SolverRecipe::ScipyHostLapackReference,
    ),
    (
        "ownedDeterministicCholesky",
        SolverRecipe::OwnedDeterministicCholesky,
    ),
    ("ownedDeterministicTrf", SolverRecipe::OwnedDeterministicTrf),
];

/// The solver that a caller states for a position solve.
pub(crate) fn stated_solver(solver: Option<String>) -> Result<Option<SolverRecipe>, JsValue> {
    let Some(stated) = solver else {
        return Ok(None);
    };
    SOLVERS
        .iter()
        .find(|(label, _)| *label == stated)
        .map(|(_, solver)| Some(*solver))
        .ok_or_else(|| {
            type_error(&format!(
                "unknown solver {stated:?}; expected one of {}",
                SOLVERS.map(|(label, _)| label).join(", ")
            ))
        })
}

/// Solve `input` with a strategy.
pub(crate) fn estimate(
    input: EstimateInput<'_>,
    strategy: StrategyId,
) -> Result<EstimateOutput, EstimateError> {
    sidereon_core::estimation::estimate(input, EstimateOptions::new(strategy))
}

#[derive(Serialize)]
struct Recipe {
    range: &'static str,
    sagnac: &'static str,
    frame: &'static str,
    normal: &'static str,
    solver: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Screen {
    kind: &'static str,
    residual_norm: Option<&'static str>,
}

#[derive(Serialize)]
struct Description<'a> {
    technique: &'static str,
    strategy: &'a str,
    target: Option<&'static str>,
    recipe: Recipe,
    screens: Vec<Screen>,
}

/// The operation order and the residual tests of a strategy, `"reference"` where it is left
/// out. `technique` is `"spp"` for position solves, `"rtk"` for baselines and `"ppp"` for
/// precise point positions. `solveSpp` takes a strategy in its options, `solveRtkFloat`,
/// `solveRtkFixed`, `solvePppFloat` and `solvePppFixed` as their last argument.
#[wasm_bindgen(
    js_name = describeEstimationStrategy,
    unchecked_return_type = "EstimationStrategyDescription"
)]
pub fn describe_estimation_strategy(
    #[wasm_bindgen(unchecked_param_type = "EstimationTechnique")] technique: &str,
    #[wasm_bindgen(unchecked_optional_param_type = "SppEstimationStrategy | null")]
    strategy: Option<String>,
) -> Result<JsValue, JsValue> {
    let technique = match technique {
        "spp" => Technique::Spp,
        "rtk" => Technique::Rtk,
        "ppp" => Technique::Ppp,
        other => {
            return Err(type_error(&format!(
                "technique must be \"spp\", \"rtk\" or \"ppp\", got {other:?}"
            )))
        }
    };
    let strategy = strategy.as_deref().unwrap_or("reference");
    let resolved = ResolvedStrategy::resolve(strategy_id(technique, strategy)?)
        .map_err(|error| engine_error(format!("{error:?}")))?;
    let recipe = resolved.recipe;
    to_plain_js(
        &Description {
            technique: technique_label(technique),
            strategy,
            target: match resolved.id {
                StrategyId::Canonical { .. } => None,
                StrategyId::Reference { target, .. } => Some(match target {
                    ReferenceTarget::Skyfield => "skyfield",
                    ReferenceTarget::Rtklib => "rtklib",
                    ReferenceTarget::Scipy => "scipy",
                    ReferenceTarget::PppOracle => "pppOracle",
                    ReferenceTarget::OwnedDeterministic => "ownedDeterministic",
                }),
            },
            recipe: Recipe {
                range: match recipe.range {
                    RangeRecipe::RtklibSatpossPseudorange => "rtklibSatpossPseudorange",
                    RangeRecipe::SppMeasuredPseudorangeFixedIter => {
                        "sppMeasuredPseudorangeFixedIter"
                    }
                    RangeRecipe::ObservableRoundedMicrosecondFixedIter => {
                        "observableRoundedMicrosecondFixedIter"
                    }
                    RangeRecipe::RtkProvidedTxFirstOrderSagnac => "rtkProvidedTxFirstOrderSagnac",
                    RangeRecipe::CanonicalLightTimeClosedFormSagnac => {
                        "canonicalLightTimeClosedFormSagnac"
                    }
                },
                sagnac: match recipe.sagnac {
                    SagnacRecipe::ClosedFormZRotation => "closedFormZRotation",
                    SagnacRecipe::RtklibFirstOrderScalar => "rtklibFirstOrderScalar",
                    SagnacRecipe::Off => "off",
                },
                frame: match recipe.frame {
                    FrameRecipe::SppSkyfieldAuThreeIter => "sppSkyfieldAuThreeIter",
                    FrameRecipe::DopEnuRotation => "dopEnuRotation",
                    FrameRecipe::CanonicalWgs84 => "canonicalWgs84",
                },
                normal: match recipe.normal {
                    NormalRecipe::SppWeightedResidualFiniteDifference => {
                        "sppWeightedResidualFiniteDifference"
                    }
                    NormalRecipe::RtkDoubleDifferenceBlockFirstTie => {
                        "rtkDoubleDifferenceBlockFirstTie"
                    }
                    NormalRecipe::PppDenseLastTie => "pppDenseLastTie",
                    NormalRecipe::CanonicalSquareRoot => "canonicalSquareRoot",
                },
                solver: SOLVERS
                    .iter()
                    .find(|(_, solver)| *solver == recipe.solver)
                    .map_or("", |(label, _)| label),
            },
            screens: resolved
                .screens
                .iter()
                .map(|screen| Screen {
                    kind: match screen {
                        ScreenKind::RaimChiSquare => "raimChiSquare",
                        ScreenKind::RtkFixedResidualValidation => "rtkFixedResidualValidation",
                        ScreenKind::PppFloatLeaveOneOut => "pppFloatLeaveOneOut",
                    },
                    residual_norm: screen.residual_norm().map(|norm| match norm {
                        ResidualNormRecipe::RtkInverseSigmaResidual => "rtkInverseSigmaResidual",
                        ResidualNormRecipe::PppInverseSigmaMagnitude => "pppInverseSigmaMagnitude",
                    }),
                })
                .collect(),
        },
        "the estimation strategy",
    )
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Policy {
    differencing: &'static str,
    float_only_gating: bool,
    partial_min_ambiguities: Option<usize>,
    ratio_threshold: f64,
}

/// How the solves form and accept integers: `"rtkStatic"` for a fixed static baseline, with
/// subsets of at least `partialMinAmbiguities` where the whole set fails the ratio test,
/// `"rtkSequential"` for the sequential baseline filter and `"ppp"` for a fixed precise
/// point position, which take the whole set or none.
#[wasm_bindgen(js_name = ambiguityIdPolicy, unchecked_return_type = "AmbiguityIdPolicy")]
pub fn ambiguity_id_policy(
    #[wasm_bindgen(unchecked_param_type = "\"rtkStatic\" | \"rtkSequential\" | \"ppp\"")]
    solve: &str,
    ratio_threshold: f64,
    partial_min_ambiguities: Option<f64>,
) -> Result<JsValue, JsValue> {
    if !(ratio_threshold == 0.0 || ratio_threshold.is_finite() && ratio_threshold >= 1.0) {
        return Err(range_error("ratioThreshold must be 0 or at least 1"));
    }
    let partial = partial_min_ambiguities
        .map(|count| index_arg(count, "partialMinAmbiguities"))
        .transpose()?;
    let policy = match solve {
        "rtkStatic" => AmbiguityIdPolicy::rtk_static(
            ratio_threshold,
            partial
                .ok_or_else(|| type_error("partialMinAmbiguities is required for \"rtkStatic\""))?,
        ),
        "rtkSequential" | "ppp" => {
            crate::error::reject_unused(
                &format!("{solve:?}"),
                &[option("partialMinAmbiguities", partial, &[])],
            )?;
            if solve == "ppp" {
                AmbiguityIdPolicy::ppp(ratio_threshold)
            } else {
                AmbiguityIdPolicy::rtk_sequential(ratio_threshold)
            }
        }
        other => {
            return Err(type_error(&format!(
                "solve must be \"rtkStatic\", \"rtkSequential\" or \"ppp\", got {other:?}"
            )))
        }
    };
    to_plain_js(
        &Policy {
            differencing: match policy.differencing {
                DifferencingMode::DoubleDifferencePerSystemReference => {
                    "doubleDifferencePerSystemReference"
                }
                DifferencingMode::Undifferenced => "undifferenced",
            },
            float_only_gating: policy.float_only_gating,
            partial_min_ambiguities: match policy.partial {
                PartialResolution::Disabled => None,
                PartialResolution::Exhaustive { min_ambiguities } => Some(min_ambiguities),
            },
            ratio_threshold: policy.ratio_threshold,
        },
        "the ambiguity policy",
    )
}
