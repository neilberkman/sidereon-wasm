// The size of a result that a caller allows.

import assert from "node:assert/strict";
import { test } from "node:test";

import * as s from "../pkg-node/sidereon.js";
import { fixture } from "./helpers.mjs";

const sp3 = s.loadSp3(fixture("sp3/IGS0OPSFIN_20261330000_03H_15M_ORB.SP3"));
const [start, next] = sp3.epochsJ2000Seconds().slice(2);
const step = next - start;
const STATION = Float64Array.of(3582105, 532589, 5232754);

test("a series has as many samples as the caller allows", () => {
  const window = [sp3, STATION, start, start + 4 * step, step];
  for (const name of ["gnssVisibilitySeries", "gnssPasses", "gnssDopSeriesWindow"]) {
    const whole = s[name](...window);
    assert.equal(s[name](...window, { maxSamples: 5 }).length, whole.length, name);
    assert.throws(() => s[name](...window, { maxSamples: 4 }), Error, name);
  }
  for (const [name, epochs] of [
    ["gnssVisible", start],
    ["gnssDopAtEpoch", start],
    ["gnssDopSeries", Float64Array.of(start, next)],
  ]) {
    s[name](sp3, STATION, epochs, { elevationMaskDeg: 5 });
    assert.throws(() => s[name](sp3, STATION, epochs, { maxSamples: 5 }), /maxSamples/, name);
  }
});

test("samples, windows and replicas have a limit", () => {
  const satellites = sp3.satellites.slice(0, 2);
  const span = [start, start + 2 * step, step];
  assert.equal(s.sampleEphemeris(sp3, satellites, ...span, 6).length, 6);
  assert.throws(
    () => s.sampleEphemeris(sp3, satellites, ...span, 5),
    (error) => error.detail.field === "max_rows",
  );
  assert.equal(s.sampleSp3Ephemeris(sp3, satellites, ...span, 6).length, 6);
  assert.throws(() => s.sampleSp3Ephemeris(sp3, satellites, ...span, 5), Error);
  assert.throws(() => s.sampleSp3Ephemeris(sp3, satellites, ...span, 5.5), RangeError);

  const whole = s.replica(1n);
  assert.deepEqual(s.replica(1n, { maxSamples: whole.length }), whole);
  assert.throws(() => s.replica(1n, { maxSamples: whole.length - 1 }), /num_?samples/i);
});

test("a comparison window has as many epochs as the caller allows", () => {
  using nav = s.loadRinexNav(fixture("nav/ESBC00DNK_R_20201770000_01D_MN.rnx"));
  using fit = s.loadSp3(fixture("sp3/GBM0MGXRAP_20201770000_01D_05M_ORB_120epoch.sp3"));
  const from = fit.epochsJ2000Seconds()[20];
  const window = [fit, ["G01"], from, from + 1200, 300, undefined];
  const { overall } = nav.compareWindowToSp3(...window);
  assert.deepEqual(nav.compareWindowToSp3(...window, 5).overall, overall);
  assert.throws(() => nav.compareWindowToSp3(...window, 4), Error);
  assert.throws(() => s.sampleBroadcastEphemeris(nav, ["G01"], from, from + 600, 300, 2), Error);
});
