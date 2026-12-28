// Checks of precise products: coverage, clock records, a reference series, loose samples,
// and the values that a solve or a fit takes from a product.

import assert from "node:assert/strict";
import { test } from "node:test";

import * as s from "../pkg-node/sidereon.js";
import { fixture, fixtureText } from "./helpers.mjs";

const NAME = "sp3/IGS0OPSFIN_20240050000_01D_15M_ORB_G03_G04_G05.SP3";
const bytesOf = (text) => new TextEncoder().encode(text);

/** The product with the record of a satellite at an epoch replaced, or left out. */
function edited(epochIndex, satellite, replace) {
  let epoch = -1;
  const lines = fixtureText(NAME)
    .split("\n")
    .flatMap((line) => {
      if (line.startsWith("*")) epoch += 1;
      return epoch === epochIndex && line.startsWith(`P${satellite}`) ? replace(line) : [line];
    });
  return s.loadSp3(bytesOf(lines.join("\n")));
}

/** States of a satellite between the epochs of a product, moved by an offset. */
function references(product, satellite, offset = [0, 0, 0], clockOffsetS = 0) {
  const times = product.epochsJ2000Seconds().slice(20, 26);
  return [...times].map((time) => {
    const state = product.interpolate(satellite, Float64Array.of(time + 100));
    return {
      tJ2000S: time + 100,
      positionEcefM: offset.map((value, axis) => state.positionM[axis] + value),
      clockS: state.clockS[0] + clockOffsetS,
    };
  });
}

test("a satellite is covered from its first to its last record", () => {
  using product = s.loadSp3(fixture(NAME));
  const { grid, satellites } = product.satelliteCoverage();
  assert.deepEqual(grid, {
    intervalS: 900,
    agreesWithHeader: true,
    outOfOrder: [],
    unplaced: [],
  });
  assert.deepEqual(
    satellites.map(({ satellite }) => satellite),
    product.satellites,
  );
  const of = (name) => satellites.find(({ satellite }) => satellite === name);
  const { positions, clocks, declared } = of("G05");
  const bare = of("G03");
  assert.equal(declared, true);
  assert.equal(clocks.isComplete, true);
  assert.deepEqual([bare.clocks.epochs, bare.clocks.spans], [0, []]);
  assert.equal(positions.isComplete, true);
  assert.equal(positions.spans[0].epochs, product.epochCount);
  assert.deepEqual(positions.gaps, []);
});

test("a missing record splits the coverage, and a clock can stay without a position", () => {
  using product = edited(10, "G04", (line) => [
    `${line.slice(0, 4)}${"0.000000".padStart(14).repeat(3)}${line.slice(46)}`,
  ]);
  const found = product.satelliteCoverage().satellites.find(({ satellite }) => satellite === "G04");
  const ends = found.positions.spans.map(({ firstIndex, lastIndex }) => [firstIndex, lastIndex]);
  assert.deepEqual(ends, [
    [0, 9],
    [11, product.epochCount - 1],
  ]);
  assert.deepEqual(found.positions.gaps, [{ afterIndex: 9, beforeIndex: 11, missingEpochs: 1 }]);
  assert.equal(found.positions.isComplete, false);
  assert.equal(found.clocks.isComplete, true);
  assert.equal(found.positions.spans[1].firstInstant.scale, "GPST");

  using whole = s.loadSp3(fixture(NAME));
  const [record, ...others] = product.clockRecordsAt(10);
  assert.deepEqual(others, []);
  assert.deepEqual(product.clockRecord("G04", 10), record);
  assert.equal(record.satellite, "G04");
  assert.equal(record.clockS, whole.state("G04", 10).clockS);
  assert.equal(record.velocityMS, null);
  assert.deepEqual(product.clockRecordsAt(9), []);
  assert.throws(() => product.clockRecord("G04", 9));
  assert.throws(() => product.clockRecordsAt(product.epochCount));

  using without = edited(10, "G04", () => []);
  const gone = without.satelliteCoverage().satellites.find(({ satellite }) => satellite === "G04");
  assert.equal(gone.clocks.gaps.length, 1);
});

test("a source agrees with its own states", () => {
  using product = s.loadSp3(fixture(NAME));
  const reference = references(product, "G05");
  using table = s.PreciseEphemerisInterpolant.fromSp3(product);
  const own = new s.EphemerisFunctionSource((satellite, time) => {
    const state = product.interpolate(satellite, Float64Array.of(time));
    return { positionEcefM: [...state.positionM], clockS: state.clockS[0] };
  });
  for (const source of [product, table, own]) {
    const found = s.comparePositionSeries(source, "G05", reference);
    assert.equal(found.epochs.length, reference.length);
    assert.deepEqual([found.maxDistanceM, found.rmsDistanceM], [0, 0]);
    assert.equal(found.maxClockDifferenceS, 0);
  }
  own.free();
});

