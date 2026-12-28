// Inputs on which calls of 4.6.0 returned wrong or non-finite values or stopped
// the module.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import * as s from "../pkg-node/sidereon.js";

const fixture = (name) => readFileSync(new URL(`fixtures/${name}`, import.meta.url));

test("a tide displacement beyond the double range is refused", () => {
  const station = Float64Array.of(4075578.385, 931852.89, 4801570.154);
  const moon = Float64Array.of(-179996231.92, -312468450.131, -169288918.592);
  assert.throws(
    () => s.solidEarthTide(station, 2020, 6, 24, 1, Float64Array.of(1e-150, 0, 0), moon),
    Error,
  );
});

test("calendar dates of any second count are proleptic Gregorian", () => {
  // The Gregorian calendar repeats every 400 years of 146,097 days.
  const cycle = 146_097n * 86_400n;
  using near = s.j2000SecondsToCivil(1_000_000_000n);
  for (const cycles of [20n, 1_000n, 100_000n]) {
    using far = s.j2000SecondsToCivil(1_000_000_000n - cycles * cycle);
    assert.equal(BigInt(near.year) - BigInt(far.year), cycles * 400n);
    for (const field of ["month", "day", "hour", "minute", "second"]) {
      assert.equal(far[field], near[field], `${field} ${cycles}`);
    }
  }
});

test("a regional geoid grid is finite at every finite longitude", () => {
  using grid = new s.GeoidGrid(40, 10, 1, 1, 2, 3, new Float64Array(6).fill(7.5));
  const latitude = (41 * Math.PI) / 180;
  for (const longitude of [3e306, -1e308, Number.MAX_VALUE]) {
    assert.equal(grid.undulationRad(latitude, longitude), 7.5);
    assert.deepEqual([...grid.undulationsRad(Float64Array.of(latitude, longitude))], [7.5]);
  }
});

test("a longitude beyond 2^55 rad is reduced as the exact number", () => {
  const values = Float64Array.of(0, 10, 25, 7, 0, 0, 10, 25, 7, 0);
  using grid = new s.GeoidGrid(40, -180, 1, 90, 2, 5, values);
  const turn = 62831853071795864769252867665590057683943n; // 2 pi in units of 1e-40
  const scale = 10n ** 40n;
  for (const longitude of [2 ** 55, -(2 ** 60), 1e17]) {
    let rest = (BigInt(longitude) * scale) % turn;
    if (rest > turn / 2n) rest -= turn;
    if (rest < -turn / 2n) rest += turn;
    const near = Number(rest) / 1e40;
    const difference = grid.undulationRad(0.71, longitude) - grid.undulationRad(0.71, near);
    assert.ok(Math.abs(difference) < 1e-12, `${longitude}: ${difference}`);
  }
});

test("a RAIM state correction or test statistic beyond the double range is refused", () => {
  for (const [residualM, column] of [
    [1e200, 1e-150],
    [1e155, 1],
  ]) {
    const rows = [1, 2, 3, 4].map((k) => ({
      id: `m${k}`,
      residualM: k % 2 ? residualM : -residualM,
      designRow: [column, k * column],
      weight: 1,
    }));
    assert.throws(
      () => s.raimFdeDesign(rows, undefined),
      (error) => error.name === "TypeError" && error.detail?.kind === "INVALID_RESIDUALS",
      `${residualM}`,
    );
  }
});

test("text with characters of more than one byte does not stop the module", () => {
  const replaceEach = (text, count, read) => {
    for (let i = 0; i < Math.min(text.length, count); i += 1) {
      for (const wide of ["é", "€", "😀"]) {
        try {
          read(text.slice(0, i) + wide + text.slice(i + 1));
        } catch (error) {
          assert.ok(!(error instanceof WebAssembly.RuntimeError), `${i} ${wide}: ${error}`);
        }
      }
    }
  };
  const rinex = fixture("obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx").toString();
  const header = rinex.indexOf("END OF HEADER");
  replaceEach(rinex.slice(header + 14, header + 400), 120, (epoch) =>
    s.encodeCrinex(rinex.slice(0, header + 14) + epoch),
  );
  const name = "COD0OPSPRD_20261220000_01D_01H_GIM.INX.gz";
  replaceEach(name, name.length, (path) => s.newestPublishedProduct("cod_prd1", "ionex", path));
  const [one, two] = [
    "1 25544U 98067A   18184.80969102  .00001614  00000-0  31745-4 0  9993",
    "2 25544  51.6414 295.8524 0003435 262.6267 204.2868 15.54005638121106",
  ];
  replaceEach(one, one.length, (line) => new s.Tle(line, two).free());
  replaceEach(two, two.length, (line) => new s.Tle(one, line).free());
});

