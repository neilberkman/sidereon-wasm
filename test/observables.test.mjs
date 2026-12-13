// Observable-domain math through the WASM binding, mirroring
// sidereon-python/tests/test_observables.py. Inputs given as float64 bit
// patterns are reproduced bit-exact; the acquisition "metric" is the one value
// checked with a tolerance, because its golden input signal is built here with
// JS Math.cos/sin, which differs from NumPy's at the ULP level (the binding
// passes the core value through unchanged).

import { test } from "node:test";
import assert from "node:assert/strict";

import {
  carrierFrequencyHz,
  wavelengthM,
  rinexBandFrequencyHz,
  rinexBandWavelengthM,
  glonassG1FrequencyHz,
  defaultSppFrequencyHz,
  defaultPair,
  gnssSystemLetter,
  carrierBandName,
  gamma,
  noiseAmplification,
  ionosphereFree,
  ionosphereFreePhaseM,
  ionosphereFreePhaseCycles,
  ionosphereFreePseudoranges,
  phaseMeters,
  geometryFree,
  wideLaneWavelength,
  narrowLaneCode,
  melbourneWubbena,
  wideLaneCycles,
  detectCycleSlips,
  ExactEpoch,
  smoothCode,
  smoothIonoFreeCode,
  slipReasonLabel,
  pseudorangeDropReasonLabel,
  dopplerToRangeRate,
  rangeRateToDoppler,
  solveVelocity,
  pseudorangeVariance,
  chi2Inv,
  chi2Isf,
  sigmas,
  weightVector,
  RaimWeights,
  caCode,
  caChip,
  autocorrelation,
  crossCorrelation,
  correlationAt,
  replica,
  correlate,
  correlateAgainst,
  acquire,
  coherentLoss,
  coherentLossDb,
  snrPostDb,
  loadSp3,
  GnssSystem,
  CarrierBand,
  SlipReason,
  PseudorangeDropReason,
} from "../pkg-node/sidereon.js";

import { coreGoldens, fixture, fixtureJson, hexToF64, f64Bits, hf } from "./helpers.mjs";

const C = 299792458.0;
const aBits = (arr) => Array.from(arr, f64Bits);
const expectBits = (hexes) => hexes.map((h) => BigInt(h));

const F1 = hexToF64("0x41D779C018000000");
const F2 = hexToF64("0x41D24AEC20000000");

const carrierFixture = fixtureJson("carrier_arc.json");

const carrierArc = (rows = carrierFixture.rows) =>
  rows.map(([epoch, phi1, phi2, p1, p2, lli1, lli2, f1, f2]) => ({
    phi1Cycles: hexToF64(phi1),
    phi2Cycles: hexToF64(phi2),
    p1M: hexToF64(p1),
    p2M: hexToF64(p2),
    lli1,
    lli2,
    f1Hz: f1 === null ? undefined : hexToF64(f1),
    f2Hz: f2 === null ? undefined : hexToF64(f2),
    gapTimeS: epoch,
  }));

// The velocity scenario of sidereon-core's velocity module test, reproduced
// natively by test/golden-gen: range rates predicted for a receiver moving at
// (12, -7, 3) m/s with a 1 ns/s clock drift, and the engine's solutions.
const VELOCITY = coreGoldens().velocity;

const SIGNAL_PRN1_CHIPS = [
  -1, -1, 1, 1, -1, 1, 1, 1, 1, 1, -1, -1, -1, 1, 1, -1, 1, -1, 1, 1, -1, 1, 1, -1, -1, -1, -1, 1,
  1, -1, 1, -1,
];

const SIGNAL_REPLICA_SAMPLES = [
  1, 1, 1, 1, -1, -1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, -1, -1, 1, 1, 1, 1, -1, -1, -1, -1, 1, 1, -1,
  -1, 1, 1, 1, 1, -1, -1, 1, 1, -1, -1, 1, 1, 1, 1, 1, 1, -1, -1, 1, 1, -1, -1, -1, -1, 1, 1, -1,
  -1, -1, -1, 1, 1, -1, -1,
];

