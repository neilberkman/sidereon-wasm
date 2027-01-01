//! Body-fixed reference frames for the Sun, Moon, planets, and natural
//! satellites: IAU WGCCRE 2015 rotational models, NAIF binary PCK readers
//! (types 2, 3, and 20), lunar PA/ME frames (DE421 and DE440), reference
//! ellipsoids, planetocentric and planetographic coordinates, sub-observer
//! points, illumination angles, and surface observers.
//!
//! Every body-fixed position and state carries its [`BodyFixedFrame`], and
//! every body-centered inertial position and state carries its NAIF
//! `centerBodyId`, keeping planetary and lunar coordinates distinct from Earth
//! ITRF/WGS84 types and rejecting cross-frame or cross-body mixing with typed
//! errors.

use serde_json::json;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

use sidereon_core::astro::body_frames::{
    body_fixed_to_planetocentric as core_body_fixed_to_planetocentric,
    body_fixed_to_planetographic as core_body_fixed_to_planetographic,
    iau_orientation as core_iau_orientation, iau_orientation_angles as core_iau_orientation_angles,
    iau_orientation_by_naif_id as core_iau_orientation_by_naif_id,
    moon_me_orientation_from_kernels as core_moon_me_orientation_from_kernels,
    moon_me_orientation_from_pck as core_moon_me_orientation_from_pck,
    moon_me_to_pa_matrix as core_moon_me_to_pa_matrix,
    moon_me_to_pa_orientation as core_moon_me_to_pa_orientation,
    moon_me_to_pa_position as core_moon_me_to_pa_position,
    moon_me_to_pa_state as core_moon_me_to_pa_state,
    moon_pa_orientation_from_kernels as core_moon_pa_orientation_from_kernels,
    moon_pa_orientation_from_pck as core_moon_pa_orientation_from_pck,
    moon_pa_to_me_matrix as core_moon_pa_to_me_matrix,
    moon_pa_to_me_orientation as core_moon_pa_to_me_orientation,
    moon_pa_to_me_position as core_moon_pa_to_me_position,
    moon_pa_to_me_state as core_moon_pa_to_me_state,
    observe_from_body_surface as core_observe_from_body_surface,
    parse_daf_pck as core_parse_daf_pck,
    planetocentric_surface_to_body_fixed as core_planetocentric_surface_to_body_fixed,
    planetocentric_to_body_fixed as core_planetocentric_to_body_fixed,
    planetographic_to_body_fixed as core_planetographic_to_body_fixed,
    sub_observer_point_on_body as core_sub_observer_point_on_body,
    surface_illumination_angles as core_surface_illumination_angles, BinaryPck as CoreBinaryPck,
    BinaryPckKernels as CoreBinaryPckKernels, BodyEllipsoid as CoreBodyEllipsoid,
    BodyFixedFrame as CoreBodyFixedFrame, BodyFixedPositionKm as CoreBodyFixedPositionKm,
    BodyFixedStateKm as CoreBodyFixedStateKm, BodyFrameError as CoreBodyFrameError,
    BodyInertialPositionKm as CoreBodyInertialPositionKm,
    BodyInertialStateKm as CoreBodyInertialStateKm, BodyObserveError as CoreBodyObserveError,
    BodyObserveOptions as CoreBodyObserveOptions, BodyOrientation as CoreBodyOrientation,
    BodySurfaceLookAngle as CoreBodySurfaceLookAngle,
    BodySurfaceObservation as CoreBodySurfaceObservation,
    BodySurfaceObserver as CoreBodySurfaceObserver, BodyTarget as CoreBodyTarget,
    DafPck as CoreDafPck, IauBody as CoreIauBody, IauOrientationAngles as CoreIauOrientationAngles,
    IlluminationAngles as CoreIlluminationAngles, LocalEnuBasis as CoreLocalEnuBasis,
    MoonFrameSeries as CoreMoonFrameSeries, PckError as CorePckError,
    PckSegmentDescriptor as CorePckSegmentDescriptor, PckTransform as CorePckTransform,
    PlanetocentricPosition as CorePlanetocentricPosition,
    PlanetographicPosition as CorePlanetographicPosition,
    PositiveLongitudeSense as CorePositiveLongitudeSense, SubPointMethod as CoreSubPointMethod,
    SubPointResult as CoreSubPointResult, MOON_MEAN_RADIUS_KM, MOON_ME_DE421_FRAME_ID,
    MOON_ME_DE440_ME421_FRAME_ID, MOON_PA_DE421_FRAME_ID, MOON_PA_DE440_FRAME_ID, NAIF_MOON_ID,
};
use sidereon_core::astro::spk::{DafByteOrder, DafFileRecord};

use crate::astro_error::spk_cause;
use crate::error::{
    enum_arg, i32_arg, reject_unknown_keys, result_object, to_plain_js, type_error, typed_error,
};
use crate::label::upper_snake_variant;
use crate::marshal::{mat3_flat, vec3};
use crate::spk::{Spk, SpkKernels};

#[wasm_bindgen(typescript_custom_section)]
const TS_BODY_FRAMES: &str = r#"
export type BodyFixedFrameDescriptor =
  | { kind: "iau"; body: IauBody; centerBodyId: number }
  | { kind: "moonPa"; series: MoonFrameSeries; centerBodyId: number }
  | { kind: "moonMe"; series: MoonFrameSeries; centerBodyId: number }
  | { kind: "pckFrame"; frameId: number; bodyId: number; centerBodyId: number };

export interface DafFileRecordInfo {
  readonly idWord: string;
  readonly fileType: string;
  readonly doubleComponents: number;
  readonly integerComponents: number;
  readonly internalName: string;
  readonly forwardRecord: number;
  readonly backwardRecord: number;
  readonly freeAddress: number;
  readonly byteOrder: "littleEndian" | "bigEndian";
  readonly binaryFormat: string;
}

export interface NearestPointResult {
  readonly pointKm: Float64Array;
  readonly altitudeKm: number;
}

export type BodyObserveOptionsInput =
  | "apparent"
  | "astrometric"
  | "geometric"
  | {
      lightTime?: boolean | null;
      deflection?: boolean | null;
      aberration?: boolean | null;
    };

export type BodyTargetInput =
  | { kind: "spk"; kernel: Spk; naifId: number }
  | { kind: "spkKernels"; kernels: SpkKernels; naifId: number }
  | {
      kind: "barycentricState";
      kernel: Spk;
      positionKm: Vec3;
      velocityKmS: Vec3;
    }
  | {
      kind: "directBarycentricStates";
      observerBodyPositionKm: Vec3;
      observerBodyVelocityKmS: Vec3;
      targetPositionKm: Vec3;
      targetVelocityKmS: Vec3;
      sunPositionKm?: Vec3 | null;
    };

export type BodyFrameErrorDetail =
  | { kind: "INVALID_INPUT"; field: string; reason: string }
  | { kind: "UNKNOWN_BODY"; naifId: number }
  | {
      kind: "FRAME_MISMATCH";
      expected: BodyFixedFrameDescriptor;
      actual: BodyFixedFrameDescriptor;
    }
  | { kind: "CENTER_MISMATCH"; expected: number; actual: number }
  | { kind: "DEGENERATE_GEOMETRY"; reason: string }
  | { kind: "NON_FINITE" }
  | { kind: string };

export interface BodyFrameError extends Error {
  readonly name: "BodyFrameError";
  readonly kind: BodyFrameErrorDetail["kind"];
  readonly detail: BodyFrameErrorDetail;
}

export type PckErrorDetail =
  | { kind: "IO"; path: string; message: string }
  | { kind: "TRUNCATED"; context: string; needed: number; actual: number }
  | { kind: "UNSUPPORTED_DAF_ID"; idWord: string }
  | { kind: "UNSUPPORTED_BINARY_FORMAT"; binaryFormat: string }
  | { kind: "UNSUPPORTED_SUMMARY_SHAPE"; nd: number; ni: number }
  | { kind: "INVALID_FIELD"; field: string; value: number }
  | { kind: "INVALID_DOUBLE_FIELD"; field: string; value: AstroExactFloat }
  | { kind: "UNKNOWN_FRAME"; frameId: number }
  | { kind: "OUT_OF_COVERAGE"; et: AstroExactFloat; startEt: AstroExactFloat; stopEt: AstroExactFloat }
  | { kind: "COVERAGE_GAP"; frameId: number; et: AstroExactFloat }
  | { kind: "UNSUPPORTED_SEGMENT_TYPE"; dataType: number }
  | { kind: "INVALID_SEGMENT_LAYOUT"; context: string }
  | { kind: "NON_INERTIAL_FRAME_ROTATION"; from: number; to: number }
  | { kind: "NON_FINITE" }
  | { kind: string };

export interface PckError extends Error {
  readonly name: "PckError";
  readonly kind: PckErrorDetail["kind"];
  readonly detail: PckErrorDetail;
}

export type BodyObserveErrorDetail =
  | { kind: "BODY_FRAME"; message: string; cause: BodyFrameErrorDetail }
  | { kind: "SPK"; message: string; cause: SpkErrorCause }
  | {
      kind: "OBSERVER_SPEED_EXCEEDS_LIMIT";
      speedKmS: number;
      limitKmS: number;
      speedKmSExact: AstroExactFloat;
    }
  | { kind: "NON_FINITE" }
  | { kind: "DEGENERATE_GEOMETRY" }
  | { kind: string };

export interface BodyObserveError extends Error {
  readonly name: "BodyObserveError";
  readonly kind: BodyObserveErrorDetail["kind"];
  readonly detail: BodyObserveErrorDetail;
}
"#;

// ---- Constants --------------------------------------------------------------

/// NAIF integer body identifier for the Moon (`301`).
#[wasm_bindgen(js_name = naifMoonId)]
pub fn naif_moon_id() -> i32 {
    NAIF_MOON_ID
}

/// IAU 2015 mean lunar radius in kilometres (`1737.4`).
#[wasm_bindgen(js_name = moonMeanRadiusKm)]
pub fn moon_mean_radius_km() -> f64 {
    MOON_MEAN_RADIUS_KM
}

/// NAIF binary PCK frame ID for `MOON_PA_DE421` (`31006`).
#[wasm_bindgen(js_name = moonPaDe421FrameId)]
pub fn moon_pa_de421_frame_id() -> i32 {
    MOON_PA_DE421_FRAME_ID
}

/// NAIF fixed-offset frame ID for `MOON_ME_DE421` (`31007`).
#[wasm_bindgen(js_name = moonMeDe421FrameId)]
pub fn moon_me_de421_frame_id() -> i32 {
    MOON_ME_DE421_FRAME_ID
}

/// NAIF binary PCK frame ID for `MOON_PA_DE440` (`31008`).
#[wasm_bindgen(js_name = moonPaDe440FrameId)]
pub fn moon_pa_de440_frame_id() -> i32 {
    MOON_PA_DE440_FRAME_ID
}

/// NAIF fixed-offset frame ID for `MOON_ME_DE440_ME421` (`31009`).
#[wasm_bindgen(js_name = moonMeDe440Me421FrameId)]
pub fn moon_me_de440_me421_frame_id() -> i32 {
    MOON_ME_DE440_ME421_FRAME_ID
}

// ---- Enums ------------------------------------------------------------------

/// Natural body with an IAU WGCCRE 2015 rotational model from `pck00011.tpc`.
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum IauBody {
    Sun = 0,
    Mercury = 1,
    Venus = 2,
    Moon = 3,
    Earth = 4,
    Phobos = 5,
    Deimos = 6,
    Mars = 7,
    Io = 8,
    Europa = 9,
    Ganymede = 10,
    Callisto = 11,
    Amalthea = 12,
    Thebe = 13,
    Adrastea = 14,
    Metis = 15,
    Jupiter = 16,
    Mimas = 17,
    Enceladus = 18,
    Tethys = 19,
    Dione = 20,
    Rhea = 21,
    Titan = 22,
    Iapetus = 23,
    Phoebe = 24,
    Janus = 25,
    Epimetheus = 26,
    Helene = 27,
    Telesto = 28,
    Calypso = 29,
    Atlas = 30,
    Prometheus = 31,
    Pandora = 32,
    Pan = 33,
    Saturn = 34,
    Ariel = 35,
    Umbriel = 36,
    Titania = 37,
    Oberon = 38,
    Miranda = 39,
    Cordelia = 40,
    Ophelia = 41,
    Bianca = 42,
    Cressida = 43,
    Desdemona = 44,
    Juliet = 45,
    Portia = 46,
    Rosalind = 47,
    Belinda = 48,
    Puck = 49,
    Uranus = 50,
    Triton = 51,
    Naiad = 52,
    Thalassa = 53,
    Despina = 54,
    Galatea = 55,
    Larissa = 56,
    Proteus = 57,
    Neptune = 58,
    Charon = 59,
    Pluto = 60,
}

