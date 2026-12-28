import { test } from "node:test";
import assert from "node:assert/strict";

import {
  buildDualFrequencyRinexRtkArc,
  classifyGeometryQuality,
  GeometryQualityThresholds,
  loadSp3,
  ObservabilityTier,
  observabilityTierLabel,
  openPreciseInterpolantArtifact,
  parseRinexNav,
  parseRinexObs,
  PppCorrectionLookup,
  PppRangeCorrections,
  BroadcastSelectionPolicy,
  PreciseEphemerisInterpolant,
  RinexSppSource,
  solvePppAutoInitFixed,
  solvePppAutoInitFixedWithStrategy,
  solvePppAutoInitFloat,
  solvePppAutoInitFloatWithStrategy,
  solveRtkArc,
  solveSppFromRinexObs,
  solveSppWithDopplerVelocityWithOptions,
  solveStaticRtkArc,
  solveWideLaneFixedRtkArc,
  sppInputsFromRinexObs,
} from "../pkg-node/sidereon.js";
import { fixture, fixtureJson } from "./helpers.mjs";

const goldens = fixtureJson("v460_goldens.json").gaps;

function toHex(value) {
  const buf = new ArrayBuffer(8);
  const view = new DataView(buf);
  view.setFloat64(0, value, false);
  return "0x" + view.getBigUint64(0, false).toString(16).padStart(16, "0");
}

function assertHex(actual, expected, label) {
  assert.equal(toHex(actual), expected, label);
}

function assertHex3(actual, expected, label) {
  assert.equal(actual.length, 3, `${label} length`);
  for (let i = 0; i < 3; i++) {
    assertHex(actual[i], expected[i], `${label}[${i}]`);
  }
}

test("geometry_quality_labels: GeometryQualityThresholds and classifyGeometryQuality match core bit-for-bit", () => {
  const gq = goldens.geometryQuality;
  const def = GeometryQualityThresholds.defaultThresholds();
  const defCtor = new GeometryQualityThresholds();
  assert.ok(def.equals(defCtor));
  assertHex(def.condCutoff, gq.defaultThresholds.condCutoff, "default condCutoff");
  assertHex(def.gdopCutoff, gq.defaultThresholds.gdopCutoff, "default gdopCutoff");

  const strict = new GeometryQualityThresholds(100.0, 4.0);
  assert.equal(strict.condCutoff, 100.0);
  assert.equal(strict.gdopCutoff, 4.0);
  assert.equal(strict.equals(def), false);

  const checkCase = (actual, expected, label) => {
    assert.equal(observabilityTierLabel(actual.tier), expected.tier, `${label}.tier`);
    assert.equal(actual.redundancy, expected.redundancy, `${label}.redundancy`);
    assert.equal(actual.rank, expected.rank, `${label}.rank`);
    assertHex(actual.conditionNumber, expected.conditionNumber, `${label}.conditionNumber`);
    assertHex(actual.gdop, expected.gdop, `${label}.gdop`);
    assert.equal(actual.raimCheckable, expected.raimCheckable, `${label}.raimCheckable`);
    assert.equal(
      actual.covarianceValidated,
      expected.covarianceValidated,
      `${label}.covarianceValidated`,
    );
  };

  const rankDef = classifyGeometryQuality(3, 4, 2, 50.0, 2.0, false);
  checkCase(rankDef, gq.rankDeficient, "rankDeficient");
  assert.equal(rankDef.tier, ObservabilityTier.RankDeficient);

  checkCase(
    classifyGeometryQuality(4, 4, 0, 50.0, 2.0, false, def),
    gq.zeroRedundancyNoPrior,
    "zeroRedundancyNoPrior",
  );
  checkCase(
    classifyGeometryQuality(4, 4, 0, 50.0, 2.0, true, def),
    gq.zeroRedundancyWithPrior,
    "zeroRedundancyWithPrior",
  );

  const weakCondHandle = classifyGeometryQuality(4, 4, 2, 120.0, 2.0, false, strict);
  const weakCondObj = classifyGeometryQuality(4, 4, 2, 120.0, 2.0, false, {
    condCutoff: 100.0,
    gdopCutoff: 4.0,
  });
  checkCase(weakCondHandle, gq.weakByCondStrict, "weakByCondStrict(handle)");
  assert.ok(weakCondHandle.equals(weakCondObj));
  // Strict handle must NOT be consumed by classifyGeometryQuality.
  assert.equal(strict.condCutoff, 100.0);

  checkCase(
    classifyGeometryQuality(4, 4, 2, 120.0, 2.0, false),
    gq.nominalByCondDefault,
    "nominalByCondDefault",
  );
  checkCase(
    classifyGeometryQuality(4, 4, 2, 50.0, 4.5, false, strict),
    gq.weakByGdopStrict,
    "weakByGdopStrict",
  );
  checkCase(
    classifyGeometryQuality(4, 4, 2, 50.0, 3.5, false, strict),
    gq.nominalStrict,
    "nominalStrict",
  );
});