test("carrier frequency constants and default pair", () => {
  assert.equal(gnssSystemLetter(GnssSystem.Gps), "G");
  assert.equal(carrierBandName(CarrierBand.L1), "l1");
  assert.equal(carrierFrequencyHz(GnssSystem.Gps, CarrierBand.L1), 1_575_420_000.0);
  assert.equal(carrierFrequencyHz(GnssSystem.Gps, CarrierBand.L2), 1_227_600_000.0);
  assert.equal(carrierFrequencyHz(GnssSystem.Gps, CarrierBand.E1), undefined);
  assert.equal(defaultSppFrequencyHz(GnssSystem.Gps), 1_575_420_000.0);
  assert.equal(defaultSppFrequencyHz(GnssSystem.Glonass), undefined);
  // QZSS L1 and NavIC L5, as RTKLIB `sat2freq` gives their single-frequency codes.
  assert.equal(defaultSppFrequencyHz(GnssSystem.Qzss), 1_575_420_000.0);
  assert.equal(defaultSppFrequencyHz(GnssSystem.Navic), 1_176_450_000.0);
  assert.equal(glonassG1FrequencyHz(-7), 1_602_000_000.0 - 7.0 * 562_500.0);

  const pair = defaultPair(GnssSystem.Gps);
  assert.equal(pair.band1, CarrierBand.L1);
  assert.equal(pair.band2, CarrierBand.L2);
  assert.equal(defaultPair(GnssSystem.Glonass), undefined);
});

test("wavelength is c over frequency", () => {
  assert.equal(wavelengthM(GnssSystem.Gps, CarrierBand.L1), C / 1_575_420_000.0);
});

test("rinex band frequency lookup", () => {
  assert.equal(rinexBandFrequencyHz(GnssSystem.Gps, "1"), 1_575_420_000.0);
  assert.equal(rinexBandFrequencyHz(GnssSystem.Galileo, "5"), 1_176_450_000.0);
  assert.equal(rinexBandFrequencyHz(GnssSystem.Glonass, "1", 1), 1_602_562_500.0);
  assert.equal(rinexBandFrequencyHz(GnssSystem.Glonass, "1"), undefined);
  assert.equal(
    rinexBandWavelengthM(GnssSystem.Glonass, "1", -7),
    C / (1_602_000_000.0 - 7.0 * 562_500.0),
  );
  // The FDMA carrier resolves only for a channel in the -7..=6 allocation;
  // channel 7, which real headers give R28, names no carrier.
  assert.equal(rinexBandFrequencyHz(GnssSystem.Glonass, "1", 6), 1_602_000_000.0 + 6 * 562_500.0);
  assert.equal(rinexBandFrequencyHz(GnssSystem.Glonass, "1", 7), undefined);
  assert.equal(rinexBandFrequencyHz(GnssSystem.Glonass, "2", 7), undefined);
  // GLONASS CDMA G3, G1a and G2a are fixed carriers and need no channel.
  assert.equal(rinexBandFrequencyHz(GnssSystem.Glonass, "3"), 1_202_025_000.0);
  assert.equal(rinexBandFrequencyHz(GnssSystem.Glonass, "4"), 1_600_995_000.0);
  assert.equal(rinexBandFrequencyHz(GnssSystem.Glonass, "6"), 1_248_060_000.0);
  // SBAS L1 and L5, NavIC L5, S and L1, and QZSS L6.
  assert.equal(rinexBandFrequencyHz(GnssSystem.Sbas, "1"), 1_575_420_000.0);
  assert.equal(rinexBandFrequencyHz(GnssSystem.Sbas, "5"), 1_176_450_000.0);
  assert.equal(rinexBandFrequencyHz(GnssSystem.Navic, "5"), 1_176_450_000.0);
  assert.equal(rinexBandFrequencyHz(GnssSystem.Navic, "9"), 2_492_028_000.0);
  assert.equal(rinexBandFrequencyHz(GnssSystem.Navic, "1"), 1_575_420_000.0);
  assert.equal(rinexBandFrequencyHz(GnssSystem.Qzss, "6"), 1_278_750_000.0);
});

test("rinex band requires one character", () => {
  assert.throws(() => rinexBandFrequencyHz(GnssSystem.Gps, "12"), TypeError);
  assert.throws(() => rinexBandWavelengthM(GnssSystem.Gps, ""), TypeError);
});

