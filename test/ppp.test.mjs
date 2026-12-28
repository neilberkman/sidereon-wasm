import { test } from "node:test";
import assert from "node:assert/strict";

import {
  correctKinematicState,
  EphemerisFunctionSource,
  PppKinematicConfig,
  PppKinematicPositionProcessNoise,
  PppKinematicProcessNoise,
  PppKinematicState,
  solveKinematicPpp,
  solvePppFloatEpochWithRaim,
  loadSp3,
  solvePppFloat,
  solvePppFixed,
  pppFdeFloatEpoch,
} from "../pkg-node/sidereon.js";
import { coreGoldens, f64Bits, fixture, fixtureJson } from "./helpers.mjs";

// Bit patterns ("0x...") the golden generator (test/golden-gen) computed
// natively through the same core entry points for the same inputs.
const hexBits = (values) => values.map((text) => BigInt(text));
const PPP = () => coreGoldens().ppp;

const loadSp3Fixture = (fx) => loadSp3(fixture(`sp3/${fx.sp3_file}`));

const mapEpochs = (fx) =>
  fx.epochs.map((epoch) => ({
    civil: {
      year: epoch.civil.year,
      month: epoch.civil.month,
      day: epoch.civil.day,
      hour: epoch.civil.hour,
      minute: epoch.civil.minute,
      second: epoch.civil.second,
    },
    jdWhole: epoch.jd_whole,
    jdFraction: epoch.jd_fraction,
    tRxJ2000S: epoch.t_rx_j2000_s,
    observations: epoch.observations.map((obs) => ({
      satelliteId: obs.satellite_id,
      ambiguityId: obs.ambiguity_id,
      codeM: obs.code_m,
      phaseM: obs.phase_m,
      freq1Hz: obs.freq1_hz,
      freq2Hz: obs.freq2_hz,
    })),
  }));

const mapState = (fx) => ({
  positionM: fx.initial_state.position_m,
  clocksM: fx.initial_state.clocks_m,
  ambiguitiesM: fx.initial_state.ambiguities_m,
  ztdM: fx.initial_state.ztd_m,
  tropoGradientNorthM: fx.initial_state.tropo_gradient_north_m ?? 0,
  tropoGradientEastM: fx.initial_state.tropo_gradient_east_m ?? 0,
  residualIonosphereM: fx.initial_state.residual_ionosphere_m ?? {},
});

const mapWeights = (raw) => ({
  codeWeight: raw.code,
  phaseWeight: raw.phase,
  elevationWeighting: raw.elevation_weighting,
});

const mapTropo = (raw) => ({
  enabled: raw.enabled,
  estimateZtd: raw.estimate_ztd,
  estimateTropoGradients: raw.estimate_tropo_gradients ?? false,
  pressureHpa: raw.pressure_hpa,
  temperatureK: raw.temperature_k,
  relativeHumidity: raw.relative_humidity,
});

const mapOptions = (raw) => ({
  maxIterations: raw.max_iterations,
  positionToleranceM: raw.position_tolerance_m,
  clockToleranceM: raw.clock_tolerance_m,
  ambiguityToleranceM: raw.ambiguity_tolerance_m,
  ztdToleranceM: raw.ztd_tolerance_m,
});

const mapFloatConfig = (fx) => ({
  weights: mapWeights(fx.config.weights),
  tropo: mapTropo(fx.config.tropo),
  options: mapOptions(fx.config.opts),
  elevationCutoffDeg: fx.config.elevation_cutoff_deg,
  residualScreen: fx.config.residual_screen,
  estimateResidualIonosphere: fx.config.estimate_residual_ionosphere ?? false,
});

const mapFixedConfig = (fx) => ({
  ambiguity: {
    wavelengthsM: fx.fixed_config.ambiguity.wavelengths_m,
    offsetsM: fx.fixed_config.ambiguity.offsets_m,
    ratioThreshold: fx.fixed_config.ambiguity.ratio_threshold,
  },
  weights: mapWeights(fx.fixed_config.weights),
  tropo: mapTropo(fx.fixed_config.tropo),
  options: mapOptions(fx.fixed_config.opts),
  elevationCutoffDeg: fx.fixed_config.elevation_cutoff_deg,
  estimateResidualIonosphere: fx.fixed_config.estimate_residual_ionosphere ?? false,
});

