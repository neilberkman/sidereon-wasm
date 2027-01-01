//! Multi-product SP3 merge. Marshals a JS array of parsed SP3 products plus an
//! options object into the core consensus merge (`sidereon_core::ephemeris::merge`)
//! and returns the merged product together with its audit report. The merge math
//! is the engine's, unchanged.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use wasm_bindgen::{prelude::*, JsCast};

use sidereon_core::data::{
    AnalysisCenter, ArchiveCompression, DistributionSource, ProductCampaign, ProductDate,
    ProductFormat, ProductIdentity, ProductPublisher, ProductType, SolutionClass,
};
use sidereon_core::ephemeris::{
    merge, AgreementMetric, CellProvenance, ClockOmission, ClockOmissionReason, ContinuityOptions,
    ContributorCoverage, DroppedEpochReason, DroppedInputEpoch, EpochAgreement, EpochWindow,
    MergeCombine, MergeContinuityReport, MergeFlag, MergeOptions, MergePrecedenceScope,
    MergeProvenance, MergeReport, OutlierRejectOptions, PrecedenceTransition, ProvenanceMode,
    Sp3ArtifactIdentity, Sp3FrameLabelSet, Sp3FrameReconciliation,
    Sp3MergeInputIdentity as CoreSp3MergeInputIdentity, Sp3MergeInputIdentityError, SpeedBound,
    TransitionReason,
};
use sidereon_core::GnssSystem;

use crate::error::{
    engine_error, range_error, reject_unknown_keys, reject_unused, stated, type_error,
};
use crate::marshal::instant_to_j2000_seconds;
use crate::sp3::{
    continuity_options_error_js, continuity_options_from_bound, merge_continuity_report_to_js,
    merge_continuity_verdict_to_js, merge_tolerance_error_js, parse_orbit_class, parse_sat,
    residual_tolerance_from_js, sp3_core_error_js, sp3_epoch_interval_error_js, CellSelectionJs,
    Sp3,
};

/// Merge controls. All fields optional; defaults match the core `MergeOptions`
/// (2-of-3 majority agreement, mean combine).
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct MergeOptionsInput {
    position_tolerance_m: Option<f64>,
    clock_tolerance_s: Option<f64>,
    min_agree: Option<usize>,
    clock_min_common: Option<usize>,
    combine: Option<String>,
    precedence_scope: Option<String>,
    outlier_reject: Option<OutlierRejectInput>,
    target_epoch_interval_s: Option<f64>,
    systems: Option<Vec<String>>,
    asserted_frame_label_sets: Option<Vec<Vec<String>>>,
    helmert: Option<bool>,
    #[serde(default, rename = "verifyContinuity")]
    _verify_continuity: crate::decode::ReadElsewhere,
    #[serde(skip)]
    verify_continuity: Option<ContinuityOptions>,
    provenance: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OutlierRejectInput {
    position_tolerance_m: Option<f64>,
    clock_tolerance_s: Option<f64>,
}

const VERIFY_CONTINUITY_KEYS: &[&str] = &[
    "orbitClass",
    "explicitMaxSpeedMS",
    "residualToleranceM",
    "orbitResidualTolerance",
    "gapThresholdFactor",
];

fn parse_verify_continuity_js(value: JsValue) -> Result<Option<ContinuityOptions>, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(None);
    }
    reject_unknown_keys(&value, "verifyContinuity", VERIFY_CONTINUITY_KEYS)?;

    let orbit_val = js_sys::Reflect::get(&value, &JsValue::from_str("orbitClass"))?;
    let speed_val = js_sys::Reflect::get(&value, &JsValue::from_str("explicitMaxSpeedMS"))?;

    let explicit_speed = if speed_val.is_undefined() || speed_val.is_null() {
        None
    } else {
        Some(speed_val.as_f64().ok_or_else(|| {
            type_error("verifyContinuity.explicitMaxSpeedMS must be a number or null")
        })?)
    };

    let speed_bound = if orbit_val.is_undefined() {
        explicit_speed.map(|speed| Some(SpeedBound::ExplicitMaxSpeed(speed)))
    } else if orbit_val.is_null() {
        Some(explicit_speed.map(SpeedBound::ExplicitMaxSpeed))
    } else if let Some(label) = orbit_val.as_string() {
        if explicit_speed.is_some() {
            return Err(type_error(
                "verifyContinuity: specify either orbitClass or explicitMaxSpeedMS, not both",
            ));
        }
        Some(Some(SpeedBound::OrbitClass(parse_orbit_class(&label)?)))
    } else {
        return Err(type_error(
            "verifyContinuity.orbitClass must be a string or null",
        ));
    };

    let tol_val = js_sys::Reflect::get(&value, &JsValue::from_str("residualToleranceM"))?;
    let follows_val = js_sys::Reflect::get(&value, &JsValue::from_str("orbitResidualTolerance"))?;
    let residual_tolerance = residual_tolerance_from_js(
        "residualToleranceM",
        "verifyContinuity.",
        &tol_val,
        follows_val,
    )?;

    let gap_val = js_sys::Reflect::get(&value, &JsValue::from_str("gapThresholdFactor"))?;
    let gap_threshold_factor = if gap_val.is_undefined() || gap_val.is_null() {
        None
    } else {
        Some(gap_val.as_f64().ok_or_else(|| {
            type_error("verifyContinuity.gapThresholdFactor must be a number or null")
        })?)
    };

    Ok(Some(continuity_options_from_bound(
        speed_bound,
        residual_tolerance,
        gap_threshold_factor,
    )?))
}

/// Complete exact product identity accepted from a plain JavaScript object.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ProductIdentityInput {
    family: String,
    analysis_center: String,
    publisher: String,
    solution_class: String,
    campaign: String,
    filename_version: u8,
    year: i32,
    month: u8,
    day: u8,
    issue: Option<String>,
    span: String,
    sample: String,
    official_filename: String,
    format: String,
    format_version: Option<String>,
    prediction_horizon_days: Option<u8>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Sp3ArtifactIdentityInput {
    requested_identity: ProductIdentityInput,
    resolved_identity: ProductIdentityInput,
    distribution_source: String,
    official_filename: String,
    product_sha256: String,
    product_byte_length: u64,
    archive_sha256: String,
    archive_byte_length: u64,
    compression: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ProductIdentityOutput<'a> {
    family: &'static str,
    analysis_center: &'a str,
    publisher: &'static str,
    solution_class: &'static str,
    campaign: &'static str,
    filename_version: u8,
    year: i32,
    month: u8,
    day: u8,
    issue: Option<&'a str>,
    span: &'a str,
    sample: &'a str,
    official_filename: &'a str,
    format: &'static str,
    format_version: Option<&'a str>,
    prediction_horizon_days: Option<u8>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Sp3ArtifactIdentityOutput<'a> {
    requested_identity: ProductIdentityOutput<'a>,
    resolved_identity: ProductIdentityOutput<'a>,
    distribution_source: &'static str,
    official_filename: &'a str,
    product_sha256: &'a str,
    product_byte_length: f64,
    archive_sha256: &'a str,
    archive_byte_length: f64,
    compression: &'static str,
}

fn product_identity_output(identity: &ProductIdentity) -> ProductIdentityOutput<'_> {
    ProductIdentityOutput {
        family: match identity.family {
            ProductType::Sp3 => "sp3",
            ProductType::Ionex => "ionex",
            ProductType::Clk => "clk",
            ProductType::Nav => "nav",
        },
        analysis_center: identity.analysis_center.code(),
        publisher: match identity.publisher {
            ProductPublisher::Igs => "IGS",
            ProductPublisher::Code => "COD",
            ProductPublisher::Esa => "ESA",
            ProductPublisher::Gfz => "GFZ",
            ProductPublisher::Whu => "WUM",
        },
        solution_class: match identity.solution {
            SolutionClass::Final => "final",
            SolutionClass::Rapid => "rapid",
            SolutionClass::UltraRapid => "ultra_rapid",
            SolutionClass::Predicted => "predicted",
            SolutionClass::Broadcast => "broadcast",
            SolutionClass::NearRealTime => "near_real_time",
        },
        campaign: match identity.campaign {
            ProductCampaign::Operational => "OPS",
            ProductCampaign::MultiGnss => "MGN",
            ProductCampaign::MultiGnssExperiment => "MGX",
            ProductCampaign::Broadcast => "BRD",
        },
        filename_version: identity.version,
        year: identity.date.year,
        month: identity.date.month,
        day: identity.date.day,
        issue: identity.issue.as_deref(),
        span: &identity.span,
        sample: &identity.sample,
        official_filename: &identity.official_filename,
        format: match identity.format {
            ProductFormat::Sp3 => "SP3",
            ProductFormat::Ionex => "IONEX",
            ProductFormat::RinexClock => "RINEX_CLK",
            ProductFormat::RinexNavigation => "RINEX_NAV",
        },
        format_version: identity.format_version.as_deref(),
        prediction_horizon_days: identity.prediction_horizon_days,
    }
}

