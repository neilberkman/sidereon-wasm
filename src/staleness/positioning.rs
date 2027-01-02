use super::*;
use crate::ephemeris_source::{AnySource, EphemerisSource};
use crate::error::{reject_unused, stated};
use crate::ionex::{slant_delay_at_rtklib_epoch_deg, slant_delay_deg, Ionex};
use crate::positioning_error::{
    fallback_detail, positioning_error, spp_detail, PositioningErrorDetail,
};
use crate::rinex_clock::ClockInstant;
use crate::rinex_nav::BroadcastEphemeris;
use crate::spp::{self, SppSolution};
use sidereon_core::astro::time::{Instant, TimeScale};
use sidereon_core::positioning::{
    solve_with_fallback_with_options as core_solve_with_fallback_with_options, BroadcastReason,
    FallbackOptions, FallbackPolicyError, FixSource, NequickGArithmeticSource, SolveInputs,
    SolvePolicy, DEFAULT_WITH_GEODETIC,
};
use sidereon_core::staleness::{
    select_ionex, select_ionex_over_range, IonexSelection as CoreIonexSelection,
};

/// A thrown `PositioningError` for a fallback failure: `detail.kind` names the
/// path that failed (`"PRECISE_SOLVE_FAILED"` / `"BROADCAST_SOLVE_FAILED"`) and
/// `detail.cause` carries that solve's own failure.
fn fallback_error(error: &FallbackPolicyError) -> JsValue {
    positioning_error(&fallback_detail(error))
}

// --- IONEX selection --------------------------------------------------------

/// A staleness-selected IONEX product plus its [`StalenessMetadata`]. The inner
/// product is the present product for an exact selection or a diurnal-shifted
/// copy for a degraded one; either way `slantDelay` evaluates the standard slant
/// delay on it.
#[wasm_bindgen]
pub struct IonexSelection {
    inner: sidereon_core::atmosphere::Ionex,
    metadata: StalenessMetadata,
}

#[wasm_bindgen]
impl IonexSelection {
    /// The staleness metadata as a plain object (see `StalenessMetadataJs`).
    #[wasm_bindgen(getter, unchecked_return_type = "StalenessMetadata")]
    pub fn metadata(&self) -> JsValue {
        metadata_to_js(self.metadata)
    }

    /// The usable IONEX product as a standalone [`Ionex`] handle: the present
    /// product for an exact selection, or the diurnal-shifted copy.
    #[wasm_bindgen(getter)]
    pub fn ionex(&self) -> Ionex {
        Ionex {
            inner: self.inner.clone(),
        }
    }

    /// Slant ionospheric group delay, positive metres, from the selected product.
    /// Same degree-valued geometry as `Ionex.slantDelay`; for an exact
    /// selection the result is bit-for-bit identical to evaluating the caller's
    /// product directly.
    #[wasm_bindgen(js_name = slantDelay)]
    #[allow(clippy::too_many_arguments)]
    pub fn slant_delay(
        &self,
        lat_deg: f64,
        lon_deg: f64,
        azimuth_deg: f64,
        elevation_deg: f64,
        epoch_j2000_s: f64,
        frequency_hz: f64,
        height_m: Option<f64>,
    ) -> Result<f64, JsValue> {
        slant_delay_deg(
            &self.inner,
            lat_deg,
            lon_deg,
            azimuth_deg,
            elevation_deg,
            epoch_j2000_s,
            frequency_hz,
            height_m,
        )
    }

    /// Slant ionospheric group delay, positive metres, at a UTC `RtklibEpoch`.
    #[wasm_bindgen(js_name = slantDelayAtRtklibEpoch)]
    #[allow(clippy::too_many_arguments)]
    pub fn slant_delay_at_rtklib_epoch(
        &self,
        lat_deg: f64,
        lon_deg: f64,
        azimuth_deg: f64,
        elevation_deg: f64,
        epoch: &crate::frames::RtklibEpoch,
        frequency_hz: f64,
        height_m: Option<f64>,
    ) -> Result<f64, JsValue> {
        slant_delay_at_rtklib_epoch_deg(
            &self.inner,
            lat_deg,
            lon_deg,
            azimuth_deg,
            elevation_deg,
            epoch.0,
            frequency_hz,
            height_m,
        )
    }
}

