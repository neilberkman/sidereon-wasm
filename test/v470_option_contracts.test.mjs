// Bit-exact engine contract tests for request options, troposphere models,
// single-query IONEX receiver height, covariance/decay integration selection,
// orbit-fit context/space-weather handles, SP3 continuity speed bounds, and
// duplicate-satellite placement refusal.

import { test } from "node:test";
import assert from "node:assert/strict";

import * as s from "../pkg-node/sidereon.js";
import { f64Bits, fixture, fixtureJson, fixtureText } from "./helpers.mjs";

const goldens = fixtureJson("v470_goldens.json");
const fx = goldens.optionContracts;
const F_L1 = 1_575_420_000.0;

const hexToF64 = (hex) => {
  const buf = new ArrayBuffer(8);
  const view = new DataView(buf);
  view.setBigUint64(0, BigInt(`0x${hex.replace(/^0x/, "")}`), false);
  return view.getFloat64(0, false);
};

const assertBits = (actual, expectedHex, label) => {
  const got = f64Bits(actual).toString(16).padStart(16, "0");
  assert.equal(got, expectedHex, `${label}: got ${actual} (0x${got}), expected 0x${expectedHex}`);
};

const assertBitsVec = (actual, expectedHexes, label) => {
  assert.equal(actual.length, expectedHexes.length, `${label} length`);
  for (let i = 0; i < expectedHexes.length; i++) {
    assertBits(actual[i], expectedHexes[i], `${label}[${i}]`);
  }
};

test("IONEX single-query entry points honor optional receiver heightM bit-for-bit", () => {
  const g = fx.ionexSingleHeight;
  const epoch = hexToF64(g.epochJ2000Hex);
  const afterEpoch = hexToF64(g.afterEpochJ2000Hex);
  const ionex = s.loadIonex(fixture("synthetic_2map_7x7.20i"));
  const selection = s.selectIonex([s.loadIonex(fixture("synthetic_2map_7x7.20i"))], epoch);

  // Default (omitted / null) preserves height 0 bit-for-bit.
  assertBits(ionex.slantDelay(40, 0, 0, 10, epoch, F_L1), g.h0Hex, "slantDelay default");
  assertBits(ionex.slantDelay(40, 0, 0, 10, epoch, F_L1, null), g.h0Hex, "slantDelay null");
  assertBits(
    s.ionexSlantDelay(ionex, 40, 0, 0, 10, epoch, F_L1),
    g.h0Hex,
    "ionexSlantDelay default",
  );
  assertBits(
    selection.slantDelay(40, 0, 0, 10, epoch, F_L1),
    g.h0Hex,
    "IonexSelection.slantDelay default",
  );
  assertBits(
    ionex.slantDelayWithPolicy(40, 0, 0, 10, epoch, F_L1).delayM,
    g.h0Hex,
    "slantDelayWithPolicy default",
  );
  assertBits(
    s.ionexSlantDelayWithPolicy(ionex, 40, 0, 0, 10, epoch, F_L1).delayM,
    g.h0Hex,
    "ionexSlantDelayWithPolicy default",
  );

  // Non-zero receiver heights (3 km and 10 km) match engine bit-for-bit and differ from h=0.
  assert.notEqual(g.h3000Hex, g.h0Hex);
  assert.notEqual(g.h10000Hex, g.h3000Hex);
  for (const [h, expectedHex] of [
    [3000, g.h3000Hex],
    [10000, g.h10000Hex],
  ]) {
    assertBits(ionex.slantDelay(40, 0, 0, 10, epoch, F_L1, h), expectedHex, `slantDelay h=${h}`);
    assertBits(
      s.ionexSlantDelay(ionex, 40, 0, 0, 10, epoch, F_L1, h),
      expectedHex,
      `ionexSlantDelay h=${h}`,
    );
    assertBits(
      selection.slantDelay(40, 0, 0, 10, epoch, F_L1, h),
      expectedHex,
      `IonexSelection.slantDelay h=${h}`,
    );
    assertBits(
      ionex.slantDelayWithPolicy(40, 0, 0, 10, epoch, F_L1, null, h).delayM,
      expectedHex,
      `slantDelayWithPolicy h=${h}`,
    );
    assertBits(
      s.ionexSlantDelayWithPolicy(ionex, 40, 0, 0, 10, epoch, F_L1, null, h).delayM,
      expectedHex,
      `ionexSlantDelayWithPolicy h=${h}`,
    );
  }

  // Policy + heightM together (Hold coverage outside map window at h=3000 m).
  const holdPolicy = { coverage: "hold" };
  assertBits(
    ionex.slantDelayWithPolicy(40, 0, 0, 10, afterEpoch, F_L1, holdPolicy, 3000).delayM,
    g.holdH3000Hex,
    "slantDelayWithPolicy Hold h=3000",
  );
  assertBits(
    s.ionexSlantDelayWithPolicy(ionex, 40, 0, 0, 10, afterEpoch, F_L1, holdPolicy, 3000).delayM,
    g.holdH3000Hex,
    "ionexSlantDelayWithPolicy Hold h=3000",
  );

  // Non-finite heightM is rejected with RangeError on every single-query entry point.
  for (const badHeight of [NaN, Infinity, -Infinity]) {
    assert.throws(() => ionex.slantDelay(40, 0, 0, 10, epoch, F_L1, badHeight), RangeError);
    assert.throws(() => s.ionexSlantDelay(ionex, 40, 0, 0, 10, epoch, F_L1, badHeight), RangeError);
    assert.throws(() => selection.slantDelay(40, 0, 0, 10, epoch, F_L1, badHeight), RangeError);
    assert.throws(
      () => ionex.slantDelayWithPolicy(40, 0, 0, 10, epoch, F_L1, null, badHeight),
      RangeError,
    );
    assert.throws(
      () => s.ionexSlantDelayWithPolicy(ionex, 40, 0, 0, 10, epoch, F_L1, null, badHeight),
      RangeError,
    );
  }
});

test("EmissionMediaBatchOptions exposes custom Met, VMF1, Klobuchar, GalileoNequickG, and IonexWithPolicy bit-for-bit", () => {
  const g = fx.emissionMedia;
  const sp3 = s.loadSp3(fixture("GRG0MGXFIN_20201760000_01D_15M_ORB.SP3"));
  const ionex = s.loadIonex(fixture("synthetic_2map_7x7.20i"));
  const epoch = hexToF64(g.epochJ2000Hex);
  const rx = Float64Array.from(g.rx2kEcefHex.map(hexToF64));
  const sats = ["G16", "E01"];
  const epochs = Float64Array.from([epoch, epoch]);
  const localMet = { pressureHpa: 795.0, temperatureK: 275.0, relativeHumidity: 0.2 };
  const vmf1 = { kind: "vmf1", ah: 0.00123203, aw: 0.00055655 };

  // Default troposphere vs custom local Met at h=2 km (removes ~2 m standard-atmosphere bias).
  const stdBatch = sp3.emissionMediaBatch(sats, epochs, rx, { troposphere: true });
  assertBitsVec(stdBatch.troposphereDelayM, g.stdTropoHex, "std tropo");

  const localBatch = sp3.emissionMediaBatch(sats, epochs, rx, {
    troposphere: { met: localMet, mapping: "niell" },
  });
  assertBitsVec(localBatch.troposphereDelayM, g.localMetTropoHex, "local Met Niell");
  assert.ok(Math.abs(stdBatch.troposphereDelayM[0] - localBatch.troposphereDelayM[0]) > 1.0);

  const vmf1Batch = sp3.emissionMediaBatch(sats, epochs, rx, {
    troposphere: { met: localMet, mapping: vmf1 },
  });
  assertBitsVec(vmf1Batch.troposphereDelayM, g.vmf1TropoHex, "local Met VMF1");
  assert.notEqual(
    f64Bits(vmf1Batch.troposphereDelayM[0]),
    f64Bits(localBatch.troposphereDelayM[0]),
  );

  // Broadcast Klobuchar and Galileo NeQuick-G.
  const klobBatch = sp3.emissionMediaBatch(sats, epochs, rx, {
    ionosphere: {
      kind: "klobuchar",
      alpha: [1.1176e-8, 7.4506e-9, -5.9605e-8, -5.9605e-8],
      beta: [9.0112e4, 0.0, -1.9661e5, 6.5536e4],
    },
  });
  assertBitsVec(klobBatch.ionosphereSlantDelayM, g.klobIonoHex, "Klobuchar iono");

  const neqBatch = sp3.emissionMediaBatch(sats, epochs, rx, {
    ionosphere: { kind: "galileoNequickG", ai0: 63.7, ai1: 0.52, ai2: 0.001 },
  });
  assertBitsVec(neqBatch.ionosphereSlantDelayM, g.nequickIonoHex, "GalileoNequickG iono");

  // IonexWithPolicy (Hold succeeds on an epoch outside the 2-map synthetic IONEX window).
  const strictBatch = sp3.emissionMediaBatchIonex(ionex, sats, epochs, rx, {});
  assert.deepEqual(strictBatch.statusLabels, ["error", "error"]);
  const holdBatch = sp3.emissionMediaBatchIonex(ionex, sats, epochs, rx, {
    ionosphere: { kind: "ionex", policy: { coverage: "hold" } },
  });
  assert.deepEqual(holdBatch.statusLabels, ["valid", "valid"]);
  assertBitsVec(holdBatch.ionosphereSlantDelayM, g.ionexHoldIonoHex, "IonexWithPolicy Hold");

  // Reject unknown keys, cross-mode keys, and invalid model parameters.
  assert.throws(
    () => sp3.emissionMediaBatch(sats, epochs, rx, { bogusKey: true }),
    /unknown emission media options property/,
  );
  assert.throws(
    () => sp3.emissionMediaBatch(sats, epochs, rx, { troposphere: { bogus: 1 } }),
    /unknown options\.troposphere property/,
  );
  assert.throws(
    () =>
      sp3.emissionMediaBatch(sats, epochs, rx, {
        troposphere: { met: { ...localMet, bogus: 1 } },
      }),
    /unknown meteorology property/,
  );
  assert.throws(
    () =>
      sp3.emissionMediaBatch(sats, epochs, rx, {
        troposphere: { mapping: { kind: "niell", ah: 0.001 } },
      }),
    /unknown MappingModel property/,
  );
  assert.throws(
    () =>
      sp3.emissionMediaBatch(sats, epochs, rx, {
        troposphere: { mapping: { kind: "vmf1", ah: -0.001, aw: 0.0005 } },
      }),
    RangeError,
  );
  assert.throws(
    () =>
      sp3.emissionMediaBatch(sats, epochs, rx, {
        ionosphere: { kind: "ionex", policy: { coverage: "hold" } },
      }),
    TypeError,
  );
  assert.throws(
    () =>
      sp3.emissionMediaBatchIonex(ionex, sats, epochs, rx, {
        ionosphere: { kind: "klobuchar", alpha: [0, 0, 0, 0], beta: [0, 0, 0, 0] },
      }),
    TypeError,
  );
  assert.throws(
    () =>
      sp3.emissionMediaBatch(sats, epochs, rx, {
        ionosphere: { kind: "klobuchar", alpha: [NaN, 0, 0, 0], beta: [0, 0, 0, 0] },
      }),
    RangeError,
  );
  assert.throws(
    () =>
      sp3.emissionMediaBatch(sats, epochs, rx, {
        ionosphere: { kind: "galileoNequickG", ai0: Infinity, ai1: 0, ai2: 0 },
      }),
    RangeError,
  );
  assert.throws(
    () =>
      sp3.emissionMediaBatch(sats, epochs, rx, {
        ionosphere: {
          kind: "galileoNequickG",
          ai0: 63.7,
          ai1: 0.52,
          ai2: 0.001,
          alpha: [0, 0, 0, 0],
        },
      }),
    /unknown options\.ionosphere property/,
  );
});

