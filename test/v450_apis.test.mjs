import { test } from "node:test";
import assert from "node:assert/strict";

import {
  IntegrationMethod,
  BroadcastSelectionPolicy,
  AttitudeMode,
  ExactEpochQuery,
  GnssAttitudeLaw,
  GnssAttitudeProvider,
  GnssBlock,
  OrbitAttitudeTrajectory,
  OrbitFitEstimator,
  OrekitGnssAttitudeProvider,
  PreciseEphemerisInterpolant,
  SbasCorrectionStore,
  SsrCorrectedEphemeris,
  SsrCorrectionStore,
  TurnTiming,
  fitSp3EcefPreciseOrbit,
  gnssAttitude,
  gnssAttitudeBatch,
  gnssAttitudeBatchWithTurnTiming,
  gnssAttitudeWithTurnTiming,
  loadRinexNav,
  loadSp3,
  openPreciseInterpolantArtifact,
  orbitFitOptionsTrustRegion,
  parseRinexObs,
  preciseEphemerisSamplesFromSamples,
  selectSp3,
  solveSppFromRinexObs,
  sp3PreciseEphemerisSamples,
  sppInputsFromRinexObs,
  timeScaleAbbrev,
} from "../pkg-node/sidereon.js";
import { coreGoldens, f64Bits, fixture, fixtureText, hexToF64 } from "./helpers.mjs";

const enc = new TextEncoder();

function eqBits(actual, expectedHex, label) {
  assert.equal(f64Bits(actual), BigInt(expectedHex), label);
}

function eqVecBits(actual, expectedHexes, label) {
  assert.equal(actual.length, expectedHexes.length, `${label}: length`);
  for (let i = 0; i < expectedHexes.length; i++) {
    eqBits(actual[i], expectedHexes[i], `${label}[${i}]`);
  }
}

const MODE_BY_NAME = {
  Nominal: AttitudeMode.Nominal,
  NoonTurn: AttitudeMode.NoonTurn,
  MidnightTurn: AttitudeMode.MidnightTurn,
  Shadow: AttitudeMode.Shadow,
  OrbitNormal: AttitudeMode.OrbitNormal,
  ModifiedYawSteering: AttitudeMode.ModifiedYawSteering,
};

function assertAttitudeMatches(actual, expected, label) {
  assert.equal(actual.mode, MODE_BY_NAME[expected.mode], `${label}.mode`);
  eqBits(actual.yawRad, expected.yawRad, `${label}.yawRad`);
  if (expected.nominalYawRad === null) {
    assert.equal(actual.nominalYawRad, undefined, `${label}.nominalYawRad`);
  } else {
    eqBits(actual.nominalYawRad, expected.nominalYawRad, `${label}.nominalYawRad`);
  }
  eqBits(actual.betaRad, expected.betaRad, `${label}.betaRad`);
  if (expected.orbitAngleRad === null) {
    assert.equal(actual.orbitAngleRad, undefined, `${label}.orbitAngleRad`);
  } else {
    eqBits(actual.orbitAngleRad, expected.orbitAngleRad, `${label}.orbitAngleRad`);
  }
  eqVecBits(actual.bodyX, expected.bodyX, `${label}.bodyX`);
  eqVecBits(actual.bodyY, expected.bodyY, `${label}.bodyY`);
  eqVecBits(actual.bodyZ, expected.bodyZ, `${label}.bodyZ`);
}

function assertFitMatches(report, expected, label) {
  assert.equal(report.fits.length, 1, `${label}.fits.length`);
  const fit = report.fits[0];
  eqBits(fit.initialEpochS, expected.initialEpochS, `${label}.initialEpochS`);
  eqVecBits(fit.initialPositionKm, expected.initialPositionKm, `${label}.initialPositionKm`);
  eqVecBits(fit.initialVelocityKmS, expected.initialVelocityKmS, `${label}.initialVelocityKmS`);
  eqBits(fit.seedRms3dM, expected.seedRms3dM, `${label}.seedRms3dM`);
  eqBits(fit.fitRms3dM, expected.fitRms3dM, `${label}.fitRms3dM`);
  assert.equal(fit.iterations, expected.iterations, `${label}.iterations`);
  assert.equal(fit.covariance.kind, expected.covarianceKind, `${label}.covariance.kind`);
}

