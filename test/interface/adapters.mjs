// One adapter for each call of the shared cases, written with the public
// interface of the package. The names and units of the inputs and results are
// those that CALLS.md of the engine gives them.
import * as s from "@neilberkman/sidereon";
import { geometry } from "./geometry.mjs";
import { messages } from "./messages.mjs";
import {
  Refusal,
  SCALES,
  SYSTEMS,
  gpsTime,
  calendar,
  groundStation,
  instant,
  j2000,
  noParameter,
  only,
  rename,
  rowsOf,
  secondsIn,
  utcMicroseconds,
  vector,
  word,
} from "./support.mjs";

// ---- positioning ----------------------------------------------------------------

const weather = {
  pressure_hpa: "pressureHpa",
  temperature_k: "temperatureK",
  relative_humidity: "relativeHumidity",
};
const robust = {
  huber_k: "huberK",
  scale_floor_m: "scaleFloorM",
  max_outer: "maxOuter",
  outer_tol_m: "outerTolM",
};
const SOLUTION_OPTIONS = {
  weather: (value) => ["met", rename(value, weather)],
  robust: (value) => ["robust", rename(value, robust)],
  troposphere_model: word("troposphereModel", {
    rtklib: "rtklib",
    saastamoinen_niell: "saastamoinenNiell",
  }),
  initial_position_m: (value) => ["initialGuess", [...value, 0]],
};
const LETTERS = {
  GPS: "G",
  GLONASS: "R",
  Galileo: "E",
  BeiDou: "C",
  QZSS: "J",
  NavIC: "I",
  SBAS: "S",
};
const IONOSPHERE_MODELS = {
  gpsKlobuchar: "gps_klobuchar",
  beidouKlobuchar: "beidou_klobuchar",
  nequickG: "nequick_g",
  qzssWideAreaKlobuchar: "qzss_wide_area_klobuchar",
  qzssJapanAreaKlobuchar: "qzss_japan_area_klobuchar",
  navicKlobuchar: "navic_klobuchar",
  sbasGrid: "sbas_grid",
};
const LIMITS = { max_pdop: "maxPdop", max_gdop: "maxGdop" };
const RINEX_OPTIONS = {
  ...SOLUTION_OPTIONS,
  satellites: "satellites",
  galileo_ionosphere: word("galileoIonosphere", {
    broadcast: "broadcast",
    gps_klobuchar: "gpsKlobuchar",
    nequick_g: "nequickG",
  }),
};
const ROW_OPTIONS = {
  ...SOLUTION_OPTIONS,
  ...LIMITS,
  klobuchar: "klobuchar",
  beidou_klobuchar: "beidouKlobuchar",
  galileo_nequick: "galileoNequick",
  galileo_ionosphere: word("galileoNequick", { gps_klobuchar: "gpsKlobuchar" }),
  glonass_channels: (rows) => ["glonassChannels", rows.map(({ slot, channel }) => [slot, channel])],
};

/** The options of a solve under the names of the package. */
function solveOptions(options, names) {
  const { ionosphere, troposphere, ...others } = options;
  const corrections = {};
  if (ionosphere !== undefined) corrections.ionosphere = ionosphere;
  if (troposphere !== undefined) corrections.troposphere = troposphere;
  const renamed = rename(others, names);
  return Object.keys(corrections).length > 0 ? { ...renamed, corrections } : renamed;
}

function solution(solved) {
  const [latitude, longitude, height] = solved.geodetic ?? [];
  const { converged, ionosphereApplied, troposphereApplied, ionosphereModels } = solved.metadata;
  return {
    position_m: solved.positionM,
    clock_s: solved.rxClockS,
    latitude_longitude_rad: [latitude, longitude],
    height_m: height,
    used_satellites: solved.usedSats,
    rejected_satellites: solved.rejectedSats.map((row) => row.satelliteId),
    residuals_m: solved.residualsM,
    residual_rms_m: solved.residualRmsM,
    gdop: solved.dop?.gdop ?? null,
    pdop: solved.dop?.pdop ?? null,
    converged,
    ionosphere_applied: ionosphereApplied,
    troposphere_applied: troposphereApplied,
    ionosphere_models: Object.fromEntries(
      ionosphereModels.map(({ system, model }) => [LETTERS[system], IONOSPHERE_MODELS[model]]),
    ),
    redundancy: solved.redundancy,
  };
}

