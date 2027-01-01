// The steps before an RTK baseline solve, the sequential filter one epoch at a time, and
// what a baseline solution gives.

import assert from "node:assert/strict";
import { test } from "node:test";

import * as s from "@neilberkman/sidereon";
import { fixture, fixtureJson } from "./helpers.mjs";

const F1 = 1575.42e6;
const F2 = 1227.6e6;
const C = 299792458;
const LAMBDA = C / F1;
const near = (actual, expected, tolerance) => {
  assert.equal(actual.length, expected.length);
  Array.from(actual).forEach((x, i) =>
    assert.ok(Math.abs(x - expected[i]) <= tolerance, `[${i}] ${x} is not ${expected[i]}`),
  );
};

const obs = (satelliteId, codeM, phaseM, lli) => ({
  satelliteId,
  ambiguityId: satelliteId,
  codeM,
  phaseM,
  ...(lli === undefined ? {} : { lli }),
});
const epoch = (satellites, { slip, code = 0, ...rest } = {}) => ({
  base: satellites.map((sat) => obs(sat, 10, 10)),
  rover: satellites.map((sat) => obs(sat, 20 + code, 20, sat === slip ? 1 : 0)),
  ...rest,
});
const ids = (prepared, side, satellite) =>
  prepared.epochs.flatMap((found) =>
    found[side].filter((row) => row.satelliteId === satellite).map((row) => row.ambiguityId),
  );

test("preparing and smoothing epochs reuse each row of a single-use iterable", () => {
  const epochs = [epoch(["G01"], { name: "one" }), epoch(["G01"], { name: "two" })];
  for (const run of [s.prepareRtkCycleSlips, (rows) => s.smoothRtkCode(rows, 10)]) {
    let reads = 0;
    class Rows {
      get [Symbol.iterator]() {
        assert.equal(++reads, 1);
        return epochs.values.bind(epochs);
      }
    }
    assert.deepEqual(run(new Rows()), run(epochs));
    assert.equal(reads, 1);
  }
});

test("the policies at a cycle slip", () => {
  const sats = ["G01", "G02"];
  const epochs = [epoch(sats, { name: "a" }), epoch(sats, { slip: "G02" }), epoch(sats)];
  const split = s.prepareRtkCycleSlips(epochs);
  const [first, second, third] = ids(split, "rover", "G02");
  assert.ok(first.startsWith("G02") && first !== second && second === third);
  assert.deepEqual(ids(split, "rover", "G01"), ["G01", "G01", "G01"]);
  assert.deepEqual(split.droppedSats, []);
  assert.deepEqual(
    split.splitArcs.map((arc) => [
      arc.receiver,
      arc.satelliteId,
      arc.startEpochIndex,
      arc.endEpochIndex,
      arc.nEpochs,
    ]),
    [
      ["rover", "G02", 0, 0, 1],
      ["rover", "G02", 1, 2, 2],
    ],
  );
  // The other properties of an epoch stay, and the epochs of the caller are not changed.
  assert.equal(split.epochs[0].name, "a");
  assert.equal(epochs[0].rover[1].ambiguityId, "G02");

  const dropped = s.prepareRtkCycleSlips(epochs, "dropSatellite");
  assert.deepEqual(dropped.droppedSats, ["G02"]);
  assert.deepEqual(
    dropped.epochs.map((found) => found.rover.map((row) => row.satelliteId)),
    [["G01"], ["G01"], ["G01"]],
  );
  assert.throws(
    () => s.prepareRtkCycleSlips(epochs, "error"),
    (error) => {
      const { kind, receiver, satelliteId, epochIndex, reasons } = error.detail;
      assert.deepEqual(
        [kind, receiver, satelliteId, epochIndex, reasons],
        ["cycleSlipDetected", "rover", "G02", 1, ["lli"]],
      );
      return true;
    },
  );
  assert.throws(() => s.prepareRtkCycleSlips(epochs, "none"), /none/);

  const back = [epoch(sats), epoch(["G01"]), epoch(sats)];
  const [before, after] = ids(s.prepareRtkCycleSlips(back, "error"), "base", "G02");
  assert.notEqual(before, after);
});