fn artifact_identity_output(artifact: &Sp3ArtifactIdentity) -> Sp3ArtifactIdentityOutput<'_> {
    Sp3ArtifactIdentityOutput {
        requested_identity: product_identity_output(&artifact.requested_identity),
        resolved_identity: product_identity_output(&artifact.resolved_identity),
        distribution_source: match artifact.distribution_source {
            DistributionSource::Direct => "direct",
            DistributionSource::NasaCddis => "nasa_cddis",
            DistributionSource::LocalFile => "local_file",
            DistributionSource::InMemory => "in_memory",
        },
        official_filename: &artifact.official_filename,
        product_sha256: &artifact.product_sha256,
        product_byte_length: artifact.product_byte_length as f64,
        archive_sha256: &artifact.archive_sha256,
        archive_byte_length: artifact.archive_byte_length as f64,
        compression: match artifact.compression {
            ArchiveCompression::None => "none",
            ArchiveCompression::Gzip => "gzip",
            ArchiveCompression::UnixCompress => "unix_compress",
        },
    }
}

impl ProductIdentityInput {
    fn to_core(&self) -> Result<ProductIdentity, JsValue> {
        let family = ProductType::from_code(&self.family)
            .ok_or_else(|| type_error("identity.family must be sp3, ionex, clk, or nav"))?;
        let analysis_center = AnalysisCenter::from_code(&self.analysis_center)
            .ok_or_else(|| type_error("identity.analysisCenter is unknown"))?;
        let publisher = match self.publisher.as_str() {
            "IGS" => ProductPublisher::Igs,
            "COD" => ProductPublisher::Code,
            "ESA" => ProductPublisher::Esa,
            "GFZ" => ProductPublisher::Gfz,
            "WUM" => ProductPublisher::Whu,
            _ => {
                return Err(type_error(
                    "identity.publisher must be IGS, COD, ESA, GFZ, or WUM",
                ));
            }
        };
        let solution = match self.solution_class.as_str() {
            "final" => SolutionClass::Final,
            "rapid" => SolutionClass::Rapid,
            "ultra_rapid" => SolutionClass::UltraRapid,
            "predicted" => SolutionClass::Predicted,
            "broadcast" => SolutionClass::Broadcast,
            "near_real_time" => SolutionClass::NearRealTime,
            _ => return Err(type_error("identity.solutionClass is unknown")),
        };
        let campaign = match self.campaign.as_str() {
            "OPS" => ProductCampaign::Operational,
            "MGN" => ProductCampaign::MultiGnss,
            "MGX" => ProductCampaign::MultiGnssExperiment,
            "BRD" => ProductCampaign::Broadcast,
            _ => {
                return Err(type_error(
                    "identity.campaign must be OPS, MGN, MGX, or BRD",
                ));
            }
        };
        let format = match self.format.as_str() {
            "SP3" => ProductFormat::Sp3,
            "IONEX" => ProductFormat::Ionex,
            "RINEX_CLK" => ProductFormat::RinexClock,
            "RINEX_NAV" => ProductFormat::RinexNavigation,
            _ => return Err(type_error("identity.format is unknown")),
        };
        let identity = ProductIdentity {
            family,
            analysis_center,
            publisher,
            solution,
            campaign,
            version: self.filename_version,
            date: ProductDate::new(self.year, self.month, self.day).map_err(engine_error)?,
            issue: self.issue.clone(),
            span: self.span.clone(),
            sample: self.sample.clone(),
            official_filename: self.official_filename.clone(),
            format,
            format_version: self.format_version.clone(),
            prediction_horizon_days: self.prediction_horizon_days,
        };
        identity.validate().map_err(engine_error)?;
        Ok(identity)
    }
}

impl Sp3ArtifactIdentityInput {
    fn to_core(&self) -> Result<Sp3ArtifactIdentity, JsValue> {
        let distribution_source = match self.distribution_source.as_str() {
            "direct" => DistributionSource::Direct,
            "nasa_cddis" => DistributionSource::NasaCddis,
            "local_file" => DistributionSource::LocalFile,
            "in_memory" => DistributionSource::InMemory,
            _ => return Err(type_error("distributionSource is unknown")),
        };
        let compression = match self.compression.as_str() {
            "none" => ArchiveCompression::None,
            "gzip" => ArchiveCompression::Gzip,
            "unix_compress" => ArchiveCompression::UnixCompress,
            _ => {
                return Err(type_error(
                    "compression must be none, gzip, or unix_compress",
                ));
            }
        };
        Ok(Sp3ArtifactIdentity {
            requested_identity: self.requested_identity.to_core()?,
            resolved_identity: self.resolved_identity.to_core()?,
            distribution_source,
            official_filename: self.official_filename.clone(),
            product_sha256: self.product_sha256.clone(),
            product_byte_length: self.product_byte_length,
            archive_sha256: self.archive_sha256.clone(),
            archive_byte_length: self.archive_byte_length,
            compression,
        })
    }
}

const ARTIFACT_FIELDS: &[&str] = &[
    "requestedIdentity",
    "resolvedIdentity",
    "distributionSource",
    "officialFilename",
    "productSha256",
    "productByteLength",
    "archiveSha256",
    "archiveByteLength",
    "compression",
];

const IDENTITY_FIELDS: &[&str] = &[
    "family",
    "analysisCenter",
    "publisher",
    "solutionClass",
    "campaign",
    "filenameVersion",
    "year",
    "month",
    "day",
    "issue",
    "span",
    "sample",
    "officialFilename",
    "format",
    "formatVersion",
    "predictionHorizonDays",
];

const MERGE_OPTION_FIELDS: &[&str] = &[
    "positionToleranceM",
    "clockToleranceS",
    "minAgree",
    "clockMinCommon",
    "combine",
    "precedenceScope",
    "outlierReject",
    "targetEpochIntervalS",
    "systems",
    "assertedFrameLabelSets",
    "helmert",
    "verifyContinuity",
    "provenance",
];

const JS_MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;

fn reject_unknown_object_fields(
    value: &JsValue,
    allowed: &[&str],
    context: &str,
) -> Result<(), JsValue> {
    let object = value
        .dyn_ref::<js_sys::Object>()
        .filter(|_| matches!(crate::decode::is_array(value), Ok(false)))
        .ok_or_else(|| type_error(&format!("{context} must be an object")))?;
    for key in crate::decode::keys(object)?.iter() {
        let key = key
            .as_string()
            .ok_or_else(|| type_error(&format!("{context} has a non-string field")))?;
        if !allowed.contains(&key.as_str()) {
            return Err(type_error(&format!("{context} has unknown field {key:?}")));
        }
    }
    Ok(())
}

fn validate_artifact_object_fields(contributors: &JsValue) -> Result<(), JsValue> {
    if !crate::decode::is_array(contributors)? {
        return Err(type_error("SP3 artifact identities must be an array"));
    }
    let contributors = crate::decode::array_from(contributors)?;
    for (index, artifact) in contributors.iter().enumerate() {
        let context = format!("contributors[{index}]");
        reject_unknown_object_fields(&artifact, ARTIFACT_FIELDS, &context)?;
        for field in ["productByteLength", "archiveByteLength"] {
            let value = js_sys::Reflect::get(&artifact, &JsValue::from_str(field))
                .map_err(|_| type_error(&format!("{context}.{field} is unreadable")))?
                .as_f64()
                .ok_or_else(|| {
                    type_error(&format!(
                        "{context}.{field} must be a positive safe integer Number"
                    ))
                })?;
            if !value.is_finite()
                || value <= 0.0
                || value.fract() != 0.0
                || value > JS_MAX_SAFE_INTEGER
            {
                return Err(range_error(&format!(
                    "{context}.{field} must be a positive safe integer Number"
                )));
            }
        }
        for field in ["requestedIdentity", "resolvedIdentity"] {
            let identity = js_sys::Reflect::get(&artifact, &JsValue::from_str(field))
                .map_err(|_| type_error(&format!("{context}.{field} is unreadable")))?;
            reject_unknown_object_fields(
                &identity,
                IDENTITY_FIELDS,
                &format!("{context}.{field}"),
            )?;
        }
    }
    Ok(())
}

