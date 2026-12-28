//! The handles that a call copies.
//!
//! A generated function uses up a handle that it takes by value. For these classes the
//! package hands the call a copy instead, so that the handle of the caller stays usable and
//! the caller frees it.

use wasm_bindgen::prelude::*;

use crate::opm::{OpmCovariance, OpmKeplerian, OpmSpacecraft};
use crate::orbit_state::CartesianState;
use crate::ionex::Ionex;
use crate::ppp_cycle_slip::PppCycleSlipConfig;
use crate::ppp_kinematic::{
    PppKinematicConfig, PppKinematicMotionModel, PppKinematicPositionProcessNoise,
    PppKinematicProcessNoise, PppKinematicState,
};
use crate::ppp_raim::PppRaimConfig;
use crate::ppp_range::{
    PppCorrectionLookup, PppRangeCorrections, PppReceiverAntennaOptions,
    PppSatelliteClockCorrections,
};
use crate::ppp_ssr::PppPhaseContinuity;
use crate::ppp_tec::PppTecConfig;
use crate::rinex_obs::{ObservationFilter, SignalPolicy};
use crate::sbas_pl::{AirborneModel, DegradationParams};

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
    PppCycleSlipConfig,
    PppKinematicConfig,
    Ionex,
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
    DegradationParams
);
