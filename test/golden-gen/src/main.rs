//! Core scenario inputs and expected values.
//!
//! Each section specifies the inputs and expected output of one API scenario.
//! Floating-point values use hexadecimal IEEE-754 binary64 bit patterns;
//! comparisons against those values require exact bits, without a tolerance.
//! `coreRev` identifies the core source revision. The static
//! reference-station section records its elevation-weighting convention.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::str::FromStr;

use serde_json::{json, Value};

use sidereon_core::astro::time::civil::j2000_seconds;
use sidereon_core::atmosphere::troposphere::Met;
use sidereon_core::bias::BiasSet;
use sidereon_core::constants::C_M_S;
use sidereon_core::ephemeris::MmapPreciseEphemerisInterpolant;
use sidereon_core::ephemeris::{BroadcastEphemeris, Sp3};
use sidereon_core::fusion as core_fusion;
use sidereon_core::inertial as core_inertial;
use sidereon_core::observables::{
    emission_media_batch_at_j2000_s, predict, EmissionMediaBatch, EmissionMediaBatchOptions,
    ObservableTroposphereCorrection, PredictOptions,
};
use sidereon_core::positioning::{
    solve_static, solve_with_doppler_velocity_with_options, Corrections, DopplerEarthRotation,
    DopplerObservation, DopplerVelocityOptions, EphemerisSource, KlobucharCoeffs, Observation,
    PseudorangeCode, QzssClock, SolveInputs, SolvePolicy, StaticEpoch, StaticSolveOptions,
    SurfaceMet, TroposphereModel,
};
use sidereon_core::ppp_corrections::CivilDateTime;
use sidereon_core::precise_positioning::{
    FixedAmbiguityOptions, FixedSolveConfig, FloatEpoch, FloatObservation, FloatSolveConfig,
    FloatSolveOptions, FloatState, MeasurementWeights, RangeCorrections, TropoMapping,
    TroposphereOptions,
};
use sidereon_core::quality::{raim_for_solution, RaimOptions, SolutionValidationOptions};
use sidereon_core::rinex::qc::RepairOptions;
use sidereon_core::velocity::{
    range_rate_to_doppler, solve as solve_velocity, VelocityObservable, VelocityObservation,
    VelocitySolveOptions,
};
use sidereon_core::{GnssSatelliteId, GnssSystem};

const OMEGA_E: f64 = 7.2921151467e-5;
const F_L1_HZ: f64 = 1_575_420_000.0;
const GRG_SP3: &str = "GRG0MGXFIN_20201760000_01D_15M_ORB.SP3";
const DAY_SP3: &str = "sp3/made_up_day_20201770000_01D_05M.sp3";

fn fixture_path(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../fixtures")
        .join(rel)
}

fn fixture_bytes(rel: &str) -> Vec<u8> {
    std::fs::read(fixture_path(rel)).unwrap_or_else(|e| panic!("read fixture {rel}: {e}"))
}

fn fixture_text(rel: &str) -> String {
    String::from_utf8(fixture_bytes(rel)).expect("fixture is UTF-8")
}

fn hex(value: f64) -> String {
    format!("0x{:016x}", value.to_bits())
}

fn hexes(values: &[f64]) -> Vec<String> {
    values.iter().copied().map(hex).collect()
}

fn from_hex(text: &str) -> f64 {
    f64::from_bits(u64::from_str_radix(text.trim_start_matches("0x"), 16).expect("hex bits"))
}

fn mat3(matrix: &[[f64; 3]; 3]) -> Vec<String> {
    matrix.iter().flatten().copied().map(hex).collect()
}

fn mat4(matrix: &[[f64; 4]; 4]) -> Vec<String> {
    matrix.iter().flatten().copied().map(hex).collect()
}

fn load_sp3(rel: &str) -> Sp3 {
    sidereon::load_sp3(&fixture_bytes(rel)).expect("parse SP3 fixture")
}

/// WGS84 geodetic (degrees, metres) to ECEF metres, as the tests' helper forms it.
fn geodetic_to_ecef(lat_deg: f64, lon_deg: f64, h_m: f64) -> [f64; 3] {
    let a = 6_378_137.0;
    let f = 1.0 / 298.257_223_563;
    let e2 = f * (2.0 - f);
    let lat = lat_deg * std::f64::consts::PI / 180.0;
    let lon = lon_deg * std::f64::consts::PI / 180.0;
    let n = a / (1.0 - e2 * lat.sin() * lat.sin()).sqrt();
    [
        (n + h_m) * lat.cos() * lon.cos(),
        (n + h_m) * lat.cos() * lon.sin(),
        (n * (1.0 - e2) + h_m) * lat.sin(),
    ]
}

fn norm3(v: [f64; 3]) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

/// Synthetic code pseudoranges from an SP3 product: the Earth-rotated light-time
/// range to each satellite of `systems` above `min_elevation_deg`, plus
/// `c (dtr - dts)` with `dts` the product clock carrying the RTKLIB `peph2pos`
/// relativistic term `-2 r.v / c^2` (the velocity the difference of the product
/// positions 1 ms apart), which the positioning model applies to a precise clock.
fn synth_sp3(
    sp3: &Sp3,
    t_rx: f64,
    rx: [f64; 3],
    rx_clock_s: f64,
    min_elevation_deg: f64,
    systems: &[GnssSystem],
) -> Vec<(GnssSatelliteId, f64)> {
    let rx_radius = norm3(rx);
    let up = [rx[0] / rx_radius, rx[1] / rx_radius, rx[2] / rx_radius];
    let mut out = Vec::new();
    for sat in sp3.satellites().iter().copied() {
        if !systems.contains(&sat.system) {
            continue;
        }
        let mut dt_flight = 0.075;
        let mut placed = None;
        for _ in 0..4 {
            let t_tx = t_rx - dt_flight;
            let Ok(state) = sp3.position_at_j2000_seconds(sat, t_tx) else {
                placed = None;
                break;
            };
            let Some(dt_sat) = state.clock_s else {
                placed = None;
                break;
            };
            let raw = state.position.as_array();
            if !raw[0].is_finite() || !dt_sat.is_finite() {
                placed = None;
                break;
            }
            let theta = OMEGA_E * dt_flight;
            let p = [
                raw[0] * theta.cos() + raw[1] * theta.sin(),
                -raw[0] * theta.sin() + raw[1] * theta.cos(),
                raw[2],
            ];
            let range = norm3([p[0] - rx[0], p[1] - rx[1], p[2] - rx[2]]);
            placed = Some((t_tx, raw, p, range, dt_sat));
            dt_flight = range / C_M_S;
        }
        let Some((t_tx, raw, p, range, dt_sat)) = placed else {
            continue;
        };
        let Ok(later) = sp3.position_at_j2000_seconds(sat, t_tx + 1.0e-3) else {
            continue;
        };
        let raw_later = later.position.as_array();
        let v = [
            (raw_later[0] - raw[0]) / 1.0e-3,
            (raw_later[1] - raw[1]) / 1.0e-3,
            (raw_later[2] - raw[2]) / 1.0e-3,
        ];
        let relativity_s = -2.0 * (raw[0] * v[0] + raw[1] * v[1] + raw[2] * v[2]) / C_M_S / C_M_S;
        let los = [p[0] - rx[0], p[1] - rx[1], p[2] - rx[2]];
        let el_deg = ((los[0] * up[0] + los[1] * up[1] + los[2] * up[2]) / range)
            .asin()
            .to_degrees();
        if el_deg < min_elevation_deg {
            continue;
        }
        out.push((sat, range + C_M_S * (rx_clock_s - (dt_sat + relativity_s))));
    }
    out
}

fn observations_json(observations: &[(GnssSatelliteId, f64)]) -> Value {
    Value::Array(
        observations
            .iter()
            .map(|(sat, pr)| json!({ "satelliteId": sat.to_string(), "pseudorangeM": hex(*pr) }))
            .collect(),
    )
}

/// The core `SolveInputs` the binding builds from an SPP request that sets only
/// the given fields: no corrections, zero Klobuchar coefficients, default
/// surface meteorology, no GLONASS channels, no robust loop, single-frequency code.
fn solve_inputs(
    observations: &[(GnssSatelliteId, f64)],
    t_rx: f64,
    second_of_day: f64,
    day_of_year: f64,
    initial_guess: [f64; 4],
) -> SolveInputs {
    SolveInputs {
        observations: observations
            .iter()
            .map(|(sat, pr)| Observation {
                satellite_id: *sat,
                pseudorange_m: *pr,
            })
            .collect(),
        t_rx_j2000_s: t_rx,
        t_rx_second_of_day_s: second_of_day,
        day_of_year,
        initial_guess,
        corrections: Corrections::NONE,
        klobuchar: KlobucharCoeffs {
            alpha: [0.0; 4],
            beta: [0.0; 4],
        },
        beidou_klobuchar: None,
        galileo_nequick: None,
        sbas_iono: None,
        glonass_channels: BTreeMap::new(),
        met: SurfaceMet::default(),
        troposphere_model: TroposphereModel::Rtklib,
        robust: None,
        pseudorange_code: PseudorangeCode::SingleFrequency,
        qzss_clock: QzssClock::Gps,
    }
}

fn default_policy() -> SolvePolicy {
    SolvePolicy {
        validation: SolutionValidationOptions::default(),
        coarse_search_seeds: None,
    }
}