fn validate_merge_option_fields(options: &JsValue) -> Result<(), JsValue> {
    if options.is_null() || options.is_undefined() {
        return Ok(());
    }
    reject_unknown_object_fields(options, MERGE_OPTION_FIELDS, "options")?;
    let outlier = js_sys::Reflect::get(options, &JsValue::from_str("outlierReject"))
        .map_err(|_| type_error("options.outlierReject is unreadable"))?;
    if !outlier.is_null() && !outlier.is_undefined() {
        reject_unknown_object_fields(
            &outlier,
            &["positionToleranceM", "clockToleranceS"],
            "options.outlierReject",
        )?;
    }
    let continuity = js_sys::Reflect::get(options, &JsValue::from_str("verifyContinuity"))
        .map_err(|_| type_error("options.verifyContinuity is unreadable"))?;
    if !continuity.is_null() && !continuity.is_undefined() {
        reject_unknown_object_fields(
            &continuity,
            VERIFY_CONTINUITY_KEYS,
            "options.verifyContinuity",
        )?;
    }
    Ok(())
}

fn combine_kind(label: &str) -> Result<MergeCombine, JsValue> {
    match label {
        "mean" => Ok(MergeCombine::Mean),
        "median" => Ok(MergeCombine::Median),
        "precedence" => Ok(MergeCombine::Precedence),
        other => Err(type_error(&format!(
            "unknown SP3 merge combine {other:?}: expected \"mean\", \"median\", or \"precedence\""
        ))),
    }
}

fn provenance_mode(label: &str) -> Result<ProvenanceMode, JsValue> {
    match label {
        "summary" => Ok(ProvenanceMode::Summary),
        "full" => Ok(ProvenanceMode::Full),
        other => Err(type_error(&format!(
            "unknown SP3 merge provenance mode {other:?}: expected \"summary\" or \"full\""
        ))),
    }
}

fn precedence_scope(label: &str) -> Result<MergePrecedenceScope, JsValue> {
    match label {
        "cell" => Ok(MergePrecedenceScope::Cell),
        "satellite_arc" => Ok(MergePrecedenceScope::SatelliteArc),
        other => Err(type_error(&format!(
            "unknown SP3 precedence scope {other:?}: expected \"cell\" or \"satellite_arc\""
        ))),
    }
}

pub(crate) fn parse_system(value: &str) -> Result<GnssSystem, JsValue> {
    match value.trim().to_ascii_uppercase().as_str() {
        "G" | "GPS" => Ok(GnssSystem::Gps),
        "R" | "GLO" | "GLONASS" => Ok(GnssSystem::Glonass),
        "E" | "GAL" | "GALILEO" => Ok(GnssSystem::Galileo),
        "C" | "BDS" | "BEIDOU" => Ok(GnssSystem::BeiDou),
        "J" | "QZSS" => Ok(GnssSystem::Qzss),
        "I" | "IRNSS" | "NAVIC" => Ok(GnssSystem::Navic),
        "S" | "SBAS" => Ok(GnssSystem::Sbas),
        other => Err(type_error(&format!(
            "unknown GNSS system {other:?}: expected one of G, R, E, C, J, I, S"
        ))),
    }
}

impl MergeOptionsInput {
    fn to_core(&self) -> Result<MergeOptions, JsValue> {
        let mut opts = MergeOptions::default();
        if let Some(value) = self.position_tolerance_m {
            opts.position_tolerance_m = value;
        }
        if let Some(value) = self.clock_tolerance_s {
            opts.clock_tolerance_s = value;
        }
        if let Some(value) = self.min_agree {
            if value == 0 {
                return Err(range_error("minAgree must be at least 1"));
            }
            opts.min_agree = value;
        }
        if let Some(value) = self.clock_min_common {
            if value == 0 {
                return Err(range_error("clockMinCommon must be at least 1"));
            }
            opts.clock_min_common = value;
        }
        if let Some(label) = &self.combine {
            opts.combine = combine_kind(label)?;
        }
        if let Some(label) = &self.precedence_scope {
            opts.precedence_scope = precedence_scope(label)?;
        }
        if let Some(guard) = &self.outlier_reject {
            opts.outlier_reject = Some(
                match (guard.position_tolerance_m, guard.clock_tolerance_s) {
                    (Some(position_m), Some(clock_s)) => {
                        OutlierRejectOptions::new(position_m, clock_s)
                    }
                    (None, None) => OutlierRejectOptions::default(),
                    (position_m, _) => {
                        let missing = match position_m {
                            Some(_) => "clockToleranceS",
                            None => "positionToleranceM",
                        };
                        return Err(type_error(&format!(
                            "outlierReject.{missing} is required beside the other limit; state both limits or none"
                        )));
                    }
                },
            );
        }
        if let Some(value) = self.target_epoch_interval_s {
            // The engine applies its one exact interval-tick rule to merges
            // and their identities; retain the supplied value for typed error
            // reporting instead of approximating it here.
            opts.target_epoch_interval_s = Some(value);
        }
        if let Some(labels) = &self.systems {
            let set = labels
                .iter()
                .map(|label| parse_system(label))
                .collect::<Result<BTreeSet<_>, JsValue>>()?;
            opts.systems = Some(set);
        }
        if let Some(label_sets) = &self.asserted_frame_label_sets {
            opts.frame_reconciliation.asserted_equivalent_label_sets =
                parse_asserted_frame_label_sets(label_sets)?;
        }
        opts.frame_reconciliation.helmert = self.helmert.unwrap_or(false);
        if let Some(continuity) = &self.verify_continuity {
            opts.verify_continuity = Some(continuity.clone());
        }
        if let Some(label) = &self.provenance {
            opts.provenance = Some(provenance_mode(label)?);
        }
        Ok(opts)
    }
}

fn parse_asserted_frame_label_sets(
    values: &[Vec<String>],
) -> Result<Vec<Sp3FrameLabelSet>, JsValue> {
    values
        .iter()
        .enumerate()
        .map(|(idx, labels)| {
            if labels.len() < 2 {
                return Err(type_error(&format!(
                    "assertedFrameLabelSets[{idx}] must contain at least two labels"
                )));
            }
            let trimmed = labels
                .iter()
                .map(|label| {
                    let trimmed = label.trim().to_string();
                    if trimmed.is_empty() {
                        Err(type_error(&format!(
                            "assertedFrameLabelSets[{idx}] contains an empty label"
                        )))
                    } else {
                        Ok(trimmed)
                    }
                })
                .collect::<Result<Vec<_>, JsValue>>()?;
            Ok(Sp3FrameLabelSet::new(trimmed))
        })
        .collect()
}

fn merge_options_from_js(options: JsValue) -> Result<MergeOptions, JsValue> {
    let input: MergeOptionsInput = if options.is_undefined() || options.is_null() {
        MergeOptionsInput::default()
    } else {
        let verify_val = if options.is_object() && !crate::decode::is_array(&options)? {
            js_sys::Reflect::get(&options, &JsValue::from_str("verifyContinuity"))?
        } else {
            JsValue::UNDEFINED
        };
        let verify_continuity = parse_verify_continuity_js(verify_val)?;
        let mut parsed: MergeOptionsInput = crate::decode::from_value(options)
            .map_err(|error| type_error(&format!("invalid SP3 merge options: {error}")))?;
        parsed.verify_continuity = verify_continuity;
        parsed
    };
    input.to_core()
}

fn sp3_merge_identity_error_js(error: Sp3MergeInputIdentityError) -> JsValue {
    match error {
        Sp3MergeInputIdentityError::InvalidTolerance(error) => merge_tolerance_error_js(error),
        Sp3MergeInputIdentityError::TargetEpochInterval(error) => {
            sp3_epoch_interval_error_js(error)
        }
        Sp3MergeInputIdentityError::ContinuityOptions(error) => continuity_options_error_js(error),
        other => engine_error(other),
    }
}

/// Canonical identity of a complete exact SP3 input set and full merge policy.
#[wasm_bindgen]
pub struct Sp3MergeInputIdentity {
    schema_version: u8,
    stable_id: String,
    contributors: JsValue,
    precedence_contributors: JsValue,
}

#[wasm_bindgen]
impl Sp3MergeInputIdentity {
    /// Canonical encoding version.
    #[wasm_bindgen(getter, js_name = schemaVersion)]
    pub fn schema_version(&self) -> u8 {
        self.schema_version
    }

    /// Versioned stable identity of every artifact and effective merge control.
    #[wasm_bindgen(getter, js_name = stableId)]
    pub fn stable_id(&self) -> String {
        self.stable_id.clone()
    }

