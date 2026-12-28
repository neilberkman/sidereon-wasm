//! Functions of the caller that a calculation evaluates.

use std::cell::RefCell;

use wasm_bindgen::prelude::*;

use crate::error::type_error;

/// A function of the caller. After its first exception it is not called again.
pub(crate) struct Callback<'a> {
    function: &'a js_sys::Function,
    failure: RefCell<Option<JsValue>>,
}

impl<'a> Callback<'a> {
    pub(crate) fn new(function: &'a js_sys::Function) -> Self {
        Self {
            function,
            failure: RefCell::new(None),
        }
    }

    pub(crate) fn failed(&self) -> bool {
        self.failure.borrow().is_some()
    }

    /// What `read` takes from the value at `time`, or `None` from the first exception on.
    fn at<T>(&self, time: f64, read: impl FnOnce(&JsValue) -> Result<T, JsValue>) -> Option<T> {
        if self.failed() {
            return None;
        }
        self.function
            .call1(&JsValue::UNDEFINED, &JsValue::from_f64(time))
            .and_then(|value| read(&value))
            .map_err(|error| self.failure.replace(Some(error)))
            .ok()
    }

    /// The number at a time. A value that is not a number is an error of the function.
    pub(crate) fn number(&self, time: f64) -> f64 {
        self.at(time, |value| {
            value
                .as_f64()
                .ok_or_else(|| type_error("the function must return a number"))
        })
        .unwrap_or(f64::NAN)
    }

    /// The boolean at a time.
    pub(crate) fn flag(&self, time: f64) -> bool {
        self.at(time, |value| {
            value
                .as_bool()
                .ok_or_else(|| type_error("the function must return a boolean"))
        })
        .unwrap_or(false)
    }

    /// `result`, or the exception of the function as it is.
    pub(crate) fn raised<T, E>(
        self,
        result: Result<T, E>,
        refused: impl FnOnce(E) -> JsValue,
    ) -> Result<T, JsValue> {
        match self.failure.into_inner() {
            Some(error) => Err(error),
            None => result.map_err(refused),
        }
    }
}