/// The velocity golden scenario of sidereon-core's velocity module test: range
/// rates predicted for a receiver moving at (12, -7, 3) m/s with a 1 ns/s clock
/// drift over the SP3 product, and the range-rate and Doppler solutions.
fn velocity_section() -> (Value, Vec<(GnssSatelliteId, f64)>) {
    const T_RX: f64 = 646_272_000.0;
    const RECEIVER: [f64; 3] = [4_500_000.0, 500_000.0, 4_500_000.0];
    const V_TRUE: [f64; 3] = [12.0, -7.0, 3.0];
    const DRIFT_TRUE: f64 = 1.0e-9;
    let sp3 = load_sp3(GRG_SP3);
    let mut planning = PredictOptions::default();
    planning.light_time = false;
    let sats: Vec<GnssSatelliteId> = sp3
        .satellites()
        .iter()
        .copied()
        .filter(|sat| sat.system == GnssSystem::Gps)
        .filter(|sat| {
            predict(&sp3, *sat, RECEIVER, T_RX, planning)
                .map(|obs| obs.elevation_deg >= 5.0)
                .unwrap_or(false)
        })
        .collect();
    let range_rates: Vec<(GnssSatelliteId, f64)> = sats
        .iter()
        .map(|&sat| {
            let obs = predict(&sp3, sat, RECEIVER, T_RX, PredictOptions::default())
                .expect("predict synthetic observation");
            let e_dot = obs.los_unit[0] * V_TRUE[0]
                + obs.los_unit[1] * V_TRUE[1]
                + obs.los_unit[2] * V_TRUE[2];
            (sat, obs.range_rate_m_s - e_dot + C_M_S * DRIFT_TRUE)
        })
        .collect();
    let rr_obs: Vec<VelocityObservation> = range_rates
        .iter()
        .map(|&(sat, value)| VelocityObservation {
            satellite_id: sat,
            value,
            carrier_hz: F_L1_HZ,
            sat_clock_drift_s_s: 0.0,
        })
        .collect();
    let rr = solve_velocity(
        &sp3,
        &rr_obs,
        RECEIVER,
        T_RX,
        VelocitySolveOptions::default(),
    )
    .expect("range-rate solve");
    let dop_obs: Vec<VelocityObservation> = rr_obs
        .iter()
        .enumerate()
        .map(|(idx, obs)| {
            let channel = (idx % 14) as i8 - 7;
            let carrier_hz = sidereon_core::frequencies::rinex_band_frequency_hz(
                GnssSystem::Glonass,
                '1',
                Some(channel),
            )
            .expect("GLONASS G1 channel carrier");
            VelocityObservation {
                satellite_id: obs.satellite_id,
                value: range_rate_to_doppler(obs.value, carrier_hz).expect("rr to doppler"),
                carrier_hz,
                sat_clock_drift_s_s: 0.0,
            }
        })
        .collect();
    let mut dop_options = VelocitySolveOptions::default();
    dop_options.observable = VelocityObservable::Doppler;
    let dop = solve_velocity(&sp3, &dop_obs, RECEIVER, T_RX, dop_options).expect("doppler solve");
    let section = json!({
        "tRxJ2000S": hex(T_RX),
        "receiverEcefM": hexes(&RECEIVER),
        "rangeRates": range_rates
            .iter()
            .map(|(sat, value)| json!([sat.to_string(), hex(*value)]))
            .collect::<Vec<_>>(),
        "rangeRate": {
            "usedSats": rr.used_sats.iter().map(ToString::to_string).collect::<Vec<_>>(),
            "velocityMS": hexes(&rr.velocity_m_s),
            "stateCovariance": mat4(&rr.state_covariance),
            "speedMS": hex(rr.speed_m_s),
            "clockDriftSS": hex(rr.clock_drift_s_s),
            "residualsMS": rr.residuals_m_s.iter().map(|(_, r)| hex(*r)).collect::<Vec<_>>(),
        },
        "doppler": {
            "values": dop_obs.iter().map(|o| hex(o.value)).collect::<Vec<_>>(),
            "carriersHz": dop_obs.iter().map(|o| hex(o.carrier_hz)).collect::<Vec<_>>(),
            "velocityMS": hexes(&dop.velocity_m_s),
            "stateCovariance": mat4(&dop.state_covariance),
            "speedMS": hex(dop.speed_m_s),
            "clockDriftSS": hex(dop.clock_drift_s_s),
        },
    });
    (section, range_rates)
}

/// `solveSppWithDopplerVelocity` over synthetic pseudoranges and the velocity
/// scenario's range rates converted to L1 Doppler.
fn spp_doppler_section(range_rates: &[(GnssSatelliteId, f64)]) -> Value {
    let sp3 = load_sp3(GRG_SP3);
    let receiver = [4_500_000.0, 500_000.0, 4_500_000.0];
    let t_rx = 646_272_000.0;
    let observations = synth_sp3(&sp3, t_rx, receiver, 0.0, 10.0, &[GnssSystem::Gps]);
    let inputs = solve_inputs(
        &observations,
        t_rx,
        43200.0,
        176.0,
        [receiver[0], receiver[1], receiver[2], 0.0],
    );
    let doppler: Vec<DopplerObservation> = range_rates
        .iter()
        .map(|&(sat, rr)| DopplerObservation {
            satellite_id: sat,
            doppler_hz: -(rr * F_L1_HZ) / C_M_S,
            carrier_hz: F_L1_HZ,
            sat_clock_drift_s_s: 0.0,
        })
        .collect();
    let fused = solve_with_doppler_velocity_with_options(
        &sp3,
        &inputs,
        &doppler,
        true,
        DopplerVelocityOptions::default().with_earth_rotation(DopplerEarthRotation::RtklibResdop),
    )
    .expect("fused solve");
    let velocity = fused.velocity.expect("velocity solved");
    json!({
        "tRxJ2000S": hex(t_rx),
        "receiverEcefM": hexes(&receiver),
        "observations": observations_json(&observations),
        "doppler": doppler
            .iter()
            .map(|d| json!({ "satelliteId": d.satellite_id.to_string(), "dopplerHz": hex(d.doppler_hz), "carrierHz": hex(d.carrier_hz) }))
            .collect::<Vec<_>>(),
        "receiver": {
            "rxClockDriftSS": hex(fused.receiver.rx_clock_drift_s_s.expect("fused clock drift")),
            "positionM": hexes(&fused.receiver.position.as_array()),
            "positionCovarianceEcefM2": mat3(&fused.receiver.position_covariance.ecef_m2),
        },
        "velocity": {
            "velocityMS": hexes(&velocity.velocity_m_s),
            "speedMS": hex(velocity.speed_m_s),
            "clockDriftSS": hex(velocity.clock_drift_s_s),
            "stateCovariance": mat4(&velocity.state_covariance),
        },
    })
}

/// The static positioning test's four-epoch solve at a mid-latitude receiver.
fn static_section() -> Value {
    let sp3 = load_sp3(GRG_SP3);
    let rx = geodetic_to_ecef(48.0, 11.0, 600.0);
    let epochs = sp3.epochs_j2000_seconds();
    let indices = [40usize, 44, 48, 52];
    let per_epoch: Vec<(f64, Vec<(GnssSatelliteId, f64)>)> = indices
        .iter()
        .map(|&index| {
            let t = epochs[index];
            (t, synth_sp3(&sp3, t, rx, 0.0, 10.0, &[GnssSystem::Gps]))
        })
        .collect();
    let static_epochs: Vec<StaticEpoch> = per_epoch
        .iter()
        .map(|(t, observations)| {
            StaticEpoch::from_solve_inputs(solve_inputs(
                observations,
                *t,
                43200.0,
                176.0,
                [rx[0], rx[1], rx[2], 0.0],
            ))
        })
        .collect();
    let mut options = StaticSolveOptions::default();
    options.initial_position_m = rx;
    options.with_geodetic = true;
    options.robust = None;
    let solution = solve_static(&sp3, &static_epochs, options).expect("static solve");
    let geodetic = solution.geodetic.expect("geodetic requested");
    json!({
        "receiverEcefM": hexes(&rx),
        "epochs": per_epoch
            .iter()
            .map(|(t, observations)| json!({ "tRxJ2000S": hex(*t), "observations": observations_json(observations) }))
            .collect::<Vec<_>>(),
        "positionM": hexes(&solution.position.as_array()),
        "geodetic": hexes(&[geodetic.lat_rad, geodetic.lon_rad, geodetic.height_m]),
        "residualRmsM": hex(solution.residual_rms_m()),
        "stateParameterCount": solution.covariance.state_m2.len(),
        "positionCovarianceEcefM2": mat3(&solution.covariance.position_ecef_m2),
        "positionCovarianceEnuM2": mat3(&solution.covariance.position_enu_m2),
        "usedSatCounts": solution.used_sats.iter().map(Vec::len).collect::<Vec<_>>(),
        "residualCount": solution.residuals_m.len(),
        "perEpochClockCount": solution.per_epoch_clock.len(),
        "metadata": {
            "iterations": solution.metadata.iterations,
            "converged": solution.metadata.converged,
            "status": format!("{:?}", solution.metadata.status),
            "outerIterations": solution.metadata.outer_iterations,
            "finalRobustScaleM": solution.metadata.final_robust_scale_m,
            "usedMeasurements": solution.metadata.used_measurements,
            "nParameters": solution.metadata.n_parameters,
            "redundancy": solution.metadata.redundancy,
        },
    })
}

/// The SPP solve over the committed L0 trace inputs (no ionosphere, no
/// troposphere). The trace's own solution leaves out the precise-clock
/// relativistic term, which positioning applies, so the engine's solve with
/// the term is the reference for the binding.
fn spp_trace_section() -> Value {
    let doc: Value =
        serde_json::from_str(&fixture_text("spp_trace_L0_minimal.json")).expect("trace JSON");
    let fx = &doc["fixture"];
    let inp = &fx["inputs"];
    let sp3 = load_sp3(inp["sp3_file"].as_str().expect("sp3 file"));
    let observations: Vec<(GnssSatelliteId, f64)> = inp["observations"]
        .as_array()
        .expect("observations")
        .iter()
        .map(|o| {
            (
                GnssSatelliteId::from_str(o["sat_id"].as_str().expect("sat")).expect("token"),
                from_hex(o["p_meas_m"].as_str().expect("p")),
            )
        })
        .collect();
    let x0: Vec<f64> = fx["frozen"]["initial_guess_x0"]
        .as_array()
        .expect("x0")
        .iter()
        .map(|v| from_hex(v.as_str().expect("hex")))
        .collect();
    let four = |key: &str| -> [f64; 4] {
        let v: Vec<f64> = inp[key]
            .as_array()
            .expect("coefficients")
            .iter()
            .map(|v| from_hex(v.as_str().expect("hex")))
            .collect();
        [v[0], v[1], v[2], v[3]]
    };
    let mut inputs = solve_inputs(
        &observations,
        from_hex(inp["t_rx_j2000_s"].as_str().expect("t")),
        from_hex(inp["t_rx_sod_s"].as_str().expect("sod")),
        from_hex(inp["doy"].as_str().expect("doy")),
        [x0[0], x0[1], x0[2], x0[3]],
    );
    inputs.klobuchar = KlobucharCoeffs {
        alpha: four("klobuchar_alpha"),
        beta: four("klobuchar_beta"),
    };
    inputs.met = SurfaceMet {
        pressure_hpa: from_hex(inp["met"]["pressure_hpa"].as_str().expect("p")),
        temperature_k: from_hex(inp["met"]["temperature_k"].as_str().expect("t")),
        relative_humidity: from_hex(inp["met"]["relative_humidity"].as_str().expect("h")),
    };
    let solution = sidereon::solve_spp(
        &sp3 as &dyn EphemerisSource,
        &inputs,
        true,
        default_policy(),
    )
    .expect("trace SPP solve");
    let m = &solution.metadata;
    json!({
        "positionM": hexes(&solution.position.as_array()),
        "rxClockS": hex(solution.rx_clock_s),
        "metadata": {
            "iterations": m.iterations,
            "converged": m.converged,
            "status": format!("{:?}", m.status),
            "outerIterations": m.outer_iterations,
            "finalRobustScaleM": m.final_robust_scale_m,
            "ionosphereApplied": m.ionosphere_applied,
            "troposphereApplied": m.troposphere_applied,
            "usedCount": m.used_count,
            "systems": m.systems.iter().map(|s| s.as_str()).collect::<Vec<_>>(),
        },
    })
}

