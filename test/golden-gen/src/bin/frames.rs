//! Frame and pass expectations for the stored epochs and stations.

use serde_json::{json, Value};
use sidereon::passes::{
    find_passes_for_satellite, look_angle_arc, GroundStation, PassFinderOptions, UtcInstant,
};
use sidereon::sgp4::{OpsMode, Satellite};
use sidereon::tle::TlePolicy;
use sidereon_core::astro::frames::nutation::{
    build_skyfield_nutation_matrix, skyfield_iau2000a_radians, skyfield_mean_obliquity_radians,
};
use sidereon_core::astro::frames::transforms::{
    gcrs_to_itrs_compute, geodetic_to_itrs, greenwich_apparent_sidereal_time_radians,
    greenwich_mean_sidereal_time_radians, itrs_to_gcrs_compute, itrs_to_geodetic_compute,
    teme_to_gcrs_compute, TemeStateKm,
};

fn bits(x: f64) -> String {
    format!("0x{:016x}", x.to_bits())
}

fn triple(v: &Value) -> [f64; 3] {
    [0, 1, 2].map(|i| from_hex(&v[i]))
}

fn vector((x, y, z): (f64, f64, f64)) -> Value {
    json!([x, y, z].map(bits))
}

fn frames(doc: &mut Value) {
    use sidereon_core::rinex::clock::{civil_to_gps_seconds, RinexClock};
    let clk = RinexClock::parse(include_str!(
        "../../../fixtures/clk/synthetic_rinex_clock.clk"
    ))
    .unwrap();
    let t = civil_to_gps_seconds(2026, 5, 13, 0, 0, 15.).unwrap();
    doc["g24ClockMid"] = bits(clk.clock_s_at_gps_seconds("G24", t).unwrap().unwrap()).into();
    let state = TemeStateKm {
        position_km: triple(&doc["sample"]["position_km_hex"]),
        velocity_km_s: triple(&doc["sample"]["velocity_km_s_hex"]),
    };
    let [x, y, z] = state.position_km;
    for row in doc["epochs"].as_array_mut().unwrap() {
        let ts = UtcInstant::from_unix_microseconds(row["unix_micros"].as_i64().unwrap())
            .try_time_scales()
            .unwrap();
        row["gmst_radians_hex"] = bits(greenwich_mean_sidereal_time_radians(&ts).unwrap()).into();
        row["gast_radians_hex"] =
            bits(greenwich_apparent_sidereal_time_radians(&ts).unwrap()).into();
        row["ut1_fraction_hex"] = bits(ts.ut1_fraction).into();
        row["ut1_jd_hex"] = bits(ts.jd_ut1).into();
        let (dpsi, deps) = skyfield_iau2000a_radians(ts.jd_tt).unwrap();
        row["nutation_dpsi_hex"] = bits(dpsi).into();
        row["nutation_deps_hex"] = bits(deps).into();
        let mean = skyfield_mean_obliquity_radians(ts.jd_tdb).unwrap();
        let matrix = build_skyfield_nutation_matrix(mean, mean + deps, dpsi).unwrap();
        row["nutation_matrix_hex"] = json!(matrix.map(|r| r.map(bits)));
        for (compat, key) in [(true, "skyfield"), (false, "direct")] {
            let (p, v) = teme_to_gcrs_compute(&state, &ts, compat).unwrap();
            row[format!("teme_to_gcrs_{key}")] = json!({
                "position_hex": vector(p), "velocity_hex": vector(v)
            });
            row[format!("gcrs_to_itrs_{key}_hex")] =
                vector(gcrs_to_itrs_compute(x, y, z, &ts, compat).unwrap());
        }
        row["itrs_to_gcrs_hex"] = vector(itrs_to_gcrs_compute(x, y, z, &ts).unwrap());
    }
    let [lat, lon, alt] = triple(&doc["geodetic_to_ecef"]["input_hex"]);
    doc["geodetic_to_ecef"]["ecef_km_hex"] = vector(geodetic_to_itrs(lat, lon, alt).unwrap());
    let [x, y, z] = triple(&doc["ecef_to_geodetic"]["input_km_hex"]);
    doc["ecef_to_geodetic"]["geodetic_hex"] = vector(itrs_to_geodetic_compute(x, y, z).unwrap());
}

