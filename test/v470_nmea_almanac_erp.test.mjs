// Bit-exact verification for 4.7 NMEA, gnss_almanac, and igs_erp APIs.

import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

import * as s from "../pkg-node/sidereon.js";
import { f64Bits, fixtureJson } from "./helpers.mjs";

const f64Hex = (x) => f64Bits(x).toString(16).padStart(16, "0");
const f64HexArray = (arr) => Array.from(arr, f64Hex);
const readFixture = (rel) => readFileSync(new URL(`./fixtures/${rel}`, import.meta.url));
const readFixtureText = (rel) => readFixture(rel).toString("utf8");

// --- 5. NMEA ----------------------------------------------------------------

test("nmea: GNS, HDT, THS, ROT, proprietary passthrough, and writers match engine bits", () => {
  const fx = fixtureJson("v470_goldens.json").nmea;
  const bytes = readFixture("nmea/gpsd_325_excerpt.nmea");

  using parsed = s.parseNmeaMessages(bytes);
  assert.equal(parsed.messageCount, fx.messageCount);
  assert.equal(parsed.diagnostics.skipCount, fx.skipCount);
  const messages = parsed.messages;
  assert.deepEqual(
    messages.map((m) => m.body.kind),
    fx.kinds,
  );

  // First message is GNS with 4-constellation mode indicator "ANNA".
  const firstGns = messages[0].body.body;
  assert.equal(f64Hex(firstGns.latitude.degrees), fx.firstGnsLatDegHex);
  assert.equal(f64Hex(firstGns.longitude.degrees), fx.firstGnsLonDegHex);
  assert.equal(firstGns.modeIndicatorChars, fx.firstGnsModes);
  assert.equal(s.nmeaGnsModeForSystem(firstGns.modeIndicator, s.GnssSystem.Gps), "autonomous");
  assert.equal(s.nmeaGnsModeForSystem(firstGns.modeIndicatorChars, "GLONASS"), "noFix");
  assert.equal(s.nmeaGnsModeForSystem(firstGns.modeIndicatorChars, "BeiDou"), "autonomous");
  assert.equal(s.nmeaGnsModeForSystem(firstGns.modeIndicatorChars, "SBAS"), undefined);

  // Proprietary sentences preserved with talker, manufacturerId, sentenceCode, fields, checksum.
  const psrf = messages.find((m) => m.body.kind === "proprietary").body.body;
  assert.equal(psrf.talker, "PSRFEPE");
  assert.equal(psrf.manufacturerId, "SRF");
  assert.equal(psrf.sentenceCode, "EPE");
  assert.equal(psrf.checksum.kind, "valid");
  assert.equal(psrf.checksum.isPresent, true);

  // Options: disallow proprietary & require checksum.
  using noProp = s.parseNmeaMessagesStr(bytes.toString("utf8"), { allowProprietary: false });
  assert.equal(noProp.messageCount, fx.messageCount - 4);
  assert.equal(noProp.diagnostics.skipCount, 4);
  assert.throws(
    () => s.parseNmeaMessage("$PUBX,00*33\r\n", { allowProprietary: false }),
    (e) => e.name === "NmeaError" && e.detail.kind === "proprietary",
  );
  assert.throws(
    () => s.parseNmeaMessage("$GPHDT,274.07,T\r\n", { requireChecksum: true }),
    (e) => e.name === "NmeaError" && e.detail.kind === "notFramed",
  );
  const checksumless = s.parseNmeaMessage("$PUBX,00\r\n");
  assert.equal(checksumless.message.checksum.kind, "missing");
  assert.equal(checksumless.message.checksum.isPresent, false);

  // All 7 new writers produce engine-exact NMEA sentences and round-trip cleanly.
  const gnsLine = s.nmeaWriteGns({
    talker: "GN",
    modeIndicator: "NNNNNN",
    satellitesUsed: 0,
  });
  assert.equal(gnsLine, fx.writtenGns);
  assert.equal(s.parseNmeaMessage(gnsLine).message.body.body.modeIndicatorChars, "NNNNNN");

  const hdtLine = s.nmeaWriteHdt({ talker: "GP", headingTrueDeg: 274.07 });
  assert.equal(hdtLine, fx.writtenHdt);

  const thsLine = s.nmeaWriteThs({ talker: "GN", headingTrueDeg: 244.28, mode: "autonomous" });
  assert.equal(thsLine, fx.writtenThs);

  const rotLine = s.nmeaWriteRot({ talker: "AP", rateOfTurnDegMin: 0.013, status: "valid" });
  assert.equal(rotLine, fx.writtenRot);

  const vtgLine = s.nmeaWriteVtg({
    talker: "GP",
    courseTrueDeg: 140.88,
    speedKn: 8.04,
    speedKmh: 14.89,
    faaMode: "D",
  });
  assert.equal(vtgLine, fx.writtenVtg);

  const gstLine = s.nmeaWriteGst({
    talker: "GN",
    time: "181141.00",
    rmsRangeResidualM: 46.0,
    latitudeSigmaM: 4.7,
    longitudeSigmaM: 1.9,
    altitudeSigmaM: 5.3,
  });
  assert.equal(gstLine, fx.writtenGst);

  const propValid = s.nmeaWriteProprietary({ talker: "PUBX", fields: ["00"] });
  assert.equal(propValid, fx.writtenPropValid);
  const propMissing = s.nmeaWriteProprietary({ talker: "PUBX", fields: ["00"], checksum: false });
  assert.equal(propMissing, fx.writtenPropMissing);

  // Checksum mismatch and unknown keys refused.
  assert.throws(
    () =>
      s.nmeaWriteProprietary({
        talker: "PUBX",
        fields: ["00"],
        checksum: { kind: "valid", value: 0x00 },
      }),
    (e) => e.name === "NmeaError" && e.detail.kind === "checksumMismatch",
  );
  assert.throws(
    () => s.nmeaWriteHdt({ headingTrueDeg: 400.0 }),
    (e) => e.name === "NmeaError",
  );
  assert.throws(() => s.nmeaWriteHdt({ unknownField: 1 }), TypeError);

  // Legacy parseNmea remains unchanged (ignores GNS/HDT/THS/ROT/proprietary).
  using legacy = s.parseNmea(bytes);
  assert.equal(legacy.sentenceCount, 3); // GST + 2 VTG
});