test("geometry_quality_labels: classifyGeometryQuality rejects non-finite, fractional, and out-of-range integer inputs", () => {
  const negRedundancy = classifyGeometryQuality(3, 4, -1, 50.0, 2.0, false);
  assert.equal(negRedundancy.tier, ObservabilityTier.RankDeficient);
  assert.equal(negRedundancy.redundancy, -1);
  assert.equal(negRedundancy.rank, 3);

  const minRedundancy = classifyGeometryQuality(0, 0, -(2 ** 31), 50.0, 2.0, false);
  assert.equal(minRedundancy.redundancy, -(2 ** 31));
  const maxRedundancy = classifyGeometryQuality(0, 0, 2 ** 31 - 1, 50.0, 2.0, false);
  assert.equal(maxRedundancy.redundancy, 2 ** 31 - 1);

  for (const bad of [
    Number.NaN,
    Number.POSITIVE_INFINITY,
    Number.NEGATIVE_INFINITY,
    -1,
    2.5,
    2 ** 32,
  ]) {
    assert.throws(() => classifyGeometryQuality(bad, 4, 2, 50.0, 2.0, false), RangeError);
    assert.throws(() => classifyGeometryQuality(4, bad, 2, 50.0, 2.0, false), RangeError);
  }

  for (const bad of [
    Number.NaN,
    Number.POSITIVE_INFINITY,
    Number.NEGATIVE_INFINITY,
    1.5,
    -1.5,
    2 ** 31,
    -(2 ** 31) - 1,
  ]) {
    assert.throws(() => classifyGeometryQuality(4, 4, bad, 50.0, 2.0, false), RangeError);
  }
});

