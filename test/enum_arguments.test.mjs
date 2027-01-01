// A parameter that takes a value of an enum refuses every other number, and what is no number.
import assert from "node:assert/strict";
import { test } from "node:test";

import * as s from "@neilberkman/sidereon";

const position = Float64Array.of(7000, 0, 0);
const velocity = Float64Array.of(0, 7.5, 1);
const MU = 398600.4418;
const { GnssSystem, CarrierBand, TimeScale } = s;

const freed = (handle, read) => {
  try {
    return read(handle);
  } finally {
    handle.free();
  }
};

const CALLS = {
  "a function": ["system", "GnssSystem", GnssSystem.Glonass, (v) => s.gnssSystemLetter(v)],
  "the first of two": [
    "system",
    "GnssSystem",
    GnssSystem.Gps,
    (v) => s.carrierFrequencyHz(v, CarrierBand.L1),
  ],
  "the second of two": [
    "band",
    "CarrierBand",
    CarrierBand.L1,
    (v) => s.carrierFrequencyHz(GnssSystem.Gps, v),
  ],
  "beside a text": [
    "system",
    "GnssSystem",
    GnssSystem.Gps,
    (v) => s.rinexBandFrequencyHz(v, "1", 0),
  ],
  "a constructor": [
    "system",
    "TimeScale",
    TimeScale.Gpst,
    (v) => freed(new s.GnssWeekTow(v, 2100, 5), (time) => time.week),
  ],
  "a static method": [
    "body",
    "IauBody",
    s.IauBody.Mars,
    (v) => freed(s.BodyEllipsoid.fromIauBody(v), (shape) => shape.aKm),
  ],
  "a name of two words": [
    "longitudeSense",
    "PositiveLongitudeSense",
    s.PositiveLongitudeSense.East,
    (v) => freed(s.PlanetographicPosition.fromRadians(0.1, 0.2, 3, v), (place) => place.heightKm),
  ],
  "a method without a result": [
    "policy",
    "SsrCorrectionSizePolicy",
    0,
    (v) => freed(new s.SsrCorrectionStore(), (store) => store.setCorrectionSizePolicy(v)),
  ],
};

const NUMBERS = [2 ** 32, 2 ** 32 + 1, -(2 ** 32), 1.5, -1, 999, NaN, Infinity, -Infinity];
const OTHERS = [
  ["1", "string"],
  [true, "boolean"],
  [1n, "bigint"],
  [{}, "object"],
  [[1], "object"],
  [Symbol("1"), "symbol"],
];
const NONE = [
  [null, "null"],
  [undefined, "undefined"],
];

function refuses(call, name, type, others) {
  for (const value of NUMBERS) {
    const message = `${name} must be a ${type} value, got ${value}`;
    assert.throws(() => call(value), { name: "RangeError", message });
  }
  for (const [value, kind] of others) {
    const message = `${name} must be a ${type} value, got ${kind}`;
    assert.throws(() => call(value), { name: "TypeError", message });
  }
}

for (const [place, [name, type, valid, call]] of Object.entries(CALLS)) {
  test(`${place}: what is no ${type} value is refused`, () => {
    call(valid);
    refuses(call, name, type, [...OTHERS, ...NONE]);
    const values = Object.values(s[type]).filter(Number.isInteger);
    const message = `${name} must be a ${type} value, got ${Math.max(...values) + 1}`;
    assert.throws(() => call(Math.max(...values) + 1), {
      name: "RangeError",
      message,
    });
  });
}

test("every value of an enum is taken", () => {
  const letters = Object.values(GnssSystem)
    .filter(Number.isInteger)
    .map((v) => s.gnssSystemLetter(v));
  assert.equal(new Set(letters).size, letters.length);
  assert.equal(s.gnssSystemLetter(-0), "G");
});

test("undefined and null leave out an optional value, and no number does", () => {
  const call = (factor) => s.rv2eq(position, velocity, MU, factor);
  const left = call();
  assert.deepEqual(call(undefined), left);
  assert.deepEqual(call(null), left);
  const values = Object.values(s.RetrogradeFactor).filter(Number.isInteger);
  assert.ok(values.some((value) => JSON.stringify(call(value)) === JSON.stringify(left)));
  refuses(call, "factor", "RetrogradeFactor", OTHERS);
  assert.throws(() => call(Math.max(...values) + 1), RangeError);
});

test("a parameter that takes a label too refuses only other numbers and types", () => {
  const call = (system) => s.nmeaGnsModeForSystem("AD", system);
  assert.equal(call("GLONASS"), call(GnssSystem.Glonass));
  assert.throws(() => call("Mars"));
  refuses(call, "system", "GnssSystem", OTHERS.slice(1).concat(NONE));
});

test("a value in a list of pairs is named by its place", () => {
  const { RtnAxis, EmpiricalHarmonic, EmpiricalRtnAcceleration } = s;
  const axis = Object.values(RtnAxis).find(Number.isInteger);
  const harmonic = Object.values(EmpiricalHarmonic).find(Number.isInteger);
  const call = (terms) => EmpiricalRtnAcceleration.withZeroTerms(terms).free();
  call([]);
  call([[axis, harmonic]]);
  const first = (value) => call([[value, harmonic]]);
  const second = (value) =>
    call([
      [axis, harmonic],
      [axis, value],
    ]);
  refuses(first, "terms[0][0]", "RtnAxis", [...OTHERS, ...NONE]);
  refuses(second, "terms[1][1]", "EmpiricalHarmonic", [...OTHERS, ...NONE]);
  assert.throws(() => call([axis]), {
    name: "TypeError",
    message: /^terms\[0\] must be an array/,
  });
});

test("repeated pairs enable each empirical term once", () => {
  const pairs = s
    .rtnAxisAll()
    .flatMap((axis) => s.empiricalHarmonicAll().map((harmonic) => [axis, harmonic]));
  using selected = s.EmpiricalRtnAcceleration.withZeroTerms([[-0, -0], ...pairs, ...pairs]);
  using all = s.EmpiricalRtnAcceleration.allTerms();
  assert.deepEqual(selected.terms(), all.terms());
});
