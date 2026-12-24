import { test } from "node:test";
import assert from "node:assert/strict";

import {
  BroadcastSelectionPolicy,
  ClockDatum,
  ComparedSource,
  DEFAULT_GRID_LATITUDE_BANDS,
  DEFAULT_GRID_LONGITUDES,
  MAX_GRID_RECEIVERS,
  MAX_SPAN_EPOCHS,
  PredictionSpan,
  ReceiverGrid,
  SisreWeights,
  SisreWeightSelection,
  TriadVelocity,
  assessPrediction,
  comparedSourceToString,
  loadRinexNav,
  loadSp3,
  predictionContinuity,
} from "../pkg-node/sidereon.js";
import { f64Bits, fixture, fixtureJson } from "./helpers.mjs";

const goldens = fixtureJson("v460_goldens.json");

function eqBits(actual, expectedHex, label) {
  assert.equal(f64Bits(actual), BigInt(expectedHex), label);
}

function assertStatsMatches(actual, expected, label) {
  assert.notEqual(actual, null, `${label}: non-null`);
  eqBits(actual.rmsM, expected.rmsM, `${label}.rmsM`);
  eqBits(actual.meanM, expected.meanM, `${label}.meanM`);
  eqBits(actual.maxAbsM, expected.maxAbsM, `${label}.maxAbsM`);
}

function assertLosMatches(actual, expected, label) {
  assert.notEqual(actual, null, `${label}: non-null`);
  assert.equal(actual.count, expected.count, `${label}.count`);
  eqBits(actual.rangeMaxAbsM, expected.rangeMaxAbsM, `${label}.rangeMaxAbsM`);
  eqBits(actual.rangeRmsM, expected.rangeRmsM, `${label}.rangeRmsM`);
  eqBits(actual.rangeRateMaxAbsMS, expected.rangeRateMaxAbsMS, `${label}.rangeRateMaxAbsMS`);
  eqBits(actual.rangeRateRmsMS, expected.rangeRateRmsMS, `${label}.rangeRateRmsMS`);
  eqBits(
    actual.codePhaseMaxAbsChips,
    expected.codePhaseMaxAbsChips,
    `${label}.codePhaseMaxAbsChips`,
  );
  eqBits(actual.codePhaseRmsChips, expected.codePhaseRmsChips, `${label}.codePhaseRmsChips`);
  eqBits(actual.dopplerMaxAbsHz, expected.dopplerMaxAbsHz, `${label}.dopplerMaxAbsHz`);
  eqBits(actual.dopplerRmsHz, expected.dopplerRmsHz, `${label}.dopplerRmsHz`);
}

test("PredictionSpan, ReceiverGrid, constants, and ComparedSource match engine bit-for-bit", () => {
  const ref = goldens.predictionQuality;
  assert.equal(MAX_SPAN_EPOCHS(), ref.constants.MAX_SPAN_EPOCHS);
  assert.equal(DEFAULT_GRID_LATITUDE_BANDS(), ref.constants.DEFAULT_GRID_LATITUDE_BANDS);
  assert.equal(DEFAULT_GRID_LONGITUDES(), ref.constants.DEFAULT_GRID_LONGITUDES);
  assert.equal(MAX_GRID_RECEIVERS(), ref.constants.MAX_GRID_RECEIVERS);

  assert.equal(comparedSourceToString(ComparedSource.Predicted), "predicted source");
  assert.equal(comparedSourceToString(ComparedSource.Truth), "truth source");

  const startS = 831_902_400.0;
  const stepS = 900.0;
  using span = new PredictionSpan(startS, startS + 12.0 * stepS, stepS);
  assert.equal(span.startJ2000S, startS);
  assert.equal(span.endJ2000S, startS + 12.0 * stepS);
  assert.equal(span.stepS, stepS);
  const epochs = span.epochsJ2000S();
  assert.ok(epochs instanceof Float64Array);
  assert.equal(epochs.length, ref.spanEpochsCount);

  using single = PredictionSpan.instant(startS);
  assert.equal(single.epochsJ2000S().length, 1);

  assert.throws(
    () => new PredictionSpan(100.0, 0.0, 10.0),
    (err) => err.name === "PredictionQualityError" && err.detail.kind === "INVALID_INPUT",
  );

  using defaultGrid = ReceiverGrid.defaultGrid();
  assert.equal(
    defaultGrid.receiverCount,
    DEFAULT_GRID_LATITUDE_BANDS() * DEFAULT_GRID_LONGITUDES(),
  );

  using smallGrid = ReceiverGrid.equalArea(6, 12);
  assert.equal(smallGrid.receiverCount, ref.smallGridCount);
  const pos = smallGrid.positionsEcefM();
  assert.ok(pos instanceof Float64Array);
  assert.equal(pos.length, ref.smallGridCount * 3);
  for (let i = 0; i < ref.smallGridFirstTwoPositions.length; i++) {
    eqBits(pos[i], ref.smallGridFirstTwoPositions[i], `smallGrid.positions[${i}]`);
  }

  using fromEcef = ReceiverGrid.fromEcefM(pos.subarray(0, 6));
  assert.equal(fromEcef.receiverCount, 2);

  assert.throws(
    () => ReceiverGrid.equalArea(0, 12),
    (err) => err.name === "PredictionQualityError" && err.detail.kind === "INVALID_INPUT",
  );
  assert.throws(
    () => ReceiverGrid.fromEcefM(Float64Array.of(0, 0, 0)),
    (err) => err.name === "PredictionQualityError" && err.detail.kind === "INVALID_INPUT",
  );
});