test("PPP float position matches the engine reference", () => {
  const fx = fixtureJson("ppp_esbc.json");
  const sp3 = loadSp3Fixture(fx);
  const sol = solvePppFloat(sp3, mapEpochs(fx), mapState(fx), mapFloatConfig(fx));

  assert.deepEqual(Array.from(sol.positionM), fx.expected.position_m);
  assert.equal(sol.posteriorVarianceFactorEstimated, true);
  assert.ok(sol.converged);
  assert.ok(sol.usedSats.length > 0);
});

test("PPP float exposes covariance, residual, and temporal-correlation surfaces", () => {
  const fx = fixtureJson("ppp_esbc.json");
  const sp3 = loadSp3Fixture(fx);
  const sol = solvePppFloat(sp3, mapEpochs(fx), mapState(fx), mapFloatConfig(fx));

  const golden = PPP().float;
  assert.equal(sol.status, golden.status);
  assert.equal(sol.epochClocksM.length, golden.epochClockCount);
  assert.equal(sol.solvedEpochIndices.length, golden.solvedEpochCount);
  assert.equal(sol.residuals.length, golden.residualCount);
  assert.deepEqual(Object.keys(sol.residuals[0]).sort(), [
    "ambiguityId",
    "codeM",
    "codeWeight",
    "epochIndex",
    "phaseM",
    "phaseWeight",
    "satelliteId",
  ]);
  assert.deepEqual(sol.residualIonosphereM, {});
  assert.equal(sol.tropoGradientNorthM, undefined);
  assert.equal(sol.tropoGradientEastM, undefined);
  assert.equal(sol.tropoGradientCovarianceM2, undefined);
  assert.equal(sol.formalTropoGradientCovarianceM2, undefined);

  assert.equal(sol.positionCovarianceEcefM2.length, 9);
  assert.equal(sol.positionCovarianceEnuM2.length, 9);
  assert.equal(sol.formalPositionCovarianceEcefM2.length, 9);
  assert.equal(sol.formalPositionCovarianceEnuM2.length, 9);
  assert.equal(sol.temporalPositionCovarianceEcefM2.length, 9);
  assert.equal(sol.temporalPositionCovarianceEnuM2.length, 9);
  assert.deepEqual(
    Array.from(sol.positionCovarianceEcefM2, f64Bits),
    hexBits(golden.positionCovarianceEcefM2),
  );
  assert.deepEqual(
    Array.from(sol.temporalPositionCovarianceEcefM2, f64Bits),
    hexBits(golden.temporalPositionCovarianceEcefM2),
  );
  const temporal = golden.temporalCorrelation;
  assert.deepEqual(
    [
      sol.temporalCorrelation.lag1Autocorrelation,
      sol.temporalCorrelation.decorrelationTimeEpochs,
      sol.temporalCorrelation.decorrelationTimeS,
      sol.temporalCorrelation.effectiveSampleCount,
      sol.temporalCorrelation.varianceInflationFactor,
    ].map(f64Bits),
    hexBits([
      temporal.lag1Autocorrelation,
      temporal.decorrelationTimeEpochs,
      temporal.decorrelationTimeS,
      temporal.effectiveSampleCount,
      temporal.varianceInflationFactor,
    ]),
  );
  assert.equal(sol.temporalCorrelation.nominalSampleCount, temporal.nominalSampleCount);
  assert.equal(sol.temporalCorrelation.arcsUsed, temporal.arcsUsed);
  // The solve reports the controls it ran with, as given.
  assert.deepEqual(sol.solveOptions, mapOptions(fx.config.opts));
  assert.equal(sol.residualScreen, fx.config.residual_screen);
});

