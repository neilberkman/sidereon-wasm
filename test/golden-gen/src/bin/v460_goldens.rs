//! Bit-exact reference values produced by `sidereon` / `sidereon-core` at the
//! pinned revision for the 4.6 API additions.
//!
//! Floating-point values are serialized as IEEE-754 binary64 hex strings so the
//! JS test suite compares every number bit for bit.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::str::FromStr;

use serde_json::{json, Value};
use sidereon::broadcast_fit::{
    broadcast_record_fit_accuracy, fit_broadcast_ephemeris, quantize_broadcast_record,
    BroadcastFit, BroadcastFitAccuracy, BroadcastFitMessage, BroadcastFitOptions, GPS_CNAV_A_REF_M,
    GPS_CNAV_OMEGA_DOT_REF_SEMICIRCLES_S,
};
use sidereon::constellation::{
    dated_records, from_celestrak_omm, from_sat_metadata_at, merge_sat_metadata_at,
};
use sidereon::eclipse_season::{
    constellation_seasons_serial, eclipse_seasons, gnss_turn_limits, gnss_turn_seasons,
    season_geometry, yaw_rate_beta_limit_rad, BetaLimit, EclipseSeason, EclipseSeasonLimit,
    SeasonOptions, SeasonSpan, ShadowPass,
};
use sidereon::frame::{
    geocentric_east, geocentric_neu_basis, geocentric_up, geodetic_to_itrf, itrf_to_geodetic,
    ItrfPositionM, ItrfVelocityMS, Wgs84Geodetic,
};
use sidereon::geometry_quality::{classify, GeometryQualityThresholds};
use sidereon::has::{
    dcm_multiplier, has_mt1_reference_j2000_s, has_validity_interval_s, HasClockBlock,
    HasClockCorrection, HasClockSystem, HasCodeBias, HasCodeBiasBlock, HasGnssMask, HasMaskBlock,
    HasMt1Header, HasMt1Message, HasOrbitBlock, HasOrbitCorrection, HasPhaseBias,
    HasPhaseBiasBlock, HasPhaseBiasConversion, HAS_CLOCK_DO_NOT_USE, HAS_CLOCK_INVALID,
    HAS_CODE_BIAS_INVALID, HAS_ORBIT_ALONG_CROSS_INVALID, HAS_ORBIT_RADIAL_INVALID,
    HAS_PHASE_BIAS_INVALID,
};
use sidereon::integrity::{
    erfc_inv, error_ellipse_2x2, error_ellipse_2x2_unit, metric_cross, metric_sigma, normal_q,
    normal_q_inv,
};
use sidereon::orbit_determination::{
    fit_all_sp3_precise_orbits, fit_precise_ephemeris_sample_orbits,
    fit_precise_ephemeris_state_sample_orbit, fit_sp3_ecef_precise_orbit_with_validity,
    fit_sp3_precise_orbit_with_initial_state, fit_sp3_precise_orbit_with_validity,
    fit_sp3_precise_orbits, OrbitFitOptions, OrientedPreciseEphemerisStateSample,
};
use sidereon::prediction_quality::{
    assess_prediction, prediction_continuity, LineOfSightErrorStats, PredictionQualityOptions,
    PredictionSpan, ReceiverGrid, DEFAULT_GRID_LATITUDE_BANDS, DEFAULT_GRID_LONGITUDES,
    MAX_GRID_RECEIVERS, MAX_SPAN_EPOCHS,
};
use sidereon::sat_metadata::{MetadataEpoch, SatelliteMetadata, Svn};
use sidereon::satellite_events::{
    broadcast_events, clock_series_jumps, post_event_broadcast_seed, sp3_clock_events,
    sp3_orbit_events, BroadcastEventOptions, ClockJumpOptions, ClockSample, EventEvidence,
    EventFreeArc, EventSize, FitTarget, PostEventSeed, SatelliteEvent, SatelliteEventKind,
    SatelliteEventReport, SatelliteSelection, SatelliteTimeline, Sp3OrbitEventOptions,
    UntestedInterval, UntestedReason,
};
use sidereon::tolerances;
use sidereon_core::astro::attitude::gnss::{
    AttitudeTrajectory, GnssAttitudeLaw, GnssBlock, OrbitAttitudeTrajectory,
};
use sidereon_core::astro::events::eclipse::EarthShadowModel;
use sidereon_core::astro::omm::parse_json_array;
use sidereon_core::astro::propagator::analytic::{
    CircularElements, EcksteinHechlerPropagator, EcksteinHechlerTerms, ZonalHarmonics,
};
use sidereon_core::ephemeris::{BroadcastRecord, NavMessage};
use sidereon_core::orbit_scoring::{ClockDatum, ErrorStats, TriadVelocity};
use sidereon_core::astro::frames::{
    EarthOrientationProvider, Iers2010EarthOrientationProvider, Iers2010EopSample,
    TdbEarthOrientationProvider,
};
use sidereon_core::astro::state::CartesianState;
use sidereon_core::astro::time::civil::j2000_seconds;
use sidereon_core::astro::time::model::{GnssWeekTow, Instant, InstantRepr, TimeScale};
use sidereon_core::astro::time::ValidityMode;
use sidereon_core::constants::{J2000_JD, SECONDS_PER_DAY};
use sidereon_core::atmosphere::troposphere::Met;
use sidereon_core::carrier_phase::CycleSlipOptions;
use sidereon_core::ephemeris::{
    BroadcastEphemeris, MmapPreciseEphemerisInterpolant, PreciseEphemerisInterpolant,
    PreciseEphemerisSamples, Sp3,
};
use sidereon_core::positioning::{
    solve_spp_from_rinex_obs_exact, spp_inputs_from_rinex_obs, Corrections, EphemerisSource,
    GalileoIonosphereModel, KlobucharCoeffs, RinexSppOptions, RinexSppSource, TroposphereModel,
};
use sidereon_core::ppp_corrections::CivilDateTime;
use sidereon_core::precise_positioning::{
    solve_ppp_auto_init_fixed, solve_ppp_auto_init_fixed_with_strategy, solve_ppp_auto_init_float,
    solve_ppp_auto_init_float_with_strategy, FixedAmbiguityOptions, FixedSolveConfig, FloatEpoch,
    FloatObservation, FloatSolveConfig, FloatSolveOptions, MeasurementWeights, PppAutoInitOptions,
    PppAutoInitStrategy, RangeCorrections, TroposphereOptions,
};
use sidereon_core::quality::{fde_spp, FdeSppOptions, SolutionValidationOptions};
use sidereon_core::rinex::observations::{ObservationFile, SignalPolicy};
use sidereon_core::rtk::{BaselineReferenceSelection, CycleSlipPolicy};
use sidereon_core::rtk_filter::{
    build_dual_frequency_rinex_rtk_arc, defaults as rtk_defaults, solve_rtk_arc,
    solve_static_rtk_arc, solve_wide_lane_fixed_rtk_arc, DynamicsModel, FixedSolveOpts,
    FloatSolveOpts, MeasModel, ReceiverAntennaCalibration, ReceiverAntennaCorrections,
    ResidualValidationOpts, RtkArcConfig, RtkArcEpoch, RtkArcObservation, RtkArcPreprocessing,
    RtkDualCycleSlipConfig, RtkIonosphereFreeArcConfig, RtkRinexDualArcOptions, RtkStaticArcConfig,
    RtkWideLaneArcConfig, RtkWideLaneFixedArcConfig, RtkWideLaneFixedArcSolution,
    RtkWideLaneFixedArcSolveConfig, SearchOpts, StochasticModel, UpdateOpts,
    ValidatedFixedSolveOpts, WideLaneOptions,
};
use sidereon_core::sbas::source::SbasCorrectedEphemeris;
use sidereon_core::sbas::{SbasCorrectionStore, SbasIgp, SbasIonoGrid};
use sidereon_core::ssr::{SsrCorrectedEphemeris, SsrCorrectionStore, SsrFallbackPolicy};
use sidereon_core::staleness::{select_sp3, StalenessPolicy};
use sidereon_core::{GnssSatelliteId, GnssSystem};

fn fixture_path(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("fixtures")
        .join(rel)
}

fn fixture_text(rel: &str) -> String {
    std::fs::read_to_string(fixture_path(rel)).expect("read fixture text")
}

fn hex(v: f64) -> String {
    format!("0x{:016x}", v.to_bits())
}

fn hex3(v: [f64; 3]) -> Value {
    json!([hex(v[0]), hex(v[1]), hex(v[2])])
}

fn sat(token: &str) -> GnssSatelliteId {
    GnssSatelliteId::from_str(token).expect("valid satellite")
}

fn instant_j2000_s(instant: &Instant) -> f64 {
    match instant.repr {
        InstantRepr::JulianDate(split) => {
            ((split.jd_whole - J2000_JD) + split.fraction) * SECONDS_PER_DAY
        }
        InstantRepr::Nanos(ns) => (ns as f64) * 1.0e-9,
    }
}

fn strip_clock_for_sat(sp3_text: &str, sat_token: &str) -> String {
    let prefix = format!("P{sat_token}");
    let mut out = String::with_capacity(sp3_text.len());
    for line in sp3_text.lines() {
        if line.starts_with(&prefix) && line.len() >= 60 {
            out.push_str(&line[..46]);
            out.push_str(" 999999.999999");
            out.push_str(&line[60..]);
        } else {
            out.push_str(line);
        }
        out.push('\n');
    }
    out
}

fn optional_clock_section() -> Value {
    let sp3_text = fixture_text("GRG0MGXFIN_20201760000_01D_15M_ORB.SP3");
    let sp3 = Sp3::parse(sp3_text.as_bytes()).expect("parse SP3");
    let clockless_text = strip_clock_for_sat(&sp3_text, "G01");
    let clockless_sp3 = Sp3::parse(clockless_text.as_bytes()).expect("parse clockless SP3");

    let g01 = sat("G01");
    let t_sp3 = j2000_seconds(2020, 6, 24, 12, 0, 0.0);

    let encode_opt = |res: Option<sidereon_core::astro::time::Validated<([f64; 3], Option<f64>)>>| {
        res.map(|v| {
            json!({
                "positionEcefM": hex3(v.value.0),
                "clockS": v.value.1.map(hex),
                "ut1Degraded": v.degraded.map(|d| format!("{d:?}")),
            })
        })
    };

    let sp3_clocked =
        EphemerisSource::try_position_optional_clock_selected_at_j2000_s(&sp3, g01, t_sp3, t_sp3)
            .expect("sp3 clocked");
    let sp3_clockless = EphemerisSource::try_position_optional_clock_selected_at_j2000_s(
        &clockless_sp3,
        g01,
        t_sp3,
        t_sp3,
    )
    .expect("sp3 clockless");

    let artifact_bytes = clockless_sp3
        .precise_interpolant_store_bytes()
        .expect("artifact bytes");
    let artifact =
        MmapPreciseEphemerisInterpolant::from_vec(artifact_bytes).expect("open artifact");
    let artifact_clockless = EphemerisSource::try_position_optional_clock_selected_at_j2000_s(
        &artifact, g01, t_sp3, t_sp3,
    )
    .expect("artifact clockless");

    let samples = PreciseEphemerisSamples::from_samples(clockless_sp3.precise_ephemeris_samples())
        .expect("samples");
    let interpolant = PreciseEphemerisInterpolant::from_precise_ephemeris_samples(&samples);
    let interpolant_clockless = EphemerisSource::try_position_optional_clock_selected_at_j2000_s(
        &interpolant,
        g01,
        t_sp3,
        t_sp3,
    )
    .expect("interpolant clockless");

    let selected = select_sp3(
        std::slice::from_ref(&clockless_sp3),
        t_sp3,
        StalenessPolicy::seconds(86_400.0),
    )
    .expect("select sp3");
    let selection_clockless = EphemerisSource::try_position_optional_clock_selected_at_j2000_s(
        &selected, g01, t_sp3, t_sp3,
    )
    .expect("selection clockless");

    let nav_text = fixture_text("nav/ESBC00DNK_R_20201770000_01D_MN.rnx");
    let nav = BroadcastEphemeris::from_nav(&nav_text).expect("parse nav");
    let t_nav = j2000_seconds(2020, 6, 25, 2, 0, 0.0);
    let nav_state =
        EphemerisSource::try_position_optional_clock_selected_at_j2000_s(&nav, g01, t_nav, t_nav)
            .expect("nav state");

    let ssr_store = SsrCorrectionStore::new();
    let mut fallback = SsrFallbackPolicy::default();
    fallback.on_missing_correction =
        sidereon_core::ssr::MissingCorrectionAction::FallBackToBroadcast;
    let ssr_eph = SsrCorrectedEphemeris::new(&nav, &ssr_store).with_fallback(fallback);
    let ssr_state = EphemerisSource::try_position_optional_clock_selected_at_j2000_s(
        &ssr_eph, g01, t_nav, t_nav,
    )
    .expect("ssr state");

    let sbas_store = SbasCorrectionStore::new();
    let sbas_eph = SbasCorrectedEphemeris::new(&nav, &sbas_store, sat("S29"));
    let sbas_state = EphemerisSource::try_position_optional_clock_selected_at_j2000_s(
        &sbas_eph, g01, t_nav, t_nav,
    )
    .expect("sbas state");

    json!({
        "tSp3J2000S": hex(t_sp3),
        "tNavJ2000S": hex(t_nav),
        "sp3Clocked": encode_opt(sp3_clocked),
        "sp3Clockless": encode_opt(sp3_clockless),
        "artifactClockless": encode_opt(artifact_clockless),
        "interpolantClockless": encode_opt(interpolant_clockless),
        "selectionClockless": encode_opt(selection_clockless),
        "broadcast": encode_opt(nav_state),
        "ssr": encode_opt(ssr_state),
        "sbas": encode_opt(sbas_state),
    })
}