test("assessPrediction and predictionContinuity match engine bit-for-bit on public IGS products", () => {
  const ref = goldens.predictionQuality;
  using fin = loadSp3(fixture("sp3/IGS0OPSFIN_20261330000_03H_15M_ORB.SP3"));
  using ult1800 = loadSp3(fixture("sp3/IGS0OPSULT_20261311800_02D_15M_ORB_2245_0415.SP3"));
  using ult0000 = loadSp3(fixture("sp3/IGS0OPSULT_20261320000_02D_15M_ORB_2145_0415.SP3"));
  using brdc = loadRinexNav(fixture("nav/BRDC00IGS_R_20261330000_ZIM2_GPS.rnx"));
  brdc.setSelectionPolicy(BroadcastSelectionPolicy.RtklibNearestReference);

  const startS = 831_902_400.0;
  const stepS = 900.0;
  using span = new PredictionSpan(startS, startS + 12.0 * stepS, stepS);
  const sats = ["G01", "G02", "G03"];

  using ultVsFin = assessPrediction(ult1800, fin, sats, span);
  assert.ok(ultVsFin.epochsJ2000S instanceof Float64Array);
  assert.equal(ultVsFin.epochsJ2000S.length, ref.spanEpochsCount);

  const g01Fin = ultVsFin.perSatellite[0];
  assert.equal(g01Fin.satellite, "G01");
  assert.equal(g01Fin.coverage.scored, ref.ultVsFinG01.scored);
  assert.equal(g01Fin.coverage.clocked, ref.ultVsFinG01.clocked);
  assertStatsMatches(g01Fin.radial, ref.ultVsFinG01.radial, "ultVsFin.radial");
  assertStatsMatches(g01Fin.transverse, ref.ultVsFinG01.transverse, "ultVsFin.transverse");
  assertStatsMatches(g01Fin.normal, ref.ultVsFinG01.normal, "ultVsFin.normal");
  assertStatsMatches(g01Fin.orbit3d, ref.ultVsFinG01.orbit3d, "ultVsFin.orbit3d");
  assertStatsMatches(g01Fin.sisreOrbit, ref.ultVsFinG01.sisreOrbit, "ultVsFin.sisreOrbit");
  assertStatsMatches(g01Fin.clock, ref.ultVsFinG01.clock, "ultVsFin.clock");
  assertStatsMatches(g01Fin.sisre, ref.ultVsFinG01.sisre, "ultVsFin.sisre");
  assertLosMatches(g01Fin.lineOfSightOrbit, ref.ultVsFinG01.losOrbit, "ultVsFin.losOrbit");
  assertLosMatches(g01Fin.lineOfSight, ref.ultVsFinG01.los, "ultVsFin.los");

  eqBits(g01Fin.epochs[0].components.radialM, ref.ultVsFinG01.ep0RadialM, "ep0.radialM");
  eqBits(g01Fin.epochs[0].orbit3dM, ref.ultVsFinG01.ep0Orbit3dM, "ep0.orbit3dM");
  eqBits(g01Fin.epochs[0].clockM, ref.ultVsFinG01.ep0ClockM, "ep0.clockM");
  eqBits(g01Fin.epochs[0].clockRateMS, ref.ultVsFinG01.ep0ClockRateMS, "ep0.clockRateMS");
  eqBits(g01Fin.epochs[0].sisreM, ref.ultVsFinG01.ep0SisreM, "ep0.sisreM");

  // Verify typed-array epochSeries matches object series bit-for-bit.
  using series = ultVsFin.epochSeries("G01");
  assert.notEqual(series, undefined);
  assert.ok(series.epochIndices instanceof Uint32Array);
  assert.ok(series.radialM instanceof Float64Array);
  eqBits(series.radialM[0], ref.ultVsFinG01.ep0RadialM, "series.radialM[0]");
  eqBits(series.orbit3dM[0], ref.ultVsFinG01.ep0Orbit3dM, "series.orbit3dM[0]");
  eqBits(series.clockM[0], ref.ultVsFinG01.ep0ClockM, "series.clockM[0]");
  eqBits(series.clockRateMS[0], ref.ultVsFinG01.ep0ClockRateMS, "series.clockRateMS[0]");
  eqBits(series.sisreM[0], ref.ultVsFinG01.ep0SisreM, "series.sisreM[0]");

  // Custom small equal-area grid, EarthFixed triad, Unadjusted clock datum, SP3 vs Broadcast truth;
  // verify grid and SisreWeightSelection handles are not consumed.
  using smallGrid = ReceiverGrid.equalArea(6, 12);
  using weightsSel = SisreWeightSelection.MONTENBRUCK_2018();
  using ultVsBrdc = assessPrediction(ult0000, brdc, ["G05"], span, {
    triad: TriadVelocity.EarthFixed,
    clockDatum: ClockDatum.Unadjusted,
    sisreWeights: weightsSel,
    grid: smallGrid,
    elevationMaskDeg: 10.0,
  });
  assert.equal(smallGrid.receiverCount, ref.smallGridCount);
  const g05Brdc = ultVsBrdc.perSatellite[0];
  assert.equal(g05Brdc.coverage.scored, ref.ultVsBrdcG05.scored);
  assertStatsMatches(g05Brdc.orbit3d, ref.ultVsBrdcG05.orbit3d, "ultVsBrdc.orbit3d");
  assertStatsMatches(g05Brdc.clock, ref.ultVsBrdcG05.clock, "ultVsBrdc.clock");
  assertLosMatches(g05Brdc.lineOfSight, ref.ultVsBrdcG05.los, "ultVsBrdc.los");

  using continuity = predictionContinuity(ult1800, ult0000, sats, span);
  assert.ok(continuity.epochsJ2000S instanceof Float64Array);
  const g01Cont = continuity.perSatellite[0];
  assert.equal(g01Cont.overlapEpochs, ref.continuityG01.overlapEpochs);
  eqBits(g01Cont.overlapStartJ2000S, ref.continuityG01.overlapStartJ2000S, "cont.start");
  eqBits(g01Cont.overlapEndJ2000S, ref.continuityG01.overlapEndJ2000S, "cont.end");
  eqBits(g01Cont.orbit3dMaxM, ref.continuityG01.orbit3dMaxM, "cont.orbit3dMaxM");
  eqBits(g01Cont.clockMaxAbsM, ref.continuityG01.clockMaxAbsM, "cont.clockMaxAbsM");
  assertLosMatches(g01Cont.lineOfSightOrbit, ref.continuityG01.losOrbit, "cont.losOrbit");
  assertLosMatches(g01Cont.lineOfSight, ref.continuityG01.los, "cont.los");

  // Duplicate satellite triggers PredictionQualityError.
  assert.throws(
    () => assessPrediction(ult1800, fin, ["G01", "G01"], span),
    (err) => err.name === "PredictionQualityError" && err.detail.kind === "INVALID_INPUT",
  );
});