const IAU_BODIES: &[IauBody] = &[
    IauBody::Sun,
    IauBody::Mercury,
    IauBody::Venus,
    IauBody::Moon,
    IauBody::Earth,
    IauBody::Phobos,
    IauBody::Deimos,
    IauBody::Mars,
    IauBody::Io,
    IauBody::Europa,
    IauBody::Ganymede,
    IauBody::Callisto,
    IauBody::Amalthea,
    IauBody::Thebe,
    IauBody::Adrastea,
    IauBody::Metis,
    IauBody::Jupiter,
    IauBody::Mimas,
    IauBody::Enceladus,
    IauBody::Tethys,
    IauBody::Dione,
    IauBody::Rhea,
    IauBody::Titan,
    IauBody::Iapetus,
    IauBody::Phoebe,
    IauBody::Janus,
    IauBody::Epimetheus,
    IauBody::Helene,
    IauBody::Telesto,
    IauBody::Calypso,
    IauBody::Atlas,
    IauBody::Prometheus,
    IauBody::Pandora,
    IauBody::Pan,
    IauBody::Saturn,
    IauBody::Ariel,
    IauBody::Umbriel,
    IauBody::Titania,
    IauBody::Oberon,
    IauBody::Miranda,
    IauBody::Cordelia,
    IauBody::Ophelia,
    IauBody::Bianca,
    IauBody::Cressida,
    IauBody::Desdemona,
    IauBody::Juliet,
    IauBody::Portia,
    IauBody::Rosalind,
    IauBody::Belinda,
    IauBody::Puck,
    IauBody::Uranus,
    IauBody::Triton,
    IauBody::Naiad,
    IauBody::Thalassa,
    IauBody::Despina,
    IauBody::Galatea,
    IauBody::Larissa,
    IauBody::Proteus,
    IauBody::Neptune,
    IauBody::Charon,
    IauBody::Pluto,
];

impl From<IauBody> for CoreIauBody {
    fn from(v: IauBody) -> Self {
        CoreIauBody::ALL[v as usize]
    }
}

impl From<CoreIauBody> for IauBody {
    fn from(v: CoreIauBody) -> Self {
        let idx = CoreIauBody::ALL
            .iter()
            .position(|&candidate| candidate == v)
            .unwrap_or(0);
        IAU_BODIES[idx]
    }
}

fn parse_iau_body(value: f64, field: &str) -> Result<CoreIauBody, JsValue> {
    Ok(enum_arg(value, field, "IauBody", IAU_BODIES)?.into())
}

/// JPL ephemeris series defining a lunar Principal-Axis / Mean-Earth frame pair.
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MoonFrameSeries {
    /// JPL DE421 (`MOON_PA_DE421` / `MOON_ME_DE421`).
    De421 = 0,
    /// JPL DE440 (`MOON_PA_DE440` / `MOON_ME_DE440_ME421`).
    De440 = 1,
}

const MOON_FRAME_SERIES: &[MoonFrameSeries] = &[MoonFrameSeries::De421, MoonFrameSeries::De440];

impl From<MoonFrameSeries> for CoreMoonFrameSeries {
    fn from(v: MoonFrameSeries) -> Self {
        match v {
            MoonFrameSeries::De421 => Self::De421,
            MoonFrameSeries::De440 => Self::De440,
        }
    }
}

impl From<CoreMoonFrameSeries> for MoonFrameSeries {
    fn from(v: CoreMoonFrameSeries) -> Self {
        match v {
            CoreMoonFrameSeries::De421 => Self::De421,
            CoreMoonFrameSeries::De440 => Self::De440,
            _ => Self::De440,
        }
    }
}

fn parse_moon_frame_series(value: f64, field: &str) -> Result<CoreMoonFrameSeries, JsValue> {
    Ok(enum_arg(value, field, "MoonFrameSeries", MOON_FRAME_SERIES)?.into())
}

/// Direction in which planetographic longitude increases.
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PositiveLongitudeSense {
    /// Longitude increases eastward (Sun, Moon, Earth, and retrograde rotators).
    East = 0,
    /// Longitude increases westward (prograde rotators such as Mars and Mercury).
    West = 1,
}

const POSITIVE_LONGITUDE_SENSES: &[PositiveLongitudeSense] =
    &[PositiveLongitudeSense::East, PositiveLongitudeSense::West];

impl From<PositiveLongitudeSense> for CorePositiveLongitudeSense {
    fn from(v: PositiveLongitudeSense) -> Self {
        match v {
            PositiveLongitudeSense::East => Self::East,
            PositiveLongitudeSense::West => Self::West,
        }
    }
}

impl From<CorePositiveLongitudeSense> for PositiveLongitudeSense {
    fn from(v: CorePositiveLongitudeSense) -> Self {
        match v {
            CorePositiveLongitudeSense::East => Self::East,
            CorePositiveLongitudeSense::West => Self::West,
            _ => Self::East,
        }
    }
}

fn parse_longitude_sense(value: f64, field: &str) -> Result<CorePositiveLongitudeSense, JsValue> {
    Ok(enum_arg(
        value,
        field,
        "PositiveLongitudeSense",
        POSITIVE_LONGITUDE_SENSES,
    )?
    .into())
}

/// Method for defining the sub-observer point on a reference ellipsoid.
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SubPointMethod {
    /// Closest point on the ellipsoid (`NEAR POINT/ELLIPSOID`).
    NearPoint = 0,
    /// Intersection of the observer-to-body-center line (`INTERCEPT/ELLIPSOID`).
    Intercept = 1,
}

const SUB_POINT_METHODS: &[SubPointMethod] =
    &[SubPointMethod::NearPoint, SubPointMethod::Intercept];

impl From<SubPointMethod> for CoreSubPointMethod {
    fn from(v: SubPointMethod) -> Self {
        match v {
            SubPointMethod::NearPoint => Self::NearPoint,
            SubPointMethod::Intercept => Self::Intercept,
        }
    }
}

fn parse_sub_point_method(value: f64, field: &str) -> Result<CoreSubPointMethod, JsValue> {
    Ok(enum_arg(value, field, "SubPointMethod", SUB_POINT_METHODS)?.into())
}

// ---- Error Mapping ----------------------------------------------------------

fn exact_float(value: f64) -> serde_json::Value {
    json!({
        "decimal": value.to_string(),
        "bitsHex": format!("{:016x}", value.to_bits()),
    })
}

fn frame_descriptor_json(frame: CoreBodyFixedFrame) -> serde_json::Value {
    match frame {
        CoreBodyFixedFrame::Iau(body) => json!({
            "kind": "iau",
            "body": IauBody::from(body) as u32,
            "centerBodyId": frame.center_body_id(),
        }),
        CoreBodyFixedFrame::MoonPa(series) => json!({
            "kind": "moonPa",
            "series": MoonFrameSeries::from(series) as u32,
            "centerBodyId": frame.center_body_id(),
        }),
        CoreBodyFixedFrame::MoonMe(series) => json!({
            "kind": "moonMe",
            "series": MoonFrameSeries::from(series) as u32,
            "centerBodyId": frame.center_body_id(),
        }),
        CoreBodyFixedFrame::PckFrame { frame_id, body_id } => json!({
            "kind": "pckFrame",
            "frameId": frame_id,
            "bodyId": body_id,
            "centerBodyId": body_id,
        }),
        other => json!({
            "kind": upper_snake_variant(&other),
            "centerBodyId": other.center_body_id(),
        }),
    }
}

fn body_frame_detail(error: &CoreBodyFrameError) -> serde_json::Value {
    match error {
        CoreBodyFrameError::InvalidInput { field, reason } => json!({
            "kind": "INVALID_INPUT",
            "field": field,
            "reason": reason,
        }),
        CoreBodyFrameError::UnknownBody { naif_id } => json!({
            "kind": "UNKNOWN_BODY",
            "naifId": naif_id,
        }),
        CoreBodyFrameError::FrameMismatch { expected, actual } => json!({
            "kind": "FRAME_MISMATCH",
            "expected": frame_descriptor_json(*expected),
            "actual": frame_descriptor_json(*actual),
        }),
        CoreBodyFrameError::CenterMismatch { expected, actual } => json!({
            "kind": "CENTER_MISMATCH",
            "expected": expected,
            "actual": actual,
        }),
        CoreBodyFrameError::DegenerateGeometry { reason } => json!({
            "kind": "DEGENERATE_GEOMETRY",
            "reason": reason,
        }),
        CoreBodyFrameError::NonFinite => json!({ "kind": "NON_FINITE" }),
        other => json!({ "kind": upper_snake_variant(other) }),
    }
}

fn body_frame_error(error: CoreBodyFrameError) -> JsValue {
    typed_error(
        "BodyFrameError",
        &error.to_string(),
        body_frame_detail(&error),
    )
}

fn pck_error(error: CorePckError) -> JsValue {
    let detail = match &error {
        CorePckError::Io { path, message } => json!({
            "kind": "IO",
            "path": path,
            "message": message,
        }),
        CorePckError::Truncated {
            context,
            needed,
            actual,
        } => json!({
            "kind": "TRUNCATED",
            "context": context,
            "needed": needed,
            "actual": actual,
        }),
        CorePckError::UnsupportedDafId { id_word } => json!({
            "kind": "UNSUPPORTED_DAF_ID",
            "idWord": id_word,
        }),
        CorePckError::UnsupportedBinaryFormat { binary_format } => json!({
            "kind": "UNSUPPORTED_BINARY_FORMAT",
            "binaryFormat": binary_format,
        }),
        CorePckError::UnsupportedSummaryShape { nd, ni } => json!({
            "kind": "UNSUPPORTED_SUMMARY_SHAPE",
            "nd": nd,
            "ni": ni,
        }),
        CorePckError::InvalidField { field, value } => json!({
            "kind": "INVALID_FIELD",
            "field": field,
            "value": value,
        }),
        CorePckError::InvalidDoubleField { field, value } => json!({
            "kind": "INVALID_DOUBLE_FIELD",
            "field": field,
            "value": exact_float(*value),
        }),
        CorePckError::UnknownFrame { frame_id } => json!({
            "kind": "UNKNOWN_FRAME",
            "frameId": frame_id,
        }),
        CorePckError::OutOfCoverage {
            et,
            start_et,
            stop_et,
        } => json!({
            "kind": "OUT_OF_COVERAGE",
            "et": exact_float(*et),
            "startEt": exact_float(*start_et),
            "stopEt": exact_float(*stop_et),
        }),
        CorePckError::CoverageGap { frame_id, et } => json!({
            "kind": "COVERAGE_GAP",
            "frameId": frame_id,
            "et": exact_float(*et),
        }),
        CorePckError::UnsupportedSegmentType { data_type } => json!({
            "kind": "UNSUPPORTED_SEGMENT_TYPE",
            "dataType": data_type,
        }),
        CorePckError::InvalidSegmentLayout { context } => json!({
            "kind": "INVALID_SEGMENT_LAYOUT",
            "context": context,
        }),
        CorePckError::NonInertialFrameRotation { from, to } => json!({
            "kind": "NON_INERTIAL_FRAME_ROTATION",
            "from": from,
            "to": to,
        }),
        CorePckError::NonFinite => json!({ "kind": "NON_FINITE" }),
        other => json!({ "kind": upper_snake_variant(other) }),
    };
    typed_error("PckError", &error.to_string(), detail)
}

fn body_observe_error(error: CoreBodyObserveError) -> JsValue {
    match &error {
        CoreBodyObserveError::ObserverSpeedExceedsLimit {
            speed_km_s,
            limit_km_s,
        } => {
            let detail = json!({
                "kind": "OBSERVER_SPEED_EXCEEDS_LIMIT",
                "limitKmS": limit_km_s,
                "speedKmSExact": exact_float(*speed_km_s),
            });
            let err = typed_error("BodyObserveError", &error.to_string(), detail);
            // Attach exact IEEE-754 speedKmS directly so Infinity is preserved
            // as JS `Infinity` rather than JSON `null`.
            if let Ok(detail_obj) = js_sys::Reflect::get(&err, &JsValue::from_str("detail")) {
                let _ = js_sys::Reflect::set(
                    &detail_obj,
                    &JsValue::from_str("speedKmS"),
                    &JsValue::from_f64(*speed_km_s),
                );
            }
            err
        }
        CoreBodyObserveError::BodyFrame(source) => typed_error(
            "BodyObserveError",
            &error.to_string(),
            json!({
                "kind": "BODY_FRAME",
                "message": source.to_string(),
                "cause": body_frame_detail(source),
            }),
        ),
        CoreBodyObserveError::Spk(source) => typed_error(
            "BodyObserveError",
            &error.to_string(),
            json!({
                "kind": "SPK",
                "message": source.to_string(),
                "cause": spk_cause(source),
            }),
        ),
        CoreBodyObserveError::NonFinite => typed_error(
            "BodyObserveError",
            &error.to_string(),
            json!({ "kind": "NON_FINITE" }),
        ),
        CoreBodyObserveError::DegenerateGeometry => typed_error(
            "BodyObserveError",
            &error.to_string(),
            json!({ "kind": "DEGENERATE_GEOMETRY" }),
        ),
        other => typed_error(
            "BodyObserveError",
            &error.to_string(),
            json!({ "kind": upper_snake_variant(other) }),
        ),
    }
}

fn daf_file_record_to_js(record: &DafFileRecord) -> Result<JsValue, JsValue> {
    let byte_order = match record.byte_order {
        DafByteOrder::LittleEndian => "littleEndian",
        DafByteOrder::BigEndian => "bigEndian",
    };
    to_plain_js(
        &json!({
            "idWord": record.id_word,
            "fileType": record.file_type,
            "doubleComponents": record.double_components,
            "integerComponents": record.integer_components,
            "internalName": record.internal_name,
            "forwardRecord": record.forward_record,
            "backwardRecord": record.backward_record,
            "freeAddress": record.free_address,
            "byteOrder": byte_order,
            "binaryFormat": record.binary_format,
        }),
        "DafFileRecordInfo",
    )
}

