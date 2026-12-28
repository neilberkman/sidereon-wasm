//! IERS 2010 orientation and propagation context.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::sync::Arc;

use serde::Serialize;
use sidereon_core::astro::frames::iau2006::Iau2006Rotation as CoreIau2006Rotation;
use sidereon_core::astro::frames::{
    EarthOrientation as CoreEarthOrientation, EarthOrientationProvider,
    Iers2010EarthOrientationProvider as CoreProvider, Iers2010EopSample as CoreEopSample,
    PolarMotionSample as CorePolarMotionSample,
    PolarMotionSeriesEarthOrientationProvider as CorePolarMotionProvider,
};
use sidereon_core::astro::propagator::PropagationContext as CoreContext;
use wasm_bindgen::prelude::*;

use crate::de::DeEphemeris;
use crate::domain_error::frame_error;
use crate::eop::{parse_leap_second_entries_js, parse_ut1_entries_js, TimeTables};
use crate::error::{range_error, to_plain_js, type_error, ut1_validity};
use crate::marshal::{mat3_flat, vec3};
use crate::spp::degrade_reason_label;

#[wasm_bindgen(typescript_custom_section)]
const TS_EARTH_ORIENTATION: &str = r#"
export interface InterpolatedEopUtc {
  ut1MinusUtcS: number;
  xpRad: number;
  ypRad: number;
}
"#;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct InterpolatedEopUtcJs {
    ut1_minus_utc_s: f64,
    xp_rad: f64,
    yp_rad: f64,
}

fn vec2(name: &str, values: &[f64]) -> Result<[f64; 2], JsValue> {
    values
        .try_into()
        .map_err(|_| type_error(&format!("{name} must have length 2, got {}", values.len())))
}

fn parse_mjd(mjd: f64) -> Result<i32, JsValue> {
    if mjd.fract() == 0.0 && (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&mjd) {
        Ok(mjd as i32)
    } else {
        Err(range_error("mjdUtc must be a signed 32-bit integer"))
    }
}

/// Daily Earth orientation sample for IERS 2010.
#[wasm_bindgen]
#[derive(Clone, PartialEq)]
pub struct Iers2010EopSample(CoreEopSample);

/// A value of an EOP sample, or `None` where it is missing.
fn known(value: f64) -> Option<f64> {
    (!value.is_nan()).then_some(value)
}

impl Iers2010EopSample {
    pub(crate) fn from_core(sample: CoreEopSample) -> Self {
        Self(sample)
    }
}

#[wasm_bindgen]
impl Iers2010EopSample {
    /// Compare the stored value.
    pub fn equals(&self, other: &Iers2010EopSample) -> bool {
        // Missing values are NaN in the engine and equal each other here.
        let present = |sample: &CoreEopSample| CoreEopSample {
            lod_s: sample.lod().unwrap_or_default(),
            dx_arcsec: known(sample.dx_arcsec).unwrap_or_default(),
            dy_arcsec: known(sample.dy_arcsec).unwrap_or_default(),
            ..*sample
        };
        present(&self.0) == present(&other.0)
            && self.lod_s().is_some() == other.lod_s().is_some()
            && self.dx_arcsec().is_some() == other.dx_arcsec().is_some()
            && self.dy_arcsec().is_some() == other.dy_arcsec().is_some()
    }

    /// Specify daily Earth orientation parameters and optional pole rates.
    ///
    /// `lodS`, `dxArcsec` and `dyArcsec` are `null` or `undefined` where the
    /// source has no value, as in the predicted rows of IERS files.
    #[allow(clippy::too_many_arguments)]
    #[wasm_bindgen(constructor)]
    pub fn new(
        mjd_utc: f64,
        xp_arcsec: f64,
        yp_arcsec: f64,
        ut1_minus_utc_s: f64,
        lod_s: Option<f64>,
        dx_arcsec: Option<f64>,
        dy_arcsec: Option<f64>,
        pole_rates_rad_s: Option<Vec<f64>>,
    ) -> Result<Self, JsValue> {
        let pole_rates_rad_s = pole_rates_rad_s
            .map(|rates| {
                rates
                    .try_into()
                    .map_err(|_| type_error("poleRatesRadS must have length 2"))
            })
            .transpose()?;
        Ok(Self(CoreEopSample {
            mjd_utc: parse_mjd(mjd_utc)?,
            xp_arcsec,
            yp_arcsec,
            ut1_minus_utc_s,
            lod_s: lod_s.unwrap_or(CoreEopSample::MISSING),
            dx_arcsec: dx_arcsec.unwrap_or(CoreEopSample::MISSING),
            dy_arcsec: dy_arcsec.unwrap_or(CoreEopSample::MISSING),
            pole_rates_rad_s,
        }))
    }