test("broadcast_fde: BroadcastEphemeris.fde supports sbasIono and full SolutionValidationOptions", () => {
  const obs = parseRinexObs(fixture("obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx"));
  const nav = parseRinexNav(fixture("nav/ESBC00DNK_R_20201770000_01D_MN.rnx"));
  nav.setSelectionPolicy(BroadcastSelectionPolicy.RtklibNearestReference);
  const assembled = sppInputsFromRinexObs(nav, obs, {
    signalPolicy: { G: ["C1C"] },
    corrections: { ionosphere: true, troposphere: true },
    galileoIonosphere: "gpsKlobuchar",
    troposphereModel: "rtklib",
  });
  // `signalPolicy` keeps the other systems.
  const gps = {
    ...assembled[0],
    observations: assembled[0].observations.filter(({ satelliteId }) => satelliteId[0] === "G"),
  };
  assert.notEqual(gps.observations.length, assembled[0].observations.length);
  const baseReq = {
    ...gps,
    withGeodetic: false,
    minPlausibleRadiusM: 6_300_000.0,
    maxPlausibleRadiusM: 6_500_000.0,
    maxConvergedResidualRmsM: 500.0,
  };
  const fdeBase = nav.fde(baseReq);
  assertHex3(fdeBase.positionM, goldens.broadcastFde.basePositionM, "fdeBase.positionM");
  assertHex(fdeBase.rxClockS, goldens.broadcastFde.baseRxClockS, "fdeBase.rxClockS");
  assert.deepEqual(fdeBase.excluded, goldens.broadcastFde.baseExcluded);

  const igps = [];
  for (const latDeg of [45.0, 50.0, 55.0, 60.0, 65.0]) {
    for (const lonDeg of [0.0, 5.0, 10.0, 15.0, 20.0]) {
      igps.push({
        latDeg,
        lonDeg,
        verticalDelayM: 4.5,
        giveVarianceM2: 0.25,
        t0J2000S: 0.0,
      });
    }
  }
  // The grid gives the delay of every satellite.
  assert.throws(() => nav.fde({ ...baseReq, sbasIono: { iodi: 1, igps } }), {
    name: "TypeError",
    message: /klobuchar has no effect .*sbasIono/,
  });
  const fdeSbas = nav.fde({
    ...baseReq,
    klobuchar: undefined,
    beidouKlobuchar: undefined,
    galileoNequick: undefined,
    sbasIono: { iodi: 1, igps, varianceModel: "rtklibAgeScaled" },
  });
  assertHex3(fdeSbas.positionM, goldens.broadcastFde.sbasPositionM, "fdeSbas.positionM");
  assertHex(fdeSbas.rxClockS, goldens.broadcastFde.sbasRxClockS, "fdeSbas.rxClockS");
  assert.deepEqual(fdeSbas.excluded, goldens.broadcastFde.sbasExcluded);
  assert.notEqual(
    toHex(fdeSbas.positionM[0]),
    toHex(fdeBase.positionM[0]),
    "sbasIono changes broadcast FDE solution",
  );

  // Nested validation object works and tightened bounds reject the solution.
  const nestedOk = nav.fde({
    ...gps,
    withGeodetic: false,
    validation: {
      minPlausibleRadiusM: 6_300_000.0,
      maxPlausibleRadiusM: 6_500_000.0,
      maxConvergedResidualRmsM: 500.0,
    },
  });
  assertHex3(nestedOk.positionM, goldens.broadcastFde.basePositionM, "nested validation");

  assert.throws(
    () =>
      nav.fde({
        ...gps,
        minPlausibleRadiusM: 7_000_000.0,
      }),
    (err) => err.detail?.kind === "SOLUTION_REJECTED",
  );
  assert.throws(
    () =>
      nav.fde({
        ...gps,
        maxConvergedResidualRmsM: 1e-6,
      }),
    (err) => err.detail?.kind === "SOLUTION_REJECTED",
  );
});