const dual = (step = 0) => ({
  ambiguityId: "G01",
  p1M: 2e7,
  p2M: 2e7,
  phi1Cycles: (2e7 * F1) / C + step,
  phi2Cycles: (2e7 * F2) / C,
  f1Hz: F1,
  f2Hz: F2,
});
const dualEpoch = (step = 0, rest = {}) => ({
  observations: [{ satelliteId: "G01", base: dual(), rover: dual(step) }],
  ...rest,
});
const dualIds = (prepared, side = "rover") =>
  prepared.epochs.map((found) => found.observations[0][side].ambiguityId);

test("slips and gaps on two frequencies are found without an indicator", () => {
  // Three cycles of L1 step the geometry-free combination by 0.57 m.
  const epochs = [dualEpoch(0, { gapTimeS: 0 }), dualEpoch(3, { gapTimeS: 30 })];
  const split = s.prepareDualFrequencyRtkCycleSlips(epochs);
  assert.equal(new Set(dualIds(split)).size, 2);
  assert.deepEqual(dualIds(split, "base"), ["G01", "G01"]);
  assert.deepEqual(
    split.epochs.map((found) => found.gapTimeS),
    [0, 30],
  );
  assert.throws(
    () => s.prepareDualFrequencyRtkCycleSlips(epochs, { policy: "error" }),
    (error) =>
      error.detail.kind === "cycleSlipDetected" && error.detail.reasons.includes("geometryFree"),
  );

  const gap = (first, second) =>
    new Set(
      dualIds(s.prepareDualFrequencyRtkCycleSlips([dualEpoch(0, first), dualEpoch(0, second)])),
    ).size;
  assert.equal(gap({ gapTimeS: 0 }, { gapTimeS: 600 }), 2);
  assert.equal(gap({}, {}), 1);

  // In the order of the keys the step comes first and the slip is at the epoch without it.
  const keyed = [dualEpoch(0, { epochSortKey: "b" }), dualEpoch(3, { epochSortKey: "a" })];
  assert.throws(
    () => s.prepareDualFrequencyRtkCycleSlips(keyed, { policy: "error" }),
    (error) => error.detail.epochIndex === 0,
  );
  assert.throws(() => s.prepareDualFrequencyRtkCycleSlips([keyed[0], dualEpoch()]), /epochSortKey/);
});

test("the Hatch filter of base and rover", () => {
  const noise = [3, -1, 4, 0];
  const epochs = noise.map((code) => epoch(["G01"], { code }));
  const rover = (found) => found.map((row) => row.rover[0].codeM);
  let sum = 0;
  // With a constant phase the filter is the mean of the codes so far.
  const means = noise.map((code, i) => 20 + (sum += code) / (i + 1));
  near(rover(s.smoothRtkCode(epochs, 100)), means, 1e-13);
  assert.deepEqual(
    rover(s.smoothRtkCode(epochs, 1)),
    noise.map((code) => 20 + code),
  );
  const slipped = [...epochs.slice(0, 2), epoch(["G01"], { slip: "G01", code: 4 })];
  assert.equal(rover(s.smoothRtkCode(slipped, 100))[2], 24);
  assert.throws(() => s.smoothRtkCode(epochs, 0), /hatchWindowCap must be at least 1/);
});

const EQUATOR = [6378137, 0, 0];
/** A position 2e7 m from a base on the equator at longitude zero. */
function above(elevationDeg, azimuthDeg) {
  const [el, az] = [elevationDeg, azimuthDeg].map((deg) => (deg * Math.PI) / 180);
  const line = [Math.sin(el), Math.cos(el) * Math.sin(az), Math.cos(el) * Math.cos(az)];
  return EQUATOR.map((x, i) => x + 2e7 * line[i]);
}

