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

function readFixtureText(rel) {
  return fs.readFileSync(path.join(FIXTURES_DIR, rel), "utf8");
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

test("almanac JD: early analytic and SPK split-JD seasons, phases, phaseDeg, and eclipses match engine bits", () => {
  const fx = fixtureJson("v470_goldens.json").astro.almanacJd;

  assert.equal(s.almanacTimeScaleLabel(s.AlmanacTimeScale.Tt), "tt");
  assert.equal(s.almanacTimeScaleLabel(s.AlmanacTimeScale.Tdb), "tdb");

  const earlyStart = { jdWhole: 2378496.0, fraction: 0.0 };
  const earlyEnd = { jdWhole: 2378866.0, fraction: 0.0 };
  const earlySeasons = s.seasonsJd(s.AlmanacTimeScale.Tt, earlyStart, earlyEnd, 21600.0, 1.0);
  assert.equal(earlySeasons.length, fx.earlySeasonsCount);
  assert.equal(earlySeasons[0].scale, s.AlmanacTimeScale.Tt);
  assert.equal(earlySeasons[0].scaleLabel, "tt");
  assertBits(earlySeasons[0].time.jdWhole, fx.earlySeason0Hex[0], "earlySeason0.jdWhole");
  assertBits(earlySeasons[0].time.fraction, fx.earlySeason0Hex[1], "earlySeason0.fraction");

  const earlyPhases = s.moonPhasesJd(
    s.AlmanacTimeScale.Tdb,
    [2378496.0, 0.0],
    [2378531.0, 0.0],
    21600.0,
    1.0,
  );
  assert.equal(earlyPhases.length, fx.earlyPhasesCount);
  assert.equal(earlyPhases[0].scale, s.AlmanacTimeScale.Tdb);
  assert.equal(earlyPhases[0].scaleLabel, "tdb");
  assertBits(earlyPhases[0].time.jdWhole, fx.earlyPhase0Hex[0], "earlyPhase0.jdWhole");
  assertBits(earlyPhases[0].time.fraction, fx.earlyPhase0Hex[1], "earlyPhase0.fraction");

  const earlyPhaseDeg = s.moonPhaseDegJd(s.AlmanacTimeScale.Tt, {
    jdWhole: 2378495.0,
    fraction: 0.25,
  });
  assertBits(earlyPhaseDeg, fx.earlyPhaseDegHex, "earlyPhaseDeg");

  const earlyEclipses = s.lunarSolarEclipsesJd(
    s.AlmanacTimeScale.Tt,
    { jdWhole: 2378496.0, fraction: 0.0 },
    { jdWhole: 2378866.0, fraction: 0.0 },
    21600.0,
    1.0,
  );
  assert.equal(earlyEclipses.length, fx.earlyEclipsesCount);
  assertBits(earlyEclipses[0].timeMaximum.jdWhole, fx.earlyEclipse0Hex[0], "earlyEclipse0.jdWhole");
  assertBits(
    earlyEclipses[0].timeMaximum.fraction,
    fx.earlyEclipse0Hex[1],
    "earlyEclipse0.fraction",
  );
  assertBits(earlyEclipses[0].magnitude, fx.earlyEclipse0Hex[2], "earlyEclipse0.magnitude");

  using spk = new s.Spk(readFixtureBytes("almanac/almanac_de421.spk"));
  using spkStartJd = s.JulianDate.fromUtcCivil(2025, 1, 1, 0, 0, 0);
  using spkEndJd = s.JulianDate.fromUtcCivil(2026, 1, 1, 0, 0, 0);
  const spkSeasons = s.seasonsSpkJd(
    spk,
    s.AlmanacTimeScale.Tdb,
    spkStartJd,
    spkEndJd,
    21600.0,
    1.0,
  );
  assert.equal(spkSeasons.length, fx.spkSeasonsCount);
  assertBits(spkSeasons[0].time.jdWhole, fx.spkSeason0Hex[0], "spkSeason0.jdWhole");
  assertBits(spkSeasons[0].time.fraction, fx.spkSeason0Hex[1], "spkSeason0.fraction");

  const spkPhases = s.moonPhasesSpkJd(
    spk,
    s.AlmanacTimeScale.Tt,
    { jdWhole: 2460676.5, fraction: 0.0 },
    { jdWhole: 2460707.5, fraction: 0.0 },
    21600.0,
    1.0,
  );
  assert.equal(spkPhases.length, fx.spkPhasesCount);
  assertBits(spkPhases[0].time.jdWhole, fx.spkPhase0Hex[0], "spkPhase0.jdWhole");
  assertBits(spkPhases[0].time.fraction, fx.spkPhase0Hex[1], "spkPhase0.fraction");

  const spkPhaseDeg = s.moonPhaseDegSpkJd(spk, s.AlmanacTimeScale.Tdb, [2460680.5, 0.5]);
  assertBits(spkPhaseDeg, fx.spkPhaseDegHex, "spkPhaseDeg");

  const spkEclipses = s.lunarSolarEclipsesSpkJd(
    spk,
    s.AlmanacTimeScale.Tt,
    { jdWhole: 2460740.5, fraction: 0.0 },
    { jdWhole: 2460775.5, fraction: 0.0 },
    21600.0,
    1.0,
  );
  assert.equal(spkEclipses.length, fx.spkEclipsesCount);
  assertBits(spkEclipses[0].timeMaximum.jdWhole, fx.spkEclipse0Hex[0], "spkEclipse0.jdWhole");
  assertBits(spkEclipses[0].timeMaximum.fraction, fx.spkEclipse0Hex[1], "spkEclipse0.fraction");
  assertBits(spkEclipses[0].magnitude, fx.spkEclipse0Hex[2], "spkEclipse0.magnitude");

  // Unknown key and out-of-range JD must throw
  assert.throws(
    () => s.moonPhaseDegJd(s.AlmanacTimeScale.Tt, { jdWhole: 0, fraction: 0, extra: 1 }),
    TypeError,
  );
  assert.throws(
    () => s.moonPhaseDegJd(s.AlmanacTimeScale.Tt, { jdWhole: 1e12, fraction: 0 }),
    Error,
  );
  // The analytic series end two centuries from J2000.0.
  for (const [start, end] of [
    [2378494, 2378600],
    [2524500, 2524596],
    [-10000, -9630],
  ]) {
    for (const find of [s.seasonsJd, s.moonPhasesJd, s.lunarSolarEclipsesJd]) {
      assert.throws(
        () => find(s.AlmanacTimeScale.Tt, [start, 0], [end, 0], 21600, 1),
        (err) => err.name === "Error" && err.detail.family === "almanac",
        `${find.name} ${start}`,
      );
    }
  }
});

test("tca catalog and sgp4 getters: all-against-all screening, NamedTle handles, errors, and opsmode/elements/epochJd", () => {
  const fx = fixtureJson("v470_goldens.json").astro.tcaCatalog;
  assert.equal(s.defaultCatalogGridMemoryBytes(), 64 * 1024 * 1024);

  const stationsText = readFixtureText("tca/stations.tle");
  using parsed = s.parseTleFile(stationsText);
  const sats = parsed.satellites;
  try {
    assert.equal(sats.length, fx.stationsCount);
    using firstTle = sats[0].tle;
    assert.equal(firstTle.opsmode, "improved");
    assert.equal(firstTle.epochJd.length, 2);
    assert.equal(firstTle.elementSet.inclinationDeg, firstTle.inclinationDeg);

    const report = s.screenTcaCatalog(
      sats,
      { startJd: firstTle.epochJd, durationSeconds: 14400.0 },
      500.0,
    );
    assert.equal(report.errors.length, 0);
    assert.equal(report.hits.length, fx.stationsHitsCount);
    assert.equal(report.stats.pairsTotal, fx.stationsPairsTotal);
    assert.equal(report.stats.searchedPairs, fx.stationsSearchedPairs);
    if (fx.stationsFirstHitMissHex !== null) {
      assertBits(
        report.hits[0].candidate.missDistanceKm,
        fx.stationsFirstHitMissHex,
        "stations first hit miss",
      );
    }

    // Memory tiling option exercises timeTiles > 1 while preserving exact hits
    const tiled = s.screenTcaCatalog(
      sats,
      { startJd: firstTle.epochJd, durationSeconds: 14400.0 },
      500.0,
      { maxGridMemoryBytes: 1024 },
    );
    assert.equal(tiled.hits.length, report.hits.length);
  } finally {
    for (const sat of sats) sat.free();
  }

  // ISS + CHASER + invalid element entry -> verifies hits + errors + Sgp4Satellite getters
  const issL1 = "1 25544U 98067A   18184.80969102  .00001614  00000-0  31745-4 0  9993";
  const issL2 = "2 25544  51.6414 295.8524 0003435 262.6267 204.2868 15.54005638121106";
  const chaserL2 = "2 25544  51.6414 295.8524 0003435 262.6267 202.7868 15.64005638121100";

  using issTle = new s.Tle(issL1, issL2);
  using issAfspc = new s.Tle(issL1, issL2, "afspc");
  assert.equal(issTle.opsmode, "improved");
  assert.equal(issAfspc.opsmode, "afspc");
  assertBitsArray(issTle.epochJd, fx.satAEpochJdHex, "issTle.epochJd");

  const badElements = { ...issTle.elementSet, eccentricity: 1.05 };
  const pairReport = s.screenTcaCatalog(
    [
      { name: "ISS", tle: issTle },
      { name: "CHASER", line1: issL1, line2: chaserL2 },
      { name: "BAD_ECC", elements: badElements },
    ],
    { startJd: issTle.epochJd, durationSeconds: 12000.0 },
    30.0,
  );
  assert.equal(pairReport.hits.length, fx.pairHitsCount);
  assert.equal(pairReport.errors.length, fx.pairErrorsCount);
  assert.equal(pairReport.hits[0].primaryName, "ISS");
  assert.equal(pairReport.hits[0].secondaryName, "CHASER");
  assertBits(pairReport.hits[0].candidate.missDistanceKm, fx.pairHitMissHex, "pairHit miss");
  assertBits(pairReport.hits[0].candidate.tcaJdWhole, fx.pairHitJdHex[0], "pairHit jdWhole");
  assertBits(pairReport.hits[0].candidate.tcaJdFraction, fx.pairHitJdHex[1], "pairHit jdFraction");
  assert.equal(pairReport.errors[0].index, 2);
  assert.equal(pairReport.errors[0].name, "BAD_ECC");
  assert.equal(pairReport.errors[0].cause.kind, "invalidInput");

  // Unknown option key throws TypeError
  assert.throws(
    () =>
      s.screenTcaCatalog(
        [{ name: "ISS", tle: issTle }],
        { startJd: issTle.epochJd, durationSeconds: 60.0 },
        10.0,
        { bogus: 1 },
      ),
    TypeError,
  );
});

test("analytic: EcksteinHechlerTerms (Orekit vs Published) match engine bits", () => {
  const fx = fixtureJson("v470_goldens.json").astro.ecksteinHechlerTerms;

  assert.equal(s.ecksteinHechlerTermsLabel(s.EcksteinHechlerTerms.Orekit), "orekit");
  assert.equal(s.ecksteinHechlerTermsLabel(s.EcksteinHechlerTerms.Published), "published");

  using gravity = s.ZonalHarmonics.earth();
  using initial = new s.CartesianState(
    0.0,
    new Float64Array([6878.137, 120.0, -45.0]),
    new Float64Array([-0.08, 4.75, 5.95]),
  );
  using opts = new s.MeanConversionOptions(1e-11, 100);

  using meanOrekit = s.ecksteinHechlerMeanElementsWithTerms(
    initial,
    gravity,
    opts,
    s.EcksteinHechlerTerms.Orekit,
  );
  using meanPublished = s.ecksteinHechlerMeanElementsWithTerms(
    initial,
    gravity,
    opts,
    s.EcksteinHechlerTerms.Published,
  );
  using meanOrekitEl = meanOrekit.elements;
  using meanPubEl = meanPublished.elements;
  assertBits(meanOrekitEl.aKm, fx.meanOrekitAHex, "meanOrekit.aKm");
  assertBits(meanPubEl.aKm, fx.meanPublishedAHex, "meanPublished.aKm");
  assert.notEqual(meanOrekitEl.aKm, meanPubEl.aKm);

  using oscPub = s.ecksteinHechlerOsculatingElementsWithTerms(
    meanPubEl,
    gravity,
    s.EcksteinHechlerTerms.Published,
  );
  assertBits(oscPub.ex, fx.oscPublishedExHex, "oscPublished.ex");

  using propOrekit = s.EcksteinHechlerPropagator.newWithTerms(
    initial,
    gravity,
    opts,
    s.EcksteinHechlerTerms.Orekit,
  );
  using propPub = s.EcksteinHechlerPropagator.newWithTerms(
    initial,
    gravity,
    opts,
    s.EcksteinHechlerTerms.Published,
  );
  assert.equal(propOrekit.terms, s.EcksteinHechlerTerms.Orekit);
  assert.equal(propPub.terms, s.EcksteinHechlerTerms.Published);

  using stateOrekit = propOrekit.propagate(5400.0);
  using statePub = propPub.propagate(5400.0);
  assertBitsArray(stateOrekit.positionKm, fx.stateOrekitPosHex, "propOrekit pos");
  assertBitsArray(statePub.positionKm, fx.statePublishedPosHex, "propPublished pos");
  assertBitsArray(statePub.velocityKmS, fx.statePublishedVelHex, "propPublished vel");

  using circ = new s.CircularElements(7100.0, 0.0012, -0.0008, 0.9, 1.1, 0.4);
  using fromMeanPub = s.EcksteinHechlerPropagator.fromMeanElementsWithTerms(
    0.0,
    circ,
    gravity,
    s.EcksteinHechlerTerms.Published,
  );
  assert.equal(fromMeanPub.terms, s.EcksteinHechlerTerms.Published);
  using fromMeanState = fromMeanPub.propagate(3600.0);
  assertBitsArray(fromMeanState.positionKm, fx.fromMeanPubPosHex, "fromMeanPublished pos");
});