// --- 6a. gnss_almanac -------------------------------------------------------

test("gnss_almanac: SEM, YUMA, QZSS rollover, health, construction, writing, and alm2pos match engine bits", () => {
  const fx = fixtureJson("v470_goldens.json").gnssAlmanac;
  const ref2026 = { year: 2026, month: 6, day: 1 };
  const query2026 = { year: 2026, month: 6, day: 1, hour: 12, minute: 0, second: 0 };
  const ref2024 = { year: 2024, month: 6, day: 3 };
  const query2024 = { year: 2024, month: 6, day: 3, hour: 12, minute: 0, second: 0 };

  assert.equal(s.semicircleToRad(), 3.1415926535898);
  assert.equal(s.semNominalInclinationSemicircles(), 0.3);
  assert.equal(s.resolveWeekRollover(402, 2421, 1024), 2450);

  using sem = s.GnssAlmanac.parseSem(readFixtureText("gnss_almanac/navcen_2026_w402.al3"), ref2026);
  using yuma = s.GnssAlmanac.parseYuma(
    readFixtureText("gnss_almanac/navcen_2026_w402.alm"),
    ref2026,
  );
  using qzssComb = s.GnssAlmanac.parseYuma(
    readFixtureText("gnss_almanac/qzss_qg2024155.alm"),
    ref2024,
  );

  assert.equal(sem.format, s.AlmanacFormat.Sem);
  assert.equal(sem.length, fx.semCount);
  assert.equal(yuma.format, s.AlmanacFormat.Yuma);
  assert.equal(yuma.length, fx.yumaCount);
  assert.equal(qzssComb.length, fx.qzssCombCount);

  using g01Sem = sem.record("G01");
  assert.equal(g01Sem.week, fx.g01SemWeek);
  assert.equal(g01Sem.isAllSignalsHealthy, true);
  assert.equal(g01Sem.healthStatus, s.AlmanacHealth.Healthy);
  assert.equal(g01Sem.gpsHealth.allOk, true);
  const stSem = g01Sem.satelliteStateAt(query2026);
  assert.deepEqual(f64HexArray(stSem.positionEcefM), fx.g01SemPosHex);
  assert.equal(f64Hex(stSem.clockBiasS), fx.g01SemClockHex);
  assert.equal(f64Hex(stSem.tkS), fx.g01SemTkHex);
  assert.deepEqual(f64HexArray(g01Sem.positionEcefAt(query2026)), fx.g01SemPosHex);

  using g01Yuma = yuma.record("G01");
  const stYuma = g01Yuma.satelliteStateAt(query2026);
  assert.deepEqual(f64HexArray(stYuma.positionEcefM), fx.g01YumaPosHex);
  assert.equal(f64Hex(stYuma.clockBiasS), fx.g01YumaClockHex);

  using j02 = qzssComb.record("J02");
  assert.equal(j02.week, fx.j02Week);
  assert.notEqual(j02.qzssHealth, null);
  const stJ02 = j02.satelliteStateAt(query2024);
  assert.deepEqual(f64HexArray(stJ02.positionEcefM), fx.j02PosHex);
  assert.equal(f64Hex(stJ02.clockBiasS), fx.j02ClockHex);

  // Health decoders, programmatic construction, writing, and round-trip.
  assert.equal(s.decodeGpsAlmanacHealth(0).allOk, true);
  assert.equal(s.decodeGpsAlmanacHealth(63).satelliteAbsent, true);
  assert.equal(s.decodeQzssAlmanacHealth(0).anySignalHealthy, true);

  const yumaOut = yuma.toYuma();
  const semOut = sem.toSem("CURRENT.ALM");
  assert.equal(yumaOut.length, fx.roundYumaLen);
  assert.equal(semOut.length, fx.roundSemLen);

  using customRec = new s.AlmanacRecord("G05", 2421, 147456.0, {
    eccentricity: 0.005,
    inclinationRad: 0.96,
    sqrtAMSqrt: 5153.6,
  });
  using customRecSem = customRec.withSemMetadata(70, 0, 12);
  using customAlm = new s.GnssAlmanac(s.AlmanacFormat.Sem, [customRecSem], "CUSTOM");
  assert.equal(customAlm.title, "CUSTOM");
  assert.equal(customAlm.length, 1);
  assert.ok(customAlm.toSem("CUSTOM").includes("CUSTOM"));

  assert.throws(() => sem.recordAt(999), RangeError);
  assert.throws(
    () => s.GnssAlmanac.parseYuma("", ref2026),
    (e) => e.name === "AlmanacError" && e.detail.kind === "EMPTY_INPUT",
  );
});

