//! Decisions for fetching GNSS products: addresses and redirects, the order of
//! sources, the walk over the candidates of a product, the names of failures, why
//! a center contributes nothing, and the newest issue that several centers have.
//!
//! Nothing here sends a request. The caller fetches and asks these functions at
//! each step; the rules are those of `sidereon_core::acquisition`.

use serde::{Deserialize, Serialize};
use sidereon_core::acquisition::{
    self as core_acquisition, AcquisitionFailure, AcquisitionFailureKind, CandidateAttempt,
    CandidateWalkError, CandidateWalkStep, CenterAbsenceReason, CenterIssueOutcome,
    CommonIssuePlan as CoreCommonIssuePlan, CommonIssueRequirement, CommonIssueStep,
    ProductRequestRefusal, ProductRequestTarget, ProductSourceAction, ProductSourceOutcome,
    ProductSourceSummary, TransportFailureKind, DEFAULT_EXACT_CACHE_LOCK_TIMEOUT,
    DEFAULT_PRODUCT_REQUEST_ATTEMPTS, DEFAULT_PRODUCT_RETRY_WAIT, DEFAULT_PRODUCT_STALL_TIMEOUT,
    DEFAULT_PRODUCT_TOTAL_TIMEOUT, MAX_PRODUCT_REDIRECTS, MAX_PRODUCT_REQUEST_ATTEMPTS,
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
  /** Time after which the download of one address is given up, with all attempts, redirects and waits. */
  totalTimeoutMs: number;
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
    /** Any other failure, such as wrong checksum or content or a refused redirect. */
    | "rejected"
    /** The login failed at a source that takes credentials. */
    | "loginFailed"
    /** The caller's own cache cannot be read, locked or written. */
    | "cacheFailed";

/** Result of a catalog fetch in which no source gave the product. */
export type ProductSourceSummary =
    | { kind: "absent" }
    /** The fetch failed with the error of the attempt at this zero-based position. */
    | { kind: "failed"; attempt: number };

/** Why the attempt at one source gave no product, in the names of the fetch reports. */
export type AcquisitionFailureKind =
    /** HTTP status 401 and no credentials were stated, or the stated ones have no entry for the login host. */
    | "authentication_required"
    /** HTTP status 401 although credentials were stated, or the stated ones could not be read. */
    | "authentication_failed"
    /** HTTP status 403. */
    | "authorization_denied"
    /** The source does not have the product (yet): HTTP status 404 or FTP 550. */
    | "product_not_published"
    /** The source has withdrawn the product or its location: HTTP status 410. */
    | "retired_endpoint"
    /** A redirect was refused. */
    | "redirect_policy_failure"
    /** The address cannot be requested. */
    | "malformed_url"
    /** No usable answer, see `TransportFailureDetail`. */
    | "transport_failure"
    /** The HTTP client of the caller failed or gave no valid answer. */
    | "http_client_failure"
    /** Any other HTTP status from 100 to 599. */
    | "http_status"
    /** The content type is that of a web page and not of a product. */
    | "invalid_content_type"
    /** The body is an error page and not a product. */
    | "error_document"
    /** The body does not have the length that the header states. */
    | "content_length_mismatch"
    /** The archive or the product is larger than the limit of the caller. */
    | "download_size_exceeded"
    /** The bytes do not have the expected checksum. */
    | "checksum_mismatch"
    /** The archive cannot be decompressed. */
    | "decompression_failure"
    /** The content is not the requested product. */
    | "product_validation_failure"
    /** An entry of the cache or a local file cannot be read. */
    | "cache_read_failure"
    /** An entry of the cache cannot be locked or written. */
    | "cache_write_failure"
    /** The cache does not hold the product and network access was not allowed. */
    | "offline_cache_miss"
    /** The catalog has no location for the product at this source. */
    | "unsupported_distribution"
    /** Any other failure. A report states its detail as text. */
    | "unclassified_failure";

/** Why a request got no usable answer: the `detail` of a `"transport_failure"`. */
export type TransportFailureDetail =
    /** No data within the time limit. */
    | "timeout"
    /** The connection could not be made or ended early, or an FTP server gave a reply below 500 that is no success. */
    | "connection"
    /** An FTP server refused for good, with a reply from 500 other than the 550 for a missing file. */
    | "ftp_perm"
    /** The answer had this number, which is no HTTP status from 100 to 599. */
    | `http_${number}`
    /** Any other failure of the transport. */
    | "other";

/** The failure of one attempt. */
export interface AcquisitionFailure {
    kind: AcquisitionFailureKind;
    source: ProductDistributionSource;
    /** HTTP status of the last answer. */
    status?: number | null;
    /** For `"transport_failure"` a `TransportFailureDetail`; without it `"other"`. */
    detail?: string | null;
    /** Address that gave the last answer. */
    url?: string | null;
}

/** One attempt of a walk over candidates, with zero-based positions. */
export interface CandidateAttempt {
    candidate: number;
    source: number;
    /** `"delivered"` if the source gave the product. */
    outcome: ProductSourceOutcome | "delivered";
}

/** What a walk over candidates does next. */
export type CandidateWalkStep =
    /** Ask this source for this candidate. */
    | { kind: "ask"; candidate: number; source: number }
    /**
     * The walk ends with the attempt at this position, which is the result: a
     * rejected one or a failure of the cache that ends it at once, else the first
     * failure, else the first attempt for a candidate that no source carries.
     */
    | { kind: "stopped"; attempt: number }
    /**
     * There is no further candidate. `failure` is the position of the first failed
     * attempt. In a walk without a delivery it is the result, and `null` says that
     * the product is absent.
     */
    | { kind: "exhausted"; failure: number | null };

/** `detail` of a `CandidateWalkError`. */
export type CandidateWalkErrorDetail =
    /** The list of sources is empty. */
    | { kind: "NO_SOURCES" }
    /** The attempt at this zero-based position is not the one the walk asked for. */
    | { kind: "UNEXPECTED_ATTEMPT"; attempt: number };

/**
 * Why one center contributes nothing to a combined product: the name of the
 * failure, or that no candidate was tried. A failure of the caller's own cache
 * ends the fetch and is no reason.
 */
export type CenterAbsenceReason =
    | "no_candidate"
    | "catalog_unavailable"
    | Exclude<AcquisitionFailureKind, "cache_read_failure" | "cache_write_failure">
    /** The name of `"unclassified_failure"` up to version 4.9.0. */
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

/**
 * Result of asking a center for an issue. A failed center leaves the plan. With
 * `candidateWalkStep` over the sources of the center, `"exhausted"` is
 * `"absent"`, also if a source failed, and `"stopped"` is `"failed"`.
 */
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
    total_timeout_ms: f64,
}