test("Sp3.dgnssSolve honors robust and qzssClock bit-for-bit against the engine", () => {
  const g = fx.dgnss;
  const sp3 = s.loadSp3(fixture("sp3/COD0MGXFIN_20201770000_01D_05M_ORB.SP3"));
  const tRx = hexToF64(g.tRxHex);
  const basePositionM = g.baseEcefHex.map(hexToF64);
  const roverGuess = [...g.roverEcefHex.map(hexToF64), 0.0];
  const decodeObs = (rows) =>
    rows.map((r) => ({ satelliteId: r.satelliteId, pseudorangeM: hexToF64(r.pseudorangeMHex) }));

  const baseObservations = decodeObs(g.baseObs);
  const roverFaultObs = decodeObs(g.roverFaultObs);
  const roverQzssBiasObs = decodeObs(g.roverQzssBiasObs);

  const robustSol = sp3.dgnssSolve({
    basePositionM,
    baseObservations,
    roverObservations: roverFaultObs,
    tRxJ2000S: tRx,
    tRxSecondOfDayS: 43200.0,
    dayOfYear: 177.0,
    initialGuess: roverGuess,
    withGeodetic: true,
    robust: { huberK: 1.345, scaleFloorM: 1.0, maxOuter: 40, outerTolM: 1e-4 },
  });
  assertBitsVec(robustSol.positionM, g.robustPosHex, "dgnss robust pos");
  assertBits(robustSol.rxClockS, g.robustClockHex, "dgnss robust clock");

  const qzssGpsSol = sp3.dgnssSolve({
    basePositionM,
    baseObservations,
    roverObservations: roverQzssBiasObs,
    tRxJ2000S: tRx,
    tRxSecondOfDayS: 43200.0,
    dayOfYear: 177.0,
    initialGuess: roverGuess,
    withGeodetic: true,
    qzssClock: "gps",
  });
  assertBitsVec(qzssGpsSol.positionM, g.qzssGpsPosHex, "dgnss qzss=gps pos");

  const qzssSepSol = sp3.dgnssSolve({
    basePositionM,
    baseObservations,
    roverObservations: roverQzssBiasObs,
    tRxJ2000S: tRx,
    tRxSecondOfDayS: 43200.0,
    dayOfYear: 177.0,
    initialGuess: roverGuess,
    withGeodetic: true,
    qzssClock: "separate",
  });
  assertBitsVec(qzssSepSol.positionM, g.qzssSeparatePosHex, "dgnss qzss=separate pos");
  assertBits(qzssSepSol.rxClockS, g.qzssSeparateClockHex, "dgnss qzss=separate clock");
  assert.notEqual(f64Bits(qzssGpsSol.positionM[0]), f64Bits(qzssSepSol.positionM[0]));

  // Reject unknown keys and invalid robust tuning.
  const baseReq = {
    basePositionM,
    baseObservations,
    roverObservations: roverFaultObs,
    tRxJ2000S: tRx,
    tRxSecondOfDayS: 43200.0,
    dayOfYear: 177.0,
    initialGuess: roverGuess,
  };
  assert.throws(() => sp3.dgnssSolve({ ...baseReq, bogus: 1 }), /unknown DgnssSolveRequest/);
  assert.throws(
    () => sp3.dgnssSolve({ ...baseReq, robust: { bogus: 1 } }),
    /unknown DgnssSolveRequest\.robust/,
  );
  assert.throws(() => sp3.dgnssSolve({ ...baseReq, robust: { huberK: -1 } }), RangeError);
  assert.throws(() => sp3.dgnssSolve({ ...baseReq, qzssClock: "invalid" }), TypeError);
});