function rinexInputs(input, options, file) {
  only(input, "observations", "navigation", "epoch_index");
  const { observations, navigation, epoch_index: index } = input;
  const { max_pdop, max_gdop, ...others } = options;
  const limits = {};
  if (max_pdop !== undefined) limits.maxPdop = max_pdop;
  if (max_gdop !== undefined) limits.maxGdop = max_gdop;
  const files = [file(observations), file(navigation)];
  return {
    index,
    observations: s.parseRinexObs(files[0]),
    navigation: s.parseRinexNav(files[1]),
    options: solveOptions(others, RINEX_OPTIONS),
    limits,
  };
}

const noEpoch = (index) => new Refusal("not_found", undefined, `no solution at epoch ${index}`);

function solveRinex(input, options, file) {
  const call = rinexInputs(input, options, file);
  const batch = s.solveSppFromRinexObs(
    call.navigation,
    call.observations,
    call.options,
    call.limits,
  );
  for (let row = 0; row < batch.count; row += 1) {
    if (batch.epochIndex(row) !== call.index) continue;
    if (batch.isOk(row)) return solution(batch.solution(row));
    const detail = batch.error(row);
    throw new Refusal(...kindOfDetail(detail), JSON.stringify(detail));
  }
  throw noEpoch(call.index);
}

function solveAssembled(input, options, file) {
  const call = rinexInputs(input, options, file);
  const rows = s.sppInputsFromRinexObs(call.navigation, call.observations, call.options);
  const row = rows.find((candidate) => candidate.epochIndex === call.index);
  if (row === undefined) throw noEpoch(call.index);
  return solution(call.navigation.solveBroadcast({ ...row, ...call.limits }));
}

function rowRequest(input, options, names) {
  only(input, "navigation", "time", "observations");
  const [, , , hour, minute] = input.time.civil;
  return {
    observations: input.observations.map((row) =>
      rename(row, { satellite: "satelliteId", pseudorange_m: "pseudorangeM" }),
    ),
    tRxJ2000S: gpsTime(input.time),
    tRxSecondOfDayS: hour * 3600 + minute * 60 + input.time.second,
    dayOfYear: s.dayOfYear(...input.time.civil, input.time.second),
    ...solveOptions(options, names),
  };
}

function solveRows(input, options, file) {
  const request = rowRequest(input, options, ROW_OPTIONS);
  return solution(s.parseRinexNav(file(input.navigation)).solveBroadcast(request));
}

function excludeRows(input, options, file) {
  const request = rowRequest(input, options, {
    ...ROW_OPTIONS,
    p_fa: "pFa",
    max_exclusions: "maxExclusions",
    max_exclusion_rms_m: "maxExclusionRmsM",
  });
  const result = s.parseRinexNav(file(input.navigation)).fde(request);
  return {
    ...solution(result.solution),
    excluded_satellites: result.excluded,
    fault_detected: result.raim.faultDetected,
  };
}

function solveStatic(input, options, file) {
  only(input, "navigation", "epochs");
  const { navigation, epochs } = input;
  const shared = solveOptions(options, ROW_OPTIONS);
  const requests = epochs.map((epoch) => ({ ...rowRequest(epoch, {}, ROW_OPTIONS), ...shared }));
  const solved = s.solveStatic(s.parseRinexNav(file(navigation)), requests);
  return {
    position_m: solved.positionM,
    clocks_s: solved.perEpochClocks.map((clock) => clock.clockS),
    used_satellites: solved.usedSats,
  };
}