test("assessPrediction and predictionContinuity accept SisreWeights and fixed SisreWeightSelection", () => {
  using ult1800 = loadSp3(fixture("sp3/IGS0OPSULT_20261311800_02D_15M_ORB_2245_0415.SP3"));
  using ult0000 = loadSp3(fixture("sp3/IGS0OPSULT_20261320000_02D_15M_ORB_2145_0415.SP3"));
  using brdc = loadRinexNav(fixture("nav/BRDC00IGS_R_20261330000_ZIM2_GPS.rnx"));
  brdc.setSelectionPolicy(BroadcastSelectionPolicy.RtklibNearestReference);

  const startS = 831_902_400.0;
  const stepS = 900.0;
  using span = new PredictionSpan(startS, startS + 12.0 * stepS, stepS);
  using smallGrid = ReceiverGrid.equalArea(6, 12);
  using customWeights = new SisreWeights(0.99, 0.02);
  using fixedSelection = SisreWeightSelection.fixed(customWeights);

  // Plain object weights baseline.
  using baselineAssess = assessPrediction(ult0000, brdc, ["G05"], span, {
    triad: TriadVelocity.EarthFixed,
    clockDatum: ClockDatum.Unadjusted,
    sisreWeights: { radial: 0.99, transverseNormalSquared: 0.02 },
    grid: smallGrid,
    elevationMaskDeg: 10.0,
  });
  using baselineCont = predictionContinuity(ult1800, ult0000, ["G01"], span, {
    sisreWeights: { radial: 0.99, transverseNormalSquared: 0.02 },
    grid: smallGrid,
    elevationMaskDeg: 10.0,
  });

  // SisreWeights handle and SisreWeightSelection.fixed(...) handle in assessPrediction.
  using assessWithWeights = assessPrediction(ult0000, brdc, ["G05"], span, {
    triad: TriadVelocity.EarthFixed,
    clockDatum: ClockDatum.Unadjusted,
    sisreWeights: customWeights,
    grid: smallGrid,
    elevationMaskDeg: 10.0,
  });
  assert.equal(assessWithWeights.equals(baselineAssess), true);
  assert.deepEqual(assessWithWeights.perSatellite[0].sisreWeights, {
    radial: 0.99,
    transverseNormalSquared: 0.02,
  });

  using assessWithFixed = assessPrediction(ult0000, brdc, ["G05"], span, {
    triad: TriadVelocity.EarthFixed,
    clockDatum: ClockDatum.Unadjusted,
    sisreWeights: fixedSelection,
    grid: smallGrid,
    elevationMaskDeg: 10.0,
  });
  assert.equal(assessWithFixed.equals(baselineAssess), true);

  // SisreWeights handle and SisreWeightSelection.fixed(...) handle in predictionContinuity.
  using contWithWeights = predictionContinuity(ult1800, ult0000, ["G01"], span, {
    sisreWeights: customWeights,
    grid: smallGrid,
    elevationMaskDeg: 10.0,
  });
  assert.equal(contWithWeights.equals(baselineCont), true);

  using contWithFixed = predictionContinuity(ult1800, ult0000, ["G01"], span, {
    sisreWeights: fixedSelection,
    grid: smallGrid,
    elevationMaskDeg: 10.0,
  });
  assert.equal(contWithFixed.equals(baselineCont), true);

  // Handles remain alive after repeated calls.
  assert.equal(customWeights.radial(), 0.99);
  assert.equal(customWeights.transverseNormalSquared(), 0.02);
  using roundTripFixed = fixedSelection.fixedWeights;
  assert.notEqual(roundTripFixed, undefined);
  assert.equal(roundTripFixed.radial(), 0.99);
  assert.equal(roundTripFixed.transverseNormalSquared(), 0.02);
});

