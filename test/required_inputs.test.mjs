// Members that have no default: a call without one is refused, where 0 in its
// place would change the result without a word.
import test from "node:test";
import assert from "node:assert/strict";
import * as s from "../pkg-node/sidereon.js";
import { fixture } from "./helpers.mjs";

const missing = (name) => (error) => {
  assert.ok(error instanceof TypeError, String(error));
  assert.match(error.message, new RegExp(name));
  return true;
};

const COVARIANCE = Array.from({ length: 36 }, (_, i) => (i % 7 === 0 ? 1e-4 : 0));
const NOISE = { qRadialKm2S3: 1e-12, qTransverseKm2S3: 0, qNormalKm2S3: 0 };
const PARTIAL_NOISE = [
  [{}, "qRadialKm2S3"],
  [{ qRadialKm2S3: 1e-12 }, "qTransverseKm2S3"],
  [{ qRadialKm2S3: 1e-12, qTransverseKm2S3: 1e-12 }, "qNormalKm2S3"],
  [{ ...NOISE, qRadialKm2S3: null }, "qRadialKm2S3"],
  [{ ...NOISE, qNormalKm2S3: undefined }, "qNormalKm2S3"],
];

test("process noise states all three components", () => {
  const propagate = (processNoise) =>
    s.propagateCovariance({
      epochS: 0,
      positionKm: [7000, 0, 0],
      velocityKmS: [0, 7.546049108166282, 0],
      covariance: COVARIANCE,
      timesS: [0, 60],
      processNoise,
    });
  const transport = (processNoise) =>
    s.transportCovariance(
      COVARIANCE,
      [
        {
          stateTransitionMatrix: Array.from({ length: 36 }, (_, i) => (i % 7 === 0 ? 1 : 0)),
          dtS: 60,
          qRotationEpochS: 0,
          qRotationPositionKm: [7000, 0, 0],
          qRotationVelocityKmS: [0, 7.546049108166282, 0],
        },
      ],
      { processNoise },
    );
  for (const call of [propagate, transport]) {
    for (const [noise, name] of PARTIAL_NOISE) assert.throws(() => call(noise), missing(name));
    const variance = (noise) => call(noise).covariance[36 + 7];
    assert.ok(call(NOISE).covariance[36] > call(undefined).covariance[36]);
    assert.ok(Number.isFinite(variance(undefined)));
  }
});

test("a station states its height", () => {
  assert.throws(() => new s.GroundStation(51.5, -0.1), missing("altitudeM"));
  assert.throws(() => new s.GroundStation(51.5, -0.1, null), missing("altitudeM"));
  assert.equal(new s.GroundStation(51.5, -0.1, 0).altitudeM, 0);
  const station = { latitudeDeg: 51.5, longitudeDeg: -0.1 };
  const start = BigInt(Date.UTC(2024, 0, 1)) * 1000n;
  const end = start + 86_400_000_000n;
  assert.throws(() => s.observe(station, start, "sun"), missing("altitudeKm"));
  assert.throws(
    () => s.meridianTransits("sun", station, start, end, 1800, 1),
    missing("altitudeKm"),
  );
});

test("a range rate of a tight update states the satellite clock drift", () => {
  const filter = new s.GnssInsFilter({
    initialState: {
      tJ2000S: 646272000,
      positionEcefM: [4484128, 550582, 4487561],
      velocityEcefMps: [0, 0, 0],
      attitudeBodyToEcef: [1, 0, 0, 0, 1, 0, 0, 0, 1],
    },
    layout: "fifteen",
    covarianceDiagonal: Array(15).fill(10),
    imuSpec: "mems",
    tight: {},
  });
  const sp3 = s.loadSp3(fixture("sp3/COD0MGXFIN_20201770000_01D_05M_ORB.SP3"));
  assert.throws(
    () =>
      filter.updateTightSp3(sp3, {
        tJ2000S: 646272000,
        observations: [
          {
            satelliteId: "G08",
            pseudorangeM: 23825519.8,
            pseudorangeSigmaM: 3,
            rangeRate: { measuredRangeRateMS: 100, sigmaMS: 0.1 },
          },
        ],
      }),
    missing("satelliteClockDriftMS"),
  );
});