fn tolerances_section() -> Value {
    json!({
        "PIVOT_EPSILON": hex(tolerances::PIVOT_EPSILON),
        "FREQUENCY_MATCH_EPS_HZ": hex(tolerances::FREQUENCY_MATCH_EPS_HZ),
        "FREQUENCY_DENOMINATOR_EPS_HZ": hex(tolerances::FREQUENCY_DENOMINATOR_EPS_HZ),
        "WHOLE_SECOND_EPS_S": hex(tolerances::WHOLE_SECOND_EPS_S),
        "ECCENTRICITY_ZERO_EPS": hex(tolerances::ECCENTRICITY_ZERO_EPS),
        "VECTOR_NORM_ZERO_EPS": hex(tolerances::VECTOR_NORM_ZERO_EPS),
        "YAW_SINGULARITY_EPS_RAD": hex(tolerances::YAW_SINGULARITY_EPS_RAD),
        "GLONASS_TIME_EPS_S": hex(tolerances::GLONASS_TIME_EPS_S),
        "DOPPLER_GRID_EDGE_EPS_HZ": hex(tolerances::DOPPLER_GRID_EDGE_EPS_HZ),
        "SBAS_IGP_COORD_EPS_DEG": hex(tolerances::SBAS_IGP_COORD_EPS_DEG),
        "PPP_FREQUENCY_REL_EPS": hex(tolerances::PPP_FREQUENCY_REL_EPS),
        "PPP_FREQUENCY_ABS_EPS_HZ": hex(tolerances::PPP_FREQUENCY_ABS_EPS_HZ),
        "LAMBDA_REDUCTION_EPS": hex(tolerances::LAMBDA_REDUCTION_EPS),
        "REDUCED_ORBIT_SOLVER_TOL": hex(tolerances::REDUCED_ORBIT_SOLVER_TOL),
        "REDUCED_ORBIT_KEPLER_STEP_EPS_RAD": hex(tolerances::REDUCED_ORBIT_KEPLER_STEP_EPS_RAD),
    })
}

fn frame_section() -> Value {
    let pos = [4_027_894.0, 307_045.0, 4_919_474.0];
    let up = geocentric_up(pos);
    let east = geocentric_east(up);
    let (north, basis_east, basis_up) = geocentric_neu_basis(pos);

    let geo = Wgs84Geodetic::new(39.95_f64.to_radians(), (-75.16_f64).to_radians(), 100.0)
        .expect("valid geodetic");
    let itrf = geodetic_to_itrf(geo).expect("geodetic to itrf");
    let back = itrf_to_geodetic(itrf).expect("itrf to geodetic");
    let vel = ItrfVelocityMS::new(12.5, -34.25, 56.75).expect("valid velocity");

    let pos_obj = ItrfPositionM::new(pos[0], pos[1], pos[2]).expect("valid pos");

    json!({
        "positionM": hex3(pos),
        "geocentricUp": hex3(up),
        "geocentricEast": hex3(east),
        "geocentricNeu": {
            "north": hex3(north),
            "east": hex3(basis_east),
            "up": hex3(basis_up),
        },
        "itrfDisplay": pos_obj.to_string(),
        "geodeticInput": [hex(geo.lat_rad), hex(geo.lon_rad), hex(geo.height_m)],
        "geodeticToItrf": hex3(itrf.as_array()),
        "itrfToGeodetic": [hex(back.lat_rad), hex(back.lon_rad), hex(back.height_m)],
        "velocity": hex3(vel.as_array()),
    })
}

fn integrity_section() -> Value {
    let cov = [[4.0, 1.25], [1.25, 2.5]];
    let e95 = error_ellipse_2x2(cov, 0.95).expect("ellipse 95");
    let e1 = error_ellipse_2x2_unit(cov).expect("ellipse unit");

    let ga = [0.25, -0.5, 0.75, -0.125];
    let gb = [-0.1, 0.4, 0.2, 0.6];
    let sigmas = [1.5, 2.0, 0.8, 1.2];
    let sigma = metric_sigma(&ga, &sigmas);
    let cross = metric_cross(&ga, &gb, &sigmas);

    json!({
        "covariance": [hex(cov[0][0]), hex(cov[0][1]), hex(cov[1][0]), hex(cov[1][1])],
        "ellipse95": {
            "confidence": hex(e95.confidence),
            "chiSquareScale": hex(e95.chi_square_scale),
            "semiMajor": hex(e95.semi_major),
            "semiMinor": hex(e95.semi_minor),
            "orientationRad": hex(e95.orientation_rad),
        },
        "ellipseUnit": {
            "confidence": hex(e1.confidence),
            "chiSquareScale": hex(e1.chi_square_scale),
            "semiMajor": hex(e1.semi_major),
            "semiMinor": hex(e1.semi_minor),
            "orientationRad": hex(e1.orientation_rad),
        },
        "gainRowA": ga.iter().copied().map(hex).collect::<Vec<_>>(),
        "gainRowB": gb.iter().copied().map(hex).collect::<Vec<_>>(),
        "sigmasM": sigmas.iter().copied().map(hex).collect::<Vec<_>>(),
        "metricSigma": hex(sigma),
        "metricCross": hex(cross),
        "erfcInv025": hex(erfc_inv(0.25).expect("erfc_inv")),
        "normalQ196": hex(normal_q(1.96)),
        "normalQInv0025": hex(normal_q_inv(0.025).expect("normal_q_inv")),
    })
}

fn has_section() -> Value {
    let reception_gst = GnssWeekTow::new(TimeScale::Gst, 2300, 123_456.0).expect("gst");
    let ref_j2000_s = has_mt1_reference_j2000_s(reception_gst, 1200).expect("ref");

    let mask_block = HasMaskBlock {
        systems: vec![HasGnssMask {
            system: GnssSystem::Galileo,
            satellites: vec![1, 2],
            signals: vec![0, 4],
            cell_mask: None,
            nav_message: 0,
        }],
        reserved: 0,
    };
    let full_msg = HasMt1Message {
        header: HasMt1Header {
            toh_s: 1200,
            mask: true,
            orbit: true,
            clock_full_set: true,
            clock_subset: false,
            code_bias: true,
            phase_bias: true,
            reserved: 0,
            mask_id: 3,
            iod_set_id: 7,
        },
        mask: Some(mask_block),
        orbit: Some(HasOrbitBlock {
            validity_interval: 5,
            records: vec![
                HasOrbitCorrection {
                    sat: sat("E01"),
                    nav_message: 0,
                    iode: 42,
                    radial_m: Some(0.125),
                    along_m: Some(-0.24),
                    cross_m: Some(0.08),
                },
                HasOrbitCorrection {
                    sat: sat("E02"),
                    nav_message: 0,
                    iode: 43,
                    radial_m: None,
                    along_m: None,
                    cross_m: None,
                },
            ],
        }),
        clock_full_set: Some(HasClockBlock {
            validity_interval: 2,
            systems: vec![HasClockSystem {
                system: GnssSystem::Galileo,
                multiplier_index: 1,
            }],
            records: vec![
                HasClockCorrection {
                    sat: sat("E01"),
                    nav_message: 0,
                    correction_m: Some(0.5),
                    do_not_use: false,
                },
                HasClockCorrection {
                    sat: sat("E02"),
                    nav_message: 0,
                    correction_m: None,
                    do_not_use: true,
                },
            ],
        }),
        clock_subset: None,
        code_bias: Some(HasCodeBiasBlock {
            validity_interval: 5,
            records: vec![
                HasCodeBias {
                    sat: sat("E01"),
                    signal_id: 0,
                    bias_m: Some(0.4),
                },
                HasCodeBias {
                    sat: sat("E01"),
                    signal_id: 4,
                    bias_m: Some(-0.2),
                },
                HasCodeBias {
                    sat: sat("E02"),
                    signal_id: 0,
                    bias_m: None,
                },
                HasCodeBias {
                    sat: sat("E02"),
                    signal_id: 4,
                    bias_m: Some(0.1),
                },
            ],
        }),
        phase_bias: Some(HasPhaseBiasBlock {
            validity_interval: 5,
            records: vec![
                HasPhaseBias {
                    sat: sat("E01"),
                    signal_id: 0,
                    bias_cycles: Some(1.25),
                    discontinuity_indicator: 1,
                },
                HasPhaseBias {
                    sat: sat("E01"),
                    signal_id: 4,
                    bias_cycles: None,
                    discontinuity_indicator: 0,
                },
                HasPhaseBias {
                    sat: sat("E02"),
                    signal_id: 0,
                    bias_cycles: Some(-0.5),
                    discontinuity_indicator: 2,
                },
                HasPhaseBias {
                    sat: sat("E02"),
                    signal_id: 4,
                    bias_cycles: Some(0.75),
                    discontinuity_indicator: 0,
                },
            ],
        }),
        padding_bits: Vec::new(),
    };

    let full_bytes = full_msg.encode().expect("encode full HAS MT1");
    let (decoded, context) =
        HasMt1Message::decode_with_context(&full_bytes, None).expect("decode full");
    let context = context.expect("context yielded");

    let clock_only = HasMt1Message {
        header: HasMt1Header {
            toh_s: 1210,
            mask: false,
            orbit: false,
            clock_full_set: true,
            clock_subset: false,
            code_bias: false,
            phase_bias: false,
            reserved: 0,
            mask_id: 3,
            iod_set_id: 7,
        },
        mask: None,
        orbit: None,
        clock_full_set: Some(HasClockBlock {
            validity_interval: 2,
            systems: vec![HasClockSystem {
                system: GnssSystem::Galileo,
                multiplier_index: 0,
            }],
            records: vec![
                HasClockCorrection {
                    sat: sat("E01"),
                    nav_message: 0,
                    correction_m: Some(0.25),
                    do_not_use: false,
                },
                HasClockCorrection {
                    sat: sat("E02"),
                    nav_message: 0,
                    correction_m: Some(-0.125),
                    do_not_use: false,
                },
            ],
        }),
        clock_subset: None,
        code_bias: None,
        phase_bias: None,
        padding_bits: Vec::new(),
    };
    let clock_only_bytes = clock_only
        .encode_with_context(Some(&context))
        .expect("encode clock-only HAS MT1");
    let (decoded_clock_only, _) =
        HasMt1Message::decode_with_context(&clock_only_bytes, Some(&context))
            .expect("decode clock-only");

    let pb = decoded.phase_bias.as_ref().unwrap().records[0];
    let (pb_bias_m, pb_freq_hz) = match pb.conversion() {
        HasPhaseBiasConversion::Available {
            bias_m,
            frequency_hz,
        } => (bias_m, frequency_hz),
        other => panic!("unexpected conversion: {other:?}"),
    };

    let mut store = SsrCorrectionStore::new();
    let report = store
        .ingest_has_mt1_with_report(&decoded, reception_gst)
        .expect("ingest HAS MT1");

    json!({
        "sentinels": {
            "orbitRadialInvalid": HAS_ORBIT_RADIAL_INVALID,
            "orbitAlongCrossInvalid": HAS_ORBIT_ALONG_CROSS_INVALID,
            "clockInvalid": HAS_CLOCK_INVALID,
            "clockDoNotUse": HAS_CLOCK_DO_NOT_USE,
            "codeBiasInvalid": HAS_CODE_BIAS_INVALID,
            "phaseBiasInvalid": HAS_PHASE_BIAS_INVALID,
        },
        "dcmMultipliers": (0_u8..4).map(|i| hex(dcm_multiplier(i))).collect::<Vec<_>>(),
        "validityIntervals": (0_u8..=15).map(|i| has_validity_interval_s(i).map(hex)).collect::<Vec<_>>(),
        "referenceJ2000S": hex(ref_j2000_s),
        "fullBytes": full_bytes,
        "clockOnlyBytes": clock_only_bytes,
        "decodedClockOnlyE01M": hex(decoded_clock_only.clock_full_set.as_ref().unwrap().records[0].correction_m.unwrap()),
        "phaseBiasM": hex(pb_bias_m),
        "phaseBiasFreqHz": hex(pb_freq_hz),
        "ingestCodeRecords": report.code_records.len(),
        "ingestPhaseRecords": report.phase_records.len(),
        "ingestHasRefusals": report.has_refusals(),
    })
}