test("the differences are those of the source less the reference", () => {
  using product = s.loadSp3(fixture(NAME));
  const moved = references(product, "G05", [-3, -4, 0], 1e-6);
  const found = s.comparePositionSeries(product, "G05", moved);
  const [first] = found.epochs;
  assert.ok(Math.abs(first.positionDifferenceM[0] - 3) < 1e-7);
  assert.ok(Math.abs(first.distanceM - 5) < 1e-7);
  assert.ok(Math.abs(first.clockDifferenceS + 1e-6) < 1e-17);
  assert.deepEqual(first.referencePositionM, moved[0].positionEcefM);
  assert.ok(Math.abs(found.rmsDistanceM - 5) < 1e-7);
  assert.ok(Math.abs(found.maxClockDifferenceS - 1e-6) < 1e-17);

  const { tJ2000S, positionEcefM } = moved[0];
  const alone = s.comparePositionSeries(product, "G05", [{ tJ2000S, positionEcefM }]);
  assert.equal(alone.maxClockDifferenceS, null);
  assert.equal(alone.epochs[0].referenceClockS, null);
  assert.equal(typeof alone.epochs[0].clockS, "number");
  const unknown = { tJ2000S, positionEcefM, clockS: NaN };
  assert.throws(() => s.comparePositionSeries(product, "G05", [unknown]), /reference\[0\]\.clockS/);
  assert.throws(() => s.comparePositionSeries(product, "G05", []), /reference must not be empty/);
  assert.throws(() => s.comparePositionSeries(product, "G05", [{ tJ2000S: 0, positionEcefM }]));
  assert.throws(() => s.comparePositionSeries("x", "G05", moved), /EphemerisSource/);

  // An epoch before the first record is compared where the source extrapolates.
  const early = [{ tJ2000S: product.epochsJ2000Seconds()[0] - 60, positionEcefM }];
  assert.throws(() => s.comparePositionSeries(product, "G05", early), /epoch out of range/);
  using extrapolating = product.withExtrapolate(true);
  assert.equal(s.comparePositionSeries(extrapolating, "G05", early).epochs.length, 1);
});

test("loose samples are checked as those of a product", () => {
  using product = s.loadSp3(fixture(NAME));
  const samples = s.sp3PreciseEphemerisSamples(product);
  assert.deepEqual(s.checkSampleContinuity(samples), product.checkContinuity());
  const slow = [{ explicitMaxSpeedMS: 1 }, null, null, null];
  const report = s.checkSampleContinuity(samples, ...slow);
  assert.deepEqual(report, product.checkContinuity(...slow));
  assert.ok(report.defects.length > 0);
  assert.throws(() => s.checkSampleContinuity([]), /samples must not be empty/);
  const [first, second] = samples;
  const utc = { ...second, epoch: undefined, instant: { ...second.instant, scale: "UTC" } };
  assert.throws(() => s.checkSampleContinuity([first, utc]), /one time scale/);
});

test("the variances of a solve go with the samples", () => {
  using product = s.loadSp3(fixture(NAME));
  const samples = s.sp3PreciseEphemerisSamples(product);
  const variances = s.sp3PreciseEphemerisPositioningAccuracySamples(product);
  assert.deepEqual(
    variances.map(({ sat, epoch }) => [sat, epoch]),
    samples.map(({ sat, epoch }) => [sat, epoch]),
  );
  const states = s.sp3PreciseEphemerisAccuracySamples(product);
  const index = states.findIndex(
    ({ positionVarianceM2 }) => positionVarianceM2[0].kind === "known",
  );
  assert.ok(index >= 0);
  const [solve, stated] = [variances, states].map(
    (rows) => rows[index].positionVarianceM2[0].value,
  );
  assert.ok(Math.abs(solve / stated - 1) < 1e-6);
});

test("an Earth-fixed state is turned to inertial axes", () => {
  const eop = (mjd) => new s.Iers2010EopSample(mjd, 0.1, 0.2, -0.25, 0.001, 0, 0);
  using provider = new s.Iers2010EarthOrientationProvider([59025, 59026, 59027].map(eop));
  using orientation = provider.orientationAtUtcMjd(59026, 0);
  const sample = {
    sat: "G01",
    epoch: 646401618,
    positionEcefM: [2e7, 1e7, 1.5e7],
    velocityEcefMS: [0, 0, 0],
  };
  using state = s.sp3EcefStateToEci(sample, orientation);
  const matrix = [...orientation.itrfToGcrfMatrix()].flat();
  for (const axis of [0, 1, 2]) {
    const row = matrix.slice(3 * axis, 3 * axis + 3);
    const expected = row.reduce((sum, value, i) => sum + value * sample.positionEcefM[i], 0) / 1e3;
    assert.ok(Math.abs(state.positionKm[axis] - expected) < 1e-8);
  }
  // The Earth carries a point that stands still on it.
  const speed = Math.hypot(...state.velocityKmS);
  assert.ok(Math.abs(speed - 7.292115e-5 * Math.hypot(2e4, 1e4)) < 1e-2);
  assert.ok(Math.abs(state.epochTdbSeconds - (sample.epoch + 51.184)) < 0.01);
});

test("the offsets of a receiver clock make a phase series", () => {
  const line = (content, label) => `${content.padEnd(60)}${label}\n`;
  const text = [
    line("     3.04           OBSERVATION DATA    G", "RINEX VERSION / TYPE"),
    line("test", "MARKER NAME"),
    line("G    1 C1C", "SYS / # / OBS TYPES"),
    line("  2022     6     8    10     0    0.0000000     GPS", "TIME OF FIRST OBS"),
    line("", "END OF HEADER"),
    `${"> 2022 06 08 10 00  0.0000000  0  1".padEnd(41)} 0.000001500000\nG02  20000000.000\n`,
    "> 2022 06 08 10 00 30.0000000  0  1\nG02  20000001.000\n",
    `${"> 2022 06 08 10 01  0.0000000  0  1".padEnd(41)}-0.000002500000\nG02  20000002.000\n`,
  ].join("");
  using observations = s.parseRinexObs(bytesOf(text));
  const values = s.receiverClockPhaseDeviations(observations);
  assert.deepEqual(values, [1.5e-6, null, -2.5e-6]);
});