test("the elevation mask at the base", () => {
  const epochs = [
    { G01: above(9, 10), G02: above(50, 100) },
    { G01: above(11, 10), G02: above(49, 100) },
  ];
  assert.deepEqual(s.applyRtkElevationMask(EQUATOR, epochs, 10), {
    keptSats: [["G02"], ["G01", "G02"]],
    maskedSats: ["G01"],
  });
  assert.throws(() => s.applyRtkElevationMask(EQUATOR, epochs, 91), /mask/i);
});

test("the reference is the highest satellite of all epochs", () => {
  const epochs = [
    { G01: above(80, 0), G02: above(40, 90), E05: above(20, 0) },
    { G02: above(41, 90), G03: above(70, 0), E05: above(21, 0) },
  ];
  assert.deepEqual(s.rtkReferenceSatellites(EQUATOR, epochs), { E: "E05", G: "G02" });
  const both = [epochs[0], epochs[0]];
  assert.deepEqual(s.rtkReferenceSatellites(EQUATOR, both), { E: "E05", G: "G01" });
  const satellites = { E: "E05", G: "G02" };
  assert.deepEqual(
    s.rtkReferenceSatellites(EQUATOR, both, { mode: "perSystem", references: satellites }),
    satellites,
  );
  assert.throws(
    () => s.rtkReferenceSatellites(EQUATOR, both, { mode: "satellite", satellite: "G02" }),
    (error) => error.detail.kind === "referenceSatelliteSingleSystem",
  );
  assert.throws(
    () =>
      s.rtkReferenceSatellites(EQUATOR, epochs, {
        mode: "perSystem",
        references: { E: "E05", G: "G03" },
      }),
    (error) => error.detail.satelliteId === "G03",
  );
});

test("double differences", () => {
  const base = [obs("G01", 1, 2), obs("G02", 4, 8), obs("G03", 16, 32)];
  const rover = [obs("G01", 64, 3), obs("G02", 7, 5), obs("G04", 1, 1)];
  const found = s.rtkDoubleDifferences({ base, rover });
  assert.deepEqual(found.references, { G: "G01" });
  assert.deepEqual(found.droppedSats, ["G03", "G04"]);
  assert.equal(found.rows.length, 1);
  const [row] = found.rows;
  assert.deepEqual([row.satelliteId, row.referenceSatelliteId], ["G02", "G01"]);
  assert.deepEqual([row.codeM, row.phaseM], [3 - 63, -3 - 1]);

  const high = { G01: 20, G02: 70 };
  const other = s.rtkDoubleDifferences({ base, rover }, undefined, high);
  assert.deepEqual(other.references, { G: "G02" });
  assert.deepEqual([other.rows[0].codeM, other.rows[0].phaseM], [60, 4]);
  const reference = { mode: "satellite", satellite: "G02" };
  assert.deepEqual(s.rtkDoubleDifferences({ base, rover }, reference).rows, other.rows);
  assert.throws(() => s.rtkDoubleDifferences({ base, rover }, reference, high), /elevationsDeg/);
  assert.throws(
    () => s.rtkDoubleDifferences({ base, rover }, null, { G01: 20 }),
    (error) => error.detail.satelliteId === "G02",
  );
  assert.throws(
    () => s.rtkDoubleDifferences({ base: base.slice(0, 1), rover }),
    (error) => error.detail.kind === "tooFewCommonSatellites" && error.detail.count === 1,
  );
});

test("an empty arc is refused", () => {
  for (const call of [
    () => s.prepareRtkCycleSlips([]),
    () => s.prepareDualFrequencyRtkCycleSlips([]),
    () => s.smoothRtkCode([], 10),
    () => s.applyRtkElevationMask(EQUATOR, [], 10),
    () => s.rtkReferenceSatellites(EQUATOR, []),
  ]) {
    assert.throws(call, /must not be empty/);
  }
});

// --- the filter, one epoch at a time ------------------------------------------------