fn trim_grg_g01_g02(sp3_text: &str) -> String {
    let mut out = String::new();
    let mut epochs = 0usize;
    let mut keep_epoch = false;
    for line in sp3_text.lines() {
        if line.starts_with("#c") {
            out.push_str("#cP2020  6 24  0  0  0.00000000      12 TRACK IGb14 FIT GRGS\n");
        } else if line.starts_with("+   75") {
            out.push_str("+    2   G01G02  0  0  0  0  0  0  0  0  0  0  0  0  0  0  0\n");
        } else if line.starts_with("+ ") || line.starts_with("++") {
            continue;
        } else if line.starts_with("* ") {
            epochs += 1;
            keep_epoch = epochs <= 12;
            if keep_epoch {
                out.push_str(line);
                out.push('\n');
            }
        } else if line.starts_with('P') {
            if keep_epoch && (line.starts_with("PG01") || line.starts_with("PG02")) {
                out.push_str(line);
                out.push('\n');
            }
        } else if line.starts_with("EOF") {
            out.push_str("EOF\n");
        } else {
            out.push_str(line);
            out.push('\n');
            if line.starts_with("## ") {
                // Header lines come in fixed order; wait until after `+` line.
            }
        }
    }
    // Insert the matching `++` accuracy line right after `+    2`.
    out.replacen(
        "+    2   G01G02  0  0  0  0  0  0  0  0  0  0  0  0  0  0  0\n",
        "+    2   G01G02  0  0  0  0  0  0  0  0  0  0  0  0  0  0  0\n\
         ++         4  4  0  0  0  0  0  0  0  0  0  0  0  0  0  0  0\n",
        1,
    )
}

fn orbit_determination_section() -> Value {
    let sp3_text = trim_grg_g01_g02(&fixture_text("GRG0MGXFIN_20201760000_01D_15M_ORB.SP3"));
    let sp3 = Sp3::parse(sp3_text.as_bytes()).expect("parse trimmed GRG");
    let g01 = sat("G01");
    let g02 = sat("G02");
    let opts = OrbitFitOptions::default();

    let single_val =
        fit_sp3_precise_orbit_with_validity(&sp3, g01, &opts, ValidityMode::Permissive)
            .expect("single validity");
    let seed_fit = &single_val.value.fits[&g01];
    let seed = CartesianState::new(
        seed_fit.initial_state.epoch_tdb_seconds,
        seed_fit.initial_state.position_array(),
        seed_fit.initial_state.velocity_array(),
    );
    let with_seed =
        fit_sp3_precise_orbit_with_initial_state(&sp3, g01, seed, &opts).expect("with seed");
    let multi = fit_sp3_precise_orbits(&sp3, &[g01, g02], &opts).expect("multi");
    let all = fit_all_sp3_precise_orbits(&sp3, &opts).expect("all");

    let provider = TdbEarthOrientationProvider::new().with_validity(ValidityMode::Permissive);
    let ecef_val = fit_sp3_ecef_precise_orbit_with_validity(
        &sp3,
        g01,
        &provider,
        &opts,
        ValidityMode::Permissive,
    )
    .expect("ecef validity");

    let samples = sp3.precise_ephemeris_samples();
    let sample_orbits =
        fit_precise_ephemeris_sample_orbits(&samples, &[g01, g02], &opts).expect("sample orbits");

    let eop_provider = Iers2010EarthOrientationProvider::new(vec![
        Iers2010EopSample {
            mjd_utc: 59023,
            xp_arcsec: 0.0,
            yp_arcsec: 0.0,
            ut1_minus_utc_s: 0.0,
            lod_s: 0.0,
            dx_arcsec: 0.0,
            dy_arcsec: 0.0,
            pole_rates_rad_s: None,
        },
        Iers2010EopSample {
            mjd_utc: 59026,
            xp_arcsec: 0.0,
            yp_arcsec: 0.0,
            ut1_minus_utc_s: 0.0,
            lod_s: 0.0,
            dx_arcsec: 0.0,
            dy_arcsec: 0.0,
            pole_rates_rad_s: None,
        },
    ])
    .expect("eop provider")
    .with_validity(ValidityMode::Permissive);
    let g01_samples: Vec<_> = samples.into_iter().filter(|s| s.sat == g01).collect();
    let mut oriented = Vec::new();
    for i in 0..g01_samples.len() {
        let prev = &g01_samples[i.saturating_sub(1)];
        let next = &g01_samples[(i + 1).min(g01_samples.len() - 1)];
        let curr = &g01_samples[i];
        let dt = instant_j2000_s(&next.epoch) - instant_j2000_s(&prev.epoch);
        let vel = [
            (next.position_ecef_m[0] - prev.position_ecef_m[0]) / dt,
            (next.position_ecef_m[1] - prev.position_ecef_m[1]) / dt,
            (next.position_ecef_m[2] - prev.position_ecef_m[2]) / dt,
        ];
        let state_sample = sidereon_core::ephemeris::PreciseEphemerisStateSample::new(
            curr.sat,
            curr.epoch,
            curr.position_ecef_m,
            vel,
            curr.clock_s,
            None,
        );
        let t_tdb = instant_j2000_s(&curr.epoch);
        let orientation = eop_provider
            .orientation_at_tdb_seconds(t_tdb)
            .expect("orientation");
        oriented.push(OrientedPreciseEphemerisStateSample::new(
            state_sample,
            orientation,
        ));
    }
    let state_fit =
        fit_precise_ephemeris_state_sample_orbit(&oriented, g01, &opts).expect("state sample fit");

    let encode_fit = |fit: &sidereon_core::orbit_determination::OrbitFitSolution| {
        json!({
            "satellite": fit.satellite.to_string(),
            "initialEpochS": hex(fit.initial_state.epoch_tdb_seconds),
            "initialPositionKm": hex3(fit.initial_state.position_array()),
            "initialVelocityKmS": hex3(fit.initial_state.velocity_array()),
            "fitRms3dM": hex(fit.fit_rms_3d_m),
            "iterations": fit.iterations,
        })
    };

    json!({
        "singleValidity": {
            "degraded": single_val.degraded.map(|d| format!("{d:?}")),
            "fit": encode_fit(&single_val.value.fits[&g01]),
        },
        "withInitialState": encode_fit(&with_seed.fits[&g01]),
        "multiCount": multi.fits.len(),
        "allCount": all.fits.len(),
        "ecefValidity": {
            "degraded": ecef_val.degraded.map(|d| format!("{d:?}")),
            "fit": encode_fit(&ecef_val.value.fits[&g01]),
        },
        "sampleOrbitsG02": encode_fit(&sample_orbits.fits[&g02]),
        "stateSampleFit": encode_fit(&state_fit.fits[&g01]),
    })
}

fn sat_metadata_section() -> Value {
    let text = fixture_text("sat_metadata/igs_satellite_metadata.snx");
    let meta = SatelliteMetadata::parse(&text).expect("parse sat metadata");

    let epoch_2024 = MetadataEpoch::from_calendar(2024, 1, 1, 0).expect("epoch 2024");
    let epoch_2019_start = MetadataEpoch::new(2019, 1, 0).expect("2019 start");
    let epoch_2020_start = MetadataEpoch::new(2020, 1, 0).expect("2020 start");
    let g04 = sat("G04");
    let svn_g04 = meta.svn_at(g04, epoch_2024).expect("G04 assigned");
    let id_g04 = meta.identity_for_prn_at(g04, epoch_2024).expect("identity G04");
    let slot_g04 = meta.orbital_slot_at(svn_g04, epoch_2024).expect("slot G04");
    let com_g04 = meta.center_of_mass_at(svn_g04, epoch_2024).expect("com G04");
    let reassignments_2019 = meta.prn_reassignments(epoch_2019_start, epoch_2020_start);

    let r01 = sat("R01");
    let svn_r01 = meta.svn_at(r01, epoch_2024).expect("R01 assigned");
    let r01_ch = meta.frequency_channel_at(svn_r01, epoch_2024);

    let gps_catalog = from_sat_metadata_at(GnssSystem::Gps, &meta, epoch_2024);
    let glo_catalog = from_sat_metadata_at(GnssSystem::Glonass, &meta, epoch_2024);
    let glo_plain = dated_records(&glo_catalog.records);

    let omm_text = fixture_text("constellation/gps_ops_sample.json");
    let parsed_omm = parse_json_array(&omm_text).expect("parse gps_ops_sample");
    let celestrak = from_celestrak_omm(GnssSystem::Gps, &parsed_omm.omms).expect("celestrak");
    let overlaid = merge_sat_metadata_at(&celestrak, &meta, epoch_2024);
    let overlaid_plain = dated_records(&overlaid);

    let g04_history = meta.prn_history(g04);
    let g04_eccs: Vec<_> = meta.eccentricities_of(svn_g04).collect();
    let all_2024 = meta.satellites_at(epoch_2024);

    json!({
        "headerVersion": meta.header().version,
        "headerFileAgency": meta.header().file_agency,
        "counts": {
            "identifiers": meta.identifiers().len(),
            "orbitalSlots": meta.orbital_slots().len(),
            "prnAssignments": meta.prn_assignments().len(),
            "frequencyChannels": meta.frequency_channels().len(),
            "masses": meta.masses().len(),
            "centersOfMass": meta.centers_of_mass().len(),
            "eccentricities": meta.eccentricities().len(),
            "transmitPowers": meta.transmit_powers().len(),
            "otherBlocks": meta.other_blocks().len(),
            "satellitesAt2024": all_2024.len(),
        },
        "g04At2024": {
            "svn": svn_g04.to_string(),
            "noradId": id_g04.norad_id,
            "cosparId": id_g04.cospar_id,
            "block": id_g04.block,
            "launchDate": id_g04.launch_date.map(|e| e.to_string()),
            "decommissionEpoch": id_g04.decommission_epoch.map(|e| e.to_string()),
            "massKg": id_g04.mass_kg.map(hex),
            "txPowerW": id_g04.tx_power_w,
            "plane": slot_g04.plane.to_string(),
            "slot": slot_g04.slot,
            "centerOfMassM": hex3(com_g04),
            "historyCount": g04_history.len(),
            "eccentricityCount": g04_eccs.len(),
            "firstEccPosM": hex3(g04_eccs[0].position_m),
        },
        "g036Decommission": meta
            .decommission_epoch(Svn::from_str("G036").expect("G036"))
            .map(|e| e.to_string()),
        "reassignments2019Count": reassignments_2019.len(),
        "reassignments2019First": {
            "prn": reassignments_2019[0].prn.to_string(),
            "epoch": reassignments_2019[0].epoch.to_string(),
            "fromSvn": reassignments_2019[0].from_svn.to_string(),
            "fromEnd": reassignments_2019[0].from_end.to_string(),
            "toSvn": reassignments_2019[0].to_svn.to_string(),
        },
        "r01At2024": {
            "svn": svn_r01.to_string(),
            "channel": r01_ch,
        },
        "constellation": {
            "gpsCount": gps_catalog.records.len(),
            "gpsWithoutNorad": gps_catalog.without_norad_id.iter().map(ToString::to_string).collect::<Vec<_>>(),
            "gpsFirstSp3Id": gps_catalog.records[0].record.sp3_id,
            "gpsFirstSvn": gps_catalog.records[0].record.svn,
            "gpsFirstNorad": gps_catalog.records[0].record.norad_id,
            "gloCount": glo_catalog.records.len(),
            "gloPlainCount": glo_plain.len(),
            "gloOutOfBandChannels": glo_catalog.records.iter().filter(|r| {
                r.metadata.as_ref().and_then(|m| m.frequency_channel).is_some()
                    && r.record.fdma_channel.is_none()
            }).count(),
            "overlaidCount": overlaid.len(),
            "overlaidPlainCount": overlaid_plain.len(),
            "overlaidMatched": overlaid.iter().filter(|r| r.metadata.is_some()).count(),
            "overlaidConflicts": overlaid.iter().filter(|r| r.metadata_conflict.is_some()).count(),
            "overlaidFirstRecordSp3": overlaid_plain[0].sp3_id,
            "overlaidFirstRecordSvn": overlaid_plain[0].svn,
        },
    })
}

