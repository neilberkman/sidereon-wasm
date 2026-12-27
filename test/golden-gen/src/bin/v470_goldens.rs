//! Bit-exact reference goldens for 4.7 engine additions and fixes.

use std::collections::BTreeMap;
use std::f64::consts::PI;
use std::path::Path;
use std::str::FromStr;
use std::sync::Arc;

use serde_json::{json, Value};
use sidereon_core::astro::almanac::{
    lunar_solar_eclipses_jd, moon_phase_deg_jd, moon_phases_jd, seasons_jd, AlmanacTimeScale,
    EphemerisSource,
};
use sidereon_core::astro::frames::iau2006::Iau2006Rotation;
use sidereon_core::astro::frames::transforms::{
    gcrs_to_itrs_compute, gcrs_to_itrs_matrix, greenwich_apparent_sidereal_time_radians,
    greenwich_mean_sidereal_time_radians, itrs_to_gcrs_compute, itrs_to_gcrs_matrix,
    teme_to_gcrs_compute, TemeStateKm,
};
use sidereon_core::astro::frames::{
    EarthOrientationProvider, PolarMotionSample, PolarMotionSeriesEarthOrientationProvider,
};
use sidereon_core::astro::propagator::analytic::{
    eckstein_hechler_mean_elements_with_terms, eckstein_hechler_osculating_elements_with_terms,
    CircularElements, EcksteinHechlerPropagator, EcksteinHechlerTerms, MeanConversionOptions,
    ZonalHarmonics,
};
use sidereon_core::astro::sgp4::{parse_tle_file, JulianDate as Sgp4JulianDate, OpsMode, Satellite};
use sidereon_core::astro::spk::Spk;
use sidereon_core::astro::state::CartesianState;
use sidereon_core::astro::tca::{
    screen_tca_catalog_serial, TcaCatalogEntry, TcaCatalogScreeningOptions, TcaWindow,
};
use sidereon_core::astro::time::civil::j2000_seconds;
use sidereon_core::astro::time::eop::{
    parse_eop_14_c04, parse_eop_20_c04, parse_finals2000a, parse_finals_iau1980,
    parse_iers_leap_second_dat, parse_leap_seconds_list, parse_tai_utc_dat, C04ConversionOptions,
    FinalsConversionOptions, MissingFieldPolicy,
};
use sidereon_core::astro::time::model::{GnssWeekTow, Instant, JulianDateSplit, TimeScale};
use sidereon_core::astro::time::{RtklibEpoch, TimeScales, TimeTables, ValidityMode};
use sidereon_core::data::{
    earth_orientation_archive_url, earth_orientation_cache_relpath, earth_orientation_filename,
    EarthOrientationProduct,
};
use sidereon_core::ephemeris::{
    BeidouSppSignal, BroadcastEphemeris, BroadcastSelectionPolicy, Sp3,
};
use sidereon_core::ils::{lambda_ils_search_with_options, LambdaSearchOptions};
use sidereon_core::positioning::{
    solve_with_doppler_velocity_with_options, solve_with_placement_pseudoranges, Corrections,
    DopplerEarthRotation, DopplerObservation, DopplerVelocityOptions, EphemerisSource as PosEph,
    KlobucharCoeffs, Observation, PseudorangeCode, QzssClock, SolveInputs, SppPlacementOptions,
    SurfaceMet, TroposphereModel,
};
use sidereon_core::quality::{fde_spp, FdeSppOptions};
use sidereon_core::rinex::nav::{parse_nav_file, NavItem};
use sidereon_core::rtk_filter::{
    RelposEpoch, RelposGlonassAmbiguityMode, RelposMode, RelposObservation, RelposOptions,
    RelposReceiver, RelposRoverFix, RelposStatus, RtklibRelpos,
};
use sidereon_core::sbas::message::{
    SbasBlock, SbasIgpDelay, SbasIgpMask, SbasIonoDelays, SbasMessage, SbasWireForm, SpareBits,
};
use sidereon_core::sbas::store::SbasCorrectionStore;
use sidereon_core::sbas::{SbasIgp, SbasIonoGrid, SbasIonoVarianceModel};
use trust_region_least_squares::data::{BuiltinResidual, DataProblem};
use trust_region_least_squares::lsq_linear::{lsq_linear_bvls, BvlsOptions, LeastSquaresStart};
use trust_region_least_squares::model::solve_model_with_options;
use trust_region_least_squares::nnls::{nnls, nnls_with_options, NnlsOptions};
use trust_region_least_squares::qp::{solve_dense_qp, QpOptions};
use trust_region_least_squares::trf::{
    DiffStep, FiniteDiffScaling, TrfSolveOptions, TrustRegionSubproblem, XScale,
};
use sidereon_core::atmosphere::{
    ionex_slant_delay, ionex_slant_delay_results, ionex_slant_delay_with_policy,
    GalileoNequickCoeffs, Ionex, IonexCoveragePolicy, IonexSlantPolicy, IonexSlantRequest,
    IonoModel, KlobucharParams,
};
use sidereon_core::atmosphere::troposphere::{
    tropo_mapping, tropo_slant, tropo_zenith, tropo_zwd_delay_xyz, zwd_zenith_wet_delay,
    AltitudeClamp, MappingModel, Met, TropoModel, ZwdEpoch, ZwdProfile, ZwdSlantOptions,
};
use sidereon_core::astro::covariance::Covariance6;
use sidereon_core::astro::forces::{DragParameters, SpaceWeather, SpaceWeatherSource};
use sidereon_core::astro::frames::{Iers2010EarthOrientationProvider, Iers2010EopSample};
use sidereon_core::astro::propagator::decay::{
    estimate_decay, estimate_decay_with_context, estimate_decay_with_source,
    estimate_decay_with_source_and_context, DecayConfig,
};
use sidereon_core::astro::propagator::{
    CovarianceFrame, CovariancePropagationOptions, ForceModelKind, IntegrationMethod,
    IntegratorKind, IntegratorOptions, LabeledCovariance6, PropagationContext, PropagationForceModel,
    StatePropagator,
};
use sidereon_core::astro::space_weather::{parse as parse_space_weather, SpaceWeatherPolicy};
use sidereon_core::dgnss::{solve_position as dgnss_solve_position, CodeObservation};
use sidereon_core::ephemeris::{
    check_continuity, merge as merge_sp3, ContinuityOptions, EpochWindow, MergeOptions,
    PreciseEphemerisSample, SpeedBound, StencilExtent,
};
use sidereon_core::observables::{
    emission_media_batch_at_j2000_s, EmissionMediaBatchOptions, ObservableIonosphereCorrection,
    ObservableTroposphereCorrection,
};
use sidereon_core::orbit_determination::{
    fit_inertial_orbit_parameters, fit_precise_ephemeris_sample_orbit, InertialPositionSample,
    OrbitFitOptions, OrbitParameterFitOptions,
};
use sidereon_core::bias::{BiasReadPolicy, BiasSet, ClockReferenceObservables};
use sidereon_core::ppp_corrections::{
    CivilDateTime as PppCivilDateTime, CodeBiasOptions, PppCorrectionsOptions,
};
use sidereon_core::precise_positioning::{
    build_ppp_lookup, build_ppp_lookup_with_validity, FloatEpoch, FloatObservation,
    FloatSolveConfig, FloatSolveOptions, FloatState, MeasurementWeights, RangeCorrections,
    TropoMapping, TroposphereOptions,
};
use sidereon_core::positioning::{RobustConfig, SolvePolicy};
use sidereon_core::quality::SolutionValidationOptions;
use sidereon_core::frame::{ItrfPositionM, Wgs84Geodetic};
use sidereon_core::frame_catalog::{
    plate_displacement, plate_motion_origin_rate_bias, plate_motion_poles, plate_rotation_pole,
    plate_velocity, plate_velocity_enu, propagate_position_on_plate, transform_between_epochs,
    PlateMotionModel, TectonicPlate, TerrestrialFrame, TerrestrialPositionM,
};
use sidereon_core::geodesic::{
    geodesic_polygon_area_perimeter, geodesic_polygon_area_perimeter_with,
    geodesic_polygon_with_holes_area_perimeter, geodesic_polygon_with_holes_area_perimeter_with,
    geodesic_polyline_length, GeodesicEllipsoid, GeodesicPolygon, GeodesicPolygonOptions,
};
use sidereon_core::geoid::{
    egm96_grid, GeoidGrid, GeoidGridSpec, GeoidInterpolation, GeoidLengthUnit, GeoidReference,
    GeoidReferenceFrame, GridRegistration, GridRowOrder, NGS_BIN_NODATA, NGS_BIN_NODATA_NEG,
    PROJ_GTX_NODATA,
};
use sidereon_core::gnss_almanac::{AlmanacParseOptions, AlmanacWriteOptions, GnssAlmanac};
use sidereon_core::igs_erp::{
    lunisolar_fundamental_arguments, zonal_tide_ut1r_correction, zonal_tide_ut1s_correction,
    ErpEvalOptions, ErpOutOfRangePolicy, ErpZonalTidePolicy, IgsErpFile,
};
use sidereon_core::nmea::{
    parse_messages as nmea_parse_messages, write_gns, write_gst, write_hdt, write_proprietary,
    write_rot, write_ths, write_vtg, Gns, GnsMode, Gst, Hdt, NmeaMessageBody, NmeaTalker, NmeaTime,
    ProprietarySentence, RmcStatus, Rot, Ths, ThsMode, Vtg,
};
use sidereon_core::{GnssSatelliteId, GnssSystem};
use sidereon_core::terrain::DtedInterpolation;
use sidereon_core::terrain_horizon::{
    horizon_mask, HorizonCoveragePolicy, HorizonEarthModel, HorizonMask, HorizonMaskOptions,
    HorizonSectorStatus, HorizonStation, HorizonVerdict, UnknownHorizonReason,
};
use sidereon_core::terrain_store::{dted_tree_to_mmap_store, MmapTerrain};

const DEG_TO_RAD: f64 = PI / 180.0;

fn f64_hex(v: f64) -> String {
    format!("{:016x}", v.to_bits())
}

fn hex_slice(values: &[f64]) -> Vec<String> {
    values.iter().map(|&v| f64_hex(v)).collect()
}

fn encode_hex_bytes(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut s, "{b:02x}");
    }
    s
}

fn ionex_batch_height_section(fixtures: &Path) -> Value {
    let bytes = std::fs::read(fixtures.join("synthetic_2map_7x7.20i")).unwrap();
    let ionex = Ionex::parse(&bytes).unwrap();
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

fn verdict_label(v: HorizonVerdict) -> &'static str {
    match v {
        HorizonVerdict::Blocked => "Blocked",
        HorizonVerdict::Clear => "Clear",
        HorizonVerdict::Unknown => "Unknown",
        _ => unreachable!(),
    }
}

fn serialize_horizon_mask(mask: &HorizonMask) -> Value {
    let sectors: Vec<Value> = mask
        .sectors()
        .iter()
        .map(|s| match s.status {
            HorizonSectorStatus::Known(p) => json!({
                "azimuthDegHex": f64_hex(s.azimuth_deg),
                "azimuthRadHex": f64_hex(s.azimuth_rad),
                "kind": "known",
                "elevationRadHex": f64_hex(p.elevation_rad),
                "elevationDegHex": f64_hex(p.elevation_deg()),
                "rangeMHex": f64_hex(p.range_m),
                "horizontalRangeMHex": f64_hex(p.horizontal_range_m),
            }),
            HorizonSectorStatus::Unknown(r) => {
                let reason = match r {
                    UnknownHorizonReason::AllSamplesVoid => json!({ "kind": "allSamplesVoid" }),
                    UnknownHorizonReason::MissingTile {
                        lat_index,
                        lon_index,
                    } => json!({
                        "kind": "missingTile",
                        "latIndex": lat_index,
                        "lonIndex": lon_index,
                    }),
                    UnknownHorizonReason::GeoidNoData => json!({ "kind": "geoidNoData" }),
                    _ => unreachable!(),
                };
                json!({
                    "azimuthDegHex": f64_hex(s.azimuth_deg),
                    "azimuthRadHex": f64_hex(s.azimuth_rad),
                    "kind": "unknown",
                    "reason": reason,
                })
            }
            _ => unreachable!(),
        })
        .collect();
    let geo = mask.observer_geodetic();
    json!({
        "len": mask.len(),
        "observerEcefMHex": hex_slice(&mask.observer_ecef_m().as_array()),
        "observerGeodeticHex": [
            f64_hex(geo.lat_rad),
            f64_hex(geo.lon_rad),
            f64_hex(geo.height_m),
        ],
        "sectors": sectors,
    })
}

fn terrain_horizon_section(fixtures: &Path) -> Value {
    let store_bytes = dted_tree_to_mmap_store(&fixtures.join("dted/tiles")).unwrap();
    let terrain = MmapTerrain::from_vec(store_bytes.clone()).unwrap();

    // 1) TerrainSurfaceDeg station strictly inside the 2-tile region (36..37N, 107..105W).
    let mut opts_deg = HorizonMaskOptions::default();
    opts_deg.azimuth_step_deg = 45.0;
    opts_deg.min_range_m = 500.0;
    opts_deg.max_range_m = 5_000.0;
    opts_deg.range_step_m = 500.0;
    opts_deg.antenna_height_m = 10.0;
    opts_deg.interpolation = DtedInterpolation::Bilinear;
    opts_deg.coverage = HorizonCoveragePolicy::RequireComplete;

    let station_deg = HorizonStation::terrain_surface_deg(36.5, -106.0).unwrap();
    let mask_deg = HorizonMask::compute(&terrain, station_deg, &opts_deg).unwrap();

    // 2) TerrainSurface (rad) station with NearestPosting.
    let mut opts_rad = opts_deg;
    opts_rad.interpolation = DtedInterpolation::NearestPosting;
    let station_rad =
        HorizonStation::terrain_surface_rad(36.5_f64.to_radians(), (-106.0_f64).to_radians())
            .unwrap();
    let mask_rad = horizon_mask(&terrain, station_rad, &opts_rad).unwrap();

    // 3) Geodetic station.
    let station_geo = HorizonStation::Geodetic(
        Wgs84Geodetic::new(36.5_f64.to_radians(), (-106.0_f64).to_radians(), 2500.0).unwrap(),
    );
    let mask_geo = HorizonMask::compute(&terrain, station_geo, &opts_deg).unwrap();

    // 4) ITRF station (using the observer ECEF from mask_geo).
    let station_itrf = HorizonStation::Itrf(mask_geo.observer_ecef_m());
    let mask_itrf = HorizonMask::compute(&terrain, station_itrf, &opts_deg).unwrap();

    // 5) AllowPartial crossing missing tile boundary (near north edge 36.99N).
    let mut opts_partial = opts_deg;
    opts_partial.azimuth_step_deg = 90.0;
    opts_partial.max_range_m = 4_000.0;
    opts_partial.range_step_m = 1_000.0;
    opts_partial.coverage = HorizonCoveragePolicy::AllowPartial;
    let station_edge = HorizonStation::terrain_surface_deg(36.99, -106.0).unwrap();
    let mask_partial_tile = HorizonMask::compute(&terrain, station_edge, &opts_partial).unwrap();

    // 6) Custom GeoidGrid with no-data cell in AllowPartial mode.
    let mut spec = GeoidGridSpec::new(36.0, -107.0, 0.5, 0.5, 3, 3);
    spec.reference = GeoidReference::egm96();
    // Row 2, Col 2 (37.0N, -106.0E) marked no-data (-9999.0); station at (36.4, -106.4) is valid.
    let samples = [
        -20.0, -20.5, -21.0, // lat 36.0
        -20.2, -20.7, -21.2, // lat 36.5
        -20.4, -20.9, -9999.0, // lat 37.0 (NE corner nodata)
    ];
    let nodata_grid = GeoidGrid::from_samples(&spec, &samples, Some(-9999.0)).unwrap();
    let mut opts_nodata = HorizonMaskOptions::default();
    opts_nodata.azimuth_step_deg = 90.0;
    opts_nodata.min_range_m = 5_000.0;
    opts_nodata.max_range_m = 25_000.0;
    opts_nodata.range_step_m = 5_000.0;
    opts_nodata.earth_model = HorizonEarthModel::Wgs84GeoidGrid(&nodata_grid);
    opts_nodata.coverage = HorizonCoveragePolicy::AllowPartial;
    let station_nodata_probe = HorizonStation::terrain_surface_deg(36.4, -106.4).unwrap();
    let mask_geoid_nodata =
        HorizonMask::compute(&terrain, station_nodata_probe, &opts_nodata).unwrap();

    // Target verdict tests on mask_deg: one low target, one high target.
    let obs = mask_deg.observer_ecef_m();
    let target_high = ItrfPositionM::new(obs.x_m * 1.1, obs.y_m * 1.1, obs.z_m * 1.1).unwrap();
    let target_low = ItrfPositionM::new(obs.x_m * 0.99, obs.y_m * 0.99, obs.z_m * 0.99).unwrap();

    json!({
        "dtedStoreHex": encode_hex_bytes(&store_bytes),
        "maskDeg": serialize_horizon_mask(&mask_deg),
        "maskRad": serialize_horizon_mask(&mask_rad),
        "maskGeo": serialize_horizon_mask(&mask_geo),
        "maskItrf": serialize_horizon_mask(&mask_itrf),
        "maskPartialTile": serialize_horizon_mask(&mask_partial_tile),
        "maskGeoidNodata": serialize_horizon_mask(&mask_geoid_nodata),
        "verdictDegClear": verdict_label(mask_deg.verdict_deg(45.0, 60.0).unwrap()),
        "verdictDegBlocked": verdict_label(mask_deg.verdict_deg(45.0, -45.0).unwrap()),
        "verdictPartialNorth": verdict_label(mask_partial_tile.verdict_deg(0.0, 10.0).unwrap()),
        "targetHighEcefM": target_high.as_array(),
        "targetHighVerdict": verdict_label(mask_deg.verdict_for_target(target_high).unwrap()),
        "targetLowEcefM": target_low.as_array(),
        "targetLowVerdict": verdict_label(mask_deg.verdict_for_target(target_low).unwrap()),
    })
}

fn geoid_section(fixtures: &Path) -> Value {
    let dir = fixtures.join("geoid");

    // 1) PROJ .gtx (PRVI, Alaska antimeridian, NRCan nodata, RAF18 Greenwich).
    let gtx_prvi = GeoidGrid::from_proj_gtx(&std::fs::read(dir.join("geoid18_prvi_window.gtx")).unwrap()).unwrap();
    let gtx_ak = GeoidGrid::from_proj_gtx(&std::fs::read(dir.join("geoid12b_alaska_antimeridian.gtx")).unwrap()).unwrap();
    let gtx_nd = GeoidGrid::from_proj_gtx(&std::fs::read(dir.join("nrcan_ht2_nodata_window.gtx")).unwrap()).unwrap();
    let gtx_raf = GeoidGrid::from_proj_gtx(&std::fs::read(dir.join("raf18_greenwich_window.gtx")).unwrap()).unwrap();

    // 2) NOAA NGS .bin (LE + BE PRVI, LE Alaska).
    let bin_prvi_le = GeoidGrid::from_ngs_bin_with_reference(
        &std::fs::read(dir.join("geoid18_prvi_window_le.bin")).unwrap(),
        GeoidReference::geoid18_prvi(),
    )
    .unwrap();
    let bin_prvi_be = GeoidGrid::from_ngs_bin_with_reference(
        &std::fs::read(dir.join("geoid18_prvi_window_be.bin")).unwrap(),
        GeoidReference::geoid18_prvi(),
    )
    .unwrap();
    let bin_ak_le = GeoidGrid::from_ngs_bin_with_reference(
        &std::fs::read(dir.join("geoid12b_alaska_antimeridian_le.bin")).unwrap(),
        GeoidReference::geoid12b_alaska(),
    )
    .unwrap();

    // 3) ISG 2.0 (DMS + deg).
    let isg_dms = GeoidGrid::from_isg(&std::fs::read(dir.join("colfftwg2020_dms_window.isg")).unwrap()).unwrap();
    let isg_deg = GeoidGrid::from_isg(&std::fs::read(dir.join("qgeoidcol2023_deg_window.isg")).unwrap()).unwrap();

    // Midpoints of each grid for interpolation tests.
    let mid = |g: &GeoidGrid| {
        (
            0.5 * (g.node_lat_min_deg() + g.node_lat_max_deg()) + 0.13 * g.dlat_deg(),
            0.5 * (g.node_lon_min_deg() + g.node_lon_max_deg()) + 0.27 * g.dlon_deg(),
        )
    };
    let (prvi_lat, prvi_lon) = mid(&bin_prvi_le);
    let (ak_lat, ak_lon) = mid(&bin_ak_le);
    let (raf_lat, raf_lon) = mid(&gtx_raf);
    let (dms_lat, dms_lon) = mid(&isg_dms);
    let (deg_lat, deg_lon) = mid(&isg_deg);

    // Find a nodata node in nrcan_ht2_nodata_window.gtx and a valid interior cell.
    let mut nd_cell = None;
    for r in 0..gtx_nd.n_lat() {
        for c in 0..gtx_nd.n_lon() {
            if gtx_nd.is_nodata(r, c) {
                nd_cell = Some((
                    gtx_nd.node_lat_min_deg() + (r as f64) * gtx_nd.dlat_deg(),
                    gtx_nd.node_lon_min_deg() + (c as f64) * gtx_nd.dlon_deg(),
                ));
                break;
            }
        }
        if nd_cell.is_some() {
            break;
        }
    }
    let (nd_lat, nd_lon) = nd_cell.unwrap();

    // Cell-centered & from_samples grid (NorthToSouth, Feet, nodata=-999).
    let mut spec = GeoidGridSpec::new(40.0, -105.0, 1.0, 1.0, 3, 3);
    spec.registration = GridRegistration::CellCentered;
    spec.row_order = GridRowOrder::NorthToSouth;
    spec.unit = GeoidLengthUnit::Feet;
    spec.reference = GeoidReference::new(
        GeoidReferenceFrame::Itrf2020,
        sidereon_core::geoid::VerticalDatum::Named("TEST-DATUM".to_string()),
    );
    let sample_vals = [
        70.0, 80.0, 90.0, // north row (lat 42.5)
        40.0, 50.0, 60.0, // mid row (lat 41.5)
        10.0, 20.0, -999.0, // south row (lat 40.5), SE nodata
    ];
    let cell_grid = GeoidGrid::from_samples(&spec, &sample_vals, Some(-999.0)).unwrap();

    let egm = egm96_grid();

    json!({
        "constants": {
            "projGtxNodata": PROJ_GTX_NODATA,
            "ngsBinNodata": NGS_BIN_NODATA,
            "ngsBinNodataNeg": NGS_BIN_NODATA_NEG,
        },
        "egm96Grid": {
            "nLat": egm.n_lat(),
            "nLon": egm.n_lon(),
            "boulderUndulationHex": f64_hex(egm.undulation_checked_deg(40.015, -105.2705, GeoidInterpolation::Bilinear).unwrap()),
            "boulderOrthoHex": f64_hex(egm.orthometric_height_checked_deg(1655.0, 40.015, -105.2705, &GeoidReferenceFrame::Wgs84, GeoidInterpolation::Bilinear).unwrap()),
            "boulderEllipHex": f64_hex(egm.ellipsoidal_height_checked_deg(1670.0, 40.015, -105.2705, &GeoidReferenceFrame::Wgs84, GeoidInterpolation::Bilinear).unwrap()),
        },
        "prvi": {
            "latDeg": prvi_lat,
            "lonDeg": prvi_lon,
            "nLat": bin_prvi_le.n_lat(),
            "nLon": bin_prvi_le.n_lon(),
            "gtxBilinearHex": f64_hex(gtx_prvi.undulation_checked_deg(prvi_lat, prvi_lon, GeoidInterpolation::Bilinear).unwrap()),
            "gtxFusedHex": f64_hex(gtx_prvi.undulation_checked_deg(prvi_lat, prvi_lon, GeoidInterpolation::BilinearProjFused).unwrap()),
            "binLeBiquadHex": f64_hex(bin_prvi_le.undulation_biquadratic_deg(prvi_lat, prvi_lon).unwrap()),
            "binBeBiquadHex": f64_hex(bin_prvi_be.undulation_biquadratic_deg(prvi_lat, prvi_lon).unwrap()),
            "binLeIntgHex": f64_hex(bin_prvi_le.undulation_ngs_intg_deg(prvi_lat, prvi_lon).unwrap()),
            "binLeIntgRadHex": f64_hex(bin_prvi_le.undulation_ngs_intg_rad(prvi_lat.to_radians(), prvi_lon.to_radians()).unwrap()),
            "binLeOrthoNad83Hex": f64_hex(bin_prvi_le.orthometric_height_checked_deg(100.0, prvi_lat, prvi_lon, &GeoidReferenceFrame::Nad83_2011, GeoidInterpolation::NgsIntgSpline).unwrap()),
            "binLeEllipNad83Hex": f64_hex(bin_prvi_le.ellipsoidal_height_checked_deg(140.0, prvi_lat, prvi_lon, &GeoidReferenceFrame::Nad83_2011, GeoidInterpolation::NgsIntgSpline).unwrap()),
        },
        "alaska": {
            "latDeg": ak_lat,
            "lonDeg": ak_lon,
            "gtxBilinearHex": f64_hex(gtx_ak.undulation_checked_deg(ak_lat, ak_lon, GeoidInterpolation::Bilinear).unwrap()),
            "binBiquadHex": f64_hex(bin_ak_le.undulation_biquadratic_deg(ak_lat, ak_lon).unwrap()),
            "binIntgHex": f64_hex(bin_ak_le.undulation_ngs_intg_deg(ak_lat, ak_lon).unwrap()),
        },
        "raf18": {
            "latDeg": raf_lat,
            "lonDeg": raf_lon,
            "bilinearHex": f64_hex(gtx_raf.undulation_checked_deg(raf_lat, raf_lon, GeoidInterpolation::Bilinear).unwrap()),
            "biquadHex": f64_hex(gtx_raf.undulation_biquadratic_deg(raf_lat, raf_lon).unwrap()),
        },
        "nrcanNodata": {
            "nodataCount": gtx_nd.nodata_count(),
            "nodataLatDeg": nd_lat,
            "nodataLonDeg": nd_lon,
        },
        "isgDms": {
            "latDeg": dms_lat,
            "lonDeg": dms_lon,
            "nLat": isg_dms.n_lat(),
            "nLon": isg_dms.n_lon(),
            "modelName": isg_dms.reference().model_name,
            "bilinearHex": f64_hex(isg_dms.undulation_checked_deg(dms_lat, dms_lon, GeoidInterpolation::Bilinear).unwrap()),
            "biquadHex": f64_hex(isg_dms.undulation_biquadratic_deg(dms_lat, dms_lon).unwrap()),
        },
        "isgDeg": {
            "latDeg": deg_lat,
            "lonDeg": deg_lon,
            "nLat": isg_deg.n_lat(),
            "nLon": isg_deg.n_lon(),
            "modelName": isg_deg.reference().model_name,
            "bilinearHex": f64_hex(isg_deg.undulation_checked_deg(deg_lat, deg_lon, GeoidInterpolation::Bilinear).unwrap()),
            "intgHex": f64_hex(isg_deg.undulation_ngs_intg_deg(deg_lat, deg_lon).unwrap()),
        },
        "cellCentered": {
            "nodeLatMinDeg": cell_grid.node_lat_min_deg(),
            "nodeLonMinDeg": cell_grid.node_lon_min_deg(),
            "nodeLatMaxDeg": cell_grid.node_lat_max_deg(),
            "nodeLonMaxDeg": cell_grid.node_lon_max_deg(),
            "nodataCount": cell_grid.nodata_count(),
            "nwCellBilinearHex": f64_hex(cell_grid.undulation_checked_deg(42.0, -104.0, GeoidInterpolation::Bilinear).unwrap()),
            "nwCellOrthoItrf2020Hex": f64_hex(cell_grid.orthometric_height_checked_deg(50.0, 42.0, -104.0, &GeoidReferenceFrame::Itrf2020, GeoidInterpolation::Bilinear).unwrap()),
        },
    })
}

fn geodesic_section() -> Value {
    let grs80 = GeodesicEllipsoid::grs80();
    let sphere = GeodesicEllipsoid::sphere(6_371_000.0).unwrap();
    let prolate = GeodesicEllipsoid::new(6_378_137.0, -0.01).unwrap();

    let grs80_inv = grs80.inverse(40.64, -73.78, 1.36, 103.99).unwrap();
    let grs80_dir = grs80.direct(40.64, -73.78, 15.0, 5_000_000.0).unwrap();
    let sphere_inv = sphere.inverse(0.0, 0.0, 0.0, 90.0).unwrap();
    let prolate_inv = prolate.inverse(10.0, 20.0, -30.0, 140.0).unwrap();

    let octant = [(0.0, 0.0), (0.0, 90.0), (90.0, 0.0)];
    let wgs_oct = geodesic_polygon_area_perimeter(&octant).unwrap();
    let wgs_oct_rev_unsigned =
        geodesic_polygon_area_perimeter_with(&octant, GeodesicPolygonOptions::new(true, false))
            .unwrap();
    let wgs_line = geodesic_polyline_length(&[(0.0, 0.0), (0.0, 1.0), (1.0, 1.0)]).unwrap();

    // Polygon with hole across antimeridian / equator.
    let outer = [(0.0, 0.0), (0.0, 2.0), (2.0, 2.0), (2.0, 0.0)];
    let hole = [(0.5, 0.5), (1.5, 0.5), (1.5, 1.5), (0.5, 1.5)];
    let with_holes = geodesic_polygon_with_holes_area_perimeter(&outer, &[&hole]).unwrap();
    let with_holes_rev = geodesic_polygon_with_holes_area_perimeter_with(
        &outer,
        &[&hole],
        GeodesicPolygonOptions::new(true, true),
    )
    .unwrap();

    // Incremental polygon + test_point + add_edge + test_edge.
    let mut poly = GeodesicPolygon::new(grs80);
    poly.add_point(0.0, 0.0).unwrap();
    poly.add_point(0.0, 90.0).unwrap();
    let test_pt = poly.test_point(90.0, 0.0).unwrap();
    let test_pt_opt = poly
        .test_point_with(90.0, 0.0, GeodesicPolygonOptions::new(true, false))
        .unwrap();
    let test_edge = poly.test_edge(0.0, 5_000_000.0).unwrap();
    let test_edge_opt = poly
        .test_edge_with(0.0, 5_000_000.0, GeodesicPolygonOptions::new(true, false))
        .unwrap();
    poly.add_edge(0.0, 5_000_000.0).unwrap();
    let after_edge = poly.compute().unwrap();
    let current = poly.current_point_deg().unwrap();

    json!({
        "grs80": {
            "polarRadiusMHex": f64_hex(grs80.polar_radius_m()),
            "totalAreaM2Hex": f64_hex(grs80.total_area_m2()),
            "invS12MHex": f64_hex(grs80_inv.s12_m),
            "invAzi1DegHex": f64_hex(grs80_inv.azi1_deg),
            "invAzi2DegHex": f64_hex(grs80_inv.azi2_deg),
            "dirLat2DegHex": f64_hex(grs80_dir.lat2_deg),
            "dirLon2DegHex": f64_hex(grs80_dir.lon2_deg),
            "dirAzi2DegHex": f64_hex(grs80_dir.azi2_deg),
        },
        "sphere": {
            "invS12MHex": f64_hex(sphere_inv.s12_m),
            "totalAreaM2Hex": f64_hex(sphere.total_area_m2()),
        },
        "prolate": {
            "polarRadiusMHex": f64_hex(prolate.polar_radius_m()),
            "invS12MHex": f64_hex(prolate_inv.s12_m),
        },
        "wgs84Octant": {
            "vertices": wgs_oct.vertices,
            "perimeterMHex": f64_hex(wgs_oct.perimeter_m),
            "areaM2Hex": f64_hex(wgs_oct.area_m2.unwrap()),
            "revUnsignedAreaM2Hex": f64_hex(wgs_oct_rev_unsigned.area_m2.unwrap()),
        },
        "wgs84Polyline": {
            "vertices": wgs_line.vertices,
            "perimeterMHex": f64_hex(wgs_line.perimeter_m),
        },
        "wgs84WithHoles": {
            "exteriorAreaM2Hex": f64_hex(with_holes.exterior_area_m2),
            "holesAreaM2Hex": f64_hex(with_holes.holes_area_m2),
            "areaM2Hex": f64_hex(with_holes.area_m2),
            "perimeterMHex": f64_hex(with_holes.perimeter_m),
            "revExteriorAreaM2Hex": f64_hex(with_holes_rev.exterior_area_m2),
        },
        "incrementalGrs80": {
            "testPointPerimeterMHex": f64_hex(test_pt.perimeter_m),
            "testPointAreaM2Hex": f64_hex(test_pt.area_m2.unwrap()),
            "testPointOptAreaM2Hex": f64_hex(test_pt_opt.area_m2.unwrap()),
            "testEdgePerimeterMHex": f64_hex(test_edge.perimeter_m),
            "testEdgeAreaM2Hex": f64_hex(test_edge.area_m2.unwrap()),
            "testEdgeOptAreaM2Hex": f64_hex(test_edge_opt.area_m2.unwrap()),
            "afterEdgePerimeterMHex": f64_hex(after_edge.perimeter_m),
            "afterEdgeAreaM2Hex": f64_hex(after_edge.area_m2.unwrap()),
            "currentPointHex": [f64_hex(current.0), f64_hex(current.1)],
        },
    })
}

fn plate_motion_section() -> Value {
    let wtzr = TerrestrialPositionM::new(4_075_580.685, 931_853.662, 4_801_568.046).unwrap();
    let alic = TerrestrialPositionM::new(-4_052_052.735, 4_212_835.980, -2_545_104.589).unwrap();

    let vel_wtzr_2020 =
        plate_velocity(wtzr, TectonicPlate::Eurasia, PlateMotionModel::Itrf2020Pmm).unwrap();
    let vel_wtzr_rot = plate_velocity(
        wtzr,
        TectonicPlate::Eurasia,
        PlateMotionModel::Itrf2020PmmRotationOnly,
    )
    .unwrap();
    let vel_wtzr_2014 =
        plate_velocity(wtzr, TectonicPlate::Eurasia, PlateMotionModel::Itrf2014Pmm).unwrap();
    let enu_alic =
        plate_velocity_enu(alic, TectonicPlate::Australia, PlateMotionModel::Itrf2020Pmm).unwrap();
    let disp_wtzr = plate_displacement(
        wtzr,
        TectonicPlate::Eurasia,
        PlateMotionModel::Itrf2014Pmm,
        2010.0,
        2020.0,
    )
    .unwrap();
    let prop_wtzr = propagate_position_on_plate(
        wtzr,
        TectonicPlate::Eurasia,
        PlateMotionModel::Itrf2020Pmm,
        2015.0,
        2025.0,
    )
    .unwrap();
    let xform = transform_between_epochs(
        wtzr,
        TerrestrialFrame::Itrf2014,
        2010.0,
        TerrestrialFrame::Itrf2020,
        2025.0,
        TectonicPlate::Eurasia,
        PlateMotionModel::Itrf2020Pmm,
    )
    .unwrap();
    let xform_etrf = transform_between_epochs(
        wtzr,
        TerrestrialFrame::Itrf2020,
        2025.0,
        TerrestrialFrame::Etrf2020,
        2020.0,
        TectonicPlate::Eurasia,
        PlateMotionModel::Itrf2020PmmRotationOnly,
    )
    .unwrap();
    let orb = plate_motion_origin_rate_bias(PlateMotionModel::Itrf2020Pmm).unwrap();
    let eura_2020 = plate_rotation_pole(TectonicPlate::Eurasia, PlateMotionModel::Itrf2020Pmm).unwrap();

    json!({
        "wtzrM": wtzr.as_array(),
        "alicM": alic.as_array(),
        "itrf2014PoleCount": plate_motion_poles(PlateMotionModel::Itrf2014Pmm).len(),
        "itrf2020PoleCount": plate_motion_poles(PlateMotionModel::Itrf2020Pmm).len(),
        "orbTranslationMPerYearHex": hex_slice(&orb.translation_m_per_year()),
        "eura2020OmegaRadPerYearHex": hex_slice(&eura_2020.omega_rad_per_year()),
        "velWtzr2020Hex": hex_slice(&vel_wtzr_2020.as_array()),
        "velWtzrRotOnlyHex": hex_slice(&vel_wtzr_rot.as_array()),
        "velWtzr2014Hex": hex_slice(&vel_wtzr_2014.as_array()),
        "enuAlic2020Hex": hex_slice(&enu_alic.as_array()),
        "dispWtzr2014Hex": hex_slice(&disp_wtzr.as_array()),
        "propWtzr2020Hex": hex_slice(&prop_wtzr.as_array()),
        "xformItrf14To20PosHex": hex_slice(&xform.position.as_array()),
        "xformItrf14To20VelHex": hex_slice(&xform.velocity.unwrap().as_array()),
        "xformItrf20ToEtrfPosHex": hex_slice(&xform_etrf.position.as_array()),
        "xformItrf20ToEtrfVelHex": hex_slice(&xform_etrf.velocity.unwrap().as_array()),
    })
}

fn nmea_section(fixtures: &Path) -> Value {
    let bytes = std::fs::read(fixtures.join("nmea/gpsd_325_excerpt.nmea")).unwrap();
    let parsed = nmea_parse_messages(&bytes);
    let kinds: Vec<&str> = parsed
        .value
        .messages
        .iter()
        .map(|m| match m.body {
            NmeaMessageBody::Gns(_) => "gns",
            NmeaMessageBody::Hdt(_) => "hdt",
            NmeaMessageBody::Ths(_) => "ths",
            NmeaMessageBody::Rot(_) => "rot",
            NmeaMessageBody::Gst(_) => "gst",
            NmeaMessageBody::Vtg(_) => "vtg",
            NmeaMessageBody::Proprietary(_) => "proprietary",
            _ => "other",
        })
        .collect();
    let first_gns = match &parsed.value.messages[0].body {
        NmeaMessageBody::Gns(g) => g,
        _ => panic!("expected GNS"),
    };
    let mut gns_out = Gns::new();
    gns_out.mode_indicator = vec![GnsMode::NoFix; 6];
    gns_out.satellites_used = Some(0);
    let written_gns = write_gns(NmeaTalker::Combined, &gns_out).unwrap();
    let written_hdt = write_hdt(
        NmeaTalker::System(GnssSystem::Gps),
        &Hdt::new(Some(274.07)).unwrap(),
    )
    .unwrap();
    let written_ths = write_ths(
        NmeaTalker::Combined,
        &Ths::new(Some(244.28), Some(ThsMode::Autonomous)).unwrap(),
    )
    .unwrap();
    let written_rot = write_rot(
        NmeaTalker::Other(*b"AP"),
        &Rot::new(Some(0.013), Some(RmcStatus::Valid)).unwrap(),
    )
    .unwrap();
    let written_vtg = write_vtg(
        NmeaTalker::System(GnssSystem::Gps),
        &Vtg {
            course_true_deg: Some(140.88),
            course_magnetic_deg: None,
            speed_kn: Some(8.04),
            speed_kmh: Some(14.89),
            faa_mode: Some('D'),
        },
    )
    .unwrap();
    let written_gst = write_gst(
        NmeaTalker::Combined,
        &Gst {
            time: Some(NmeaTime::parse("181141.00").unwrap()),
            rms_range_residual_m: Some(46.0),
            semi_major_error_m: None,
            semi_minor_error_m: None,
            orientation_deg: None,
            latitude_sigma_m: Some(4.7),
            longitude_sigma_m: Some(1.9),
            altitude_sigma_m: Some(5.3),
        },
    )
    .unwrap();
    let prop_valid = ProprietarySentence::new("PUBX", vec!["00".to_string()]).unwrap();
    let prop_nock = ProprietarySentence::without_checksum("PUBX", vec!["00".to_string()]).unwrap();

    json!({
        "messageCount": parsed.value.messages.len(),
        "skipCount": parsed.diagnostics.skips.len(),
        "kinds": kinds,
        "firstGnsLatDegHex": f64_hex(first_gns.latitude.unwrap().degrees_f64()),
        "firstGnsLonDegHex": f64_hex(first_gns.longitude.unwrap().degrees_f64()),
        "firstGnsModes": first_gns.mode_indicator.iter().map(|m| m.as_char()).collect::<String>(),
        "writtenGns": written_gns,
        "writtenHdt": written_hdt,
        "writtenThs": written_ths,
        "writtenRot": written_rot,
        "writtenVtg": written_vtg,
        "writtenGst": written_gst,
        "writtenPropValid": write_proprietary(&prop_valid).unwrap(),
        "writtenPropMissing": write_proprietary(&prop_nock).unwrap(),
    })
}

