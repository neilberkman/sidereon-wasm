import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

import * as s from "../pkg-node/sidereon.js";

const FIXTURES_DIR = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "fixtures");

function fixtureJson(name) {
  return JSON.parse(fs.readFileSync(path.join(FIXTURES_DIR, name), "utf8"));
}

function readFixtureBytes(rel) {
  return new Uint8Array(fs.readFileSync(path.join(FIXTURES_DIR, rel)));
}

function f64Hex(v) {
  const buf = new ArrayBuffer(8);
  new DataView(buf).setFloat64(0, v, false);
  return Array.from(new Uint8Array(buf), (b) => b.toString(16).padStart(2, "0")).join("");
}

function hexToF64(hex) {
  const clean = hex.startsWith("0x") ? hex.slice(2) : hex;
  const buf = new ArrayBuffer(8);
  const bytes = new Uint8Array(buf);
  for (let i = 0; i < 8; i += 1) {
    bytes[i] = Number.parseInt(clean.slice(i * 2, i * 2 + 2), 16);
  }
  return new DataView(buf).getFloat64(0, false);
}

function assertBits(actual, expectedHex, label) {
  assert.equal(f64Hex(actual), expectedHex, `${label}: got ${actual} (${f64Hex(actual)})`);
}

function assertBitsArray(actual, expectedHexes, label) {
  assert.equal(actual.length, expectedHexes.length, `${label}: length mismatch`);
  for (let i = 0; i < expectedHexes.length; i += 1) {
    assertBits(actual[i], expectedHexes[i], `${label}[${i}]`);
  }
}

