//! The steps of a baseline solve, each as a call of its own: cycle slips, code
//! smoothing, elevation mask, reference satellites, double differences and one update of
//! the sequential filter.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

use sidereon_core::astro::time::ExactEpoch as CoreExactEpoch;
use sidereon_core::rtk::{
    apply_elevation_mask, baseline_reference_satellites, double_differences,
    double_differences_with_elevations, hatch_smooth_baseline_code_epochs,
    prepare_cycle_slip_baseline_epochs, prepare_dual_cycle_slip_baseline_epochs,
    BaselineReferenceEpoch, BaselineReferenceSelection, CodeSmoothingError, CycleSlipEpoch,
    CycleSlipObservation, CycleSlipPrepError, DoubleDifferenceError, DualCycleSlipEpoch,
    DualCycleSlipObservation, ElevationMaskEpoch, Observation, ReferenceReport, ReferenceSelection,
};
use sidereon_core::rtk_filter::{
    update_epoch, FilterState, RtkArcObservation, RtkDualFrequencyObservation,
};

use crate::error::{engine_error, error_with_detail, range_error, refuse_empty, type_error};
use crate::geometry_quality::GeometryQualityJs;
use crate::rtk::{EpochInput, MeasModelInput};
use crate::rtk_arc::{
    cycle_slip_receiver_label, serialize_to_js, update_error_detail, ArcObservationInput,
    ArcObservationObject, CycleSlipPolicyInput, CycleSlipSplitArcObject, DualCycleSlipConfigInput,
    DualFrequencyObservationObject, DualFrequencySatelliteObservationInput, FilterStateObject,
    ReferenceSelectionInput, ResidualObject, SearchSummary, UpdateOptsInput,
};

#[wasm_bindgen(typescript_custom_section)]
const TYPES: &str = r#"
/** The observations of base and rover at one epoch. An `RtkArcEpoch` is one. */
export interface RtkObservationEpoch {
  base: RtkArcObservation[];
  rover: RtkArcObservation[];
}

/** The observations of base and rover on two frequencies at one epoch. An `RtkDualFrequencyArcEpoch` is one. */
export interface RtkDualFrequencyObservationEpoch {
  observations: RtkDualFrequencySatelliteObservation[];
  /** The place of the epoch in the arc, compared as text. State it for all epochs or for none: then their order holds. */
  epochSortKey?: string | null;
  /** Time from which gaps in the data are found. Without it and `gapEpoch` none is. */
  gapTimeS?: number | null;
  /** The time for gaps where seconds in a number are too coarse. */
  gapEpoch?: ExactEpoch | null;
}

/** The epochs of an arc after the handling of its cycle slips. */
export interface RtkCycleSlipPreparation<Epoch> {
  /** The epochs with their new ambiguity ids. Their other properties are those of the argument. */
  epochs: Epoch[];
  /** Satellites that the policy `"dropSatellite"` left out. */
  droppedSats: string[];
  /** Parts of arcs that the policy `"splitArc"` cut. */
  splitArcs: RtkCycleSlipSplitArc[];
}

export interface RtkElevationMask {
  /** The satellites at or above the mask, for each epoch. */
  keptSats: string[][];
  /** The satellites below the mask at one epoch or more. */
  maskedSats: string[];
}

/** Rover minus base, satellite minus reference satellite. */
export interface RtkDoubleDifference {
  satelliteId: string;
  referenceSatelliteId: string;
  /** Has the ids of split arcs in it. */
  ambiguityId: string;
  codeM: number;
  phaseM: number;
}

export interface RtkDoubleDifferences {
  /** The reference satellite of each system, by the letter of the system. */
  references: Record<string, string>;
  /** One row for each satellite that is no reference. */
  rows: RtkDoubleDifference[];
  /** Satellites that only one receiver observes. */
  droppedSats: string[];
}

/** The start of the sequential filter. */
export interface RtkFilterStartOptions {
  /** Rover minus base. Defaults to zero. */
  baselineM?: Vec3 | null;
  baselinePriorSigmaM: number;
  ambiguityPriorSigmaM: number;
}

export interface RtkEpochUpdateConfig {
  baseM: Vec3;
  model: RtkMeasModel;
  wavelengthsM: Record<string, number>;
  offsetsM: Record<string, number>;
  updateOpts?: RtkUpdateOptions | null;
}