test("rinex_obs_spp_convenience: Sp3, RinexSppSource with broadcast context, and arbitrary EphemerisSource match core bit-for-bit", () => {
  const obs = parseRinexObs(fixture("obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx"));
  const nav = parseRinexNav(fixture("nav/ESBC00DNK_R_20201770000_01D_MN.rnx"));
  nav.setSelectionPolicy(BroadcastSelectionPolicy.RtklibNearestReference);
  const sp3 = loadSp3(fixture("sp3/COD0MGXFIN_20201770000_01D_05M_ORB.SP3"));
  const interp = PreciseEphemerisInterpolant.fromSp3(sp3);
  const opts = {
    corrections: { ionosphere: true, troposphere: true },
    galileoIonosphere: "gpsKlobuchar",
    troposphereModel: "rtklib",
  };
  // Coefficients that give the delay of the night at every hour.
  const night = { alpha: [0, 0, 0, 0], beta: [72_000, 0, 0, 0] };

  // 1. Direct Sp3, which has no ionosphere coefficients
  const sp3Inputs = sppInputsFromRinexObs(sp3, obs, opts);
  assert.equal(sp3Inputs[0].observations.length, goldens.rinexObsSpp.sp3ObsCount);
  const sp3Batch = solveSppFromRinexObs(sp3, obs, opts, { withGeodetic: true });
  assert.equal(sp3Batch.isOk(0), false);
  assert.equal(sp3Batch.error(0).field, "klobuchar");
  const row = { ...sp3Inputs[0], klobuchar: night };
  const sp3Sol = sp3.solveSpp(row);
  assertHex3(sp3Sol.positionM, goldens.rinexObsSpp.sp3PositionM, "sp3Sol.positionM");
  assertHex(sp3Sol.rxClockS, goldens.rinexObsSpp.sp3RxClockS, "sp3Sol.rxClockS");

  // 2. RinexSppSource.withBroadcastContext(sp3, nav) + constructor form
  const composed = RinexSppSource.withBroadcastContext(sp3, nav);
  assert.equal(composed.hasBroadcastContext, true);
  const composedCtor = new RinexSppSource(sp3, nav);
  assert.equal(composedCtor.hasBroadcastContext, true);
  // Original nav handle must not be consumed.
  assert.ok(nav.recordCount > 0);

  const composedInputs = sppInputsFromRinexObs(composed, obs, opts);
  assert.equal(composedInputs[0].observations.length, goldens.rinexObsSpp.composedObsCount);
  const composedBatch = solveSppFromRinexObs(composed, obs, opts, { withGeodetic: true });
  const composedSol = composedBatch.solution(0);
  assertHex3(composedSol.positionM, goldens.rinexObsSpp.composedPositionM, "composed.positionM");
  assertHex(composedSol.rxClockS, goldens.rinexObsSpp.composedRxClockS, "composed.rxClockS");
  assert.notEqual(
    toHex(composedSol.positionM[0]),
    toHex(sp3Sol.positionM[0]),
    "broadcast context changes SP3 RINEX SPP solution",
  );

  // 3. RinexSppSource wrapping PreciseEphemerisInterpolant
  const interpSource = new RinexSppSource(interp);
  assert.equal(interpSource.hasBroadcastContext, false);
  const interpBatch = solveSppFromRinexObs(interpSource, obs, opts, { withGeodetic: true });
  assert.equal(interpBatch.isOk(0), false);
  assert.equal(interpBatch.error(0).field, "klobuchar");
  const interpSol = solveSppWithDopplerVelocityWithOptions(
    interp.asEphemerisSource(),
    row,
    [],
  ).receiver;
  assertHex3(interpSol.positionM, goldens.rinexObsSpp.interpPositionM, "interp.positionM");
  assertHex(interpSol.rxClockS, goldens.rinexObsSpp.interpRxClockS, "interp.rxClockS");
});