/// Select an IONEX product usable at `requestedEpochJ2000S`, seconds past J2000 in UTC, degrading to a
/// diurnal-shifted prior product within `policy`.
///
/// `products` is a JS array of parsed [`Ionex`] handles, which the caller frees. `policy` is
/// optional (`{ maxStalenessS }` or `{ maxStalenessDays }`, default 3 days).
/// Throws a typed selection `Error` when no product fits the request and cap.
#[wasm_bindgen(js_name = selectIonex)]
pub fn select_ionex_js(
    products: Vec<Ionex>,
    requested_epoch_j2000_s: f64,
    #[wasm_bindgen(unchecked_optional_param_type = "StalenessPolicyInput | null")] policy: JsValue,
) -> Result<IonexSelection, JsValue> {
    require_finite(requested_epoch_j2000_s, "requestedEpochJ2000S")?;
    let policy = parse_policy(policy)?;
    let core: Vec<_> = products.into_iter().map(|p| p.inner).collect();
    let requested = utc_instant(requested_epoch_j2000_s)?;
    ionex_selection(select_ionex(&core, requested, policy))
}

/// As `selectIonex`, at an instant in any time scale.
#[wasm_bindgen(js_name = selectIonexAtInstant)]
pub fn select_ionex_at_instant(
    products: Vec<Ionex>,
    requested: &ClockInstant,
    #[wasm_bindgen(unchecked_optional_param_type = "StalenessPolicyInput | null")] policy: JsValue,
) -> Result<IonexSelection, JsValue> {
    let policy = parse_policy(policy)?;
    let core: Vec<_> = products.into_iter().map(|p| p.inner).collect();
    ionex_selection(select_ionex(&core, requested.0, policy))
}

/// As `selectIonexOverRange`, for instants in any time scale.
#[wasm_bindgen(js_name = selectIonexOverInstantRange)]
pub fn select_ionex_over_instant_range(
    products: Vec<Ionex>,
    start: &ClockInstant,
    end: &ClockInstant,
    #[wasm_bindgen(unchecked_optional_param_type = "StalenessPolicyInput | null")] policy: JsValue,
) -> Result<IonexSelection, JsValue> {
    let policy = parse_policy(policy)?;
    let core: Vec<_> = products.into_iter().map(|p| p.inner).collect();
    ionex_selection(select_ionex_over_range(&core, start.0, end.0, policy))
}

/// Seconds past J2000 in UTC, the scale of the maps, with their fraction.
fn utc_instant(j2000_s: f64) -> Result<Instant, JsValue> {
    if j2000_s.fract() == 0.0 {
        return crate::ionex::j2000_seconds_to_instant(j2000_s);
    }
    Ok(Instant::from_julian_date(
        TimeScale::Utc,
        crate::precise_samples::j2000_to_split(j2000_s)?,
    ))
}

fn ionex_selection(
    selection: Result<CoreIonexSelection<'_>, SelectionError>,
) -> Result<IonexSelection, JsValue> {
    let selection = selection.map_err(|error| selection_error(&error))?;
    Ok(IonexSelection {
        inner: selection.ionex().clone(),
        metadata: selection.metadata(),
    })
}

/// Select an IONEX product usable across `[startEpochJ2000S, endEpochJ2000S]`.
/// See `selectIonex` for the single-epoch case and the arguments.
#[wasm_bindgen(js_name = selectIonexOverRange)]
pub fn select_ionex_over_range_js(
    products: Vec<Ionex>,
    start_epoch_j2000_s: f64,
    end_epoch_j2000_s: f64,
    #[wasm_bindgen(unchecked_optional_param_type = "StalenessPolicyInput | null")] policy: JsValue,
) -> Result<IonexSelection, JsValue> {
    require_finite(start_epoch_j2000_s, "startEpochJ2000S")?;
    require_finite(end_epoch_j2000_s, "endEpochJ2000S")?;
    let policy = parse_policy(policy)?;
    let core: Vec<_> = products.into_iter().map(|p| p.inner).collect();
    let start = utc_instant(start_epoch_j2000_s)?;
    let end = utc_instant(end_epoch_j2000_s)?;
    ionex_selection(select_ionex_over_range(&core, start, end, policy))
}

// --- Broadcast SPP + fallback ----------------------------------------------

