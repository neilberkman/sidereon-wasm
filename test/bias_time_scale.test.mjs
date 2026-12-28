// The time scale of the epoch of a bias lookup, and the target of a record.
import test from "node:test";
import assert from "node:assert/strict";
import * as s from "../pkg-node/sidereon.js";
import { fixtureText } from "./helpers.mjs";

const CODE_BIAS = fixtureText("bias/CODE.BIA");
const withScale = (label) =>
  new TextEncoder().encode(
    CODE_BIAS.replace(/^( TIME_SYSTEM +)G( *)$/m, (_line, name, rest) => `${name}${label}${rest}`),
  );

test("a bias lookup counts its epoch in the time scale of the product", () => {
  // 2026-06-15 00:00:00 in the scale of the product.
  const epoch = Date.UTC(2026, 5, 15) / 1000 - Date.UTC(2000, 0, 1, 12) / 1000;
  const gps = s.loadBiasSinex(withScale("G"));
  const utc = s.loadBiasSinex(withScale("UTC"), "lenient");
  assert.equal(gps.timeScale, "gpst");
  assert.equal(utc.timeScale, "utc");
  for (const [set, scale, other] of [
    [gps, "gpst", "utc"],
    [utc, "utc", "gpst"],
  ]) {
    const plain = set.codeOsbSeconds("G01", "C1C", epoch);
    assert.equal(plain.status, "available");
    assert.deepEqual(plain, set.codeOsbSeconds("G01", "C1C", epoch, scale));
    assert.notEqual(set.codeOsbSeconds("G01", "C1C", epoch, other).status, "available");
    assert.deepEqual(
      set.codeDsbSeconds("G01", "C1C", "C1W", epoch),
      set.codeDsbSeconds("G01", "C1C", "C1W", epoch, scale),
    );
    assert.deepEqual(
      set.phaseOsbCycles("G01", "L1C", epoch),
      set.phaseOsbCycles("G01", "L1C", epoch, scale),
    );
  }
});

test("the target of a bias record is a satellite, a system or a station", () => {
  const targets = new Set(s.loadBiasSinex(withScale("G")).records.map((record) => record.target));
  assert.ok(targets.has("G01"));
  for (const target of targets)
    assert.match(target, /^([A-Z]\d\d|GPS|GLONASS|Galileo|BeiDou)(:.+)?$/);
  const station = CODE_BIAS.replace(
    / OSB {2}G080 G01 {11}C1C/,
    " OSB  G080 G01 ALGO      C1C",
  ).replace(/ OSB {2}G080 G01 {11}C1W/, " OSB  G    G   ALGO      C1W");
  const records = s.loadBiasSinex(new TextEncoder().encode(station)).records;
  assert.equal(records[0].target, "G01:ALGO");
  assert.equal(records[1].target, "GPS:ALGO");
});