function solveDoppler(input, options, file) {
  only(input, "navigation", "time", "receiver_position_m", "observations");
  const solved = s.solveDopplerVelocity(
    s.parseRinexNav(file(input.navigation)),
    input.observations.map((row) =>
      rename(row, {
        satellite: "satelliteId",
        doppler_hz: "dopplerHz",
        carrier_hz: "carrierHz",
        satellite_clock_drift_s_s: "satClockDriftSS",
      }),
    ),
    vector(input.receiver_position_m),
    gpsTime(input.time),
    rename(options, { light_time: "lightTime", sagnac: "sagnac" }),
  );
  return {
    velocity_m_s: solved.velocityMS,
    speed_m_s: solved.speedMS,
    clock_drift_s_s: solved.clockDriftSS,
    used_satellites: solved.usedSats,
    residuals_m_s: solved.residualsMS,
  };
}

function pseudoranges(input, { signals, ...options }, file) {
  only(input, "observations", "epoch_index");
  only(options);
  const observations = s.parseRinexObs(file(input.observations));
  const index = input.epoch_index;
  const policy =
    signals &&
    Object.entries(signals).reduce(
      (chosen, [letter, codes]) => chosen.withSystem(SYSTEMS[letter], codes),
      s.SignalPolicy.defaultFor(observations.header.version),
    );
  const series = observations.pseudoranges(index, policy);
  return { satellites: series.satellites, pseudoranges_m: series.rangesM };
}

function rangeRate(input) {
  only(input, "doppler_hz", "carrier_hz");
  return { range_rate_m_s: s.dopplerToRangeRate(input.doppler_hz, input.carrier_hz) };
}

function checkIntegrity(input, options) {
  const result = s.raim(
    rename(input, {
      satellites: "usedSats",
      residuals_m: "residualsM",
      variances_m2: "variancesM2",
    }),
    rename(options, {
      p_fa: "pFa",
      weights: "weightsMode",
      satellite_weights: "weights",
      system_count: "nSystems",
    }),
  );
  return {
    fault_detected: result.faultDetected,
    test_statistic: result.testStatistic,
    threshold: result.threshold,
    degrees_of_freedom: result.dof,
    testable: result.testable,
    worst_satellite: result.worstSat,
  };
}

function chiSquareQuantile(input) {
  only(input, "probability", "degrees_of_freedom");
  return { quantile: s.chi2Inv(input.probability, input.degrees_of_freedom) };
}

function checkSolution(input, options) {
  const values = rename(input, {
    position_m: "positionM",
    residuals_m: "residualsM",
    pdop: "pdop",
    gdop: "singleClockGdop",
  });
  s.validateSolutionValues(values, rename(options, LIMITS));
  return { accepted: true };
}

// ---- products -------------------------------------------------------------------

function hasRecord(sp3, name, index) {
  try {
    sp3.state(name, index).free();
    return true;
  } catch (error) {
    if (/has no record at epoch/.test(error.message)) return false;
    throw error;
  }
}

/** The satellites that have a position at any epoch, sorted. */
const withPositions = (sp3) =>
  sp3.satellites
    .filter((name) =>
      Array.from({ length: sp3.epochCount }, (_, index) => index).some((index) =>
        hasRecord(sp3, name, index),
      ),
    )
    .sort();

function readSp3(input, _options, file) {
  only(input, "product");
  const sp3 = s.loadSp3(file(input.product));
  const { timeScale, coordinateSystem, agency, epochIntervalS } = sp3.header;
  return {
    epoch_count: sp3.epochCount,
    satellites: withPositions(sp3),
    time_scale: timeScale.toUpperCase(),
    coordinate_system: coordinateSystem,
    agency,
    epoch_interval_s: epochIntervalS,
    skipped_records: sp3.skippedRecords,
  };
}

const state = ({ positionM, clockS }) => ({ position_m: positionM, clock_s: clockS ?? null });

function sp3Position(input, _options, file) {
  only(input, "product", "satellite", "time");
  const sp3 = s.loadSp3(file(input.product));
  if (sp3.queryTimeScale !== SCALES[input.time.scale]) {
    throw new Error(`the product is not in ${input.time.scale}`);
  }
  const query = s.ExactEpochQuery.fromBinaryJ2000Seconds(j2000(input.time));
  return state(sp3.stateAtExactQuery(input.satellite, query));
}

