import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import * as s from "@neilberkman/sidereon";
import * as web from "../pkg/sidereon.js";
import { fixture, fixtureJson } from "./helpers.mjs";

const wasm = web.initSync({
  module: readFileSync(new URL("../pkg/sidereon_bg.wasm", import.meta.url)),
});
const product = () => s.loadSp3(fixture("sp3/g02_ecef_two_epoch.sp3"));
const loadTerrain = () =>
  s.MmapTerrain.fromBytes(
    Buffer.from(fixtureJson("v470_goldens.json").terrainHorizon.dtedStoreHex, "hex"),
  );
const cause = new RangeError("read failed");
function fail() {
  throw cause;
}
const throwing = (key) => Object.defineProperty({}, key, { get: fail });
const original = (err) => err === cause;

// Exercise the first lookup in a fresh instance.
test("a field name can be interned during another lookup of the same record", () => {
  using p = product();
  const check = () => p.checkContinuity(undefined, undefined, undefined, {});
  const add = Set.prototype.add;
  let nested;
  try {
    Set.prototype.add = function (key) {
      Set.prototype.add = add;
      nested = check();
      return add.call(this, key);
    };
    assert.deepEqual(check(), nested);
  } finally {
    Set.prototype.add = add;
  }
  assert.deepEqual(check(), nested);
});

const outer = [0, 0, 2, 0, 2, 2, 0, 2];
test("a polygon reads the lengths of the holes and their rings once", () => {
  using g = s.GeodesicEllipsoid.wgs84();
  const area = (...args) => g.polygonWithHolesAreaPerimeter(...args);
  const ring = [0.2, 0.2, 0.2, 0.4, 0.4, 0.4];
  const expected = area(outer, [ring]);
  let reads = 0;
  const count = {
    get(target, key) {
      if (key === "length") reads++;
      return target[key];
    },
  };
  assert.deepEqual(area(outer, new Proxy([new Proxy(ring, count)], count)), expected);
  assert.equal(reads, 2);
});

test("a long byte list reports its first invalid byte", () => {
  const bytes = new Array(2 ** 28);
  bytes[0] = -1;
  Object.defineProperty(bytes, 1, { get: fail });
  assert.throws(() => s.terrainStoreChecksum64(bytes), /bytes\[0\] must be an integer/);
});

test("a sparse list cannot exhaust the module before the first row", () => {
  using g = s.GeodesicEllipsoid.wgs84();
  using ionex = s.loadIonex(fixture("synthetic_2map_7x7.20i"));
  const huge = new Array(0xffffffff);
  const area = (holes) => g.polygonWithHolesAreaPerimeter(outer, holes);
  const expected = area([]);
  for (const call of [
    () => area(huge),
    () => area([huge]),
    () => ionex.slantDelaysBatchResults(huge),
  ]) {
    assert.throws(call, (err) => err instanceof TypeError || err instanceof RangeError);
    assert.deepEqual(area([]), expected);
    assert.deepEqual(ionex.slantDelaysBatchResults([]), []);
  }
});

test("prediction options are checked before extracting a receiver grid", () => {
  using p = product();
  using span = s.PredictionSpan.instant(p.epochsJ2000Seconds()[0]);
  for (const predict of [s.assessPrediction, s.predictionContinuity]) {
    const call = (options) => predict(p, p, ["G02"], span, options);
    for (const input of [
      [],
      new Map(),
      new Set(),
      Object.defineProperty([], "grid", { get: fail }),
    ]) {
      assert.throws(() => call(input), /options must be an object/);
    }
    assert.throws(() => call(Object.defineProperty({}, "typo", { value: 1 })), /typo/);
  }
});

test("a nullish iterator selects the object form and a bad variant names the field", () => {
  const series = { kind: "fractionalFrequency", values: [1, 2, 3, 5, 10] };
  const compute = (estimators) =>
    s.computeAllanDeviations({ series, tau0S: 1, options: { estimators } });
  const expected = compute({ adev: true });
  for (const value of [undefined, null]) {
    let reads = 0;
    const flags = new Proxy(
      { adev: true },
      {
        has: fail,
        get(target, key) {
          if (key !== Symbol.iterator) return target[key];
          reads++;
          return value;
        },
      },
    );
    assert.deepEqual(compute(flags), expected);
    assert.equal(reads, 1);
  }
  assert.throws(() => compute([]), /options\.estimators/);
  assert.throws(() => compute({ typo: true }), /options\.estimators\.typo/);
  assert.throws(() => compute(throwing(Symbol.iterator)), /options\.estimators.*read failed/);
});