const fx = fixtureJson("rtk_wtzr.json");
const satRow = (r) => ({
  sat: r.sat,
  sdAmbiguityId: r.sat,
  baseCodeM: r.base_code_m,
  basePhaseM: r.base_phase_m,
  roverCodeM: r.rover_code_m,
  roverPhaseM: r.rover_phase_m,
  baseTxPos: r.base_tx_pos,
  roverTxPos: r.rover_tx_pos,
  pos: r.pos,
});
const solveEpochs = fx.epochs.map((e) => ({
  references: e.references.map(satRow),
  nonref: e.nonref.map(satRow),
  dtS: e.dt_s,
}));
const arcEpochs = fx.epochs.map((e) => {
  const rows = [...e.references, ...e.nonref];
  const positions = (key) => Object.fromEntries(rows.map((r) => [r.sat, r[key]]));
  const side = (code, phase) => rows.map((r) => obs(r.sat, r[code], r[phase], 0));
  return {
    base: side("base_code_m", "base_phase_m"),
    rover: side("rover_code_m", "rover_phase_m"),
    satellitePositionsM: positions("pos"),
    baseSatellitePositionsM: positions("base_tx_pos"),
    roverSatellitePositionsM: positions("rover_tx_pos"),
  };
});
const satellites = [...new Set(arcEpochs.flatMap((e) => Object.keys(e.satellitePositionsM)))];
const scales = (keys, value) => Object.fromEntries(keys.map((key) => [key, value]));
const model = {
  codeSigmaM: fx.model.code_sigma_m,
  phaseSigmaM: fx.model.phase_sigma_m,
  sagnac: fx.model.sagnac,
  stochastic: fx.model.stochastic.kind,
  elevationWeighting: fx.model.stochastic.elevation_weighting ?? false,
};
const priors = { baselinePriorSigmaM: 100, ambiguityPriorSigmaM: 1000 };
const updateConfig = {
  baseM: fx.base_arp_m,
  model,
  wavelengthsM: scales(satellites, LAMBDA),
  offsetsM: scales(satellites, 0),
};

test("the filter one epoch at a time is the filter of an arc", () => {
  const arc = s.solveRtkArc(arcEpochs, { ...updateConfig, ...priors });
  let state = s.startRtkFilter(arc.references, priors);
  assert.equal(state.epochCount, 0);
  assert.deepEqual(Array.from(state.baselineM), [0, 0, 0]);
  solveEpochs.forEach((rows, i) => {
    const before = structuredClone(state);
    const found = s.updateRtkEpoch(state, rows, updateConfig);
    assert.deepEqual(state, before);
    near(found.reportedBaselineM, arc.epochs[i].reportedBaselineM, 1e-9);
    assert.equal(found.integerFixed, arc.epochs[i].integerFixed);
    state = found.state;
  });
  assert.equal(state.epochCount, arc.finalState.epochCount);
  assert.deepEqual(state.fixedCycles, arc.finalState.fixedCycles);
  near(state.baselineM, arc.finalState.baselineM, 1e-9);

  const stated = s.startRtkFilter(arc.references, { ...priors, baselineM: [1, 2, 3] });
  assert.deepEqual(Array.from(stated.baselineM), [1, 2, 3]);
  assert.throws(() => s.startRtkFilter({}, priors), /references/);
  assert.throws(
    () =>
      s.updateRtkEpoch(state, solveEpochs[0], { ...updateConfig, updateOpts: { holdSigmaM: 0 } }),
    (error) => error.detail?.kind === "invalidInput",
  );
});

test("a state of another layout and an ambiguity that is there twice are refused", () => {
  const { references } = s.solveRtkArc(arcEpochs, { ...updateConfig, ...priors });
  const state = s.startRtkFilter(references, priors);
  const [rows, next] = solveEpochs;
  assert.throws(
    () => s.updateRtkEpoch({ ...state, version: state.version + 1 }, rows, updateConfig),
    (error) => error.detail?.kind === "invalidInput" && /version/.test(error.message),
  );
  const { state: held } = s.updateRtkEpoch(state, rows, updateConfig);
  const [first, second, ...others] = held.sdAmbiguityIds;
  assert.notEqual(first, second);
  assert.throws(
    () =>
      s.updateRtkEpoch({ ...held, sdAmbiguityIds: [first, first, ...others] }, next, updateConfig),
    new RegExp(`RTK ambiguity ${first} has no column or is named twice`),
  );
});