test("rinex_nav: selection policy, BeiDou SPP signals, SBAS records, and unknown transmission sentinels", () => {
  const fx = fixtureJson("v470_goldens.json").navIlsLsq.rinexNav;
  const esbcBytes = readFixtureBytes("nav/ESBC00DNK_R_20201770000_01D_MN.rnx");

  assert.equal(
    s.broadcastSelectionPolicyLabel(s.BroadcastSelectionPolicy.RtklibNearestReference),
    "rtklibNearestReference",
  );
  assert.equal(
    s.broadcastSelectionPolicyLabel(s.BroadcastSelectionPolicy.LatestUsable),
    "latestUsable",
  );
  assert.equal(s.beidouSppSignalLabel(s.BeidouSppSignal.B1i), "b1i");
  assert.equal(s.beidouSppSignalLabel(s.BeidouSppSignal.B2i), "b2i");
  assert.equal(s.beidouSppSignalLabel(s.BeidouSppSignal.B3i), "b3i");
  assert.equal(s.beidouSppSignalLabel(s.BeidouSppSignal.B1c), "b1c");
  assert.equal(s.beidouSppSignalFrequencyHz(s.BeidouSppSignal.B1i), 1561.098e6);

  using store = s.parseRinexNav(esbcBytes);
  assert.equal(store.selectionPolicy, s.BroadcastSelectionPolicy.LatestUsable);
  assert.deepEqual(store.beidouSppSignals, [s.BeidouSppSignal.B1i, s.BeidouSppSignal.B3i]);
  assert.equal(store.sbasRecordCount, fx.esbcSbasCount);

  // Share Arc via asEphemerisSource() first to verify copy-on-write mutation works safely
  using sharedSource = store.asEphemerisSource();
  assert.ok(sharedSource.queryTimeScale !== undefined);

  store.setBeidouSppSignals(s.BeidouSppSignal.B1i, s.BeidouSppSignal.B2i);
  assert.deepEqual(store.beidouSppSignals, [s.BeidouSppSignal.B1i, s.BeidouSppSignal.B2i]);
  assert.throws(
    () => store.setBeidouSppSignals(s.BeidouSppSignal.B1i, s.BeidouSppSignal.B1i),
    Error,
  );

  const { RtklibNearestReference, LatestUsable } = s.BroadcastSelectionPolicy;
  for (const policy of [RtklibNearestReference, LatestUsable]) {
    store.setSelectionPolicy(policy);
    assert.equal(store.selectionPolicy, policy);
  }

  const records = store.records;
  try {
    const bdsRec = records.find((r) => r.satellite === fx.bdsSat);
    assert.ok(bdsRec);
    using gd = bdsRec.groupDelays;
    assertBits(gd.beidouCodeDelayM(s.BeidouSppSignal.B1i), fx.b1iDelayHex, "b1i delay");
    assertBits(
      gd.beidouIonosphereFreeDelayM(s.BeidouSppSignal.B1i, s.BeidouSppSignal.B2i),
      fx.b1iB2iIfDelayHex,
      "b1i/b2i IF delay",
    );
    assertBits(
      gd.beidouIonosphereFreeCodeM(
        s.BeidouSppSignal.B1i,
        s.BeidouSppSignal.B2i,
        22000000.0,
        22000012.5,
      ),
      fx.b1iB2iIfCodeHex,
      "b1i/b2i IF code",
    );
    assert.equal(
      gd.beidouIonosphereFreeDelayM(s.BeidouSppSignal.B1i, s.BeidouSppSignal.B1i),
      undefined,
    );
  } finally {
    for (const r of records) r.free();
  }

  using tBdsEp = s.RtklibEpoch.fromCivil(2020, 6, 25, 0, 30, 0.0);
  assertBits(
    store.beidouIonosphereFreeCodeAt(fx.bdsSat, tBdsEp, 22000000.0, 22000012.5),
    fx.storeIfCodeHex,
    "store beidouIonosphereFreeCodeAt",
  );

  // RINEX 4 STO & EOP frames on KMS300DNK fixture
  using kmsFile = s.parseRinexNavFile(readFixtureBytes("nav/KMS300DNK_R_20221591000_01H_MN.rnx"));
  assert.equal(kmsFile.systemTimeOffsets.length, fx.kmsStoCount);
  assert.equal(kmsFile.earthOrientations.length, fx.kmsEopCount);

  // Unknown transmission-time sentinel (.9999E+09) in GPS, GLONASS, SBAS records
  const sbasNav = [
    "     3.04           N: GNSS NAV DATA    M: MIXED            RINEX VERSION / TYPE",
    "                                                            END OF HEADER",
    "S20 2020 06 25 00 00 00 0.000000000000E+00 0.000000000000E+00 9.999000000000E+08",
    "     4.216400000000E+04 0.000000000000E+00 0.000000000000E+00 0.000000000000E+00",
    "     0.000000000000E+00 0.000000000000E+00 0.000000000000E+00 2.000000000000E+00",
    "     0.000000000000E+00 0.000000000000E+00 0.000000000000E+00 1.000000000000E+00",
    "",
  ].join("\n");
  const sbasBytes = new TextEncoder().encode(sbasNav);
  const sbasRecs = s.parseRinexSbasRecords(sbasBytes);
  try {
    assert.equal(sbasRecs.length, 1);
    assert.equal(sbasRecs[0].satellite, "S20");
    assert.equal(sbasRecs[0].messageFrameTimeS, 9.999e8);
    assert.equal(sbasRecs[0].knownMessageFrameTimeS, undefined);
    const evalSbas = sbasRecs[0].positionClockAtJ2000S(sbasRecs[0].t0J2000S);
    assert.equal(evalSbas.positionM[0], 42164000.0);
  } finally {
    for (const r of sbasRecs) r.free();
  }

  // Replace GPS transmission time field with .9999E+09 sentinel
  const gpsText = new TextDecoder().decode(
    readFixtureBytes("nav/BRDC00IGS_R_20240050000_01D_MN_G03_G04_G05.rnx"),
  );
  const gpsLines = gpsText.split("\n");
  const headerEnd = gpsLines.findIndex((l) => l.includes("END OF HEADER"));
  // Orbit-7 line is 7 lines after the record epoch line
  const orb7Idx = headerEnd + 8;
  gpsLines[orb7Idx] = "     9.999000000000E+08 4.000000000000E+00";
  const sentinelRecs = s.parseRinexNavRecords(new TextEncoder().encode(gpsLines.join("\n")));
  try {
    assert.equal(sentinelRecs[0].statedTransmissionTimeSow, 9.999e8);
    assert.equal(sentinelRecs[0].transmissionTimeSow, undefined);
  } finally {
    for (const r of sentinelRecs) r.free();
  }
});

