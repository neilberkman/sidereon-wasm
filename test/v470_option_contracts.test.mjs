// Bit-exact engine contract tests for request options, troposphere models,
// single-query IONEX receiver height, covariance/decay integration selection,
// orbit-fit context/space-weather handles, SP3 continuity speed bounds, and
// duplicate-satellite placement refusal.

import { test } from "node:test";
import assert from "node:assert/strict";

import * as s from "../pkg-node/sidereon.js";
import { f64Bits, fixture, fixtureJson } from "./helpers.mjs";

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
    assert.throws(() => sp3.solveSppBatch([withField]), re);
    assert.throws(() => nav.solveBroadcast(withField), re);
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

test("OrbitFitOptions honors spaceWeather and propagationContext bit-for-bit without consuming handles", () => {
  const g = fx.orbitFitOptions;
  const samples = g.samples.map((row) => ({
    sat: row.sat,
    epoch: hexToF64(row.epochHex),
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

  const fitNone = s.fitPreciseEphemerisSampleOrbit(samples, "G01", dragBase);
  assertBitsVec(fitNone.fits[0].initialPositionKm, g.swNonePosHex, "fit sw=none");

  const fitTable = s.fitPreciseEphemerisSampleOrbit(samples, "G01", {
    ...dragBase,
    spaceWeather: table,
  });
  assertBitsVec(fitTable.fits[0].initialPositionKm, g.swTablePosHex, "fit sw=table");
  assert.notEqual(
    f64Bits(fitTable.fits[0].initialPositionKm[0]),
    f64Bits(fitNone.fits[0].initialPositionKm[0]),
  );

  // Table handle was not consumed and works again with an explicit policy.
  const fitPolicy = s.fitPreciseEphemerisSampleOrbit(samples, "G01", {
    ...dragBase,
    spaceWeather: { table, policy: "lenient" },
  });
  assertBitsVec(fitPolicy.fits[0].initialPositionKm, g.swPolicyPosHex, "fit sw=table+policy");

  const fitFixed = s.fitPreciseEphemerisSampleOrbit(samples, "G01", {
    ...dragBase,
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
    () => s.fitPreciseEphemerisSampleOrbit(samples, "G01", { ...dragBase, spaceWeather: sp3 }),
    TypeError,
  );
  assert.throws(
    () => s.fitPreciseEphemerisSampleOrbit(samples, "G01", { ...ctxBase, propagationContext: sp3 }),
    TypeError,
  );
  assert.throws(
    () =>
      s.fitPreciseEphemerisSampleOrbit(samples, "G01", {
        ...dragBase,
        spaceWeather: { table, bogus: 1 },
      }),
    TypeError,
  );
  assert.throws(
    () =>
      s.fitPreciseEphemerisSampleOrbit(samples, "G01", {
        ...dragBase,
        spaceWeather: { f107: 150, bogus: 1 },
      }),
    TypeError,
  );

  const freedTable = s.parseSpaceWeather(fixture("space_weather/SW-All-20260702-trim.csv"));
  freedTable.free();
  assert.throws(
    () =>
      s.fitPreciseEphemerisSampleOrbit(samples, "G01", { ...dragBase, spaceWeather: freedTable }),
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