/// Attempts, waits and the time limit to use for product requests.
#[wasm_bindgen(js_name = productRequestDefaults, unchecked_return_type = "ProductRequestDefaults")]
pub fn product_request_defaults() -> Result<JsValue, JsValue> {
    let defaults = ProductRequestDefaultsJs {
        attempts: DEFAULT_PRODUCT_REQUEST_ATTEMPTS,
        max_attempts: MAX_PRODUCT_REQUEST_ATTEMPTS,
        retry_wait_ms: milliseconds(DEFAULT_PRODUCT_RETRY_WAIT),
        stall_timeout_ms: milliseconds(DEFAULT_PRODUCT_STALL_TIMEOUT),
        total_timeout_ms: milliseconds(DEFAULT_PRODUCT_TOTAL_TIMEOUT),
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
    LoginFailed,
    CacheFailed,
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
            SourceOutcomeInput::LoginFailed => Self::LoginFailed,
            SourceOutcomeInput::CacheFailed => Self::CacheFailed,
        }
    }
}

fn from_js<T: serde::de::DeserializeOwned>(value: JsValue, name: &str) -> Result<T, JsValue> {
    crate::decode::from_value(value)
        .map_err(|error| type_error(&format!("invalid {name}: {error}")))
}

/// Decide whether a catalog fetch asks its next source: `"continue"` or
/// `"stop"`. Only `"rejected"`, `"loginFailed"` and `"cacheFailed"` stop the list.
/// This is the rule for one exact product; `candidateWalkStep` has the one for a
/// walk over several candidates, in which `"loginFailed"` and `"rejected"` do not
/// always end the walk.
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
/// The first attempt that stops the list decides, else the first unavailable one,
/// else the first retired one. Without any of these the product is absent if at
/// least one source that carries it was asked. If no source carries it, the first attempt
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

