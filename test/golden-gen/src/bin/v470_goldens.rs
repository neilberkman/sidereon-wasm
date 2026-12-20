//! Bit-exact reference goldens for 4.7 engine additions and fixes.

use std::f64::consts::PI;
use std::path::Path;

use serde_json::{json, Value};
use sidereon_core::astro::time::civil::j2000_seconds;
use sidereon_core::astro::time::model::{Instant, TimeScale};
use sidereon_core::atmosphere::{
    ionex_slant_delay_results, Ionex, IonexSlantPolicy, IonexSlantRequest,
};
use sidereon_core::Wgs84Geodetic;

const DEG_TO_RAD: f64 = PI / 180.0;

fn f64_hex(v: f64) -> String {
    format!("{:016x}", v.to_bits())
}

fn ionex_batch_height_section(fixtures: &Path) -> Value {
    let bytes = std::fs::read(fixtures.join("synthetic_2map_7x7.20i")).unwrap();
    let ionex = Ionex::parse(&bytes).unwrap();
    // 2020-06-24T01:00:00 UTC in J2000 seconds.
    let epoch_j2000_s = j2000_seconds(2020, 6, 24, 1, 0, 0.0) as i64;
    let epoch = Instant::from_nanos(TimeScale::Utc, i128::from(epoch_j2000_s) * 1_000_000_000);
    let lat_deg = 35.0_f64;
    let lon_deg = -105.0_f64;
    let azimuth_deg = 45.0_f64;
    let elevation_deg = 6.5_f64;
    let frequency_hz = 1_575.42e6_f64;

    let heights = [0.0_f64, 424.0_f64, -100.0_f64, 2500.0_f64];
    let requests: Vec<_> = heights
        .iter()
        .map(|&height_m| {
            let receiver =
                Wgs84Geodetic::new(lat_deg * DEG_TO_RAD, lon_deg * DEG_TO_RAD, height_m).unwrap();
            IonexSlantRequest::new(
                receiver,
                elevation_deg * DEG_TO_RAD,
                azimuth_deg * DEG_TO_RAD,
                epoch,
                frequency_hz,
            )
        })
        .collect();
    let results = ionex_slant_delay_results(&ionex, &requests, IonexSlantPolicy::default());
    let rows: Vec<Value> = heights
        .iter()
        .zip(results)
        .map(|(&height_m, res)| {
            let eval = res.unwrap();
            json!({
                "heightM": height_m,
                "delayMHex": f64_hex(eval.delay_m),
                "delayM": eval.delay_m,
            })
        })
        .collect();
    json!({
        "fixture": "synthetic_2map_7x7.20i",
        "epochJ2000S": epoch_j2000_s,
        "latDeg": lat_deg,
        "lonDeg": lon_deg,
        "azimuthDeg": azimuth_deg,
        "elevationDeg": elevation_deg,
        "frequencyHz": frequency_hz,
        "rows": rows,
    })
}

fn main() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../fixtures");
    let doc = json!({
        "ionexBatchHeight": ionex_batch_height_section(&fixtures),
    });
    println!("{}", serde_json::to_string_pretty(&doc).unwrap());
}