fn station_and_satellite(doc: &Value, mode: OpsMode) -> (GroundStation, Satellite) {
    let site = &doc["station"];
    let station = GroundStation {
        latitude_deg: site["latitude_deg"].as_f64().unwrap(),
        longitude_deg: site["longitude_deg"].as_f64().unwrap(),
        altitude_m: site["altitude_m"].as_f64().unwrap(),
    };
    let (sat, _) = Satellite::from_tle_with_policy(
        doc["tle"]["line1"].as_str().unwrap(),
        doc["tle"]["line2"].as_str().unwrap(),
        mode,
        TlePolicy::Strict,
    )
    .unwrap();
    (station, sat)
}

fn topocentric(doc: &mut Value) {
    use sidereon_core::astro::anomaly::*;
    let solution = solve_kepler(0.75, 0.1).unwrap();
    let e = mean_to_eccentric(0.75, 0.1).unwrap();
    let nu = mean_to_true(0.75, 0.1).unwrap();
    let other = true_to_eccentric(1.25, 0.1).unwrap();
    doc["anomaly"] = json!({
        "solved": bits(solution.anomaly), "iterations": solution.iterations, "eccentric": bits(e),
        "mean": bits(eccentric_to_mean(e, 0.1).unwrap()), "nu": bits(nu),
        "fromTrue": bits(true_to_mean(nu, 0.1).unwrap()),
        "fromEccentric": bits(eccentric_to_true(e, 0.1).unwrap()),
        "other": bits(other), "otherTrue": bits(eccentric_to_true(other, 0.1).unwrap())
    });
    let (iss, _) = Satellite::from_tle_with_policy(
        "1 25544U 98067A   26168.18949189  .00009113  00000+0  17172-3 0  9996",
        "2 25544  51.6332 300.0813 0004737 195.1146 164.9702 15.49273435571752",
        OpsMode::Improved,
        TlePolicy::Strict,
    )
    .unwrap();
    let queries: Vec<_> = (0..8)
        .map(|minute| {
            UtcInstant::from_unix_microseconds(1_781_668_800_000_000 + minute * 60_000_000)
        })
        .collect();
    let track = sidereon::passes::ground_track(&iss, &queries).unwrap();
    doc["issTrack"] = json!(track
        .iter()
        .map(|p| [
            bits(p.lat_rad.to_degrees()),
            bits(p.lon_rad.to_degrees()),
            bits(p.height_m / 1000.)
        ])
        .collect::<Vec<_>>());
    let (station, sat) = station_and_satellite(doc, OpsMode::Improved);
    let rows = doc["epochs"].as_array_mut().unwrap();
    let epochs = rows
        .iter()
        .map(|r| UtcInstant::from_unix_microseconds(r["unix_microseconds"].as_i64().unwrap()))
        .collect::<Vec<_>>();
    for (row, look) in rows
        .iter_mut()
        .zip(look_angle_arc(&sat, station, &epochs).unwrap())
    {
        for (key, value) in [
            ("azimuth_deg", look.azimuth_deg),
            ("elevation_deg", look.elevation_deg),
            ("range_km", look.range_km),
        ] {
            row[key] = value.into();
            row[format!("{key}_hex")] = bits(value).into();
        }
    }
}