function mergeProducts(input, options, file) {
  only(input, "products", "sample");
  const { satellite, epoch_index: index } = input.sample ?? {};
  const { sp3, report } = s.mergeSp3(
    input.products.map((product) => s.loadSp3(file(product))),
    rename(options, {
      position_tolerance_m: "positionToleranceM",
      clock_tolerance_s: "clockToleranceS",
      min_agree: "minAgree",
      clock_min_common: "clockMinCommon",
      combine: "combine",
      precedence_scope: "precedenceScope",
      outlier_reject: (value) => [
        "outlierReject",
        rename(value, {
          position_tolerance_m: "positionToleranceM",
          clock_tolerance_s: "clockToleranceS",
        }),
      ],
      target_epoch_interval_s: "targetEpochIntervalS",
      systems: "systems",
    }),
  );
  return {
    epoch_count: sp3.epochCount,
    satellites: withPositions(sp3),
    single_source_count: report.singleSourceCount,
    quarantined_count: report.quarantinedCount,
    position_outlier_count: report.positionOutlierCount,
    clock_outlier_count: report.clockOutlierCount,
    ...(input.sample === undefined ? {} : state(sp3.state(satellite, index))),
  };
}

function clockValue(input, _options, file) {
  only(input, "product", "satellite", "time");
  const clocks = s.parseRinexClock(file(input.product));
  if (clocks.timeScale !== SCALES[input.time.scale]) {
    throw new Error(`the product is not in ${input.time.scale}`);
  }
  const epoch = new s.ClockEpoch(...calendar(input.time, input.time.scale));
  const value = clocks.clockS(input.satellite, epoch);
  if (value === undefined) throw new Refusal("not_found", undefined, "no clock value");
  return { clock_s: value };
}

const coefficients = (set) => (set === undefined ? null : { alpha: set.alpha, beta: set.beta });

function readBroadcast(input, _options, file) {
  only(input, "navigation");
  const store = s.parseRinexNav(file(input.navigation));
  const { gps, beidou, galileoNequick } = store.ionoCorrections;
  return {
    record_count: store.recordCount,
    glonass_record_count: store.glonassRecordCount,
    leap_seconds: store.leapSeconds ?? null,
    gps_klobuchar: coefficients(gps),
    beidou_klobuchar: coefficients(beidou),
    galileo_nequick: galileoNequick ?? null,
    glonass_channels: Object.entries(store.glonassFrequencyChannels)
      .map(([slot, channel]) => ({ slot: Number(slot), channel }))
      .sort((a, b) => a.slot - b.slot),
  };
}

function broadcastPosition(input, _options, file) {
  only(input, "navigation", "satellite", "time");
  const store = s.parseRinexNav(file(input.navigation));
  const found = store.evaluate(input.satellite, gpsTime(input.time));
  if (found === undefined) {
    throw new Refusal("not_found", undefined, `no record for ${input.satellite}`);
  }
  return { position_m: found.positionM, clock_s: found.clockS };
}

function bias(found) {
  if (found.status === "available") return found.value;
  if (found.status === "absent") throw new Refusal("not_found", undefined, "no bias");
  if (found.status === "unsupportedScale") {
    throw new Refusal("invalid_input", "time_scale", "another scale than that of the product");
  }
  throw new Refusal("no_solution", undefined, found.status);
}

/** The time and the stated scale of a bias lookup. */
function biasTime({ time }, options) {
  only(time, "civil", "second");
  only(options, "time_scale");
  return [j2000(time), options.time_scale?.toLowerCase()];
}

function codeOsb(input, options, file) {
  only(input, "product", "satellite", "observable", "time");
  const set = s.loadBiasSinex(file(input.product));
  const time = biasTime(input, options);
  return { bias_s: bias(set.codeOsbSeconds(input.satellite, input.observable, ...time)) };
}

function codeDcb(input, options, file) {
  only(input, "product", "pair", "year", "month", "satellite", "observables", "time");
  const { satellite, observables } = input;
  const time = biasTime(input, options);
  const read = {};
  if (input.pair !== undefined) [read.obs1, read.obs2] = input.pair;
  if (input.year !== undefined) read.year = input.year;
  if (input.month !== undefined) read.month = input.month;
  const set = s.loadCodeDcb(file(input.product), read);
  return {
    bias_s: bias(set.codeDsbSeconds(satellite, ...observables, ...time)),
    record_count: set.records.length,
  };
}

