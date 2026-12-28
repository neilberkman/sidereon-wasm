use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{json, Value};
use sidereon_core::araim::{
    araim_detailed, araim_with_algorithm, AraimAlgorithm, AraimGeometry, AraimRow,
    ConstellationIsm, FaultModeStatus, IntegrityAllocation, Ism, SatelliteIsmModel,
};
use sidereon_core::astro::attitude::gnss::{
    gnss_attitude_with_turn_timing, GnssAttitudeLaw, OrbitAttitudeTrajectory,
    OrekitGnssAttitudeProvider, TurnTiming,
};
use sidereon_core::astro::bodies::sun_moon::sun_moon_gcrs_at_tdb_seconds;
use sidereon_core::astro::events::eclipse::{
    orekit_earth_lighting_ratio_m, orekit_earth_moon_lighting_ratio_m,
    orekit_earth_moon_shadow_fraction_m, orekit_moon_lighting_ratio_m, EarthShadowModel,
};
use sidereon_core::astro::forces::{IcgemGravityField, SolarRadiationPressure};
use sidereon_core::astro::frames::iau2006::Iau2006Rotation;
use sidereon_core::astro::frames::transforms::{
    gcrs_to_mean_of_date_vector, itrs_to_topocentric_skyfield, mean_of_date_to_gcrs_vector,
    GeodeticStationKm,
};
use sidereon_core::astro::frames::{Iers2010EarthOrientationProvider, Iers2010EopSample};
use sidereon_core::astro::math::least_squares::{NetlibNumerics, SolveOptions};
use sidereon_core::astro::propagator::analytic::{
    brouwer_lyddane_mean_elements_with_orekit_terms,
    brouwer_lyddane_osculating_elements_with_orekit_terms, BrouwerLyddanePropagator,
    CircularElements, EcksteinHechlerPropagator, EcksteinHechlerTerms, KeplerianElements,
    MeanConversionOptions, ZonalHarmonics,
};
use sidereon_core::astro::propagator::{
    ForceModelKind, IntegrationMethod, IntegratorKind, IntegratorOptions, StatePropagator,
};
use sidereon_core::astro::state::CartesianState;
use sidereon_core::astro::time::scales::TimeScales;
use sidereon_core::astro::time::{j2000_seconds, Instant, RtklibEpoch, TimeScale};
use sidereon_core::ephemeris::{BroadcastEphemeris, Sp3};
use sidereon_core::frame::Wgs84Geodetic;
use sidereon_core::geometry::{dop_rtklib, try_azimuth_elevation_rtklib, LineOfSight};
use sidereon_core::orbit::{
    fit_gcrs_trust_region, position_velocity_gcrs_at_offset, CalendarEpoch, Elements, Model,
};
use sidereon_core::orbit_determination::{
    fit_inertial_orbit_parameters_with_formal_covariance,
    fit_sp3_ecef_orbit_parameters_with_formal_covariance, InertialPositionSample,
    NormalizedQrOptions, OrbitParameterEstimator, OrbitParameterFitOptions,
};
use sidereon_core::orbit_scoring::{
    score_orbit_with_earth_orientation, score_orbit_with_hermite_reference, tnw_components,
    OrbitScoreOptions, OrbitTrajectory, TrajectorySample, TriadVelocity,
};
use sidereon_core::positioning::{
    solve_rtklib, Corrections, KlobucharCoeffs, Observation, PseudorangeCode, RtklibFaultExclusion,
    RtklibSppOptions, SolveInputs,
};
use sidereon_core::ppp_corrections::{
    build as build_ppp_corrections, CivilDateTime, PppCorrectionEpoch, PppCorrectionsOptions,
};
use sidereon_core::quality::{
    chi2_inv_accurate, chi2_inv_cephes, chi2_isf_accurate, chi2_isf_cephes,
};
use sidereon_core::rinex::observations::{pseudoranges, RinexObs, SignalPolicy};
use sidereon_core::tides::{ocean_tide_loading_rtklib, OceanLoadingBlq};
use sidereon_core::{GnssSatelliteId, GnssSystem};

fn hex(value: f64) -> Value {
    Value::String(format!("{:016x}", value.to_bits()))
}

fn hexes(values: &[f64]) -> Value {
    Value::Array(values.iter().copied().map(hex).collect())
}

fn rows3(matrix: [[f64; 3]; 3]) -> Value {
    let mut flat = [0.0_f64; 9];
    for r in 0..3 {
        for c in 0..3 {
            flat[r * 3 + c] = matrix[r][c];
        }
    }
    hexes(&flat)
}

