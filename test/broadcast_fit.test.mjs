import { test } from "node:test";
import assert from "node:assert/strict";

import {
  BroadcastFitMessage,
  GPS_CNAV_A_REF_M,
  GPS_CNAV_OMEGA_DOT_REF_SEMICIRCLES_S,
  GnssWeekTow,
  NavMessage,
  PreciseEphemerisInterpolant,
  TimeScale,
  broadcastFitMessageNavMessage,
  broadcastFitMessageNominalFitIntervalS,
  broadcastFitMessageReferenceTimeStepS,
  broadcastFitOptionsForMessage,
  broadcastRecordFitAccuracy,
  fitBroadcastEphemeris,
  loadRinexNav,
  loadSp3,
  preciseEphemerisSamplesFromSamples,
  quantizeBroadcastRecord,
  sp3PreciseEphemerisSamples,
} from "../pkg-node/sidereon.js";
import { f64Bits, fixture, fixtureJson } from "./helpers.mjs";

const goldens = fixtureJson("v460_goldens.json");

function eqBits(actual, expectedHex, label) {
  assert.equal(f64Bits(actual), BigInt(expectedHex), label);
}

function assertAccuracyMatches(actual, expected, label) {
  eqBits(actual.positionMaxM, expected.positionMaxM, `${label}.positionMaxM`);
  eqBits(actual.positionRmsM, expected.positionRmsM, `${label}.positionRmsM`);
  eqBits(actual.orbitUreMaxM, expected.orbitUreMaxM, `${label}.orbitUreMaxM`);
  eqBits(actual.orbitUreRmsM, expected.orbitUreRmsM, `${label}.orbitUreRmsM`);
  eqBits(actual.clockMaxM, expected.clockMaxM, `${label}.clockMaxM`);
  eqBits(actual.clockRmsM, expected.clockRmsM, `${label}.clockRmsM`);
  eqBits(actual.ureMaxM, expected.ureMaxM, `${label}.ureMaxM`);
  eqBits(actual.ureRmsM, expected.ureRmsM, `${label}.ureRmsM`);
}

function assertRecordMatches(record, expected, label) {
  assert.equal(record.satellite, expected.satellite, `${label}.satellite`);
  assert.equal(record.week, expected.week, `${label}.week`);
  using el = record.elements;
  using clk = record.clock;
  eqBits(el.toeSow, expected.toeSow, `${label}.toeSow`);
  eqBits(el.sqrtA, expected.sqrtA, `${label}.sqrtA`);
  eqBits(el.e, expected.e, `${label}.e`);
  eqBits(el.m0, expected.m0, `${label}.m0`);
  eqBits(el.deltaN, expected.deltaN, `${label}.deltaN`);
  eqBits(el.omega0, expected.omega0, `${label}.omega0`);
  eqBits(el.i0, expected.i0, `${label}.i0`);
  eqBits(el.omega, expected.omega, `${label}.omega`);
  eqBits(el.omegaDot, expected.omegaDot, `${label}.omegaDot`);
  eqBits(el.idot, expected.idot, `${label}.idot`);
  eqBits(el.cuc, expected.cuc, `${label}.cuc`);
  eqBits(el.cus, expected.cus, `${label}.cus`);
  eqBits(el.crc, expected.crc, `${label}.crc`);
  eqBits(el.crs, expected.crs, `${label}.crs`);
  eqBits(el.cic, expected.cic, `${label}.cic`);
  eqBits(el.cis, expected.cis, `${label}.cis`);
  eqBits(clk.af0, expected.af0, `${label}.af0`);
  eqBits(clk.af1, expected.af1, `${label}.af1`);
  eqBits(clk.af2, expected.af2, `${label}.af2`);
  eqBits(clk.tocSow, expected.tocSow, `${label}.tocSow`);
  using cnav = record.cnav;
  if (expected.adotMS === null) {
    assert.equal(cnav, undefined, `${label}.cnav`);
  } else {
    assert.notEqual(cnav, undefined, `${label}.cnav`);
    eqBits(cnav.adotMS, expected.adotMS, `${label}.adotMS`);
    eqBits(cnav.deltaN0DotRadS2, expected.deltaN0DotRadS2, `${label}.deltaN0DotRadS2`);
  }
}

