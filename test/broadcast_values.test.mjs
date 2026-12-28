// The ionosphere of a navigation message, numbers of satellites and crossings of a fence.
import { test } from "node:test";
import assert from "node:assert/strict";
import * as s from "../pkg-node/sidereon.js";

const ALPHA = [1.1176e-8, 1.4901e-8, -5.9605e-8, -1.1921e-7];
const BETA = [90112, 0, -196610, -65536];
const L1 = 1575.42e6;
const at = (scale, second = 0) =>
  s.ClockInstant.fromCivil(scale, new s.ClockEpoch(2020, 6, 25, 9, 0, second));
const place = [47, 8, 120, 35];

test("one call for the broadcast models", () => {
  const gps = at(s.TimeScale.Gpst);
  // The angles go through radians, so the last digits can differ.
  const same = (left, right) => assert.ok(Math.abs(left / right - 1) < 1e-13, `${left} ${right}`);
  const klobuchar = { kind: "klobuchar", alpha: ALPHA, beta: BETA };
  same(
    s.broadcastIonosphereDelay(klobuchar, ...place, gps, L1),
    s.klobucharDelay(Float64Array.from(ALPHA), Float64Array.from(BETA), ...place, 32400, L1),
  );
  const galileo = { kind: "galileoNequickG", ai0: 80, ai1: 0.1, ai2: 0.01 };
  const civil = [2020, 6, 25, 9, 0, 0];
  same(
    s.broadcastIonosphereDelay(galileo, ...place, gps, L1),
    s.galileoNequickDelay(80, 0.1, 0.01, ...place, ...civil, s.TimeScale.Gpst, L1),
  );
  // One instant has one delay in every time scale.
  const utc = s.ClockInstant.fromCivil(s.TimeScale.Utc, new s.ClockEpoch(2020, 6, 25, 8, 59, 42));
  const delays = [gps, utc].map((t) => s.broadcastIonosphereDelay(klobuchar, ...place, t, L1));
  assert.ok(Math.abs(delays[0] - delays[1]) < 1e-9);

  for (const refused of [
    { kind: "nequick" },
    { kind: "klobuchar", alpha: ALPHA },
    { ...klobuchar, ai0: 1 },
    { ...galileo, beta: BETA },
    { ...klobuchar, alpha: [1, 2, 3] },
    { ...klobuchar, gamma: 1 },
    null,
  ]) {
    assert.throws(() => s.broadcastIonosphereDelay(refused, ...place, gps, L1), TypeError);
  }
  assert.throws(() => s.broadcastIonosphereDelay(klobuchar, ...place, gps, -1));
});

test("the effective ionisation level", () => {
  assert.equal(s.galileoEffectiveIonisationLevel(0, 0, 0, 40), 63.7);
  assert.equal(s.galileoEffectiveIonisationLevel(100, 0.5, 0.25, 4), 106);
  assert.equal(s.galileoEffectiveIonisationLevel(500, 0, 0, 0), 400);
  assert.equal(s.galileoEffectiveIonisationLevel(-5, 0, 0, 0), 0);
  assert.throws(() => s.galileoEffectiveIonisationLevel(NaN, 0, 0, 0), RangeError);
  assert.throws(() => s.galileoEffectiveIonisationLevel(1, 0, 0, 91), RangeError);
});

test("numbers of Galileo and GLONASS satellites", () => {
  assert.deepEqual([101, 102, 103, 201].map(s.galileoPrnForGsat), [11, 12, 19, 18]);
  assert.equal(s.galileoPrnForGsat(1), undefined);
  const slot = s.glonassSlotForNumber(747);
  assert.ok(slot >= 1 && slot <= 24, String(slot));
  assert.equal(typeof s.glonassFdmaChannel(slot), "number");
  assert.equal(s.glonassSlotForNumber(1), undefined);
  assert.throws(() => s.galileoPrnForGsat(-1));
});

test("the crossings of a sequence of positions", () => {
  const deg = (value) => (value * Math.PI) / 180;
  const corners = [
    [-1, -1],
    [-1, 1],
    [1, 1],
    [1, -1],
  ];
  const fence = new s.Geofence(Float64Array.from(corners.flat().map(deg)));
  const path = [-2, -1.5, 0, 0.5, 2, 0].flatMap((lon) => [0, deg(lon), 100]);
  assert.deepEqual(fence.crossings(Float64Array.from(path)), [
    { sampleIndex: 2, kind: "entered", insideProbability: 1 },
    { sampleIndex: 4, kind: "left", insideProbability: 0 },
    { sampleIndex: 5, kind: "entered", insideProbability: 1 },
  ]);
  assert.deepEqual(fence.crossings(Float64Array.of(0, 0, 0)), []);
  assert.throws(() => fence.crossings(new Float64Array()), TypeError);
  assert.throws(() => fence.crossings(Float64Array.of(0, 0)), TypeError);
  assert.throws(() => fence.crossings(Float64Array.of(0, NaN, 0)), RangeError);
});

test("the coordinate that a GGA sentence refuses", () => {
  const request = { timeSecondsOfDay: 0, latDeg: 48, lonDeg: 11 };
  for (const [name, value] of [
    ["latDeg", 91],
    ["lonDeg", 181],
    ["latDeg", NaN],
    ["lonDeg", Infinity],
  ]) {
    assert.throws(
      () => s.nmeaWriteGga({ ...request, [name]: value }),
      (error) => error.detail?.field === name && error.message.includes(name),
    );
  }
  assert.throws(
    () => s.nmeaWriteGga({ ...request, coordinateDecimals: 10 }),
    /coordinateDecimals must be at most 9/,
  );
});