fn mat6_flat(m: &[[f64; 6]; 6]) -> Vec<f64> {
    let mut out = Vec::with_capacity(36);
    for row in m {
        out.extend_from_slice(row);
    }
    out
}

// ---- Frame-Tagged Types -----------------------------------------------------

/// Identifies a specific body-fixed reference frame (IAU, lunar PA, lunar ME,
/// or binary PCK frame). Distinct from Earth's ITRF/WGS84 types.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct BodyFixedFrame {
    inner: CoreBodyFixedFrame,
}

#[wasm_bindgen]
impl BodyFixedFrame {
    /// IAU WGCCRE 2015 body-fixed frame (`IAU_<BODY>`).
    pub fn iau(
        #[wasm_bindgen(unchecked_param_type = "IauBody")] body: f64,
    ) -> Result<BodyFixedFrame, JsValue> {
        let body = parse_iau_body(body, "body")?;
        Ok(Self {
            inner: CoreBodyFixedFrame::Iau(body),
        })
    }

    /// Lunar Principal-Axis (PA) frame for `series`.
    #[wasm_bindgen(js_name = moonPa)]
    pub fn moon_pa(
        #[wasm_bindgen(unchecked_param_type = "MoonFrameSeries")] series: f64,
    ) -> Result<BodyFixedFrame, JsValue> {
        let series = parse_moon_frame_series(series, "series")?;
        Ok(Self {
            inner: CoreBodyFixedFrame::MoonPa(series),
        })
    }

    /// Lunar Mean-Earth / Polar-Axis (ME) frame for `series`.
    #[wasm_bindgen(js_name = moonMe)]
    pub fn moon_me(
        #[wasm_bindgen(unchecked_param_type = "MoonFrameSeries")] series: f64,
    ) -> Result<BodyFixedFrame, JsValue> {
        let series = parse_moon_frame_series(series, "series")?;
        Ok(Self {
            inner: CoreBodyFixedFrame::MoonMe(series),
        })
    }

    /// Binary PCK body-fixed frame identified by NAIF `frameId` and `bodyId`.
    #[wasm_bindgen(js_name = pckFrame)]
    pub fn pck_frame(frame_id: f64, body_id: f64) -> Result<BodyFixedFrame, JsValue> {
        let frame_id = i32_arg(frame_id, "frameId")?;
        let body_id = i32_arg(body_id, "bodyId")?;
        Ok(Self {
            inner: CoreBodyFixedFrame::PckFrame { frame_id, body_id },
        })
    }

    /// Frame kind discriminator: `"iau"`, `"moonPa"`, `"moonMe"`, or `"pckFrame"`.
    #[wasm_bindgen(getter)]
    pub fn kind(&self) -> String {
        match self.inner {
            CoreBodyFixedFrame::Iau(_) => "iau",
            CoreBodyFixedFrame::MoonPa(_) => "moonPa",
            CoreBodyFixedFrame::MoonMe(_) => "moonMe",
            CoreBodyFixedFrame::PckFrame { .. } => "pckFrame",
            _ => "other",
        }
        .to_string()
    }

    /// NAIF integer identifier of the body at the center of this frame.
    #[wasm_bindgen(getter, js_name = centerBodyId)]
    pub fn center_body_id(&self) -> i32 {
        self.inner.center_body_id()
    }

    /// IAU body when `kind === "iau"`, else `undefined`.
    #[wasm_bindgen(getter, js_name = iauBody)]
    pub fn iau_body(&self) -> Option<IauBody> {
        match self.inner {
            CoreBodyFixedFrame::Iau(b) => Some(b.into()),
            _ => None,
        }
    }

    /// Lunar ephemeris series when `kind === "moonPa"` or `"moonMe"`, else `undefined`.
    #[wasm_bindgen(getter, js_name = moonSeries)]
    pub fn moon_series(&self) -> Option<MoonFrameSeries> {
        match self.inner {
            CoreBodyFixedFrame::MoonPa(s) | CoreBodyFixedFrame::MoonMe(s) => Some(s.into()),
            _ => None,
        }
    }

    /// NAIF PCK frame ID when `kind === "pckFrame"`, else `undefined`.
    #[wasm_bindgen(getter, js_name = frameId)]
    pub fn frame_id(&self) -> Option<i32> {
        match self.inner {
            CoreBodyFixedFrame::PckFrame { frame_id, .. } => Some(frame_id),
            _ => None,
        }
    }

    /// NAIF center body ID when `kind === "pckFrame"`, else `undefined`.
    #[wasm_bindgen(getter, js_name = bodyId)]
    pub fn body_id(&self) -> Option<i32> {
        match self.inner {
            CoreBodyFixedFrame::PckFrame { body_id, .. } => Some(body_id),
            _ => None,
        }
    }

    /// Plain JSON-compatible descriptor of this frame.
    #[wasm_bindgen(js_name = toJSON, unchecked_return_type = "BodyFixedFrameDescriptor")]
    pub fn to_json(&self) -> Result<JsValue, JsValue> {
        to_plain_js(
            &frame_descriptor_json(self.inner),
            "BodyFixedFrameDescriptor",
        )
    }

    /// Compare two body-fixed frames for exact equality.
    pub fn equals(&self, other: &BodyFixedFrame) -> bool {
        self.inner == other.inner
    }
}

/// Cartesian `[x, y, z]` position in a specific [`BodyFixedFrame`], in kilometres.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq)]
pub struct BodyFixedPositionKm {
    inner: CoreBodyFixedPositionKm,
}

#[wasm_bindgen]
impl BodyFixedPositionKm {
    /// Construct a validated body-fixed position in kilometres.
    #[wasm_bindgen(constructor)]
    pub fn new(
        frame: &BodyFixedFrame,
        position_km: &[f64],
    ) -> Result<BodyFixedPositionKm, JsValue> {
        let pos = vec3("positionKm", position_km)?;
        let inner = CoreBodyFixedPositionKm::new(frame.inner, pos).map_err(body_frame_error)?;
        Ok(Self { inner })
    }

    #[wasm_bindgen(getter)]
    pub fn frame(&self) -> BodyFixedFrame {
        BodyFixedFrame {
            inner: self.inner.frame,
        }
    }

    #[wasm_bindgen(getter, js_name = positionKm)]
    pub fn position_km(&self) -> Vec<f64> {
        self.inner.position_km.to_vec()
    }

    pub fn equals(&self, other: &BodyFixedPositionKm) -> bool {
        self.inner == other.inner
    }
}

/// Cartesian position (km) and velocity (km/s) in a specific [`BodyFixedFrame`].
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq)]
pub struct BodyFixedStateKm {
    inner: CoreBodyFixedStateKm,
}

#[wasm_bindgen]
impl BodyFixedStateKm {
    /// Construct a validated body-fixed Cartesian state.
    #[wasm_bindgen(constructor)]
    pub fn new(
        frame: &BodyFixedFrame,
        position_km: &[f64],
        velocity_km_s: &[f64],
    ) -> Result<BodyFixedStateKm, JsValue> {
        let pos = vec3("positionKm", position_km)?;
        let vel = vec3("velocityKmS", velocity_km_s)?;
        let inner = CoreBodyFixedStateKm::new(frame.inner, pos, vel).map_err(body_frame_error)?;
        Ok(Self { inner })
    }

    #[wasm_bindgen(getter)]
    pub fn frame(&self) -> BodyFixedFrame {
        BodyFixedFrame {
            inner: self.inner.frame,
        }
    }

    #[wasm_bindgen(getter, js_name = positionKm)]
    pub fn position_km(&self) -> Vec<f64> {
        self.inner.position_km.to_vec()
    }

    #[wasm_bindgen(getter, js_name = velocityKmS)]
    pub fn velocity_km_s(&self) -> Vec<f64> {
        self.inner.velocity_km_s.to_vec()
    }

    pub fn equals(&self, other: &BodyFixedStateKm) -> bool {
        self.inner == other.inner
    }
}

/// Cartesian `[x, y, z]` position in ICRF/J2000 centered on `centerBodyId`, in kilometres.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq)]
pub struct BodyInertialPositionKm {
    inner: CoreBodyInertialPositionKm,
}

#[wasm_bindgen]
impl BodyInertialPositionKm {
    /// Construct a validated body-centered ICRF/J2000 position in kilometres.
    #[wasm_bindgen(constructor)]
    pub fn new(
        center_body_id: f64,
        position_km: &[f64],
    ) -> Result<BodyInertialPositionKm, JsValue> {
        let center_body_id = i32_arg(center_body_id, "centerBodyId")?;
        let pos = vec3("positionKm", position_km)?;
        let inner =
            CoreBodyInertialPositionKm::new(center_body_id, pos).map_err(body_frame_error)?;
        Ok(Self { inner })
    }

    #[wasm_bindgen(getter, js_name = centerBodyId)]
    pub fn center_body_id(&self) -> i32 {
        self.inner.center_body_id
    }

    #[wasm_bindgen(getter, js_name = positionKm)]
    pub fn position_km(&self) -> Vec<f64> {
        self.inner.position_km.to_vec()
    }

    pub fn equals(&self, other: &BodyInertialPositionKm) -> bool {
        self.inner == other.inner
    }
}

/// Cartesian state (km, km/s) in ICRF/J2000 centered on `centerBodyId`.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq)]
pub struct BodyInertialStateKm {
    inner: CoreBodyInertialStateKm,
}

#[wasm_bindgen]
impl BodyInertialStateKm {
    /// Construct a validated body-centered ICRF/J2000 state.
    #[wasm_bindgen(constructor)]
    pub fn new(
        center_body_id: f64,
        position_km: &[f64],
        velocity_km_s: &[f64],
    ) -> Result<BodyInertialStateKm, JsValue> {
        let center_body_id = i32_arg(center_body_id, "centerBodyId")?;
        let pos = vec3("positionKm", position_km)?;
        let vel = vec3("velocityKmS", velocity_km_s)?;
        let inner =
            CoreBodyInertialStateKm::new(center_body_id, pos, vel).map_err(body_frame_error)?;
        Ok(Self { inner })
    }

    #[wasm_bindgen(getter, js_name = centerBodyId)]
    pub fn center_body_id(&self) -> i32 {
        self.inner.center_body_id
    }

    #[wasm_bindgen(getter, js_name = positionKm)]
    pub fn position_km(&self) -> Vec<f64> {
        self.inner.position_km.to_vec()
    }

    #[wasm_bindgen(getter, js_name = velocityKmS)]
    pub fn velocity_km_s(&self) -> Vec<f64> {
        self.inner.velocity_km_s.to_vec()
    }

    pub fn equals(&self, other: &BodyInertialStateKm) -> bool {
        self.inner == other.inner
    }
}

/// Instantaneous orientation of a body-fixed frame relative to ICRF/J2000 at a
/// TDB epoch, carrying both the 3x3 rotation matrix and its time derivative.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq)]
pub struct BodyOrientation {
    inner: CoreBodyOrientation,
}

#[wasm_bindgen]
impl BodyOrientation {
    /// Body-fixed reference frame defined by this orientation.
    #[wasm_bindgen(getter)]
    pub fn frame(&self) -> BodyFixedFrame {
        BodyFixedFrame {
            inner: self.inner.frame,
        }
    }

    /// Evaluation epoch, TDB seconds past J2000.
    #[wasm_bindgen(getter, js_name = etTdbS)]
    pub fn et_tdb_s(&self) -> f64 {
        self.inner.et_tdb_s
    }

    /// 3x3 row-major rotation matrix mapping ICRF/J2000 vectors to `frame`.
    #[wasm_bindgen(getter, js_name = rotationIcrfToFixed)]
    pub fn rotation_icrf_to_fixed(&self) -> Vec<f64> {
        mat3_flat(&self.inner.rotation_icrf_to_fixed)
    }

    /// 3x3 row-major time derivative `dR/dt` of `rotationIcrfToFixed` in `s^-1`.
    #[wasm_bindgen(getter, js_name = rotationRateIcrfToFixed)]
    pub fn rotation_rate_icrf_to_fixed(&self) -> Vec<f64> {
        mat3_flat(&self.inner.rotation_rate_icrf_to_fixed)
    }

    /// 6x6 row-major state transformation matrix `[[R, 0], [dR/dt, R]]`.
    #[wasm_bindgen(js_name = stateTransform6x6)]
    pub fn state_transform_6x6(&self) -> Vec<f64> {
        mat6_flat(&self.inner.state_transform_6x6())
    }

    /// Angular velocity vector (rad/s) of `frame` relative to ICRF/J2000, in ICRF/J2000.
    #[wasm_bindgen(js_name = angularVelocityIcrfRadS)]
    pub fn angular_velocity_icrf_rad_s(&self) -> Vec<f64> {
        self.inner.angular_velocity_icrf_rad_s().to_vec()
    }

    /// Angular velocity vector (rad/s) of `frame` relative to ICRF/J2000, in `frame`.
    #[wasm_bindgen(js_name = angularVelocityFixedRadS)]
    pub fn angular_velocity_fixed_rad_s(&self) -> Vec<f64> {
        self.inner.angular_velocity_fixed_rad_s().to_vec()
    }