fn gnss_almanac_section(fixtures: &Path) -> Value {
    let dir = fixtures.join("gnss_almanac");
    let ref_2026 = Instant::from_utc_civil(2026, 6, 1, 0, 0, 0.0).unwrap();
    let ref_2024 = Instant::from_utc_civil(2024, 6, 3, 0, 0, 0.0).unwrap();

    let sem = GnssAlmanac::parse_sem(
        &std::fs::read_to_string(dir.join("navcen_2026_w402.al3")).unwrap(),
        ref_2026,
    )
    .unwrap();
    let yuma = GnssAlmanac::parse_yuma(
        &std::fs::read_to_string(dir.join("navcen_2026_w402.alm")).unwrap(),
        ref_2026,
    )
    .unwrap();
    let qzss_comb = GnssAlmanac::parse_yuma_with_options(
        &std::fs::read_to_string(dir.join("qzss_qg2024155.alm")).unwrap(),
        ref_2024,
        AlmanacParseOptions::default(),
    )
    .unwrap();

    let g01_sem = sem
        .record(GnssSatelliteId::new(GnssSystem::Gps, 1).unwrap())
        .unwrap();
    let g01_yuma = yuma
        .record(GnssSatelliteId::new(GnssSystem::Gps, 1).unwrap())
        .unwrap();
    let query_2026 = Instant::from_utc_civil(2026, 6, 1, 12, 0, 0.0).unwrap();
    let st_sem = g01_sem.satellite_state_at(query_2026).unwrap();
    let st_yuma = g01_yuma.satellite_state_at(query_2026).unwrap();

    let j02 = qzss_comb
        .record(GnssSatelliteId::new(GnssSystem::Qzss, 2).unwrap())
        .unwrap();
    let query_2024 = Instant::from_utc_civil(2024, 6, 3, 12, 0, 0.0).unwrap();
    let st_j02 = j02.satellite_state_at(query_2024).unwrap();

    let round_yuma = yuma
        .to_yuma_with_options(AlmanacWriteOptions::default())
        .unwrap();
    let round_sem = sem
        .to_sem_with_options("CURRENT.ALM", AlmanacWriteOptions::default())
        .unwrap();

    json!({
        "semCount": sem.records.len(),
        "yumaCount": yuma.records.len(),
        "qzssCombCount": qzss_comb.records.len(),
        "g01SemWeek": g01_sem.week,
        "g01SemPosHex": hex_slice(&st_sem.position_ecef_m.as_array()),
        "g01SemClockHex": f64_hex(st_sem.clock_bias_s),
        "g01SemTkHex": f64_hex(st_sem.tk_s),
        "g01YumaPosHex": hex_slice(&st_yuma.position_ecef_m.as_array()),
        "g01YumaClockHex": f64_hex(st_yuma.clock_bias_s),
        "j02Week": j02.week,
        "j02PosHex": hex_slice(&st_j02.position_ecef_m.as_array()),
        "j02ClockHex": f64_hex(st_j02.clock_bias_s),
        "roundYumaLen": round_yuma.len(),
        "roundSemLen": round_sem.len(),
    })
}

fn igs_erp_section(fixtures: &Path) -> Value {
    let dir = fixtures.join("igs_erp");
    let cod = IgsErpFile::parse(
        &std::fs::read_to_string(dir.join("COD0OPSFIN_20240350000_01D_01D_ERP.ERP")).unwrap(),
    )
    .unwrap();
    let gfz = IgsErpFile::parse(
        &std::fs::read_to_string(dir.join("GFZ0OPSFIN_20240350000_07D_01D_ERP.ERP")).unwrap(),
    )
    .unwrap();
    let jpl = IgsErpFile::parse(&std::fs::read_to_string(dir.join("jpl10007.erp")).unwrap()).unwrap();

    let cod_val = cod
        .evaluate_at_utc_mjd(60344.25, ErpEvalOptions::default())
        .unwrap();
    let gfz_val = gfz
        .evaluate_at_utc_mjd(60345.0, ErpEvalOptions::default())
        .unwrap();
    let jpl_restored_val = jpl
        .evaluate_at_utc_mjd(
            51246.0,
            ErpEvalOptions::default().with_zonal_tide_policy(ErpZonalTidePolicy::RestoreIers2010),
        )
        .unwrap();
    let cod_extrap = cod
        .evaluate_at_utc_mjd(
            60347.0,
            ErpEvalOptions::default()
                .with_out_of_range_policy(ErpOutOfRangePolicy::ExtrapolateRtklib),
        )
        .unwrap();

    let t_jc = 0.241_0_f64;
    let fargs = lunisolar_fundamental_arguments(t_jc).unwrap();
    let ut1r = zonal_tide_ut1r_correction(t_jc).unwrap();
    let ut1s = zonal_tide_ut1s_correction(t_jc).unwrap();

    let cod_samples = cod
        .to_iers2010_eop_samples(ErpZonalTidePolicy::RefuseRegularized)
        .unwrap();
    let cod_pm = cod.to_polar_motion_samples().unwrap();

    json!({
        "codRecords": cod.records.len(),
        "codEvalHex": [
            f64_hex(cod_val.xp_rad),
            f64_hex(cod_val.yp_rad),
            f64_hex(cod_val.ut1_minus_utc_s),
            f64_hex(cod_val.ut1_minus_tai_s),
            f64_hex(cod_val.lod_s_d),
        ],
        "gfzEvalHex": [
            f64_hex(gfz_val.xp_rad),
            f64_hex(gfz_val.yp_rad),
            f64_hex(gfz_val.ut1_minus_utc_s),
            f64_hex(gfz_val.ut1_minus_tai_s),
            f64_hex(gfz_val.lod_s_d),
        ],
        "jplRestoredHex": [
            f64_hex(jpl_restored_val.xp_rad),
            f64_hex(jpl_restored_val.yp_rad),
            f64_hex(jpl_restored_val.ut1_minus_utc_s),
            f64_hex(jpl_restored_val.lod_s_d),
        ],
        "codeExtrapUt1Hex": f64_hex(cod_extrap.ut1_minus_utc_s),
        "tJc": t_jc,
        "fargsHex": hex_slice(&fargs),
        "ut1rHex": [f64_hex(ut1r.dut1_s), f64_hex(ut1r.dlod_s_d), f64_hex(ut1r.domega_rad_s)],
        "ut1sHex": [f64_hex(ut1s.dut1_s), f64_hex(ut1s.dlod_s_d), f64_hex(ut1s.domega_rad_s)],
        "codIersSampleCount": cod_samples.len(),
        "codIersFirstMjd": cod_samples[0].mjd_utc,
        "codIersFirstUt1Hex": f64_hex(cod_samples[0].ut1_minus_utc_s),
        "codPolarMotionCount": cod_pm.len(),
        "codPolarMotionFirstXpHex": f64_hex(cod_pm[0].polar_motion.xp_rad),
    })
}

fn eop_and_data_section(fixtures: &Path) -> Value {
    let dir = fixtures.join("eop");
    let finals_all =
        parse_finals2000a(&std::fs::read(dir.join("finals2000A_all_excerpt.txt")).unwrap())
            .unwrap();
    let finals_daily =
        parse_finals2000a(&std::fs::read(dir.join("finals2000A_daily_excerpt.txt")).unwrap())
            .unwrap();
    let finals_1980 =
        parse_finals_iau1980(&std::fs::read(dir.join("finals_iau1980_excerpt.txt")).unwrap())
            .unwrap();
    let c04_20 =
        parse_eop_20_c04(&std::fs::read(dir.join("eopc04_20_excerpt.txt")).unwrap()).unwrap();
    let c04_14_2000 =
        parse_eop_14_c04(&std::fs::read(dir.join("eopc04_14_iau2000_excerpt.txt")).unwrap())
            .unwrap();
    let c04_14_1980 =
        parse_eop_14_c04(&std::fs::read(dir.join("eopc04_14_iau1980_excerpt.txt")).unwrap())
            .unwrap();
    let leaps_iers =
        parse_leap_seconds_list(&std::fs::read(dir.join("iers_leap-seconds.list")).unwrap())
            .unwrap();
    let leaps_expired =
        parse_leap_seconds_list(&std::fs::read(dir.join("nist_leap-seconds_expired.list")).unwrap())
            .unwrap();
    let leaps_dat =
        parse_iers_leap_second_dat(&std::fs::read(dir.join("Leap_Second.dat")).unwrap()).unwrap();
    let leaps_tai_utc =
        parse_tai_utc_dat(&std::fs::read(dir.join("tai-utc.dat")).unwrap()).unwrap();

    let finals_opts = FinalsConversionOptions::default();
    let leap_entries = leaps_iers.to_leap_second_entries();
    let ut1_entries = finals_all.to_ut1_entries(&finals_opts);
    let tables = TimeTables::new(&leap_entries, &ut1_entries).unwrap();

    // Evaluate TimeScales + sidereal + frame transforms on 2026-12-16 12:00:00 UTC using loaded tables
    let ts_utc = TimeScales::from_utc_with_tables(2026, 12, 16, 12, 0, 0.0, tables).unwrap();
    let ts_gpst =
        TimeScales::from_scale_with_tables(TimeScale::Gpst, 2026, 12, 16, 12, 0, 18.0, tables)
            .unwrap();
    let gmst = greenwich_mean_sidereal_time_radians(&ts_utc).unwrap();
    let gast = greenwich_apparent_sidereal_time_radians(&ts_utc).unwrap();
    let gcrs_pos = [6878.137, 1234.5, -2345.678];
    let itrs_pos = gcrs_to_itrs_compute(gcrs_pos[0], gcrs_pos[1], gcrs_pos[2], &ts_utc, true).unwrap();
    let gcrs_back = itrs_to_gcrs_compute(itrs_pos.0, itrs_pos.1, itrs_pos.2, &ts_utc).unwrap();
    let teme_vel = [-1.2, 7.1, 2.3];
    let (teme_p, teme_v) = teme_to_gcrs_compute(
        &TemeStateKm {
            position_km: gcrs_pos,
            velocity_km_s: teme_vel,
        },
        &ts_utc,
        true,
    )
    .unwrap();

    // Permissive outside-coverage check using loaded tables
    let ts_perm = TimeScales::from_utc_validated_with_tables(
        2010,
        1,
        1,
        0,
        0,
        0.0,
        ValidityMode::Permissive,
        tables,
    )
    .unwrap();

    // Providers and Iau2006Rotation across leap second (2016-12-31 18:00 UTC, MJD 57753.75)
    let (before_ls, after_ls) = finals_all
        .bracket_iers2010_samples(57753, &finals_opts)
        .unwrap();
    let utc_ls = [2_400_000.5, 57753.75];
    let (interp_dut1, interp_pm) =
        Iau2006Rotation::interpolate_eop_utc_with_leap_seconds(utc_ls, before_ls, after_ls, &leap_entries)
            .unwrap();
    let rot_ls =
        Iau2006Rotation::from_utc_with_leap_seconds(utc_ls, before_ls, after_ls, &leap_entries)
            .unwrap();

    let finals_iers_prov = finals_all
        .to_iers2010_provider_with_leap_seconds(
            leap_entries.clone(),
            &FinalsConversionOptions::default()
                .with_include_predictions(true)
                .with_missing_lod(MissingFieldPolicy::Zero)
                .with_missing_celestial_pole(MissingFieldPolicy::Zero),
        )
        .unwrap();
    let tdb_2017 = j2000_seconds(2017, 1, 2, 6, 0, 0.0);
    let orient_iers = finals_iers_prov.orientation_at_tdb_seconds(tdb_2017).unwrap();

    let c04_opts = C04ConversionOptions::default();
    let c04_prov = c04_20
        .to_iers2010_provider_with_leap_seconds(leap_entries.clone(), &c04_opts)
        .unwrap();
    let orient_c04 = c04_prov.orientation_at_tdb_seconds(tdb_2017).unwrap();

    let pm_prov = finals_all
        .to_polar_motion_provider(leap_entries.clone(), &finals_opts)
        .unwrap();
    let pm_2017 = pm_prov.polar_motion_at_tdb_seconds(tdb_2017).unwrap();
    let orient_pm = pm_prov.orientation_at_tdb_seconds(tdb_2017).unwrap();

    let tai_1965 = leaps_tai_utc.tai_minus_utc_at_mjd(38761.5).unwrap();

    let products = [
        EarthOrientationProduct::Finals2000AAll,
        EarthOrientationProduct::Finals2000ADaily,
        EarthOrientationProduct::FinalsAll,
        EarthOrientationProduct::Eop20C04,
        EarthOrientationProduct::Eop14C04,
        EarthOrientationProduct::IersLeapSecondsList,
        EarthOrientationProduct::IanaLeapSecondsList,
        EarthOrientationProduct::IersLeapSecondDat,
        EarthOrientationProduct::UsnoTaiUtcDat,
    ];
    let catalog: Vec<Value> = products
        .iter()
        .map(|&p| {
            json!({
                "code": p.code(),
                "filename": earth_orientation_filename(p),
                "url": earth_orientation_archive_url(p),
                "cacheRelpath": earth_orientation_cache_relpath(p),
            })
        })
        .collect();

    json!({
        "finalsAllRows": finals_all.rows.len(),
        "finalsDailyRows": finals_daily.rows.len(),
        "finals1980Rows": finals_1980.rows.len(),
        "finalsAllFirstPredMjd": finals_all.first_predicted_mjd(),
        "finalsAllLastBulBMjd": finals_all.last_bulletin_b_mjd(),
        "c0420Rows": c04_20.rows.len(),
        "c0414Iau2000Rows": c04_14_2000.rows.len(),
        "c0414Iau1980Rows": c04_14_1980.rows.len(),
        "leapsIersCount": leaps_iers.entries.len(),
        "leapsIersExpiresMjd": leaps_iers.expires_mjd,
        "leapsIersSha1": leaps_iers.sha1_digest,
        "leapsExpiredMjd": leaps_expired.expires_mjd,
        "leapsDatCount": leaps_dat.entries.len(),
        "leapsTaiUtcCount": leaps_tai_utc.entries.len(),
        "tai1965Hex": f64_hex(tai_1965),
        "tsUtc2026Hex": [
            f64_hex(ts_utc.jd_whole),
            f64_hex(ts_utc.tt_fraction),
            f64_hex(ts_utc.ut1_fraction),
            f64_hex(ts_utc.tdb_fraction),
        ],
        "tsGpst2026Ut1Hex": f64_hex(ts_gpst.ut1_fraction),
        "tsPerm2010Ut1Hex": f64_hex(ts_perm.value.ut1_fraction),
        "gmst2026Hex": f64_hex(gmst),
        "gast2026Hex": f64_hex(gast),
        "itrs2026Hex": hex_slice(&[itrs_pos.0, itrs_pos.1, itrs_pos.2]),
        "gcrsBack2026Hex": hex_slice(&[gcrs_back.0, gcrs_back.1, gcrs_back.2]),
        "temePos2026Hex": hex_slice(&[teme_p.0, teme_p.1, teme_p.2]),
        "temeVel2026Hex": hex_slice(&[teme_v.0, teme_v.1, teme_v.2]),
        "interpLsHex": [f64_hex(interp_dut1), f64_hex(interp_pm.xp_rad), f64_hex(interp_pm.yp_rad)],
        "rotLsGcrsToCirsHex": hex_slice(&[
            rot_ls.gcrs_to_cirs_matrix()[0][0], rot_ls.gcrs_to_cirs_matrix()[0][1], rot_ls.gcrs_to_cirs_matrix()[0][2],
            rot_ls.gcrs_to_cirs_matrix()[1][0], rot_ls.gcrs_to_cirs_matrix()[1][1], rot_ls.gcrs_to_cirs_matrix()[1][2],
            rot_ls.gcrs_to_cirs_matrix()[2][0], rot_ls.gcrs_to_cirs_matrix()[2][1], rot_ls.gcrs_to_cirs_matrix()[2][2],
        ]),
        "rotLsCirsToItrsHex": hex_slice(&[
            rot_ls.cirs_to_itrs_matrix()[0][0], rot_ls.cirs_to_itrs_matrix()[0][1], rot_ls.cirs_to_itrs_matrix()[0][2],
            rot_ls.cirs_to_itrs_matrix()[1][0], rot_ls.cirs_to_itrs_matrix()[1][1], rot_ls.cirs_to_itrs_matrix()[1][2],
            rot_ls.cirs_to_itrs_matrix()[2][0], rot_ls.cirs_to_itrs_matrix()[2][1], rot_ls.cirs_to_itrs_matrix()[2][2],
        ]),
        "tdb2017": tdb_2017,
        "orientIersQuatHex": hex_slice(&orient_iers.iers2010_quaternion().unwrap()),
        "orientC04QuatHex": hex_slice(&orient_c04.iers2010_quaternion().unwrap()),
        "pm2017Hex": [f64_hex(pm_2017.xp_rad), f64_hex(pm_2017.yp_rad)],
        "orientPmGcrfToItrfHex": hex_slice(&[
            orient_pm.gcrf_to_itrf_matrix()[0][0], orient_pm.gcrf_to_itrf_matrix()[0][1], orient_pm.gcrf_to_itrf_matrix()[0][2],
            orient_pm.gcrf_to_itrf_matrix()[1][0], orient_pm.gcrf_to_itrf_matrix()[1][1], orient_pm.gcrf_to_itrf_matrix()[1][2],
            orient_pm.gcrf_to_itrf_matrix()[2][0], orient_pm.gcrf_to_itrf_matrix()[2][1], orient_pm.gcrf_to_itrf_matrix()[2][2],
        ]),
        "dataCatalog": catalog,
    })
}

fn astro_section(fixtures: &Path) -> Value {
    // 8. Almanac split-JD (analytic from the start of its span + SPK 2025)
    let early_start = JulianDateSplit::new(2_378_496.0, 0.0).unwrap();
    let early_end = JulianDateSplit::new(2_378_866.0, 0.0).unwrap();
    let early_seasons = seasons_jd(
        EphemerisSource::Analytic,
        AlmanacTimeScale::Tt,
        early_start,
        early_end,
        21_600.0,
        1.0,
    )
    .unwrap();
    let early_phases = moon_phases_jd(
        EphemerisSource::Analytic,
        AlmanacTimeScale::Tdb,
        JulianDateSplit::new(2_378_496.0, 0.0).unwrap(),
        JulianDateSplit::new(2_378_531.0, 0.0).unwrap(),
        21_600.0,
        1.0,
    )
    .unwrap();
    let early_phase_deg = moon_phase_deg_jd(
        EphemerisSource::Analytic,
        AlmanacTimeScale::Tt,
        JulianDateSplit::new(2_378_495.0, 0.25).unwrap(),
    )
    .unwrap();
    let early_eclipses = lunar_solar_eclipses_jd(
        EphemerisSource::Analytic,
        AlmanacTimeScale::Tt,
        JulianDateSplit::new(2_378_496.0, 0.0).unwrap(),
        JulianDateSplit::new(2_378_866.0, 0.0).unwrap(),
        21_600.0,
        1.0,
    )
    .unwrap();

    let spk_bytes = std::fs::read(fixtures.join("almanac/almanac_de421.spk")).unwrap();
    let spk = Spk::from_bytes(&spk_bytes).unwrap();
    let spk_start = JulianDateSplit::new(2_460_676.5, 0.0).unwrap(); // 2025-01-01
    let spk_end = JulianDateSplit::new(2_461_041.5, 0.0).unwrap(); // 2026-01-01
    let spk_seasons = seasons_jd(
        EphemerisSource::Spk(&spk),
        AlmanacTimeScale::Tdb,
        spk_start,
        spk_end,
        21_600.0,
        1.0,
    )
    .unwrap();
    let spk_phases = moon_phases_jd(
        EphemerisSource::Spk(&spk),
        AlmanacTimeScale::Tt,
        spk_start,
        JulianDateSplit::new(2_460_707.5, 0.0).unwrap(),
        21_600.0,
        1.0,
    )
    .unwrap();
    let spk_phase_deg = moon_phase_deg_jd(
        EphemerisSource::Spk(&spk),
        AlmanacTimeScale::Tdb,
        JulianDateSplit::new(2_460_680.5, 0.5).unwrap(),
    )
    .unwrap();
    let spk_eclipses = lunar_solar_eclipses_jd(
        EphemerisSource::Spk(&spk),
        AlmanacTimeScale::Tt,
        JulianDateSplit::new(2_460_740.5, 0.0).unwrap(),
        JulianDateSplit::new(2_460_775.5, 0.0).unwrap(),
        21_600.0,
        1.0,
    )
    .unwrap();

    // 9. TCA catalog screening (stations.tle + ISS/CHASER + invalid element entry)
    let stations_text = std::fs::read_to_string(fixtures.join("tca/stations.tle")).unwrap();
    let parsed_stations = parse_tle_file(&stations_text);
    let station_entries: Vec<TcaCatalogEntry> = parsed_stations
        .satellites
        .iter()
        .map(TcaCatalogEntry::from_named_satellite)
        .collect();
    let station_window = TcaWindow::from_start_and_duration_seconds(
        parsed_stations.satellites[0].satellite.epoch_jd(),
        14_400.0,
    )
    .unwrap();
    let stations_report = screen_tca_catalog_serial(
        &station_entries,
        station_window,
        500.0,
        TcaCatalogScreeningOptions::default(),
    )
    .unwrap();

    let iss_l1 = "1 25544U 98067A   18184.80969102  .00001614  00000-0  31745-4 0  9993";
    let iss_l2 = "2 25544  51.6414 295.8524 0003435 262.6267 204.2868 15.54005638121106";
    let chaser_l2 = "2 25544  51.6414 295.8524 0003435 262.6267 202.7868 15.64005638121100";
    let sat_a = Satellite::from_tle_with_opsmode(iss_l1, iss_l2, OpsMode::Improved).unwrap();
    let sat_b = Satellite::from_tle_with_opsmode(iss_l1, chaser_l2, OpsMode::Improved).unwrap();
    let mut bad_el = sat_a.elements().clone();
    bad_el.eccentricity = 1.05;
    let pair_entries = [
        TcaCatalogEntry::new("ISS", sat_a.elements().clone()),
        TcaCatalogEntry::new("CHASER", sat_b.elements().clone()),
        TcaCatalogEntry::new("BAD_ECC", bad_el),
    ];
    let pair_window =
        TcaWindow::from_start_and_duration_seconds(sat_a.epoch_jd(), 12_000.0).unwrap();
    let pair_report = screen_tca_catalog_serial(
        &pair_entries,
        pair_window,
        30.0,
        TcaCatalogScreeningOptions::default(),
    )
    .unwrap();

    // 12. Eckstein-Hechler terms (Orekit vs Published)
    let gravity = ZonalHarmonics::earth();
    let initial = CartesianState {
        epoch_tdb_seconds: 0.0,
        position_km: [6_878.137, 120.0, -45.0].into(),
        velocity_km_s: [-0.08, 4.75, 5.95].into(),
    };
    let conv_opts = MeanConversionOptions::new(1e-11, 100);
    let mean_orekit = eckstein_hechler_mean_elements_with_terms(
        &initial,
        &gravity,
        conv_opts,
        EcksteinHechlerTerms::Orekit,
    )
    .unwrap();
    let mean_published = eckstein_hechler_mean_elements_with_terms(
        &initial,
        &gravity,
        conv_opts,
        EcksteinHechlerTerms::Published,
    )
    .unwrap();
    let osc_published = eckstein_hechler_osculating_elements_with_terms(
        &mean_published.elements,
        &gravity,
        EcksteinHechlerTerms::Published,
    )
    .unwrap();
    let prop_orekit = EcksteinHechlerPropagator::new_with_terms(
        &initial,
        &gravity,
        conv_opts,
        EcksteinHechlerTerms::Orekit,
    )
    .unwrap();
    let prop_published = EcksteinHechlerPropagator::new_with_terms(
        &initial,
        &gravity,
        conv_opts,
        EcksteinHechlerTerms::Published,
    )
    .unwrap();
    let state_orekit = prop_orekit.propagate(5_400.0).unwrap();
    let state_published = prop_published.propagate(5_400.0).unwrap();

    let circ = CircularElements {
        a_km: 7_100.0,
        ex: 0.0012,
        ey: -0.0008,
        i_rad: 0.9,
        raan_rad: 1.1,
        mean_latitude_argument_rad: 0.4,
    };
    let from_mean_pub = EcksteinHechlerPropagator::from_mean_elements_with_terms(
        0.0,
        circ,
        &gravity,
        EcksteinHechlerTerms::Published,
    )
    .unwrap();
    let from_mean_state = from_mean_pub.propagate(3_600.0).unwrap();

    json!({
        "almanacJd": {
            "earlySeasonsCount": early_seasons.len(),
            "earlySeason0Hex": [f64_hex(early_seasons[0].time.jd_whole), f64_hex(early_seasons[0].time.fraction)],
            "earlyPhasesCount": early_phases.len(),
            "earlyPhase0Hex": [f64_hex(early_phases[0].time.jd_whole), f64_hex(early_phases[0].time.fraction)],
            "earlyPhaseDegHex": f64_hex(early_phase_deg),
            "earlyEclipsesCount": early_eclipses.len(),
            "earlyEclipse0Hex": [
                f64_hex(early_eclipses[0].time_maximum.jd_whole),
                f64_hex(early_eclipses[0].time_maximum.fraction),
                f64_hex(early_eclipses[0].magnitude),
            ],
            "spkSeasonsCount": spk_seasons.len(),
            "spkSeason0Hex": [f64_hex(spk_seasons[0].time.jd_whole), f64_hex(spk_seasons[0].time.fraction)],
            "spkPhasesCount": spk_phases.len(),
            "spkPhase0Hex": [f64_hex(spk_phases[0].time.jd_whole), f64_hex(spk_phases[0].time.fraction)],
            "spkPhaseDegHex": f64_hex(spk_phase_deg),
            "spkEclipsesCount": spk_eclipses.len(),
            "spkEclipse0Hex": [
                f64_hex(spk_eclipses[0].time_maximum.jd_whole),
                f64_hex(spk_eclipses[0].time_maximum.fraction),
                f64_hex(spk_eclipses[0].magnitude),
            ],
        },
        "tcaCatalog": {
            "stationsCount": station_entries.len(),
            "stationsHitsCount": stations_report.hits.len(),
            "stationsPairsTotal": stations_report.stats.pairs_total,
            "stationsSearchedPairs": stations_report.stats.searched_pairs,
            "stationsFirstHitMissHex": stations_report.hits.first().map(|h| f64_hex(h.candidate.miss_distance_km)),
            "pairHitsCount": pair_report.hits.len(),
            "pairErrorsCount": pair_report.errors.len(),
            "pairHitMissHex": f64_hex(pair_report.hits[0].candidate.miss_distance_km),
            "pairHitJdHex": [
                f64_hex(pair_report.hits[0].candidate.tca_time.0),
                f64_hex(pair_report.hits[0].candidate.tca_time.1),
            ],
            "satAEpochJdHex": [f64_hex(sat_a.epoch_jd().0), f64_hex(sat_a.epoch_jd().1)],
        },
        "ecksteinHechlerTerms": {
            "meanOrekitAHex": f64_hex(mean_orekit.elements.a_km),
            "meanPublishedAHex": f64_hex(mean_published.elements.a_km),
            "oscPublishedExHex": f64_hex(osc_published.ex),
            "stateOrekitPosHex": hex_slice(state_orekit.position_km.as_slice()),
            "statePublishedPosHex": hex_slice(state_published.position_km.as_slice()),
            "statePublishedVelHex": hex_slice(state_published.velocity_km_s.as_slice()),
            "fromMeanPubPosHex": hex_slice(from_mean_state.position_km.as_slice()),
        },
    })
}

fn parse_hex_f64(s: &str) -> f64 {
    let trimmed = s.strip_prefix("0x").unwrap_or(s);
    f64::from_bits(u64::from_str_radix(trimmed, 16).unwrap())
}

fn nav_ils_lsq_section(fixtures: &Path) -> Value {
    // 10a. RINEX NAV selection, BeiDou SPP signals, SBAS records, RINEX 4 STO/EOP
    let esbc_text =
        std::fs::read_to_string(fixtures.join("nav/ESBC00DNK_R_20201770000_01D_MN.rnx")).unwrap();
    let mut store = BroadcastEphemeris::from_nav(&esbc_text).unwrap();
    let bds_rec = store
        .records()
        .iter()
        .find(|r| r.satellite_id.system == GnssSystem::BeiDou)
        .unwrap();
    let bds_sat = bds_rec.satellite_id;
    let t_bds_ep = RtklibEpoch::from_civil(2020, 6, 25, 0, 30, 0.0).unwrap();
    let b1i_delay = bds_rec.group_delays.beidou_code_delay_m(BeidouSppSignal::B1i);
    let b1i_b2i_if_delay = bds_rec
        .group_delays
        .beidou_ionosphere_free_delay_m(BeidouSppSignal::B1i, BeidouSppSignal::B2i)
        .unwrap();
    let b1i_b2i_if_code = bds_rec
        .group_delays
        .beidou_ionosphere_free_code_m(
            BeidouSppSignal::B1i,
            BeidouSppSignal::B2i,
            22_000_000.0,
            22_000_012.5,
        )
        .unwrap();
    store
        .set_beidou_spp_signals(BeidouSppSignal::B1i, BeidouSppSignal::B2i)
        .unwrap();
    let store_if_code = store
        .beidou_ionosphere_free_code_at(bds_sat, t_bds_ep, 22_000_000.0, 22_000_012.5)
        .unwrap();
    store.set_selection_policy(BroadcastSelectionPolicy::LatestUsable);

    let kms_text =
        std::fs::read_to_string(fixtures.join("nav/KMS300DNK_R_20221591000_01H_MN.rnx")).unwrap();
    let kms_file = parse_nav_file(&kms_text).unwrap();
    let sto_count = kms_file
        .entries
        .iter()
        .filter(|e| matches!(e.item, NavItem::SystemTimeOffset(_)))
        .count();
    let eop_count = kms_file
        .entries
        .iter()
        .filter(|e| matches!(e.item, NavItem::EarthOrientation(_)))
        .count();

    // 10b. SPP placement pseudoranges + Doppler Earth rotation + SBAS variance model
    let core_doc: Value =
        serde_json::from_str(&std::fs::read_to_string(fixtures.join("core_goldens.json")).unwrap())
            .unwrap();
    let fused = &core_doc["sppDoppler"];
    let sp3_bytes =
        std::fs::read(fixtures.join("GRG0MGXFIN_20201760000_01D_15M_ORB.SP3")).unwrap();
    let sp3 = Sp3::parse(&sp3_bytes).unwrap();
    let rx_init = [
        parse_hex_f64(fused["receiverEcefM"][0].as_str().unwrap()),
        parse_hex_f64(fused["receiverEcefM"][1].as_str().unwrap()),
        parse_hex_f64(fused["receiverEcefM"][2].as_str().unwrap()),
        0.0,
    ];
    let t_rx = parse_hex_f64(fused["tRxJ2000S"].as_str().unwrap());
    let obs: Vec<Observation> = fused["observations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| Observation {
            satellite_id: GnssSatelliteId::from_str(o["satelliteId"].as_str().unwrap()).unwrap(),
            pseudorange_m: parse_hex_f64(o["pseudorangeM"].as_str().unwrap()),
        })
        .collect();
    let doppler: Vec<DopplerObservation> = fused["doppler"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| DopplerObservation {
            satellite_id: GnssSatelliteId::from_str(d["satelliteId"].as_str().unwrap()).unwrap(),
            doppler_hz: parse_hex_f64(d["dopplerHz"].as_str().unwrap()),
            carrier_hz: parse_hex_f64(d["carrierHz"].as_str().unwrap()),
            sat_clock_drift_s_s: 0.0,
        })
        .collect();

    let base_inputs = SolveInputs {
        observations: obs.clone(),
        t_rx_j2000_s: t_rx,
        t_rx_second_of_day_s: 43_200.0,
        day_of_year: 176.0,
        initial_guess: rx_init,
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
    };

    let mut placement_map = BTreeMap::new();
    for o in &obs {
        placement_map.insert(o.satellite_id, o.pseudorange_m + 1_500.0);
    }
    let sol_placed = solve_with_placement_pseudoranges(
        &sp3,
        &base_inputs,
        SppPlacementOptions::new(&placement_map),
        true,
    )
    .unwrap();

    let dop_rtk = solve_with_doppler_velocity_with_options(
        &sp3,
        &base_inputs,
        &doppler,
        true,
        DopplerVelocityOptions::default().with_earth_rotation(DopplerEarthRotation::RtklibResdop),
    )
    .unwrap();
    let dop_range = solve_with_doppler_velocity_with_options(
        &sp3,
        &base_inputs,
        &doppler,
        true,
        DopplerVelocityOptions::default()
            .with_earth_rotation(DopplerEarthRotation::RangeDerivative),
    )
    .unwrap();

    // 10c. SBAS ionospheric variance model with NON-ZERO t0_j2000_s covering receiver (~45N, 6E)!
    let t0_igp = t_rx - 60.0;
    let mut igps = Vec::new();
    for lat in [30.0, 35.0, 40.0, 45.0, 50.0, 55.0] {
        for lon in [-15.0, -10.0, -5.0, 0.0, 5.0, 10.0, 15.0, 20.0, 25.0] {
            igps.push(SbasIgp {
                lat_deg: lat,
                lon_deg: lon,
                vertical_delay_m: 1.5 + 0.02 * (lat - 30.0) + 0.01 * (lon + 15.0),
                give_variance_m2: Some(0.2994),
                t0_j2000_s: t0_igp,
            });
        }
    }
    let grid_rtk = SbasIonoGrid::new(igps.clone(), 2)
        .with_variance_model(SbasIonoVarianceModel::RtklibAgeScaled);
    let grid_do229 = SbasIonoGrid::new(igps, 2).with_variance_model(SbasIonoVarianceModel::Do229);
    let rx_geo = Wgs84Geodetic::new(45.0 * DEG_TO_RAD, 6.0 * DEG_TO_RAD, 50.0).unwrap();
    let sbas_delay = grid_rtk
        .slant_delay_m(rx_geo, 40.0 * DEG_TO_RAD, 120.0 * DEG_TO_RAD, 1_575_420_000.0)
        .unwrap();
    let sbas_var_rtk = grid_rtk
        .slant_variance_m2(
            rx_geo,
            40.0 * DEG_TO_RAD,
            120.0 * DEG_TO_RAD,
            1_575_420_000.0,
            t_rx,
        )
        .unwrap();
    let sbas_var_do229 = grid_do229
        .slant_variance_m2(
            rx_geo,
            40.0 * DEG_TO_RAD,
            120.0 * DEG_TO_RAD,
            1_575_420_000.0,
            t_rx,
        )
        .unwrap();

    let mut spp_sbas_rtk_inputs = base_inputs.clone();
    spp_sbas_rtk_inputs.corrections.ionosphere = true;
    spp_sbas_rtk_inputs.sbas_iono = Some(grid_rtk);
    let spp_sbas_rtk = sidereon::solve_spp(
        &sp3,
        &spp_sbas_rtk_inputs,
        true,
        sidereon_core::positioning::SolvePolicy::default(),
    )
    .unwrap();

    let mut spp_sbas_do229_inputs = base_inputs.clone();
    spp_sbas_do229_inputs.corrections.ionosphere = true;
    spp_sbas_do229_inputs.sbas_iono = Some(grid_do229);
    let spp_sbas_do229 = sidereon::solve_spp(
        &sp3,
        &spp_sbas_do229_inputs,
        true,
        sidereon_core::positioning::SolvePolicy::default(),
    )
    .unwrap();

    // 11. ILS with options
    let ils_float = [2.35, -1.72, 4.18];
    let ils_cov = vec![
        vec![0.45, 0.28, 0.12],
        vec![0.28, 0.39, 0.16],
        vec![0.12, 0.16, 0.31],
    ];
    let mut lambda_opts = LambdaSearchOptions::default();
    lambda_opts.iteration_limit = 500;
    let ils_res = lambda_ils_search_with_options(&ils_float, &ils_cov, 3.0, lambda_opts).unwrap();

    // 11b. Relpos with hydrostatic_troposphere = false (on WTZR/WTZZ epoch 0 + elevated base)
    let relpos_doc: Value =
        serde_json::from_slice(&std::fs::read(fixtures.join("relpos.json")).unwrap()).unwrap();
    let relpos_e0 = &relpos_doc["epochs"][0]["input"];
    let mut relpos_obs = Vec::new();
    for row in relpos_e0["observations"].as_array().unwrap() {
        let sys = GnssSystem::from_letter(row["system"].as_str().unwrap().chars().next().unwrap())
            .unwrap();
        let prn = row["prn"].as_u64().unwrap() as u16;
        let rcv = if row["receiver"].as_str().unwrap() == "rover" {
            RelposReceiver::Rover
        } else {
            RelposReceiver::Base
        };
        let t = RtklibEpoch::new(
            row["time"][0].as_i64().unwrap(),
            row["time"][1].as_f64().unwrap(),
        )
        .unwrap();
        let mut o = RelposObservation::new(sys, prn, rcv, t);
        for i in 0..o.codes.len() {
            o.codes[i] = row["codes"][i].as_u64().unwrap() as u8;
            o.lli[i] = row["lli"][i].as_u64().unwrap() as u8;
            o.frequency_hz[i] = row["frequencyHz"][i].as_f64().unwrap();
            o.carrier_phase_cycles[i] = row["carrierPhaseCycles"][i].as_f64().unwrap();
            o.pseudorange_m[i] = row["pseudorangeM"][i].as_f64().unwrap();
        }
        o.satellite_position_m = [0, 1, 2].map(|i| row["satellitePositionM"][i].as_f64().unwrap());
        o.satellite_clock_s = row["satelliteClockS"].as_f64().unwrap();
        o.ephemeris_variance_m2 = row["ephemerisVarianceM2"].as_f64().unwrap();
        o.satellite_health = row["satelliteHealth"].as_i64().unwrap() as i32;
        relpos_obs.push(o);
    }
    let rf = &relpos_e0["roverFix"];
    let mut rover_fix = RelposRoverFix::new(
        rf["solved"].as_bool().unwrap(),
        RtklibEpoch::new(
            rf["time"][0].as_i64().unwrap(),
            rf["time"][1].as_f64().unwrap(),
        )
        .unwrap(),
        [0, 1, 2].map(|i| rf["ecefM"][i].as_f64().unwrap()),
    );
    rover_fix.status =
        RelposStatus::from_rtklib_code(rf["status"].as_u64().unwrap() as u8).unwrap();
    rover_fix.satellites = rf["satellites"].as_u64().unwrap() as u8;
    rover_fix.ratio = rf["ratio"].as_f64().unwrap() as f32;
    rover_fix.azimuth_elevation_rad = rf["azimuthElevationRad"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| [p[0].as_f64().unwrap(), p[1].as_f64().unwrap()])
        .collect();

    let mut relpos_opts = RelposOptions::default();
    relpos_opts.dynamics = false;
    relpos_opts.glonass_ambiguity_mode = RelposGlonassAmbiguityMode::Off;
    relpos_opts.frequencies = 1;
    relpos_opts.systems = vec![GnssSystem::Gps];
    relpos_opts.mode = RelposMode::Static;
    relpos_opts.base_ecef_m = [4075580.3566, 931854.0647, 4801568.3343];
    relpos_opts.elevation_mask_rad = 10.0 * DEG_TO_RAD;
    relpos_opts.hydrostatic_troposphere = false;
    let mut filter_off = RtklibRelpos::new(relpos_opts).unwrap();
    let relpos_epoch = RelposEpoch::new(relpos_obs, rover_fix);
    let relpos_off_ok = filter_off.update(&relpos_epoch).unwrap();
    let relpos_off_pos = filter_off.position_ecef_m();

    // 13a. Linear least squares (BVLS, NNLS, Dense QP)
    let a = [
        1.0, 2.0, -1.0, //
        3.0, -1.0, 2.0, //
        -2.0, 1.0, 4.0, //
        1.0, 1.0, 1.0, //
        0.5, -2.0, 1.5,
    ];
    let b = [2.5, 1.0, 3.0, 2.0, -1.5];
    let lb = [0.0, -0.5, 0.0];
    let ub = [1.0, 2.0, 1.5];
    let bvls = lsq_linear_bvls(&a, &b, 5, 3, &lb, &ub, &BvlsOptions::default()).unwrap();
    let mut bvls_warm_opts = BvlsOptions::default();
    bvls_warm_opts.start = Some(LeastSquaresStart::Parameters(bvls.x.clone()));
    let bvls_warm = lsq_linear_bvls(&a, &b, 5, 3, &lb, &ub, &bvls_warm_opts).unwrap();
    let nnls_res = nnls(&a, &b, 5, 3, None).unwrap();
    let mut nnls_warm_opts = NnlsOptions::default();
    nnls_warm_opts.max_iter = Some(20);
    nnls_warm_opts.start = Some(LeastSquaresStart::ActiveMask(nnls_res.active_mask.clone()));
    let nnls_warm = nnls_with_options(&a, &b, 5, 3, &nnls_warm_opts).unwrap();

    let h = [
        4.0, 1.0, 0.5, //
        1.0, 3.0, -0.5, //
        0.5, -0.5, 2.0,
    ];
    let c = [-3.0, -2.0, -1.0];
    let eq_a = [1.0, 1.0, 1.0];
    let eq_b = [1.5];
    let ineq_a = [1.0, -1.0, 0.0];
    let ineq_b = [0.2];
    let qp_lb = [0.0, 0.0, 0.0];
    let qp_ub = [1.2, 1.2, 1.2];
    let qp = solve_dense_qp(
        &h,
        &c,
        Some((&eq_a, &eq_b)),
        Some((&ineq_a, &ineq_b)),
        &qp_lb,
        &qp_ub,
        &QpOptions::default(),
    )
    .unwrap();

    // 13b. TRF extended options (MinpackLmpar + DiffStep + FiniteDiffScaling)
    let exp_t: Vec<f64> = vec![0.0, 0.5, 1.0, 1.5, 2.0, 2.5, 3.0];
    let exp_y: Vec<f64> = vec![2.9, 2.16, 1.64, 1.27, 1.01, 0.83, 0.7];
    let exp_res = BuiltinResidual::Exponential {
        t: exp_t,
        y: exp_y,
    };
    let x0 = vec![1.5, -0.3, 0.1];
    let mut prob = DataProblem::new(exp_res.clone(), x0.clone());
    prob.x_scale = XScale::Values(vec![2.0, 0.5, 0.25]);
    let trf_lmpar = solve_model_with_options(
        &exp_res,
        &x0,
        &TrfSolveOptions::from_trf(prob.options())
            .with_subproblem(TrustRegionSubproblem::MinpackLmpar)
            .with_diff_step(DiffStep::Scalar(1e-6))
            .with_diff_step_scaling(FiniteDiffScaling::FromXScale),
    )
    .unwrap();

    // Rank-deficient linear problem where MinpackLmpar differs from SciPy
    let rd_res = BuiltinResidual::Linear {
        a: vec![1.0, 0.0, 0.0, 0.0],
        b: vec![1e-3, 0.0],
        m: 2,
        n: 2,
    };
    let rd_x0 = vec![0.0, 0.0];
    let rd_prob = DataProblem::new(rd_res.clone(), rd_x0.clone());
    let rd_lmpar = solve_model_with_options(
        &rd_res,
        &rd_x0,
        &TrfSolveOptions::from_trf(rd_prob.options())
            .with_subproblem(TrustRegionSubproblem::MinpackLmpar),
    )
    .unwrap();

    json!({
        "rinexNav": {
            "bdsSat": bds_sat.to_string(),
            "b1iDelayHex": f64_hex(b1i_delay),
            "b1iB2iIfDelayHex": f64_hex(b1i_b2i_if_delay),
            "b1iB2iIfCodeHex": f64_hex(b1i_b2i_if_code),
            "storeIfCodeHex": f64_hex(store_if_code),
            "esbcSbasCount": store.sbas_records().len(),
            "kmsStoCount": sto_count,
            "kmsEopCount": eop_count,
        },
        "spp": {
            "placedPosHex": hex_slice(&sol_placed.position.as_array()),
            "placedClockHex": f64_hex(sol_placed.rx_clock_s),
            "dopRtkVelHex": hex_slice(&dop_rtk.velocity.as_ref().unwrap().velocity_m_s),
            "dopRangeVelHex": hex_slice(&dop_range.velocity.as_ref().unwrap().velocity_m_s),
            "dopRangeDriftHex": f64_hex(dop_range.velocity.as_ref().unwrap().clock_drift_s_s),
        },
        "sbas": {
            "t0IgpHex": f64_hex(t0_igp),
            "delayHex": f64_hex(sbas_delay),
            "varRtkHex": f64_hex(sbas_var_rtk),
            "varDo229Hex": f64_hex(sbas_var_do229),
            "sppRtkPosHex": hex_slice(&spp_sbas_rtk.position.as_array()),
            "sppDo229PosHex": hex_slice(&spp_sbas_do229.position.as_array()),
            "sppRtkCov00Hex": f64_hex(spp_sbas_rtk.position_covariance.ecef_m2[0][0]),
            "sppDo229Cov00Hex": f64_hex(spp_sbas_do229.position_covariance.ecef_m2[0][0]),
        },
        "ils": {
            "fixed": ils_res.fixed,
            "ratioHex": f64_hex(ils_res.ratio),
            "bestScoreHex": f64_hex(ils_res.best_score),
        },
        "relpos": {
            "hydrostaticFalseOk": relpos_off_ok,
            "hydrostaticFalsePosHex": hex_slice(&relpos_off_pos),
        },
        "lsq": {
            "bvlsXHex": hex_slice(&bvls.x),
            "bvlsCostHex": f64_hex(bvls.cost),
            "bvlsActive": bvls.active_mask,
            "bvlsWarmXHex": hex_slice(&bvls_warm.x),
            "nnlsXHex": hex_slice(&nnls_res.x),
            "nnlsNormHex": f64_hex(nnls_res.residual_norm),
            "nnlsWarmXHex": hex_slice(&nnls_warm.x),
            "qpXHex": hex_slice(&qp.x),
            "qpObjHex": f64_hex(qp.objective),
            "qpEqMultHex": hex_slice(&qp.equality_multipliers),
            "qpIneqMultHex": hex_slice(&qp.inequality_multipliers),
            "trfLmparXHex": hex_slice(&trf_lmpar.x),
            "trfLmparCostHex": f64_hex(trf_lmpar.cost),
            "rdLmparXHex": hex_slice(&rd_lmpar.x),
        },
    })
}

