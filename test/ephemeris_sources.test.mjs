// The solves over every kind of ephemeris source, functions of the caller among them, the
// ionosphere coefficients of a source, and the named strategies.

import assert from "node:assert/strict";
import { test } from "node:test";

import * as s from "../pkg-node/sidereon.js";
import { fixture } from "./helpers.mjs";

const C_M_S = 299792458;
const loadNav = () => s.parseRinexNav(fixture("nav/ESBC00DNK_R_20201770000_01D_MN.rnx"));
const loadObs = () => s.parseRinexObs(fixture("obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx"));
const loadCod = () => s.loadSp3(fixture("sp3/COD0MGXFIN_20201770000_01D_05M_ORB.SP3"));

const nav = loadNav();
const sp3 = loadCod();
const obs = loadObs();
/** The GPS rows of the first epochs, with the coefficients of the navigation file. */
const requests = s.sppInputsFromRinexObs(nav, obs, {}).map((row) => ({
  ...row,
  observations: row.observations.filter((each) => each.satelliteId.startsWith("G")),
}));
const [request] = requests;

const position = (solution) => Array.from(solution.positionM);
const distance = (a, b) => Math.hypot(...a.map((value, axis) => value - b[axis]));

/** The states of the SP3 product as a function of the caller gives them. */
const sp3Handle = sp3.asEphemerisSource();
function stateOfSp3(satellite, tJ2000S, remainderS) {
  const [before, at, after] = [-0.5, 0, 0.5].map(
    (offset) =>
      sp3Handle.positionOptionalClockSelectedAtJ2000S(satellite, tJ2000S + offset, tJ2000S)?.value,
  );
  if (!before || !at?.clockS || !after) return null;
  const velocity = after.positionEcefM.map((value, axis) => value - before.positionEcefM[axis]);
  const radial = at.positionEcefM.reduce((sum, value, axis) => sum + value * velocity[axis], 0);
  return {
    positionEcefM: at.positionEcefM.map((value, axis) => value + velocity[axis] * remainderS),
    clockS: at.clockS,
    velocityEcefMS: velocity,
    clockRelativityS: (-2 * radial) / C_M_S ** 2,
  };
}

const failsWith = (error) => (thrown) => {
  assert.strictEqual(thrown, error);
  return true;
};

test("a position solve takes every source in one call", () => {
  using direct = sp3.solveSpp(request);
  using same = s.solveSpp(sp3, request);
  assert.deepEqual(position(same), position(direct));
  using handle = sp3.asEphemerisSource();
  using general = s.solveSpp(handle, request);
  assert.deepEqual(position(general), position(direct));
  using broadcast = s.solveSpp(nav, request);
  using own = nav.solveBroadcast(request);
  assert.deepEqual(position(broadcast), position(own));
  using interpolant = s.PreciseEphemerisInterpolant.fromSp3(sp3);
  using interpolated = s.solveSpp(interpolant, request);
  assert.ok(distance(position(interpolated), position(direct)) < 1e-3);
  assert.throws(() => s.solveSpp({}, request));
  assert.throws(() => s.solveSpp(sp3, request, { stratgy: "canonical" }), { name: "TypeError" });
});

test("a batch and an exact receive time take every source too", () => {
  const epochs = requests.slice(0, 2);
  using batch = s.solveSppBatch(nav, epochs);
  assert.equal(batch.count, epochs.length);
  epochs.forEach((epoch, index) => {
    using one = nav.solveBroadcast(epoch);
    assert.deepEqual(position(batch.solution(index)), position(one));
  });
  using handle = nav.asEphemerisSource();
  using time = s.ExactEpoch.fromJ2000Seconds(request.tRxJ2000S);
  using exact = s.solveWithExactEpoch(handle, request, time);
  using own = s.solveWithExactEpoch(nav, request, time);
  assert.deepEqual(position(exact), position(own));
});