    /// Transform a body-centered ICRF/J2000 position into `this.frame`.
    /// Rejects mismatched `centerBodyId` with `BodyFrameError` (`CENTER_MISMATCH`).
    #[wasm_bindgen(js_name = icrfToBodyFixedPosition)]
    pub fn icrf_to_body_fixed_position(
        &self,
        position: &BodyInertialPositionKm,
    ) -> Result<BodyFixedPositionKm, JsValue> {
        let inner = self
            .inner
            .icrf_to_body_fixed_position(position.inner)
            .map_err(body_frame_error)?;
        Ok(BodyFixedPositionKm { inner })
    }

    /// Transform a body-fixed position into body-centered ICRF/J2000.
    /// Rejects mismatched `frame` with `BodyFrameError` (`FRAME_MISMATCH`).
    #[wasm_bindgen(js_name = bodyFixedToIcrfPosition)]
    pub fn body_fixed_to_icrf_position(
        &self,
        position: &BodyFixedPositionKm,
    ) -> Result<BodyInertialPositionKm, JsValue> {
        let inner = self
            .inner
            .body_fixed_to_icrf_position(position.inner)
            .map_err(body_frame_error)?;
        Ok(BodyInertialPositionKm { inner })
    }

    /// Transform a body-centered ICRF/J2000 state into `this.frame`.
    #[wasm_bindgen(js_name = icrfToBodyFixedState)]
    pub fn icrf_to_body_fixed_state(
        &self,
        state: &BodyInertialStateKm,
    ) -> Result<BodyFixedStateKm, JsValue> {
        let inner = self
            .inner
            .icrf_to_body_fixed_state(state.inner)
            .map_err(body_frame_error)?;
        Ok(BodyFixedStateKm { inner })
    }

    /// Transform a body-fixed state into body-centered ICRF/J2000.
    #[wasm_bindgen(js_name = bodyFixedToIcrfState)]
    pub fn body_fixed_to_icrf_state(
        &self,
        state: &BodyFixedStateKm,
    ) -> Result<BodyInertialStateKm, JsValue> {
        let inner = self
            .inner
            .body_fixed_to_icrf_state(state.inner)
            .map_err(body_frame_error)?;
        Ok(BodyInertialStateKm { inner })
    }

    pub fn equals(&self, other: &BodyOrientation) -> bool {
        self.inner == other.inner
    }
}

// ---- IAU WGCCRE 2015 --------------------------------------------------------

/// All 61 bodies included in the embedded IAU WGCCRE 2015 (`pck00011.tpc`) table.
#[wasm_bindgen(js_name = iauBodyAll, unchecked_return_type = "IauBody[]")]
pub fn iau_body_all() -> Vec<IauBody> {
    IAU_BODIES.to_vec()
}

/// Look up an [`IauBody`] by its NAIF integer body identifier, or `undefined`.
#[wasm_bindgen(js_name = iauBodyFromNaifId)]
pub fn iau_body_from_naif_id(naif_id: f64) -> Result<Option<IauBody>, JsValue> {
    let naif_id = i32_arg(naif_id, "naifId")?;
    Ok(CoreIauBody::from_naif_id(naif_id).map(IauBody::from))
}

/// NAIF integer body identifier for an [`IauBody`].
#[wasm_bindgen(js_name = iauBodyNaifId)]
pub fn iau_body_naif_id(
    #[wasm_bindgen(unchecked_param_type = "IauBody")] body: f64,
) -> Result<i32, JsValue> {
    Ok(parse_iau_body(body, "body")?.naif_id())
}

/// Human-readable name (e.g. `"Mars"`) for an [`IauBody`].
#[wasm_bindgen(js_name = iauBodyName)]
pub fn iau_body_name(
    #[wasm_bindgen(unchecked_param_type = "IauBody")] body: f64,
) -> Result<String, JsValue> {
    Ok(parse_iau_body(body, "body")?.name().to_string())
}

/// Standard SPICE body-fixed frame name (e.g. `"IAU_MARS"`) for an [`IauBody`].
#[wasm_bindgen(js_name = iauBodyFrameName)]
pub fn iau_body_frame_name(
    #[wasm_bindgen(unchecked_param_type = "IauBody")] body: f64,
) -> Result<String, JsValue> {
    Ok(parse_iau_body(body, "body")?.iau_frame_name().to_string())
}

/// Reference triaxial semi-axes `[a, b, c]` in kilometres from `pck00011.tpc`.
#[wasm_bindgen(js_name = iauBodyRadiiKm)]
pub fn iau_body_radii_km(
    #[wasm_bindgen(unchecked_param_type = "IauBody")] body: f64,
) -> Result<Vec<f64>, JsValue> {
    Ok(parse_iau_body(body, "body")?.radii_km().to_vec())
}

/// Whether an [`IauBody`] rotates in a retrograde sense (`dW/dt < 0`).
#[wasm_bindgen(js_name = iauBodyIsRetrograde)]
pub fn iau_body_is_retrograde(
    #[wasm_bindgen(unchecked_param_type = "IauBody")] body: f64,
) -> Result<bool, JsValue> {
    Ok(parse_iau_body(body, "body")?.is_retrograde())
}

/// Tagged [`BodyFixedFrame`] (`IAU_<BODY>`) for an [`IauBody`].
#[wasm_bindgen(js_name = iauBodyFrame)]
pub fn iau_body_frame(
    #[wasm_bindgen(unchecked_param_type = "IauBody")] body: f64,
) -> Result<BodyFixedFrame, JsValue> {
    Ok(BodyFixedFrame {
        inner: parse_iau_body(body, "body")?.frame(),
    })
}

/// Pole right ascension, pole declination, prime-meridian angle, and their
/// time derivatives for an [`IauBody`] at a TDB epoch.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq)]
pub struct IauOrientationAngles {
    inner: CoreIauOrientationAngles,
}

#[wasm_bindgen]
impl IauOrientationAngles {
    #[wasm_bindgen(getter)]
    pub fn body(&self) -> IauBody {
        self.inner.body.into()
    }

    #[wasm_bindgen(getter, js_name = etTdbS)]
    pub fn et_tdb_s(&self) -> f64 {
        self.inner.et_tdb_s
    }

    #[wasm_bindgen(getter, js_name = poleRaRad)]
    pub fn pole_ra_rad(&self) -> f64 {
        self.inner.pole_ra_rad
    }

    #[wasm_bindgen(getter, js_name = poleDecRad)]
    pub fn pole_dec_rad(&self) -> f64 {
        self.inner.pole_dec_rad
    }

    #[wasm_bindgen(getter, js_name = primeMeridianRad)]
    pub fn prime_meridian_rad(&self) -> f64 {
        self.inner.prime_meridian_rad
    }

    #[wasm_bindgen(getter, js_name = poleRaRateRadS)]
    pub fn pole_ra_rate_rad_s(&self) -> f64 {
        self.inner.pole_ra_rate_rad_s
    }

    #[wasm_bindgen(getter, js_name = poleDecRateRadS)]
    pub fn pole_dec_rate_rad_s(&self) -> f64 {
        self.inner.pole_dec_rate_rad_s
    }

    #[wasm_bindgen(getter, js_name = primeMeridianRateRadS)]
    pub fn prime_meridian_rate_rad_s(&self) -> f64 {
        self.inner.prime_meridian_rate_rad_s
    }

    /// Prime-meridian angle wrapped onto `[0, 2*pi)` radians.
    #[wasm_bindgen(js_name = primeMeridian02piRad)]
    pub fn prime_meridian_0_2pi_rad(&self) -> f64 {
        self.inner.prime_meridian_0_2pi_rad()
    }

    /// Pole right ascension wrapped onto `[0, 2*pi)` radians.
    #[wasm_bindgen(js_name = poleRa02piRad)]
    pub fn pole_ra_0_2pi_rad(&self) -> f64 {
        self.inner.pole_ra_0_2pi_rad()
    }

    /// Build the [`BodyOrientation`] rotation matrix and rate from these angles.
    #[wasm_bindgen(js_name = toOrientation)]
    pub fn to_orientation(&self) -> BodyOrientation {
        BodyOrientation {
            inner: self.inner.to_orientation(),
        }
    }

    pub fn equals(&self, other: &IauOrientationAngles) -> bool {
        self.inner == other.inner
    }
}

/// Evaluate IAU WGCCRE 2015 pole angles, prime meridian, and rates for `body`
/// at `etTdbS` (TDB seconds past J2000).
#[wasm_bindgen(js_name = iauOrientationAngles)]
pub fn iau_orientation_angles(
    #[wasm_bindgen(unchecked_param_type = "IauBody")] body: f64,
    et_tdb_s: f64,
) -> Result<IauOrientationAngles, JsValue> {
    let body = parse_iau_body(body, "body")?;
    let inner = core_iau_orientation_angles(body, et_tdb_s).map_err(body_frame_error)?;
    Ok(IauOrientationAngles { inner })
}

/// Evaluate ICRF/J2000 to `IAU_<BODY>` [`BodyOrientation`] for `body` at `etTdbS`.
#[wasm_bindgen(js_name = iauOrientation)]
pub fn iau_orientation(
    #[wasm_bindgen(unchecked_param_type = "IauBody")] body: f64,
    et_tdb_s: f64,
) -> Result<BodyOrientation, JsValue> {
    let body = parse_iau_body(body, "body")?;
    let inner = core_iau_orientation(body, et_tdb_s).map_err(body_frame_error)?;
    Ok(BodyOrientation { inner })
}

/// Evaluate ICRF/J2000 to `IAU_<BODY>` [`BodyOrientation`] by NAIF body ID at `etTdbS`.
#[wasm_bindgen(js_name = iauOrientationByNaifId)]
pub fn iau_orientation_by_naif_id(naif_id: f64, et_tdb_s: f64) -> Result<BodyOrientation, JsValue> {
    let naif_id = i32_arg(naif_id, "naifId")?;
    let inner = core_iau_orientation_by_naif_id(naif_id, et_tdb_s).map_err(body_frame_error)?;
    Ok(BodyOrientation { inner })
}

// ---- Binary PCK -------------------------------------------------------------

/// Descriptor for one binary PCK segment from the DAF summary records.
#[wasm_bindgen]
#[derive(Clone, PartialEq)]
pub struct PckSegmentDescriptor {
    inner: CorePckSegmentDescriptor,
}

#[wasm_bindgen]
impl PckSegmentDescriptor {
    #[wasm_bindgen(getter)]
    pub fn name(&self) -> String {
        self.inner.name.clone()
    }

    #[wasm_bindgen(getter, js_name = startEt)]
    pub fn start_et(&self) -> f64 {
        self.inner.start_et
    }

    #[wasm_bindgen(getter, js_name = stopEt)]
    pub fn stop_et(&self) -> f64 {
        self.inner.stop_et
    }

    #[wasm_bindgen(getter, js_name = frameId)]
    pub fn frame_id(&self) -> i32 {
        self.inner.frame_id
    }

    #[wasm_bindgen(getter, js_name = baseFrameId)]
    pub fn base_frame_id(&self) -> i32 {
        self.inner.base_frame_id
    }

    #[wasm_bindgen(getter, js_name = dataType)]
    pub fn data_type(&self) -> i32 {
        self.inner.data_type
    }

    #[wasm_bindgen(getter, js_name = startAddress)]
    pub fn start_address(&self) -> i32 {
        self.inner.start_address
    }

    #[wasm_bindgen(getter, js_name = endAddress)]
    pub fn end_address(&self) -> i32 {
        self.inner.end_address
    }

    pub fn equals(&self, other: &PckSegmentDescriptor) -> bool {
        self.inner == other.inner
    }
}

/// Parsed DAF/PCK directory containing the file record and segment descriptors.
#[wasm_bindgen]
#[derive(Clone, PartialEq)]
pub struct DafPck {
    inner: CoreDafPck,
}

#[wasm_bindgen]
impl DafPck {
    #[wasm_bindgen(getter, js_name = fileRecord, unchecked_return_type = "DafFileRecordInfo")]
    pub fn file_record(&self) -> Result<JsValue, JsValue> {
        daf_file_record_to_js(&self.inner.file_record)
    }

    #[wasm_bindgen(getter)]
    pub fn segments(&self) -> Vec<PckSegmentDescriptor> {
        self.inner
            .segments
            .iter()
            .cloned()
            .map(|inner| PckSegmentDescriptor { inner })
            .collect()
    }

    #[wasm_bindgen(getter, js_name = segmentCount)]
    pub fn segment_count(&self) -> usize {
        self.inner.segments.len()
    }

    pub fn equals(&self, other: &DafPck) -> bool {
        self.inner == other.inner
    }
}

/// Parse the DAF/PCK file record and segment directory from bytes.
#[wasm_bindgen(js_name = parseDafPck)]
pub fn parse_daf_pck(bytes: &[u8]) -> Result<DafPck, JsValue> {
    let inner = core_parse_daf_pck(bytes).map_err(pck_error)?;
    Ok(DafPck { inner })
}

/// Transformation returned from a binary PCK segment relative to a NAIF
/// inertial base frame.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq)]
pub struct PckTransform {
    inner: CorePckTransform,
}

