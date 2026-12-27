// A value of another type in the place of a text is refused with a TypeError
// that names the parameter, before the call reaches the module.
import { test } from "node:test";
import assert from "node:assert/strict";

import { loadSp3, predictBatch, Tle } from "../pkg-node/sidereon.js";
import { fixture } from "./helpers.mjs";

const wrong = [5, true, 10n, Symbol("a"), null, undefined, {}, ["G03"], () => "G03"];

test("a value that is not a text is refused by the name of its parameter", () => {
  for (const value of wrong) {
    const type = value === null ? "null" : typeof value;
    assert.throws(() => new Tle(value, "2"), {
      name: "TypeError",
      message: `line1 must be a string, got ${type}`,
    });
    assert.throws(() => new Tle("1", value), {
      name: "TypeError",
      message: `line2 must be a string, got ${type}`,
    });
  }
});

test("an array of texts is checked with its elements, and the handles stay usable", () => {
  using sp3 = loadSp3(fixture("sp3/IGS0OPSFIN_20240040000_01D_15M_ORB_G03_G04_G05.SP3"));
  const receivers = new Float64Array([4e6, 1e6, 4.8e6]);
  const epochs = new Float64Array([757_555_200]);
  for (const value of [5, null, {}, "G03"]) {
    assert.throws(() => predictBatch(sp3, value, receivers, epochs), {
      name: "TypeError",
      message: /must be an array, got /,
    });
  }
  for (const value of [5, null, undefined, {}, Symbol("a")]) {
    assert.throws(() => predictBatch(sp3, ["G03", value], receivers, epochs), {
      name: "TypeError",
      message: /^satellites\[1\] must be a string, got /,
    });
  }
  using batch = predictBatch(sp3, ["G03"], receivers, epochs);
  assert.ok(batch);
});