/** What one epoch made of the state of the sequential filter. */
export interface RtkEpochUpdate {
  /** The state for the next epoch. Its baseline is the float one. */
  state: RtkArcFilterState;
  /** The baseline with the integers of this epoch held, where there are any. */
  reportedBaselineM: Vec3;
  /** The single-difference ambiguities at the reported baseline. */
  reportedSdAmbiguitiesM: Record<string, number>;
  integerFixed: boolean;
  /** 0 where every ambiguity was held already. */
  integerRatio: number;
  newlyFixed: string[];
  fixedIds: string[];
  /** Absent where no search ran. */
  search: RtkIntegerSearch | undefined;
  /** Empty unless `reportResiduals` is stated. */
  residuals: RtkArcResidual[];
  geometryQuality: RtkGeometryQuality;
}

/** The `detail` of an error of the steps before a baseline solve. */
export type RtkStepErrorDetail =
  | { kind: "invalidInput"; field: string; reason: string }
  | { kind: "cycleSlipDetected"; receiver: "base" | "rover"; satelliteId: string; epochIndex: number; reasons: PppCycleSlipReason[] }
  | { kind: "duplicateObservation" | "missingSatellitePosition" | "referenceSatelliteMissing" | "referenceSatelliteSingleSystem"; satelliteId: string }
  | { kind: "tooFewCommonSatellites"; count: number; minimum: number }
  | { kind: "noCommonReferenceSatellite" | "referenceSatelliteMissingSystem"; system: string }
  | { kind: "invalidReferenceOption" };
"#;

// --- errors -----------------------------------------------------------------

fn step_error(message: &str, detail: serde_json::Value) -> JsValue {
    error_with_detail("Error", message, &detail)
}

fn cycle_slip_error(error: &CycleSlipPrepError) -> JsValue {
    match error {
        CycleSlipPrepError::InvalidInput { field, reason } => step_error(
            &format!("invalid {field}: {reason}"),
            serde_json::json!({"kind": "invalidInput", "field": field, "reason": reason}),
        ),
        CycleSlipPrepError::CycleSlipDetected {
            receiver,
            satellite_id,
            epoch_index,
            reasons,
        } => step_error(
            &format!("cycle slip of {satellite_id} at epoch {epoch_index}"),
            serde_json::json!({
                "kind": "cycleSlipDetected",
                "receiver": cycle_slip_receiver_label(*receiver),
                "satelliteId": satellite_id,
                "epochIndex": epoch_index,
                "reasons": reasons.iter().map(|reason| crate::ppp_cycle_slip::reason(*reason)).collect::<Vec<_>>(),
            }),
        ),
    }
}

fn double_difference_error(error: &DoubleDifferenceError) -> JsValue {
    use serde_json::json;
    use DoubleDifferenceError as E;
    let satellite = |kind: &str, id: &str| json!({"kind": kind, "satelliteId": id});
    let system = |kind: &str, letter: &str| json!({"kind": kind, "system": letter});
    let (message, detail) = match error {
        E::InvalidInput { field, reason } => (
            format!("invalid {field}: {reason}"),
            json!({"kind": "invalidInput", "field": field, "reason": reason}),
        ),
        E::DuplicateObservation(id) => (
            format!("two observations of {id}"),
            satellite("duplicateObservation", id),
        ),
        E::TooFewCommonSatellites { count, minimum } => (
            format!(
                "base and rover have {count} satellites in common; at least {minimum} are needed"
            ),
            json!({"kind": "tooFewCommonSatellites", "count": count, "minimum": minimum}),
        ),
        E::NoCommonReferenceSatellite(letter) => (
            format!("no satellite of system {letter} is in every epoch"),
            system("noCommonReferenceSatellite", letter),
        ),
        E::MissingSatellitePosition(id) => (
            format!("no position or elevation of {id}"),
            satellite("missingSatellitePosition", id),
        ),
        E::ReferenceSatelliteMissing(id) => (
            format!("reference satellite {id} is not observed throughout"),
            satellite("referenceSatelliteMissing", id),
        ),
        E::ReferenceSatelliteSingleSystem(id) => (
            format!(
                "reference satellite {id} is stated for more than one system; state one for each"
            ),
            satellite("referenceSatelliteSingleSystem", id),
        ),
        E::ReferenceSatelliteMissingSystem(letter) => (
            format!("no reference satellite is stated for system {letter}"),
            system("referenceSatelliteMissingSystem", letter),
        ),
        E::InvalidReferenceOption => (
            "invalid reference selection".to_string(),
            json!({"kind": "invalidReferenceOption"}),
        ),
    };
    step_error(&message, detail)
}

// --- epochs -----------------------------------------------------------------

