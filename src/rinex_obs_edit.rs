//! The station records of an observation file, and the clock jumps and multipath of its
//! series.

use serde::{Deserialize, Serialize};
use sidereon::rinex_qc::{AppliedEdit, ObsHeaderEdit};
use sidereon_core::observation_qc::{
    arc_multipath_rms, detect_clock_jumps as core_detect_clock_jumps, mp_combination,
    ObservationQcOptions,
};
use wasm_bindgen::prelude::*;

use crate::error::{range_error, require_finite, to_plain_js, type_error};
use crate::rinex_obs::RinexObs;
use crate::rinex_qc::{clock_jump_js, ClockJumpJs};

#[wasm_bindgen(typescript_custom_section)]
const TYPES: &str = r#"
/**
 * The station records that `RinexObs.editHeader` changes. A record that is left out, or
 * is `null`, stays as it is; only `markerNumber` is removed by `null`.
 */
export interface ObsHeaderEdit {
  markerName?: string | null;
  /** `null` removes the record. */
  markerNumber?: string | null;
  markerType?: string | null;
  observer?: string | null;
  agency?: string | null;
  receiver?: { number: string; receiverType: string; version: string } | null;
  antenna?: { number: string; antennaType: string } | null;
  antennaHeightM?: number | null;
  /** East and north. */
  antennaEccentricityEnM?: readonly [number, number] | null;
  approxPositionM?: readonly [number, number, number] | null;
}

/** One record that `RinexObs.editHeader` was given. */
export interface ObsHeaderChange {
  /** The label of the record. */
  field: string;
  /** `null` for a record that the header did not have. */
  oldValue: string | null;
  /** `null` for a record that was removed. */
  newValue: string | null;
  /** Names a value that is accepted and unusual. */
  warning: string | null;
}
"#;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReceiverInput {
    number: String,
    receiver_type: String,
    version: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AntennaInput {
    number: String,
    antenna_type: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HeaderEditInput {
    marker_name: Option<String>,
    marker_number: Option<String>,
    marker_type: Option<String>,
    observer: Option<String>,
    agency: Option<String>,
    receiver: Option<ReceiverInput>,
    antenna: Option<AntennaInput>,
    antenna_height_m: Option<f64>,
    antenna_eccentricity_en_m: Option<(f64, f64)>,
    #[serde(default, deserialize_with = "crate::exact::option_vec3")]
    approx_position_m: Option<[f64; 3]>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ChangeJs {
    field: &'static str,
    old_value: Option<String>,
    new_value: Option<String>,
    warning: Option<String>,
}

impl From<AppliedEdit> for ChangeJs {
    fn from(edit: AppliedEdit) -> Self {
        Self {
            field: edit.field,
            old_value: edit.old_value,
            new_value: edit.new_value,
            warning: edit.warning,
        }
    }
}

#[wasm_bindgen]
impl RinexObs {
    /// Change station records in the header of this product.
    ///
    /// Only what is stated changes. The result has an entry for every stated record, and is
    /// empty when the header holds all of it already. Header records inside the file, after
    /// its first epoch, stay as they are.
    ///
    /// Throws a `RangeError`, and changes nothing, for a value that the record has no room
    /// for, and a `TypeError` when nothing is stated.
    #[wasm_bindgen(js_name = editHeader, unchecked_return_type = "ObsHeaderChange[]")]
    pub fn edit_header(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "ObsHeaderEdit")] edit: JsValue,
    ) -> Result<JsValue, JsValue> {
        // The decoder reads null as not stated, and here it removes the record.
        let clear_marker_number = edit.is_object()
            && js_sys::Reflect::get(&edit, &JsValue::from_str("markerNumber"))?.is_null();
        let input: HeaderEditInput = crate::decode::from_value(edit)
            .map_err(|e| type_error(&format!("invalid header edit: {e}")))?;
        let mut edit = ObsHeaderEdit::new();
        if clear_marker_number {
            edit = edit.clear_marker_number();
        }
        if let Some(value) = &input.marker_name {
            edit = edit.marker_name(value);
        }
        if let Some(value) = &input.marker_number {
            edit = edit.marker_number(value);
        }
        if let Some(value) = &input.marker_type {
            edit = edit.marker_type(value);
        }
        if let Some(value) = &input.observer {
            edit = edit.observer(value);
        }
        if let Some(value) = &input.agency {
            edit = edit.agency(value);
        }
        if let Some(value) = &input.receiver {
            edit = edit.receiver(&value.number, &value.receiver_type, &value.version);
        }
        if let Some(value) = &input.antenna {
            edit = edit.antenna(&value.number, &value.antenna_type);
        }
        if let Some(value) = input.antenna_height_m {
            edit = edit.antenna_height_m(value);
        }
        if let Some((east, north)) = input.antenna_eccentricity_en_m {
            edit = edit.antenna_eccentricity_en_m(east, north);
        }
        if let Some(value) = input.approx_position_m {
            edit = edit.approx_position_m(value);
        }
        if edit == ObsHeaderEdit::new() {
            return Err(type_error("state at least one header record"));
        }
        let changes: Vec<ChangeJs> = edit
            .apply(&mut self.inner.header)
            .map_err(|error| range_error(&error.to_string()))?
            .into_iter()
            .map(Into::into)
            .collect();
        to_plain_js(&changes, "ObsHeaderChange[]")
    }
}

