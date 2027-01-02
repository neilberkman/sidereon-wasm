//! The ephemeris sources that solves and predictions take, in one place.
//!
//! Every function over an ephemeris takes an [`EphemerisSource`]. The JavaScript layer
//! makes one of the concrete handles, so that callers pass an `Sp3`,
//! `BroadcastEphemeris` or any other source directly.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;
use std::str::FromStr;
use std::sync::Arc;

use serde::de::{Error as _, IgnoredAny};
use serde::{Deserialize, Deserializer, Serialize};
use sidereon_core::astro::time::{
    ExactEpoch, ExactEpochQuery, TimeScale as CoreTimeScale, Validated,
};
use sidereon_core::atmosphere::NequickGArithmetic;
use sidereon_core::ephemeris::{
    BroadcastEphemeris as CoreBroadcastStore,
    MmapPreciseEphemerisInterpolant as CorePreciseInterpolantArtifact,
    PreciseEphemerisInterpolant as CorePreciseEphemerisInterpolant,
    PreciseEphemerisSamples as CoreSamples, Sp3 as CoreSp3,
};
use sidereon_core::observables::{ObservableEphemerisSource, ObservableState, ObservablesError};
use sidereon_core::positioning::{
    BroadcastIonosphere, ClockRelativity, EphemerisSource as CoreEphemerisSource,
    GalileoNequickCoeffs, KlobucharArea, KlobucharCoeffs, NavicL1Klobuchar,
    NequickGArithmeticSource,
};
#[cfg(feature = "positioning")]
use sidereon_core::positioning::{RinexSppAssemblySource, RinexSppSource};
#[cfg(feature = "positioning")]
use sidereon_core::sbas::source::SbasCorrectedEphemerisOwned;
#[cfg(feature = "positioning")]
use sidereon_core::ssr::SsrCorrectedEphemerisOwned;
use sidereon_core::GnssSatelliteId;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

use crate::error::{range_error, refuse_empty, type_error};
use crate::frames::TimeScale;
use crate::sp3::position_optional_clock_selected_at_j2000_s;

/// The interfaces of the engine that every source has.
pub(crate) trait AnySource: CoreEphemerisSource + ObservableEphemerisSource {}
impl<S: CoreEphemerisSource + ObservableEphemerisSource> AnySource for S {}

#[cfg(feature = "positioning")]
/// `source` for the calls of the engine that take no trait object.
pub(crate) fn sized(source: &dyn AnySource) -> NequickGArithmeticSource<'_, dyn AnySource + '_> {
    NequickGArithmeticSource::new(source, NequickGArithmetic::default())
}

#[cfg(feature = "positioning")]
/// A call of the engine that is generic over the source of an assembly of observation
/// files.
pub(crate) trait AssemblyCall {
    type Output;
    fn run<S: AnySource + RinexSppAssemblySource>(self, source: &S) -> Self::Output;
}

#[derive(Clone)]
pub(crate) enum EphemerisSourceInner {
    Sp3(Arc<CoreSp3>),
    Broadcast(Arc<CoreBroadcastStore>),
    PreciseInterpolant(Arc<CorePreciseEphemerisInterpolant>),
    PreciseSamples {
        samples: Arc<CoreSamples>,
        interpolant: Arc<CorePreciseEphemerisInterpolant>,
    },
    PreciseArtifact(Arc<CorePreciseInterpolantArtifact<'static>>),
    #[cfg(feature = "positioning")]
    Ssr(Arc<SsrCorrectedEphemerisOwned>, Arc<CoreBroadcastStore>),
    #[cfg(feature = "positioning")]
    Sbas(Arc<SbasCorrectedEphemerisOwned>, Arc<CoreBroadcastStore>),
    Function(Rc<FunctionSource>),
    /// Never inside another one.
    WithSets {
        source: Box<EphemerisSourceInner>,
        sets: Box<BroadcastIonosphere>,
    },
}

impl EphemerisSourceInner {
    /// The source without coefficients of the caller.
    fn plain(&self) -> &dyn AnySource {
        match self {
            Self::Sp3(inner) => inner.as_ref(),
            Self::Broadcast(inner) => inner.as_ref(),
            Self::PreciseInterpolant(inner) => inner.as_ref(),
            Self::PreciseSamples { interpolant, .. } => interpolant.as_ref(),
            Self::PreciseArtifact(inner) => inner.as_ref(),
            #[cfg(feature = "positioning")]
            Self::Ssr(inner, _) => inner.as_ref(),
            #[cfg(feature = "positioning")]
            Self::Sbas(inner, _) => inner.as_ref(),
            Self::Function(inner) => inner.as_ref(),
            Self::WithSets { source, .. } => source.plain(),
        }
    }