test("spp and sbas: placement pseudoranges, DopplerEarthRotation, SbasIonoGrid variance models and t0J2000S", () => {
  const fx = fixtureJson("v470_goldens.json").navIlsLsq;
  const fused = fixtureJson("core_goldens.json").sppDoppler;
  using sp3 = s.loadSp3(readFixtureBytes("GRG0MGXFIN_20201760000_01D_15M_ORB.SP3"));

  const receiver = fused.receiverEcefM.map(hexToF64);
  const tRx = hexToF64(fused.tRxJ2000S);
  const observations = fused.observations.map((o) => ({
    satelliteId: o.satelliteId,
    pseudorangeM: hexToF64(o.pseudorangeM),
  }));
  const doppler = fused.doppler.map((d) => ({
    satelliteId: d.satelliteId,
    dopplerHz: hexToF64(d.dopplerHz),
    carrierHz: hexToF64(d.carrierHz),
  }));
  const req = {
    observations,
    tRxJ2000S: tRx,
    tRxSecondOfDayS: 43200,
    dayOfYear: 176,
    initialGuess: [...receiver, 0.0],
    corrections: { ionosphere: false, troposphere: false },
    withGeodetic: true,
  };

  // Placement pseudoranges (both via Sp3 method and polymorphic EphemerisSource)
  const placementMap = Object.fromEntries(
    observations.map((o) => [o.satelliteId, o.pseudorangeM + 1500.0]),
  );
  using placedSp3 = sp3.solveSppWithPlacementPseudoranges(req, { pseudorangesM: placementMap });
  assertBitsArray(placedSp3.positionM, fx.spp.placedPosHex, "placed position");
  assertBits(placedSp3.rxClockS, fx.spp.placedClockHex, "placed clock");

  using ephSource = sp3.asEphemerisSource();
  using placedPoly = s.solveSppWithPlacementPseudoranges(ephSource, req, {
    pseudorangesM: observations.map((o) => [o.satelliteId, o.pseudorangeM + 1500.0]),
  });
  assertBitsArray(placedPoly.positionM, fx.spp.placedPosHex, "placed poly position");

  // Unknown key in placement throws TypeError; beidouIfBiasCorrected on SP3 throws
  assert.throws(
    () => sp3.solveSppWithPlacementPseudoranges(req, { pseudorangesM: placementMap, bad: 1 }),
    TypeError,
  );
  assert.throws(
    () =>
      sp3.solveSppWithPlacementPseudoranges(req, {
        pseudorangesM: placementMap,
        beidouIfBiasCorrected: true,
      }),
    Error,
  );

  // DopplerEarthRotation options
  assert.equal(s.dopplerEarthRotationLabel(s.DopplerEarthRotation.RtklibResdop), "rtklibResdop");
  assert.equal(
    s.dopplerEarthRotationLabel(s.DopplerEarthRotation.RangeDerivative),
    "rangeDerivative",
  );
  using dopRtk = sp3.solveSppWithDopplerVelocityWithOptions(req, doppler, {
    earthRotation: s.DopplerEarthRotation.RtklibResdop,
  });
  using dopRange = s.solveSppWithDopplerVelocityWithOptions(ephSource, req, doppler, {
    earthRotation: "rangeDerivative",
  });
  assertBitsArray(dopRtk.velocity.velocityMS, fx.spp.dopRtkVelHex, "dopRtk vel");
  assertBitsArray(dopRange.velocity.velocityMS, fx.spp.dopRangeVelHex, "dopRange vel");
  assertBits(dopRange.velocity.clockDriftSS, fx.spp.dopRangeDriftHex, "dopRange drift");
  assert.notEqual(dopRtk.velocity.velocityMS[0], dopRange.velocity.velocityMS[0]);

  // SbasIonoGrid + SbasIonoVarianceModel + non-zero t0J2000S preservation!
  assert.equal(
    s.sbasIonoVarianceModelLabel(s.SbasIonoVarianceModel.RtklibAgeScaled),
    "rtklibAgeScaled",
  );
  assert.equal(s.sbasIonoVarianceModelLabel(s.SbasIonoVarianceModel.Do229), "do229");

  const t0Igp = hexToF64(fx.sbas.t0IgpHex);
  const igps = [];
  for (const lat of [30.0, 35.0, 40.0, 45.0, 50.0, 55.0]) {
    for (const lon of [-15.0, -10.0, -5.0, 0.0, 5.0, 10.0, 15.0, 20.0, 25.0]) {
      igps.push({
        latDeg: lat,
        lonDeg: lon,
        verticalDelayM: 1.5 + 0.02 * (lat - 30.0) + 0.01 * (lon + 15.0),
        giveVarianceM2: 0.2994,
        t0J2000S: t0Igp,
      });
    }
  }
  using plainGrid = new s.SbasIonoGrid(igps, 2);
  assert.equal(plainGrid.varianceModel, s.SbasIonoVarianceModel.Do229);
  using gridRtk = plainGrid.withVarianceModel(s.SbasIonoVarianceModel.RtklibAgeScaled);
  using gridDo229 = gridRtk.withVarianceModel(s.SbasIonoVarianceModel.Do229);
  assert.equal(gridRtk.varianceModel, s.SbasIonoVarianceModel.RtklibAgeScaled);
  assert.equal(gridDo229.varianceModel, s.SbasIonoVarianceModel.Do229);
  assert.equal(gridDo229.iodi, 2);

  // Verify non-zero t0J2000S and varianceModel survive toPlain() round-trip!
  const plain = gridDo229.toPlain();
  assert.equal(plain.varianceModel, "do229");
  assertBits(plain.igps[0].t0J2000S, fx.sbas.t0IgpHex, "plain t0J2000S preserved");

  const degToRad = Math.PI / 180;
  using rxGeo = new s.Wgs84Geodetic(45.0 * degToRad, 6.0 * degToRad, 50.0);
  const el = 40.0 * degToRad;
  const az = 120.0 * degToRad;
  const fL1 = 1575420000.0;
  assertBits(gridRtk.slantDelayM(rxGeo, el, az, fL1), fx.sbas.delayHex, "sbas delay");
  assertBits(gridRtk.slantVarianceM2(rxGeo, el, az, fL1, tRx), fx.sbas.varRtkHex, "sbas var rtk");
  assertBits(
    gridDo229.slantVarianceM2(rxGeo, el, az, fL1, tRx),
    fx.sbas.varDo229Hex,
    "sbas var do229",
  );
  assertBits(
    gridRtk.slantVarianceDo229M2(rxGeo, el, az, fL1),
    fx.sbas.varDo229Hex,
    "sbas var do229 explicit",
  );
  assertBits(
    gridRtk.slantVarianceWithModelM2(rxGeo, el, az, fL1, tRx, s.SbasIonoVarianceModel.Do229),
    fx.sbas.varDo229Hex,
    "sbas var withModel",
  );

  // Verify SppRequest.sbasIono honors varianceModel AND preserves non-zero t0J2000S bit-for-bit
  const sbasReqRtk = {
    ...req,
    corrections: { ionosphere: true, troposphere: false },
    sbasIono: gridRtk.toPlain(),
  };
  const sbasReqDo229 = {
    ...req,
    corrections: { ionosphere: true, troposphere: false },
    sbasIono: gridDo229.toPlain(),
  };
  using solSbasRtk = sp3.solveSpp(sbasReqRtk);
  using solSbasDo229 = sp3.solveSpp(sbasReqDo229);
  assertBitsArray(solSbasRtk.positionM, fx.sbas.sppRtkPosHex, "solSbasRtk pos");
  assertBitsArray(solSbasDo229.positionM, fx.sbas.sppDo229PosHex, "solSbasDo229 pos");
  assertBits(solSbasRtk.positionCovarianceEcefM2[0], fx.sbas.sppRtkCov00Hex, "solSbasRtk cov00");
  assertBits(
    solSbasDo229.positionCovarianceEcefM2[0],
    fx.sbas.sppDo229Cov00Hex,
    "solSbasDo229 cov00",
  );
  assert.notEqual(solSbasRtk.positionCovarianceEcefM2[0], solSbasDo229.positionCovarianceEcefM2[0]);
});

