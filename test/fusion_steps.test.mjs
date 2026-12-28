// The steps of the inertial filter as calls of their own, and tight updates over any source.

import assert from "node:assert/strict";
import { test } from "node:test";

import * as s from "../pkg-node/sidereon.js";
import { fixture } from "./helpers.mjs";

const FORCE = [0.3, -0.2, 9.7];
const RATE = [0.01, -0.02, 0.03];
const kinematics = { specificForceBodyMps2: FORCE, angularRateBodyRps: RATE };
const nominal = {
  tJ2000S: 0,
  positionEcefM: [6378137, 0, 0],
  velocityEcefMps: [1, 2, 3],
  attitudeBodyToEcef: [1, 0, 0, 0, 1, 0, 0, 0, 1],
};
const identity = (n, scale = 1) =>
  Array.from({ length: n }, (_, i) => Array.from({ length: n }, (_, j) => (i === j ? scale : 0)));
const transpose = (a) => a[0].map((_, j) => a.map((row) => row[j]));
const times = (a, b) =>
  a.map((row) => b[0].map((_, j) => row.reduce((t, x, k) => t + x * b[k][j], 0)));
const plus = (a, b, factor = 1) => a.map((row, i) => row.map((x, j) => x + factor * b[i][j]));
const near = (actual, expected, tolerance) => {
  const [a, b] = [actual.flat(), expected.flat()];
  assert.equal(a.length, b.length);
  a.forEach((x, i) => assert.ok(Math.abs(x - b[i]) <= tolerance, `[${i}] ${x} is not ${b[i]}`));
};

/** Two correlated rows: the x position and the sum of y position and z velocity. */
function rows(n = 15) {
  const design = [Array(n).fill(0), Array(n).fill(0)];
  design[0][0] = design[1][1] = design[1][5] = 1;
  return {
    innovation: [0.5, -0.25],
    design,
    measurementCovariance: [
      [1, 0.2],
      [0.2, 2],
    ],
  };
}

test("a covariance of any size is checked and repaired", () => {
  const good = [
    [1, 0, 0],
    [0, 2, 0],
    [0, 0, 3],
  ];
  assert.equal(s.fusionCovarianceIsPositiveSemidefinite(good), true);
  assert.deepEqual(s.reprojectFusionCovariance(good), good);
  // One dimension of two has a variance; the other is zero up to rounding.
  const rounded = [
    [1, 1 + 2 ** -52],
    [1 + 2 ** -52, 1],
  ];
  const repaired = s.reprojectFusionCovariance(rounded);
  assert.equal(s.fusionCovarianceIsPositiveSemidefinite(repaired), true);
  assert.equal(repaired[0][1], repaired[1][0]);
  near(repaired, rounded, 1e-14);

  const bad = [
    [1, 0],
    [0, -1],
  ];
  assert.equal(s.fusionCovarianceIsPositiveSemidefinite(bad), false);
  assert.throws(() => s.reprojectFusionCovariance(bad));
  for (const call of [s.fusionCovarianceIsPositiveSemidefinite, s.reprojectFusionCovariance]) {
    assert.throws(() => call([]), /covariance.*must not be empty/);
    assert.throws(() => call([[1, 0]]), /1 rows of 1 numbers/);
  }
});

test("the error state model", () => {
  for (const [layout, n] of [
    ["fifteen", 15],
    ["twentyOne", 21],
  ]) {
    const found = s.linearizeErrorState(nominal, kinematics, "mems", 0.5, { layout });
    const { systemMatrix, transitionMatrix, processNoise } = found;
    assert.deepEqual([systemMatrix.length, systemMatrix[0].length], [n, n]);
    assert.equal(found.dtS, 0.5);
    near(
      systemMatrix.slice(0, 3).map((row) => row.slice(3, 6)),
      identity(3),
      0,
    );
    const step = systemMatrix.map((row) => row.map((x) => x * 0.5));
    near(transitionMatrix, plus(plus(identity(n), step), times(step, step), 0.5), 1e-15);
    assert.deepEqual(s.errorStateTransitionMatrix(systemMatrix, 0.5), transitionMatrix);
    assert.deepEqual(s.errorStateProcessNoise("mems", 0.5, layout), processNoise);
    assert.ok(processNoise[3][3] > 0);
    near(
      s.predictErrorStateCovariance(identity(n, 4), transitionMatrix, processNoise),
      plus(
        times(times(transitionMatrix, identity(n, 4)), transpose(transitionMatrix)),
        processNoise,
      ),
      1e-9,
    );
  }
  const turn = [0, -1, 0, 1, 0, 0, 0, 0, 1];
  const biases = (options) =>
    s
      .linearizeErrorState(nominal, kinematics, "mems", 0.5, options)
      .systemMatrix.slice(3, 6)
      .map((row) => row.slice(9, 12));
  const matrix = [turn.slice(0, 3), turn.slice(3, 6), turn.slice(6)];
  near(biases({ imuToBodyDcm: turn }), times(biases(), matrix), 1e-15);
  assert.throws(() => biases({ imuToBodyDcm: turn.map((x) => 2 * x) }));
  assert.throws(() => biases({ imuToBody: turn }), /imuToBody/);
});