test("linear combination scalars match the rust oracle bits", () => {
  assert.equal(f64Bits(phaseMeters(123_456_789.25, F1)), 0x4176679b5dbb7fd0n);
  assert.equal(f64Bits(gamma(F1, F2)), 0x40045da686c28e3cn);
  assert.equal(f64Bits(noiseAmplification(F1, F2)), 0x4007d3777c503ebcn);
  assert.equal(
    f64Bits(ionosphereFree(hexToF64("0x4175EF3C40772A36"), hexToF64("0x4175EF3C6A2BCBB5"), F1, F2)),
    0x4175ef3c00000000n,
  );
  assert.equal(
    f64Bits(
      ionosphereFreePhaseM(hexToF64("0x4175F4F80DDD7ECD"), hexToF64("0x4175FD37D057D184"), F1, F2),
    ),
    0x4175e837d93b3cban,
  );
  assert.equal(
    f64Bits(
      ionosphereFreePhaseCycles(
        hexToF64("0x419CD8990A6A993B"),
        hexToF64("0x419682AD3BEA73B9"),
        F1,
        F2,
      ),
    ),
    0x4175e837d93b3cban,
  );
  assert.equal(f64Bits(geometryFree(100.0, 60.0)), 0x4044000000000000n);
  assert.equal(f64Bits(wideLaneWavelength(F1, F2)), 0x3feb94d5e5a6844dn);
  assert.equal(f64Bits(narrowLaneCode(10.0, 12.0, F1, F2)), 0x4025c077975b8fe2n);
  assert.equal(f64Bits(melbourneWubbena(5.0, 3.0, 10.0, 12.0, F1, F2)), 0xc0224ddcdaa6bf58n);
  const wlCycles = hexToF64("0xC0224DDCDAA6BF58") / hexToF64("0x3FEB94D5E5A6844D");
  assert.equal(f64Bits(wideLaneCycles(5.0, 3.0, 10.0, 12.0, F1, F2)), f64Bits(wlCycles));
});

test("linear combination errors are range errors", () => {
  assert.throws(() => gamma(F1, F1), RangeError);
  assert.throws(() => ionosphereFreePhaseCycles(1.0, 2.0, 0.0, F2), RangeError);
  assert.throws(() => phaseMeters(1.0, 0.0), RangeError);
  assert.throws(() => wideLaneWavelength(F1, F1), RangeError);
});

test("cycle slips detect clean and injected arc bits", () => {
  const clean = detectCycleSlips(carrierArc(carrierFixture.rows.slice(0, 4)), undefined);
  assert.deepEqual(
    clean.map((r) => r.slip),
    [false, false, false, false],
  );
  assert.deepEqual(
    clean.map((r) => r.skipped),
    [false, false, false, false],
  );

  const actual = detectCycleSlips(carrierArc(), undefined);
  const expected = carrierFixture.slips;

  assert.equal(actual[4].reasons[0], SlipReason.GeometryFree);
  assert.equal(slipReasonLabel(actual[4].reasons[0]), "geometry_free");
  assert.equal(actual[6].reasons[0], SlipReason.Lli);
  assert.equal(actual.length, expected.length);
  actual.forEach((got, i) => {
    const [slip, reasons, gf, mw, skipped] = expected[i];
    assert.equal(got.slip, slip);
    assert.deepEqual(Array.from(got.reasons, slipReasonLabel), reasons);
    assert.equal(got.gfM === undefined ? null : f64Bits(got.gfM), gf === null ? null : BigInt(gf));
    assert.equal(got.mwM === undefined ? null : f64Bits(got.mwM), mw === null ? null : BigInt(mw));
    assert.equal(got.skipped, skipped);
  });
});

test("carrier-phase arcs accept exact gap epochs", () => {
  const scalar_arc = carrierArc(carrierFixture.rows.slice(0, 4));
  const exact_arc = scalar_arc.map((row, index) => ({
    ...row,
    gapEpoch: new ExactEpoch(BigInt(index), 0n).checkedAddSeconds(1e-19),
  }));
  assert.deepEqual(
    detectCycleSlips(exact_arc, undefined).map((row) => row.slip),
    detectCycleSlips(scalar_arc, undefined).map((row) => row.slip),
  );
  assert.equal(exact_arc[0].gapEpoch.subAttosecondDigits, 1n);
  assert.equal(exact_arc[0].gapEpoch.subAttosecondPlaces, 1);
  assert.equal(exact_arc[0].gapEpoch.wholeSeconds, 0n);
});

