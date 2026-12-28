//! JPL/NAIF SPK (`.bsp`) binary ephemeris kernels: load an in-memory kernel and
//! query a body or spacecraft state (position km, velocity km/s) at an epoch.
//!
//! The reader resolves the segment chain connecting two NAIF body ids and
//! evaluates SPK Types 1, 2, 3, 5, 8, 9, 12, 13, 14, 15, 17, 18, 19, and 21
//! in little- and big-endian DAF kernels. Every number returned is exactly what
//! `sidereon-core`'s `astro::spk` reader produces; this binding only marshals
//! bytes in and the resolved state out.

use wasm_bindgen::prelude::*;

use sidereon_core::astro::spk::{
    self as core_spk, inertial_frame_name, inertial_frame_rotation, parse_daf_spk, DafByteOrder,
    Spk as CoreSpk, SpkError, SpkKernels as CoreSpkKernels, SpkSegmentDescriptor, SpkStateVector,
};

use crate::astro_error::spk_error;
use crate::error::range_error;

/// A descriptor for one SPK segment as recorded in the DAF summary, in summary
/// order. Read via [`Spk.segments`].
#[wasm_bindgen]
pub struct SpkSegment(SpkSegmentDescriptor);

#[wasm_bindgen]
impl SpkSegment {
    /// Segment comment/name from the DAF summary record.
    #[wasm_bindgen(getter)]
    pub fn name(&self) -> String {
        self.0.name.clone()
    }

    /// Coverage start, ET/TDB seconds past J2000.
    #[wasm_bindgen(getter, js_name = startEt)]
    pub fn start_et(&self) -> f64 {
        self.0.start_et
    }

    /// Coverage stop, ET/TDB seconds past J2000.
    #[wasm_bindgen(getter, js_name = stopEt)]
    pub fn stop_et(&self) -> f64 {
        self.0.stop_et
    }

    /// NAIF target body id.
    #[wasm_bindgen(getter)]
    pub fn target(&self) -> i32 {
        self.0.target
    }

    /// NAIF center body id.
    #[wasm_bindgen(getter)]
    pub fn center(&self) -> i32 {
        self.0.center
    }

    /// NAIF reference-frame id.
    #[wasm_bindgen(getter)]
    pub fn frame(&self) -> i32 {
        self.0.frame
    }

    /// SPK segment data type (1, 2, 3, 5, 8, 9, 12, 13, 14, 15, 17, 18, 19, or 21
    /// for the supported evaluators).
    #[wasm_bindgen(getter, js_name = dataType)]
    pub fn data_type(&self) -> i32 {
        self.0.data_type
    }
}

/// The state of a target relative to a center, resolved from an SPK query.
/// Returned by [`Spk.state`].
#[wasm_bindgen]
pub struct SpkState {
    target: i32,
    center: i32,
    position: Vec<f64>,
    velocity: Vec<f64>,
    frame: i32,
}

impl From<sidereon_core::astro::spk::SpkState> for SpkState {
    fn from(state: sidereon_core::astro::spk::SpkState) -> Self {
        Self {
            target: state.target,
            center: state.center,
            position: state.position_km.to_vec(),
            velocity: state.velocity_km_s.to_vec(),
            frame: state.frame,
        }
    }
}

#[wasm_bindgen]
impl SpkState {
    /// NAIF target body id for the returned relative state.
    #[wasm_bindgen(getter)]
    pub fn target(&self) -> i32 {
        self.target
    }

    /// NAIF center body id for the returned relative state.
    #[wasm_bindgen(getter)]
    pub fn center(&self) -> i32 {
        self.center
    }

    /// Position of the target relative to the center as a `Float64Array`
    /// `[x, y, z]`, kilometres.
    #[wasm_bindgen(getter, js_name = positionKm)]
    pub fn position_km(&self) -> Vec<f64> {
        self.position.clone()
    }

