// The error budget of SBAS corrections and the group delay of a corrected source.
import assert from "node:assert/strict";
import { test } from "node:test";

import * as s from "../pkg-node/sidereon.js";
import { fixture } from "./helpers.mjs";

const near = (a, b, relative) =>
  assert.ok(Math.abs(a - b) <= relative * Math.abs(b), `${a} is not ${b} within ${relative}`);
const INDICATORS = Array.from({ length: 16 }, (_, index) => index);

test("the variances belong to the indicators", () => {
  const udre = INDICATORS.map((index) => s.sbasUdreVarianceM2(index));
  assert.deepEqual(udre.slice(14), [undefined, undefined]);
  assert.deepEqual(
    udre.slice(0, 14),
    udre.slice(0, 14).sort((a, b) => a - b),
  );
  const give = INDICATORS.map((index) => s.sbasGiveVarianceM2(index));
  assert.equal(give[0], 0.0084);
  assert.equal(give[14], 187.0826);
  assert.equal(give[15], undefined);
  for (const of of [s.sbasUdreVarianceM2, s.sbasGiveVarianceM2, s.sbasSigmaFltM]) {
    assert.throws(() => of(16), { name: "RangeError", message: /must be in 0\.\.=15/ });
    assert.throws(() => of(1.5), Error);
  }
});

test("the degradation enlarges the error of the corrections", () => {
  const variance = s.sbasUdreVarianceM2(5);
  using none = s.DegradationParams.none();
  assert.equal(s.sbasSigmaFltM(5, none), Math.sqrt(variance));
  using usual = s.DegradationParams.defaultParams();
  assert.equal(s.sbasSigmaFltM(5), s.sbasSigmaFltM(5, usual));
  using added = new s.DegradationParams(undefined, 0.3, undefined, 0.4);
  near(s.sbasSigmaFltM(5, added), Math.sqrt(variance) + 0.7, 1e-15);
  const rest = [undefined, 0.3, undefined, 0.4, undefined, undefined, true];
  using squared = new s.DegradationParams(...rest);
  near(s.sbasSigmaFltM(5, squared), Math.sqrt(variance + 0.25), 1e-15);
  assert.equal(s.sbasSigmaFltM(14, added), undefined);
  assert.equal(added.epsFcM, 0.3);
});

// The variance of UDREI 5 is 0.8315 m2, its root 0.911866218257919674 m.
const NONE = 0.9118662182579197;
const DEFAULT = 8.91186621825792;

test("the default adds eight metres and none adds nothing", () => {
  using none = s.DegradationParams.none();
  using usual = s.DegradationParams.defaultParams();
  using omitted = new s.DegradationParams();
  assert.equal(none.epsFcM, 0);
  for (const params of [usual, omitted]) assert.equal(params.epsFcM, 8);
  for (const params of [none, usual, omitted]) {
    assert.deepEqual(
      [params.deltaUdre, params.epsRrcM, params.epsLtcM, params.epsErM, params.epsIonoM],
      [1, 0, 0, 0, 0],
    );
    assert.equal(params.rssUdre, false);
  }
  near(s.sbasSigmaFltM(5, none), NONE, 1e-13);
  for (const given of [[], [undefined], [null], [usual], [omitted]]) {
    near(s.sbasSigmaFltM(5, ...given), DEFAULT, 1e-13);
  }
});

test("invalid terms are refused and an unmonitored satellite has no sigma", () => {
  const refused = {
    name: "RangeError",
    message: /deltaUdre has to be positive, the other terms non-negative, all finite/,
  };
  for (const value of [0, -1, NaN, Infinity]) {
    assert.throws(() => new s.DegradationParams(value), refused);
    if (value === 0) continue;
    for (let term = 1; term <= 5; term += 1) {
      const given = Array.from({ length: term + 1 }, (_, i) => (i === term ? value : undefined));
      assert.throws(() => new s.DegradationParams(...given), refused);
    }
  }
  using none = s.DegradationParams.none();
  using usual = s.DegradationParams.defaultParams();
  for (const given of [[], [none], [usual]]) {
    assert.equal(s.sbasSigmaFltM(14, ...given), undefined);
    assert.equal(s.sbasSigmaFltM(15, ...given), undefined);
  }
});

test("a sigma is given up to the range of a double", () => {
  for (const rssUdre of [false, true]) {
    const terms = [undefined, 1e200, undefined, undefined, undefined, undefined, rssUdre];
    using params = new s.DegradationParams(...terms);
    near(s.sbasSigmaFltM(5, params), 1e200, 1e-15);
  }
  using beyond = new s.DegradationParams(undefined, 1.7e308, undefined, 1.7e308);
  assert.throws(() => s.sbasSigmaFltM(5, beyond), { name: "RangeError", message: /beyond/ });
  assert.equal(s.sbasSigmaFltM(14, beyond), undefined);
});

