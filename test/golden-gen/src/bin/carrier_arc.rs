//! Cycle-slip detection and Hatch smoothing of a dual-frequency carrier arc.

use serde_json::{json, Value};
use sidereon_core::carrier_phase::{self, ArcEpoch, CycleSlipOptions, SlipReason};

fn from_bits(value: &Value) -> Option<f64> {
    value.as_str().map(|bits| {
        f64::from_bits(u64::from_str_radix(bits.strip_prefix("0x").unwrap(), 16).unwrap())
    })
}

fn bits(value: Option<f64>) -> Option<String> {
    value.map(|value| format!("0x{:016x}", value.to_bits()))
}

fn main() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../fixtures/carrier_arc.json");
    let mut doc: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let arc: Vec<_> = doc["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| ArcEpoch {
            phi1_cycles: from_bits(&row[1]),
            phi2_cycles: from_bits(&row[2]),
            p1_m: from_bits(&row[3]),
            p2_m: from_bits(&row[4]),
            lli1: row[5].as_i64(),
            lli2: row[6].as_i64(),
            f1_hz: from_bits(&row[7]),
            f2_hz: from_bits(&row[8]),
            gap_time_s: row[0].as_f64(),
            gap_epoch: None,
        })
        .collect();
    let options = CycleSlipOptions::default();
    let slips: Vec<_> = carrier_phase::detect_cycle_slips(&arc, options)
        .unwrap()
        .into_iter()
        .map(|r| {
            let reasons: Vec<_> = r
                .reasons
                .iter()
                .map(|reason| match reason {
                    SlipReason::Lli => "lli",
                    SlipReason::DataGap => "data_gap",
                    SlipReason::GeometryFree => "geometry_free",
                    SlipReason::MelbourneWubbena => "melbourne_wubbena",
                })
                .collect();
            json!([r.slip, reasons, bits(r.gf_m), bits(r.mw_m), r.skipped])
        })
        .collect();
    let smooth: Vec<_> = carrier_phase::smooth_code(&arc, options, 100)
        .unwrap()
        .into_iter()
        .map(|r| json!([bits(r.p_smooth_m), r.window, r.reset]))
        .collect();
    let iono_free: Vec<_> = carrier_phase::smooth_iono_free_code(&arc, options, 100)
        .unwrap()
        .into_iter()
        .map(|r| {
            json!([
                bits(r.p_smooth_m),
                bits(r.p_if_m),
                bits(r.l_if_m),
                r.window,
                r.reset
            ])
        })
        .collect();
    doc["slips"] = json!(slips);
    doc["smooth"] = json!(smooth);
    doc["ionoFree"] = json!(iono_free);
    println!("{}", serde_json::to_string_pretty(&doc).unwrap());
}