test("queryTimeScale and rinexSppReceiveTimeScale match engine results across sources", () => {
  const ref = coreGoldens().v450Apis.timeScales;
  const g02Text = fixtureText("sp3/g02_ecef_two_epoch.sp3");
  using sp3Grg = loadSp3(fixture("GRG0MGXFIN_20201760000_01D_15M_ORB.SP3"));
  using sp3Utc = loadSp3(enc.encode(g02Text.replace("%c M  cc GPS", "%c M  cc UTC")));
  using sp3Glo = loadSp3(enc.encode(g02Text.replace("%c M  cc GPS", "%c M  cc GLO")));
  using artifact = openPreciseInterpolantArtifact(sp3Grg.preciseInterpolantArtifactBytes());
  using samples = preciseEphemerisSamplesFromSamples(sp3PreciseEphemerisSamples(sp3Grg));
  using interpolant = PreciseEphemerisInterpolant.fromPreciseEphemerisSamples(samples);
  using nav = loadRinexNav(fixture("nav/ESBC00DNK_R_20201770000_01D_MN.rnx"));
  using ssrStore = new SsrCorrectionStore();
  using ssrSource = new SsrCorrectedEphemeris(nav, ssrStore, { fallback: "broadcast" });
  using sbasStore = new SbasCorrectionStore();
  const epoch10 = sp3Grg.epochsJ2000Seconds()[10];
  using selection = selectSp3(
    [loadSp3(fixture("GRG0MGXFIN_20201760000_01D_15M_ORB.SP3"))],
    epoch10,
  );

  const abbrev = (scale) => (scale === undefined ? null : timeScaleAbbrev(scale));
  assert.equal(abbrev(sp3Grg.queryTimeScale), ref.queryTimeScale.sp3Gpst);
  assert.equal(abbrev(sp3Utc.queryTimeScale), ref.queryTimeScale.sp3Utc);
  assert.equal(abbrev(sp3Glo.queryTimeScale), ref.queryTimeScale.sp3Glo);
  assert.equal(abbrev(artifact.queryTimeScale), ref.queryTimeScale.artifact);
  assert.equal(abbrev(samples.queryTimeScale), ref.queryTimeScale.interpolant);
  assert.equal(abbrev(interpolant.queryTimeScale), ref.queryTimeScale.interpolant);
  assert.equal(abbrev(nav.queryTimeScale), ref.queryTimeScale.broadcast);
  assert.equal(abbrev(ssrSource.queryTimeScale), ref.queryTimeScale.ssr);
  assert.equal(abbrev(nav.ssrQueryTimeScale(ssrStore, true, null, null)), ref.queryTimeScale.ssr);
  assert.equal(
    abbrev(nav.sbasQueryTimeScale(sbasStore, "S20", "mixedAugmentation")),
    ref.queryTimeScale.sbas,
  );
  assert.equal(abbrev(selection.queryTimeScale), ref.queryTimeScale.sp3Selection);

  assert.equal(abbrev(nav.rinexSppReceiveTimeScale), ref.rinexSppReceiveTimeScale.broadcast);
  assert.equal(abbrev(sp3Grg.rinexSppReceiveTimeScale), ref.rinexSppReceiveTimeScale.sp3Gpst);
  assert.equal(abbrev(sp3Utc.rinexSppReceiveTimeScale), ref.rinexSppReceiveTimeScale.sp3Utc);
  assert.equal(abbrev(sp3Glo.rinexSppReceiveTimeScale), ref.rinexSppReceiveTimeScale.sp3Glo);
});