test("a correction with stated rows", () => {
  const state = { ...nominal, covariance: identity(15, 4) };
  const stated = rows();
  const { state: after, report } = s.correctFusionStateEkf(state, stated);
  const { design, measurementCovariance: noise } = stated;
  const prior = state.covariance;
  assert.equal(report.applied, true);
  assert.equal(report.acceptedRows, 2);
  near(
    report.innovationCovariance,
    plus(times(times(design, prior), transpose(design)), noise),
    1e-14,
  );
  const gain = report.kalmanGain;
  near(times(gain, report.innovationCovariance), times(prior, transpose(design)), 1e-13);
  near(
    [report.dx],
    transpose(
      times(
        gain,
        stated.innovation.map((x) => [x]),
      ),
    ),
    1e-14,
  );
  const left = plus(identity(15), times(gain, design), -1);
  const joseph = plus(
    times(times(left, prior), transpose(left)),
    times(times(gain, noise), transpose(gain)),
  );
  near(after.covariance, joseph, 1e-13);
  near(s.josephCovarianceUpdate(prior, design, gain, noise), joseph, 1e-13);
  for (let empty = 0; empty < 4; empty += 1) {
    const args = [prior, design, gain, noise].with(empty, []);
    assert.throws(() => s.josephCovarianceUpdate(...args), Error);
  }
  assert.throws(() => s.josephCovarianceUpdate([], [], [], []), /must not be empty/);

  // The rows are linear, so the unscented update gives the same.
  const unscented = s.correctFusionStateUkf(state, stated);
  near(unscented.report.dx, report.dx, 1e-9);
  near(unscented.state.covariance, after.covariance, 1e-9);

  const applied = s.applyErrorState(nominal, report.dx);
  assert.deepEqual(applied.positionEcefM, after.positionEcefM);
  assert.deepEqual(applied.velocityEcefMps, after.velocityEcefMps);
  assert.notDeepEqual(applied.positionEcefM, nominal.positionEcefM);
});

test("a refused correction leaves the state", () => {
  const state = { ...nominal, covariance: identity(15, 4) };
  const stated = rows();
  const options = { jointInnovationGateProbability: 0.01 };
  for (const correct of [s.correctFusionStateEkf, s.correctFusionStateUkf]) {
    const far = { ...stated, innovation: [500, -250] };
    const { state: after, report } = correct(state, far, options);
    assert.equal(report.applied, false);
    assert.deepEqual(after.covariance, state.covariance);
    assert.deepEqual(Array.from(after.positionEcefM), nominal.positionEcefM);
    for (const bad of [
      { innovation: [], design: [], measurementCovariance: [] },
      { ...stated, design: stated.design.map((row) => row.slice(1)) },
      { ...stated, measurementCovariance: identity(2, 0) },
      { ...stated, innovation: [NaN, 0] },
    ]) {
      assert.throws(() => correct(state, bad));
    }
  }
});

test("scale factors are part of the state of 21 dimensions", () => {
  const design = [Array(21).fill(0), Array(21).fill(0)];
  design[0][15] = design[1][20] = 1;
  const { state: after } = s.correctFusionStateEkf(
    { ...nominal, covariance: identity(21, 4) },
    { innovation: [1e-3, 2e-3], design, measurementCovariance: identity(2) },
  );
  near(after.accelScaleFactor.map(Math.abs), [8e-4, 0, 0], 1e-15);
  near(after.gyroScaleFactor.map(Math.abs), [0, 0, 1.6e-3], 1e-15);
});

// --- tight updates over any source ----------------------------------------------------

const sp3 = s.loadSp3(fixture("GRG0MGXFIN_20201760000_01D_15M_ORB.SP3"));
const handle = sp3.asEphemerisSource();
const T = 646272000;
const epoch = {
  tJ2000S: T,
  observations: [{ satelliteId: "G08", pseudorangeM: 23825519.8, pseudorangeSigmaM: 3 }],
};
const filterAtStation = () =>
  new s.GnssInsFilter({
    initialState: { ...nominal, tJ2000S: T, positionEcefM: [4484128, 550582, 4487561] },
    layout: "fifteen",
    covarianceDiagonal: Array(15).fill(10),
    imuSpec: "mems",
    timeSync: { imuCapacity: 4, checkpointCapacity: 4 },
  });
const updates = {
  direct: (filter, source) => filter.updateTight(source, epoch),
  recorded: (filter, source, history) => filter.updateTightRecorded(source, epoch, history),
  timeSync: (filter, source) => filter.updateTightTimeSync(source, epoch),
};

test("a tight update takes every source", () => {
  const own = new s.EphemerisFunctionSource((satellite, t) => {
    const found = handle.positionOptionalClockSelectedAtJ2000S(satellite, t, t).value;
    return { positionEcefM: found.positionEcefM, clockS: found.clockS };
  });
  for (const update of Object.values(updates)) {
    const result = (source) => {
      using filter = filterAtStation();
      using history = s.FusionRtsHistoryBuilder.fromFilter(filter);
      update(filter, source, history);
      return Array.from(filter.state().positionEcefM);
    };
    const plain = result(sp3);
    assert.notDeepEqual(plain, [4484128, 550582, 4487561]);
    assert.deepEqual(result(handle), plain);
    near(result(own), plain, 1e-6);
    assert.throws(() => result("nav"), /EphemerisSource/);
  }
});

test("a failed tight update leaves the filter and the history", () => {
  const failure = new Error("no states");
  const failing = new s.EphemerisFunctionSource(() => {
    throw failure;
  });
  using filter = filterAtStation();
  using history = s.FusionRtsHistoryBuilder.fromFilter(filter);
  const before = filter.encodeState();
  const epochs = history.finish().epochCount;
  for (const update of Object.values(updates)) {
    assert.throws(
      () => update(filter, failing, history),
      (thrown) => thrown === failure,
    );
    assert.deepEqual(filter.encodeState(), before);
    assert.equal(history.finish().epochCount, epochs);
  }
  assert.equal(filter.updateTightRecorded(sp3, epoch, history).applied, true);
});
