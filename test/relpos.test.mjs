import { test } from "node:test";
import assert from "node:assert/strict";
import * as s from "../pkg-node/sidereon.js";
import { fixtureJson, f64Bits } from "./helpers.mjs";

function checkVector(actual, expected) {
  const words = new BigUint64Array(expected.length);
  for (const [i, bits] of expected.entries) words[i] = BigInt(bits);
  assert.deepEqual(new BigUint64Array(actual.buffer, actual.byteOffset, actual.length), words);
}

test("RTKLIB satellite table and status codes", () => {
  const { satelliteNumbers } = fixtureJson("relpos.json");
  assert.equal(s.rtklibMaxsat(), satelliteNumbers.length);
  for (const [index, token] of satelliteNumbers.entries()) {
    const sat = index + 1;
    const system = token[0];
    const prn = Number(token.slice(1));
    assert.deepEqual(s.rtklibSatelliteSystem(sat), { system, prn });
    assert.equal(s.rtklibSatelliteNumber(system, prn), sat);
  }
  assert.deepEqual(s.rtklibSatelliteSystem(96), { system: "J", prn: 193 });
  for (const sat of [-1, 0, s.rtklibMaxsat() + 1, 2 ** 32, Number.MAX_VALUE])
    assert.equal(s.rtklibSatelliteSystem(sat), undefined);
  for (const sat of [-0.5, 1.5, NaN, Infinity])
    assert.throws(() => s.rtklibSatelliteSystem(sat), RangeError);
  assert.equal(s.rtklibSatelliteNumber("G", 33), undefined);
  assert.throws(() => s.rtklibSatelliteNumber("G", 1.5), RangeError);
  assert.deepEqual(
    ["None", "Fixed", "Float", "Differential", "Single"].map((key) => s.RelposStatus[key]),
    [0, 1, 2, 4, 5],
  );
});

test("relative positioning checks option names and antenna dimensions", () => {
  const { options } = fixtureJson("relpos.json");
  const defaults = s.RtklibRelpos.defaultOptions();
  const typo = { ...options, elevationMaskRads: 1.55 };
  delete typo.elevationMaskRad;
  assert.throws(() => new s.RtklibRelpos(typo), /elevationMaskRads/);
  for (const field of [
    "baseEcefM",
    "codePhaseRatio",
    "maxInnovationM",
    "antennaDeltaEnuM",
    "antennaOffsetEnuM",
  ]) {
    const input = { ...defaults, ...options };
    for (let row = input[field]; Array.isArray(row); row = row[0]) {
      row.push(row[0]);
      assert.throws(() => new s.RtklibRelpos(input), TypeError);
      row.pop();
    }
  }
});

test("malformed relative epochs leave the first fix and covariance untouched", () => {
  const { options, epochs } = fixtureJson("relpos.json");
  using filter = new s.RtklibRelpos(options);
  const first = epochs[0];
  for (const mutate of [
    (e) => e.observations[0].satellitePositionM.push(NaN),
    (e) => e.observations[0].codes.push(1),
    (e) => e.observations[0].time.push(0),
    (e) => e.roverFix.ecefM.push(0),
    (e) => e.roverFix.azimuthElevationRad[0].push(0),
    (e) => Object.assign(e, { observation: [] }),
    (e) => Object.assign(e.roverFix, { satellite: 1 }),
    (e) => Object.assign(e.observations[0], { satelliteClock: 0 }),
  ]) {
    const input = structuredClone(first.input);
    mutate(input);
    assert.throws(() => filter.update(input), TypeError);
    assert.equal(filter.relativeEpochs, 0n);
  }
  assert.equal(filter.update(first.input), first.ok);
  checkVector(filter.state, first.state);
  checkVector(filter.covariance, first.covariance);
});

test("WTZR/WTZZ static L1 states and covariance match RTKLIB across epochs", () => {
  const { options, epochs } = fixtureJson("relpos.json");
  const defaults = s.RtklibRelpos.defaultOptions();
  assert.equal(defaults.dynamics, false);
  assert.equal(defaults.glonassAmbiguityMode, "off");
  using accepted = new s.RtklibRelpos({ mode: "static", baseEcefM: options.baseEcefM });
  assert.equal(accepted.relativeEpochs, 0n);
  assert.throws(
    () => new s.RtklibRelpos({ ...defaults, dynamics: true }),
    (e) => e.name === "RelposError" && e.detail.kind === "INVALID_OPTIONS",
  );
  using filter = new s.RtklibRelpos({ ...defaults, ...options });
  for (const expected of epochs) {
    const { observations, roverFix } = expected.input;
    for (const record of [...observations, roverFix]) {
      using time = new s.RtklibEpoch(BigInt(record.time[0]), record.time[1]);
      record.time = time.parts();
    }
    assert.equal(filter.update(expected.input), expected.ok);
    for (const key of ["status", "satellites", "fixCount"])
      assert.equal(filter[key], expected[key]);
    assert.equal(f64Bits(filter.ratio), f64Bits(expected.ratio));
    assert.equal(filter.relativeEpochs, BigInt(expected.relativeEpochs));
    assert.deepEqual(Array.from(filter.positionEcefM), expected.positionEcefM);
    assert.deepEqual(Array.from(filter.baseEcefM), options.baseEcefM);
    for (let sat = 1; sat <= s.rtklibMaxsat(); sat++)
      assert.equal(filter.validSatellite(sat, 0), expected.valid.includes(sat));
    const check = () => {
      for (const key of ["state", "covariance", "fixedState", "fixedCovariance"])
        checkVector(filter[key], expected[key]);
    };
    check();
    const bad = observations.with(0, { ...observations[0], satelliteClockS: NaN });
    assert.throws(
      () => filter.update({ observations: bad, roverFix }),
      (e) =>
        e.name === "RelposError" &&
        e.detail.kind === "NON_FINITE_OBSERVATION" &&
        e.detail.receiver === "rover",
    );
    assert.throws(
      () => filter.update({ observations, roverFix: { ...roverFix, azimuthElevationRad: [] } }),
      (e) => e.detail.kind === "ROVER_ANGLES",
    );
    check();
  }
});