    /// The source for states and predictions, which correct no ionosphere from it.
    fn observable(&self) -> &dyn ObservableEphemerisSource {
        match self {
            Self::PreciseSamples { samples, .. } => samples.as_ref(),
            Self::WithSets { source, .. } => source.observable(),
            _ => self.plain(),
        }
    }

    fn sets(&self) -> Option<BroadcastIonosphere> {
        match self {
            Self::WithSets { sets, .. } => Some(**sets),
            _ => None,
        }
    }

    fn function(&self) -> Option<&FunctionSource> {
        match self {
            Self::Function(function) => Some(function),
            Self::WithSets { source, .. } => source.function(),
            _ => None,
        }
    }

    #[cfg(feature = "positioning")]
    /// The navigation product that is the source itself.
    fn navigation(&self) -> Option<&CoreBroadcastStore> {
        match self {
            Self::Broadcast(store) => Some(store),
            Self::WithSets { source, .. } => source.navigation(),
            _ => None,
        }
    }

    fn satellites(&self) -> Option<Vec<GnssSatelliteId>> {
        Some(match self {
            Self::Sp3(sp3) => sp3.satellites().to_vec(),
            Self::Broadcast(store) => satellites_of_broadcast(store),
            Self::PreciseInterpolant(interpolant) => interpolant.satellites().collect(),
            Self::PreciseSamples { samples, .. } => samples.satellites().collect(),
            Self::PreciseArtifact(artifact) => artifact.satellites().to_vec(),
            #[cfg(feature = "positioning")]
            Self::Ssr(_, broadcast) | Self::Sbas(_, broadcast) => {
                satellites_of_broadcast(broadcast)
            }
            Self::Function(_) => return None,
            Self::WithSets { source, .. } => return source.satellites(),
        })
    }
}

fn satellites_of_broadcast(store: &CoreBroadcastStore) -> Vec<GnssSatelliteId> {
    let mut found = BTreeSet::new();
    found.extend(store.records().iter().map(|r| r.satellite_id));
    found.extend(store.modern_records().iter().map(|r| r.satellite_id));
    found.extend(store.glonass_records().iter().map(|r| r.satellite_id));
    found.extend(store.sbas_records().iter().map(|r| r.satellite_id));
    found.into_iter().collect()
}

/// `source` with the coefficients of the caller, where these are stated.
fn with_sets<S: ?Sized>(
    source: &S,
    arithmetic: NequickGArithmetic,
    sets: Option<BroadcastIonosphere>,
) -> NequickGArithmeticSource<'_, S> {
    let source = NequickGArithmeticSource::new(source, arithmetic);
    match sets {
        Some(sets) => source.with_broadcast_ionosphere(sets),
        None => source,
    }
}

/// Any ephemeris source as one handle.
///
/// The functions over an ephemeris take the concrete handles themselves, such as an
/// `Sp3`, and an `EphemerisSource` made by their `asEphemerisSource()`.
#[wasm_bindgen]
#[derive(Clone)]
pub struct EphemerisSource {
    pub(crate) inner: EphemerisSourceInner,
}

impl EphemerisSource {
    pub(crate) fn from_sp3(sp3: CoreSp3) -> Self {
        Self {
            inner: EphemerisSourceInner::Sp3(Arc::new(sp3)),
        }
    }

    #[cfg(feature = "orbits")]
    /// The product, if the source is one.
    pub(crate) fn sp3(&self) -> Option<Arc<CoreSp3>> {
        match &self.inner {
            EphemerisSourceInner::Sp3(sp3) => Some(Arc::clone(sp3)),
            _ => None,
        }
    }

    pub(crate) fn from_broadcast(broadcast: Arc<CoreBroadcastStore>) -> Self {
        Self {
            inner: EphemerisSourceInner::Broadcast(broadcast),
        }
    }

    pub(crate) fn from_precise_interpolant(interpolant: CorePreciseEphemerisInterpolant) -> Self {
        Self {
            inner: EphemerisSourceInner::PreciseInterpolant(Arc::new(interpolant)),
        }
    }

    pub(crate) fn from_precise_samples(samples: CoreSamples) -> Self {
        let interpolant = CorePreciseEphemerisInterpolant::from_precise_ephemeris_samples(&samples);
        Self {
            inner: EphemerisSourceInner::PreciseSamples {
                samples: Arc::new(samples),
                interpolant: Arc::new(interpolant),
            },
        }
    }

    pub(crate) fn from_precise_artifact(artifact: CorePreciseInterpolantArtifact<'static>) -> Self {
        Self {
            inner: EphemerisSourceInner::PreciseArtifact(Arc::new(artifact)),
        }
    }

    #[cfg(feature = "positioning")]
    pub(crate) fn from_ssr(
        ssr: SsrCorrectedEphemerisOwned,
        broadcast: Arc<CoreBroadcastStore>,
    ) -> Self {
        Self {
            inner: EphemerisSourceInner::Ssr(Arc::new(ssr), broadcast),
        }
    }

