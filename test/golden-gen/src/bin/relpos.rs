//! First two L1 epochs from the WTZR/WTZZ RTKLIB static solution.

use serde_json::{json, Value};
use sidereon_core::astro::time::RtklibEpoch;
use sidereon_core::rtk_filter::{
    rtklib_satellite_system, RelposGlonassAmbiguityMode, RelposMode, RelposObservation,
    RelposOptions, RelposReceiver, RelposRoverFix, RelposStatus, RTKLIB_MAXSAT,
};
use sidereon_core::GnssSystem;

fn number(v: &Value) -> f64 {
    f64::from_bits(u64::from_str_radix(v.as_str().unwrap(), 16).unwrap())
}

fn gpst(v: &Value) -> RtklibEpoch {
    RtklibEpoch::new(v[0].as_i64().unwrap() - 946_728_000, number(&v[1])).unwrap()
}

fn sparse(length: usize, indices: impl Iterator<Item = usize>, words: &Value) -> Value {
    let words = words.as_array().unwrap();
    let entries: Vec<_> = indices
        .zip(words)
        .filter_map(|(i, word)| {
            let bits = word.as_str().unwrap();
            (bits != "0000000000000000").then(|| json!([i, format!("0x{bits}")]))
        })
        .collect();
    json!({"length": length, "entries": entries})
}

fn epoch(record: &Value, count: usize) -> Value {
    let mut inputs = Vec::new();
    let states = &record["satposs"];
    for (i, row) in record["obs"].as_array().unwrap().iter().enumerate() {
        let (system, prn) = rtklib_satellite_system(row["sat"].as_u64().unwrap() as usize).unwrap();
        let (receiver, name) = if row["rcv"] == 1 {
            (RelposReceiver::Rover, "rover")
        } else {
            (RelposReceiver::Base, "base")
        };
        let mut obs = RelposObservation::new(system, prn, receiver, gpst(&row["time"]));
        obs.codes[0] = row["code"][0].as_u64().unwrap() as u8;
        obs.lli[0] = row["lli"][0].as_u64().unwrap() as u8;
        obs.frequency_hz[0] = number(&row["freq"][0]);
        obs.carrier_phase_cycles[0] = number(&row["L"][0]);
        obs.pseudorange_m[0] = number(&row["P"][0]);
        obs.satellite_position_m = [0, 1, 2].map(|j| number(&states["rs"][i][j]));
        obs.satellite_clock_s = number(&states["dts"][i]);
        obs.ephemeris_variance_m2 = number(&states["var"][i]);
        obs.satellite_health = states["svh"][i].as_i64().unwrap() as i32;
        inputs.push(json!({
            "system": system.letter(), "prn": prn, "receiver": name, "time": obs.time.parts(),
            "codes": obs.codes, "lli": obs.lli, "frequencyHz": obs.frequency_hz,
            "carrierPhaseCycles": obs.carrier_phase_cycles, "pseudorangeM": obs.pseudorange_m,
            "satellitePositionM": obs.satellite_position_m, "satelliteClockS": obs.satellite_clock_s,
            "ephemerisVarianceM2": obs.ephemeris_variance_m2, "satelliteHealth": obs.satellite_health
        }));
    }
    let spp = &record["spp"];
    let mut fix = RelposRoverFix::new(
        spp["result"] == 1,
        gpst(&spp["time"]),
        [0, 1, 2].map(|i| number(&spp["rr"][i])),
    );
    fix.status = RelposStatus::from_rtklib_code(spp["status"].as_u64().unwrap() as u8).unwrap();
    fix.satellites = spp["ns"].as_u64().unwrap() as u8;
    fix.ratio = f32::from_bits(u32::from_str_radix(spp["ratio"].as_str().unwrap(), 16).unwrap());
    fix.azimuth_elevation_rad = spp["azel"]
        .as_array()
        .unwrap()
        .chunks_exact(2)
        .map(|pair| [number(&pair[0]), number(&pair[1])])
        .collect();
    let rover = json!({
        "solved": fix.solved, "time": fix.time.parts(), "ecefM": fix.ecef_m,
        "status": fix.status.rtklib_code(), "satellites": fix.satellites,
        "ratio": fix.ratio, "azimuthElevationRad": fix.azimuth_elevation_rad
    });
    let valid: Vec<_> = record["vsat"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(sat, mask)| {
            assert_eq!(mask, 1);
            sat.strip_prefix('G').unwrap().parse::<usize>().unwrap()
        })
        .collect();
    let fixture_maxsat = 204usize;
    let fixture_nx = record["nx"].as_u64().unwrap() as usize;
    assert_eq!((fixture_nx - 3) % fixture_maxsat, 0);
    let nf = (fixture_nx - 3) / fixture_maxsat;
    let nx = 3 + RTKLIB_MAXSAT * nf;
    let indices: Vec<_> = record["indices"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| {
            let idx = i.as_u64().unwrap() as usize;
            if idx < 3 {
                idx
            } else {
                let carrier = (idx - 3) / fixture_maxsat;
                let sat_slot = (idx - 3) % fixture_maxsat;
                3 + RTKLIB_MAXSAT * carrier + sat_slot
            }
        })
        .collect();
    let covariance_indices = indices
        .iter()
        .flat_map(|col| indices.iter().map(move |row| row + col * nx));
    let na = record["xa"].as_array().unwrap().len();
    let ratio = u32::from_str_radix(record["ratio"].as_str().unwrap(), 16).unwrap();
    let position = [0, 1, 2].map(|i| number(&record["rr"][i]));
    json!({
        "input": {"observations": inputs, "roverFix": rover},
        "ok": record["result"] == 1, "status": record["status"], "satellites": record["ns"],
        "ratio": f32::from_bits(ratio), "fixCount": record["nfix"], "valid": valid,
        "relativeEpochs": count, "positionEcefM": position,
        "state": sparse(nx, indices.iter().copied(), &record["x"]),
        "covariance": sparse(nx * nx, covariance_indices, &record["P"]),
        "fixedState": sparse(na, 0..na, &record["xa"]),
        "fixedCovariance": sparse(na * na, 0..na * na, &record["Pa"])
    })
}