/// `raimForSolution` over an SPP solve of geometric ranges (no light time, no
/// relativistic term) at a real receiver, as the RAIM test synthesizes them.
fn raim_solution_section() -> Value {
    let sp3 = load_sp3(DAY_SP3);
    let t_rx = sp3.epochs_j2000_seconds()[12];
    let rx = [3_582_105.291, 532_589.731_3, 5_232_754.805_4];
    let observations: Vec<(GnssSatelliteId, f64)> = ["G05", "G07", "G08", "G10", "G13", "G15"]
        .iter()
        .map(|token| {
            let sat = GnssSatelliteId::from_str(token).expect("token");
            let state = sp3.position_at_j2000_seconds(sat, t_rx).expect("state");
            let p = state.position.as_array();
            let range = norm3([p[0] - rx[0], p[1] - rx[1], p[2] - rx[2]]);
            (sat, range - C_M_S * state.clock_s.expect("clock"))
        })
        .collect();
    let inputs = solve_inputs(
        &observations,
        t_rx,
        3600.0,
        177.0,
        [rx[0], rx[1], rx[2], 0.0],
    );
    let solution = sidereon::solve_spp(
        &sp3 as &dyn EphemerisSource,
        &inputs,
        true,
        default_policy(),
    )
    .expect("RAIM SPP solve");
    let mut options = RaimOptions::default();
    options.p_fa = 1e-3;
    let result = raim_for_solution(&solution, &options).expect("RAIM");
    json!({
        "tRxJ2000S": hex(t_rx),
        "observations": observations_json(&observations),
        "usedSatCount": solution.used_sats.len(),
        "faultDetected": result.fault_detected,
        "dof": result.dof,
        "worstSat": result.worst_sat,
        "testStatistic": hex(result.test_statistic),
    })
}

/// The broadcast store's state for its first record at that record's `toe`.
fn nav_store_section() -> Value {
    let text = fixture_text("nav/BRD400DLR_S_20261800000_01H_MN_trim.rnx");
    let store = BroadcastEphemeris::from_nav(&text).expect("broadcast store");
    let record = store.records()[0];
    let gps_epoch = j2000_seconds(1980, 1, 6, 0, 0, 0.0);
    let query = gps_epoch + f64::from(record.week) * 604_800.0 + record.elements.toe_sow;
    let (position, clock) = store
        .position_clock_at_j2000_s(record.satellite_id, query)
        .expect("store state");
    json!({
        "satellite": record.satellite_id.to_string(),
        "tJ2000S": hex(query),
        "clockS": hex(clock),
        "positionM": hexes(&position),
    })
}

fn cnav_section() -> Value {
    use sidereon::ephemeris::{satellite_position_ecef, satellite_state_cnav, CnavRates};
    use sidereon::rinex::nav::{parse_nav, NavMessage};

    let text = fixture_text("nav/BRD400DLR_S_20261800000_01H_MN_trim.rnx");
    let records = parse_nav(&text).expect("parse CNAV records");
    let record = records
        .iter()
        .find(|r| r.satellite_id.to_string() == "G01" && r.message == NavMessage::GpsCnav)
        .expect("G01 CNAV record");
    let cnav = record.cnav.expect("CNAV parameters");
    let rates = CnavRates {
        adot_m_s: cnav.adot_m_s,
        delta_n0_dot_rad_s2: cnav.delta_n0_dot_rad_s2,
    };
    json!([0.0, -2700.0, 2700.0].map(|offset| {
        let tow = record.elements.toe_sow + offset;
        let state = satellite_state_cnav(
            &record.elements,
            &rates,
            &record.clock,
            &record.constants(),
            tow,
            record.broadcast_clock_group_delay_s(),
        )
        .expect("CNAV state");
        let legacy = satellite_position_ecef(&record.elements, &record.constants(), tow, false)
            .expect("legacy orbit");
        json!({
            "tSowS": hex(tow),
            "positionM": hexes(&state.orbit.position().unwrap().as_array()),
            "clockS": hex(state.clock.dt_clock_total_s),
            "keplerIterations": legacy.kepler_iterations,
        })
    }))
}

fn ssr_vtec_section() -> Value {
    use sidereon::rtcm::{SsrVtecLayer, SsrVtecMessage};

    let message = SsrVtecMessage {
        message_number: 4076,
        igs_ssr_version: Some(1),
        epoch_time_s: 50400,
        update_interval: 0,
        multiple_message: false,
        iod_ssr: 0,
        provider_id: 256,
        solution_id: 0,
        quality_indicator: 1,
        layers: vec![SsrVtecLayer {
            height: 45,
            degree: 1,
            order: 1,
            cosine: vec![100, 200, 0],
            sine: vec![0],
        }],
        trailing_bits: Vec::new(),
    };
    let result = message
        .evaluate([6378137.0, 0.0, 0.0], [20200000.0, 0.0, 0.0], 50400.0, F_L1_HZ)
        .expect("SSR VTEC evaluation");
    let layer = result.layers[0];
    json!({
        "layer": {
            "pierceLatitudeRad": hex(layer.pierce_latitude_rad),
            "pierceLongitudeRad": hex(layer.pierce_longitude_rad),
            "sunFixedLongitudeRad": hex(layer.sun_fixed_longitude_rad),
            "vtecTecu": hex(layer.vtec_tecu),
            "mappingFactor": hex(layer.mapping_factor),
            "stecTecu": hex(layer.stec_tecu),
        },
        "stecTecu": hex(result.stec_tecu),
        "pseudorangeDelayM": hex(result.pseudorange_delay_m),
        "phaseRangeAdvanceM": hex(result.phase_range_advance_m),
    })
}

fn rtcm_gps_ephemeris_section() -> Value {
    use sidereon::rtcm::Message;

    let source: Value = serde_json::from_str(&fixture_text("rtcm.json")).unwrap();
    let body = source["conversion1019Body"].as_str().unwrap();
    let bytes: Vec<_> = (0..body.len())
        .step_by(2)
        .map(|start| u8::from_str_radix(&body[start..start + 2], 16).unwrap())
        .collect();
    let Message::GpsEphemeris(message) = Message::decode(&bytes).expect("decode RTCM 1019") else {
        panic!("expected an RTCM 1019 message");
    };
    let record = message
        .to_broadcast_record(u32::from(message.week_number))
        .expect("convert RTCM 1019");
    let e = record.elements;
    let clock = record.clock;
    json!({
        "satellite": record.satellite_id.to_string(),
        "issue": record.issue_of_data.unwrap().issue,
        "week": record.week,
        "elements": {
            "sqrtA": hex(e.sqrt_a), "e": hex(e.e), "m0": hex(e.m0), "deltaN": hex(e.delta_n),
            "omega0": hex(e.omega0), "i0": hex(e.i0), "omega": hex(e.omega),
            "omegaDot": hex(e.omega_dot), "idot": hex(e.idot), "cuc": hex(e.cuc),
            "cus": hex(e.cus), "crc": hex(e.crc), "crs": hex(e.crs), "cic": hex(e.cic),
            "cis": hex(e.cis), "toeSow": hex(e.toe_sow),
        },
        "clock": {
            "af0": hex(clock.af0), "af1": hex(clock.af1), "af2": hex(clock.af2),
            "tocSow": hex(clock.toc_sow),
        },
        "healthAndDelay": {
            "groupDelayS": hex(record.broadcast_clock_group_delay_s()),
            "svAccuracyM": hex(record.sv_accuracy_m.unwrap()),
            "iodc": hex(record.iodc().unwrap()),
            "fitIntervalS": hex(record.fit_interval_s.unwrap()),
            "svHealth": hex(record.sv_health),
        },
    })
}

/// The repaired NAV text of the BRD4 trim file with unsupported blocks dropped
/// and records sorted.
fn nav_repair_section() -> Value {
    let text = fixture_text("nav/BRD400DLR_S_20261800000_01H_MN_trim.rnx");
    let mut options = RepairOptions::default();
    options.drop_unsupported = true;
    options.sort_records = true;
    let repair = sidereon::repair_rinex_nav(&text, &options).expect("repair");
    let repaired = sidereon_core::rinex::nav::encode_nav(&repair.records).expect("encode");
    json!({
        "recordCount": repair.records.len(),
        "repairedTextLength": repaired.len(),
    })
}

/// Record and skip counts of the Bias-SINEX and CODE DCB fixtures.
fn bias_section() -> Value {
    let sinex = BiasSet::parse_bias_sinex(&fixture_bytes("bias/CODE.BIA")).expect("Bias-SINEX");
    let dcb = BiasSet::parse_code_dcb(&fixture_bytes("bias/P1C1_RINEX.DCB"), None).expect("DCB");
    json!({
        "sinexRecordCount": sinex.value.records().len(),
        "sinexSkippedRecords": sinex.value.skipped_records(),
        "dcbRecordCount": dcb.value.records().len(),
        "dcbSkippedRecords": dcb.value.skipped_records(),
    })
}