    /// UTC Modified Julian Date at midnight.
    #[wasm_bindgen(getter, js_name = mjdUtc)]
    pub fn mjd_utc(&self) -> i32 {
        self.0.mjd_utc
    }

    /// Polar motion X in arcseconds.
    #[wasm_bindgen(getter, js_name = xpArcsec)]
    pub fn xp_arcsec(&self) -> f64 {
        self.0.xp_arcsec
    }

    /// Polar motion Y in arcseconds.
    #[wasm_bindgen(getter, js_name = ypArcsec)]
    pub fn yp_arcsec(&self) -> f64 {
        self.0.yp_arcsec
    }

    /// UT1 minus UTC in seconds.
    #[wasm_bindgen(getter, js_name = ut1MinusUtcS)]
    pub fn ut1_minus_utc_s(&self) -> f64 {
        self.0.ut1_minus_utc_s
    }

    /// Excess length of day in seconds; `undefined` where it is missing.
    #[wasm_bindgen(getter, js_name = lodS)]
    pub fn lod_s(&self) -> Option<f64> {
        self.0.lod()
    }

    /// Celestial intermediate pole X correction in arcseconds; `undefined` where it is missing.
    #[wasm_bindgen(getter, js_name = dxArcsec)]
    pub fn dx_arcsec(&self) -> Option<f64> {
        known(self.0.dx_arcsec)
    }

    /// Celestial intermediate pole Y correction in arcseconds; `undefined` where it is missing.
    #[wasm_bindgen(getter, js_name = dyArcsec)]
    pub fn dy_arcsec(&self) -> Option<f64> {
        known(self.0.dy_arcsec)
    }

    /// Optional x and y pole rates in radians per second.
    #[wasm_bindgen(getter, js_name = poleRatesRadS)]
    pub fn pole_rates_rad_s(&self) -> Option<Vec<f64>> {
        self.0.pole_rates_rad_s.map(|rates| rates.to_vec())
    }
}

/// Orientation and rotation rates between GCRF and ITRF.
#[wasm_bindgen]
#[derive(Clone, PartialEq)]
pub struct EarthOrientation(pub(crate) CoreEarthOrientation);

#[wasm_bindgen]
impl EarthOrientation {
    /// Compare the stored value.
    pub fn equals(&self, other: &EarthOrientation) -> bool {
        self.0 == other.0
    }

    /// IERS 2010 rotation quaternion, scalar component first.
    #[wasm_bindgen(js_name = iers2010Quaternion)]
    pub fn iers2010_quaternion(&self) -> Option<Vec<f64>> {
        self.0
            .iers2010_quaternion()
            .map(|quaternion| quaternion.to_vec())
    }

    /// Rate of Earth rotation in ITRF, radians per second.
    #[wasm_bindgen(js_name = earthRotationVectorItrfRadS)]
    pub fn earth_rotation_vector_itrf_rad_s(&self) -> Vec<f64> {
        self.0.earth_rotation_vector_itrf_rad_s().to_vec()
    }

    /// First UT1 table departure, if this orientation contains one.
    #[wasm_bindgen(js_name = ut1Degraded, unchecked_return_type = "Ut1DegradeReason | undefined")]
    pub fn ut1_degraded(&self) -> Option<String> {
        self.0
            .ut1_degraded()
            .map(|reason| degrade_reason_label(reason).to_owned())
    }

    /// Rotation from GCRF into ITRF.
    #[wasm_bindgen(js_name = gcrfToItrfMatrix)]
    pub fn gcrf_to_itrf_matrix(&self) -> Vec<f64> {
        mat3_flat(&self.0.gcrf_to_itrf_matrix())
    }

    /// Rotation from ITRF into GCRF.
    #[wasm_bindgen(js_name = itrfToGcrfMatrix)]
    pub fn itrf_to_gcrf_matrix(&self) -> Vec<f64> {
        mat3_flat(&self.0.itrf_to_gcrf_matrix())
    }