// --- 6b. igs_erp ------------------------------------------------------------

test("igs_erp: parsing, zonal tides, RTKLIB eval, and provider conversions match engine bits", () => {
  const fx = fixtureJson("v470_goldens.json").igsErp;

  assert.equal(s.ut1rTermCount(), 41);
  assert.equal(s.ut1sTermCount(), 62);
  assert.equal(s.erpUt1ConventionIsTaiReferenced(s.ErpUt1Convention.Ut1MinusTai), true);
  assert.equal(s.erpUt1ConventionHasZonalTidesRemoved(s.ErpUt1Convention.Ut1rMinusUtc), true);
  assert.equal(
    s.erpUt1ConventionFull(s.ErpUt1Convention.Ut1rMinusUtc),
    s.ErpUt1Convention.Ut1MinusUtc,
  );

  // Zonal-tide fundamental arguments and Table 8.1 corrections.
  assert.deepEqual(f64HexArray(s.lunisolarFundamentalArguments(fx.tJc)), fx.fargsHex);
  const ut1r = s.zonalTideUt1rCorrection(fx.tJc);
  assert.deepEqual([f64Hex(ut1r.dut1S), f64Hex(ut1r.dlodSD), f64Hex(ut1r.domegaRadS)], fx.ut1rHex);
  const ut1s = s.zonalTideUt1sCorrection(fx.tJc);
  assert.deepEqual([f64Hex(ut1s.dut1S), f64Hex(ut1s.dlodSD), f64Hex(ut1s.domegaRadS)], fx.ut1sHex);

  // Parse CODE (UT1-UTC + correlations + nutation), GFZ (spaced UT1 -TAI), regularized (UT1R-UTC/LODR).
  using cod = s.IgsErpFile.parse(readFixtureText("igs_erp/COD0OPSFIN_20240350000_01D_01D_ERP.ERP"));
  using gfz = s.IgsErpFile.parse(readFixtureText("igs_erp/GFZ0OPSFIN_20240350000_07D_01D_ERP.ERP"));
  using regularized = s.IgsErpFile.parse(readFixtureText("igs_erp/made_up_ut1r_10007.erp"));

  assert.equal(cod.length, fx.codRecords);
  assert.equal(cod.hasZonalTidesRemoved, false);
  assert.equal(gfz.header.ut1Convention, s.ErpUt1Convention.Ut1MinusTai);
  assert.equal(regularized.header.ut1Convention, s.ErpUt1Convention.Ut1rMinusUtc);
  assert.equal(regularized.header.lodConvention, s.ErpLodConvention.LodR);
  assert.equal(regularized.hasZonalTidesRemoved, true);

  const codVal = cod.evaluateAtUtcMjd(60344.25);
  assert.deepEqual(
    [
      f64Hex(codVal.xpRad),
      f64Hex(codVal.ypRad),
      f64Hex(codVal.ut1MinusUtcS),
      f64Hex(codVal.ut1MinusTaiS),
      f64Hex(codVal.lodSD),
    ],
    fx.codEvalHex,
  );

  const gfzVal = gfz.evaluateAtUtcMjd(60345.0);
  assert.deepEqual(
    [
      f64Hex(gfzVal.xpRad),
      f64Hex(gfzVal.ypRad),
      f64Hex(gfzVal.ut1MinusUtcS),
      f64Hex(gfzVal.ut1MinusTaiS),
      f64Hex(gfzVal.lodSD),
    ],
    fx.gfzEvalHex,
  );

  // Regularized UT1R refused by default; restored cleanly under RestoreIers2010 or restoreZonalTides().
  assert.throws(
    () => regularized.evaluateAtUtcMjd(51246.0),
    (e) => e.name === "ErpError" && e.detail.kind === "ZONAL_TIDES_REMOVED",
  );
  const regularizedVal = regularized.evaluateAtUtcMjd(51246.0, {
    zonalTidePolicy: s.ErpZonalTidePolicy.RestoreIers2010,
  });
  assert.equal(regularizedVal.zonalTidesRestored, true);
  assert.deepEqual(
    [
      f64Hex(regularizedVal.xpRad),
      f64Hex(regularizedVal.ypRad),
      f64Hex(regularizedVal.ut1MinusUtcS),
      f64Hex(regularizedVal.lodSD),
    ],
    fx.ut1rRestoredHex,
  );
  using restored = regularized.restoreZonalTides();
  assert.equal(restored.hasZonalTidesRemoved, false);
  const restoredVal = restored.evaluateAtUtcMjd(51246.0);
  assert.equal(f64Hex(restoredVal.ut1MinusUtcS), fx.ut1rRestoredHex[2]);

  // Strict out-of-coverage refusal vs ExtrapolateRtklib.
  assert.throws(
    () => cod.evaluateAtUtcMjd(60347.0),
    (e) => e.name === "ErpError" && e.detail.kind === "OUT_OF_COVERAGE",
  );
  const codeExtrap = cod.evaluateAtUtcMjd(60347.0, {
    outOfRangePolicy: s.ErpOutOfRangePolicy.ExtrapolateRtklib,
  });
  assert.equal(codeExtrap.extrapolated, true);
  assert.equal(f64Hex(codeExtrap.ut1MinusUtcS), fx.codeExtrapUt1Hex);

  // Conversions into Iers2010EopSample, Iers2010EarthOrientationProvider, and PolarMotionSample.
  // This product states no celestial pole offsets: they stay missing, and a
  // frame transformation refuses them.
  for (const pole of [undefined, null, "keep"]) {
    const kept = cod.toIers2010EopSamples(undefined, pole);
    assert.equal(kept.length, fx.codIersSampleCount);
    assert.equal(kept[0].dxArcsec, undefined);
    assert.equal(kept[0].dyArcsec, undefined);
    for (const sample of kept) sample.free();
    using missing = cod.toIers2010Provider(undefined, pole);
    assert.throws(() => missing.orientationAtUtcMjd(60344, 0.0), /dx_arcsec, dy_arcsec: missing/);
  }
  const samples = cod.toIers2010EopSamples(undefined, "zero");
  assert.equal(samples.length, fx.codIersSampleCount);
  assert.equal(samples[0].mjdUtc, fx.codIersFirstMjd);
  assert.equal(f64Hex(samples[0].ut1MinusUtcS), fx.codIersFirstUt1Hex);
  for (const sample of samples) sample.free();

  using provider = cod.toIers2010Provider(undefined, "zero");
  using orient = provider.orientationAtUtcMjd(60344, 0.0);
  assert.equal(orient.gcrfToItrfMatrix().length, 9);

  const pmSamples = cod.toPolarMotionSamples();
  assert.equal(pmSamples.length, fx.codPolarMotionCount);
  assert.equal(f64Hex(pmSamples[0].xpRad), fx.codPolarMotionFirstXpHex);
  for (const pm of pmSamples) pm.free();

  // The daily export fills up to 37 days between two records.
  const codText = readFixtureText("igs_erp/COD0OPSFIN_20240350000_01D_01D_ERP.ERP");
  const last = codText.trimEnd().split("\n").at(-1);
  const spaced = (days) =>
    s.IgsErpFile.parse(
      codText.replace(
        last,
        last.replace(/\d+\.\d+/, (mjd) => (Number(mjd) + days).toFixed(2)),
      ),
    );
  const day = cod.recordAt(cod.length - 1).mjdUtc - cod.recordAt(cod.length - 2).mjdUtc;
  using month = spaced(37 - day);
  for (const sample of month.toIers2010EopSamples(undefined, "zero")) sample.free();
  using gap = spaced(38 - day);
  for (const convert of [
    () => gap.toIers2010EopSamples(undefined, "zero"),
    () => gap.toIers2010Provider(undefined, "zero"),
  ]) {
    assert.throws(convert, (e) => e.name === "ErpError" && e.detail.kind === "INVALID_INPUT");
  }

  assert.throws(() => cod.recordAt(999), RangeError);
  assert.throws(
    () => s.IgsErpFile.parse(""),
    (e) => e.name === "ErpError" && e.detail.kind === "EMPTY_INPUT",
  );
});