fn encode_bf_accuracy(a: &BroadcastFitAccuracy) -> Value {
    json!({
        "positionMaxM": hex(a.position_max_m),
        "positionRmsM": hex(a.position_rms_m),
        "orbitUreMaxM": hex(a.orbit_ure_max_m),
        "orbitUreRmsM": hex(a.orbit_ure_rms_m),
        "clockMaxM": hex(a.clock_max_m),
        "clockRmsM": hex(a.clock_rms_m),
        "ureMaxM": hex(a.ure_max_m),
        "ureRmsM": hex(a.ure_rms_m),
    })
}

fn encode_bf_record(r: &BroadcastRecord) -> Value {
    let e = &r.elements;
    let c = &r.clock;
    json!({
        "satellite": r.satellite_id.to_string(),
        "week": r.week,
        "toeSow": hex(e.toe_sow),
        "sqrtA": hex(e.sqrt_a),
        "e": hex(e.e),
        "m0": hex(e.m0),
        "deltaN": hex(e.delta_n),
        "omega0": hex(e.omega0),
        "i0": hex(e.i0),
        "omega": hex(e.omega),
        "omegaDot": hex(e.omega_dot),
        "idot": hex(e.idot),
        "cuc": hex(e.cuc),
        "cus": hex(e.cus),
        "crc": hex(e.crc),
        "crs": hex(e.crs),
        "cic": hex(e.cic),
        "cis": hex(e.cis),
        "af0": hex(c.af0),
        "af1": hex(c.af1),
        "af2": hex(c.af2),
        "tocSow": hex(c.toc_sow),
        "adotMS": r.cnav.map(|v| hex(v.adot_m_s)),
        "deltaN0DotRadS2": r.cnav.map(|v| hex(v.delta_n0_dot_rad_s2)),
    })
}

fn encode_bf_fit(fit: &BroadcastFit) -> Value {
    json!({
        "float": {
            "record": encode_bf_record(&fit.float.record),
            "accuracy": encode_bf_accuracy(&fit.float.accuracy),
        },
        "quantized": {
            "record": encode_bf_record(&fit.quantized.record),
            "accuracy": encode_bf_accuracy(&fit.quantized.accuracy),
        },
        "sampleCount": fit.sample_count,
        "status": fit.status,
        "nfev": fit.nfev,
        "njev": fit.njev,
        "cost": hex(fit.cost),
        "optimality": hex(fit.optimality),
    })
}

fn broadcast_fit_section() -> Value {
    let sp3_2026 = Sp3::parse(
        fixture_text("sp3/IGS0OPSULT_20261791200_02D_15M_ORB_G01_G03_2130_0530.SP3").as_bytes(),
    )
    .expect("parse 2026 SP3");
    let nav_2026 = BroadcastEphemeris::from_nav(&fixture_text(
        "nav/BRD400DLR_S_20261800000_01H_MN_trim.rnx",
    ))
    .expect("parse 2026 NAV");

    let g01 = sat("G01");
    let g01_lnav_rec = nav_2026
        .records()
        .iter()
        .copied()
        .find(|r| r.satellite_id == g01 && r.message == NavMessage::GpsLnav)
        .expect("G01 LNAV record");
    let g01_cnav_rec = nav_2026
        .records()
        .iter()
        .copied()
        .find(|r| r.satellite_id == g01 && r.message == NavMessage::GpsCnav)
        .expect("G01 CNAV record");

    let lnav_opts = BroadcastFitOptions::for_message(BroadcastFitMessage::GpsLnav);
    let cnav_opts = BroadcastFitOptions::for_message(BroadcastFitMessage::GpsCnav);

    let fit_lnav = fit_broadcast_ephemeris(&sp3_2026, g01, g01_lnav_rec.toe, &lnav_opts)
        .expect("fit G01 LNAV");
    let fit_cnav = fit_broadcast_ephemeris(&sp3_2026, g01, g01_cnav_rec.toe, &cnav_opts)
        .expect("fit G01 CNAV");

    let acc_lnav_tx = broadcast_record_fit_accuracy(&sp3_2026, &g01_lnav_rec, &lnav_opts)
        .expect("acc G01 LNAV tx");
    let acc_cnav_tx = broadcast_record_fit_accuracy(&sp3_2026, &g01_cnav_rec, &cnav_opts)
        .expect("acc G01 CNAV tx");

    let q_lnav = quantize_broadcast_record(&g01_lnav_rec).expect("quantize LNAV");
    let q_cnav = quantize_broadcast_record(&g01_cnav_rec).expect("quantize CNAV");

    // Also test broadcast-fit on 2020 CODE SP3 via PreciseEphemerisInterpolant
    let sp3_2020 = Sp3::parse(
        fixture_text("sp3/made_up_day_20201770000_01D_05M.sp3").as_bytes(),
    )
    .expect("parse 2020 CODE SP3");
    let samples_2020 = PreciseEphemerisSamples::from_samples(sp3_2020.precise_ephemeris_samples())
        .expect("samples 2020");
    let interp_2020 = PreciseEphemerisInterpolant::from_precise_ephemeris_samples(&samples_2020);
    let toe_2020 = GnssWeekTow::new(TimeScale::Gpst, 2111, 345_600.0 + 14_400.0).expect("toe 2020");
    let fit_2020 = fit_broadcast_ephemeris(&interp_2020, g01, toe_2020, &lnav_opts)
        .expect("fit 2020 G01");

    json!({
        "constants": {
            "GPS_CNAV_A_REF_M": hex(GPS_CNAV_A_REF_M),
            "GPS_CNAV_OMEGA_DOT_REF_SEMICIRCLES_S": hex(GPS_CNAV_OMEGA_DOT_REF_SEMICIRCLES_S),
            "lnavNominalFitIntervalS": hex(BroadcastFitMessage::GpsLnav.nominal_fit_interval_s()),
            "cnavNominalFitIntervalS": hex(BroadcastFitMessage::GpsCnav.nominal_fit_interval_s()),
            "lnavReferenceTimeStepS": hex(BroadcastFitMessage::GpsLnav.reference_time_step_s()),
            "cnavReferenceTimeStepS": hex(BroadcastFitMessage::GpsCnav.reference_time_step_s()),
        },
        "g01LnavFit": encode_bf_fit(&fit_lnav),
        "g01CnavFit": encode_bf_fit(&fit_cnav),
        "g01LnavTxAccuracy": encode_bf_accuracy(&acc_lnav_tx),
        "g01CnavTxAccuracy": encode_bf_accuracy(&acc_cnav_tx),
        "g01LnavQuantized": encode_bf_record(&q_lnav),
        "g01CnavQuantized": encode_bf_record(&q_cnav),
        "day2020G01LnavFit": encode_bf_fit(&fit_2020),
    })
}

fn encode_season_span(s: &SeasonSpan) -> Value {
    json!({
        "entryS": hex(s.entry_s),
        "exitS": hex(s.exit_s),
        "entryInWindow": s.entry_in_window,
        "exitInWindow": s.exit_in_window,
        "entryBetaRad": hex(s.entry_beta_rad),
        "exitBetaRad": hex(s.exit_beta_rad),
        "minAbsBetaRad": hex(s.min_abs_beta_rad),
        "minAbsBetaEpochS": hex(s.min_abs_beta_epoch_s),
        "durationS": hex(s.duration_s()),
    })
}

fn encode_shadow_pass(p: &ShadowPass) -> Value {
    json!({
        "penumbraEntryS": hex(p.penumbra_entry_s),
        "penumbraExitS": hex(p.penumbra_exit_s),
        "umbraEntryS": p.umbra_entry_s.map(hex),
        "umbraExitS": p.umbra_exit_s.map(hex),
        "deepestS": hex(p.deepest_s),
        "betaRad": hex(p.beta_rad),
        "durationS": hex(p.duration_s),
        "umbraDurationS": hex(p.umbra_duration_s),
    })
}

fn encode_eclipse_season(s: &EclipseSeason) -> Value {
    json!({
        "span": encode_season_span(&s.span),
        "passCount": s.passes.len(),
        "firstPass": s.passes.first().map(encode_shadow_pass),
        "longestPass": s.longest_pass().map(encode_shadow_pass),
    })
}

fn eclipse_season_section() -> Value {
    let start = 25.0 * 365.25 * 86_400.0;
    let orbits: Vec<EcksteinHechlerPropagator> = [0.0_f64, 60.0]
        .into_iter()
        .map(|raan_deg| {
            EcksteinHechlerPropagator::from_mean_elements_with_terms(
                start,
                CircularElements {
                    a_km: 26_560.0,
                    ex: 0.0,
                    ey: 0.0,
                    i_rad: 55.0_f64.to_radians(),
                    raan_rad: raan_deg.to_radians(),
                    mean_latitude_argument_rad: 0.0,
                },
                &ZonalHarmonics::earth(),
                EcksteinHechlerTerms::Orekit,
            )
            .expect("eckstein hechler orbit")
        })
        .collect();
    let traj0 = OrbitAttitudeTrajectory::from_eckstein_hechler(&orbits[0]);
    let sample0 = traj0.sample(start).expect("sample at start");

    let sphere = SeasonOptions::default().with_earth(EarthShadowModel::Spherical);
    let opts_no_passes = sphere.with_shadow_passes(false);
    let geom = season_geometry(&sample0, &sphere).expect("season geometry");
    let geom_oblate = season_geometry(
        &sample0,
        &sphere.with_earth(EarthShadowModel::Wgs84Oblate),
    )
    .expect("season geometry oblate");

    let end_200d = start + 200.0 * 86_400.0;
    let seasons_200d =
        eclipse_seasons(&traj0, start, end_200d, &opts_no_passes).expect("eclipse seasons 200d");
    let umbra_200d = eclipse_seasons(
        &traj0,
        start,
        end_200d,
        &opts_no_passes.with_limit(EclipseSeasonLimit::Umbra),
    )
    .expect("umbra seasons 200d");
    let beta_200d = eclipse_seasons(
        &traj0,
        start,
        end_200d,
        &opts_no_passes.with_limit(EclipseSeasonLimit::Beta {
            limit_rad: 10.0_f64.to_radians(),
        }),
    )
    .expect("beta seasons 200d");

    // 2-day window centered on the first eclipse season minimum |beta| with shadow passes enabled.
    let mid = seasons_200d[0].span.min_abs_beta_epoch_s;
    let seasons_passes = eclipse_seasons(&traj0, mid - 86_400.0, mid + 86_400.0, &sphere)
        .expect("eclipse seasons with passes");

    let law_iif = GnssAttitudeLaw::for_block(GnssBlock::GpsIIF, None).expect("GpsIIF law");
    let law_iii = GnssAttitudeLaw::for_block(GnssBlock::GpsIII, None).expect("GpsIII law");
    let law_bds2 =
        GnssAttitudeLaw::for_block(GnssBlock::Beidou2Meo, None).expect("Beidou2Meo law");

    let limits_iif = gnss_turn_limits(&law_iif).expect("limits iif");
    let limits_bds2 = gnss_turn_limits(&law_bds2).expect("limits bds2");
    let turn_opts = SeasonOptions::default();
    let turns_iif =
        gnss_turn_seasons(&law_iif, &traj0, start, end_200d, &turn_opts).expect("turns iif");
    let turns_bds2 = gnss_turn_seasons(&law_bds2, &traj0, start, end_200d, &turn_opts)
        .expect("turns bds2");

    let laws = [Some(law_iif), Some(law_iii), None];
    let constellation = constellation_seasons_serial(
        &laws,
        |i| OrbitAttitudeTrajectory::from_eckstein_hechler(&orbits[i % orbits.len()]),
        start,
        end_200d,
        &opts_no_passes,
    );
    let sat1 = constellation[1].as_ref().expect("sat 1");
    let sat2 = constellation[2].as_ref().expect("sat 2");

    let yaw_limit =
        yaw_rate_beta_limit_rad(0.00836_f64.to_radians(), 0.20_f64.to_radians()).expect("yaw lim");

    let encode_beta_limit = |limit: BetaLimit| match limit {
        BetaLimit::Fixed { limit_rad } => json!({ "kind": "fixed", "limitRad": hex(limit_rad) }),
        BetaLimit::YawRate { yaw_rate_rad_s } => {
            json!({ "kind": "yawRate", "yawRateRadS": hex(yaw_rate_rad_s) })
        }
        BetaLimit::Hysteresis {
            enter_rad,
            exit_rad,
        } => json!({
            "kind": "hysteresis",
            "enterRad": hex(enter_rad),
            "exitRad": hex(exit_rad),
        }),
        _ => unreachable!(),
    };

    json!({
        "startS": hex(start),
        "end200dS": hex(end_200d),
        "yawRateBetaLimitRad": hex(yaw_limit),
        "limitsIifNoon": limits_iif.noon.map(|t| encode_beta_limit(t.limit)),
        "limitsIifMidnight": limits_iif.midnight.map(|t| encode_beta_limit(t.limit)),
        "limitsBds2LowBeta": limits_bds2.low_beta.map(|t| encode_beta_limit(t.limit)),
        "geometry": {
            "betaRad": hex(geom.beta_rad),
            "penumbraFunctionRad": hex(geom.penumbra_function_rad),
            "umbraFunctionRad": hex(geom.umbra_function_rad),
            "penumbraClearanceRad": hex(geom.penumbra_clearance_rad),
            "umbraClearanceRad": hex(geom.umbra_clearance_rad),
            "eccentricity": hex(geom.eccentricity),
            "periodS": hex(geom.period_s),
            "noonRateRadS": geom.noon_rate_rad_s.map(hex),
            "midnightRateRadS": geom.midnight_rate_rad_s.map(hex),
            "oblatePenumbraClearanceRad": hex(geom_oblate.penumbra_clearance_rad),
        },
        "seasons200dCount": seasons_200d.len(),
        "seasons200dFirst": encode_eclipse_season(&seasons_200d[0]),
        "umbra200dFirst": encode_eclipse_season(&umbra_200d[0]),
        "beta200dFirst": encode_eclipse_season(&beta_200d[0]),
        "passesWindow": {
            "startS": hex(mid - 86_400.0),
            "endS": hex(mid + 86_400.0),
            "season": encode_eclipse_season(&seasons_passes[0]),
        },
        "turnsIif": {
            "noonCount": turns_iif.noon.len(),
            "midnightCount": turns_iif.midnight.len(),
            "noonFirst": encode_season_span(&turns_iif.noon[0].span),
            "midnightFirst": encode_season_span(&turns_iif.midnight[0].span),
        },
        "turnsBds2": {
            "lowBetaCount": turns_bds2.low_beta.len(),
            "lowBetaFirst": encode_season_span(&turns_bds2.low_beta[0].span),
        },
        "constellationSat1NoonFirst": encode_season_span(&sat1.turns.noon[0].span),
        "constellationSat2EclipseCount": sat2.eclipse.len(),
        "constellationSat2TurnsEmpty": sat2.turns.noon.is_empty() && sat2.turns.midnight.is_empty() && sat2.turns.low_beta.is_empty(),
    })
}