function phaseOsb(input, options, file) {
  only(input, "product", "satellite", "observable", "time", "carrier_hz");
  const set = s.loadBiasSinex(file(input.product));
  const time = biasTime(input, options);
  const { satellite, observable, carrier_hz: carrier } = input;
  return { bias_cycles: bias(set.phaseOsbCycles(satellite, observable, ...time, carrier)) };
}

function klobuchar(input) {
  only(
    input,
    ...["alpha", "beta", "latitude_deg", "longitude_deg", "azimuth_deg", "elevation_deg"],
    ...["gps_seconds", "frequency_hz"],
  );
  return {
    delay_m: s.klobucharDelay(
      vector(input.alpha),
      vector(input.beta),
      input.latitude_deg,
      input.longitude_deg,
      input.azimuth_deg,
      input.elevation_deg,
      input.gps_seconds,
      input.frequency_hz,
    ),
  };
}

function nequick(input) {
  only(
    input,
    ...["coefficients", "latitude_deg", "longitude_deg", "azimuth_deg", "elevation_deg"],
    ...["time", "frequency_hz"],
  );
  only(input.time, "scale", "civil", "second");
  return {
    delay_m: s.galileoNequickDelay(
      ...input.coefficients,
      input.latitude_deg,
      input.longitude_deg,
      input.azimuth_deg,
      input.elevation_deg,
      ...input.time.civil,
      input.time.second,
      SCALES[input.time.scale],
      input.frequency_hz,
    ),
  };
}

function ionexDelay(input, options, file) {
  only(
    input,
    ...["product", "latitude_deg", "longitude_deg", "azimuth_deg", "elevation_deg"],
    ...["time", "frequency_hz"],
  );
  only(options, "coverage");
  const found = s
    .loadIonex(file(input.product))
    .slantDelayWithPolicy(
      input.latitude_deg,
      input.longitude_deg,
      input.azimuth_deg,
      input.elevation_deg,
      secondsIn(input.time, "UTC"),
      input.frequency_hz,
      ...(options.coverage === undefined ? [] : [{ coverage: options.coverage }]),
    );
  return { delay_m: found.delayM };
}

const surface = (input) => ({
  pressureHpa: input.pressure_hpa,
  temperatureK: input.temperature_k,
  relativeHumidity: input.relative_humidity,
});
const SURFACE = ["latitude_deg", "longitude_deg", "height_m", ...Object.keys(weather)];

function zenithDelay(input) {
  only(input, ...SURFACE);
  noParameter(input, "longitude_deg");
  const delay = s.tropoZenithDelay(input.latitude_deg, input.height_m, surface(input));
  return { dry_m: delay.dryM, wet_m: delay.wetM };
}

function tropoDelay(input) {
  only(input, ...SURFACE, "elevation_deg", "time");
  const { jdWhole, fraction } = instant(input.time);
  return {
    delay_m: s.tropoSlantDelay(
      input.elevation_deg,
      input.latitude_deg,
      input.longitude_deg,
      input.height_m,
      surface(input),
      jdWhole,
      fraction,
    ),
  };
}

// ---- orbits -----------------------------------------------------------------------

function satellite(input, options) {
  only(options, "mode");
  return new s.Tle(...input.tle, options.mode);
}

function propagateTle(input, options) {
  only(input, "tle", "time");
  const epochs = BigInt64Array.of(utcMicroseconds(input.time));
  const { positionKm, velocityKmS } = satellite(input, options).propagate(epochs);
  return { position_km: positionKm, velocity_km_s: velocityKmS };
}

function propagateMinutes(input, options) {
  only(input, "tle", "minutes_since_epoch");
  const minutes = Float64Array.of(input.minutes_since_epoch);
  const { positionKm, velocityKmS } = satellite(input, options).propagateMinutes(minutes);
  return { position_km: positionKm, velocity_km_s: velocityKmS };
}

function lookAngle(input, options) {
  only(input, "tle", "station", "time");
  const epochs = BigInt64Array.of(utcMicroseconds(input.time));
  const angles = satellite(input, options).lookAngles(groundStation(input.station), epochs);
  return {
    azimuth_deg: angles.azimuthDeg[0],
    elevation_deg: angles.elevationDeg[0],
    range_km: angles.rangeKm[0],
  };
}