    /// Time derivative of the GCRF to ITRF rotation, per second.
    #[wasm_bindgen(js_name = gcrfToItrfRotationRateMatrix)]
    pub fn gcrf_to_itrf_rotation_rate_matrix(&self) -> Vec<f64> {
        mat3_flat(&self.0.gcrf_to_itrf_rotation_rate_matrix())
    }

    /// Time derivative of the ITRF to GCRF rotation, per second.
    #[wasm_bindgen(js_name = itrfToGcrfRotationRateMatrix)]
    pub fn itrf_to_gcrf_rotation_rate_matrix(&self) -> Vec<f64> {
        mat3_flat(&self.0.itrf_to_gcrf_rotation_rate_matrix())
    }

    /// Rotate a terrestrial ITRF position vector in metres into GCRF.
    #[wasm_bindgen(js_name = itrfToGcrfPositionM)]
    pub fn itrf_to_gcrf_position_m(&self, position_itrf_m: &[f64]) -> Result<Vec<f64>, JsValue> {
        self.0
            .itrf_to_gcrf_position_m(vec3("positionItrfM", position_itrf_m)?)
            .map(|position| position.to_vec())
            .map_err(frame_error)
    }
}

/// IAU 2006 orientation with separate celestial and terrestrial rotations through CIRS.
#[wasm_bindgen]
#[derive(Clone, Copy)]
pub struct Iau2006Rotation(CoreIau2006Rotation);

#[wasm_bindgen]
impl Iau2006Rotation {
    /// Evaluate orientation from two-part TT and UT1 Julian dates and polar motion `[xp, yp]` in radians.
    #[wasm_bindgen(constructor)]
    pub fn new(tt: &[f64], ut1: &[f64], polar_motion_rad: &[f64]) -> Result<Self, JsValue> {
        CoreIau2006Rotation::new(
            vec2("tt", tt)?,
            vec2("ut1", ut1)?,
            vec2("polarMotionRad", polar_motion_rad)?,
        )
        .map(Self)
        .map_err(frame_error)
    }

    /// Evaluate orientation from a two-part UTC Julian date and bracketing IERS samples.
    #[wasm_bindgen(js_name = fromUtc)]
    pub fn from_utc(
        utc: &[f64],
        before: &Iers2010EopSample,
        after: &Iers2010EopSample,
    ) -> Result<Self, JsValue> {
        CoreIau2006Rotation::from_utc(vec2("utc", utc)?, before.0, after.0)
            .map(Self)
            .map_err(frame_error)
    }

    /// Evaluate orientation from a two-part UTC Julian date, bracketing IERS
    /// samples, and a caller-supplied leap-second table (`LeapSecondFile` or
    /// `LeapSecondEntry[]`).
    #[wasm_bindgen(js_name = fromUtcWithLeapSeconds)]
    pub fn from_utc_with_leap_seconds(
        utc: &[f64],
        before: &Iers2010EopSample,
        after: &Iers2010EopSample,
        #[wasm_bindgen(unchecked_param_type = "LeapSecondFile | LeapSecondEntry[]")]
        leap_seconds: JsValue,
    ) -> Result<Self, JsValue> {
        let leap_seconds = parse_leap_second_entries_js(leap_seconds)?;
        CoreIau2006Rotation::from_utc_with_leap_seconds(
            vec2("utc", utc)?,
            before.0,
            after.0,
            &leap_seconds,
        )
        .map(Self)
        .map_err(frame_error)
    }

    /// Interpolate `(ut1MinusUtcS, xpRad, ypRad)` between two daily EOP rows at
    /// a two-part UTC quasi-Julian date using the built-in leap-second table.
    #[wasm_bindgen(js_name = interpolateEopUtc, unchecked_return_type = "InterpolatedEopUtc")]
    pub fn interpolate_eop_utc(
        utc: &[f64],
        before: &Iers2010EopSample,
        after: &Iers2010EopSample,
    ) -> Result<JsValue, JsValue> {
        let (dut1, pm) =
            CoreIau2006Rotation::interpolate_eop_utc(vec2("utc", utc)?, before.0, after.0)
                .map_err(frame_error)?;
        to_plain_js(
            &InterpolatedEopUtcJs {
                ut1_minus_utc_s: dut1,
                xp_rad: pm.xp_rad,
                yp_rad: pm.yp_rad,
            },
            "InterpolatedEopUtc",
        )
    }