test("a solution whose cost is beyond the double range is refused", () => {
  const sensors = [
    [0, 0],
    [1000, 0],
    [0, 800],
    [900, 900],
  ].map((positionM) => ({ positionM }));
  const times = [5.167613720075248, 180, 1e155, 6.580201435230742];
  const options = { mode: "tdoa", referenceSensor: 0, timingSigmaS: 0.001 };
  assert.throws(() => s.locateSource(sensors, times, 1e-160, options), RangeError);
});

test("a period of many sample intervals does not stop the module", () => {
  const series = [0.5, -1, 2, 0.25, 1];
  const options = { sampleIntervalS: 1e-9 };
  assert.deepEqual(s.periodicityStrength(series, [4], 1e-9), [{ periodS: 4, strength: 0 }]);
  for (const read of [
    () => s.periodicityStrength(series, [5], 1e-9),
    () => s.siderealFilter(series, 5, options),
    () => s.siderealFilter(series, 4, options),
  ]) {
    assert.throws(read, (error) => error.name === "Error" && /period/.test(error.message));
  }
});

test("sidereal samples near the largest double are filtered or refused", () => {
  const options = { sampleIntervalS: 1, minCoverage: 1, priorPeriods: 2 };
  const { filtered, template } = s.siderealFilter([1.5e308, 1.5e308, 1.5e308], 1, options);
  assert.deepEqual(filtered, [1.5e308, 0, 0]);
  assert.deepEqual(template, [1.5e308]);
  assert.throws(() => s.siderealFilter([1.5e308, -1.5e308], 1, options), /finite/);
});

test("sums beyond the double range do not change scores, templates and spreads", () => {
  const max = Number.MAX_VALUE;
  const score = (series, periodS) => s.periodicityStrength(series, [periodS], 1)[0].strength;
  for (const [series, periodS] of [
    [[1.7e308, 0, 1e308, -1.7e308], 1],
    [[0, 1.7e308, 1.5e308, 1e308], 3],
    [[1e308, 1e308, 0, 1e308], 1],
  ]) {
    const scaled = series.map((value) => value / 256);
    assert.equal(score(series, periodS), score(scaled, periodS), `${series}`);
  }
  // Samples of a few units of 2^-1074 beside the largest doubles.
  assert.equal(score([0, -1e308, 0, -max, 3e-323, max, 0], 2), 0);
  const mixed = [max, 2.5e-323, -5e-324, -1.7e308, 1e-323, -1e-323, -max];
  assert.equal(score(mixed, 3), 0.8888888888888888);
  const mean = { sampleIntervalS: 1, minCoverage: 3, priorPeriods: 3 };
  assert.equal(s.siderealFilter([max, max, max, 0], 1, mean).filtered[3], -max);
  const robust = {
    sampleIntervalS: 1,
    minCoverage: 4,
    priorPeriods: 4,
    templateMethod: "robustMad",
  };
  const { filtered, template } = s.siderealFilter([5e307, 1e308, 1e308, 1e308, 0], 1, robust);
  assert.equal(filtered[4], -1e308);
  assert.deepEqual(template, [1e308]);
  assert.equal(s.ewmaUpdate(-max, max, 0.5), 0);
  assert.equal(s.ewmaUpdatePowerOfTwo(-max, max, 1), 0);
  assert.throws(() => s.madSpread([-max, max, max, -max], 1));
});

test("an SBAS delay is returned where only the frequency ratio is beyond the double range", () => {
  using receiver = new s.Wgs84Geodetic(0.04, 0.04, 0);
  const igp = (latDeg, lonDeg) => ({ latDeg, lonDeg, verticalDelayM: 0, t0J2000S: 0 });
  using grid = new s.SbasIonoGrid([igp(0, 0), igp(0, 5), igp(5, 0), igp(5, 5)], 0);
  assert.equal(grid.slantDelayM(receiver, 1, 0, 4.04e-148), 0);
});

test("SBAS grid longitudes count modulo a full turn", () => {
  using receiver = new s.Wgs84Geodetic(0.04, 0.74, 0);
  const delay = (west) => {
    const igp = (latDeg, lonDeg, verticalDelayM) => ({
      latDeg,
      lonDeg,
      verticalDelayM,
      t0J2000S: 0,
    });
    const igps = [igp(0, west, 1), igp(0, 45, 2), igp(5, west, 3), igp(5, 45, 4)];
    using grid = new s.SbasIonoGrid(igps, 0);
    return grid.slantDelayM(receiver, Math.PI / 2, 0, 1575.42e6);
  };
  const near = delay(40);
  assert.ok(near > 1 && near < 4);
  // 2^600 leaves the remainder 1 on division by 9.
  for (const west of [400, 3640, -3560, 40 * 2 ** 600]) assert.equal(delay(west), near, `${west}`);
});
