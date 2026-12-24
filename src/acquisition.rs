//! Decisions for fetching GNSS products: addresses and redirects, the order of
//! sources, why a center contributes nothing, and the newest issue that
//! several centers have.
//!
//! Nothing here sends a request. The caller fetches and asks these functions at
//! each step; the rules are those of `sidereon_core::acquisition`.

use serde::{Deserialize, Serialize};
use sidereon_core::acquisition::{
    self as core_acquisition, CenterAbsenceReason, CenterIssueOutcome,
    CommonIssuePlan as CoreCommonIssuePlan, CommonIssueRequirement, CommonIssueStep,
    ProductRequestRefusal, ProductRequestTarget, ProductSourceAction, ProductSourceOutcome,
    ProductSourceSummary, DEFAULT_EXACT_CACHE_LOCK_TIMEOUT, DEFAULT_PRODUCT_REQUEST_ATTEMPTS,
    DEFAULT_PRODUCT_RETRY_WAIT, DEFAULT_PRODUCT_STALL_TIMEOUT, MAX_PRODUCT_REDIRECTS,
    MAX_PRODUCT_REQUEST_ATTEMPTS,
};
use sidereon_core::data::{ProductDate, UltraIssue};
use sidereon_core::exact_cache::ExactCacheSingleFlightOptions;
use wasm_bindgen::prelude::*;

use crate::data_distribution::{analysis_center, distribution_source, product_datetime_before};
use crate::error::{engine_error, index_arg, to_plain_js, type_error, typed_error};
use crate::label::upper_snake_variant;

#[wasm_bindgen(typescript_custom_section)]
const TYPES: &'static str = r#"
/** Attempts, waits and time limits for product requests, in milliseconds where the name says so. */
export interface ProductRequestDefaults {
  /** Requests to one address, the first included. */
  attempts: number;
  /** Largest number of attempts a caller should allow. */
  maxAttempts: number;
  /** Wait before the second attempt. It doubles before each later one. */
  retryWaitMs: number;
  /** Time without data after which a request is given up. */
  stallTimeoutMs: number;
}

/** Times of the exact product cache, in milliseconds. */
export interface ExactCacheDefaults {
  /** Wait for the lock of an entry, whose holder may be downloading the product. */
  lockTimeoutMs: number;
  pollIntervalMs: number;
  heartbeatIntervalMs: number;
  livenessTimeoutMs: number;
  waitTimeoutMs: number;
}

/** Code of a product source: the archive of the center, NASA CDDIS, or a source without an address. */
export type ProductDistributionSource = "direct" | "nasa_cddis" | "local_file" | "in_memory";

/**
 * Credentials that a request may carry. Build the headers of every request anew
 * from this value and carry nothing over a redirect.
 *
 * "earthdata_archive": a bearer token, never a user name and password.
 * "earthdata_login": a bearer token, or without one the user name and password.
 */
export type ProductCredentialScope = "none" | "earthdata_archive" | "earthdata_login";

/** A checked address. Send the request to exactly `url`; its scheme is always https. */
export interface ProductRequestTarget {
    url: string;
    host: string;
    credentials: ProductCredentialScope;
    /** Whether the redirect named http and was changed to https. */
    upgradedFromHttp: boolean;
}

/** `detail` of a `ProductRequestRefusalError`. No part of the address is in the error. */
export interface ProductRequestRefusalDetail {
    kind:
        | "MALFORMED_URL"
        | "UNSUPPORTED_SCHEME"
        | "INSECURE_SCHEME"
        | "USER_INFO"
        | "PORT"
        | "HOST"
        | "TOO_MANY_REDIRECTS";
}

/** How the attempt at one source of a catalog fetch ended without a product. */
export type ProductSourceOutcome =
    /** The source does not have the product (yet). */
    | "notPublished"
    /** The cache does not hold the product and network access was not allowed. */
    | "offlineMiss"
    /** The source has withdrawn the product or its location for good. */
    | "retired"
    /** The catalog has no location for the product at this source. */
    | "notCarried"
    /** Timeout, connection failure, or HTTP status 408, 429 or 5xx. */
    | "unavailable"
    /** Wrong checksum or content, failed login, refused redirect or failed cache write. */
    | "rejected";

