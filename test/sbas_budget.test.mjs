// The error budget of SBAS corrections and the group delay of a corrected source.
import assert from "node:assert/strict";
import { test } from "node:test";

import * as s from "../pkg-node/sidereon.js";
import { fixture } from "./helpers.mjs";

const near = (a, b, relative) =>
  assert.ok(Math.abs(a - b) <= relative * Math.abs(b), `${a} is not ${b} within ${relative}`);
const INDICATORS = Array.from({ length: 16 }, (_, index) => index);

test("the variances belong to the indicators", () => {
  const udre = INDICATORS.map((index) => s.sbasUdreVarianceM2(index));
  assert.deepEqual(udre.slice(14), [undefined, undefined]);
  assert.deepEqual(
    udre.slice(0, 14),
    udre.slice(0, 14).sort((a, b) => a - b),
  );
  const give = INDICATORS.map((index) => s.sbasGiveVarianceM2(index));
  assert.equal(give[0], 0.0084);
  assert.equal(give[14], 187.0826);
  assert.equal(give[15], undefined);
  for (const of of [s.sbasUdreVarianceM2, s.sbasGiveVarianceM2, s.sbasSigmaFltM]) {
    assert.throws(() => of(16), { name: "RangeError", message: /must be in 0\.\.=15/ });
    assert.throws(() => of(1.5), Error);
  }
});

test("the degradation enlarges the error of the corrections", () => {
  const variance = s.sbasUdreVarianceM2(5);
  using none = s.DegradationParams.none();
  assert.equal(s.sbasSigmaFltM(5, none), Math.sqrt(variance));
  using usual = s.DegradationParams.defaultParams();
  assert.equal(s.sbasSigmaFltM(5), s.sbasSigmaFltM(5, usual));
  using added = new s.DegradationParams(undefined, 0.3, undefined, 0.4);
  near(s.sbasSigmaFltM(5, added), Math.sqrt(variance + 0.49), 1e-15);
  const rest = [undefined, 0.3, undefined, 0.4, undefined, undefined, true];
  using squared = new s.DegradationParams(...rest);
  near(s.sbasSigmaFltM(5, squared), Math.sqrt(variance + 0.25), 1e-15);
  assert.equal(s.sbasSigmaFltM(14, added), undefined);
  assert.equal(added.epsFcM, 0.3);
});

test("the local errors follow the elevation", () => {
  near(s.sbasSigmaTropoM(Math.PI / 2), 0.12, 1e-3);
  assert.ok(s.sbasSigmaTropoM(0.1) > s.sbasSigmaTropoM(0.2));
  near(s.sbasSigmaAirMultipathM(0), 0.66, 1e-15);
  assert.throws(() => s.sbasSigmaTropoM(NaN), RangeError);
  assert.throws(() => s.sbasSigmaAirMultipathM(Infinity), RangeError);
});

test("a corrected source gives the group delay of its broadcast record", () => {
  using nav = s.loadRinexNav(fixture("nav/ESBC00DNK_R_20201770000_01D_MN.rnx"));
  using store = new s.SbasCorrectionStore();
  const time = 2111 * 604800 + 352801 - 630763200;
  using mixed = new s.SbasCorrectedEphemeris(nav, store, "S29");
  const delay = mixed.singleFrequencyGroupDelayS("G01", time);
  assert.equal(typeof delay, "number");
  assert.equal(delay, nav.singleFrequencyGroupDelayS("G01", time));
  using only = new s.SbasCorrectedEphemeris(nav, store, "S29", "sbasOnly");
  assert.equal(only.singleFrequencyGroupDelayS("G01", time), undefined);
  assert.throws(() => mixed.singleFrequencyGroupDelayS("G01", NaN), RangeError);
});