    /// Contributors in distributor-independent canonical order.
    #[wasm_bindgen(getter)]
    pub fn contributors(&self) -> JsValue {
        self.contributors.clone()
    }

    /// Contributors in semantic source-priority order for precedence merges;
    /// undefined for mean and median.
    #[wasm_bindgen(getter, js_name = precedenceContributors)]
    pub fn precedence_contributors(&self) -> JsValue {
        self.precedence_contributors.clone()
    }
}

/// Validate complete exact artifact records and return their canonical merge
/// input identity.
///
/// `contributors` must be an array of complete `Sp3ArtifactIdentityInput`
/// objects. Contributor enumeration order does not affect mean or median
/// identities. Precedence identities bind the original order because it
/// determines source priority. Unordered policy fields are canonicalized.
/// Empty, duplicate, incomplete, malformed, non-SP3, or mismatched records fail
/// closed. Acquisition timestamps, URLs, HTTP metadata, credentials, cache
/// paths, and retry history are not accepted input fields.
#[wasm_bindgen(js_name = sp3MergeInputIdentity)]
pub fn sp3_merge_input_identity(
    contributors: JsValue,
    options: JsValue,
) -> Result<Sp3MergeInputIdentity, JsValue> {
    validate_artifact_object_fields(&contributors)?;
    validate_merge_option_fields(&options)?;
    let contributors: Vec<Sp3ArtifactIdentityInput> = crate::decode::from_value(contributors)
        .map_err(|error| type_error(&format!("invalid SP3 artifact identities: {error}")))?;
    let contributors = contributors
        .iter()
        .map(Sp3ArtifactIdentityInput::to_core)
        .collect::<Result<Vec<_>, JsValue>>()?;
    let options = merge_options_from_js(options)?;
    let identity = CoreSp3MergeInputIdentity::new(&contributors, &options)
        .map_err(sp3_merge_identity_error_js)?;
    let contributors_output = serde_wasm_bindgen::to_value(
        &identity
            .contributors
            .iter()
            .map(artifact_identity_output)
            .collect::<Vec<_>>(),
    )
    .map_err(|error| {
        engine_error(format!(
            "failed to serialize canonical contributors: {error}"
        ))
    })?;
    let precedence_contributors = match identity.precedence_contributors.as_ref() {
        Some(contributors) => serde_wasm_bindgen::to_value(
            &contributors
                .iter()
                .map(artifact_identity_output)
                .collect::<Vec<_>>(),
        )
        .map_err(|error| {
            engine_error(format!(
                "failed to serialize precedence contributors: {error}"
            ))
        })?,
        None => JsValue::UNDEFINED,
    };
    Ok(Sp3MergeInputIdentity {
        schema_version: identity.schema_version,
        stable_id: identity.stable_id,
        contributors: contributors_output,
        precedence_contributors,
    })
}

/// Check merge options without products, for example before the products are
/// downloaded. Throws what `mergeSp3` would throw for the options.
#[wasm_bindgen(js_name = validateSp3MergeOptions)]
pub fn validate_sp3_merge_options(
    #[wasm_bindgen(unchecked_optional_param_type = "Sp3MergeOptions | null")] options: JsValue,
) -> Result<(), JsValue> {
    checked_merge_options(options).map(|_| ())
}

fn checked_merge_options(options: JsValue) -> Result<MergeOptions, JsValue> {
    validate_merge_option_fields(&options)?;
    let opts = merge_options_from_js(options)?;
    if opts.combine != MergeCombine::Precedence {
        reject_unused(
            "a merge whose combine is not \"precedence\"",
            &[stated(
                "precedenceScope",
                Some(opts.precedence_scope),
                &[MergeOptions::default().precedence_scope],
            )],
        )?;
    }
    opts.validate().map_err(sp3_core_error_js)?;
    Ok(opts)
}

/// Merge SP3 products with the core consensus merge path.
///
/// `sources` is a JS array of parsed [`Sp3`] products, ordered by source
/// precedence; the call copies the handles and the caller frees them. `options` is an optional plain object
/// (see the `Sp3MergeOptions` TypeScript type). Returns an [`Sp3MergeResult`]
/// carrying the merged product and the audit report. Throws a `TypeError` for an
/// empty source list, an unknown option field or a bad option type. Core policy
/// refusals use typed errors with `detail` fields for tolerance and interval
/// field, decimal value, and reason. Target intervals use the same exact
/// 10-nanosecond rule for merges and merge input identities.
#[wasm_bindgen(js_name = mergeSp3)]
pub fn merge_sp3(sources: Vec<Sp3>, options: JsValue) -> Result<Sp3MergeResult, JsValue> {
    if sources.is_empty() {
        return Err(type_error("mergeSp3 requires at least one SP3 product"));
    }

    let opts = checked_merge_options(options)?;
    let core_sources: Vec<_> = sources.into_iter().map(|s| s.inner).collect();
    let (merged, report) = merge(&core_sources, &opts).map_err(sp3_core_error_js)?;

    Ok(Sp3MergeResult {
        merged,
        report: report.into(),
    })
}

/// The result of an SP3 merge: the merged product plus the audit report.
#[wasm_bindgen]
pub struct Sp3MergeResult {
    merged: sidereon_core::ephemeris::Sp3,
    report: Sp3MergeReport,
}

#[wasm_bindgen]
impl Sp3MergeResult {
    /// The merged precise orbit and clock product.
    #[wasm_bindgen(getter)]
    pub fn sp3(&self) -> Sp3 {
        Sp3 {
            inner: self.merged.clone(),
        }
    }

    /// The merge audit report.
    #[wasm_bindgen(getter)]
    pub fn report(&self) -> Sp3MergeReport {
        self.report.clone()
    }
}

/// One SP3 merge audit flag for an epoch and satellite.
#[wasm_bindgen]
#[derive(Clone)]
pub struct Sp3MergeFlag {
    epoch_j2000_seconds: f64,
    satellite: String,
    sources: Vec<usize>,
}

#[wasm_bindgen]
impl Sp3MergeFlag {
    /// Flagged epoch as seconds since J2000 in the product time scale.
    #[wasm_bindgen(getter, js_name = epochJ2000Seconds)]
    pub fn epoch_j2000_seconds(&self) -> f64 {
        self.epoch_j2000_seconds
    }

    /// Satellite token, e.g. `"G01"`.
    #[wasm_bindgen(getter)]
    pub fn satellite(&self) -> String {
        self.satellite.clone()
    }

    /// Source indices (into the input array) this flag refers to.
    #[wasm_bindgen(getter)]
    pub fn sources(&self) -> Vec<usize> {
        self.sources.clone()
    }
}

impl From<MergeFlag> for Sp3MergeFlag {
    fn from(value: MergeFlag) -> Self {
        Self {
            epoch_j2000_seconds: instant_to_j2000_seconds(&value.epoch),
            satellite: value.satellite.to_string(),
            sources: value.sources,
        }
    }
}

/// One source's clock for a merged cell that the merge did not write.
#[wasm_bindgen]
#[derive(Clone)]
pub struct Sp3ClockOmission {
    epoch_j2000_seconds: f64,
    satellite: String,
    source: usize,
    reason: String,
    preferred: Option<usize>,
    cell_has_clock: bool,
}

#[wasm_bindgen]
impl Sp3ClockOmission {
    /// Cell epoch as seconds since J2000 in the product time scale.
    #[wasm_bindgen(getter, js_name = epochJ2000Seconds)]
    pub fn epoch_j2000_seconds(&self) -> f64 {
        self.epoch_j2000_seconds
    }

    /// Satellite token, e.g. `"G01"`.
    #[wasm_bindgen(getter)]
    pub fn satellite(&self) -> String {
        self.satellite.clone()
    }

    /// Index into the input array of the source whose clock was not written.
    #[wasm_bindgen(getter)]
    pub fn source(&self) -> usize {
        self.source
    }

    /// Why it was not written: `"datum_not_observable"` (the source's datum
    /// offset to source 0 could not be estimated at this epoch and is never
    /// extrapolated), `"preferred_source_without_clock"` (precedence writes a
    /// clock only from the preferred source, which had none for the cell) or
    /// `"no_consensus"` (no agreeing subset of clocks met the consensus rule).
    #[wasm_bindgen(getter)]
    pub fn reason(&self) -> String {
        self.reason.clone()
    }

    /// The preferred source for `"preferred_source_without_clock"`, when the
    /// merge had one for the satellite; `undefined` otherwise.
    #[wasm_bindgen(getter)]
    pub fn preferred(&self) -> Option<usize> {
        self.preferred
    }