    #[cfg(feature = "positioning")]
    pub(crate) fn from_sbas(
        sbas: Arc<SbasCorrectedEphemerisOwned>,
        broadcast: Arc<CoreBroadcastStore>,
    ) -> Self {
        Self {
            inner: EphemerisSourceInner::Sbas(sbas, broadcast),
        }
    }

    /// Call `f` with the engine source. An exception of a function of the caller is
    /// returned in place of the result.
    pub(crate) fn with<R>(
        &self,
        f: impl FnOnce(&dyn AnySource) -> Result<R, JsValue>,
    ) -> Result<R, JsValue> {
        self.guarded(|| match self.inner.sets() {
            Some(sets) => f(&with_sets(
                self.inner.plain(),
                NequickGArithmetic::default(),
                Some(sets),
            )),
            None => f(self.inner.plain()),
        })
    }

    /// As [`Self::with`], for states, predictions and geometry.
    pub(crate) fn with_observable<R>(
        &self,
        f: impl FnOnce(&dyn ObservableEphemerisSource) -> Result<R, JsValue>,
    ) -> Result<R, JsValue> {
        self.guarded(|| f(self.inner.observable()))
    }

    #[cfg(feature = "positioning")]
    /// Run `call` with the source as the assembly of observation files takes it, with
    /// `context` for what a source without a navigation product does not have.
    pub(crate) fn assemble<C, R>(
        &self,
        context: Option<&CoreBroadcastStore>,
        arithmetic: NequickGArithmetic,
        call: C,
    ) -> Result<R, JsValue>
    where
        C: AssemblyCall<Output = Result<R, JsValue>>,
    {
        let sets = self.inner.sets();
        self.guarded(|| match (context, self.inner.navigation()) {
            (None, Some(broadcast)) => call.run(&with_sets(broadcast, arithmetic, sets)),
            (Some(context), _) => call.run(&with_sets(
                &RinexSppSource::with_broadcast_context(self.inner.plain(), context),
                arithmetic,
                sets,
            )),
            (None, None) => call.run(&with_sets(
                &RinexSppSource::new(self.inner.plain()),
                arithmetic,
                sets,
            )),
        })
    }

    #[cfg(feature = "positioning")]
    /// Whether the source is a navigation product itself.
    pub(crate) fn is_navigation(&self) -> bool {
        self.inner.navigation().is_some()
    }

    pub(crate) fn time_scale(&self) -> Option<CoreTimeScale> {
        CoreEphemerisSource::query_time_scale(self.inner.plain())
    }

    /// The satellites that a call looks at: the `stated` ones, or all of the source.
    pub(crate) fn satellites_or(
        &self,
        stated: Option<Vec<String>>,
    ) -> Result<Vec<GnssSatelliteId>, JsValue> {
        if let Some(stated) = stated {
            refuse_empty("satellites", stated.is_empty(), "all of the source")?;
            return stated.iter().map(|token| parse_satellite(token)).collect();
        }
        self.inner.satellites().ok_or_else(|| {
            type_error("satellites is required for an EphemerisFunctionSource, which lists none")
        })
    }

    /// Run `f` with an own place for the exception of the function, which can call the
    /// package with this source again.
    fn guarded<R>(&self, f: impl FnOnce() -> Result<R, JsValue>) -> Result<R, JsValue> {
        let Some(function) = self.inner.function() else {
            return f();
        };
        let outer = function.failure.replace(None);
        let result = f();
        match function.failure.replace(outer) {
            Some(failure) => Err(failure),
            None => result,
        }
    }
}

pub(crate) fn parse_satellite(token: &str) -> Result<GnssSatelliteId, JsValue> {
    GnssSatelliteId::from_str(token)
        .map_err(|e| type_error(&format!("invalid satellite token {token:?}: {e}")))
}

#[wasm_bindgen]
impl EphemerisSource {
    /// Time scale this source's epochs are queried in, or `undefined` when undeclared.
    #[wasm_bindgen(getter, js_name = queryTimeScale)]
    pub fn query_time_scale(&self) -> Option<TimeScale> {
        self.time_scale().map(Into::into)
    }

    /// Position in ECEF metres and optional clock offset in seconds at `tJ2000S`
    /// selected at `selectionJ2000S`, returning `null` when unavailable.
    #[wasm_bindgen(
        js_name = positionOptionalClockSelectedAtJ2000S,
        unchecked_return_type = "Ut1Validated<SelectedPositionOptionalClock> | null"
    )]
    pub fn position_optional_clock_selected_at_j2000_s(
        &self,
        satellite: &str,
        t_j2000_s: f64,
        selection_j2000_s: f64,
    ) -> Result<JsValue, JsValue> {
        let satellite = parse_satellite(satellite)?;
        self.with(|source| {
            position_optional_clock_selected_at_j2000_s(
                source,
                satellite,
                t_j2000_s,
                selection_j2000_s,
            )
        })
    }

    #[wasm_bindgen(js_name = __cloneHandle, skip_typescript)]
    pub fn clone_handle(&self) -> EphemerisSource {
        self.clone()
    }
}