fn encode_error_stats(s: &ErrorStats) -> Value {
    json!({
        "rmsM": hex(s.rms_m),
        "meanM": hex(s.mean_m),
        "maxAbsM": hex(s.max_abs_m),
    })
}

fn encode_los(s: &LineOfSightErrorStats) -> Value {
    json!({
        "count": s.count,
        "rangeMaxAbsM": hex(s.range_max_abs_m),
        "rangeRmsM": hex(s.range_rms_m),
        "rangeRateMaxAbsMS": hex(s.range_rate_max_abs_m_s),
        "rangeRateRmsMS": hex(s.range_rate_rms_m_s),
        "codePhaseMaxAbsChips": hex(s.code_phase_max_abs_chips),
        "codePhaseRmsChips": hex(s.code_phase_rms_chips),
        "dopplerMaxAbsHz": hex(s.doppler_max_abs_hz),
        "dopplerRmsHz": hex(s.doppler_rms_hz),
    })
}

fn prediction_quality_section() -> Value {
    let fin = Sp3::parse(fixture_text("sp3/IGS0OPSFIN_20261330000_03H_15M_ORB.SP3").as_bytes())
        .expect("parse FIN");
    let ult_1800 = Sp3::parse(
        fixture_text("sp3/IGS0OPSULT_20261311800_02D_15M_ORB_2245_0415.SP3").as_bytes(),
    )
    .expect("parse ULT 1800");
    let ult_0000 = Sp3::parse(
        fixture_text("sp3/IGS0OPSULT_20261320000_02D_15M_ORB_2145_0415.SP3").as_bytes(),
    )
    .expect("parse ULT 0000");
    let mut brdc =
        BroadcastEphemeris::from_nav(&fixture_text("nav/BRDC00IGS_R_20261330000_ZIM2_GPS.rnx"))
            .expect("parse BRDC");
    brdc.set_selection_policy(
        sidereon_core::ephemeris::BroadcastSelectionPolicy::RtklibNearestReference,
    );

    let start_s = 831_902_400.0;
    let step_s = 900.0;
    let span = PredictionSpan::new(start_s, start_s + 12.0 * step_s, step_s).expect("span");
    let sats = [sat("G01"), sat("G02"), sat("G03")];

    // Default grid & options (Inertial triad, EpochSystemMedian clock datum).
    let default_opts = PredictionQualityOptions::default();
    let ult_vs_fin =
        assess_prediction(&ult_1800, &fin, &sats, &span, &default_opts).expect("ult vs fin");

    // Custom small equal-area grid, EarthFixed triad, Unadjusted clock datum, SP3 vs Broadcast truth.
    let small_grid = ReceiverGrid::equal_area(6, 12).expect("small grid");
    let mut custom_opts = PredictionQualityOptions::default();
    custom_opts.triad = TriadVelocity::EarthFixed;
    custom_opts.clock_datum = ClockDatum::Unadjusted;
    custom_opts.grid = small_grid.clone();
    custom_opts.elevation_mask_deg = 10.0;
    let ult_vs_brdc =
        assess_prediction(&ult_0000, &brdc, &[sat("G05")], &span, &custom_opts).expect("ult vs brdc");

    let continuity = prediction_continuity(&ult_1800, &ult_0000, &sats, &span, &default_opts)
        .expect("continuity");

    let g01_fin = &ult_vs_fin.per_satellite[0];
    let g01_ep0 = &g01_fin.epochs[0];
    let g01_brdc = &ult_vs_brdc.per_satellite[0];
    let g01_cont = &continuity.per_satellite[0];

    let small_positions: Vec<String> = small_grid
        .positions_ecef_m()
        .take(2)
        .flat_map(|p| [hex(p[0]), hex(p[1]), hex(p[2])])
        .collect();

    json!({
        "constants": {
            "MAX_SPAN_EPOCHS": MAX_SPAN_EPOCHS,
            "DEFAULT_GRID_LATITUDE_BANDS": DEFAULT_GRID_LATITUDE_BANDS,
            "DEFAULT_GRID_LONGITUDES": DEFAULT_GRID_LONGITUDES,
            "MAX_GRID_RECEIVERS": MAX_GRID_RECEIVERS,
        },
        "spanEpochsCount": span.epochs_j2000_s().len(),
        "smallGridCount": small_grid.receiver_count(),
        "smallGridFirstTwoPositions": small_positions,
        "ultVsFinG01": {
            "scored": g01_fin.coverage.scored,
            "clocked": g01_fin.coverage.clocked,
            "radial": g01_fin.radial.as_ref().map(encode_error_stats),
            "transverse": g01_fin.transverse.as_ref().map(encode_error_stats),
            "normal": g01_fin.normal.as_ref().map(encode_error_stats),
            "orbit3d": g01_fin.orbit_3d.as_ref().map(encode_error_stats),
            "sisreOrbit": g01_fin.sisre_orbit.as_ref().map(encode_error_stats),
            "clock": g01_fin.clock.as_ref().map(encode_error_stats),
            "sisre": g01_fin.sisre.as_ref().map(encode_error_stats),
            "losOrbit": g01_fin.line_of_sight_orbit.as_ref().map(encode_los),
            "los": g01_fin.line_of_sight.as_ref().map(encode_los),
            "ep0RadialM": hex(g01_ep0.components.radial_m),
            "ep0Orbit3dM": hex(g01_ep0.orbit_3d_m),
            "ep0ClockM": g01_ep0.clock_m.map(hex),
            "ep0ClockRateMS": g01_ep0.clock_rate_m_s.map(hex),
            "ep0SisreM": g01_ep0.sisre_m.map(hex),
        },
        "ultVsBrdcG05": {
            "scored": g01_brdc.coverage.scored,
            "orbit3d": g01_brdc.orbit_3d.as_ref().map(encode_error_stats),
            "clock": g01_brdc.clock.as_ref().map(encode_error_stats),
            "los": g01_brdc.line_of_sight.as_ref().map(encode_los),
        },
        "continuityG01": {
            "overlapEpochs": g01_cont.overlap_epochs,
            "overlapStartJ2000S": g01_cont.overlap_start_j2000_s.map(hex),
            "overlapEndJ2000S": g01_cont.overlap_end_j2000_s.map(hex),
            "orbit3dMaxM": g01_cont.orbit_3d_max_m.map(hex),
            "clockMaxAbsM": g01_cont.clock_max_abs_m.map(hex),
            "losOrbit": g01_cont.line_of_sight_orbit.as_ref().map(encode_los),
            "los": g01_cont.line_of_sight.as_ref().map(encode_los),
        },
    })
}