test("assessPrediction and predictionContinuity run adapter on 6-argument calls", () => {
  const ref = goldens.predictionQuality;
  using ult1800 = loadSp3(fixture("sp3/IGS0OPSULT_20261311800_02D_15M_ORB_2245_0415.SP3"));
  using ult0000 = loadSp3(fixture("sp3/IGS0OPSULT_20261320000_02D_15M_ORB_2145_0415.SP3"));
  using brdc = loadRinexNav(fixture("nav/BRDC00IGS_R_20261330000_ZIM2_GPS.rnx"));
  brdc.setSelectionPolicy(BroadcastSelectionPolicy.RtklibNearestReference);

  const startS = 831_902_400.0;
  const stepS = 900.0;
  using span = new PredictionSpan(startS, startS + 12.0 * stepS, stepS);
  using smallGrid = ReceiverGrid.equalArea(6, 12);
  using customWeights = new SisreWeights(0.99, 0.02);
  using fixedSelection = SisreWeightSelection.fixed(customWeights);

  using baselineAssess = assessPrediction(ult0000, brdc, ["G05"], span, {
    triad: TriadVelocity.EarthFixed,
    clockDatum: ClockDatum.Unadjusted,
    sisreWeights: customWeights,
    grid: smallGrid,
    elevationMaskDeg: 10.0,
  });
  using baselineCont = predictionContinuity(ult1800, ult0000, ["G01"], span, {
    sisreWeights: fixedSelection,
    grid: smallGrid,
    elevationMaskDeg: 10.0,
  });

  // 6-argument calls with explicit trailing undefined (concrete sources).
  using assess6Concrete = assessPrediction(
    ult0000,
    brdc,
    ["G05"],
    span,
    {
      triad: TriadVelocity.EarthFixed,
      clockDatum: ClockDatum.Unadjusted,
      sisreWeights: customWeights,
      grid: smallGrid,
      elevationMaskDeg: 10.0,
    },
    undefined,
  );
  assert.equal(assess6Concrete.equals(baselineAssess), true);

  using cont6Concrete = predictionContinuity(
    ult1800,
    ult0000,
    ["G01"],
    span,
    {
      sisreWeights: fixedSelection,
      grid: smallGrid,
      elevationMaskDeg: 10.0,
    },
    undefined,
  );
  assert.equal(cont6Concrete.equals(baselineCont), true);

  // 6-argument calls with explicit trailing undefined (EphemerisSource handles):
  // options.grid and SisreWeights must not be skipped.
  using ult0000Src = ult0000.asEphemerisSource();
  using ult1800Src = ult1800.asEphemerisSource();
  using brdcSrc = brdc.asEphemerisSource();
  using assess6Source = assessPrediction(
    ult0000Src,
    brdcSrc,
    ["G05"],
    span,
    {
      triad: TriadVelocity.EarthFixed,
      clockDatum: ClockDatum.Unadjusted,
      sisreWeights: customWeights,
      grid: smallGrid,
      elevationMaskDeg: 10.0,
    },
    undefined,
  );
  assert.equal(assess6Source.equals(baselineAssess), true);
  assert.equal(
    assess6Source.perSatellite[0].lineOfSightOrbit.count,
    baselineAssess.perSatellite[0].lineOfSightOrbit.count,
  );

  using cont6Source = predictionContinuity(
    ult1800Src,
    ult0000Src,
    ["G01"],
    span,
    {
      sisreWeights: fixedSelection,
      grid: smallGrid,
      elevationMaskDeg: 10.0,
    },
    undefined,
  );
  assert.equal(cont6Source.equals(baselineCont), true);
  assert.equal(
    cont6Source.perSatellite[0].lineOfSightOrbit.count,
    baselineCont.perSatellite[0].lineOfSightOrbit.count,
  );

  // Passing ReceiverGrid as an explicit 6th argument must clone (not consume) the caller's handle.
  using assess6Grid = assessPrediction(
    ult0000,
    brdc,
    ["G05"],
    span,
    {
      triad: TriadVelocity.EarthFixed,
      clockDatum: ClockDatum.Unadjusted,
      sisreWeights: customWeights,
      elevationMaskDeg: 10.0,
    },
    smallGrid,
  );
  assert.equal(smallGrid.receiverCount, ref.smallGridCount);
  assert.equal(assess6Grid.equals(baselineAssess), true);

  using cont6Grid = predictionContinuity(
    ult1800,
    ult0000,
    ["G01"],
    span,
    {
      sisreWeights: fixedSelection,
      elevationMaskDeg: 10.0,
    },
    smallGrid,
  );
  assert.equal(smallGrid.receiverCount, ref.smallGridCount);
  assert.equal(cont6Grid.equals(baselineCont), true);

  // Supplying grid on both options.grid and the 6th argument throws TypeError without freeing grid.
  assert.throws(
    () => assessPrediction(ult0000, brdc, ["G05"], span, { grid: smallGrid }, smallGrid),
    TypeError,
  );
  assert.equal(smallGrid.receiverCount, ref.smallGridCount);
});
