//! Zeros, crossings, extrema and state changes of a function of the caller.

use serde::Serialize;
use wasm_bindgen::prelude::*;

use sidereon_core::astro::events::root::{
    bisect_crossing_by_iterations as core_bisect_by_iterations, bisect_crossing_until,
    sign_change_bracketed as core_sign_change_bracketed,
};
use sidereon_core::astro::events::{
    CrossingDirection, EventFinder as CoreEventFinder, ExtremumKind,
};

use crate::callback::Callback;
use crate::error::{index_arg, range_error, to_plain_js};

#[wasm_bindgen(typescript_custom_section)]
const TS_EVENT_FINDER: &str = r#"
/** A time at which a function passes a threshold. */
export interface FunctionCrossing {
  timeSeconds: number;
  /** The value of the function at that time. */
  value: number;
  threshold: number;
  /** `"rising"` from below the threshold to it or above it. */
  direction: "rising" | "falling";
}

/** A local maximum or minimum of a function. */
export interface FunctionExtremum {
  timeSeconds: number;
  value: number;
  kind: "maximum" | "minimum";
}

/** A time at which a yes-or-no function changes. */
export interface FunctionStateChange {
  timeSeconds: number;
  previousState: boolean;
  nextState: boolean;
}
"#;

fn refused(error: impl std::fmt::Display) -> JsValue {
    range_error(&error.to_string())
}

fn middle(low: f64, high: f64) -> f64 {
    (low + high) * 0.5
}

fn check_bracket(function: &Callback<'_>, low: f64, high: f64) -> Result<(), JsValue> {
    for (name, value) in [("low", low), ("high", high)] {
        if !value.is_finite() {
            return Err(range_error(&format!("{name} must be finite")));
        }
    }
    if high < low {
        return Err(range_error("high must not be before low"));
    }
    let ends = [low, high].map(|time| function.number(time));
    // The caller of this function raises an exception of the function.
    if !function.failed() && !core_sign_change_bracketed(ends[0], ends[1]).map_err(refused)? {
        return Err(range_error(
            "the function has the same sign at low and high",
        ));
    }
    Ok(())
}

/// Whether zero lies between two values of a function. Zero itself counts as positive.
///
/// A value that is not finite throws a `RangeError`.
#[wasm_bindgen(js_name = signChangeBracketed)]
pub fn sign_change_bracketed(low_value: f64, high_value: f64) -> Result<bool, JsValue> {
    core_sign_change_bracketed(low_value, high_value).map_err(refused)
}

/// The time between `low` and `high` at which `fn(time)` changes its sign, by halving the
/// interval until it is no wider than `tolerance`.
///
/// The result is the middle of the last interval. A `tolerance` of 0 ends at neighbouring
/// numbers. An exception of the function is raised as it is. A function with the same sign
/// at both ends, a value that is not finite and a `high` before `low` throw a `RangeError`.
#[wasm_bindgen(js_name = bisectCrossing)]
pub fn bisect_crossing(
    #[wasm_bindgen(js_name = fn, unchecked_param_type = "(time: number) => number")]
    function: &js_sys::Function,
    low: f64,
    high: f64,
    tolerance: f64,
) -> Result<f64, JsValue> {
    if !(tolerance.is_finite() && tolerance >= 0.0) {
        return Err(range_error("tolerance must be finite and not negative"));
    }
    let called = Callback::new(function);
    check_bracket(&called, low, high)?;
    let found = bisect_crossing_until(
        low,
        high,
        |time| called.number(time),
        middle,
        |low, high| called.failed() || (high - low).abs() <= tolerance,
    );
    called.raised(found, refused)
}

