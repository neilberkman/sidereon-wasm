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

function assertBits(actual, expectedHex, label) {
  assert.equal(f64Hex(actual), expectedHex, `${label}: got ${actual} (${f64Hex(actual)})`);
}

function assertBitsArray(actual, expectedHexes, label) {
  assert.equal(actual.length, expectedHexes.length, `${label}: length mismatch`);
  for (let i = 0; i < expectedHexes.length; i += 1) {
    assertBits(actual[i], expectedHexes[i], `${label}[${i}]`);
  }
}

test("eop: finals2000A, finals IAU 1980, C04 20/14, and leap-second parsers match engine bits", () => {
  const fx = fixtureJson("v470_goldens.json").eopData;

  using finalsAll = s.parseFinals2000a(readFixtureBytes("eop/finals2000A_all_excerpt.txt"));
  using finalsDaily = s.parseFinals2000a(readFixtureBytes("eop/finals2000A_daily_excerpt.txt"));
  using finals1980 = s.parseFinalsIau1980(readFixtureBytes("eop/finals_iau1980_excerpt.txt"));
  using c0420 = s.parseEop20C04(readFixtureBytes("eop/eopc04_20_excerpt.txt"));
  using c0414Iau2000 = s.parseEop14C04(readFixtureBytes("eop/eopc04_14_iau2000_excerpt.txt"));
  using c0414Iau1980 = s.parseEop14C04(readFixtureBytes("eop/eopc04_14_iau1980_excerpt.txt"));
  using leapsIers = s.parseLeapSecondsList(readFixtureBytes("eop/iers_leap-seconds.list"));
  using leapsExpired = s.parseLeapSecondsList(
    readFixtureBytes("eop/nist_leap-seconds_expired.list"),
  );
  using leapsDat = s.parseIersLeapSecondDat(readFixtureBytes("eop/Leap_Second.dat"));
  using leapsTaiUtc = s.parseTaiUtcDat(readFixtureBytes("eop/tai-utc.dat"));

  assert.equal(finalsAll.convention, s.CelestialPoleConvention.Iau2000A);
  assert.equal(s.celestialPoleConventionLabel(finalsAll.convention), "iau2000A");
  assert.equal(finals1980.convention, s.CelestialPoleConvention.Iau1980);
  assert.equal(finalsAll.length, fx.finalsAllRows);
  assert.equal(finalsDaily.length, fx.finalsDailyRows);
  assert.equal(finals1980.length, fx.finals1980Rows);
  assert.equal(finalsAll.firstPredictedMjd, fx.finalsAllFirstPredMjd);
  assert.equal(finalsAll.lastBulletinBMjd, fx.finalsAllLastBulBMjd);

  const row0 = finalsAll.rowAt(0);
  assert.equal(row0.mjdUtc, 57751);
  assert.equal(row0.pmFlagA, s.EopFlag.Final);
  assert.equal(s.eopFlagLabel(s.EopFlag.Final), "final");
  assert.equal(s.eopFlagLabel(s.EopFlag.Predicted), "predicted");

  const resolvedBulB = finalsAll.resolvedUt1UtcSAt(0, true);
  assert.equal(resolvedBulB.source, s.FinalsValueSource.BulletinB);
  assert.equal(s.finalsValueSourceLabel(resolvedBulB.source), "bulletinB");
  const resolvedBulA = finalsAll.resolvedUt1UtcSAt(0, false);
  assert.equal(resolvedBulA.source, s.FinalsValueSource.BulletinAFinal);
  assert.ok(finalsAll.resolvedPolarMotionArcsecAt(0, true) !== null);
  assert.ok(finalsAll.resolvedCelestialPoleIau2000aMasAt(0, true) !== null);
  assert.ok(finals1980.resolvedCelestialPoleIau1980MasAt(0, true) !== null);

  assert.equal(c0420.series, s.C04Series.Eop20C04);
  assert.equal(s.c04SeriesLabel(c0420.series), "eop20C04");
  assert.equal(c0414Iau2000.series, s.C04Series.Eop14C04);
  assert.equal(c0414Iau1980.convention, s.CelestialPoleConvention.Iau1980);
  assert.equal(c0420.length, fx.c0420Rows);
  assert.equal(c0414Iau2000.length, fx.c0414Iau2000Rows);
  assert.equal(c0414Iau1980.length, fx.c0414Iau1980Rows);
  assert.equal(c0420.rowAt(0).mjdUtc, 37665);

  assert.equal(leapsIers.format, s.LeapSecondFileFormat.LeapSecondsList);
  assert.equal(s.leapSecondFileFormatLabel(leapsIers.format), "leapSecondsList");
  assert.equal(leapsDat.format, s.LeapSecondFileFormat.IersLeapSecondDat);
  assert.equal(leapsTaiUtc.format, s.LeapSecondFileFormat.UsnoTaiUtcDat);
  assert.equal(leapsIers.length, fx.leapsIersCount);
  assert.equal(leapsIers.expiresMjd, fx.leapsIersExpiresMjd);
  assert.deepEqual(Array.from(leapsIers.sha1Digest), fx.leapsIersSha1);
  assert.equal(leapsExpired.expiresMjd, fx.leapsExpiredMjd);
  assert.equal(leapsExpired.isExpiredAtMjd(61000), true);
  assert.equal(leapsExpired.expirationStatusAtMjd(61000).kind, "expired");
  assert.equal(leapsIers.expirationStatusAtMjd(57754).kind, "valid");
  assert.equal(leapsTaiUtc.expirationStatusAtMjd(57754).kind, "unspecified");
  assert.equal(leapsDat.length, fx.leapsDatCount);
  assert.equal(leapsTaiUtc.length, fx.leapsTaiUtcCount);
  assertBits(leapsTaiUtc.taiMinusUtcAtMjd(38761.5), fx.tai1965Hex, "tai-utc 1965");

  // SHA-1 tampering must throw EopFileError with CHECKSUM_MISMATCH
  const tampered = new TextDecoder().decode(readFixtureBytes("eop/iers_leap-seconds.list"));
  const badBytes = new TextEncoder().encode(
    tampered.replace(/(#h\s+)([0-9a-fA-F])/, (_, pfx, ch) => `${pfx}${ch === "0" ? "1" : "0"}`),
  );
  assert.throws(
    () => s.parseLeapSecondsList(badBytes),
    (err) => err.name === "EopFileError" && err.detail?.kind === "CHECKSUM_MISMATCH",
  );

  // Unknown option key and out-of-range row index must throw
  assert.throws(() => finalsAll.rowAt(99999), RangeError);
  assert.throws(() => finalsAll.toUt1Entries({ unknownOpt: true }), TypeError);
  // IAU 1980 table refuses IERS 2010 conversion
  assert.throws(
    () => finals1980.toIers2010Samples(),
    (err) => err.name === "EopFileError" && err.detail?.kind === "CONVERSION",
  );
});

test("eop: loaded TimeTables drive TimeScales, Instant, and frame transforms bit-for-bit", () => {
  const fx = fixtureJson("v470_goldens.json").eopData;
  using finalsAll = s.parseFinals2000a(readFixtureBytes("eop/finals2000A_all_excerpt.txt"));
  using leapsIers = s.parseLeapSecondsList(readFixtureBytes("eop/iers_leap-seconds.list"));
  using tables = s.TimeTables.fromFinalsAndLeaps(finalsAll, leapsIers);
  using tablesManual = new s.TimeTables(leapsIers, finalsAll.toUt1Entries());
  assert.equal(tables.equals(tablesManual), true);
  assert.ok(tables.ut1Coverage.entries > 0);
  assert.ok(tables.leapSecondTable.entries > 0);

  using embedded = s.TimeTables.embedded();
  assert.ok(embedded.leapSeconds.length >= 28);

  using tsUtc = s.TimeScales.fromUtcWithTables(2026, 12, 16, 12, 0, 0, tables);
  assertBits(tsUtc.jdWhole, fx.tsUtc2026Hex[0], "tsUtc.jdWhole");
  assertBits(tsUtc.ttFraction, fx.tsUtc2026Hex[1], "tsUtc.ttFraction");
  assertBits(tsUtc.ut1Fraction, fx.tsUtc2026Hex[2], "tsUtc.ut1Fraction");
  assertBits(tsUtc.tdbFraction, fx.tsUtc2026Hex[3], "tsUtc.tdbFraction");
  assert.equal(tsUtc.ut1Degraded, undefined);

  // Instant.timeScalesWithTables matches exact same bits
  using inst = s.Instant.fromUtc(2026, 12, 16, 12, 0, 0);
  using tsFromInst = inst.timeScalesWithTables(tables);
  assert.equal(tsFromInst.equals(tsUtc), true);

  using tsGpst = s.TimeScales.fromScaleWithTables(
    s.TimeScale.Gpst,
    2026,
    12,
    16,
    12,
    0,
    18.0,
    tables,
  );
  assertBits(tsGpst.ut1Fraction, fx.tsGpst2026Ut1Hex, "tsGpst.ut1Fraction");

  // Strict refuses out-of-coverage 2010 date; permissive accepts and marks degraded
  assert.throws(
    () => s.TimeScales.fromUtcWithTables(2010, 1, 1, 0, 0, 0, tables),
    (err) => err.name === "CoverageError" && err.detail?.kind === "OUTSIDE_COVERAGE",
  );
  using tsPerm = s.TimeScales.fromUtcWithTables(2010, 1, 1, 0, 0, 0, tables, "permissive");
  assertBits(tsPerm.ut1Fraction, fx.tsPerm2010Ut1Hex, "tsPerm.ut1Fraction");
  assert.equal(tsPerm.ut1Degraded, "beforeCoverage");

  assertBits(tsUtc.gmstRadians(), fx.gmst2026Hex, "gmst");
  assertBits(tsUtc.gastRadians(), fx.gast2026Hex, "gast");

  const gcrsPos = new Float64Array([6878.137, 1234.5, -2345.678]);
  const temeVel = new Float64Array([-1.2, 7.1, 2.3]);
  const itrsSingle = tsUtc.gcrsToItrs(gcrsPos, true);
  assertBitsArray(itrsSingle, fx.itrs2026Hex, "tsUtc.gcrsToItrs");
  assertBitsArray(tsUtc.itrsToGcrs(itrsSingle), fx.gcrsBack2026Hex, "tsUtc.itrsToGcrs");
  using temeSingle = tsUtc.temeToGcrs(gcrsPos, temeVel, true);
  assertBitsArray(temeSingle.positionKm, fx.temePos2026Hex, "tsUtc.temeToGcrs pos");
  assertBitsArray(temeSingle.velocityKmS, fx.temeVel2026Hex, "tsUtc.temeToGcrs vel");

  // Batch transforms with loaded TimeTables
  const epochs = new BigInt64Array([inst.unixMicros]);
  const itrsBatch = s.gcrsToItrsWithTables(gcrsPos, epochs, tables, true);
  assert.equal(itrsBatch.ut1Degraded, null);
  assertBitsArray(itrsBatch.value, fx.itrs2026Hex, "gcrsToItrsWithTables");
  const gcrsBatch = s.itrsToGcrsWithTables(itrsBatch.value, epochs, tables);
  assert.equal(gcrsBatch.ut1Degraded, null);
  assertBitsArray(gcrsBatch.value, fx.gcrsBack2026Hex, "itrsToGcrsWithTables");
  const temeBatch = s.temeToGcrsWithTables(gcrsPos, temeVel, epochs, tables, true);
  assert.equal(temeBatch.ut1Degraded, null);
  using temeStates = temeBatch.value;
  assertBitsArray(temeStates.positionKm, fx.temePos2026Hex, "temeToGcrsWithTables pos");
  assertBitsArray(temeStates.velocityKmS, fx.temeVel2026Hex, "temeToGcrsWithTables vel");
  const velocities = (...compat) =>
    Array.from(
      s.temeToGcrsWithTables(gcrsPos, temeVel, epochs, tables, ...compat).value.velocityKmS,
    );
  assert.deepEqual(velocities(), velocities(false));
  assert.notDeepEqual(velocities(), velocities(true));
});

test("eop: Iau2006Rotation leap-second interpolation, IERS 2010 and PolarMotion providers, and data catalog", () => {
  const fx = fixtureJson("v470_goldens.json").eopData;
  using finalsAll = s.parseFinals2000a(readFixtureBytes("eop/finals2000A_all_excerpt.txt"));
  using c0420 = s.parseEop20C04(readFixtureBytes("eop/eopc04_20_excerpt.txt"));
  using leapsIers = s.parseLeapSecondsList(readFixtureBytes("eop/iers_leap-seconds.list"));

  const [beforeLs, afterLs] = finalsAll.bracketIers2010Samples(57753);
  try {
    const utcLs = new Float64Array([2400000.5, 57753.75]);
    const interp = s.Iau2006Rotation.interpolateEopUtcWithLeapSeconds(
      utcLs,
      beforeLs,
      afterLs,
      leapsIers,
    );
    assertBits(interp.ut1MinusUtcS, fx.interpLsHex[0], "interp.ut1MinusUtcS");
    assertBits(interp.xpRad, fx.interpLsHex[1], "interp.xpRad");
    assertBits(interp.ypRad, fx.interpLsHex[2], "interp.ypRad");

    const interpDefault = s.Iau2006Rotation.interpolateEopUtc(utcLs, beforeLs, afterLs);
    assertBits(interpDefault.ut1MinusUtcS, fx.interpLsHex[0], "interpDefault.ut1MinusUtcS");

    using rotLs = s.Iau2006Rotation.fromUtcWithLeapSeconds(utcLs, beforeLs, afterLs, leapsIers);
    assertBitsArray(rotLs.gcrsToCirsMatrix(), fx.rotLsGcrsToCirsHex, "rotLs gcrsToCirs");
    assertBitsArray(rotLs.cirsToItrsMatrix(), fx.rotLsCirsToItrsHex, "rotLs cirsToItrs");
  } finally {
    beforeLs.free();
    afterLs.free();
  }

  using finalsProv = finalsAll.toIers2010ProviderWithLeapSeconds(leapsIers, {
    includePredictions: true,
    missingLod: s.MissingFieldPolicy.Zero,
    missingCelestialPole: "zero",
  });
  using orientIers = finalsProv.orientationAtTdbSeconds(fx.tdb2017);
  assertBitsArray(orientIers.iers2010Quaternion(), fx.orientIersQuatHex, "finalsProv quat");

  // Also test Iers2010EarthOrientationProvider.newWithLeapSeconds directly
  const manualSamples = finalsAll.toIers2010Samples({
    includePredictions: true,
    missingLod: "zero",
    missingCelestialPole: "zero",
  });
  using manualProv = s.Iers2010EarthOrientationProvider.newWithLeapSeconds(
    manualSamples,
    leapsIers,
  );
  assert.equal(manualProv.equals(finalsProv), true);

  using c04Prov = c0420.toIers2010ProviderWithLeapSeconds(leapsIers);
  using orientC04 = c04Prov.orientationAtTdbSeconds(fx.tdb2017);
  assertBitsArray(orientC04.iers2010Quaternion(), fx.orientC04QuatHex, "c04Prov quat");

  using pmProv = finalsAll.toPolarMotionProvider(leapsIers);
  assertBitsArray(pmProv.polarMotionAtTdbSeconds(fx.tdb2017), fx.pm2017Hex, "pmProv polarMotion");
  using orientPm = pmProv.orientationAtTdbSeconds(fx.tdb2017);
  assertBitsArray(orientPm.gcrfToItrfMatrix(), fx.orientPmGcrfToItrfHex, "pmProv gcrfToItrf");

  // Construct PolarMotionSeriesEarthOrientationProvider manually + attach TimeTables + PropagationContext
  using tables = s.TimeTables.fromFinalsAndLeaps(finalsAll, leapsIers);
  const pmSamples = finalsAll.toPolarMotionSamples(leapsIers);
  using pmRaw = new s.PolarMotionSeriesEarthOrientationProvider(pmSamples);
  using pmWithTables = pmRaw.withTimeTables(tables);
  assert.equal(pmWithTables.equals(pmProv), true);
  using ctx = new s.PropagationContext().withPolarMotionSeriesProvider(pmWithTables);
  assert.equal(ctx.ut1Departure(), undefined);

  // EarthOrientationProduct data catalog
  const allProducts = [
    s.EarthOrientationProduct.Finals2000AAll,
    s.EarthOrientationProduct.Finals2000ADaily,
    s.EarthOrientationProduct.FinalsAll,
    s.EarthOrientationProduct.Eop20C04,
    s.EarthOrientationProduct.Eop14C04,
    s.EarthOrientationProduct.IersLeapSecondsList,
    s.EarthOrientationProduct.IanaLeapSecondsList,
    s.EarthOrientationProduct.IersLeapSecondDat,
    s.EarthOrientationProduct.UsnoTaiUtcDat,
  ];
  assert.equal(allProducts.length, fx.dataCatalog.length);
  for (let i = 0; i < allProducts.length; i += 1) {
    const p = allProducts[i];
    const want = fx.dataCatalog[i];
    assert.equal(s.earthOrientationProductCode(p), want.code);
    assert.equal(s.earthOrientationProductFromCode(want.code), p);
    assert.equal(s.earthOrientationFilename(p), want.filename);
    assert.equal(s.earthOrientationArchiveUrl(p), want.url);
    assert.equal(s.earthOrientationCacheRelpath(p), want.cacheRelpath);
  }
  assert.equal(s.earthOrientationProductFromCode("not_a_product"), undefined);
});