test("SPP SolvePolicy exposes minPlausibleRadiusM, maxPlausibleRadiusM, maxConvergedResidualRmsM, and validation", () => {
  const g = fx.sppValidation;
  const sp3 = s.loadSp3(fixture("GRG0MGXFIN_20201760000_01D_15M_ORB.SP3"));
  const nav = s.loadRinexNav(fixture("nav/ESBC00DNK_R_20201770000_01D_MN.rnx"));
  const tRx = hexToF64(g.tRxHex);
  const rx = g.rxHex.map(hexToF64);
  const observations = g.obs.map((o) => ({
    satelliteId: o.satelliteId,
    pseudorangeM: hexToF64(o.pseudorangeMHex),
  }));
  const spaceReq = {
    observations,
    tRxJ2000S: tRx,
    tRxSecondOfDayS: 43200.0,
    dayOfYear: 176.0,
    initialGuess: [...rx, 0.0],
    corrections: { ionosphere: false, troposphere: false },
    withGeodetic: true,
  };

  // Default maxPlausibleRadiusM (8_378_137 m) rejects a spaceborne receiver at r = 8_500_000 m.
  assert.throws(
    () => sp3.solveSpp(spaceReq),
    (err) => err.detail?.validation?.kind === "IMPLAUSIBLE_POSITION",
  );

  // Raising maxPlausibleRadiusM (top-level or nested validation) succeeds bit-for-bit.
  const solTop = sp3.solveSpp({ ...spaceReq, maxPlausibleRadiusM: 10_000_000 });
  assertBitsVec(solTop.positionM, g.posHex, "spaceborne solveSpp top-level pos");
  assertBits(solTop.rxClockS, g.clockHex, "spaceborne solveSpp top-level clock");

  const solNested = sp3.solveSpp({
    ...spaceReq,
    validation: { maxPlausibleRadiusM: 10_000_000 },
  });
  assertBitsVec(solNested.positionM, g.posHex, "spaceborne solveSpp nested pos");

  // Batch SPP honors the same validation bounds in SppBatchOptions.
  const batchSol = sp3.solveSppBatch([spaceReq], {
    withGeodetic: true,
    maxPlausibleRadiusM: 10_000_000,
  });
  assert.equal(batchSol.isOk(0), true);
  assertBitsVec(batchSol.solution(0).positionM, g.posHex, "spaceborne solveSppBatch pos");

  // minPlausibleRadiusM above 8.5e6 m rejects with IMPLAUSIBLE_POSITION.
  assert.throws(
    () =>
      sp3.solveSpp({
        ...spaceReq,
        minPlausibleRadiusM: 9_000_000,
        maxPlausibleRadiusM: 10_000_000,
      }),
    (err) => err.detail?.validation?.kind === "IMPLAUSIBLE_POSITION",
  );

  // Tight maxConvergedResidualRmsM rejects noisy observations with NO_CONVERGENCE.
  const noisyObs = observations.map((o, i) =>
    i === 0 ? { ...o, pseudorangeM: o.pseudorangeM + 50.0 } : o,
  );
  assert.throws(
    () =>
      sp3.solveSpp({
        ...spaceReq,
        observations: noisyObs,
        maxPlausibleRadiusM: 10_000_000,
        maxConvergedResidualRmsM: 1.0,
      }),
    (err) => err.detail?.validation?.kind === "NO_CONVERGENCE",
  );

  // Invalid validation values throw RangeError; unknown nested keys throw TypeError.
  for (const bad of [
    { minPlausibleRadiusM: 0 },
    { minPlausibleRadiusM: NaN },
    { maxPlausibleRadiusM: -1 },
    { minPlausibleRadiusM: 9_000_000, maxPlausibleRadiusM: 8_000_000 },
    { maxConvergedResidualRmsM: 0 },
    { maxConvergedResidualRmsM: Infinity },
    { maxGdop: 0 },
  ]) {
    assert.throws(() => sp3.solveSpp({ ...spaceReq, ...bad }), RangeError);
  }
  assert.throws(
    () => sp3.solveSpp({ ...spaceReq, validation: { bogus: 1 } }),
    /unknown validation property/,
  );

  // Specifying any validation bound both at top level and inside validation is refused
  // with TypeError (preventing shadowed invalid or conflicting nested bounds).
  for (const [field, topVal, nestedVal] of [
    ["maxPlausibleRadiusM", 10_000_000, -5],
    ["maxPlausibleRadiusM", 10_000_000, 7_000_000],
    ["maxPlausibleRadiusM", 10_000_000, NaN],
    ["maxPlausibleRadiusM", 10_000_000, 10_000_000],
    ["minPlausibleRadiusM", 6_300_000, -1],
    ["minPlausibleRadiusM", 6_300_000, 7_000_000],
    ["maxPdop", 20, -1],
    ["maxGdop", 30, 5],
    ["maxConvergedResidualRmsM", 5000, 10],
  ]) {
    const dupRe = new RegExp(
      `specify ${field} either at top level or inside validation\\.${field}`,
    );
    const dupReq = { ...spaceReq, [field]: topVal, validation: { [field]: nestedVal } };
    assert.throws(() => sp3.solveSpp(dupReq), { name: "TypeError", message: dupRe });
    assert.throws(
      () => sp3.solveSppBatch([spaceReq], { [field]: topVal, validation: { [field]: nestedVal } }),
      { name: "TypeError", message: dupRe },
    );
    const exactEpoch = s.ExactEpoch.fromJ2000Seconds(tRx);
    assert.throws(() => s.solveWithExactEpoch(sp3, dupReq, exactEpoch), {
      name: "TypeError",
      message: dupRe,
    });
  }
  const rinexObs = s.loadRinexObs(fixture("obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx"));
  assert.throws(
    () =>
      s.solveSppFromRinexObs(nav, rinexObs, undefined, {
        maxPlausibleRadiusM: 10_000_000,
        validation: { maxPlausibleRadiusM: -5 },
      }),
    {
      name: "TypeError",
      message:
        /specify maxPlausibleRadiusM either at top level or inside validation\.maxPlausibleRadiusM/,
    },
  );
  // Disjoint top-level and nested validation fields continue to compose cleanly.
  const solDisjoint = sp3.solveSpp({
    ...spaceReq,
    maxPdop: 20,
    validation: { maxPlausibleRadiusM: 10_000_000 },
  });
  assertBitsVec(solDisjoint.positionM, g.posHex, "spaceborne solveSpp disjoint validation");

  // Policy-less entry points refuse the new policy fields by name.
  const placement = {
    pseudorangesM: observations.map((o) => [o.satelliteId, o.pseudorangeM]),
  };
  for (const field of [
    "minPlausibleRadiusM",
    "maxPlausibleRadiusM",
    "maxConvergedResidualRmsM",
    "validation",
  ]) {
    const val = field === "validation" ? { maxPlausibleRadiusM: 10_000_000 } : 10_000_000;
    const withField = { ...spaceReq, [field]: val };
    const re = new RegExp(`${field} is unsupported`);
    assert.throws(() => sp3.solveSppWithPlacementPseudoranges(withField, placement), re);
    assert.throws(() => sp3.solveSppWithDopplerVelocityWithOptions(withField, []), re);
    assert.throws(() => sp3.solveSppWithDopplerVelocity(withField, []), re);
    assert.throws(() => sp3.solveStatic([withField, withField]), re);
  }
});

test("Troposphere exposes ZwdAltitudeScaled, VMF1, ZWD helpers, and validates sub-horizon inputs", () => {
  const g = fx.troposphere;
  const profile = {
    altitudeClamp: { minM: -200, maxM: 8000 },
    seaLevelZenithWetDelayM: 0.3,
    wetScaleHeightM: 2200,
  };
  const met = { pressureHpa: 850.0, temperatureK: 280.0, relativeHumidity: 0.45 };

  const z = s.tropoZenithDelay(45.0, 1500.0, met, { kind: "zwdAltitudeScaled", profile });
  assertBits(z.dryM, g.zwdZenithDryHex, "ZwdAltitudeScaled dry");
  assertBits(z.wetM, g.zwdZenithWetHex, "ZwdAltitudeScaled wet");

  const vmf = s.tropoMappingFactors(5.0, 45.0, 500.0, 2459242.5, 0.0, {
    kind: "vmf1",
    ah: 0.00123203,
    aw: 0.00055655,
  });
  assertBits(vmf.dry, g.vmf1DryHex, "VMF1 dry");
  assertBits(vmf.wet, g.vmf1WetHex, "VMF1 wet");

  const niell = s.tropoMappingFactors(5.0, 45.0, 500.0, 2459242.5, 0.0, "niell");
  assertBits(niell.dry, g.niellDryHex, "Niell dry");
  assertBits(niell.wet, g.niellWetHex, "Niell wet");
  assert.notEqual(f64Bits(vmf.dry), f64Bits(niell.dry));

  assertBits(s.zwdZenithWetDelay(1500.0, profile), g.zwdWet1500Hex, "zwdZenithWetDelay");

  const satXyz = g.zwdSatXyzHex.map(hexToF64);
  const rxXyz = g.zwdRxXyzHex.map(hexToF64);
  assertBits(
    s.tropoZwdDelayXyz(satXyz, rxXyz, {
      epoch: { dayOfYear: 180, unixNanos: 12345n },
      profile,
    }),
    g.zwdXyzDelayHex,
    "tropoZwdDelayXyz",
  );

  // Sub-horizon tropoSlantDelay returns 0.0 for valid inputs, and rejects invalid lat/lon/height/epoch.
  const stdMet = { pressureHpa: 1013.25, temperatureK: 288.15, relativeHumidity: 0.5 };
  assertBits(
    s.tropoSlantDelay(-5.0, 45.0, 10.0, 0.0, stdMet, 2459242.5, 0.0),
    g.slantSubHorizonHex,
    "sub-horizon valid",
  );
  assert.throws(
    () => s.tropoSlantDelay(-5.0, 200.0, 0.0, 0.0, stdMet, 2459242.5, 0.0),
    (err) => err instanceof RangeError && err.detail?.family === "FrameValueError",
  );
  assert.throws(
    () => s.tropoSlantDelay(-5.0, 45.0, 400.0, 0.0, stdMet, 2459242.5, 0.0),
    RangeError,
  );
  assert.throws(() => s.tropoSlantDelay(-5.0, 45.0, 10.0, NaN, stdMet, 2459242.5, 0.0), RangeError);
  assert.throws(
    () => s.tropoSlantDelay(-5.0, 45.0, 10.0, 0.0, stdMet, NaN, 0.0),
    (err) => err instanceof RangeError && err.detail?.family === "TimeModelError",
  );

  // Cross-mode keys, unknown keys, and invalid ZWD/VMF1 bounds are refused.
  assert.throws(
    () => s.tropoZenithDelay(45.0, 0.0, stdMet, { kind: "saastamoinen", profile }),
    TypeError,
  );
  assert.throws(
    () => s.tropoMappingFactors(30.0, 45.0, 0.0, 2459242.5, 0.0, { kind: "niell", ah: 0.001 }),
    TypeError,
  );
  assert.throws(
    () => s.tropoMappingFactors(30.0, 45.0, 0.0, 2459242.5, 0.0, { kind: "vmf1", ah: -1, aw: 0.1 }),
    RangeError,
  );
  assert.throws(() => s.zwdZenithWetDelay(100, { wetScaleHeightM: 0 }), RangeError);
  assert.throws(() => s.zwdZenithWetDelay(100, { bogus: 1 }), TypeError);
  assert.throws(() => s.tropoZwdDelayXyz(satXyz, rxXyz, { epoch: { dayOfYear: 1.5 } }), RangeError);
  assert.throws(() => s.tropoZwdDelayXyz(satXyz, rxXyz, { epoch: { dayOfYear: 367 } }), RangeError);
  assert.throws(
    () => s.tropoZwdDelayXyz(satXyz, rxXyz, { epoch: { dayOfYear: 180, unixNanos: 1.5 } }),
    RangeError,
  );
});