function assertFitMatches(fit, expected, label) {
  assert.equal(fit.sampleCount, expected.sampleCount, `${label}.sampleCount`);
  assert.equal(fit.status, expected.status, `${label}.status`);
  assert.equal(fit.nfev, expected.nfev, `${label}.nfev`);
  assert.equal(fit.njev, expected.njev, `${label}.njev`);
  eqBits(fit.cost, expected.cost, `${label}.cost`);
  eqBits(fit.optimality, expected.optimality, `${label}.optimality`);

  using flt = fit.float;
  using fltRec = flt.record;
  assertRecordMatches(fltRec, expected.float.record, `${label}.float.record`);
  assertAccuracyMatches(flt.accuracy, expected.float.accuracy, `${label}.float.accuracy`);

  using qnt = fit.quantized;
  using qntRec = qnt.record;
  assertRecordMatches(qntRec, expected.quantized.record, `${label}.quantized.record`);
  assertAccuracyMatches(qnt.accuracy, expected.quantized.accuracy, `${label}.quantized.accuracy`);
}

test("broadcast_fit constants and message helpers match engine bit-for-bit", () => {
  const ref = goldens.broadcastFit.constants;
  eqBits(GPS_CNAV_A_REF_M(), ref.GPS_CNAV_A_REF_M, "GPS_CNAV_A_REF_M");
  eqBits(
    GPS_CNAV_OMEGA_DOT_REF_SEMICIRCLES_S(),
    ref.GPS_CNAV_OMEGA_DOT_REF_SEMICIRCLES_S,
    "GPS_CNAV_OMEGA_DOT_REF_SEMICIRCLES_S",
  );
  eqBits(
    broadcastFitMessageNominalFitIntervalS(BroadcastFitMessage.GpsLnav),
    ref.lnavNominalFitIntervalS,
    "lnavNominalFitIntervalS",
  );
  eqBits(
    broadcastFitMessageNominalFitIntervalS(BroadcastFitMessage.GpsCnav),
    ref.cnavNominalFitIntervalS,
    "cnavNominalFitIntervalS",
  );
  eqBits(
    broadcastFitMessageReferenceTimeStepS(BroadcastFitMessage.GpsLnav),
    ref.lnavReferenceTimeStepS,
    "lnavReferenceTimeStepS",
  );
  eqBits(
    broadcastFitMessageReferenceTimeStepS(BroadcastFitMessage.GpsCnav),
    ref.cnavReferenceTimeStepS,
    "cnavReferenceTimeStepS",
  );
  assert.equal(broadcastFitMessageNavMessage(BroadcastFitMessage.GpsLnav), NavMessage.GpsLnav);
  assert.equal(broadcastFitMessageNavMessage(BroadcastFitMessage.GpsCnav), NavMessage.GpsCnav);

  const lnavOpts = broadcastFitOptionsForMessage(BroadcastFitMessage.GpsLnav);
  assert.equal(lnavOpts.message, BroadcastFitMessage.GpsLnav);
  assert.equal(lnavOpts.fitIntervalS, 14400);
  const cnavOpts = broadcastFitOptionsForMessage(BroadcastFitMessage.GpsCnav);
  assert.equal(cnavOpts.message, BroadcastFitMessage.GpsCnav);
  assert.equal(cnavOpts.fitIntervalS, 10800);
});