#[wasm_bindgen]
impl PckTransform {
    #[wasm_bindgen(getter, js_name = frameId)]
    pub fn frame_id(&self) -> i32 {
        self.inner.frame_id
    }

    #[wasm_bindgen(getter, js_name = baseFrameId)]
    pub fn base_frame_id(&self) -> i32 {
        self.inner.base_frame_id
    }

    #[wasm_bindgen(getter, js_name = etTdbS)]
    pub fn et_tdb_s(&self) -> f64 {
        self.inner.et_tdb_s
    }

    /// 3x3 row-major rotation matrix from `baseFrameId` into `frameId`.
    #[wasm_bindgen(getter)]
    pub fn rotation(&self) -> Vec<f64> {
        mat3_flat(&self.inner.rotation)
    }

    /// 3x3 row-major time derivative `dR/dt` in `s^-1`.
    #[wasm_bindgen(getter, js_name = rotationRate)]
    pub fn rotation_rate(&self) -> Vec<f64> {
        mat3_flat(&self.inner.rotation_rate)
    }

    /// 6x6 row-major state transformation matrix `[[R, 0], [dR/dt, R]]`.
    #[wasm_bindgen(js_name = stateTransform6x6)]
    pub fn state_transform_6x6(&self) -> Vec<f64> {
        mat6_flat(&self.inner.state_transform_6x6())
    }

    /// Angular velocity vector (rad/s) of `frameId` relative to `baseFrameId`, in `baseFrameId`.
    #[wasm_bindgen(js_name = angularVelocityBaseRadS)]
    pub fn angular_velocity_base_rad_s(&self) -> Vec<f64> {
        self.inner.angular_velocity_base_rad_s().to_vec()
    }

    pub fn equals(&self, other: &PckTransform) -> bool {
        self.inner == other.inner
    }
}

/// In-memory NAIF binary PCK kernel supporting segment types 2, 3, and 20.
#[wasm_bindgen]
#[derive(Clone, PartialEq)]
pub struct BinaryPck {
    inner: CoreBinaryPck,
}

#[wasm_bindgen]
impl BinaryPck {
    /// Parse an in-memory binary PCK kernel from `.bpc` bytes.
    #[wasm_bindgen(constructor)]
    pub fn new(bytes: &[u8]) -> Result<BinaryPck, JsValue> {
        let inner = CoreBinaryPck::from_bytes(bytes).map_err(pck_error)?;
        Ok(Self { inner })
    }

    /// Parse an in-memory binary PCK kernel from `.bpc` bytes.
    #[wasm_bindgen(js_name = fromBytes)]
    pub fn from_bytes(bytes: &[u8]) -> Result<BinaryPck, JsValue> {
        Self::new(bytes)
    }

    #[wasm_bindgen(getter, js_name = internalName)]
    pub fn internal_name(&self) -> String {
        self.inner.file_record().internal_name.clone()
    }

    #[wasm_bindgen(getter, js_name = fileRecord, unchecked_return_type = "DafFileRecordInfo")]
    pub fn file_record(&self) -> Result<JsValue, JsValue> {
        daf_file_record_to_js(self.inner.file_record())
    }

    #[wasm_bindgen(getter)]
    pub fn segments(&self) -> Vec<PckSegmentDescriptor> {
        self.inner
            .segments()
            .iter()
            .cloned()
            .map(|inner| PckSegmentDescriptor { inner })
            .collect()
    }

    #[wasm_bindgen(getter, js_name = segmentCount)]
    pub fn segment_count(&self) -> usize {
        self.inner.segments().len()
    }

    /// Evaluate the highest-priority segment covering `etTdbS` for `frameId`
    /// in its native `baseFrameId`.
    #[wasm_bindgen(js_name = rawTransform)]
    pub fn raw_transform(&self, frame_id: f64, et_tdb_s: f64) -> Result<PckTransform, JsValue> {
        let frame_id = i32_arg(frame_id, "frameId")?;
        let inner = self
            .inner
            .raw_transform(frame_id, et_tdb_s)
            .map_err(pck_error)?;
        Ok(PckTransform { inner })
    }

    /// Evaluate ICRF/J2000 to body-fixed [`BodyOrientation`] for `frameId`
    /// (associated with `centerBodyId`) at `etTdbS`.
    pub fn orientation(
        &self,
        frame_id: f64,
        center_body_id: f64,
        et_tdb_s: f64,
    ) -> Result<BodyOrientation, JsValue> {
        let frame_id = i32_arg(frame_id, "frameId")?;
        let center_body_id = i32_arg(center_body_id, "centerBodyId")?;
        let inner = self
            .inner
            .orientation(frame_id, center_body_id, et_tdb_s)
            .map_err(pck_error)?;
        Ok(BodyOrientation { inner })
    }

    /// Evaluate the rotation and rate from any NAIF built-in inertial frame
    /// `inertialFrameId` (`1..=21`) to `frameId` at `etTdbS`.
    #[wasm_bindgen(js_name = transformFromInertialFrame)]
    pub fn transform_from_inertial_frame(
        &self,
        frame_id: f64,
        inertial_frame_id: f64,
        et_tdb_s: f64,
    ) -> Result<PckTransform, JsValue> {
        let frame_id = i32_arg(frame_id, "frameId")?;
        let inertial_frame_id = i32_arg(inertial_frame_id, "inertialFrameId")?;
        let inner = self
            .inner
            .transform_from_inertial_frame(frame_id, inertial_frame_id, et_tdb_s)
            .map_err(pck_error)?;
        Ok(PckTransform { inner })
    }

    pub fn equals(&self, other: &BinaryPck) -> bool {
        self.inner == other.inner
    }
}

/// Collection of binary PCK kernels queried with NAIF segment precedence
/// (later-loaded kernels and later segments take precedence).
#[wasm_bindgen]
#[derive(Clone, Default, PartialEq)]
pub struct BinaryPckKernels {
    inner: CoreBinaryPckKernels,
}

#[wasm_bindgen]
impl BinaryPckKernels {
    /// Create an empty binary PCK kernel pool.
    #[wasm_bindgen(constructor)]
    pub fn new() -> BinaryPckKernels {
        Self::default()
    }

    /// Append a copy of a parsed [`BinaryPck`] with highest precedence.
    pub fn push(&mut self, kernel: &BinaryPck) {
        self.inner.push(kernel.inner.clone());
    }

    /// Parse and append a binary PCK kernel from bytes with highest precedence.
    #[wasm_bindgen(js_name = pushBytes)]
    pub fn push_bytes(&mut self, bytes: &[u8]) -> Result<(), JsValue> {
        self.inner.push_bytes(bytes).map_err(pck_error)
    }

    #[wasm_bindgen(getter)]
    pub fn length(&self) -> usize {
        self.inner.len()
    }

    #[wasm_bindgen(getter, js_name = isEmpty)]
    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    /// Loaded kernels in load order (lowest precedence first).
    pub fn kernels(&self) -> Vec<BinaryPck> {
        self.inner
            .kernels()
            .iter()
            .cloned()
            .map(|inner| BinaryPck { inner })
            .collect()
    }

    /// Evaluate the highest-priority segment covering `etTdbS` for `frameId`
    /// in its native `baseFrameId`.
    #[wasm_bindgen(js_name = rawTransform)]
    pub fn raw_transform(&self, frame_id: f64, et_tdb_s: f64) -> Result<PckTransform, JsValue> {
        let frame_id = i32_arg(frame_id, "frameId")?;
        let inner = self
            .inner
            .raw_transform(frame_id, et_tdb_s)
            .map_err(pck_error)?;
        Ok(PckTransform { inner })
    }

    /// Evaluate ICRF/J2000 to body-fixed [`BodyOrientation`] for `frameId` at `etTdbS`.
    pub fn orientation(
        &self,
        frame_id: f64,
        center_body_id: f64,
        et_tdb_s: f64,
    ) -> Result<BodyOrientation, JsValue> {
        let frame_id = i32_arg(frame_id, "frameId")?;
        let center_body_id = i32_arg(center_body_id, "centerBodyId")?;
        let inner = self
            .inner
            .orientation(frame_id, center_body_id, et_tdb_s)
            .map_err(pck_error)?;
        Ok(BodyOrientation { inner })
    }

    /// Evaluate the rotation and rate from any NAIF built-in inertial frame
    /// `inertialFrameId` (`1..=21`) to `frameId` at `etTdbS`.
    #[wasm_bindgen(js_name = transformFromInertialFrame)]
    pub fn transform_from_inertial_frame(
        &self,
        frame_id: f64,
        inertial_frame_id: f64,
        et_tdb_s: f64,
    ) -> Result<PckTransform, JsValue> {
        let frame_id = i32_arg(frame_id, "frameId")?;
        let inertial_frame_id = i32_arg(inertial_frame_id, "inertialFrameId")?;
        let inner = self
            .inner
            .transform_from_inertial_frame(frame_id, inertial_frame_id, et_tdb_s)
            .map_err(pck_error)?;
        Ok(PckTransform { inner })
    }

    pub fn equals(&self, other: &BinaryPckKernels) -> bool {
        self.inner == other.inner
    }
}

// ---- Lunar PA/ME Frames -----------------------------------------------------

/// NAIF binary PCK frame ID of the Principal-Axis (PA) frame for `series`.
#[wasm_bindgen(js_name = moonFrameSeriesPaFrameId)]
pub fn moon_frame_series_pa_frame_id(
    #[wasm_bindgen(unchecked_param_type = "MoonFrameSeries")] series: f64,
) -> Result<i32, JsValue> {
    Ok(parse_moon_frame_series(series, "series")?.pa_frame_id())
}

/// NAIF frame ID of the Mean-Earth/Polar-Axis (ME) frame for `series`.
#[wasm_bindgen(js_name = moonFrameSeriesMeFrameId)]
pub fn moon_frame_series_me_frame_id(
    #[wasm_bindgen(unchecked_param_type = "MoonFrameSeries")] series: f64,
) -> Result<i32, JsValue> {
    Ok(parse_moon_frame_series(series, "series")?.me_frame_id())
}

/// Euler angles `[z, y, x]` in arcseconds defining `ME -> PA` for `series`.
#[wasm_bindgen(js_name = moonFrameSeriesMeToPaEulerArcsec)]
pub fn moon_frame_series_me_to_pa_euler_arcsec(
    #[wasm_bindgen(unchecked_param_type = "MoonFrameSeries")] series: f64,
) -> Result<Vec<f64>, JsValue> {
    Ok(parse_moon_frame_series(series, "series")?
        .me_to_pa_euler_arcsec()
        .to_vec())
}

/// Constant 3x3 row-major rotation matrix mapping lunar ME to lunar PA for `series`.
#[wasm_bindgen(js_name = moonMeToPaMatrix)]
pub fn moon_me_to_pa_matrix(
    #[wasm_bindgen(unchecked_param_type = "MoonFrameSeries")] series: f64,
) -> Result<Vec<f64>, JsValue> {
    let series = parse_moon_frame_series(series, "series")?;
    Ok(mat3_flat(&core_moon_me_to_pa_matrix(series)))
}

/// Constant 3x3 row-major rotation matrix mapping lunar PA to lunar ME for `series`.
#[wasm_bindgen(js_name = moonPaToMeMatrix)]
pub fn moon_pa_to_me_matrix(
    #[wasm_bindgen(unchecked_param_type = "MoonFrameSeries")] series: f64,
) -> Result<Vec<f64>, JsValue> {
    let series = parse_moon_frame_series(series, "series")?;
    Ok(mat3_flat(&core_moon_pa_to_me_matrix(series)))
}

/// Rotate a lunar Principal-Axis position into the matching Mean-Earth frame.
#[wasm_bindgen(js_name = moonPaToMePosition)]
pub fn moon_pa_to_me_position(
    position: &BodyFixedPositionKm,
) -> Result<BodyFixedPositionKm, JsValue> {
    let inner = core_moon_pa_to_me_position(position.inner).map_err(body_frame_error)?;
    Ok(BodyFixedPositionKm { inner })
}

/// Rotate a lunar Mean-Earth position into the matching Principal-Axis frame.
#[wasm_bindgen(js_name = moonMeToPaPosition)]
pub fn moon_me_to_pa_position(
    position: &BodyFixedPositionKm,
) -> Result<BodyFixedPositionKm, JsValue> {
    let inner = core_moon_me_to_pa_position(position.inner).map_err(body_frame_error)?;
    Ok(BodyFixedPositionKm { inner })
}

/// Rotate a lunar Principal-Axis state into the matching Mean-Earth frame.
#[wasm_bindgen(js_name = moonPaToMeState)]
pub fn moon_pa_to_me_state(state: &BodyFixedStateKm) -> Result<BodyFixedStateKm, JsValue> {
    let inner = core_moon_pa_to_me_state(state.inner).map_err(body_frame_error)?;
    Ok(BodyFixedStateKm { inner })
}

/// Rotate a lunar Mean-Earth state into the matching Principal-Axis frame.
#[wasm_bindgen(js_name = moonMeToPaState)]
pub fn moon_me_to_pa_state(state: &BodyFixedStateKm) -> Result<BodyFixedStateKm, JsValue> {
    let inner = core_moon_me_to_pa_state(state.inner).map_err(body_frame_error)?;
    Ok(BodyFixedStateKm { inner })
}