    /// Whether the merged cell carries a clock from other sources.
    #[wasm_bindgen(getter, js_name = cellHasClock)]
    pub fn cell_has_clock(&self) -> bool {
        self.cell_has_clock
    }
}

impl From<ClockOmission> for Sp3ClockOmission {
    fn from(value: ClockOmission) -> Self {
        let (reason, preferred) = match value.reason {
            ClockOmissionReason::DatumNotObservable => ("datum_not_observable", None),
            ClockOmissionReason::PreferredSourceWithoutClock { preferred } => {
                ("preferred_source_without_clock", preferred)
            }
            ClockOmissionReason::NoConsensus => ("no_consensus", None),
        };
        Self {
            epoch_j2000_seconds: instant_to_j2000_seconds(&value.epoch),
            satellite: value.satellite.to_string(),
            source: value.source,
            reason: reason.to_string(),
            preferred,
            cell_has_clock: value.cell_has_clock,
        }
    }
}

/// An input epoch that took no part in a merge.
#[wasm_bindgen]
#[derive(Clone)]
pub struct Sp3DroppedInputEpoch {
    source: usize,
    epoch_index: usize,
    epoch_j2000_seconds: f64,
    reason: String,
}

#[wasm_bindgen]
impl Sp3DroppedInputEpoch {
    /// Index into the input array.
    #[wasm_bindgen(getter)]
    pub fn source(&self) -> usize {
        self.source
    }

    /// Index into that source's epochs.
    #[wasm_bindgen(getter, js_name = epochIndex)]
    pub fn epoch_index(&self) -> usize {
        self.epoch_index
    }

    /// The epoch as seconds since J2000 in the product time scale.
    #[wasm_bindgen(getter, js_name = epochJ2000Seconds)]
    pub fn epoch_j2000_seconds(&self) -> f64 {
        self.epoch_j2000_seconds
    }

    /// Why it took no part: `"off_target_grid"` (not on the explicit
    /// `targetEpochIntervalS` grid, which is anchored at the earliest input
    /// epoch) or `"not_on_tick_axis"` (no SP3 epoch record states the instant
    /// exactly).
    #[wasm_bindgen(getter)]
    pub fn reason(&self) -> String {
        self.reason.clone()
    }
}

impl From<DroppedInputEpoch> for Sp3DroppedInputEpoch {
    fn from(value: DroppedInputEpoch) -> Self {
        Self {
            source: value.source,
            epoch_index: value.epoch_index,
            epoch_j2000_seconds: instant_to_j2000_seconds(&value.epoch),
            reason: match value.reason {
                DroppedEpochReason::OffTargetGrid => "off_target_grid",
                DroppedEpochReason::NotOnTickAxis => "not_on_tick_axis",
            }
            .to_string(),
        }
    }
}

/// Per-(epoch, satellite) agreement statistics for one accepted merged cell:
/// how tightly the consensus sources clustered about the combined value,
/// before final SP3 record-column rounding.
#[wasm_bindgen]
#[derive(Clone)]
pub struct Sp3AgreementMetric {
    epoch_j2000_seconds: f64,
    satellite: String,
    position_members: usize,
    position_rms_m: Option<f64>,
    position_max_m: Option<f64>,
    clock_members: usize,
    clock_rms_s: Option<f64>,
    clock_max_s: Option<f64>,
}

#[wasm_bindgen]
impl Sp3AgreementMetric {
    /// Cell epoch as seconds since J2000 in the product time scale.
    #[wasm_bindgen(getter, js_name = epochJ2000Seconds)]
    pub fn epoch_j2000_seconds(&self) -> f64 {
        self.epoch_j2000_seconds
    }

    /// Satellite token, e.g. `"G01"`.
    #[wasm_bindgen(getter)]
    pub fn satellite(&self) -> String {
        self.satellite.clone()
    }

    /// Number of sources in the accepted position consensus (0 when the cell
    /// carries no position, as a clock-only record does).
    #[wasm_bindgen(getter, js_name = positionMembers)]
    pub fn position_members(&self) -> usize {
        self.position_members
    }

    /// RMS of the consensus members' 3D distance from the combined position,
    /// metres (zero for a single-source cell); `undefined` when the cell carries
    /// no position. An absent orbit has no dispersion, so none is reported
    /// rather than a zero that would read as perfect agreement.
    #[wasm_bindgen(getter, js_name = positionRmsM)]
    pub fn position_rms_m(&self) -> Option<f64> {
        self.position_rms_m
    }

    /// Largest 3D distance of any consensus member from the combined position,
    /// metres; `undefined` when the cell carries no position.
    #[wasm_bindgen(getter, js_name = positionMaxM)]
    pub fn position_max_m(&self) -> Option<f64> {
        self.position_max_m
    }

    /// Number of sources in the accepted clock consensus (0 when the cell
    /// carries no clock).
    #[wasm_bindgen(getter, js_name = clockMembers)]
    pub fn clock_members(&self) -> usize {
        self.clock_members
    }

    /// RMS of the consensus members' deviation from the combined clock, seconds;
    /// `undefined` when the cell carries no clock.
    #[wasm_bindgen(getter, js_name = clockRmsS)]
    pub fn clock_rms_s(&self) -> Option<f64> {
        self.clock_rms_s
    }

    /// Largest absolute clock deviation from the combined clock, seconds;
    /// `undefined` when the cell carries no clock.
    #[wasm_bindgen(getter, js_name = clockMaxS)]
    pub fn clock_max_s(&self) -> Option<f64> {
        self.clock_max_s
    }
}

impl From<AgreementMetric> for Sp3AgreementMetric {
    fn from(value: AgreementMetric) -> Self {
        Self {
            epoch_j2000_seconds: instant_to_j2000_seconds(&value.epoch),
            satellite: value.satellite.to_string(),
            position_members: value.position_members,
            position_rms_m: value.position_rms_m,
            position_max_m: value.position_max_m,
            clock_members: value.clock_members,
            clock_rms_s: value.clock_rms_s,
            clock_max_s: value.clock_max_s,
        }
    }
}

/// One coordinate-label reconciliation applied before SP3 merge consensus.
#[wasm_bindgen]
#[derive(Clone)]
pub struct Sp3FrameReconciliationReport {
    source_index: usize,
    source_label: String,
    target_label: String,
    method: String,
    asserted_label_set: Vec<String>,
    source_frame: Option<String>,
    target_frame: Option<String>,
    catalog_source_frame: Option<String>,
    catalog_target_frame: Option<String>,
    catalog_inverse: bool,
    reference_epoch_year: Option<f64>,
    translation_mm: Vec<f64>,
    scale_ppb: Option<f64>,
    rotation_mas: Vec<f64>,
    translation_mm_per_year: Vec<f64>,
    scale_ppb_per_year: Option<f64>,
    rotation_mas_per_year: Vec<f64>,
    provenance: Option<String>,
    epoch_year_span: Vec<f64>,
    records_affected: usize,
    identity: bool,
}

#[wasm_bindgen]
impl Sp3FrameReconciliationReport {
    /// Source index in the mergeSp3 input array.
    #[wasm_bindgen(getter, js_name = sourceIndex)]
    pub fn source_index(&self) -> usize {
        self.source_index
    }

    /// Original coordinate-system label on that source.
    #[wasm_bindgen(getter, js_name = sourceLabel)]
    pub fn source_label(&self) -> String {
        self.source_label.clone()
    }

    /// Target coordinate-system label, taken from source 0.
    #[wasm_bindgen(getter, js_name = targetLabel)]
    pub fn target_label(&self) -> String {
        self.target_label.clone()
    }

    /// Reconciliation mechanism: "asserted_equivalence" or "helmert".
    #[wasm_bindgen(getter)]
    pub fn method(&self) -> String {
        self.method.clone()
    }

    /// Caller assertion set, empty unless assertion reconciliation was used.
    #[wasm_bindgen(getter, js_name = assertedLabelSet)]
    pub fn asserted_label_set(&self) -> Vec<String> {
        self.asserted_label_set.clone()
    }

    /// Resolved source terrestrial frame for Helmert reconciliation.
    #[wasm_bindgen(getter, js_name = sourceFrame)]
    pub fn source_frame(&self) -> Option<String> {
        self.source_frame.clone()
    }

    /// Resolved target terrestrial frame for Helmert reconciliation.
    #[wasm_bindgen(getter, js_name = targetFrame)]
    pub fn target_frame(&self) -> Option<String> {
        self.target_frame.clone()
    }