    /// Interpolate `(ut1MinusUtcS, xpRad, ypRad)` between two daily EOP rows at
    /// a two-part UTC quasi-Julian date using a caller-supplied leap-second table.
    #[wasm_bindgen(
        js_name = interpolateEopUtcWithLeapSeconds,
        unchecked_return_type = "InterpolatedEopUtc"
    )]
    pub fn interpolate_eop_utc_with_leap_seconds(
        utc: &[f64],
        before: &Iers2010EopSample,
        after: &Iers2010EopSample,
        #[wasm_bindgen(unchecked_param_type = "LeapSecondFile | LeapSecondEntry[]")]
        leap_seconds: JsValue,
    ) -> Result<JsValue, JsValue> {
        let leap_seconds = parse_leap_second_entries_js(leap_seconds)?;
        let (dut1, pm) = CoreIau2006Rotation::interpolate_eop_utc_with_leap_seconds(
            vec2("utc", utc)?,
            before.0,
            after.0,
            &leap_seconds,
        )
        .map_err(frame_error)?;
        to_plain_js(
            &InterpolatedEopUtcJs {
                ut1_minus_utc_s: dut1,
                xp_rad: pm.xp_rad,
                yp_rad: pm.yp_rad,
            },
            "InterpolatedEopUtc",
        )
    }

    /// GCRS-to-CIRS rotation matrix, flat row-major.
    #[wasm_bindgen(js_name = gcrsToCirsMatrix)]
    pub fn gcrs_to_cirs_matrix(&self) -> Vec<f64> {
        mat3_flat(self.0.gcrs_to_cirs_matrix())
    }

    /// CIRS-to-ITRS rotation matrix, flat row-major.
    #[wasm_bindgen(js_name = cirsToItrsMatrix)]
    pub fn cirs_to_itrs_matrix(&self) -> Vec<f64> {
        mat3_flat(self.0.cirs_to_itrs_matrix())
    }

    /// Rotate a geocentric vector from GCRS to ITRS, preserving its units.
    #[allow(clippy::wrong_self_convention)]
    #[wasm_bindgen(js_name = toItrs)]
    pub fn to_itrs(&self, position: &[f64]) -> Result<Vec<f64>, JsValue> {
        Ok(self.0.to_itrs(vec3("position", position)?).to_vec())
    }

    /// Rotate a geocentric vector from ITRS to GCRS, preserving its units.
    #[allow(clippy::wrong_self_convention)]
    #[wasm_bindgen(js_name = toGcrs)]
    pub fn to_gcrs(&self, position: &[f64]) -> Result<Vec<f64>, JsValue> {
        Ok(self.0.to_gcrs(vec3("position", position)?).to_vec())
    }
}

/// CIO-based IERS 2010 provider from daily Earth orientation samples.
#[wasm_bindgen]
#[derive(Clone, PartialEq)]
pub struct Iers2010EarthOrientationProvider(pub(crate) Arc<CoreProvider>);

impl Iers2010EarthOrientationProvider {
    pub(crate) fn from_core(provider: CoreProvider) -> Self {
        Self(Arc::new(provider))
    }
}

/// One polar-motion series sample `(epochTdbSeconds, xpRad, ypRad)`.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq)]
pub struct PolarMotionSample(CorePolarMotionSample);

impl PolarMotionSample {
    pub(crate) fn from_core(sample: CorePolarMotionSample) -> Self {
        Self(sample)
    }
}

#[wasm_bindgen]
impl PolarMotionSample {
    /// Construct a sample from polar-motion coordinates in radians.
    #[wasm_bindgen(js_name = fromRadians)]
    pub fn from_radians(
        epoch_tdb_seconds: f64,
        xp_rad: f64,
        yp_rad: f64,
    ) -> Result<PolarMotionSample, JsValue> {
        CorePolarMotionSample::from_radians(epoch_tdb_seconds, xp_rad, yp_rad)
            .map(Self)
            .map_err(frame_error)
    }

    /// Construct a sample from polar-motion coordinates in arcseconds.
    #[wasm_bindgen(js_name = fromArcseconds)]
    pub fn from_arcseconds(
        epoch_tdb_seconds: f64,
        xp_arcsec: f64,
        yp_arcsec: f64,
    ) -> Result<PolarMotionSample, JsValue> {
        CorePolarMotionSample::from_arcseconds(epoch_tdb_seconds, xp_arcsec, yp_arcsec)
            .map(Self)
            .map_err(frame_error)
    }