/// The part of an epoch that the steps read. The rest of the object is the caller's.
#[derive(Deserialize)]
#[serde(rename(deserialize = "record"))]
struct ObservationEpochInput {
    base: Vec<ArcObservationInput>,
    rover: Vec<ArcObservationInput>,
}

fn no_duplicates<'a>(
    rows: impl Iterator<Item = &'a str>,
    receiver: &str,
    index: Option<usize>,
) -> Result<(), JsValue> {
    let mut found = BTreeSet::new();
    let place = index.map_or_else(String::new, |index| format!(" of epoch {index}"));
    for satellite in rows {
        if !found.insert(satellite) {
            return Err(type_error(&format!(
                "{receiver}{place} has two observations of {satellite}"
            )));
        }
    }
    Ok(())
}

impl ObservationEpochInput {
    fn check(&self, index: Option<usize>) -> Result<(), JsValue> {
        for (rows, receiver) in [(&self.base, "base"), (&self.rover, "rover")] {
            no_duplicates(
                rows.iter().map(|row| row.satellite_id.as_str()),
                receiver,
                index,
            )?;
        }
        Ok(())
    }

    fn to_core(&self) -> CycleSlipEpoch {
        let rows = |rows: &[ArcObservationInput]| {
            rows.iter()
                .map(ArcObservationInput::to_core)
                .map(|row| CycleSlipObservation {
                    satellite_id: row.satellite_id,
                    ambiguity_id: row.ambiguity_id,
                    code_m: row.code_m,
                    phase_m: row.phase_m,
                    lli: row.lli,
                })
                .collect()
        };
        CycleSlipEpoch {
            base_observations: rows(&self.base),
            rover_observations: rows(&self.rover),
        }
    }
}

fn observation_epochs(epochs: JsValue) -> Result<Vec<CycleSlipEpoch>, JsValue> {
    let input: Vec<ObservationEpochInput> = crate::decode::from_value(epochs)
        .map_err(|e| type_error(&format!("invalid RTK epochs: {e}")))?;
    refuse_empty("epochs", input.is_empty(), "no epochs")?;
    input
        .iter()
        .enumerate()
        .map(|(index, epoch)| {
            epoch.check(Some(index))?;
            Ok(epoch.to_core())
        })
        .collect()
}

/// The epochs of the caller as new objects with `members` in place of their own.
fn replaced_epochs(
    epochs: &JsValue,
    members: Vec<Vec<(&str, JsValue)>>,
) -> Result<js_sys::Array, JsValue> {
    let rows = js_sys::Array::from(epochs);
    if rows.length() as usize != members.len() {
        return Err(engine_error("the step gave another number of epochs"));
    }
    rows.iter()
        .zip(members)
        .map(|(row, members)| {
            let copy = js_sys::Object::assign(&js_sys::Object::new(), row.unchecked_ref());
            for (name, value) in members {
                js_sys::Reflect::set(&copy, &JsValue::from_str(name), &value)?;
            }
            Ok(JsValue::from(copy))
        })
        .collect()
}

fn observation_members(epoch: CycleSlipEpoch) -> Result<Vec<(&'static str, JsValue)>, JsValue> {
    let rows = |rows: Vec<CycleSlipObservation>| {
        serialize_to_js(
            &rows
                .into_iter()
                .map(|row| {
                    ArcObservationObject::from(&RtkArcObservation {
                        satellite_id: row.satellite_id,
                        ambiguity_id: row.ambiguity_id,
                        code_m: row.code_m,
                        phase_m: row.phase_m,
                        lli: row.lli,
                    })
                })
                .collect::<Vec<_>>(),
        )
    };
    Ok(vec![
        ("base", rows(epoch.base_observations)?),
        ("rover", rows(epoch.rover_observations)?),
    ])
}

fn preparation(
    epochs: js_sys::Array,
    dropped_sats: Vec<String>,
    split_arcs: &[sidereon_core::rtk::CycleSlipSplitArc],
) -> Result<JsValue, JsValue> {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Rest {
        dropped_sats: Vec<String>,
        split_arcs: Vec<CycleSlipSplitArcObject>,
    }
    let out = js_sys::Object::new();
    js_sys::Reflect::set(&out, &JsValue::from_str("epochs"), &epochs)?;
    let rest = serialize_to_js(&Rest {
        dropped_sats,
        split_arcs: split_arcs.iter().map(Into::into).collect(),
    })?;
    Ok(js_sys::Object::assign(&out, rest.unchecked_ref()).into())
}