test("propagateCovariance honors DP54 relTol/initialStepS and explicit method/integrationSelector bit-for-bit", () => {
  const g = fx.covarianceMethod;
  const cov0 = Float64Array.from([
    1e-4, 0, 0, 0, 0, 0, 0, 2e-4, 0, 0, 0, 0, 0, 0, 3e-4, 0, 0, 0, 0, 0, 0, 1e-8, 0, 0, 0, 0, 0, 0,
    2e-8, 0, 0, 0, 0, 0, 0, 3e-8,
  ]);
  const baseReq = {
    epochS: 0,
    positionKm: [7000, 0, 0],
    velocityKmS: [0, 7.546049108166282, 0],
    covariance: Array.from(cov0),
    timesS: [0, 600, 1200],
    integrator: "dp54",
  };

  const coarse = s.propagateCovariance({ ...baseReq, relTol: 1e-3, initialStepS: 100.0 });
  const fine = s.propagateCovariance({ ...baseReq, relTol: 1e-12, initialStepS: 1.0 });
  const dp853 = s.propagateCovariance({
    ...baseReq,
    method: s.IntegrationMethod.DormandPrince853,
  });
  const autoSel = s.propagateCovariance({
    ...baseReq,
    integrationSelector: s.IntegrationSelector.Automatic,
  });

  assertBitsVec(coarse.positionKm.slice(6, 9), g.dp54CoarsePosHex, "cov dp54 coarse pos");
  assertBits(coarse.covariance[72], g.dp54CoarseCov00Hex, "cov dp54 coarse cov00");
  assertBitsVec(fine.positionKm.slice(6, 9), g.dp54FinePosHex, "cov dp54 fine pos");
  assertBits(fine.covariance[72], g.dp54FineCov00Hex, "cov dp54 fine cov00");
  assert.notEqual(f64Bits(coarse.positionKm[6]), f64Bits(fine.positionKm[6]));
  assertBitsVec(dp853.positionKm.slice(6, 9), g.dp853PosHex, "cov dp853 pos");
  assertBits(dp853.covariance[72], g.dp853Cov00Hex, "cov dp853 cov00");
  assertBitsVec(autoSel.positionKm.slice(6, 9), g.dp853PosHex, "cov auto pos");

  const unstated = { ...baseReq };
  delete unstated.integrator;
  for (const request of [
    unstated,
    { ...unstated, integrator: null },
    { ...unstated, integrationSelector: s.IntegrationSelector.Automatic },
  ]) {
    const byDefault = s.propagateCovariance(request);
    assertBitsVec(byDefault.positionKm.slice(6, 9), g.dp853PosHex, "cov default pos");
    assertBits(byDefault.covariance[72], g.dp853Cov00Hex, "cov default cov00");
  }

  assert.throws(() => s.propagateCovariance({ ...baseReq, bogus: 1 }), TypeError);
  assert.throws(
    () =>
      s.propagateCovariance({
        ...baseReq,
        method: s.IntegrationMethod.DormandPrince54,
        integrationSelector: s.IntegrationSelector.Automatic,
      }),
    TypeError,
  );
});

test("DecayConfig exposes muKm3S2, integratorOptions, and explicit DP54 dispatch bit-for-bit", () => {
  const g = fx.decayConfig;
  const epochS = hexToF64(g.epochHex);
  const weather = new s.SpaceWeather(150, 150, 12);
  const drag = s.DragForce.fromBcFactor(0.02, weather, 100);
  const table = s.parseSpaceWeather(fixture("space_weather/SW-All-20260702-trim.csv"));
  const samples = [52941, 52942, 52943].map(
    (mjd) => new s.Iers2010EopSample(mjd, 0.25, 0.35, -0.35, 0.001, 0, 0),
  );
  const provider = new s.Iers2010EarthOrientationProvider(samples);
  const context = new s.PropagationContext().withBodyFixedFrameProvider(provider);

  const baseReq = {
    epochS,
    positionKm: [6478.3, 0, 0.13],
    velocityKmS: [0, 7.85, 0.01],
    scanStepS: 30,
    maxDurationS: 7200,
    maxScanSamples: 300,
    reentryAltitudeKm: 100,
    crossingToleranceS: 1,
  };

  const withMu = s.estimateDecay(drag, { ...baseReq, muKm3S2: 398600.0 });
  assertBits(withMu.timeToDecayS, g.muTimeHex, "estimateDecay muKm3S2 time");
  assertBitsVec(withMu.reentryPositionKm, g.muPosHex, "estimateDecay muKm3S2 pos");

  const methodReq = {
    ...baseReq,
    positionKm: [6485.0, 0, 0.13],
    reentryAltitudeKm: 101,
    crossingToleranceS: 1e-6,
  };
  const dp54A = s.estimateDecay(drag, {
    ...methodReq,
    integrator: "dp54",
    integratorOptions: { relTol: 1e-4, initialStepS: 20.0 },
  });
  const dp54B = s.estimateDecay(drag, {
    ...methodReq,
    integrator: "dp54",
    integratorOptions: { relTol: 1e-11, initialStepS: 1.0 },
  });
  const dp853 = s.estimateDecay(drag, {
    ...methodReq,
    integrator: "dp54",
    integratorOptions: { method: s.IntegrationMethod.DormandPrince853 },
  });
  const dpAuto = s.estimateDecay(drag, {
    ...methodReq,
    integrator: "dp54",
    integratorOptions: { integrationSelector: s.IntegrationSelector.Automatic },
  });
  assert.ok(dp54A.timeToDecayS > 0);
  assert.ok(dp54B.timeToDecayS > 0);
  assert.ok(dp853.timeToDecayS > 0);
  assertBits(dp54A.timeToDecayS, g.dp54ATimeHex, "decay dp54A");
  assertBitsVec(dp54A.reentryPositionKm, g.dp54APosHex, "decay dp54A pos");
  assertBits(dp54B.timeToDecayS, g.dp54BTimeHex, "decay dp54B");
  assertBitsVec(dp54B.reentryPositionKm, g.dp54BPosHex, "decay dp54B pos");
  assertBits(dp853.timeToDecayS, g.dp853TimeHex, "decay dp853");
  assertBitsVec(dp853.reentryPositionKm, g.dp853PosHex, "decay dp853 pos");
  assertBits(dpAuto.timeToDecayS, g.dp853TimeHex, "decay auto");
  assert.notEqual(f64Bits(dp54A.reentryPositionKm[0]), f64Bits(dp54B.reentryPositionKm[0]));
  assert.notEqual(f64Bits(dp54B.reentryPositionKm[0]), f64Bits(dp853.reentryPositionKm[0]));

  const ctxMu = s.estimateDecayWithContext(drag, { ...baseReq, muKm3S2: 398600.0 }, context);
  assertBits(ctxMu.timeToDecayS, g.ctxMuTimeHex, "estimateDecayWithContext muKm3S2");

  const swMu = s.estimateDecayWithSpaceWeather(drag, table, { ...baseReq, muKm3S2: 398600.0 });
  assertBits(swMu.timeToDecayS, g.swMuTimeHex, "estimateDecayWithSpaceWeather muKm3S2");

  const swCtxMu = s.estimateDecayWithSourceAndContext(
    drag,
    table,
    { ...baseReq, muKm3S2: 398600.0 },
    context,
  );
  assertBits(swCtxMu.timeToDecayS, g.swCtxMuTimeHex, "estimateDecayWithSourceAndContext muKm3S2");

  // Invalid muKm3S2 and unknown keys in integratorOptions are refused across all four entry points.
  for (const badMu of [0, -1, NaN, Infinity]) {
    assert.throws(() => s.estimateDecay(drag, { ...baseReq, muKm3S2: badMu }), RangeError);
    assert.throws(
      () => s.estimateDecayWithContext(drag, { ...baseReq, muKm3S2: badMu }, context),
      RangeError,
    );
  }
  const badIntOpts = { ...baseReq, integratorOptions: { bogusStep: 1 } };
  assert.throws(() => s.estimateDecay(drag, badIntOpts), TypeError);
  assert.throws(() => s.estimateDecayWithContext(drag, badIntOpts, context), TypeError);
  assert.throws(() => s.estimateDecayWithSpaceWeather(drag, table, badIntOpts), TypeError);
  assert.throws(
    () => s.estimateDecayWithSourceAndContext(drag, table, badIntOpts, context),
    TypeError,
  );
});

function gpstSplit(jdWhole, fraction) {
  return { scale: "GPST", representation: { kind: "julianDate", jdWhole, fraction } };
}

// The split of the reference samples: noon plus the remainder of the rounded
// quotient, which is not the nearest fraction.
function roundedDaySplit(j2000S) {
  const days = j2000S / 86_400;
  const whole = 2_451_545 + Math.floor(days);
  const fraction = days - Math.floor(days);
  return gpstSplit(whole, fraction);
}