    /// Velocity of the target relative to the center as a `Float64Array`
    /// `[vx, vy, vz]`, kilometres per second. Every supported segment type
    /// yields it: Types 3 and 21 store velocity, and for Type 2 it is the time
    /// derivative of the position Chebyshev expansion, as CSPICE `SPKE02`
    /// computes it.
    #[wasm_bindgen(getter, js_name = velocityKmS)]
    pub fn velocity_km_s(&self) -> Vec<f64> {
        self.velocity.clone()
    }

    /// NAIF reference-frame id of `positionKm` and `velocityKmS`: the frame
    /// requested with `stateInFrame`, or for `state` the frame of the first
    /// segment the query evaluated. A `target == center` query evaluates no
    /// segment and reports the requested frame, or 0.
    #[wasm_bindgen(getter)]
    pub fn frame(&self) -> i32 {
        self.frame
    }
}

/// A parsed in-memory JPL/NAIF SPK kernel.
///
/// Construct from the raw `.bsp` bytes (a `Uint8Array`), then query states with
/// [`Spk.state`] or inspect the segment table with [`Spk.segments`].
///
/// ```js
/// import init, { Spk } from "@neilberkman/sidereon";
/// await init();
/// const spk = new Spk(new Uint8Array(bspBytes));
/// const state = spk.state(20000433, 10, 757339200.0);
/// state.positionKm; // Float64Array [x, y, z] km
/// state.velocityKmS; // Float64Array [vx, vy, vz] km/s (or undefined)
/// ```
#[wasm_bindgen]
pub struct Spk {
    inner: CoreSpk,
}

impl Spk {
    pub(crate) fn core(&self) -> &CoreSpk {
        &self.inner
    }
}

#[wasm_bindgen]
impl Spk {
    #[wasm_bindgen(skip_typescript, js_name = __cloneSpkHandle)]
    pub fn __clone_spk_handle(&self) -> Spk {
        Spk {
            inner: self.inner.clone(),
        }
    }

    /// Parse an SPK/DAF kernel from its raw bytes (the full, decompressed
    /// `.bsp` file). Throws an `Error` if the bytes are not a supported SPK
    /// kernel.
    #[wasm_bindgen(constructor)]
    pub fn new(bytes: &[u8]) -> Result<Spk, JsValue> {
        let inner = CoreSpk::from_bytes(bytes).map_err(spk_error)?;
        Ok(Spk { inner })
    }

    /// Segment descriptors in DAF summary order.
    #[wasm_bindgen(getter)]
    pub fn segments(&self) -> Vec<SpkSegment> {
        self.inner
            .segments()
            .iter()
            .cloned()
            .map(SpkSegment)
            .collect()
    }

    /// Number of segments in the kernel.
    #[wasm_bindgen(getter, js_name = segmentCount)]
    pub fn segment_count(&self) -> usize {
        self.inner.segments().len()
    }

    /// The DAF internal name from the file record.
    #[wasm_bindgen(getter, js_name = internalName)]
    pub fn internal_name(&self) -> String {
        self.inner.file_record().internal_name.clone()
    }

    /// Query the state of NAIF `target` relative to NAIF `center` at `et`
    /// (ET/TDB seconds past J2000). Resolves the segment chain connecting the
    /// two bodies and evaluates SPK Types 1, 2, 3, 5, 8, 9, 12, 13, 14, 15, 17,
    /// 18, 19, and 21.
    ///
    /// Throws a `RangeError` if `et` is not finite, and an `Error` if the bodies
    /// are absent, unconnected, out of coverage, or in an unsupported segment.
    #[wasm_bindgen]
    pub fn state(&self, target: f64, center: f64, et: f64) -> Result<SpkState, JsValue> {
        let target = crate::error::i32_arg(target, "target")?;
        let center = crate::error::i32_arg(center, "center")?;

        if !et.is_finite() {
            return Err(range_error("et must be a finite number"));
        }
        self.inner
            .spk_state(target, center, et)
            .map(SpkState::from)
            .map_err(spk_error)
    }