/// The scenario simulator test's two-epoch synthetic Keplerian scenario.
fn scenario_section() -> Value {
    let start = 820_497_600.0_f64;
    let pi = std::f64::consts::PI;
    let satellites: Vec<Value> = [
        (1, 0.0, 0.0, 0.0),
        (2, 0.0, 0.0, pi / 3.0),
        (3, 0.0, 0.0, -pi / 3.0),
        (4, 0.0, pi / 2.0, pi / 3.0),
        (5, 0.0, pi / 2.0, -pi / 3.0),
    ]
    .iter()
    .map(|&(prn, raan, inclination, mean_anomaly)| {
        json!({
            "satellite_id": { "system": "Gps", "prn": prn },
            "semi_major_axis_m": 26_560_000.0,
            "eccentricity": 0.0,
            "inclination_rad": inclination,
            "raan_rad": raan,
            "arg_perigee_rad": 0.0,
            "mean_anomaly_rad": mean_anomaly,
            "epoch_j2000_s": start,
            "clock_bias_s": 0.0,
            "clock_drift_s_s": 0.0,
        })
    })
    .collect();
    let scenario = json!({
        "schema_version": 1,
        "seed": 123_456_789u64,
        "epochs": { "start_j2000_s": start, "count": 2, "cadence_s": 30.0 },
        "receiver": { "kind": "static_geodetic", "position": { "lat_rad": 0.0, "lon_rad": 0.0, "height_m": 0.0 } },
        "constellation": { "kind": "synthetic_keplerian", "satellites": satellites },
        "signals": [{
            "system": "Gps",
            "code_observable": "C1C",
            "phase_observable": "L1C",
            "doppler_observable": "D1C",
            "carrier_hz": 1_575_420_000.0,
            "carrier_phase_bias_cycles": 12.25,
        }],
        "error_budget": {
            "receiver_clock": {
                "enabled": true,
                "bias_s": 1e-7,
                "drift_s_s": 1e-10,
                "power_law_coefficients": [1e-24, 1e-26, 1e-22, 1e-26, 1e-28],
            },
            "satellite_clock": {
                "enabled": false,
                "bias_s": 0.0,
                "drift_s_s": 0.0,
                "power_law_coefficients": [0.0, 0.0, 0.0, 0.0, 0.0],
            },
            "ionosphere": { "kind": "off" },
            "troposphere": { "kind": "off" },
            "thermal_noise": {
                "enabled": true,
                "pseudorange_sigma_m": 0.25,
                "carrier_phase_sigma_m": 0.002,
                "doppler_sigma_hz": 0.02,
            },
            "multipath": { "enabled": true, "amplitude_m": 0.15, "reflector_height_m": 1.25, "phase_rad": 0.3 },
            "elevation_mask_deg": -90.0,
        },
    });
    let scenario: sidereon_core::scenario::Scenario =
        serde_json::from_value(scenario).expect("scenario schema");
    let set = sidereon_core::scenario::simulate_scenario(&scenario).expect("simulate");
    json!({
        "observationCount": set.observations.satellite_id.len(),
        "epochOffsets": set.observations.epoch_offsets,
        "firstSatellite": set.observations.satellite_id[0].to_string(),
        "pseudorangeM0": hex(set.observations.pseudorange_m[0]),
        "carrierPhaseCycles0": hex(set.observations.carrier_phase_cycles[0]),
        "dopplerHz0": hex(set.observations.doppler_hz[0]),
        "geometricRangeM0": hex(set.truth_terms.geometric_range_m[0]),
        "thermalNoiseM0": hex(set.truth_terms.thermal_noise_m[0]),
        "receiverTruth1PositionEcefM0": hex(set.receiver_truth[1].position_ecef_m[0]),
        "determinismFingerprintHex": format!("0x{:016x}", set.determinism_fingerprint()),
        "rinexText": set.to_rinex_string().expect("scenario RINEX"),
        "sppObservationsEpoch0": set
            .spp_observations_for_epoch(0)
            .iter()
            .map(|obs| json!({
                "satelliteId": obs.satellite_id.to_string(),
                "pseudorangeM": hex(obs.pseudorange_m),
            }))
            .collect::<Vec<_>>(),
    })
}