fn passes(doc: &mut Value) {
    let (station, sat) = station_and_satellite(doc, OpsMode::Afspc);
    let instant =
        |key: &str| UtcInstant::from_unix_microseconds(doc["window"][key].as_i64().unwrap());
    let start = instant("start_unix_us");
    let end = instant("end_unix_us");
    let evaluate = |options| {
        find_passes_for_satellite(&sat, station, start, end, options)
            .unwrap()
            .iter()
            .map(|p| {
                json!({
                    "aos_unix_us": p.aos.unix_microseconds(),
                    "los_unix_us": p.los.unix_microseconds(),
                    "culmination_unix_us": p.culmination.unix_microseconds(),
                    "max_elevation_deg": p.max_elevation_deg,
                    "max_elevation_deg_hex": bits(p.max_elevation_deg)
                })
            })
            .collect::<Vec<_>>()
    };
    let mut options = PassFinderOptions::default();
    doc["default_passes"] = json!(evaluate(options));
    options.elevation_mask_deg = doc["options"]["elevation_mask_deg"].as_f64().unwrap();
    options.coarse_step_seconds = doc["options"]["coarse_step_seconds"].as_f64().unwrap();
    options.time_tolerance_seconds = doc["options"]["time_tolerance_seconds"].as_f64().unwrap();
    doc["passes"] = json!(evaluate(options));
}

fn main() {
    let name = std::env::args().nth(1).unwrap();
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../fixtures")
        .join(format!("{name}.json"));
    let mut doc = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    match name.as_str() {
        "frames_time" => frames(&mut doc),
        "conjunction" => covariance(&mut doc),
        "events_bodies_dop" => geometry(&mut doc, path.parent().unwrap()),
        "sp3_bodies" => {
            bodies(&mut doc);
            irregular_samples(&mut doc, path.parent().unwrap());
            prediction_clocks(&mut doc, path.parent().unwrap());
        }
        "pass_finder" => passes(&mut doc),
        "sgp4_topocentric" => topocentric(&mut doc),
        _ => panic!("unexpected fixture"),
    }
    print!("{}", serde_json::to_string_pretty(&doc).unwrap());
}

fn from_hex(value: &Value) -> f64 {
    f64::from_bits(
        u64::from_str_radix(value.as_str().unwrap().trim_start_matches("0x"), 16).unwrap(),
    )
}