fn gaps_section() -> Value {
    // 1. Geometry quality classifier & thresholds
    let default_t = GeometryQualityThresholds::default();
    let strict_t = GeometryQualityThresholds {
        cond_cutoff: 100.0,
        gdop_cutoff: 4.0,
    };
    let encode_gq = |q: sidereon::geometry_quality::GeometryQuality| {
        json!({
            "tier": format!("{:?}", q.tier),
            "redundancy": q.redundancy,
            "rank": q.rank,
            "conditionNumber": hex(q.condition_number),
            "gdop": hex(q.gdop),
            "raimCheckable": q.raim_checkable,
            "covarianceValidated": q.covariance_validated,
        })
    };
    let gq = json!({
        "defaultThresholds": {
            "condCutoff": hex(default_t.cond_cutoff),
            "gdopCutoff": hex(default_t.gdop_cutoff),
        },
        "rankDeficient": encode_gq(classify(3, 4, 2, 50.0, 2.0, false, default_t)),
        "zeroRedundancyNoPrior": encode_gq(classify(4, 4, 0, 50.0, 2.0, false, default_t)),
        "zeroRedundancyWithPrior": encode_gq(classify(4, 4, 0, 50.0, 2.0, true, default_t)),
        "weakByCondStrict": encode_gq(classify(4, 4, 2, 120.0, 2.0, false, strict_t)),
        "nominalByCondDefault": encode_gq(classify(4, 4, 2, 120.0, 2.0, false, default_t)),
        "weakByGdopStrict": encode_gq(classify(4, 4, 2, 50.0, 4.5, false, strict_t)),
        "nominalStrict": encode_gq(classify(4, 4, 2, 50.0, 3.5, false, strict_t)),
    });

    // 2. Broadcast FDE with SBAS ionospheric grid & SolutionValidationOptions
    let esbc_obs = ObservationFile::parse(&fixture_text(
        "obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx",
    ))
    .expect("parse ESBC obs");
    let mut esbc_nav =
        BroadcastEphemeris::from_nav(&fixture_text("nav/ESBC00DNK_R_20201770000_01D_MN.rnx"))
            .expect("parse ESBC nav");
    esbc_nav.set_selection_policy(
        sidereon_core::ephemeris::BroadcastSelectionPolicy::RtklibNearestReference,
    );
    let gps_only_policy = SignalPolicy {
        codes: BTreeMap::from([(GnssSystem::Gps, vec!["C1C".to_string()])]),
    };
    let mut rinex_opts_gps = RinexSppOptions::new(gps_only_policy);
    rinex_opts_gps.troposphere_model = TroposphereModel::Rtklib;
    rinex_opts_gps.corrections = Corrections {
        ionosphere: true,
        troposphere: true,
    };
    let esbc_inputs =
        spp_inputs_from_rinex_obs(&esbc_obs, &esbc_nav, &rinex_opts_gps).expect("assemble ESBC");
    let base_inputs = esbc_inputs[0].inputs.clone();
    let mut fde_opts = FdeSppOptions::default();
    let mut validation = SolutionValidationOptions::default();
    validation.min_plausible_radius_m = 6_300_000.0;
    validation.max_plausible_radius_m = 6_500_000.0;
    validation.max_converged_residual_rms_m = 500.0;
    fde_opts.validation = validation;
    let fde_base = fde_spp(&esbc_nav, &base_inputs, false, &fde_opts).expect("broadcast FDE base");

    let mut igps = Vec::new();
    for lat in [45.0, 50.0, 55.0, 60.0, 65.0] {
        for lon in [0.0, 5.0, 10.0, 15.0, 20.0] {
            igps.push(SbasIgp {
                lat_deg: lat,
                lon_deg: lon,
                vertical_delay_m: 4.5,
                give_variance_m2: Some(0.25),
                t0_j2000_s: 0.0,
            });
        }
    }
    let mut sbas_inputs = base_inputs.clone();
    sbas_inputs.sbas_iono = Some(
        SbasIonoGrid::new(igps, 1)
            .with_variance_model(sidereon_core::sbas::SbasIonoVarianceModel::RtklibAgeScaled),
    );
    let fde_sbas = fde_spp(&esbc_nav, &sbas_inputs, false, &fde_opts).expect("broadcast FDE sbas");

    // 3. RINEX OBS SPP convenience with Sp3, RinexSppSource::with_broadcast_context, and RinexSppSource::new(&interp)
    let day_sp3 = Sp3::parse(
        fixture_text("sp3/made_up_day_20201770000_01D_05M.sp3").as_bytes(),
    )
    .expect("parse SP3");
    let day_interp = PreciseEphemerisInterpolant::from_sp3(&day_sp3);
    let mut rinex_opts_sp3 = RinexSppOptions::default_for(&esbc_obs).expect("default rinex opts");
    rinex_opts_sp3.troposphere_model = TroposphereModel::Rtklib;
    rinex_opts_sp3.galileo_ionosphere = GalileoIonosphereModel::GpsKlobuchar;
    rinex_opts_sp3.corrections = Corrections {
        ionosphere: true,
        troposphere: true,
    };
    let sp3_inputs =
        spp_inputs_from_rinex_obs(&esbc_obs, &day_sp3, &rinex_opts_sp3).expect("sp3 inputs");
    // Coefficients that give the delay of the night at every hour; an SP3 file has none.
    let mut night_inputs = sp3_inputs[0].inputs.clone();
    night_inputs.klobuchar = KlobucharCoeffs {
        alpha: [0.0; 4],
        beta: [72_000.0, 0.0, 0.0, 0.0],
    };
    let policy = sidereon_core::positioning::SolvePolicy::default();
    let sp3_sol =
        sidereon::solve_spp(&day_sp3, &night_inputs, true, policy).expect("sp3 epoch0");

    let composed = RinexSppSource::with_broadcast_context(&day_sp3, &esbc_nav);
    let composed_inputs =
        spp_inputs_from_rinex_obs(&esbc_obs, &composed, &rinex_opts_sp3).expect("composed inputs");
    let composed_batch =
        solve_spp_from_rinex_obs_exact(&composed, &esbc_obs, &rinex_opts_sp3, true)
            .expect("composed batch");
    let composed_sol = composed_batch[0].solution.as_ref().expect("composed epoch0");

    let interp_source = RinexSppSource::new(&day_interp);
    let interp_sol =
        sidereon::solve_spp(&interp_source, &night_inputs, true, policy).expect("interp epoch0");

    // 4. PPP auto-init float & fixed with non-SP3 ObservableEphemerisSource + RangeCorrections
    let ppp_fx: Value =
        serde_json::from_str(&fixture_text("ppp_esbc.json")).expect("parse ppp_esbc.json");
    let ppp_sp3 = Sp3::parse(
        fixture_text(&format!("sp3/{}", ppp_fx["sp3_file"].as_str().unwrap())).as_bytes(),
    )
    .expect("parse ppp sp3");
    let ppp_interp = PreciseEphemerisInterpolant::from_sp3(&ppp_sp3);
    let ppp_artifact = MmapPreciseEphemerisInterpolant::from_vec(
        ppp_sp3
            .precise_interpolant_store_bytes()
            .expect("ppp artifact bytes"),
    )
    .expect("open ppp artifact");

    let ppp_epochs: Vec<FloatEpoch> = ppp_fx["epochs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|ep| {
            let c = &ep["civil"];
            let observations = ep["observations"]
                .as_array()
                .unwrap()
                .iter()
                .map(|o| {
                    let token = o["satellite_id"].as_str().unwrap();
                    FloatObservation {
                        sat: sat(token),
                        satellite_id: token.to_string(),
                        ambiguity_id: o["ambiguity_id"].as_str().unwrap().to_string(),
                        code_m: o["code_m"].as_f64().unwrap(),
                        phase_m: o["phase_m"].as_f64().unwrap(),
                        freq1_hz: o["freq1_hz"].as_f64().unwrap(),
                        freq2_hz: o["freq2_hz"].as_f64().unwrap(),
                        glonass_channel: None,
                        signals: None,
                    }
                })
                .collect();
            FloatEpoch {
                epoch: CivilDateTime {
                    year: c["year"].as_i64().unwrap() as i32,
                    month: c["month"].as_u64().unwrap() as u8,
                    day: c["day"].as_u64().unwrap() as u8,
                    hour: c["hour"].as_u64().unwrap() as u8,
                    minute: c["minute"].as_u64().unwrap() as u8,
                    second: c["second"].as_f64().unwrap(),
                },
                jd_whole: ep["jd_whole"].as_f64().unwrap(),
                jd_fraction: ep["jd_fraction"].as_f64().unwrap(),
                t_rx_j2000_s: ep["t_rx_j2000_s"].as_f64().unwrap(),
                observations,
            }
        })
        .collect();

    let parse_weights = |w: &Value| MeasurementWeights {
        code: w["code"].as_f64().unwrap(),
        phase: w["phase"].as_f64().unwrap(),
        elevation_weighting: w["elevation_weighting"].as_bool().unwrap(),
    };
    let parse_tropo = |t: &Value| {
        if t["enabled"].as_bool().unwrap() {
            let met = Met::new(
                t["pressure_hpa"].as_f64().unwrap(),
                t["temperature_k"].as_f64().unwrap(),
                t["relative_humidity"].as_f64().unwrap(),
            )
            .expect("valid met");
            let mut out = TroposphereOptions::new(met);
            out.enabled = true;
            out.estimate_ztd = t["estimate_ztd"].as_bool().unwrap();
            out
        } else {
            TroposphereOptions::disabled()
        }
    };
    let parse_opts = |o: &Value| {
        let mut out = FloatSolveOptions::default();
        out.max_iterations = o["max_iterations"].as_u64().unwrap() as usize;
        out.position_tolerance_m = o["position_tolerance_m"].as_f64().unwrap();
        out.clock_tolerance_m = o["clock_tolerance_m"].as_f64().unwrap();
        out.ambiguity_tolerance_m = o["ambiguity_tolerance_m"].as_f64().unwrap();
        out.ztd_tolerance_m = o["ztd_tolerance_m"].as_f64().unwrap();
        out
    };
    let mut rc = RangeCorrections::disabled();
    rc.sat_clock_relativity = true;

    let float_cfg_rc = FloatSolveConfig::new(
        parse_weights(&ppp_fx["config"]["weights"]),
        parse_tropo(&ppp_fx["config"]["tropo"]),
        rc.clone(),
        parse_opts(&ppp_fx["config"]["opts"]),
        None,
        ppp_fx["config"]["residual_screen"].as_bool().unwrap(),
        false,
    );
    let mut fixed_amb = FixedAmbiguityOptions::new(
        ppp_fx["fixed_config"]["ambiguity"]["ratio_threshold"]
            .as_f64()
            .unwrap(),
    );
    fixed_amb.wavelengths_m = ppp_fx["fixed_config"]["ambiguity"]["wavelengths_m"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| (k.clone(), v.as_f64().unwrap()))
        .collect();
    fixed_amb.offsets_m = ppp_fx["fixed_config"]["ambiguity"]["offsets_m"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| (k.clone(), v.as_f64().unwrap()))
        .collect();
    let fixed_cfg_rc = FixedSolveConfig::new(
        parse_weights(&ppp_fx["fixed_config"]["weights"]),
        parse_tropo(&ppp_fx["fixed_config"]["tropo"]),
        rc.clone(),
        parse_opts(&ppp_fx["fixed_config"]["opts"]),
        None,
        fixed_amb,
        false,
    );

    let mut plain_start = PppAutoInitOptions::default();
    plain_start.spp_troposphere = false;
    plain_start.follow_ppp_troposphere = false;
    let ppp_float_interp = solve_ppp_auto_init_float(
        &ppp_interp,
        &ppp_epochs,
        plain_start.clone(),
        float_cfg_rc.clone(),
    )
    .expect("ppp auto init float interp");
    let ppp_float_canonical = solve_ppp_auto_init_float_with_strategy(
        &ppp_artifact,
        &ppp_epochs,
        plain_start.clone(),
        float_cfg_rc.clone(),
        PppAutoInitStrategy::Canonical,
    )
    .expect("ppp auto init float artifact canonical");
    let ppp_fixed_interp = solve_ppp_auto_init_fixed(
        &ppp_interp,
        &ppp_epochs,
        plain_start.clone(),
        float_cfg_rc.clone(),
        fixed_cfg_rc.clone(),
    )
    .expect("ppp auto init fixed interp");
    let ppp_fixed_canonical = solve_ppp_auto_init_fixed_with_strategy(
        &ppp_artifact,
        &ppp_epochs,
        plain_start.clone(),
        float_cfg_rc,
        fixed_cfg_rc,
        PppAutoInitStrategy::Canonical,
    )
    .expect("ppp auto init fixed artifact canonical");

    // 5. Sequential & Static RTK arc with receiver_antenna_corrections
    let default_update_opts = |ant: Option<ReceiverAntennaCorrections>| UpdateOpts {
        hold_sigma_m: 1.0e-4,
        position_tol_m: rtk_defaults::POSITION_TOL_M,
        ambiguity_tol_m: rtk_defaults::AMBIGUITY_TOL_M,
        max_iterations: rtk_defaults::MAX_ITERATIONS,
        process_noise_baseline_sigma_m: 0.0,
        dynamics_model: DynamicsModel::ConstantPosition,
        float_only_systems: Vec::new(),
        report_residuals: false,
        receiver_antenna_corrections: ant,
        ar_arming_sigma_m: None,
        search: SearchOpts {
            ratio_threshold: rtk_defaults::RATIO_THRESHOLD,
        },
    };
    let default_validated_opts = || ValidatedFixedSolveOpts {
        float: FloatSolveOpts {
            max_iterations: rtk_defaults::MAX_ITERATIONS,
            position_tol_m: rtk_defaults::POSITION_TOL_M,
            ambiguity_tol_m: rtk_defaults::AMBIGUITY_TOL_M,
        },
        fixed: FixedSolveOpts {
            max_iterations: rtk_defaults::MAX_ITERATIONS,
            position_tol_m: rtk_defaults::POSITION_TOL_M,
            ambiguity_tol_m: rtk_defaults::AMBIGUITY_TOL_M,
            ratio_threshold: rtk_defaults::RATIO_THRESHOLD,
            partial_ambiguity_resolution: false,
            partial_min_ambiguities: rtk_defaults::PARTIAL_MIN_AMBIGUITIES,
        },
        residual: ResidualValidationOpts {
            threshold_sigma: None,
            max_exclusions: 0,
        },
    };

    let rtk_fx: Value =
        serde_json::from_str(&fixture_text("rtk_wtzr.json")).expect("parse rtk_wtzr.json");
    let mut rtk_epochs = Vec::new();
    let mut rtk_wavelengths = BTreeMap::new();
    let mut rtk_offsets = BTreeMap::new();
    let l1_wl = 0.19029367279836487_f64;
    for ep in rtk_fx["epochs"].as_array().unwrap() {
        let mut base = Vec::new();
        let mut rover = Vec::new();
        let mut sat_pos = BTreeMap::new();
        let mut base_pos = BTreeMap::new();
        let mut rover_pos = BTreeMap::new();
        let vec3_of = |v: &Value| {
            let a = v.as_array().unwrap();
            [
                a[0].as_f64().unwrap(),
                a[1].as_f64().unwrap(),
                a[2].as_f64().unwrap(),
            ]
        };
        for row in ep["references"]
            .as_array()
            .unwrap()
            .iter()
            .chain(ep["nonref"].as_array().unwrap().iter())
        {
            let s = row["sat"].as_str().unwrap().to_string();
            rtk_wavelengths.insert(s.clone(), l1_wl);
            rtk_offsets.insert(s.clone(), 0.0);
            sat_pos.insert(s.clone(), vec3_of(&row["pos"]));
            base_pos.insert(s.clone(), vec3_of(&row["base_tx_pos"]));
            rover_pos.insert(s.clone(), vec3_of(&row["rover_tx_pos"]));
            base.push(RtkArcObservation {
                satellite_id: s.clone(),
                ambiguity_id: s.clone(),
                code_m: row["base_code_m"].as_f64().unwrap(),
                phase_m: row["base_phase_m"].as_f64().unwrap(),
                lli: None,
            });
            rover.push(RtkArcObservation {
                satellite_id: s.clone(),
                ambiguity_id: s,
                code_m: row["rover_code_m"].as_f64().unwrap(),
                phase_m: row["rover_phase_m"].as_f64().unwrap(),
                lli: None,
            });
        }
        rtk_epochs.push(RtkArcEpoch {
            base,
            rover,
            satellite_positions_m: sat_pos,
            base_satellite_positions_m: base_pos,
            rover_satellite_positions_m: rover_pos,
            velocity_mps: None,
            prediction_time_s: None,
            prediction_epoch: None,
        });
    }
    let base_arp = rtk_fx["base_arp_m"].as_array().unwrap();
    let base_arp_m = [
        base_arp[0].as_f64().unwrap(),
        base_arp[1].as_f64().unwrap(),
        base_arp[2].as_f64().unwrap(),
    ];
    let rtk_model = MeasModel {
        code_sigma_m: rtk_fx["model"]["code_sigma_m"].as_f64().unwrap(),
        phase_sigma_m: rtk_fx["model"]["phase_sigma_m"].as_f64().unwrap(),
        sagnac: rtk_fx["model"]["sagnac"].as_bool().unwrap(),
        stochastic: StochasticModel::Simple {
            elevation_weighting: rtk_fx["model"]["stochastic"]["elevation_weighting"]
                .as_bool()
                .unwrap_or(false),
        },
    };
    let antenna = ReceiverAntennaCorrections {
        base: ReceiverAntennaCalibration {
            pco_neu_m: [0.005, -0.003, 0.085],
            noazi_pcv_m: vec![(0.0, 0.0), (45.0, 0.004), (90.0, 0.012)],
            azi_pcv_m: Vec::new(),
        },
        rover: ReceiverAntennaCalibration {
            pco_neu_m: [-0.004, 0.006, 0.110],
            noazi_pcv_m: vec![(0.0, 0.0), (45.0, 0.002), (90.0, 0.008)],
            azi_pcv_m: vec![
                (0.0, 0.0, 0.0),
                (0.0, 90.0, 0.003),
                (180.0, 0.0, 0.0),
                (180.0, 90.0, -0.002),
                (360.0, 0.0, 0.0),
                (360.0, 90.0, 0.003),
            ],
        },
    };
    let rtk_arc_no_ant = RtkArcConfig::new(
        base_arp_m,
        BaselineReferenceSelection::Auto,
        rtk_model.clone(),
        100.0,
        1000.0,
        [0.0; 3],
        rtk_wavelengths.clone(),
        rtk_offsets.clone(),
        default_update_opts(None),
        RtkArcPreprocessing::default(),
    );
    let seq_no_ant = solve_rtk_arc(&rtk_epochs, &rtk_arc_no_ant).expect("seq no antenna");
    let static_no_ant = solve_static_rtk_arc(
        &rtk_epochs,
        &RtkStaticArcConfig::new(rtk_arc_no_ant, default_validated_opts()),
    )
    .expect("static no antenna");

    let rtk_arc_with_ant = RtkArcConfig::new(
        base_arp_m,
        BaselineReferenceSelection::Auto,
        rtk_model,
        100.0,
        1000.0,
        [0.0; 3],
        rtk_wavelengths,
        rtk_offsets,
        default_update_opts(Some(antenna)),
        RtkArcPreprocessing::default(),
    );
    let seq_with_ant = solve_rtk_arc(&rtk_epochs, &rtk_arc_with_ant).expect("seq with antenna");
    let static_with_ant = solve_static_rtk_arc(
        &rtk_epochs,
        &RtkStaticArcConfig::new(rtk_arc_with_ant, default_validated_opts()),
    )
    .expect("static with antenna");

    // 6. Wide-lane fixed RTK arc in both Sequential and Static modes with custom WideLaneOptions
    let wtzr_obs = ObservationFile::parse(&fixture_text(
        "obs/WTZR00DEU_R_20201770000_01D_30S_MO_120epoch.rnx",
    ))
    .expect("parse WTZR");
    let wtzz_obs = ObservationFile::parse(&fixture_text(
        "obs/WTZZ00DEU_R_20201770000_01D_30S_MO_120epoch.rnx",
    ))
    .expect("parse WTZZ");
    let mut dual_opts = RtkRinexDualArcOptions::gps_l1_l2_cw();
    dual_opts.max_epochs = Some(120);
    dual_opts.include_prediction_time = false;
    let dual_arc =
        build_dual_frequency_rinex_rtk_arc(&ppp_sp3, &wtzr_obs, &wtzz_obs, &dual_opts)
            .expect("build dual arc");
    let mut wl_opts = WideLaneOptions::new(5, 0.48);
    wl_opts.skip_short_fragments = true;
    let wl_cfg = RtkWideLaneArcConfig::new(
        base_arp_m,
        BaselineReferenceSelection::Auto,
        wl_opts,
        Some(RtkDualCycleSlipConfig::new(
            CycleSlipPolicy::SplitArc,
            CycleSlipOptions::default(),
        )),
    );
    let if_cfg = RtkIonosphereFreeArcConfig::new(
        base_arp_m,
        [0.0; 3],
        BaselineReferenceSelection::Auto,
        false,
    );
    let wl_arc_cfg = RtkArcConfig::new(
        base_arp_m,
        BaselineReferenceSelection::Auto,
        MeasModel {
            code_sigma_m: 0.5,
            phase_sigma_m: 0.005,
            sagnac: true,
            stochastic: StochasticModel::Simple {
                elevation_weighting: true,
            },
        },
        100.0,
        1000.0,
        [0.0; 3],
        BTreeMap::new(),
        BTreeMap::new(),
        default_update_opts(None),
        RtkArcPreprocessing::default(),
    );
    let wl_seq = solve_wide_lane_fixed_rtk_arc(
        &dual_arc.epochs,
        &RtkWideLaneFixedArcConfig::new(
            wl_cfg.clone(),
            if_cfg.clone(),
            RtkWideLaneFixedArcSolveConfig::Sequential(wl_arc_cfg.clone()),
        ),
    )
    .expect("wide-lane sequential");
    let wl_static = solve_wide_lane_fixed_rtk_arc(
        &dual_arc.epochs,
        &RtkWideLaneFixedArcConfig::new(
            wl_cfg,
            if_cfg,
            RtkWideLaneFixedArcSolveConfig::Static(RtkStaticArcConfig::new(
                wl_arc_cfg,
                default_validated_opts(),
            )),
        ),
    )
    .expect("wide-lane static");

    let (wl_seq_baseline, wl_seq_count, wl_seq_cycles) = match wl_seq {
        RtkWideLaneFixedArcSolution::Sequential(s) => (
            s.solution.final_state.baseline_m,
            s.solution.epochs.len(),
            s.metadata.wide_lane_ambiguities_cycles,
        ),
        _ => panic!("expected sequential wide-lane solution"),
    };
    let (wl_static_float, wl_static_fixed, wl_static_status, wl_static_cycles) = match wl_static {
        RtkWideLaneFixedArcSolution::Static(s) => (
            s.solution.float_solution.baseline_m,
            s.solution.fixed_solution.fixed_solution.baseline_m,
            format!(
                "{:?}",
                s.solution.fixed_solution.fixed_solution.search.integer_status
            ),
            s.metadata.wide_lane_ambiguities_cycles,
        ),
        _ => panic!("expected static wide-lane solution"),
    };

    json!({
        "geometryQuality": gq,
        "broadcastFde": {
            "basePositionM": hex3(fde_base.solution.position.as_array()),
            "baseRxClockS": hex(fde_base.solution.rx_clock_s),
            "baseExcluded": fde_base.excluded.iter().map(ToString::to_string).collect::<Vec<_>>(),
            "sbasPositionM": hex3(fde_sbas.solution.position.as_array()),
            "sbasRxClockS": hex(fde_sbas.solution.rx_clock_s),
            "sbasExcluded": fde_sbas.excluded.iter().map(ToString::to_string).collect::<Vec<_>>(),
        },
        "rinexObsSpp": {
            "sp3ObsCount": sp3_inputs[0].inputs.observations.len(),
            "sp3PositionM": hex3(sp3_sol.position.as_array()),
            "sp3RxClockS": hex(sp3_sol.rx_clock_s),
            "composedObsCount": composed_inputs[0].inputs.observations.len(),
            "composedPositionM": hex3(composed_sol.position.as_array()),
            "composedRxClockS": hex(composed_sol.rx_clock_s),
            "interpPositionM": hex3(interp_sol.position.as_array()),
            "interpRxClockS": hex(interp_sol.rx_clock_s),
        },
        "pppAutoInit": {
            "floatInterpPositionM": hex3(ppp_float_interp.position_m),
            "floatInterpClock0M": hex(ppp_float_interp.epoch_clocks_m[0]),
            "floatCanonicalPositionM": hex3(ppp_float_canonical.position_m),
            "floatCanonicalClock0M": hex(ppp_float_canonical.epoch_clocks_m[0]),
            "fixedInterpPositionM": hex3(ppp_fixed_interp.position_m),
            "fixedInterpStatus": format!("{:?}", ppp_fixed_interp.integer.integer_status),
            "fixedCanonicalPositionM": hex3(ppp_fixed_canonical.position_m),
            "fixedCanonicalStatus": format!("{:?}", ppp_fixed_canonical.integer.integer_status),
        },
        "rtkArcAntenna": {
            "seqNoAntBaselineM": hex3(seq_no_ant.final_state.baseline_m),
            "seqWithAntBaselineM": hex3(seq_with_ant.final_state.baseline_m),
            "staticNoAntFloatM": hex3(static_no_ant.float_solution.baseline_m),
            "staticNoAntFixedM": hex3(static_no_ant.fixed_solution.fixed_solution.baseline_m),
            "staticWithAntFloatM": hex3(static_with_ant.float_solution.baseline_m),
            "staticWithAntFixedM": hex3(static_with_ant.fixed_solution.fixed_solution.baseline_m),
        },
        "wideLaneRtk": {
            "sequentialEpochs": wl_seq_count,
            "sequentialFinalBaselineM": hex3(wl_seq_baseline),
            "sequentialWideLaneCycles": wl_seq_cycles,
            "staticFloatBaselineM": hex3(wl_static_float),
            "staticFixedBaselineM": hex3(wl_static_fixed),
            "staticIntegerStatus": wl_static_status,
            "staticWideLaneCycles": wl_static_cycles,
        },
    })
}