test("a function of the caller is a source", () => {
  using source = new s.EphemerisFunctionSource(stateOfSp3, { timeScale: s.TimeScale.Gpst });
  assert.equal(source.queryTimeScale, s.TimeScale.Gpst);
  assert.equal(source.clockIncludesRelativity, false);
  using solved = s.solveSpp(source, request);
  using direct = sp3.solveSpp(request);
  assert.deepEqual(solved.usedSats, direct.usedSats);
  assert.ok(distance(position(solved), position(direct)) < 5e-3);

  using without = new s.EphemerisFunctionSource((satellite, ...time) =>
    satellite === direct.usedSats[0] ? null : stateOfSp3(satellite, ...time),
  );
  using fewer = s.solveSpp(without, request);
  assert.deepEqual(fewer.usedSats, direct.usedSats.slice(1));
});

test("an exception of the function is thrown as it is and leaves the source usable", () => {
  const failure = new Error("no states today");
  let fails = true;
  using source = new s.EphemerisFunctionSource((...query) => {
    if (fails) throw failure;
    return stateOfSp3(...query);
  });
  const receiver = Float64Array.from(request.initialGuess ?? [3582105, 532590, 5232755]).slice(
    0,
    3,
  );
  const calls = [
    () => s.solveSpp(source, request),
    () => s.solveSppBatch(source, [request]),
    () => s.solveStatic(source, requests.slice(0, 2)),
    () => s.solveSppWithFde(source, request),
    () =>
      s.dgnssCorrections(source, {
        basePositionM: receiver,
        baseObservations: request.observations,
        tRxJ2000S: request.tRxJ2000S,
      }),
  ];
  for (const call of calls) assert.throws(call, failsWith(failure));
  fails = false;
  for (const call of calls) assert.doesNotThrow(call);
});

test("the function can solve with its own source", () => {
  let inside = false;
  let nested = 0;
  using source = new s.EphemerisFunctionSource((...query) => {
    if (!inside) {
      inside = true;
      using solved = s.solveSpp(source, request);
      nested = solved.usedSats.length;
    }
    return stateOfSp3(...query);
  });
  using solved = s.solveSpp(source, request);
  assert.equal(nested, solved.usedSats.length);
});

test("what a function returns is checked", () => {
  const solve = (state, options) => {
    using source = new s.EphemerisFunctionSource(() => state, options);
    return s.solveSpp(source, request);
  };
  assert.throws(() => solve({ positionEcefM: [1, 2] }), { name: "TypeError" });
  assert.throws(() => solve({ positionEcefM: [1, 2, 3], clock: 0 }), /clock/);
  assert.throws(() => solve({ positionEcefM: [1, 2, NaN] }), /positionEcefM/);
  assert.throws(() => solve({ positionEcefM: [1, 2, 3], varianceM2: -1 }), /varianceM2/);
  assert.throws(() => solve(null, { scale: 1 }), /scale/);
  assert.throws(() => new s.EphemerisFunctionSource({}), { name: "TypeError" });
});

test("a source can have ionosphere coefficients of the caller", () => {
  const { klobuchar, ...plain } = s.sppInputsFromRinexObs(nav, obs, {})[0];
  delete plain.beidouKlobuchar;
  delete plain.galileoNequick;
  plain.observations = plain.observations.filter((each) => /^[GE]/.test(each.satelliteId));
  assert.throws(() => sp3.solveSpp(plain), { name: "PositioningError" });
  const stated = (galileoNequick) => {
    using solved = sp3.solveSpp({ ...plain, klobuchar, galileoNequick });
    return position(solved);
  };
  const quiet = [40, 0, 0];
  const active = [180, 0, 0];
  using source = new s.IonosphereSetSource(sp3, { gps: klobuchar, galileo: quiet });
  using solved = s.solveSpp(source, plain);
  assert.deepEqual(position(solved), stated(quiet));
  assert.ok(distance(stated(quiet), stated(active)) > 1e-3);
  // The coefficients of the request come first, then those of the outer source.
  using outer = new s.IonosphereSetSource(source, { gps: klobuchar, galileo: active });
  using outerSolved = s.solveSpp(outer, plain);
  assert.deepEqual(position(outerSolved), stated(active));
  using requestFirst = s.solveSpp(outer, { ...plain, klobuchar, galileoNequick: quiet });
  assert.deepEqual(position(requestFirst), stated(quiet));

  for (const none of [{}, { gps: { alpha: [0, 0, 0, 0], beta: [0, 0, 0, 0] } }]) {
    assert.throws(() => new s.IonosphereSetSource(sp3, none), /states no set/);
  }
  assert.throws(() => new s.IonosphereSetSource(sp3, { gpss: klobuchar }), /gpss/);
});

