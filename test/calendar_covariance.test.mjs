import { test } from "node:test";
import assert from "node:assert/strict";

import {
  covariance6KmToM,
  covariance6MToKm,
  dataDayOfYear,
  dayOfYear,
  eciToRtnCovariance6,
  interpolateCovariance6,
  rtnToEciCovariance6,
  secondOfDay,
} from "../pkg-node/sidereon.js";

import { f64Bits, fixtureJson } from "./helpers.mjs";

const bits = (values) =>
  Array.from(values, (value) => `0x${f64Bits(value).toString(16).padStart(16, "0")}`);

const diagonal = (values) => {
  const covariance = new Float64Array(36);
  for (const [index, value] of values.entries()) covariance[index * 7] = value;
  return covariance;
};

const covarianceA = diagonal([1, 4, 9, 16, 25, 36]);
const covarianceB = diagonal([4, 9, 16, 25, 36, 49]);
const positionKm = Float64Array.from([7000, 1000, 2000]);
const velocityKmS = Float64Array.from([-1, 7.2, 2]);

test("raw civil helpers and validated product-date helper keep distinct semantics", () => {
  assert.equal(f64Bits(secondOfDay(1, 2, 3.5)), 0x40ad170000000000n);
  assert.equal(secondOfDay(24, 0, 0), 86400);
  assert.equal(f64Bits(dayOfYear(2024, 2, 29, 12, 0, 0.25)), 0x404e40001845c8a1n);
  assert.equal(dayOfYear(2023, 2, 29, 0, 0, 0), 60);
  assert.equal(dataDayOfYear(2020, 3, 1), 61);
  assert.throws(() => dataDayOfYear(2023, 2, 29), RangeError);
  assert.throws(() => dataDayOfYear(2024, 13, 1), RangeError);
});

test("six-by-six covariance unit conversion preserves frozen core values", () => {
  assert.deepEqual(bits(covariance6KmToM(covarianceA)), [
    "0x412e848000000000",
    "0x0000000000000000",
    "0x0000000000000000",
    "0x0000000000000000",
    "0x0000000000000000",
    "0x0000000000000000",
    "0x0000000000000000",
    "0x414e848000000000",
    "0x0000000000000000",
    "0x0000000000000000",
    "0x0000000000000000",
    "0x0000000000000000",
    "0x0000000000000000",
    "0x0000000000000000",
    "0x41612a8800000000",
    "0x0000000000000000",
    "0x0000000000000000",
    "0x0000000000000000",
    "0x0000000000000000",
    "0x0000000000000000",
    "0x0000000000000000",
    "0x416e848000000000",
    "0x0000000000000000",
    "0x0000000000000000",
    "0x0000000000000000",
    "0x0000000000000000",
    "0x0000000000000000",
    "0x0000000000000000",
    "0x4177d78400000000",
    "0x0000000000000000",
    "0x0000000000000000",
    "0x0000000000000000",
    "0x0000000000000000",
    "0x0000000000000000",
    "0x0000000000000000",
    "0x41812a8800000000",
  ]);
  assert.deepEqual(bits(covariance6MToKm(covariance6KmToM(covarianceA))), bits(covarianceA));
});

test("PSD covariance interpolation and RTN transforms preserve core golden values", () => {
  assert.deepEqual(bits(interpolateCovariance6(covarianceA, covarianceB, 0)), bits(covarianceA));
  assert.deepEqual(bits(interpolateCovariance6(covarianceA, covarianceB, 1)), bits(covarianceB));
  const fx = fixtureJson("conjunction.json").covariance6;
  assert.deepEqual(bits(interpolateCovariance6(covarianceA, covarianceB, 0.5)), fx.mid);
  assert.deepEqual(bits(eciToRtnCovariance6(covarianceA, positionKm, velocityKmS)), fx.toRtn);
  assert.deepEqual(bits(rtnToEciCovariance6(covarianceA, positionKm, velocityKmS)), fx.toEci);
});

test("six-by-six covariance delegates retain binding input and engine errors", () => {
  assert.throws(() => covariance6KmToM(new Float64Array(35)), TypeError);
  assert.throws(() => covariance6KmToM(diagonal([-1, 4, 9, 16, 25, 36])), RangeError);
  assert.throws(() => interpolateCovariance6(covarianceA, covarianceB, 1.1), RangeError);
  assert.throws(
    () =>
      eciToRtnCovariance6(
        diagonal([
          Number.MAX_VALUE,
          Number.MAX_VALUE,
          Number.MAX_VALUE,
          Number.MAX_VALUE,
          Number.MAX_VALUE,
          Number.MAX_VALUE,
        ]),
        positionKm,
        velocityKmS,
      ),
    (error) => {
      assert.equal(error.name, "RangeError");
      assert.equal(error.message, "invalid input for covariance: components must be finite");
      return true;
    },
  );
  assert.throws(
    () => eciToRtnCovariance6(covarianceA, Float64Array.from([0, 0, 0]), velocityKmS),
    /zero position vector/,
  );
  assert.throws(
    () => rtnToEciCovariance6(covarianceA, positionKm, Float64Array.from([1, 2])),
    TypeError,
  );
});