test("RinexSppError::UndefinedReceiveTime surfaces structured detail matching the engine", () => {
  const ref = coreGoldens().v450Apis.undefinedReceiveTime;
  using nav = loadRinexNav(fixture("nav/ESBC00DNK_R_20201770000_01D_MN.rnx"));
  using obs = parseRinexObs(enc.encode(ref.rinexObs));

  const checkError = (error) => {
    assert.equal(error.name, "PositioningError");
    assert.equal(error.message, ref.message);
    assert.deepEqual(error.detail, {
      kind: "UNDEFINED_RECEIVE_TIME",
      message: ref.message,
      epochIndex: ref.epochIndex,
      observationScale: ref.observationScale,
      targetScale: ref.targetScale,
    });
    return true;
  };
  assert.throws(() => sppInputsFromRinexObs(nav, obs), checkError);
  assert.throws(() => solveSppFromRinexObs(nav, obs), checkError);
});

test("GNSS attitude batch APIs and providers match the engine bit for bit", () => {
  const ref = coreGoldens().v450Apis.attitudeBatch;
  using sp3 = loadSp3(fixture("GRG0MGXFIN_20201760000_01D_15M_ORB.SP3"));
  using trajectory = OrbitAttitudeTrajectory.fromSp3(sp3, ref.satellite);
  using block = GnssBlock.GPS_IIR();
  using law = GnssAttitudeLaw.forBlock(block);
  const epochs = Float64Array.from(ref.epochsS.map(hexToF64));

  const batch = gnssAttitudeBatch(law, trajectory, epochs);
  assert.equal(batch.length, ref.geometricBatch.length);
  for (let i = 0; i < batch.length; i++) {
    using item = batch[i];
    using single = gnssAttitude(law, trajectory, epochs[i]);
    assertAttitudeMatches(item, ref.geometricBatch[i], `gnssAttitudeBatch[${i}]`);
    assert.ok(item.equals(single));
  }

  using provider = new GnssAttitudeProvider(law);
  using configuredLaw = provider.law;
  assert.ok(configuredLaw.equals(law));
  const provBatch = provider.attitudeBatch(trajectory, epochs);
  for (let i = 0; i < provBatch.length; i++) {
    using item = provBatch[i];
    assertAttitudeMatches(item, ref.geometricBatch[i], `provider.attitudeBatch[${i}]`);
  }
  provider.clearCache();
  const evalBatch = provider.evaluationBatch(trajectory, epochs);
  for (let i = 0; i < evalBatch.length; i++) {
    using item = evalBatch[i];
    using singleEval = provider.evaluation(trajectory, epochs[i]);
    using singleAtt = provider.attitude(trajectory, epochs[i]);
    assertAttitudeMatches(item, ref.geometricEvalBatch[i], `provider.evaluationBatch[${i}]`);
    assert.ok(item.equals(singleEval));
    assertAttitudeMatches(singleAtt, ref.geometricBatch[i], `provider.attitude[${i}]`);
  }

  const geoTimingBatch = gnssAttitudeBatchWithTurnTiming(
    law,
    trajectory,
    epochs,
    TurnTiming.Geometric,
  );
  for (let i = 0; i < geoTimingBatch.length; i++) {
    using item = geoTimingBatch[i];
    assertAttitudeMatches(item, ref.geometricEvalBatch[i], `geoTimingBatch[${i}]`);
  }

  const orekitTimingBatch = gnssAttitudeBatchWithTurnTiming(
    law,
    trajectory,
    epochs,
    TurnTiming.OrekitSingleEpoch,
  );
  for (let i = 0; i < orekitTimingBatch.length; i++) {
    using item = orekitTimingBatch[i];
    using single = gnssAttitudeWithTurnTiming(
      law,
      trajectory,
      epochs[i],
      TurnTiming.OrekitSingleEpoch,
    );
    assertAttitudeMatches(item, ref.orekitTimingBatch[i], `orekitTimingBatch[${i}]`);
    assert.ok(item.equals(single));
  }

  using orekitProvider = new OrekitGnssAttitudeProvider(law);
  const orekitProviderBatch = orekitProvider.attitudeBatch(trajectory, epochs);
  for (let i = 0; i < orekitProviderBatch.length; i++) {
    using item = orekitProviderBatch[i];
    assertAttitudeMatches(item, ref.orekitProviderBatch[i], `orekitProviderBatch[${i}]`);
  }
});