fn rtklib_section(fixtures: &Path) -> Value {
    let e0 = RtklibEpoch::new(646_272_000, 0.25).unwrap();
    let e1 = e0.checked_add_seconds(1.875).unwrap();
    let e_civil = RtklibEpoch::from_civil(2020, 6, 25, 0, 0, 12.5).unwrap();

    let day =
        std::fs::read_to_string(fixtures.join("sp3/made_up_day_20201770000_01D_05M.sp3")).unwrap();
    let mut epochs = 0;
    let first_two_hours: Vec<_> = day
        .lines()
        .filter(|line| {
            epochs += usize::from(line.starts_with('*'));
            epochs <= 24 || !line.starts_with(['*', 'P'])
        })
        .collect();
    let sp3 = Sp3::parse(first_two_hours.join("\n").as_bytes()).unwrap();
    // The last record of the product is at 01:55.
    let interpolation = sp3.interpolation_options().with_extrapolate(true);
    let sp3 = sp3.with_interpolation_options(interpolation);
    let sat_g01: GnssSatelliteId = "G01".parse().unwrap();
    let sp3_epoch = RtklibEpoch::from_civil(2020, 6, 25, 2, 0, 0.25).unwrap();
    let pos_state = sp3.position_rtklib(sat_g01, sp3_epoch).unwrap();
    let (tx_epoch, tx_state) = sp3
        .transmit_state_rtklib(sat_g01, sp3_epoch, 21_500_000.0)
        .unwrap();

    let mut nav = BroadcastEphemeris::from_nav(
        &std::fs::read_to_string(fixtures.join("nav/ESBC00DNK_R_20201770000_01D_MN.rnx")).unwrap(),
    )
    .unwrap();
    nav.set_selection_policy(
        sidereon_core::ephemeris::BroadcastSelectionPolicy::RtklibNearestReference,
    );
    let obs_doc = RinexObs::parse(
        &std::fs::read_to_string(fixtures.join("obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx"))
            .unwrap(),
    )
    .unwrap();
    use sidereon_core::positioning::{
        solve_spp_from_rinex_obs_exact_with_policy, spp_inputs_from_rinex_obs,
        GalileoIonosphereModel, GalileoNequickCoeffs, RinexSppOptions, SolvePolicy, TroposphereModel,
    };
    use sidereon_core::rtcm::{Message, MsmHeader, MsmKind, MsmMessage, MsmSatellite, MsmSignal};
    let msm = MsmMessage {
        message_number: 1094,
        system: GnssSystem::Galileo,
        kind: MsmKind::Msm4,
        header: MsmHeader {
            reference_station_id: 0,
            epoch_time: 345_600_000,
            multiple_message: false,
            iods: 0,
            reserved: 0,
            clock_steering: 0,
            external_clock: 0,
            divergence_free_smoothing: false,
            smoothing_interval: 0,
        },
        signal_mask: 0x4000_0000,
        satellites: vec![MsmSatellite {
            id: 5,
            rough_range_ms: Some(83),
            rough_range_mod1: 512,
            extended_info: None,
            rough_phase_range_rate_m_s: None,
        }],
        signals: vec![MsmSignal {
            satellite_id: 5,
            signal_id: 2,
            // This cell distinguishes summing metres from summing milliseconds.
            fine_pseudorange: Some(101),
            fine_phase_range: Some(-200),
            lock_time_indicator: Some(0),
            half_cycle_ambiguity: Some(false),
            cnr: Some(40),
            fine_phase_range_rate: None,
        }],
        trailing_bits: vec![],
    };
    // Nothing for the inputs that send the Galileo satellites to the GPS coefficients.
    let own_coefficients = |c: &GalileoNequickCoeffs| {
        (*c != GalileoNequickCoeffs::USE_GPS_KLOBUCHAR).then(|| hexes(&[c.ai0, c.ai1, c.ai2]))
    };
    let galileo = [
        GalileoIonosphereModel::GpsKlobuchar,
        GalileoIonosphereModel::NequickG,
    ]
    .map(|model| {
        let mut opts = RinexSppOptions::default_for(&obs_doc)
            .unwrap()
            .with_galileo_ionosphere(model);
        opts.troposphere_model = TroposphereModel::Rtklib;
        let epochs = spp_inputs_from_rinex_obs(&obs_doc, &nav, &opts).unwrap();
        let coefficients = epochs[0]
            .inputs
            .galileo_nequick
            .as_ref()
            .and_then(own_coefficients);
        let solved = solve_spp_from_rinex_obs_exact_with_policy(
            &nav,
            &obs_doc,
            &opts,
            true,
            SolvePolicy::default(),
        )
        .unwrap();
        let first = &epochs[0];
        let radio = sidereon_core::positioning::spp_inputs_from_rtcm_msm(
            std::slice::from_ref(&msm), &nav, &opts,
            |_, _| Some((first.inputs.t_rx_j2000_s, first.epoch)),
        ).unwrap();
        let inputs = &radio[0].inputs;
        assert_eq!(inputs.observations.len(), 1);
        json!({
            "msm": {
                "satelliteId": inputs.observations[0].satellite_id.to_string(),
                "range": hex(inputs.observations[0].pseudorange_m),
                "seconds": hex(inputs.t_rx_second_of_day_s),
                "day": hex(inputs.day_of_year),
                "coefficients": inputs.galileo_nequick.as_ref().and_then(own_coefficients)
            },
            "coefficients": coefficients,
            "positionM": hexes(&solved[0].solution.as_ref().unwrap().position.as_array()),
        })
    });
    let first = &obs_doc.epochs[0];
    let first_epoch = first.epoch.unwrap();
    let rx_epoch = RtklibEpoch::from_civil(
        first_epoch.year,
        i32::from(first_epoch.month),
        i32::from(first_epoch.day),
        i32::from(first_epoch.hour),
        i32::from(first_epoch.minute),
        first_epoch.second,
    )
    .unwrap();
    let policy = SignalPolicy::default_for(obs_doc.header.version).unwrap();
    let observations: Vec<Observation> = pseudoranges(&obs_doc, first, &policy)
        .unwrap()
        .into_iter()
        .filter(|(sat, _)| sat.system == GnssSystem::Gps)
        .map(|(satellite_id, pseudorange_m)| Observation {
            satellite_id,
            pseudorange_m,
        })
        .collect();
    let inputs = SolveInputs {
        observations: observations.clone(),
        t_rx_j2000_s: 0.0,
        t_rx_second_of_day_s: 0.0,
        day_of_year: 0.0,
        initial_guess: [3_546_000.0, 527_000.0, 5_231_000.0, 0.0],
        corrections: Corrections {
            ionosphere: true,
            troposphere: true,
        },
        klobuchar: KlobucharCoeffs {
            alpha: [0.0; 4],
            beta: [0.0; 4],
        },
        beidou_klobuchar: None,
        galileo_nequick: None,
        sbas_iono: None,
        glonass_channels: BTreeMap::new(),
        met: Default::default(),
        troposphere_model: TroposphereModel::Rtklib,
        robust: None,
        pseudorange_code: PseudorangeCode::SingleFrequency,
        qzss_clock: Default::default(),
    };
    let spp_sol = solve_rtklib(&nav, &inputs, rx_epoch, RtklibSppOptions::default()).unwrap();

    let mut faulted_inputs = inputs.clone();
    faulted_inputs.observations[0].pseudorange_m += 500.0;
    let mut excl_options = RtklibSppOptions::default();
    excl_options.fault_exclusion = RtklibFaultExclusion::Always;
    let excl_sol = solve_rtklib(&nav, &faulted_inputs, rx_epoch, excl_options).unwrap();

    let receiver = [3_546_000.0, 527_000.0, 5_231_000.0];
    let sat_positions = [
        [20_200_000.0, 13_000_000.0, 21_500_000.0],
        [-21_300_000.0, 14_500_000.0, 20_700_000.0],
        [15_200_000.0, -22_000_000.0, 19_500_000.0],
        [-18_200_000.0, -16_000_000.0, 21_000_000.0],
        [22_000_000.0, -12_000_000.0, 20_200_000.0],
        [-12_000_000.0, 23_000_000.0, 18_000_000.0],
    ];
    let azels: Vec<[f64; 2]> = sat_positions
        .iter()
        .map(|&sat| try_azimuth_elevation_rtklib(receiver, sat).unwrap())
        .collect();
    let dop_0 = dop_rtklib(&azels, 0.0);
    let dop_10 = dop_rtklib(&azels, 10.0_f64.to_radians());

    let blq = OceanLoadingBlq {
        amplitude_m: [
            [
                0.00462, 0.00171, 0.00105, 0.00046, 0.00208, 0.00109, 0.00068, 0.00029, 0.00051,
                0.00028, 0.00026,
            ],
            [
                0.00148, 0.00046, 0.00033, 0.00013, 0.00055, 0.00044, 0.00018, 0.00011, 0.00017,
                0.00009, 0.00008,
            ],
            [
                0.00112, 0.00039, 0.00024, 0.00011, 0.00035, 0.00022, 0.00011, 0.00006, 0.00010,
                0.00005, 0.00004,
            ],
        ],
        phase_deg: [
            [
                -63.7, -33.2, -85.2, -31.1, -67.3, -152.9, -69.5, 160.2, 6.0, 3.1, 1.5,
            ],
            [
                57.1, 86.2, 34.0, 88.5, 92.3, 12.1, 89.4, -27.5, -173.4, -176.2, -178.1,
            ],
            [
                64.2, 95.3, 41.6, 97.2, 54.8, -45.2, 51.3, -98.1, 15.2, 9.8, 4.1,
            ],
        ],
    };
    let ocean_disp = ocean_tide_loading_rtklib(&receiver, 2024, 6, 15, 12.5, &blq).unwrap();

    let format_spp = |sol: &sidereon_core::positioning::RtklibSppSolution| {
        json!({
            "positionM": hexes(&sol.position_m),
            "gpsClockS": hex(sol.gps_clock_s),
            "interSystemClockS": hexes(&sol.inter_system_clock_s),
            "iterations": sol.iterations,
            "chiSquare": hex(sol.chi_square),
            "usedSatellites": sol.used_satellites.iter().map(ToString::to_string).collect::<Vec<_>>(),
            "residualsM": hexes(&sol.residuals_m),
            "variancesM2": hexes(&sol.variances_m2),
            "excluded": sol.excluded.map(|s| s.to_string()),
            "dop": hexes(&[sol.dop.gdop, sol.dop.pdop, sol.dop.hdop, sol.dop.vdop, sol.dop.tdop]),
        })
    };

    json!({
        "epoch": {
            "e0Parts": [e0.parts().0.to_string(), hex(e0.parts().1)],
            "e1Parts": [e1.parts().0.to_string(), hex(e1.parts().1)],
            "eCivilParts": [e_civil.parts().0.to_string(), hex(e_civil.parts().1)],
            "secondsSince": hex(e1.seconds_since(e0)),
        },
        "sp3": {
            "positionM": hexes(&pos_state.position.as_array()),
            "velocityMS": hexes(&pos_state.velocity.unwrap().as_array()),
            "clockS": hex(pos_state.clock_s.unwrap()),
            "clockRateSS": hex(pos_state.clock_rate_s_s.unwrap()),
            "txEpochParts": [tx_epoch.parts().0.to_string(), hex(tx_epoch.parts().1)],
            "txPositionM": hexes(&tx_state.position.as_array()),
            "txClockS": hex(tx_state.clock_s.unwrap()),
        },
        "spp": {
            "observations": observations.iter().map(|o| json!([o.satellite_id.to_string(), hex(o.pseudorange_m)])).collect::<Vec<_>>(),
            "rxEpochParts": [rx_epoch.parts().0.to_string(), hex(rx_epoch.parts().1)],
            "nominal": format_spp(&spp_sol),
            "excludedAlways": format_spp(&excl_sol),
        },
        "azel": azels.iter().map(|pair| hexes(pair)).collect::<Vec<_>>(),
        "dop0": hexes(&[dop_0.gdop, dop_0.pdop, dop_0.hdop, dop_0.vdop, dop_0.tdop]),
        "dop10": hexes(&[dop_10.gdop, dop_10.pdop, dop_10.hdop, dop_10.vdop, dop_10.tdop]),
        "oceanTideM": hexes(&ocean_disp),
        "oceanArg2M": hexes(&sidereon_core::tides::ocean_tide_loading_arg2(&receiver, 2024, 6, 15, 12.5, &blq).unwrap()),
        "galileo": galileo,
        "msmBody": Message::Msm(msm).encode().unwrap(),
    })
}