fn bodies(doc: &mut Value) {
    for row in doc["bodies"].as_array_mut().unwrap() {
        let ts = UtcInstant::from_unix_microseconds(row["unix_micros"].as_i64().unwrap())
            .try_time_scales()
            .unwrap();
        let sm = sidereon_core::astro::bodies::sun_moon_ecef(&ts).unwrap();
        row["sun_ecef_m_hex"] = json!(sm.sun.map(bits));
        row["moon_ecef_m_hex"] = json!(sm.moon.map(bits));
    }
    let sp3 = sidereon::load_sp3(doc["to_sp3_string"].as_str().unwrap().as_bytes()).unwrap();
    let queries = doc["query_j2000_seconds_hex"]
        .as_array()
        .unwrap()
        .iter()
        .map(from_hex)
        .collect::<Vec<_>>();
    for entry in doc["interpolation"].as_array_mut().unwrap() {
        let sat = entry["satellite"].as_str().unwrap().parse().unwrap();
        for (row, &epoch) in entry["states"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .zip(&queries)
        {
            let state = sp3.position_at_j2000_seconds(sat, epoch).unwrap();
            row["position_m_hex"] = json!(state.position.as_array().map(bits));
            row["clock_s_hex"] = json!(state.clock_s.map(bits));
        }
    }
}

fn prediction_clocks(doc: &mut Value, fixtures: &std::path::Path) {
    use sidereon_core::ephemeris::{PreciseEphemerisSamples, StencilExtent};
    use sidereon_core::observables::{
        predict_ranges, ObservableEphemerisSource, PredictOptions, RangePrediction,
        RangePredictionRequest,
    };
    let read =
        |name: &str| sidereon::load_sp3(&std::fs::read(fixtures.join(name)).unwrap()).unwrap();
    let gbm = read("sp3/GBM0MGXRAP_20201770000_01D_05M_ORB_120epoch.sp3");
    let extent = StencilExtent::for_sp3(&gbm).unwrap();
    doc["fiveMinuteStencil"] = json!({"beforeS":extent.before_s(), "afterS":extent.after_s()});
    let sp3 = read("GRG0MGXFIN_20201760000_01D_15M_ORB.SP3");
    let samples = PreciseEphemerisSamples::from_samples(sp3.precise_ephemeris_samples()).unwrap();
    let epochs = sp3.epochs_j2000_seconds();
    let mut requests = Vec::new();
    for i in (3..epochs.len() - 3).step_by(8) {
        for t in [epochs[i], (epochs[i] + epochs[i + 1]) * 0.5] {
            for receiver in [
                [4027894., 307046., 4919474.],
                [1130000., -4830000., 3994000.],
            ] {
                for &sat in sp3
                    .satellites()
                    .iter()
                    .filter(|s| s.to_string().starts_with('G'))
                    .take(3)
                {
                    requests.push(RangePredictionRequest::new(sat, receiver, t));
                }
            }
        }
    }
    let clocks = |source: &dyn ObservableEphemerisSource, options| {
        let mut results = vec![
            RangePrediction {
                geometric_range_m: 0.0,
                sat_clock_s: None,
                transmit_time_j2000_s: 0.0,
                sat_pos_ecef_m: [0.0; 3],
            };
            requests.len()
        ];
        predict_ranges(source, &requests, options, &mut results).unwrap();
        results
            .iter()
            .map(|r| r.sat_clock_s.map(bits))
            .collect::<Vec<_>>()
    };
    let mut direct = PredictOptions::default();
    direct.light_time = false;
    direct.sagnac = false;
    let mut sagnac = PredictOptions::default();
    sagnac.sagnac = true;
    doc["predictionClocks"] = json!([PredictOptions::default(), direct, sagnac]
        .map(|opts| { json!({"parsed": clocks(&sp3, opts), "samples": clocks(&samples, opts)}) }));
}

fn irregular_samples(doc: &mut Value, fixtures: &std::path::Path) {
    use sidereon_core::ephemeris::{PreciseEphemerisSamples, Sp3InterpolationOptions};
    use sidereon_core::observables::observable_states_at_shared_j2000_s;
    let file = fixtures.join("GRG0MGXFIN_20201760000_01D_15M_ORB.SP3");
    let text = std::fs::read_to_string(file).unwrap();
    let mut gap = false;
    let lines: Vec<_> = text
        .lines()
        .filter(|line| {
            if line.starts_with("*  2020  6 24  7 30") {
                gap = true;
            } else if line.starts_with("*  2020  6 24 10 15") {
                gap = false;
            }
            !(gap && line.starts_with("PG01"))
        })
        .collect();
    let sp3 = sidereon::load_sp3(lines.join("\n").as_bytes()).unwrap();
    let source = PreciseEphemerisSamples::from_samples(sp3.precise_ephemeris_samples())
        .unwrap()
        .with_interpolation_options(Sp3InterpolationOptions::new(13.0).unwrap());
    let result =
        observable_states_at_shared_j2000_s(&source, &["G01".parse().unwrap()], 646_260_300.);
    result.element_results[0].as_ref().unwrap();
    doc["irregular"] = json!({
        "position": result.positions_ecef_m[0].map(bits),
        "clock": result.clocks_s[0].map(bits)
    });
}

fn covariance(doc: &mut Value) {
    use sidereon_core::astro::conjunction::{
        collision_probability, encounter_frame, encounter_plane_covariance, ConjunctionState,
        PcMethod,
    };
    use sidereon_core::astro::covariance::{
        eci_to_rtn_covariance6, interpolate_covariance_psd, rtn_to_eci, rtn_to_eci_covariance6,
        Covariance6,
    };
    use sidereon_core::astro::state::CartesianState;
    use sidereon_core::error_metrics::{metrics_from_enu_covariance_m2, vertical_radius_at};
    let state = |entry: &Value| ConjunctionState {
        position_km: triple(&entry["position_km_hex"]),
        velocity_km_s: triple(&entry["velocity_km_s_hex"]),
        covariance_km2: [0, 1, 2].map(|i| triple(&entry["covariance_km2_hex"][i])),
    };
    let obj1 = state(&doc["object1"]);
    let obj2 = state(&doc["object2"]);
    let frame = encounter_frame(
        obj1.position_km,
        obj1.velocity_km_s,
        obj2.position_km,
        obj2.velocity_km_s,
    )
    .unwrap();
    doc["frame"] = json!({
        "x_hat_hex": frame.x_hat.map(bits),
        "y_hat_hex": frame.y_hat.map(bits),
        "z_hat_hex": frame.z_hat.map(bits),
        "relative_position_km_hex": frame.relative_position_km.map(bits),
        "relative_velocity_km_s_hex": frame.relative_velocity_km_s.map(bits),
        "miss_km_hex": bits(frame.miss_km),
        "relative_speed_km_s_hex": bits(frame.relative_speed_km_s),
    });
    let combined = [0, 1, 2].map(|i| triple(&doc["combined_covariance_km2_hex"][i]));
    let projected = encounter_plane_covariance(&frame, &combined).unwrap();
    doc["encounter_plane_covariance_hex"] = json!(projected.map(|row| row.map(bits)));
    let hbr = from_hex(&doc["hard_body_radius_km_hex"]);
    for entry in doc["collision_probability"].as_array_mut().unwrap() {
        let method = match entry["method"].as_str().unwrap() {
            "FOSTER_EQUAL_AREA" => PcMethod::FosterEqualArea,
            "FOSTER_NUMERICAL" => PcMethod::FosterNumerical,
            "ALFANO_2005" => PcMethod::Alfano2005,
            other => panic!("unexpected PcMethod: {other}"),
        };
        let pc = collision_probability(&obj1, &obj2, hbr, method).unwrap();
        entry["pc_hex"] = bits(pc.pc).into();
        entry["miss_km_hex"] = bits(pc.miss_km).into();
        entry["relative_speed_km_s_hex"] = bits(pc.relative_speed_km_s).into();
        entry["sigma_x_km_hex"] = bits(pc.sigma_x_km).into();
        entry["sigma_z_km_hex"] = bits(pc.sigma_z_km).into();
    }
    let r = &mut doc["rtn"];
    let cov = [0, 1, 2].map(|i| triple(&r["covariance_rtn_hex"][i]));
    let eci = rtn_to_eci(
        &cov,
        triple(&r["position_km_hex"]),
        triple(&r["velocity_km_s_hex"]),
    )
    .unwrap();
    r["covariance_eci_hex"] = json!(eci.map(|row| row.map(bits)));
    let s = CartesianState::new(0., [7000., 1000., 2000.], [-1., 7.2, 2.]);
    let a = Covariance6::from_diagonal([1., 4., 9., 16., 25., 36.]).unwrap();
    let b = Covariance6::from_diagonal([4., 9., 16., 25., 36., 49.]).unwrap();
    let flat = |p: Covariance6| {
        p.as_matrix()
            .iter()
            .flatten()
            .copied()
            .map(bits)
            .collect::<Vec<_>>()
    };
    doc["covariance6"] = json!({
        "toEci": flat(rtn_to_eci_covariance6(&a, &s).unwrap()),
        "toRtn": flat(eci_to_rtn_covariance6(&a, &s).unwrap()),
        "mid": flat(interpolate_covariance_psd(&a, &b, 0.5).unwrap())
    });
    let v = 3.25 * 3.25;
    let metrics = metrics_from_enu_covariance_m2([[v, 0., 0.], [0., v, 0.], [0., 0., v]]).unwrap();
    doc["circular"] = json!({
        "orientationRad": bits(metrics.ellipse.orientation_rad),
        "cep": bits(metrics.cep_m.radius_m), "r95": bits(metrics.r95_m.radius_m),
        "drms": bits(metrics.drms_m), "twoDrms": bits(metrics.two_drms_m),
        "sep": bits(metrics.sep_m.radius_m), "vep": bits(metrics.vep_m),
        "vertical": bits(vertical_radius_at(v, 0.5).unwrap())
    });
}

fn geometry(doc: &mut Value, fixtures: &std::path::Path) {
    use sidereon_core::geoid::{Egm2008GridSpacing, Egm2008RasterWindow, GeoidGrid};
    use sidereon_core::geometry::{
        dop, dop_at_epoch, line_of_sight_from_az_el_deg, Dop, DopOptions, LineOfSight,
        Wgs84Geodetic,
    };
    let values = |d: Dop| {
        json!({
            "gdop": bits(d.gdop), "pdop": bits(d.pdop), "hdop": bits(d.hdop),
            "vdop": bits(d.vdop), "tdop": bits(d.tdop)
        })
    };
    let c = &mut doc["dop"];
    let site = &c["receiver"];
    let rx = Wgs84Geodetic::new(
        from_hex(&site["lat_rad_hex"]),
        from_hex(&site["lon_rad_hex"]),
        from_hex(&site["height_m_hex"]),
    )
    .unwrap();
    let rows = c["line_of_sight_hex"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            let [x, y, z] = triple(r);
            LineOfSight::new(x, y, z)
        })
        .collect::<Vec<_>>();
    let weights = c["weights_hex"]
        .as_array()
        .unwrap()
        .iter()
        .map(from_hex)
        .collect::<Vec<_>>();
    let result = values(dop(&rows, &weights, rx).unwrap());
    for (key, value) in result.as_object().unwrap() {
        c[format!("{key}_hex")] = value.clone();
    }
    let site = Wgs84Geodetic::new(0., 0., 0.).unwrap();
    let el = 35.264389682754654;
    let sight = [(45., el), (225., el), (135., -el), (315., -el)]
        .map(|(a, e)| line_of_sight_from_az_el_deg(a, e, site).unwrap());
    doc["symmetric"] = values(dop(&sight, &[1.; 4], site).unwrap());
    let trace: Value =
        serde_json::from_slice(&std::fs::read(fixtures.join("spp_trace_L2_tropo.json")).unwrap())
            .unwrap();
    let station = triple(&trace["fixture"]["final_solution"]["truth_x"]);
    let sp3 = sidereon::load_sp3(
        &std::fs::read(fixtures.join("sp3/GRG0MGXFIN_20201760000_01D_15M_ORB.SP3")).unwrap(),
    )
    .unwrap();
    let mut options = DopOptions::default();
    options.visibility.elevation_mask_deg = 5.;
    options.visibility.systems = Some([sidereon_core::GnssSystem::Gps].into_iter().collect());
    let epoch = (2459024.5 - 2451545.0) * 86400.0 + 43200.;
    doc["first"] = values(
        dop_at_epoch(&sp3, sp3.satellites(), None, station, epoch, &options)
            .unwrap()
            .dop,
    );
    let window =
        Egm2008RasterWindow::new(Egm2008GridSpacing::TwoPointFiveMinute, 37., -123., 25, 25)
            .unwrap();
    let grid = GeoidGrid::from_egm2008_raster_window(
        &std::fs::read(fixtures.join("geoid/egm2008_25_norcal_crop.bin")).unwrap(),
        window,
    )
    .unwrap();
    doc["egm2008"] = json!([(37.7749, -122.4194), (37.5, -122.75), (37.875, -122.125)]
        .map(|(lat, lon)| bits(grid.undulation_deg(lat, lon))));
}