/// What the function of an `EphemerisFunctionSource` returns.
#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "camelCase")]
struct FunctionState {
    #[serde(deserialize_with = "crate::exact::vec3")]
    position_ecef_m: [f64; 3],
    #[serde(default)]
    clock_s: Option<f64>,
    #[serde(default, deserialize_with = "crate::exact::option_vec3")]
    velocity_ecef_m_s: Option<[f64; 3]>,
    #[serde(default)]
    group_delay_s: Option<f64>,
    #[serde(default)]
    clock_relativity_s: Option<f64>,
    #[serde(default)]
    variance_m2: Option<f64>,
}

impl FunctionState {
    fn checked(self) -> Result<Self, JsValue> {
        let velocity = self.velocity_ecef_m_s.unwrap_or_default();
        for (name, values) in [
            ("positionEcefM", &self.position_ecef_m[..]),
            ("clockS", &[self.clock_s.unwrap_or_default()]),
            ("velocityEcefMS", &velocity),
            ("groupDelayS", &[self.group_delay_s.unwrap_or_default()]),
            (
                "clockRelativityS",
                &[self.clock_relativity_s.unwrap_or_default()],
            ),
            ("varianceM2", &[self.variance_m2.unwrap_or_default()]),
        ] {
            if !values.iter().all(|value| value.is_finite()) {
                return Err(range_error(&format!(
                    "{name} of an ephemeris function must be finite"
                )));
            }
        }
        if self.variance_m2.is_some_and(|variance| variance < 0.0) {
            return Err(range_error(
                "varianceM2 of an ephemeris function must not be negative",
            ));
        }
        Ok(self)
    }

    fn relativity(state: Option<Self>) -> ClockRelativity {
        state
            .and_then(|state| state.clock_relativity_s)
            .map_or(ClockRelativity::NotApplicable, ClockRelativity::Term)
    }
}

/// A function of the caller.
pub(crate) struct FunctionSource {
    state: js_sys::Function,
    clock_includes_relativity: bool,
    time_scale: Option<CoreTimeScale>,
    /// The first exception of a call. The function is not called again after it.
    failure: RefCell<Option<JsValue>>,
}

impl FunctionSource {
    fn call(&self, sat: GnssSatelliteId, t_j2000_s: f64) -> Option<FunctionState> {
        self.call_split(sat, t_j2000_s, 0.0)
    }

    /// Call the function at the instant of `epoch`, in two parts.
    fn call_at(&self, sat: GnssSatelliteId, epoch: &ExactEpochQuery) -> Option<FunctionState> {
        let t_j2000_s = epoch.j2000_seconds();
        let remainder_s = ExactEpoch::from_binary_j2000_seconds(t_j2000_s)
            .map_or(0.0, |rounded| epoch.seconds_since_query(&rounded));
        self.call_split(sat, t_j2000_s, remainder_s)
    }

    fn call_split(
        &self,
        sat: GnssSatelliteId,
        t_j2000_s: f64,
        remainder_s: f64,
    ) -> Option<FunctionState> {
        if self.failure.borrow().is_some() {
            return None;
        }
        self.stated(sat, t_j2000_s, remainder_s)
            .unwrap_or_else(|failure| {
                self.failure.replace(Some(failure));
                None
            })
    }

    fn stated(
        &self,
        sat: GnssSatelliteId,
        t_j2000_s: f64,
        remainder_s: f64,
    ) -> Result<Option<FunctionState>, JsValue> {
        let state = self.state.call3(
            &JsValue::UNDEFINED,
            &sat.to_string().into(),
            &t_j2000_s.into(),
            &remainder_s.into(),
        )?;
        if state.is_null() || state.is_undefined() {
            return Ok(None);
        }
        crate::decode::from_value::<FunctionState>(state)
            .map_err(|e| {
                type_error(&format!(
                    "an ephemeris function must return an EphemerisFunctionState or null: {e}"
                ))
            })?
            .checked()
            .map(Some)
    }
}

impl CoreEphemerisSource for FunctionSource {
    fn position_clock_at_j2000_s(
        &self,
        sat: GnssSatelliteId,
        t_j2000_s: f64,
    ) -> Option<([f64; 3], f64)> {
        let state = self.call(sat, t_j2000_s)?;
        Some((state.position_ecef_m, state.clock_s?))
    }