/// `bisectCrossing` with a number of halvings in place of a tolerance.
#[wasm_bindgen(js_name = bisectCrossingByIterations)]
pub fn bisect_crossing_by_iterations(
    #[wasm_bindgen(js_name = fn, unchecked_param_type = "(time: number) => number")]
    function: &js_sys::Function,
    low: f64,
    high: f64,
    iterations: f64,
) -> Result<f64, JsValue> {
    let iterations = index_arg(iterations, "iterations")?;
    let called = Callback::new(function);
    check_bracket(&called, low, high)?;
    let found =
        core_bisect_by_iterations(low, high, iterations, |time| called.number(time), middle);
    called.raised(found, refused)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CrossingJs {
    time_seconds: f64,
    value: f64,
    threshold: f64,
    direction: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ExtremumJs {
    time_seconds: f64,
    value: f64,
    kind: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StateChangeJs {
    time_seconds: f64,
    previous_state: bool,
    next_state: bool,
}

/// A search for the events of a function of the caller in a window of time.
///
/// The function is called with a time in seconds at every `stepSeconds` of the window and
/// then between two steps until the time of an event is known to `timeToleranceSeconds`. Two
/// events within one step can stay unseen. An exception of the function is raised as it is,
/// and the finder stays usable. A value that is not finite throws a `RangeError`.
#[wasm_bindgen]
#[derive(Clone, Copy)]
pub struct EventFinder(CoreEventFinder);

#[wasm_bindgen]
impl EventFinder {
    /// A window that ends before it starts, and a step or a tolerance that is not positive,
    /// throw a `RangeError`.
    #[wasm_bindgen(constructor)]
    pub fn new(
        start_seconds: f64,
        end_seconds: f64,
        step_seconds: f64,
        time_tolerance_seconds: f64,
    ) -> Result<EventFinder, JsValue> {
        CoreEventFinder::new(
            start_seconds,
            end_seconds,
            step_seconds,
            time_tolerance_seconds,
        )
        .map(Self)
        .map_err(refused)
    }

    /// Start of the window.
    #[wasm_bindgen(getter, js_name = startSeconds)]
    pub fn start_seconds(&self) -> f64 {
        self.0.start_seconds()
    }

    /// End of the window.
    #[wasm_bindgen(getter, js_name = endSeconds)]
    pub fn end_seconds(&self) -> f64 {
        self.0.end_seconds()
    }

    /// Step of the search.
    #[wasm_bindgen(getter, js_name = stepSeconds)]
    pub fn step_seconds(&self) -> f64 {
        self.0.step_seconds()
    }

    /// Tolerance of the times of the events.
    #[wasm_bindgen(getter, js_name = timeToleranceSeconds)]
    pub fn time_tolerance_seconds(&self) -> f64 {
        self.0.time_tolerance_seconds()
    }

    /// The times at which a function passes `threshold`.
    #[wasm_bindgen(js_name = findCrossings, unchecked_return_type = "FunctionCrossing[]")]
    pub fn find_crossings(
        &self,
        #[wasm_bindgen(js_name = fn, unchecked_param_type = "(timeSeconds: number) => number")]
        function: &js_sys::Function,
        threshold: f64,
    ) -> Result<JsValue, JsValue> {
        let finder = self.0;
        let called = Callback::new(function);
        let found = finder.find_crossings(|time: f64| called.number(time), threshold);
        let events: Vec<_> = called
            .raised(found, refused)?
            .into_iter()
            .map(|event| CrossingJs {
                time_seconds: event.time_seconds,
                value: event.value,
                threshold: event.threshold,
                direction: match event.direction {
                    CrossingDirection::Rising => "rising",
                    CrossingDirection::Falling => "falling",
                },
            })
            .collect();
        to_plain_js(&events, "the crossings")
    }

    /// The local maxima and minima of a function.
    #[wasm_bindgen(js_name = findExtrema, unchecked_return_type = "FunctionExtremum[]")]
    pub fn find_extrema(
        &self,
        #[wasm_bindgen(js_name = fn, unchecked_param_type = "(timeSeconds: number) => number")]
        function: &js_sys::Function,
    ) -> Result<JsValue, JsValue> {
        let finder = self.0;
        let called = Callback::new(function);
        let found = finder.find_extrema(|time: f64| called.number(time));
        let events: Vec<_> = called
            .raised(found, refused)?
            .into_iter()
            .map(|event| ExtremumJs {
                time_seconds: event.time_seconds,
                value: event.value,
                kind: match event.kind {
                    ExtremumKind::Maximum => "maximum",
                    ExtremumKind::Minimum => "minimum",
                },
            })
            .collect();
        to_plain_js(&events, "the extrema")
    }

    /// The times at which a function that returns a boolean changes.
    #[wasm_bindgen(js_name = findStateChanges, unchecked_return_type = "FunctionStateChange[]")]
    pub fn find_state_changes(
        &self,
        #[wasm_bindgen(js_name = fn, unchecked_param_type = "(timeSeconds: number) => boolean")]
        function: &js_sys::Function,
    ) -> Result<JsValue, JsValue> {
        let finder = self.0;
        let called = Callback::new(function);
        let found = finder.find_state_changes(|time: f64| called.flag(time));
        let events: Vec<_> = called
            .raised(found, refused)?
            .into_iter()
            .map(|event| StateChangeJs {
                time_seconds: event.time_seconds,
                previous_state: event.previous_state,
                next_state: event.next_state,
            })
            .collect();
        to_plain_js(&events, "the state changes")
    }
}