test("degradation terms are added or squared", () => {
  for (const [given, expected] of [
    [[3, 0.5, 0.25, 1, 2], 6.485598654773759],
    [[3, 0.5, 0.25, 1, 2, 0, true], 3.5771497033252606],
    [[3, 0], 2.735598654773759],
  ]) {
    using params = new s.DegradationParams(...given);
    near(s.sbasSigmaFltM(5, params), expected, 1e-13);
  }
});

// G01 with UDREI 5 and four grid points in the mask: PRN mask, fast corrections, IGP mask
// and delays as 226-bit messages. The points are 20 N 0 E with GIVEI 15, 20 N 5 E with 5,
// 25 N 0 E with 7 and 25 N 5 E with 9, and their delays 0.625, 1.5, 2.375 and 3.25 m.
const UNEQUAL_GRID = [
  "5306000000000000000000000000000000000000000000000000000040",
  "5308400000000000000000000000000000000000000155555555555540",
  "5348500000000000000000000000000000060000018000000000000000",
  "5369000be13706286a4000000000000000000000000000000000000000",
];

function unequalGridStore() {
  const store = new s.SbasCorrectionStore();
  for (const body of UNEQUAL_GRID) {
    store.ingest(Buffer.from(body, "hex"), "body226", "S20", 2400, 10, "gpst");
  }
  return store;
}

const ZENITH = Math.PI / 2;
const L1_HZ = 1575420000;
const radians = (degrees) => (degrees * Math.PI) / 180;

function zenithModel(store, latDeg, lonDeg, degradation) {
  const [latRad, lonRad] = [radians(latDeg), radians(lonDeg)];
  const lineOfSight = [
    Math.cos(latRad) * Math.cos(lonRad),
    Math.cos(latRad) * Math.sin(lonRad),
    Math.sin(latRad),
  ];
  const geometry = {
    rows: [{ id: "G01", lineOfSight, system: "G", elevationRad: ZENITH }],
    receiver: { latRad, lonRad, heightM: 0 },
    clockSystems: ["G"],
  };
  const time = 2400 * 604800 + 12 - 630763200;
  return s.SbasErrorModel.fromStore(store, "S20", geometry, undefined, time, degradation);
}

test("a store gives the ionospheric sigma of its grid points", () => {
  using store = unequalGridStore();
  // 23.75 N 3.5 E is inside the triangle of the three monitored points.
  for (const [degradation, flt, uire] of [
    [undefined, DEFAULT, 0.780182670917523],
    [new s.DegradationParams(), DEFAULT, 0.780182670917523],
    [s.DegradationParams.none(), NONE, 0.780182670917523],
    [new s.DegradationParams(1, 0, 0, 0, 0, 0.75), NONE, 1.5232102065393907],
  ]) {
    using model = zenithModel(store, 23.75, 3.5, degradation);
    const [row] = model.rows;
    near(row.sigmaFltM, flt, 1e-12);
    near(row.sigmaUireM, uire, 1e-12);
  }
});

test("a pierce point outside the monitored triangle is refused", () => {
  using store = unequalGridStore();
  const look = (latDeg, lonDeg) => ["S20", radians(latDeg), radians(lonDeg), 0, ZENITH, 0, L1_HZ];
  near(store.ionoSlantDelayM(...look(23.75, 3.5)), 2.55, 1e-12);
  near(store.ionoSlantVarianceDo229M2(...look(23.75, 3.5)), 0.608685, 1e-12);
  assert.equal(store.ionoSlantDelayM(...look(21.40625, 1.40625)), undefined);
  assert.equal(store.ionoSlantVarianceDo229M2(...look(21.40625, 1.40625)), undefined);
  for (const degradation of [undefined, new s.DegradationParams(1, 0, 0, 0, 0, 0.75)]) {
    assert.throws(() => zenithModel(store, 21.40625, 1.40625, degradation), RangeError);
  }
});

test("the local errors follow the elevation", () => {
  near(s.sbasSigmaTropoM(Math.PI / 2), 0.12, 1e-3);
  assert.ok(s.sbasSigmaTropoM(0.1) > s.sbasSigmaTropoM(0.2));
  near(s.sbasSigmaAirMultipathM(0), 0.66, 1e-15);
  assert.throws(() => s.sbasSigmaTropoM(NaN), RangeError);
  assert.throws(() => s.sbasSigmaAirMultipathM(Infinity), RangeError);
});

test("a corrected source gives the group delay of its broadcast record", () => {
  using nav = s.loadRinexNav(fixture("nav/ESBC00DNK_R_20201770000_01D_MN.rnx"));
  using store = new s.SbasCorrectionStore();
  const time = 2111 * 604800 + 352801 - 630763200;
  using mixed = new s.SbasCorrectedEphemeris(nav, store, "S29");
  const delay = mixed.singleFrequencyGroupDelayS("G01", time);
  assert.equal(typeof delay, "number");
  assert.equal(delay, nav.singleFrequencyGroupDelayS("G01", time));
  using only = new s.SbasCorrectedEphemeris(nav, store, "S29", "sbasOnly");
  assert.equal(only.singleFrequencyGroupDelayS("G01", time), undefined);
  assert.throws(() => mixed.singleFrequencyGroupDelayS("G01", NaN), RangeError);
});