fn araim_section() -> Value {
    let receiver = Wgs84Geodetic::new(0.85, 0.15, 100.0).unwrap();
    let unit = |x: f64, y: f64, z: f64| {
        let n = (x * x + y * y + z * z).sqrt();
        LineOfSight::new(x / n, y / n, z / n)
    };
    let rows = vec![
        AraimRow {
            id: "G01".parse().unwrap(),
            line_of_sight: unit(0.6, 0.3, 0.7),
            system: GnssSystem::Gps,
            elevation_rad: 0.7,
        },
        AraimRow {
            id: "G02".parse().unwrap(),
            line_of_sight: unit(-0.5, 0.5, 0.7),
            system: GnssSystem::Gps,
            elevation_rad: 0.65,
        },
        AraimRow {
            id: "G03".parse().unwrap(),
            line_of_sight: unit(0.2, -0.7, 0.68),
            system: GnssSystem::Gps,
            elevation_rad: 0.6,
        },
        AraimRow {
            id: "G04".parse().unwrap(),
            line_of_sight: unit(-0.6, -0.4, 0.68),
            system: GnssSystem::Gps,
            elevation_rad: 0.55,
        },
        AraimRow {
            id: "G05".parse().unwrap(),
            line_of_sight: unit(0.1, 0.1, 0.99),
            system: GnssSystem::Gps,
            elevation_rad: 1.2,
        },
        AraimRow {
            id: "E01".parse().unwrap(),
            line_of_sight: unit(0.7, -0.2, 0.68),
            system: GnssSystem::Galileo,
            elevation_rad: 0.72,
        },
        AraimRow {
            id: "E02".parse().unwrap(),
            line_of_sight: unit(-0.3, 0.7, 0.65),
            system: GnssSystem::Galileo,
            elevation_rad: 0.62,
        },
        AraimRow {
            id: "E03".parse().unwrap(),
            line_of_sight: unit(-0.7, -0.1, 0.7),
            system: GnssSystem::Galileo,
            elevation_rad: 0.68,
        },
        AraimRow {
            id: "E04".parse().unwrap(),
            line_of_sight: unit(0.2, 0.65, 0.73),
            system: GnssSystem::Galileo,
            elevation_rad: 0.75,
        },
        AraimRow {
            id: "E05".parse().unwrap(),
            line_of_sight: unit(-0.1, -0.7, 0.7),
            system: GnssSystem::Galileo,
            elevation_rad: 0.66,
        },
    ];
    let geometry = AraimGeometry {
        rows,
        receiver,
        clock_systems: vec![GnssSystem::Gps, GnssSystem::Galileo],
        ut1_degraded: None,
    };
    let ism = Ism {
        constellations: vec![
            ConstellationIsm {
                system: GnssSystem::Gps,
                p_const: 1.0e-4,
                default_sat: SatelliteIsmModel {
                    sigma_ura_m: 1.0,
                    sigma_ure_m: 0.5,
                    effective_sigma_int_m: Some(1.0),
                    effective_sigma_acc_m: Some(0.5),
                    b_nom_m: 0.75,
                    p_sat: 1.0e-5,
                },
            },
            ConstellationIsm {
                system: GnssSystem::Galileo,
                p_const: 1.0e-4,
                default_sat: SatelliteIsmModel {
                    sigma_ura_m: 1.0,
                    sigma_ure_m: 0.5,
                    effective_sigma_int_m: Some(1.0),
                    effective_sigma_acc_m: Some(0.5),
                    b_nom_m: 0.75,
                    p_sat: 1.0e-5,
                },
            },
        ],
        satellites: Vec::new(),
    };
    let allocation = IntegrityAllocation {
        phmi_total: 1.0e-7,
        phmi_vert: 9.8e-8,
        phmi_hor: 2.0e-9,
        pfa_vert: 3.9e-6,
        pfa_hor: 9.0e-8,
        p_threshold_unmonitored: 8.0e-8,
        max_fault_order: 2,
        p_emt: 1.0e-5,
    };
    let status_code = |status: FaultModeStatus| match status {
        FaultModeStatus::Monitored => 0,
        FaultModeStatus::Unmonitorable => 1,
        FaultModeStatus::RemovedInAllocation => 2,
        _ => unreachable!(),
    };
    let run = |alg: AraimAlgorithm, allocation: &IntegrityAllocation| {
        let detailed = araim_detailed(&geometry, &ism, allocation, alg).unwrap();
        let simple = araim_with_algorithm(&geometry, &ism, allocation, alg).unwrap();
        assert_eq!(detailed.result, simple);
        json!({
            "hplM": hex(detailed.result.hpl_m),
            "vplM": hex(detailed.result.vpl_m),
            "emtM": hex(detailed.result.emt_m),
            "pUnmonitored": hex(detailed.result.p_unmonitored),
            "available": detailed.result.available,
            "modeStatuses": detailed.mode_statuses.iter().copied().map(status_code).collect::<Vec<_>>(),
        })
    };
    let small_geometry = AraimGeometry {
        rows: geometry.rows[..5].to_vec(),
        receiver,
        clock_systems: vec![GnssSystem::Gps],
        ut1_degraded: None,
    };
    let small_ism = Ism {
        constellations: vec![ism.constellations[0]],
        satellites: Vec::new(),
    };
    let small_alloc = IntegrityAllocation {
        phmi_total: 1.0e-4,
        phmi_vert: 9.0e-5,
        phmi_hor: 1.0e-5,
        pfa_vert: 3.9e-6,
        pfa_hor: 9.0e-8,
        p_threshold_unmonitored: 1.0e-12,
        max_fault_order: 2,
        p_emt: 1.0e-5,
    };
    let small_detailed = araim_detailed(
        &small_geometry,
        &small_ism,
        &small_alloc,
        AraimAlgorithm::Conservative,
    )
    .unwrap();
    let fault_free_only = IntegrityAllocation {
        max_fault_order: 0,
        ..allocation
    };
    json!({
        "conservative": run(AraimAlgorithm::Conservative, &allocation),
        "addFirstPass": run(AraimAlgorithm::AddFirstPass, &allocation),
        "conservativeOrderZero": run(AraimAlgorithm::Conservative, &fault_free_only),
        "maastAutomatic": run(AraimAlgorithm::MaastAutomatic, &fault_free_only),
        "smallStatuses": small_detailed.mode_statuses.iter().copied().map(status_code).collect::<Vec<_>>(),
    })
}