test("the range error of an SBAS satellite has its total or all components", () => {
  const all = { id: "G01", sigmaFltM: 1, sigmaUireM: 2, sigmaAirM: 0.4, sigmaTropoM: 0.1 };
  assert.ok(new s.SbasErrorModel([all, { id: "G02", sigmaM: 2 }]));
  for (const name of ["sigmaFltM", "sigmaUireM", "sigmaAirM", "sigmaTropoM"]) {
    const row = { ...all };
    delete row[name];
    assert.throws(() => new s.SbasErrorModel([row]), missing(name));
  }
});

test("lnavEncode needs the time of week", () => {
  const params = Object.fromEntries(
    [
      ..."weekNumber l2Code l2PDataFlag uraIndex svHealth iodc tgd toc af0 af1 af2 iode".split(" "),
      ..."crs deltaN m0 cuc eccentricity cus sqrtA toe fitIntervalFlag aodo cic".split(" "),
      ..."omega0 cis i0 crc omega omegaDot idot".split(" "),
    ].map((name) => [name, 0]),
  );
  assert.ok(s.lnavEncode(params, { tow: 100 }));
  assert.throws(() => s.lnavEncode(params, { alert: 0 }), missing("tow"));
  assert.throws(() => s.lnavEncode(params), TypeError);
});

test("a collision probability needs the hard-body radius", () => {
  const candidate = {
    tcaJdWhole: 2458302.5,
    tcaJdFraction: 0.75,
    tcaSecondsSinceWindowStart: 0,
    missDistanceKm: 1,
    relativePositionKm: [1, 0, 0],
    relativeVelocityKmS: [0, 1, 0],
  };
  assert.throws(
    () => s.tcaCollisionProbability(candidate, { method: "foster_equal_area" }),
    missing("hardBodyRadiusKm"),
  );
});

test("Klobuchar coefficients come with both rows", () => {
  const sp3 = s.loadSp3(fixture("sp3/COD0MGXFIN_20201770000_01D_05M_ORB.SP3"));
  const request = { observations: [], tRxJ2000S: 0, tRxSecondOfDayS: 0, dayOfYear: 1 };
  const row = [1e-8, 0, 0, 0];
  const corrections = { ionosphere: true };
  assert.throws(
    () => sp3.solveSpp({ ...request, corrections, klobuchar: { alpha: row } }),
    missing("beta"),
  );
  assert.throws(
    () => sp3.solveSpp({ ...request, corrections, beidouKlobuchar: { beta: row } }),
    missing("alpha"),
  );
});

test("a constellation record states its identity and state", () => {
  const record = {
    system: "gps",
    prn: 1,
    noradId: 37753,
    sp3Id: "G01",
    active: true,
    usable: true,
    source: {},
  };
  assert.ok(s.toCsv([record]).includes("37753"));
  for (const name of ["prn", "noradId", "sp3Id", "active", "usable"]) {
    const partial = { ...record };
    delete partial[name];
    assert.throws(() => s.toCsv([partial]), missing(name));
  }
});

test("a point of an SBAS grid states its time", () => {
  const point = { latDeg: 0, lonDeg: 0, verticalDelayM: 1, giveVarianceM2: 1 };
  const nav = s.parseRinexNav(fixture("nav/ESBC00DNK_R_20201770000_01D_MN.rnx"));
  const solve = (igp) =>
    nav.solveBroadcast({
      observations: [],
      tRxJ2000S: 646315200,
      tRxSecondOfDayS: 0,
      dayOfYear: 177,
      corrections: { ionosphere: true },
      sbasIono: { igps: [igp] },
    });
  for (const t0J2000S of [undefined, null]) {
    assert.throws(() => new s.SbasIonoGrid([{ ...point, t0J2000S }], 0), missing("t0J2000S"));
    assert.throws(() => solve({ ...point, t0J2000S }), missing("t0J2000S"));
  }
  assert.throws(() => solve({ ...point, t0J2000S: 646315200 }), { name: "PositioningError" });
  new s.SbasIonoGrid([{ ...point, t0J2000S: 0 }], 0).free();
});
