// Results at the end of the range of a double, and inputs outside the stated limits.
import assert from "node:assert/strict";
import { test } from "node:test";

import * as s from "../pkg-node/sidereon.js";

test("a DOP beyond the range is zero", () => {
  const low = (elevation) =>
    Float64Array.from([0, 1, 2, 3].flatMap((q) => [(q * Math.PI) / 2, elevation * (1 + (q % 2))]));
  const { gdop } = s.dopRtklib(low(2 ** -1023), 0);
  assert.ok(gdop > 8e307 && Number.isFinite(gdop));
  const dop = s.dopRtklib(low(2 ** -1024), 0);
  assert.deepEqual([dop.gdop, dop.pdop, dop.hdop, dop.vdop, dop.tdop], [0, 0, 0, 0, 0]);
  assert.throws(() => s.tryDopRtklib(low(2 ** -1024), 0), Error);
});

test("the ADD model refuses values outside its limits", () => {
  const model = ({ ura = 0.75, ure = 0.5, bias = 0.5, pSat = 1e-5 }) =>
    s.araimSatelliteIsmModelAddV30("GPS", Math.PI / 2, ura, ure, bias, pSat);
  assert.equal(model({ ura: 1e30, ure: 1e30, bias: 1e30 }).effectiveSigmaIntM, 1e30);
  assert.equal(model({ pSat: 0 }).pSat, 0);
  for (const values of [
    { ura: 1.1e30 },
    { ure: 1.1e30 },
    { ura: -1 },
    { bias: 1.1e30 },
    { bias: -1 },
    { pSat: 1e-101 },
    { pSat: 1 },
    { pSat: NaN },
  ]) {
    assert.throws(
      () => model(values),
      (error) => error.detail.kind === "invalidIsm",
    );
  }
});

test("a reliability beyond the range is refused", () => {
  const report = (sigmaM) =>
    s.reliabilityDesign(
      ["a", "b"].map((id) => ({ id, designRow: [1], sigmaM })),
      { lambda0Override: Number.MAX_VALUE },
    );
  assert.ok(Number.isFinite(report(1).perObservation[0].mdbM));
  assert.throws(
    () => report(1e154),
    (error) => error.detail.kind === "INVALID_RELIABILITY_PARAMETER",
  );
});

test("a station displacement beyond the range is refused", () => {
  const coefficients = (value) =>
    [0, 1, 2].map((row) =>
      Array.from({ length: 11 }, (_, i) => (row === 2 && i === 0 ? value : 0)),
    );
  const displacement = (poleTide) =>
    s.stationTideDisplacement({
      stationEcefM: [6_378_137, 1, 1000],
      year: 2020,
      month: 1,
      day: 1,
      hour: 12,
      minute: 0,
      second: 0,
      solidEarthTide: false,
      poleTide,
      xpArcsec: -1.79e308,
      ypArcsec: 0,
      oceanAmplitudeM: coefficients(1.79e308),
      oceanPhaseDeg: coefficients(24),
    });
  assert.ok(displacement(false).ecefM.every(Number.isFinite));
  assert.throws(
    () => displacement(true),
    (error) =>
      error.name === "TideError" &&
      error.detail.kind === "INVALID_INPUT" &&
      error.detail.field === "displacement",
  );
});

test("Sun-fixed axes exist beside the radial direction", () => {
  const position = [3427801.6978253075, -25034173.14672099, -8183761.383396977];
  const sun = [20315911228.613575, -148372655178.15408, -48503555467.263214];
  using dyb = s.dybAxes(position, sun);
  const axes = [dyb.d, dyb.y, dyb.b];
  axes.forEach((a, i) =>
    axes.forEach((b, j) => {
      const product = a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
      assert.ok(Math.abs(product - (i === j ? 1 : 0)) < 1e-12);
    }),
  );
  const radial = position.map((x) => 8192 * x);
  assert.throws(() => s.dybAxes(position, radial), Error);
});