fn carry_jd_split(whole: f64, fraction: f64) -> JulianDateSplit {
    let carry = fraction.floor();
    JulianDateSplit::new(whole + carry, fraction - carry).unwrap()
}

fn unix_us_to_jd_pair(epoch_unix_us: i64) -> Sgp4JulianDate {
    const US_PER_DAY: i128 = 86_400_000_000;
    const UNIX_EPOCH_JD_INT: i128 = 2_440_587;
    let us = i128::from(epoch_unix_us);
    let days = us.div_euclid(US_PER_DAY);
    let rem_us = us.rem_euclid(US_PER_DAY);
    let mut whole = (UNIX_EPOCH_JD_INT + days) as f64;
    let mut fraction = 0.5 + (rem_us as f64) / (US_PER_DAY as f64);
    if fraction >= 1.0 {
        whole += 1.0;
        fraction -= 1.0;
    }
    Sgp4JulianDate(whole, fraction)
}

fn extended_surface_section(fixtures: &Path) -> Value {
    // --- A. Full-day rollover (11:58:50..=11:59:23 UTC + hourly) for split-JD almanac ---
    let spk_bytes = std::fs::read(fixtures.join("almanac/almanac_de421.spk")).unwrap();
    let spk = Spk::from_bytes(&spk_bytes).unwrap();
    let mut rollover_seconds = Vec::new();
    let mut sample_secs: Vec<u32> = (0..24).map(|h| h * 3600).collect();
    sample_secs.push(86_399);
    for s in 43_130..=43_163 {
        sample_secs.push(s);
    }
    sample_secs.sort_unstable();
    sample_secs.dedup();
    for sec in sample_secs {
        let h = (sec / 3600) as i32;
        let m = ((sec % 3600) / 60) as i32;
        let s = (sec % 60) as f64;
        let ts = TimeScales::from_utc(2025, 1, 1, h, m, s).unwrap();
        let tt_jd = carry_jd_split(ts.jd_whole, ts.tt_fraction);
        let tdb_jd = carry_jd_split(ts.jd_whole, ts.tdb_fraction);
        let analytic_tt =
            moon_phase_deg_jd(EphemerisSource::Analytic, AlmanacTimeScale::Tt, tt_jd).unwrap();
        let spk_tdb =
            moon_phase_deg_jd(EphemerisSource::Spk(&spk), AlmanacTimeScale::Tdb, tdb_jd).unwrap();
        rollover_seconds.push(json!({
            "secOfDay": sec,
            "h": h,
            "m": m,
            "s": sec % 60,
            "analyticTtHex": f64_hex(analytic_tt),
            "spkTdbHex": f64_hex(spk_tdb),
        }));
    }
    let ts_jan_1159 = TimeScales::from_utc(2025, 1, 1, 11, 59, 0.0).unwrap();
    let ts_apr_1159 = TimeScales::from_utc(2025, 4, 1, 11, 59, 0.0).unwrap();
    let ts_feb_1159 = TimeScales::from_utc(2025, 2, 1, 11, 59, 0.0).unwrap();
    let ts_mar_1159 = TimeScales::from_utc(2025, 3, 1, 11, 59, 0.0).unwrap();
    let ts_apr5_1159 = TimeScales::from_utc(2025, 4, 5, 11, 59, 0.0).unwrap();
    let roll_seasons_ana = seasons_jd(
        EphemerisSource::Analytic,
        AlmanacTimeScale::Tt,
        carry_jd_split(ts_jan_1159.jd_whole, ts_jan_1159.tt_fraction),
        carry_jd_split(ts_apr_1159.jd_whole, ts_apr_1159.tt_fraction),
        21_600.0,
        1.0,
    )
    .unwrap();
    let roll_seasons_spk = seasons_jd(
        EphemerisSource::Spk(&spk),
        AlmanacTimeScale::Tdb,
        carry_jd_split(ts_jan_1159.jd_whole, ts_jan_1159.tdb_fraction),
        carry_jd_split(ts_apr_1159.jd_whole, ts_apr_1159.tdb_fraction),
        21_600.0,
        1.0,
    )
    .unwrap();
    let roll_phases_ana = moon_phases_jd(
        EphemerisSource::Analytic,
        AlmanacTimeScale::Tt,
        carry_jd_split(ts_jan_1159.jd_whole, ts_jan_1159.tt_fraction),
        carry_jd_split(ts_feb_1159.jd_whole, ts_feb_1159.tt_fraction),
        21_600.0,
        1.0,
    )
    .unwrap();
    let roll_phases_spk = moon_phases_jd(
        EphemerisSource::Spk(&spk),
        AlmanacTimeScale::Tdb,
        carry_jd_split(ts_jan_1159.jd_whole, ts_jan_1159.tdb_fraction),
        carry_jd_split(ts_feb_1159.jd_whole, ts_feb_1159.tdb_fraction),
        21_600.0,
        1.0,
    )
    .unwrap();
    let roll_eclipses_ana = lunar_solar_eclipses_jd(
        EphemerisSource::Analytic,
        AlmanacTimeScale::Tt,
        carry_jd_split(ts_mar_1159.jd_whole, ts_mar_1159.tt_fraction),
        carry_jd_split(ts_apr5_1159.jd_whole, ts_apr5_1159.tt_fraction),
        21_600.0,
        1.0,
    )
    .unwrap();
    let roll_eclipses_spk = lunar_solar_eclipses_jd(
        EphemerisSource::Spk(&spk),
        AlmanacTimeScale::Tdb,
        carry_jd_split(ts_mar_1159.jd_whole, ts_mar_1159.tdb_fraction),
        carry_jd_split(ts_apr5_1159.jd_whole, ts_apr5_1159.tdb_fraction),
        21_600.0,
        1.0,
    )
    .unwrap();

    // --- B. Microsecond-precision TCA window ---
    let iss_l1 = "1 25544U 98067A   18184.80969102  .00001614  00000-0  31745-4 0  9993";
    let iss_l2 = "2 25544  51.6414 295.8524 0003435 262.6267 204.2868 15.54005638121106";
    let chaser_l2 = "2 25544  51.6414 295.8524 0003435 262.6267 202.7868 15.64005638121100";
    let sat_a = Satellite::from_tle_with_opsmode(iss_l1, iss_l2, OpsMode::Improved).unwrap();
    let sat_b = Satellite::from_tle_with_opsmode(iss_l1, chaser_l2, OpsMode::Improved).unwrap();
    let ep = sat_a.epoch_jd();
    let tca_start_us: i64 =
        (((ep.0 - 2_440_587.5) * 86_400_000_000.0) + ep.1 * 86_400_000_000.0).round() as i64 + 13;
    let tca_end_us: i64 = tca_start_us + 12_000_000_017;
    let tca_win =
        TcaWindow::new(unix_us_to_jd_pair(tca_start_us), unix_us_to_jd_pair(tca_end_us));
    let tca_us_report = screen_tca_catalog_serial(
        &[
            TcaCatalogEntry::new("ISS", sat_a.elements().clone()),
            TcaCatalogEntry::new("CHASER", sat_b.elements().clone()),
        ],
        tca_win,
        30.0,
        TcaCatalogScreeningOptions::default(),
    )
    .unwrap();

    // --- C. Store-derived SbasIonoGrid with band_entries + non-empty unavailableIgps ---
    let core_doc: Value =
        serde_json::from_str(&std::fs::read_to_string(fixtures.join("core_goldens.json")).unwrap())
            .unwrap();
    let fused = &core_doc["sppDoppler"];
    let sp3_bytes =
        std::fs::read(fixtures.join("GRG0MGXFIN_20201760000_01D_15M_ORB.SP3")).unwrap();
    let sp3 = Sp3::parse(&sp3_bytes).unwrap();
    let rx_init = [
        parse_hex_f64(fused["receiverEcefM"][0].as_str().unwrap()),
        parse_hex_f64(fused["receiverEcefM"][1].as_str().unwrap()),
        parse_hex_f64(fused["receiverEcefM"][2].as_str().unwrap()),
        0.0,
    ];
    let t_rx = parse_hex_f64(fused["tRxJ2000S"].as_str().unwrap());
    let obs: Vec<Observation> = fused["observations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| Observation {
            satellite_id: GnssSatelliteId::from_str(o["satelliteId"].as_str().unwrap()).unwrap(),
            pseudorange_m: parse_hex_f64(o["pseudorangeM"].as_str().unwrap()),
        })
        .collect();
    let sbas_geo = GnssSatelliteId::new(GnssSystem::Sbas, 20).unwrap();
    // Epoch ~60s before t_rx in GPS week/tow
    let sbas_t0 = t_rx - 60.0;
    let gps_sec = sbas_t0 + 630_763_200.0; // J2000 GPS epoch offset
    let sbas_week = (gps_sec / 604_800.0).floor() as u32;
    let sbas_tow = gps_sec - f64::from(sbas_week) * 604_800.0;
    let sbas_epoch = GnssWeekTow::new(TimeScale::Gpst, sbas_week, sbas_tow).unwrap();

    let mut sbas_store = SbasCorrectionStore::new();
    let mut sbas_frames_hex: Vec<String> = Vec::new();
    let mut push_sbas_msg = |msg: SbasMessage| {
        let block = SbasBlock {
            form: SbasWireForm::Framed250,
            message: msg,
            pad_bits: 0,
        };
        let bytes = block.encode().unwrap();
        sbas_store.ingest(&block.message, sbas_geo, sbas_epoch).unwrap();
        sbas_frames_hex.push(encode_hex_bytes(&bytes));
    };
    // Band 4 (-20..+15 lon) and Band 5 (+20..+55 lon): all 201 bits active.
    // Put two unavailable IGPs in Band 4:
    //   0-based pos 147 = (lat +45, lon +5) -> vertical_delay = 511 (DoNotUse)
    //   0-based pos 174 = (lat +50, lon +10) -> givei = 15 (NotMonitored)
    for band in [4u8, 5u8] {
        push_sbas_msg(SbasMessage::IgpMask(SbasIgpMask {
            preamble: 0x53,
            band_number: band,
            iodi: 2,
            mask: [true; 201],
            reserved: SpareBits(vec![(0, 4), (0, 1)]),
        }));
        for block_id in 0u8..14u8 {
            let mut entries: [SbasIgpDelay; 15] = core::array::from_fn(|slot| {
                let pos = usize::from(block_id) * 15 + slot;
                if band == 4 && pos == 147 {
                    SbasIgpDelay {
                        vertical_delay: 511,
                        givei: 4,
                    }
                } else if band == 4 && pos == 174 {
                    SbasIgpDelay {
                        vertical_delay: 16,
                        givei: 15,
                    }
                } else {
                    SbasIgpDelay {
                        vertical_delay: 14 + ((pos % 5) as u16),
                        givei: 4,
                    }
                }
            });
            // Keep trailing padding entries zeroed past 201
            for (slot, entry) in entries.iter_mut().enumerate() {
                if usize::from(block_id) * 15 + slot >= 201 {
                    *entry = SbasIgpDelay::default();
                }
            }
            push_sbas_msg(SbasMessage::IonoDelays(SbasIonoDelays {
                preamble: 0x53,
                band_number: band,
                block_id,
                iodi: 2,
                entries,
                reserved: SpareBits(vec![(0, 7)]),
            }));
        }
    }
    let store_grid_rtk = sbas_store
        .iono_grid(sbas_geo)
        .unwrap()
        .clone()
        .with_variance_model(SbasIonoVarianceModel::RtklibAgeScaled);
    let store_grid_do229 = store_grid_rtk
        .clone()
        .with_variance_model(SbasIonoVarianceModel::Do229);
    let rx_sbas_geo = Wgs84Geodetic::new(40.0 * DEG_TO_RAD, 0.0, 50.0).unwrap();
    let store_var_rtk = store_grid_rtk
        .slant_variance_m2(
            rx_sbas_geo,
            40.0 * DEG_TO_RAD,
            150.0 * DEG_TO_RAD,
            1_575_420_000.0,
            t_rx,
        )
        .unwrap();
    let store_var_do229 = store_grid_rtk
        .slant_variance_m2_with_model(
            rx_sbas_geo,
            40.0 * DEG_TO_RAD,
            150.0 * DEG_TO_RAD,
            1_575_420_000.0,
            t_rx,
            SbasIonoVarianceModel::Do229,
        )
        .unwrap();
    let store_var_do229_direct = store_grid_rtk
        .slant_variance_do229_m2(
            rx_sbas_geo,
            40.0 * DEG_TO_RAD,
            150.0 * DEG_TO_RAD,
            1_575_420_000.0,
        )
        .unwrap();
    let spp_store_inputs = SolveInputs {
        observations: obs.clone(),
        t_rx_j2000_s: t_rx,
        t_rx_second_of_day_s: 43_200.0,
        day_of_year: 176.0,
        initial_guess: rx_init,
        corrections: Corrections {
            ionosphere: true,
            troposphere: false,
        },
        klobuchar: KlobucharCoeffs {
            alpha: [0.0; 4],
            beta: [0.0; 4],
        },
        beidou_klobuchar: None,
        galileo_nequick: None,
        sbas_iono: Some(store_grid_do229.clone()),
        glonass_channels: BTreeMap::new(),
        met: SurfaceMet::default(),
        troposphere_model: TroposphereModel::Rtklib,
        robust: None,
        pseudorange_code: PseudorangeCode::SingleFrequency,
        qzss_clock: QzssClock::Gps,
    };
    let spp_store_sol = sidereon::solve_spp(
        &sp3,
        &spp_store_inputs,
        true,
        sidereon_core::positioning::SolvePolicy::default(),
    )
    .unwrap();
    let fde_store_sol = fde_spp(&sp3, &spp_store_inputs, true, &FdeSppOptions::default()).unwrap();

    // --- D. temeToGcrsWithTables permissive beforeCoverage & afterCoverage ---
    let eop_dir = fixtures.join("eop");
    let finals_all =
        parse_finals2000a(&std::fs::read(eop_dir.join("finals2000A_all_excerpt.txt")).unwrap())
            .unwrap();
    let c04_20 =
        parse_eop_20_c04(&std::fs::read(eop_dir.join("eopc04_20_excerpt.txt")).unwrap()).unwrap();
    let leaps_iers =
        parse_leap_seconds_list(&std::fs::read(eop_dir.join("iers_leap-seconds.list")).unwrap())
            .unwrap();
    let leap_entries = leaps_iers.to_leap_second_entries();
    let finals_ut1 = finals_all.to_ut1_entries(&FinalsConversionOptions::default());
    let finals_tables = TimeTables::new(&leap_entries, &finals_ut1).unwrap();
    let gcrs_pos = [6878.137, 1234.5, -2345.678];
    let teme_vel = [-1.2, 7.1, 2.3];
    let ts_before = TimeScales::from_utc_validated_with_tables(
        2010,
        1,
        1,
        0,
        0,
        0.0,
        ValidityMode::Permissive,
        finals_tables,
    )
    .unwrap();
    let (teme_before_p, teme_before_v) = teme_to_gcrs_compute(
        &TemeStateKm {
            position_km: gcrs_pos,
            velocity_km_s: teme_vel,
        },
        &ts_before.value,
        true,
    )
    .unwrap();
    let ts_after = TimeScales::from_utc_validated_with_tables(
        2030,
        1,
        1,
        0,
        0,
        0.0,
        ValidityMode::Permissive,
        finals_tables,
    )
    .unwrap();
    let (teme_after_p, teme_after_v) = teme_to_gcrs_compute(
        &TemeStateKm {
            position_km: gcrs_pos,
            velocity_km_s: teme_vel,
        },
        &ts_after.value,
        true,
    )
    .unwrap();

    // --- E. LatestUsable vs RtklibNearestReference differing on unhealthy nearer record ---
    let gps_text = std::fs::read_to_string(
        fixtures.join("nav/BRDC00IGS_R_20240050000_01D_MN_G03_G04_G05.rnx"),
    )
    .unwrap();
    let gps_lines: Vec<&str> = gps_text.lines().collect();
    let hdr_end = gps_lines
        .iter()
        .position(|l| l.contains("END OF HEADER"))
        .unwrap();
    let mut rec_blocks: Vec<Vec<String>> = Vec::new();
    let mut idx = hdr_end + 1;
    while idx + 7 < gps_lines.len() {
        if gps_lines[idx].starts_with("G03 ") {
            rec_blocks.push(gps_lines[idx..idx + 8].iter().map(|s| (*s).to_owned()).collect());
            if rec_blocks.len() == 2 {
                break;
            }
            idx += 8;
        } else {
            idx += 1;
        }
    }
    // Mark the second (later toe) G03 record unhealthy (sv_health = 1.0 in line 6, col 23..42).
    let mut unhealthy_block = rec_blocks[1].clone();
    let l6 = unhealthy_block[6].clone();
    let prefix = &l6[..23.min(l6.len())];
    let suffix = if l6.len() > 42 { &l6[42..] } else { "" };
    unhealthy_block[6] = format!("{prefix} 1.000000000000E+00{suffix}");
    let mut lu_lines: Vec<String> = gps_lines[..=hdr_end].iter().map(|s| (*s).to_owned()).collect();
    lu_lines.extend(rec_blocks[0].iter().cloned());
    lu_lines.extend(unhealthy_block.iter().cloned());
    let lu_nav_text = lu_lines.join("\n") + "\n";

    let mut lu_store_rtk = BroadcastEphemeris::from_nav(&lu_nav_text).unwrap();
    lu_store_rtk.set_selection_policy(
        sidereon_core::ephemeris::BroadcastSelectionPolicy::RtklibNearestReference,
    );
    let g03_id = GnssSatelliteId::new(GnssSystem::Gps, 3).unwrap();
    let rec0 = &lu_store_rtk.records()[0];
    let rec1 = &lu_store_rtk.records()[1];
    // Query 75% of the way from rec0.toe to rec1.toe (nearer rec1, which is unhealthy!)
    let t0_j2000 = f64::from(rec0.toe.week) * 604_800.0 + rec0.toe.tow_s - 630_763_200.0;
    let t1_j2000 = f64::from(rec1.toe.week) * 604_800.0 + rec1.toe.tow_s - 630_763_200.0;
    let t_lu_query = t0_j2000 + 0.75 * (t1_j2000 - t0_j2000);
    let rtk_sel = PosEph::position_clock_at_j2000_s(&lu_store_rtk, g03_id, t_lu_query);
    lu_store_rtk.set_selection_policy(BroadcastSelectionPolicy::LatestUsable);
    let lu_sel = PosEph::position_clock_at_j2000_s(&lu_store_rtk, g03_id, t_lu_query).unwrap();

    // --- F. BroadcastEphemeris placement SPP & Doppler velocity with options ---
    let esbc_text =
        std::fs::read_to_string(fixtures.join("nav/ESBC00DNK_R_20201770000_01D_MN.rnx")).unwrap();
    let mut esbc_store = BroadcastEphemeris::from_nav(&esbc_text).unwrap();
    esbc_store.set_selection_policy(
        sidereon_core::ephemeris::BroadcastSelectionPolicy::RtklibNearestReference,
    );
    let sp3_177 = Sp3::parse(
        &std::fs::read(fixtures.join("sp3/GBM0MGXRAP_20201770000_01D_05M_ORB_120epoch.sp3"))
            .unwrap(),
    )
    .unwrap();
    let t_177 = sp3_177.epochs_j2000_seconds()[20];
    let rx_esbc = [3_582_768.0_f64, 532_589.0_f64, 5_232_754.0_f64]; // near ESBC Denmark
    let rx_esbc_norm = (rx_esbc[0].powi(2) + rx_esbc[1].powi(2) + rx_esbc[2].powi(2)).sqrt();
    let mut bcast_obs = Vec::new();
    let mut bcast_dop = Vec::new();
    let mut bcast_place = BTreeMap::new();
    let c_light = 299_792_458.0;
    let f_l1 = 1_575_420_000.0;
    for prn in 1u8..=32u8 {
        let sat = GnssSatelliteId::new(GnssSystem::Gps, prn).unwrap();
        let Some((pos, clk)) = PosEph::position_clock_at_j2000_s(&esbc_store, sat, t_177) else {
            continue;
        };
        let dx = [pos[0] - rx_esbc[0], pos[1] - rx_esbc[1], pos[2] - rx_esbc[2]];
        let range = (dx[0].powi(2) + dx[1].powi(2) + dx[2].powi(2)).sqrt();
        let sin_el = (dx[0] * rx_esbc[0] + dx[1] * rx_esbc[1] + dx[2] * rx_esbc[2])
            / (range * rx_esbc_norm);
        if sin_el > 0.25 {
            let pr = range - c_light * clk;
            bcast_obs.push(Observation {
                satellite_id: sat,
                pseudorange_m: pr,
            });
            bcast_place.insert(sat, pr + 800.0);
            let (pos_p, _) = PosEph::position_clock_at_j2000_s(&esbc_store, sat, t_177 + 0.5).unwrap();
            let (pos_m, _) = PosEph::position_clock_at_j2000_s(&esbc_store, sat, t_177 - 0.5).unwrap();
            let vel = [pos_p[0] - pos_m[0], pos_p[1] - pos_m[1], pos_p[2] - pos_m[2]];
            let los = [dx[0] / range, dx[1] / range, dx[2] / range];
            let range_rate = vel[0] * los[0] + vel[1] * los[1] + vel[2] * los[2];
            let doppler_hz = -range_rate * (f_l1 / c_light);
            bcast_dop.push(DopplerObservation {
                satellite_id: sat,
                doppler_hz,
                carrier_hz: f_l1,
                sat_clock_drift_s_s: 0.0,
            });
        }
    }
    let bcast_inputs = SolveInputs {
        observations: bcast_obs.clone(),
        t_rx_j2000_s: t_177,
        t_rx_second_of_day_s: t_177.rem_euclid(86_400.0),
        day_of_year: 177.0,
        initial_guess: [rx_esbc[0] + 100.0, rx_esbc[1] - 50.0, rx_esbc[2] + 80.0, 0.0],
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
    };
    let bcast_placed = solve_with_placement_pseudoranges(
        &esbc_store,
        &bcast_inputs,
        SppPlacementOptions::new(&bcast_place),
        true,
    )
    .unwrap();
    let bcast_dop_sol = solve_with_doppler_velocity_with_options(
        &esbc_store,
        &bcast_inputs,
        &bcast_dop,
        true,
        DopplerVelocityOptions::default()
            .with_earth_rotation(DopplerEarthRotation::RangeDerivative),
    )
    .unwrap();

    // --- G. RINEX fields (GLONASS knownMessageFrameTimeS, KMS STO/EOP) ---
    let kms_text =
        std::fs::read_to_string(fixtures.join("nav/KMS300DNK_R_20221591000_01H_MN.rnx")).unwrap();
    let kms_store = BroadcastEphemeris::from_nav(&kms_text).unwrap();
    let first_glo = &kms_store.glonass_records()[0];
    let kms_file = parse_nav_file(&kms_text).unwrap();
    let first_sto = kms_file
        .entries
        .iter()
        .find_map(|e| match &e.item {
            NavItem::SystemTimeOffset(s) => Some(s),
            _ => None,
        })
        .unwrap();
    let eop_v4_text = concat!(
        "     4.00           N: GNSS NAV DATA    M: MIXED            RINEX VERSION / TYPE\n",
        "                                                            END OF HEADER\n",
        "> EOP G01 CNVX\n",
        "    2020 06 25 00 00 00 1.000000000000e-01 2.000000000000e-03 0.000000000000e+00\n",
        "                        3.000000000000e-01-4.000000000000e-03 0.000000000000e+00\n",
        "     3.456000000000e+05-2.000000000000e-01 5.000000000000e-04 0.000000000000e+00\n",
        "> EOP G02 CNVX\n",
        "    2020 06 25 00 00 00 1.000000000000e-01 2.000000000000e-03 0.000000000000e+00\n",
        "                        3.000000000000e-01-4.000000000000e-03 0.000000000000e+00\n",
        "     9.999000000000e+08-2.000000000000e-01 5.000000000000e-04 0.000000000000e+00\n",
    );
    let eop_v4_file = parse_nav_file(eop_v4_text).unwrap();
    let eop_frames: Vec<_> = eop_v4_file
        .entries
        .iter()
        .filter_map(|e| match &e.item {
            NavItem::EarthOrientation(eop) => Some(eop),
            _ => None,
        })
        .collect();
    let first_eop = eop_frames[0];
    let sentinel_eop = eop_frames[1];

    // --- H. Geoid *Rad & constructors ---
    let egm = egm96_grid();
    let lat_rad = 40.015_f64 * DEG_TO_RAD;
    let lon_rad = -105.2705_f64 * DEG_TO_RAD;
    let gtx_prvi_bytes = std::fs::read(fixtures.join("geoid/geoid18_prvi_window.gtx")).unwrap();
    let gtx_feet = GeoidGrid::from_proj_gtx_with_unit(&gtx_prvi_bytes, GeoidLengthUnit::Feet).unwrap();
    let bin_prvi_bytes = std::fs::read(fixtures.join("geoid/geoid18_prvi_window_le.bin")).unwrap();
    let bin_unspec = GeoidGrid::from_ngs_bin(&bin_prvi_bytes).unwrap();
    let cc_grid = GeoidGrid::new_cell_centered(
        40.0,
        -105.0,
        1.0,
        1.0,
        3,
        3,
        vec![10.0, 20.0, 30.0, 40.0, 50.0, 60.0, 70.0, 80.0, 90.0],
    )
    .unwrap();
    let cc_biquad_rad = cc_grid
        .undulation_biquadratic_rad(41.5 * DEG_TO_RAD, -103.5 * DEG_TO_RAD)
        .unwrap();
    let egm_chk_rad = egm
        .undulation_checked_rad(lat_rad, lon_rad, GeoidInterpolation::Bilinear)
        .unwrap();
    let egm_gap_rad = egm
        .undulation_or_gap_rad(lat_rad, lon_rad, GeoidInterpolation::Bilinear)
        .unwrap()
        .unwrap();
    let egm_ortho_rad = egm
        .orthometric_height_checked_rad(
            1655.0,
            lat_rad,
            lon_rad,
            &GeoidReferenceFrame::Wgs84,
            GeoidInterpolation::Bilinear,
        )
        .unwrap();
    let egm_ellip_rad = egm
        .ellipsoidal_height_checked_rad(
            1670.0,
            lat_rad,
            lon_rad,
            &GeoidReferenceFrame::Wgs84,
            GeoidInterpolation::Bilinear,
        )
        .unwrap();
    let egm_ortho_gap_rad = egm
        .orthometric_height_or_gap_rad(
            1655.0,
            lat_rad,
            lon_rad,
            &GeoidReferenceFrame::Wgs84,
            GeoidInterpolation::Bilinear,
        )
        .unwrap()
        .unwrap();
    let egm_ellip_gap_rad = egm
        .ellipsoidal_height_or_gap_rad(
            1670.0,
            lat_rad,
            lon_rad,
            &GeoidReferenceFrame::Wgs84,
            GeoidInterpolation::Bilinear,
        )
        .unwrap()
        .unwrap();
    let egm_ellip_gap_deg = egm
        .ellipsoidal_height_or_gap_deg(
            1670.0,
            40.015,
            -105.2705,
            &GeoidReferenceFrame::Wgs84,
            GeoidInterpolation::Bilinear,
        )
        .unwrap()
        .unwrap();

    // --- I. GeodesicEllipsoid.wgs84 & GeodesicPolygon constructors ---
    let wgs_el = GeodesicEllipsoid::wgs84();
    let oct_pts = [(0.0, 0.0), (0.0, 90.0), (90.0, 0.0)];
    let line_pts = [(0.0, 0.0), (0.0, 1.0), (1.0, 1.0)];
    let outer_pts = [(0.0, 0.0), (0.0, 2.0), (2.0, 2.0), (2.0, 0.0)];
    let hole_pts = [(0.5, 0.5), (1.5, 0.5), (1.5, 1.5), (0.5, 1.5)];
    let wgs_poly_area = wgs_el.polygon_area_perimeter(&oct_pts).unwrap();
    let wgs_poly_with = wgs_el
        .polygon_area_perimeter_with(
            &oct_pts,
            GeodesicPolygonOptions::default()
                .with_reverse(true)
                .with_signed(false),
        )
        .unwrap();
    let wgs_line_len = wgs_el.polyline_length(&line_pts).unwrap();
    let wgs_holes = wgs_el
        .polygon_with_holes_area_perimeter(&outer_pts, &[&hole_pts[..]])
        .unwrap();
    let wgs_holes_with = wgs_el
        .polygon_with_holes_area_perimeter_with(
            &outer_pts,
            &[&hole_pts[..]],
            GeodesicPolygonOptions::default().with_reverse(true),
        )
        .unwrap();
    let mut wgs_p = GeodesicPolygon::wgs84();
    wgs_p.add_point(0.0, 0.0).unwrap();
    wgs_p.add_point(0.0, 90.0).unwrap();
    wgs_p.add_point(90.0, 0.0).unwrap();
    let wgs_p_res = wgs_p.compute().unwrap();
    let mut wgs_pl = GeodesicPolygon::wgs84_polyline();
    for &(la, lo) in &line_pts {
        wgs_pl.add_point(la, lo).unwrap();
    }
    let wgs_pl_res = wgs_pl.compute().unwrap();

    // --- J. IgsErpFile.evaluate, C04Table, TimeTables.fromC04, TimeScales, PolarMotion ---
    let cod = IgsErpFile::parse(
        &std::fs::read_to_string(fixtures.join("igs_erp/COD0OPSFIN_20240350000_01D_01D_ERP.ERP"))
            .unwrap(),
    )
    .unwrap();
    let erp_inst = Instant::from_utc_civil(2024, 2, 4, 11, 59, 0.0).unwrap();
    let cod_eval_inst = cod.evaluate(erp_inst).unwrap();
    let cod_eval_opts = cod
        .evaluate_with_options(
            Instant::from_utc_civil(2024, 2, 7, 0, 0, 0.0).unwrap(),
            ErpEvalOptions::default()
                .with_out_of_range_policy(ErpOutOfRangePolicy::ExtrapolateRtklib),
        )
        .unwrap();
    let c04_opts = C04ConversionOptions::default();
    let c04_ut1 = c04_20.to_ut1_entries().unwrap();
    let c04_tables = TimeTables::new(&leap_entries, &c04_ut1).unwrap();
    let c04_pm_samples = c04_20.to_polar_motion_samples(&leap_entries).unwrap();
    let c04_pm_prov = c04_20
        .to_polar_motion_provider(leap_entries.clone())
        .unwrap();
    let tdb_2017 = j2000_seconds(2017, 1, 2, 6, 0, 0.0);
    let c04_pm_eval = c04_pm_prov.polar_motion_at_tdb_seconds(tdb_2017).unwrap();
    let (c04_b0, c04_b1) = c04_20.bracket_iers2010_samples(57753, &c04_opts).unwrap();
    let ts_builtin = TimeScales::from_utc(2024, 6, 15, 12, 0, 0.0).unwrap();
    let ts_scale_builtin = TimeScales::from_scale(TimeScale::Gpst, 2024, 6, 15, 12, 0, 18.0).unwrap();
    let ts_c04 = TimeScales::from_utc_with_tables(2017, 1, 2, 6, 0, 0.0, c04_tables).unwrap();
    let gmst_builtin = greenwich_mean_sidereal_time_radians(&ts_builtin).unwrap();
    let gast_builtin = greenwich_apparent_sidereal_time_radians(&ts_builtin).unwrap();
    let mat_g2i = gcrs_to_itrs_matrix(&ts_builtin).unwrap();
    let mat_i2g = itrs_to_gcrs_matrix(&ts_builtin).unwrap();
    let pm_s0 = PolarMotionSample::from_arcseconds(tdb_2017 - 86_400.0, 0.1, 0.2).unwrap();
    let pm_s1 = PolarMotionSample::from_radians(tdb_2017 + 86_400.0, pm_s0.polar_motion.xp_rad, pm_s0.polar_motion.yp_rad).unwrap();
    let pm_manual_prov = PolarMotionSeriesEarthOrientationProvider::new(vec![pm_s0, pm_s1])
        .unwrap()
        .with_time_tables(leap_entries.clone(), c04_ut1.clone())
        .unwrap()
        .with_validity(ValidityMode::Permissive);
    let pm_manual_orient = pm_manual_prov.orientation_at_tdb_seconds(tdb_2017).unwrap();

    json!({
        "almanacRollover": {
            "seconds": rollover_seconds,
            "seasonsAna0Hex": [f64_hex(roll_seasons_ana[0].time.jd_whole), f64_hex(roll_seasons_ana[0].time.fraction)],
            "seasonsSpk0Hex": [f64_hex(roll_seasons_spk[0].time.jd_whole), f64_hex(roll_seasons_spk[0].time.fraction)],
            "phasesAna0Hex": [f64_hex(roll_phases_ana[0].time.jd_whole), f64_hex(roll_phases_ana[0].time.fraction)],
            "phasesSpk0Hex": [f64_hex(roll_phases_spk[0].time.jd_whole), f64_hex(roll_phases_spk[0].time.fraction)],
            "eclipsesAna0Hex": [f64_hex(roll_eclipses_ana[0].time_maximum.jd_whole), f64_hex(roll_eclipses_ana[0].time_maximum.fraction)],
            "eclipsesSpk0Hex": [f64_hex(roll_eclipses_spk[0].time_maximum.jd_whole), f64_hex(roll_eclipses_spk[0].time_maximum.fraction)],
        },
        "tcaMicros": {
            "startUnixUs": tca_start_us.to_string(),
            "endUnixUs": tca_end_us.to_string(),
            "startJdHex": [f64_hex(unix_us_to_jd_pair(tca_start_us).0), f64_hex(unix_us_to_jd_pair(tca_start_us).1)],
            "endJdHex": [f64_hex(unix_us_to_jd_pair(tca_end_us).0), f64_hex(unix_us_to_jd_pair(tca_end_us).1)],
            "hitsCount": tca_us_report.hits.len(),
            "hit0MissHex": f64_hex(tca_us_report.hits[0].candidate.miss_distance_km),
            "hit0JdHex": [
                f64_hex(tca_us_report.hits[0].candidate.tca_time.0),
                f64_hex(tca_us_report.hits[0].candidate.tca_time.1),
            ],
        },
        "sbasStoreHandle": {
            "week": sbas_week,
            "towS": sbas_tow,
            "framesHex": sbas_frames_hex,
            "igpCount": store_grid_rtk.igps().len(),
            "unavailableCount": store_grid_rtk.unavailable_igps().len(),
            "storeVarRtkHex": f64_hex(store_var_rtk),
            "storeVarDo229Hex": f64_hex(store_var_do229),
            "storeVarDo229DirectHex": f64_hex(store_var_do229_direct),
            "sppPosHex": hex_slice(&spp_store_sol.position.as_array()),
            "sppClockHex": f64_hex(spp_store_sol.rx_clock_s),
            "sppCov00Hex": f64_hex(spp_store_sol.position_covariance.ecef_m2[0][0]),
            "sppUsedSats": spp_store_sol.used_sats.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
            "sppRejectedCount": spp_store_sol.rejected_sats.len(),
            "fdePosHex": hex_slice(&fde_store_sol.solution.position.as_array()),
            "fdeExcluded": fde_store_sol.excluded.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
        },
        "temePermissive": {
            "beforePosHex": hex_slice(&[teme_before_p.0, teme_before_p.1, teme_before_p.2]),
            "beforeVelHex": hex_slice(&[teme_before_v.0, teme_before_v.1, teme_before_v.2]),
            "afterPosHex": hex_slice(&[teme_after_p.0, teme_after_p.1, teme_after_p.2]),
            "afterVelHex": hex_slice(&[teme_after_v.0, teme_after_v.1, teme_after_v.2]),
        },
        "latestUsableDiff": {
            "navText": lu_nav_text,
            "queryJ2000SHex": f64_hex(t_lu_query),
            "rtkIsNone": rtk_sel.is_none(),
            "luPosHex": hex_slice(&lu_sel.0),
            "luClockHex": f64_hex(lu_sel.1),
        },
        "broadcastSpp": {
            "tRxJ2000SHex": f64_hex(t_177),
            "initialGuess": bcast_inputs.initial_guess,
            "observations": bcast_obs.iter().map(|o| json!({
                "satelliteId": o.satellite_id.to_string(),
                "pseudorangeMHex": f64_hex(o.pseudorange_m),
            })).collect::<Vec<_>>(),
            "doppler": bcast_dop.iter().map(|d| json!({
                "satelliteId": d.satellite_id.to_string(),
                "dopplerHzHex": f64_hex(d.doppler_hz),
                "carrierHzHex": f64_hex(d.carrier_hz),
            })).collect::<Vec<_>>(),
            "placedPosHex": hex_slice(&bcast_placed.position.as_array()),
            "placedClockHex": f64_hex(bcast_placed.rx_clock_s),
            "dopVelHex": hex_slice(&bcast_dop_sol.velocity.as_ref().unwrap().velocity_m_s),
            "dopDriftHex": f64_hex(bcast_dop_sol.velocity.as_ref().unwrap().clock_drift_s_s),
        },
        "rinexFields": {
            "firstGloSat": first_glo.satellite_id.to_string(),
            "firstGloKnownFrameTime": first_glo.known_message_frame_time_s(),
            "firstStoSat": first_sto.satellite_id.to_string(),
            "firstStoCode": first_sto.offset_code,
            "firstStoA0Hex": f64_hex(first_sto.a0_s),
            "firstStoKnownTx": first_sto.known_transmission_time_sow(),
            "eopV4Text": eop_v4_text,
            "firstEopSat": first_eop.satellite_id.to_string(),
            "firstEopToken": first_eop.message_token,
            "firstEopXp0Hex": first_eop.xp[0].map(f64_hex),
            "firstEopYp0Hex": first_eop.yp[0].map(f64_hex),
            "firstEopDut10Hex": first_eop.dut1[0].map(f64_hex),
            "firstEopKnownTx": first_eop.known_transmission_time_sow(),
            "sentinelEopKnownTx": sentinel_eop.known_transmission_time_sow(),
        },
        "geoidExtra": {
            "gtxFeetSample00Hex": f64_hex(gtx_feet.sample_m(0, 0).unwrap()),
            "binUnspecSample00Hex": f64_hex(bin_unspec.sample_m(0, 0).unwrap()),
            "ccBiquadRadHex": f64_hex(cc_biquad_rad),
            "egmChkRadHex": f64_hex(egm_chk_rad),
            "egmGapRadHex": f64_hex(egm_gap_rad),
            "egmOrthoRadHex": f64_hex(egm_ortho_rad),
            "egmEllipRadHex": f64_hex(egm_ellip_rad),
            "egmOrthoGapRadHex": f64_hex(egm_ortho_gap_rad),
            "egmEllipGapRadHex": f64_hex(egm_ellip_gap_rad),
            "egmEllipGapDegHex": f64_hex(egm_ellip_gap_deg),
        },
        "geodesicExtra": {
            "wgsPolyAreaHex": f64_hex(wgs_poly_area.area_m2.unwrap()),
            "wgsPolyPerimHex": f64_hex(wgs_poly_area.perimeter_m),
            "wgsPolyWithAreaHex": f64_hex(wgs_poly_with.area_m2.unwrap()),
            "wgsLineLenHex": f64_hex(wgs_line_len.perimeter_m),
            "wgsHolesAreaHex": f64_hex(wgs_holes.area_m2),
            "wgsHolesWithExtHex": f64_hex(wgs_holes_with.exterior_area_m2),
            "wgsPResAreaHex": f64_hex(wgs_p_res.area_m2.unwrap()),
            "wgsPlResPerimHex": f64_hex(wgs_pl_res.perimeter_m),
        },
        "eopErpAlmanacExtra": {
            "codEvalInstUt1Hex": f64_hex(cod_eval_inst.ut1_minus_utc_s),
            "codEvalOptsUt1Hex": f64_hex(cod_eval_opts.ut1_minus_utc_s),
            "c04Ut1Count": c04_ut1.len(),
            "c04PmSamplesCount": c04_pm_samples.len(),
            "c04PmEvalHex": [f64_hex(c04_pm_eval.xp_rad), f64_hex(c04_pm_eval.yp_rad)],
            "c04BracketMjds": [c04_b0.mjd_utc, c04_b1.mjd_utc],
            "tsBuiltinUt1Hex": f64_hex(ts_builtin.ut1_fraction),
            "tsScaleBuiltinUt1Hex": f64_hex(ts_scale_builtin.ut1_fraction),
            "tsC04Ut1Hex": f64_hex(ts_c04.ut1_fraction),
            "gmstBuiltinHex": f64_hex(gmst_builtin),
            "gastBuiltinHex": f64_hex(gast_builtin),
            "matG2iHex": hex_slice(&[
                mat_g2i[0][0], mat_g2i[0][1], mat_g2i[0][2],
                mat_g2i[1][0], mat_g2i[1][1], mat_g2i[1][2],
                mat_g2i[2][0], mat_g2i[2][1], mat_g2i[2][2],
            ]),
            "matI2gHex": hex_slice(&[
                mat_i2g[0][0], mat_i2g[0][1], mat_i2g[0][2],
                mat_i2g[1][0], mat_i2g[1][1], mat_i2g[1][2],
                mat_i2g[2][0], mat_i2g[2][1], mat_i2g[2][2],
            ]),
            "pmS0XpRadHex": f64_hex(pm_s0.polar_motion.xp_rad),
            "pmManualG2iHex": hex_slice(&[
                pm_manual_orient.gcrf_to_itrf_matrix()[0][0], pm_manual_orient.gcrf_to_itrf_matrix()[0][1], pm_manual_orient.gcrf_to_itrf_matrix()[0][2],
                pm_manual_orient.gcrf_to_itrf_matrix()[1][0], pm_manual_orient.gcrf_to_itrf_matrix()[1][1], pm_manual_orient.gcrf_to_itrf_matrix()[1][2],
                pm_manual_orient.gcrf_to_itrf_matrix()[2][0], pm_manual_orient.gcrf_to_itrf_matrix()[2][1], pm_manual_orient.gcrf_to_itrf_matrix()[2][2],
            ]),
        },
    })
}