// --- cycle slips and smoothing ------------------------------------------------

/// Handle the cycle slips of base and rover on one frequency.
///
/// A slip is an observation whose `lli` has bit 0 set. `policy` is `"splitArc"`, the
/// default, which starts a new ambiguity there, `"dropSatellite"`, which leaves the
/// satellite out of every epoch, or `"error"`, which throws with an
/// [`RtkStepErrorDetail`]. A satellite that comes back after an epoch without it starts a
/// new ambiguity under every policy.
#[wasm_bindgen(js_name = prepareRtkCycleSlips, unchecked_return_type = "RtkCycleSlipPreparation<RtkObservationEpoch>")]
pub fn prepare_rtk_cycle_slips(
    #[wasm_bindgen(unchecked_param_type = "readonly RtkObservationEpoch[]")] epochs: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "Exclude<RtkCycleSlipPolicy, \"none\"> | null")]
    policy: JsValue,
) -> Result<JsValue, JsValue> {
    let policy: Option<CycleSlipPolicyInput> = crate::decode::from_value(policy)
        .map_err(|e| type_error(&format!("invalid cycle slip policy: {e}")))?;
    let policy = CycleSlipPolicyInput::of(policy.as_ref())
        .ok_or_else(|| type_error("the policy \"none\" leaves nothing to do"))?;
    let input = observation_epochs(epochs.clone())?;
    let prepared =
        prepare_cycle_slip_baseline_epochs(&input, policy).map_err(|e| cycle_slip_error(&e))?;
    let members = prepared
        .epochs
        .into_iter()
        .map(observation_members)
        .collect::<Result<_, _>>()?;
    preparation(
        replaced_epochs(&epochs, members)?,
        prepared.dropped_sats,
        &prepared.split_arcs,
    )
}

#[derive(Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
struct DualEpochInput {
    observations: Vec<DualFrequencySatelliteObservationInput>,
    epoch_sort_key: Option<String>,
    gap_time_s: Option<f64>,
}