test("OrbitFitOptions honors spaceWeather and propagationContext bit-for-bit without consuming handles", () => {
  const g = fx.orbitFitOptions;
  const samples = g.samples.map((row) => ({
    sat: row.sat,
    instant: roundedDaySplit(hexToF64(row.epochHex)),
    positionEcefM: row.positionEcefMHex.map(hexToF64),
  }));
  const table = s.parseSpaceWeather(fixture("space_weather/SW-All-20260702-trim.csv"));
  const eopSamples = [52941, 52942, 52943].map(
    (mjd) => new s.Iers2010EopSample(mjd, 0.25, 0.35, -0.35, 0.001, 0, 0),
  );
  const provider = new s.Iers2010EarthOrientationProvider(eopSamples);
  const context = new s.PropagationContext().withBodyFixedFrameProvider(provider);

  const dragBase = {
    forceModel: "two_body",
    integrator: "rk4",
    integratorOptions: { initialStepS: 10.0, maxStepS: 10.0 },
    drag: {
      bcFactorM2Kg: 0.02,
      cutoffAltitudeKm: 100.0,
      spaceWeather: { f107: 150, f107a: 150, ap: 12 },
    },
  };

  const bareDrag = { ...dragBase.drag, spaceWeather: undefined };
  const sourcedDrag = { ...dragBase, drag: bareDrag };

  // An epoch in J2000 seconds is the split with the nearest fraction of its day.
  const [atSeconds, atSplit] = [
    (t) => ({ epoch: t }),
    (t) => {
      const day = Math.floor((t + 43_200) / 86_400);
      const fraction = (t + 43_200 - day * 86_400) / 86_400;
      return { instant: gpstSplit(2_451_544.5 + day, fraction) };
    },
  ].map((epoch) => {
    const arc = g.samples.map(({ epochHex }, i) => {
      const { sat, positionEcefM } = samples[i];
      return { sat, positionEcefM, ...epoch(hexToF64(epochHex)) };
    });
    return s.fitPreciseEphemerisSampleOrbit(arc, "G01", dragBase).fits[0].initialPositionKm;
  });
  assertBitsVec(
    atSeconds,
    Array.from(atSplit, (value) => f64Bits(value).toString(16).padStart(16, "0")),
    "fit from J2000 seconds",
  );

  const fitNone = s.fitPreciseEphemerisSampleOrbit(samples, "G01", dragBase);
  assertBitsVec(fitNone.fits[0].initialPositionKm, g.swNonePosHex, "fit sw=none");

  const fitTable = s.fitPreciseEphemerisSampleOrbit(samples, "G01", {
    ...sourcedDrag,
    spaceWeather: table,
  });
  assertBitsVec(fitTable.fits[0].initialPositionKm, g.swTablePosHex, "fit sw=table");
  assert.notEqual(
    f64Bits(fitTable.fits[0].initialPositionKm[0]),
    f64Bits(fitNone.fits[0].initialPositionKm[0]),
  );

  // Table handle was not consumed and works again with an explicit policy.
  const fitPolicy = s.fitPreciseEphemerisSampleOrbit(samples, "G01", {
    ...sourcedDrag,
    spaceWeather: { table, policy: "lenient" },
  });
  assertBitsVec(fitPolicy.fits[0].initialPositionKm, g.swPolicyPosHex, "fit sw=table+policy");

  const fitFixed = s.fitPreciseEphemerisSampleOrbit(samples, "G01", {
    ...sourcedDrag,
    spaceWeather: { f107: 220, f107a: 200, ap: 80 },
  });
  assertBitsVec(fitFixed.fits[0].initialPositionKm, g.swFixedPosHex, "fit sw=fixed");

  // propagationContext with custom IERS 2010 body-fixed frame provider.
  const ctxBase = {
    forceModel: { kind: "earth_phase_b", maxDegree: 4, maxOrder: 4 },
    integrator: "rk4",
    integratorOptions: { initialStepS: 10.0, maxStepS: 10.0 },
  };
  assert.throws(
    () => s.fitPreciseEphemerisSampleOrbit(samples, "G01", ctxBase),
    /body-fixed frame provider/,
  );

  const fitCtxCustom = s.fitPreciseEphemerisSampleOrbit(samples, "G01", {
    ...ctxBase,
    propagationContext: context,
  });
  assertBitsVec(fitCtxCustom.fits[0].initialPositionKm, g.ctxCustomPosHex, "fit ctx=custom");

  const fitDragCtx = s.fitPreciseEphemerisSampleOrbit(samples, "G01", {
    ...dragBase,
    propagationContext: context,
  });
  assertBitsVec(fitDragCtx.fits[0].initialPositionKm, g.dragCtxCustomPosHex, "fit drag+ctx");
  assert.notEqual(
    f64Bits(fitDragCtx.fits[0].initialPositionKm[0]),
    f64Bits(fitNone.fits[0].initialPositionKm[0]),
  );
  // Context handle remains live after use.
  assert.equal(context.ut1Departure(), undefined);

  // Freed handles, wrong handles, and unknown keys on spaceWeather are refused.
  const sp3 = s.loadSp3(fixture("GRG0MGXFIN_20201760000_01D_15M_ORB.SP3"));
  assert.throws(
    () => s.fitPreciseEphemerisSampleOrbit(samples, "G01", { ...sourcedDrag, spaceWeather: sp3 }),
    TypeError,
  );
  assert.throws(
    () => s.fitPreciseEphemerisSampleOrbit(samples, "G01", { ...ctxBase, propagationContext: sp3 }),
    TypeError,
  );
  assert.throws(
    () =>
      s.fitPreciseEphemerisSampleOrbit(samples, "G01", {
        ...sourcedDrag,
        spaceWeather: { table, bogus: 1 },
      }),
    TypeError,
  );
  assert.throws(
    () =>
      s.fitPreciseEphemerisSampleOrbit(samples, "G01", {
        ...sourcedDrag,
        spaceWeather: { f107: 150, bogus: 1 },
      }),
    TypeError,
  );

  const freedTable = s.parseSpaceWeather(fixture("space_weather/SW-All-20260702-trim.csv"));
  freedTable.free();
  assert.throws(
    () =>
      s.fitPreciseEphemerisSampleOrbit(samples, "G01", {
        ...sourcedDrag,
        spaceWeather: freedTable,
      }),
    /freed/,
  );

  const freedCtx = new s.PropagationContext();
  freedCtx.free();
  assert.throws(
    () =>
      s.fitPreciseEphemerisSampleOrbit(samples, "G01", {
        ...ctxBase,
        propagationContext: freedCtx,
      }),
    /freed/,
  );
});

test("SP3 continuity checks expose SpeedBound::ExplicitMaxSpeed across checkContinuity, continuityVerdict, and mergeSp3", () => {
  const g = fx.sp3Continuity;
  const sp3 = s.loadSp3(fixture("GRG0MGXFIN_20201760000_01D_15M_ORB.SP3"));
  const winFrom = hexToF64(g.winFromHex);
  const winTo = hexToF64(g.winToHex);

  const report = sp3.checkContinuity({ explicitMaxSpeedMS: 1500.0 }, null);
  assert.equal(report.attested, false);
  assert.equal(report.defects.length, g.defectCount);
  const firstSpeed = report.defects.find((d) => d.kind === "speed_bound");
  assertBits(firstSpeed.impliedSpeedMS, g.firstImpliedSpeedHex, "explicit speed implied");
  assertBits(firstSpeed.boundMS, g.firstBoundHex, "explicit speed bound");

  const verdict = sp3.continuityVerdict(winFrom, winTo, { explicitMaxSpeedMS: 1500.0 }, null);
  assert.equal(verdict.accepted, false);
  assert.equal(verdict.influencingDefects.length, g.verdictInfluencingCount);

  const combined = s.mergeSp3([s.loadSp3(fixture("GRG0MGXFIN_20201760000_01D_15M_ORB.SP3"))], {
    minAgree: 1,
    clockMinCommon: 1,
    verifyContinuity: { explicitMaxSpeedMS: 1500.0, residualToleranceM: null },
  });
  assert.equal(combined.report.continuity.defects.length, g.mergeContinuityDefectCount);

  // Invalid explicit speed bounds return ContinuityOptionsError; unknown/conflicting keys throw TypeError.
  for (const badSpeed of [-1.0, NaN, Infinity]) {
    assert.throws(
      () => sp3.checkContinuity({ explicitMaxSpeedMS: badSpeed }, null),
      (err) => err.name === "ContinuityOptionsError",
    );
    assert.throws(
      () =>
        s.mergeSp3([s.loadSp3(fixture("GRG0MGXFIN_20201760000_01D_15M_ORB.SP3"))], {
          minAgree: 1,
          clockMinCommon: 1,
          verifyContinuity: { explicitMaxSpeedMS: badSpeed, residualToleranceM: null },
        }),
      (err) => err.name === "ContinuityOptionsError",
    );
  }
  assert.throws(() => sp3.checkContinuity({ explicitMaxSpeedMS: 1500, bogus: 1 }, null), TypeError);
  assert.throws(
    () =>
      s.mergeSp3([s.loadSp3(fixture("GRG0MGXFIN_20201760000_01D_15M_ORB.SP3"))], {
        minAgree: 1,
        clockMinCommon: 1,
        verifyContinuity: { orbitClass: "meo_gnss", explicitMaxSpeedMS: 1500.0 },
      }),
    /not both/,
  );
});

