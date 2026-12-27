//! Space-weather table parsing, lookup, and sourced decay.
//!
//! The binding stores the parsed core table and forwards all lookup and decay
//! work to `sidereon_core`.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::{Arc, Weak};

use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

use sidereon_core::astro::forces::{SpaceWeather as CoreSpaceWeather, SpaceWeatherSource};
use sidereon_core::astro::propagator::decay::estimate_decay_with_source as core_estimate_decay_with_source;
use sidereon_core::astro::space_weather::{
    parse as core_parse, parse_csv as core_parse_csv, parse_txt as core_parse_txt, Diagnostics,
    ObservationClass, SpaceWeatherDay, SpaceWeatherPolicy,
    SpaceWeatherTable as CoreSpaceWeatherTable,
};
use sidereon_core::astro::state::CartesianState;

use crate::error::{engine_error, range_error, reject_unknown_keys, type_error};
use crate::force_model_input::{reject_integrator_options_property, IntegratorOptionsInput};
use crate::forces::{build_decay_config, DragForce};
use crate::marshal::vec3_finite;

#[wasm_bindgen(typescript_custom_section)]
const SPACE_WEATHER_TABLE_TYPES: &str = r#"
export interface SpaceWeatherDiagnosticEntry {
  at: {
    line: number | undefined;
    recordIndex: number | undefined;
    satellite: string | undefined;
  };
  reason: string;
}

export interface SpaceWeatherDiagnostics {
  skipCount: number;
  warningCount: number;
  skips: SpaceWeatherDiagnosticEntry[];
  warnings: SpaceWeatherDiagnosticEntry[];
}

export interface SpaceWeatherCoverage {
  firstJ2000S: number;
  lastObservedJ2000S: number | undefined;
  lastDailyPredictedJ2000S: number | undefined;
  endJ2000S: number;
}

export interface SpaceWeatherDay {
  year: number;
  month: number;
  day: number;
  class: SpaceWeatherClass;
  bsrn: number | undefined;
  nd: number | undefined;
  kp: Array<number | undefined>;
  kpSum: number | undefined;
  ap: Array<number | undefined>;
  apAvg: number | undefined;
  cp: number | undefined;
  c9: number | undefined;
  isn: number | undefined;
  fluxQualifier: number | undefined;
  f107Obs: number | undefined;
  f107Adj: number | undefined;
  f107ObsCenter81: number | undefined;
  f107ObsLast81: number | undefined;
  f107AdjCenter81: number | undefined;
  f107AdjLast81: number | undefined;
}

export interface SpaceWeatherValues {
  f107: number;
  f107a: number;
  ap: number;
}