/// The fix source of a [`SourcedSolution`] as a plain JS object: `kind` is
/// `"precise" | "broadcast"`; `staleness` is the precise product's metadata for a
/// precise fix and `null` for a broadcast fix; `broadcastReason` explains why
/// broadcast was used (and is `null` for a precise fix).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FixSourceJs {
    kind: &'static str,
    is_precise: bool,
    is_broadcast: bool,
    is_precise_exact: bool,
    staleness: Option<StalenessMetadataJs>,
    broadcast_reason: Option<BroadcastReasonJs>,
}

/// Why the broadcast path produced a fix, as a plain JS object.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct BroadcastReasonJs {
    kind: &'static str,
    /// The precise selection's rejection, for `"preciseUnavailable"`.
    selection_error: Option<SelectionErrorJs>,
    /// The staleness of the precise product that was tried then fell back, for
    /// `"preciseDegradedUnusable"`.
    attempted_staleness: Option<StalenessMetadataJs>,
    /// The precise solve failure that triggered the fallback, for
    /// `"preciseDegradedUnusable"`, as a `PositioningErrorDetail`.
    precise_error: Option<PositioningErrorDetail>,
}

impl From<&FixSource> for FixSourceJs {
    fn from(source: &FixSource) -> Self {
        match source {
            FixSource::Precise(meta) => Self {
                kind: "precise",
                is_precise: true,
                is_broadcast: false,
                is_precise_exact: source.is_precise_exact(),
                staleness: Some(StalenessMetadataJs::from(*meta)),
                broadcast_reason: None,
            },
            FixSource::Broadcast(reason) => Self {
                kind: "broadcast",
                is_precise: false,
                is_broadcast: true,
                is_precise_exact: false,
                staleness: None,
                broadcast_reason: Some(BroadcastReasonJs::from(reason)),
            },
        }
    }
}

impl From<&BroadcastReason> for BroadcastReasonJs {
    fn from(reason: &BroadcastReason) -> Self {
        match reason {
            BroadcastReason::PreciseUnavailable(error) => Self {
                kind: "preciseUnavailable",
                selection_error: Some(SelectionErrorJs::from(error)),
                attempted_staleness: None,
                precise_error: None,
            },
            BroadcastReason::PreciseDegradedUnusable { staleness, error } => Self {
                kind: "preciseDegradedUnusable",
                selection_error: None,
                attempted_staleness: Some(StalenessMetadataJs::from(*staleness)),
                precise_error: Some(spp_detail(error)),
            },
        }
    }
}

/// A receiver solution paired with the provenance of the ephemeris that produced
/// it. Returned by `solveWithFallback`.
#[wasm_bindgen]
pub struct SourcedSolution {
    solution: SppSolution,
    source: FixSource,
}

#[wasm_bindgen]
impl SourcedSolution {
    /// The solved receiver position / clock as an [`SppSolution`].
    #[wasm_bindgen(getter)]
    pub fn solution(&self) -> SppSolution {
        SppSolution::from_inner(self.solution.inner.clone())
    }

    /// Which ephemeris source produced the fix, with its staleness / rejection
    /// provenance, as a plain object (see `FixSourceJs`).
    #[wasm_bindgen(getter, unchecked_return_type = "FixSource")]
    pub fn source(&self) -> JsValue {
        to_js(&FixSourceJs::from(&self.source))
    }
}

#[wasm_bindgen]
impl BroadcastEphemeris {
    /// Solve a receiver position from broadcast ephemeris ALONE: the supported
    /// real-time / offline single-point-positioning mode. `request` is the same
    /// SPP request object `Sp3.solveSpp` takes. The result is identical to
    /// solving against this broadcast store as an ephemeris source.
    ///
    /// The call is synchronous and blocks its thread; see `SppRequest`.
    #[wasm_bindgen(js_name = solveBroadcast)]
    pub fn solve_broadcast(&self, request: JsValue) -> Result<SppSolution, JsValue> {
        spp::solve(self.inner.as_ref(), request)
    }

    /// Run fault detection and exclusion against this broadcast ephemeris.
    ///
    /// `request` is the SPP solve request plus the RAIM/exclusion options, the
    /// same object accepted by `Sp3.fde`. Delegates to
    /// `sidereon_core::quality::fde_spp` over the broadcast store.
    ///
    /// The call is synchronous and blocks its thread; see `SppRequest`.
    #[wasm_bindgen(js_name = fde)]
    pub fn fde(&self, request: JsValue) -> Result<crate::qc::FdeSolution, JsValue> {
        crate::qc::fde(self.inner.as_ref(), request)
    }
}