fn chi2_section() -> Value {
    json!({
        "invAcc095_4": hex(chi2_inv_accurate(0.95, 4).unwrap()),
        "isfAcc005_4": hex(chi2_isf_accurate(0.05, 4).unwrap()),
        "invCeph095_4": hex(chi2_inv_cephes(0.95, 4).unwrap()),
        "isfCeph005_4": hex(chi2_isf_cephes(0.05, 4).unwrap()),
        "isfAccTail": hex(chi2_isf_accurate(1.0e-300, 5).unwrap()),
        "isfCephTail": hex(chi2_isf_cephes(1.0e-300, 5).unwrap()),
        "invAccTail": hex(chi2_inv_accurate(1.0e-300, 5).unwrap()),
        "invCephTail": hex(chi2_inv_cephes(1.0e-300, 5).unwrap()),
    })
}

fn attitude_section() -> Value {
    let gravity = ZonalHarmonics::earth();
    let turn_orbit = EcksteinHechlerPropagator::from_mean_elements_with_terms(
        0.0,
        CircularElements {
            a_km: 26560.0,
            ex: 0.0,
            ey: 0.0,
            i_rad: 0.409,
            raan_rad: 0.0,
            mean_latitude_argument_rad: 4.9,
        },
        &gravity,
        EcksteinHechlerTerms::Orekit,
    )
    .unwrap();
    let traj = OrbitAttitudeTrajectory::from_eckstein_hechler(&turn_orbit);
    let gps_iir = GnssAttitudeLaw::for_block(
        sidereon_core::astro::attitude::gnss::GnssBlock::GpsIIR,
        None,
    )
    .unwrap();
    let galileo_rate = GnssAttitudeLaw::GalileoIovYawRate {
        yaw_rate_rad_s: 0.002,
    };

    let mode_code = |mode: sidereon_core::astro::attitude::gnss::AttitudeMode| match mode {
        sidereon_core::astro::attitude::gnss::AttitudeMode::Nominal => 0,
        sidereon_core::astro::attitude::gnss::AttitudeMode::NoonTurn => 1,
        sidereon_core::astro::attitude::gnss::AttitudeMode::MidnightTurn => 2,
        sidereon_core::astro::attitude::gnss::AttitudeMode::Shadow => 3,
        sidereon_core::astro::attitude::gnss::AttitudeMode::OrbitNormal => 4,
        sidereon_core::astro::attitude::gnss::AttitudeMode::ModifiedYawSteering => 5,
        other => panic!("unexpected AttitudeMode: {other:?}"),
    };
    let format_eval = |e: sidereon_core::astro::attitude::gnss::GnssAttitudeEvaluation| {
        json!({
            "mode": mode_code(e.mode),
            "yawRad": hex(e.yaw_rad),
            "nominalYawRad": e.nominal_yaw_rad.map(hex),
            "betaRad": hex(e.beta_rad),
            "orbitAngleRad": e.orbit_angle_rad.map(hex),
            "bodyX": hexes(&e.body_x),
            "bodyY": hexes(&e.body_y),
            "bodyZ": hexes(&e.body_z),
            "dyb": e.dyb.map(|dyb| json!({
                "d": hexes(&dyb.d),
                "y": hexes(&dyb.y),
                "b": hexes(&dyb.b),
            })),
        })
    };

    let geo = gnss_attitude_with_turn_timing(&gps_iir, &traj, 0.0, TurnTiming::Geometric).unwrap();
    let single =
        gnss_attitude_with_turn_timing(&gps_iir, &traj, 0.0, TurnTiming::OrekitSingleEpoch)
            .unwrap();
    let gal_eval =
        gnss_attitude_with_turn_timing(&galileo_rate, &traj, 0.0, TurnTiming::OrekitSingleEpoch)
            .unwrap();

    let seq_epochs = [-600.0, 0.0, 400.0, 800.0];
    let mut provider = OrekitGnssAttitudeProvider::new(gps_iir);
    let seq_reused: Vec<Value> = seq_epochs
        .iter()
        .map(|&t| format_eval(provider.attitude(&traj, t).unwrap()))
        .collect();
    let seq_single: Vec<Value> = seq_epochs
        .iter()
        .map(|&t| {
            format_eval(
                gnss_attitude_with_turn_timing(&gps_iir, &traj, t, TurnTiming::OrekitSingleEpoch)
                    .unwrap(),
            )
        })
        .collect();

    let sun0 = sun_moon_gcrs_at_tdb_seconds(0.0).unwrap().sun;
    let r0_km = sun0.map(|v| (v / 1000.0) * 2.0_f64.powi(-13));
    let v0_km_s = [-r0_km[1] * 1.0e-4, r0_km[0] * 1.0e-4, 0.0];
    let mut dense_opts = IntegratorOptions::default();
    dense_opts.method = Some(IntegrationMethod::DormandPrince54);
    dense_opts.dense_output = true;
    let radial_dense = StatePropagator::new(
        0.0,
        r0_km,
        v0_km_s,
        ForceModelKind::two_body(),
        IntegratorKind::Dp54,
    )
    .with_options(dense_opts)
    .propagate_to(300.0)
    .unwrap()
    .dense
    .unwrap();
    let radial_traj = OrbitAttitudeTrajectory::from_dense_output(&radial_dense);
    let radial_eval = gnss_attitude_with_turn_timing(
        &GnssAttitudeLaw::OrbitNormal,
        &radial_traj,
        0.0,
        TurnTiming::OrekitSingleEpoch,
    )
    .unwrap();
    assert!(radial_eval.nominal_yaw_rad.is_none());
    assert!(radial_eval.dyb.is_none());

    json!({
        "geometric": format_eval(geo),
        "orekitSingle": format_eval(single),
        "galileoIovYawRate": format_eval(gal_eval),
        "seqEpochs": hexes(&seq_epochs),
        "seqReused": seq_reused,
        "seqSingle": seq_single,
        "radialSunR0Km": hexes(&r0_km),
        "radialSunV0KmS": hexes(&v0_km_s),
        "radialSunEval": format_eval(radial_eval),
    })
}