test("SppPlacementOptions refuses duplicate satellites in both pair lists and alias-key maps", () => {
  const sp3 = s.loadSp3(fixture("GRG0MGXFIN_20201760000_01D_15M_ORB.SP3"));
  const coreDoc = fixtureJson("core_goldens.json");
  const fused = coreDoc.sppDoppler;
  const tRx = hexToF64(fused.tRxJ2000S);
  const rx = fused.receiverEcefM.map(hexToF64);
  const observations = fused.observations.map((o) => ({
    satelliteId: o.satelliteId,
    pseudorangeM: hexToF64(o.pseudorangeM),
  }));
  const req = {
    observations,
    tRxJ2000S: tRx,
    tRxSecondOfDayS: 43200.0,
    dayOfYear: 176.0,
    initialGuess: [...rx, 0.0],
    corrections: { ionosphere: false, troposphere: false },
  };
  const singleDigit = observations.find((o) => /^[A-Z]0\d$/.test(o.satelliteId));
  assert.ok(singleDigit, "expected at least one single-digit PRN observation");
  const firstSat = singleDigit.satelliteId;
  const aliasSat = `${firstSat[0]}${parseInt(firstSat.slice(1), 10)}`;
  assert.notEqual(aliasSat, firstSat);
  const pairs = observations.map((o) => [o.satelliteId, o.pseudorangeM]);

  assert.throws(
    () =>
      sp3.solveSppWithPlacementPseudoranges(req, {
        pseudorangesM: [...pairs, [firstSat, singleDigit.pseudorangeM + 50_000]],
      }),
    new RegExp(`duplicate placement pseudorange for satellite ${firstSat}`),
  );
  assert.throws(
    () =>
      sp3.solveSppWithPlacementPseudoranges(req, {
        pseudorangesM: [...pairs, [aliasSat, singleDigit.pseudorangeM + 50_000]],
      }),
    new RegExp(`duplicate placement pseudorange for satellite ${firstSat}`),
  );
  const aliasMap = Object.fromEntries(pairs);
  aliasMap[aliasSat] = singleDigit.pseudorangeM + 50_000;
  assert.throws(
    () => sp3.solveSppWithPlacementPseudoranges(req, { pseudorangesM: aliasMap }),
    new RegExp(`duplicate placement pseudorange for satellite ${firstSat}`),
  );
});

test("PPP codeBias options and PppCorrectionLookup.codeBiasEnabled match engine bits", () => {
  const g = fx.pppCodeBias;
  const sp3 = s.loadSp3(fixture("GRG0MGXFIN_20201760000_01D_15M_ORB.SP3"));
  const bias2026 = s.loadBiasSinex(fixture("bias/CODE.BIA"));
  const rx2026 = Float64Array.from([3_512_900.0, 780_500.0, 5_248_700.0]);
  const t2026 = hexToF64(g.t2026Hex);
  const singleFloatEpoch = [
    {
      civil: { year: 2026, month: 6, day: 30, hour: 0, minute: 0, second: 0 },
      jdWhole: 2_461_221.5,
      jdFraction: 0.0,
      tRxJ2000S: t2026,
      observations: [
        {
          satelliteId: "G01",
          ambiguityId: "G01-0",
          codeM: 22_000_000.0,
          phaseM: 22_000_000.0,
          freq1Hz: 1_575.42e6,
          freq2Hz: 1_227.6e6,
        },
      ],
    },
  ];
  const singleCorrEpoch = [
    {
      year: 2026,
      month: 6,
      day: 30,
      hour: 0,
      minute: 0,
      second: 0,
      tRxJ2000S: t2026,
      observations: [{ satelliteId: "G01", freq1Hz: 1_575.42e6, freq2Hz: 1_227.6e6 }],
    },
  ];
  const cbSpec = {
    usedObservablesDefault: [{ system: "gps", obs1: "C1C", obs2: "C2W" }],
  };

  // Omitting clockReference falls back to CODE.BIA's built-in SATELLITE_CLOCK_REFERENCE_OBSERVABLES.
  const lookupViaOpt = s.buildPppLookup(sp3, singleFloatEpoch, rx2026, {
    codeBias: { biasSet: bias2026, ...cbSpec },
  });
  assert.equal(lookupViaOpt.codeBiasEnabled, true);
  assert.equal(lookupViaOpt.codeBiasM.length, 1);
  assertBits(lookupViaOpt.codeBiasM[0].valueM, g.g01Bias2026MHex, "buildPppLookup codeBias");

  // BiasSet handle was not consumed and works again across all lookup & precompute builders.
  const lookupViaValidityOpt = s.buildPppLookupWithValidity(
    sp3,
    singleFloatEpoch,
    rx2026,
    { codeBias: { biasSet: bias2026, ...cbSpec } },
    "permissive",
  );
  assert.equal(lookupViaValidityOpt.codeBiasEnabled, true);
  assert.ok(lookupViaValidityOpt.equals(lookupViaOpt));

  const lookupExplicit = s.buildPppLookupWithCodeBias(
    sp3,
    singleFloatEpoch,
    rx2026,
    {},
    bias2026,
    cbSpec,
  );
  assert.equal(lookupExplicit.codeBiasEnabled, true);
  assert.ok(lookupExplicit.equals(lookupViaOpt));

  const lookupExplicitVal = s.buildPppLookupWithValidityAndCodeBias(
    sp3,
    singleFloatEpoch,
    rx2026,
    {},
    bias2026,
    cbSpec,
    "permissive",
  );
  assert.equal(lookupExplicitVal.codeBiasEnabled, true);
  assert.ok(lookupExplicitVal.equals(lookupViaOpt));

  // pppCorrections supports options.codeBias and PppCorrectionLookup.fromCorrections honors
  // both codeBiasEnabled: true and options.codeBias.
  const corrViaOpt = s.pppCorrections(sp3, singleCorrEpoch, rx2026, {
    codeBias: { biasSet: bias2026, ...cbSpec },
  });
  assert.equal(corrViaOpt.codeBiasM.length, 1);
  assertBits(corrViaOpt.codeBiasM[0].valueM, g.g01Bias2026MHex, "pppCorrections codeBias");

  const corrExplicit = s.pppCorrectionsWithCodeBias(
    sp3,
    singleCorrEpoch,
    rx2026,
    {},
    bias2026,
    cbSpec,
  );
  assertBits(
    corrExplicit.codeBiasM[0].valueM,
    g.g01Bias2026MHex,
    "pppCorrectionsWithCodeBias omitted clockReference",
  );

  const fromCorrDisabled = s.PppCorrectionLookup.fromCorrections(corrExplicit, {});
  assert.equal(fromCorrDisabled.codeBiasEnabled, false);
  const fromCorrEnabledFlag = s.PppCorrectionLookup.fromCorrections(corrExplicit, {
    codeBiasEnabled: true,
  });
  assert.equal(fromCorrEnabledFlag.codeBiasEnabled, true);
  assert.ok(fromCorrEnabledFlag.equals(lookupViaOpt));
  const fromCorrViaOption = s.PppCorrectionLookup.fromCorrections(corrExplicit, {
    codeBias: { biasSet: bias2026, ...cbSpec },
  });
  assert.equal(fromCorrViaOption.codeBiasEnabled, true);
  assert.ok(fromCorrViaOption.equals(lookupViaOpt));

  // End-to-end PPP float solve on ppp_esbc.json confirms code biases change the solved position bit-for-bit.
  const esbcFx = fixtureJson("ppp_esbc.json");
  const esbcSp3 = s.loadSp3(fixture(`sp3/${esbcFx.sp3_file}`));
  const esbcEpochs = esbcFx.epochs.map((epoch) => ({
    civil: epoch.civil,
    jdWhole: epoch.jd_whole,
    jdFraction: epoch.jd_fraction,
    tRxJ2000S: epoch.t_rx_j2000_s,
    observations: epoch.observations.map((row) => ({
      satelliteId: row.satellite_id,
      ambiguityId: row.ambiguity_id,
      codeM: row.code_m,
      phaseM: row.phase_m,
      freq1Hz: 1_575.42e6,
      freq2Hz: 1_227.6e6,
    })),
  }));
  const esbcState = {
    positionM: esbcFx.initial_state.position_m,
    clocksM: esbcFx.initial_state.clocks_m,
    ambiguitiesM: esbcFx.initial_state.ambiguities_m,
    ztdM: esbcFx.initial_state.ztd_m,
  };
  const esbcConfig = {
    weights: {
      code: esbcFx.config.weights.code,
      phase: esbcFx.config.weights.phase,
      elevationWeighting: esbcFx.config.weights.elevation_weighting,
    },
    tropo: {
      enabled: esbcFx.config.tropo.enabled,
      estimateZtd: esbcFx.config.tropo.estimate_ztd,
      pressureHpa: esbcFx.config.tropo.pressure_hpa,
      temperatureK: esbcFx.config.tropo.temperature_k,
      relativeHumidity: esbcFx.config.tropo.relative_humidity,
    },
    options: {
      maxIterations: esbcFx.config.opts.max_iterations,
      positionToleranceM: esbcFx.config.opts.position_tolerance_m,
      clockToleranceM: esbcFx.config.opts.clock_tolerance_m,
      ambiguityToleranceM: esbcFx.config.opts.ambiguity_tolerance_m,
      ztdToleranceM: esbcFx.config.opts.ztd_tolerance_m,
    },
    residualScreen: esbcFx.config.residual_screen,
  };
  const bia2020Text = fixtureText("bias/CODE.BIA").replaceAll("2026:", "2020:");
  const bias2020 = s.loadBiasSinex(new TextEncoder().encode(bia2020Text));
  const esbcCbSpec = {
    usedObservablesDefault: [{ system: "gps", obs1: "C1C", obs2: "C2W" }],
    clockReference: [{ system: "gps", obs1: "C1W", obs2: "C2W" }],
  };
  const esbcLookupNoCb = s.buildPppLookup(
    esbcSp3,
    esbcEpochs,
    Float64Array.from(esbcState.positionM),
    { solidEarthTide: true },
  );
  const esbcLookupWithCb = s.buildPppLookup(
    esbcSp3,
    esbcEpochs,
    Float64Array.from(esbcState.positionM),
    { solidEarthTide: true, codeBias: { biasSet: bias2020, ...esbcCbSpec } },
  );
  assert.equal(esbcLookupWithCb.codeBiasEnabled, true);
  assert.equal(esbcLookupWithCb.codeBiasM.length, g.esbcCodeBiasCount);
  assert.equal(esbcLookupWithCb.codeBiasM[0].satelliteId, g.firstSat);
  assert.equal(esbcLookupWithCb.codeBiasM[0].epochIndex, g.firstEpochIndex);
  assertBits(esbcLookupWithCb.codeBiasM[0].valueM, g.firstValueMHex, "esbc first code bias");

  const rcNoCb = new s.PppRangeCorrections(undefined, true, undefined, esbcLookupNoCb);
  const rcWithCb = new s.PppRangeCorrections(undefined, true, undefined, esbcLookupWithCb);
  const solNoCb = s.solvePppFloatWithCorrections(
    esbcSp3,
    esbcEpochs,
    esbcState,
    esbcConfig,
    rcNoCb,
  );
  const solWithCb = s.solvePppFloatWithCorrections(
    esbcSp3,
    esbcEpochs,
    esbcState,
    esbcConfig,
    rcWithCb,
  );
  assertBitsVec(solNoCb.positionM, g.esbcSolNoCbPosHex, "esbc PPP float without code bias");
  assertBitsVec(solWithCb.positionM, g.esbcSolWithCbPosHex, "esbc PPP float with code bias");
  assertBits(
    solWithCb.epochClocksM[0],
    g.esbcSolWithCbClock0Hex,
    "esbc PPP float with code bias clock0",
  );
  assert.notEqual(f64Bits(solWithCb.positionM[0]), f64Bits(solNoCb.positionM[0]));

  // Error & validation checks: unknown keys, conflicting specifications, freed/wrong handles.
  assert.throws(
    () => s.PppCorrectionLookup.fromCorrections(corrExplicit, { codeBiasEnabled: true, bogus: 1 }),
    TypeError,
  );
  assert.throws(
    () => s.PppCorrectionLookup.fromCorrections(corrExplicit, { codeBiasEnabled: "yes" }),
    TypeError,
  );
  assert.throws(
    () =>
      s.PppCorrectionLookup.fromCorrections(corrExplicit, {
        codeBiasEnabled: true,
        codeBias: { biasSet: bias2026 },
      }),
    /not both/,
  );
  assert.throws(
    () => s.buildPppLookup(sp3, singleFloatEpoch, rx2026, { codeBiasEnabled: true }),
    TypeError,
  );
  assert.throws(
    () => s.buildPppLookup(sp3, singleFloatEpoch, rx2026, { ut1Validity: "permissive" }),
    TypeError,
  );
  assert.throws(
    () => s.pppCorrections(sp3, singleCorrEpoch, rx2026, { codeBiasEnabled: true }),
    TypeError,
  );
  assert.throws(
    () =>
      s.pppCorrectionsWithCodeBias(
        sp3,
        singleCorrEpoch,
        rx2026,
        { codeBias: { biasSet: bias2026 } },
        bias2026,
        cbSpec,
      ),
    /not both/,
  );
  assert.throws(
    () =>
      s.buildPppLookupWithCodeBias(
        sp3,
        singleFloatEpoch,
        rx2026,
        { codeBias: { biasSet: bias2026 } },
        bias2026,
        cbSpec,
      ),
    /not both/,
  );
  assert.throws(
    () => s.buildPppLookupWithCodeBias(sp3, singleFloatEpoch, rx2026, {}, bias2026, { bogus: 1 }),
    TypeError,
  );
  assert.throws(
    () => s.buildPppLookup(sp3, singleFloatEpoch, rx2026, { codeBias: { biasSet: sp3 } }),
    TypeError,
  );
  const freedBias = s.loadBiasSinex(fixture("bias/CODE.BIA"));
  freedBias.free();
  assert.throws(
    () => s.buildPppLookup(sp3, singleFloatEpoch, rx2026, { codeBias: { biasSet: freedBias } }),
    /freed/,
  );
});