test("ils and relpos: lambdaIlsSearchWithOptions and hydrostaticTroposphere", () => {
  const fx = fixtureJson("v470_goldens.json").navIlsLsq.ils;
  assert.ok(s.maxLambdaSearchIterations() >= 1_000_000);

  const floatCycles = new Float64Array([2.35, -1.72, 4.18]);
  const cov = [
    [0.45, 0.28, 0.12],
    [0.28, 0.39, 0.16],
    [0.12, 0.16, 0.31],
  ];
  const res = s.lambdaIlsSearchWithOptions(floatCycles, cov, 3.0, { iterationLimit: 500 });
  assert.deepEqual(res.fixed, fx.fixed);
  assertBits(res.ratio, fx.ratioHex, "ils ratio");
  assertBits(res.bestScore, fx.bestScoreHex, "ils bestScore");

  // Iteration limit 1 must throw typed LambdaSearchError
  assert.throws(
    () => s.lambdaIlsSearchWithOptions(floatCycles, cov, 3.0, { iterationLimit: 1 }),
    (err) =>
      err.name === "LambdaSearchError" &&
      err.detail?.kind === "ITERATION_LIMIT_EXCEEDED" &&
      err.detail?.limit === 1,
  );
  assert.throws(
    () => s.lambdaIlsSearchWithOptions(floatCycles, cov, 3.0, { badKey: 1 }),
    TypeError,
  );

  // Relpos hydrostaticTroposphere option (default true, toggleable to false)
  const relposFx = fixtureJson("v470_goldens.json").navIlsLsq.relpos;
  const defaults = s.RtklibRelpos.defaultOptions();
  assert.equal(defaults.hydrostaticTroposphere, true);
  const { options, epochs } = fixtureJson("relpos.json");
  using filterOn = new s.RtklibRelpos({ ...options, hydrostaticTroposphere: true });
  using filterOff = new s.RtklibRelpos({ ...options, hydrostaticTroposphere: false });
  const inputOn = structuredClone(epochs[0].input);
  const inputOff = structuredClone(epochs[0].input);
  for (const input of [inputOn, inputOff]) {
    for (const record of [...input.observations, input.roverFix]) {
      using time = new s.RtklibEpoch(BigInt(record.time[0]), record.time[1]);
      record.time = time.parts();
    }
  }
  assert.equal(filterOn.update(inputOn), true);
  assert.equal(filterOff.update(inputOff), relposFx.hydrostaticFalseOk);
  assertBitsArray(
    filterOff.positionEcefM,
    relposFx.hydrostaticFalsePosHex,
    "relpos hydro=false pos",
  );
  assert.notEqual(
    f64Hex(filterOn.positionEcefM[0]),
    f64Hex(filterOff.positionEcefM[0]),
    "toggling hydrostaticTroposphere must affect the position estimate",
  );
});