test("ppp_auto_init_float & ppp_auto_init_fixed: non-SP3 sources and PppRangeCorrections match core bit-for-bit", () => {
  const fx = fixtureJson("ppp_esbc.json");
  const sp3 = loadSp3(fixture(`sp3/${fx.sp3_file}`));
  const interp = PreciseEphemerisInterpolant.fromSp3(sp3);
  const artifact = openPreciseInterpolantArtifact(sp3.preciseInterpolantArtifactBytes());

  const epochs = fx.epochs.map((epoch) => ({
    civil: epoch.civil,
    jdWhole: epoch.jd_whole,
    jdFraction: epoch.jd_fraction,
    tRxJ2000S: epoch.t_rx_j2000_s,
    observations: epoch.observations.map((obs) => ({
      satelliteId: obs.satellite_id,
      ambiguityId: obs.ambiguity_id,
      codeM: obs.code_m,
      phaseM: obs.phase_m,
      freq1Hz: obs.freq1_hz,
      freq2Hz: obs.freq2_hz,
    })),
  }));
  const mapWeights = (raw) => ({
    codeWeight: raw.code,
    phaseWeight: raw.phase,
    elevationWeighting: raw.elevation_weighting,
  });
  const mapTropo = (raw) => ({
    enabled: raw.enabled,
    estimateZtd: raw.estimate_ztd,
    pressureHpa: raw.pressure_hpa,
    temperatureK: raw.temperature_k,
    relativeHumidity: raw.relative_humidity,
  });
  const mapOptions = (raw) => ({
    maxIterations: raw.max_iterations,
    positionToleranceM: raw.position_tolerance_m,
    clockToleranceM: raw.clock_tolerance_m,
    ambiguityToleranceM: raw.ambiguity_tolerance_m,
    ztdToleranceM: raw.ztd_tolerance_m,
  });

  const rc = new PppRangeCorrections(undefined, true, undefined, new PppCorrectionLookup());
  const floatCfg = {
    weights: mapWeights(fx.config.weights),
    tropo: mapTropo(fx.config.tropo),
    options: mapOptions(fx.config.opts),
    residualScreen: fx.config.residual_screen,
    rangeCorrections: rc,
  };
  const fixedCfg = {
    ambiguity: {
      wavelengthsM: fx.fixed_config.ambiguity.wavelengths_m,
      offsetsM: fx.fixed_config.ambiguity.offsets_m,
      ratioThreshold: fx.fixed_config.ambiguity.ratio_threshold,
    },
    weights: mapWeights(fx.fixed_config.weights),
    tropo: mapTropo(fx.fixed_config.tropo),
    options: mapOptions(fx.fixed_config.opts),
    rangeCorrections: rc,
  };

  // The reference starts from code solutions without a troposphere.
  const plainStart = { sppTroposphere: false };
  const floatInterp = solvePppAutoInitFloat(interp, epochs, plainStart, floatCfg);
  assertHex3(
    floatInterp.positionM,
    goldens.pppAutoInit.floatInterpPositionM,
    "floatInterp.positionM",
  );
  assertHex(
    floatInterp.epochClocksM[0],
    goldens.pppAutoInit.floatInterpClock0M,
    "floatInterp.clock0",
  );

  // Also test explicit trailing rangeCorrections arg (and confirm rc was not consumed).
  const floatCfgPlain = { ...floatCfg };
  delete floatCfgPlain.rangeCorrections;
  const floatExplicit = solvePppAutoInitFloat(interp, epochs, plainStart, floatCfgPlain, rc);
  assert.ok(floatExplicit.equals(floatInterp));

  const floatCanonical = solvePppAutoInitFloatWithStrategy(
    artifact,
    epochs,
    plainStart,
    floatCfg,
    "canonical",
  );
  assertHex3(
    floatCanonical.positionM,
    goldens.pppAutoInit.floatCanonicalPositionM,
    "floatCanonical.positionM",
  );
  assertHex(
    floatCanonical.epochClocksM[0],
    goldens.pppAutoInit.floatCanonicalClock0M,
    "floatCanonical.clock0",
  );

  const fixedInterp = solvePppAutoInitFixed(interp, epochs, plainStart, floatCfg, fixedCfg);
  assertHex3(
    fixedInterp.positionM,
    goldens.pppAutoInit.fixedInterpPositionM,
    "fixedInterp.positionM",
  );
  assert.equal(fixedInterp.integerStatus, goldens.pppAutoInit.fixedInterpStatus);

  const fixedCanonical = solvePppAutoInitFixedWithStrategy(
    artifact,
    epochs,
    plainStart,
    floatCfg,
    fixedCfg,
    "canonical",
  );
  assertHex3(
    fixedCanonical.positionM,
    goldens.pppAutoInit.fixedCanonicalPositionM,
    "fixedCanonical.positionM",
  );
  assert.equal(fixedCanonical.integerStatus, goldens.pppAutoInit.fixedCanonicalStatus);

  // Passing rangeCorrections in both config and trailing arg throws TypeError.
  assert.throws(() => solvePppAutoInitFloat(interp, epochs, undefined, floatCfg, rc), TypeError);
});

