//! RTCM 3 decoding of a stream that arrives in parts.

use js_sys::{Array, Object, Reflect};
use sidereon_core::rtcm::{Message, SsrStreamAssembler};
use wasm_bindgen::prelude::*;

use crate::rtcm::{message_to_js, rtcm_policy, stream_diagnostics_to_js};

#[wasm_bindgen(typescript_custom_section)]
const TYPES: &str = r#"
/** A frame of an RTCM 3 stream: its message, or the error that refused its body. */
export type RtcmDecodedFrame =
  | { message: RtcmMessage; error: null }
  | { message: null; error: Error };
"#;

/// Decodes an RTCM 3 stream from the chunks in which it arrives, such as those of a
/// WebSocket. A frame can lie across chunks. The caller frees it.
#[wasm_bindgen]
pub struct RtcmStreamDecoder {
    inner: SsrStreamAssembler,
}

fn frames(results: Vec<sidereon_core::Result<Message>>) -> Result<Array, JsValue> {
    let frames = Array::new();
    for result in results {
        let (message, error) = match result {
            Ok(message) => (message_to_js(&message)?, JsValue::NULL),
            Err(error) => (JsValue::NULL, crate::core_error::core_error_js(&error)),
        };
        let frame = Object::new();
        Reflect::set(&frame, &"message".into(), &message)?;
        Reflect::set(&frame, &"error".into(), &error)?;
        frames.push(&frame);
    }
    Ok(frames)
}

#[wasm_bindgen]
impl RtcmStreamDecoder {
    /// `policy` is that of `decodeRtcmStream`: `"strict"`, the default, refuses a frame that
    /// departs from RTCM 3, and `"lenient"` reads it and reports the departure.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_optional_param_type = "\"strict\" | \"lenient\" | null")]
        policy: Option<String>,
    ) -> Result<RtcmStreamDecoder, JsValue> {
        Ok(Self {
            inner: SsrStreamAssembler::with_policy(rtcm_policy(policy)?),
        })
    }

    /// Take the next bytes and return the frames that are complete with them, in order. The
    /// bytes of an incomplete frame stay for the next call.
    #[wasm_bindgen(unchecked_return_type = "RtcmDecodedFrame[]")]
    pub fn push(&mut self, bytes: &[u8]) -> Result<Array, JsValue> {
        frames(self.inner.push(bytes))
    }

    /// Read the bytes that are left as the end of the stream. A frame can lie behind a byte
    /// that only looked like the start of a longer one.
    #[wasm_bindgen(unchecked_return_type = "RtcmDecodedFrame[]")]
    pub fn finish(&mut self) -> Result<Array, JsValue> {
        frames(self.inner.finish())
    }

    /// What was skipped or departed from RTCM 3 in all chunks so far. The offsets count from
    /// the first byte of the stream.
    #[wasm_bindgen(getter, unchecked_return_type = "RtcmStreamDiagnostics")]
    pub fn diagnostics(&self) -> Result<JsValue, JsValue> {
        stream_diagnostics_to_js(self.inner.diagnostics())
    }

    /// The number of bytes that wait for the rest of their frame.
    #[wasm_bindgen(getter, js_name = retainedLength)]
    pub fn retained_length(&self) -> usize {
        self.inner.retained_len()
    }
}