    /// Source frame of the published catalog row used for Helmert reconciliation.
    #[wasm_bindgen(getter, js_name = catalogSourceFrame)]
    pub fn catalog_source_frame(&self) -> Option<String> {
        self.catalog_source_frame.clone()
    }

    /// Target frame of the published catalog row used for Helmert reconciliation.
    #[wasm_bindgen(getter, js_name = catalogTargetFrame)]
    pub fn catalog_target_frame(&self) -> Option<String> {
        self.catalog_target_frame.clone()
    }

    /// True when the published catalog row was applied in reverse.
    #[wasm_bindgen(getter, js_name = catalogInverse)]
    pub fn catalog_inverse(&self) -> bool {
        self.catalog_inverse
    }

    /// Published transform reference epoch, if a catalog entry was used.
    #[wasm_bindgen(getter, js_name = referenceEpochYear)]
    pub fn reference_epoch_year(&self) -> Option<f64> {
        self.reference_epoch_year
    }

    /// Translation parameters in millimetres, empty for non-catalog identity.
    #[wasm_bindgen(getter, js_name = translationMm)]
    pub fn translation_mm(&self) -> Vec<f64> {
        self.translation_mm.clone()
    }

    /// Scale parameter in parts per billion, undefined for non-catalog identity.
    #[wasm_bindgen(getter, js_name = scalePpb)]
    pub fn scale_ppb(&self) -> Option<f64> {
        self.scale_ppb
    }

    /// Rotation parameters in milliarcseconds, empty for non-catalog identity.
    #[wasm_bindgen(getter, js_name = rotationMas)]
    pub fn rotation_mas(&self) -> Vec<f64> {
        self.rotation_mas.clone()
    }

    /// Translation rates in millimetres per year.
    #[wasm_bindgen(getter, js_name = translationMmPerYear)]
    pub fn translation_mm_per_year(&self) -> Vec<f64> {
        self.translation_mm_per_year.clone()
    }

    /// Scale rate in parts per billion per year.
    #[wasm_bindgen(getter, js_name = scalePpbPerYear)]
    pub fn scale_ppb_per_year(&self) -> Option<f64> {
        self.scale_ppb_per_year
    }

    /// Rotation rates in milliarcseconds per year.
    #[wasm_bindgen(getter, js_name = rotationMasPerYear)]
    pub fn rotation_mas_per_year(&self) -> Vec<f64> {
        self.rotation_mas_per_year.clone()
    }

    /// Published-table provenance for the catalog entry.
    #[wasm_bindgen(getter)]
    pub fn provenance(&self) -> Option<String> {
        self.provenance.clone()
    }

    /// Inclusive decimal-year span of affected records.
    #[wasm_bindgen(getter, js_name = epochYearSpan)]
    pub fn epoch_year_span(&self) -> Vec<f64> {
        self.epoch_year_span.clone()
    }

    /// Number of satellite position records covered by the reconciliation.
    #[wasm_bindgen(getter, js_name = recordsAffected)]
    pub fn records_affected(&self) -> usize {
        self.records_affected
    }

    /// True when both labels resolved to the same terrestrial realization.
    #[wasm_bindgen(getter)]
    pub fn identity(&self) -> bool {
        self.identity
    }
}

impl From<Sp3FrameReconciliation> for Sp3FrameReconciliationReport {
    fn from(value: Sp3FrameReconciliation) -> Self {
        Self {
            source_index: value.source_index,
            source_label: value.source_label,
            target_label: value.target_label,
            method: match value.method {
                sidereon_core::ephemeris::Sp3FrameReconciliationMethod::AssertedEquivalence => {
                    "asserted_equivalence".to_string()
                }
                sidereon_core::ephemeris::Sp3FrameReconciliationMethod::Helmert => {
                    "helmert".to_string()
                }
            },
            asserted_label_set: value.asserted_label_set.unwrap_or_default(),
            source_frame: value.source_frame.map(|frame| frame.to_string()),
            target_frame: value.target_frame.map(|frame| frame.to_string()),
            catalog_source_frame: value.catalog_source_frame.map(|frame| frame.to_string()),
            catalog_target_frame: value.catalog_target_frame.map(|frame| frame.to_string()),
            catalog_inverse: value.catalog_inverse,
            reference_epoch_year: value.reference_epoch_year,
            translation_mm: value
                .parameters
                .map(|parameters| parameters.translation_mm.to_vec())
                .unwrap_or_default(),
            scale_ppb: value.parameters.map(|parameters| parameters.scale_ppb),
            rotation_mas: value
                .parameters
                .map(|parameters| parameters.rotation_mas.to_vec())
                .unwrap_or_default(),
            translation_mm_per_year: value
                .rates
                .map(|rates| rates.translation_mm_per_year.to_vec())
                .unwrap_or_default(),
            scale_ppb_per_year: value.rates.map(|rates| rates.scale_ppb_per_year),
            rotation_mas_per_year: value
                .rates
                .map(|rates| rates.rotation_mas_per_year.to_vec())
                .unwrap_or_default(),
            provenance: value.provenance,
            epoch_year_span: value
                .epoch_year_span
                .map(|span| span.to_vec())
                .unwrap_or_default(),
            records_affected: value.records_affected,
            identity: value.identity,
        }
    }
}

/// Audit report returned with a merged SP3 product.
#[wasm_bindgen]
#[derive(Clone)]
pub struct Sp3MergeReport {
    frame_reconciliations: Vec<Sp3FrameReconciliationReport>,
    quarantined: Vec<Sp3MergeFlag>,
    single_source: Vec<Sp3MergeFlag>,
    position_outliers: Vec<Sp3MergeFlag>,
    clock_outliers: Vec<Sp3MergeFlag>,
    agreement: Vec<Sp3AgreementMetric>,
    continuity: Option<MergeContinuityReport>,
    provenance: Option<MergeProvenance>,
    per_epoch_agreement: Vec<Sp3EpochAgreement>,
    position_agreement_rms_m: Option<f64>,
    position_agreement_max_m: Option<f64>,
    clock_agreement_rms_s: Option<f64>,
    clock_agreement_max_s: Option<f64>,
    single_source_fraction: Option<f64>,
    omitted_epochs_j2000_seconds: Vec<f64>,
    arc_withheld: Vec<Sp3MergeFlag>,
    clock_omissions: Vec<Sp3ClockOmission>,
    dropped_input_epochs: Vec<Sp3DroppedInputEpoch>,
}

#[wasm_bindgen]
impl Sp3MergeReport {
    /// Coordinate-label reconciliations applied before consensus.
    #[wasm_bindgen(getter, js_name = frameReconciliations)]
    pub fn frame_reconciliations(&self) -> Vec<Sp3FrameReconciliationReport> {
        self.frame_reconciliations.clone()
    }

    #[wasm_bindgen(getter, js_name = frameReconciliationCount)]
    pub fn frame_reconciliation_count(&self) -> usize {
        self.frame_reconciliations.len()
    }

    /// Cells omitted because sources disagreed beyond tolerance.
    #[wasm_bindgen(getter)]
    pub fn quarantined(&self) -> Vec<Sp3MergeFlag> {
        self.quarantined.clone()
    }

    /// Cells carried from one source because no cross-check was possible.
    #[wasm_bindgen(getter, js_name = singleSource)]
    pub fn single_source(&self) -> Vec<Sp3MergeFlag> {
        self.single_source.clone()
    }

    /// Cells where an accepted consensus rejected source outliers.
    #[wasm_bindgen(getter, js_name = positionOutliers)]
    pub fn position_outliers(&self) -> Vec<Sp3MergeFlag> {
        self.position_outliers.clone()
    }

    /// Clock contributors rejected from an accepted consensus or guard.
    #[wasm_bindgen(getter, js_name = clockOutliers)]
    pub fn clock_outliers(&self) -> Vec<Sp3MergeFlag> {
        self.clock_outliers.clone()
    }

    #[wasm_bindgen(getter, js_name = quarantinedCount)]
    pub fn quarantined_count(&self) -> usize {
        self.quarantined.len()
    }

    #[wasm_bindgen(getter, js_name = singleSourceCount)]
    pub fn single_source_count(&self) -> usize {
        self.single_source.len()
    }

    #[wasm_bindgen(getter, js_name = positionOutlierCount)]
    pub fn position_outlier_count(&self) -> usize {
        self.position_outliers.len()
    }

    #[wasm_bindgen(getter, js_name = clockOutlierCount)]
    pub fn clock_outlier_count(&self) -> usize {
        self.clock_outliers.len()
    }