fn option_contracts_section(fixtures: &Path) -> Value {
    // --- 1. Single-query IONEX heightM (0 m, 3000 m, 10000 m, and policy Hold at 3000 m) ---
    let ionex_bytes = std::fs::read(fixtures.join("synthetic_2map_7x7.20i")).unwrap();
    let ionex = Ionex::parse(&ionex_bytes).unwrap();
    let map0_j2000 = j2000_seconds(2020, 6, 24, 1, 0, 0.0);
    let map0_instant = Instant::from_nanos(TimeScale::Utc, (map0_j2000 as i128) * 1_000_000_000);
    let f_l1 = 1_575_420_000.0_f64;
    let rx_h = |h: f64| Wgs84Geodetic::new(40.0 * DEG_TO_RAD, 0.0, h).unwrap();
    let ionex_h0 =
        ionex_slant_delay(&ionex, rx_h(0.0), 10.0 * DEG_TO_RAD, 0.0, map0_instant, f_l1).unwrap();
    let ionex_h3000 =
        ionex_slant_delay(&ionex, rx_h(3000.0), 10.0 * DEG_TO_RAD, 0.0, map0_instant, f_l1)
            .unwrap();
    let ionex_h10000 =
        ionex_slant_delay(&ionex, rx_h(10000.0), 10.0 * DEG_TO_RAD, 0.0, map0_instant, f_l1)
            .unwrap();
    let after_epoch_j2000 = map0_j2000 + 7_200.0;
    let after_instant =
        Instant::from_nanos(TimeScale::Utc, (after_epoch_j2000 as i128) * 1_000_000_000);
    let hold_policy = IonexSlantPolicy::default().with_coverage(IonexCoveragePolicy::Hold);
    let ionex_hold_h3000 = ionex_slant_delay_with_policy(
        &ionex,
        rx_h(3000.0),
        10.0 * DEG_TO_RAD,
        0.0,
        after_instant,
        f_l1,
        hold_policy,
    )
    .unwrap();

    // --- 2. EmissionMediaBatchOptions (custom Met at h=2km, VMF1, Klobuchar, GalileoNequickG, IonexWithPolicy) ---
    let sp3_bytes =
        std::fs::read(fixtures.join("GRG0MGXFIN_20201760000_01D_15M_ORB.SP3")).unwrap();
    let sp3 = Sp3::parse(&sp3_bytes).unwrap();
    let instant_j2000 = |inst: Instant| match inst.repr {
        sidereon_core::astro::time::model::InstantRepr::JulianDate(jd) => {
            ((jd.jd_whole - 2_451_545.0) + jd.fraction) * 86_400.0
        }
        sidereon_core::astro::time::model::InstantRepr::Nanos(ns) => (ns as f64) / 1.0e9,
    };
    let em_epoch_j2000 = instant_j2000(sp3.epochs[40]);
    let (rx2k_x, rx2k_y, rx2k_z) =
        sidereon_core::astro::frames::transforms::geodetic_to_itrs(40.0, 11.0, 2.0).unwrap();
    let rx2k_ecef = [rx2k_x * 1000.0, rx2k_y * 1000.0, rx2k_z * 1000.0];
    let em_sats = [
        GnssSatelliteId::from_str("G16").unwrap(),
        GnssSatelliteId::from_str("E01").unwrap(),
    ];
    let em_epochs = [em_epoch_j2000, em_epoch_j2000];
    let mut opts_std_tropo = EmissionMediaBatchOptions::default();
    opts_std_tropo.media.troposphere = Some(ObservableTroposphereCorrection::default());
    let em_std_tropo =
        emission_media_batch_at_j2000_s(&sp3, &em_sats, &em_epochs, rx2k_ecef, opts_std_tropo)
            .unwrap();

    let local_met = Met::new(795.0, 275.0, 0.20).unwrap();
    let mut opts_local_met = EmissionMediaBatchOptions::default();
    opts_local_met.media.troposphere = Some(ObservableTroposphereCorrection {
        met: local_met,
        mapping: MappingModel::Niell,
    });
    let em_local_met =
        emission_media_batch_at_j2000_s(&sp3, &em_sats, &em_epochs, rx2k_ecef, opts_local_met)
            .unwrap();

    let vmf1_mapping = MappingModel::Vmf1 {
        ah: 0.00123203,
        aw: 0.00055655,
    };
    let mut opts_vmf1 = EmissionMediaBatchOptions::default();
    opts_vmf1.media.troposphere = Some(ObservableTroposphereCorrection {
        met: local_met,
        mapping: vmf1_mapping,
    });
    let em_vmf1 =
        emission_media_batch_at_j2000_s(&sp3, &em_sats, &em_epochs, rx2k_ecef, opts_vmf1).unwrap();

    let klob_params = KlobucharParams {
        alpha: [1.1176e-8, 7.4506e-9, -5.9605e-8, -5.9605e-8],
        beta: [9.0112e4, 0.0, -1.9661e5, 6.5536e4],
    };
    let mut opts_klob = EmissionMediaBatchOptions::default();
    opts_klob.media.ionosphere = Some(ObservableIonosphereCorrection::Broadcast(
        IonoModel::Klobuchar(klob_params),
    ));
    let em_klob =
        emission_media_batch_at_j2000_s(&sp3, &em_sats, &em_epochs, rx2k_ecef, opts_klob).unwrap();

    let neq_coeffs = GalileoNequickCoeffs {
        ai0: 63.7,
        ai1: 0.52,
        ai2: 0.001,
    };
    let mut opts_neq = EmissionMediaBatchOptions::default();
    opts_neq.media.ionosphere = Some(ObservableIonosphereCorrection::Broadcast(
        IonoModel::GalileoNequickG(neq_coeffs),
    ));
    let em_neq =
        emission_media_batch_at_j2000_s(&sp3, &em_sats, &em_epochs, rx2k_ecef, opts_neq).unwrap();

    let mut opts_ionex_hold = EmissionMediaBatchOptions::default();
    opts_ionex_hold.media.ionosphere = Some(ObservableIonosphereCorrection::IonexWithPolicy(
        &ionex,
        hold_policy,
    ));
    let em_ionex_hold =
        emission_media_batch_at_j2000_s(&sp3, &em_sats, &em_epochs, rx2k_ecef, opts_ionex_hold)
            .unwrap();

    // --- 3. DGNSS robust + qzssClock: "separate" ---
    let cod_sp3_bytes =
        std::fs::read(fixtures.join("sp3/COD0MGXFIN_20201770000_01D_05M_ORB.SP3")).unwrap();
    let cod_sp3 = Sp3::parse(&cod_sp3_bytes).unwrap();
    let dgnss_epoch_idx = 144usize;
    let dgnss_t_rx = instant_j2000(cod_sp3.epochs[dgnss_epoch_idx]);
    let (tbx, tby, tbz) =
        sidereon_core::astro::frames::transforms::geodetic_to_itrs(35.68, 139.76, 0.1).unwrap();
    let dgnss_base = [tbx * 1000.0, tby * 1000.0, tbz * 1000.0];
    let dgnss_rover = [
        dgnss_base[0] + 1500.0,
        dgnss_base[1] - 1200.0,
        dgnss_base[2] + 900.0,
    ];
    let c_m_s = 299_792_458.0_f64;
    let synth_dgnss = |rx: [f64; 3], rx_clk_gps: f64, rx_clk_qzss_extra: f64| {
        let r_norm = (rx[0] * rx[0] + rx[1] * rx[1] + rx[2] * rx[2]).sqrt();
        let up = [rx[0] / r_norm, rx[1] / r_norm, rx[2] / r_norm];
        let mut out = Vec::new();
        for sat in cod_sp3.satellites() {
            if !matches!(sat.system, GnssSystem::Gps | GnssSystem::Qzss) {
                continue;
            }
            let Ok(state) = cod_sp3.state(*sat, dgnss_epoch_idx) else {
                continue;
            };
            let Some(sat_clk) = state.clock_s else {
                continue;
            };
            let pos = state.position.as_array();
            let los = [pos[0] - rx[0], pos[1] - rx[1], pos[2] - rx[2]];
            let range = (los[0] * los[0] + los[1] * los[1] + los[2] * los[2]).sqrt();
            let sin_el = (los[0] * up[0] + los[1] * up[1] + los[2] * up[2]) / range;
            if sin_el.asin().to_degrees() < 10.0 {
                continue;
            }
            let extra = if sat.system == GnssSystem::Qzss {
                rx_clk_qzss_extra
            } else {
                0.0
            };
            out.push(CodeObservation::new(
                sat.to_string(),
                range + c_m_s * (rx_clk_gps + extra - sat_clk),
            ));
        }
        out
    };
    let base_obs = synth_dgnss(dgnss_base, 1.0e-6, 0.0);
    let rover_obs_clean = synth_dgnss(dgnss_rover, -2.0e-6, 0.0);
    let mut rover_obs_fault = rover_obs_clean.clone();
    rover_obs_fault[0].pseudorange_m += 300.0;
    let rover_obs_qzss_bias = synth_dgnss(dgnss_rover, -2.0e-6, 5.0e-7); // +150 m QZSS clock offset on rover!

    let make_dgnss_inputs = |robust: Option<RobustConfig>, qzss_clock: QzssClock| SolveInputs {
        observations: Vec::new(),
        t_rx_j2000_s: dgnss_t_rx,
        t_rx_second_of_day_s: 43_200.0,
        day_of_year: 177.0,
        initial_guess: [dgnss_rover[0], dgnss_rover[1], dgnss_rover[2], 0.0],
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
        robust,
        pseudorange_code: PseudorangeCode::SingleFrequency,
        qzss_clock,
        troposphere_model: TroposphereModel::Rtklib,
    };
    let mut rob_cfg = RobustConfig::default();
    rob_cfg.huber_k = 1.345;
    rob_cfg.scale_floor_m = 1.0;
    rob_cfg.max_outer = 40;
    rob_cfg.outer_tol_m = 1e-4;
    let dgnss_robust_sol = dgnss_solve_position(
        &cod_sp3,
        dgnss_base,
        &base_obs,
        &rover_obs_fault,
        make_dgnss_inputs(Some(rob_cfg), QzssClock::Gps),
        true,
    )
    .unwrap();
    let dgnss_qzss_gps_sol = dgnss_solve_position(
        &cod_sp3,
        dgnss_base,
        &base_obs,
        &rover_obs_qzss_bias,
        make_dgnss_inputs(None, QzssClock::Gps),
        true,
    )
    .unwrap();
    let dgnss_qzss_sep_sol = dgnss_solve_position(
        &cod_sp3,
        dgnss_base,
        &base_obs,
        &rover_obs_qzss_bias,
        make_dgnss_inputs(None, QzssClock::Separate),
        true,
    )
    .unwrap();

    // --- 4. SolvePolicy / SolutionValidationOptions (spaceborne r = 8_500_000 m) ---
    let space_rx = [8_500_000.0_f64, 0.0, 0.0];
    let space_epoch_idx = 48usize;
    let space_t_rx = instant_j2000(sp3.epochs[space_epoch_idx]);
    let mut space_obs = Vec::new();
    for sat in sp3.satellites() {
        if sat.system != GnssSystem::Gps {
            continue;
        }
        let Ok(state) = sp3.state(*sat, space_epoch_idx) else {
            continue;
        };
        let Some(sat_clk) = state.clock_s else {
            continue;
        };
        let pos = state.position.as_array();
        let los = [pos[0] - space_rx[0], pos[1] - space_rx[1], pos[2] - space_rx[2]];
        let range = (los[0] * los[0] + los[1] * los[1] + los[2] * los[2]).sqrt();
        // Zenith unit vector at [8.5e6, 0, 0] is [1, 0, 0]
        if (los[0] / range).asin().to_degrees() < 10.0 {
            continue;
        }
        space_obs.push(Observation {
            satellite_id: *sat,
            pseudorange_m: range - c_m_s * sat_clk,
        });
    }
    let space_inputs = SolveInputs {
        observations: space_obs.clone(),
        t_rx_j2000_s: space_t_rx,
        t_rx_second_of_day_s: 43_200.0,
        day_of_year: 176.0,
        initial_guess: [space_rx[0], space_rx[1], space_rx[2], 0.0],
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
        robust: None,
        pseudorange_code: PseudorangeCode::SingleFrequency,
        qzss_clock: QzssClock::Gps,
        troposphere_model: TroposphereModel::Rtklib,
    };
    let mut space_validation = SolutionValidationOptions::default();
    space_validation.max_plausible_radius_m = 10_000_000.0;
    let space_policy = SolvePolicy {
        validation: space_validation,
        coarse_search_seeds: None,
    };
    let space_sol = sidereon::solve_spp(&sp3, &space_inputs, true, space_policy).unwrap();

    // --- 5. Troposphere ZwdAltitudeScaled, VMF1, zwd_zenith_wet_delay, tropo_zwd_delay_xyz ---
    let zwd_profile = ZwdProfile {
        altitude_clamp: AltitudeClamp {
            min_m: -200.0,
            max_m: 8_000.0,
        },
        sea_level_zenith_wet_delay_m: 0.30,
        wet_scale_height_m: 2_200.0,
    };
    let tropo_rx = Wgs84Geodetic::new(45.0 * DEG_TO_RAD, 0.0, 1_500.0).unwrap();
    let tropo_met = Met::new(850.0, 280.0, 0.45).unwrap();
    let tropo_zenith_zwd =
        tropo_zenith(TropoModel::ZwdAltitudeScaled(zwd_profile), tropo_rx, tropo_met).unwrap();
    let tropo_epoch =
        Instant::from_julian_date(TimeScale::Gpst, JulianDateSplit::new(2459242.5, 0.0).unwrap());
    let tropo_map_vmf1 = tropo_mapping(
        vmf1_mapping,
        5.0 * DEG_TO_RAD,
        Wgs84Geodetic::new(45.0 * DEG_TO_RAD, 0.0, 500.0).unwrap(),
        tropo_epoch,
    )
    .unwrap();
    let tropo_map_niell = tropo_mapping(
        MappingModel::Niell,
        5.0 * DEG_TO_RAD,
        Wgs84Geodetic::new(45.0 * DEG_TO_RAD, 0.0, 500.0).unwrap(),
        tropo_epoch,
    )
    .unwrap();
    let zwd_wet_1500 = zwd_zenith_wet_delay(zwd_profile, 1_500.0).unwrap();
    let zwd_opts = ZwdSlantOptions::new(ZwdEpoch::new(12_345, 180).unwrap(), zwd_profile).unwrap();
    let zwd_rx_xyz = [rx2k_ecef[0], rx2k_ecef[1], rx2k_ecef[2]];
    let zwd_sat_xyz = [
        zwd_rx_xyz[0] + 12_000_000.0,
        zwd_rx_xyz[1] + 8_000_000.0,
        zwd_rx_xyz[2] + 15_000_000.0,
    ];
    let zwd_xyz_delay = tropo_zwd_delay_xyz(zwd_opts, &zwd_sat_xyz, &zwd_rx_xyz, |xyz| {
        let (lat, lon, alt_km) = sidereon_core::astro::frames::transforms::itrs_to_geodetic_compute(
            xyz[0] / 1000.0,
            xyz[1] / 1000.0,
            xyz[2] / 1000.0,
        )
        .unwrap();
        [lon, lat, alt_km * 1000.0]
    })
    .unwrap();
    let tropo_slant_sub = tropo_slant(
        -5.0 * DEG_TO_RAD,
        Wgs84Geodetic::new(45.0 * DEG_TO_RAD, 10.0 * DEG_TO_RAD, 0.0).unwrap(),
        Met::new(1013.25, 288.15, 0.5).unwrap(),
        tropo_epoch,
    )
    .unwrap();

    // --- 6. Covariance propagation DP54 (method = None) vs DP853 ---
    let cov0 = Covariance6::from_diagonal([1e-4, 2e-4, 3e-4, 1e-8, 2e-8, 3e-8]).unwrap();
    let cov_times = [0.0, 600.0, 1200.0];
    let cov_opts = CovariancePropagationOptions::default();
    let mut dp54_coarse_opts = IntegratorOptions::default();
    dp54_coarse_opts.method = None;
    dp54_coarse_opts.rel_tol = 1e-3;
    dp54_coarse_opts.initial_step = 100.0;
    dp54_coarse_opts.dense_output = false;
    let cov_dp54_coarse = StatePropagator::new(
        0.0,
        [7000.0, 0.0, 0.0],
        [0.0, 7.546049108166282, 0.0],
        ForceModelKind::two_body(),
        IntegratorKind::Dp54,
    )
    .with_options(dp54_coarse_opts)
    .propagate_covariance(
        LabeledCovariance6 {
            covariance: cov0,
            frame: CovarianceFrame::Inertial,
        },
        &cov_times,
        &cov_opts,
    )
    .unwrap();

    let mut dp54_fine_opts = IntegratorOptions::default();
    dp54_fine_opts.method = None;
    dp54_fine_opts.rel_tol = 1e-12;
    dp54_fine_opts.initial_step = 1.0;
    dp54_fine_opts.dense_output = false;
    let cov_dp54_fine = StatePropagator::new(
        0.0,
        [7000.0, 0.0, 0.0],
        [0.0, 7.546049108166282, 0.0],
        ForceModelKind::two_body(),
        IntegratorKind::Dp54,
    )
    .with_options(dp54_fine_opts)
    .propagate_covariance(
        LabeledCovariance6 {
            covariance: cov0,
            frame: CovarianceFrame::Inertial,
        },
        &cov_times,
        &cov_opts,
    )
    .unwrap();

    let mut dp853_opts = IntegratorOptions::default();
    dp853_opts.method = Some(IntegrationMethod::DormandPrince853);
    dp853_opts.dense_output = false;
    let cov_dp853 = StatePropagator::new(
        0.0,
        [7000.0, 0.0, 0.0],
        [0.0, 7.546049108166282, 0.0],
        ForceModelKind::two_body(),
        IntegratorKind::Dp54,
    )
    .with_options(dp853_opts)
    .propagate_covariance(
        LabeledCovariance6 {
            covariance: cov0,
            frame: CovarianceFrame::Inertial,
        },
        &cov_times,
        &cov_opts,
    )
    .unwrap();

    // --- 7. DecayConfig muKm3S2 + integratorOptions + explicit DP54 ---
    let decay_sw = SpaceWeather {
        f107: 150.0,
        f107a: 150.0,
        ap: 12.0,
    };
    let decay_drag = DragParameters::from_bc_factor_m2_kg(0.02, decay_sw, 100.0).unwrap();
    let decay_init = CartesianState::new(
        j2000_seconds(2003, 10, 30, 12, 0, 0.0),
        [6478.3, 0.0, 0.13],
        [0.0, 7.85, 0.01],
    );
    let decay_mu_cfg = DecayConfig::new(decay_drag)
        .with_force_model(PropagationForceModel::TwoBody)
        .with_mu_km3_s2(Some(398_600.0))
        .with_scan_step_s(30.0)
        .with_max_duration_s(7200.0)
        .with_max_scan_samples(300)
        .with_reentry_altitude_km(100.0)
        .with_crossing_tolerance_s(1.0);
    let decay_mu_est = estimate_decay(decay_init, &decay_mu_cfg).unwrap();

    let decay_method_init = CartesianState::new(
        decay_init.epoch_tdb_seconds,
        [6485.0, 0.0, 0.13],
        [0.0, 7.85, 0.01],
    );
    let mut decay_dp54_a_opts = IntegratorOptions::default();
    decay_dp54_a_opts.method = None;
    decay_dp54_a_opts.rel_tol = 1e-4;
    decay_dp54_a_opts.initial_step = 20.0;
    let decay_dp54_a_cfg = DecayConfig::new(decay_drag)
        .with_force_model(PropagationForceModel::TwoBody)
        .with_integrator(IntegratorKind::Dp54)
        .with_options(decay_dp54_a_opts)
        .with_scan_step_s(30.0)
        .with_max_duration_s(7200.0)
        .with_max_scan_samples(300)
        .with_reentry_altitude_km(101.0)
        .with_crossing_tolerance_s(1e-6);
    let decay_dp54_a_est = estimate_decay(decay_method_init, &decay_dp54_a_cfg).unwrap();

    let mut decay_dp54_b_opts = IntegratorOptions::default();
    decay_dp54_b_opts.method = None;
    decay_dp54_b_opts.rel_tol = 1e-11;
    decay_dp54_b_opts.initial_step = 1.0;
    let decay_dp54_b_cfg = DecayConfig::new(decay_drag)
        .with_force_model(PropagationForceModel::TwoBody)
        .with_integrator(IntegratorKind::Dp54)
        .with_options(decay_dp54_b_opts)
        .with_scan_step_s(30.0)
        .with_max_duration_s(7200.0)
        .with_max_scan_samples(300)
        .with_reentry_altitude_km(101.0)
        .with_crossing_tolerance_s(1e-6);
    let decay_dp54_b_est = estimate_decay(decay_method_init, &decay_dp54_b_cfg).unwrap();

    let mut decay_dp853_opts = IntegratorOptions::default();
    decay_dp853_opts.method = Some(IntegrationMethod::DormandPrince853);
    let decay_dp853_cfg = DecayConfig::new(decay_drag)
        .with_force_model(PropagationForceModel::TwoBody)
        .with_integrator(IntegratorKind::Dp54)
        .with_options(decay_dp853_opts)
        .with_scan_step_s(30.0)
        .with_max_duration_s(7200.0)
        .with_max_scan_samples(300)
        .with_reentry_altitude_km(101.0)
        .with_crossing_tolerance_s(1e-6);
    let decay_dp853_est = estimate_decay(decay_method_init, &decay_dp853_cfg).unwrap();
    assert!(decay_dp54_a_est.time_to_decay_s > 0.0);
    assert!(decay_dp54_b_est.time_to_decay_s > 0.0);
    assert!(decay_dp853_est.time_to_decay_s > 0.0);
    assert_ne!(
        decay_dp54_a_est.reentry_state.position_array()[0].to_bits(),
        decay_dp54_b_est.reentry_state.position_array()[0].to_bits()
    );
    assert_ne!(
        decay_dp54_b_est.reentry_state.position_array()[0].to_bits(),
        decay_dp853_est.reentry_state.position_array()[0].to_bits()
    );

    let eop_samples = [52941, 52942, 52943]
        .map(|mjd_utc| Iers2010EopSample {
            mjd_utc,
            xp_arcsec: 0.25,
            yp_arcsec: 0.35,
            ut1_minus_utc_s: -0.35,
            lod_s: 0.001,
            dx_arcsec: 0.0,
            dy_arcsec: 0.0,
            pole_rates_rad_s: None,
        })
        .to_vec();
    let eop_provider = Arc::new(Iers2010EarthOrientationProvider::new(eop_samples).unwrap());
    let eop_dyn: Arc<dyn EarthOrientationProvider> = eop_provider.clone();
    let custom_ctx = PropagationContext::new().with_body_fixed_frame_provider(eop_dyn);
    let decay_ctx_mu = estimate_decay_with_context(decay_init, &decay_mu_cfg, &custom_ctx).unwrap();

    let sw_bytes = std::fs::read(fixtures.join("space_weather/SW-All-20260702-trim.csv")).unwrap();
    let sw_table = Arc::new(parse_space_weather(&sw_bytes).unwrap().value);
    let sw_source = SpaceWeatherSource::Table(Arc::clone(&sw_table));
    let decay_sw_mu = estimate_decay_with_source(decay_init, &decay_mu_cfg, &sw_source).unwrap();
    let decay_sw_ctx_mu =
        estimate_decay_with_source_and_context(decay_init, &decay_mu_cfg, &sw_source, &custom_ctx)
            .unwrap();

    // --- 8. OrbitFitOptions spaceWeather + propagationContext ---
    let fit_epoch0 = j2000_seconds(2003, 10, 30, 12, 0, 0.0);
    let fit_epochs: Vec<f64> = (0..7).map(|i| fit_epoch0 + (i as f64) * 60.0).collect();
    let leo_prop = StatePropagator::new(
        fit_epoch0,
        [6678.0, 0.0, 0.0],
        [0.0, 7.725, 0.15],
        ForceModelKind::earth_phase_b(4, 4, None).unwrap(),
        IntegratorKind::Rk4,
    )
    .with_drag(DragParameters::from_bc_factor_m2_kg(0.02, decay_sw, 100.0).unwrap());
    let leo_states = leo_prop
        .ephemeris_with_context(&fit_epochs, &custom_ctx)
        .unwrap();
    let fit_sat = GnssSatelliteId::from_str("G01").unwrap();
    let mut fit_samples = Vec::new();
    let mut fit_samples_json = Vec::new();
    for state in &leo_states {
        let orient = eop_provider
            .orientation_at_tdb_seconds(state.epoch_tdb_seconds)
            .unwrap();
        let r = orient.gcrf_to_itrf_matrix();
        let p = state.position_array();
        let ecef_m = [
            (r[0][0] * p[0] + r[0][1] * p[1] + r[0][2] * p[2]) * 1000.0,
            (r[1][0] * p[0] + r[1][1] * p[1] + r[1][2] * p[2]) * 1000.0,
            (r[2][0] * p[0] + r[2][1] * p[1] + r[2][2] * p[2]) * 1000.0,
        ];
        let inst = Instant::from_julian_date(
            TimeScale::Gpst,
            carry_jd_split(2_451_545.0, state.epoch_tdb_seconds / 86_400.0),
        );
        fit_samples.push(PreciseEphemerisSample::new(
            fit_sat,
            inst,
            ecef_m,
            None,
        ));
        fit_samples_json.push(json!({
            "sat": "G01",
            "epochHex": f64_hex(state.epoch_tdb_seconds),
            "positionEcefMHex": hex_slice(&ecef_m),
        }));
    }

    let mut fit_opts_sw_default = OrbitFitOptions::default();
    fit_opts_sw_default.force_model = ForceModelKind::two_body();
    fit_opts_sw_default.integrator = IntegratorKind::Rk4;
    fit_opts_sw_default.integrator_options.initial_step = 10.0;
    fit_opts_sw_default.drag =
        Some(DragParameters::from_bc_factor_m2_kg(0.02, decay_sw, 100.0).unwrap());
    let fit_sw_none =
        fit_precise_ephemeris_sample_orbit(&fit_samples, fit_sat, &fit_opts_sw_default).unwrap();

    let mut fit_opts_sw_table = fit_opts_sw_default.clone();
    fit_opts_sw_table.space_weather = Some(SpaceWeatherSource::Table(Arc::clone(&sw_table)));
    let fit_sw_table =
        fit_precise_ephemeris_sample_orbit(&fit_samples, fit_sat, &fit_opts_sw_table).unwrap();

    let mut fit_opts_sw_policy = fit_opts_sw_default.clone();
    fit_opts_sw_policy.space_weather = Some(SpaceWeatherSource::TableWithPolicy(
        Arc::clone(&sw_table),
        SpaceWeatherPolicy::lenient(),
    ));
    let fit_sw_policy =
        fit_precise_ephemeris_sample_orbit(&fit_samples, fit_sat, &fit_opts_sw_policy).unwrap();

    let mut fit_opts_sw_fixed = fit_opts_sw_default.clone();
    fit_opts_sw_fixed.space_weather = Some(SpaceWeatherSource::Fixed(SpaceWeather {
        f107: 220.0,
        f107a: 200.0,
        ap: 80.0,
    }));
    let fit_sw_fixed =
        fit_precise_ephemeris_sample_orbit(&fit_samples, fit_sat, &fit_opts_sw_fixed).unwrap();

    let mut fit_opts_ctx_default = OrbitFitOptions::default();
    fit_opts_ctx_default.force_model = ForceModelKind::earth_phase_b(4, 4, None).unwrap();
    fit_opts_ctx_default.integrator = IntegratorKind::Rk4;
    fit_opts_ctx_default.integrator_options.initial_step = 10.0;
    assert!(
        fit_precise_ephemeris_sample_orbit(&fit_samples, fit_sat, &fit_opts_ctx_default).is_err()
    );

    let mut fit_opts_ctx_custom = fit_opts_ctx_default.clone();
    fit_opts_ctx_custom.propagation_context = custom_ctx.clone();
    let fit_ctx_custom =
        fit_precise_ephemeris_sample_orbit(&fit_samples, fit_sat, &fit_opts_ctx_custom).unwrap();

    let mut fit_opts_drag_ctx_custom = fit_opts_sw_default.clone();
    fit_opts_drag_ctx_custom.propagation_context = custom_ctx.clone();
    let fit_drag_ctx_custom =
        fit_precise_ephemeris_sample_orbit(&fit_samples, fit_sat, &fit_opts_drag_ctx_custom)
            .unwrap();

    // --- 9. SP3 ContinuityOptions SpeedBound::ExplicitMaxSpeed(f64) ---
    let sp3_samples = sp3.precise_ephemeris_samples();
    let cont_opts =
        ContinuityOptions::new(Some(SpeedBound::ExplicitMaxSpeed(1500.0)), None).unwrap();
    let cont_report = check_continuity(&sp3_samples, &cont_opts).unwrap();
    let first_speed_defect = cont_report
        .defects
        .iter()
        .find_map(|d| match d {
            sidereon_core::ephemeris::ContinuityDefect::SpeedBound {
                implied_speed_m_s,
                bound_m_s,
                ..
            } => Some((*implied_speed_m_s, *bound_m_s)),
            _ => None,
        })
        .unwrap();
    let win_from = instant_j2000(sp3.epochs[10]);
    let win_to = instant_j2000(sp3.epochs[14]);
    let stencil = StencilExtent::for_sp3(&sp3).unwrap();
    let cont_verdict =
        cont_report.verdict_for_window(EpochWindow::new(win_from, win_to).unwrap(), stencil);
    let mut merge_opts = MergeOptions::default();
    merge_opts.min_agree = 1;
    merge_opts.clock_min_common = 1;
    merge_opts.verify_continuity = Some(cont_opts);
    let combined = merge_sp3(&[sp3.clone()], &merge_opts).unwrap();
    let merge_cont = combined.1.continuity.as_ref().unwrap();

    // --- 10. PPP PppCorrectionsOptions.code_bias & PppCorrectionLookup.code_bias_enabled ---
    let code_bia_bytes = std::fs::read(fixtures.join("bias/CODE.BIA")).unwrap();
    let code_bia_2026 =
        BiasSet::parse_bias_sinex_with_policy(&code_bia_bytes, BiasReadPolicy::Strict)
            .unwrap()
            .value;
    let t_2026_06_30 = j2000_seconds(2026, 6, 30, 0, 0, 0.0);
    let single_ppp_epoch = FloatEpoch {
        epoch: PppCivilDateTime {
            year: 2026,
            month: 6,
            day: 30,
            hour: 0,
            minute: 0,
            second: 0.0,
        },
        jd_whole: 2_461_221.5,
        jd_fraction: 0.0,
        t_rx_j2000_s: t_2026_06_30,
        observations: vec![FloatObservation {
            sat: GnssSatelliteId::from_str("G01").unwrap(),
            satellite_id: "G01".to_string(),
            ambiguity_id: "G01-0".to_string(),
            code_m: 22_000_000.0,
            phase_m: 22_000_000.0,
            freq1_hz: 1_575.42e6,
            freq2_hz: 1_227.6e6,
            glonass_channel: None,
            signals: None,
        }],
    };
    let mut cb_2026_default_ref = CodeBiasOptions::new(code_bia_2026.clone());
    cb_2026_default_ref.used_observables_default.insert(
        sidereon_core::GnssSystem::Gps,
        ("C1C".to_string(), "C2W".to_string()),
    );
    let mut opts_2026 = PppCorrectionsOptions::new();
    opts_2026.code_bias = Some(cb_2026_default_ref);
    let lookup_2026 = build_ppp_lookup(
        &sp3,
        &[single_ppp_epoch.clone()],
        [3_512_900.0, 780_500.0, 5_248_700.0],
        &opts_2026,
    )
    .unwrap();
    assert!(lookup_2026.code_bias_enabled);
    let g01_2026_bias_m = lookup_2026
        .code_bias_m
        .get(&(GnssSatelliteId::from_str("G01").unwrap(), 0))
        .copied()
        .unwrap();
    assert!(g01_2026_bias_m != 0.0);
    let lookup_2026_val = build_ppp_lookup_with_validity(
        &sp3,
        &[single_ppp_epoch],
        [3_512_900.0, 780_500.0, 5_248_700.0],
        &opts_2026,
        ValidityMode::Permissive,
    )
    .unwrap();
    assert_eq!(lookup_2026_val.value, lookup_2026);

    // End-to-end PPP float solve on ppp_esbc.json with active code biases.
    let esbc_doc: Value =
        serde_json::from_str(&std::fs::read_to_string(fixtures.join("ppp_esbc.json")).unwrap())
            .unwrap();
    let esbc_sp3 = Sp3::parse(
        &std::fs::read(
            fixtures.join(format!("sp3/{}", esbc_doc["sp3_file"].as_str().unwrap())),
        )
        .unwrap(),
    )
    .unwrap();
    let esbc_epochs: Vec<FloatEpoch> = esbc_doc["epochs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|ep| {
            let civil = &ep["civil"];
            FloatEpoch {
                epoch: PppCivilDateTime {
                    year: civil["year"].as_i64().unwrap() as i32,
                    month: civil["month"].as_u64().unwrap() as u8,
                    day: civil["day"].as_u64().unwrap() as u8,
                    hour: civil["hour"].as_u64().unwrap() as u8,
                    minute: civil["minute"].as_u64().unwrap() as u8,
                    second: civil["second"].as_f64().unwrap(),
                },
                jd_whole: ep["jd_whole"].as_f64().unwrap(),
                jd_fraction: ep["jd_fraction"].as_f64().unwrap(),
                t_rx_j2000_s: ep["t_rx_j2000_s"].as_f64().unwrap(),
                observations: ep["observations"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|obs| {
                        let tok = obs["satellite_id"].as_str().unwrap();
                        FloatObservation {
                            sat: GnssSatelliteId::from_str(tok).unwrap(),
                            satellite_id: tok.to_string(),
                            ambiguity_id: obs["ambiguity_id"].as_str().unwrap().to_string(),
                            code_m: obs["code_m"].as_f64().unwrap(),
                            phase_m: obs["phase_m"].as_f64().unwrap(),
                            freq1_hz: 1_575.42e6,
                            freq2_hz: 1_227.6e6,
                            glonass_channel: None,
                            signals: None,
                        }
                    })
                    .collect(),
            }
        })
        .collect();
    let st_json = &esbc_doc["initial_state"];
    let pos_arr: Vec<f64> = st_json["position_m"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect();
    let esbc_rx = [pos_arr[0], pos_arr[1], pos_arr[2]];
    let esbc_init_state = FloatState {
        position_m: esbc_rx,
        clocks_m: st_json["clocks_m"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect(),
        ambiguities_m: match &st_json["ambiguities_m"] {
            Value::Object(m) => m
                .iter()
                .map(|(k, v)| (k.clone(), v.as_f64().unwrap()))
                .collect(),
            Value::Array(pairs) => pairs
                .iter()
                .map(|p| (p[0].as_str().unwrap().to_string(), p[1].as_f64().unwrap()))
                .collect(),
            other => panic!("unexpected ambiguities_m: {other}"),
        },
        ztd_m: st_json["ztd_m"].as_f64().unwrap(),
        tropo_gradient_north_m: 0.0,
        tropo_gradient_east_m: 0.0,
        residual_ionosphere_m: BTreeMap::new(),
    };
    let esbc_cfg = &esbc_doc["config"];
    let esbc_weights = MeasurementWeights {
        code: esbc_cfg["weights"]["code"].as_f64().unwrap(),
        phase: esbc_cfg["weights"]["phase"].as_f64().unwrap(),
        elevation_weighting: esbc_cfg["weights"]["elevation_weighting"].as_bool().unwrap(),
    };
    let esbc_tropo = {
        let t = &esbc_cfg["tropo"];
        let met = Met::new(
            t["pressure_hpa"].as_f64().unwrap(),
            t["temperature_k"].as_f64().unwrap(),
            t["relative_humidity"].as_f64().unwrap(),
        )
        .unwrap();
        let mut to = TroposphereOptions::new(met);
        to.enabled = t["enabled"].as_bool().unwrap();
        to.estimate_ztd = t["estimate_ztd"].as_bool().unwrap();
        to.mapping = TropoMapping::Niell;
        to
    };
    let esbc_solve_opts = {
        let o = &esbc_cfg["opts"];
        let mut so = FloatSolveOptions::default();
        so.max_iterations = o["max_iterations"].as_u64().unwrap() as usize;
        so.position_tolerance_m = o["position_tolerance_m"].as_f64().unwrap();
        so.clock_tolerance_m = o["clock_tolerance_m"].as_f64().unwrap();
        so.ambiguity_tolerance_m = o["ambiguity_tolerance_m"].as_f64().unwrap();
        so.ztd_tolerance_m = o["ztd_tolerance_m"].as_f64().unwrap();
        so
    };
    let esbc_screen = esbc_cfg["residual_screen"].as_bool().unwrap();

    let code_bia_2020_text = String::from_utf8_lossy(&code_bia_bytes).replace("2026:", "2020:");
    let code_bia_2020 = BiasSet::parse_bias_sinex_with_policy(
        code_bia_2020_text.as_bytes(),
        BiasReadPolicy::Strict,
    )
    .unwrap()
    .value;
    let mut cb_2020 = CodeBiasOptions::new(code_bia_2020);
    cb_2020.used_observables_default.insert(
        sidereon_core::GnssSystem::Gps,
        ("C1C".to_string(), "C2W".to_string()),
    );
    let mut cb_clock_ref = BTreeMap::new();
    cb_clock_ref.insert(
        sidereon_core::GnssSystem::Gps,
        ("C1W".to_string(), "C2W".to_string()),
    );
    cb_2020.clock_reference = Some(ClockReferenceObservables {
        per_system: cb_clock_ref,
    });
    let mut esbc_ppp_opts_with_cb = PppCorrectionsOptions::new();
    esbc_ppp_opts_with_cb.solid_earth_tide = true;
    esbc_ppp_opts_with_cb.code_bias = Some(cb_2020);
    let esbc_lookup_with_cb =
        build_ppp_lookup(&esbc_sp3, &esbc_epochs, esbc_rx, &esbc_ppp_opts_with_cb).unwrap();
    assert!(esbc_lookup_with_cb.code_bias_enabled);
    assert!(!esbc_lookup_with_cb.code_bias_m.is_empty());

    let mut esbc_ppp_opts_no_cb = PppCorrectionsOptions::new();
    esbc_ppp_opts_no_cb.solid_earth_tide = true;
    let esbc_lookup_no_cb =
        build_ppp_lookup(&esbc_sp3, &esbc_epochs, esbc_rx, &esbc_ppp_opts_no_cb).unwrap();
    assert!(!esbc_lookup_no_cb.code_bias_enabled);

    let esbc_rc_no_cb = RangeCorrections {
        receiver_antenna: None,
        sat_clock_relativity: true,
        satellite_clock: None,
        ppp: esbc_lookup_no_cb,
    };
    let esbc_rc_with_cb = RangeCorrections {
        receiver_antenna: None,
        sat_clock_relativity: true,
        satellite_clock: None,
        ppp: esbc_lookup_with_cb.clone(),
    };
    let esbc_sol_no_cb = sidereon::solve_ppp_float(
        &esbc_sp3,
        &esbc_epochs,
        esbc_init_state.clone(),
        FloatSolveConfig::new(
            esbc_weights.clone(),
            esbc_tropo.clone(),
            esbc_rc_no_cb,
            esbc_solve_opts.clone(),
            None,
            esbc_screen,
            false,
        ),
    )
    .unwrap();
    let esbc_sol_with_cb = sidereon::solve_ppp_float(
        &esbc_sp3,
        &esbc_epochs,
        esbc_init_state,
        FloatSolveConfig::new(
            esbc_weights,
            esbc_tropo,
            esbc_rc_with_cb,
            esbc_solve_opts,
            None,
            esbc_screen,
            false,
        ),
    )
    .unwrap();
    assert_ne!(
        esbc_sol_with_cb.position_m[0].to_bits(),
        esbc_sol_no_cb.position_m[0].to_bits(),
        "active PPP code bias must change float PPP position"
    );
    let ((first_cb_sat, first_cb_epoch), first_cb_val) =
        esbc_lookup_with_cb.code_bias_m.iter().next().unwrap();

    // --- 11. SpaceWeatherSource::TableWithPolicy on policy-sensitive monthly-predicted epoch ---
    let prm_epoch0 = j2000_seconds(2026, 9, 15, 12, 0, 0.0);
    let prm_epochs: Vec<f64> = (0..7).map(|i| prm_epoch0 + (i as f64) * 60.0).collect();
    let prm_eop_samples = [61296, 61297, 61298, 61299, 61300]
        .map(|mjd_utc| Iers2010EopSample {
            mjd_utc,
            xp_arcsec: 0.25,
            yp_arcsec: 0.35,
            ut1_minus_utc_s: -0.05,
            lod_s: 0.001,
            dx_arcsec: 0.0,
            dy_arcsec: 0.0,
            pole_rates_rad_s: None,
        })
        .to_vec();
    let prm_eop_provider =
        Arc::new(Iers2010EarthOrientationProvider::new(prm_eop_samples).unwrap());
    let prm_eop_dyn: Arc<dyn EarthOrientationProvider> = prm_eop_provider.clone();
    let prm_ctx = PropagationContext::new().with_body_fixed_frame_provider(prm_eop_dyn);

    let prm_drag = DragParameters::from_bc_factor_m2_kg(0.02, decay_sw, 100.0).unwrap();
    let prm_init_pos = [6678.0, 0.0, 0.0];
    let prm_init_vel = [0.0, 7.725, 0.15];
    let mut prm_rk4_opts = IntegratorOptions::default();
    prm_rk4_opts.initial_step = 10.0;

    let prm_prop_default = StatePropagator::new(
        prm_epoch0,
        prm_init_pos,
        prm_init_vel,
        ForceModelKind::two_body(),
        IntegratorKind::Rk4,
    )
    .with_options(prm_rk4_opts)
    .with_drag(prm_drag)
    .with_space_weather(SpaceWeatherSource::Table(Arc::clone(&sw_table)));
    assert!(
        prm_prop_default
            .ephemeris_with_context(&prm_epochs, &prm_ctx)
            .is_err(),
        "default policy must reject monthly-predicted blank Ap row"
    );

    let prm_prop_lenient = StatePropagator::new(
        prm_epoch0,
        prm_init_pos,
        prm_init_vel,
        ForceModelKind::two_body(),
        IntegratorKind::Rk4,
    )
    .with_options(prm_rk4_opts)
    .with_drag(prm_drag)
    .with_space_weather(SpaceWeatherSource::TableWithPolicy(
        Arc::clone(&sw_table),
        SpaceWeatherPolicy::lenient(),
    ));
    let prm_lenient_states = prm_prop_lenient
        .ephemeris_with_context(&prm_epochs, &prm_ctx)
        .unwrap();

    let prm_fixed_sw = SpaceWeather {
        f107: 220.0,
        f107a: 200.0,
        ap: 80.0,
    };
    let prm_prop_fixed = StatePropagator::new(
        prm_epoch0,
        prm_init_pos,
        prm_init_vel,
        ForceModelKind::two_body(),
        IntegratorKind::Rk4,
    )
    .with_options(prm_rk4_opts)
    .with_drag(prm_drag)
    .with_space_weather(SpaceWeatherSource::Fixed(prm_fixed_sw));
    let prm_fixed_states = prm_prop_fixed
        .ephemeris_with_context(&prm_epochs, &prm_ctx)
        .unwrap();
    assert_ne!(
        prm_lenient_states.last().unwrap().position_array()[0].to_bits(),
        prm_fixed_states.last().unwrap().position_array()[0].to_bits()
    );

    let mut prm_fit_samples = Vec::new();
    let mut prm_fit_samples_json = Vec::new();
    let mut prm_inertial_samples = Vec::new();
    let mut prm_inertial_samples_json = Vec::new();
    for state in &prm_lenient_states {
        let orient = prm_eop_provider
            .orientation_at_tdb_seconds(state.epoch_tdb_seconds)
            .unwrap();
        let r = orient.gcrf_to_itrf_matrix();
        let p = state.position_array();
        let ecef_m = [
            (r[0][0] * p[0] + r[0][1] * p[1] + r[0][2] * p[2]) * 1000.0,
            (r[1][0] * p[0] + r[1][1] * p[1] + r[1][2] * p[2]) * 1000.0,
            (r[2][0] * p[0] + r[2][1] * p[1] + r[2][2] * p[2]) * 1000.0,
        ];
        let inst = Instant::from_julian_date(
            TimeScale::Gpst,
            carry_jd_split(2_451_545.0, state.epoch_tdb_seconds / 86_400.0),
        );
        prm_fit_samples.push(PreciseEphemerisSample::new(fit_sat, inst, ecef_m, None));
        prm_fit_samples_json.push(json!({
            "sat": "G01",
            "epochHex": f64_hex(state.epoch_tdb_seconds),
            "positionEcefMHex": hex_slice(&ecef_m),
        }));
        let tdb_nanos = (state.epoch_tdb_seconds.round() as i128) * 1_000_000_000_i128;
        let gcrf_m = [p[0] * 1000.0, p[1] * 1000.0, p[2] * 1000.0];
        prm_inertial_samples.push(InertialPositionSample {
            epoch: Instant::from_nanos(TimeScale::Tdb, tdb_nanos),
            position_gcrf_m: gcrf_m,
        });
        prm_inertial_samples_json.push(json!({
            "tdbNanosStr": tdb_nanos.to_string(),
            "positionGcrfMHex": hex_slice(&gcrf_m),
        }));
    }

    // OrbitFitOptions on policy-sensitive epoch: default Table fails, lenient succeeds, Fixed differs.
    let mut prm_of_opts_default = OrbitFitOptions::default();
    prm_of_opts_default.force_model = ForceModelKind::two_body();
    prm_of_opts_default.integrator = IntegratorKind::Rk4;
    prm_of_opts_default.integrator_options = prm_rk4_opts;
    prm_of_opts_default.drag = Some(prm_drag);
    prm_of_opts_default.propagation_context = prm_ctx.clone();
    prm_of_opts_default.space_weather = Some(SpaceWeatherSource::Table(Arc::clone(&sw_table)));
    assert!(
        fit_precise_ephemeris_sample_orbit(&prm_fit_samples, fit_sat, &prm_of_opts_default)
            .is_err()
    );

    let mut prm_of_opts_lenient = prm_of_opts_default.clone();
    prm_of_opts_lenient.space_weather = Some(SpaceWeatherSource::TableWithPolicy(
        Arc::clone(&sw_table),
        SpaceWeatherPolicy::lenient(),
    ));
    let prm_of_lenient =
        fit_precise_ephemeris_sample_orbit(&prm_fit_samples, fit_sat, &prm_of_opts_lenient)
            .unwrap();

    let mut prm_of_opts_fixed = prm_of_opts_default.clone();
    prm_of_opts_fixed.space_weather = Some(SpaceWeatherSource::Fixed(prm_fixed_sw));
    let prm_of_fixed =
        fit_precise_ephemeris_sample_orbit(&prm_fit_samples, fit_sat, &prm_of_opts_fixed).unwrap();
    assert_ne!(
        prm_of_lenient.fits[&fit_sat].initial_state.position_array()[0].to_bits(),
        prm_of_fixed.fits[&fit_sat].initial_state.position_array()[0].to_bits()
    );

    // OrbitParameterFitOptions on policy-sensitive epoch: default Table fails, lenient succeeds, Fixed differs.
    let mut prm_pf_opts_default = OrbitParameterFitOptions::default();
    prm_pf_opts_default.force_model = ForceModelKind::two_body();
    prm_pf_opts_default.integrator = IntegratorKind::Rk4;
    prm_pf_opts_default.integrator_options = prm_rk4_opts;
    prm_pf_opts_default.drag = Some(prm_drag);
    prm_pf_opts_default.propagation_context = prm_ctx.clone();
    prm_pf_opts_default.space_weather = Some(SpaceWeatherSource::Table(Arc::clone(&sw_table)));
    let prm_seed = CartesianState::new(prm_epoch0, prm_init_pos, prm_init_vel);
    assert!(
        fit_inertial_orbit_parameters(
            &prm_inertial_samples,
            fit_sat,
            Some(prm_seed),
            &prm_pf_opts_default,
        )
        .is_err()
    );

    let mut prm_pf_opts_lenient = prm_pf_opts_default.clone();
    prm_pf_opts_lenient.space_weather = Some(SpaceWeatherSource::TableWithPolicy(
        Arc::clone(&sw_table),
        SpaceWeatherPolicy::lenient(),
    ));
    let prm_pf_lenient = fit_inertial_orbit_parameters(
        &prm_inertial_samples,
        fit_sat,
        Some(prm_seed),
        &prm_pf_opts_lenient,
    )
    .unwrap();

    let mut prm_pf_opts_fixed = prm_pf_opts_default.clone();
    prm_pf_opts_fixed.space_weather = Some(SpaceWeatherSource::Fixed(prm_fixed_sw));
    let prm_pf_fixed = fit_inertial_orbit_parameters(
        &prm_inertial_samples,
        fit_sat,
        Some(prm_seed),
        &prm_pf_opts_fixed,
    )
    .unwrap();
    assert_ne!(
        prm_pf_lenient.initial_state.position_array()[0].to_bits(),
        prm_pf_fixed.initial_state.position_array()[0].to_bits()
    );

    json!({
        "ionexSingleHeight": {
            "epochJ2000Hex": f64_hex(map0_j2000),
            "afterEpochJ2000Hex": f64_hex(after_epoch_j2000),
            "h0Hex": f64_hex(ionex_h0),
            "h3000Hex": f64_hex(ionex_h3000),
            "h10000Hex": f64_hex(ionex_h10000),
            "holdH3000Hex": f64_hex(ionex_hold_h3000.delay_m),
        },
        "emissionMedia": {
            "epochJ2000Hex": f64_hex(em_epoch_j2000),
            "rx2kEcefHex": hex_slice(&rx2k_ecef),
            "stdTropoHex": em_std_tropo.troposphere_delays_m.iter().map(|v| f64_hex(v.unwrap())).collect::<Vec<_>>(),
            "localMetTropoHex": em_local_met.troposphere_delays_m.iter().map(|v| f64_hex(v.unwrap())).collect::<Vec<_>>(),
            "vmf1TropoHex": em_vmf1.troposphere_delays_m.iter().map(|v| f64_hex(v.unwrap())).collect::<Vec<_>>(),
            "klobIonoHex": em_klob.ionosphere_slant_delays_m.iter().map(|v| f64_hex(v.unwrap())).collect::<Vec<_>>(),
            "nequickIonoHex": em_neq.ionosphere_slant_delays_m.iter().map(|v| f64_hex(v.unwrap())).collect::<Vec<_>>(),
            "ionexHoldIonoHex": em_ionex_hold.ionosphere_slant_delays_m.iter().map(|v| f64_hex(v.unwrap())).collect::<Vec<_>>(),
        },
        "dgnss": {
            "tRxHex": f64_hex(dgnss_t_rx),
            "baseEcefHex": hex_slice(&dgnss_base),
            "roverEcefHex": hex_slice(&dgnss_rover),
            "baseObs": base_obs.iter().map(|o| json!({ "satelliteId": o.satellite_id, "pseudorangeMHex": f64_hex(o.pseudorange_m) })).collect::<Vec<_>>(),
            "roverFaultObs": rover_obs_fault.iter().map(|o| json!({ "satelliteId": o.satellite_id, "pseudorangeMHex": f64_hex(o.pseudorange_m) })).collect::<Vec<_>>(),
            "roverQzssBiasObs": rover_obs_qzss_bias.iter().map(|o| json!({ "satelliteId": o.satellite_id, "pseudorangeMHex": f64_hex(o.pseudorange_m) })).collect::<Vec<_>>(),
            "robustPosHex": hex_slice(&dgnss_robust_sol.solution.position.as_array()),
            "robustClockHex": f64_hex(dgnss_robust_sol.solution.rx_clock_s),
            "qzssGpsPosHex": hex_slice(&dgnss_qzss_gps_sol.solution.position.as_array()),
            "qzssSeparatePosHex": hex_slice(&dgnss_qzss_sep_sol.solution.position.as_array()),
            "qzssSeparateClockHex": f64_hex(dgnss_qzss_sep_sol.solution.rx_clock_s),
        },
        "sppValidation": {
            "tRxHex": f64_hex(space_t_rx),
            "rxHex": hex_slice(&space_rx),
            "obs": space_obs.iter().map(|o| json!({ "satelliteId": o.satellite_id.to_string(), "pseudorangeMHex": f64_hex(o.pseudorange_m) })).collect::<Vec<_>>(),
            "posHex": hex_slice(&space_sol.position.as_array()),
            "clockHex": f64_hex(space_sol.rx_clock_s),
        },
        "troposphere": {
            "zwdZenithDryHex": f64_hex(tropo_zenith_zwd.dry_m),
            "zwdZenithWetHex": f64_hex(tropo_zenith_zwd.wet_m),
            "vmf1DryHex": f64_hex(tropo_map_vmf1.dry),
            "vmf1WetHex": f64_hex(tropo_map_vmf1.wet),
            "niellDryHex": f64_hex(tropo_map_niell.dry),
            "niellWetHex": f64_hex(tropo_map_niell.wet),
            "zwdWet1500Hex": f64_hex(zwd_wet_1500),
            "zwdRxXyzHex": hex_slice(&zwd_rx_xyz),
            "zwdSatXyzHex": hex_slice(&zwd_sat_xyz),
            "zwdXyzDelayHex": f64_hex(zwd_xyz_delay),
            "slantSubHorizonHex": f64_hex(tropo_slant_sub),
        },
        "covarianceMethod": {
            "dp54CoarsePosHex": hex_slice(&cov_dp54_coarse.nodes()[2].state.position_array()),
            "dp54CoarseCov00Hex": f64_hex(cov_dp54_coarse.nodes()[2].covariance.as_matrix()[0][0]),
            "dp54FinePosHex": hex_slice(&cov_dp54_fine.nodes()[2].state.position_array()),
            "dp54FineCov00Hex": f64_hex(cov_dp54_fine.nodes()[2].covariance.as_matrix()[0][0]),
            "dp853PosHex": hex_slice(&cov_dp853.nodes()[2].state.position_array()),
            "dp853Cov00Hex": f64_hex(cov_dp853.nodes()[2].covariance.as_matrix()[0][0]),
        },
        "decayConfig": {
            "epochHex": f64_hex(decay_init.epoch_tdb_seconds),
            "muTimeHex": f64_hex(decay_mu_est.time_to_decay_s),
            "muPosHex": hex_slice(&decay_mu_est.reentry_state.position_array()),
            "dp54ATimeHex": f64_hex(decay_dp54_a_est.time_to_decay_s),
            "dp54APosHex": hex_slice(&decay_dp54_a_est.reentry_state.position_array()),
            "dp54BTimeHex": f64_hex(decay_dp54_b_est.time_to_decay_s),
            "dp54BPosHex": hex_slice(&decay_dp54_b_est.reentry_state.position_array()),
            "dp853TimeHex": f64_hex(decay_dp853_est.time_to_decay_s),
            "dp853PosHex": hex_slice(&decay_dp853_est.reentry_state.position_array()),
            "ctxMuTimeHex": f64_hex(decay_ctx_mu.time_to_decay_s),
            "swMuTimeHex": f64_hex(decay_sw_mu.time_to_decay_s),
            "swCtxMuTimeHex": f64_hex(decay_sw_ctx_mu.time_to_decay_s),
        },
        "orbitFitOptions": {
            "samples": fit_samples_json,
            "swNonePosHex": hex_slice(&fit_sw_none.fits[&fit_sat].initial_state.position_array()),
            "swTablePosHex": hex_slice(&fit_sw_table.fits[&fit_sat].initial_state.position_array()),
            "swPolicyPosHex": hex_slice(&fit_sw_policy.fits[&fit_sat].initial_state.position_array()),
            "swFixedPosHex": hex_slice(&fit_sw_fixed.fits[&fit_sat].initial_state.position_array()),
            "ctxCustomPosHex": hex_slice(&fit_ctx_custom.fits[&fit_sat].initial_state.position_array()),
            "dragCtxCustomPosHex": hex_slice(&fit_drag_ctx_custom.fits[&fit_sat].initial_state.position_array()),
        },
        "sp3Continuity": {
            "defectCount": cont_report.defects.len(),
            "firstImpliedSpeedHex": f64_hex(first_speed_defect.0),
            "firstBoundHex": f64_hex(first_speed_defect.1),
            "winFromHex": f64_hex(win_from),
            "winToHex": f64_hex(win_to),
            "verdictInfluencingCount": cont_verdict.influencing_defects.len(),
            "mergeContinuityDefectCount": merge_cont.report.defects.len(),
        },
        "pppCodeBias": {
            "t2026Hex": f64_hex(t_2026_06_30),
            "g01Bias2026MHex": f64_hex(g01_2026_bias_m),
            "esbcCodeBiasCount": esbc_lookup_with_cb.code_bias_m.len(),
            "firstSat": first_cb_sat.to_string(),
            "firstEpochIndex": first_cb_epoch,
            "firstValueMHex": f64_hex(*first_cb_val),
            "esbcSolNoCbPosHex": hex_slice(&esbc_sol_no_cb.position_m),
            "esbcSolWithCbPosHex": hex_slice(&esbc_sol_with_cb.position_m),
            "esbcSolWithCbClock0Hex": f64_hex(esbc_sol_with_cb.epoch_clocks_m[0]),
        },
        "spaceWeatherPolicy": {
            "prmEpoch0Hex": f64_hex(prm_epoch0),
            "prmEpochsHex": hex_slice(&prm_epochs),
            "propLenientFinalPosHex": hex_slice(&prm_lenient_states.last().unwrap().position_array()),
            "propLenientFinalVelHex": hex_slice(&prm_lenient_states.last().unwrap().velocity_array()),
            "propFixedFinalPosHex": hex_slice(&prm_fixed_states.last().unwrap().position_array()),
            "fitSamples": prm_fit_samples_json,
            "inertialSamples": prm_inertial_samples_json,
            "orbitFitLenientPosHex": hex_slice(&prm_of_lenient.fits[&fit_sat].initial_state.position_array()),
            "orbitFitFixedPosHex": hex_slice(&prm_of_fixed.fits[&fit_sat].initial_state.position_array()),
            "paramFitLenientPosHex": hex_slice(&prm_pf_lenient.initial_state.position_array()),
            "paramFitFixedPosHex": hex_slice(&prm_pf_fixed.initial_state.position_array()),
        },
    })
}

fn passes_exact_section(fixtures: &Path) -> Value {
    use sidereon_core::astro::omm::Omm;
    use sidereon_core::astro::passes::{
        find_exact_passes_batch_serial, find_exact_passes_for_satellite,
        find_exact_passes_for_satellite_with_validity, find_passes_for_satellite,
        find_passes_for_satellite_with_validity, look_angle_arc_at_instants,
        look_angle_at_instant, look_angle_at_instant_with_validity,
        look_angle_batch_at_instants_serial, pass_instant_to_utc_epoch, GroundStation, PassError,
        PassFinderOptions, UtcInstant,
    };
    use sidereon_core::astro::tle::{parse_with_policy as parse_tle_with_policy, TlePolicy};
    use sidereon_core::astro::time::DegradeReason;
    use sidereon_core::atmosphere::ionosphere::{
        ionex_slant_delay_at_rtklib_epoch, ionex_slant_delay_with_policy_at_rtklib_epoch,
    };
    use sidereon_core::atmosphere::troposphere::{
        tropo_mapping_at_rtklib_epoch, tropo_slant_at_rtklib_epoch,
    };
    use sidereon_core::Wgs84Geodetic;

    let stations_text = std::fs::read_to_string(fixtures.join("tca/stations.tle")).unwrap();
    let parsed_file = parse_tle_file(&stations_text);
    let iss = &parsed_file.satellites[0].satellite;
    let css = &parsed_file.satellites[2].satellite;
    let station = GroundStation {
        latitude_deg: 37.7749,
        longitude_deg: -122.4194,
        altitude_m: 50.0,
    };
    // 2026-04-05T13:00:00Z to 2026-04-06T13:00:00Z (around TLE epoch 26095.55)
    let start_us: i64 = 1_775_394_000_000_000;
    let end_us: i64 = start_us + 86_400_000_000;
    let start = UtcInstant::from_unix_microseconds(start_us);
    let end = UtcInstant::from_unix_microseconds(end_us);
    let mut opts = PassFinderOptions::default();
    opts.elevation_mask_deg = 10.0;
    opts.coarse_step_seconds = 60.0;
    opts.time_tolerance_seconds = 0.0;

    let exact_passes = find_exact_passes_for_satellite(iss, station, start, end, opts).unwrap();
    assert!(!exact_passes.is_empty(), "expected at least one ISS pass");
    let first = &exact_passes[0];
    let exact_val = find_exact_passes_for_satellite_with_validity(
        iss,
        station,
        start,
        end,
        opts,
        ValidityMode::Permissive,
    )
    .unwrap();
    let utc_pass = first.to_utc_pass().unwrap();

    // OMM-initialized Sgp4Satellite passes (both event-finder and bisection modes,
    // plus empty/inverted and out-of-coverage UT1 checks).
    let iss_tle = parse_tle_with_policy(iss.line1(), iss.line2(), TlePolicy::Strict).unwrap();
    let iss_omm = Omm::from_tle(&iss_tle.elements, Some("ISS".to_owned())).unwrap();
    let omm_sat = Satellite::from_omm(&iss_omm).unwrap();
    let sat_passes = find_passes_for_satellite(&omm_sat, station, start, end, opts).unwrap();
    assert!(!sat_passes.is_empty(), "expected at least one OMM-backed ISS pass");
    let sat_passes_val = find_passes_for_satellite_with_validity(
        &omm_sat,
        station,
        start,
        end,
        opts,
        ValidityMode::Permissive,
    )
    .unwrap();
    assert_eq!(sat_passes_val.value.len(), sat_passes.len());
    assert!(sat_passes_val.degraded.is_none());
    let mut bisect_opts = opts;
    bisect_opts.time_tolerance_seconds = 0.5;
    let sat_passes_bisect =
        find_passes_for_satellite(&omm_sat, station, start, end, bisect_opts).unwrap();
    assert!(!sat_passes_bisect.is_empty());
    assert!(find_passes_for_satellite(&omm_sat, station, end, start, opts)
        .unwrap()
        .is_empty());
    assert!(find_passes_for_satellite(&omm_sat, station, start, start, opts)
        .unwrap()
        .is_empty());
    let sat_inverted_val = find_passes_for_satellite_with_validity(
        &omm_sat,
        station,
        end,
        start,
        opts,
        ValidityMode::Permissive,
    )
    .unwrap();
    assert!(sat_inverted_val.value.is_empty());
    assert!(sat_inverted_val.degraded.is_none());
    // Out-of-coverage inverted window (2100-01-01T01:00:00Z .. 2100-01-01T00:00:00Z).
    let after_start_us: i64 = 4_102_444_800_000_000;
    let after_end_us: i64 = after_start_us + 3_600_000_000;
    let after_start = UtcInstant::from_unix_microseconds(after_start_us);
    let after_end = UtcInstant::from_unix_microseconds(after_end_us);
    assert!(matches!(
        find_passes_for_satellite(&omm_sat, station, after_end, after_start, opts),
        Err(PassError::Ut1OutsideCoverage(DegradeReason::AfterCoverage))
    ));
    assert!(matches!(
        find_passes_for_satellite_with_validity(
            &omm_sat,
            station,
            after_end,
            after_start,
            opts,
            ValidityMode::Strict
        ),
        Err(PassError::Ut1OutsideCoverage(DegradeReason::AfterCoverage))
    ));
    let after_inv_perm = find_passes_for_satellite_with_validity(
        &omm_sat,
        station,
        after_end,
        after_start,
        opts,
        ValidityMode::Permissive,
    )
    .unwrap();
    assert!(after_inv_perm.value.is_empty());
    assert_eq!(after_inv_perm.degraded, Some(DegradeReason::AfterCoverage));

    let serialize_utc_pass = |p: &sidereon_core::astro::passes::SatellitePass| {
        json!({
            "aosUnixUs": p.aos.unix_microseconds(),
            "culminationUnixUs": p.culmination.unix_microseconds(),
            "losUnixUs": p.los.unix_microseconds(),
            "maxElevationDegHex": f64_hex(p.max_elevation_deg),
        })
    };
    let sat_passes_json: Vec<Value> = sat_passes.iter().map(serialize_utc_pass).collect();
    let sat_passes_val_json: Vec<Value> =
        sat_passes_val.value.iter().map(serialize_utc_pass).collect();
    let sat_passes_bisect_json: Vec<Value> =
        sat_passes_bisect.iter().map(serialize_utc_pass).collect();

    let batch_elements = vec![iss.elements().clone(), css.elements().clone()];
    let batch_exact = find_exact_passes_batch_serial(&batch_elements, station, start, end, opts);
    let batch_counts: Vec<usize> = batch_exact
        .iter()
        .map(|r| r.as_ref().unwrap().len())
        .collect();

    let look_culm = look_angle_at_instant(iss.elements(), station, first.culmination).unwrap();
    let look_culm_val = look_angle_at_instant_with_validity(
        iss.elements(),
        station,
        first.culmination,
        ValidityMode::Permissive,
    )
    .unwrap();
    let instants = [first.aos, first.culmination, first.los];
    let arc = look_angle_arc_at_instants(iss, station, &instants).unwrap();
    let batch_looks =
        look_angle_batch_at_instants_serial(&[iss.clone(), css.clone()], station, &instants);
    let css_culm_el = batch_looks[1].as_ref().unwrap()[1].elevation_deg;

    let rtk_epoch = pass_instant_to_utc_epoch(first.culmination).unwrap();
    let (rtk_whole_s, rtk_frac_s) = rtk_epoch.parts();
    let rx = Wgs84Geodetic::new(37.7749_f64.to_radians(), (-122.4194_f64).to_radians(), 3000.0)
        .unwrap();
    let met = Met::new(1005.0, 290.15, 0.55).unwrap();
    let el_rad = 25.0_f64.to_radians();
    let az_rad = 135.0_f64.to_radians();
    let t_map_niell =
        tropo_mapping_at_rtklib_epoch(MappingModel::Niell, el_rad, rx, rtk_epoch).unwrap();
    let t_map_vmf1 = tropo_mapping_at_rtklib_epoch(
        MappingModel::Vmf1 {
            ah: 0.00123,
            aw: 0.00058,
        },
        el_rad,
        rx,
        rtk_epoch,
    )
    .unwrap();
    let t_slant = tropo_slant_at_rtklib_epoch(el_rad, rx, met, rtk_epoch).unwrap();

    // IONEX at RtklibEpoch (synthetic_2map_7x7.20i)
    let ionex_bytes = std::fs::read(fixtures.join("synthetic_2map_7x7.20i")).unwrap();
    let ionex = Ionex::parse(&ionex_bytes).unwrap();
    let ionex_map0_s = ionex.map_epochs_s()[0];
    let ionex_whole = ionex_map0_s + 1800;
    let ionex_rtk_epoch = RtklibEpoch::new(ionex_whole, 0.25).unwrap();
    let ionex_rx =
        Wgs84Geodetic::new(40.0_f64.to_radians(), 10.0_f64.to_radians(), 3000.0).unwrap();
    let ionex_delay = ionex_slant_delay_at_rtklib_epoch(
        &ionex,
        ionex_rx,
        el_rad,
        az_rad,
        ionex_rtk_epoch,
        1575.42e6,
    )
    .unwrap();
    let hold_epoch = RtklibEpoch::new(ionex_map0_s - 3600, 0.0).unwrap();
    let ionex_eval_hold = ionex_slant_delay_with_policy_at_rtklib_epoch(
        &ionex,
        ionex_rx,
        el_rad,
        az_rad,
        hold_epoch,
        1575.42e6,
        IonexSlantPolicy::default().with_coverage(IonexCoveragePolicy::Hold),
    )
    .unwrap();
    let ionex_sel_whole = ionex_whole + 86_400;
    let ionex_sel = sidereon_core::staleness::select_ionex(
        std::slice::from_ref(&ionex),
        Instant::from_nanos(TimeScale::Utc, i128::from(ionex_sel_whole) * 1_000_000_000),
        sidereon_core::staleness::StalenessPolicy::default(),
    )
    .unwrap();
    let ionex_sel_rtk_epoch = RtklibEpoch::new(ionex_sel_whole, 0.25).unwrap();
    let ionex_sel_shifted_delay = ionex_slant_delay_at_rtklib_epoch(
        ionex_sel.ionex(),
        ionex_rx,
        el_rad,
        az_rad,
        ionex_sel_rtk_epoch,
        1575.42e6,
    )
    .unwrap();

    let aos_jd = first.aos.julian_date().unwrap();
    let culm_jd = first.culmination.julian_date().unwrap();
    let los_jd = first.los.julian_date().unwrap();
    let (ionex_ep_whole, ionex_ep_frac) = ionex_rtk_epoch.parts();
    let (hold_ep_whole, hold_ep_frac) = hold_epoch.parts();
    let (ionex_sel_ep_whole, ionex_sel_ep_frac) = ionex_sel_rtk_epoch.parts();

    json!({
        "startUnixUs": start_us,
        "endUnixUs": end_us,
        "passCount": exact_passes.len(),
        "validatedPassCount": exact_val.value.len(),
        "firstAos": {
            "jdWholeHex": f64_hex(aos_jd.jd_whole),
            "jdFracHex": f64_hex(aos_jd.fraction),
            "scale": first.aos.scale.abbrev(),
        },
        "firstCulmination": {
            "jdWholeHex": f64_hex(culm_jd.jd_whole),
            "jdFracHex": f64_hex(culm_jd.fraction),
            "scale": first.culmination.scale.abbrev(),
        },
        "firstLos": {
            "jdWholeHex": f64_hex(los_jd.jd_whole),
            "jdFracHex": f64_hex(los_jd.fraction),
            "scale": first.los.scale.abbrev(),
        },
        "firstMaxElHex": f64_hex(first.max_elevation_deg),
        "utcPassAosUs": utc_pass.aos.unix_microseconds(),
        "utcPassCulmUs": utc_pass.culmination.unix_microseconds(),
        "utcPassLosUs": utc_pass.los.unix_microseconds(),
        "batchCounts": batch_counts,
        "lookCulm": {
            "azHex": f64_hex(look_culm.azimuth_deg),
            "elHex": f64_hex(look_culm.elevation_deg),
            "rangeHex": f64_hex(look_culm.range_km),
        },
        "lookCulmValAzHex": f64_hex(look_culm_val.value.azimuth_deg),
        "arcAzHex": hex_slice(&arc.iter().map(|l| l.azimuth_deg).collect::<Vec<_>>()),
        "arcElHex": hex_slice(&arc.iter().map(|l| l.elevation_deg).collect::<Vec<_>>()),
        "arcRangeHex": hex_slice(&arc.iter().map(|l| l.range_km).collect::<Vec<_>>()),
        "batchCssCulmElHex": f64_hex(css_culm_el),
        "rtkEpoch": {
            "wholeSeconds": rtk_whole_s,
            "secondFractionHex": f64_hex(rtk_frac_s),
        },
        "tropoNiellDryHex": f64_hex(t_map_niell.dry),
        "tropoNiellWetHex": f64_hex(t_map_niell.wet),
        "tropoVmf1DryHex": f64_hex(t_map_vmf1.dry),
        "tropoVmf1WetHex": f64_hex(t_map_vmf1.wet),
        "tropoSlantHex": f64_hex(t_slant),
        "ionexEpochWholeS": ionex_ep_whole,
        "ionexEpochFracHex": f64_hex(ionex_ep_frac),
        "ionexDelayHex": f64_hex(ionex_delay),
        "ionexHoldEpochWholeS": hold_ep_whole,
        "ionexHoldEpochFracHex": f64_hex(hold_ep_frac),
        "ionexHoldDelayHex": f64_hex(ionex_eval_hold.delay_m),
        "ionexSelShiftedEpochWholeS": ionex_sel_ep_whole,
        "ionexSelShiftedEpochFracHex": f64_hex(ionex_sel_ep_frac),
        "ionexSelShiftedDelayHex": f64_hex(ionex_sel_shifted_delay),
        "satPasses": sat_passes_json,
        "satPassesVal": sat_passes_val_json,
        "satPassesBisect": sat_passes_bisect_json,
        "afterCoverageStartUnixUs": after_start_us,
        "afterCoverageEndUnixUs": after_end_us,
    })
}

fn covariance_frame_section(fixtures: &Path) -> Value {
    use sidereon_core::astro::conjunction::PcMethod;
    use sidereon_core::astro::frames::transforms::teme_to_gcrs_matrix;
    use sidereon_core::astro::tca::{
        find_tca_candidates, tca_collision_probability, teme_to_gcrs_position_covariance,
        TcaFinderOptions, TcaPcOptions,
    };

    let tt_whole = 2461135.5_f64;
    let tt_frac = 0.25_f64;
    let scales = TimeScales::from_tt_split(tt_whole, tt_frac).unwrap();
    let scales_val =
        TimeScales::from_tt_split_validated(tt_whole, tt_frac, ValidityMode::Permissive).unwrap();
    let rot = teme_to_gcrs_matrix(&scales).unwrap();
    let rot_flat: Vec<f64> = rot.iter().flatten().copied().collect();

    let cov_teme = [
        [0.04, 0.005, -0.002],
        [0.005, 0.09, 0.003],
        [-0.002, 0.003, 0.016],
    ];
    let jd = Sgp4JulianDate(tt_whole, tt_frac);
    let cov_gcrs = teme_to_gcrs_position_covariance(cov_teme, jd).unwrap();
    let cov_gcrs_flat: Vec<f64> = cov_gcrs.iter().flatten().copied().collect();

    // Real conjunction between ISS and a chaser TLE
    let iss_l1 = "1 25544U 98067A   18184.80969102  .00001614  00000-0  31745-4 0  9993";
    let iss_l2 = "2 25544  51.6414 295.8524 0003435 262.6267 204.2868 15.54005638121106";
    let chaser_l2 = "2 25544  51.6414 295.8524 0003435 262.6267 202.7868 15.64005638121100";
    let sat_a = Satellite::from_tle_with_opsmode(iss_l1, iss_l2, OpsMode::Improved).unwrap();
    let sat_b = Satellite::from_tle_with_opsmode(iss_l1, chaser_l2, OpsMode::Improved).unwrap();
    let t0_jd = Sgp4JulianDate(2458302.5, 0.75); // 2018-07-03T18:00:00Z (1530640800_000_000 us)
    let t1_jd = Sgp4JulianDate(2458303.5, 0.0); // 2018-07-04T00:00:00Z (1530662400_000_000 us)
    let cands =
        find_tca_candidates(&sat_a, &sat_b, t0_jd, t1_jd, TcaFinderOptions::default()).unwrap();
    assert!(!cands.is_empty(), "expected ISS/chaser conjunction");
    let cand = cands[0];
    let secondary_cov = [[0.03, 0.0, 0.0], [0.0, 0.05, 0.0], [0.0, 0.0, 0.02]];
    let pc_foster = tca_collision_probability(
        cand,
        TcaPcOptions::with_covariances(0.025, PcMethod::FosterEqualArea, cov_gcrs, secondary_cov),
    )
    .unwrap();
    let pc_alfano = tca_collision_probability(
        cand,
        TcaPcOptions::with_covariances(0.025, PcMethod::Alfano2005, cov_gcrs, secondary_cov),
    )
    .unwrap();
    let _ = fixtures;

    json!({
        "ttWholeHex": f64_hex(tt_whole),
        "ttFracHex": f64_hex(tt_frac),
        "scalesJdWholeHex": f64_hex(scales.jd_whole),
        "scalesUt1FracHex": f64_hex(scales.ut1_fraction),
        "scalesTdbFracHex": f64_hex(scales.tdb_fraction),
        "scalesValUt1FracHex": f64_hex(scales_val.value.ut1_fraction),
        "rotFlatHex": hex_slice(&rot_flat),
        "covGcrsFlatHex": hex_slice(&cov_gcrs_flat),
        "conjEpochJd1Hex": f64_hex(cand.tca_time.0),
        "conjEpochJd2Hex": f64_hex(cand.tca_time.1),
        "pcFosterHex": f64_hex(pc_foster.collision_probability.pc),
        "pcFosterMissHex": f64_hex(pc_foster.collision_probability.miss_km),
        "pcAlfanoHex": f64_hex(pc_alfano.collision_probability.pc),
    })
}

fn time_formats_section() -> Value {
    use sidereon_core::astro::time::ccsds::{
        decode_ccsds_cds, decode_ccsds_cuc, encode_ccsds_cds, encode_ccsds_cuc, CcsdsCdsPField,
        CcsdsCdsTime, CcsdsCucPField, CcsdsCucTime, CdsDayWidth, CdsEpoch, CdsSubmillis,
        CdsSubmillisResolution, CucEpoch,
    };
    use sidereon_core::astro::time::gps_coord::{
        GpsCoordDays, GpsCoordSeconds, ModifiedJulianDateSplit,
    };
    use sidereon_core::astro::time::iso8601::{
        Iso8601DateFormat, Iso8601DateTime, Iso8601FormatOptions, Iso8601Options,
        Iso8601Precision, Iso8601Separator, Iso8601UtcSuffix,
    };

    // ISO 8601 / RFC 3339
    let utc_offset_dt = Iso8601DateTime::parse(
        "2026-07-04T15:30:45.125+08:30",
        TimeScale::Utc,
        Iso8601Options::default(),
    )
    .unwrap();
    let utc_offset_scales = utc_offset_dt.to_time_scales().unwrap();
    let utc_offset_inst = Instant::parse_iso8601(
        "2026-07-04T15:30:45.125+08:30",
        TimeScale::Utc,
        Iso8601Options::default(),
    )
    .unwrap();
    let utc_formatted = utc_offset_inst.to_iso8601(6).unwrap();
    let utc_full = utc_offset_inst.to_iso8601_full_precision().unwrap();
    let ordinal_inst = Instant::parse_iso8601(
        "2024-060 23:59:59.5-0700",
        TimeScale::Utc,
        Iso8601Options::default(),
    )
    .unwrap();
    let ordinal_formatted = ordinal_inst
        .to_iso8601_with_options(
            Iso8601FormatOptions::default()
                .with_date_format(Iso8601DateFormat::Ordinal)
                .with_separator(Iso8601Separator::Space)
                .with_utc_suffix(Iso8601UtcSuffix::None)
                .with_precision(Iso8601Precision::Fixed(3)),
        )
        .unwrap();
    let leap_inst = Instant::parse_iso8601(
        "2016-12-31T23:59:60.25Z",
        TimeScale::Utc,
        Iso8601Options::default(),
    )
    .unwrap();
    let leap_formatted = leap_inst.to_iso8601(3).unwrap();
    let end_of_day = Instant::parse_iso8601(
        "2025-12-31T24:00:00Z",
        TimeScale::Utc,
        Iso8601Options::default(),
    )
    .unwrap();
    let end_of_day_fmt = end_of_day.to_iso8601(0).unwrap();

    // GPS coord & MJD split
    let gpst_inst = Instant::parse_iso8601(
        "2026-01-04T00:00:00.125",
        TimeScale::Gpst,
        Iso8601Options::default(),
    )
    .unwrap();
    let gps_sec: f64 = gpst_inst.gps_coord_seconds().unwrap();
    let gps_sec_split: GpsCoordSeconds = gpst_inst.gps_coord_seconds_split().unwrap();
    let gps_days: GpsCoordDays = gpst_inst.gps_coord_days().unwrap();
    let mjd: ModifiedJulianDateSplit = gpst_inst.mjd_split().unwrap();
    assert_eq!(GpsCoordSeconds::from_instant(gpst_inst).unwrap(), gps_sec_split);
    assert_eq!(GpsCoordDays::from_instant(gpst_inst).unwrap(), gps_days);
    assert_eq!(ModifiedJulianDateSplit::from_instant(gpst_inst).unwrap(), mjd);
    let gps_from_sec_direct = GpsCoordSeconds::from_seconds(TimeScale::Gpst, gps_sec).unwrap();
    let from_gps_sec = Instant::from_gps_coord_seconds(TimeScale::Gpst, gps_sec).unwrap();
    let from_gps_split = Instant::from_gps_coord_seconds_split(gps_sec_split).unwrap();
    let from_gps_days = Instant::from_gps_coord_days(gps_days).unwrap();
    let from_mjd = Instant::from_mjd_split(mjd).unwrap();

    // CCSDS CDS (24-bit, picoseconds, leap second)
    let cds_leap = CcsdsCdsTime::new(
        CdsEpoch::Standard1958,
        CdsDayWidth::Bits24,
        21549, // 2016-12-31 days since 1958-01-01
        86_400_250,
        CdsSubmillis::Picoseconds(123_456),
    )
    .unwrap();
    let cds_bytes = encode_ccsds_cds(cds_leap, true).unwrap();
    let cds_raw = encode_ccsds_cds(cds_leap, false).unwrap();
    let cds_pf = CcsdsCdsPField::new(
        false,
        CdsDayWidth::Bits24,
        CdsSubmillisResolution::Picoseconds,
    );
    let cds_dec = decode_ccsds_cds(&cds_raw, Some(cds_pf.to_byte()), None).unwrap();
    let cds_inst = cds_dec.to_instant().unwrap();
    assert_eq!(Instant::from_ccsds_cds(cds_dec).unwrap(), cds_inst);
    let to_cds = leap_inst
        .to_ccsds_cds(
            CdsEpoch::Standard1958,
            CdsDayWidth::Bits24,
            CdsSubmillisResolution::Picoseconds,
        )
        .unwrap();
    assert_eq!(
        CcsdsCdsTime::from_instant(
            leap_inst,
            CdsEpoch::Standard1958,
            CdsDayWidth::Bits24,
            CdsSubmillisResolution::Picoseconds,
        )
        .unwrap(),
        to_cds
    );
    assert_eq!(to_cds.p_field(), cds_pf);
    let to_cds_encoded = encode_ccsds_cds(to_cds, true).unwrap();
    let to_cds_picos = match to_cds.sub_millis {
        CdsSubmillis::Picoseconds(v) => v,
        _ => panic!("expected picoseconds"),
    };

    // CCSDS CUC (2-octet P-field with agency_reserved_bits = 2, 5 coarse, 4 fine)
    let mut cuc_pf = CcsdsCucPField::new(true, 5, 4).unwrap();
    cuc_pf.agency_reserved_bits = 2;
    let cuc_pf_bytes = cuc_pf.to_bytes().unwrap();
    let cuc_time = CcsdsCucTime::new(
        CucEpoch::Agency {
            scale: TimeScale::Gpst,
            epoch_mjd: 44244,
        },
        5,
        4,
        5_000_000_123_u64,
        0x1234_5678_u128,
    )
    .unwrap();
    let cuc_bytes = encode_ccsds_cuc(cuc_time, true).unwrap();
    let cuc_raw = encode_ccsds_cuc(cuc_time, false).unwrap();
    let cuc_dec = decode_ccsds_cuc(&cuc_raw, Some(cuc_pf), Some((TimeScale::Gpst, 44244))).unwrap();
    let cuc_inst = cuc_dec.to_instant().unwrap();
    assert_eq!(Instant::from_ccsds_cuc(cuc_dec).unwrap(), cuc_inst);
    let to_cuc = gpst_inst
        .to_ccsds_cuc(
            CucEpoch::Agency {
                scale: TimeScale::Gpst,
                epoch_mjd: 44244,
            },
            5,
            4,
        )
        .unwrap();
    assert_eq!(
        CcsdsCucTime::from_instant(
            gpst_inst,
            CucEpoch::Agency {
                scale: TimeScale::Gpst,
                epoch_mjd: 44244,
            },
            5,
            4,
        )
        .unwrap(),
        to_cuc
    );
    let to_cuc_pf = to_cuc.p_field().unwrap();
    let to_cuc_encoded = encode_ccsds_cuc(to_cuc, true).unwrap();

    let utc_jd = utc_offset_inst.julian_date().unwrap();
    let ord_jd = ordinal_inst.julian_date().unwrap();
    let leap_jd = leap_inst.julian_date().unwrap();
    let from_sec_jd = from_gps_sec.julian_date().unwrap();
    let from_split_jd = from_gps_split.julian_date().unwrap();
    let from_days_jd = from_gps_days.julian_date().unwrap();
    let from_mjd_jd = from_mjd.julian_date().unwrap();
    let cds_jd = cds_inst.julian_date().unwrap();
    let cuc_jd = cuc_inst.julian_date().unwrap();

    json!({
        "utcOffset": {
            "jdWholeHex": f64_hex(utc_jd.jd_whole),
            "jdFracHex": f64_hex(utc_jd.fraction),
            "formatted6": utc_formatted,
            "fullPrecision": utc_full,
        },
        "ordinal": {
            "jdWholeHex": f64_hex(ord_jd.jd_whole),
            "jdFracHex": f64_hex(ord_jd.fraction),
            "formatted": ordinal_formatted,
        },
        "leap": {
            "jdWholeHex": f64_hex(leap_jd.jd_whole),
            "jdFracHex": f64_hex(leap_jd.fraction),
            "formatted3": leap_formatted,
        },
        "endOfDayFmt": end_of_day_fmt,
        "dtToTimeScales": {
            "dayOfYear": utc_offset_dt.day_of_year(),
            "attosecond": utc_offset_dt.attosecond.to_string(),
            "jdWholeHex": f64_hex(utc_offset_scales.jd_whole),
            "ut1FracHex": f64_hex(utc_offset_scales.ut1_fraction),
            "ttFracHex": f64_hex(utc_offset_scales.tt_fraction),
            "tdbFracHex": f64_hex(utc_offset_scales.tdb_fraction),
        },
        "gpsCoord": {
            "secondsHex": f64_hex(gps_sec),
            "splitWholeS": gps_sec_split.whole_s,
            "splitFracHex": f64_hex(gps_sec_split.frac_s),
            "splitToSecondsHex": f64_hex(gps_sec_split.to_seconds()),
            "fromSecondsDirectWholeS": gps_from_sec_direct.whole_s,
            "fromSecondsDirectFracHex": f64_hex(gps_from_sec_direct.frac_s),
            "fromSecondsDirectToSecondsHex": f64_hex(gps_from_sec_direct.to_seconds()),
            "days": gps_days.days,
            "daysFracHex": f64_hex(gps_days.fraction),
            "daysToDaysHex": f64_hex(gps_days.to_days()),
            "mjdWholeHex": f64_hex(mjd.mjd_whole),
            "mjdFracHex": f64_hex(mjd.fraction),
            "mjdToMjdHex": f64_hex(mjd.to_mjd()),
            "fromSecJdWholeHex": f64_hex(from_sec_jd.jd_whole),
            "fromSecJdFracHex": f64_hex(from_sec_jd.fraction),
            "fromSplitJdWholeHex": f64_hex(from_split_jd.jd_whole),
            "fromSplitJdFracHex": f64_hex(from_split_jd.fraction),
            "fromDaysJdWholeHex": f64_hex(from_days_jd.jd_whole),
            "fromDaysJdFracHex": f64_hex(from_days_jd.fraction),
            "fromMjdJdWholeHex": f64_hex(from_mjd_jd.jd_whole),
            "fromMjdJdFracHex": f64_hex(from_mjd_jd.fraction),
        },
        "ccsdsCds": {
            "pFieldByte": cds_pf.to_byte(),
            "tFieldLen": cds_pf.t_field_len(),
            "dayWidth16MaxDays": CdsDayWidth::Bits16.max_days(),
            "dayWidth24MaxDays": CdsDayWidth::Bits24.max_days(),
            "dayWidth16Octets": CdsDayWidth::Bits16.octets(),
            "dayWidth24Octets": CdsDayWidth::Bits24.octets(),
            "resNoneOctets": CdsSubmillisResolution::None.octets(),
            "resMicrosOctets": CdsSubmillisResolution::Microseconds.octets(),
            "resPicosOctets": CdsSubmillisResolution::Picoseconds.octets(),
            "encodedWithPField": cds_bytes,
            "encodedRaw": cds_raw,
            "instJdWholeHex": f64_hex(cds_jd.jd_whole),
            "instJdFracHex": f64_hex(cds_jd.fraction),
            "toCdsDays": to_cds.days,
            "toCdsMsOfDay": to_cds.millis_of_day,
            "toCdsSubmillisPicos": to_cds_picos,
            "toCdsEncodedWithPField": to_cds_encoded,
        },
        "ccsdsCuc": {
            "pFieldBytes": cuc_pf_bytes,
            "tFieldLen": cuc_pf.t_field_len(),
            "toCucPFieldBytes": to_cuc_pf.to_bytes().unwrap(),
            "encodedWithPField": cuc_bytes,
            "encodedRaw": cuc_raw,
            "instJdWholeHex": f64_hex(cuc_jd.jd_whole),
            "instJdFracHex": f64_hex(cuc_jd.fraction),
            "toCucCoarse": to_cuc.coarse_seconds,
            "toCucFine": to_cuc.fine_fraction.to_string(),
            "toCucEncodedWithPField": to_cuc_encoded,
        },
    })
}

fn batch_media_section(fixtures: &Path) -> Value {
    use sidereon_core::observables::{
        predict_batch, predict_batch_with_media, predict_with_media, MediaPredictOptions,
        ObservableIonosphereCorrection, ObservableMediaOptions, ObservableTroposphereCorrection,
        PredictOptions, PredictRequest,
    };
    use sidereon_core::GnssSatelliteId;

    let sp3_bytes = std::fs::read(fixtures.join("GRG0MGXFIN_20201760000_01D_15M_ORB.SP3")).unwrap();
    let sp3 = Sp3::parse(&sp3_bytes).unwrap();
    let nav_text =
        std::fs::read_to_string(fixtures.join("nav/ESBC00DNK_R_20201770000_01D_MN.rnx")).unwrap();
    let mut nav = BroadcastEphemeris::from_nav(&nav_text).unwrap();
    nav.set_selection_policy(
        sidereon_core::ephemeris::BroadcastSelectionPolicy::RtklibNearestReference,
    );
    let ionex_bytes = std::fs::read(fixtures.join("synthetic_2map_7x7.20i")).unwrap();
    let ionex = Ionex::parse(&ionex_bytes).unwrap();

    let rx_itrf = sidereon_core::geodetic_to_itrf(
        sidereon_core::Wgs84Geodetic::new(40.0_f64.to_radians(), 10.0_f64.to_radians(), 200.0)
            .unwrap(),
    )
    .unwrap();
    let rx = [rx_itrf.x_m, rx_itrf.y_m, rx_itrf.z_m];
    let t_sp3 = sp3.epochs_j2000_seconds()[10] + 123.45;
    let t_nav = j2000_seconds(2020, 6, 25, 2, 15, 0.0);
    let pred_opts = PredictOptions::default();

    // SP3 with VMF1 + custom Met + IONEX with Hold policy
    let vmf1_met = Met::new(980.0, 285.15, 0.45).unwrap();
    let hold_policy = IonexSlantPolicy::default().with_coverage(IonexCoveragePolicy::Hold);
    let mut media_ionex = ObservableMediaOptions::default();
    media_ionex.troposphere = Some(ObservableTroposphereCorrection {
        met: vmf1_met,
        mapping: MappingModel::Vmf1 {
            ah: 0.00123,
            aw: 0.00058,
        },
    });
    media_ionex.ionosphere = Some(ObservableIonosphereCorrection::IonexWithPolicy(
        &ionex,
        hold_policy,
    ));
    let mut media_opts_ionex = MediaPredictOptions::default();
    media_opts_ionex.prediction = pred_opts;
    media_opts_ionex.media = media_ionex;

    // Pick 2 GPS + 1 Galileo satellites that are above the horizon from `rx` at `t_sp3`
    let mut sp3_gps: Vec<GnssSatelliteId> = Vec::new();
    let mut sp3_gal: Option<GnssSatelliteId> = None;
    for &sat in sp3.satellites() {
        let s = sat.to_string();
        if s.starts_with('G') && sp3_gps.len() < 2 {
            if let Ok(r) = predict_with_media(&sp3, sat, rx, t_sp3, media_opts_ionex) {
                if r.prediction.elevation_deg > 15.0 {
                    sp3_gps.push(sat);
                }
            }
        } else if s.starts_with('E') && sp3_gal.is_none() {
            if let Ok(r) = predict_with_media(&sp3, sat, rx, t_sp3, media_opts_ionex) {
                if r.prediction.elevation_deg > 15.0 {
                    sp3_gal = Some(sat);
                }
            }
        }
    }
    let gal_sat = sp3_gal.expect("expected visible Galileo satellite in SP3");
    assert_eq!(sp3_gps.len(), 2, "expected 2 visible GPS satellites in SP3");
    let sp3_sats = [sp3_gps[0], sp3_gps[1], gal_sat];
    let sp3_reqs: Vec<PredictRequest> = sp3_sats.iter().map(|&sat| (sat, rx, t_sp3)).collect();

    let sp3_batch = predict_batch(&sp3, &sp3_reqs, pred_opts);
    let sp3_batch_ranges: Vec<String> = sp3_batch
        .iter()
        .map(|r| f64_hex(r.as_ref().unwrap().geometric_range_m))
        .collect();

    let sp3_media_scalar =
        predict_with_media(&sp3, sp3_reqs[0].0, rx, t_sp3, media_opts_ionex).unwrap();
    let sp3_media_batch = predict_batch_with_media(&sp3, &sp3_reqs, media_opts_ionex);
    assert_eq!(
        sp3_media_batch[0].as_ref().unwrap().range_m.to_bits(),
        sp3_media_scalar.range_m.to_bits()
    );

    // Broadcast with Niell + Klobuchar
    let mut media_klob = ObservableMediaOptions::default();
    media_klob.troposphere = Some(ObservableTroposphereCorrection::default());
    media_klob.ionosphere = Some(ObservableIonosphereCorrection::Broadcast(
        IonoModel::Klobuchar(KlobucharParams {
            alpha: [1.1176e-8, 7.4506e-9, -5.9605e-8, -5.9605e-8],
            beta: [9.0112e4, 1.6384e4, -1.9661e5, -6.5536e4],
        }),
    ));
    let mut media_opts_klob = MediaPredictOptions::default();
    media_opts_klob.prediction = pred_opts;
    media_opts_klob.media = media_klob;

    let mut nav_sats: Vec<GnssSatelliteId> = Vec::new();
    for prn in 1..=32u8 {
        if nav_sats.len() == 2 {
            break;
        }
        let sat = GnssSatelliteId::from_str(&format!("G{prn:02}")).unwrap();
        if let Ok(r) = predict_with_media(&nav, sat, rx, t_nav, media_opts_klob) {
            if r.prediction.elevation_deg > 15.0 {
                nav_sats.push(sat);
            }
        }
    }
    assert_eq!(nav_sats.len(), 2, "expected 2 visible GPS satellites in broadcast nav");
    let nav_reqs: Vec<PredictRequest> = nav_sats.iter().map(|&sat| (sat, rx, t_nav)).collect();
    let nav_media_batch = predict_batch_with_media(&nav, &nav_reqs, media_opts_klob);

    // SP3 with Galileo NeQuick-G
    let mut media_neq = ObservableMediaOptions::default();
    media_neq.ionosphere = Some(ObservableIonosphereCorrection::Broadcast(
        IonoModel::GalileoNequickG(GalileoNequickCoeffs {
            ai0: 63.7,
            ai1: 0.12,
            ai2: 0.004,
        }),
    ));
    let mut media_opts_neq = MediaPredictOptions::default();
    media_opts_neq.prediction = pred_opts;
    media_opts_neq.media = media_neq;
    let sp3_neq = predict_with_media(&sp3, gal_sat, rx, t_sp3, media_opts_neq).unwrap();

    // Mixed success/failure PredictMediaBatch: valid row 0, out-of-coverage SP3 epoch row 1,
    // missing satellite G04 row 2; plus IONEX coverage error with strict policy.
    let missing_sat = GnssSatelliteId::from_str("G04").unwrap();
    let mixed_reqs = [
        sp3_reqs[0],
        (sp3_sats[0], rx, t_sp3 - 10_000_000.0),
        (missing_sat, rx, t_sp3),
    ];
    let obs_err_kind = |e: &sidereon_core::observables::ObservablesError| match e {
        sidereon_core::observables::ObservablesError::InvalidInput { .. } => "INVALID_INPUT",
        sidereon_core::observables::ObservablesError::NoEphemeris => "NO_EPHEMERIS",
        sidereon_core::observables::ObservablesError::Ephemeris(_) => "EPHEMERIS",
        sidereon_core::observables::ObservablesError::Media(_) => "MEDIA",
    };
    let mixed_media_batch = predict_batch_with_media(&sp3, &mixed_reqs, media_opts_ionex);
    assert!(mixed_media_batch[0].is_ok());
    let mixed_row1 = mixed_media_batch[1].as_ref().unwrap_err();
    let mixed_row2 = mixed_media_batch[2].as_ref().unwrap_err();
    let mixed_row1_err = mixed_row1.to_string();
    let mixed_row1_kind = obs_err_kind(mixed_row1);
    let mixed_row2_err = mixed_row2.to_string();
    let mixed_row2_kind = obs_err_kind(mixed_row2);

    let mut media_ionex_strict = ObservableMediaOptions::default();
    media_ionex_strict.troposphere = media_ionex.troposphere;
    media_ionex_strict.ionosphere = Some(ObservableIonosphereCorrection::IonexWithPolicy(
        &ionex,
        IonexSlantPolicy::default().with_coverage(IonexCoveragePolicy::Strict),
    ));
    let mut media_opts_ionex_strict = MediaPredictOptions::default();
    media_opts_ionex_strict.prediction = pred_opts;
    media_opts_ionex_strict.media = media_ionex_strict;
    let strict_ionex_batch =
        predict_batch_with_media(&sp3, &[sp3_reqs[0]], media_opts_ionex_strict);
    let strict_ionex_err_val = strict_ionex_batch[0].as_ref().unwrap_err();
    let strict_ionex_err = strict_ionex_err_val.to_string();
    let strict_ionex_kind = obs_err_kind(strict_ionex_err_val);

    json!({
        "rxM": rx,
        "tSp3Hex": f64_hex(t_sp3),
        "tNavHex": f64_hex(t_nav),
        "sp3Sats": sp3_sats.iter().map(ToString::to_string).collect::<Vec<_>>(),
        "navSats": nav_sats.iter().map(ToString::to_string).collect::<Vec<_>>(),
        "galileoSat": gal_sat.to_string(),
        "sp3BatchRangesHex": sp3_batch_ranges,
        "sp3MediaScalar": {
            "rangeHex": f64_hex(sp3_media_scalar.range_m),
            "tropoHex": f64_hex(sp3_media_scalar.media.troposphere_m),
            "ionoHex": f64_hex(sp3_media_scalar.media.ionosphere_m),
            "totalHex": f64_hex(sp3_media_scalar.media.total_m),
            "geomRangeHex": f64_hex(sp3_media_scalar.prediction.geometric_range_m),
        },
        "sp3MediaBatchRangesHex": sp3_media_batch
            .iter()
            .map(|r| f64_hex(r.as_ref().unwrap().range_m))
            .collect::<Vec<_>>(),
        "sp3MediaFailBatch": {
            "row1Kind": mixed_row1_kind,
            "row1Error": mixed_row1_err,
            "row2Kind": mixed_row2_kind,
            "row2Error": mixed_row2_err,
            "strictIonexKind": strict_ionex_kind,
            "strictIonexError": strict_ionex_err,
        },
        "navMediaBatchRangesHex": nav_media_batch
            .iter()
            .map(|r| f64_hex(r.as_ref().unwrap().range_m))
            .collect::<Vec<_>>(),
        "sp3NequickRangeHex": f64_hex(sp3_neq.range_m),
        "sp3NequickIonoHex": f64_hex(sp3_neq.media.ionosphere_m),
    })
}

fn body_frames_section(fixtures: &Path) -> Value {
    use sidereon_core::astro::body_frames::{
        body_fixed_to_planetocentric, body_fixed_to_planetographic, iau_orientation,
        iau_orientation_angles, moon_me_orientation_from_kernels, moon_me_orientation_from_pck,
        moon_me_to_pa_matrix, moon_me_to_pa_orientation, moon_me_to_pa_position,
        moon_me_to_pa_state, moon_pa_orientation_from_kernels, moon_pa_orientation_from_pck,
        moon_pa_to_me_matrix, moon_pa_to_me_orientation, moon_pa_to_me_position,
        moon_pa_to_me_state, observe_from_body_surface, planetocentric_surface_to_body_fixed,
        planetocentric_to_body_fixed, planetographic_to_body_fixed, sub_observer_point_on_body,
        surface_illumination_angles, BinaryPck, BinaryPckKernels, BodyEllipsoid, BodyFixedFrame,
        BodyFixedPositionKm, BodyFixedStateKm, BodyInertialStateKm, BodyObserveOptions,
        BodySurfaceObserver, BodyTarget, IauBody, MoonFrameSeries, PlanetocentricPosition,
        PlanetographicPosition, PositiveLongitudeSense, SubPointMethod,
    };
    use sidereon_core::astro::spk::SpkKernels;

    let dir = fixtures.join("body_frames");
    let et_iau = 757_382_400.0_f64; // 2024-01-01T12:00:00 TDB
    let mars_angles = iau_orientation_angles(IauBody::Mars, et_iau).unwrap();
    let mars_orient = iau_orientation(IauBody::Mars, et_iau).unwrap();
    assert_eq!(mars_angles.to_orientation(), mars_orient);
    let mars_state_6x6 = mars_orient.state_transform_6x6();
    let mars_av_fixed = mars_orient.angular_velocity_fixed_rad_s();
    let mars_icrf_state =
        BodyInertialStateKm::new(499, [4000.0, 2000.0, -1000.0], [-0.5, 2.5, 1.2]).unwrap();
    let mars_fixed_state = mars_orient.icrf_to_body_fixed_state(mars_icrf_state).unwrap();
    let mars_back_icrf_state = mars_orient.body_fixed_to_icrf_state(mars_fixed_state).unwrap();
    let venus_orient = iau_orientation(IauBody::Venus, et_iau).unwrap();
    let phobos_orient = iau_orientation(IauBody::Phobos, et_iau).unwrap();

    // Binary PCKs: Type 2 (Moon DE440, Moon DE421, Earth ITRF93), Type 3, Type 20
    let moon440_pck =
        BinaryPck::from_bytes(&std::fs::read(dir.join("moon_pa_de440_excerpt.bpc")).unwrap())
            .unwrap();
    let moon421_pck =
        BinaryPck::from_bytes(&std::fs::read(dir.join("moon_pa_de421_excerpt.bpc")).unwrap())
            .unwrap();
    let earth_bytes = std::fs::read(dir.join("earth_itrf93_excerpt.bpc")).unwrap();
    let earth_pck = BinaryPck::from_bytes(&earth_bytes).unwrap();
    let t3_pck =
        BinaryPck::from_bytes(&std::fs::read(dir.join("synthetic_type3.bpc")).unwrap()).unwrap();
    let t20_pck =
        BinaryPck::from_bytes(&std::fs::read(dir.join("synthetic_type20.bpc")).unwrap()).unwrap();

    let et_moon440 =
        0.5 * (moon440_pck.segments()[0].start_et + moon440_pck.segments()[0].stop_et);
    let et_moon421 =
        0.5 * (moon421_pck.segments()[0].start_et + moon421_pck.segments()[0].stop_et);
    let et_earth = 0.5 * (earth_pck.segments()[0].start_et + earth_pck.segments()[0].stop_et);
    let et_t3 = 0.5 * (t3_pck.segments()[0].start_et + t3_pck.segments()[0].stop_et);
    let et_t20 = 0.5 * (t20_pck.segments()[0].start_et + t20_pck.segments()[0].stop_et);

    let moon440_pa =
        moon_pa_orientation_from_pck(&moon440_pck, MoonFrameSeries::De440, et_moon440).unwrap();
    let moon440_me =
        moon_me_orientation_from_pck(&moon440_pck, MoonFrameSeries::De440, et_moon440).unwrap();
    let moon421_me =
        moon_me_orientation_from_pck(&moon421_pck, MoonFrameSeries::De421, et_moon421).unwrap();
    let mut pck_pool = BinaryPckKernels::new();
    pck_pool.push(moon421_pck.clone());
    pck_pool.push(moon440_pck.clone());
    pck_pool.push_bytes(&earth_bytes).unwrap();
    let pool_me =
        moon_me_orientation_from_kernels(&pck_pool, MoonFrameSeries::De440, et_moon440).unwrap();
    let pool_pa =
        moon_pa_orientation_from_kernels(&pck_pool, MoonFrameSeries::De440, et_moon440).unwrap();
    let pool_raw_31008 = pck_pool.raw_transform(31008, et_moon440).unwrap();
    let pool_earth_orient = pck_pool
        .orientation(earth_pck.segments()[0].frame_id, 399, et_earth)
        .unwrap();
    let moon440_from_eclip = moon440_pck
        .transform_from_inertial_frame(31008, 17, et_moon440)
        .unwrap();
    assert_eq!(
        pck_pool
            .transform_from_inertial_frame(31008, 17, et_moon440)
            .unwrap(),
        moon440_from_eclip
    );

    let earth_seg = &earth_pck.segments()[0];
    let earth_orient = earth_pck
        .orientation(earth_seg.frame_id, 399, et_earth)
        .unwrap();
    let t3_seg = &t3_pck.segments()[0];
    let t3_tf = t3_pck.raw_transform(t3_seg.frame_id, et_t3).unwrap();
    let t20_seg = &t20_pck.segments()[0];
    let t20_tf = t20_pck.raw_transform(t20_seg.frame_id, et_t20).unwrap();

    // Moon PA <-> ME transforms
    let sample_pa_pos = BodyFixedPositionKm::new(
        BodyFixedFrame::MoonPa(MoonFrameSeries::De440),
        [1500.0, 600.0, -500.0],
    )
    .unwrap();
    let sample_me_pos = moon_pa_to_me_position(sample_pa_pos).unwrap();
    let back_to_pa = moon_me_to_pa_position(sample_me_pos).unwrap();
    let sample_pa_state = BodyFixedStateKm::new(
        BodyFixedFrame::MoonPa(MoonFrameSeries::De440),
        [1500.0, 600.0, -500.0],
        [0.1, -0.2, 0.05],
    )
    .unwrap();
    let sample_me_state = moon_pa_to_me_state(sample_pa_state).unwrap();
    let back_to_pa_state = moon_me_to_pa_state(sample_me_state).unwrap();
    let pa_to_me_orient = moon_pa_to_me_orientation(&moon440_pa).unwrap();
    let me_to_pa_orient = moon_me_to_pa_orientation(&moon440_me).unwrap();

    // Ellipsoid, planetocentric, planetographic, sub-observer, illumination
    let phobos_ell = BodyEllipsoid::from_iau_body(IauBody::Phobos);
    let mars_ell = BodyEllipsoid::from_iau_body(IauBody::Mars);
    let tri_ell = BodyEllipsoid::triaxial(13.0, 11.4, 9.1).unwrap();
    let tri_surf_dir = tri_ell.surface_point_at_direction([3.0, -4.0, 5.0]).unwrap();
    let sphere_ell = BodyEllipsoid::sphere(1737.4).unwrap();
    let oblate_ell = BodyEllipsoid::oblate(3396.19, 3376.20).unwrap();
    let flat_ell = BodyEllipsoid::from_flattening(6378.137, 1.0 / 298.257223563).unwrap();
    let pc = PlanetocentricPosition::from_degrees(45.0, -20.0, 3400.0).unwrap();
    let pc_fixed = planetocentric_to_body_fixed(BodyFixedFrame::Iau(IauBody::Mars), pc).unwrap();
    let pc_back = body_fixed_to_planetocentric(pc_fixed).unwrap();
    let pc_rad = PlanetocentricPosition::from_radians(0.75, -0.35, 3400.0).unwrap();
    let pc_rad_fixed =
        planetocentric_to_body_fixed(BodyFixedFrame::Iau(IauBody::Mars), pc_rad).unwrap();
    let pg_rad = PlanetographicPosition::from_radians(
        2.0,
        0.3,
        12.5,
        PositiveLongitudeSense::West,
    )
    .unwrap();
    let pg_rad_fixed =
        planetographic_to_body_fixed(BodyFixedFrame::Iau(IauBody::Mars), mars_ell, pg_rad).unwrap();
    let obs_from_fixed = BodySurfaceObserver::from_body_fixed(pc_fixed, mars_ell).unwrap();
    let obs_from_pc = BodySurfaceObserver::from_planetocentric(
        BodyFixedFrame::Iau(IauBody::Mars),
        mars_ell,
        pc,
    )
    .unwrap();
    assert_eq!(obs_from_fixed, obs_from_pc);
    let obs_from_fixed_normal = obs_from_fixed.surface_normal().unwrap();
    let obs_from_fixed_enu = obs_from_fixed.local_enu_basis().unwrap();
    let phobos_surf = planetocentric_surface_to_body_fixed(
        BodyFixedFrame::Iau(IauBody::Phobos),
        phobos_ell,
        0.5,
        -0.3,
    )
    .unwrap();
    let phobos_norm = phobos_ell.surface_normal(phobos_surf.position_km).unwrap();
    let (near_pt, near_alt) = phobos_ell.nearest_point([20.0, 15.0, 10.0]).unwrap();
    let intercept = phobos_ell
        .surface_intercept([30.0, 0.0, 0.0], [-1.0, 0.1, 0.05])
        .unwrap()
        .unwrap();

    let pg_west = PlanetographicPosition::from_degrees(
        120.0,
        18.5,
        12.0,
        PositiveLongitudeSense::West,
    )
    .unwrap();
    let pg_fixed =
        planetographic_to_body_fixed(BodyFixedFrame::Iau(IauBody::Mars), mars_ell, pg_west)
            .unwrap();
    let pg_back =
        body_fixed_to_planetographic(pg_fixed, mars_ell, PositiveLongitudeSense::West).unwrap();

    let obs_pos =
        BodyFixedPositionKm::new(BodyFixedFrame::Iau(IauBody::Mars), [5000.0, 3000.0, 2000.0])
            .unwrap();
    let sun_pos = BodyFixedPositionKm::new(
        BodyFixedFrame::Iau(IauBody::Mars),
        [200_000_000.0, 50_000_000.0, 10_000_000.0],
    )
    .unwrap();
    let sub_near = sub_observer_point_on_body(mars_ell, obs_pos, SubPointMethod::NearPoint).unwrap();
    let sub_int = sub_observer_point_on_body(mars_ell, obs_pos, SubPointMethod::Intercept).unwrap();
    let illum =
        surface_illumination_angles(mars_ell, sub_near.surface_point, obs_pos, sun_pos).unwrap();

    // Surface observer on the Moon observing Sun (10) via SPK, SpkKernels, BarycentricState, DirectBarycentricStates
    let spk =
        Spk::from_bytes(&std::fs::read(dir.join("moon_mars_de440s_excerpt.bsp")).unwrap()).unwrap();
    let mut spk_pool = SpkKernels::new();
    spk_pool.push(spk.clone());
    let spk_start = spk
        .segments()
        .iter()
        .map(|s| s.start_et)
        .fold(f64::NEG_INFINITY, f64::max);
    let spk_stop = spk
        .segments()
        .iter()
        .map(|s| s.stop_et)
        .fold(f64::INFINITY, f64::min);
    let pck_seg = moon440_pck
        .segments()
        .iter()
        .find(|s| s.stop_et > spk_start && s.start_et < spk_stop)
        .unwrap();
    let et_obs = 0.5 * (spk_start.max(pck_seg.start_et) + spk_stop.min(pck_seg.stop_et));
    let moon_ell = BodyEllipsoid::from_iau_body(IauBody::Moon);
    let obs_orient =
        moon_me_orientation_from_pck(&moon440_pck, MoonFrameSeries::De440, et_obs).unwrap();
    let site_pg = PlanetographicPosition::from_degrees(
        23.473,
        0.674,
        0.0,
        PositiveLongitudeSense::East,
    )
    .unwrap();
    let surface_obs = BodySurfaceObserver::from_planetographic(
        BodyFixedFrame::MoonMe(MoonFrameSeries::De440),
        moon_ell,
        site_pg,
    )
    .unwrap();
    let local_enu = surface_obs.local_enu_basis().unwrap();
    let fixed_target_km = [1800.0, 900.0, 400.0];
    let fixed_target = BodyFixedPositionKm::new(
        BodyFixedFrame::MoonMe(MoonFrameSeries::De440),
        fixed_target_km,
    )
    .unwrap();
    let look_from_fixed = surface_obs.look_angle_from_body_fixed(fixed_target).unwrap();
    let obs_app = observe_from_body_surface(
        &surface_obs,
        &obs_orient,
        BodyTarget::Spk {
            kernel: &spk,
            naif_id: 10,
        },
        BodyObserveOptions::default(),
    )
    .unwrap();
    let obs_astro = observe_from_body_surface(
        &surface_obs,
        &obs_orient,
        BodyTarget::SpkKernels {
            kernels: &spk_pool,
            naif_id: 10,
        },
        BodyObserveOptions::astrometric(),
    )
    .unwrap();
    let obs_geom = observe_from_body_surface(
        &surface_obs,
        &obs_orient,
        BodyTarget::Spk {
            kernel: &spk,
            naif_id: 10,
        },
        BodyObserveOptions::geometric(),
    )
    .unwrap();
    let sun_bary = spk.spk_state_in_frame(10, 0, et_obs, 1).unwrap();
    let moon_bary = spk.spk_state_in_frame(301, 0, et_obs, 1).unwrap();
    let obs_bary_state = observe_from_body_surface(
        &surface_obs,
        &obs_orient,
        BodyTarget::BarycentricState {
            kernel: &spk,
            position_km: sun_bary.position_km,
            velocity_km_s: sun_bary.velocity_km_s,
        },
        BodyObserveOptions::geometric(),
    )
    .unwrap();
    let obs_direct = observe_from_body_surface(
        &surface_obs,
        &obs_orient,
        BodyTarget::DirectBarycentricStates {
            observer_body_position_km: moon_bary.position_km,
            observer_body_velocity_km_s: moon_bary.velocity_km_s,
            target_position_km: sun_bary.position_km,
            target_velocity_km_s: sun_bary.velocity_km_s,
            sun_position_km: Some(sun_bary.position_km),
        },
        BodyObserveOptions::geometric(),
    )
    .unwrap();

    let pck_json = json!({
        "etMoon440Hex": f64_hex(et_moon440),
        "etMoon421Hex": f64_hex(et_moon421),
        "etEarthHex": f64_hex(et_earth),
        "earthFrameId": earth_seg.frame_id,
        "etT3Hex": f64_hex(et_t3),
        "t3FrameId": t3_seg.frame_id,
        "etT20Hex": f64_hex(et_t20),
        "t20FrameId": t20_seg.frame_id,
        "moon440PaRotHex": hex_slice(&moon440_pa.rotation_icrf_to_fixed.iter().flatten().copied().collect::<Vec<_>>()),
        "moon440MeRotHex": hex_slice(&moon440_me.rotation_icrf_to_fixed.iter().flatten().copied().collect::<Vec<_>>()),
        "moon421MeRotHex": hex_slice(&moon421_me.rotation_icrf_to_fixed.iter().flatten().copied().collect::<Vec<_>>()),
        "poolMeRotHex": hex_slice(&pool_me.rotation_icrf_to_fixed.iter().flatten().copied().collect::<Vec<_>>()),
        "poolPaRotHex": hex_slice(&pool_pa.rotation_icrf_to_fixed.iter().flatten().copied().collect::<Vec<_>>()),
        "poolPaRateHex": hex_slice(&pool_pa.rotation_rate_icrf_to_fixed.iter().flatten().copied().collect::<Vec<_>>()),
        "poolRaw31008BaseFrameId": pool_raw_31008.base_frame_id,
        "poolRaw31008RotHex": hex_slice(&pool_raw_31008.rotation.iter().flatten().copied().collect::<Vec<_>>()),
        "poolRaw31008RateHex": hex_slice(&pool_raw_31008.rotation_rate.iter().flatten().copied().collect::<Vec<_>>()),
        "poolEarthOrientRotHex": hex_slice(&pool_earth_orient.rotation_icrf_to_fixed.iter().flatten().copied().collect::<Vec<_>>()),
        "poolEarthOrientRateHex": hex_slice(&pool_earth_orient.rotation_rate_icrf_to_fixed.iter().flatten().copied().collect::<Vec<_>>()),
        "moon440FromEclipRotHex": hex_slice(&moon440_from_eclip.rotation.iter().flatten().copied().collect::<Vec<_>>()),
        "moon440FromEclipRateHex": hex_slice(&moon440_from_eclip.rotation_rate.iter().flatten().copied().collect::<Vec<_>>()),
        "moon440FromEclipState6x6Hex": hex_slice(&moon440_from_eclip.state_transform_6x6().iter().flatten().copied().collect::<Vec<_>>()),
        "moon440FromEclipAvBaseHex": hex_slice(&moon440_from_eclip.angular_velocity_base_rad_s()),
        "earthRotHex": hex_slice(&earth_orient.rotation_icrf_to_fixed.iter().flatten().copied().collect::<Vec<_>>()),
        "t3RotHex": hex_slice(&t3_tf.rotation.iter().flatten().copied().collect::<Vec<_>>()),
        "t20RotHex": hex_slice(&t20_tf.rotation.iter().flatten().copied().collect::<Vec<_>>()),
    });
    let surface_json = json!({
        "pcFixedHex": hex_slice(&pc_fixed.position_km),
        "pcBackLonHex": f64_hex(pc_back.longitude_east_rad),
        "pcBackLatHex": f64_hex(pc_back.latitude_rad),
        "pcBackRadiusHex": f64_hex(pc_back.radius_km),
        "phobosSurfHex": hex_slice(&phobos_surf.position_km),
        "phobosNormHex": hex_slice(&phobos_norm),
        "nearPtHex": hex_slice(&near_pt),
        "nearAltHex": f64_hex(near_alt),
        "interceptHex": hex_slice(&intercept),
        "pgFixedHex": hex_slice(&pg_fixed.position_km),
        "pgBackLonHex": f64_hex(pg_back.longitude_rad),
        "pgBackLatHex": f64_hex(pg_back.latitude_rad),
        "pgBackAltHex": f64_hex(pg_back.altitude_km),
        "subNearPtHex": hex_slice(&sub_near.surface_point.position_km),
        "subNearAltHex": f64_hex(sub_near.altitude_km),
        "subIntPtHex": hex_slice(&sub_int.surface_point.position_km),
        "illumPhaseHex": f64_hex(illum.phase_rad),
        "illumIncHex": f64_hex(illum.incidence_rad),
        "illumEmHex": f64_hex(illum.emission_rad),
        "illumIncDegHex": f64_hex(illum.incidence_deg()),
        "illumEmDegHex": f64_hex(illum.emission_deg()),
        "illumElevDegHex": f64_hex(illum.illuminator_elevation_deg()),
        "subNearObsToSurfHex": hex_slice(&sub_near.observer_to_surface_km),
        "triaxial": {
            "aHex": f64_hex(tri_ell.a_km),
            "bHex": f64_hex(tri_ell.b_km),
            "cHex": f64_hex(tri_ell.c_km),
            "flatteningHex": f64_hex(tri_ell.flattening()),
            "isBiaxial": tri_ell.is_biaxial(),
            "surfDirHex": hex_slice(&tri_surf_dir),
        },
        "sphere": {
            "aHex": f64_hex(sphere_ell.a_km),
            "bHex": f64_hex(sphere_ell.b_km),
            "cHex": f64_hex(sphere_ell.c_km),
            "flatteningHex": f64_hex(sphere_ell.flattening()),
            "isBiaxial": sphere_ell.is_biaxial(),
        },
        "oblate": {
            "aHex": f64_hex(oblate_ell.a_km),
            "bHex": f64_hex(oblate_ell.b_km),
            "cHex": f64_hex(oblate_ell.c_km),
            "flatteningHex": f64_hex(oblate_ell.flattening()),
            "isBiaxial": oblate_ell.is_biaxial(),
        },
        "fromFlattening": {
            "aHex": f64_hex(flat_ell.a_km),
            "bHex": f64_hex(flat_ell.b_km),
            "cHex": f64_hex(flat_ell.c_km),
            "flatteningHex": f64_hex(flat_ell.flattening()),
            "isBiaxial": flat_ell.is_biaxial(),
        },
        "pcRad": {
            "fixedHex": hex_slice(&pc_rad_fixed.position_km),
            "lonDegHex": f64_hex(pc_rad.longitude_east_deg()),
            "latDegHex": f64_hex(pc_rad.latitude_deg()),
        },
        "pgRad": {
            "fixedHex": hex_slice(&pg_rad_fixed.position_km),
            "lonDegHex": f64_hex(pg_rad.longitude_deg()),
            "latDegHex": f64_hex(pg_rad.latitude_deg()),
        },
        "obsFromFixed": {
            "posHex": hex_slice(&obs_from_fixed.position_km),
            "normalHex": hex_slice(&obs_from_fixed_normal),
            "enuEastHex": hex_slice(&obs_from_fixed_enu.east),
            "enuNorthHex": hex_slice(&obs_from_fixed_enu.north),
            "enuUpHex": hex_slice(&obs_from_fixed_enu.up),
        },
    });
    let observe_json = json!({
        "etObsHex": f64_hex(et_obs),
        "sunBaryPosHex": hex_slice(&sun_bary.position_km),
        "sunBaryVelHex": hex_slice(&sun_bary.velocity_km_s),
        "moonBaryPosHex": hex_slice(&moon_bary.position_km),
        "moonBaryVelHex": hex_slice(&moon_bary.velocity_km_s),
        "appAzHex": f64_hex(obs_app.look_angle.azimuth_deg),
        "appElHex": f64_hex(obs_app.look_angle.elevation_deg),
        "appAzRadHex": f64_hex(obs_app.look_angle.azimuth_rad),
        "appElRadHex": f64_hex(obs_app.look_angle.elevation_rad),
        "appRangeHex": f64_hex(obs_app.look_angle.range_km),
        "appLtHex": f64_hex(obs_app.light_time_s),
        "appAstrometricIcrfHex": hex_slice(&obs_app.astrometric_icrf_km),
        "appApparentIcrfHex": hex_slice(&obs_app.apparent_icrf_km),
        "appApparentFixedHex": hex_slice(&obs_app.apparent_body_fixed_km),
        "astroAzHex": f64_hex(obs_astro.look_angle.azimuth_deg),
        "astroElHex": f64_hex(obs_astro.look_angle.elevation_deg),
        "geomAzHex": f64_hex(obs_geom.look_angle.azimuth_deg),
        "geomElHex": f64_hex(obs_geom.look_angle.elevation_deg),
        "baryStateAzHex": f64_hex(obs_bary_state.look_angle.azimuth_deg),
        "directAzHex": f64_hex(obs_direct.look_angle.azimuth_deg),
        "localEnuEastHex": hex_slice(&local_enu.east),
        "localEnuNorthHex": hex_slice(&local_enu.north),
        "localEnuUpHex": hex_slice(&local_enu.up),
        "fixedTargetKm": fixed_target_km,
        "lookFromFixedAzHex": f64_hex(look_from_fixed.azimuth_deg),
        "lookFromFixedElHex": f64_hex(look_from_fixed.elevation_deg),
        "lookFromFixedRangeHex": f64_hex(look_from_fixed.range_km),
        "lookFromFixedEnuHex": hex_slice(&look_from_fixed.topocentric_enu_km),
    });

    json!({
        "etIauHex": f64_hex(et_iau),
        "marsAngles": {
            "raHex": f64_hex(mars_angles.pole_ra_rad),
            "decHex": f64_hex(mars_angles.pole_dec_rad),
            "wHex": f64_hex(mars_angles.prime_meridian_rad),
            "dRaHex": f64_hex(mars_angles.pole_ra_rate_rad_s),
            "dDecHex": f64_hex(mars_angles.pole_dec_rate_rad_s),
            "dWHex": f64_hex(mars_angles.prime_meridian_rate_rad_s),
            "primeMeridian02piHex": f64_hex(mars_angles.prime_meridian_0_2pi_rad()),
            "poleRa02piHex": f64_hex(mars_angles.pole_ra_0_2pi_rad()),
        },
        "iauHelpers": {
            "marsName": IauBody::Mars.name(),
            "moonName": IauBody::Moon.name(),
            "marsFrameCenter": IauBody::Mars.frame().center_body_id(),
            "marsLonSense": match PositiveLongitudeSense::for_iau_body(IauBody::Mars) {
                PositiveLongitudeSense::East => "east",
                PositiveLongitudeSense::West => "west",
                _ => unreachable!(),
            },
            "earthLonSense": match PositiveLongitudeSense::for_iau_body(IauBody::Earth) {
                PositiveLongitudeSense::East => "east",
                PositiveLongitudeSense::West => "west",
                _ => unreachable!(),
            },
            "venusLonSense": match PositiveLongitudeSense::for_iau_body(IauBody::Venus) {
                PositiveLongitudeSense::East => "east",
                PositiveLongitudeSense::West => "west",
                _ => unreachable!(),
            },
            "eastSign": PositiveLongitudeSense::East.sign(),
            "westSign": PositiveLongitudeSense::West.sign(),
        },
        "moonSeries": {
            "de421Pa": MoonFrameSeries::De421.pa_frame_id(),
            "de440Pa": MoonFrameSeries::De440.pa_frame_id(),
            "de421Me": MoonFrameSeries::De421.me_frame_id(),
            "de440Me": MoonFrameSeries::De440.me_frame_id(),
            "de421EulerArcsecHex": hex_slice(&MoonFrameSeries::De421.me_to_pa_euler_arcsec()),
            "de440EulerArcsecHex": hex_slice(&MoonFrameSeries::De440.me_to_pa_euler_arcsec()),
        },
        "marsRotHex": hex_slice(&mars_orient.rotation_icrf_to_fixed.iter().flatten().copied().collect::<Vec<_>>()),
        "marsRateHex": hex_slice(&mars_orient.rotation_rate_icrf_to_fixed.iter().flatten().copied().collect::<Vec<_>>()),
        "marsStateTransform6x6Hex": hex_slice(&mars_state_6x6.iter().flatten().copied().collect::<Vec<_>>()),
        "marsAvIcrfHex": hex_slice(&mars_orient.angular_velocity_icrf_rad_s()),
        "marsAvFixedHex": hex_slice(&mars_av_fixed),
        "marsStateTransforms": {
            "icrfPosKm": mars_icrf_state.position_km,
            "icrfVelKmS": mars_icrf_state.velocity_km_s,
            "fixedPosHex": hex_slice(&mars_fixed_state.position_km),
            "fixedVelHex": hex_slice(&mars_fixed_state.velocity_km_s),
            "backIcrfPosHex": hex_slice(&mars_back_icrf_state.position_km),
            "backIcrfVelHex": hex_slice(&mars_back_icrf_state.velocity_km_s),
        },
        "venusRotHex": hex_slice(&venus_orient.rotation_icrf_to_fixed.iter().flatten().copied().collect::<Vec<_>>()),
        "phobosRotHex": hex_slice(&phobos_orient.rotation_icrf_to_fixed.iter().flatten().copied().collect::<Vec<_>>()),
        "pck": pck_json,
        "moonTransforms": {
            "de440PaToMeHex": hex_slice(&moon_pa_to_me_matrix(MoonFrameSeries::De440).iter().flatten().copied().collect::<Vec<_>>()),
            "de421MeToPaHex": hex_slice(&moon_me_to_pa_matrix(MoonFrameSeries::De421).iter().flatten().copied().collect::<Vec<_>>()),
            "mePosHex": hex_slice(&sample_me_pos.position_km),
            "backToPaPosHex": hex_slice(&back_to_pa.position_km),
            "meVelHex": hex_slice(&sample_me_state.velocity_km_s),
            "backToPaStatePosHex": hex_slice(&back_to_pa_state.position_km),
            "backToPaStateVelHex": hex_slice(&back_to_pa_state.velocity_km_s),
            "paToMeOrientRotHex": hex_slice(&pa_to_me_orient.rotation_icrf_to_fixed.iter().flatten().copied().collect::<Vec<_>>()),
            "paToMeOrientRateHex": hex_slice(&pa_to_me_orient.rotation_rate_icrf_to_fixed.iter().flatten().copied().collect::<Vec<_>>()),
            "meToPaOrientRotHex": hex_slice(&me_to_pa_orient.rotation_icrf_to_fixed.iter().flatten().copied().collect::<Vec<_>>()),
            "meToPaOrientRateHex": hex_slice(&me_to_pa_orient.rotation_rate_icrf_to_fixed.iter().flatten().copied().collect::<Vec<_>>()),
        },
        "surface": surface_json,
        "observe": observe_json,
    })
}

fn modern_nav_section(fixtures: &Path) -> Value {
    use sidereon_core::positioning::{
        solve_broadcast, solve_rtklib, RtklibSppError, RtklibSppOptions, SppError,
        SppInputErrorKind,
    };
    use sidereon_core::constants::C_M_S;
    use sidereon_core::rinex::nav::{
        encode_nav_file, parse_nav, BeidouSatelliteType, ModernNavMessage, ModernNavParameters,
        NavEntry, NavFile, NavHeader, NavMessagePreference, NavVersion,
    };
    use sidereon_core::GnssSatelliteId;

    let dir = fixtures.join("rinex_nav_modern");
    let beidou_text = std::fs::read_to_string(dir.join("beidou.rnx")).unwrap();
    let navic_text = std::fs::read_to_string(dir.join("navic.rnx")).unwrap();
    let station_nav_text = std::fs::read_to_string(dir.join("station.rnx")).unwrap();
    let station_tsv = std::fs::read_to_string(dir.join("station.tsv")).unwrap();

    let beidou_file = parse_nav_file(&beidou_text).unwrap();
    let navic_file = parse_nav_file(&navic_text).unwrap();
    let beidou_modern: Vec<_> = beidou_file
        .modern_ephemerides()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    let navic_modern: Vec<_> = navic_file
        .modern_ephemerides()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert!(!beidou_modern.is_empty());
    assert!(!navic_modern.is_empty());

    let c19_cnv1 = &beidou_modern[0];
    let (c19_state0, c19_vel0) = c19_cnv1.evaluate(0.0, 0.0).unwrap();
    let (c19_state600, c19_vel600) = c19_cnv1.evaluate(600.0, 600.0).unwrap();
    let c19_b1c_data = c19_cnv1
        .beidou_code_delay_s(BeidouSppSignal::B1cData)
        .unwrap();
    let c19_b1c_pilot = c19_cnv1
        .beidou_code_delay_s(BeidouSppSignal::B1cPilot)
        .unwrap();
    let c19_if_b1c_b2a = c19_cnv1
        .beidou_ionosphere_free_delay_s(BeidouSppSignal::B1cPilot, BeidouSppSignal::B2aPilot);
    let c19_if_b1c_b3i = c19_cnv1
        .beidou_ionosphere_free_delay_s(BeidouSppSignal::B1cPilot, BeidouSppSignal::B3i)
        .unwrap();
    let legacy_recs = parse_nav(&beidou_text).unwrap();
    let legacy_beidou = legacy_recs
        .iter()
        .find(|r| r.satellite_id.to_string().starts_with('C'))
        .unwrap();
    let legacy_try_b1i_m = legacy_beidou
        .group_delays
        .try_beidou_code_delay_m(BeidouSppSignal::B1i)
        .unwrap();
    let legacy_try_b3i_m = legacy_beidou
        .group_delays
        .try_beidou_code_delay_m(BeidouSppSignal::B3i)
        .unwrap();
    assert!(matches!(
        legacy_beidou
            .group_delays
            .try_beidou_code_delay_m(BeidouSppSignal::B2bI),
        Err(sidereon_core::Error::MissingBroadcastGroupDelay(_))
    ));

    let navic_rec = &navic_modern[0];
    let (navic_state0, navic_vel0) = navic_rec.evaluate(0.0, 0.0).unwrap();
    let navic_l1_data = navic_rec.navic_l1_code_delay_s(true).unwrap();
    let navic_l1_pilot = navic_rec.navic_l1_code_delay_s(false).unwrap();
    let navic_l5 = navic_rec.navic_l5_code_delay_s().unwrap();

    // Encode and decode modern records
    let mut rt_file = NavFile::new(NavHeader::new(NavVersion::new(4, 2)));
    rt_file
        .entries
        .push(NavEntry::from_modern_ephemeris(c19_cnv1).unwrap());
    rt_file
        .entries
        .push(NavEntry::from_modern_ephemeris(navic_rec).unwrap());
    let rt_text = encode_nav_file(&rt_file).unwrap();
    let rt_parsed = parse_nav_file(&rt_text).unwrap();
    assert_eq!(
        rt_parsed
            .modern_ephemerides()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
            .len(),
        2
    );

    // Store preference PreferLegacy vs PreferModern on beidou.rnx
    let t_bdt = j2000_seconds(2026, 1, 4, 0, 10, 0.0);
    let store_legacy = BroadcastEphemeris::from_nav(&beidou_text).unwrap();
    let mut store_modern = BroadcastEphemeris::from_nav(&beidou_text).unwrap();
    store_modern.set_message_preference(NavMessagePreference::PreferModern);
    store_modern
        .set_beidou_spp_signals(BeidouSppSignal::B1cPilot, BeidouSppSignal::B2aPilot)
        .unwrap();
    let c19_sat = GnssSatelliteId::from_str("C19").unwrap();
    let (pos_legacy, _, _) = store_legacy
        .position_clock_group_delay_at_j2000_s(c19_sat, t_bdt)
        .unwrap();
    let (pos_modern, _, _) = store_modern
        .position_clock_group_delay_at_j2000_s(c19_sat, t_bdt)
        .unwrap();
    let selected_legacy = store_legacy.select_modern_record_at(c19_sat, t_bdt).is_some();
    let selected_modern = store_modern.select_modern_record_at(c19_sat, t_bdt).is_some();
    let c19_issue = match c19_cnv1.parameters {
        ModernNavParameters::Beidou(fields) => fields.iode.expect("C19 CNV1 IODE"),
        _ => panic!("expected BeiDou CNAV fields"),
    };
    let c19_by_issue = store_modern
        .select_modern_by_issue_at(c19_sat, ModernNavMessage::BeidouCnav1, c19_issue, t_bdt)
        .unwrap();
    let (c19_by_issue_state, _) = c19_by_issue.evaluate(0.0, 0.0).unwrap();
    let c19_sf_delay_legacy = store_legacy
        .single_frequency_group_delay_s(c19_sat, t_bdt)
        .unwrap();
    let c19_sf_delay_modern = store_modern
        .single_frequency_group_delay_s(c19_sat, t_bdt)
        .unwrap();
    let store_modern_records: Vec<[String; 2]> = store_modern
        .modern_records()
        .iter()
        .map(|r| [r.satellite_id.to_string(), r.message.rinex_token().to_string()])
        .collect();

    // Station SPP on NICO00CYP (C1P = B1cPilot)
    let mut station_store = BroadcastEphemeris::from_nav(&station_nav_text).unwrap();
    station_store.set_selection_policy(
        sidereon_core::ephemeris::BroadcastSelectionPolicy::RtklibNearestReference,
    );
    station_store.set_message_preference(NavMessagePreference::PreferModern);
    station_store
        .set_beidou_spp_signals(BeidouSppSignal::B1cPilot, BeidouSppSignal::B2aPilot)
        .unwrap();
    let mut obs_c1p = Vec::new();
    for line in station_tsv.lines().skip(2) {
        let mut parts = line.split_whitespace();
        let sat = GnssSatelliteId::from_str(parts.next().unwrap()).unwrap();
        let c1p: f64 = parts.next().unwrap().parse().unwrap();
        obs_c1p.push(Observation {
            satellite_id: sat,
            pseudorange_m: c1p,
        });
    }
    let t_station = j2000_seconds(2026, 1, 4, 0, 0, 0.0);
    let mut spp_inputs = SolveInputs::default();
    spp_inputs.troposphere_model = TroposphereModel::Rtklib;
    spp_inputs.observations = obs_c1p;
    spp_inputs.t_rx_j2000_s = t_station;
    spp_inputs.t_rx_second_of_day_s = 0.0;
    spp_inputs.day_of_year = 4.0;
    spp_inputs.corrections = Corrections {
        ionosphere: false,
        troposphere: true,
    };
    let station_sol = solve_broadcast(&station_store, &spp_inputs, true).unwrap();

    // Missing group delay in positioning: station.rnx only carries CNV1 (no B2bI TGD).
    let mut station_store_missing = BroadcastEphemeris::from_nav(&station_nav_text).unwrap();
    station_store_missing.set_message_preference(NavMessagePreference::PreferModern);
    station_store_missing
        .set_beidou_spp_signals(BeidouSppSignal::B2bI, BeidouSppSignal::B3i)
        .unwrap();
    assert!(matches!(
        solve_broadcast(&station_store_missing, &spp_inputs, true),
        Err(SppError::InvalidInput {
            kind: SppInputErrorKind::Missing,
            ..
        })
    ));
    let rtk_epoch = RtklibEpoch::from_civil(2026, 1, 4, 0, 0, 0.0).unwrap();
    assert!(matches!(
        solve_rtklib(
            &station_store_missing,
            &spp_inputs,
            rtk_epoch,
            RtklibSppOptions::default()
        ),
        Err(RtklibSppError::MissingGroupDelay)
    ));
    let station_rtk_sol = solve_rtklib(
        &station_store,
        &spp_inputs,
        rtk_epoch,
        RtklibSppOptions::default(),
    )
    .unwrap();

    json!({
        "beidouModernCount": beidou_modern.len(),
        "navicModernCount": navic_modern.len(),
        "c19State0": {
            "posHex": hex_slice(&[c19_state0.orbit.x_m, c19_state0.orbit.y_m, c19_state0.orbit.z_m]),
            "velHex": hex_slice(&c19_vel0),
            "clockHex": f64_hex(c19_state0.clock.dt_clock_total_s),
            "relHex": f64_hex(c19_state0.clock.dt_rel_s),
        },
        "c19State600": {
            "posHex": hex_slice(&[c19_state600.orbit.x_m, c19_state600.orbit.y_m, c19_state600.orbit.z_m]),
            "velHex": hex_slice(&c19_vel600),
            "clockHex": f64_hex(c19_state600.clock.dt_clock_total_s),
        },
        "c19B1cDataSHex": f64_hex(c19_b1c_data),
        "c19B1cPilotSHex": f64_hex(c19_b1c_pilot),
        "c19B1cDataMHex": f64_hex(c19_b1c_data * C_M_S),
        "c19B1cPilotMHex": f64_hex(c19_b1c_pilot * C_M_S),
        "c19ClockPoly0Hex": f64_hex(c19_state0.clock.dt_clock_poly_s),
        "c19ValidityLimitS": c19_cnv1.validity_limit_s(),
        "c19IsUsable": c19_cnv1.is_usable(),
        "c19TransmissionTimeSow": c19_cnv1.transmission_time_sow(),
        "c19DeltaAMHex": c19_cnv1.delta_a_m().map(f64_hex),
        "beidouRefAxesHex": [
            f64_hex(BeidouSatelliteType::Geo.reference_axis_m()),
            f64_hex(BeidouSatelliteType::Igso.reference_axis_m()),
            f64_hex(BeidouSatelliteType::Meo.reference_axis_m()),
        ],
        "c19IfB1cB2aOk": c19_if_b1c_b2a.is_ok(),
        "c19IfB1cPilotB3iSHex": f64_hex(c19_if_b1c_b3i),
        "legacyTryB1iMHex": f64_hex(legacy_try_b1i_m),
        "legacyTryB3iMHex": f64_hex(legacy_try_b3i_m),
        "rtRinexText": rt_text,
        "storeModernRecords": store_modern_records,
        "c19Issue": c19_issue,
        "c19ByIssuePosHex": hex_slice(&[
            c19_by_issue_state.orbit.x_m,
            c19_by_issue_state.orbit.y_m,
            c19_by_issue_state.orbit.z_m,
        ]),
        "c19ByIssueClockHex": f64_hex(c19_by_issue_state.clock.dt_clock_total_s),
        "c19SfGroupDelayLegacySHex": f64_hex(c19_sf_delay_legacy),
        "c19SfGroupDelayModernSHex": f64_hex(c19_sf_delay_modern),
        "navicState0": {
            "posHex": hex_slice(&[navic_state0.orbit.x_m, navic_state0.orbit.y_m, navic_state0.orbit.z_m]),
            "velHex": hex_slice(&navic_vel0),
            "clockHex": f64_hex(navic_state0.clock.dt_clock_total_s),
            "relHex": f64_hex(navic_state0.clock.dt_rel_s),
        },
        "navicL1DataSHex": f64_hex(navic_l1_data),
        "navicL1PilotSHex": f64_hex(navic_l1_pilot),
        "navicL5SHex": f64_hex(navic_l5),
        "tBdtHex": f64_hex(t_bdt),
        "c19PosLegacyHex": hex_slice(&pos_legacy),
        "c19PosModernHex": hex_slice(&pos_modern),
        "selectedModernUnderLegacy": selected_legacy,
        "selectedModernUnderModern": selected_modern,
        "stationSpp": {
            "tStationHex": f64_hex(t_station),
            "posHex": hex_slice(&[
                station_sol.position.x_m,
                station_sol.position.y_m,
                station_sol.position.z_m,
            ]),
            "rxClockHex": f64_hex(station_sol.rx_clock_s),
            "usedSats": station_sol.used_sats.iter().map(ToString::to_string).collect::<Vec<_>>(),
        },
        "stationRtklibSpp": {
            "posHex": hex_slice(&station_rtk_sol.position_m),
            "gpsClockHex": f64_hex(station_rtk_sol.gps_clock_s),
            "interSystemClockHex": hex_slice(&station_rtk_sol.inter_system_clock_s),
            "usedSats": station_rtk_sol
                .used_satellites
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>(),
        },
    })
}

fn gunzip_fixture(path: &Path) -> Vec<u8> {
    let out = std::process::Command::new("gzip")
        .args(["-dc", path.to_str().unwrap()])
        .output()
        .expect("run gzip -dc on fixture");
    assert!(out.status.success(), "gzip -dc failed for {}", path.display());
    out.stdout
}

fn spk_segments_section(fixtures: &Path) -> Value {
    use sidereon_core::astro::spk::SpkKernels;

    let dir = fixtures.join("spk");
    let galileo_bytes = std::fs::read(dir.join("galileo_type1.bsp")).unwrap();
    let galileo = Spk::from_bytes(&galileo_bytes).unwrap();
    let g_seg = &galileo.segments()[0];
    let g_et = 0.5 * (g_seg.start_et + g_seg.stop_et);
    let g_native = galileo.spk_state(g_seg.target, g_seg.center, g_et).unwrap();
    let g_j2000 = galileo
        .spk_state_in_frame(g_seg.target, g_seg.center, g_et, 1)
        .unwrap();

    let le_bytes = gunzip_fixture(&dir.join("segment_types.bsp.gz"));
    let be_bytes = gunzip_fixture(&dir.join("segment_types_big.bsp.gz"));
    let le = Spk::from_bytes(&le_bytes).unwrap();
    let be = Spk::from_bytes(&be_bytes).unwrap();
    let mut pool = SpkKernels::new();
    pool.push(le.clone());

    let mut samples = Vec::new();
    for seg in le.segments() {
        let et = 0.5 * (seg.start_et + seg.stop_et);
        let s_le = le.spk_state_in_frame(seg.target, seg.center, et, seg.frame).unwrap();
        let s_be = be.spk_state_in_frame(seg.target, seg.center, et, seg.frame).unwrap();
        let s_pool = pool.spk_state_in_frame(seg.target, seg.center, et, seg.frame).unwrap();
        assert_eq!(s_le.position_km.map(f64::to_bits), s_be.position_km.map(f64::to_bits));
        assert_eq!(s_le.velocity_km_s.map(f64::to_bits), s_be.velocity_km_s.map(f64::to_bits));
        assert_eq!(s_le.position_km.map(f64::to_bits), s_pool.position_km.map(f64::to_bits));
        samples.push(json!({
            "name": seg.name,
            "dataType": seg.data_type,
            "target": seg.target,
            "center": seg.center,
            "frame": seg.frame,
            "etHex": f64_hex(et),
            "posHex": hex_slice(&s_le.position_km),
            "velHex": hex_slice(&s_le.velocity_km_s),
        }));
    }

    json!({
        "galileo": {
            "target": g_seg.target,
            "center": g_seg.center,
            "nativeFrame": g_seg.frame,
            "etHex": f64_hex(g_et),
            "nativePosHex": hex_slice(&g_native.position_km),
            "nativeVelHex": hex_slice(&g_native.velocity_km_s),
            "j2000PosHex": hex_slice(&g_j2000.position_km),
            "j2000VelHex": hex_slice(&g_j2000.velocity_km_s),
        },
        "segmentTypes": samples,
    })
}

/// Two-body conversions, initial orbits and Lambert transfers.
fn two_body_section() -> Value {
    use sidereon_core::astro::anomaly::{propagate_kepler, solve_kepler};
    use sidereon_core::astro::constants::MU_EARTH;
    use sidereon_core::astro::elements::{coe2rv, rv2coe, ClassicalElements};
    use sidereon_core::astro::equinoctial::{
        coe2eq, coe2mee, eq2coe, eq2rv, mee2coe, mee2rv, rv2eq, rv2mee, RetrogradeFactor,
    };
    use sidereon_core::astro::iod::{gauss_angles, gibbs, hgibbs};
    use sidereon_core::astro::lambert::{battin, DirectionOfEnergy, DirectionOfMotion};

    let coe_hex = |coe: &ClassicalElements| {
        hex_slice(&[coe.p, coe.a, coe.ecc, coe.incl, coe.raan, coe.argp, coe.nu])
    };
    let state_hex = |(r, v): ([f64; 3], [f64; 3])| hex_slice(&[r[0], r[1], r[2], v[0], v[1], v[2]]);
    let states = [
        ("ellipse", [-6045.0, -3490.0, 2500.0], [-3.457, 6.618, 2.533]),
        ("nearCircular", [7000.0, 100.0, 200.0], [-0.12, 7.45, 1.1]),
        ("hyperbola", [8000.0, -1500.0, 900.0], [2.5, 10.5, 1.5]),
    ];
    let conversions: Vec<Value> = states
        .iter()
        .map(|&(name, r, v)| {
            let factor = RetrogradeFactor::Prograde;
            let coe = rv2coe(r, v, MU_EARTH).unwrap();
            let eq = rv2eq(r, v, MU_EARTH, factor).unwrap();
            let mee = rv2mee(r, v, MU_EARTH, factor).unwrap();
            let eq_hex = |eq: &sidereon_core::astro::equinoctial::EquinoctialElements| {
                hex_slice(&[eq.a, eq.h, eq.k, eq.p, eq.q, eq.lambda])
            };
            let mee_hex = |mee: &sidereon_core::astro::equinoctial::ModifiedEquinoctialElements| {
                hex_slice(&[mee.p, mee.f, mee.g, mee.h, mee.k, mee.l])
            };
            json!({
                "name": name, "r": r, "v": v, "mu": MU_EARTH,
                "rv2coe": coe_hex(&coe),
                "coe2rv": state_hex(coe2rv(&coe, MU_EARTH).unwrap()),
                "rv2eq": eq_hex(&eq),
                "eq2rv": state_hex(eq2rv(&eq, MU_EARTH).unwrap()),
                "coe2eq": eq_hex(&coe2eq(&coe, factor).unwrap()),
                "eq2coe": coe_hex(&eq2coe(&eq).unwrap()),
                "rv2mee": mee_hex(&mee),
                "mee2rv": state_hex(mee2rv(&mee, MU_EARTH).unwrap()),
                "coe2mee": mee_hex(&coe2mee(&coe, factor).unwrap()),
                "mee2coe": coe_hex(&mee2coe(&mee).unwrap()),
                "propagateKepler3600S": coe_hex(&propagate_kepler(&coe, MU_EARTH, 3600.0).unwrap()),
            })
        })
        .collect();

    let kepler: Vec<Value> = [(0.75, 0.3), (3.0, 0.99), (2.5, 1.0), (12.0, 1.8), (0.0, 0.0)]
        .iter()
        .map(|&(mean, ecc)| {
            let solution = solve_kepler(mean, ecc).unwrap();
            json!({
                "mean": mean, "ecc": ecc,
                "anomalyHex": f64_hex(solution.anomaly),
                "iterations": solution.iterations,
            })
        })
        .collect();

    let gibbs_r = [[0.0, 0.0, 6378.1363], [0.0, -4464.696, -5102.509], [0.0, 5740.323, 3189.068]];
    let hgibbs_r = [
        [3419.85564, 6019.82602, 2784.60022],
        [2935.91195, 6326.18324, 2660.59584],
        [2434.95202, 6597.38674, 2521.52311],
    ];
    let hgibbs_jd = [0.0, (60.0 + 16.48) / 86400.0, (120.0 + 33.04) / 86400.0];
    let velocity_hex = |(v, theta12, theta23, copa): ([f64; 3], f64, f64, f64)| {
        hex_slice(&[v[0], v[1], v[2], theta12, theta23, copa])
    };
    let decl = [18.667717, 35.664741, 36.996583].map(|x: f64| x * PI / 180.0);
    let rtasc = [0.939913, 45.025748, 67.886655].map(|x: f64| x * PI / 180.0);
    let jd = [2456159.5; 3];
    let jdf = [0.4864351851851852, 0.49199074074074073, 0.4947685185185185];
    let site = [
        [4054.881, 2748.195, 4074.237],
        [3956.224, 2888.232, 4074.364],
        [3905.073, 2956.935, 4074.43],
    ];
    let lambert_r = [[15945.34, 0.0, 0.0], [12214.83899, 10249.46731, 0.0]];
    let lambert: Vec<Value> = [
        ("short", DirectionOfMotion::Short, 4560.0),
        ("long", DirectionOfMotion::Long, 21000.0),
    ]
    .iter()
    .map(|&(label, motion, dt_s)| {
        let transfer = battin(
            &lambert_r[0],
            &lambert_r[1],
            &[0.0; 3],
            motion,
            DirectionOfEnergy::Low,
            0,
            dt_s,
        );
        json!({ "motion": label, "dtS": dt_s, "velocitiesHex": state_hex(transfer.unwrap()) })
    })
    .collect();

    json!({
        "conversions": conversions,
        "kepler": kepler,
        "gibbs": {
            "r": gibbs_r,
            "outHex": velocity_hex(gibbs(&gibbs_r[0], &gibbs_r[1], &gibbs_r[2]).unwrap()),
        },
        "herrickGibbs": {
            "r": hgibbs_r, "jd": hgibbs_jd,
            "outHex": velocity_hex(
                hgibbs(
                    &hgibbs_r[0], &hgibbs_r[1], &hgibbs_r[2],
                    hgibbs_jd[0], hgibbs_jd[1], hgibbs_jd[2],
                )
                .unwrap()
            ),
        },
        "gauss": {
            "decl": decl, "rtasc": rtasc, "jd": jd, "jdf": jdf, "site": site,
            "stateHex": state_hex(gauss_angles(&decl, &rtasc, &jd, &jdf, &site).unwrap()),
        },
        "lambert": { "r": lambert_r, "transfers": lambert },
    })
}

fn reworked_models_section(fixtures: &Path) -> Value {
    use sidereon::satellite_events::{
        sp3_orbit_events, EventEvidence, GapFitOptions, SatelliteSelection, Sp3OrbitEventOptions,
    };
    use sidereon_core::astro::anomaly::{
        eccentric_to_mean, eccentric_to_true, mean_to_eccentric, mean_to_true, true_to_eccentric,
        true_to_mean,
    };
    use sidereon_core::astro::atmosphere::{
        gtd7d, local_solar_time, nrlmsise00_with_lst, ApArray, Flags, NrlmsiseInput,
    };
    use sidereon_core::astro::constants::MU_EARTH;
    use sidereon_core::astro::math::least_squares::TrustRegionSolve;
    use sidereon_core::astro::relative::{cw_propagate, cw_stm, mean_motion_circular};
    use sidereon_core::atmosphere::ionosphere::{
        nequick_g_delay_m, nequick_g_stec_tecu, NequickGRayEval,
    };
    use sidereon_core::geometry_quality::GeometryQualityThresholds;
    use sidereon_core::orbit_determination::{OrbitFitEstimator, OrbitFitOptions};
    use sidereon_core::quality::normality::shapiro_wilk;
    use sidereon_core::rtcm::{decode_frame, Message as RtcmMessage, RtcmPolicy};

    // 1. Clohessy-Wiltshire relative motion (zero step, small step, 1-hour LEO step).
    let n = mean_motion_circular(7000.0).unwrap();
    let rel0 = CartesianState::new(0.0, [0.5, -1.25, 0.3], [1.0e-4, -2.5e-4, 5.0e-5]);
    let mut cw_cases = Vec::new();
    for dt in [0.0, 1.0, 3600.0] {
        let stm = cw_stm(n, dt).unwrap();
        let flat_stm: Vec<String> = stm.iter().flat_map(|r| r.iter()).map(|&v| f64_hex(v)).collect();
        let prop = cw_propagate(&rel0, n, dt).unwrap();
        cw_cases.push(json!({
            "dtS": dt,
            "stmHex": flat_stm,
            "posHex": hex_slice(&prop.position_array()),
            "velHex": hex_slice(&prop.velocity_array()),
        }));
    }

    // 2. Shapiro-Wilk normality test (realistic sample, tied sample, n=3 lower bound).
    let sw_samples: [(&str, Vec<f64>); 3] = [
        ("realistic10", vec![-1.2, -0.7, -0.4, -0.1, 0.05, 0.2, 0.45, 0.7, 0.95, 1.3]),
        ("tied8", vec![1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 2.0, 5.0]),
        ("bound3", vec![0.0, 0.0, 1.0]),
    ];
    let sw_cases: Vec<Value> = sw_samples
        .iter()
        .map(|(name, x)| {
            let res = shapiro_wilk(x).unwrap();
            json!({
                "name": name,
                "x": x,
                "wHex": f64_hex(res.w),
                "pValueHex": f64_hex(res.p_value),
            })
        })
        .collect();

    // 3. NeQuick-G (mid-latitude ray, polar-origin receiver ray, large-longitude ray).
    let neq_rays: [(&str, GalileoNequickCoeffs, NequickGRayEval); 3] = [
        (
            "midLat",
            GalileoNequickCoeffs {
                ai0: 63.7,
                ai1: 0.52,
                ai2: 0.001,
            },
            NequickGRayEval {
                month: 6,
                utc_hours: 12.0,
                station_lon_deg: 10.0,
                station_lat_deg: 45.0,
                station_height_m: 100.0,
                satellite_lon_deg: 35.0,
                satellite_lat_deg: 25.0,
                satellite_height_m: 20_200_000.0,
            },
        ),
        (
            "northPole",
            GalileoNequickCoeffs {
                ai0: 85.0,
                ai1: 0.4,
                ai2: 0.002,
            },
            NequickGRayEval {
                month: 6,
                utc_hours: 12.0,
                station_lon_deg: 0.0,
                station_lat_deg: 90.0,
                station_height_m: 0.0,
                satellite_lon_deg: 40.0,
                satellite_lat_deg: 55.0,
                satellite_height_m: 23_222_000.0,
            },
        ),
        (
            "largeLon",
            GalileoNequickCoeffs {
                ai0: 63.7,
                ai1: 0.52,
                ai2: 0.001,
            },
            NequickGRayEval {
                month: 6,
                utc_hours: 12.0,
                station_lon_deg: 730.0,
                station_lat_deg: 45.0,
                station_height_m: 100.0,
                satellite_lon_deg: 755.0,
                satellite_lat_deg: 25.0,
                satellite_height_m: 20_200_000.0,
            },
        ),
    ];
    let l1_hz = 1_575_420_000.0;
    let neq_cases: Vec<Value> = neq_rays
        .iter()
        .map(|(name, coeffs, ray)| {
            let stec = nequick_g_stec_tecu(coeffs, ray).unwrap();
            let delay = nequick_g_delay_m(coeffs, ray, l1_hz).unwrap();
            json!({
                "name": name,
                "eval": {
                    "ai0": coeffs.ai0, "ai1": coeffs.ai1, "ai2": coeffs.ai2,
                    "month": ray.month, "utcHours": ray.utc_hours,
                    "stationLatDeg": ray.station_lat_deg, "stationLonDeg": ray.station_lon_deg, "stationHeightM": ray.station_height_m,
                    "satelliteLatDeg": ray.satellite_lat_deg, "satelliteLonDeg": ray.satellite_lon_deg, "satelliteHeightM": ray.satellite_height_m,
                },
                "stecHex": f64_hex(stec),
                "delayL1Hex": f64_hex(delay),
            })
        })
        .collect();

    // 4. NRLMSISE-00 atmosphereDensity (400 km, 200 km helium turbopause, 110 km spline, midnight LST).
    let atmo_inputs: [(&str, f64, f64, f64, i32, i32, f64, f64, f64, f64); 4] = [
        ("thermosphere400", 40.0, -75.0, 400.0, 2024, 172, 43200.0, 150.0, 150.0, 4.0),
        ("turbopause200", 45.0, 10.0, 200.0, 2024, 172, 43200.0, 150.0, 150.0, 4.0),
        ("lower110", -30.0, 120.0, 110.0, 2024, 1, 21600.0, 120.0, 130.0, 15.0),
        ("midnightLst", 0.0, 0.0, 300.0, 2024, 180, 0.0, 180.0, 175.0, 22.0),
    ];
    let atmo_cases: Vec<Value> = atmo_inputs
        .iter()
        .map(|&(name, lat, lon, alt, year, doy, sec, f107, f107a, ap)| {
            let input = NrlmsiseInput {
                year,
                doy,
                sec,
                alt,
                g_lat: lat,
                g_long: lon,
                lst: 0.0,
                f107a,
                f107,
                ap,
                ap_array: None,
            };
            let out = nrlmsise00_with_lst(&input, None).unwrap();
            json!({
                "name": name,
                "latDeg": lat, "lonDeg": lon, "altKm": alt,
                "year": year, "doy": doy, "sec": sec,
                "f107": f107, "f107a": f107a, "ap": ap,
                "densityHex": f64_hex(out.density()),
                "temperatureHex": f64_hex(out.temperature_alt()),
            })
        })
        .collect();

    // NRLMSISE-00 at high Ap: every finite result is returned, the others are refused.
    let mut high_ap_cases = Vec::new();
    for alt in [0.0, 30.0, 50.0, 62.0, 80.0, 100.0, 200.0, 400.0] {
        for ap in [400.0, 600.0, 700.0, 1000.0, 5000.0] {
            let input = NrlmsiseInput {
                year: 2024,
                doy: 172,
                sec: 29000.0,
                alt,
                g_lat: 60.0,
                g_long: -70.0,
                lst: 0.0,
                f107a: 150.0,
                f107: 150.0,
                ap,
                ap_array: None,
            };
            let out = nrlmsise00_with_lst(&input, None).ok();
            high_ap_cases.push(json!({
                "altKm": alt, "ap": ap,
                "densityHex": out.as_ref().map(|out| f64_hex(out.density())),
                "temperatureHex": out.as_ref().map(|out| f64_hex(out.temperature_alt())),
            }));
        }
    }

    // NRLMSISE-00 with the 3-hour Ap history (gtd7d, metric output, switch 9 at -1).
    let weather = parse_space_weather(
        &std::fs::read(fixtures.join("space_weather/SW-All-20260702-trim.csv")).unwrap(),
    )
    .unwrap()
    .value;
    // 2003-10-30 12:00:00 UTC.
    let table_epoch_j2000_s = 1398.0 * 86_400.0;
    let table_sw = weather.space_weather_at(table_epoch_j2000_s).unwrap();
    let table_ap = weather.ap_array_at(table_epoch_j2000_s).unwrap();
    let quiet_ap: ApArray = [6.0, 5.0, 4.0, 7.0, 9.0, 6.0, 5.0];
    let storm_ap: ApArray = [150.0, 200.0, 180.0, 120.0, 80.0, 45.0, 20.0];
    let history_inputs: [(&str, f64, f64, f64, i32, i32, f64, f64, f64, f64, ApArray); 4] = [
        ("quiet400", 60.0, -70.0, 400.0, 2003, 172, 29000.0, 150.0, 150.0, 4.0, quiet_ap),
        ("storm400", 60.0, -70.0, 400.0, 2003, 172, 29000.0, 150.0, 150.0, 4.0, storm_ap),
        ("storm800", -45.0, 200.0, 800.0, 2003, 303, 72000.0, 270.0, 170.0, 150.0, storm_ap),
        (
            "table400", 45.0, 15.0, 400.0, 2003, 303, 43200.0, table_sw.f107, table_sw.f107a,
            table_sw.ap, table_ap,
        ),
    ];
    let mut history_switches = Flags::metric().switches;
    history_switches[9] = -1;
    let history_flags = Flags::new(history_switches);
    let history_cases: Vec<Value> = history_inputs
        .iter()
        .map(|&(name, lat, lon, alt, year, doy, sec, f107, f107a, ap, ap_array)| {
            let input = NrlmsiseInput {
                year,
                doy,
                sec,
                alt,
                g_lat: lat,
                g_long: lon,
                lst: local_solar_time(sec, lon),
                f107a,
                f107,
                ap,
                ap_array: Some(ap_array),
            };
            let out = gtd7d(&input, &history_flags).unwrap();
            let daily = nrlmsise00_with_lst(&input, None).unwrap();
            assert_ne!(out.density().to_bits(), daily.density().to_bits(), "{name}");
            json!({
                "name": name,
                "latDeg": lat, "lonDeg": lon, "altKm": alt,
                "year": year, "doy": doy, "sec": sec,
                "f107": f107, "f107a": f107a, "ap": ap,
                "apArray": ap_array,
                "densityHex": f64_hex(out.density()),
                "temperatureHex": f64_hex(out.temperature_alt()),
                "dailyDensityHex": f64_hex(daily.density()),
                "dailyTemperatureHex": f64_hex(daily.temperature_alt()),
            })
        })
        .collect();

    // 5. RTCM 1264 and IGS SSR 4076 subtype 201 VTEC evaluation (IGS SSR v1.00 §4.5.1).
    let frame_1264_hex = "d302294f090ce5730574ac8581eedb36e153fc960c39399e3fab359c56249cea6b8dd398e3c215a7c2de53a03c2238e7139fb34e03e3eb9dd5577076e26020f3d890643331d5c602ef263c59c905c531694df4baba0630ece9e80960390eccaf471b2468aad184f3be13cafb65a07fcd251068996b1593ec6fe7011f5652fedca98bb9ebd648390b7b6cdbcf6610e727f1bc91a8926189d3de26e05f17ea0ce61172870782816ad6a3a7d2bce7b5e49733152613dc95c809fb1ff246202f5fbaee3b2b0fa62ca2f0b9047dc603d0d6a856e1a1f9c5d7080749c561c43aeca73cbcd314a5db495266feb1788200efeb80862972f1381c6ae6c1f55cfe77129a9085342dd32100674f26fff743499a079323d09f14691b982ef5e923ec0866d05a1c2e14b31c34f43deb637168072d723698789c6a87e843c04dc9b8d9265a2c7dabd1b2d68f009e035ba5b30035e49f5c30238ad324daaa8520aef84dc4ed57e4402194517dcbc3e13e14803bbfe2895687523e5f969343be2037f29d55a31dab4ea68001dd27f887606d375fdd2f30f7a7e505855a488c1661c5312c6ee50fb9df21c56235f0beb117e7d3795394abebef2e06fe64728524e051b42a832d9409afde1c7f3d5cca14e2e85558d32f65a43d97ae8f200253d721fc24928461e22a489d0395b3a392579e461ca3320cce20f8f59c74289b6d975c9f8e3d2f6204d6701660babaf009bc0d61569aa374f2213e4238182d55cc0ed723060955542c3335e5088630e43a86a6379e952a3463";
    let frame_4076_hex = "d3022bfec792a957f87348488ba85dcf3eedba1236fee01322a3d640721d633c19eb5cb899aacc462aa76c13ae1f8aece73351389d4484b303323077187d3ca285976ba6ad9bc91fe7a164b4f3eab4a8383092249fdaeb1632de17a5ff4112b42f6260b60626f5d13e181612c27bce8a01e232cd850b8ed3a343c5b5dce341894572ab68014b13e80d9aa50edb6f040f714621eb380084fe67f054310941ac1b8a820b3043c7a00df81d96d1a7b5a3961085629da46c4213490782983854c65d3f69054c02cd16c11bc0b138b85d5dcbeb3f6ed6f2b8527c6e7cee98f337327143d4cadcf36381ae389ec84220835768f7a524e23ae7efc949370073c64fa8a4f1206416a1162e8739134306f65d47563acfbd39c24a79462ca11ee01b0673a4b49df7f620f4057a477a786b8fcb38224031d708867fd939a864b14bc85d3d5bb96510792f9b47b4f3c5b34b548d55377af666343f5fd365da8814a9b8020d06190d944b924445246978bb5160447ab9b4a027c4980aa70c24f3bdd113389f23de184bb3f5a72e45866f4d7dce83382bd55d690641b9cc1387aa4a4af9b9ed47cfb70ff0bc704aeb9c782c32444561bdd1f54f658d63b30e557949dd6b4deb9a1426749aad0cec5f031762b7b1521e737e59b14c01b549a8634770ce92f49ef048eef78d485e1fa584cfa6454fd195584f30d1123c0ee055c24e3968cff6506c723a3bf81adcd14c9b0f58f668b5de8604261c17a44b50ef7585dbe0621e7af3aef9f022f207f1057d613814bea0b04c59";
    let decode_hex = |s: &str| -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    };
    let decode_vtec = |hex: &str| {
        let bytes = decode_hex(hex);
        let frame = decode_frame(&bytes).unwrap();
        let (msg, _) = RtcmMessage::decode_with_policy(frame.body, RtcmPolicy::Strict).unwrap();
        match msg {
            RtcmMessage::SsrVtec(msg) => msg,
            other => panic!("expected SsrVtec, got {other:?}"),
        }
    };
    let msg_1264 = decode_vtec(frame_1264_hex);
    let msg_4076 = decode_vtec(frame_4076_hex);
    let ssr_specs: [(u16, u32, f64, [f64; 3], [f64; 3]); 14] = [
        (1264, 593125, 1_575_420_000.0, [6_370_000.0, 0.0, 0.0], [16_370_000.0, 20_000_000.0, 0.0]),
        (4076, 346815, 1_227_600_000.0, [6_370_000.0, 0.0, 0.0], [16_370_000.0, 20_000_000.0, 0.0]),
        (1264, 0, 1_176_450_000.0, [6_370_000.0, 0.0, 0.0], [16_370_000.0, 20_000_000.0, 0.0]),
        (1264, 50400, 1_176_450_000.0, [6_370_000.0, 0.0, 0.0], [16_370_000.0, 20_000_000.0, 0.0]),
        (1264, 86399, 1_176_450_000.0, [6_370_000.0, 0.0, 0.0], [16_370_000.0, 20_000_000.0, 0.0]),
        (4076, 21600, 1_575_420_000.0, [6_370_000.0, 0.0, 0.0], [16_370_000.0, 20_000_000.0, 0.0]),
        (4076, 64800, 1_575_420_000.0, [6_370_000.0, 0.0, 0.0], [16_370_000.0, 20_000_000.0, 0.0]),
        (1264, 593125, 1_575_420_000.0, [6_370_000.0, 0.0, 0.0], [26_000_000.0, 0.0, 0.0]),
        (4076, 346815, 1_227_600_000.0, [6_370_000.0, 0.0, 0.0], [26_000_000.0, 0.0, 0.0]),
        (1264, 0, 1_176_450_000.0, [6_370_000.0, 0.0, 0.0], [26_000_000.0, 0.0, 0.0]),
        (1264, 50400, 1_176_450_000.0, [6_370_000.0, 0.0, 0.0], [26_000_000.0, 0.0, 0.0]),
        (1264, 86399, 1_176_450_000.0, [6_370_000.0, 0.0, 0.0], [26_000_000.0, 0.0, 0.0]),
        (4076, 21600, 1_575_420_000.0, [6_370_000.0, 0.0, 0.0], [26_000_000.0, 0.0, 0.0]),
        (4076, 64800, 1_575_420_000.0, [6_370_000.0, 0.0, 0.0], [26_000_000.0, 0.0, 0.0]),
    ];
    let ssr_cases: Vec<Value> = ssr_specs
        .iter()
        .map(|&(msg_type, epoch, hz, rx, tx)| {
            let mut msg = if msg_type == 1264 {
                msg_1264.clone()
            } else {
                msg_4076.clone()
            };
            msg.epoch_time_s = epoch;
            let eval = msg.evaluate(rx, tx, f64::from(epoch % 86_400), hz).unwrap();
            let layers: Vec<Value> = eval
                .layers
                .iter()
                .map(|l| {
                    json!({
                        "pierceLatitudeRadHex": f64_hex(l.pierce_latitude_rad),
                        "pierceLongitudeRadHex": f64_hex(l.pierce_longitude_rad),
                        "sunFixedLongitudeRadHex": f64_hex(l.sun_fixed_longitude_rad),
                        "mappingFactorHex": f64_hex(l.mapping_factor),
                        "vtecTecuHex": f64_hex(l.vtec_tecu),
                        "stecTecuHex": f64_hex(l.stec_tecu),
                    })
                })
                .collect();
            json!({
                "type": msg_type,
                "epoch": epoch,
                "hz": hz,
                "rx": rx,
                "tx": tx,
                "stecTecuHex": f64_hex(eval.stec_tecu),
                "pseudorangeDelayMHex": f64_hex(eval.pseudorange_delay_m),
                "phaseRangeAdvanceMHex": f64_hex(eval.phase_range_advance_m),
                "layers": layers,
            })
        })
        .collect();

    // 6. SP3 satellite events GapFitOptions.fit (default EarthPhaseA vs custom two-body fit).
    let load_sp3_file = |name: &str| {
        let bytes = std::fs::read(fixtures.join("sp3").join(name)).unwrap();
        Sp3::parse(&bytes).unwrap()
    };
    let day4 = load_sp3_file("IGS0OPSFIN_20240040000_01D_15M_ORB_G03_G04_G05.SP3");
    let day5 = load_sp3_file("IGS0OPSFIN_20240050000_01D_15M_ORB_G03_G04_G05.SP3");
    let day6 = load_sp3_file("IGS0OPSFIN_20240060000_01D_15M_ORB_G03_G04_G05.SP3");
    let g03 = GnssSatelliteId::from_str("G03").unwrap();
    let mut default_gap_opts = Sp3OrbitEventOptions::default();
    default_gap_opts.satellites = SatelliteSelection::Satellites(vec![g03]);
    default_gap_opts.product_disagreement_bound_m = None;
    default_gap_opts.orbit_residual_tolerance = None;
    let default_rep = sp3_orbit_events(&[&day4, &day5, &day6], &default_gap_opts).unwrap();
    let default_rms = default_rep
        .timeline(g03)
        .unwrap()
        .events
        .iter()
        .flat_map(|e| &e.evidence)
        .find_map(|ev| match ev {
            EventEvidence::ArcFitResidual { rms_3d_m, .. } => Some(*rms_3d_m),
            _ => None,
        })
        .unwrap();

    let mut custom_fit = OrbitFitOptions::default();
    custom_fit.estimator = OrbitFitEstimator::TrustRegion;
    custom_fit.force_model = ForceModelKind::TwoBody { mu_km3_s2: MU_EARTH };
    custom_fit.integrator = IntegratorKind::Rk4;
    custom_fit.integrator_options.initial_step = 60.0;
    custom_fit.solver_options.max_nfev = 200;
    custom_fit.linear_solve = TrustRegionSolve::NalgebraLu;
    custom_fit.geometry_thresholds = GeometryQualityThresholds {
        cond_cutoff: 1.0e6,
        gdop_cutoff: 5.0,
    };
    custom_fit.min_ledger_samples = 3;
    let mut custom_gap = GapFitOptions::default();
    custom_gap.fit = custom_fit;
    let mut custom_gap_opts = default_gap_opts.clone();
    custom_gap_opts.gap_fit = Some(custom_gap);
    let custom_rep = sp3_orbit_events(&[&day4, &day5, &day6], &custom_gap_opts).unwrap();
    let custom_rms = custom_rep
        .timeline(g03)
        .unwrap()
        .events
        .iter()
        .flat_map(|e| &e.evidence)
        .find_map(|ev| match ev {
            EventEvidence::ArcFitResidual { rms_3d_m, .. } => Some(*rms_3d_m),
            _ => None,
        })
        .unwrap();

    // 7. Elliptic anomaly conversions evaluated from the published equations.
    let ecc = f64::from_bits(0x3fd9_9999_9999_999a);
    let mean_cases: Vec<Value> = [0x3ff0_0000_0000_0000_u64, 0x4000_0000_0000_0000_u64]
        .iter()
        .map(|&m_bits| {
            let m = f64::from_bits(m_bits);
            json!({
                "eccHex": f64_hex(ecc),
                "argHex": f64_hex(m),
                "outHex": [
                    f64_hex(mean_to_eccentric(m, ecc).unwrap()),
                    f64_hex(mean_to_true(m, ecc).unwrap()),
                ],
            })
        })
        .collect();
    let eccentric_cases: Vec<Value> = [0x3fe0_0000_0000_0000_u64, 0x4000_0000_0000_0000_u64]
        .iter()
        .map(|&e_bits| {
            let e0 = f64::from_bits(e_bits);
            json!({
                "eccHex": f64_hex(ecc),
                "argHex": f64_hex(e0),
                "outHex": [
                    f64_hex(eccentric_to_mean(e0, ecc).unwrap()),
                    f64_hex(eccentric_to_true(e0, ecc).unwrap()),
                ],
            })
        })
        .collect();
    let true_cases: Vec<Value> = [0x3fe0_0000_0000_0000_u64, 0x4000_0000_0000_0000_u64]
        .iter()
        .map(|&nu_bits| {
            let nu = f64::from_bits(nu_bits);
            json!({
                "eccHex": f64_hex(ecc),
                "argHex": f64_hex(nu),
                "outHex": [
                    f64_hex(true_to_eccentric(nu, ecc).unwrap()),
                    f64_hex(true_to_mean(nu, ecc).unwrap()),
                ],
            })
        })
        .collect();

    json!({
        "cw": {
            "nRadSHex": f64_hex(n),
            "cases": cw_cases,
        },
        "shapiroWilk": sw_cases,
        "nequickG": neq_cases,
        "nrlmsise00": atmo_cases,
        "nrlmsise00HighAp": high_ap_cases,
        "nrlmsise00ApHistory": {
            "tableEpochJ2000S": table_epoch_j2000_s,
            "cases": history_cases,
        },
        "ssrVtec": {
            "frames": {
                "1264": frame_1264_hex,
                "4076": frame_4076_hex,
            },
            "cases": ssr_cases,
        },
        "gapFit": {
            "defaultRmsHex": f64_hex(default_rms),
            "customTwoBodyRmsHex": f64_hex(custom_rms),
        },
        "ellipticAnomalies": {
            "mean": mean_cases,
            "eccentric": eccentric_cases,
            "trueAnomaly": true_cases,
        },
    })
}