test("hatch smoothing matches the rust oracle bits", () => {
  const actual = smoothCode(carrierArc(), undefined, 100);
  const expected = carrierFixture.smooth;
  assert.equal(actual.length, expected.length);
  actual.forEach((got, i) => {
    const [p, window, reset] = expected[i];
    assert.equal(
      got.pSmoothM === undefined ? null : f64Bits(got.pSmoothM),
      p === null ? null : BigInt(p),
    );
    assert.equal(got.window, window);
    assert.equal(got.reset, reset);
  });
});

test("ionosphere-free hatch smoothing matches the rust oracle bits", () => {
  const actual = smoothIonoFreeCode(carrierArc(), undefined, 100);
  const expected = carrierFixture.ionoFree;
  assert.equal(actual.length, expected.length);
  const bitsOrNull = (v, h) =>
    assert.equal(v === undefined ? null : f64Bits(v), h === null ? null : BigInt(h));
  actual.forEach((got, i) => {
    const [p, pIf, lIf, window, reset] = expected[i];
    bitsOrNull(got.pSmoothM, p);
    bitsOrNull(got.pIfM, pIf);
    bitsOrNull(got.lIfM, lIf);
    assert.equal(got.window, window);
    assert.equal(got.reset, reset);
  });
});

test("doppler range-rate conversions match the formula", () => {
  const fL1 = carrierFrequencyHz(GnssSystem.Gps, CarrierBand.L1);
  assert.equal(dopplerToRangeRate(-1250.0, fL1), (1250.0 * C) / fL1);
  assert.equal(rangeRateToDoppler(42.0, fL1), (-42.0 * fL1) / C);
});

test("velocity range-rate solve matches the engine bits", () => {
  const sp3 = loadSp3(fixture("GRG0MGXFIN_20201760000_01D_15M_ORB.SP3"));
  const fL1 = carrierFrequencyHz(GnssSystem.Gps, CarrierBand.L1);
  const observations = VELOCITY.rangeRates.map(([sat, bits]) => ({
    satelliteId: sat,
    value: hexToF64(bits),
    carrierHz: fL1,
  }));
  const receiver = Float64Array.from(VELOCITY.receiverEcefM.map(hexToF64));
  const solution = solveVelocity(
    sp3,
    observations,
    receiver,
    hexToF64(VELOCITY.tRxJ2000S),
    undefined,
  );
  const ref = VELOCITY.rangeRate;

  assert.deepEqual(solution.usedSats, ref.usedSats);
  assert.equal(solution.velocityMS.length, 3);
  assert.equal(solution.stateCovariance.length, 16);
  assert.ok(Array.from(solution.stateCovariance).every(Number.isFinite));
  for (const idx of [0, 5, 10, 15]) assert.ok(solution.stateCovariance[idx] > 0);
  assert.equal(solution.residualsMS.length, observations.length);
  assert.deepEqual(aBits(solution.velocityMS), expectBits(ref.velocityMS));
  assert.deepEqual(aBits(solution.stateCovariance), expectBits(ref.stateCovariance));
  assert.equal(f64Bits(solution.speedMS), BigInt(ref.speedMS));
  assert.equal(f64Bits(solution.clockDriftSS), BigInt(ref.clockDriftSS));
  assert.deepEqual(aBits(solution.residualsMS), expectBits(ref.residualsMS));
  // The synthesized receiver motion is recovered.
  const truth = [12, -7, 3];
  solution.velocityMS.forEach((v, i) => assert.ok(Math.abs(v - truth[i]) < 1e-6));
});