fn eclipse_srp_section() -> Value {
    let sun = [149_597_870_700.0, 0.0, 0.0];
    let sat_umbra = [-7_000_000.0, 0.0, 0.0];
    let sat_penumbra = [-10_000_000.0, 6_410_000.0, 0.0];
    let sat_sunlit = [7_000_000.0, 0.0, 0.0];
    let moon_eclipse = [384_400_000.0, 0.0, 0.0];
    let sat_lunar = [380_000_000.0, 1_500_000.0, 0.0];
    let moon_overlap = [-7_000_000.0 + 384_400_000.0, 6_410_000.0, 0.0];

    let srp_moon = SolarRadiationPressure::with_pressure_and_spacecraft(
        1.25,
        15.0,
        1200.0,
        4.56e-6,
        149_597_870_700.0,
    )
    .unwrap();
    let srp_no_moon = srp_moon.with_moon_eclipse(false);

    let acc_moon = srp_moon
        .acceleration_with_orekit_eclipse_m(sat_penumbra.into(), sun.into(), moon_overlap.into())
        .unwrap();
    let acc_no_moon = srp_no_moon
        .acceleration_with_orekit_eclipse_m(sat_penumbra.into(), sun.into(), moon_overlap.into())
        .unwrap();

    json!({
        "earthUmbraSph": hex(orekit_earth_lighting_ratio_m(sat_umbra, sun, EarthShadowModel::Spherical).unwrap()),
        "earthPenumbraWgs84": hex(orekit_earth_lighting_ratio_m(sat_penumbra, sun, EarthShadowModel::Wgs84Oblate).unwrap()),
        "earthSunlitSph": hex(orekit_earth_lighting_ratio_m(sat_sunlit, sun, EarthShadowModel::Spherical).unwrap()),
        "moonPartial": hex(orekit_moon_lighting_ratio_m(sat_lunar, sun, moon_eclipse).unwrap()),
        "earthMoonLighting": hex(orekit_earth_moon_lighting_ratio_m(sat_penumbra, sun, moon_overlap, EarthShadowModel::Wgs84Oblate).unwrap()),
        "earthMoonShadow": hex(orekit_earth_moon_shadow_fraction_m(sat_penumbra, sun, moon_overlap, EarthShadowModel::Wgs84Oblate).unwrap()),
        "srpAccMoon": hexes(&[acc_moon.x, acc_moon.y, acc_moon.z]),
        "srpAccNoMoon": hexes(&[acc_no_moon.x, acc_no_moon.y, acc_no_moon.z]),
    })
}

fn frames_section() -> Value {
    let ts = TimeScales::from_utc(2020, 6, 24, 12, 0, 0.0).unwrap();
    let vec = [7000.0, -1200.0, 3400.0];
    let to_mod = gcrs_to_mean_of_date_vector(vec, &ts).unwrap();
    let back_gcrs = mean_of_date_to_gcrs_vector(to_mod, &ts).unwrap();

    let station = GeodeticStationKm {
        latitude_deg: 51.4769,
        longitude_deg: -0.0005,
        altitude_km: 0.05,
    };
    let (az, el, rng) = itrs_to_topocentric_skyfield([4200.0, 1200.0, 5100.0], &station).unwrap();

    let rot_new = Iau2006Rotation::new(
        [2_459_024.5, 0.5],
        [2_459_024.5, 0.499_998],
        [1.0e-6, 1.5e-6],
    )
    .unwrap();
    let before = Iers2010EopSample {
        mjd_utc: 59_024,
        xp_arcsec: 0.12,
        yp_arcsec: 0.34,
        ut1_minus_utc_s: -0.21,
        lod_s: 0.0005,
        dx_arcsec: 0.0,
        dy_arcsec: 0.0,
        pole_rates_rad_s: None,
    };
    let after = Iers2010EopSample {
        mjd_utc: 59_025,
        xp_arcsec: 0.13,
        yp_arcsec: 0.35,
        ut1_minus_utc_s: -0.211,
        lod_s: 0.0005,
        dx_arcsec: 0.0,
        dy_arcsec: 0.0,
        pole_rates_rad_s: None,
    };
    let rot_utc = Iau2006Rotation::from_utc([2_459_024.5, 0.5], before, after).unwrap();
    let rot_upper = Iau2006Rotation::from_utc([2_459_025.5, 0.0], before, after).unwrap();
    let pre72_lo = Iers2010EopSample {
        mjd_utc: 38_761,
        xp_arcsec: 0.05,
        yp_arcsec: 0.15,
        ut1_minus_utc_s: 0.01,
        lod_s: 0.0,
        dx_arcsec: 0.0,
        dy_arcsec: 0.0,
        pole_rates_rad_s: None,
    };
    let pre72_hi = Iers2010EopSample {
        mjd_utc: 38_762,
        xp_arcsec: 0.06,
        yp_arcsec: 0.16,
        ut1_minus_utc_s: 0.008,
        lod_s: 0.0,
        dx_arcsec: 0.0,
        dy_arcsec: 0.0,
        pole_rates_rad_s: None,
    };
    let rot_pre72 = Iau2006Rotation::from_utc([2_438_761.5, 0.25], pre72_lo, pre72_hi).unwrap();

    let eop = Iers2010EarthOrientationProvider::new(vec![before, after]).unwrap();
    let orient = eop.orientation_at_utc_mjd(59_024, 43_200.0).unwrap();
    let gcrf_pos = orient
        .itrf_to_gcrf_position_m([4_500_000.0, 500_000.0, 4_500_000.0])
        .unwrap();

    json!({
        "gcrsToMod": hexes(&to_mod),
        "modToGcrs": hexes(&back_gcrs),
        "topocentricSkyfield": hexes(&[az, el, rng]),
        "iauNew": {
            "gcrsToCirs": rows3(*rot_new.gcrs_to_cirs_matrix()),
            "cirsToItrs": rows3(*rot_new.cirs_to_itrs_matrix()),
            "toItrs": hexes(&rot_new.to_itrs(vec)),
            "toGcrs": hexes(&rot_new.to_gcrs(vec)),
        },
        "iauUtcToItrs": hexes(&rot_utc.to_itrs(vec)),
        "iauUpperToGcrs": hexes(&rot_upper.to_gcrs(vec)),
        "iauPre72ToItrs": hexes(&rot_pre72.to_itrs(vec)),
        "itrfToGcrfPositionM": hexes(&gcrf_pos),
    })
}