test("prepared epochs give the arc solution of the same preprocessing", () => {
  const slipped = arcEpochs.map((e, i) => ({
    ...e,
    rover: e.rover.map((row) => (i === 3 && row.satelliteId === "G05" ? { ...row, lli: 1 } : row)),
  }));
  const keys = [...satellites, "G05@rover#1", "G05@rover#2"];
  const config = {
    ...updateConfig,
    ...priors,
    wavelengthsM: scales(keys, LAMBDA),
    offsetsM: scales(keys, 0),
  };
  const whole = s.solveRtkArc(slipped, {
    ...config,
    preprocessing: { cycleSlip: "splitArc", hatchWindowCap: 100 },
  });
  const prepared = s.prepareRtkCycleSlips(slipped);
  assert.deepEqual(prepared.splitArcs, whole.splitCycleSlipArcs);
  const steps = s.solveRtkArc(s.smoothRtkCode(prepared.epochs, 100), config);
  assert.deepEqual(
    steps.epochs.map((found) => Array.from(found.reportedBaselineM)),
    whole.epochs.map((found) => Array.from(found.reportedBaselineM)),
  );
});

// --- antenna corrections and whole solutions ----------------------------------------

const BASE = [4075580, 931854, 4801568];
const TRUTH = [1.2, -0.85, 0.91];
const IDS = ["G02", "G03", "G04", "G05"];
const SATS = [
  ["G01", [15000000, 7000000, 21000000], 0],
  ["G02", [-12000000, 18000000, 19000000], 4],
  ["G03", [20000000, -10000000, 17000000], -7],
  ["G04", [-19000000, -13000000, 20000000], 9],
  ["G05", [9000000, 22000000, 16000000], -3],
];
const range = (a, b) => Math.hypot(...a.map((x, i) => x - b[i]));
const roverM = BASE.map((x, i) => x + TRUTH[i]);
const synthetic = ([sat, pos, cycles], codeError = 0) => ({
  sat,
  sdAmbiguityId: sat,
  baseCodeM: range(pos, BASE),
  basePhaseM: range(pos, BASE),
  roverCodeM: range(pos, roverM) + codeError,
  roverPhaseM: range(pos, roverM) + cycles * LAMBDA,
  baseTxPos: pos,
  roverTxPos: pos,
  pos,
});
const synthEpoch = {
  references: [synthetic(SATS[0])],
  nonref: SATS.slice(1).map((sat) => synthetic(sat)),
  dtS: 0,
};
const plainModel = {
  codeSigmaM: 0.3,
  phaseSigmaM: 0.003,
  sagnac: false,
  stochastic: "simple",
  elevationWeighting: false,
};
const floatConfig = (rest = {}) => ({
  epochs: [synthEpoch],
  base: BASE,
  ambiguityIds: IDS,
  model: plainModel,
  ...rest,
});
const fixedConfig = (rest = {}) => ({
  ...floatConfig(),
  ambiguitySatellites: Object.fromEntries(IDS.map((id) => [id, id])),
  wavelengthsM: scales(IDS, LAMBDA),
  offsetsM: scales(IDS, 0),
  ...rest,
});
const movingConfig = (rest = {}) => {
  const { base, epochs, ...common } = fixedConfig();
  const moving = epochs.map((found) => ({ basePositionM: base, ...found }));
  return { ...common, epochs: moving, ...rest };
};
const antennas = (baseUpM, roverUpM) => {
  const flat = (up) => ({
    pcoNeuM: [0, 0, up],
    noaziPcvM: [
      { zenithDeg: 0, valueM: 0 },
      { zenithDeg: 90, valueM: 0 },
    ],
  });
  return { base: flat(baseUpM), rover: flat(roverUpM) };
};