    /// Sample epoch in TDB seconds since J2000.
    #[wasm_bindgen(getter, js_name = epochTdbSeconds)]
    pub fn epoch_tdb_seconds(&self) -> f64 {
        self.0.epoch_tdb_seconds
    }

    /// Polar motion X in radians.
    #[wasm_bindgen(getter, js_name = xpRad)]
    pub fn xp_rad(&self) -> f64 {
        self.0.polar_motion.xp_rad
    }

    /// Polar motion Y in radians.
    #[wasm_bindgen(getter, js_name = ypRad)]
    pub fn yp_rad(&self) -> f64 {
        self.0.polar_motion.yp_rad
    }

    /// Compare two polar-motion samples for equality.
    pub fn equals(&self, other: &PolarMotionSample) -> bool {
        self.0 == other.0
    }
}

#[wasm_bindgen]
impl Iers2010EarthOrientationProvider {
    #[wasm_bindgen(js_name = __cloneHandle, skip_typescript)]
    pub fn clone_handle(&self) -> Self {
        self.clone()
    }

    /// Compare the stored value.
    pub fn equals(&self, other: &Iers2010EarthOrientationProvider) -> bool {
        self.0 == other.0
    }

    /// Build a strict provider from samples in increasing UTC MJD order.
    /// The call copies the handles; the caller frees them.
    #[wasm_bindgen(constructor)]
    pub fn new(samples: Vec<Iers2010EopSample>) -> Result<Self, JsValue> {
        CoreProvider::new(samples.into_iter().map(|sample| sample.0).collect())
            .map(Arc::new)
            .map(Self)
            .map_err(frame_error)
    }

    /// Build a strict provider from daily EOP samples together with a
    /// caller-supplied leap-second table (`LeapSecondFile` or `LeapSecondEntry[]`).
    /// The call copies the handles; the caller frees them.
    #[wasm_bindgen(js_name = newWithLeapSeconds)]
    pub fn new_with_leap_seconds(
        samples: Vec<Iers2010EopSample>,
        #[wasm_bindgen(unchecked_param_type = "LeapSecondFile | LeapSecondEntry[]")]
        leap_seconds: JsValue,
    ) -> Result<Self, JsValue> {
        let leap_seconds = parse_leap_second_entries_js(leap_seconds)?;
        CoreProvider::new_with_leap_seconds(
            samples.into_iter().map(|sample| sample.0).collect(),
            leap_seconds,
        )
        .map(Arc::new)
        .map(Self)
        .map_err(frame_error)
    }

    /// Select the policy for epochs outside available samples.
    #[wasm_bindgen(js_name = withValidity)]
    pub fn with_validity(
        &self,
        #[wasm_bindgen(unchecked_param_type = "Ut1Validity")] validity: String,
    ) -> Result<Self, JsValue> {
        Ok(Self(Arc::new(
            self.0
                .as_ref()
                .clone()
                .with_validity(ut1_validity(Some(validity))?),
        )))
    }

    /// Evaluate at UTC MJD and seconds within that UTC day.
    #[wasm_bindgen(js_name = orientationAtUtcMjd)]
    pub fn orientation_at_utc_mjd(
        &self,
        mjd_utc: f64,
        seconds_in_day: f64,
    ) -> Result<EarthOrientation, JsValue> {
        self.0
            .orientation_at_utc_mjd(parse_mjd(mjd_utc)?, seconds_in_day)
            .map(EarthOrientation)
            .map_err(frame_error)
    }

    /// Evaluate at TDB seconds from J2000.
    #[wasm_bindgen(js_name = orientationAtTdbSeconds)]
    pub fn orientation_at_tdb_seconds(
        &self,
        epoch_tdb_seconds: f64,
    ) -> Result<EarthOrientation, JsValue> {
        self.0
            .orientation_at_tdb_seconds(epoch_tdb_seconds)
            .map(EarthOrientation)
            .map_err(frame_error)
    }
}

/// Earth-orientation provider backed by a time-ordered polar-motion series and
/// optional caller-supplied [`TimeTables`].
#[wasm_bindgen]
#[derive(Clone, PartialEq)]
pub struct PolarMotionSeriesEarthOrientationProvider(pub(crate) Arc<CorePolarMotionProvider>);

impl PolarMotionSeriesEarthOrientationProvider {
    pub(crate) fn from_core(provider: CorePolarMotionProvider) -> Self {
        Self(Arc::new(provider))
    }
}