fn failure_kind(kind: &str) -> Result<AcquisitionFailureKind, JsValue> {
    AcquisitionFailureKind::from_code(kind).ok_or_else(|| type_error("unknown failure kind"))
}

/// Every name of a failure, in the order of `AcquisitionFailureKind`.
#[wasm_bindgen(js_name = acquisitionFailureKinds, unchecked_return_type = "AcquisitionFailureKind[]")]
pub fn acquisition_failure_kinds() -> Vec<String> {
    AcquisitionFailureKind::ALL
        .iter()
        .map(|kind| kind.code().to_owned())
        .collect()
}

/// The failure that a final HTTP status is, or `null` for 200 to 299.
///
/// `credentialsStated` says whether the caller stated credentials. A status from
/// 300 to 399 is final only if its redirect was refused. `status` is a
/// whole number from 0, and anything else throws. A number below 100 or above 599
/// is no HTTP status and gives `"transport_failure"` with the detail
/// `"http_<number>"`.
#[wasm_bindgen(
    js_name = acquisitionFailureFromStatus,
    unchecked_return_type = "{ kind: AcquisitionFailureKind; detail: TransportFailureDetail | null } | null"
)]
pub fn acquisition_failure_from_status(
    status: f64,
    #[wasm_bindgen(js_name = credentialsStated)] credentials_stated: bool,
) -> Result<JsValue, JsValue> {
    let status = index_arg(status, "status")?;
    let kind = match u16::try_from(status) {
        Ok(status) => match AcquisitionFailureKind::from_status(status, credentials_stated) {
            Some(kind) => kind,
            None => return Ok(JsValue::NULL),
        },
        Err(_) => AcquisitionFailureKind::Transport,
    };
    let number = i64::try_from(status).map_err(|_| type_error("status is too large"))?;
    let detail = (kind == AcquisitionFailureKind::Transport)
        .then(|| TransportFailureKind::InvalidStatus(number).code());
    to_plain_js(
        &serde_json::json!({ "kind": kind.code(), "detail": detail }),
        "the failure",
    )
}

#[derive(Deserialize)]
struct FailureInput {
    kind: String,
    source: String,
    #[serde(default)]
    status: Option<u16>,
    #[serde(default)]
    detail: Option<String>,
    #[serde(default)]
    url: Option<String>,
}

/// How a failed attempt counts for the next source and the next candidate.
///
/// `"loginFailed"` is every failure of the login of a source that takes
/// credentials, which is `"nasa_cddis"`: HTTP status 401 or 403, missing or
/// unreadable credentials, and a web page from the login host in the place of the
/// product. The status 401 or 403 of any other source is `"rejected"`. A failure of
/// the own cache is `"cacheFailed"`.
#[wasm_bindgen(js_name = acquisitionFailureOutcome, unchecked_return_type = "ProductSourceOutcome")]
pub fn acquisition_failure_outcome(
    #[wasm_bindgen(unchecked_param_type = "AcquisitionFailure")] failure: JsValue,
) -> Result<String, JsValue> {
    let input: FailureInput = from_js(failure, "failure")?;
    let kind = failure_kind(&input.kind)?;
    let transport = match (kind, &input.detail) {
        (AcquisitionFailureKind::Transport, Some(detail)) => Some(
            TransportFailureKind::from_code(detail)
                .ok_or_else(|| type_error("unknown detail of a transport failure"))?,
        ),
        _ => None,
    };
    let outcome = AcquisitionFailure::new(kind, distribution_source(&input.source)?)
        .with_status(input.status)
        .with_transport(transport)
        .with_url(input.url.as_deref())
        .outcome();
    let outcome = match outcome {
        ProductSourceOutcome::NotPublished => "notPublished",
        ProductSourceOutcome::OfflineMiss => "offlineMiss",
        ProductSourceOutcome::Retired => "retired",
        ProductSourceOutcome::NotCarried => "notCarried",
        ProductSourceOutcome::Unavailable => "unavailable",
        ProductSourceOutcome::Rejected => "rejected",
        ProductSourceOutcome::LoginFailed => "loginFailed",
        ProductSourceOutcome::CacheFailed => "cacheFailed",
        _ => return Err(engine_error("unknown source outcome")),
    };
    Ok(outcome.to_owned())
}