test("a position solve takes a strategy or a solver", () => {
  using plain = s.solveSpp(nav, request);
  using reference = s.solveSpp(nav, request, { strategy: "reference" });
  assert.ok(distance(position(reference), position(plain)) < 1e-6);
  for (const options of [
    { strategy: "canonical" },
    { strategy: "ownedDeterministic" },
    { solver: "nalgebraTrfLegacy" },
    { solver: "ownedDeterministicTrf" },
  ]) {
    using solved = s.solveSpp(nav, request, options);
    assert.deepEqual(solved.usedSats, plain.usedSats);
    assert.ok(distance(position(solved), position(plain)) < 1, JSON.stringify(options));
  }
  const both = { strategy: "reference", solver: "nalgebraTrfLegacy" };
  assert.throws(() => s.solveSpp(nav, request, both), /not both/);
  assert.throws(() => s.solveSpp(nav, request, { strategy: "best" }), /strategy must be/);
  assert.throws(() => s.solveSpp(nav, request, { solver: "best" }), /unknown solver/);
});

test("a strategy is described", () => {
  const reference = s.describeEstimationStrategy("spp");
  assert.equal(reference.strategy, "reference");
  assert.equal(reference.target, "skyfield");
  const canonical = s.describeEstimationStrategy("spp", "canonical");
  assert.equal(canonical.target, null);
  assert.equal(canonical.recipe.range, "canonicalLightTimeClosedFormSagnac");
  assert.throws(() => s.describeEstimationStrategy("rtk", "ownedDeterministic"), /strategy must/);
  assert.throws(() => s.describeEstimationStrategy("ins"), /technique must/);
});

test("the integers of a solve have a policy", () => {
  assert.deepEqual(s.ambiguityIdPolicy("rtkStatic", 3, 4), {
    differencing: "doubleDifferencePerSystemReference",
    floatOnlyGating: true,
    partialMinAmbiguities: 4,
    ratioThreshold: 3,
  });
  const { differencing, partialMinAmbiguities } = s.ambiguityIdPolicy("ppp", 0);
  assert.deepEqual([differencing, partialMinAmbiguities], ["undifferenced", null]);
  assert.throws(() => s.ambiguityIdPolicy("ppp", 3, 4), /partialMinAmbiguities/);
  assert.throws(() => s.ambiguityIdPolicy("rtkStatic", 3), /partialMinAmbiguities/);
  assert.throws(() => s.ambiguityIdPolicy("ppp", 0.5), { name: "RangeError" });
});

test("Doppler rows with their carriers give the velocity over every source", () => {
  using fix = nav.solveBroadcast(request);
  const receiver = fix.positionM;
  const rows = fix.usedSats.map((satelliteId, index) => ({
    satelliteId,
    dopplerHz: 100 * index - 300,
    carrierHz: 1575.42e6,
  }));
  using solved = s.solveDopplerVelocity(nav, rows, receiver, request.tRxJ2000S);
  using general = s.solveVelocity(
    nav,
    rows.map(({ satelliteId, dopplerHz, carrierHz }) => ({
      satelliteId,
      value: dopplerHz,
      carrierHz,
    })),
    receiver,
    request.tRxJ2000S,
    { observable: "doppler" },
  );
  assert.deepEqual(solved.velocityMS, general.velocityMS);
  using instant = s.solveDopplerVelocity(nav, rows, receiver, request.tRxJ2000S, {
    lightTime: false,
  });
  assert.notDeepEqual(instant.velocityMS, solved.velocityMS);
  assert.throws(
    () => s.solveDopplerVelocity(nav, rows, receiver, request.tRxJ2000S, { sagnacc: true }),
    /sagnacc/,
  );
});