test("PPP fixed position and integer fix match the engine reference", () => {
  const fx = fixtureJson("ppp_esbc.json");
  const sp3 = loadSp3Fixture(fx);
  const epochs = mapEpochs(fx);
  const floatSol = solvePppFloat(sp3, epochs, mapState(fx), mapFloatConfig(fx));

  const sol = solvePppFixed(sp3, epochs, floatSol, mapFixedConfig(fx));
  const exp = fx.expected;
  assert.equal(sol.posteriorVarianceFactorEstimated, true);

  assert.deepEqual(Array.from(sol.positionM), exp.fixed_position_m);
  assert.deepEqual(Array.from(sol.floatSolution.positionM), exp.fixed_float_position_m);
  assert.equal(sol.integerStatus, exp.fixed_integer_status);
  assert.equal(sol.integerRatio, exp.fixed_integer_ratio);
  assert.equal(sol.integerCandidates, exp.fixed_integer_candidates);
  // Integer cycle counts are exact.
  assert.deepEqual(sol.fixedAmbiguitiesCycles, exp.fixed_ambiguities_cycles);
  assert.deepEqual(sol.fixedAmbiguitiesM, exp.fixed_ambiguities_m);
  const golden = PPP().fixed;
  assert.equal(sol.status, golden.status);
  assert.equal(sol.residuals.length, golden.residualCount);
  assert.equal(sol.positionCovarianceEcefM2.length, 9);
  assert.equal(sol.temporalPositionCovarianceEcefM2.length, 9);
  assert.equal(sol.temporalCorrelation.nominalSampleCount, golden.nominalSampleCount);
});

test("PPP elevation cutoff filters observations before solving", () => {
  const fx = fixtureJson("ppp_esbc.json");
  const sp3 = loadSp3Fixture(fx);
  const epochs = mapEpochs(fx);
  const state = mapState(fx);
  const config = mapFloatConfig(fx);
  const base = solvePppFloat(sp3, epochs, state, config);
  const cutoff = solvePppFloat(sp3, epochs, state, { ...config, elevationCutoffDeg: 30 });

  assert.ok(cutoff.converged);
  assert.equal(cutoff.usedSats.length, PPP().cutoff30.usedSatCount);
  assert.ok(cutoff.usedSats.length < base.usedSats.length);
  assert.ok(cutoff.residuals.length < base.residuals.length);
  assert.notDeepEqual(Array.from(cutoff.positionM, f64Bits), Array.from(base.positionM, f64Bits));
});

test("PPP troposphere gradients expose state and covariance outputs", () => {
  const fx = fixtureJson("ppp_esbc.json");
  const sp3 = loadSp3Fixture(fx);
  const epochs = mapEpochs(fx);
  const state = mapState(fx);
  const config = mapFloatConfig(fx);
  const grad = solvePppFloat(sp3, epochs, state, {
    ...config,
    tropo: { ...config.tropo, estimateTropoGradients: true },
  });

  const golden = PPP().gradients;
  assert.deepEqual(
    [grad.tropoGradientNorthM, grad.tropoGradientEastM].map(f64Bits),
    hexBits([golden.northM, golden.eastM]),
  );
  assert.deepEqual(
    Array.from(grad.tropoGradientCovarianceM2, f64Bits),
    hexBits(golden.covarianceM2),
  );
  assert.deepEqual(
    Array.from(grad.formalTropoGradientCovarianceM2, f64Bits),
    hexBits(golden.formalCovarianceM2),
  );
});

test("a PPP observation with a non-positive code is left out and reported", () => {
  const fx = fixtureJson("ppp_esbc.json");
  const sp3 = loadSp3Fixture(fx);
  const epochs = mapEpochs(fx);
  const base = solvePppFloat(sp3, epochs, mapState(fx), mapFloatConfig(fx));
  assert.deepEqual(base.unplacedObservations, []);

  const [first] = epochs[0].observations;
  const edited = epochs.map((epoch, index) =>
    index === 0
      ? {
          ...epoch,
          observations: epoch.observations.map((obs, j) => (j === 0 ? { ...obs, codeM: 0 } : obs)),
        }
      : epoch,
  );
  const sol = solvePppFloat(sp3, edited, mapState(fx), mapFloatConfig(fx));
  assert.deepEqual(sol.unplacedObservations, [
    {
      epochIndex: 0,
      satelliteId: first.satelliteId,
      ambiguityId: first.ambiguityId,
      reason: "codeNotPositive",
    },
  ]);
  assert.equal(sol.residuals.length, base.residuals.length - 1);
  assert.ok(sol.converged);
});

