//! The handles that a call copies.
//!
//! A generated function uses up a handle that it takes by value, alone or in an array. For these classes the
//! package hands the call a copy instead, so that the handle of the caller stays usable and
//! the caller frees it.

use wasm_bindgen::convert::TryFromJsValue;
use wasm_bindgen::prelude::*;

#[cfg(feature = "positioning")]
use crate::data_distribution::GnssProductIdentity;
use crate::earth_orientation::{Iers2010EopSample, PolarMotionSample};
#[cfg(feature = "orbits")]
use crate::error::type_error;
#[cfg(feature = "orbits")]
use crate::force_models::ForceModel;
#[cfg(feature = "orbits")]
use crate::gnss_attitude::{GnssAttitudeLaw, OrbitAttitudeTrajectory};
#[cfg(feature = "positioning")]
use crate::ionex::Ionex;
#[cfg(feature = "orbits")]
use crate::oem::{OemCovariance, OemSegment, OemState};
#[cfg(feature = "orbits")]
use crate::opm::{OpmCovariance, OpmKeplerian, OpmManeuver, OpmSpacecraft};
#[cfg(feature = "orbits")]
use crate::orbit_determination::OrientedPreciseEphemerisStateSample;
#[cfg(feature = "orbits")]
use crate::orbit_parameters::InertialPositionSample;
#[cfg(feature = "orbits")]
use crate::orbit_scoring::TrajectorySample;
use crate::orbit_state::CartesianState;
#[cfg(feature = "positioning")]
use crate::ppp_cycle_slip::PppCycleSlipConfig;
#[cfg(feature = "positioning")]
use crate::ppp_kinematic::{
    PppKinematicConfig, PppKinematicMotionModel, PppKinematicPositionProcessNoise,
    PppKinematicProcessNoise, PppKinematicState,
};
#[cfg(feature = "positioning")]
use crate::ppp_raim::PppRaimConfig;
#[cfg(feature = "positioning")]
use crate::ppp_range::{
    PppCorrectionLookup, PppPcvSample, PppRangeCorrections, PppReceiverAntennaFrequency,
    PppReceiverAntennaOptions, PppSatelliteClockCorrections,
};
#[cfg(feature = "positioning")]
use crate::ppp_ssr::PppPhaseContinuity;
#[cfg(feature = "positioning")]
use crate::ppp_tec::PppTecConfig;
use crate::rinex_clock::ClockInstant;
use crate::rinex_nav::{BroadcastRecordJs, ModernBroadcastRecord};
#[cfg(feature = "positioning")]
use crate::rinex_obs::{ObservationFilter, SignalPolicy};
#[cfg(feature = "positioning")]
use crate::sbas_pl::{AirborneModel, DegradationParams};
#[cfg(feature = "orbits")]
use crate::sgp4::GroundStation;
use crate::sp3::Sp3;
#[cfg(feature = "orbits")]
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
    BroadcastRecordJs,
    CartesianState,
    ClockInstant,
    Iers2010EopSample,
    ModernBroadcastRecord,
    PolarMotionSample,
    Sp3,
);

#[cfg(feature = "orbits")]
copied_by_calls!(
    ForceModel,
    GnssAttitudeLaw,
    GroundStation,
    InertialPositionSample,
    OemCovariance,
    OemSegment,
    OemState,
    OpmCovariance,
    OpmKeplerian,
    OpmManeuver,
    OpmSpacecraft,
    OrbitAttitudeTrajectory,
    OrientedPreciseEphemerisStateSample,
    TrajectorySample,
    VariationalEpoch,
);

#[cfg(feature = "positioning")]
copied_by_calls!(
    AirborneModel,
    DegradationParams,
    GnssProductIdentity,
    Ionex,
    ObservationFilter,
    PppCorrectionLookup,
    PppCycleSlipConfig,
    PppKinematicConfig,
    PppKinematicMotionModel,
    PppKinematicPositionProcessNoise,
    PppKinematicProcessNoise,
    PppKinematicState,
    PppPcvSample,
    PppPhaseContinuity,
    PppRaimConfig,
    PppRangeCorrections,
    PppReceiverAntennaFrequency,
    PppReceiverAntennaOptions,
    PppSatelliteClockCorrections,
    PppTecConfig,
    SignalPolicy,
);

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_name = __catchNextHandle)]
    fn catch_next_handle();

    // Only a handle of this loader can supply a pointer or a registry token.
    #[wasm_bindgen(catch, js_name = __handlePointer)]
    pub(crate) fn pointer(value: &JsValue) -> Result<JsValue, JsValue>;

    #[wasm_bindgen(catch, js_name = __handleToken)]
    pub(crate) fn token(value: &JsValue, class: &str) -> Result<JsValue, JsValue>;

    #[wasm_bindgen(catch, js_name = __cloneValue)]
    pub(crate) fn clone_value(value: &JsValue) -> Result<JsValue, JsValue>;

    #[wasm_bindgen(catch, js_name = __checkHandleEntry)]
    pub(crate) fn check_entry(value: &JsValue) -> Result<(), JsValue>;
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

#[cfg(feature = "orbits")]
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
    match pointer(value)?.as_f64() {
        None => return Err(refused()),
        Some(0.0) => return Err(type_error(&format!("{label} handle has been freed"))),
        Some(_) => {}
    }
    let mut copy = clone_value(value)?;
    if copy.is_undefined() {
        copy = js_sys::Reflect::get(value, &JsValue::from_str(member))?;
    }
    take(copy, refused)
}