fn main() {
    let data = std::fs::read(std::env::args().nth(1).expect("wtzz_static.json")).unwrap();
    let source: Value = serde_json::from_slice(&data).unwrap();
    assert_eq!(source["profile"], "wtzz_static");
    let mut options = RelposOptions::default();
    options.dynamics = false;
    options.glonass_ambiguity_mode = RelposGlonassAmbiguityMode::Off;
    options.frequencies = 1;
    options.systems = vec![GnssSystem::Gps];
    options.mode = RelposMode::Static;
    options.base_ecef_m = [4075580.3566, 931854.0647, 4801568.3343];
    options.elevation_mask_rad = 10.0 * (std::f64::consts::PI / 180.0);
    let settings = json!({
        "dynamics": false, "glonassAmbiguityMode": "off", "frequencies": 1, "systems": ["G"],
        "mode": "static", "baseEcefM": options.base_ecef_m, "elevationMaskRad": options.elevation_mask_rad
    });
    let epochs: Vec<_> = source["epochs"]
        .as_array()
        .unwrap()
        .iter()
        .take(2)
        .enumerate()
        .map(|(i, row)| epoch(row, i + 1))
        .collect();
    let satellite_numbers: Vec<_> = (1..=RTKLIB_MAXSAT)
        .map(|sat| {
            let (system, prn) = rtklib_satellite_system(sat).unwrap();
            format!("{}{prn:02}", system.letter())
        })
        .collect();
    let doc = json!({
        "rtklib": source["rtklib"], "satelliteNumbers": satellite_numbers,
        "options": settings, "epochs": epochs
    });
    println!("{}", serde_json::to_string_pretty(&doc).unwrap());
}