test("PPP observation signals are read as RINEX 3 codes and change no bias-free solve", () => {
  const fx = fixtureJson("ppp_esbc.json");
  const sp3 = loadSp3Fixture(fx);
  const epochs = mapEpochs(fx);
  const signals = { code1: "C1C", code2: "C2W", phase1: "L1C", phase2: "L2W" };
  const withSignals = epochs.map((epoch) => ({
    ...epoch,
    observations: epoch.observations.map((obs) => ({ ...obs, signals })),
  }));
  const base = solvePppFloat(sp3, epochs, mapState(fx), mapFloatConfig(fx));
  const sol = solvePppFloat(sp3, withSignals, mapState(fx), mapFloatConfig(fx));
  assert.deepEqual(Array.from(sol.positionM, f64Bits), Array.from(base.positionM, f64Bits));

  const bad = epochs.map((epoch) => ({
    ...epoch,
    observations: epoch.observations.map((obs) => ({
      ...obs,
      signals: { ...signals, code2: "not a code" },
    })),
  }));
  assert.throws(() => solvePppFloat(sp3, bad, mapState(fx), mapFloatConfig(fx)), TypeError);
});

test("PPP float accepts a VMF1 site series and converges (B1 correction option)", () => {
  const fx = fixtureJson("ppp_esbc.json");
  const sp3 = loadSp3Fixture(fx);
  const epochs = mapEpochs(fx);
  const state = mapState(fx);

  // The ESBC arc is at MJD 59025; bracket it with 6-hourly VMF1 `a`-coefficient
  // samples (realistic hydrostatic/wet magnitudes) so the series spans the arc.
  const vmf1 = [59024.75, 59025.0, 59025.25, 59025.5, 59025.75].map((mjd) => ({
    mjd,
    ah: 0.00123,
    aw: 0.00056,
  }));
  const config = mapFloatConfig(fx);
  const sol = solvePppFloat(sp3, epochs, state, {
    ...config,
    tropo: { ...config.tropo, vmf1 },
  });

  assert.ok(sol.converged);
  assert.ok(sol.usedSats.length > 0);
  for (const v of sol.positionM) assert.ok(Number.isFinite(v));

  // The VMF1 mapping perturbs the solution relative to the default Niell map.
  const niell = solvePppFloat(sp3, epochs, state, config);
  const moved = sol.positionM.some((v, i) => v !== niell.positionM[i]);
  assert.ok(moved, "VMF1 mapping should change the solution vs Niell");
});

test("PPP rejects a non-ascending VMF1 series", () => {
  const fx = fixtureJson("ppp_esbc.json");
  const sp3 = loadSp3Fixture(fx);
  const config = mapFloatConfig(fx);
  const vmf1 = [
    { mjd: 59025.25, ah: 0.00123, aw: 0.00056 },
    { mjd: 59025.0, ah: 0.00123, aw: 0.00056 },
  ];
  assert.throws(
    () =>
      solvePppFloat(sp3, mapEpochs(fx), mapState(fx), {
        ...config,
        tropo: { ...config.tropo, vmf1 },
      }),
    Error,
  );
});

// A single epoch with four satellites has eight code/phase rows and eight
// unknowns (position, clock, and four ambiguities), so no residual variance
// can be estimated. This is the zero-redundancy case documented in core's
// ppp_raim_oracles.rs clean_zero_redundancy_fde_is_untested test.
test("exactly determined PPP is untested and does not estimate residual variance", () => {
  const fx = fixtureJson("ppp_esbc.json");
  const epoch = mapEpochs(fx)[0];
  epoch.observations = epoch.observations.slice(0, 4);
  const config = mapFloatConfig(fx);
  config.tropo = { ...config.tropo, estimateZtd: false, estimateTropoGradients: false };
  const state = mapState(fx);
  state.clocksM = state.clocksM.slice(0, 1);
  const result = pppFdeFloatEpoch(loadSp3Fixture(fx), epoch, state, config);
  assert.equal(result.status, "untested");
  assert.equal(result.solution.posteriorVarianceFactorEstimated, false);
  assert.equal(result.solution.posteriorVarianceFactor, 1);
});