    /// Per-(epoch, satellite) agreement statistics for every accepted cell, in
    /// output (epoch, then satellite) order, one entry per cell written to the
    /// merged product.
    #[wasm_bindgen(getter)]
    pub fn agreement(&self) -> Vec<Sp3AgreementMetric> {
        self.agreement.clone()
    }

    #[wasm_bindgen(getter, js_name = agreementCount)]
    pub fn agreement_count(&self) -> usize {
        self.agreement.len()
    }

    /// Per-epoch aggregates of the agreement statistics over each epoch's
    /// multi-source cells, one per output epoch in epoch order, including
    /// epochs whose cells were all single-source.
    #[wasm_bindgen(getter, js_name = perEpochAgreement)]
    pub fn per_epoch_agreement(&self) -> Vec<Sp3EpochAgreement> {
        self.per_epoch_agreement.clone()
    }

    /// RMS of every member-to-combined position distance over the
    /// multi-source consensus cells, metres; `undefined` when no cell had more
    /// than one position member. Single-source cells are not in it; see
    /// `singleSourceFraction`.
    #[wasm_bindgen(getter, js_name = positionAgreementRmsM)]
    pub fn position_agreement_rms_m(&self) -> Option<f64> {
        self.position_agreement_rms_m
    }

    /// Largest position dispersion over every accepted position cell, metres
    /// (zero for single-source cells); `undefined` when no accepted cell
    /// carries a position.
    #[wasm_bindgen(getter, js_name = positionAgreementMaxM)]
    pub fn position_agreement_max_m(&self) -> Option<f64> {
        self.position_agreement_max_m
    }

    /// RMS clock dispersion over every multi-source clock consensus, seconds;
    /// `undefined` when no cell had more than one clock member.
    #[wasm_bindgen(getter, js_name = clockAgreementRmsS)]
    pub fn clock_agreement_rms_s(&self) -> Option<f64> {
        self.clock_agreement_rms_s
    }

    /// Largest clock dispersion over every clock-bearing accepted cell,
    /// seconds; `undefined` when no accepted cell carries a clock.
    #[wasm_bindgen(getter, js_name = clockAgreementMaxS)]
    pub fn clock_agreement_max_s(&self) -> Option<f64> {
        self.clock_agreement_max_s
    }

    /// Fraction of accepted cells carried from a single source, in
    /// `0..=1`; `undefined` when no cell was accepted.
    #[wasm_bindgen(getter, js_name = singleSourceFraction)]
    pub fn single_source_fraction(&self) -> Option<f64> {
        self.single_source_fraction
    }

    /// Epochs of the merged product's position nodes that some interpolation
    /// of `satellite` in the inclusive window selects, ascending, seconds since
    /// J2000: the nodes a continuity verdict for that window reads. `undefined`
    /// when `verifyContinuity` was not requested.
    #[wasm_bindgen(js_name = continuitySelectedNodes)]
    pub fn continuity_selected_nodes(
        &self,
        satellite: &str,
        from_j2000_s: f64,
        through_j2000_s: f64,
    ) -> Result<Option<Vec<f64>>, JsValue> {
        let sat = parse_sat(satellite)?;
        let window = EpochWindow::new(from_j2000_s, through_j2000_s).map_err(engine_error)?;
        Ok(self
            .continuity
            .as_ref()
            .map(|report| report.nodes.selected_nodes(sat, window)))
    }

    /// Continuity verification of the merged product, `null` when
    /// `verifyContinuity` was not requested: `{ attested, defects,
    /// pairsChecked, residualsChecked, residualsSkipped, untested, violations, splices }`,
    /// where each violation names the contributors whose records it rests on
    /// and `splices` holds the violations that cross a contributor change.
    #[wasm_bindgen(getter)]
    pub fn continuity(&self) -> Result<JsValue, JsValue> {
        match self.continuity.as_ref() {
            Some(report) => merge_continuity_report_to_js(report),
            None => Ok(JsValue::NULL),
        }
    }

    /// Per-epoch provenance, `null` when the merge's `provenance` option was
    /// not set: `{ mode, cells, transitions, coverage }`. `cells` has one entry
    /// per accepted cell under `"full"` and none under `"summary"`; the
    /// transitions and coverage are the same under both.
    #[wasm_bindgen(getter)]
    pub fn provenance(&self) -> Result<JsValue, JsValue> {
        match self.provenance.as_ref() {
            Some(provenance) => serde_wasm_bindgen::to_value(&MergeProvenanceJs::from(provenance))
                .map_err(|error| engine_error(format!("failed to serialize provenance: {error}"))),
            None => Ok(JsValue::NULL),
        }
    }

    /// Union-grid epochs at which the merge accepted no cell, as seconds since
    /// J2000 in the product time scale, in time order. None is written to the
    /// merged product; each position a source carried there is in
    /// `quarantined` or `arcWithheld`, and each source's clock in
    /// `clockOmissions`.
    #[wasm_bindgen(getter, js_name = omittedEpochsJ2000Seconds)]
    pub fn omitted_epochs_j2000_seconds(&self) -> Vec<f64> {
        self.omitted_epochs_j2000_seconds.clone()
    }

    /// Cells whose position some source carried but precedence did not write,
    /// because the preferred source carried none there (under
    /// `precedenceScope: "satellite_arc"`, each cell outside the arc owner's
    /// coverage that a later source fills). `sources` lists the sources whose
    /// positions were withheld.
    #[wasm_bindgen(getter, js_name = arcWithheld)]
    pub fn arc_withheld(&self) -> Vec<Sp3MergeFlag> {
        self.arc_withheld.clone()
    }

    #[wasm_bindgen(getter, js_name = arcWithheldCount)]
    pub fn arc_withheld_count(&self) -> usize {
        self.arc_withheld.len()
    }

    /// Each source's clock that the merge did not write, with the reason, in
    /// (epoch, satellite, source) order, including a clock left out of a cell
    /// that got its clock from other sources.
    #[wasm_bindgen(getter, js_name = clockOmissions)]
    pub fn clock_omissions(&self) -> Vec<Sp3ClockOmission> {
        self.clock_omissions.clone()
    }

    #[wasm_bindgen(getter, js_name = clockOmissionCount)]
    pub fn clock_omission_count(&self) -> usize {
        self.clock_omissions.len()
    }

    /// Input epochs that took no part in the merge, with the reason, in
    /// (source, epoch) order.
    #[wasm_bindgen(getter, js_name = droppedInputEpochs)]
    pub fn dropped_input_epochs(&self) -> Vec<Sp3DroppedInputEpoch> {
        self.dropped_input_epochs.clone()
    }

    #[wasm_bindgen(getter, js_name = droppedInputEpochCount)]
    pub fn dropped_input_epoch_count(&self) -> usize {
        self.dropped_input_epochs.len()
    }

    /// Decide whether this merge's optional continuity post-condition
    /// influences an inclusive evaluation window. The report holds the merged
    /// product's interpolation nodes, so a violation influences the window when
    /// the nodes its interpolations select include the violation's held-out,
    /// repeated or pair-end record or straddle a handover between its records.
    ///
    /// `report` of the returned object is what the `continuity` getter returns.
    ///
    /// Returns `null` when `verifyContinuity` was not requested for the merge.
    #[wasm_bindgen(js_name = continuityVerdict)]
    pub fn continuity_verdict(
        &self,
        from_j2000_s: f64,
        through_j2000_s: f64,
    ) -> Result<JsValue, JsValue> {
        let window = EpochWindow::new(from_j2000_s, through_j2000_s).map_err(engine_error)?;
        match self.continuity.as_ref() {
            Some(report) => merge_continuity_verdict_to_js(report, window),
            None => Ok(JsValue::NULL),
        }
    }
}