    /// Query the state of `target` relative to `center` at `et` in the NAIF
    /// frame `frame`, as CSPICE `SPKGEO` does with its reference frame: the
    /// composed state is rotated into `frame` with the constant `IRFROT`
    /// rotation when it is expressed in another frame. Throws an `Error` for a
    /// rotation involving a frame outside NAIF inertial frames 1-21.
    #[wasm_bindgen(js_name = stateInFrame)]
    pub fn state_in_frame(
        &self,
        target: f64,
        center: f64,
        et: f64,
        frame: f64,
    ) -> Result<SpkState, JsValue> {
        let target = crate::error::i32_arg(target, "target")?;
        let center = crate::error::i32_arg(center, "center")?;
        let frame = crate::error::i32_arg(frame, "frame")?;

        if !et.is_finite() {
            return Err(range_error("et must be a finite number"));
        }
        self.inner
            .spk_state_in_frame(target, center, et, frame)
            .map(SpkState::from)
            .map_err(spk_error)
    }
}

/// SPK kernels in load order, queried with the NAIF segment-priority rules: a
/// segment in a later-loaded kernel takes precedence over every segment in an
/// earlier-loaded one, and within a kernel a later segment over an earlier
/// one, as CSPICE applies them across the files loaded with `FURNSH`.
#[wasm_bindgen]
pub struct SpkKernels {
    inner: CoreSpkKernels,
}

impl SpkKernels {
    pub(crate) fn core(&self) -> &CoreSpkKernels {
        &self.inner
    }
}

impl Default for SpkKernels {
    fn default() -> Self {
        Self::new()
    }
}

#[wasm_bindgen]
impl SpkKernels {
    #[wasm_bindgen(skip_typescript, js_name = __cloneSpkKernelsHandle)]
    pub fn __clone_spk_kernels_handle(&self) -> SpkKernels {
        SpkKernels {
            inner: self.inner.clone(),
        }
    }

    /// An empty kernel set.
    #[wasm_bindgen(constructor)]
    pub fn new() -> SpkKernels {
        SpkKernels {
            inner: CoreSpkKernels::new(),
        }
    }

    /// Parse and add a kernel from its raw `.bsp` bytes. It takes precedence
    /// over every kernel added before it. Throws an `Error` if the bytes are
    /// not a supported SPK kernel, leaving the set unchanged.
    #[wasm_bindgen(js_name = pushBytes)]
    pub fn push_bytes(&mut self, bytes: &[u8]) -> Result<(), JsValue> {
        self.inner.push_bytes(bytes).map_err(spk_error)
    }

    /// Add a copy of a parsed kernel. It takes precedence over every kernel
    /// added before it.
    pub fn push(&mut self, kernel: &Spk) {
        self.inner.push(kernel.inner.clone());
    }

    /// Number of kernels held.
    #[wasm_bindgen(getter)]
    pub fn length(&self) -> usize {
        self.inner.len()
    }

    /// Query the state of `target` relative to `center` at `et`, ET/TDB
    /// seconds past J2000, in the frame of the first segment evaluated.
    pub fn state(&self, target: f64, center: f64, et: f64) -> Result<SpkState, JsValue> {
        let target = crate::error::i32_arg(target, "target")?;
        let center = crate::error::i32_arg(center, "center")?;

        if !et.is_finite() {
            return Err(range_error("et must be a finite number"));
        }
        self.inner
            .spk_state(target, center, et)
            .map(SpkState::from)
            .map_err(spk_error)
    }

