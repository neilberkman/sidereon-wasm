// A bigint that a BigInt64Array cannot hold is refused with its index, and so is a list that has
// no length. A refused list keeps nothing in the memory of the module.
import assert from "node:assert/strict";
import { test } from "node:test";
import { runInNewContext } from "node:vm";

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

const NOON = 1_704_110_400_000_000n;
const MIN = -(2n ** 63n);
const MAX = 2n ** 63n - 1n;
const PLACES = Float64Array.of(7000, 0, 0, 0, 7000, 0);
const SPEEDS = Float64Array.of(0, 7.5, 0, -7.5, 0, 0);
const tle = new s.Tle(
  "1 25544U 98067A   24001.50000000  .00016717  00000-0  10270-3 0  9009",
  "2 25544  51.6400 208.8657 0002644 250.3037 109.7782 15.49560812999990",
);

/** The numbers of a result with typed arrays or handles, in one list. */
function numbers(value) {
  if (ArrayBuffer.isView(value) || Array.isArray(value)) return Array.from(value);
  const getters = Object.entries(Object.getOwnPropertyDescriptors(Object.getPrototypeOf(value)));
  return getters.flatMap(([name, { get }]) =>
    get !== undefined && ArrayBuffer.isView(value[name]) ? Array.from(value[name]) : [],
  );
}

const CALLS = {
  sunMoonEci: (v) => s.sunMoonEci(v),
  sunMoonEcef: (v) => s.sunMoonEcef(v),
  "Tle.propagate": (v) => tle.propagate(v),
  gcrsToTeme: (v) => s.gcrsToTeme(PLACES, SPEEDS, v),
};

for (const [name, call] of Object.entries(CALLS)) {
  const valid = [NOON, NOON + 60_000_000n];

  test(`${name} refuses a bigint beyond 64 bits and what is no bigint`, () => {
    for (const index of [0, 1]) {
      for (const value of [MAX + 1n, MIN - 1n, 2n ** 64n + NOON, -(2n ** 64n)]) {
        const values = valid.with(index, value);
        assert.throws(() => call(values), {
          name: "RangeError",
          message: new RegExp(`\\[${index}\\] must be between ${MIN}n and ${MAX}n, got ${value}n$`),
        });
      }
      for (const [value, kind] of [
        [5, "number"],
        ["5", "string"],
        [null, "null"],
        [undefined, "undefined"],
        [true, "boolean"],
      ]) {
        const values = valid.with(index, value);
        assert.throws(() => call(values), {
          name: "TypeError",
          message: new RegExp(`\\[${index}\\] must be a bigint, got ${kind}$`),
        });
      }
    }
    const unsigned = BigUint64Array.of(NOON, 2n ** 64n - 5n);
    assert.throws(() => call(unsigned), { name: "RangeError", message: /\[1\] must be between/ });
  });

  test(`${name} takes every list of bigints that fit`, () => {
    const expected = numbers(call(BigInt64Array.from(valid)));
    assert.ok(expected.length > 0);
    assert.deepEqual(numbers(call(valid)), expected);
    assert.deepEqual(numbers(call(BigUint64Array.from(valid))), expected);
    const foreign = runInNewContext("BigInt64Array.from(values)", { values: valid });
    assert.deepEqual(numbers(call(foreign)), expected);
  });

  test(`${name} keeps nothing of a refused list`, () => {
    assert.equal(memories.length, 1);
    const long = new Array(100_000).fill(NOON);
    const refused = [new Array(100_000).fill(5), [...long, 5], [...long, MAX + 1n]];
    for (const values of refused) assert.throws(() => call(values));
    const before = bytesInUse();
    for (let round = 0; round < 20; round += 1) {
      for (const values of refused) assert.throws(() => call(values));
    }
    assert.equal(bytesInUse(), before);
  });
}

test("the ends of 64 bits are passed on", () => {
  for (const value of [MIN, MAX]) {
    assert.throws(
      () => s.sunMoonEci([value]),
      (error) => !/must be between/.test(error.message),
    );
  }
});

test("a list without a length is refused", () => {
  const lists = {
    autocorrelation: (v) => s.autocorrelation(v),
    sunMoonEci: (v) => s.sunMoonEci(v),
    ecefToGeodetic: (v) => s.ecefToGeodetic(v),
    mergeSp3: (v) => s.mergeSp3(v, {}),
  };
  for (const [name, call] of Object.entries(lists)) {
    for (const length of [-1, 1.5, NaN, Infinity, "2", undefined]) {
      const message = / must be an array, got object$/;
      assert.throws(() => call({ length }), { name: "TypeError", message }, `${name} ${length}`);
    }
    for (const value of [5, "11", null, undefined]) {
      assert.throws(() => call(value), { name: "TypeError", message: / must be an array, got / });
    }
  }
  class Chips {
    length = 2;
    0 = 1;
    1 = -1;
  }
  assert.deepEqual(s.autocorrelation(new Chips()), s.autocorrelation(Int8Array.of(1, -1)));
});