test("linear_least_squares and trls: BVLS, NNLS, dense QP, MinpackLmpar, diffStep, and FiniteDiffScaling", () => {
  const fx = fixtureJson("v470_goldens.json").navIlsLsq.lsq;

  assert.equal(s.bvlsStatusLabel(s.BvlsStatus.Optimality), "optimality");
  assert.equal(s.qpStatusLabel(s.QpStatus.Optimal), "optimal");
  assert.equal(s.qpStatusLabel(s.QpStatus.Relaxed), "relaxed");
  assert.equal(s.trustRegionSubproblemLabel(s.TrustRegionSubproblem.SciPy), "scipy");
  assert.equal(s.trustRegionSubproblemLabel(s.TrustRegionSubproblem.MinpackLmpar), "minpackLmpar");
  assert.equal(s.finiteDiffScalingLabel(s.FiniteDiffScaling.Unscaled), "unscaled");
  assert.equal(s.finiteDiffScalingLabel(s.FiniteDiffScaling.FromXScale), "fromXScale");

  const a = new Float64Array([
    1.0, 2.0, -1.0, 3.0, -1.0, 2.0, -2.0, 1.0, 4.0, 1.0, 1.0, 1.0, 0.5, -2.0, 1.5,
  ]);
  const b = new Float64Array([2.5, 1.0, 3.0, 2.0, -1.5]);
  const lb = new Float64Array([0.0, -0.5, 0.0]);
  const ub = new Float64Array([1.0, 2.0, 1.5]);

  using bvls = s.lsqLinearBvls(a, b, 5, 3, lb, ub);
  assert.equal(bvls.success, true);
  assertBitsArray(bvls.x, fx.bvlsXHex, "bvls.x");
  assertBits(bvls.cost, fx.bvlsCostHex, "bvls.cost");
  assert.deepEqual(Array.from(bvls.activeMask), fx.bvlsActive);

  using bvlsWarm = s.lsqLinearBvls(a, b, 5, 3, lb, ub, {
    start: { kind: "parameters", values: bvls.x },
  });
  assertBitsArray(bvlsWarm.x, fx.bvlsWarmXHex, "bvlsWarm.x");

  using nnlsRes = s.nnls(a, b, 5, 3);
  assertBitsArray(nnlsRes.x, fx.nnlsXHex, "nnls.x");
  assertBits(nnlsRes.residualNorm, fx.nnlsNormHex, "nnls.residualNorm");

  using nnlsWarm = s.nnlsWithOptions(a, b, 5, 3, {
    maxIter: 20,
    start: { kind: "activeMask", active: nnlsRes.activeMask },
  });
  assertBitsArray(nnlsWarm.x, fx.nnlsWarmXHex, "nnlsWarm.x");

  const h = new Float64Array([4.0, 1.0, 0.5, 1.0, 3.0, -0.5, 0.5, -0.5, 2.0]);
  const c = new Float64Array([-3.0, -2.0, -1.0]);
  const eq = { matrix: new Float64Array([1.0, 1.0, 1.0]), rhs: new Float64Array([1.5]) };
  const ineq = { matrix: new Float64Array([1.0, -1.0, 0.0]), rhs: new Float64Array([0.2]) };
  const qpLb = new Float64Array([0.0, 0.0, 0.0]);
  const qpUb = new Float64Array([1.2, 1.2, 1.2]);
  using qp = s.solveDenseQp(h, c, eq, ineq, qpLb, qpUb);
  assert.equal(qp.status, s.QpStatus.Optimal);
  assertBitsArray(qp.x, fx.qpXHex, "qp.x");
  assertBits(qp.objective, fx.qpObjHex, "qp.objective");
  assertBitsArray(qp.equalityMultipliers, fx.qpEqMultHex, "qp.eqMult");
  assertBitsArray(qp.inequalityMultipliers, fx.qpIneqMultHex, "qp.ineqMult");
  assert.ok(Array.isArray(qp.activeSet));

  // Infeasible QP throws typed QpError
  assert.throws(
    () =>
      s.solveDenseQp(
        h,
        c,
        { matrix: new Float64Array([1.0, 1.0, 1.0]), rhs: new Float64Array([10.0]) },
        null,
        qpLb,
        qpUb,
      ),
    (err) => err.name === "QpError" && err.detail?.kind === "INFEASIBLE",
  );

  // A limit that is reached is an error for nnls, where omitted or zero sets none.
  const nnlsLimited = (maxIter) =>
    s.nnls(new Float64Array([1, 0, 0, 1]), new Float64Array([1, 2]), 2, 2, maxIter);
  assert.throws(
    () => nnlsLimited(1),
    (err) => err.name === "LinearLeastSquaresError" && err.detail?.kind === "ITERATION_LIMIT",
  );
  // lsqLinearBvls returns the values of the last step instead.
  using bvlsLimited = s.lsqLinearBvls(
    new Float64Array([-2, -2.5, -0.75, -0.75, 0.25, -2.5, -0.5, 0, 0.25]),
    new Float64Array([-1.75, -2, 1.75]),
    3,
    3,
    new Float64Array([0, 0, 0]),
    new Float64Array([1, 1, 1]),
    { maxIter: 1 },
  );
  assert.equal(bvlsLimited.status, s.BvlsStatus.IterationLimit);
  assert.equal(bvlsLimited.success, false);
  assert.ok(bvlsLimited.optimality > 0.1);
  for (const maxIter of [undefined, 0]) {
    using unlimited = nnlsLimited(maxIter);
    assert.deepEqual([...unlimited.x], [1, 2]);
  }

  // x = 0.1, y = 0.2 and x + y = 0.3 have no common point in doubles.
  const contradiction = {
    matrix: new Float64Array([1, 0, 0, 1, 1, 1]),
    rhs: new Float64Array([0.1, 0.2, 0.3]),
  };
  const solveContradiction = (options) =>
    s.solveDenseQp(
      new Float64Array([2, 0.5, 0.5, 1]),
      new Float64Array([-1, 3]),
      contradiction,
      null,
      new Float64Array([-Infinity, -Infinity]),
      new Float64Array([Infinity, Infinity]),
      options,
    );
  assert.throws(
    () => solveContradiction({ maxSteps: 1 }),
    (err) => err.name === "QpError" && err.detail?.kind === "STEP_LIMIT" && err.detail.limit === 1,
  );
  using relaxed = solveContradiction();
  assert.equal(relaxed.status, s.QpStatus.Relaxed);
  assert.ok(Math.abs(relaxed.x[0] - 0.1) < 1e-6 && Math.abs(relaxed.x[1] - 0.2) < 1e-6);
  assert.throws(
    () => solveContradiction({ tolerance: 0 }),
    (err) => err.name === "QpError" && err.detail?.kind === "INFEASIBLE",
  );

  // Variables fixed at 1000.1, 2000.2 and 3000.3 miss x + y - z = 0 by rounding.
  const fixed = new Float64Array([1000.1, 2000.2, 3000.3]);
  const solveFixed = (options) =>
    s.solveDenseQp(
      new Float64Array([1, 0, 0, 0, 1, 0, 0, 0, 1]),
      new Float64Array(3),
      { matrix: new Float64Array([1, 1, -1]), rhs: new Float64Array([0]) },
      null,
      fixed,
      fixed,
      options,
    );
  using relaxedByBounds = solveFixed();
  assert.equal(relaxedByBounds.status, s.QpStatus.Relaxed);
  assert.deepEqual([...relaxedByBounds.x], [...fixed]);
  assert.throws(
    () => solveFixed({ tolerance: 0 }),
    (err) => err.name === "QpError" && err.detail?.kind === "INFEASIBLE",
  );

  // TRF extended options: MinpackLmpar + diffStep + diffStepScaling
  const expT = [0.0, 0.5, 1.0, 1.5, 2.0, 2.5, 3.0];
  const expY = [2.9, 2.16, 1.64, 1.27, 1.01, 0.83, 0.7];
  using trfLmpar = s.leastSquares({
    kind: "exponential",
    t: expT,
    y: expY,
    x0: [1.5, -0.3, 0.1],
    xScaleValues: [2.0, 0.5, 0.25],
    subproblem: s.TrustRegionSubproblem.MinpackLmpar,
    diffStep: 1e-6,
    diffStepScaling: s.FiniteDiffScaling.FromXScale,
  });
  assertBitsArray(trfLmpar.x, fx.trfLmparXHex, "trfLmpar.x");
  assertBits(trfLmpar.cost, fx.trfLmparCostHex, "trfLmpar.cost");

  // Drop-one with extended options
  using dropLmpar = s.leastSquaresDropOne({
    kind: "exponential",
    t: expT,
    y: expY,
    x0: [1.5, -0.3, 0.1],
    xScaleValues: [2.0, 0.5, 0.25],
    subproblem: "minpackLmpar",
    diffStep: [1e-6, 1e-6, 1e-6],
    diffStepScaling: "fromXScale",
  });
  assert.equal(dropLmpar.count, expT.length);
  assertBitsArray(dropLmpar.base.x, fx.trfLmparXHex, "dropLmpar.base.x");

  // Rank-deficient linear problem with MinpackLmpar
  using rdLmpar = s.leastSquares({
    kind: "linear",
    a: [1.0, 0.0, 0.0, 0.0],
    b: [1e-3, 0.0],
    m: 2,
    n: 2,
    x0: [0.0, 0.0],
    subproblem: s.TrustRegionSubproblem.MinpackLmpar,
  });
  assertBitsArray(rdLmpar.x, fx.rdLmparXHex, "rdLmpar.x");
});
