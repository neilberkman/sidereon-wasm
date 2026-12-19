//! Shared polymorphic handle over every exposed ephemeris source.
//!
//! Functions such as [`crate::broadcast_fit::fit_broadcast_ephemeris`],
//! [`crate::prediction_quality::assess_prediction`], and the PPP/SPP entry
//! points accept any exposed ephemeris source through [`EphemerisSource`]. The
//! JS wrapper layer adapts concrete source handles automatically so callers can
//! pass an `Sp3`, `BroadcastEphemeris`, `PreciseEphemerisInterpolant`,
//! `PreciseInterpolantArtifact`, `PreciseEphemerisSampleSource`,
//! `SsrCorrectedEphemeris`, `SbasCorrectedEphemeris`, or `Sp3Selection`
//! directly.

use std::str::FromStr;
use std::sync::Arc;

use sidereon_core::ephemeris::{
    BroadcastEphemeris as CoreBroadcastStore,
    MmapPreciseEphemerisInterpolant as CorePreciseInterpolantArtifact,
    PreciseEphemerisInterpolant as CorePreciseEphemerisInterpolant,
    PreciseEphemerisSamples as CoreSamples, Sp3 as CoreSp3,
};
use sidereon_core::observables::ObservableEphemerisSource;
use sidereon_core::positioning::EphemerisSource as CoreEphemerisSource;
use sidereon_core::sbas::source::SbasCorrectedEphemerisOwned;
use sidereon_core::ssr::SsrCorrectedEphemerisOwned;
use sidereon_core::GnssSatelliteId;
use wasm_bindgen::prelude::*;

use crate::error::type_error;
use crate::frames::TimeScale;
use crate::sp3::position_optional_clock_selected_at_j2000_s;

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
    Ssr(Arc<SsrCorrectedEphemerisOwned>),
    Sbas(Arc<SbasCorrectedEphemerisOwned>),
}

impl EphemerisSourceInner {
    pub(crate) fn as_ephemeris(&self) -> &dyn CoreEphemerisSource {
        match self {
            Self::Sp3(inner) => inner.as_ref(),
            Self::Broadcast(inner) => inner.as_ref(),
            Self::PreciseInterpolant(inner) => inner.as_ref(),
            Self::PreciseSamples { interpolant, .. } => interpolant.as_ref(),
            Self::PreciseArtifact(inner) => inner.as_ref(),
            Self::Ssr(inner) => inner.as_ref(),
            Self::Sbas(inner) => inner.as_ref(),
        }
    }

    #[allow(dead_code)]
    pub(crate) fn as_observable(&self) -> &dyn ObservableEphemerisSource {
        match self {
            Self::Sp3(inner) => inner.as_ref(),
            Self::Broadcast(inner) => inner.as_ref(),
            Self::PreciseInterpolant(inner) => inner.as_ref(),
            Self::PreciseSamples { samples, .. } => samples.as_ref(),
            Self::PreciseArtifact(inner) => inner.as_ref(),
            Self::Ssr(inner) => inner.as_ref(),
            Self::Sbas(inner) => inner.as_ref(),
        }
    }
}

/// Polymorphic ephemeris-source handle accepted by broadcast fitting,
/// prediction-quality assessment, and positioning entry points.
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

    pub(crate) fn from_ssr(ssr: SsrCorrectedEphemerisOwned) -> Self {
        Self {
            inner: EphemerisSourceInner::Ssr(Arc::new(ssr)),
        }
    }

    pub(crate) fn from_sbas(sbas: Arc<SbasCorrectedEphemerisOwned>) -> Self {
        Self {
            inner: EphemerisSourceInner::Sbas(sbas),
        }
    }

    pub(crate) fn as_ephemeris(&self) -> &dyn CoreEphemerisSource {
        self.inner.as_ephemeris()
    }

    #[allow(dead_code)]
    pub(crate) fn as_observable(&self) -> &dyn ObservableEphemerisSource {
        self.inner.as_observable()
    }
}

#[wasm_bindgen]
impl EphemerisSource {
    /// Time scale this source's epochs are queried in, or `undefined` when undeclared.
    #[wasm_bindgen(getter, js_name = queryTimeScale)]
    pub fn query_time_scale(&self) -> Option<TimeScale> {
        self.as_ephemeris().query_time_scale().map(Into::into)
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
        let sat = GnssSatelliteId::from_str(satellite)
            .map_err(|e| type_error(&format!("invalid satellite token {satellite:?}: {e}")))?;
        position_optional_clock_selected_at_j2000_s(
            self.as_ephemeris(),
            sat,
            t_j2000_s,
            selection_j2000_s,
        )
    }

    #[wasm_bindgen(js_name = __cloneHandle, skip_typescript)]
    pub fn clone_handle(&self) -> EphemerisSource {
        self.clone()
    }
}