export interface SpaceWeatherSample extends SpaceWeatherValues {
  class: SpaceWeatherClass;
  apDefaulted: boolean;
}
"#;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RecordRefJs {
    line: Option<usize>,
    record_index: Option<usize>,
    satellite: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DiagnosticEntryJs {
    at: RecordRefJs,
    reason: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DiagnosticsJs {
    skip_count: usize,
    warning_count: usize,
    skips: Vec<DiagnosticEntryJs>,
    warnings: Vec<DiagnosticEntryJs>,
}

fn diagnostics_js(diagnostics: &Diagnostics) -> DiagnosticsJs {
    DiagnosticsJs {
        skip_count: diagnostics.skips.len(),
        warning_count: diagnostics.warnings.len(),
        skips: diagnostics
            .skips
            .iter()
            .map(|skip| DiagnosticEntryJs {
                at: RecordRefJs {
                    line: skip.at.line,
                    record_index: skip.at.record_index,
                    satellite: skip.at.satellite.clone(),
                },
                reason: format!("{:?}", skip.reason),
            })
            .collect(),
        warnings: diagnostics
            .warnings
            .iter()
            .map(|warning| DiagnosticEntryJs {
                at: RecordRefJs {
                    line: warning.at.line,
                    record_index: warning.at.record_index,
                    satellite: warning.at.satellite.clone(),
                },
                reason: format!("{:?}", warning.kind),
            })
            .collect(),
    }
}

fn to_value<T: Serialize>(value: &T) -> Result<JsValue, JsValue> {
    serde_wasm_bindgen::to_value(value).map_err(|e| type_error(&e.to_string()))
}

fn class_label(class: ObservationClass) -> &'static str {
    match class {
        ObservationClass::Observed => "observed",
        ObservationClass::Interpolated => "interpolated",
        ObservationClass::NotObserved => "notObserved",
        ObservationClass::DailyPredicted => "dailyPredicted",
        ObservationClass::MonthlyPredicted => "monthlyPredicted",
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SpaceWeatherDayJs {
    year: i32,
    month: u8,
    day: u8,
    class: &'static str,
    bsrn: Option<u16>,
    nd: Option<u8>,
    kp: Vec<Option<f64>>,
    kp_sum: Option<f64>,
    ap: Vec<Option<u16>>,
    ap_avg: Option<u16>,
    cp: Option<f64>,
    c9: Option<u8>,
    isn: Option<u16>,
    flux_qualifier: Option<u8>,
    f107_obs: Option<f64>,
    f107_adj: Option<f64>,
    f107_obs_center81: Option<f64>,
    f107_obs_last81: Option<f64>,
    f107_adj_center81: Option<f64>,
    f107_adj_last81: Option<f64>,
}

impl From<&SpaceWeatherDay> for SpaceWeatherDayJs {
    fn from(day: &SpaceWeatherDay) -> Self {
        Self {
            year: day.year,
            month: day.month,
            day: day.day,
            class: class_label(day.class),
            bsrn: day.bsrn,
            nd: day.nd,
            kp: (0..8).map(|index| day.kp(index)).collect(),
            kp_sum: day.kp_sum_10.map(|value| f64::from(value) / 10.0),
            ap: day.ap.to_vec(),
            ap_avg: day.ap_avg,
            cp: day.cp(),
            c9: day.c9,
            isn: day.isn,
            flux_qualifier: day.flux_qualifier,
            f107_obs: day.f107_obs,
            f107_adj: day.f107_adj,
            f107_obs_center81: day.f107_obs_center81,
            f107_obs_last81: day.f107_obs_last81,
            f107_adj_center81: day.f107_adj_center81,
            f107_adj_last81: day.f107_adj_last81,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CoverageJs {
    first_j2000_s: f64,
    last_observed_j2000_s: Option<f64>,
    last_daily_predicted_j2000_s: Option<f64>,
    end_j2000_s: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SpaceWeatherValuesJs {
    f107: f64,
    f107a: f64,
    ap: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SpaceWeatherSampleJs {
    f107: f64,
    f107a: f64,
    ap: f64,
    class: &'static str,
    ap_defaulted: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ApHistorySampleJs {
    ap: [f64; 7],
    class: &'static str,
    ap_defaulted: bool,
    bins_from_daily_ap: u8,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct PolicyInput {
    allow_interpolated: Option<bool>,
    allow_not_observed: Option<bool>,
    allow_daily_predicted: Option<bool>,
    allow_monthly_predicted: Option<bool>,
    require_geomagnetic: Option<bool>,
}

impl PolicyInput {
    fn to_core(&self) -> SpaceWeatherPolicy {
        let defaults = SpaceWeatherPolicy::default();
        SpaceWeatherPolicy {
            allow_interpolated: self
                .allow_interpolated
                .unwrap_or(defaults.allow_interpolated),
            allow_not_observed: self
                .allow_not_observed
                .unwrap_or(defaults.allow_not_observed),
            allow_daily_predicted: self
                .allow_daily_predicted
                .unwrap_or(defaults.allow_daily_predicted),
            allow_monthly_predicted: self
                .allow_monthly_predicted
                .unwrap_or(defaults.allow_monthly_predicted),
            require_geomagnetic: self
                .require_geomagnetic
                .unwrap_or(defaults.require_geomagnetic),
        }
    }
}

/// Read a space-weather lookup policy: `undefined`/`null` or `"default"` for
/// [`SpaceWeatherPolicy::default`], `"lenient"` for
/// [`SpaceWeatherPolicy::lenient`], or an object overriding default fields.
fn parse_policy(policy: JsValue) -> Result<SpaceWeatherPolicy, JsValue> {
    if policy.is_null() || policy.is_undefined() {
        return Ok(SpaceWeatherPolicy::default());
    }
    if let Some(name) = policy.as_string() {
        return match name.as_str() {
            "default" => Ok(SpaceWeatherPolicy::default()),
            "lenient" => Ok(SpaceWeatherPolicy::lenient()),
            other => Err(type_error(&format!(
                "invalid space-weather policy {other:?}: expected \"default\", \"lenient\" or an object"
            ))),
        };
    }
    crate::error::reject_unknown_keys(
        &policy,
        "space-weather policy",
        &[
            "allowInterpolated",
            "allowNotObserved",
            "allowDailyPredicted",
            "allowMonthlyPredicted",
            "requireGeomagnetic",
        ],
    )?;
    let input: PolicyInput = crate::decode::part_from_value(policy)
        .map_err(|e| type_error(&format!("invalid space-weather policy: {e}")))?;
    Ok(input.to_core())
}

type SpaceWeatherRegistryEntry = (Weak<CoreSpaceWeatherTable>, Weak<Diagnostics>);

thread_local! {
    static NEXT_SPACE_WEATHER_TABLE_ID: Cell<u64> = const { Cell::new(1) };
    static SPACE_WEATHER_TABLE_REGISTRY: RefCell<HashMap<u64, SpaceWeatherRegistryEntry>> =
        RefCell::new(HashMap::new());
}

/// Parsed CelesTrak CSSI space-weather table.
#[wasm_bindgen]
pub struct SpaceWeatherTable {
    id: u64,
    inner: Arc<CoreSpaceWeatherTable>,
    diagnostics: Arc<Diagnostics>,
}

impl SpaceWeatherTable {
    fn from_arc(inner: Arc<CoreSpaceWeatherTable>, diagnostics: Arc<Diagnostics>) -> Self {
        let id = NEXT_SPACE_WEATHER_TABLE_ID.with(|next| {
            let current = next.get();
            next.set(current.wrapping_add(1).max(1));
            current
        });
        let weak = (Arc::downgrade(&inner), Arc::downgrade(&diagnostics));
        SPACE_WEATHER_TABLE_REGISTRY.with(|reg| {
            reg.borrow_mut().insert(id, weak);
        });
        Self {
            id,
            inner,
            diagnostics,
        }
    }

    fn new(inner: CoreSpaceWeatherTable, diagnostics: Diagnostics) -> Self {
        Self::from_arc(Arc::new(inner), Arc::new(diagnostics))
    }
}

impl Clone for SpaceWeatherTable {
    fn clone(&self) -> Self {
        Self::from_arc(self.inner.clone(), self.diagnostics.clone())
    }
}

impl Drop for SpaceWeatherTable {
    fn drop(&mut self) {
        SPACE_WEATHER_TABLE_REGISTRY.with(|reg| {
            reg.borrow_mut().remove(&self.id);
        });
    }
}

fn clone_table_handle_from_js(value: &JsValue) -> Result<SpaceWeatherTable, JsValue> {
    if !value.is_object() || value.is_null() {
        return Err(type_error("expected a SpaceWeatherTable handle"));
    }
    let ptr = js_sys::Reflect::get(value, &JsValue::from_str("__wbg_ptr"))?;
    let Some(raw_ptr) = ptr.as_f64() else {
        return Err(type_error("expected a SpaceWeatherTable handle"));
    };
    if raw_ptr == 0.0 {
        return Err(type_error("SpaceWeatherTable handle has been freed"));
    }
    let token_fn = js_sys::Reflect::get(value, &JsValue::from_str("__spaceWeatherTableToken"))?;
    let func = token_fn
        .dyn_into::<js_sys::Function>()
        .map_err(|_| type_error("spaceWeather wasm handle is not a SpaceWeatherTable"))?;
    let token_val = func.call0(value)?;
    let Some(token_num) = token_val.as_f64() else {
        return Err(type_error(
            "spaceWeather wasm handle is not a SpaceWeatherTable",
        ));
    };
    let id = token_num as u64;
    let (table, diag) = SPACE_WEATHER_TABLE_REGISTRY
        .with(|reg| {
            reg.borrow()
                .get(&id)
                .and_then(|(table, diag)| Some((table.upgrade()?, diag.upgrade()?)))
        })
        .ok_or_else(|| type_error("SpaceWeatherTable handle has been freed"))?;
    Ok(SpaceWeatherTable::from_arc(table, diag))
}

/// Extract a [`SpaceWeatherSource`] (and optional cloned [`SpaceWeatherTable`])
/// from a live [`SpaceWeatherTable`] handle, `{ table, policy? }`, or a fixed
/// `{ f107?, f107a?, ap? }` object, optionally paired with an explicit `policy`
/// argument, without consuming the caller's handle.
pub(crate) fn clone_space_weather_source_and_table_from_js(
    value: &JsValue,
    explicit_policy: JsValue,
) -> Result<(SpaceWeatherSource, Option<SpaceWeatherTable>), JsValue> {
    if !value.is_object() || value.is_null() || js_sys::Array::is_array(value) {
        return Err(type_error(
            "spaceWeather must be a SpaceWeatherTable, { table, policy? }, or { f107?, f107a?, ap? }",
        ));
    }
    let has_explicit_policy = !(explicit_policy.is_undefined() || explicit_policy.is_null());
    let ptr = js_sys::Reflect::get(value, &JsValue::from_str("__wbg_ptr"))?;
    if ptr.as_f64().is_some() {
        let table = clone_table_handle_from_js(value)?;
        let source = if has_explicit_policy {
            SpaceWeatherSource::TableWithPolicy(table.inner.clone(), parse_policy(explicit_policy)?)
        } else {
            SpaceWeatherSource::Table(table.inner.clone())
        };
        return Ok((source, Some(table)));
    }
    if js_sys::Reflect::has(value, &JsValue::from_str("table")).unwrap_or(false) {
        reject_unknown_keys(value, "spaceWeather", &["table", "policy"])?;
        let table_val = js_sys::Reflect::get(value, &JsValue::from_str("table"))?;
        let table = clone_table_handle_from_js(&table_val)?;
        let policy_val = js_sys::Reflect::get(value, &JsValue::from_str("policy"))?;
        let has_nested_policy = !(policy_val.is_undefined() || policy_val.is_null());
        if has_nested_policy && has_explicit_policy {
            return Err(type_error(
                "specify space-weather policy either inside { table, policy } or as the policy argument, not both",
            ));
        }
        let source = if has_nested_policy {
            SpaceWeatherSource::TableWithPolicy(table.inner.clone(), parse_policy(policy_val)?)
        } else if has_explicit_policy {
            SpaceWeatherSource::TableWithPolicy(table.inner.clone(), parse_policy(explicit_policy)?)
        } else {
            SpaceWeatherSource::Table(table.inner.clone())
        };
        return Ok((source, Some(table)));
    }
    if has_explicit_policy {
        return Err(type_error(
            "space-weather policy is only valid with a SpaceWeatherTable source",
        ));
    }
    reject_unknown_keys(value, "spaceWeather", &["f107", "f107a", "ap"])?;
    #[derive(Deserialize, Default)]
    #[serde(rename_all = "camelCase", default)]
    struct FixedSpaceWeatherInput {
        f107: Option<f64>,
        f107a: Option<f64>,
        ap: Option<f64>,
    }
    let input: FixedSpaceWeatherInput = crate::decode::part_from_value(value.clone())
        .map_err(|e| type_error(&format!("invalid spaceWeather: {e}")))?;
    let defaults = CoreSpaceWeather::default();
    let sw = CoreSpaceWeather {
        f107: input.f107.unwrap_or(defaults.f107),
        f107a: input.f107a.unwrap_or(defaults.f107a),
        ap: input.ap.unwrap_or(defaults.ap),
    };
    for (name, v) in [("f107", sw.f107), ("f107a", sw.f107a), ("ap", sw.ap)] {
        if !(v.is_finite() && v >= 0.0) {
            return Err(range_error(&format!(
                "spaceWeather.{name} must be finite and non-negative"
            )));
        }
    }
    Ok((SpaceWeatherSource::Fixed(sw), None))
}

/// Extract a [`SpaceWeatherSource`] from a live [`SpaceWeatherTable`] handle,
/// `{ table: SpaceWeatherTable, policy?: SpaceWeatherPolicyInput }`, or a fixed
/// `{ f107?, f107a?, ap? }` object, without consuming the caller's handle.
pub(crate) fn clone_space_weather_source_from_js(
    value: &JsValue,
) -> Result<SpaceWeatherSource, JsValue> {
    clone_space_weather_source_and_table_from_js(value, JsValue::UNDEFINED)
        .map(|(source, _)| source)
}

#[wasm_bindgen]
impl SpaceWeatherTable {
    #[wasm_bindgen(js_name = __spaceWeatherTableToken, skip_typescript)]
    pub fn __space_weather_table_token(&self) -> f64 {
        self.id as f64
    }
    #[wasm_bindgen(getter, js_name = dayCount)]
    pub fn day_count(&self) -> usize {
        self.inner.days().len()
    }

    #[wasm_bindgen(getter, js_name = monthlyCount)]
    pub fn monthly_count(&self) -> usize {
        self.inner.monthly().len()
    }

    #[wasm_bindgen(getter, unchecked_return_type = "SpaceWeatherDiagnostics")]
    pub fn diagnostics(&self) -> Result<JsValue, JsValue> {
        to_value(&diagnostics_js(&self.diagnostics))
    }

    #[wasm_bindgen(getter, unchecked_return_type = "SpaceWeatherCoverage")]
    pub fn coverage(&self) -> Result<JsValue, JsValue> {
        let coverage = self.inner.coverage();
        to_value(&CoverageJs {
            first_j2000_s: coverage.first_j2000_s,
            last_observed_j2000_s: coverage.last_observed_j2000_s,
            last_daily_predicted_j2000_s: coverage.last_daily_predicted_j2000_s,
            end_j2000_s: coverage.end_j2000_s,
        })
    }

    #[wasm_bindgen(js_name = day, unchecked_return_type = "SpaceWeatherDay | undefined")]
    pub fn day(&self, year: f64, month: f64, day: f64) -> Result<JsValue, JsValue> {
        let year = crate::error::i32_arg(year, "year")?;
        let month = crate::error::u8_arg(month, "month")?;
        let day = crate::error::u8_arg(day, "day")?;

        self.inner
            .day(year, month, day)
            .map(SpaceWeatherDayJs::from)
            .map_or(Ok(JsValue::UNDEFINED), |value| to_value(&value))
    }

    #[wasm_bindgen(js_name = days, unchecked_return_type = "SpaceWeatherDay[]")]
    pub fn days(&self) -> Result<JsValue, JsValue> {
        let days: Vec<_> = self
            .inner
            .days()
            .iter()
            .map(SpaceWeatherDayJs::from)
            .collect();
        to_value(&days)
    }

    #[wasm_bindgen(js_name = monthly, unchecked_return_type = "SpaceWeatherDay[]")]
    pub fn monthly(&self) -> Result<JsValue, JsValue> {
        let days: Vec<_> = self
            .inner
            .monthly()
            .iter()
            .map(SpaceWeatherDayJs::from)
            .collect();
        to_value(&days)
    }

    #[wasm_bindgen(js_name = spaceWeatherAt, unchecked_return_type = "SpaceWeatherValues")]
    pub fn space_weather_at(&self, epoch_j2000_s: f64) -> Result<JsValue, JsValue> {
        let values = self
            .inner
            .space_weather_at(epoch_j2000_s)
            .map_err(engine_error)?;
        to_value(&SpaceWeatherValuesJs {
            f107: values.f107,
            f107a: values.f107a,
            ap: values.ap,
        })
    }

    #[wasm_bindgen(js_name = sampleAt, unchecked_return_type = "SpaceWeatherSample")]
    pub fn sample_at(
        &self,
        epoch_j2000_s: f64,
        #[wasm_bindgen(unchecked_optional_param_type = "SpaceWeatherPolicyInput")] policy: JsValue,
    ) -> Result<JsValue, JsValue> {
        let policy = parse_policy(policy)?;
        let sample = self
            .inner
            .sample_at_with_policy(epoch_j2000_s, policy)
            .map_err(engine_error)?;
        to_value(&SpaceWeatherSampleJs {
            f107: sample.space_weather.f107,
            f107a: sample.space_weather.f107a,
            ap: sample.space_weather.ap,
            class: class_label(sample.class),
            ap_defaulted: sample.ap_defaulted,
        })
    }

    #[wasm_bindgen(js_name = apArrayAt)]
    pub fn ap_array_at(&self, epoch_j2000_s: f64) -> Result<Vec<f64>, JsValue> {
        self.inner
            .ap_array_at(epoch_j2000_s)
            .map(|array| array.to_vec())
            .map_err(engine_error)
    }

    /// The seven-element NRLMSISE-00 Ap history at an epoch under a lookup
    /// policy (default when omitted), with the least-trusted row class read,
    /// whether the quiet default Ap was used, and how many three-hour bins
    /// were filled from a row's daily Ap.
    #[wasm_bindgen(js_name = apHistoryAt, unchecked_return_type = "SpaceWeatherApHistory")]
    pub fn ap_history_at(
        &self,
        epoch_j2000_s: f64,
        #[wasm_bindgen(unchecked_optional_param_type = "SpaceWeatherPolicyInput")] policy: JsValue,
    ) -> Result<JsValue, JsValue> {
        let policy = parse_policy(policy)?;
        let sample = self
            .inner
            .ap_history_at_with_policy(epoch_j2000_s, policy)
            .map_err(engine_error)?;
        to_value(&ApHistorySampleJs {
            ap: sample.ap,
            class: class_label(sample.class),
            ap_defaulted: sample.ap_defaulted,
            bins_from_daily_ap: sample.bins_from_daily_ap,
        })
    }

    #[wasm_bindgen(js_name = toCsv)]
    pub fn to_csv(&self) -> String {
        sidereon_core::astro::space_weather::encode_csv(&self.inner)
    }

    #[wasm_bindgen(js_name = toTxt)]
    pub fn to_txt(&self) -> String {
        sidereon_core::astro::space_weather::encode_txt(&self.inner)
    }
}

/// Parse either CSV or fixed-width TXT space-weather bytes.
#[wasm_bindgen(js_name = parseSpaceWeather)]
pub fn parse_space_weather(bytes: &[u8]) -> Result<SpaceWeatherTable, JsValue> {
    let parsed = core_parse(bytes).map_err(engine_error)?;
    Ok(SpaceWeatherTable::new(parsed.value, parsed.diagnostics))
}

/// Parse CelesTrak CSSI CSV space-weather text.
#[wasm_bindgen(js_name = parseSpaceWeatherCsv)]
pub fn parse_space_weather_csv(text: &str) -> Result<SpaceWeatherTable, JsValue> {
    let parsed = core_parse_csv(text).map_err(engine_error)?;
    Ok(SpaceWeatherTable::new(parsed.value, parsed.diagnostics))
}

/// Parse CelesTrak CSSI fixed-width TXT space-weather text.
#[wasm_bindgen(js_name = parseSpaceWeatherTxt)]
pub fn parse_space_weather_txt(text: &str) -> Result<SpaceWeatherTable, JsValue> {
    let parsed = core_parse_txt(text).map_err(engine_error)?;
    Ok(SpaceWeatherTable::new(parsed.value, parsed.diagnostics))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DecayRequest {
    epoch_s: f64,
    position_km: Vec<f64>,
    velocity_km_s: Vec<f64>,
    #[serde(default)]
    force_model: Option<String>,
    #[serde(default)]
    mu_km3_s2: Option<f64>,
    #[serde(default)]
    integrator: Option<String>,
    #[serde(default)]
    integrator_options: Option<IntegratorOptionsInput>,
    #[serde(default)]
    reentry_altitude_km: Option<f64>,
    #[serde(default)]
    scan_step_s: Option<f64>,
    #[serde(default)]
    crossing_tolerance_s: Option<f64>,
    #[serde(default)]
    max_duration_s: Option<f64>,
    #[serde(default)]
    max_scan_samples: Option<u32>,
    /// Space-weather lookup policy for the table, as `sampleAt` takes it.
    /// Absent reads the table under the default policy.
    #[serde(default, with = "serde_wasm_bindgen::preserve")]
    policy: JsValue,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DecayEstimateJs {
    time_to_decay_s: f64,
    reentry_epoch_s: f64,
    reentry_position_km: [f64; 3],
    reentry_velocity_km_s: [f64; 3],
    reentry_altitude_km: f64,
}

/// Estimate decay using per-epoch values from a parsed space-weather table.
#[wasm_bindgen(js_name = estimateDecayWithSpaceWeather, unchecked_return_type = "NumericalDecayEstimate")]
pub fn estimate_decay_with_space_weather(
    drag: &DragForce,
    table: &SpaceWeatherTable,
    #[wasm_bindgen(unchecked_param_type = "NumericalSourcedDecayRequest")] request: JsValue,
) -> Result<JsValue, JsValue> {
    if request.is_object() && !request.is_null() {
        reject_integrator_options_property(&request)?;
    }
    decay_impl(drag, table, request, None)
}

/// Estimate time to reentry with an explicit propagation context.
#[wasm_bindgen(js_name = estimateDecayWithSourceAndContext, unchecked_return_type = "NumericalDecayEstimate")]
pub fn estimate_decay_with_source_and_context(
    drag: &DragForce,
    table: &SpaceWeatherTable,
    #[wasm_bindgen(unchecked_param_type = "NumericalSourcedDecayRequest")] request: JsValue,
    context: &crate::earth_orientation::PropagationContext,
) -> Result<JsValue, JsValue> {
    crate::error::reject_unknown_keys(
        &request,
        "sourced decay request",
        &[crate::forces::DECAY_REQUEST_KEYS, &["policy"]].concat(),
    )?;
    reject_integrator_options_property(&request)?;
    decay_impl(drag, table, request, Some(&context.inner))
}

fn decay_impl(
    drag: &DragForce,
    table: &SpaceWeatherTable,
    request: JsValue,
    context: Option<&sidereon_core::astro::propagator::PropagationContext>,
) -> Result<JsValue, JsValue> {
    let req: DecayRequest = crate::decode::from_value(request)
        .map_err(|e| type_error(&format!("invalid decay request: {e}")))?;
    let position = vec3_finite("positionKm", &req.position_km)?;
    let velocity = vec3_finite("velocityKmS", &req.velocity_km_s)?;
    let config = build_decay_config(
        drag,
        req.force_model.as_deref(),
        req.mu_km3_s2,
        req.integrator.as_deref(),
        req.integrator_options,
        req.reentry_altitude_km,
        req.scan_step_s,
        req.crossing_tolerance_s,
        req.max_duration_s,
        req.max_scan_samples,
    )?;

    let source = if req.policy.is_null() || req.policy.is_undefined() {
        SpaceWeatherSource::Table(table.inner.clone())
    } else {
        SpaceWeatherSource::TableWithPolicy(table.inner.clone(), parse_policy(req.policy)?)
    };
    let initial = CartesianState::new(req.epoch_s, position, velocity);
    let estimate = match context {
        Some(context) => sidereon_core::astro::propagator::estimate_decay_with_source_and_context(
            initial, &config, &source, context,
        ),
        None => core_estimate_decay_with_source(initial, &config, &source),
    }
    .map_err(engine_error)?;
    to_value(&DecayEstimateJs {
        time_to_decay_s: estimate.time_to_decay_s,
        reentry_epoch_s: estimate.reentry_state.epoch_tdb_seconds,
        reentry_position_km: estimate.reentry_state.position_array(),
        reentry_velocity_km_s: estimate.reentry_state.velocity_array(),
        reentry_altitude_km: estimate.reentry_altitude_km,
    })
}