impl DualEpochInput {
    fn to_core(&self, index: usize, gap_epoch: Option<CoreExactEpoch>) -> DualCycleSlipEpoch {
        let row = |satellite_id: &str, row: RtkDualFrequencyObservation| DualCycleSlipObservation {
            satellite_id: satellite_id.to_string(),
            ambiguity_id: row.ambiguity_id,
            p1_m: row.p1_m,
            p2_m: row.p2_m,
            phi1_cycles: row.phi1_cycles,
            phi2_cycles: row.phi2_cycles,
            f1_hz: row.f1_hz,
            f2_hz: row.f2_hz,
            lli1: row.lli1,
            lli2: row.lli2,
        };
        let pairs: Vec<_> = self
            .observations
            .iter()
            .map(DualFrequencySatelliteObservationInput::to_core)
            .collect();
        DualCycleSlipEpoch {
            epoch_sort_key: self
                .epoch_sort_key
                .clone()
                .unwrap_or_else(|| format!("{index:020}")),
            gap_time_s: self.gap_time_s,
            gap_epoch,
            base_observations: pairs
                .iter()
                .map(|pair| row(&pair.satellite_id, pair.base.clone()))
                .collect(),
            rover_observations: pairs
                .into_iter()
                .map(|pair| row(&pair.satellite_id, pair.rover))
                .collect(),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DualPairObject {
    satellite_id: String,
    base: DualFrequencyObservationObject,
    rover: DualFrequencyObservationObject,
}

fn dual_members(epoch: DualCycleSlipEpoch) -> Result<Vec<(&'static str, JsValue)>, JsValue> {
    let object = |row: DualCycleSlipObservation| {
        DualFrequencyObservationObject::from(&RtkDualFrequencyObservation {
            ambiguity_id: row.ambiguity_id,
            p1_m: row.p1_m,
            p2_m: row.p2_m,
            phi1_cycles: row.phi1_cycles,
            phi2_cycles: row.phi2_cycles,
            f1_hz: row.f1_hz,
            f2_hz: row.f2_hz,
            lli1: row.lli1,
            lli2: row.lli2,
        })
    };
    let mut rover: BTreeMap<_, _> = epoch
        .rover_observations
        .into_iter()
        .map(|row| (row.satellite_id.clone(), row))
        .collect();
    let pairs: Vec<_> = epoch
        .base_observations
        .into_iter()
        .filter_map(|base| {
            let rover = rover.remove(&base.satellite_id)?;
            Some(DualPairObject {
                satellite_id: base.satellite_id.clone(),
                base: object(base),
                rover: object(rover),
            })
        })
        .collect();
    Ok(vec![("observations", serialize_to_js(&pairs)?)])
}

/// Handle the cycle slips of base and rover on two frequencies.
///
/// Slips are found from the loss-of-lock indicators, from gaps in the data and from steps
/// of the geometry-free and the Melbourne-Wübbena combination. `config` states the policy,
/// as in [`prepareRtkCycleSlips`], and the thresholds.
#[wasm_bindgen(js_name = prepareDualFrequencyRtkCycleSlips, unchecked_return_type = "RtkCycleSlipPreparation<RtkDualFrequencyObservationEpoch>")]
pub fn prepare_dual_frequency_rtk_cycle_slips(
    #[wasm_bindgen(unchecked_param_type = "readonly RtkDualFrequencyObservationEpoch[]")]
    epochs: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "RtkDualCycleSlipConfig | null")]
    config: JsValue,
) -> Result<JsValue, JsValue> {
    let config: Option<DualCycleSlipConfigInput> = crate::decode::from_value(config)
        .map_err(|e| type_error(&format!("invalid cycle slip config: {e}")))?;
    let config = config
        .unwrap_or_default()
        .to_core()?
        .ok_or_else(|| type_error("the policy \"none\" leaves nothing to do"))?;
    let input: Vec<DualEpochInput> = crate::decode::from_value(epochs.clone())
        .map_err(|e| type_error(&format!("invalid dual-frequency RTK epochs: {e}")))?;
    refuse_empty("epochs", input.is_empty(), "no epochs")?;
    let keyed = input
        .iter()
        .filter(|epoch| epoch.epoch_sort_key.is_some())
        .count();
    if keyed != 0 && keyed != input.len() {
        return Err(type_error(
            "epochSortKey is stated for some epochs only; state it for all or for none",
        ));
    }
    let rows = js_sys::Array::from(&epochs);
    let core = input
        .iter()
        .enumerate()
        .map(|(index, epoch)| {
            no_duplicates(
                epoch.observations.iter().map(|row| row.satellite_id()),
                "observations",
                Some(index),
            )?;
            let gap = js_sys::Reflect::get(&rows.get(index as u32), &JsValue::from_str("gapEpoch"))
                .map_err(|_| type_error("could not read gapEpoch"))?;
            let gap = crate::frames::ExactEpochValue::from_js(&gap, "gapEpoch")?;
            Ok(epoch.to_core(index, gap))
        })
        .collect::<Result<Vec<_>, JsValue>>()?;
    let prepared = prepare_dual_cycle_slip_baseline_epochs(&core, config.policy, config.options)
        .map_err(|e| cycle_slip_error(&e))?;
    let members = prepared
        .epochs
        .into_iter()
        .map(dual_members)
        .collect::<Result<_, _>>()?;
    preparation(
        replaced_epochs(&epochs, members)?,
        prepared.dropped_sats,
        &prepared.split_arcs,
    )
}

/// Smooth the code of base and rover with their carrier phase, by a Hatch filter of at
/// most `hatchWindowCap` epochs.
///
/// The filter of an ambiguity id starts again at an observation whose `lli` has bit 0 set.
/// Handle the slips first with [`prepareRtkCycleSlips`]. The other properties of the epochs
/// are those of the argument.
#[wasm_bindgen(js_name = smoothRtkCode, unchecked_return_type = "RtkObservationEpoch[]")]
pub fn smooth_rtk_code(
    #[wasm_bindgen(unchecked_param_type = "readonly RtkObservationEpoch[]")] epochs: JsValue,
    hatch_window_cap: f64,
) -> Result<JsValue, JsValue> {
    let cap = crate::error::index_arg(hatch_window_cap, "hatchWindowCap")?;
    let input = observation_epochs(epochs.clone())?;
    let smoothed = hatch_smooth_baseline_code_epochs(&input, cap).map_err(|error| match error {
        CodeSmoothingError::InvalidWindowCap => range_error("hatchWindowCap must be at least 1"),
    })?;
    let members = smoothed
        .into_iter()
        .map(observation_members)
        .collect::<Result<_, _>>()?;
    Ok(replaced_epochs(&epochs, members)?.into())
}

// --- satellites -------------------------------------------------------------

type Positions = BTreeMap<String, [f64; 3]>;

#[derive(Deserialize)]
struct PositionsInput(#[serde(deserialize_with = "crate::exact::map_vec3")] Positions);

fn positions(value: JsValue) -> Result<Vec<Positions>, JsValue> {
    let epochs: Vec<PositionsInput> = crate::decode::from_value(value)
        .map_err(|e| type_error(&format!("invalid satellitePositionsM: {e}")))?;
    refuse_empty("satellitePositionsM", epochs.is_empty(), "no epochs")?;
    Ok(epochs.into_iter().map(|epoch| epoch.0).collect())
}

/// The satellites at or above `elevationMaskDeg` at the base.
///
/// `satellitePositionsM` has one map of satellites to Earth-fixed positions for each epoch,
/// such as the `satellitePositionsM` of the epochs of an arc.
#[wasm_bindgen(js_name = applyRtkElevationMask, unchecked_return_type = "RtkElevationMask")]
pub fn apply_rtk_elevation_mask(
    #[wasm_bindgen(unchecked_param_type = "NumberArray")] base_m: &[f64],
    #[wasm_bindgen(unchecked_param_type = "readonly Record<string, Vec3>[]")]
    satellite_positions_m: JsValue,
    elevation_mask_deg: f64,
) -> Result<JsValue, JsValue> {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Mask {
        kept_sats: Vec<Vec<String>>,
        masked_sats: Vec<String>,
    }
    let base = crate::marshal::vec3_finite("baseM", base_m)?;
    let epochs: Vec<_> = positions(satellite_positions_m)?
        .into_iter()
        .map(|satellite_positions_m| ElevationMaskEpoch {
            satellite_positions_m,
        })
        .collect();
    let found = apply_elevation_mask(base, &epochs, elevation_mask_deg)
        .map_err(|e| double_difference_error(&e))?;
    serialize_to_js(&Mask {
        kept_sats: found
            .epochs
            .into_iter()
            .map(|epoch| epoch.kept_satellite_ids)
            .collect(),
        masked_sats: found.masked_satellite_ids,
    })
}

fn reference_selection(value: JsValue) -> Result<BaselineReferenceSelection, JsValue> {
    let input: Option<ReferenceSelectionInput> = crate::decode::from_value(value)
        .map_err(|e| type_error(&format!("invalid reference selection: {e}")))?;
    input.unwrap_or_default().to_core()
}

/// Refuse a reference for a system that no satellite is of.
fn check_systems_used(
    stated: &BaselineReferenceSelection,
    used: &BTreeMap<String, String>,
) -> Result<(), JsValue> {
    if let BaselineReferenceSelection::PerSystem(stated) = stated {
        if let Some(system) = stated.keys().find(|system| !used.contains_key(*system)) {
            return Err(type_error(&format!(
                "reference.references states {system:?}, a system without satellites here"
            )));
        }
    }
    Ok(())
}

/// The reference satellite of each system, by the letter of the system.
///
/// `satellitePositionsM` has one map for each epoch, of the satellites that both receivers
/// observe to their Earth-fixed positions. Without a stated reference, the satellite with
/// the highest mean elevation at the base is taken among those of all epochs of the system.
/// A stated one that is not in every epoch throws.
#[wasm_bindgen(js_name = rtkReferenceSatellites, unchecked_return_type = "Record<string, string>")]
pub fn rtk_reference_satellites(
    #[wasm_bindgen(unchecked_param_type = "NumberArray")] base_m: &[f64],
    #[wasm_bindgen(unchecked_param_type = "readonly Record<string, Vec3>[]")]
    satellite_positions_m: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "RtkReferenceSelection | null")]
    reference: JsValue,
) -> Result<JsValue, JsValue> {
    let base = crate::marshal::vec3_finite("baseM", base_m)?;
    let selection = reference_selection(reference)?;
    let epochs: Vec<_> = positions(satellite_positions_m)?
        .into_iter()
        .map(|satellite_positions_m| BaselineReferenceEpoch {
            available_satellite_ids: satellite_positions_m.keys().cloned().collect(),
            satellite_positions_m,
        })
        .collect();
    let found = baseline_reference_satellites(base, &epochs, selection.clone())
        .map_err(|e| double_difference_error(&e))?;
    check_systems_used(&selection, &found)?;
    serialize_to_js(&found)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DoubleDifferenceObject {
    satellite_id: String,
    reference_satellite_id: String,
    ambiguity_id: String,
    code_m: f64,
    phase_m: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DoubleDifferencesObject {
    references: BTreeMap<String, String>,
    rows: Vec<DoubleDifferenceObject>,
    dropped_sats: Vec<String>,
}

/// The double differences of code and carrier phase of one epoch.
///
/// With `elevationsDeg`, one elevation for each satellite that both receivers observe, the
/// highest satellite of a system is its reference. Without them it is the first by name,
/// which can be a low one. Elevations beside a stated reference throw. The `lli` of an
/// observation is not read.
#[wasm_bindgen(js_name = rtkDoubleDifferences, unchecked_return_type = "RtkDoubleDifferences")]
pub fn rtk_double_differences(
    #[wasm_bindgen(unchecked_param_type = "RtkObservationEpoch")] epoch: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "RtkReferenceSelection | null")]
    reference: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "Record<string, number> | null")]
    elevations_deg: JsValue,
) -> Result<JsValue, JsValue> {
    let epoch: ObservationEpochInput = crate::decode::from_value(epoch)
        .map_err(|e| type_error(&format!("invalid RTK epoch: {e}")))?;
    epoch.check(None)?;
    let selection = reference_selection(reference)?;
    let elevations: Option<BTreeMap<String, f64>> = crate::decode::from_value(elevations_deg)
        .map_err(|e| type_error(&format!("invalid elevationsDeg: {e}")))?;
    if elevations.is_some() && selection != BaselineReferenceSelection::Auto {
        return Err(type_error(
            "elevationsDeg has no effect beside a stated reference satellite: leave it out",
        ));
    }
    let rows = |rows: &[ArcObservationInput]| -> Vec<Observation> {
        rows.iter()
            .map(ArcObservationInput::to_core)
            .map(|row| Observation {
                satellite_id: row.satellite_id,
                ambiguity_id: row.ambiguity_id,
                code_m: row.code_m,
                phase_m: row.phase_m,
            })
            .collect()
    };
    let (base, rover) = (rows(&epoch.base), rows(&epoch.rover));
    let reference = match selection.clone() {
        BaselineReferenceSelection::Auto => ReferenceSelection::Auto,
        BaselineReferenceSelection::Satellite(satellite) => {
            ReferenceSelection::Satellite(satellite)
        }
        BaselineReferenceSelection::PerSystem(stated) => ReferenceSelection::PerSystem(stated),
    };
    let found = match &elevations {
        Some(elevations) => {
            double_differences_with_elevations(&base, &rover, reference, elevations)
        }
        None => double_differences(&base, &rover, reference),
    }
    .map_err(|e| double_difference_error(&e))?;
    let references = match found.reference_satellite_id {
        ReferenceReport::PerSystem(references) => references,
        ReferenceReport::Satellite(satellite) => {
            BTreeMap::from([(satellite.chars().take(1).collect(), satellite)])
        }
    };
    check_systems_used(&selection, &references)?;
    serialize_to_js(&DoubleDifferencesObject {
        references,
        rows: found
            .double_differences
            .into_iter()
            .map(|row| DoubleDifferenceObject {
                satellite_id: row.satellite_id,
                reference_satellite_id: row.reference_satellite_id,
                ambiguity_id: row.ambiguity_id,
                code_m: row.code_m,
                phase_m: row.phase_m,
            })
            .collect(),
        dropped_sats: found.dropped_sats,
    })
}

