import assert from "node:assert/strict";
import { test } from "node:test";

import {
  GroundStation,
  NavMessage,
  Tle,
  decodeRtcmFrame,
  eccentricToMean,
  eccentricToTrue,
  evaluateRtcmSsrVtec,
  geodesicDirectDetailed,
  geodesicInverseDetailed,
  meanToEccentric,
  meanToTrue,
  parseRinexNav,
  parseRinexNavRecords,
  solveKepler,
  sppInputsFromRtcmMsm,
  trueToEccentric,
  trueToMean,
} from "../pkg-node/sidereon.js";
import { f64Bits, fixture, fixtureJson, hexToF64 } from "./helpers.mjs";

const references = fixtureJson("named_references.json");
const assertBits = (actual, expected, label) =>
  assert.deepEqual(actual.map(f64Bits), expected.map(BigInt), label);
const hexWord = (word) => `0x${word}`;

test("elliptic anomaly conversions match Vallado's Newton routines", () => {
  for (const { m, ecc, output } of references.vallado.newtonm) {
    const mean = hexToF64(hexWord(m));
    const e = hexToF64(hexWord(ecc));
    assertBits([meanToEccentric(mean, e), meanToTrue(mean, e)], output.map(hexWord), "newtonm");
    assertBits([solveKepler(mean, e).anomaly], [hexWord(output[0])], "newtonm iterate");
  }
  for (const { e0, ecc, output } of references.vallado.newtone) {
    const eccentric = hexToF64(hexWord(e0));
    const e = hexToF64(hexWord(ecc));
    assertBits(
      [eccentricToMean(eccentric, e), eccentricToTrue(eccentric, e)],
      output.map(hexWord),
      "newtone",
    );
  }
  for (const { nu, ecc, output } of references.vallado.newtonnu) {
    const truth = hexToF64(hexWord(nu));
    const e = hexToF64(hexWord(ecc));
    assertBits([trueToEccentric(truth, e), trueToMean(truth, e)], output.map(hexWord), "newtonnu");
  }
});

test("assembled Galileo MSM4 L1 pseudoranges match the RTKLIB decoder", () => {
  const { frame, ranges } = references.rtklibMsm4;
  using nav = parseRinexNav(fixture("nav/ESBC00DNK_R_20201770000_01D_MN.rnx"));
  const message = decodeRtcmFrame(Buffer.from(frame, "hex")).message;
  const [epoch] = sppInputsFromRtcmMsm(
    nav,
    [message],
    () => ({
      epoch: { year: 2026, month: 9, day: 24, hour: 4, minute: 26, second: 0 },
      tRxJ2000S: 843582360,
    }),
    { signalPolicy: { E: ["C1C"] }, corrections: { ionosphere: false, troposphere: false } },
  );
  assert.deepEqual(
    Object.fromEntries(epoch.observations.map((r) => [r.satelliteId, f64Bits(r.pseudorangeM)])),
    Object.fromEntries(Object.entries(ranges).map(([id, word]) => [id, BigInt(word)])),
  );
});

test("GPS and QZSS CNAV orbit and clock match Orekit", () => {
  const records = parseRinexNavRecords(fixture("nav/BRD400DLR_S_20261800000_01H_MN_trim.rnx"));
  const types = {
    GCNAV: NavMessage.GpsCnav,
    GCNV2: NavMessage.GpsCnav2,
    JCNAV: NavMessage.QzssCnav,
    JCNV2: NavMessage.QzssCnav2,
  };
  try {
    for (const row of references.orekit.cases) {
      const type = types[row.satellite[0] + row.message];
      const label = `${row.satellite} ${row.message} ${row.offset_s} s`;
      const record = records.find((r) => r.satellite === row.satellite && r.message === type);
      assert.ok(record, label);
      using state = record.evaluate(hexToF64(row.toe_sow) + row.offset_s);
      assertBits([state.xM, state.yM, state.zM], row.position_m, label);
      assertBits(
        [state.clockPolynomialS, state.relativisticClockS, state.groupDelayS, state.clockS],
        [row.clock_poly_s, row.clock_rel_s, row.group_delay_s, row.l1ca_clock_s],
        label,
      );
    }
  } finally {
    records.forEach((record) => record.free());
  }
});