test("the iterator used to choose a pair supplies its values", () => {
  using store = loadTerrain();
  const coords = [-106.75, 36.5];
  let reads = 0;
  class Pair {
    get [Symbol.iterator]() {
      if (++reads > 1) fail();
      return () => coords.values();
    }
  }
  const pair = new Proxy(new Pair(), { has: fail });
  const batch = (point) => store.heightBatch([point], {});
  const expected = batch(coords);
  assert.deepEqual(batch(pair), expected);
  assert.equal(reads, 1);
});

test("record inputs refuse maps and sets even where all fields are optional", () => {
  const series = {
    samples: Array.from({ length: 5 }, (_, i) => ({
      epochYear: 2020 + i,
      positionM: [i, 0, 0],
    })),
  };
  for (const input of [new Map([["typo", 1]]), new Set()]) {
    assert.throws(() => s.velocityMidas(series, input), /must be an object/);
    assert.throws(() => s.detectSteps(series, { midas: input }), /midas must be an object/);
    assert.throws(() => s.clockSeriesJumps("G01", [], input), /ClockJumpOptions must be an object/);
  }
  assert.throws(
    () => new s.NormalizedQrOptions({ forceParameterScales: new Set([{ 1: null }]) }),
    /key-value pair/,
  );
});

test("primitive inputs keep their argument errors when selecting a record form", () => {
  using p = product();
  for (const value of [null, 42, ""]) {
    assert.throws(() => s.sunMoonEciAt(value), /epoch must be/);
    assert.throws(() => s.encodeRtcm(value), /RTCM message object/);
    assert.throws(() => p.fde(value), /invalid FDE request/);
    assert.throws(
      () => s.solveWideLaneFixedRtkArc([], value),
      /invalid wide-lane fixed RTK config/,
    );
  }
});

test("getters and presence checks propagate the caller's exception", () => {
  using p = product();
  using context = new s.PropagationContext();
  using terrain = loadTerrain();
  const trap = new Proxy({}, { has: fail });
  for (const call of [
    () => p.fde(trap),
    () => s.sunMoonEciAt(throwing("timeScales")),
    () => s.encodeRtcm(throwing("type")),
    () => s.solveWideLaneFixedRtkArc([], throwing("solve")),
    () => s.screenTcaCatalog([trap], {}, 1),
    () => s.screenTcaCatalog([], trap, 1),
    () => s.GnssAlmanac.parseSem("", trap),
    () => s.HorizonMask.compute(terrain, new Proxy({ kind: "itrf" }, { has: fail })),
    () => s.propagateStateWithSpaceWeather({}, trap, context),
  ])
    assert.throws(call, original, String(call));
  assert.equal(p.epochsJ2000Seconds().length, 2);
});

test("a failed handle conversion returns its exception only to that call", () => {
  for (const api of [s, web]) {
    const invalid = { timeScales: () => ({}) };
    for (const thrown of [cause, null, undefined]) {
      const getPrototypeOf = () => {
        throw thrown;
      };
      const broken = { timeScales: () => new Proxy({}, { getPrototypeOf }) };
      assert.throws(
        () => api.sunMoonEciAt(broken),
        (error) => error === thrown,
      );
      assert.throws(() => api.sunMoonEciAt(invalid), /epoch must be/);
    }
    using instant = api.Instant.fromUtc(2024, 1, 1, 0, 0, 0);
    assert.equal(api.sunMoonEciAt(instant).frame, "eci");
  }
});

test("issue dates propagate method and conversion failures", () => {
  const day = Date.prototype.getUTCDate;
  try {
    Date.prototype.getUTCDate = fail;
    assert.throws(() => s.nextIssueDue("igs_ult", "sp3", new Date()), original);
  } finally {
    Date.prototype.getUTCDate = day;
  }
  for (const getTime of [fail, () => ({ [Symbol.toPrimitive]: fail })]) {
    const when = Object.assign(new Date(), { getTime });
    assert.throws(() => s.nextIssueDue("igs_ult", "sp3", when), original);
    assert.throws(() => new s.CommonIssuePlan(["igs_ult"], when, "all"), original);
    assert.throws(() => s.ultraIssueCandidates("igs_ult", when), original);
    assert.throws(() => s.latestUltraIssue("igs_ult", when), original);
    assert.throws(() => s.latestUltraSp3("igs_ult", when), original);
  }
});

test("failed issue dates release the other arguments", () => {
  const { memory } = wasm;
  const date = Object.assign(new Date(), { getTime: fail });
  const sample = "X".repeat(65536);
  const attempt = () => assert.throws(() => web.latestUltraSp3("igs_ult", date, sample), original);
  attempt();
  attempt();
  const allocated = memory.buffer.byteLength;
  for (let i = 0; i < 8; i++) attempt();
  assert.equal(memory.buffer.byteLength, allocated);
});