test("rtk_arc_sequential & rtk_arc_static: receiverAntennaCorrections match core bit-for-bit", () => {
  const fx = fixtureJson("rtk_wtzr.json");
  const L1_WAVELENGTH_M = 0.19029367279836487;
  const wavelengthsM = {};
  const offsetsM = {};
  const epochs = fx.epochs.map((epoch) => {
    const rows = [...epoch.references, ...epoch.nonref];
    const satellitePositionsM = {};
    const baseSatellitePositionsM = {};
    const roverSatellitePositionsM = {};
    for (const r of rows) {
      wavelengthsM[r.sat] = L1_WAVELENGTH_M;
      offsetsM[r.sat] = 0.0;
      satellitePositionsM[r.sat] = r.pos;
      baseSatellitePositionsM[r.sat] = r.base_tx_pos;
      roverSatellitePositionsM[r.sat] = r.rover_tx_pos;
    }
    return {
      base: rows.map((r) => ({
        satelliteId: r.sat,
        ambiguityId: r.sat,
        codeM: r.base_code_m,
        phaseM: r.base_phase_m,
      })),
      rover: rows.map((r) => ({
        satelliteId: r.sat,
        ambiguityId: r.sat,
        codeM: r.rover_code_m,
        phaseM: r.rover_phase_m,
      })),
      satellitePositionsM,
      baseSatellitePositionsM,
      roverSatellitePositionsM,
    };
  });
  const baseCfg = {
    baseM: fx.base_arp_m,
    model: {
      codeSigmaM: fx.model.code_sigma_m,
      phaseSigmaM: fx.model.phase_sigma_m,
      sagnac: fx.model.sagnac,
      stochastic: fx.model.stochastic.kind,
      elevationWeighting: fx.model.stochastic.elevation_weighting ?? false,
    },
    baselinePriorSigmaM: 100.0,
    ambiguityPriorSigmaM: 1000.0,
    wavelengthsM,
    offsetsM,
  };
  const receiverAntennaCorrections = {
    base: {
      pcoNeuM: [0.005, -0.003, 0.085],
      noaziPcvM: [
        [0.0, 0.0],
        [45.0, 0.004],
        [90.0, 0.012],
      ],
      aziPcvM: [],
    },
    rover: {
      pcoNeuM: [-0.004, 0.006, 0.11],
      noaziPcvM: [
        { zenithDeg: 0.0, valueM: 0.0 },
        { zenithDeg: 45.0, valueM: 0.002 },
        { zenithDeg: 90.0, valueM: 0.008 },
      ],
      aziPcvM: [
        [0.0, 0.0, 0.0],
        [0.0, 90.0, 0.003],
        { azimuthDeg: 180.0, zenithDeg: 0.0, valueM: 0.0 },
        { azimuthDeg: 180.0, zenithDeg: 90.0, valueM: -0.002 },
        [360.0, 0.0, 0.0],
        [360.0, 90.0, 0.003],
      ],
    },
  };

  const seqNoAnt = solveRtkArc(epochs, baseCfg);
  assertHex3(
    seqNoAnt.finalState.baselineM,
    goldens.rtkArcAntenna.seqNoAntBaselineM,
    "seqNoAnt.baselineM",
  );
  const seqWithAnt = solveRtkArc(epochs, {
    ...baseCfg,
    updateOpts: { receiverAntennaCorrections },
  });
  assertHex3(
    seqWithAnt.finalState.baselineM,
    goldens.rtkArcAntenna.seqWithAntBaselineM,
    "seqWithAnt.baselineM",
  );
  assert.notEqual(
    toHex(seqWithAnt.finalState.baselineM[0]),
    toHex(seqNoAnt.finalState.baselineM[0]),
    "receiverAntennaCorrections shifts sequential RTK baseline",
  );

  const staticNoAnt = solveStaticRtkArc(epochs, { arc: baseCfg });
  assertHex3(
    staticNoAnt.floatSolution.baselineM,
    goldens.rtkArcAntenna.staticNoAntFloatM,
    "staticNoAnt.float",
  );
  assertHex3(
    staticNoAnt.fixedSolution.fixedSolution.baselineM,
    goldens.rtkArcAntenna.staticNoAntFixedM,
    "staticNoAnt.fixed",
  );
  const staticWithAnt = solveStaticRtkArc(epochs, {
    arc: { ...baseCfg, updateOpts: { receiverAntennaCorrections } },
  });
  assertHex3(
    staticWithAnt.floatSolution.baselineM,
    goldens.rtkArcAntenna.staticWithAntFloatM,
    "staticWithAnt.float",
  );
  assertHex3(
    staticWithAnt.fixedSolution.fixedSolution.baselineM,
    goldens.rtkArcAntenna.staticWithAntFixedM,
    "staticWithAnt.fixed",
  );
  assert.notEqual(
    toHex(staticWithAnt.floatSolution.baselineM[0]),
    toHex(staticNoAnt.floatSolution.baselineM[0]),
    "receiverAntennaCorrections shifts static RTK baseline",
  );
});