    /// Query the state of `target` relative to `center` at `et` in the NAIF
    /// frame `frame`.
    #[wasm_bindgen(js_name = stateInFrame)]
    pub fn state_in_frame(
        &self,
        target: f64,
        center: f64,
        et: f64,
        frame: f64,
    ) -> Result<SpkState, JsValue> {
        let target = crate::error::i32_arg(target, "target")?;
        let center = crate::error::i32_arg(center, "center")?;
        let frame = crate::error::i32_arg(frame, "frame")?;

        if !et.is_finite() {
            return Err(range_error("et must be a finite number"));
        }
        self.inner
            .spk_state_in_frame(target, center, et, frame)
            .map(SpkState::from)
            .map_err(spk_error)
    }
}

type SegmentEvaluator =
    fn(&[u8], DafByteOrder, &SpkSegmentDescriptor, f64) -> Result<SpkStateVector, SpkError>;

fn segment_evaluator(data_type: i32) -> Option<SegmentEvaluator> {
    Some(match data_type {
        1 => core_spk::evaluate_type1_state,
        2 => core_spk::evaluate_type2_state,
        3 => core_spk::evaluate_type3_state,
        5 => core_spk::evaluate_type5_state,
        8 => core_spk::evaluate_type8_state,
        9 => core_spk::evaluate_type9_state,
        12 => core_spk::evaluate_type12_state,
        13 => core_spk::evaluate_type13_state,
        14 => core_spk::evaluate_type14_state,
        15 => core_spk::evaluate_type15_state,
        17 => core_spk::evaluate_type17_state,
        18 => core_spk::evaluate_type18_state,
        19 => core_spk::evaluate_type19_state,
        21 => core_spk::evaluate_type21_state,
        _ => return None,
    })
}

/// The state of one segment by itself at `et` (TDB seconds past J2000), of its target
/// relative to its center and in its frame, without a search for a segment or a chain.
///
/// `bytes` is the kernel that holds the segment and `segment` one of `Spk.segments`. An
/// epoch outside the segment and a data type that has no evaluator throw.
#[wasm_bindgen(js_name = spkSegmentState)]
pub fn spk_segment_state(bytes: &[u8], segment: &SpkSegment, et: f64) -> Result<SpkState, JsValue> {
    if !et.is_finite() {
        return Err(range_error("et must be a finite number"));
    }
    let descriptor = &segment.0;
    let byte_order = parse_daf_spk(bytes)
        .map_err(spk_error)?
        .file_record
        .byte_order;
    let evaluate = segment_evaluator(descriptor.data_type).ok_or_else(|| {
        spk_error(SpkError::UnsupportedStateSegmentType {
            data_type: descriptor.data_type,
        })
    })?;
    let state = evaluate(bytes, byte_order, descriptor, et).map_err(spk_error)?;
    Ok(SpkState {
        target: descriptor.target,
        center: descriptor.center,
        position: state.position_km.to_vec(),
        velocity: state.velocity_km_s.to_vec(),
        frame: descriptor.frame,
    })
}

/// Name of NAIF built-in inertial frame `frame` (1-21), as CSPICE `IRFNAM`
/// gives it, or `undefined` outside that range.
#[wasm_bindgen(js_name = spkInertialFrameName)]
pub fn spk_inertial_frame_name(frame: f64) -> Result<Option<String>, JsValue> {
    let frame = crate::error::i32_arg(frame, "frame")?;
    Ok(inertial_frame_name(frame).map(str::to_owned))
}

/// CSPICE `IRFROT`: the constant rotation taking a vector expressed in NAIF
/// inertial frame `from` to the same vector in frame `to`, as a row-major
/// 3-by-3 `Float64Array`. Throws an `Error` when either frame lies outside
/// 1-21.
#[wasm_bindgen(js_name = spkInertialFrameRotation)]
pub fn spk_inertial_frame_rotation(from: f64, to: f64) -> Result<Vec<f64>, JsValue> {
    let from = crate::error::i32_arg(from, "from")?;
    let to = crate::error::i32_arg(to, "to")?;

    let matrix = inertial_frame_rotation(from, to).map_err(spk_error)?;
    Ok(matrix.iter().flatten().copied().collect())
}