/// NeQuick-G in both arithmetics: the direct calls and every kind of solve.
fn nequick_g_arithmetic_section(fixtures: &Path) -> Value {
    use sidereon_core::astro::time::ExactEpoch;
    use sidereon_core::atmosphere::ionosphere::{
        nequick_g_delay_m_with_arithmetic, nequick_g_stec_tecu_with_arithmetic, NequickGRayEval,
    };
    use sidereon_core::atmosphere::NequickGArithmetic;
    use sidereon_core::positioning::{
        solve, solve_spp_from_rinex_obs_exact_with_policy, solve_static, solve_with_exact_epoch,
        solve_with_exact_epoch_and_policy, solve_with_fallback, solve_with_policy,
        spp_inputs_from_rinex_obs, ExactSolveInputs, GalileoIonosphereModel,
        NequickGArithmeticSource, ReceiverSolution, RinexSppOptions, SolvePolicy, StaticEpoch,
        StaticSolveOptions,
    };
    use sidereon_core::quality::spp_robust_fde_driver;
    use sidereon_core::rinex::observations::RinexObs;
    use sidereon_core::sbas::{SbasCorrectedEphemeris, SbasCorrectionStore};
    use sidereon_core::ssr::{
        MissingCorrectionAction, SsrCorrectedEphemeris, SsrCorrectionStore, SsrFallbackPolicy,
    };
    use sidereon_core::staleness::StalenessPolicy;
    use sidereon_core::GnssSystem;

    let arithmetics = [
        ("exact", NequickGArithmetic::Exact),
        ("fast", NequickGArithmetic::Fast),
    ];
    let coefficients = GalileoNequickCoeffs {
        ai0: 63.7,
        ai1: 0.12,
        ai2: 0.004,
    };
    let ray = NequickGRayEval {
        month: 6,
        utc_hours: 12.0,
        station_lon_deg: 12.5,
        station_lat_deg: 41.9,
        station_height_m: 50.0,
        satellite_lon_deg: 40.0,
        satellite_lat_deg: 20.0,
        satellite_height_m: 23_222_000.0,
    };
    let direct: serde_json::Map<String, Value> = arithmetics
        .iter()
        .map(|(name, arithmetic)| {
            let stec = nequick_g_stec_tecu_with_arithmetic(&coefficients, &ray, *arithmetic);
            let delay =
                nequick_g_delay_m_with_arithmetic(&coefficients, &ray, 1575.42e6, *arithmetic);
            let bits = json!({
                "stecHex": f64_hex(stec.unwrap()),
                "delayL1Hex": f64_hex(delay.unwrap()),
            });
            ((*name).to_owned(), bits)
        })
        .collect();

    let mut nav = BroadcastEphemeris::from_nav(
        &std::fs::read_to_string(fixtures.join("nav/ESBC00DNK_R_20201770000_01D_MN.rnx")).unwrap(),
    )
    .unwrap();
    nav.set_selection_policy(
        sidereon_core::ephemeris::BroadcastSelectionPolicy::RtklibNearestReference,
    );
    let obs = RinexObs::parse(
        &std::fs::read_to_string(fixtures.join("obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx"))
            .unwrap(),
    )
    .unwrap();
    let sp3_bytes =
        std::fs::read(fixtures.join("sp3/COD0MGXFIN_20201770000_01D_05M_ORB.SP3")).unwrap();
    let sp3 = Sp3::parse(&sp3_bytes).unwrap();

    // The second epoch, six GPS and two Galileo satellites.
    let mut options = RinexSppOptions::default_for(&obs)
        .unwrap()
        .with_galileo_ionosphere(GalileoIonosphereModel::NequickG);
    options.troposphere_model = TroposphereModel::Rtklib;
    let assembled = spp_inputs_from_rinex_obs(&obs, &nav, &options).unwrap();
    let mut inputs = assembled[1].inputs.clone();
    let mut left = [(GnssSystem::Gps, 6), (GnssSystem::Galileo, 2)];
    inputs.observations.retain(|observation| {
        left.iter_mut().any(|(system, count)| {
            let keep = observation.satellite_id.system == *system && *count > 0;
            *count -= usize::from(keep);
            keep
        })
    });
    assert_eq!(inputs.observations.len(), 8);
    let satellites: Vec<_> = inputs.observations.iter().map(|o| o.satellite_id).collect();
    let exact_inputs = ExactSolveInputs {
        inputs: inputs.clone(),
        receive_epoch: ExactEpoch::new(inputs.t_rx_j2000_s as i64, 0).unwrap(),
    };
    let codes: BTreeMap<_, _> = inputs
        .observations
        .iter()
        .map(|o| (o.satellite_id, o.pseudorange_m))
        .collect();
    let policy = SolvePolicy::default();
    let doppler = DopplerVelocityOptions::default()
        .with_earth_rotation(DopplerEarthRotation::RangeDerivative);

    let row = |solution: &ReceiverSolution| {
        json!({
            "positionHex": hex_slice(&solution.position.as_array()),
            "clockHex": f64_hex(solution.rx_clock_s),
            "variancesHex": hex_slice(&solution.pseudorange_variances_m2),
        })
    };
    let solves = arithmetics.map(|(name, arithmetic)| {
        let nav_source = NequickGArithmeticSource::new(&nav, arithmetic);
        let sp3_source = NequickGArithmeticSource::new(&sp3, arithmetic);
        let place = |source: &dyn PosEph| {
            let placement = SppPlacementOptions::new(&codes);
            solve_with_placement_pseudoranges(source, &inputs, placement, true).unwrap()
        };
        let fde = |source: &dyn PosEph| {
            fde_spp(source, &inputs, true, &FdeSppOptions::default())
                .unwrap()
                .solution
        };
        let robust = spp_robust_fde_driver(
            &sp3_source,
            &inputs,
            true,
            Default::default(),
            &FdeSppOptions::default(),
        )
        .unwrap()
        .solution;
        let fallback = |precise: &[Sp3]| {
            let stale = StalenessPolicy::default();
            solve_with_fallback(precise, &nav_source, &inputs, stale, true)
                .unwrap()
                .solution
        };
        let ssr_store = SsrCorrectionStore::new();
        let ssr = SsrCorrectedEphemeris::new(&nav, &ssr_store).with_fallback(SsrFallbackPolicy {
            on_missing_correction: MissingCorrectionAction::FallBackToBroadcast,
            ..Default::default()
        });
        let sbas_store = SbasCorrectionStore::new();
        let sbas = SbasCorrectedEphemeris::new(&nav, &sbas_store, "S29".parse().unwrap());
        let static_solution = solve_static(
            &sp3_source,
            &[StaticEpoch::from_solve_inputs(inputs.clone())],
            StaticSolveOptions::from_solve_inputs(&inputs, true),
        )
        .unwrap();
        let rinex = solve_spp_from_rinex_obs_exact_with_policy(
            &nav,
            &obs,
            &options
                .clone()
                .with_satellites(satellites.iter().copied())
                .with_galileo_ionosphere(match arithmetic {
                    NequickGArithmetic::Fast => GalileoIonosphereModel::NequickGFast,
                    _ => GalileoIonosphereModel::NequickG,
                }),
            true,
            policy,
        )
        .unwrap();
        let bits = json!({
            "broadcast": row(&solve(&nav_source, &inputs, true).unwrap()),
            "broadcastExactEpoch": row(
                &solve_with_exact_epoch(&nav_source, &exact_inputs, true).unwrap()
            ),
            "sp3": row(&solve_with_policy(&sp3_source, &inputs, true, policy).unwrap()),
            "sp3ExactEpoch": row(
                &solve_with_exact_epoch_and_policy(&sp3_source, &exact_inputs, true, policy)
                    .unwrap()
            ),
            "ssrExactEpoch": row(
                &solve_with_exact_epoch_and_policy(
                    &NequickGArithmeticSource::new(&ssr, arithmetic),
                    &exact_inputs,
                    true,
                    policy,
                )
                .unwrap()
            ),
            "sbas": row(
                &solve_with_policy(
                    &NequickGArithmeticSource::new(&sbas, arithmetic),
                    &inputs,
                    true,
                    policy,
                )
                .unwrap()
            ),
            "sp3Placement": row(&place(&sp3_source)),
            "broadcastPlacement": row(&place(&nav_source)),
            "sp3Doppler": row(
                &solve_with_doppler_velocity_with_options(
                    &sp3_source, &inputs, &[], true, doppler,
                )
                .unwrap()
                .receiver
            ),
            "broadcastDoppler": row(
                &solve_with_doppler_velocity_with_options(
                    &nav_source, &inputs, &[], true, doppler,
                )
                .unwrap()
                .receiver
            ),
            "sp3Fde": row(&fde(&sp3_source)),
            "broadcastFde": row(&fde(&nav_source)),
            "sp3RobustFde": row(&robust),
            "fallbackPrecise": row(&fallback(std::slice::from_ref(&sp3))),
            "fallbackBroadcast": row(&fallback(&[])),
            "static": {
                "positionHex": hex_slice(&static_solution.position.as_array()),
                "baseWeightsHex": static_solution
                    .residuals_m
                    .iter()
                    .map(|residual| f64_hex(residual.base_weight))
                    .collect::<Vec<_>>(),
            },
            "rinex": row(rinex[1].solution.as_ref().unwrap()),
        });
        (name.to_owned(), bits)
    });
    json!({
        "satellites": satellites.iter().map(ToString::to_string).collect::<Vec<_>>(),
        "direct": direct,
        "solves": solves.into_iter().collect::<serde_json::Map<_, _>>(),
    })
}