test("RTCM and IGS SSR VTEC geometry and harmonics match BNC", () => {
  const messages = new Map(
    Object.entries(references.bnc.frames).map(([type, frame]) => [
      Number(type),
      decodeRtcmFrame(Buffer.from(frame, "hex")).message,
    ]),
  );
  const tau = 2 * Math.PI;
  for (const row of references.bnc.cases) {
    const label = `${row.type} at ${row.epoch}: ${row.rx} to ${row.tx}`;
    const message = { ...messages.get(row.type), epochTimeS: row.epoch };
    const result = evaluateRtcmSsrVtec(message, row.rx, row.tx, row.epoch % 86400, row.hz);
    assert.equal(result.layers.length, row.layers.length, label);
    let slant = 0;
    row.layers.forEach((reference, i) => {
      const layer = result.layers[i];
      const longitude = hexToF64(`0x${reference.lambda}`);
      const signedSolarLongitude = hexToF64(`0x${reference.lonS}`) % tau;
      const wrapped =
        Math.abs(longitude) > Math.PI ? longitude - Math.sign(longitude) * tau : longitude;
      const solar = signedSolarLongitude < 0 ? signedSolarLongitude + tau : signedSolarLongitude;
      assertBits(
        [
          layer.pierceLatitudeRad,
          layer.pierceLongitudeRad,
          layer.sunFixedLongitudeRad,
          layer.vtecTecu,
        ],
        [`0x${reference.phi}`, f64Bits(wrapped), f64Bits(solar), `0x${reference.vtec}`],
        `${label}, layer ${i}`,
      );
      // IGS SSR v1.00 §4.5.1 uses the reciprocal of BNC's measured projection sine.
      const mapping = 1 / hexToF64(`0x${reference.projection}`);
      const stec = hexToF64(`0x${reference.vtec}`) * mapping;
      assertBits([layer.mappingFactor, layer.stecTecu], [f64Bits(mapping), f64Bits(stec)], label);
      slant += stec;
    });
    const delay = slant * hexToF64(`0x${row.metres_per_tecu}`);
    assertBits(
      [result.stecTecu, result.pseudorangeDelayM, result.phaseRangeAdvanceM],
      [slant, delay, -delay].map(f64Bits),
      label,
    );
  }
});

test("WGS84 direct and inverse results match GeographicLib", () => {
  for (const row of references.geographiclib.cases) {
    const [kind, label, ...words] = row.split(" ");
    const bits = words.map((word) => `0x${word}`);
    const input = bits.slice(0, 4).map(hexToF64);
    if (kind === "D") {
      const d = geodesicDirectDetailed(...input);
      assertBits(
        [d.lat2Deg, d.lon2Deg, d.azi2Deg, d.s12M, d.a12Deg, d.m12M, d.scale12, d.scale21],
        bits.slice(4),
        label,
      );
    } else {
      const i = geodesicInverseDetailed(...input);
      assertBits(
        [i.s12M, i.azi1Deg, i.azi2Deg, i.a12Deg, i.m12M, i.scale12, i.scale21],
        bits.slice(4),
        label,
      );
    }
  }
});

test("default pass search matches Skyfield event times and peak elevations", () => {
  for (const window of references.skyfield.windows) {
    const { latitude_deg, longitude_deg, altitude_m } = window.station;
    using tle = new Tle(window.line1, window.line2);
    using station = new GroundStation(latitude_deg, longitude_deg, altitude_m);
    const actual = tle.findPasses(
      station,
      BigInt(window.start_us),
      BigInt(window.end_us),
      window.mask_deg,
    );
    assert.deepEqual(
      actual.map((pass) => [
        pass.aosUnixUs.toString(),
        pass.culminationUnixUs.toString(),
        pass.losUnixUs.toString(),
        f64Bits(pass.maxElevationDeg),
      ]),
      window.passes.map((pass) => [
        pass.rise_us,
        pass.peak_us,
        pass.set_us,
        BigInt(pass.elevation_bits),
      ]),
      window.line1,
    );
  }
});