/// Compose an ICRF-to-`MoonPa` [`BodyOrientation`] into ICRF-to-`MoonMe`.
#[wasm_bindgen(js_name = moonPaToMeOrientation)]
pub fn moon_pa_to_me_orientation(
    pa_orientation: &BodyOrientation,
) -> Result<BodyOrientation, JsValue> {
    let inner = core_moon_pa_to_me_orientation(&pa_orientation.inner).map_err(body_frame_error)?;
    Ok(BodyOrientation { inner })
}

/// Compose an ICRF-to-`MoonMe` [`BodyOrientation`] into ICRF-to-`MoonPa`.
#[wasm_bindgen(js_name = moonMeToPaOrientation)]
pub fn moon_me_to_pa_orientation(
    me_orientation: &BodyOrientation,
) -> Result<BodyOrientation, JsValue> {
    let inner = core_moon_me_to_pa_orientation(&me_orientation.inner).map_err(body_frame_error)?;
    Ok(BodyOrientation { inner })
}

/// Evaluate ICRF-to-`MoonPa(series)` [`BodyOrientation`] from a binary PCK kernel.
#[wasm_bindgen(js_name = moonPaOrientationFromPck)]
pub fn moon_pa_orientation_from_pck(
    pck: &BinaryPck,
    #[wasm_bindgen(unchecked_param_type = "MoonFrameSeries")] series: f64,
    et_tdb_s: f64,
) -> Result<BodyOrientation, JsValue> {
    let series = parse_moon_frame_series(series, "series")?;
    let inner =
        core_moon_pa_orientation_from_pck(&pck.inner, series, et_tdb_s).map_err(pck_error)?;
    Ok(BodyOrientation { inner })
}

/// Evaluate ICRF-to-`MoonMe(series)` [`BodyOrientation`] from a binary PCK kernel.
#[wasm_bindgen(js_name = moonMeOrientationFromPck)]
pub fn moon_me_orientation_from_pck(
    pck: &BinaryPck,
    #[wasm_bindgen(unchecked_param_type = "MoonFrameSeries")] series: f64,
    et_tdb_s: f64,
) -> Result<BodyOrientation, JsValue> {
    let series = parse_moon_frame_series(series, "series")?;
    let inner =
        core_moon_me_orientation_from_pck(&pck.inner, series, et_tdb_s).map_err(pck_error)?;
    Ok(BodyOrientation { inner })
}

/// Evaluate ICRF-to-`MoonPa(series)` [`BodyOrientation`] from a [`BinaryPckKernels`] pool.
#[wasm_bindgen(js_name = moonPaOrientationFromKernels)]
pub fn moon_pa_orientation_from_kernels(
    kernels: &BinaryPckKernels,
    #[wasm_bindgen(unchecked_param_type = "MoonFrameSeries")] series: f64,
    et_tdb_s: f64,
) -> Result<BodyOrientation, JsValue> {
    let series = parse_moon_frame_series(series, "series")?;
    let inner = core_moon_pa_orientation_from_kernels(&kernels.inner, series, et_tdb_s)
        .map_err(pck_error)?;
    Ok(BodyOrientation { inner })
}

/// Evaluate ICRF-to-`MoonMe(series)` [`BodyOrientation`] from a [`BinaryPckKernels`] pool.
#[wasm_bindgen(js_name = moonMeOrientationFromKernels)]
pub fn moon_me_orientation_from_kernels(
    kernels: &BinaryPckKernels,
    #[wasm_bindgen(unchecked_param_type = "MoonFrameSeries")] series: f64,
    et_tdb_s: f64,
) -> Result<BodyOrientation, JsValue> {
    let series = parse_moon_frame_series(series, "series")?;
    let inner = core_moon_me_orientation_from_kernels(&kernels.inner, series, et_tdb_s)
        .map_err(pck_error)?;
    Ok(BodyOrientation { inner })
}

// ---- Surface Ellipsoid, Coordinates, Sub-Point, Illumination, Observer ------

/// Triaxial, biaxial, or spherical reference ellipsoid for a solar-system body.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq)]
pub struct BodyEllipsoid {
    inner: CoreBodyEllipsoid,
}

#[wasm_bindgen]
impl BodyEllipsoid {
    /// Construct a general triaxial ellipsoid with positive finite semi-axes (km).
    pub fn triaxial(a_km: f64, b_km: f64, c_km: f64) -> Result<BodyEllipsoid, JsValue> {
        let inner = CoreBodyEllipsoid::triaxial(a_km, b_km, c_km).map_err(body_frame_error)?;
        Ok(Self { inner })
    }

    /// Construct a spherical reference body (`a = b = c = radiusKm`).
    pub fn sphere(radius_km: f64) -> Result<BodyEllipsoid, JsValue> {
        let inner = CoreBodyEllipsoid::sphere(radius_km).map_err(body_frame_error)?;
        Ok(Self { inner })
    }

    /// Construct a biaxial ellipsoid (`a = b = equatorialRadiusKm`, `c = polarRadiusKm`).
    pub fn oblate(
        equatorial_radius_km: f64,
        polar_radius_km: f64,
    ) -> Result<BodyEllipsoid, JsValue> {
        let inner = CoreBodyEllipsoid::oblate(equatorial_radius_km, polar_radius_km)
            .map_err(body_frame_error)?;
        Ok(Self { inner })
    }

    /// Construct a biaxial ellipsoid from equatorial radius (km) and flattening `f`.
    #[wasm_bindgen(js_name = fromFlattening)]
    pub fn from_flattening(
        equatorial_radius_km: f64,
        flattening: f64,
    ) -> Result<BodyEllipsoid, JsValue> {
        let inner = CoreBodyEllipsoid::from_flattening(equatorial_radius_km, flattening)
            .map_err(body_frame_error)?;
        Ok(Self { inner })
    }

    /// Construct the reference ellipsoid for an [`IauBody`] from `pck00011.tpc` radii.
    #[wasm_bindgen(js_name = fromIauBody)]
    pub fn from_iau_body(
        #[wasm_bindgen(unchecked_param_type = "IauBody")] body: f64,
    ) -> Result<BodyEllipsoid, JsValue> {
        let body = parse_iau_body(body, "body")?;
        Ok(Self {
            inner: CoreBodyEllipsoid::from_iau_body(body),
        })
    }

    #[wasm_bindgen(getter, js_name = aKm)]
    pub fn a_km(&self) -> f64 {
        self.inner.a_km
    }

    #[wasm_bindgen(getter, js_name = bKm)]
    pub fn b_km(&self) -> f64 {
        self.inner.b_km
    }

    #[wasm_bindgen(getter, js_name = cKm)]
    pub fn c_km(&self) -> f64 {
        self.inner.c_km
    }

    #[wasm_bindgen(getter, js_name = radiiKm)]
    pub fn radii_km(&self) -> Vec<f64> {
        self.inner.radii_km().to_vec()
    }

    #[wasm_bindgen(getter, js_name = isBiaxial)]
    pub fn is_biaxial(&self) -> bool {
        self.inner.is_biaxial()
    }

    #[wasm_bindgen(getter)]
    pub fn flattening(&self) -> f64 {
        self.inner.flattening()
    }

    /// Outward unit surface normal at `surfacePointKm` on this ellipsoid.
    #[wasm_bindgen(js_name = surfaceNormal)]
    pub fn surface_normal(&self, surface_point_km: &[f64]) -> Result<Vec<f64>, JsValue> {
        let pt = vec3("surfacePointKm", surface_point_km)?;
        self.inner
            .surface_normal(pt)
            .map(|n| n.to_vec())
            .map_err(body_frame_error)
    }

    /// Nearest point on the ellipsoid surface and signed altitude (km) of `pointKm`.
    #[wasm_bindgen(js_name = nearestPoint, unchecked_return_type = "NearestPointResult")]
    pub fn nearest_point(&self, point_km: &[f64]) -> Result<JsValue, JsValue> {
        let pt = vec3("pointKm", point_km)?;
        let (near_pt, alt_km) = self.inner.nearest_point(pt).map_err(body_frame_error)?;
        let point_arr = js_sys::Float64Array::from(near_pt.as_slice());
        result_object(
            &[
                ("pointKm", &point_arr.into()),
                ("altitudeKm", &JsValue::from_f64(alt_km)),
            ],
            "NearestPointResult",
        )
    }

    /// Scale a non-zero body-fixed vector radially onto the ellipsoid surface.
    #[wasm_bindgen(js_name = surfacePointAtDirection)]
    pub fn surface_point_at_direction(&self, direction_km: &[f64]) -> Result<Vec<f64>, JsValue> {
        let dir = vec3("directionKm", direction_km)?;
        self.inner
            .surface_point_at_direction(dir)
            .map(|p| p.to_vec())
            .map_err(body_frame_error)
    }

    /// First intersection of a ray starting at `originKm` along `directionKm`
    /// with the ellipsoid surface, or `undefined` if the ray misses.
    #[wasm_bindgen(js_name = surfaceIntercept)]
    pub fn surface_intercept(
        &self,
        origin_km: &[f64],
        direction_km: &[f64],
    ) -> Result<Option<Vec<f64>>, JsValue> {
        let origin = vec3("originKm", origin_km)?;
        let dir = vec3("directionKm", direction_km)?;
        self.inner
            .surface_intercept(origin, dir)
            .map(|opt| opt.map(|p| p.to_vec()))
            .map_err(body_frame_error)
    }

    pub fn equals(&self, other: &BodyEllipsoid) -> bool {
        self.inner == other.inner
    }
}

/// Standard IAU / SPICE planetographic positive-longitude sense for `body`.
#[wasm_bindgen(js_name = positiveLongitudeSenseForIauBody)]
pub fn positive_longitude_sense_for_iau_body(
    #[wasm_bindgen(unchecked_param_type = "IauBody")] body: f64,
) -> Result<PositiveLongitudeSense, JsValue> {
    let body = parse_iau_body(body, "body")?;
    Ok(CorePositiveLongitudeSense::for_iau_body(body).into())
}

/// Sign factor (`+1` for East, `-1` for West) for a [`PositiveLongitudeSense`].
#[wasm_bindgen(js_name = positiveLongitudeSenseSign)]
pub fn positive_longitude_sense_sign(
    #[wasm_bindgen(unchecked_param_type = "PositiveLongitudeSense")] sense: f64,
) -> Result<f64, JsValue> {
    Ok(parse_longitude_sense(sense, "sense")?.sign())
}

/// Planetocentric coordinates (positive-east longitude, latitude, radius in km).
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq)]
pub struct PlanetocentricPosition {
    inner: CorePlanetocentricPosition,
}

#[wasm_bindgen]
impl PlanetocentricPosition {
    /// Construct validated planetocentric coordinates from radians and kilometres.
    #[wasm_bindgen(js_name = fromRadians)]
    pub fn from_radians(
        longitude_east_rad: f64,
        latitude_rad: f64,
        radius_km: f64,
    ) -> Result<PlanetocentricPosition, JsValue> {
        let inner =
            CorePlanetocentricPosition::from_radians(longitude_east_rad, latitude_rad, radius_km)
                .map_err(body_frame_error)?;
        Ok(Self { inner })
    }

    /// Construct validated planetocentric coordinates from degrees and kilometres.
    #[wasm_bindgen(js_name = fromDegrees)]
    pub fn from_degrees(
        longitude_east_deg: f64,
        latitude_deg: f64,
        radius_km: f64,
    ) -> Result<PlanetocentricPosition, JsValue> {
        let inner =
            CorePlanetocentricPosition::from_degrees(longitude_east_deg, latitude_deg, radius_km)
                .map_err(body_frame_error)?;
        Ok(Self { inner })
    }

    #[wasm_bindgen(getter, js_name = longitudeEastRad)]
    pub fn longitude_east_rad(&self) -> f64 {
        self.inner.longitude_east_rad
    }

    #[wasm_bindgen(getter, js_name = latitudeRad)]
    pub fn latitude_rad(&self) -> f64 {
        self.inner.latitude_rad
    }

    #[wasm_bindgen(getter, js_name = radiusKm)]
    pub fn radius_km(&self) -> f64 {
        self.inner.radius_km
    }

    #[wasm_bindgen(getter, js_name = longitudeEastDeg)]
    pub fn longitude_east_deg(&self) -> f64 {
        self.inner.longitude_east_deg()
    }

    #[wasm_bindgen(getter, js_name = latitudeDeg)]
    pub fn latitude_deg(&self) -> f64 {
        self.inner.latitude_deg()
    }

    pub fn equals(&self, other: &PlanetocentricPosition) -> bool {
        self.inner == other.inner
    }
}

/// Convert planetocentric coordinates to a tagged [`BodyFixedPositionKm`].
#[wasm_bindgen(js_name = planetocentricToBodyFixed)]
pub fn planetocentric_to_body_fixed(
    frame: &BodyFixedFrame,
    coords: &PlanetocentricPosition,
) -> Result<BodyFixedPositionKm, JsValue> {
    let inner =
        core_planetocentric_to_body_fixed(frame.inner, coords.inner).map_err(body_frame_error)?;
    Ok(BodyFixedPositionKm { inner })
}