/// The jumps of the receiver clock by whole milliseconds in an observation file.
///
/// The drift is taken off the steps of the clock offset from epoch to epoch. A step is a
/// jump when it is at least `thresholdS`, 0.0005 when left out, and differs from whole
/// milliseconds by at most half of `thresholdS` and by at most a quarter of a millisecond.
/// `epochIndex` counts the epochs of the file.
#[wasm_bindgen(
    js_name = detectClockJumps,
    unchecked_return_type = "Array<{ epochIndex: number; deltaS: number }>"
)]
pub fn detect_clock_jumps(
    obs: &RinexObs,
    #[wasm_bindgen(js_name = thresholdS)] threshold_s: Option<f64>,
) -> Result<JsValue, JsValue> {
    let threshold_s = threshold_s.unwrap_or(ObservationQcOptions::default().clock_jump_threshold_s);
    if !threshold_s.is_finite() || threshold_s <= 0.0 {
        return Err(range_error("thresholdS must be finite and positive"));
    }
    let jumps: Vec<ClockJumpJs> = core_detect_clock_jumps(&obs.inner, threshold_s)
        .iter()
        .map(clock_jump_js)
        .collect();
    to_plain_js(&jumps, "clock jumps")
}

/// The multipath combination of a pseudorange and two carrier phases, metres.
///
/// The pseudorange `pIM` and the phase `lIM` are on the carrier `fIHz` and the phase `lJM`
/// is on `fJHz`; the phases are in metres. The result holds the multipath of the pseudorange
/// and a constant of the ambiguities.
#[wasm_bindgen(js_name = multipathCombinationM)]
pub fn multipath_combination_m(
    #[wasm_bindgen(js_name = pIM)] p_i_m: f64,
    #[wasm_bindgen(js_name = lIM)] l_i_m: f64,
    #[wasm_bindgen(js_name = lJM)] l_j_m: f64,
    #[wasm_bindgen(js_name = fIHz)] f_i_hz: f64,
    #[wasm_bindgen(js_name = fJHz)] f_j_hz: f64,
) -> Result<f64, JsValue> {
    require_finite(p_i_m, "pIM")?;
    require_finite(l_i_m, "lIM")?;
    require_finite(l_j_m, "lJM")?;
    for (name, value) in [("fIHz", f_i_hz), ("fJHz", f_j_hz)] {
        if !value.is_finite() || value <= 0.0 {
            return Err(range_error(&format!("{name} must be finite and positive")));
        }
    }
    if f_i_hz == f_j_hz {
        return Err(range_error("fIHz and fJHz must differ"));
    }
    Ok(mp_combination(p_i_m, l_i_m, l_j_m, f_i_hz, f_j_hz))
}

/// The root mean square of a series of multipath combinations about its mean, metres.
///
/// The series is one arc: the phases of its epochs have no cycle slip between them.
#[wasm_bindgen(js_name = multipathArcRmsM)]
pub fn multipath_arc_rms_m(
    #[wasm_bindgen(js_name = seriesM, unchecked_param_type = "readonly number[] | Float64Array")]
    series_m: JsValue,
) -> Result<f64, JsValue> {
    let series: Vec<f64> = crate::decode::from_value(series_m)
        .map_err(|e| type_error(&format!("seriesM must be numbers: {e}")))?;
    if series.is_empty() {
        return Err(type_error("seriesM must not be empty"));
    }
    if !series.iter().all(|value| value.is_finite()) {
        return Err(range_error("seriesM must be finite"));
    }
    Ok(arc_multipath_rms(&series))
}