test("antenna corrections move the baseline to the reference points", () => {
  const place = s.itrfToGeodetic(new s.ItrfPositionM(...BASE));
  const [lat, lon] = [place.latRad, place.lonRad];
  const up = [Math.cos(lat) * Math.cos(lon), Math.cos(lat) * Math.sin(lon), Math.sin(lat)];
  for (const solve of [
    (rest) => s.solveRtkFloat(floatConfig(rest)).baselineM,
    (rest) => s.solveRtkFixed(fixedConfig(rest)).fixedBaselineM,
    (rest) => s.solveMovingBaseline(movingConfig(rest))[0].baselineM,
  ]) {
    const plain = solve();
    near(plain, TRUTH, 2e-3);
    assert.deepEqual(solve({ receiverAntennaCorrections: antennas(0, 0) }), plain);
    // The observations are those of the phase centers: the reference point of the rover is
    // below its phase center, and that of the base moves the baseline the other way.
    for (const [baseUp, roverUp] of [
      [0, 0.1],
      [0.08, 0],
      [0.08, 0.1],
    ]) {
      const moved = solve({ receiverAntennaCorrections: antennas(baseUp, roverUp) });
      near(
        moved,
        Array.from(plain, (x, i) => x + (baseUp - roverUp) * up[i]),
        3e-3,
      );
    }
  }
});

test("a fixed solution gives its integers, residuals and search", () => {
  const residualOptions = { thresholdSigma: 5, maxExclusions: 1 };
  using solution = s.solveRtkFixed(fixedConfig({ residualOptions }));
  assert.equal(solution.integerStatus, "Fixed");
  assert.deepEqual(solution.fixedAmbiguitiesCycles, { G02: 4, G03: -7, G04: 9, G05: -3 });
  for (const [id, cycles] of Object.entries(solution.fixedAmbiguitiesCycles)) {
    near([solution.fixedAmbiguitiesM[id]], [cycles * LAMBDA], 1e-12);
  }
  assert.deepEqual(solution.freeAmbiguitiesM, {});
  assert.deepEqual(solution.ambiguityIds, IDS);
  assert.deepEqual(solution.ambiguitySatellites, Object.fromEntries(IDS.map((id) => [id, id])));
  assert.ok(solution.iterations >= 1);
  assert.equal(solution.nObservations, 8);
  assert.deepEqual(
    solution.residuals.map((row) => row.satelliteId),
    IDS,
  );
  const phases = solution.residuals.map((row) => row.phaseM);
  near([solution.phaseRmsM], [Math.sqrt(phases.reduce((sum, x) => sum + x * x, 0) / 4)], 1e-12);
  assert.ok(solution.phaseRmsM < 1e-3 && solution.weightedRmsM < 1 && solution.codeRmsM < 0.01);

  const check = solution.residualValidation;
  assert.deepEqual([check.thresholdSigma, check.maxExclusions], [5, 1]);
  assert.deepEqual([check.excludedSats, check.exclusions], [[], []]);
  assert.equal(s.solveRtkFixed(fixedConfig()).residualValidation, undefined);

  const { search } = solution;
  assert.equal(search.integerRatio, solution.integerRatio);
  assert.deepEqual([...search.ambiguityOrder].sort(), IDS);
  assert.deepEqual(search.ambiguityOffsetsM, scales(IDS, 0));
  using float = solution.floatSolution();
  assert.deepEqual(float.baselineM, solution.floatBaselineM);
  assert.deepEqual(float.ambiguityIds, IDS);
  assert.equal(float.residuals.length, 4);
  assert.equal(float.baselineCovarianceM2.length, 9);
  assert.equal(float.ambiguityCovarianceM2.length, 16);
  for (const id of IDS) {
    near([search.floatAmbiguitiesCycles[id]], [float.ambiguitiesM[id] / LAMBDA], 1e-9);
  }
  const variances = search.ambiguityOrder.map(
    (id, i) =>
      search.ambiguityCovarianceCycles2.flat()[i * 5] /
      float.ambiguityCovarianceM2[IDS.indexOf(id) * 5],
  );
  near(variances, Array(4).fill(1 / LAMBDA ** 2), 1e-6);
});

