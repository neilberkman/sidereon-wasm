// A refused call keeps nothing in the memory of the module. All arguments are checked before
// the first handle is copied, and the error names the wrong one.

import assert from "node:assert/strict";
import { test } from "node:test";

import { fixture } from "./helpers.mjs";

const memories = [];
const { Instance } = WebAssembly;
WebAssembly.Instance = class extends Instance {
  constructor(...args) {
    super(...args);
    if (this.exports.memory instanceof WebAssembly.Memory) memories.push(this.exports.memory);
  }
};
const s = await import("../pkg-node/sidereon.js");
WebAssembly.Instance = Instance;

const bytesInUse = () => memories.reduce((sum, { buffer }) => sum + buffer.byteLength, 0);

/** Refuse `call` many times and look at the size of the memory. */
function keepsNothing(call, message, repeats = 400) {
  assert.throws(call, message);
  const before = bytesInUse();
  for (let index = 0; index < repeats; index += 1) assert.throws(call, TypeError);
  assert.equal(bytesInUse(), before);
}

const day = s.loadSp3(fixture("sp3/made_up_day_20201770000_01D_05M.sp3"));
const nav = s.parseRinexNav(fixture("nav/ESBC00DNK_R_20201770000_01D_MN.rnx"));
const gone = s.loadSp3(fixture("sp3/g02_ecef_two_epoch.sp3"));
gone.free();

test("the memory of the module is seen", () => {
  assert.equal(memories.length, 1);
  const before = bytesInUse();
  const bytes = fixture("sp3/made_up_day_20201770000_01D_05M.sp3");
  const held = Array.from({ length: 20 }, () => s.loadSp3(bytes));
  assert.ok(bytesInUse() > before);
  for (const handle of held) handle.free();
});

test("a wrong handle in an array is named before a copy is made", () => {
  for (const wrong of [{}, null, undefined, 1, nav, gone]) {
    keepsNothing(
      () => s.solveWithFallback([day, wrong], nav, {}),
      /^TypeError: precise\[1\] must be a live Sp3 handle$/,
    );
    keepsNothing(() => s.mergeSp3([day, wrong], {}), /\[1\] must be a live Sp3 handle$/);
    keepsNothing(() => s.selectSp3([day, wrong], 0), /\[1\] must be a live Sp3 handle$/);
    keepsNothing(() => s.sp3OrbitEvents([day, wrong]), /\[1\] must be a live Sp3 handle$/);
  }
  assert.equal(day.epochCount > 0, true);
  assert.throws(() => s.mergeSp3({ 0: day }, {}), /must be an array/);
});

test("the other arguments are checked before the handles of an array are copied", () => {
  for (const wrong of [{}, null, gone]) {
    keepsNothing(
      () => s.solveWithFallback([day, day], wrong, {}),
      /^TypeError: broadcast must be a live EphemerisSource handle$/,
    );
  }
  const station = new s.GroundStation(52, 13, 0);
  const stations = Array.from({ length: 200 }, () => station);
  keepsNothing(() => s.coverageLookAngles([], stations, 5), /epoch_unix_us must be a bigint/);
  keepsNothing(() => s.coverageLookAngles([], stations, 5n, 7), /ut1 must be a string/);
  keepsNothing(() => s.coverageLookAngles([], [...stations, {}], 5n), /stations\[200\] must be/);
});

test("the handles of one call are checked before the first is copied", () => {
  const lookup = new s.PppCorrectionLookup();
  keepsNothing(
    () => new s.PppRangeCorrections(undefined, true, {}, lookup),
    /satellite_clock must be a live PppSatelliteClockCorrections handle/,
  );
  keepsNothing(
    () => new s.PppRangeCorrections(undefined, true, undefined, nav),
    /ppp must be a live PppCorrectionLookup handle/,
  );
  using corrections = new s.PppRangeCorrections(undefined, true, undefined, lookup);
  assert.equal(corrections.satClockRelativity, true);
});