const PASS_OPTIONS = ["elevation_mask_deg", "step_s", "time_tolerance_s"];

/** The arguments of a pass search from the station on. */
function passSearch(input, options) {
  only(options, ...PASS_OPTIONS);
  const window = [utcMicroseconds(input.start), utcMicroseconds(input.end)];
  return [groundStation(input.station), ...window, ...PASS_OPTIONS.map((name) => options[name])];
}

const passes = (found) => ({
  count: found.length,
  rise_unix_us: found.map((pass) => pass.aosUnixUs),
  culmination_unix_us: found.map((pass) => pass.culminationUnixUs),
  set_unix_us: found.map((pass) => pass.losUnixUs),
  max_elevation_deg: found.map((pass) => pass.maxElevationDeg),
});

function findPasses(input, options) {
  only(input, "tle", "station", "start", "end");
  const { mode, ...search } = options;
  const tle = satellite(input, mode === undefined ? {} : { mode });
  return passes(tle.findPasses(...passSearch(input, search)));
}

const DAY_US = 86_400_000_000n;

/** The split Julian date of microseconds since 1970: a midnight and the fraction of its day. */
const julianDate = (unixUs) => {
  const inDay = ((unixUs % DAY_US) + DAY_US) % DAY_US;
  return [2440587.5 + Number((unixUs - inDay) / DAY_US), Number(inDay) / Number(DAY_US)];
};

function findPassesOfElements(input, options) {
  only(input, "elements", "station", "start", "end");
  const elements = rename(input.elements, {
    epoch: (time) => ["epoch", julianDate(utcMicroseconds(time))],
    bstar: "bstar",
    eccentricity: "eccentricity",
    inclination_deg: "inclinationDeg",
    right_ascension_deg: "rightAscensionDeg",
    argument_of_perigee_deg: "argumentOfPerigeeDeg",
    mean_anomaly_deg: "meanAnomalyDeg",
    mean_motion_rev_per_day: "meanMotionRevPerDay",
  });
  const found = s.findExactPasses(elements, ...passSearch(input, options));
  return passes(found.map((pass) => pass.toUtcPass()));
}

function findSeasons(input, options) {
  only(input, "start", "end");
  only(options, "step_s", "time_tolerance_s");
  const window = [utcMicroseconds(input.start), utcMicroseconds(input.end)];
  const found = s.seasons(...window, options.step_s, options.time_tolerance_s);
  return {
    kinds: found.map(({ kind }) => kind.replace(/[A-Z]/g, (letter) => `_${letter.toLowerCase()}`)),
    times_unix_us: found.map(({ timeUnixUs }) => timeUnixUs),
  };
}

const FORCE = { force_model: "forceModel", mu_km3_s2: "muKm3S2" };
const STATE = {
  epoch_tdb_j2000_s: "epochS",
  position_km: "positionKm",
  velocity_km_s: "velocityKmS",
  times_tdb_j2000_s: "timesS",
};

function propagateState(input, options) {
  const states = s.propagateState({ ...rename(input, STATE), ...rename(options, FORCE) });
  return {
    positions_km: rowsOf(states.positionKm, 3),
    velocities_km_s: rowsOf(states.velocityKmS, 3),
  };
}

function propagateCovariance(input, options) {
  const result = s.propagateCovariance({
    ...rename(input, {
      ...STATE,
      covariance: (rows) => ["covariance", rows.flat()],
      covariance_frame: "covarianceFrame",
    }),
    ...rename(options, {
      ...FORCE,
      process_noise_km2_s3: (noise) => [
        "processNoise",
        rename(noise, {
          radial: "qRadialKm2S3",
          transverse: "qTransverseKm2S3",
          normal: "qNormalKm2S3",
        }),
      ],
      output_frame: "outputFrame",
    }),
  });
  return {
    last_covariance: rowsOf(result.covariance.slice(-36), 6),
    last_position_km: result.positionKm.slice(-3),
  };
}