test("velocity doppler solve matches the engine bits", () => {
  const sp3 = loadSp3(fixture("GRG0MGXFIN_20201760000_01D_15M_ORB.SP3"));
  const ref = VELOCITY.doppler;
  const dopplerObs = VELOCITY.rangeRates.map(([sat, bits], idx) => {
    const channel = (idx % 14) - 7;
    const carrier = rinexBandFrequencyHz(GnssSystem.Glonass, "1", channel);
    assert.equal(f64Bits(carrier), BigInt(ref.carriersHz[idx]));
    const value = rangeRateToDoppler(hexToF64(bits), carrier);
    assert.equal(f64Bits(value), BigInt(ref.values[idx]));
    return { satelliteId: sat, value, carrierHz: carrier };
  });
  const receiver = Float64Array.from(VELOCITY.receiverEcefM.map(hexToF64));
  const solution = solveVelocity(sp3, dopplerObs, receiver, hexToF64(VELOCITY.tRxJ2000S), {
    observable: "doppler",
  });

  assert.deepEqual(aBits(solution.velocityMS), expectBits(ref.velocityMS));
  assert.deepEqual(aBits(solution.stateCovariance), expectBits(ref.stateCovariance));
  assert.equal(f64Bits(solution.speedMS), BigInt(ref.speedMS));
  assert.equal(f64Bits(solution.clockDriftSS), BigInt(ref.clockDriftSS));
});

test("ionosphere-free pseudoranges report drop reasons", () => {
  const band1 = [
    { satelliteId: "G01", valueM: 23_000_000.0 },
    { satelliteId: "G01", valueM: 23_000_010.0 },
    { satelliteId: "G02", valueM: 22_000_000.0 },
    { satelliteId: "G03", valueM: 21_000_000.0 },
    { satelliteId: "X01", valueM: 20_000_000.0 },
  ];
  const band2 = [
    { satelliteId: "G01", valueM: 23_000_000.0 },
    { satelliteId: "G02", valueM: 22_000_000.0 },
    { satelliteId: "G04", valueM: 24_000_000.0 },
    { satelliteId: "X01", valueM: 20_000_000.0 },
  ];

  const result = ionosphereFreePseudoranges(band1, band2, undefined);
  assert.deepEqual(result.combinedSats, ["G02"]);
  assert.ok(Math.abs(result.combinedM[0] - 22_000_000.0) < 1e-6);
  assert.deepEqual(result.droppedSats, ["G01", "G03", "G04", "X01"]);
  assert.deepEqual(Array.from(result.droppedReasons), [
    PseudorangeDropReason.DuplicateObservation,
    PseudorangeDropReason.MissingBand2,
    PseudorangeDropReason.MissingBand1,
    PseudorangeDropReason.UnknownSystem,
  ]);
  assert.equal(pseudorangeDropReasonLabel(result.droppedReasons[0]), "duplicate_observation");
});

test("pseudorange override system requires one character", () => {
  assert.throws(
    () =>
      ionosphereFreePseudoranges(
        [{ satelliteId: "G01", valueM: 23_000_000.0 }],
        [{ satelliteId: "G01", valueM: 23_000_000.0 }],
        [{ system: "GPS", band1: "l1", band2: "l2" }],
      ),
    TypeError,
  );
});

test("quality variance and weight vectors match the rust oracle", () => {
  assert.ok(Math.abs(pseudorangeVariance(30.0, undefined) - 0.45) < 1e-15);

  const entries = [
    { satelliteId: "G02", elevationDeg: 15.0 },
    { satelliteId: "G01", elevationDeg: 75.0 },
    { satelliteId: "G03", elevationDeg: 0.0 },
  ];
  const sig = sigmas(entries, undefined);
  const wts = weightVector(entries, undefined);

  assert.deepEqual(sig.satelliteIds, ["G01", "G02"]);
  assert.deepEqual(wts.satelliteIds, sig.satelliteIds);
  assert.equal(sig.values.length, 2);
  assert.equal(wts.values.length, 2);
  assert.ok(sig.values[1] > sig.values[0]);
  assert.ok(wts.values[1] < wts.values[0]);
  for (let i = 0; i < 2; i++) {
    assert.ok(
      Math.abs(wts.values[i] - 1.0 / (sig.values[i] * sig.values[i])) < 1e-15 * wts.values[i],
    );
  }
});

test("quality cn0 model and errors", () => {
  assert.throws(
    () => pseudorangeVariance(30.0, { model: "elevation_cn0" }),
    (error) => error.detail?.kind === "MISSING_CN0",
  );
  assert.throws(
    () => pseudorangeVariance(0.0, undefined),
    (error) => error.detail?.kind === "INVALID_ELEVATION",
  );
  assert.throws(
    () => pseudorangeVariance(30.0, { aM: -1.0 }),
    (error) => error.detail?.kind === "INVALID_PARAMETER",
  );
  assert.equal(pseudorangeVariance(0.0, { bM: 0.0 }), 0.09);
  assert.ok(Number.isFinite(pseudorangeVariance(-5.0, undefined)));

  const weak = pseudorangeVariance(30.0, { model: "elevation_cn0", cn0Dbhz: 30.0 });
  const strong = pseudorangeVariance(30.0, { model: "elevation_cn0", cn0Dbhz: 50.0 });
  assert.ok(strong < weak);
});

