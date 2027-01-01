//! The handles that a call copies.
//!
//! A generated function uses up a handle that it takes by value, alone or in an array. For these classes the
//! package hands the call a copy instead, so that the handle of the caller stays usable and
//! the caller frees it.

use wasm_bindgen::convert::TryFromJsValue;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

use crate::data_distribution::GnssProductIdentity;
use crate::earth_orientation::{Iers2010EopSample, PolarMotionSample};
use crate::error::type_error;
use crate::force_models::ForceModel;
use crate::gnss_attitude::{GnssAttitudeLaw, OrbitAttitudeTrajectory};
use crate::ionex::Ionex;
use crate::oem::{OemCovariance, OemSegment, OemState};
use crate::opm::{OpmCovariance, OpmKeplerian, OpmManeuver, OpmSpacecraft};
use crate::orbit_determination::OrientedPreciseEphemerisStateSample;
use crate::orbit_parameters::InertialPositionSample;
use crate::orbit_scoring::TrajectorySample;
use crate::orbit_state::CartesianState;
use crate::ppp_cycle_slip::PppCycleSlipConfig;
use crate::ppp_kinematic::{
    PppKinematicConfig, PppKinematicMotionModel, PppKinematicPositionProcessNoise,
    PppKinematicProcessNoise, PppKinematicState,
};
use crate::ppp_raim::PppRaimConfig;
use crate::ppp_range::{
    PppCorrectionLookup, PppPcvSample, PppRangeCorrections, PppReceiverAntennaFrequency,
    PppReceiverAntennaOptions, PppSatelliteClockCorrections,
};
use crate::ppp_ssr::PppPhaseContinuity;
use crate::ppp_tec::PppTecConfig;
use crate::rinex_clock::ClockInstant;
use crate::rinex_nav::{BroadcastRecordJs, ModernBroadcastRecord};
use crate::rinex_obs::{ObservationFilter, SignalPolicy};
use crate::sbas_pl::{AirborneModel, DegradationParams};
use crate::sgp4::GroundStation;
use crate::sp3::Sp3;
use crate::variational::VariationalEpoch;

macro_rules! copied_by_calls {
    ($($class:ident),+ $(,)?) => {
        $(
            #[wasm_bindgen]
            impl $class {
                #[wasm_bindgen(js_name = __copyHandle, skip_typescript)]
                pub fn copy_handle(&self) -> Self {
                    self.clone()
                }
            }
        )+
    };
}

copied_by_calls!(
    Ionex,
    PppCycleSlipConfig,
    PppKinematicConfig,
    PppKinematicMotionModel,
    PppKinematicPositionProcessNoise,
    PppKinematicProcessNoise,
    PppKinematicState,
    PppRaimConfig,
    PppCorrectionLookup,
    PppRangeCorrections,
    PppReceiverAntennaOptions,
    PppSatelliteClockCorrections,
    PppPhaseContinuity,
    PppTecConfig,
    OpmCovariance,
    OpmKeplerian,
    OpmSpacecraft,
    CartesianState,
    ObservationFilter,
    SignalPolicy,
    AirborneModel,
    DegradationParams,
    BroadcastRecordJs,
    ClockInstant,
    ForceModel,
    GnssAttitudeLaw,
    GnssProductIdentity,
    GroundStation,
    Iers2010EopSample,
    InertialPositionSample,
    ModernBroadcastRecord,
    OemCovariance,
    OemSegment,
    OemState,
    OpmManeuver,
    OrbitAttitudeTrajectory,
    OrientedPreciseEphemerisStateSample,
    PolarMotionSample,
    PppPcvSample,
    PppReceiverAntennaFrequency,
    Sp3,
    TrajectorySample,
    VariationalEpoch
);

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_name = __catchNextHandle)]
    fn catch_next_handle();
}

/// Only an individual conversion can take an exception from the loader.
/// Array elements share the same class conversion but have no such caller.
pub(crate) fn take<T: TryFromJsValue>(
    value: JsValue,
    refused: impl FnOnce() -> JsValue,
) -> Result<T, JsValue> {
    catch_next_handle();
    match T::try_from_js_value(value) {
        Ok(handle) => Ok(handle),
        Err(_) => {
            wasm_bindgen::__rt::take_last_exception()?;
            Err(refused())
        }
    }
}

/// The value of a handle that stays with the caller: the class gives it as `clone()`, or
/// another class as the property `member`.
pub(crate) fn copy_of<T: TryFromJsValue>(
    value: &JsValue,
    label: &str,
    expected: &str,
    member: &str,
) -> Result<T, JsValue> {
    let refused = || type_error(&format!("{label} must be {expected}"));
    if !value.is_object() {
        return Err(refused());
    }
    let read = |name: &str| js_sys::Reflect::get(value, &JsValue::from_str(name));
    match read("__wbg_ptr")?.as_f64() {
        None => return Err(refused()),
        Some(0.0) => return Err(type_error(&format!("{label} handle has been freed"))),
        Some(_) => {}
    }
    let copy = match read("clone")?.dyn_into::<js_sys::Function>() {
        Ok(clone) => clone.call0(value)?,
        Err(_) => read(member)?,
    };
    take(copy, refused)
}