test("fitBroadcastEphemeris, broadcastRecordFitAccuracy, and quantizeBroadcastRecord match engine bit-for-bit", () => {
  const ref = goldens.broadcastFit;
  using sp3 = loadSp3(fixture("sp3/IGS0OPSULT_20261791200_02D_15M_ORB_G01_G03_2130_0530.SP3"));
  using nav = loadRinexNav(fixture("nav/BRD400DLR_S_20261800000_01H_MN_trim.rnx"));
  const records = nav.records;
  try {
    const g01Lnav = records.find((r) => r.satellite === "G01" && r.message === NavMessage.GpsLnav);
    const g01Cnav = records.find((r) => r.satellite === "G01" && r.message === NavMessage.GpsCnav);
    const j02Lnav = records.find((r) => r.satellite === "J02" && r.message === NavMessage.QzssLnav);
    assert.ok(g01Lnav && g01Cnav && j02Lnav);

    using lnavToe = g01Lnav.toe;
    using cnavToe = g01Cnav.toe;

    using fitLnav = fitBroadcastEphemeris(
      sp3,
      "G01",
      lnavToe,
      broadcastFitOptionsForMessage(BroadcastFitMessage.GpsLnav),
    );
    assertFitMatches(fitLnav, ref.g01LnavFit, "g01LnavFit");

    // Also test passing an explicit EphemerisSource handle and string message selector.
    using ephSource = sp3.asEphemerisSource();
    using fitCnav = fitBroadcastEphemeris(ephSource, "G01", cnavToe, { message: "gpsCnav" });
    assertFitMatches(fitCnav, ref.g01CnavFit, "g01CnavFit");

    assertAccuracyMatches(
      broadcastRecordFitAccuracy(sp3, g01Lnav),
      ref.g01LnavTxAccuracy,
      "g01LnavTxAccuracy",
    );
    assertAccuracyMatches(
      broadcastRecordFitAccuracy(sp3, g01Cnav, { message: BroadcastFitMessage.GpsCnav }),
      ref.g01CnavTxAccuracy,
      "g01CnavTxAccuracy",
    );

    using qLnav = quantizeBroadcastRecord(g01Lnav);
    using qCnav = quantizeBroadcastRecord(g01Cnav);
    assertRecordMatches(qLnav, ref.g01LnavQuantized, "g01LnavQuantized");
    assertRecordMatches(qCnav, ref.g01CnavQuantized, "g01CnavQuantized");

    // Typed error assertions: NotGps, ReferenceTimeNotRepresentable, DidNotConverge with attached result, UnsupportedRecord.
    assert.throws(
      () => fitBroadcastEphemeris(sp3, "J02", lnavToe),
      (err) => err.name === "BroadcastFitError" && err.detail.kind === "NOT_GPS",
    );
    using badToe = new GnssWeekTow(TimeScale.Gpst, lnavToe.week, lnavToe.towS + 1.0);
    assert.throws(
      () => fitBroadcastEphemeris(sp3, "G01", badToe),
      (err) =>
        err.name === "BroadcastFitError" && err.detail.kind === "REFERENCE_TIME_NOT_REPRESENTABLE",
    );
    assert.throws(
      () => fitBroadcastEphemeris(sp3, "G01", lnavToe, { maxNfev: 1 }),
      (err) => {
        if (err.name !== "BroadcastFitError" || err.detail.kind !== "DID_NOT_CONVERGE") {
          return false;
        }
        using partial = err.result;
        return partial !== undefined && partial.status === 0 && partial.sampleCount === 49;
      },
    );
    assert.throws(
      () => quantizeBroadcastRecord(j02Lnav),
      (err) => err.name === "BroadcastQuantizeError" && err.detail.kind === "UNSUPPORTED_RECORD",
    );
  } finally {
    for (const r of records) r.free();
  }

  // Polymorphic source check on 2020 CODE SP3 via PreciseEphemerisInterpolant.
  using sp32020 = loadSp3(fixture("sp3/COD0MGXFIN_20201770000_01D_05M_ORB.SP3"));
  using samples2020 = preciseEphemerisSamplesFromSamples(sp3PreciseEphemerisSamples(sp32020));
  using interp2020 = PreciseEphemerisInterpolant.fromPreciseEphemerisSamples(samples2020);
  using toe2020 = new GnssWeekTow(TimeScale.Gpst, 2111, 345_600.0 + 14_400.0);
  using fit2020 = fitBroadcastEphemeris(interp2020, "G01", toe2020);
  assertFitMatches(fit2020, ref.code2020G01LnavFit, "code2020G01LnavFit");
});