    fn try_position_clock_group_delay_selected_at_epoch_query(
        &self,
        sat: GnssSatelliteId,
        epoch: &ExactEpochQuery,
        _selection_epoch: &ExactEpochQuery,
    ) -> Result<Option<Validated<([f64; 3], f64, Option<f64>)>>, sidereon_core::Error> {
        Ok(self.call_at(sat, epoch).and_then(|state| {
            Some(Validated::ok((
                state.position_ecef_m,
                state.clock_s?,
                state.group_delay_s,
            )))
        }))
    }

    fn try_transmit_epoch_clock_at_epoch_query(
        &self,
        sat: GnssSatelliteId,
        epoch: &ExactEpochQuery,
        _selection_epoch: &ExactEpochQuery,
    ) -> Result<Option<Validated<f64>>, sidereon_core::Error> {
        Ok(self
            .call_at(sat, epoch)
            .and_then(|state| state.clock_s)
            .map(Validated::ok))
    }

    fn try_position_optional_clock_selected_at_j2000_s(
        &self,
        sat: GnssSatelliteId,
        t_j2000_s: f64,
        _selection_j2000_s: f64,
    ) -> Result<Option<Validated<([f64; 3], Option<f64>)>>, sidereon_core::Error> {
        Ok(self
            .call(sat, t_j2000_s)
            .map(|state| Validated::ok((state.position_ecef_m, state.clock_s))))
    }

    fn single_frequency_group_delay_s(&self, sat: GnssSatelliteId, t_j2000_s: f64) -> Option<f64> {
        self.call(sat, t_j2000_s)?.group_delay_s
    }

    fn clock_relativity_s(&self, sat: GnssSatelliteId, t_j2000_s: f64) -> ClockRelativity {
        FunctionState::relativity(self.call(sat, t_j2000_s))
    }

    fn clock_relativity_for_state_at_epoch_query(
        &self,
        sat: GnssSatelliteId,
        epoch: &ExactEpochQuery,
        _position_m: [f64; 3],
    ) -> ClockRelativity {
        FunctionState::relativity(self.call_at(sat, epoch))
    }

    fn query_time_scale(&self) -> Option<CoreTimeScale> {
        self.time_scale
    }

    fn ephemeris_variance_m2(
        &self,
        sat: GnssSatelliteId,
        t_j2000_s: f64,
        _selection_j2000_s: f64,
    ) -> f64 {
        self.call(sat, t_j2000_s)
            .and_then(|state| state.variance_m2)
            .unwrap_or(0.0)
    }

    fn ephemeris_variance_at_epoch_query(
        &self,
        sat: GnssSatelliteId,
        state_epoch: &ExactEpochQuery,
        _selection_epoch: &ExactEpochQuery,
    ) -> f64 {
        self.call_at(sat, state_epoch)
            .and_then(|state| state.variance_m2)
            .unwrap_or(0.0)
    }
}

/// The positions of a function without its velocities: the engine takes the velocity
/// from them.
struct FunctionPositions<'a>(&'a FunctionSource);

impl ObservableEphemerisSource for FunctionPositions<'_> {
    fn observable_state_at_j2000_s(
        &self,
        sat: GnssSatelliteId,
        t_j2000_s: f64,
    ) -> Result<ObservableState, ObservablesError> {
        self.0.observable_state_at_j2000_s(sat, t_j2000_s)
    }
}

impl ObservableEphemerisSource for FunctionSource {
    fn observable_state_at_j2000_s(
        &self,
        sat: GnssSatelliteId,
        t_j2000_s: f64,
    ) -> Result<ObservableState, ObservablesError> {
        self.call(sat, t_j2000_s)
            .map(|state| ObservableState {
                position_ecef_m: state.position_ecef_m,
                clock_s: state.clock_s,
            })
            .ok_or(ObservablesError::NoEphemeris)
    }

    fn observable_time_scale(&self) -> Option<CoreTimeScale> {
        self.time_scale
    }

    fn velocity_at_j2000_s(
        &self,
        sat: GnssSatelliteId,
        t_j2000_s: f64,
    ) -> Option<Result<[f64; 3], ObservablesError>> {
        self.call(sat, t_j2000_s)?.velocity_ecef_m_s.map(Ok)
    }

    fn velocity_selected_at_epoch_query(
        &self,
        sat: GnssSatelliteId,
        epoch: &ExactEpochQuery,
        selection_j2000_s: f64,
    ) -> Result<[f64; 3], ObservablesError> {
        let state = self
            .call_at(sat, epoch)
            .ok_or(ObservablesError::NoEphemeris)?;
        match state.velocity_ecef_m_s {
            Some(velocity) => Ok(velocity),
            None => FunctionPositions(self).velocity_selected_at_epoch_query(
                sat,
                epoch,
                selection_j2000_s,
            ),
        }
    }

