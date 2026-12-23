// Values that are not stated, out of range or misspelled.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import * as s from "../pkg-node/sidereon.js";

const fixture = (name) => readFileSync(new URL(`fixtures/${name}`, import.meta.url));
const observations = [1, 2, 3, 4, 5].map((prn) => ({
  satelliteId: `G0${prn}`,
  pseudorangeM: 22e6,
}));
const state = {
  epochS: 0,
  positionKm: [7000, 0, 0],
  velocityKmS: [0, 7.5, 1],
  timesS: [0, 5400],
};

test("a null method is the default method", () => {
  const position = (request) => Array.from(s.propagateState({ ...state, ...request }).positionKm);
  assert.deepEqual(position({ method: null }), position({}));
  assert.notDeepEqual(position({ method: s.IntegrationMethod.DormandPrince54 }), position({}));

  const covariance = new Float64Array(36);
  for (let i = 0; i < 6; i++) covariance[7 * i] = 1e-6;
  const nodes = (request) =>
    Array.from(s.propagateCovariance({ ...state, covariance, ...request }).covariance);
  assert.deepEqual(nodes({ method: null }), nodes({}));
  assert.notDeepEqual(nodes({ method: s.IntegrationMethod.DormandPrince54 }), nodes({}));

  using initial = new s.CartesianState(0, Float64Array.of(7000, 0, 0), Float64Array.of(0, 7.5, 1));
  const final = (integratorOptions) => {
    using propagator = new s.StatePropagator(initial, { integratorOptions });
    using result = propagator.propagateTo(5400);
    using last = result.finalState;
    return Array.from(last.positionKm);
  };
  assert.deepEqual(final({ method: null }), final({}));
});

test("a gravitational parameter must be positive", () => {
  const covariance = new Float64Array(36);
  for (const muKm3S2 of [0, -1, NaN, Infinity]) {
    assert.throws(() => s.propagateState({ ...state, muKm3S2 }), RangeError);
    assert.throws(() => s.propagateCovariance({ ...state, covariance, muKm3S2 }), RangeError);
  }
});

test("Instant.fromUtc refuses times and fields outside its range", () => {
  const last = s.Instant.fromUtc(9999, 12, 31, 23, 59, 59.999999);
  assert.equal(last.unixMicros, 253402300799999999n);
  for (const fields of [
    [9999, 12, 31, 23, 59, 59.9999999],
    [10000, 1, 1],
    [2020, 4294967297, 1],
    [2020.9, 1, 1],
    [2020, 1.5, 1],
    [2020, 1, 1, 0.5],
    [NaN, 1, 1],
  ]) {
    assert.throws(() => s.Instant.fromUtc(...fields), RangeError, String(fields));
  }
});

test("integer arguments are neither wrapped nor cut", () => {
  assert.throws(() => s.JulianDate.fromUtcCivil(2020, 2 ** 32 + 1, 1), RangeError);
  assert.throws(() => s.leapSeconds(2020.5, 1, 1), /year must be an integer/);
  assert.throws(() => s.glonassFdmaChannel(2 ** 16 + 1), RangeError);
  assert.throws(() => s.j2000SecondsToCivil(2n ** 64n), RangeError);
  assert.throws(() => s.Instant.fromUnixMicros(-(2n ** 63n) - 1n), RangeError);
  assert.equal(s.Instant.fromUnixMicros(-(2n ** 63n)).unixMicros, -(2n ** 63n));

  const sp3 = s.loadSp3(fixture("sp3/g02_ecef_two_epoch.sp3"));
  for (const index of [2 ** 32, 0.7, NaN, -1]) {
    assert.throws(() => sp3.state("G02", index), RangeError, String(index));
  }
  const batch = sp3.solveSppBatch([
    { observations, tRxJ2000S: 0, tRxSecondOfDayS: 0, dayOfYear: 1 },
  ]);
  assert.equal(batch.isOk(0), false);
  for (const index of [2 ** 32, 0.7, NaN, 1]) {
    assert.throws(() => batch.isOk(index), RangeError, String(index));
  }
});