test("OrbitFitEstimator and orbitFitOptionsTrustRegion match the engine bit for bit", () => {
  const ref = coreGoldens().v450Apis.orbitFit;
  using sp3 = loadSp3(fixture("sp3/g02_ecef_two_epoch.sp3"));
  const twoBodyBase = {
    forceModel: "two_body",
    integrator: "rk4",
    integratorOptions: { initialStepS: 60 },
  };

  assertFitMatches(
    fitSp3EcefPreciseOrbit(sp3, "G02", { ...twoBodyBase, estimator: OrbitFitEstimator.Auto }),
    ref.autoTwoBody,
    "autoTwoBody",
  );
  assertFitMatches(
    fitSp3EcefPreciseOrbit(sp3, "G02", {
      ...twoBodyBase,
      estimator: OrbitFitEstimator.NormalizedQr,
    }),
    ref.normalizedQrTwoBody,
    "normalizedQrTwoBody",
  );
  assertFitMatches(
    fitSp3EcefPreciseOrbit(sp3, "G02", { ...twoBodyBase, estimator: "normalizedQr" }),
    ref.normalizedQrTwoBody,
    "normalizedQrString",
  );
  assertFitMatches(
    fitSp3EcefPreciseOrbit(sp3, "G02", {
      ...twoBodyBase,
      estimator: OrbitFitEstimator.TrustRegion,
    }),
    ref.trustRegionTwoBody,
    "trustRegionTwoBody",
  );
  // The fixture holds fits with Dormand-Prince 5(4).
  const integratorOptions = { method: IntegrationMethod.DormandPrince54 };
  assertFitMatches(
    fitSp3EcefPreciseOrbit(sp3, "G02", { ...orbitFitOptionsTrustRegion(), integratorOptions }),
    ref.trustRegionDefault,
    "trustRegionDefault",
  );
  assertFitMatches(
    fitSp3EcefPreciseOrbit(sp3, "G02", {
      ...orbitFitOptionsTrustRegion("nalgebraLu"),
      integratorOptions,
    }),
    ref.trustRegionNalgebraLu,
    "trustRegionNalgebraLu",
  );
  const method = IntegrationMethod.DormandPrince853;
  assert.equal("integrator" in orbitFitOptionsTrustRegion(), false);
  const byDefault = fitSp3EcefPreciseOrbit(sp3, "G02", orbitFitOptionsTrustRegion());
  // The automatic selection holds beside a stated "dp54".
  const both = fitSp3EcefPreciseOrbit(sp3, "G02", {
    ...orbitFitOptionsTrustRegion(),
    integrator: "dp54",
  });
  assert.deepEqual(both.initialVelocityKmS, byDefault.initialVelocityKmS);
  const stated = fitSp3EcefPreciseOrbit(sp3, "G02", {
    ...orbitFitOptionsTrustRegion(),
    integratorOptions: { method },
  });
  assert.deepEqual(byDefault.initialVelocityKmS, stated.initialVelocityKmS);
  assert.equal(byDefault.fitRms3dM, stated.fitRms3dM);

  assert.throws(() => fitSp3EcefPreciseOrbit(sp3, "G02", { estimator: 99 }), RangeError);
  assert.throws(() => fitSp3EcefPreciseOrbit(sp3, "G02", { estimator: "unknown" }), TypeError);
});