test("null omits optional additional forces", () => {
  const request = { epochS: 0, positionKm: [7000, 0, 0], velocityKmS: [0, 7.5, 0], timesS: [0, 1] };
  using plain = s.propagateState(request);
  using omitted = s.propagateState({ ...request, additionalForces: null });
  assert.deepEqual(omitted.states, plain.states);
});

test("a refused propagation epoch leaves no live copies of the additional forces", () => {
  using state = new web.CartesianState(0, [7000, 0, 0], [0, 7.5, 0]);
  using propagator = new web.StatePropagator(state, { forceModel: "two_body" });
  using force = web.ForceModel.j2();
  const options = { additionalForces: [force] };
  assert.throws(() => propagator.propagateTo(1n, options), TypeError);
  const refs = wasm.__wbindgen_externrefs;
  for (let i = 0; i < refs.length; i++) {
    const ref = refs.get(i);
    if (ref instanceof web.ForceModel) assert.equal(ref, force);
  }
  using result = propagator.propagateTo(1, options);
  using last = result.finalState;
  assert.equal(last.epochTdbSeconds, 1);
});

test("PPP and horizon options are checked before reading handles", () => {
  using p = product();
  const bad = Object.defineProperty([], "rangeCorrections", { get: fail });
  for (const solve of [s.solvePppFloat, s.solvePppFixed, s.solvePppAutoInitFloat]) {
    assert.throws(() => solve(p, [], {}, bad), /config must be an object/);
  }
  using terrain = loadTerrain();
  const options = Object.defineProperty([], "earthModel", { get: fail });
  assert.throws(() => s.HorizonMask.compute(terrain, {}, options), /options must be an object/);
});

const foreign = { name: "TypeError", message: /another Sidereon entry or instance/ };

test("a copy cannot supply or replace a clock pointer", () => {
  using remote = web.ClockInstant.fromUnixSeconds(web.TimeScale.Utc, 333n);
  using clock = s.ClockInstant.fromUnixSeconds(s.TimeScale.Utc, 999n);
  assert.equal(s.ClockInstant.__wrap, undefined);
  for (const copy of [structuredClone(remote), JSON.parse(JSON.stringify(clock))]) {
    assert.deepEqual(copy, { __wbg_ptr: true });
    const empty = Object.assign(new s.ClockInstant(), copy);
    assert.throws(() => empty.toUnixSeconds(), foreign);
    assert.throws(() => clock.equals(empty), foreign);
    assert.throws(() => clock.free.call(copy), foreign);
    assert.throws(() => clock[Symbol.dispose].call(remote), foreign);
    Object.assign(clock, copy);
    assert.equal(clock.toUnixSeconds(), 999n);
  }
  for (const view of [new Proxy(clock, {}), Object.freeze(Object.create(clock))]) {
    assert.equal(view.toUnixSeconds(), 999n);
    assert.ok(clock.equals(view));
  }
  clock.__destroy_into_raw = fail;
});

test("copies of thresholds cannot select the default record", () => {
  class Thresholds extends s.GeometryQualityThresholds {}
  using limits = new Thresholds(8, 2);
  const classify = (value) => {
    using result = s.classifyGeometryQuality(6, 6, 3, 12, 3, false, value);
    return result.tier;
  };
  assert.equal(classify(limits), s.ObservabilityTier.Weak);
  assert.equal(classify(Object.create(limits)), s.ObservabilityTier.Weak);
  const copy = structuredClone(limits);
  for (const value of [copy, Object.create(copy), JSON.parse(JSON.stringify(limits))]) {
    assert.throws(() => classify(value), foreign);
  }
});

test("context tokens and time scales use the original methods", () => {
  using force = s.ForceModel.fromOptions({ twoBody: true });
  using state = new s.CartesianState(87, [7500, 20, 35], [0, 7, 2]);
  using context = new s.PropagationContext();
  context.__propagationContextToken = fail;
  using partials = s.differenceQuotientPartials(force, state, { context });
  assert.ok(partials);
  using instant = s.Instant.fromUnixMicros(1590000000000000n);
  using scales = instant.timeScales();
  scales.clone = fail;
  assert.equal(s.sunMoonEciAt(scales).frame, "eci");
  const fake = Object.create(s.TimeScales.prototype, { __destroy_into_raw: { value: fail } });
  assert.throws(() => s.sunMoonEciAt({ timeScales: () => fake }), TypeError);
});