/// The fusion test's tight SP3 update of a fifteen-state EKF with one G08 code
/// observation.
fn fusion_tight_section() -> Value {
    let sp3 = load_sp3(GRG_SP3);
    let nominal = core_inertial::NavState::new(
        646_272_000.0,
        [4_484_128.0, 550_582.0, 4_487_561.0],
        [0.0, 0.0, 0.0],
        [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
    )
    .expect("nav state")
    .with_biases([0.0; 3], [0.0; 3])
    .expect("biases");
    let state = core_fusion::InsFilterState::from_diagonal(
        nominal,
        core_fusion::ErrorStateLayout::Fifteen,
        &[10.0; 15],
    )
    .expect("filter state");
    let mut config = core_fusion::InertialFilterConfig::new(core_inertial::ImuSpec::preset(
        core_inertial::ImuGrade::Mems,
    ))
    .expect("filter config");
    config.filter_kind = core_fusion::FusionFilterKind::Ekf;
    let mut tight = core_fusion::TightCouplingConfig::default();
    tight.light_time = true;
    tight.sagnac = true;
    tight.initial_clock_bias_variance_m2 = 1e8;
    tight.initial_clock_drift_variance_m2_s2 = 1e4;
    tight.update_options = core_fusion::EkfUpdateOptions::default();
    tight.update_options.innovation_gate = None;
    config.tight = tight;
    let mut filter = core_fusion::InertialFilter::with_config(state, config).expect("filter");
    let observation = core_fusion::TightGnssObservation {
        satellite_id: GnssSatelliteId::from_str("G08").expect("token"),
        pseudorange_m: 23_825_519.8,
        pseudorange_sigma_m: 3.0,
        range_rate: None,
        carrier_phase: None,
        ionosphere_delay_m: 0.0,
        troposphere_delay_m: 0.0,
    };
    observation.validate().expect("observation");
    let epoch = core_fusion::TightGnssEpoch::new(646_272_000.0, vec![observation]).expect("epoch");
    let update = filter.update_tight(&sp3, &epoch).expect("tight update");
    let clock = filter.tight_clock_state().expect("clock state");
    json!({
        "applied": update.applied,
        "rows": update.rows,
        "nis": hex(update.nis),
        "clockBiasM": hex(clock.bias_m),
        "clockCovariance0": hex(clock.covariance[0][0]),
    })
}

fn ppp_epochs(fx: &Value) -> Vec<FloatEpoch> {
    fx["epochs"]
        .as_array()
        .expect("epochs")
        .iter()
        .map(|epoch| {
            let civil = &epoch["civil"];
            FloatEpoch {
                epoch: CivilDateTime {
                    year: civil["year"].as_i64().expect("year") as i32,
                    month: civil["month"].as_u64().expect("month") as u8,
                    day: civil["day"].as_u64().expect("day") as u8,
                    hour: civil["hour"].as_u64().expect("hour") as u8,
                    minute: civil["minute"].as_u64().expect("minute") as u8,
                    second: civil["second"].as_f64().expect("second"),
                },
                jd_whole: epoch["jd_whole"].as_f64().expect("jd_whole"),
                jd_fraction: epoch["jd_fraction"].as_f64().expect("jd_fraction"),
                t_rx_j2000_s: epoch["t_rx_j2000_s"].as_f64().expect("t_rx"),
                observations: epoch["observations"]
                    .as_array()
                    .expect("observations")
                    .iter()
                    .map(|obs| {
                        let token = obs["satellite_id"].as_str().expect("satellite");
                        FloatObservation {
                            sat: GnssSatelliteId::from_str(token).expect("token"),
                            satellite_id: token.to_string(),
                            ambiguity_id: obs["ambiguity_id"].as_str().expect("amb").to_string(),
                            code_m: obs["code_m"].as_f64().expect("code"),
                            phase_m: obs["phase_m"].as_f64().expect("phase"),
                            freq1_hz: obs["freq1_hz"].as_f64().expect("f1"),
                            freq2_hz: obs["freq2_hz"].as_f64().expect("f2"),
                            glonass_channel: None,
                            signals: None,
                        }
                    })
                    .collect(),
            }
        })
        .collect()
}

fn ppp_state(fx: &Value) -> FloatState {
    let st = &fx["initial_state"];
    let f = |v: &Value| v.as_f64().expect("number");
    let pos: Vec<f64> = st["position_m"]
        .as_array()
        .expect("pos")
        .iter()
        .map(f)
        .collect();
    FloatState {
        position_m: [pos[0], pos[1], pos[2]],
        clocks_m: st["clocks_m"]
            .as_array()
            .expect("clocks")
            .iter()
            .map(f)
            .collect(),
        // The fixture writes the ambiguity map as `[id, metres]` pairs; an
        // object form is read the same way.
        ambiguities_m: match &st["ambiguities_m"] {
            Value::Object(map) => map.iter().map(|(k, v)| (k.clone(), f(v))).collect(),
            Value::Array(pairs) => pairs
                .iter()
                .map(|pair| (pair[0].as_str().expect("id").to_string(), f(&pair[1])))
                .collect(),
            other => panic!("ambiguities_m: {other}"),
        },
        ztd_m: st.get("ztd_m").and_then(Value::as_f64).unwrap_or(0.0),
        tropo_gradient_north_m: st
            .get("tropo_gradient_north_m")
            .and_then(Value::as_f64)
            .unwrap_or(0.0),
        tropo_gradient_east_m: st
            .get("tropo_gradient_east_m")
            .and_then(Value::as_f64)
            .unwrap_or(0.0),
        residual_ionosphere_m: BTreeMap::new(),
    }
}

fn ppp_weights(raw: &Value) -> MeasurementWeights {
    MeasurementWeights {
        code: raw["code"].as_f64().expect("code"),
        phase: raw["phase"].as_f64().expect("phase"),
        elevation_weighting: raw["elevation_weighting"].as_bool().expect("ew"),
    }
}

fn ppp_tropo(raw: &Value, gradients: bool) -> TroposphereOptions {
    if !raw["enabled"].as_bool().expect("enabled") {
        return TroposphereOptions::disabled();
    }
    let met = Met::new(
        raw["pressure_hpa"].as_f64().expect("p"),
        raw["temperature_k"].as_f64().expect("t"),
        raw["relative_humidity"].as_f64().expect("h"),
    )
    .expect("met");
    let mut opts = TroposphereOptions::new(met);
    opts.enabled = true;
    opts.estimate_ztd = raw["estimate_ztd"].as_bool().expect("ztd");
    opts.estimate_tropo_gradients = gradients
        || raw
            .get("estimate_tropo_gradients")
            .and_then(Value::as_bool)
            .unwrap_or(false);
    opts.mapping = TropoMapping::Niell;
    opts
}

fn ppp_options(raw: &Value) -> FloatSolveOptions {
    let mut options = FloatSolveOptions::default();
    options.max_iterations = raw["max_iterations"].as_u64().expect("iterations") as usize;
    options.position_tolerance_m = raw["position_tolerance_m"].as_f64().expect("pos tol");
    options.clock_tolerance_m = raw["clock_tolerance_m"].as_f64().expect("clock tol");
    options.ambiguity_tolerance_m = raw["ambiguity_tolerance_m"].as_f64().expect("amb tol");
    options.ztd_tolerance_m = raw["ztd_tolerance_m"].as_f64().expect("ztd tol");
    options
}

fn ppp_float_config(fx: &Value, gradients: bool, cutoff: Option<f64>) -> FloatSolveConfig {
    ppp_float_settings(fx, gradients, cutoff, RangeCorrections::disabled())
}

fn ppp_float_settings(
    fx: &Value,
    gradients: bool,
    cutoff: Option<f64>,
    corrections: RangeCorrections,
) -> FloatSolveConfig {
    let cfg = &fx["config"];
    FloatSolveConfig::new(
        ppp_weights(&cfg["weights"]),
        ppp_tropo(&cfg["tropo"], gradients),
        corrections,
        ppp_options(&cfg["opts"]),
        cutoff.or_else(|| cfg.get("elevation_cutoff_deg").and_then(Value::as_f64)),
        cfg["residual_screen"].as_bool().expect("screen"),
        cfg.get("estimate_residual_ionosphere")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    )
}

fn ppp_fixed_config(fx: &Value) -> FixedSolveConfig {
    let cfg = &fx["fixed_config"];
    let amb = &cfg["ambiguity"];
    let map = |v: &Value| -> BTreeMap<String, f64> {
        v.as_object()
            .expect("map")
            .iter()
            .map(|(k, v)| (k.clone(), v.as_f64().expect("number")))
            .collect()
    };
    let mut ambiguity = FixedAmbiguityOptions::new(amb["ratio_threshold"].as_f64().expect("ratio"));
    ambiguity.wavelengths_m = map(&amb["wavelengths_m"]);
    ambiguity.offsets_m = map(&amb["offsets_m"]);
    FixedSolveConfig::new(
        ppp_weights(&cfg["weights"]),
        ppp_tropo(&cfg["tropo"], false),
        RangeCorrections::disabled(),
        ppp_options(&cfg["opts"]),
        cfg.get("elevation_cutoff_deg").and_then(Value::as_f64),
        ambiguity,
        cfg.get("estimate_residual_ionosphere")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    )
}

fn temporal_json(t: &sidereon_core::precise_positioning::TemporalCorrelationSummary) -> Value {
    json!({
        "lag1Autocorrelation": hex(t.lag1_autocorrelation),
        "decorrelationTimeEpochs": hex(t.decorrelation_time_epochs),
        "decorrelationTimeS": t.decorrelation_time_s.map(hex),
        "effectiveSampleCount": hex(t.effective_sample_count),
        "varianceInflationFactor": hex(t.variance_inflation_factor),
        "nominalSampleCount": t.nominal_sample_count,
        "arcsUsed": t.arcs_used,
    })
}

fn mat2(matrix: &[[f64; 2]; 2]) -> Vec<String> {
    matrix.iter().flatten().copied().map(hex).collect()
}

/// The PPP float, fixed, elevation-cutoff and troposphere-gradient solves of
/// the ESBC arc (`ppp_esbc.json`) with the configurations the PPP tests map.
fn ppp_section() -> Value {
    let fx: Value = serde_json::from_str(&fixture_text("ppp_esbc.json")).expect("ppp fixture");
    let sp3 = load_sp3(&format!(
        "sp3/{}",
        fx["sp3_file"].as_str().expect("sp3 file")
    ));
    let epochs = ppp_epochs(&fx);
    let float = sidereon::solve_ppp_float(
        &sp3,
        &epochs,
        ppp_state(&fx),
        ppp_float_config(&fx, false, None),
    )
    .expect("float solve");
    let cutoff = sidereon::solve_ppp_float(
        &sp3,
        &epochs,
        ppp_state(&fx),
        ppp_float_config(&fx, false, Some(30.0)),
    )
    .expect("cutoff solve");
    let gradients = sidereon::solve_ppp_float(
        &sp3,
        &epochs,
        ppp_state(&fx),
        ppp_float_config(&fx, true, None),
    )
    .expect("gradient solve");
    let fixed = sidereon::solve_ppp_fixed(&sp3, &epochs, float.clone(), ppp_fixed_config(&fx))
        .expect("fixed solve");
    json!({
        "float": {
            "status": format!("{:?}", float.status),
            "solvedEpochCount": float.solved_epoch_indices.len(),
            "epochClockCount": float.epoch_clocks_m.len(),
            "residualCount": float.residuals_m.len(),
            "positionCovarianceEcefM2": mat3(&float.position_covariance.ecef_m2),
            "temporalPositionCovarianceEcefM2": mat3(&float.temporal_position_covariance.ecef_m2),
            "temporalCorrelation": temporal_json(&float.temporal_correlation),
        },
        "cutoff30": {
            "usedSatCount": cutoff.used_sats.len(),
        },
        "gradients": {
            "northM": hex(gradients.tropo_gradient_north_m.expect("north")),
            "eastM": hex(gradients.tropo_gradient_east_m.expect("east")),
            "covarianceM2": mat2(gradients.tropo_gradient_covariance_m2.as_ref().expect("cov")),
            "formalCovarianceM2": mat2(gradients.formal_tropo_gradient_covariance_m2.as_ref().expect("formal")),
        },
        "fixed": {
            "status": format!("{:?}", fixed.status),
            "residualCount": fixed.residuals_m.len(),
            "nominalSampleCount": fixed.temporal_correlation.nominal_sample_count,
        },
    })
}

/// The real WTZR/WTZZ static reference-station carrier solve of the RTK arc
/// test (24 epochs, split-arc cycle slips, partial ambiguity resolution).
fn rtk_static_reference_section() -> Value {
    use sidereon_core::positioning::{
        solve_static_reference_station_rinex, StaticReferenceCarrierRinexOptions,
        StaticReferenceStationRinexOptions,
    };
    use sidereon_core::rinex::observations::RinexObs;
    use sidereon_core::rtk::{BaselineReferenceSelection, CycleSlipPolicy};
    use sidereon_core::rtk_filter::{
        defaults, DynamicsModel, FixedSolveOpts, FloatSolveOpts, MeasModel, ResidualValidationOpts,
        RtkArcConfig, RtkArcPreprocessing, RtkRinexArcOptions, RtkStaticArcConfig, SearchOpts,
        StochasticModel, UpdateOpts, ValidatedFixedSolveOpts,
    };

    let sp3 = load_sp3("sp3/made_up_day_20201770000_01D_05M.sp3");
    let base_obs = RinexObs::parse(&fixture_text(
        "obs/WTZR00DEU_R_20201770000_01D_30S_MO_120epoch.rnx",
    ))
    .expect("base OBS");
    let rover_obs = RinexObs::parse(&fixture_text(
        "obs/WTZZ00DEU_R_20201770000_01D_30S_MO_120epoch.rnx",
    ))
    .expect("rover OBS");
    let marker = [4_075_580.311_1, 931_854.054_3, 4_801_568.280_8];
    let delta = base_obs.header.antenna_delta_hen_m.expect("antenna delta");
    assert_eq!((delta[1], delta[2]), (0.0, 0.0));
    let radius = norm3(marker);
    let reference = [
        marker[0] + marker[0] / radius * delta[0],
        marker[1] + marker[1] / radius * delta[0],
        marker[2] + marker[2] / radius * delta[0],
    ];

    let defaults_arc = RtkRinexArcOptions::gps_l1_c();
    let arc_options = RtkRinexArcOptions::new(
        defaults_arc.signal_pairs,
        Some(24),
        defaults_arc.min_common_satellites,
        false,
    );
    let model = MeasModel {
        code_sigma_m: 2.0,
        phase_sigma_m: 0.01,
        sagnac: true,
        stochastic: StochasticModel::Simple {
            elevation_weighting: true,
        },
    };
    let update = UpdateOpts {
        hold_sigma_m: 1.0e-4,
        position_tol_m: defaults::POSITION_TOL_M,
        ambiguity_tol_m: defaults::AMBIGUITY_TOL_M,
        max_iterations: defaults::MAX_ITERATIONS,
        process_noise_baseline_sigma_m: 0.0,
        dynamics_model: DynamicsModel::ConstantPosition,
        float_only_systems: Vec::new(),
        report_residuals: false,
        receiver_antenna_corrections: None,
        ar_arming_sigma_m: None,
        search: SearchOpts {
            ratio_threshold: defaults::RATIO_THRESHOLD,
        },
    };
    let preprocessing = RtkArcPreprocessing {
        cycle_slip: Some(CycleSlipPolicy::SplitArc),
        hatch_window_cap: None,
        elevation_mask_deg: None,
    };
    let arc = RtkArcConfig::new(
        reference,
        BaselineReferenceSelection::Auto,
        model,
        30.0,
        30.0,
        [0.0; 3],
        BTreeMap::new(),
        BTreeMap::new(),
        update,
        preprocessing,
    );
    let opts = ValidatedFixedSolveOpts {
        float: FloatSolveOpts {
            position_tol_m: 1.0e-4,
            ambiguity_tol_m: 1.0e-4,
            max_iterations: 10,
        },
        fixed: FixedSolveOpts {
            position_tol_m: 1.0e-4,
            ambiguity_tol_m: 1.0e-4,
            max_iterations: 10,
            ratio_threshold: 3.0,
            partial_ambiguity_resolution: true,
            partial_min_ambiguities: 4,
        },
        residual: ResidualValidationOpts {
            threshold_sigma: None,
            max_exclusions: 0,
        },
    };
    let carrier =
        StaticReferenceCarrierRinexOptions::new(arc_options, RtkStaticArcConfig::new(arc, opts));
    let options = StaticReferenceStationRinexOptions::new(None, Some(carrier), true);
    let solution =
        solve_static_reference_station_rinex(&sp3, &base_obs, &rover_obs, reference, &options)
            .expect("static reference solve");
    json!({
        "provenance": "Core 4.0.0 uses RTKLIB ecef2pos/satazel arithmetic for elevation-weighted RTK results.",
        "integerRatio": solution.carrier_solution.as_ref().expect("carrier").integer_ratio.map(hex),
        "referencePositionM": hexes(&reference),
        "positionM": hexes(&solution.position.as_array()),
        "baselineVectorM": hexes(&solution.baseline_vector_m),
        "positionCovarianceEcefM2": solution
            .covariance
            .position_ecef_m2
            .iter()
            .map(|row| hexes(row))
            .collect::<Vec<_>>(),
        "heightM": hex(solution.geodetic.expect("geodetic").height_m),
        "usedMeasurements": solution.mode_reports[0].used_measurements,
    })
}

/// The TLE fit of the `tle_fit` test: the ISS element set (read under the
/// lenient checksum policy) propagated at seven epochs three minutes apart
/// about its epoch, then fitted with B*, velocity rows, a soft-L1 loss and
/// Jacobian scaling. The samples are part of the section, so the test fits the
/// same inputs.
fn tle_fit_section() -> Value {
    use sidereon::passes::{propagate_teme_arc, UtcInstant};
    use sidereon::sgp4::{
        fit_tle, FitConfig, FitSample, JulianDate, Loss, OpsMode, Satellite, TleMetadata, XScale,
    };
    use sidereon::tle::TlePolicy;

    const L1: &str = "1 25544U 98067A   18183.80969102  .00002605  00000-0  48194-4 0  9999";
    const L2: &str = "2 25544  51.6418 282.1100 0003956 227.7591 296.3436 15.54198036120477";
    let (truth, _) = Satellite::from_tle_with_policy(L1, L2, OpsMode::Improved, TlePolicy::Lenient)
        .expect("truth TLE");
    // The test forms the base epoch as
    // Date.UTC(2018, 0, 1) * 1000 + Math.round(183.80969102 * 86400e6).
    let base_us: i64 =
        1_514_764_800_000_000 + (183.809_691_02_f64 * 86_400_000_000.0).round() as i64;
    let epochs: Vec<i64> = [-180_i64, -120, -60, 0, 60, 120, 180]
        .iter()
        .map(|dt| base_us + dt * 1_000_000)
        .collect();
    let instants: Vec<UtcInstant> = epochs
        .iter()
        .map(|&us| UtcInstant::from_unix_microseconds(us))
        .collect();
    let arc = propagate_teme_arc(&truth, &instants).expect("truth arc");
    let samples: Vec<FitSample> = epochs
        .iter()
        .zip(&arc)
        .map(|(&us, state)| {
            // As the test splits it: 2440587.5 + us / 86400e6, whole part
            // truncated.
            let jd = 2_440_587.5 + us as f64 / 86_400_000_000.0;
            let whole = jd.trunc();
            FitSample {
                epoch: JulianDate(whole, jd - whole),
                position_teme_km: state.position,
                velocity_teme_km_s: Some(state.velocity),
            }
        })
        .collect();
    let mut config = FitConfig::default();
    config.fit_bstar = true;
    config.use_velocity = true;
    config.velocity_weight_s = Some(60.0);
    config.loss = Loss::SoftL1;
    config.f_scale = 1.0;
    config.x_scale = Some(XScale::Jac);
    config.subproblem = trust_region_least_squares::trf::TrustRegionSubproblem::SciPy;
    config.max_nfev = Some(80);
    config.metadata = TleMetadata {
        catalog_number: 25544,
        classification: "U".to_string(),
        international_designator: "98067A".to_string(),
        element_set_number: 999,
        rev_at_epoch: 12047,
        object_name: "ISS (ZARYA)".to_string(),
    };
    let fit = fit_tle(&samples, &config).expect("TLE fit");
    let (fitted, _) = Satellite::from_tle_with_policy(
        &fit.line1,
        &fit.line2,
        OpsMode::Improved,
        TlePolicy::Strict,
    )
    .expect("fitted TLE");
    let check = propagate_teme_arc(&fitted, &instants[3..4]).expect("fitted arc");
    let e = &fit.omm.epoch;
    json!({
        "ommEpoch": [e.year, e.month, e.day, e.hour, e.minute, e.second, e.microsecond, e.femtosecond],
        "check": {
            "positionKm": hexes(&check[0].position),
            "velocityKmS": hexes(&check[0].velocity),
        },
        "samples": samples.iter().map(|sample| json!({
            "epoch": [hex(sample.epoch.0), hex(sample.epoch.1)],
            "positionTemeKm": hexes(&sample.position_teme_km),
            "velocityTemeKmS": hexes(&sample.velocity_teme_km_s.expect("velocity")),
        })).collect::<Vec<_>>(),
        "line1": fit.line1,
        "line2": fit.line2,
        "elements": serde_json::to_value(&fit.elements).expect("elements"),
        "stats": serde_json::to_value(&fit.stats).expect("stats"),
    })
}

/// The RINEX clock interpolation across the 2016-12-31 leap second of the
/// `rinex_clock` test: a UTC product with samples at 23:59:59, 23:59:60 and
/// 00:00:00, queried at 23:59:60.5.
fn clock_leap_section() -> Value {
    use sidereon_core::rinex::clock::{ClockEpoch, RinexClock};

    let header = |payload: &str, label: &str| format!("{payload:<60}{label}");
    let text = [
        header(
            "     3.00           CLOCK DATA          GPS",
            "RINEX VERSION / TYPE",
        ),
        header("   UTC", "TIME SYSTEM ID"),
        header("", "END OF HEADER"),
        "AS G05  2016 12 31 23 59 59.000000  1    0.100000000000E-03".to_string(),
        "AS G05  2016 12 31 23 59 60.000000  1    0.200000000000E-03".to_string(),
        "AS G05  2017 01 01 00 00  0.000000  1    0.300000000000E-03".to_string(),
        String::new(),
    ]
    .join("\n");
    let clock = RinexClock::parse(&text).expect("UTC clock product");
    let epoch = ClockEpoch {
        year: 2016,
        month: 12,
        day: 31,
        hour: 23,
        minute: 59,
        second: 60.5,
    };
    let bias = clock
        .clock_s("G05", epoch)
        .expect("clock query")
        .expect("bias inside the samples");
    json!({ "biasAt60p5": hex(bias) })
}

/// The header and per-system sections of the observation QC report of the
/// WTZR RINEX 3 fixture under the default QC options, built from the core
/// report's own fields. Floating-point values are JSON numbers, which
/// serde_json writes as their shortest round-tripping decimals.
fn qc_report_section() -> Value {
    use sidereon_core::observation_qc::{observation_qc_with_options, ObservationQcOptions};
    use sidereon_core::rinex::observations::RinexObs;

    let obs = RinexObs::parse(&fixture_text(
        "obs/WTZR00DEU_R_20201770000_01D_30S_MO_120epoch.rnx",
    ))
    .expect("WTZR OBS");
    let report =
        observation_qc_with_options(&obs, ObservationQcOptions::default()).expect("observation QC");
    let h = &report.header;
    let time = |t: &sidereon_core::observation_qc::ObservationQcTime| {
        json!({
            "epoch": {
                "year": t.epoch.year,
                "month": t.epoch.month,
                "day": t.epoch.day,
                "hour": t.epoch.hour,
                "minute": t.epoch.minute,
                "second": t.epoch.second,
            },
            "timeScale": t.time_scale,
        })
    };
    json!({
        "header": {
            "markerName": h.marker_name,
            "markerNumber": h.marker_number,
            "markerType": h.marker_type,
            "receiver": h.receiver.as_ref().map(|r| json!({
                "number": r.number,
                "receiverType": r.receiver_type,
                "version": r.version,
            })),
            "antenna": h.antenna.as_ref().map(|a| json!({
                "number": a.number,
                "antennaType": a.antenna_type,
            })),
            "approxPositionM": h.approx_position_m,
            "antennaDeltaHenM": h.antenna_delta_hen_m,
            "timeOfFirstObs": h.time_of_first_obs.as_ref().map(time),
            "timeOfLastObs": h.time_of_last_obs.as_ref().map(time),
            "durationS": h.duration_s,
        },
        "systems": report.systems.iter().map(|row| json!({
            "system": row.system.as_str(),
            "satellitesSeen": row.satellites_seen,
            "epochsWithObservations": row.epochs_with_observations,
            "valueObservations": row.value_observations,
            "expectedObservations": row.expected_observations,
            "completenessRatio": row.completeness_ratio,
            "gapCount": row.gap_count,
            "totalGapS": row.total_gap_s,
        })).collect::<Vec<_>>(),
    })
}

fn optional_hexes(values: &[Option<f64>]) -> Vec<Option<String>> {
    values.iter().map(|value| value.map(hex)).collect()
}

fn emission_batch_json(batch: &EmissionMediaBatch) -> Value {
    json!({
        "positionsEcefM": batch
            .positions_ecef_m
            .iter()
            .map(|position| position.as_ref().map(|position| hexes(position)))
            .collect::<Vec<_>>(),
        "clocksS": optional_hexes(&batch.clocks_s),
        "ionosphereSlantDelaysM": optional_hexes(&batch.ionosphere_slant_delays_m),
        "troposphereDelaysM": optional_hexes(&batch.troposphere_delays_m),
    })
}

/// `test/emission_media.test.mjs`: the GRG product at its 41st epoch from a
/// receiver at 48 N, 11 E, 600 m, with the default troposphere correction; the
/// second batch adds a 1.5 rad elevation cutoff. The receiver and epoch are
/// recorded so the test hands the binding these exact values.
fn emission_media_section() -> Value {
    let sp3 = load_sp3(GRG_SP3);
    let epoch = sp3.epochs_j2000_seconds()[40];
    let receiver = geodetic_to_ecef(48.0, 11.0, 600.0);
    let satellites: Vec<GnssSatelliteId> = ["G16", "E01", "C01"]
        .iter()
        .map(|token| token.parse().expect("satellite token"))
        .collect();
    let mut options = EmissionMediaBatchOptions::default();
    options.media.troposphere = Some(ObservableTroposphereCorrection::default());
    let all = emission_media_batch_at_j2000_s(&sp3, &satellites, &[epoch; 3], receiver, options)
        .expect("emission media batch");
    let mut cutoff = options;
    cutoff.min_elevation_rad = Some(1.5);
    let below = emission_media_batch_at_j2000_s(&sp3, &satellites[..1], &[epoch], receiver, cutoff)
        .expect("emission media batch below cutoff");
    json!({
        "epochJ2000S": hex(epoch),
        "receiverEcefM": hexes(&receiver),
        "all": emission_batch_json(&all),
        "belowCutoff": emission_batch_json(&below),
    })
}

/// `test/precise_interpolant_artifact.test.mjs`: the GRG product's
/// precise-interpolant artifact, its length and checksum, and G16 evaluated on
/// the 11th epoch and midway to the 12th.
fn precise_artifact_section() -> Value {
    let sp3 = load_sp3(GRG_SP3);
    let bytes = sp3
        .precise_interpolant_store_bytes()
        .expect("precise interpolant artifact bytes");
    let byte_length = bytes.len();
    let version = u16::from_le_bytes(bytes[8..10].try_into().unwrap());
    let artifact = MmapPreciseEphemerisInterpolant::from_vec(bytes).expect("open precise artifact");
    let epochs = sp3.epochs_j2000_seconds();
    let queries = [epochs[10], 0.5 * (epochs[10] + epochs[11])];
    let g16: GnssSatelliteId = "G16".parse().expect("satellite token");
    let states = queries
        .iter()
        .map(|&query| {
            let state = artifact
                .position_at_j2000_seconds(g16, query)
                .expect("artifact state");
            json!({
                "queryJ2000S": hex(query),
                "positionM": hexes(&state.position.as_array()),
                "clockS": state.clock_s.map(hex),
            })
        })
        .collect::<Vec<_>>();
    json!({
        "version": version,
        "byteLength": byte_length,
        "checksum64": artifact.checksum64().to_string(),
        "g16": states,
    })
}

fn v450_apis_section() -> Value {
    use sidereon_core::astro::attitude::gnss::{
        gnss_attitude_batch, gnss_attitude_batch_with_turn_timing, GnssAttitudeLaw,
        GnssAttitudeProvider, GnssBlock, OrbitAttitudeTrajectory, OrekitGnssAttitudeProvider,
        TurnTiming,
    };
    use sidereon_core::astro::frames::TdbEarthOrientationProvider;
    use sidereon_core::astro::math::least_squares::TrustRegionSolve;
    use sidereon_core::astro::propagator::{ForceModelKind, IntegrationMethod, IntegratorKind};
    use sidereon_core::astro::time::ExactEpoch;
    use sidereon_core::ephemeris::{
        fit_sp3_ecef_precise_orbit, OrbitFitCovariance, OrbitFitOptions,
        PreciseEphemerisInterpolant, PreciseEphemerisSamples,
    };
    use sidereon_core::observables::ObservableEphemerisSource;
    use sidereon_core::orbit_determination::OrbitFitEstimator;
    use sidereon_core::positioning::{
        spp_inputs_from_rinex_obs, RinexSppAssemblySource, RinexSppError, RinexSppOptions,
    };
    use sidereon_core::rinex::observations::RinexObs;
    use sidereon_core::sbas::{
        IssueAwareBroadcast, SbasCorrectedEphemeris, SbasCorrectionStore, SbasSolveMode,
    };
    use sidereon_core::ssr::{
        MissingCorrectionAction, SsrCorrectedEphemeris, SsrCorrectionStore, SsrFallbackPolicy,
    };
    use sidereon_core::staleness::{select_sp3, StalenessPolicy};

    let sp3_grg = load_sp3(GRG_SP3);
    let sp3_g02_text = fixture_text("sp3/g02_ecef_two_epoch.sp3");
    let sp3_g02 = Sp3::parse(sp3_g02_text.as_bytes()).expect("parse g02 sp3");
    let sp3_utc = Sp3::parse(
        sp3_g02_text
            .replace("%c M  cc GPS", "%c M  cc UTC")
            .as_bytes(),
    )
    .expect("parse utc sp3");
    let sp3_glo = Sp3::parse(
        sp3_g02_text
            .replace("%c M  cc GPS", "%c M  cc GLO")
            .as_bytes(),
    )
    .expect("parse glo sp3");

    let artifact_bytes = sp3_grg
        .precise_interpolant_store_bytes()
        .expect("artifact bytes");
    let artifact =
        MmapPreciseEphemerisInterpolant::from_vec(artifact_bytes).expect("open artifact");
    let samples = PreciseEphemerisSamples::from_samples(sp3_grg.precise_ephemeris_samples())
        .expect("precise samples");
    let interpolant = PreciseEphemerisInterpolant::from_precise_ephemeris_samples(&samples);

    let mut nav =
        BroadcastEphemeris::from_nav(&fixture_text("nav/ESBC00DNK_R_20201770000_01D_MN.rnx"))
            .expect("parse nav");
    nav.set_selection_policy(
        sidereon_core::ephemeris::BroadcastSelectionPolicy::RtklibNearestReference,
    );
    let ssr_store = SsrCorrectionStore::new();
    let ssr_source =
        SsrCorrectedEphemeris::new(&nav, &ssr_store).with_fallback(SsrFallbackPolicy {
            on_missing_correction: MissingCorrectionAction::FallBackToBroadcast,
            ..Default::default()
        });
    let sbas_store = SbasCorrectionStore::new();
    let sbas_geo: GnssSatelliteId = "S20".parse().unwrap();
    let sbas_source = SbasCorrectedEphemeris::new(&nav, &sbas_store, sbas_geo)
        .with_mode(SbasSolveMode::MixedAugmentation);
    let selection = select_sp3(
        std::slice::from_ref(&sp3_grg),
        sp3_grg.epochs_j2000_seconds()[10],
        StalenessPolicy::default(),
    )
    .expect("select sp3");

    let scale_abbrev = |scale: Option<sidereon_core::astro::time::TimeScale>| {
        scale.map(|s| s.abbrev().to_string())
    };
    let time_scales = json!({
        "queryTimeScale": {
            "sp3Gpst": scale_abbrev(EphemerisSource::query_time_scale(&sp3_grg)),
            "sp3Utc": scale_abbrev(EphemerisSource::query_time_scale(&sp3_utc)),
            "sp3Glo": scale_abbrev(EphemerisSource::query_time_scale(&sp3_glo)),
            "artifact": scale_abbrev(EphemerisSource::query_time_scale(&artifact)),
            "interpolant": scale_abbrev(EphemerisSource::query_time_scale(&interpolant)),
            "broadcast": scale_abbrev(EphemerisSource::query_time_scale(&nav)),
            "ssr": scale_abbrev(EphemerisSource::query_time_scale(&ssr_source)),
            "sbas": scale_abbrev(EphemerisSource::query_time_scale(&sbas_source)),
            "sp3Selection": scale_abbrev(EphemerisSource::query_time_scale(&selection)),
        },
        "rinexSppReceiveTimeScale": {
            "broadcast": scale_abbrev(RinexSppAssemblySource::rinex_spp_receive_time_scale(&nav)),
            "sp3Gpst": scale_abbrev(RinexSppAssemblySource::rinex_spp_receive_time_scale(&sp3_grg)),
            "sp3Utc": scale_abbrev(RinexSppAssemblySource::rinex_spp_receive_time_scale(&sp3_utc)),
            "sp3Glo": scale_abbrev(RinexSppAssemblySource::rinex_spp_receive_time_scale(&sp3_glo)),
        },
    });

    // Pre-1960 UTC RINEX OBS triggers RinexSppError::UndefinedReceiveTime.
    let pre_1960_rinex_obs = concat!(
        "     3.04           OBSERVATION DATA    M                   RINEX VERSION / TYPE\n",
        "TEST                                                        PGM / RUN BY / DATE \n",
        "  4000000.0000   1000000.0000   4800000.0000                APPROX POSITION XYZ \n",
        "G    1 C1C                                                  SYS / # / OBS TYPES \n",
        "  1959    12    31    23    59   59.0000000     UTC         TIME OF FIRST OBS   \n",
        "                                                            END OF HEADER       \n",
        "> 1959 12 31 23 59 59.0000000  0  1\n",
        "G01  21000000.000\n",
    );
    let pre_1960_obs = RinexObs::parse(pre_1960_rinex_obs).expect("parse pre-1960 obs");
    let rinex_options = RinexSppOptions::default_for(&pre_1960_obs).expect("rinex options");
    let undefined_receive_time =
        match spp_inputs_from_rinex_obs(&pre_1960_obs, &nav, &rinex_options) {
            Err(
                err @ RinexSppError::UndefinedReceiveTime {
                    epoch_index,
                    observation_scale,
                    target_scale,
                },
            ) => json!({
                "rinexObs": pre_1960_rinex_obs,
                "message": err.to_string(),
                "epochIndex": epoch_index,
                "observationScale": observation_scale.abbrev(),
                "targetScale": target_scale.abbrev(),
            }),
            other => panic!("expected UndefinedReceiveTime, got {other:?}"),
        };

    // GNSS attitude batch APIs over GRG SP3 G01.
    let g01: GnssSatelliteId = "G01".parse().unwrap();
    let eop = TdbEarthOrientationProvider::new();
    let trajectory = OrbitAttitudeTrajectory::from_sp3(&sp3_grg, g01, &eop);
    let law = GnssAttitudeLaw::for_block(GnssBlock::GpsIIR, None).expect("GpsIIR law");
    let sp3_epochs = sp3_grg.epochs_j2000_seconds();
    let t_base = sp3_epochs[48] + 51.184;
    let att_epochs = [t_base, t_base + 900.0, t_base + 1800.0];
    let att_batch = gnss_attitude_batch(&law, &trajectory, &att_epochs).expect("att batch");
    let mut geo_provider = GnssAttitudeProvider::new(law);
    let geo_eval_batch = geo_provider
        .evaluation_batch(&trajectory, &att_epochs)
        .expect("geo eval batch");
    let orekit_timing_batch = gnss_attitude_batch_with_turn_timing(
        &law,
        &trajectory,
        &att_epochs,
        TurnTiming::OrekitSingleEpoch,
    )
    .expect("orekit single-epoch batch");
    let mut orekit_provider = OrekitGnssAttitudeProvider::new(law);
    let orekit_provider_batch = orekit_provider
        .attitude_batch(&trajectory, &att_epochs)
        .expect("orekit provider batch");

    let att_json = |a: &sidereon_core::astro::attitude::gnss::GnssAttitude| {
        json!({
            "mode": format!("{:?}", a.mode),
            "yawRad": hex(a.yaw_rad),
            "nominalYawRad": hex(a.nominal_yaw_rad),
            "betaRad": hex(a.beta_rad),
            "orbitAngleRad": hex(a.orbit_angle_rad),
            "bodyX": hexes(&a.body_x),
            "bodyY": hexes(&a.body_y),
            "bodyZ": hexes(&a.body_z),
        })
    };
    let eval_json = |a: &sidereon_core::astro::attitude::gnss::GnssAttitudeEvaluation| {
        json!({
            "mode": format!("{:?}", a.mode),
            "yawRad": hex(a.yaw_rad),
            "nominalYawRad": a.nominal_yaw_rad.map(hex),
            "betaRad": hex(a.beta_rad),
            "orbitAngleRad": a.orbit_angle_rad.map(hex),
            "bodyX": hexes(&a.body_x),
            "bodyY": hexes(&a.body_y),
            "bodyZ": hexes(&a.body_z),
        })
    };
    let attitude_batch = json!({
        "satellite": "G01",
        "epochsS": hexes(&att_epochs),
        "geometricBatch": att_batch.iter().map(att_json).collect::<Vec<_>>(),
        "geometricEvalBatch": geo_eval_batch.iter().map(eval_json).collect::<Vec<_>>(),
        "orekitTimingBatch": orekit_timing_batch.iter().map(eval_json).collect::<Vec<_>>(),
        "orekitProviderBatch": orekit_provider_batch.iter().map(eval_json).collect::<Vec<_>>(),
    });

    // OrbitFitEstimator and OrbitFitOptions::trust_region on g02_ecef_two_epoch.sp3.
    let g02: GnssSatelliteId = "G02".parse().unwrap();
    let fit_summary = |report: &sidereon_core::ephemeris::OrbitFitReport| {
        let fit = report.fits.values().next().expect("fit");
        let cov_kind = match &fit.covariance {
            OrbitFitCovariance::Estimated { .. } => "estimated",
            OrbitFitCovariance::Unbounded => "unbounded",
        };
        json!({
            "initialEpochS": hex(fit.initial_state.epoch_tdb_seconds),
            "initialPositionKm": hexes(&fit.initial_state.position_array()),
            "initialVelocityKmS": hexes(&fit.initial_state.velocity_array()),
            "seedRms3dM": hex(fit.seed_rms_3d_m),
            "fitRms3dM": hex(fit.fit_rms_3d_m),
            "iterations": fit.iterations,
            "covarianceKind": cov_kind,
        })
    };
    let mut qr_opts = OrbitFitOptions::default();
    qr_opts.estimator = OrbitFitEstimator::NormalizedQr;
    qr_opts.force_model = ForceModelKind::TwoBody {
        mu_km3_s2: sidereon_core::astro::constants::MU_EARTH,
    };
    qr_opts.integrator = IntegratorKind::Rk4;
    qr_opts.integrator_options.initial_step = 60.0;
    let qr_fit = fit_sp3_ecef_precise_orbit(&sp3_g02, g02, &eop, &qr_opts).expect("qr fit");

    let mut auto_opts = qr_opts.clone();
    auto_opts.estimator = OrbitFitEstimator::Auto;
    let auto_fit = fit_sp3_ecef_precise_orbit(&sp3_g02, g02, &eop, &auto_opts).expect("auto fit");

    let mut tr_two_body_opts = qr_opts.clone();
    tr_two_body_opts.estimator = OrbitFitEstimator::TrustRegion;
    let tr_two_body_fit =
        fit_sp3_ecef_precise_orbit(&sp3_g02, g02, &eop, &tr_two_body_opts).expect("tr fit");

    let mut tr_default_opts =
        OrbitFitOptions::trust_region(TrustRegionSolve::OwnedGaussianFirstTie);
    tr_default_opts.integrator_options.method = Some(IntegrationMethod::DormandPrince54);
    let tr_default_fit =
        fit_sp3_ecef_precise_orbit(&sp3_g02, g02, &eop, &tr_default_opts).expect("tr default fit");
    let mut tr_lu_opts = OrbitFitOptions::trust_region(TrustRegionSolve::NalgebraLu);
    tr_lu_opts.integrator_options.method = Some(IntegrationMethod::DormandPrince54);
    let tr_lu_fit =
        fit_sp3_ecef_precise_orbit(&sp3_g02, g02, &eop, &tr_lu_opts).expect("tr lu fit");

    let orbit_fit = json!({
        "autoTwoBody": fit_summary(&auto_fit),
        "normalizedQrTwoBody": fit_summary(&qr_fit),
        "trustRegionTwoBody": fit_summary(&tr_two_body_fit),
        "trustRegionDefault": fit_summary(&tr_default_fit),
        "trustRegionNalgebraLu": fit_summary(&tr_lu_fit),
    });

    // Split-epoch velocity queries on ObservableEphemerisSource and IssueAwareBroadcast.
    let g16: GnssSatelliteId = "G16".parse().unwrap();
    let sp3_whole = sp3_epochs[10].trunc() as i64;
    let sp3_frac = 0.125_f64;
    let sp3_query = ExactEpoch::from_binary_j2000_seconds(sp3_whole as f64)
        .expect("sp3 whole")
        .checked_add_binary_seconds(sp3_frac)
        .expect("sp3 exact query");
    let sp3_selection_s = sp3_epochs[10] + 0.25;

    let first_gps_record = nav
        .records()
        .iter()
        .find(|r| {
            r.satellite_id.system == sidereon_core::GnssSystem::Gps && r.issue_of_data.is_some()
        })
        .expect("gps record");
    let nav_sat = first_gps_record.satellite_id;
    let nav_iode = first_gps_record.issue_of_data.expect("iode").issue as u8;
    let gps_epoch = j2000_seconds(1980, 1, 6, 0, 0, 0.0);
    let nav_toe_s = gps_epoch
        + f64::from(first_gps_record.week) * 604_800.0
        + first_gps_record.elements.toe_sow;
    let nav_whole = nav_toe_s.trunc() as i64 + 60;
    let nav_frac = 0.25_f64;
    let nav_tx_query = ExactEpoch::from_binary_j2000_seconds(nav_whole as f64)
        .expect("nav tx whole")
        .checked_add_binary_seconds(nav_frac)
        .expect("nav tx query");
    let nav_rx_query = ExactEpoch::from_binary_j2000_seconds(nav_whole as f64)
        .expect("nav rx whole")
        .checked_add_binary_seconds(0.325)
        .expect("nav rx query");
    let nav_rx_s = (nav_whole as f64) + 0.325;

    let split_velocity = json!({
        "sp3": {
            "satellite": "G16",
            "wholeS": sp3_whole,
            "fracS": hex(sp3_frac),
            "selectionS": hex(sp3_selection_s),
            "sp3VelocityMS": hexes(&ObservableEphemerisSource::velocity_selected_at_epoch_query(&sp3_grg, g16, &sp3_query, sp3_selection_s).expect("sp3 vel")),
            "artifactVelocityMS": hexes(&ObservableEphemerisSource::velocity_selected_at_epoch_query(&artifact, g16, &sp3_query, sp3_selection_s).expect("artifact vel")),
            "samplesVelocityMS": hexes(&ObservableEphemerisSource::velocity_selected_at_epoch_query(&samples, g16, &sp3_query, sp3_selection_s).expect("samples vel")),
            "interpolantVelocityMS": hexes(&ObservableEphemerisSource::velocity_selected_at_epoch_query(&interpolant, g16, &sp3_query, sp3_selection_s).expect("interp vel")),
        },
        "broadcast": {
            "satellite": nav_sat.to_string(),
            "iode": nav_iode,
            "txWholeS": nav_whole,
            "txFracS": hex(nav_frac),
            "rxWholeS": nav_whole,
            "rxFracS": hex(0.325),
            "rxS": hex(nav_rx_s),
            "observableVelocityMS": hexes(&ObservableEphemerisSource::velocity_selected_at_epoch_query(&nav, nav_sat, &nav_tx_query, nav_rx_s).expect("nav obs vel")),
            "ssrVelocityMS": hexes(&ObservableEphemerisSource::velocity_selected_at_epoch_query(&ssr_source, nav_sat, &nav_tx_query, nav_rx_s).expect("ssr vel")),
            "sbasVelocityMS": hexes(&ObservableEphemerisSource::velocity_selected_at_epoch_query(&sbas_source, nav_sat, &nav_tx_query, nav_rx_s).expect("sbas vel")),
            "recordVelocityNoneMS": hexes(&IssueAwareBroadcast::record_velocity_at_epoch_query(&nav, nav_sat, None, &nav_tx_query, &nav_rx_query).expect("record vel none")),
            "recordVelocityIodeMS": hexes(&IssueAwareBroadcast::record_velocity_at_epoch_query(&nav, nav_sat, Some(nav_iode), &nav_tx_query, &nav_rx_query).expect("record vel iode")),
        },
    });

    json!({
        "timeScales": time_scales,
        "undefinedReceiveTime": undefined_receive_time,
        "attitudeBatch": attitude_batch,
        "orbitFit": orbit_fit,
        "splitVelocity": split_velocity,
    })
}

const CORE_REV: &str = "3c5e169451a997b6daba5db40c378c576fb2e6b0";

fn esbc() -> Value {
    use sidereon_core::precise_positioning::{
        solve_ppp_auto_init_fixed, solve_ppp_auto_init_float, PppAutoInitOptions, PppInitialGuess,
    };
    let mut fx: Value = serde_json::from_str(&fixture_text("ppp_esbc.json")).unwrap();
    let sp3 = load_sp3(&format!("sp3/{}", fx["sp3_file"].as_str().unwrap()));
    let epochs = ppp_epochs(&fx);
    let config = || ppp_float_config(&fx, false, None);
    let init = || {
        let mut init = PppAutoInitOptions::default();
        init.spp_troposphere = false;
        init.follow_ppp_troposphere = false;
        init
    };
    let state = ppp_state(&fx);
    let mut guess = init();
    guess.initial_guess = Some(PppInitialGuess {
        position_m: state.position_m,
        clock_m: state.clocks_m[0],
    });
    let float = sidereon::solve_ppp_float(&sp3, &epochs, state, config()).unwrap();
    let fixed =
        sidereon::solve_ppp_fixed(&sp3, &epochs, float.clone(), ppp_fixed_config(&fx)).unwrap();
    let auto = solve_ppp_auto_init_float(&sp3, &epochs, init(), config()).unwrap();
    let seeded = solve_ppp_auto_init_float(&sp3, &epochs, guess, config()).unwrap();
    let auto_fixed =
        solve_ppp_auto_init_fixed(&sp3, &epochs, init(), config(), ppp_fixed_config(&fx)).unwrap();
    let mut corrections = RangeCorrections::disabled();
    corrections.sat_clock_relativity = true;
    let corrected = sidereon::solve_ppp_float(
        &sp3,
        &epochs,
        ppp_state(&fx),
        ppp_float_settings(&fx, false, None, corrections),
    )
    .unwrap();
    let mut ztd_config = config();
    ztd_config.tropo.estimate_ztd = true;
    let ztd = solve_ppp_auto_init_float(&sp3, &epochs, init(), ztd_config.clone()).unwrap();
    ztd_config.estimate_residual_ionosphere = true;
    let ionosphere = solve_ppp_auto_init_float(&sp3, &epochs, init(), ztd_config).unwrap();
    fx["expected"] = json!({
        "position_m": float.position_m,
        "fixed_position_m": fixed.position_m,
        "fixed_float_position_m": fixed.float_solution.position_m,
        "fixed_integer_status": format!("{:?}", fixed.integer.integer_status),
        "fixed_integer_ratio": fixed.integer.integer_ratio,
        "fixed_integer_candidates": fixed.integer.integer_candidates,
        "fixed_ambiguities_cycles": fixed.fixed_ambiguities_cycles,
        "fixed_ambiguities_m": fixed.fixed_ambiguities_m,
        "auto_position_m": auto.position_m,
        "guess_position_m": seeded.position_m,
        "auto_fixed_position_m": auto_fixed.position_m,
        "corrected_position_m": corrected.position_m,
        "auto_ztd_position_m": ztd.position_m,
        "auto_residual_ionosphere_position_m": ionosphere.position_m,
        "auto_residual_ionosphere_clock_m": ionosphere.epoch_clocks_m[0]
    });
    fx
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("esbc") {
        println!("{}", serde_json::to_string_pretty(&esbc()).unwrap());
        return;
    }
    let rev = CORE_REV;
    let (velocity, range_rates) = velocity_section();
    let doc = json!({
        "source": format!(
            "sidereon-core 4.17.0 ({rev})"
        ),
        "coreRev": rev,
        "velocity": velocity,
        "sppDoppler": spp_doppler_section(&range_rates),
        "static": static_section(),
        "sppTrace": spp_trace_section(),
        "raimSolution": raim_solution_section(),
        "navStore": nav_store_section(),
        "cnav": cnav_section(),
        "navRepair": nav_repair_section(),
        "ssrVtec": ssr_vtec_section(),
        "rtcmGpsEphemeris": rtcm_gps_ephemeris_section(),
        "bias": bias_section(),
        "scenario": scenario_section(),
        "fusionTight": fusion_tight_section(),
        "ppp": ppp_section(),
        "rtkStaticReference": rtk_static_reference_section(),
        "tleFit": tle_fit_section(),
        "clockLeapInterp": clock_leap_section(),
        "qcReport": qc_report_section(),
        "emissionMedia": emission_media_section(),
        "preciseArtifact": precise_artifact_section(),
        "v450Apis": v450_apis_section(),
    });
    println!(
        "{}",
        serde_json::to_string_pretty(&doc).expect("serialize goldens")
    );
}