test("chi-square inverse CDF delegates typed validation to core", () => {
  // For two degrees of freedom, the CDF is 1 - exp(-x/2), so its median is
  // x = 2 ln(2), which lies strictly between 1 and 2. This analytic interval
  // checks a valid quantile without fitting a decimal tolerance.
  const median = chi2Inv(0.5, 2);
  assert.ok(Number.isFinite(median) && median > 1 && median < 2);
  assert.equal(chi2Inv(0.0, 1), 0);
  for (const p of [-0.1, 1.0, Number.NaN]) {
    assert.throws(
      () => chi2Inv(p, 1),
      (error) => error.detail?.kind === "INVALID_PROBABILITY",
      `p=${p}`,
    );
  }
  for (const dof of [-1, 1.5, 2 ** 32, Number.POSITIVE_INFINITY]) {
    assert.throws(
      () => chi2Inv(0.95, dof),
      (error) => error.detail?.kind === "INVALID_DOF",
      `dof=${dof}`,
    );
  }
});

test("raim weights expose a sorted float64 vector", () => {
  const unit = RaimWeights.unit();
  assert.ok(unit.isUnit);
  assert.deepEqual(unit.satelliteIds, []);
  assert.equal(unit.weights.length, 0);

  const weights = RaimWeights.bySatellite(["G02", "G01"], Float64Array.from([0.25, 4.0]));
  assert.ok(!weights.isUnit);
  assert.deepEqual(weights.satelliteIds, ["G01", "G02"]);
  assert.deepEqual(Array.from(weights.weights), [4.0, 0.25]);

  assert.throws(() => RaimWeights.bySatellite(["G01"], Float64Array.from([1.0, 2.0])), TypeError);
  assert.throws(() => RaimWeights.bySatellite(["G01"], Float64Array.from([0.0])), RangeError);
});

test("signal ca code and replica match the rust oracle", () => {
  const code = caCode(1n);
  assert.ok(code instanceof Int8Array);
  assert.equal(code.length, 1023);
  assert.deepEqual(Array.from(code.slice(0, SIGNAL_PRN1_CHIPS.length)), SIGNAL_PRN1_CHIPS);
  assert.equal(caChip(1n, -1n), code[code.length - 1]);

  const r = replica(5n, {
    sampleRateHz: hf("0x1.f383000000000p+20"),
    numSamples: 64,
    codePhaseChips: hf("0x1.ff00000000000p+8"),
  });
  assert.ok(r instanceof Int8Array);
  assert.deepEqual(Array.from(r), SIGNAL_REPLICA_SAMPLES);

  assert.throws(() => caCode(33n), RangeError);
});

test("signal code correlation helpers match circular core semantics", () => {
  const codeA = Int8Array.from([1, -1, 1]);
  const codeB = Int8Array.from([1, 1, -1]);

  assert.ok(autocorrelation(codeA) instanceof Int32Array);
  assert.deepEqual(Array.from(autocorrelation(codeA)), [3, -1, -1]);
  assert.deepEqual(Array.from(crossCorrelation(codeA, codeB)), [-1, 3, -1]);
  assert.equal(correlationAt(codeA, codeB, 1n), 3);

  assert.throws(() => crossCorrelation(codeA, Int8Array.from([1, -1])), RangeError);
  assert.throws(() => correlationAt(codeA, codeB, 9223372036854775807n), RangeError);
});

