// A number that the element type of a list cannot hold is refused with its index. A typed array
// of the parameter is passed as it is.
import assert from "node:assert/strict";
import { test } from "node:test";
import { runInNewContext } from "node:vm";

import * as s from "../pkg-node/sidereon.js";
import { fixture } from "./helpers.mjs";

const BYTES = { list: Uint8Array, min: 0, max: 255 };
const CHIPS = { list: Int8Array, min: -128, max: 127 };
const DATES = { list: Int32Array, min: -(2 ** 31), max: 2 ** 31 - 1 };

const bits = (length) => Array.from({ length }, (_, index) => (index % 3 === 0 ? 1 : 0));
const code = [1, -1, -1, 1];
const iq = new Float64Array([1, 0, 0.5, 0.25, -1, 0, 0, 2]);

const PARAMETERS = {
  leapSecondsBatch: [DATES, "dates", [2020, 1, 1, 1999, 1, 1], (v) => s.leapSecondsBatch(v)],
  lnavTow: [BYTES, "bits", bits(30), (v) => s.lnavTow(v)],
  lnavSubframeId: [BYTES, "bits", bits(300), (v) => s.lnavSubframeId(v)],
  lnavParity: [BYTES, "data24", bits(24), (v) => s.lnavParity(v, 0, 1)],
  lnavParityValid: [BYTES, "word30", bits(30), (v) => s.lnavParityValid(v, 0, 0)],
  autocorrelation: [CHIPS, "code", code, (v) => s.autocorrelation(v)],
  "crossCorrelation, first": [CHIPS, "code_a", code, (v) => s.crossCorrelation(v, code)],
  "crossCorrelation, second": [CHIPS, "code_b", code, (v) => s.crossCorrelation(code, v)],
  "correlationAt, first": [CHIPS, "code_a", code, (v) => s.correlationAt(v, code, 1n)],
  "correlationAt, second": [CHIPS, "code_b", code, (v) => s.correlationAt(code, v, 1n)],
  correlateAgainst: [
    CHIPS,
    "code",
    code,
    (v) => {
      using result = s.correlateAgainst(iq, v, 1.023e6, 100);
      return [result.i, result.q, result.power];
    },
  ],
  rtcmMessageNumber: [BYTES, "body", [0x3e, 0xd0, 0], (v) => s.rtcmMessageNumber(v)],
  terrainStoreChecksum64: [BYTES, "bytes", [0, 1, 254, 255], (v) => s.terrainStoreChecksum64(v)],
};

for (const [name, [{ list, min, max }, parameter, valid, call]] of Object.entries(PARAMETERS)) {
  test(`${name} refuses a number that ${list.name} cannot hold`, () => {
    const wrong = [min - 1, max + 1, 2 ** 32 + 1, -(2 ** 32), 1.5, -0.5, NaN, Infinity];
    for (const index of [0, valid.length - 1]) {
      for (const value of wrong) {
        const values = [...valid];
        values[index] = value;
        assert.throws(() => call(values), {
          name: "RangeError",
          message: `${parameter}[${index}] must be an integer from ${min} to ${max}, got ${value}`,
        });
      }
    }
    const float = Float64Array.from(valid);
    float[1] = 0.5;
    assert.throws(() => call(float), {
      name: "RangeError",
      message: /\[1\] must be an integer/,
    });
    for (const [value, kind] of [
      [null, "null"],
      [undefined, "undefined"],
      ["1", "string"],
      [true, "boolean"],
      [1n, "bigint"],
      [{}, "object"],
      [new Number(1), "object"],
      [Symbol("1"), "symbol"],
    ]) {
      const values = [...valid];
      values[1] = value;
      assert.throws(() => call(values), {
        name: "TypeError",
        message: `${parameter}[1] must be a number, got ${kind}`,
      });
    }
    for (const value of [undefined, null, 5, "11"]) assert.throws(() => call(value), TypeError);
  });

  test(`${name} takes a plain array like ${list.name}`, () => {
    const expected = call(list.from(valid));
    assert.deepEqual(call(valid), expected);
    assert.deepEqual(call(Float64Array.from(valid)), expected);
    const foreign = runInNewContext(`${list.name}.from(values)`, {
      values: valid,
    });
    assert.equal(foreign instanceof list, false);
    assert.deepEqual(call(foreign), expected);
  });
}

test("the ends of each element type are taken", () => {
  assert.deepEqual(s.autocorrelation([-128, 127]), s.autocorrelation(Int8Array.of(-128, 127)));
  assert.equal(s.terrainStoreChecksum64([0, 255]), s.terrainStoreChecksum64(Uint8Array.of(0, 255)));
  assert.equal(s.leapSecondsBatch([2020, 2 ** 31 - 1, 1]).length, 1);
});

test("the bytes of chips are taken as an Int8Array", () => {
  const bytes = Buffer.from([1, 255, 255, 1]);
  const message = "code[1] must be an integer from -128 to 127, got 255";
  assert.throws(() => s.autocorrelation(bytes), { name: "RangeError", message });
  const chips = new Int8Array(bytes.buffer, bytes.byteOffset, bytes.length);
  assert.deepEqual(s.autocorrelation(chips), s.autocorrelation(code));
});

test("the elements of a list of texts are converted before the call", () => {
  const texts = ["2020", "1", "1"];
  assert.throws(() => s.leapSecondsBatch(texts), TypeError);
  assert.deepEqual(s.leapSecondsBatch(texts.map(Number)), Float64Array.of(37));
});

test("lnavDecode names the subframe and the index", () => {
  const subframes = [bits(300), bits(300), bits(300)];
  for (const [position, name] of ["sf1", "sf2", "sf3"].entries()) {
    for (const value of [256, 257, 1.5, -1]) {
      const wrong = subframes.map((subframe) => [...subframe]);
      wrong[position][299] = value;
      assert.throws(() => s.lnavDecode(...wrong), {
        name: "RangeError",
        message: `${name}[299] must be an integer from 0 to 255, got ${value}`,
      });
    }
  }
  assert.throws(() => s.lnavDecode(...subframes), { name: "Error" });
});

test("a file as a plain array of bytes", () => {
  const bytes = fixture("sp3/g02_ecef_two_epoch.sp3");
  using fromBuffer = s.loadSp3(bytes);
  using fromNumbers = s.loadSp3([...bytes]);
  assert.equal(fromNumbers.epochCount, fromBuffer.epochCount);
  const wrong = [...bytes];
  wrong[100] += 256;
  assert.throws(() => s.loadSp3(wrong), {
    name: "RangeError",
    message: `bytes[100] must be an integer from 0 to 255, got ${wrong[100]}`,
  });
});