test("a PPP solve takes every source and a strategy", () => {
  const fx = fixtureJson("ppp_esbc.json");
  using sp3 = loadSp3Fixture(fx);
  const epochs = mapEpochs(fx);
  const float = (source, strategy) =>
    solvePppFloat(source, epochs, mapState(fx), mapFloatConfig(fx), strategy);
  using handle = sp3.asEphemerisSource();
  using general = float(handle, "reference");
  assert.deepEqual(Array.from(general.positionM), fx.expected.position_m);
  using fixed = solvePppFixed(handle, epochs, general, mapFixedConfig(fx), "reference");
  assert.deepEqual(Array.from(fixed.positionM), fx.expected.fixed_position_m);
  const near = (solution, expected) =>
    Math.hypot(...solution.positionM.map((value, axis) => value - expected[axis])) < 0.05;
  using canonical = float(sp3, "canonical");
  assert.ok(near(canonical, fx.expected.position_m));
  using canonicalFixed = solvePppFixed(sp3, epochs, canonical, mapFixedConfig(fx), "canonical");
  assert.ok(near(canonicalFixed, fx.expected.fixed_position_m));
  assert.throws(() => float(sp3, "ownedDeterministic"), /strategy must be/);

  const failure = new Error("no states");
  using source = new EphemerisFunctionSource(() => {
    throw failure;
  });
  assert.throws(
    () => float(source),
    (thrown) => thrown === failure,
  );
});

test("the kinematic filter and the integrity solve take every source", () => {
  const fx = fixtureJson("ppp_esbc.json");
  using sp3 = loadSp3Fixture(fx);
  using handle = sp3.asEphemerisSource();
  const epochs = mapEpochs(fx).slice(0, 3);
  const position = Float64Array.from(fx.expected.position_m);
  const clockM = 144182;
  const ambiguities = fx.initial_state.ambiguities_m;
  // Position, clock, zenith delay and ambiguities. The position is known to 0.1 m.
  const variances = [0.01, 0.01, 0.01, 1e4, 0.01, ...Object.keys(ambiguities).map(() => 100)];
  const covariance = variances.map((variance, i) =>
    variances.map((_, j) => (i === j ? variance : 0)),
  );
  const start = () => new PppKinematicState(position, clockM, 0, ambiguities, covariance);
  const noise = () =>
    new PppKinematicProcessNoise(PppKinematicPositionProcessNoise.randomWalk(1e-4));
  const config = () =>
    new PppKinematicConfig(start(), undefined, noise(), undefined, {
      weights: mapWeights(fx.config.weights),
      tropo: { ...mapTropo(fx.config.tropo), vmf1: [] },
    });
  const direct = solveKinematicPpp(sp3, epochs, config());
  const general = solveKinematicPpp(handle, epochs, config());
  assert.equal(general.length, epochs.length);
  general.forEach((solution, i) => {
    assert.deepEqual(solution.positionM, direct[i].positionM);
    assert.ok(Math.hypot(...solution.positionM.map((x, axis) => x - position[axis])) < 1);
    assert.deepEqual(solution.ssrBiasExclusions, []);
  });

  using state = start();
  using settings = config();
  const failure = new Error("no states");
  let calls = 0;
  using late = new EphemerisFunctionSource((satellite, t) => {
    calls += 1;
    if (calls > 20) throw failure;
    const found = handle.positionOptionalClockSelectedAtJ2000S(satellite, t, t).value;
    return { positionEcefM: found.positionEcefM, clockS: found.clockS };
  });
  assert.throws(
    () => correctKinematicState(late, 0, epochs[0], state, settings),
    (thrown) => thrown === failure,
  );
  assert.deepEqual(state.positionM, position);
  using summary = correctKinematicState(handle, 0, epochs[0], state, settings);
  assert.deepEqual(summary.ssrBiasExclusions, []);
  assert.notDeepEqual(state.positionM, position);

  const clocksM = fx.initial_state.clocks_m.slice(0, 1);
  const first = { ...mapState(fx), positionM: fx.expected.position_m, clocksM };
  const integrity = (source) =>
    solvePppFloatEpochWithRaim(source, epochs[0], first, mapFloatConfig(fx));
  using expected = integrity(sp3);
  using tested = integrity(handle);
  assert.equal(tested.status, expected.status);
  assert.throws(
    () => integrity(late),
    (thrown) => thrown === failure,
  );
});