test("wide_lane_rtk: structured solveWideLaneFixedRtkArc supports both Sequential and Static modes with custom WideLaneOptions", () => {
  const fx = fixtureJson("rtk_wtzr.json");
  const sp3 = loadSp3(fixture("sp3/GBM0MGXRAP_20201770000_01D_05M_ORB_120epoch.sp3"));
  const baseObs = parseRinexObs(fixture("obs/WTZR00DEU_R_20201770000_01D_30S_MO_120epoch.rnx"));
  const roverObs = parseRinexObs(fixture("obs/WTZZ00DEU_R_20201770000_01D_30S_MO_120epoch.rnx"));
  const dualArc = buildDualFrequencyRinexRtkArc(sp3, baseObs, roverObs, {
    maxEpochs: 120,
    includePredictionTime: false,
  });

  const baseM = fx.base_arp_m;
  const wideLane = {
    baseM,
    options: {
      minEpochs: 5,
      toleranceCycles: 0.48,
      skipShortFragments: true,
    },
    cycleSlip: { policy: "splitArc" },
  };
  const ionosphereFree = {
    baseM,
    applyTroposphere: false,
  };
  const arcConfig = {
    baseM,
    model: {
      codeSigmaM: 0.5,
      phaseSigmaM: 0.005,
      sagnac: true,
      stochastic: "simple",
      elevationWeighting: true,
    },
    baselinePriorSigmaM: 100.0,
    ambiguityPriorSigmaM: 1000.0,
  };

  const seq = solveWideLaneFixedRtkArc(dualArc.epochs, {
    wideLane,
    ionosphereFree,
    solve: { mode: "sequential", config: arcConfig },
  });
  assert.equal(seq.mode, "sequential");
  assert.equal(seq.metadata.integerMethod, "wideLaneNarrowLaneSequential");
  assert.equal(seq.wideLaneFixed, true);
  assert.equal(seq.solution.epochs.length, goldens.wideLaneRtk.sequentialEpochs);
  assertHex3(
    seq.finalBaselineM,
    goldens.wideLaneRtk.sequentialFinalBaselineM,
    "wlSeq.finalBaselineM",
  );
  assert.deepEqual(seq.wideLaneAmbiguitiesCycles, goldens.wideLaneRtk.sequentialWideLaneCycles);

  const stat = solveWideLaneFixedRtkArc(dualArc.epochs, {
    wideLane,
    ionosphereFree,
    solve: { mode: "static", config: { arc: arcConfig } },
  });
  assert.equal(stat.mode, "static");
  assert.equal(stat.metadata.integerMethod, "wideLaneNarrowLaneLambda");
  assert.equal(stat.wideLaneFixed, true);
  assert.equal(stat.integerStatus, goldens.wideLaneRtk.staticIntegerStatus);
  assertHex3(stat.floatBaselineM, goldens.wideLaneRtk.staticFloatBaselineM, "wlStatic.float");
  assertHex3(stat.fixedBaselineM, goldens.wideLaneRtk.staticFixedBaselineM, "wlStatic.fixed");
  assert.deepEqual(stat.wideLaneAmbiguitiesCycles, goldens.wideLaneRtk.staticWideLaneCycles);

  // Tightening caller-chosen WideLaneOptions.toleranceCycles must be respected.
  assert.throws(() =>
    solveWideLaneFixedRtkArc(dualArc.epochs, {
      wideLane: {
        ...wideLane,
        options: { ...wideLane.options, toleranceCycles: 0.001 },
      },
      ionosphereFree,
      solve: { mode: "sequential", config: arcConfig },
    }),
  );
});