/**
 * The adapter of each call. The calls without one have no counterpart in the package; each of
 * their cases is listed in interface/case-exceptions.tsv.
 */
export const adapters = {
  ...geometry,
  ...messages,
  "spp.solve_rinex": solveRinex,
  "spp.solve_assembled": solveAssembled,
  "spp.solve_rows": solveRows,
  "fde.solve_rows": excludeRows,
  "static.solve": solveStatic,
  "velocity.solve_doppler": solveDoppler,
  "velocity.doppler_to_range_rate": rangeRate,
  "raim.check": checkIntegrity,
  "raim.chi2_inv": chiSquareQuantile,
  "quality.check_solution": checkSolution,
  "almanac.seasons": findSeasons,
  "rinex_obs.pseudoranges": pseudoranges,
  "rinex_clock.value": clockValue,
  "sp3.read": readSp3,
  "sp3.position": sp3Position,
  "sp3.merge": mergeProducts,
  "broadcast.read": readBroadcast,
  "broadcast.position": broadcastPosition,
  "bias.code_osb": codeOsb,
  "bias.code_dcb": codeDcb,
  "bias.phase_osb": phaseOsb,
  "ionex.slant_delay": ionexDelay,
  "troposphere.zenith_delay": zenithDelay,
  "troposphere.slant_delay": tropoDelay,
  "ionosphere.klobuchar_delay": klobuchar,
  "ionosphere.galileo_nequick_delay": nequick,
  "sgp4.propagate": propagateTle,
  "sgp4.propagate_minutes": propagateMinutes,
  "passes.look_angle": lookAngle,
  "passes.find": findPasses,
  "passes.find_elements": findPassesOfElements,
  "propagation.state": propagateState,
  "propagation.covariance": propagateCovariance,
};

// ---- refusals ---------------------------------------------------------------------

/** Names of the package for inputs whose name in the cases is not its snake case. */
const FIELDS = {
  altitudeM: "altitude_m",
  coarse_step_seconds: "step_s",
  stepSeconds: "step_s",
  timeToleranceSeconds: "time_tolerance_s",
  timeToleranceS: "time_tolerance_s",
  startUnixUs: "start",
  endUnixUs: "end",
  epochS: "epoch_tdb_j2000_s",
  timesS: "times_tdb_j2000_s",
  "processNoise.qRadialKm2S3": "radial",
  "processNoise.qTransverseKm2S3": "transverse",
  "processNoise.qNormalKm2S3": "normal",
  obs1: "pair",
  obs2: "pair",
  carrier: "carrier_hz",
  timeScale: "scale",
  "met.relativeHumidity": "relative_humidity",
  q_radial_km2_s3: "radial",
  variancesM2: "variances_m2",
  gcrs_position_km: "position_km",
  "civil datetime": "time",
  codes: "signals",
  "outlierReject.clockToleranceS": "clock_tolerance_s",
  tow_s: "time_of_week_s",
  latDeg: "latitude_deg",
  lonDeg: "longitude_deg",
};

/** Engine texts without a detail, and what they refuse. */
const TEXTS = [
  [/^unknown satellite/, ["not_found", undefined]],
  [/^epoch out of range/, ["not_found", undefined]],
  [/^epoch index \d+ out of range/, ["not_found", undefined]],
  [/ has no record at epoch /, ["not_found", undefined]],
  [/^(?:SP3 parse failed: )?parse error: /, ["parse", undefined]],
  [/^no END OF HEADER line/, ["parse", undefined]],
  [/^encounter frame is undefined/, ["no_solution", undefined]],
  [/^at least four geometry rows are required/, ["no_solution", undefined]],
  [/^invalid DOP input los:/, ["invalid_input", "lines_of_sight"]],
  [/^invalid geodesic input lat1_deg:/, ["invalid_input", "latitude_1_deg"]],
  [/^mergeSp3 requires at least one SP3 product/, ["invalid_input", "products"]],
  [/^invalid input coordinate: out of range/, ["invalid_input", undefined]],
  [/^chief: /, ["invalid_input", "chief"]],
  [/merge systems filter/, ["invalid_input", "systems"]],
  [
    /merge outlier_reject applies only to precedence combination/,
    ["invalid_input", "outlier_reject"],
  ],
];