// --- one update of the filter -------------------------------------------------

#[derive(Deserialize)]
#[serde(rename(deserialize = "record"))]
#[serde(rename_all = "camelCase")]
struct FilterStateInput {
    version: u16,
    references: BTreeMap<String, String>,
    sd_ambiguity_ids: Vec<String>,
    #[serde(deserialize_with = "crate::exact::vec3")]
    baseline_m: [f64; 3],
    sd_ambiguities_m: Vec<f64>,
    information: Vec<f64>,
    ambiguity_prior_sigma_m: f64,
    epoch_count: usize,
    fixed_cycles: BTreeMap<String, i64>,
    fixed_m: BTreeMap<String, f64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FilterStartInput {
    #[serde(default, deserialize_with = "crate::exact::vec3")]
    baseline_m: [f64; 3],
    baseline_prior_sigma_m: f64,
    ambiguity_prior_sigma_m: f64,
}

/// The state of the sequential filter before its first epoch, for [`updateRtkEpoch`].
///
/// `references` has the single-difference ambiguity id of the reference satellite of each
/// system, by the letter of the system.
#[wasm_bindgen(js_name = startRtkFilter, unchecked_return_type = "RtkArcFilterState")]
pub fn start_rtk_filter(
    #[wasm_bindgen(unchecked_param_type = "Record<string, string>")] references: JsValue,
    #[wasm_bindgen(unchecked_param_type = "RtkFilterStartOptions")] options: JsValue,
) -> Result<JsValue, JsValue> {
    let references: BTreeMap<String, String> = crate::decode::from_value(references)
        .map_err(|e| type_error(&format!("invalid references: {e}")))?;
    refuse_empty("references", references.is_empty(), "no system")?;
    let options: FilterStartInput = crate::decode::from_value(options)
        .map_err(|e| type_error(&format!("invalid options of the RTK filter: {e}")))?;
    let state = FilterState::new(
        references,
        options.baseline_m,
        options.baseline_prior_sigma_m,
        options.ambiguity_prior_sigma_m,
    )
    .map_err(|e| range_error(&format!("invalid {}: {:?}", e.field, e.kind)))?;
    serialize_to_js(&FilterStateObject::from(&state))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EpochUpdateConfigInput {
    #[serde(deserialize_with = "crate::exact::vec3")]
    base_m: [f64; 3],
    model: MeasModelInput,
    wavelengths_m: BTreeMap<String, f64>,
    offsets_m: BTreeMap<String, f64>,
    #[serde(default)]
    update_opts: UpdateOptsInput,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct EpochUpdateObject {
    state: FilterStateObject,
    reported_baseline_m: [f64; 3],
    reported_sd_ambiguities_m: BTreeMap<String, f64>,
    integer_fixed: bool,
    integer_ratio: f64,
    newly_fixed: Vec<String>,
    fixed_ids: Vec<String>,
    search: Option<SearchSummary>,
    residuals: Vec<ResidualObject>,
    geometry_quality: GeometryQualityJs,
}

/// One update of the sequential filter that [`solveRtkArc`] runs over an arc.
///
/// `state` is that of [`startRtkFilter`], of the update before, or the `finalState` of an
/// arc, and stays as it is. A failed update throws with an [`RtkUpdateErrorDetail`].
#[wasm_bindgen(js_name = updateRtkEpoch, unchecked_return_type = "RtkEpochUpdate")]
pub fn update_rtk_epoch(
    #[wasm_bindgen(unchecked_param_type = "RtkArcFilterState")] state: JsValue,
    #[wasm_bindgen(unchecked_param_type = "RtkSolveEpoch")] epoch: JsValue,
    #[wasm_bindgen(unchecked_param_type = "RtkEpochUpdateConfig")] config: JsValue,
) -> Result<JsValue, JsValue> {
    let state: FilterStateInput = crate::decode::from_value(state)
        .map_err(|e| type_error(&format!("invalid RTK filter state: {e}")))?;
    let epoch: EpochInput = crate::decode::from_value(epoch)
        .map_err(|e| type_error(&format!("invalid RTK epoch: {e}")))?;
    let config: EpochUpdateConfigInput = crate::decode::from_value(config)
        .map_err(|e| type_error(&format!("invalid config of the RTK update: {e}")))?;
    let state = FilterState {
        version: state.version,
        references: state.references,
        sd_ambiguity_ids: state.sd_ambiguity_ids,
        baseline_m: state.baseline_m,
        sd_ambiguities_m: state.sd_ambiguities_m,
        information: state.information,
        ambiguity_prior_sigma_m: state.ambiguity_prior_sigma_m,
        epoch_count: state.epoch_count,
        fixed_cycles: state.fixed_cycles,
        fixed_m: state.fixed_m,
    };
    let update = update_epoch(
        state,
        &epoch.to_core(),
        config.base_m,
        &config.model.to_core()?,
        &config.wavelengths_m,
        &config.offsets_m,
        &config.update_opts.to_core()?,
    )
    .map_err(|error| step_error(&error.to_string(), update_error_detail(&error)))?;
    let reported = update
        .reported_sd_ambiguities_m
        .as_ref()
        .unwrap_or(&update.state.sd_ambiguities_m);
    serialize_to_js(&EpochUpdateObject {
        reported_sd_ambiguities_m: update
            .state
            .sd_ambiguity_ids
            .iter()
            .cloned()
            .zip(reported.iter().copied())
            .collect(),
        state: FilterStateObject::from(&update.state),
        reported_baseline_m: update.reported_baseline_m,
        integer_fixed: update.integer_fixed,
        integer_ratio: update.integer_ratio,
        newly_fixed: update.newly_fixed.clone(),
        fixed_ids: update.fixed_ids.clone(),
        search: update.search.as_ref().map(SearchSummary::from),
        residuals: update.residuals.iter().map(ResidualObject::from).collect(),
        geometry_quality: update.geometry_quality.into(),
    })
}