/// Whether the cause of a failure is on the caller's own host: the cache cannot
/// be read, locked or written. Such a failure ends the whole fetch and is never
/// recorded as the absence of a center.
#[wasm_bindgen(js_name = acquisitionFailureIsOwnHost)]
pub fn acquisition_failure_is_own_host(
    #[wasm_bindgen(unchecked_param_type = "AcquisitionFailureKind")] kind: &str,
) -> Result<bool, JsValue> {
    Ok(failure_kind(kind)?.is_own_host())
}

#[derive(Deserialize)]
struct AttemptInput {
    candidate: usize,
    source: usize,
    outcome: AttemptOutcomeInput,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
enum AttemptOutcomeInput {
    NotPublished,
    OfflineMiss,
    Retired,
    NotCarried,
    Unavailable,
    Rejected,
    LoginFailed,
    CacheFailed,
    Delivered,
}

impl From<AttemptInput> for CandidateAttempt {
    fn from(attempt: AttemptInput) -> Self {
        let AttemptInput {
            candidate,
            source,
            outcome,
        } = attempt;
        let outcome = match outcome {
            AttemptOutcomeInput::Delivered => return Self::delivered(candidate, source),
            AttemptOutcomeInput::NotPublished => ProductSourceOutcome::NotPublished,
            AttemptOutcomeInput::OfflineMiss => ProductSourceOutcome::OfflineMiss,
            AttemptOutcomeInput::Retired => ProductSourceOutcome::Retired,
            AttemptOutcomeInput::NotCarried => ProductSourceOutcome::NotCarried,
            AttemptOutcomeInput::Unavailable => ProductSourceOutcome::Unavailable,
            AttemptOutcomeInput::Rejected => ProductSourceOutcome::Rejected,
            AttemptOutcomeInput::LoginFailed => ProductSourceOutcome::LoginFailed,
            AttemptOutcomeInput::CacheFailed => ProductSourceOutcome::CacheFailed,
        };
        Self::failed(candidate, source, outcome)
    }
}

/// The next step of a walk over candidates, such as the issues of an
/// ultra-rapid center from the newest to the oldest.
///
/// `candidates` and `sources` are their numbers. The caller repeats two actions:
/// get the step, and for `"ask"` ask that source and add the outcome to
/// `attempts`. A walk ends with the first product: the caller has it and does not
/// call this function again, because no step says that the product is there. Without
/// a product it ends with another step.
///
/// The rule:
///
/// - The sources are asked for a candidate in their order. If an archive answers
///   that it does not have the candidate and no source gives it, the walk goes on
///   to the next candidate, also if another source failed. An older product is
///   then returned, and the failure stands in the attempts of the report.
/// - A source that failed with its login or was unavailable (timeout, no
///   connection, HTTP status 408, 429 or 5xx) is not asked again in the walk of
///   this center. The walk of another center asks it again. No entry says so for
///   the later candidates. For them the source counts as failed.
/// - If no archive answers that it does not have the candidate, the walk ends.
///   This includes the failure of an only source and a candidate that no source
///   carries. Without network access the walk goes on if the cache lacks the
///   candidate and no source failed.
/// - A rejected attempt is a wrong checksum or content, a refused redirect, a final
///   refusal of an FTP server, or any other HTTP status except 410. No further
///   source is asked for that candidate. If an earlier source answered that it does
///   not have the candidate, the walk goes on to the next one and asks this source
///   again there. Without network access it also does if the cache lacks the
///   candidate for an earlier source and none before failed. Otherwise the walk ends
///   at once, with this failure as its result.
/// - A cache that cannot be read or written always ends the walk at once and is its
///   result.
/// - Otherwise, if no candidate gives a product, the result is the first failure.
///   The product is absent only if no source failed.
///
/// A fetch of one exact product does not walk, see `catalogSourceAction`.
///
/// Only the search for a common issue goes on after a product. There
/// `CommonIssuePlan` names one issue after the other, and `candidates` grows with
/// each. The attempts of the earlier issues of the center stay in the list, and an
/// issue that a source gave ends with the outcome `"delivered"`. With such an
/// attempt `"exhausted"` says nothing about a missing product, only that the plan has
/// to name the next issue.
///
/// Attempts that the walk did not ask for, or an empty source list, throw a
/// `CandidateWalkError` with a `CandidateWalkErrorDetail`.
#[wasm_bindgen(js_name = candidateWalkStep, unchecked_return_type = "CandidateWalkStep")]
pub fn candidate_walk_step(
    candidates: f64,
    sources: f64,
    #[wasm_bindgen(unchecked_param_type = "CandidateAttempt[]")] attempts: JsValue,
) -> Result<JsValue, JsValue> {
    let candidates = index_arg(candidates, "candidates")?;
    let sources = index_arg(sources, "sources")?;
    let attempts: Vec<AttemptInput> = from_js(attempts, "attempts")?;
    let attempts: Vec<CandidateAttempt> = attempts.into_iter().map(Into::into).collect();
    let step =
        core_acquisition::candidate_walk_step(candidates, sources, &attempts).map_err(|error| {
            let kind = upper_snake_variant(&error);
            let detail = match error {
                CandidateWalkError::UnexpectedAttempt { attempt } => {
                    serde_json::json!({ "kind": kind, "attempt": attempt })
                }
                _ => serde_json::json!({ "kind": kind }),
            };
            typed_error("CandidateWalkError", &error.to_string(), detail)
        })?;
    let step = match step {
        CandidateWalkStep::Ask { candidate, source } => {
            serde_json::json!({ "kind": "ask", "candidate": candidate, "source": source })
        }
        CandidateWalkStep::Stopped { attempt } => {
            serde_json::json!({ "kind": "stopped", "attempt": attempt })
        }
        CandidateWalkStep::Exhausted { failure } => {
            serde_json::json!({ "kind": "exhausted", "failure": failure })
        }
        _ => return Err(engine_error("unknown step of a walk")),
    };
    to_plain_js(&step, "the step of the walk")
}

/// Whether a center with this reason failed, as opposed to not having the
/// product.
#[wasm_bindgen(js_name = centerAbsenceIsFailure)]
pub fn center_absence_is_failure(
    #[wasm_bindgen(unchecked_param_type = "CenterAbsenceReason")] reason: &str,
) -> Result<bool, JsValue> {
    CenterAbsenceReason::from_code(reason)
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

#[cfg(test)]
mod declared_type_tests {
    use super::*;
    use std::collections::BTreeSet;

    /// The literals of a union in the TypeScript declarations.
    fn declared(name: &str) -> BTreeSet<&'static str> {
        // The macro takes the constant with the declarations, so read the source.
        let source = include_str!("acquisition.rs");
        let start = source
            .find(&format!("export type {name} ="))
            .expect("declared type");
        let body = &source[start..];
        body[..body.find(";\n").expect("end of type")]
            .lines()
            .filter_map(|line| line.trim().strip_prefix("| \""))
            .map(|rest| rest.split_once('"').expect("literal").0)
            .collect()
    }

    /// A failure or a reason that the engine adds fails here.
    #[test]
    fn declared_failures_and_reasons_are_those_of_the_engine() {
        let kinds: BTreeSet<_> = AcquisitionFailureKind::ALL
            .iter()
            .map(|kind| kind.code())
            .collect();
        assert_eq!(declared("AcquisitionFailureKind"), kinds);

        let mut reasons = declared("CenterAbsenceReason");
        assert!(reasons.remove("unclassified"));
        reasons.extend(
            AcquisitionFailureKind::ALL
                .iter()
                .filter(|kind| !kind.is_own_host())
                .map(|kind| kind.code()),
        );
        let known: BTreeSet<_> = CenterAbsenceReason::ALL
            .iter()
            .map(|reason| reason.code())
            .collect();
        assert_eq!(reasons, known);

        let details = declared("TransportFailureDetail");
        assert_eq!(details.len(), 4);
        for detail in details {
            assert!(
                TransportFailureKind::from_code(detail).is_some(),
                "{detail}"
            );
        }
    }
}