const fieldName = (name) =>
  FIELDS[name] ??
  name.replace(/^element\./, "").replace(/[A-Z]/g, (letter) => `_${letter.toLowerCase()}`);

/** The kind of a refusal by the `kind` of its detail, in upper snake case. */
const KINDS = {
  parse: ["PARSE", "INVALID_TLE"],
  not_found: ["UNKNOWN_SATELLITE", "EPOCH_OUT_OF_RANGE", "COVERAGE"],
  unsupported: ["UT1_OUTSIDE_COVERAGE", "UT1_OUTSIDE_TABLE", "UNSUPPORTED"],
  propagation: ["SGP4", "NON_FINITE_OUTPUT", "RESONANCE_STEP_BUDGET"],
  no_solution: [
    "TOO_FEW_MEASUREMENTS",
    ...["TOO_FEW_SATELLITES", "SINGULAR_GEOMETRY", "NO_COARSE_SOLUTION", "NO_CONVERGENCE"],
    ...["SOLUTION_REJECTED", "FAULT_UNRESOLVED", "RANK_DEFICIENT", "SINGULAR"],
  ],
};
/** Details that name their input by their kind alone. */
const FIELD_OF_KIND = {
  DUPLICATE_OBSERVATION: "observations",
  INVALID_CARRIER: "carrier_hz",
  MISSING_VARIANCES: "variances_m2",
  INVALID_PROBABILITY: "p_fa",
  INVALID_OBSERVATION: "observations",
  EPOCH_REQUIRED: "utc_julian_date",
  INVALID_PRECISION: "fractional_digits",
  INVALID_WEIGHT: "weights",
  EMPTY_EPOCHS: "epochs",
};
/** The errors of the readers of texts. The formatter of ISO 8601 shares the name of its reader. */
const READERS = ["CdmError", "OemError", "OmmError", "OpmError", "Iso8601Error"];
const isReaderError = ({ name, detail }) =>
  detail?.family === "tle" ||
  (READERS.includes(name) && detail !== undefined && detail.kind !== "INVALID_PRECISION");

function kindOfDetail(detail) {
  if (detail === undefined || detail === null) return ["invalid_input", undefined];
  const kind = String(detail.kind ?? "")
    .replace(/([a-z0-9])([A-Z])/g, "$1_$2")
    .toUpperCase();
  const found = Object.entries(KINDS).find(([, names]) => names.includes(kind));
  if (found !== undefined) return [found[0], undefined];
  if (detail.cause !== undefined && detail.field === undefined) return kindOfDetail(detail.cause);
  const field = FIELD_OF_KIND[kind] ?? (detail.field && fieldName(detail.field));
  return ["invalid_input", field ?? undefined];
}

/** What the glue of the module throws for a wrong or a freed object. */
const GLUE =
  / must be a live \w+ handle$|null pointer passed to rust|recursive use of an object|ownership/;

/**
 * The kind and field of a refused call. An error of an adapter, a crash of the
 * module and an error that states neither a detail nor its input are thrown on.
 */
export function errorOutcome(error) {
  if (error instanceof Refusal) return error.outcome;
  if (
    !(error instanceof Error) ||
    !/pkg[/\\](?:(?:orbits|positioning)[/\\])?sidereon\.cjs:/.test(error.stack ?? "")
  )
    throw error;
  const { message } = error;
  if (error instanceof WebAssembly.RuntimeError || GLUE.test(message)) throw error;
  const known = error.detail === undefined && TEXTS.find(([text]) => text.test(message));
  if (known) return { kind: known[1][0], field: known[1][1], message };
  if (isReaderError(error)) return { kind: "parse", field: undefined, message };
  const [kind, field] = kindOfDetail(error.detail);
  const named =
    /missing field `([^`]+)`/.exec(message) ??
    /^(?:invalid input: )?([A-Za-z][\w.]*) (?:is|must|has|needs|not|negative)\b/i.exec(message);
  if (named === null && (error.detail === undefined || error.detail === null)) throw error;
  return { kind, field: field ?? (named === null ? undefined : fieldName(named[1])), message };
}