fn main() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../fixtures");
    let doc = json!({
        "ionexBatchHeight": ionex_batch_height_section(&fixtures),
        "terrainHorizon": terrain_horizon_section(&fixtures),
        "geoid": geoid_section(&fixtures),
        "geodesic": geodesic_section(),
        "plateMotion": plate_motion_section(),
        "nmea": nmea_section(&fixtures),
        "gnssAlmanac": gnss_almanac_section(&fixtures),
        "igsErp": igs_erp_section(&fixtures),
        "eopData": eop_and_data_section(&fixtures),
        "astro": astro_section(&fixtures),
        "navIlsLsq": nav_ils_lsq_section(&fixtures),
        "extendedSurface": extended_surface_section(&fixtures),
        "optionContracts": option_contracts_section(&fixtures),
        "passesExact": passes_exact_section(&fixtures),
        "covarianceFrame": covariance_frame_section(&fixtures),
        "timeFormats": time_formats_section(),
        "batchMedia": batch_media_section(&fixtures),
        "bodyFrames": body_frames_section(&fixtures),
        "modernNav": modern_nav_section(&fixtures),
        "spkSegments": spk_segments_section(&fixtures),
        "reworkedModels": reworked_models_section(&fixtures),
        "twoBody": two_body_section(),
        "nequickGArithmetic": nequick_g_arithmetic_section(&fixtures),
    });
    println!("{}", serde_json::to_string_pretty(&doc).unwrap());
}