fn analytic_gravity_scoring_section(fixtures: &Path) -> Value {
    let gravity = ZonalHarmonics::earth();
    let mean_kep = KeplerianElements {
        a_km: 7000.0,
        e: 0.03,
        i_rad: 0.7,
        arg_perigee_rad: 0.2,
        raan_rad: 0.3,
        mean_anomaly_rad: 0.4,
    };
    let prop_from_mean = BrouwerLyddanePropagator::from_mean_elements_with_orekit_terms(
        0.0, mean_kep, &gravity, 1e-17,
    )
    .unwrap();
    let s0 = prop_from_mean.propagate(0.0).unwrap();
    let s600 = prop_from_mean.propagate(600.0).unwrap();
    let prop_from_state = BrouwerLyddanePropagator::new_with_orekit_terms(
        &s0,
        &gravity,
        1e-17,
        MeanConversionOptions::BROUWER_LYDDANE_DEFAULT,
    )
    .unwrap();
    let mean_conv = brouwer_lyddane_mean_elements_with_orekit_terms(
        &s0,
        &gravity,
        MeanConversionOptions::BROUWER_LYDDANE_DEFAULT,
    )
    .unwrap();
    let osc_conv =
        brouwer_lyddane_osculating_elements_with_orekit_terms(&mean_kep, &gravity).unwrap();

    let gfc = "\
begin_of_head ================================================
product_type               gravity_field
modelname                  TEST_SI
earth_gravity_constant     3.9860044150e+14
radius                     6.3781363000e+06
max_degree                 2
errors                     no
norm                       fully_normalized
tide_system                tide_free
end_of_head ==================================================
gfc 0 0 1.0 0.0
gfc 1 0 0.0 0.0
gfc 1 1 0.0 0.0
gfc 2 0 -4.84165371736e-04 0.0
gfc 2 1 0.0 0.0
gfc 2 2 2.43914352398e-06 -1.40016683654e-06
";
    let field = IcgemGravityField::parse(gfc).unwrap();
    let shg = field.gravity(2, 2).unwrap();
    let (pot_si, acc_si) = shg
        .body_fixed_perturbation_at_si([6_800_000.0, 1_200_000.0, 2_100_000.0], 0.0)
        .unwrap();

    let tnw = tnw_components(
        [1.5, -2.25, 0.75],
        [15_000_000.0, 20_000_000.0, 5_000_000.0],
        [-2_200.0, 1_900.0, 2_400.0],
    )
    .unwrap();

    let reference = Sp3::parse(
        &std::fs::read(fixtures.join("sp3/made_up_day_20201770000_01D_05M.sp3"))
            .unwrap(),
    )
    .unwrap();
    let sat: GnssSatelliteId = "G01".parse().unwrap();
    let origin = Instant::from_nanos(
        TimeScale::Gpst,
        (j2000_seconds(2020, 6, 25, 0, 0, 0.0) as i128) * 1_000_000_000,
    );
    let traj_samples: Vec<_> = (0..12)
        .map(|idx| {
            let st = reference.state(sat, idx).unwrap();
            let pos = st.position.as_array();
            TrajectorySample {
                satellite: sat,
                epoch: reference.epochs[idx],
                position_ecef_m: [pos[0] + 1.0, pos[1] - 0.5, pos[2] + 0.25],
                clock_s: st.clock_s,
            }
        })
        .collect();
    let source = OrbitTrajectory::new(
        reference.header.coordinate_system.clone(),
        origin,
        traj_samples,
    )
    .unwrap();
    let eop = Iers2010EarthOrientationProvider::new(vec![
        Iers2010EopSample {
            mjd_utc: 59_024,
            xp_arcsec: 0.12,
            yp_arcsec: 0.38,
            ut1_minus_utc_s: -0.24,
            lod_s: 0.0004,
            dx_arcsec: 0.0003,
            dy_arcsec: -0.00015,
            pole_rates_rad_s: None,
        },
        Iers2010EopSample {
            mjd_utc: 59_026,
            xp_arcsec: 0.13,
            yp_arcsec: 0.37,
            ut1_minus_utc_s: -0.241,
            lod_s: 0.0006,
            dx_arcsec: 0.00032,
            dy_arcsec: -0.00012,
            pole_rates_rad_s: None,
        },
    ])
    .unwrap();
    let options_inertial = OrbitScoreOptions::new(vec![-1.0, 9000.0]);
    let hermite_inertial =
        score_orbit_with_earth_orientation(&source, &reference, &[sat], &options_inertial, &eop)
            .unwrap();
    let mut options_ef = OrbitScoreOptions::new(vec![-1.0, 9000.0]);
    options_ef.triad = TriadVelocity::EarthFixed;
    let hermite_ef =
        score_orbit_with_hermite_reference(&source, &reference, &[sat], &options_ef, None).unwrap();

    let kep_arr = |k: KeplerianElements| {
        hexes(&[
            k.a_km,
            k.e,
            k.i_rad,
            k.arg_perigee_rad,
            k.raan_rad,
            k.mean_anomaly_rad,
        ])
    };
    json!({
        "blOrekit": {
            "s0": [hexes(&s0.position_array()), hexes(&s0.velocity_array())],
            "s600": [hexes(&s600.position_array()), hexes(&s600.velocity_array())],
            "fromStateMean": kep_arr(prop_from_state.mean_elements()),
            "meanIterations": mean_conv.iterations,
            "meanElements": kep_arr(mean_conv.elements),
            "oscElements": kep_arr(osc_conv),
        },
        "gravitySi": {
            "potential": hex(pot_si),
            "acceleration": hexes(&acc_si),
        },
        "tnw": hexes(&tnw),
        "hermiteInertialBin": {
            "radialRms": hex(hermite_inertial.per_satellite[0].bins[0].radial.unwrap().rms_m),
            "transverseRms": hex(hermite_inertial.per_satellite[0].bins[0].transverse.unwrap().rms_m),
            "normalRms": hex(hermite_inertial.per_satellite[0].bins[0].normal.unwrap().rms_m),
            "rms3d": hex(hermite_inertial.per_satellite[0].bins[0].orbit_3d.unwrap().rms_m),
        },
        "hermiteEfBin": {
            "radialRms": hex(hermite_ef.per_satellite[0].bins[0].radial.unwrap().rms_m),
            "transverseRms": hex(hermite_ef.per_satellite[0].bins[0].transverse.unwrap().rms_m),
            "normalRms": hex(hermite_ef.per_satellite[0].bins[0].normal.unwrap().rms_m),
        },
    })
}

