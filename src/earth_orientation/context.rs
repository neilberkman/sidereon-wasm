use super::*;
use crate::de::DeEphemeris;
use sidereon_core::astro::propagator::PropagationContext as CoreContext;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};

thread_local! {
    static NEXT_PROPAGATION_CONTEXT_ID: Cell<u64> = const { Cell::new(1) };
    static PROPAGATION_CONTEXT_REGISTRY: RefCell<HashMap<u64, Weak<CoreContext>>> =
        RefCell::new(HashMap::new());
}

/// Optional external ephemeris and terrestrial orientation for force evaluation.
#[wasm_bindgen]
pub struct PropagationContext {
    id: u64,
    pub(crate) inner: CoreContext,
    _registry_hold: Rc<CoreContext>,
    de: Option<Arc<sidereon_core::astro::de::DeEphemeris>>,
}

impl PropagationContext {
    fn from_parts(
        inner: CoreContext,
        de: Option<Arc<sidereon_core::astro::de::DeEphemeris>>,
    ) -> Self {
        let id = NEXT_PROPAGATION_CONTEXT_ID.with(|next| {
            let current = next.get();
            next.set(current.wrapping_add(1).max(1));
            current
        });
        let hold = Rc::new(inner.clone());
        let weak = Rc::downgrade(&hold);
        PROPAGATION_CONTEXT_REGISTRY.with(|reg| {
            reg.borrow_mut().insert(id, weak);
        });
        Self {
            id,
            inner,
            _registry_hold: hold,
            de,
        }
    }
}

impl Default for PropagationContext {
    fn default() -> Self {
        Self::from_parts(CoreContext::default(), None)
    }
}

impl Clone for PropagationContext {
    fn clone(&self) -> Self {
        Self::from_parts(self.inner.clone(), self.de.clone())
    }
}

impl Drop for PropagationContext {
    fn drop(&mut self) {
        PROPAGATION_CONTEXT_REGISTRY.with(|reg| {
            reg.borrow_mut().remove(&self.id);
        });
    }
}

/// Clone a [`CoreContext`] from a live [`PropagationContext`] JS handle without
/// consuming the handle. Refuses freed or unrelated handles.
pub(crate) fn clone_propagation_context_from_js(value: &JsValue) -> Result<CoreContext, JsValue> {
    if !value.is_object() || value.is_null() {
        return Err(type_error(
            "propagationContext must be a PropagationContext handle",
        ));
    }
    let ptr = crate::handles::pointer(value)?;
    let Some(raw_ptr) = ptr.as_f64() else {
        return Err(type_error(
            "propagationContext must be a PropagationContext handle",
        ));
    };
    if raw_ptr == 0.0 {
        return Err(type_error("PropagationContext handle has been freed"));
    }
    let token_val = crate::handles::token(value, "PropagationContext")?;
    let Some(token_num) = token_val.as_f64() else {
        return Err(type_error(
            "propagationContext wasm handle is not a PropagationContext",
        ));
    };
    let id = token_num as u64;
    PROPAGATION_CONTEXT_REGISTRY
        .with(|reg| {
            reg.borrow()
                .get(&id)
                .and_then(Weak::upgrade)
                .map(|rc| (*rc).clone())
        })
        .ok_or_else(|| type_error("PropagationContext handle has been freed"))
}

#[wasm_bindgen]
impl PropagationContext {
    #[wasm_bindgen(js_name = __propagationContextToken, skip_typescript)]
    pub fn __propagation_context_token(&self) -> f64 {
        self.id as f64
    }

    #[wasm_bindgen(js_name = __cloneHandle, skip_typescript)]
    pub fn clone_handle(&self) -> Self {
        self.clone()
    }

    /// Build an empty context using the core defaults.
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self::default()
    }

    /// Use a DE ephemeris for Sun and Moon positions during propagation.
    #[wasm_bindgen(js_name = withDeEphemeris)]
    pub fn with_de_ephemeris(&self, ephemeris: &DeEphemeris) -> Self {
        Self::from_parts(
            self.inner.clone().with_de_ephemeris(ephemeris.0.clone()),
            Some(ephemeris.0.clone()),
        )
    }

    /// Return the attached ephemeris if supplied.
    #[wasm_bindgen(js_name = deEphemeris)]
    pub fn de_ephemeris(&self) -> Option<DeEphemeris> {
        self.de.clone().map(DeEphemeris)
    }

    /// Use the IERS 2010 provider for the terrestrial frame during propagation.
    #[wasm_bindgen(js_name = withBodyFixedFrameProvider)]
    pub fn with_body_fixed_frame_provider(
        &self,
        provider: &Iers2010EarthOrientationProvider,
    ) -> Self {
        Self::from_parts(
            self.inner
                .clone()
                .with_body_fixed_frame_provider(provider.0.clone()),
            self.de.clone(),
        )
    }

    /// Use a [`PolarMotionSeriesEarthOrientationProvider`] for the terrestrial
    /// frame during propagation.
    #[wasm_bindgen(js_name = withPolarMotionSeriesProvider)]
    pub fn with_polar_motion_series_provider(
        &self,
        provider: &PolarMotionSeriesEarthOrientationProvider,
    ) -> Self {
        Self::from_parts(
            self.inner
                .clone()
                .with_body_fixed_frame_provider(provider.0.clone()),
            self.de.clone(),
        )
    }

    /// First recorded departure from UT1 coverage, if any.
    #[wasm_bindgen(js_name = ut1Departure, unchecked_return_type = "Ut1DegradeReason | undefined")]
    pub fn ut1_departure(&self) -> Option<String> {
        self.inner
            .ut1_departure()
            .map(|reason| degrade_reason_label(reason).to_owned())
    }
}