/// Convert a tagged [`BodyFixedPositionKm`] to planetocentric coordinates.
#[wasm_bindgen(js_name = bodyFixedToPlanetocentric)]
pub fn body_fixed_to_planetocentric(
    position: &BodyFixedPositionKm,
) -> Result<PlanetocentricPosition, JsValue> {
    let inner = core_body_fixed_to_planetocentric(position.inner).map_err(body_frame_error)?;
    Ok(PlanetocentricPosition { inner })
}

/// Convert planetocentric `(longitudeEastRad, latitudeRad)` on the surface of
/// `ellipsoid` to a tagged [`BodyFixedPositionKm`].
#[wasm_bindgen(js_name = planetocentricSurfaceToBodyFixed)]
pub fn planetocentric_surface_to_body_fixed(
    frame: &BodyFixedFrame,
    ellipsoid: &BodyEllipsoid,
    longitude_east_rad: f64,
    latitude_rad: f64,
) -> Result<BodyFixedPositionKm, JsValue> {
    let inner = core_planetocentric_surface_to_body_fixed(
        frame.inner,
        ellipsoid.inner,
        longitude_east_rad,
        latitude_rad,
    )
    .map_err(body_frame_error)?;
    Ok(BodyFixedPositionKm { inner })
}

/// Planetographic coordinates with explicit [`PositiveLongitudeSense`].
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq)]
pub struct PlanetographicPosition {
    inner: CorePlanetographicPosition,
}

#[wasm_bindgen]
impl PlanetographicPosition {
    /// Construct validated planetographic coordinates from radians and kilometres.
    #[wasm_bindgen(js_name = fromRadians)]
    pub fn from_radians(
        longitude_rad: f64,
        latitude_rad: f64,
        altitude_km: f64,
        #[wasm_bindgen(unchecked_param_type = "PositiveLongitudeSense")] longitude_sense: f64,
    ) -> Result<PlanetographicPosition, JsValue> {
        let sense = parse_longitude_sense(longitude_sense, "longitudeSense")?;
        let inner = CorePlanetographicPosition::from_radians(
            longitude_rad,
            latitude_rad,
            altitude_km,
            sense,
        )
        .map_err(body_frame_error)?;
        Ok(Self { inner })
    }

    /// Construct validated planetographic coordinates from degrees and kilometres.
    #[wasm_bindgen(js_name = fromDegrees)]
    pub fn from_degrees(
        longitude_deg: f64,
        latitude_deg: f64,
        altitude_km: f64,
        #[wasm_bindgen(unchecked_param_type = "PositiveLongitudeSense")] longitude_sense: f64,
    ) -> Result<PlanetographicPosition, JsValue> {
        let sense = parse_longitude_sense(longitude_sense, "longitudeSense")?;
        let inner = CorePlanetographicPosition::from_degrees(
            longitude_deg,
            latitude_deg,
            altitude_km,
            sense,
        )
        .map_err(body_frame_error)?;
        Ok(Self { inner })
    }

    #[wasm_bindgen(getter, js_name = longitudeRad)]
    pub fn longitude_rad(&self) -> f64 {
        self.inner.longitude_rad
    }

    #[wasm_bindgen(getter, js_name = latitudeRad)]
    pub fn latitude_rad(&self) -> f64 {
        self.inner.latitude_rad
    }

    #[wasm_bindgen(getter, js_name = altitudeKm)]
    pub fn altitude_km(&self) -> f64 {
        self.inner.altitude_km
    }

    #[wasm_bindgen(getter, js_name = longitudeSense)]
    pub fn longitude_sense(&self) -> PositiveLongitudeSense {
        self.inner.longitude_sense.into()
    }

    #[wasm_bindgen(getter, js_name = longitudeDeg)]
    pub fn longitude_deg(&self) -> f64 {
        self.inner.longitude_deg()
    }

    #[wasm_bindgen(getter, js_name = latitudeDeg)]
    pub fn latitude_deg(&self) -> f64 {
        self.inner.latitude_deg()
    }

    pub fn equals(&self, other: &PlanetographicPosition) -> bool {
        self.inner == other.inner
    }
}

/// Convert planetographic coordinates on `ellipsoid` to a tagged [`BodyFixedPositionKm`].
#[wasm_bindgen(js_name = planetographicToBodyFixed)]
pub fn planetographic_to_body_fixed(
    frame: &BodyFixedFrame,
    ellipsoid: &BodyEllipsoid,
    coords: &PlanetographicPosition,
) -> Result<BodyFixedPositionKm, JsValue> {
    let inner = core_planetographic_to_body_fixed(frame.inner, ellipsoid.inner, coords.inner)
        .map_err(body_frame_error)?;
    Ok(BodyFixedPositionKm { inner })
}

/// Convert a tagged [`BodyFixedPositionKm`] to planetographic coordinates on `ellipsoid`.
#[wasm_bindgen(js_name = bodyFixedToPlanetographic)]
pub fn body_fixed_to_planetographic(
    position: &BodyFixedPositionKm,
    ellipsoid: &BodyEllipsoid,
    #[wasm_bindgen(unchecked_param_type = "PositiveLongitudeSense")] longitude_sense: f64,
) -> Result<PlanetographicPosition, JsValue> {
    let sense = parse_longitude_sense(longitude_sense, "longitudeSense")?;
    let inner = core_body_fixed_to_planetographic(position.inner, ellipsoid.inner, sense)
        .map_err(body_frame_error)?;
    Ok(PlanetographicPosition { inner })
}

/// Result of a sub-observer point computation on a reference ellipsoid.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq)]
pub struct SubPointResult {
    inner: CoreSubPointResult,
}

#[wasm_bindgen]
impl SubPointResult {
    #[wasm_bindgen(getter, js_name = surfacePoint)]
    pub fn surface_point(&self) -> BodyFixedPositionKm {
        BodyFixedPositionKm {
            inner: self.inner.surface_point,
        }
    }

    #[wasm_bindgen(getter, js_name = observerToSurfaceKm)]
    pub fn observer_to_surface_km(&self) -> Vec<f64> {
        self.inner.observer_to_surface_km.to_vec()
    }

    #[wasm_bindgen(getter, js_name = rangeKm)]
    pub fn range_km(&self) -> f64 {
        self.inner.range_km
    }

    #[wasm_bindgen(getter, js_name = altitudeKm)]
    pub fn altitude_km(&self) -> f64 {
        self.inner.altitude_km
    }

    #[wasm_bindgen(getter, js_name = surfaceNormal)]
    pub fn surface_normal(&self) -> Vec<f64> {
        self.inner.surface_normal.to_vec()
    }

    pub fn equals(&self, other: &SubPointResult) -> bool {
        self.inner == other.inner
    }
}

/// Compute the geometric sub-observer point on `ellipsoid` for an observer at
/// `observerPosition`.
#[wasm_bindgen(js_name = subObserverPointOnBody)]
pub fn sub_observer_point_on_body(
    ellipsoid: &BodyEllipsoid,
    observer_position: &BodyFixedPositionKm,
    #[wasm_bindgen(unchecked_param_type = "SubPointMethod")] method: f64,
) -> Result<SubPointResult, JsValue> {
    let method = parse_sub_point_method(method, "method")?;
    let inner = core_sub_observer_point_on_body(ellipsoid.inner, observer_position.inner, method)
        .map_err(body_frame_error)?;
    Ok(SubPointResult { inner })
}

/// Surface illumination angles (phase, incidence, emission) at a surface point.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq)]
pub struct IlluminationAngles {
    inner: CoreIlluminationAngles,
}

#[wasm_bindgen]
impl IlluminationAngles {
    #[wasm_bindgen(getter, js_name = phaseRad)]
    pub fn phase_rad(&self) -> f64 {
        self.inner.phase_rad
    }

    #[wasm_bindgen(getter, js_name = incidenceRad)]
    pub fn incidence_rad(&self) -> f64 {
        self.inner.incidence_rad
    }

    #[wasm_bindgen(getter, js_name = emissionRad)]
    pub fn emission_rad(&self) -> f64 {
        self.inner.emission_rad
    }

    #[wasm_bindgen(getter, js_name = phaseDeg)]
    pub fn phase_deg(&self) -> f64 {
        self.inner.phase_deg()
    }

    #[wasm_bindgen(getter, js_name = incidenceDeg)]
    pub fn incidence_deg(&self) -> f64 {
        self.inner.incidence_deg()
    }

    #[wasm_bindgen(getter, js_name = emissionDeg)]
    pub fn emission_deg(&self) -> f64 {
        self.inner.emission_deg()
    }

    #[wasm_bindgen(getter, js_name = illuminatorElevationDeg)]
    pub fn illuminator_elevation_deg(&self) -> f64 {
        self.inner.illuminator_elevation_deg()
    }

    pub fn equals(&self, other: &IlluminationAngles) -> bool {
        self.inner == other.inner
    }
}

/// Compute geometric surface illumination angles (phase, incidence, emission)
/// at `surfacePoint` on `ellipsoid`. All three positions must share the same
/// [`BodyFixedFrame`].
#[wasm_bindgen(js_name = surfaceIlluminationAngles)]
pub fn surface_illumination_angles(
    ellipsoid: &BodyEllipsoid,
    surface_point: &BodyFixedPositionKm,
    observer_position: &BodyFixedPositionKm,
    illuminator_position: &BodyFixedPositionKm,
) -> Result<IlluminationAngles, JsValue> {
    let inner = core_surface_illumination_angles(
        ellipsoid.inner,
        surface_point.inner,
        observer_position.inner,
        illuminator_position.inner,
    )
    .map_err(body_frame_error)?;
    Ok(IlluminationAngles { inner })
}

/// Local East-North-Up orthonormal basis at a body surface site.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq)]
pub struct LocalEnuBasis {
    inner: CoreLocalEnuBasis,
}

#[wasm_bindgen]
impl LocalEnuBasis {
    #[wasm_bindgen(getter)]
    pub fn east(&self) -> Vec<f64> {
        self.inner.east.to_vec()
    }

    #[wasm_bindgen(getter)]
    pub fn north(&self) -> Vec<f64> {
        self.inner.north.to_vec()
    }

    #[wasm_bindgen(getter)]
    pub fn up(&self) -> Vec<f64> {
        self.inner.up.to_vec()
    }

    pub fn equals(&self, other: &LocalEnuBasis) -> bool {
        self.inner == other.inner
    }
}

/// Topocentric look angle from a body surface observer.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq)]
pub struct BodySurfaceLookAngle {
    inner: CoreBodySurfaceLookAngle,
}

#[wasm_bindgen]
impl BodySurfaceLookAngle {
    #[wasm_bindgen(getter, js_name = azimuthDeg)]
    pub fn azimuth_deg(&self) -> f64 {
        self.inner.azimuth_deg
    }

    #[wasm_bindgen(getter, js_name = elevationDeg)]
    pub fn elevation_deg(&self) -> f64 {
        self.inner.elevation_deg
    }

    #[wasm_bindgen(getter, js_name = rangeKm)]
    pub fn range_km(&self) -> f64 {
        self.inner.range_km
    }

    #[wasm_bindgen(getter, js_name = azimuthRad)]
    pub fn azimuth_rad(&self) -> f64 {
        self.inner.azimuth_rad
    }

    #[wasm_bindgen(getter, js_name = elevationRad)]
    pub fn elevation_rad(&self) -> f64 {
        self.inner.elevation_rad
    }

    #[wasm_bindgen(getter, js_name = topocentricEnuKm)]
    pub fn topocentric_enu_km(&self) -> Vec<f64> {
        self.inner.topocentric_enu_km.to_vec()
    }

    pub fn equals(&self, other: &BodySurfaceLookAngle) -> bool {
        self.inner == other.inner
    }
}

/// Observer stationed on (or above) a solar-system body's reference ellipsoid.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq)]
pub struct BodySurfaceObserver {
    inner: CoreBodySurfaceObserver,
}

#[wasm_bindgen]
impl BodySurfaceObserver {
    /// Construct a surface observer from a tagged body-fixed Cartesian position.
    #[wasm_bindgen(js_name = fromBodyFixed)]
    pub fn from_body_fixed(
        position: &BodyFixedPositionKm,
        ellipsoid: &BodyEllipsoid,
    ) -> Result<BodySurfaceObserver, JsValue> {
        let inner = CoreBodySurfaceObserver::from_body_fixed(position.inner, ellipsoid.inner)
            .map_err(body_frame_error)?;
        Ok(Self { inner })
    }

    /// Construct a surface observer from planetographic coordinates on `ellipsoid`.
    #[wasm_bindgen(js_name = fromPlanetographic)]
    pub fn from_planetographic(
        frame: &BodyFixedFrame,
        ellipsoid: &BodyEllipsoid,
        coords: &PlanetographicPosition,
    ) -> Result<BodySurfaceObserver, JsValue> {
        let inner = CoreBodySurfaceObserver::from_planetographic(
            frame.inner,
            ellipsoid.inner,
            coords.inner,
        )
        .map_err(body_frame_error)?;
        Ok(Self { inner })
    }

    /// Construct a surface observer from planetocentric coordinates.
    #[wasm_bindgen(js_name = fromPlanetocentric)]
    pub fn from_planetocentric(
        frame: &BodyFixedFrame,
        ellipsoid: &BodyEllipsoid,
        coords: &PlanetocentricPosition,
    ) -> Result<BodySurfaceObserver, JsValue> {
        let inner = CoreBodySurfaceObserver::from_planetocentric(
            frame.inner,
            ellipsoid.inner,
            coords.inner,
        )
        .map_err(body_frame_error)?;
        Ok(Self { inner })
    }