fn fits_and_reduced_orbit_section(fixtures: &Path) -> Value {
    let initial = CartesianState::new(0.0, [7000.0, 0.0, 0.0], [0.0, 7.5, 0.5]);
    let mut dp853_opts = IntegratorOptions::default();
    dp853_opts.method = Some(IntegrationMethod::DormandPrince853);
    let prop_dp853 = StatePropagator::new(
        0.0,
        initial.position_array(),
        initial.velocity_array(),
        ForceModelKind::two_body(),
        IntegratorKind::Dp54,
    )
    .with_options(dp853_opts);
    let dp853_state = prop_dp853.propagate_to(300.0).unwrap().final_state;

    let epoch_seconds = [0, 120, 240, 360, 480];
    let sample_states = prop_dp853.ephemeris(&epoch_seconds.map(f64::from)).unwrap();
    let samples: Vec<_> = sample_states
        .iter()
        .zip(epoch_seconds)
        .map(|(st, sec)| InertialPositionSample {
            epoch: Instant::from_nanos(TimeScale::Tdb, i128::from(sec) * 1_000_000_000),
            position_gcrf_m: st.position_array().map(|v| v * 1000.0),
        })
        .collect();

    let mut qr_opts = NormalizedQrOptions::default();
    qr_opts.position_tolerance_m = Some(1.0e-6);
    let mut fit_opts = OrbitParameterFitOptions::default();
    fit_opts.force_model = ForceModelKind::two_body();
    fit_opts.estimator = OrbitParameterEstimator::NormalizedQr(qr_opts);
    let formal_fit = fit_inertial_orbit_parameters_with_formal_covariance(
        &samples,
        "G01".parse().unwrap(),
        None,
        &fit_opts,
    )
    .unwrap();
    let formal_cov = formal_fit.formal_covariance.as_ref().unwrap();

    let mut normalized_fit_options = OrbitParameterFitOptions::default();
    normalized_fit_options.force_model = ForceModelKind::two_body();
    let mut column_fit_options = normalized_fit_options.clone();
    column_fit_options.estimator = OrbitParameterEstimator::ColumnScaled;
    column_fit_options.max_iterations = 25;
    column_fit_options.integrator_options = IntegratorOptions::default();
    let integrator_fits = [normalized_fit_options, column_fit_options]
        .into_iter()
        .map(|base_options| {
            [
                (IntegratorKind::Dp54, None),
                (IntegratorKind::Rk4, None),
                (
                    IntegratorKind::Rk4,
                    Some(IntegrationMethod::DormandPrince54),
                ),
                (
                    IntegratorKind::Dp54,
                    Some(IntegrationMethod::DormandPrince853),
                ),
                (IntegratorKind::Dp54, Some(IntegrationMethod::RungeKutta4)),
                (IntegratorKind::Dp54, Some(IntegrationMethod::Automatic)),
                (IntegratorKind::Rk4, Some(IntegrationMethod::Automatic)),
            ]
            .into_iter()
            .map(|(integrator, method)| {
                let mut options = base_options.clone();
                options.integrator = integrator;
                options.integrator_options.method = method;
                let result = fit_inertial_orbit_parameters_with_formal_covariance(
                    &samples,
                    "G01".parse().unwrap(),
                    None,
                    &options,
                )
                .unwrap();
                let fit = result.fit;
                json!({
                    "positionKm": hexes(&fit.initial_state.position_array()),
                    "velocityKmS": hexes(&fit.initial_state.velocity_array()),
                    "iterations": fit.iterations,
                    "evaluations": result.evaluations,
                })
            })
            .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();

    let zero_dof = fit_inertial_orbit_parameters_with_formal_covariance(
        &samples[..2],
        "G01".parse().unwrap(),
        None,
        &fit_opts,
    )
    .unwrap();
    let zero_dof_cov = zero_dof.formal_covariance.as_ref().unwrap();

    let sp3 = Sp3::parse(
        &std::fs::read(fixtures.join("sp3/made_up_day_20201770000_01D_05M.sp3"))
            .unwrap(),
    )
    .unwrap();
    let eop = Iers2010EarthOrientationProvider::new(vec![
        Iers2010EopSample {
            mjd_utc: 59_024,
            xp_arcsec: 0.0,
            yp_arcsec: 0.0,
            ut1_minus_utc_s: 0.0,
            lod_s: 0.0,
            dx_arcsec: 0.0,
            dy_arcsec: 0.0,
            pole_rates_rad_s: None,
        },
        Iers2010EopSample {
            mjd_utc: 59_026,
            xp_arcsec: 0.0,
            yp_arcsec: 0.0,
            ut1_minus_utc_s: 0.0,
            lod_s: 0.0,
            dx_arcsec: 0.0,
            dy_arcsec: 0.0,
            pole_rates_rad_s: None,
        },
    ])
    .unwrap();
    let mut sp3_opts = OrbitParameterFitOptions::default();
    sp3_opts.force_model = ForceModelKind::two_body();
    let sp3_formal = fit_sp3_ecef_orbit_parameters_with_formal_covariance(
        &sp3,
        "G01".parse().unwrap(),
        &eop,
        None,
        &sp3_opts,
    )
    .unwrap();
    let sp3_cov = sp3_formal.formal_covariance.as_ref().unwrap();

    let ref_epoch = CalendarEpoch::new(2026, 4, 30, 10, 0, 0.0);
    let truth_elements = Elements {
        model: Model::EccentricSecular,
        epoch: ref_epoch,
        a_m: 26_560_000.0,
        e: 0.01,
        i_rad: 0.96,
        raan_rad: 1.2,
        raan_rate_rad_s: -1.4e-8,
        raan_rate_j2_rad_s: 0.0,
        arg_lat_rad: 0.4,
        mean_motion_rad_s: 1.4585e-4,
        h: 0.006,
        k: 0.008,
        arg_perigee_rad: 0.006_f64.atan2(0.008),
    };
    let offsets = [0.0, 900.0, 1800.0, 2700.0, 3600.0, 4500.0, 5400.0, 6300.0];
    let gcrs_samples: Vec<(f64, [f64; 3])> = offsets
        .iter()
        .map(|&dt| {
            let (pos, _) =
                position_velocity_gcrs_at_offset(&truth_elements, dt, TimeScale::Utc).unwrap();
            (dt, pos)
        })
        .collect();
    let mut perturbed = truth_elements;
    perturbed.a_m += 200.0;
    perturbed.i_rad += 1.0e-5;
    perturbed.h += 1.0e-5;
    let scales = [
        1.0e5, 1.0e-3, 1.0e-3, 1.0e-9, 1.0e-3, 1.0e-3, 1.0e-3, 1.0e-7,
    ];
    let mut trf_opts = SolveOptions::default();
    trf_opts.max_nfev = 200;
    let fitted_gcrs = fit_gcrs_trust_region(
        &gcrs_samples,
        &perturbed,
        TimeScale::Utc,
        &scales,
        &trf_opts,
        &NetlibNumerics,
    )
    .unwrap();
    let (eval_pos, eval_vel) =
        position_velocity_gcrs_at_offset(&fitted_gcrs.elements, 1234.5, TimeScale::Utc).unwrap();

    let formal_matrix: Vec<Value> = (0..formal_cov.matrix.nrows())
        .flat_map(|r| (0..formal_cov.matrix.ncols()).map(move |c| hex(formal_cov.matrix[(r, c)])))
        .collect();
    let formal_corr: Vec<Value> = (0..formal_cov.correlation.nrows())
        .flat_map(|r| {
            (0..formal_cov.correlation.ncols()).map(move |c| hex(formal_cov.correlation[(r, c)]))
        })
        .collect();

    json!({
        "dp853State": [hexes(&dp853_state.position_array()), hexes(&dp853_state.velocity_array())],
        "inertialSamples": samples.iter().map(|s| hexes(&s.position_gcrf_m)).collect::<Vec<_>>(),
        "integratorFits": integrator_fits,
        "inertialFormal": {
            "evaluations": formal_fit.evaluations,
            "matrix": formal_matrix,
            "correlation": formal_corr,
            "varianceFactor": formal_cov.variance_factor.map(hex),
            "degreesOfFreedom": formal_cov.degrees_of_freedom,
            "sigmaXKm": hex(formal_fit.sigma("x_km").unwrap()),
            "corrXVx": hex(formal_fit.correlation("x_km", "vx_km_s").unwrap()),
        },
        "zeroDof": {
            "evaluations": zero_dof.evaluations,
            "varianceFactor": zero_dof_cov.variance_factor.map(hex),
            "degreesOfFreedom": zero_dof_cov.degrees_of_freedom,
            "sigmaXKm": hex(zero_dof.sigma("x_km").unwrap()),
        },
        "sp3Formal": {
            "evaluations": sp3_formal.evaluations,
            "degreesOfFreedom": sp3_cov.degrees_of_freedom,
            "varianceFactor": sp3_cov.variance_factor.map(hex),
            "sigmaXKm": hex(sp3_formal.sigma("x_km").unwrap()),
            "corrXY": hex(sp3_formal.correlation("x_km", "y_km").unwrap()),
        },
        "reducedOrbitGcrs": {
            "fitted": hexes(&[
                fitted_gcrs.elements.a_m,
                fitted_gcrs.elements.i_rad,
                fitted_gcrs.elements.raan_rad,
                fitted_gcrs.elements.raan_rate_rad_s,
                fitted_gcrs.elements.h,
                fitted_gcrs.elements.k,
                fitted_gcrs.elements.arg_lat_rad,
                fitted_gcrs.elements.mean_motion_rad_s,
                fitted_gcrs.stats.rms_m,
                fitted_gcrs.stats.max_m,
            ]),
            "evalPosM": hexes(&eval_pos),
            "evalVelMS": hexes(&eval_vel),
        },
    })
}

fn ppp_tide_section(fixtures: &Path) -> Value {
    let ppp_esbc: Value =
        serde_json::from_str(&std::fs::read_to_string(fixtures.join("ppp_esbc.json")).unwrap())
            .unwrap();
    let sp3 = Sp3::parse(
        &std::fs::read(fixtures.join("sp3/made_up_day_20201770000_01D_05M.sp3"))
            .unwrap(),
    )
    .unwrap();
    let pos = ppp_esbc["initial_state"]["position_m"].as_array().unwrap();
    let station = [
        pos[0].as_f64().unwrap(),
        pos[1].as_f64().unwrap(),
        pos[2].as_f64().unwrap(),
    ];
    let ep0 = &ppp_esbc["epochs"][0];
    let civil = &ep0["civil"];
    let epoch = PppCorrectionEpoch {
        epoch: CivilDateTime {
            year: civil["year"].as_i64().unwrap() as i32,
            month: civil["month"].as_u64().unwrap() as u8,
            day: civil["day"].as_u64().unwrap() as u8,
            hour: civil["hour"].as_u64().unwrap() as u8,
            minute: civil["minute"].as_u64().unwrap() as u8,
            second: civil["second"].as_f64().unwrap(),
        },
        t_rx_j2000_s: ep0["t_rx_j2000_s"].as_f64().unwrap(),
        observations: Vec::new(),
    };
    let mut opts = PppCorrectionsOptions::new();
    opts.solid_earth_tide = true;
    let corr = build_ppp_corrections(&sp3, &[epoch], station, &opts).unwrap();
    json!({
        "epoch0VectorM": hexes(&corr.tide[0].vector_m),
    })
}

fn geodesics(fixtures: &Path) -> Value {
    use sidereon_core::geodesic::{geodesic_direct_detailed, geodesic_inverse_detailed};
    let row: Vec<f64> = std::fs::read_to_string(fixtures.join("geodesic/geodtest_row.dat"))
        .unwrap()
        .split_whitespace()
        .map(|v| v.parse().unwrap())
        .collect();
    let d = geodesic_direct_detailed(row[0], row[1], row[2], row[6]).unwrap();
    let i = geodesic_inverse_detailed(row[0], row[1], row[3], row[4]).unwrap();
    json!({
        "direct": hexes(&[d.lat2_deg,d.lon2_deg,d.azi2_deg,d.s12_m,d.a12_deg,d.m12_m,d.scale12,d.scale21]),
        "inverse": hexes(&[i.s12_m,i.azi1_deg,i.azi2_deg,i.a12_deg,i.m12_m,i.scale12,i.scale21])
    })
}

fn utc_dates() -> Value {
    use sidereon_core::astro::time::{tai_to_utc_jd, try_find_leap_seconds, utc_to_tai_jd};
    let dates = [[2438761.5, 0.125], [0.999995, 2457753.5], [2457754.5, 0.0]];
    json!(dates.map(|utc| {
        let tai = utc_to_tai_jd(utc).unwrap();
        json!({
            "utc": utc, "offset": hex(try_find_leap_seconds(utc[0]+utc[1]).unwrap()),
            "tai": hexes(&tai), "inverse": hexes(&tai_to_utc_jd(tai).unwrap())
        })
    }))
}

fn ppp_update() -> Value {
    let mut state = [1.25, -0.0, -2.5];
    let mut covariance = [4., 0., 1., 0., 2., 0., 1., 0., 3.];
    sidereon_core::precise_positioning::ppp_filter_update(
        &mut state,
        &mut covariance,
        &[1., 0., 2., -0.5, 0., 1.],
        &[0.25, -0.75],
        &[2., 0.25, 0.25, 1.],
    )
    .unwrap();
    json!({"state": hexes(&state), "covariance": hexes(&covariance)})
}

fn main() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../fixtures");
    let doc = json!({
        "rtklib": rtklib_section(&fixtures),
        "geodesics": geodesics(&fixtures),
        "utcDates": utc_dates(),
        "pppUpdate": ppp_update(),
        "araim": araim_section(),
        "chi2": chi2_section(),
        "attitude": attitude_section(),
        "eclipseSrp": eclipse_srp_section(),
        "frames": frames_section(),
        "analyticGravityScoring": analytic_gravity_scoring_section(&fixtures),
        "fitsAndReducedOrbit": fits_and_reduced_orbit_section(&fixtures),
        "pppTide": ppp_tide_section(&fixtures),
    });
    println!("{}", serde_json::to_string_pretty(&doc).unwrap());
}