#[wasm_bindgen]
impl PolarMotionSeriesEarthOrientationProvider {
    /// Build a strict provider from at least two strictly increasing
    /// [`PolarMotionSample`] handles. The call copies the handles; the caller frees them.
    #[wasm_bindgen(constructor)]
    pub fn new(samples: Vec<PolarMotionSample>) -> Result<Self, JsValue> {
        CorePolarMotionProvider::new(samples.into_iter().map(|sample| sample.0).collect())
            .map(Arc::new)
            .map(Self)
            .map_err(frame_error)
    }

    /// Attach validated [`TimeTables`] so Earth rotation uses caller-loaded
    /// leap-second and UT1-UTC tables instead of the built-in UT1 table.
    #[wasm_bindgen(js_name = withTimeTables)]
    pub fn with_time_tables(&self, tables: &TimeTables) -> Result<Self, JsValue> {
        self.0
            .as_ref()
            .clone()
            .with_time_tables(
                tables.leap_seconds_slice().to_vec(),
                tables.ut1_entries_slice().to_vec(),
            )
            .map(Arc::new)
            .map(Self)
            .map_err(frame_error)
    }

    /// Attach raw leap-second (`LeapSecondFile` or `LeapSecondEntry[]`) and
    /// `Ut1Entry[]` tables.
    #[wasm_bindgen(js_name = withTimeTableEntries)]
    pub fn with_time_table_entries(
        &self,
        #[wasm_bindgen(unchecked_param_type = "LeapSecondFile | LeapSecondEntry[]")]
        leap_seconds: JsValue,
        #[wasm_bindgen(unchecked_param_type = "Ut1Entry[]")] ut1_entries: JsValue,
    ) -> Result<Self, JsValue> {
        let leap_seconds = parse_leap_second_entries_js(leap_seconds)?;
        let ut1_entries = parse_ut1_entries_js(ut1_entries)?;
        self.0
            .as_ref()
            .clone()
            .with_time_tables(leap_seconds, ut1_entries)
            .map(Arc::new)
            .map(Self)
            .map_err(frame_error)
    }

    /// Select the UT1 validity policy (`"strict"` or `"permissive"`).
    #[wasm_bindgen(js_name = withValidity)]
    pub fn with_validity(
        &self,
        #[wasm_bindgen(unchecked_param_type = "Ut1Validity")] validity: String,
    ) -> Result<Self, JsValue> {
        Ok(Self(Arc::new(
            self.0
                .as_ref()
                .clone()
                .with_validity(ut1_validity(Some(validity))?),
        )))
    }

    /// Interpolate polar motion `[xpRad, ypRad]` at a TDB epoch (seconds since J2000).
    #[wasm_bindgen(js_name = polarMotionAtTdbSeconds)]
    pub fn polar_motion_at_tdb_seconds(&self, epoch_tdb_seconds: f64) -> Result<Vec<f64>, JsValue> {
        let pm = self
            .0
            .polar_motion_at_tdb_seconds(epoch_tdb_seconds)
            .map_err(frame_error)?;
        Ok(vec![pm.xp_rad, pm.yp_rad])
    }

    /// Evaluate Earth orientation at a TDB epoch (seconds since J2000).
    #[wasm_bindgen(js_name = orientationAtTdbSeconds)]
    pub fn orientation_at_tdb_seconds(
        &self,
        epoch_tdb_seconds: f64,
    ) -> Result<EarthOrientation, JsValue> {
        self.0
            .orientation_at_tdb_seconds(epoch_tdb_seconds)
            .map(EarthOrientation)
            .map_err(frame_error)
    }

    /// Compare two polar-motion providers for equality.
    pub fn equals(&self, other: &PolarMotionSeriesEarthOrientationProvider) -> bool {
        self.0 == other.0
    }
}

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
    let ptr = js_sys::Reflect::get(value, &JsValue::from_str("__wbg_ptr"))?;
    let Some(raw_ptr) = ptr.as_f64() else {
        return Err(type_error(
            "propagationContext must be a PropagationContext handle",
        ));
    };
    if raw_ptr == 0.0 {
        return Err(type_error("PropagationContext handle has been freed"));
    }
    let token_fn = js_sys::Reflect::get(value, &JsValue::from_str("__propagationContextToken"))?;
    let func = token_fn
        .dyn_into::<js_sys::Function>()
        .map_err(|_| type_error("propagationContext wasm handle is not a PropagationContext"))?;
    let token_val = func.call0(value)?;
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