test("a coarse search that memory cannot hold is refused, and the module goes on", () => {
  const sp3 = s.loadSp3(fixture("sp3/g02_ecef_two_epoch.sp3"));
  const nav = s.loadRinexNav(fixture("nav/ESBC00DNK_R_20201770000_01D_MN.rnx"));
  const store = new s.SbasCorrectionStore();
  const request = { observations, tRxJ2000S: 0, tRxSecondOfDayS: 0, dayOfYear: 1 };
  for (const coarseSearchSeeds of [2 ** 27, 2 ** 32 - 1]) {
    const seeded = { ...request, coarseSearchSeeds };
    for (const solve of [
      () => sp3.solveSpp(seeded),
      () => sp3.solveSppBatch([seeded]),
      () => sp3.solveSppBatch([request], { coarseSearchSeeds }),
      () => nav.solveBroadcast(seeded),
      () => s.solveSppSbas(nav, store, "S29", seeded),
    ]) {
      for (let i = 0; i < 20; i++) {
        assert.throws(solve, (error) => {
          assert.ok(error instanceof RangeError, String(error));
          assert.match(error.message, /coarseSearchSeeds/);
          return true;
        });
      }
    }
  }
  assert.equal(sp3.epochCount, 2);

  const t0 = { year: 2020, month: 6, day: 25, hour: 1, minute: 0, second: 0 };
  const window = { t0, t1: { ...t0, hour: 2 }, cadenceS: 1e-9, model: "circular_secular" };
  for (const [name, call] of [
    ["numSamples", () => s.replica(1n, { numSamples: 2 ** 32 - 1 })],
    ["nD", () => s.Ecom2SolarRadiationPressure.parameterNames(1e9, 1)],
    ["nB", () => s.Ecom2SolarRadiationPressure.parameterNames(1, 1e9)],
    ["stepS", () => s.sampleBroadcastEphemeris(nav, ["G01"], 0, 3600, 1e-9)],
    ["stepS", () => s.sampleSp3Ephemeris(sp3, ["G02"], 0, 3600, 1e-9)],
    ["cadenceS", () => s.fitReducedOrbitSp3(sp3, "G02", window)],
  ]) {
    assert.throws(call, (error) => error instanceof RangeError && error.message.includes(name));
  }
});

test("referenceSensor is refused without the mode that uses it", () => {
  const sensors = [
    [0, 0],
    [100, 0],
    [0, 100],
    [100, 100],
  ].map((positionM) => ({ positionM }));
  const times = [30, 40].map((x) => x / 340);
  const arrivals = sensors.map(({ positionM }) =>
    Math.hypot(times[0] - positionM[0] / 340, times[1] - positionM[1] / 340),
  );
  s.locateSource(sensors, arrivals, 340, { mode: "tdoa", referenceSensor: 3 });
  for (const mode of [undefined, "toa"]) {
    assert.throws(
      () => s.locateSource(sensors, arrivals, 340, { mode, referenceSensor: 3 }),
      /referenceSensor needs mode "tdoa"/,
    );
    for (const referenceSensor of [0, null])
      s.locateSource(sensors, arrivals, 340, { mode, referenceSensor });
  }
});

test("a leap-second epoch keeps its fraction", () => {
  const text = fixture("sp3/g02_ecef_two_epoch.sp3")
    .toString()
    .replace("%c M  cc GPS", "%c M  cc UTC")
    .replace(/^#dP.{28}/m, "#dP2016 12 31 23 59 60.25000000")
    .replace("*  2026  4 30  9 45  0.00000000", "*  2016 12 31 23 59 60.25000000")
    .replace("*  2026  4 30 10  0  0.00000000", "*  2017  1  1  0 15  0.00000000");
  const sp3 = s.loadSp3(new TextEncoder().encode(text));
  // The second after 23:59:59 is that of the following midnight.
  assert.equal(sp3.declaredStartJ2000Seconds, 536500800.25);
});

test("null where a list is required is named", () => {
  assert.throws(() => s.summarizeCatalogSources(null), /source outcomes.*null/);
  const sp3 = s.loadSp3(fixture("sp3/g02_ecef_two_epoch.sp3"));
  assert.throws(() => sp3.solveSppBatch(null), /SPP batch epochs.*null/);
});