fn se_kind_str(kind: SatelliteEventKind) -> &'static str {
    match kind {
        SatelliteEventKind::Maneuver => "Maneuver",
        SatelliteEventKind::ClockJump => "ClockJump",
        SatelliteEventKind::Outage => "Outage",
        _ => unreachable!(),
    }
}

fn se_reason_str(reason: UntestedReason) -> &'static str {
    match reason {
        UntestedReason::TooFewSamples => "TooFewSamples",
        UntestedReason::GapTooLong => "GapTooLong",
        UntestedReason::FitFailed => "FitFailed",
        UntestedReason::ClockGap => "ClockGap",
        UntestedReason::BroadcastExtrapolation => "BroadcastExtrapolation",
        UntestedReason::IsolatedDataSet => "IsolatedDataSet",
        UntestedReason::RunEnd => "RunEnd",
        _ => unreachable!(),
    }
}

fn se_evidence_json(ev: &EventEvidence) -> Value {
    match *ev {
        EventEvidence::Sp3ManeuverFlag { records } => json!({
            "kind": "sp3ManeuverFlag",
            "records": records,
        }),
        EventEvidence::Sp3ClockEventFlag { records } => json!({
            "kind": "sp3ClockEventFlag",
            "records": records,
        }),
        EventEvidence::ProductDisagreement {
            separation_m,
            bound_m,
        } => json!({
            "kind": "productDisagreement",
            "separationM": hex(separation_m),
            "boundM": hex(bound_m),
        }),
        EventEvidence::HoldOutResidual {
            residual_m,
            tolerance_m,
        } => json!({
            "kind": "holdOutResidual",
            "residualM": hex(residual_m),
            "toleranceM": hex(tolerance_m),
        }),
        EventEvidence::ArcFitResidual {
            rms_3d_m,
            bound_m,
            samples,
        } => json!({
            "kind": "arcFitResidual",
            "rms3dM": hex(rms_3d_m),
            "boundM": hex(bound_m),
            "samples": samples,
        }),
        EventEvidence::BroadcastHealth { health, records } => json!({
            "kind": "broadcastHealth",
            "health": health,
            "records": records,
        }),
        EventEvidence::BroadcastUpload { toe_offset_s } => json!({
            "kind": "broadcastUpload",
            "toeOffsetS": hex(toe_offset_s),
        }),
        EventEvidence::BroadcastOrbitStep {
            separation_m,
            bound_m,
            semi_major_axis_step_m,
            along_track_delta_v_m_s,
        } => json!({
            "kind": "broadcastOrbitStep",
            "separationM": hex(separation_m),
            "boundM": hex(bound_m),
            "semiMajorAxisStepM": hex(semi_major_axis_step_m),
            "alongTrackDeltaVMS": hex(along_track_delta_v_m_s),
        }),
        EventEvidence::BroadcastClockStep { step_s, bound_s } => json!({
            "kind": "broadcastClockStep",
            "stepS": hex(step_s),
            "boundS": hex(bound_s),
        }),
        EventEvidence::ClockSeriesStep {
            step_s,
            noise_s,
            threshold_sigmas,
        } => json!({
            "kind": "clockSeriesStep",
            "stepS": hex(step_s),
            "noiseS": hex(noise_s),
            "thresholdSigmas": hex(threshold_sigmas),
        }),
        _ => unreachable!(),
    }
}