test("signal correlate and acquire match the rust oracle bits", () => {
  const prn = 5n;
  const fs = hf("0x1.f383000000000p+20");
  const doppler = hf("0x1.f400000000000p+9");
  const codePhase = hf("0x1.ff00000000000p+8");

  const clean = (n) => {
    const code = Array.from(
      replica(prn, { sampleRateHz: fs, numSamples: n, codePhaseChips: codePhase }),
      Number,
    );
    const w = (2.0 * Math.PI * doppler) / fs;
    const iq = new Float64Array(n * 2);
    for (let k = 0; k < n; k++) {
      const theta = w * k;
      iq[2 * k] = code[k] * Math.cos(theta);
      iq[2 * k + 1] = code[k] * Math.sin(theta);
    }
    return iq;
  };

  const correlation = correlate(clean(64), prn, {
    sampleRateHz: fs,
    dopplerHz: doppler,
    codePhaseChips: codePhase,
  });
  assert.equal(f64Bits(correlation.i), f64Bits(hf("0x1.0000000000000p+6")));
  assert.equal(f64Bits(correlation.q), f64Bits(hf("0x0.0p+0")));
  assert.equal(f64Bits(correlation.power), f64Bits(hf("0x1.0000000000000p+12")));

  const explicit = correlateAgainst(
    clean(64),
    replica(prn, { sampleRateHz: fs, numSamples: 64, codePhaseChips: codePhase }),
    fs,
    doppler,
  );
  assert.equal(f64Bits(explicit.i), f64Bits(hf("0x1.0000000000000p+6")));
  assert.equal(f64Bits(explicit.q), f64Bits(hf("0x0.0p+0")));
  assert.equal(f64Bits(explicit.power), f64Bits(hf("0x1.0000000000000p+12")));

  const acquisition = acquire(clean(2046), prn, { sampleRateHz: fs });
  assert.equal(f64Bits(acquisition.codePhaseChips), f64Bits(codePhase));
  assert.equal(f64Bits(acquisition.dopplerHz), f64Bits(doppler));
  assert.equal(f64Bits(acquisition.peakPower), f64Bits(hf("0x1.ff00200000000p+21")));
  assert.equal(f64Bits(acquisition.peakMetric), f64Bits(acquisition.metric));
  // The metric's golden input signal is built here with JS cos/sin, which
  // differs from NumPy at the ULP level, so this single value is tolerance
  // checked rather than bit-exact.
  assert.ok(Math.abs(acquisition.metric - hexToF64("0x409369E276358FF0")) < 1e-9);
  assert.equal(acquisition.grid.codePhaseBins, 2046);
  assert.equal(f64Bits(acquisition.grid.samplesPerChip), f64Bits(hf("0x1.0p+1")));
  assert.equal(acquisition.grid.dopplerStepHz, 500.0);
  const dopplerBins = [];
  for (let v = -2500.0; v <= 2500.0 + 1e-9; v += 500.0) dopplerBins.push(v);
  assert.deepEqual(Array.from(acquisition.grid.dopplerHz), dopplerBins);

  assert.throws(() => correlate(Float64Array.from([1, 2, 3]), prn), TypeError);
  assert.throws(
    () => correlateAgainst(Float64Array.from([1, 2]), Int8Array.from([]), fs, 0),
    RangeError,
  );
});

test("signal loss helpers match the rust oracle bits", () => {
  const cases = [
    ["0x0.0p+0", "0x1.0624dd2f1a9fcp-10", "0x1.0000000000000p+0", "0x0.0p+0"],
    [
      "0x1.f400000000000p+7",
      "0x1.0624dd2f1a9fcp-10",
      "0x1.9f02f6222c71fp-1",
      "-0x1.d2fe745bc3f62p-1",
    ],
    [
      "0x1.f400000000000p+8",
      "0x1.0624dd2f1a9fcp-9",
      "0x1.f8f7171d21750p-110",
      "-0x1.482ecab293e4ep+8",
    ],
    [
      "0x1.ec00000000000p+6",
      "0x1.0624dd2f1a9fcp-8",
      "0x1.ac58d00563d6dp-2",
      "-0x1.e47c4a524edbdp+1",
    ],
  ];
  for (const [freqErr, intTime, loss, lossDb] of cases) {
    assert.equal(f64Bits(coherentLoss(hf(freqErr), hf(intTime))), f64Bits(hf(loss)));
    assert.equal(f64Bits(coherentLossDb(hf(freqErr), hf(intTime))), f64Bits(hf(lossDb)));
  }
  assert.equal(f64Bits(snrPostDb(40.0, 1.0e-3)), f64Bits(10.0));
});

test("chi2Isf accepts a tail probability directly", () => {
  assert.ok(Math.abs(chi2Isf(0.05, 2) - 5.991464547107982) < 1e-12);
});