    #[wasm_bindgen(getter)]
    pub fn frame(&self) -> BodyFixedFrame {
        BodyFixedFrame {
            inner: self.inner.frame,
        }
    }

    #[wasm_bindgen(getter)]
    pub fn ellipsoid(&self) -> BodyEllipsoid {
        BodyEllipsoid {
            inner: self.inner.ellipsoid,
        }
    }

    #[wasm_bindgen(getter, js_name = positionKm)]
    pub fn position_km(&self) -> Vec<f64> {
        self.inner.position_km.to_vec()
    }

    #[wasm_bindgen(getter)]
    pub fn position(&self) -> BodyFixedPositionKm {
        BodyFixedPositionKm {
            inner: self.inner.position(),
        }
    }

    /// Outward unit surface normal at the observer's sub-observer point.
    #[wasm_bindgen(js_name = surfaceNormal)]
    pub fn surface_normal(&self) -> Result<Vec<f64>, JsValue> {
        self.inner
            .surface_normal()
            .map(|n| n.to_vec())
            .map_err(body_frame_error)
    }

    /// Local East-North-Up orthonormal basis at the observer's site.
    #[wasm_bindgen(js_name = localEnuBasis)]
    pub fn local_enu_basis(&self) -> Result<LocalEnuBasis, JsValue> {
        let inner = self.inner.local_enu_basis().map_err(body_frame_error)?;
        Ok(LocalEnuBasis { inner })
    }

    /// Geometric topocentric azimuth, elevation, and range to `target` in the
    /// same [`BodyFixedFrame`]. Rejects cross-frame targets with
    /// `BodyFrameError` (`FRAME_MISMATCH`).
    #[wasm_bindgen(js_name = lookAngleFromBodyFixed)]
    pub fn look_angle_from_body_fixed(
        &self,
        target: &BodyFixedPositionKm,
    ) -> Result<BodySurfaceLookAngle, JsValue> {
        let inner = self
            .inner
            .look_angle_from_body_fixed(target.inner)
            .map_err(body_frame_error)?;
        Ok(BodySurfaceLookAngle { inner })
    }

    pub fn equals(&self, other: &BodySurfaceObserver) -> bool {
        self.inner == other.inner
    }
}

/// Result of [`observeFromBodySurface`].
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq)]
pub struct BodySurfaceObservation {
    inner: CoreBodySurfaceObservation,
}

#[wasm_bindgen]
impl BodySurfaceObservation {
    #[wasm_bindgen(getter, js_name = lookAngle)]
    pub fn look_angle(&self) -> BodySurfaceLookAngle {
        BodySurfaceLookAngle {
            inner: self.inner.look_angle,
        }
    }

    #[wasm_bindgen(getter, js_name = lightTimeS)]
    pub fn light_time_s(&self) -> f64 {
        self.inner.light_time_s
    }

    #[wasm_bindgen(getter, js_name = astrometricIcrfKm)]
    pub fn astrometric_icrf_km(&self) -> Vec<f64> {
        self.inner.astrometric_icrf_km.to_vec()
    }

    #[wasm_bindgen(getter, js_name = apparentIcrfKm)]
    pub fn apparent_icrf_km(&self) -> Vec<f64> {
        self.inner.apparent_icrf_km.to_vec()
    }

    #[wasm_bindgen(getter, js_name = apparentBodyFixedKm)]
    pub fn apparent_body_fixed_km(&self) -> Vec<f64> {
        self.inner.apparent_body_fixed_km.to_vec()
    }

    pub fn equals(&self, other: &BodySurfaceObservation) -> bool {
        self.inner == other.inner
    }
}

fn read_vec3_prop(obj: &JsValue, key: &str, container: &str) -> Result<[f64; 3], JsValue> {
    let val = js_sys::Reflect::get(obj, &JsValue::from_str(key))?;
    let label = format!("{container}.{key}");
    let values: Vec<f64> = if let Some(arr) = val.dyn_ref::<js_sys::Float64Array>() {
        crate::decode::numbers(arr)?
    } else if crate::decode::is_array(&val)? {
        let arr: crate::decode::InputArray = val.unchecked_into();
        let mut out = Vec::new();
        for i in 0..arr.length()? {
            let elem = arr
                .get(i)?
                .as_f64()
                .ok_or_else(|| type_error(&format!("{label}[{i}] must be a number")))?;
            out.push(elem);
        }
        out
    } else {
        return Err(type_error(&format!(
            "{label} must be an array or Float64Array of length 3"
        )));
    };
    vec3(&label, &values)
}

fn parse_observe_options(value: JsValue) -> Result<CoreBodyObserveOptions, JsValue> {
    if value.is_undefined() || value.is_null() {
        return Ok(CoreBodyObserveOptions::default());
    }
    if let Some(label) = value.as_string() {
        return match label.as_str() {
            "apparent" => Ok(CoreBodyObserveOptions::default()),
            "astrometric" => Ok(CoreBodyObserveOptions::astrometric()),
            "geometric" => Ok(CoreBodyObserveOptions::geometric()),
            other => Err(type_error(&format!(
                "invalid BodyObserveOptions {other:?}: expected \"apparent\", \"astrometric\", \"geometric\", or an options object"
            ))),
        };
    }
    reject_unknown_keys(
        &value,
        "BodyObserveOptions",
        &["lightTime", "deflection", "aberration"],
    )?;
    let mut opts = CoreBodyObserveOptions::default();
    let lt = js_sys::Reflect::get(&value, &JsValue::from_str("lightTime"))?;
    if !lt.is_undefined() && !lt.is_null() {
        opts = opts.with_light_time(
            lt.as_bool()
                .ok_or_else(|| type_error("BodyObserveOptions.lightTime must be a boolean"))?,
        );
    }
    let defl = js_sys::Reflect::get(&value, &JsValue::from_str("deflection"))?;
    if !defl.is_undefined() && !defl.is_null() {
        opts = opts.with_deflection(
            defl.as_bool()
                .ok_or_else(|| type_error("BodyObserveOptions.deflection must be a boolean"))?,
        );
    }
    let aber = js_sys::Reflect::get(&value, &JsValue::from_str("aberration"))?;
    if !aber.is_undefined() && !aber.is_null() {
        opts = opts.with_aberration(
            aber.as_bool()
                .ok_or_else(|| type_error("BodyObserveOptions.aberration must be a boolean"))?,
        );
    }
    Ok(opts)
}

/// Observe `target` from `observer` at `orientation.etTdbS` with optional light
/// time, solar gravitational deflection, and special-relativistic stellar
/// aberration.
///
/// `target` is a tagged object:
/// - `{ kind: "spk", kernel: Spk, naifId: number }`
/// - `{ kind: "spkKernels", kernels: SpkKernels, naifId: number }`
/// - `{ kind: "barycentricState", kernel: Spk, positionKm: Vec3, velocityKmS: Vec3 }`
/// - `{ kind: "directBarycentricStates", observerBodyPositionKm: Vec3, observerBodyVelocityKmS: Vec3, targetPositionKm: Vec3, targetVelocityKmS: Vec3, sunPositionKm?: Vec3 | null }`
///
/// Rejects frame mismatches (`BodyObserveError` with `BODY_FRAME`), SPK errors
/// (`SPK`), and composed barycentric observer speeds at or above `c / 2`
/// (`OBSERVER_SPEED_EXCEEDS_LIMIT`).
#[wasm_bindgen(js_name = observeFromBodySurface)]
pub fn observe_from_body_surface(
    observer: &BodySurfaceObserver,
    orientation: &BodyOrientation,
    #[wasm_bindgen(unchecked_param_type = "BodyTargetInput")] target: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "BodyObserveOptionsInput | null")]
    options: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "Spk | null")] spk: Option<Spk>,
    #[wasm_bindgen(unchecked_optional_param_type = "SpkKernels | null")] spk_kernels: Option<
        SpkKernels,
    >,
) -> Result<BodySurfaceObservation, JsValue> {
    if !target.is_object() || target.is_null() || crate::decode::is_array(&target)? {
        return Err(type_error("target must be a tagged BodyTarget object"));
    }
    let kind = js_sys::Reflect::get(&target, &JsValue::from_str("kind"))?
        .as_string()
        .ok_or_else(|| {
            type_error(
                "target.kind must be \"spk\", \"spkKernels\", \"barycentricState\", or \"directBarycentricStates\"",
            )
        })?;
    let opts = parse_observe_options(options)?;

    let inner = match kind.as_str() {
        "spk" => {
            reject_unknown_keys(&target, "BodyTarget", &["kind", "naifId"])?;
            if spk_kernels.is_some() {
                return Err(type_error(
                    "target kind \"spk\" does not accept an SpkKernels handle",
                ));
            }
            let kernel = spk.as_ref().ok_or_else(|| {
                type_error("target kind \"spk\" requires a live Spk handle in target.kernel")
            })?;
            let naif_num = js_sys::Reflect::get(&target, &JsValue::from_str("naifId"))?
                .as_f64()
                .ok_or_else(|| type_error("target.naifId must be a number"))?;
            let naif_id = i32_arg(naif_num, "target.naifId")?;
            core_observe_from_body_surface(
                &observer.inner,
                &orientation.inner,
                CoreBodyTarget::Spk {
                    kernel: kernel.core(),
                    naif_id,
                },
                opts,
            )
            .map_err(body_observe_error)?
        }
        "spkKernels" => {
            reject_unknown_keys(&target, "BodyTarget", &["kind", "naifId"])?;
            if spk.is_some() {
                return Err(type_error(
                    "target kind \"spkKernels\" does not accept an Spk handle",
                ));
            }
            let kernels = spk_kernels.as_ref().ok_or_else(|| {
                type_error(
                    "target kind \"spkKernels\" requires a live SpkKernels handle in target.kernels",
                )
            })?;
            let naif_num = js_sys::Reflect::get(&target, &JsValue::from_str("naifId"))?
                .as_f64()
                .ok_or_else(|| type_error("target.naifId must be a number"))?;
            let naif_id = i32_arg(naif_num, "target.naifId")?;
            core_observe_from_body_surface(
                &observer.inner,
                &orientation.inner,
                CoreBodyTarget::SpkKernels {
                    kernels: kernels.core(),
                    naif_id,
                },
                opts,
            )
            .map_err(body_observe_error)?
        }
        "barycentricState" => {
            reject_unknown_keys(
                &target,
                "BodyTarget",
                &["kind", "positionKm", "velocityKmS"],
            )?;
            if spk_kernels.is_some() {
                return Err(type_error(
                    "target kind \"barycentricState\" does not accept an SpkKernels handle",
                ));
            }
            let kernel = spk.as_ref().ok_or_else(|| {
                type_error(
                    "target kind \"barycentricState\" requires a live Spk handle in target.kernel",
                )
            })?;
            let position_km = read_vec3_prop(&target, "positionKm", "target")?;
            let velocity_km_s = read_vec3_prop(&target, "velocityKmS", "target")?;
            core_observe_from_body_surface(
                &observer.inner,
                &orientation.inner,
                CoreBodyTarget::BarycentricState {
                    kernel: kernel.core(),
                    position_km,
                    velocity_km_s,
                },
                opts,
            )
            .map_err(body_observe_error)?
        }
        "directBarycentricStates" => {
            reject_unknown_keys(
                &target,
                "BodyTarget",
                &[
                    "kind",
                    "observerBodyPositionKm",
                    "observerBodyVelocityKmS",
                    "targetPositionKm",
                    "targetVelocityKmS",
                    "sunPositionKm",
                ],
            )?;
            if spk.is_some() || spk_kernels.is_some() {
                return Err(type_error(
                    "target kind \"directBarycentricStates\" does not accept Spk or SpkKernels handles",
                ));
            }
            let observer_body_position_km =
                read_vec3_prop(&target, "observerBodyPositionKm", "target")?;
            let observer_body_velocity_km_s =
                read_vec3_prop(&target, "observerBodyVelocityKmS", "target")?;
            let target_position_km = read_vec3_prop(&target, "targetPositionKm", "target")?;
            let target_velocity_km_s = read_vec3_prop(&target, "targetVelocityKmS", "target")?;
            let sun_val = js_sys::Reflect::get(&target, &JsValue::from_str("sunPositionKm"))?;
            let sun_position_km = if sun_val.is_undefined() || sun_val.is_null() {
                None
            } else {
                Some(read_vec3_prop(&target, "sunPositionKm", "target")?)
            };
            core_observe_from_body_surface(
                &observer.inner,
                &orientation.inner,
                CoreBodyTarget::DirectBarycentricStates {
                    observer_body_position_km,
                    observer_body_velocity_km_s,
                    target_position_km,
                    target_velocity_km_s,
                    sun_position_km,
                },
                opts,
            )
            .map_err(body_observe_error)?
        }
        other => {
            return Err(type_error(&format!(
                "invalid target.kind {other:?}: expected \"spk\", \"spkKernels\", \"barycentricState\", or \"directBarycentricStates\""
            )));
        }
    };

    Ok(BodySurfaceObservation { inner })
}
