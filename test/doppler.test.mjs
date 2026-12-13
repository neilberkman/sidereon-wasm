import { test } from "node:test";
import assert from "node:assert/strict";

import { dopplerRangeRate, dopplerShift } from "../pkg-node/sidereon.js";
import { fixtureJson, f64Bits, hexToF64 } from "./helpers.mjs";

const rows = fixtureJson("skyfield_time_doppler.json").doppler;

for (const row of rows) {
  const position = Float64Array.from(row.position_km, hexToF64);
  const velocity = Float64Array.from(row.velocity_km_s, hexToF64);
  const coordinates = [...row.station_deg_deg_km.map(hexToF64), ...row.utc];

  test(`range rate, ratio, and carrier shift match Skyfield at ${row.utc.join(" ")} UTC`, () => {
    const [rangeRate, ratio] = dopplerRangeRate(position, velocity, ...coordinates);
    assert.equal(f64Bits(rangeRate), BigInt(row.range_rate_km_s));
    assert.equal(f64Bits(ratio), BigInt(row.doppler_ratio));
    using shift = dopplerShift(position, velocity, ...coordinates, hexToF64(row.frequency_hz));
    assert.equal(f64Bits(shift.rangeRateKmS), BigInt(row.range_rate_km_s));
    assert.equal(f64Bits(shift.dopplerRatio), BigInt(row.doppler_ratio));
    assert.equal(f64Bits(shift.dopplerHz), BigInt(row.doppler_hz));
  });
}

test("dopplerRangeRate rejects a wrong-length state vector", () => {
  assert.throws(() =>
    dopplerRangeRate(
      Float64Array.of(1, 2),
      Float64Array.of(0, 0, 0),
      40,
      -74,
      0,
      2018,
      7,
      4,
      0,
      0,
      0,
    ),
  );
});