/// Per-epoch merge provenance, as the `provenance` getter returns it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MergeProvenanceJs {
    mode: &'static str,
    cells: Vec<CellProvenanceJs>,
    transitions: Vec<PrecedenceTransitionJs>,
    coverage: Vec<ContributorCoverageJs>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CellProvenanceJs {
    epoch_j2000_seconds: f64,
    satellite: String,
    position: Option<CellSelectionJs>,
    clock: Option<CellSelectionJs>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PrecedenceTransitionJs {
    satellite: String,
    epoch_j2000_seconds: f64,
    from_source: Option<usize>,
    to_source: Option<usize>,
    reason: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ContributorCoverageJs {
    source: usize,
    cells_contributed: usize,
    cells_selected: usize,
    first_epoch_j2000_seconds: Option<f64>,
    last_epoch_j2000_seconds: Option<f64>,
    cells_absent: usize,
}

impl From<&MergeProvenance> for MergeProvenanceJs {
    fn from(value: &MergeProvenance) -> Self {
        Self {
            mode: match value.mode {
                ProvenanceMode::Summary => "summary",
                ProvenanceMode::Full => "full",
            },
            cells: value.cells.iter().map(CellProvenanceJs::from).collect(),
            transitions: value
                .transitions
                .iter()
                .map(PrecedenceTransitionJs::from)
                .collect(),
            coverage: value
                .coverage
                .iter()
                .map(ContributorCoverageJs::from)
                .collect(),
        }
    }
}

impl From<&CellProvenance> for CellProvenanceJs {
    fn from(value: &CellProvenance) -> Self {
        Self {
            epoch_j2000_seconds: instant_to_j2000_seconds(&value.epoch),
            satellite: value.satellite.to_string(),
            position: value.position.as_ref().map(CellSelectionJs::from),
            clock: value.clock.as_ref().map(CellSelectionJs::from),
        }
    }
}

impl From<&PrecedenceTransition> for PrecedenceTransitionJs {
    fn from(value: &PrecedenceTransition) -> Self {
        Self {
            satellite: value.satellite.to_string(),
            epoch_j2000_seconds: instant_to_j2000_seconds(&value.epoch),
            from_source: value.from_source,
            to_source: value.to_source,
            reason: match value.reason {
                TransitionReason::SoleAvailability => "sole_availability",
                TransitionReason::Precedence => "precedence",
                TransitionReason::OutlierRejection => "outlier_rejection",
                TransitionReason::ConsensusChange => "consensus_change",
            },
        }
    }
}

impl From<&ContributorCoverage> for ContributorCoverageJs {
    fn from(value: &ContributorCoverage) -> Self {
        Self {
            source: value.source,
            cells_contributed: value.cells_contributed,
            cells_selected: value.cells_selected,
            first_epoch_j2000_seconds: value.first_epoch.as_ref().map(instant_to_j2000_seconds),
            last_epoch_j2000_seconds: value.last_epoch.as_ref().map(instant_to_j2000_seconds),
            cells_absent: value.cells_absent,
        }
    }
}

/// Per-epoch aggregate of the agreement statistics over the epoch's
/// multi-source cells.
#[wasm_bindgen]
#[derive(Clone)]
pub struct Sp3EpochAgreement {
    epoch_j2000_seconds: f64,
    satellites: usize,
    position_rms_m: Option<f64>,
    position_max_m: Option<f64>,
    clock_rms_s: Option<f64>,
    clock_max_s: Option<f64>,
}

#[wasm_bindgen]
impl Sp3EpochAgreement {
    /// Epoch as seconds since J2000 in the product time scale.
    #[wasm_bindgen(getter, js_name = epochJ2000Seconds)]
    pub fn epoch_j2000_seconds(&self) -> f64 {
        self.epoch_j2000_seconds
    }

    /// Satellites at the epoch with a multi-source position consensus; zero
    /// when every cell there was carried from one source.
    #[wasm_bindgen(getter)]
    pub fn satellites(&self) -> usize {
        self.satellites
    }

    /// RMS position dispersion over the epoch's multi-source cells, metres;
    /// `undefined` when it has none.
    #[wasm_bindgen(getter, js_name = positionRmsM)]
    pub fn position_rms_m(&self) -> Option<f64> {
        self.position_rms_m
    }

    /// Largest position dispersion over the epoch's multi-source cells,
    /// metres; `undefined` when it has none.
    #[wasm_bindgen(getter, js_name = positionMaxM)]
    pub fn position_max_m(&self) -> Option<f64> {
        self.position_max_m
    }

    /// RMS clock dispersion over the epoch's multi-source clock cells,
    /// seconds; `undefined` when it has none.
    #[wasm_bindgen(getter, js_name = clockRmsS)]
    pub fn clock_rms_s(&self) -> Option<f64> {
        self.clock_rms_s
    }

    /// Largest clock dispersion over the epoch's multi-source clock cells,
    /// seconds; `undefined` when it has none.
    #[wasm_bindgen(getter, js_name = clockMaxS)]
    pub fn clock_max_s(&self) -> Option<f64> {
        self.clock_max_s
    }
}

impl From<EpochAgreement> for Sp3EpochAgreement {
    fn from(value: EpochAgreement) -> Self {
        Self {
            epoch_j2000_seconds: instant_to_j2000_seconds(&value.epoch),
            satellites: value.satellites,
            position_rms_m: value.position_rms_m,
            position_max_m: value.position_max_m,
            clock_rms_s: value.clock_rms_s,
            clock_max_s: value.clock_max_s,
        }
    }
}

impl From<MergeReport> for Sp3MergeReport {
    fn from(value: MergeReport) -> Self {
        let per_epoch_agreement = value
            .per_epoch_agreement()
            .into_iter()
            .map(Into::into)
            .collect();
        let position_agreement_rms_m = value.position_agreement_rms_m();
        let position_agreement_max_m = value.position_agreement_max_m();
        let clock_agreement_rms_s = value.clock_agreement_rms_s();
        let clock_agreement_max_s = value.clock_agreement_max_s();
        let single_source_fraction = value.single_source_fraction();
        Self {
            per_epoch_agreement,
            position_agreement_rms_m,
            position_agreement_max_m,
            clock_agreement_rms_s,
            clock_agreement_max_s,
            single_source_fraction,
            frame_reconciliations: value
                .frame_reconciliations
                .into_iter()
                .map(Into::into)
                .collect(),
            quarantined: value.quarantined.into_iter().map(Into::into).collect(),
            single_source: value.single_source.into_iter().map(Into::into).collect(),
            position_outliers: value
                .position_outliers
                .into_iter()
                .map(Into::into)
                .collect(),
            clock_outliers: value.clock_outliers.into_iter().map(Into::into).collect(),
            agreement: value.agreement.into_iter().map(Into::into).collect(),
            continuity: value.continuity,
            provenance: value.provenance,
            omitted_epochs_j2000_seconds: value
                .omitted_epochs
                .iter()
                .map(instant_to_j2000_seconds)
                .collect(),
            arc_withheld: value.arc_withheld.into_iter().map(Into::into).collect(),
            clock_omissions: value.clock_omissions.into_iter().map(Into::into).collect(),
            dropped_input_epochs: value
                .dropped_input_epochs
                .into_iter()
                .map(Into::into)
                .collect(),
        }
    }
}

/// The literals the TypeScript declarations list for `property` of `interface`.
#[cfg(test)]
pub(crate) fn declared_literals(interface: &str, property: &str) -> BTreeSet<String> {
    let source = include_str!("../scripts/postbuild.mjs");
    let start = source
        .find(&format!("export interface {interface} {{"))
        .expect("declared interface");
    let body = &source[start..];
    let body = &body[..body.find("\n}").expect("end of interface")];
    let value = body
        .split_once(&format!("\n    {property}:"))
        .expect("declared property")
        .1;
    let value = &value[..value.find(';').expect("end of property")];
    value
        .split('"')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod declared_identity_tests {
    use super::*;
    use sidereon_core::data;

    /// Every product line of the engine's catalog is declared and accepted, and
    /// nothing is declared that the catalog does not have. A publisher, class,
    /// campaign, family or format that the engine adds fails here.
    #[test]
    fn declared_identity_values_are_those_of_the_catalog() {
        let properties = ["family", "publisher", "solutionClass", "campaign", "format"];
        let mut found = vec![BTreeSet::new(); properties.len()];
        for entry in data::catalog() {
            for product in entry.products {
                for year in [2018, 2026] {
                    let date = ProductDate::new(year, 6, 25).expect("date");
                    let Ok(identity) = data::product_identity(
                        entry.center,
                        product.product_type,
                        date,
                        None,
                        entry.issues.first().copied(),
                    ) else {
                        assert_ne!(year, 2026, "{} has no current product", entry.code);
                        continue;
                    };
                    let output = serde_json::to_value(product_identity_output(&identity))
                        .expect("identity object");
                    for (property, values) in properties.iter().zip(&mut found) {
                        values.insert(output[*property].as_str().expect("text").to_owned());
                    }
                    let input: ProductIdentityInput =
                        serde_json::from_value(output).expect("identity input");
                    assert_eq!(input.to_core().expect("accepted identity"), identity);
                }
            }
        }
        for (property, values) in properties.iter().zip(found) {
            assert_eq!(
                declared_literals("ExactProductIdentityInput", property),
                values,
                "{property}"
            );
        }
    }
}