/// Solve a receiver position, preferring precise SP3 products and falling back to
/// broadcast ephemeris, reporting which source was used and how stale it is.
///
/// `precise` is a JS array of parsed [`Sp3`] handles, which the caller frees; the staleness
/// layer selects among them at the request's receive epoch. `broadcast` is the
/// ephemeris source, most often a `BroadcastEphemeris`, that is used when no precise product
/// covers the epoch within `policy`. Over an `SbasCorrectedEphemeris` that solve takes the
/// ionosphere grid of the GEO, as `solveSpp` does; the precise solve does not. A row that
/// was assembled over such a source states the grid in `sbasIono`, and then the precise
/// solve takes it too. For a precise solve without it, state `request` without `sbasIono`
/// and the assembled row as `broadcastRequest`.
/// `request` is the SPP request object `Sp3.solveSpp` takes. Returns a
/// [`SourcedSolution`]; throws a typed fallback `Error` if the chosen path's
/// solve fails.
///
/// `broadcastRequest` states other models for the broadcast solve, such as ionosphere
/// coefficients. It has to have the observations, the code and the receive time of
/// `request`, and is read only when the broadcast solve runs. `withGeodetic` and the
/// limits are those of `request`; other ones in `broadcastRequest` are refused.
///
/// The call is synchronous and blocks its thread; see `SppRequest`.
#[wasm_bindgen(js_name = solveWithFallback)]
pub fn solve_with_fallback_js(
    precise: Vec<Sp3>,
    broadcast: &EphemerisSource,
    #[wasm_bindgen(unchecked_param_type = "SppRequestArgument")] request: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "StalenessPolicyInput | null")] policy: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "SppRequest | null")] broadcast_request: JsValue,
) -> Result<SourcedSolution, JsValue> {
    let staleness = parse_policy(policy)?;
    let core: Vec<_> = precise.into_iter().map(|p| p.inner).collect();
    let sourced = broadcast.with(|source| {
        let call = spp::solve_call(request, source)?;
        let own = if broadcast_request.is_undefined() || broadcast_request.is_null() {
            None
        } else {
            Some(broadcast_inputs(broadcast_request, source, &call)?)
        };
        let precise = &call.inputs;
        let broadcast = own.as_ref().unwrap_or(precise);
        let receive_j2000_s = precise.t_rx_j2000_s;
        // Both solves read the coefficients of the broadcast source, and only the solve on
        // broadcast takes its grid.
        if (precise.corrections.ionosphere || broadcast.corrections.ionosphere)
            && !spp::evaluates_nequick_of_product(precise, source, receive_j2000_s)
            && !spp::evaluates_nequick(broadcast, source, receive_j2000_s)
        {
            spp::reject_unused_arithmetic(call.arithmetic)?;
        }
        core_solve_with_fallback_with_options(
            &core,
            // The core uses the arithmetic of the broadcast source for both solves.
            &NequickGArithmeticSource::new(source, call.arithmetic),
            &call.inputs,
            FallbackOptions::default()
                .with_staleness(staleness)
                .with_geodetic(call.with_geodetic)
                .with_policy(Some(call.policy))
                .with_broadcast_inputs(own.as_ref()),
        )
        .map_err(|e| fallback_error(&e))
    })?;
    Ok(SourcedSolution {
        solution: SppSolution::from_inner(sourced.solution),
        source: sourced.source,
    })
}

/// The inputs of the broadcast solve that `broadcastRequest` states beside `call`.
fn broadcast_inputs(
    request: JsValue,
    source: &dyn AnySource,
    call: &spp::SolveCall,
) -> Result<SolveInputs, JsValue> {
    let own = spp::solve_call(request, source)?;
    reject_unused(
        "solveWithFallback, which takes it from request",
        &[
            stated(
                "broadcastRequest.withGeodetic",
                Some(own.with_geodetic),
                &[call.with_geodetic, DEFAULT_WITH_GEODETIC],
            ),
            stated(
                "a limit or the coarse search of broadcastRequest",
                Some(own.policy),
                &[call.policy, SolvePolicy::default()],
            ),
            stated(
                "broadcastRequest.nequickGArithmetic",
                Some(own.arithmetic),
                &[call.arithmetic, Default::default()],
            ),
        ],
    )?;
    Ok(own.inputs)
}