    fn clock_includes_relativity(&self) -> bool {
        self.clock_includes_relativity
    }

    fn single_frequency_group_delay_s(&self, sat: GnssSatelliteId, t_j2000_s: f64) -> Option<f64> {
        CoreEphemerisSource::single_frequency_group_delay_s(self, sat, t_j2000_s)
    }

    fn clock_relativity_s(&self, sat: GnssSatelliteId, t_j2000_s: f64) -> ClockRelativity {
        CoreEphemerisSource::clock_relativity_s(self, sat, t_j2000_s)
    }
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct FunctionSourceOptions {
    clock_includes_relativity: Option<bool>,
    time_scale: Option<f64>,
}

/// A function of the caller as an ephemeris source.
///
/// `state(satellite, tJ2000S, remainderS)` gets the satellite, such as `"G05"`, and the
/// time in seconds since J2000 in the time scale `timeScale`; `remainderS` is the part of
/// the time that `tJ2000S` cannot hold, below a microsecond. It returns an
/// `EphemerisFunctionState`, or `null` for a satellite without a state at that time, which
/// a solve treats as one without ephemeris. An exception it throws ends the call and is
/// thrown by it as it is.
///
/// `clockIncludesRelativity`, `false` by default, says whether the clocks contain the
/// relativistic correction; a precise point position adds the correction when they do not.
/// `timeScale` is required by the solves over observation files, which convert their
/// epochs to it.
///
/// The caller frees the handle. The function stays referenced until then.
#[wasm_bindgen]
pub struct EphemerisFunctionSource {
    inner: Rc<FunctionSource>,
}

#[wasm_bindgen]
impl EphemerisFunctionSource {
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_param_type = "EphemerisFunction")] state: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "EphemerisFunctionSourceOptions | null")]
        options: JsValue,
    ) -> Result<EphemerisFunctionSource, JsValue> {
        let state = state
            .dyn_into::<js_sys::Function>()
            .map_err(|_| type_error("state must be a function"))?;
        let options: FunctionSourceOptions = if options.is_undefined() || options.is_null() {
            FunctionSourceOptions::default()
        } else {
            crate::decode::from_value(options)
                .map_err(|e| type_error(&format!("invalid ephemeris function options: {e}")))?
        };
        Ok(Self {
            inner: Rc::new(FunctionSource {
                state,
                clock_includes_relativity: options.clock_includes_relativity.unwrap_or(false),
                time_scale: options
                    .time_scale
                    .map(|scale| crate::frames::parse_time_scale_arg(scale, "timeScale"))
                    .transpose()?,
                failure: RefCell::new(None),
            }),
        })
    }

    /// Whether the clocks contain the relativistic correction.
    #[wasm_bindgen(getter, js_name = clockIncludesRelativity)]
    pub fn clock_includes_relativity(&self) -> bool {
        self.inner.clock_includes_relativity
    }

    /// Time scale of the times the function gets, or `undefined` when undeclared.
    #[wasm_bindgen(getter, js_name = queryTimeScale)]
    pub fn query_time_scale(&self) -> Option<TimeScale> {
        self.inner.time_scale.map(Into::into)
    }

    /// This source as an [`EphemerisSource`] handle.
    #[wasm_bindgen(js_name = asEphemerisSource)]
    pub fn as_ephemeris_source(&self) -> EphemerisSource {
        EphemerisSource {
            inner: EphemerisSourceInner::Function(Rc::clone(&self.inner)),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AreaInput {
    #[serde(deserialize_with = "limits")]
    longitude_deg: [f64; 2],
    #[serde(deserialize_with = "limits")]
    latitude_deg: [f64; 2],
}

fn limits<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<[f64; 2], D::Error> {
    let limits = Vec::<f64>::deserialize(deserializer)?;
    match limits[..] {
        [least, greatest] if least.is_finite() && greatest.is_finite() && least <= greatest => {
            Ok([least, greatest])
        }
        _ => Err(serde::de::Error::custom(
            "expected the least and the greatest value of an area in degrees",
        )),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NavicL1Input {
    coefficients: KlobucharInput,
    area: AreaInput,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct IonosphereSetsInput {
    gps: Option<KlobucharInput>,
    beidou: Option<KlobucharInput>,
    #[serde(default, deserialize_with = "nequick_input")]
    galileo: Option<GalileoNequickCoeffs>,
    qzss_wide_area: Option<KlobucharInput>,
    qzss_japan_area: Option<KlobucharInput>,
    navic: Option<KlobucharInput>,
    navic_l1: Option<NavicL1Input>,
}

/// The sets of a caller. A Klobuchar set of eight zeros counts as not stated.
fn ionosphere_sets(value: JsValue) -> Result<BroadcastIonosphere, JsValue> {
    let input: IonosphereSetsInput = crate::decode::from_value(value)
        .map_err(|e| type_error(&format!("invalid ionosphere: {e}")))?;
    let mut sets = BroadcastIonosphere::default();
    sets.gps = input.gps.map(Into::into);
    sets.beidou = input.beidou.map(Into::into);
    sets.galileo = input.galileo;
    sets.qzss_wide_area = input.qzss_wide_area.map(Into::into);
    sets.qzss_japan_area = input.qzss_japan_area.map(Into::into);
    sets.navic = input.navic.map(Into::into);
    sets.navic_l1 = input.navic_l1.map(|set| {
        NavicL1Klobuchar::new(
            set.coefficients.into(),
            KlobucharArea::new(set.area.longitude_deg, set.area.latitude_deg),
        )
    });
    for set in [
        sets.gps,
        sets.beidou,
        sets.qzss_wide_area,
        sets.qzss_japan_area,
        sets.navic,
        sets.navic_l1.map(|set| set.coefficients),
    ]
    .into_iter()
    .flatten()
    {
        let KlobucharCoeffs { alpha, beta } = set;
        if !alpha.iter().chain(&beta).all(|value| value.is_finite()) {
            return Err(range_error("ionosphere coefficients must be finite"));
        }
    }
    // The engine leaves out the sets of zeros.
    let sets = sets.or(BroadcastIonosphere::default());
    if sets == BroadcastIonosphere::default() {
        return Err(type_error("ionosphere states no set"));
    }
    Ok(sets)
}

/// An ephemeris source with ionosphere coefficients of the caller.
///
/// A solve over it takes the coefficients of `ionosphere` instead of those of `source`, at
/// every epoch, where its request states none. The assembly of observation files puts them
/// in the inputs. These are the coefficients of a product the source does not hold, or the
/// QZSS and NavIC sets, which a request has no member for. To keep the sets of a navigation
/// product beside others, state them too. Throws a `TypeError` when `ionosphere` states no
/// set.
///
/// The caller frees the handle, and that of `source`, which can be freed before.
#[wasm_bindgen]
pub struct IonosphereSetSource {
    inner: EphemerisSource,
}

#[wasm_bindgen]
impl IonosphereSetSource {
    #[wasm_bindgen(constructor)]
    pub fn new(
        source: &EphemerisSource,
        #[wasm_bindgen(unchecked_param_type = "BroadcastIonosphere")] ionosphere: JsValue,
    ) -> Result<IonosphereSetSource, JsValue> {
        let source = match &source.inner {
            EphemerisSourceInner::WithSets { source, .. } => source.clone(),
            inner => Box::new(inner.clone()),
        };
        Ok(Self {
            inner: EphemerisSource {
                inner: EphemerisSourceInner::WithSets {
                    source,
                    sets: Box::new(ionosphere_sets(ionosphere)?),
                },
            },
        })
    }

    /// Time scale this source's epochs are queried in, or `undefined` when undeclared.
    #[wasm_bindgen(getter, js_name = queryTimeScale)]
    pub fn query_time_scale(&self) -> Option<TimeScale> {
        self.inner.query_time_scale()
    }

    /// This source as an [`EphemerisSource`] handle.
    #[wasm_bindgen(js_name = asEphemerisSource)]
    pub fn as_ephemeris_source(&self) -> EphemerisSource {
        self.inner.clone()
    }
}

#[wasm_bindgen(typescript_custom_section)]
const TS_EPHEMERIS_SOURCE: &str = r#"
/** Any ephemeris source. The caller keeps the handle and frees it. */
export type EphemerisSourceInput =
    | EphemerisSource
    | Sp3
    | Sp3Selection
    | BroadcastEphemeris
    | PreciseEphemerisInterpolant
    | PreciseInterpolantArtifact
    | PreciseEphemerisSampleSource
    | SsrCorrectedEphemeris
    | SbasCorrectedEphemeris
    | EphemerisFunctionSource
    | IonosphereSetSource
    | RinexSppSource;

/** The state of a satellite from an `EphemerisFunctionSource`. Every value is finite. */
export interface EphemerisFunctionState {
    /** Earth-fixed position, metres. */
    positionEcefM: NumberArray;
    /**
     * Offset of the satellite clock in seconds, positive when it is ahead. A position
     * solve leaves out a satellite without a clock.
     */
    clockS?: number | null;
    /**
     * Earth-fixed velocity, metres per second. It is taken from the positions half a
     * second before and after when it is left out.
     */
    velocityEcefMS?: NumberArray | null;
    /** The delay that a single-frequency pseudorange takes, seconds. */
    groupDelayS?: number | null;
    /**
     * The term that a position solve adds to `clockS`: `-2 r.v / c^2` for a clock that
     * leaves it out, as the clocks of SP3 products do. Leave it out for a clock that
     * contains it.
     */
    clockRelativityS?: number | null;
    /** Variance of the range error from position and clock, square metres. Default 0. */
    varianceM2?: number | null;
}

export type EphemerisFunction = (
    satellite: string,
    tJ2000S: number,
    remainderS: number,
) => EphemerisFunctionState | null | undefined;

export interface EphemerisFunctionSourceOptions {
    clockIncludesRelativity?: boolean | null;
    timeScale?: TimeScale | null;
}

/** Klobuchar coefficients with the area their message states. */
export interface NavicL1Klobuchar {
    coefficients: { alpha: Vec4; beta: Vec4 };
    /** The least and the greatest longitude and latitude in degrees. */
    area: { longitudeDeg: [number, number]; latitudeDeg: [number, number] };
}

/**
 * Broadcast ionosphere coefficients, per system. The delay of the BeiDou set is that on
 * B1I and the delay of the NavIC sets that on L5; the others give the delay on L1. The QZSS
 * set for the wide area holds from 60 S to 60 N and from 90 E to 180 E, the one for the area
 * around Japan from 22 N to 50 N and from 110 E to 160 E, and `navic` from the equator to
 * 40 N and from 60 E to 105 E. `navicL1` holds in its own area, before `navic`. A satellite
 * without a set of its own takes the GPS set. A Klobuchar set of eight zeros counts as not
 * stated.
 */
export interface BroadcastIonosphere {
    gps?: { alpha: Vec4; beta: Vec4 } | null;
    beidou?: { alpha: Vec4; beta: Vec4 } | null;
    galileo?: NumberArray | "gpsKlobuchar" | null;
    qzssWideArea?: { alpha: Vec4; beta: Vec4 } | null;
    qzssJapanArea?: { alpha: Vec4; beta: Vec4 } | null;
    navic?: { alpha: Vec4; beta: Vec4 } | null;
    navicL1?: NavicL1Klobuchar | null;
}
"#;

/// GPS or BeiDou Klobuchar ionosphere coefficients.
#[derive(Deserialize, Serialize, Clone, Copy)]
pub(crate) struct KlobucharInput {
    #[serde(deserialize_with = "crate::exact::vec4")]
    alpha: [f64; 4],
    #[serde(deserialize_with = "crate::exact::vec4")]
    beta: [f64; 4],
    #[serde(default, rename = "nequickGArithmetic", skip_serializing)]
    _nequick_g_arithmetic: MisplacedNequickGArithmetic,
}

impl From<KlobucharInput> for KlobucharCoeffs {
    fn from(value: KlobucharInput) -> Self {
        Self {
            alpha: value.alpha,
            beta: value.beta,
        }
    }
}

impl From<KlobucharCoeffs> for KlobucharInput {
    fn from(value: KlobucharCoeffs) -> Self {
        Self {
            alpha: value.alpha,
            beta: value.beta,
            _nequick_g_arithmetic: Default::default(),
        }
    }
}

pub(crate) fn nequick_input<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<GalileoNequickCoeffs>, D::Error> {
    struct Coefficients([f64; 3]);
    impl<'de> Deserialize<'de> for Coefficients {
        fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            crate::exact::vec3(deserializer).map(Self)
        }
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    enum Word {
        GpsKlobuchar,
    }
    enum Stated {
        Word(Word),
        Coefficients(Coefficients),
    }
    crate::decode::decode_by_type!(Stated, "three coefficients or \"gpsKlobuchar\"", Text => Word, List => Coefficients);

    Ok(
        Option::<Stated>::deserialize(deserializer)?.map(|stated| match stated {
            Stated::Word(Word::GpsKlobuchar) => GalileoNequickCoeffs::USE_GPS_KLOBUCHAR,
            Stated::Coefficients(Coefficients([ai0, ai1, ai2])) => {
                GalileoNequickCoeffs { ai0, ai1, ai2 }
            }
        }),
    )
}

/// The field of an options object that has no use for `nequickGArithmetic`:
/// the name is refused there, so that the choice is never dropped unseen.
#[derive(Clone, Copy, Default)]
pub(crate) struct MisplacedNequickGArithmetic;

pub(crate) const MISPLACED_NEQUICK_G_ARITHMETIC: &str =
    "nequickGArithmetic has no effect here; set it on the request of a solve that evaluates NeQuick-G";

impl<'de> Deserialize<'de> for MisplacedNequickGArithmetic {
    fn deserialize<D: Deserializer<'de>>(value: D) -> Result<Self, D::Error> {
        match Option::<IgnoredAny>::deserialize(value)? {
            None => Ok(Self),
            Some(_) => Err(D::Error::custom(MISPLACED_NEQUICK_G_ARITHMETIC)),
        }
    }
}