test("split-epoch velocity queries match the engine bit for bit across sources", () => {
  const ref = coreGoldens().v450Apis.splitVelocity;
  using sp3 = loadSp3(fixture("GRG0MGXFIN_20201760000_01D_15M_ORB.SP3"));
  using artifact = openPreciseInterpolantArtifact(sp3.preciseInterpolantArtifactBytes());
  using samples = preciseEphemerisSamplesFromSamples(sp3PreciseEphemerisSamples(sp3));
  using interpolant = PreciseEphemerisInterpolant.fromPreciseEphemerisSamples(samples);

  using sp3Base = ExactEpochQuery.fromBinaryJ2000Seconds(ref.sp3.wholeS);
  using sp3Query = sp3Base.addBinarySeconds(hexToF64(ref.sp3.fracS));
  const sp3Sel = hexToF64(ref.sp3.selectionS);

  eqVecBits(
    sp3.velocitySelectedAtExactQuery(ref.sp3.satellite, sp3Query, sp3Sel),
    ref.sp3.sp3VelocityMS,
    "sp3.velocitySelectedAtExactQuery",
  );
  eqVecBits(
    artifact.velocitySelectedAtExactQuery(ref.sp3.satellite, sp3Query, sp3Sel),
    ref.sp3.artifactVelocityMS,
    "artifact.velocitySelectedAtExactQuery",
  );
  eqVecBits(
    samples.velocitySelectedAtExactQuery(ref.sp3.satellite, sp3Query, sp3Sel),
    ref.sp3.samplesVelocityMS,
    "samples.velocitySelectedAtExactQuery",
  );
  eqVecBits(
    interpolant.velocitySelectedAtExactQuery(ref.sp3.satellite, sp3Query, sp3Sel),
    ref.sp3.interpolantVelocityMS,
    "interpolant.velocitySelectedAtExactQuery",
  );

  using nav = loadRinexNav(fixture("nav/ESBC00DNK_R_20201770000_01D_MN.rnx"));
  nav.setSelectionPolicy(BroadcastSelectionPolicy.RtklibNearestReference);
  using ssrStore = new SsrCorrectionStore();
  using ssrSource = new SsrCorrectedEphemeris(nav, ssrStore, { fallback: "broadcast" });
  using sbasStore = new SbasCorrectionStore();

  using txBase = ExactEpochQuery.fromBinaryJ2000Seconds(ref.broadcast.txWholeS);
  using txQuery = txBase.addBinarySeconds(hexToF64(ref.broadcast.txFracS));
  using rxBase = ExactEpochQuery.fromBinaryJ2000Seconds(ref.broadcast.rxWholeS);
  using rxQuery = rxBase.addBinarySeconds(hexToF64(ref.broadcast.rxFracS));
  const rxS = hexToF64(ref.broadcast.rxS);

  eqVecBits(
    nav.velocitySelectedAtExactQuery(ref.broadcast.satellite, txQuery, rxS),
    ref.broadcast.observableVelocityMS,
    "nav.velocitySelectedAtExactQuery",
  );
  eqVecBits(
    ssrSource.velocitySelectedAtExactQuery(ref.broadcast.satellite, txQuery, rxS),
    ref.broadcast.ssrVelocityMS,
    "ssrSource.velocitySelectedAtExactQuery",
  );
  eqVecBits(
    nav.ssrVelocitySelectedAtExactQuery(
      ssrStore,
      ref.broadcast.satellite,
      txQuery,
      rxS,
      true,
      null,
      null,
    ),
    ref.broadcast.ssrVelocityMS,
    "nav.ssrVelocitySelectedAtExactQuery",
  );
  eqVecBits(
    nav.sbasVelocitySelectedAtExactQuery(
      sbasStore,
      "S20",
      ref.broadcast.satellite,
      txQuery,
      rxS,
      "mixedAugmentation",
    ),
    ref.broadcast.sbasVelocityMS,
    "nav.sbasVelocitySelectedAtExactQuery",
  );
  eqVecBits(
    nav.recordVelocityAtExactQueries(ref.broadcast.satellite, null, txQuery, rxQuery),
    ref.broadcast.recordVelocityNoneMS,
    "nav.recordVelocityAtExactQueries(null)",
  );
  eqVecBits(
    nav.recordVelocityAtExactQueries(ref.broadcast.satellite, ref.broadcast.iode, txQuery, rxQuery),
    ref.broadcast.recordVelocityIodeMS,
    "nav.recordVelocityAtExactQueries(iode)",
  );

  assert.throws(
    () => nav.recordVelocityAtExactQueries(ref.broadcast.satellite, 256, txQuery, rxQuery),
    RangeError,
  );
  assert.throws(
    () => nav.velocitySelectedAtExactQuery(ref.broadcast.satellite, txQuery, Number.NaN),
    (error) => error.name === "ObservablesError" || error instanceof Error,
  );
});