test("an excluded satellite is named with its residual", () => {
  const position = [2000000, 14000000, 22000000];
  const all = [...IDS, "G06"];
  using solution = s.solveRtkFixed(
    fixedConfig({
      epochs: [
        { ...synthEpoch, nonref: [...synthEpoch.nonref, synthetic(["G06", position, 0], 60)] },
      ],
      ambiguityIds: all,
      ambiguitySatellites: Object.fromEntries(all.map((id) => [id, id])),
      wavelengthsM: scales(all, LAMBDA),
      offsetsM: scales(all, 0),
      residualOptions: { thresholdSigma: 5, maxExclusions: 1 },
    }),
  );
  const check = solution.residualValidation;
  assert.deepEqual(check.excludedSats, ["G06"]);
  const [outlier] = check.exclusions;
  assert.deepEqual([outlier.satelliteId, outlier.kind, outlier.epochIndex], ["G06", "code", 0]);
  near([outlier.normalizedResidual], [outlier.residualM / outlier.sigmaM], 1e-9);
  assert.ok(Math.abs(outlier.normalizedResidual) > 5);
});

test("a moving epoch gives its whole solution", () => {
  const [found] = s.solveMovingBaseline(movingConfig());
  using solution = found.solution();
  assert.deepEqual(solution.fixedBaselineM, found.baselineM);
  assert.equal(solution.fixedAmbiguitiesCycles.G03, -7);
  assert.deepEqual(solution.ambiguityIds, IDS);
  assert.equal(solution.residualValidation, undefined);
});

// --- baselines from files -----------------------------------------------------------

const observations = (name) =>
  s.parseRinexObs(fixture(`obs/${name}00DEU_R_20201770000_01D_30S_MO_120epoch.rnx`));

test("a baseline from files takes every source", () => {
  using sp3 = s.loadSp3(fixture("sp3/made_up_day_20201770000_01D_05M.sp3"));
  using baseObs = observations("WTZR");
  using roverObs = observations("WTZZ");
  using handle = sp3.asEphemerisSource();
  using own = new s.EphemerisFunctionSource((satellite, t) => {
    const found = handle.positionOptionalClockSelectedAtJ2000S(satellite, t, t).value;
    return { positionEcefM: found.positionEcefM, clockS: found.clockS };
  });
  const arcOptions = { maxEpochs: 20, includePredictionTime: false };
  const options = { positionTolM: 1e-4, ambiguityTolM: 1e-4, maxIterations: 10 };
  const config = {
    baseM: [4075580.3111, 931854.0543, 4801568.2808],
    model: { ...plainModel, codeSigmaM: 2, phaseSigmaM: 0.01, sagnac: true },
    arcOptions,
    opts: { float: options, fixed: options },
  };
  const baseline = (source) =>
    s.solveStaticRinexRtkBaseline(source, baseObs, roverObs, config).floatSolution.baselineM;
  const wide = (source) =>
    s.solveWideLaneFixedRinexRtkBaseline(source, baseObs, roverObs, config).floatBaselineM;
  const plain = baseline(sp3);
  const plainWide = wide(sp3);
  for (const source of [handle, own]) {
    near(baseline(source), plain, 1e-5);
    near(wide(source), plainWide, 1e-5);
  }
  const counts = (source) => [
    s.buildRinexRtkArc(source, baseObs, roverObs, arcOptions).epochs.length,
    s.buildDualFrequencyRinexRtkArc(source, baseObs, roverObs, arcOptions).epochs.length,
  ];
  assert.deepEqual(counts(own), counts(sp3));

  const failure = new Error("no states");
  using failing = new s.EphemerisFunctionSource(() => {
    throw failure;
  });
  for (const call of [baseline, wide, counts]) {
    assert.throws(
      () => call(failing),
      (thrown) => thrown === failure,
    );
  }
  assert.throws(() => baseline("nav"), /EphemerisSource/);
});