/** Result of a catalog fetch in which no source gave the product. */
export type ProductSourceSummary =
    | { kind: "absent" }
    /** The fetch failed with the error of the attempt at this zero-based position. */
    | { kind: "failed"; attempt: number };

/** Why one center contributes nothing to a combined product. */
export type CenterAbsenceReason =
    | "no_candidate"
    | "catalog_unavailable"
    | "offline_cache_miss"
    | "product_not_published"
    | "checksum_mismatch"
    | "http_status"
    | "unclassified";

/**
 * An issue of a center whose catalog entry lists issues, the ultra-rapid centers
 * and `wum_nrt`: its UTC date and `HHMM` time.
 */
export interface UltraIssue {
    year: number;
    month: number;
    day: number;
    issue: string;
}

/** Ask this center for this issue and record the outcome. */
export interface CommonIssueProbe extends UltraIssue {
    kind: "probe";
    center: string;
}

export type CommonIssueStep =
    | CommonIssueProbe
    /** The issue meets the requirement; `available` names the centers that have it. */
    | (UltraIssue & { kind: "selected"; available: string[] })
    /** No issue can meet the requirement. */
    | { kind: "exhausted" };

/** Result of asking a center for an issue. A failed center leaves the plan. */
export type CenterIssueOutcome = "available" | "absent" | "failed";

/** `detail` of a `CommonIssueError`. */
export interface CommonIssueErrorDetail {
    kind: "NO_ISSUE_CENTERS" | "INVALID_REQUIREMENT" | "UNEXPECTED_OUTCOME" | "CATALOG";
}
"#;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ProductRequestDefaultsJs {
    attempts: u8,
    max_attempts: u8,
    retry_wait_ms: f64,
    stall_timeout_ms: f64,
}

/// Attempts, waits and the time limit to use for product requests.
#[wasm_bindgen(js_name = productRequestDefaults, unchecked_return_type = "ProductRequestDefaults")]
pub fn product_request_defaults() -> Result<JsValue, JsValue> {
    let defaults = ProductRequestDefaultsJs {
        attempts: DEFAULT_PRODUCT_REQUEST_ATTEMPTS,
        max_attempts: MAX_PRODUCT_REQUEST_ATTEMPTS,
        retry_wait_ms: milliseconds(DEFAULT_PRODUCT_RETRY_WAIT),
        stall_timeout_ms: milliseconds(DEFAULT_PRODUCT_STALL_TIMEOUT),
    };
    to_plain_js(&defaults, "product request defaults")
}