test("SpaceWeatherSource TableWithPolicy and Fixed match engine bits on a policy-sensitive epoch", () => {
  const g = fx.spaceWeatherPolicy;
  const table = s.parseSpaceWeather(fixture("space_weather/SW-All-20260702-trim.csv"));
  const prmEpoch0 = hexToF64(g.prmEpoch0Hex);
  const prmEpochs = g.prmEpochsHex.map(hexToF64);
  const eopSamples = [61296, 61297, 61298, 61299, 61300].map(
    (mjd) => new s.Iers2010EopSample(mjd, 0.25, 0.35, -0.05, 0.001, 0, 0),
  );
  const provider = new s.Iers2010EarthOrientationProvider(eopSamples);
  const context = new s.PropagationContext().withBodyFixedFrameProvider(provider);

  const drag = { bcFactorM2Kg: 0.02, cutoffAltitudeKm: 100.0 };
  const fixedSw = { f107: 220, f107a: 200, ap: 80 };
  const initPos = [6678.0, 0.0, 0.0];
  const initVel = [0.0, 7.725, 0.15];
  const basePropReq = {
    epochS: prmEpoch0,
    positionKm: initPos,
    velocityKmS: initVel,
    timesS: prmEpochs,
    forceModel: "two_body",
    integrator: "rk4",
    initialStepS: 10.0,
    maxStepS: 10.0,
    drag,
  };

  // 1. propagateStateWithSpaceWeather: default policy rejects PRM epoch; lenient & object policy match engine bits.
  assert.throws(
    () => s.propagateStateWithSpaceWeather(basePropReq, table, context),
    /rejected by policy/,
  );
  assert.throws(
    () => s.propagateStateWithSpaceWeather(basePropReq, table, context, "default"),
    /rejected by policy/,
  );
  const ephLenientArg = s.propagateStateWithSpaceWeather(basePropReq, table, context, "lenient");
  const lastIdx = (prmEpochs.length - 1) * 3;
  assertBitsVec(
    ephLenientArg.positionKm.slice(lastIdx, lastIdx + 3),
    g.propLenientFinalPosHex,
    "propagateStateWithSpaceWeather policy arg pos",
  );
  assertBitsVec(
    ephLenientArg.velocityKmS.slice(lastIdx, lastIdx + 3),
    g.propLenientFinalVelHex,
    "propagateStateWithSpaceWeather policy arg vel",
  );
  const ephLenientObj = s.propagateStateWithSpaceWeather(
    basePropReq,
    { table, policy: { requireGeomagnetic: false } },
    context,
  );
  assertBitsVec(
    ephLenientObj.positionKm.slice(lastIdx, lastIdx + 3),
    g.propLenientFinalPosHex,
    "propagateStateWithSpaceWeather { table, policy } pos",
  );
  const ephFixed = s.propagateStateWithSpaceWeather(basePropReq, fixedSw, context);
  assertBitsVec(
    ephFixed.positionKm.slice(lastIdx, lastIdx + 3),
    g.propFixedFinalPosHex,
    "propagateStateWithSpaceWeather fixed sw pos",
  );

  // 2. StatePropagator: constructor spaceWeather and setSpaceWeather(source, policy?).
  const initialState = new s.CartesianState(
    prmEpoch0,
    Float64Array.from(initPos),
    Float64Array.from(initVel),
  );
  const propBaseOpts = {
    forceModel: "two_body",
    integrator: "rk4",
    integratorOptions: { initialStepS: 10.0, maxStepS: 10.0 },
    drag,
  };
  const spDefault = new s.StatePropagator(initialState, propBaseOpts);
  spDefault.setSpaceWeather(table);
  assert.throws(
    () => spDefault.ephemerisWithContext(Float64Array.from(prmEpochs), context),
    /rejected by policy/,
  );

  const spLenientMethod = new s.StatePropagator(initialState, propBaseOpts);
  spLenientMethod.setSpaceWeather(table, "lenient");
  const spLenientStates = spLenientMethod.ephemerisWithContext(
    Float64Array.from(prmEpochs),
    context,
  );
  assertBitsVec(
    spLenientStates[spLenientStates.length - 1].positionKm,
    g.propLenientFinalPosHex,
    "StatePropagator.setSpaceWeather(table, lenient)",
  );

  const spLenientCtor = new s.StatePropagator(initialState, {
    ...propBaseOpts,
    spaceWeather: { table, policy: { requireGeomagnetic: false } },
  });
  const spCtorStates = spLenientCtor.ephemerisWithContext(Float64Array.from(prmEpochs), context);
  assertBitsVec(
    spCtorStates[spCtorStates.length - 1].positionKm,
    g.propLenientFinalPosHex,
    "new StatePropagator({ spaceWeather: { table, policy } })",
  );

  const spFixed = new s.StatePropagator(initialState, propBaseOpts);
  spFixed.setSpaceWeather(fixedSw);
  const spFixedStates = spFixed.ephemerisWithContext(Float64Array.from(prmEpochs), context);
  assertBitsVec(
    spFixedStates[spFixedStates.length - 1].positionKm,
    g.propFixedFinalPosHex,
    "StatePropagator.setSpaceWeather(fixed)",
  );

  // 3. OrbitFitOptions on policy-sensitive epoch: default policy fails; lenient succeeds bit-for-bit.
  const prmFitSamples = g.fitSamples.map((row) => ({
    sat: row.sat,
    instant: roundedDaySplit(hexToF64(row.epochHex)),
    positionEcefM: row.positionEcefMHex.map(hexToF64),
  }));
  const orbitFitBase = {
    forceModel: "two_body",
    integrator: "rk4",
    integratorOptions: { initialStepS: 10.0, maxStepS: 10.0 },
    drag,
    propagationContext: context,
  };
  assert.throws(
    () =>
      s.fitPreciseEphemerisSampleOrbit(prmFitSamples, "G01", {
        ...orbitFitBase,
        spaceWeather: table,
      }),
    /rejected by policy/,
  );
  const ofLenient = s.fitPreciseEphemerisSampleOrbit(prmFitSamples, "G01", {
    ...orbitFitBase,
    spaceWeather: { table, policy: "lenient" },
  });
  assertBitsVec(
    ofLenient.fits[0].initialPositionKm,
    g.orbitFitLenientPosHex,
    "OrbitFitOptions lenient on PRM epoch",
  );
  const ofObjPolicy = s.fitPreciseEphemerisSampleOrbit(prmFitSamples, "G01", {
    ...orbitFitBase,
    spaceWeather: { table, policy: { requireGeomagnetic: false } },
  });
  assertBitsVec(
    ofObjPolicy.fits[0].initialPositionKm,
    g.orbitFitLenientPosHex,
    "OrbitFitOptions object policy on PRM epoch",
  );
  const ofFixed = s.fitPreciseEphemerisSampleOrbit(prmFitSamples, "G01", {
    ...orbitFitBase,
    spaceWeather: fixedSw,
  });
  assertBitsVec(
    ofFixed.fits[0].initialPositionKm,
    g.orbitFitFixedPosHex,
    "OrbitFitOptions fixed on PRM epoch",
  );
  assert.notEqual(
    f64Bits(ofLenient.fits[0].initialPositionKm[0]),
    f64Bits(ofFixed.fits[0].initialPositionKm[0]),
  );

  // 4. OrbitParameterFitOptions on policy-sensitive epoch: constructor & setSpaceWeather(source, policy?).
  const makeInertialSamples = () =>
    g.inertialSamples.map((row) => {
      const inst = s.ClockInstant.fromNanos(s.TimeScale.Tdb, BigInt(row.tdbNanosStr));
      return new s.InertialPositionSample(
        inst,
        Float64Array.from(row.positionGcrfMHex.map(hexToF64)),
      );
    });
  const makeSeed = () =>
    new s.CartesianState(prmEpoch0, Float64Array.from(initPos), Float64Array.from(initVel));
  const pfBase = {
    forceModel: "two_body",
    integrator: "rk4",
    integratorOptions: { initialStepS: 10.0, maxStepS: 10.0 },
    drag,
  };

  const pfDefaultOpts = new s.OrbitParameterFitOptions(pfBase);
  pfDefaultOpts.setPropagationContext(context);
  pfDefaultOpts.setSpaceWeather(table);
  assert.throws(
    () => s.fitInertialOrbitParameters(makeInertialSamples(), "G01", makeSeed(), pfDefaultOpts),
    /rejected by policy/,
  );

  const pfLenientCtor = new s.OrbitParameterFitOptions({
    ...pfBase,
    spaceWeather: { table, policy: "lenient" },
  });
  pfLenientCtor.setPropagationContext(context);
  assert.equal(pfLenientCtor.spaceWeather.day(2003, 10, 27).apAvg, 11);
  const pfResCtor = s.fitInertialOrbitParameters(
    makeInertialSamples(),
    "G01",
    makeSeed(),
    pfLenientCtor,
  );
  assertBitsVec(
    pfResCtor.initialState.positionKm,
    g.paramFitLenientPosHex,
    "OrbitParameterFitOptions ctor { table, policy: lenient }",
  );

  const pfLenientMethod = new s.OrbitParameterFitOptions(pfBase);
  pfLenientMethod.setPropagationContext(context);
  pfLenientMethod.setSpaceWeather(table, { requireGeomagnetic: false });
  const pfResMethod = s.fitInertialOrbitParameters(
    makeInertialSamples(),
    "G01",
    makeSeed(),
    pfLenientMethod,
  );
  assertBitsVec(
    pfResMethod.initialState.positionKm,
    g.paramFitLenientPosHex,
    "OrbitParameterFitOptions.setSpaceWeather(table, obj policy)",
  );

  const pfFixedCtor = new s.OrbitParameterFitOptions({ ...pfBase, spaceWeather: fixedSw });
  pfFixedCtor.setPropagationContext(context);
  assert.equal(pfFixedCtor.spaceWeather, undefined);
  const pfResFixedCtor = s.fitInertialOrbitParameters(
    makeInertialSamples(),
    "G01",
    makeSeed(),
    pfFixedCtor,
  );
  assertBitsVec(
    pfResFixedCtor.initialState.positionKm,
    g.paramFitFixedPosHex,
    "OrbitParameterFitOptions ctor fixed spaceWeather",
  );

  const pfFixedMethod = new s.OrbitParameterFitOptions(pfBase);
  pfFixedMethod.setPropagationContext(context);
  pfFixedMethod.setSpaceWeather(fixedSw);
  const pfResFixedMethod = s.fitInertialOrbitParameters(
    makeInertialSamples(),
    "G01",
    makeSeed(),
    pfFixedMethod,
  );
  assertBitsVec(
    pfResFixedMethod.initialState.positionKm,
    g.paramFitFixedPosHex,
    "OrbitParameterFitOptions.setSpaceWeather(fixed)",
  );
  assert.notEqual(
    f64Bits(pfResCtor.initialState.positionKm[0]),
    f64Bits(pfResFixedCtor.initialState.positionKm[0]),
  );

  // 5. Validation errors across all three surfaces: unknown policy keys, conflicting policy,
  // wrong/freed handles, and non-finite/negative fixed indices.
  const sp3 = s.loadSp3(fixture("GRG0MGXFIN_20201760000_01D_15M_ORB.SP3"));
  const freedTable = s.parseSpaceWeather(fixture("space_weather/SW-All-20260702-trim.csv"));
  freedTable.free();

  assert.throws(
    () => s.propagateStateWithSpaceWeather(basePropReq, table, context, { bogus: true }),
    TypeError,
  );
  assert.throws(
    () =>
      s.propagateStateWithSpaceWeather(
        basePropReq,
        { table, policy: "lenient" },
        context,
        "default",
      ),
    /not both/,
  );
  assert.throws(
    () => s.propagateStateWithSpaceWeather(basePropReq, fixedSw, context, "lenient"),
    TypeError,
  );
  assert.throws(() => s.propagateStateWithSpaceWeather(basePropReq, sp3, context), TypeError);
  assert.throws(() => s.propagateStateWithSpaceWeather(basePropReq, freedTable, context), /freed/);

  assert.throws(() => spLenientMethod.setSpaceWeather(table, "bogus"), TypeError);
  assert.throws(
    () => spLenientMethod.setSpaceWeather({ table, policy: "lenient" }, "default"),
    /not both/,
  );
  assert.throws(() => spLenientMethod.setSpaceWeather(fixedSw, "lenient"), TypeError);
  assert.throws(() => spLenientMethod.setSpaceWeather(freedTable), /freed/);
  assert.throws(
    () => new s.StatePropagator(initialState, { ...propBaseOpts, spaceWeather: { f107: -1 } }),
    RangeError,
  );

  assert.throws(
    () => new s.OrbitParameterFitOptions({ spaceWeather: { table, policy: { bogus: 1 } } }),
    TypeError,
  );
  assert.throws(() => new s.OrbitParameterFitOptions({ spaceWeather: freedTable }), /freed/);
  assert.throws(() => new s.OrbitParameterFitOptions({ spaceWeather: sp3 }), TypeError);
  assert.throws(() => new s.OrbitParameterFitOptions({ spaceWeather: { f107: NaN } }), RangeError);
  assert.throws(
    () => pfLenientMethod.setSpaceWeather({ table, policy: "lenient" }, "default"),
    /not both/,
  );
  assert.throws(() => pfLenientMethod.setSpaceWeather(fixedSw, "lenient"), TypeError);
});