fn se_size_json(size: Option<EventSize>) -> Value {
    match size {
        None => Value::Null,
        Some(EventSize::PositionM(v)) => json!({ "kind": "positionM", "value": hex(v) }),
        Some(EventSize::AlongTrackDeltaVMS(v)) => {
            json!({ "kind": "alongTrackDeltaVMS", "value": hex(v) })
        }
        Some(EventSize::ClockS(v)) => json!({ "kind": "clockS", "value": hex(v) }),
        _ => unreachable!(),
    }
}

fn se_event_json(event: &SatelliteEvent) -> Value {
    json!({
        "satellite": event.satellite.to_string(),
        "kind": se_kind_str(event.kind),
        "startJ2000S": hex(event.start_j2000_s),
        "endJ2000S": event.end_j2000_s.map(hex),
        "evidence": event.evidence.iter().map(se_evidence_json).collect::<Vec<_>>(),
        "size": se_size_json(event.size()),
    })
}

fn se_untested_json(span: &UntestedInterval) -> Value {
    json!({
        "startJ2000S": hex(span.start_j2000_s),
        "endJ2000S": hex(span.end_j2000_s),
        "reason": se_reason_str(span.reason),
    })
}

fn se_arc_json(arc: &EventFreeArc) -> Value {
    json!({
        "satellite": arc.satellite.to_string(),
        "startJ2000S": hex(arc.start_j2000_s),
        "endJ2000S": hex(arc.end_j2000_s),
        "durationS": hex(arc.duration_s()),
    })
}

fn se_timeline_json(timeline: &SatelliteTimeline) -> Value {
    let clean_history: Vec<Value> = (0..timeline.events.len())
        .map(|i| match timeline.clean_history_after_s(i) {
            Some(v) => Value::String(hex(v)),
            None => Value::Null,
        })
        .collect();
    json!({
        "satellite": timeline.satellite.to_string(),
        "firstJ2000S": hex(timeline.first_j2000_s),
        "lastJ2000S": hex(timeline.last_j2000_s),
        "events": timeline.events.iter().map(se_event_json).collect::<Vec<_>>(),
        "untested": timeline.untested.iter().map(se_untested_json).collect::<Vec<_>>(),
        "cleanHistoryAfterS": clean_history,
        "arcsOrbit": timeline.event_free_arcs(FitTarget::Orbit).iter().map(se_arc_json).collect::<Vec<_>>(),
        "arcsClock": timeline.event_free_arcs(FitTarget::Clock).iter().map(se_arc_json).collect::<Vec<_>>(),
        "arcsOrbitAndClock": timeline.event_free_arcs(FitTarget::OrbitAndClock).iter().map(se_arc_json).collect::<Vec<_>>(),
    })
}

fn se_report_json(report: &SatelliteEventReport) -> Value {
    let satellites: Vec<String> = report.satellites.keys().map(ToString::to_string).collect();
    let mut timelines = serde_json::Map::new();
    for (id, tl) in &report.satellites {
        timelines.insert(id.to_string(), se_timeline_json(tl));
    }
    json!({
        "timeScale": report.time_scale.abbrev(),
        "satellites": satellites,
        "timelines": timelines,
        "events": report.events().map(se_event_json).collect::<Vec<_>>(),
        "arcsOrbit": report.event_free_arcs(FitTarget::Orbit).iter().map(se_arc_json).collect::<Vec<_>>(),
        "arcsClock": report.event_free_arcs(FitTarget::Clock).iter().map(se_arc_json).collect::<Vec<_>>(),
        "arcsOrbitAndClock": report.event_free_arcs(FitTarget::OrbitAndClock).iter().map(se_arc_json).collect::<Vec<_>>(),
    })
}

fn se_seed_json(seed: &PostEventSeed, probe_after_s: f64, probe_before_s: f64) -> Value {
    json!({
        "satellite": seed.satellite.to_string(),
        "epochJ2000S": hex(seed.epoch_j2000_s),
        "positionEcefM": hex3(seed.position_ecef_m),
        "velocityEcefMS": hex3(seed.velocity_ecef_m_s),
        "clockS": hex(seed.clock_s),
        "clockDriftSS": hex(seed.clock_drift_s_s),
        "toeJ2000S": hex(seed.toe_j2000_s),
        "transmittedJ2000S": hex(seed.transmitted_j2000_s),
        "postEventJ2000S": hex(seed.post_event_j2000_s),
        "issue": seed.issue_of_data.map(|i| i.issue),
        "svAccuracyM": seed.sv_accuracy_m.map(hex),
        "broadcastHistoryS": hex(seed.broadcast_history_s),
        "historyAtProbeAfterS": hex(seed.history_s_at(probe_after_s)),
        "historyAtProbeBeforeS": hex(seed.history_s_at(probe_before_s)),
    })
}

fn satellite_events_section() -> Value {
    let day4 = Sp3::from_str(&fixture_text(
        "sp3/IGS0OPSFIN_20240040000_01D_15M_ORB_G03_G04_G05.SP3",
    ))
    .expect("day4 SP3");
    let day5 = Sp3::from_str(&fixture_text(
        "sp3/IGS0OPSFIN_20240050000_01D_15M_ORB_G03_G04_G05.SP3",
    ))
    .expect("day5 SP3");
    let day6 = Sp3::from_str(&fixture_text(
        "sp3/IGS0OPSFIN_20240060000_01D_15M_ORB_G03_G04_G05.SP3",
    ))
    .expect("day6 SP3");
    let nav005 = BroadcastEphemeris::from_nav(&fixture_text(
        "nav/BRDC00IGS_R_20240050000_01D_MN_G03_G04_G05.rnx",
    ))
    .expect("nav005");

    let sp3_refs = [&day4, &day5, &day6];
    let sp3_orbit = sp3_orbit_events(&sp3_refs, &Sp3OrbitEventOptions::default())
        .expect("sp3_orbit_events");
    let sp3_clock =
        sp3_clock_events(&sp3_refs, &ClockJumpOptions::default()).expect("sp3_clock_events");
    let brdc_default =
        broadcast_events(&nav005, &BroadcastEventOptions::default()).expect("broadcast_events");

    let mut no_extrap = BroadcastEventOptions::default();
    no_extrap.max_extrapolation_s = 0.0;
    no_extrap.satellites = SatelliteSelection::System(GnssSystem::Gps);
    let brdc_no_extrap = broadcast_events(&nav005, &no_extrap).expect("broadcast_events no extrap");

    let combined_orbit_brdc = sp3_orbit
        .clone()
        .combine(brdc_default.clone())
        .expect("combine orbit + broadcast");
    let combined_orbit_clock = sp3_orbit
        .clone()
        .combine(sp3_clock.clone())
        .expect("combine orbit + clock");

    let synthetic_samples: Vec<ClockSample> = (0..40)
        .map(|index| {
            let elapsed_s = 30.0 * f64::from(index);
            let step_s = if index > 20 { 5.0e-9 } else { 0.0 };
            ClockSample::new(7.5e8 + elapsed_s, 1.0e-4 + 1.0e-11 * elapsed_s + step_s)
        })
        .collect();
    let clock_series_tl = clock_series_jumps(
        sat("G03"),
        &synthetic_samples,
        &ClockJumpOptions::default(),
    )
    .expect("clock_series_jumps");

    let oracle: Value = serde_json::from_str(&fixture_text("rtklib_ephpos_post_event_seed.json"))
        .expect("seed oracle");
    let cases = oracle["cases"].as_array().expect("oracle cases");
    let g03_brdc_event = &brdc_default.timeline(sat("G03")).expect("G03 brdc").events[0];
    let g03_sp3_event = &sp3_orbit.timeline(sat("G03")).expect("G03 sp3").events[0];
    let probe_after_s = j2000_seconds(2024, 1, 5, 18, 30, 18.0);
    let probe_before_s = j2000_seconds(2024, 1, 5, 12, 0, 0.0);

    let oracle_seeds: Vec<Value> = cases
        .iter()
        .enumerate()
        .map(|(index, case)| {
            let case = case.as_array().expect("case array");
            let frac_bits = u64::from_str_radix(case[1].as_str().expect("hex"), 16).expect("bits");
            let epoch_s = case[0].as_f64().expect("epoch") + f64::from_bits(frac_bits);
            let requested = (index > 0).then_some(epoch_s);
            let seed = post_event_broadcast_seed(
                &nav005,
                g03_brdc_event,
                requested,
                &BroadcastEventOptions::default(),
            )
            .expect("oracle seed");
            se_seed_json(&seed, probe_after_s, probe_before_s)
        })
        .collect();

    let sp3_event_seed = post_event_broadcast_seed(
        &nav005,
        g03_sp3_event,
        None,
        &BroadcastEventOptions::default(),
    )
    .expect("seed from sp3 event");

    let ult1800 = Sp3::from_str(&fixture_text(
        "sp3/IGS0OPSULT_20261311800_02D_15M_ORB_2245_0415.SP3",
    ))
    .expect("ult1800");
    let ult0000 = Sp3::from_str(&fixture_text(
        "sp3/IGS0OPSULT_20261320000_02D_15M_ORB_2145_0415.SP3",
    ))
    .expect("ult0000");
    let mut ult_opts = Sp3OrbitEventOptions::default();
    ult_opts.satellites = SatelliteSelection::Satellites(vec![sat("G01"), sat("G02")]);
    ult_opts.gap_fit = None;
    let ult_orbit = sp3_orbit_events(&[&ult1800, &ult0000], &ult_opts).expect("ult sp3_orbit");

    json!({
        "sp3Orbit": se_report_json(&sp3_orbit),
        "sp3Clock": se_report_json(&sp3_clock),
        "broadcastDefault": se_report_json(&brdc_default),
        "broadcastNoExtrap": se_report_json(&brdc_no_extrap),
        "combinedOrbitBroadcast": se_report_json(&combined_orbit_brdc),
        "combinedOrbitClock": se_report_json(&combined_orbit_clock),
        "clockSeriesSynthetic": se_timeline_json(&clock_series_tl),
        "postEventSeedsOracle": oracle_seeds,
        "postEventSeedFromSp3Event": se_seed_json(&sp3_event_seed, probe_after_s, probe_before_s),
        "ultOrbitSelected": se_report_json(&ult_orbit),
    })
}

fn main() {
    let doc = json!({
        "optionalClock": optional_clock_section(),
        "tolerances": tolerances_section(),
        "frame": frame_section(),
        "integrity": integrity_section(),
        "has": has_section(),
        "orbitDetermination": orbit_determination_section(),
        "satMetadata": sat_metadata_section(),
        "broadcastFit": broadcast_fit_section(),
        "eclipseSeason": eclipse_season_section(),
        "predictionQuality": prediction_quality_section(),
        "gaps": gaps_section(),
        "satelliteEvents": satellite_events_section(),
    });
    println!("{}", serde_json::to_string_pretty(&doc).unwrap());
}