/// Whether another request to the same address may succeed after the HTTP
/// status `status`: 408, 429 and 500 to 599.
#[wasm_bindgen(js_name = isRetryableProductStatus)]
pub fn is_retryable_product_status(status: f64) -> Result<bool, JsValue> {
    let status = index_arg(status, "status")?;
    Ok(u16::try_from(status).is_ok_and(core_acquisition::is_retryable_product_status))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ExactCacheDefaultsJs {
    lock_timeout_ms: f64,
    poll_interval_ms: f64,
    heartbeat_interval_ms: f64,
    liveness_timeout_ms: f64,
    wait_timeout_ms: f64,
}

/// Times that the exact product cache uses where none is stated.
#[wasm_bindgen(js_name = exactCacheDefaults, unchecked_return_type = "ExactCacheDefaults")]
pub fn exact_cache_defaults() -> Result<JsValue, JsValue> {
    let options = ExactCacheSingleFlightOptions::default();
    let defaults = ExactCacheDefaultsJs {
        lock_timeout_ms: milliseconds(DEFAULT_EXACT_CACHE_LOCK_TIMEOUT),
        poll_interval_ms: milliseconds(options.poll_interval),
        heartbeat_interval_ms: milliseconds(options.heartbeat_interval),
        liveness_timeout_ms: milliseconds(options.liveness_timeout),
        wait_timeout_ms: milliseconds(options.wait_timeout),
    };
    to_plain_js(&defaults, "exact cache defaults")
}

fn milliseconds(duration: core::time::Duration) -> f64 {
    duration.as_secs_f64() * 1.0e3
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TargetJs {
    url: String,
    host: String,
    credentials: &'static str,
    upgraded_from_http: bool,
}

fn target_to_js(
    result: Result<ProductRequestTarget, ProductRequestRefusal>,
) -> Result<JsValue, JsValue> {
    let target = result.map_err(|refusal| {
        typed_error(
            "ProductRequestRefusalError",
            &refusal.to_string(),
            serde_json::json!({ "kind": upper_snake_variant(&refusal) }),
        )
    })?;
    to_plain_js(
        &TargetJs {
            url: target.url,
            host: target.host,
            credentials: target.credentials.code(),
            upgraded_from_http: target.upgraded_from_http,
        },
        "the request target",
    )
}

/// Number of redirects that are followed for one product request.
#[wasm_bindgen(js_name = maxProductRedirects)]
pub fn max_product_redirects() -> u8 {
    MAX_PRODUCT_REDIRECTS
}

/// Check the first address of a product request.
///
/// `http` is refused. `"nasa_cddis"` allows exactly the CDDIS archive and
/// Earthdata Login hosts on port 443. `"direct"` allows the other cataloged
/// hosts and never gives credentials. An `ftp` address is refused, and the
/// sources without an address refuse every host. A refusal throws a
/// `ProductRequestRefusalError` with a `ProductRequestRefusalDetail`.
#[wasm_bindgen(js_name = productRequestTarget, unchecked_return_type = "ProductRequestTarget")]
pub fn product_request_target(
    #[wasm_bindgen(unchecked_param_type = "ProductDistributionSource")] source: &str,
    url: &str,
) -> Result<JsValue, JsValue> {
    target_to_js(core_acquisition::product_request_target(
        distribution_source(source)?,
        url,
    ))
}

/// Check the `Location` of a redirect and return the address to request next.
///
/// `current` is the `url` that answered with the redirect. `location` is the
/// header value, which may be relative, or `null` when the header is missing.
/// `redirectsFollowed` counts the redirects followed before this one.
///
/// For `"nasa_cddis"` a redirect to `http` on one of its two hosts, with no port
/// or port 80, becomes the same address over `https`. Every other `http`
/// redirect is refused. A direct source may redirect within its own host and
/// from AIUB's web host to its download host and object store.
#[wasm_bindgen(js_name = resolveProductRedirect, unchecked_return_type = "ProductRequestTarget")]
pub fn resolve_product_redirect(
    #[wasm_bindgen(unchecked_param_type = "ProductDistributionSource")] source: &str,
    current: &str,
    location: Option<String>,
    redirects_followed: f64,
) -> Result<JsValue, JsValue> {
    // Every count from the limit on is refused in the same way.
    let followed = index_arg(redirects_followed, "redirectsFollowed")?;
    let followed = u8::try_from(followed).unwrap_or(u8::MAX);
    target_to_js(core_acquisition::resolve_product_redirect(
        distribution_source(source)?,
        current,
        location.as_deref().unwrap_or_default(),
        followed,
    ))
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
enum SourceOutcomeInput {
    NotPublished,
    OfflineMiss,
    Retired,
    NotCarried,
    Unavailable,
    Rejected,
}

impl From<SourceOutcomeInput> for ProductSourceOutcome {
    fn from(outcome: SourceOutcomeInput) -> Self {
        match outcome {
            SourceOutcomeInput::NotPublished => Self::NotPublished,
            SourceOutcomeInput::OfflineMiss => Self::OfflineMiss,
            SourceOutcomeInput::Retired => Self::Retired,
            SourceOutcomeInput::NotCarried => Self::NotCarried,
            SourceOutcomeInput::Unavailable => Self::Unavailable,
            SourceOutcomeInput::Rejected => Self::Rejected,
        }
    }
}

fn from_js<T: serde::de::DeserializeOwned>(value: JsValue, name: &str) -> Result<T, JsValue> {
    crate::decode::from_value(value)
        .map_err(|error| type_error(&format!("invalid {name}: {error}")))
}

/// Decide whether a catalog fetch asks its next source: `"continue"` or
/// `"stop"`. Only `"rejected"` stops the list.
#[wasm_bindgen(js_name = catalogSourceAction, unchecked_return_type = "\"continue\" | \"stop\"")]
pub fn catalog_source_action(
    #[wasm_bindgen(unchecked_param_type = "ProductSourceOutcome")] outcome: JsValue,
) -> Result<String, JsValue> {
    let outcome: SourceOutcomeInput = from_js(outcome, "source outcome")?;
    match core_acquisition::catalog_source_action(outcome.into()) {
        ProductSourceAction::Continue => Ok("continue".to_owned()),
        ProductSourceAction::Stop => Ok("stop".to_owned()),
        _ => Err(engine_error("unknown source action")),
    }
}

/// Summarize the attempts of a catalog fetch that ended without a product, in
/// the order of its sources.
///
/// The first rejected attempt decides, else the first unavailable one, else the
/// first retired one. Without any of these the product is absent if at least one
/// source that carries it was asked. If no source carries it, the first attempt
/// is the failure. An empty list gives `null`.
#[wasm_bindgen(js_name = summarizeCatalogSources, unchecked_return_type = "ProductSourceSummary | null")]
pub fn summarize_catalog_sources(
    #[wasm_bindgen(unchecked_param_type = "ProductSourceOutcome[]")] outcomes: JsValue,
) -> Result<JsValue, JsValue> {
    let outcomes: Vec<SourceOutcomeInput> = from_js(outcomes, "source outcomes")?;
    let outcomes: Vec<ProductSourceOutcome> = outcomes.into_iter().map(Into::into).collect();
    let summary = match core_acquisition::summarize_catalog_sources(&outcomes) {
        None => return Ok(JsValue::NULL),
        Some(ProductSourceSummary::Absent) => serde_json::json!({ "kind": "absent" }),
        Some(ProductSourceSummary::Failed { attempt }) => {
            serde_json::json!({ "kind": "failed", "attempt": attempt })
        }
        Some(_) => return Err(engine_error("unknown source summary")),
    };
    to_plain_js(&summary, "the source summary")
}

/// Whether a center with this reason failed, as opposed to not having the
/// product.
#[wasm_bindgen(js_name = centerAbsenceIsFailure)]
pub fn center_absence_is_failure(
    #[wasm_bindgen(unchecked_param_type = "CenterAbsenceReason")] reason: &str,
) -> Result<bool, JsValue> {
    [
        CenterAbsenceReason::NoCandidate,
        CenterAbsenceReason::CatalogUnavailable,
        CenterAbsenceReason::OfflineCacheMiss,
        CenterAbsenceReason::ProductNotPublished,
        CenterAbsenceReason::ChecksumMismatch,
        CenterAbsenceReason::HttpStatus,
        CenterAbsenceReason::Unclassified,
    ]
    .into_iter()
    .find(|known| known.code() == reason)
    .map(CenterAbsenceReason::is_failure)
    .ok_or_else(|| type_error("unknown center absence reason"))
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum StepJs {
    Probe {
        center: &'static str,
        #[serde(flatten)]
        issue: IssueJs,
    },
    Selected {
        #[serde(flatten)]
        issue: IssueJs,
        available: Vec<&'static str>,
    },
    Exhausted,
}

#[derive(Serialize)]
struct IssueJs {
    year: i32,
    month: u8,
    day: u8,
    issue: String,
}

impl From<UltraIssue> for IssueJs {
    fn from(issue: UltraIssue) -> Self {
        Self {
            year: issue.date.year,
            month: issue.date.month,
            day: issue.date.day,
            issue: issue.issue,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename(deserialize = "record"))]
struct ProbeInput {
    center: String,
    year: i32,
    month: u8,
    day: u8,
    issue: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum IssueOutcomeInput {
    Available,
    Absent,
    Failed,
}

fn common_issue_error(error: core_acquisition::CommonIssueError) -> JsValue {
    let kind = match &error {
        core_acquisition::CommonIssueError::Catalog(_) => "CATALOG".into(),
        other => upper_snake_variant(other),
    };
    typed_error(
        "CommonIssueError",
        &error.to_string(),
        serde_json::json!({ "kind": kind }),
    )
}

/// Search for the newest issue that enough centers have.
///
/// Every center whose catalog entry lists issues takes part: the ultra-rapid
/// centers `igs_ult`, `cod_ult`, `esa_ult` and `gfz_ult`, and the near-real-time
/// center `wum_nrt` with its hourly issues.
///
/// `step()` names the next center and issue. Fetch that product, through a cache
/// if there is one, and report the outcome with `record`, until the step is
/// `"selected"` or `"exhausted"`.
///
/// Issues are the cataloged ones of the target day and the day before, at or
/// before the target time, newest first. An issue that a center does not catalog
/// is absent there without being asked for. A center without the selected issue
/// is absent; it never contributes an older one. A failed center leaves the
/// plan, and `"all"` then means all remaining centers. Centers without separate
/// issues, such as final product lines, are not part of the plan.
///
/// `cod_ult` catalogs only issue `0000`, so with it `"all"` can only select a
/// `0000` issue. The same issue does not mean the same sampling: today the
/// default is 15 minutes for IGS and 5 minutes for the other centers.
#[wasm_bindgen]
pub struct CommonIssuePlan {
    inner: CoreCommonIssuePlan,
}

#[wasm_bindgen]
impl CommonIssuePlan {
    /// Plan the search for a UTC target time. `requirement` is `"all"` or the
    /// number of centers that must have the issue. A target between two seconds
    /// counts as the earlier one.
    #[wasm_bindgen(constructor)]
    pub fn new(
        centers: Vec<String>,
        target: &js_sys::Date,
        #[wasm_bindgen(unchecked_param_type = "\"all\" | number")] requirement: JsValue,
    ) -> Result<CommonIssuePlan, JsValue> {
        let centers = centers
            .iter()
            .map(|center| analysis_center(center))
            .collect::<Result<Vec<_>, _>>()?;
        let requirement = if requirement.as_string().as_deref() == Some("all") {
            CommonIssueRequirement::All
        } else {
            let count = requirement
                .as_f64()
                .ok_or_else(|| type_error("requirement must be \"all\" or a number of centers"))?;
            CommonIssueRequirement::AtLeast(index_arg(count, "requirement")?)
        };
        CoreCommonIssuePlan::new(&centers, product_datetime_before(target)?, requirement)
            .map(|inner| Self { inner })
            .map_err(common_issue_error)
    }

    /// The next step for the outcomes recorded so far.
    #[wasm_bindgen(unchecked_return_type = "CommonIssueStep")]
    pub fn step(&self) -> Result<JsValue, JsValue> {
        let step = match self.inner.step() {
            CommonIssueStep::Probe { center, issue } => StepJs::Probe {
                center: center.code(),
                issue: issue.into(),
            },
            CommonIssueStep::Selected { issue, available } => StepJs::Selected {
                issue: issue.into(),
                available: available.iter().map(|center| center.code()).collect(),
            },
            CommonIssueStep::Exhausted => StepJs::Exhausted,
            _ => return Err(engine_error("unknown common-issue step")),
        };
        to_plain_js(&step, "the common-issue step")
    }

    /// Record the outcome of the current `"probe"` step. Any other center or
    /// issue, and any outcome after the search has ended, throws a
    /// `CommonIssueError` and changes nothing.
    pub fn record(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "CommonIssueProbe")] probe: JsValue,
        #[wasm_bindgen(unchecked_param_type = "CenterIssueOutcome")] outcome: JsValue,
    ) -> Result<(), JsValue> {
        let probe: ProbeInput = from_js(probe, "common-issue probe")?;
        let outcome = match from_js(outcome, "issue outcome")? {
            IssueOutcomeInput::Available => CenterIssueOutcome::Available,
            IssueOutcomeInput::Absent => CenterIssueOutcome::Absent,
            IssueOutcomeInput::Failed => CenterIssueOutcome::Failed,
        };
        let date = ProductDate::new(probe.year, probe.month, probe.day).map_err(engine_error)?;
        let issue = UltraIssue::new(date, &probe.issue).map_err(engine_error)?;
        self.inner
            .record(analysis_center(&probe.center)?, &issue, outcome)
            .map_err(common_issue_error)
    }
}