test("a differential solve takes every source and gives the whole solution", () => {
  using fix = nav.solveBroadcast(request);
  const { observations, tRxJ2000S, tRxSecondOfDayS, dayOfYear } = request;
  const base = {
    basePositionM: Array.from(fix.positionM),
    baseObservations: observations,
    tRxJ2000S,
  };
  const corrections = s.dgnssCorrections(nav, base);
  assert.deepEqual(
    corrections.map((row) => row.satelliteId),
    observations.map((row) => row.satelliteId).toSorted(),
  );
  using solved = s.dgnssSolve(nav, {
    ...base,
    roverObservations: observations,
    tRxSecondOfDayS,
    dayOfYear,
    initialGuess: [...fix.positionM, 0],
  });
  assert.ok(solved.baselineM < 1e-3);
  using solution = solved.solution;
  assert.deepEqual(solution.positionM, solved.positionM);
  assert.ok(solution.dop.pdop > 0);
  assert.equal(solution.positionCovarianceEcefM2.length, 9);
  assert.equal(solution.ut1Degraded, undefined);
});

test("a solve of several epochs and an exclusion take every source", () => {
  using solved = s.solveStatic(nav, requests.slice(0, 2));
  using first = nav.solveBroadcast(request);
  assert.equal(solved.perEpochClocks.length, 2);
  assert.equal(solved.ut1Degraded, undefined);
  assert.ok(distance(position(solved), position(first)) < 5);
  using general = s.solveSppWithFde(nav, request);
  using own = nav.fde(request);
  assert.deepEqual(general.excluded, own.excluded);
  assert.deepEqual(position(general.solution), position(own.solution));
});

test("the broadcast solve of a fallback can have inputs of its own", () => {
  const plainRequest = { ...request, corrections: { ionosphere: false } };
  using own = nav.solveBroadcast(plainRequest);
  using fallback = s.solveWithFallback([], nav, request, undefined, plainRequest);
  assert.deepEqual(position(fallback.solution), position(own));
  using plain = s.solveWithFallback([], nav, request);
  assert.notDeepEqual(position(plain.solution), position(own));
  const solve = (changes) =>
    s.solveWithFallback([], nav, request, undefined, { ...request, ...changes });
  assert.throws(() => solve({ maxPdop: 5 }), /takes it from request/);
  assert.throws(() => solve({ tRxJ2000S: request.tRxJ2000S + 30, epoch: undefined }));
});

test("the residuals of a fit are described", () => {
  const plain = s.residualDiagnostics(Float64Array.of(1, -3, 2), 1);
  assert.deepEqual(
    [plain.nResiduals, plain.degreesOfFreedom, plain.weightedSumSquares, plain.worstIndex],
    [3, 2, 14, 1],
  );
  assert.equal(plain.rmsM, Math.sqrt(14 / 3));
  assert.equal(plain.reducedChiSquare, 7);
  assert.equal(plain.chiSquareThreshold, null);
  const tested = s.residualDiagnostics(
    Float64Array.of(1, -3, 2),
    1,
    Float64Array.of(1, 4, 1),
    0.05,
  );
  assert.deepEqual(tested.normalizedResiduals, [1, -6, 2]);
  assert.ok(Math.abs(tested.chiSquareThreshold - s.chi2Inv(0.95, 2)) < 1e-12);
  assert.equal(tested.chiSquareConsistent, false);
  assert.throws(() => s.residualDiagnostics(Float64Array.of(1, 2), 1, Float64Array.of(1)));
  assert.throws(() => s.residualDiagnostics(Float64Array.of(1, NaN), 1));
});
