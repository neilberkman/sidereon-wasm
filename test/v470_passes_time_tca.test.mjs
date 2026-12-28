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

function hexToF64(hex) {
  const buf = new ArrayBuffer(8);
  new DataView(buf).setBigUint64(0, BigInt(`0x${hex}`), false);
  return new DataView(buf).getFloat64(0, false);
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

function parseStationsTles() {
  const lines = readFixtureText("tca/stations.tle")
    .split(/\r?\n/)
    .map((l) => l.trimEnd())
    .filter((l) => l.length > 0);
  const tles = [];
  for (let i = 0; i + 2 < lines.length; i += 3) {
    tles.push(new s.Tle(lines[i + 1], lines[i + 2]));
  }
  return tles;
}

test("passesExact: exact pass search, look angles at instants, non-consuming handles, and RTKLIB-epoch delays match engine bits", () => {
  const fx = fixtureJson("v470_goldens.json").passesExact;
  const tles = parseStationsTles();
  const iss = tles[0];
  const css = tles[2];
  const station = new s.GroundStation(37.7749, -122.4194, 50.0);
  const startUs = BigInt(fx.startUnixUs);
  const endUs = BigInt(fx.endUnixUs);

  // Tle.findExactPasses & Tle.findExactPassesWithValidity
  const passes = iss.findExactPasses(station, startUs, endUs, 10.0, 60.0, 0.0);
  assert.equal(passes.length, fx.passCount);
  const first = passes[0];
  assertBits(first.aos.jdWhole, fx.firstAos.jdWholeHex, "first.aos.jdWhole");
  assertBits(first.aos.fraction, fx.firstAos.jdFracHex, "first.aos.fraction");
  assertBits(first.culmination.jdWhole, fx.firstCulmination.jdWholeHex, "first.culm.jdWhole");
  assertBits(first.culmination.fraction, fx.firstCulmination.jdFracHex, "first.culm.fraction");
  assertBits(first.los.jdWhole, fx.firstLos.jdWholeHex, "first.los.jdWhole");
  assertBits(first.los.fraction, fx.firstLos.jdFracHex, "first.los.fraction");
  assertBits(first.maxElevationDeg, fx.firstMaxElHex, "first.maxElevationDeg");

  const utcPass = first.toUtcPass();
  assert.equal(utcPass.aosUnixUs, BigInt(fx.utcPassAosUs));
  assert.equal(utcPass.culminationUnixUs, BigInt(fx.utcPassCulmUs));
  assert.equal(utcPass.losUnixUs, BigInt(fx.utcPassLosUs));

  const valPasses = iss.findExactPassesWithValidity(
    station,
    startUs,
    endUs,
    10.0,
    60.0,
    0.0,
    "permissive",
  );
  assert.equal(valPasses.value.length, fx.validatedPassCount);
  assert.ok(first.equals(valPasses.value[0]));

  // Standalone findExactPasses + findExactPassesBatch + WithValidity
  const issEl = iss.elementSet;
  const cssEl = css.elementSet;
  const standalone = s.findExactPasses(issEl, station, startUs, endUs, 10.0, 60.0, 0.0, "improved");
  assert.equal(standalone.length, fx.passCount);
  assert.ok(first.equals(standalone[0]));

  const standaloneVal = s.findExactPassesWithValidity(
    issEl,
    station,
    startUs,
    endUs,
    10.0,
    60.0,
    0.0,
    "improved",
    "permissive",
  );
  assert.equal(standaloneVal.value.length, fx.validatedPassCount);

  const batchExact = s.findExactPassesBatch(
    [issEl, cssEl],
    station,
    startUs,
    endUs,
    10.0,
    60.0,
    0.0,
    "improved",
  );
  assert.deepEqual(
    batchExact.map((o) => o.value.length),
    fx.batchCounts,
  );
  const batchExactVal = s.findExactPassesBatchWithValidity(
    [issEl, cssEl],
    station,
    startUs,
    endUs,
    10.0,
    60.0,
    0.0,
    "improved",
    "permissive",
  );
  assert.deepEqual(
    batchExactVal.map((o) => o.value.length),
    fx.batchCounts,
  );

  // Sgp4Satellite.findPasses / findPassesWithValidity / findExactPasses / lookAngleAtInstant / lookAngleArcAtInstants
  const omm = s.Omm.fromTle(iss.elements, "ISS");
  const sat = s.Sgp4Satellite.fromOmm(omm);
  const satEl = sat.elementSet;
  const assertUtcPassList = (actual, expected, label) => {
    assert.equal(actual.length, expected.length, `${label}: pass count`);
    for (let i = 0; i < expected.length; i += 1) {
      assert.equal(actual[i].aosUnixUs, BigInt(expected[i].aosUnixUs), `${label}[${i}].aos`);
      assert.equal(
        actual[i].culminationUnixUs,
        BigInt(expected[i].culminationUnixUs),
        `${label}[${i}].culmination`,
      );
      assert.equal(actual[i].losUnixUs, BigInt(expected[i].losUnixUs), `${label}[${i}].los`);
      assertBits(
        actual[i].maxElevationDeg,
        expected[i].maxElevationDegHex,
        `${label}[${i}].maxElevationDeg`,
      );
      assert.equal(
        actual[i].durationS,
        Number(actual[i].losUnixUs - actual[i].aosUnixUs) / 1e6,
        `${label}[${i}].durationS`,
      );
    }
  };
  const satUtcPasses = sat.findPasses(station, startUs, endUs, 10.0, 60.0, 0.0);
  assertUtcPassList(satUtcPasses, fx.satPasses, "sat.findPasses");
  const satUtcPassesBisect = sat.findPasses(station, startUs, endUs, 10.0, 60.0, 0.5);
  assertUtcPassList(satUtcPassesBisect, fx.satPassesBisect, "sat.findPasses(bisect)");
  const satUtcPassesValPerm = sat.findPassesWithValidity(
    station,
    startUs,
    endUs,
    10.0,
    60.0,
    0.0,
    "permissive",
  );
  assert.equal(satUtcPassesValPerm.ut1Degraded, null);
  assertUtcPassList(satUtcPassesValPerm.value, fx.satPassesVal, "sat.findPassesWithValidity(perm)");
  const satUtcPassesValStrict = sat.findPassesWithValidity(
    station,
    startUs,
    endUs,
    10.0,
    60.0,
    0.0,
    "strict",
  );
  assert.equal(satUtcPassesValStrict.ut1Degraded, null);
  assertUtcPassList(
    satUtcPassesValStrict.value,
    fx.satPasses,
    "sat.findPassesWithValidity(strict)",
  );

  // Equal ends inside UT1 coverage hold no pass; an end before the start is refused.
  const afterStartUs = BigInt(fx.afterCoverageStartUnixUs);
  const afterEndUs = BigInt(fx.afterCoverageEndUnixUs);
  const noPass = { value: [], ut1Degraded: null };
  assert.deepEqual(sat.findPasses(station, startUs, startUs, 10.0, 60.0, 0.0), []);
  assert.deepEqual(sat.findExactPasses(station, startUs, startUs, 10.0, 60.0, 0.0), []);
  for (const ut1 of ["strict", "permissive"]) {
    const window = [station, startUs, startUs, 10.0, 60.0, 0.0, ut1];
    assert.deepEqual(sat.findPassesWithValidity(...window), noPass);
    assert.deepEqual(sat.findExactPassesWithValidity(...window), noPass);
  }
  for (const [end, start] of [
    [startUs, endUs],
    [afterStartUs, afterEndUs],
  ]) {
    const window = [station, start, end, 10.0, 60.0, 0.0];
    assert.throws(() => sat.findPasses(...window), RangeError);
    assert.throws(() => sat.findExactPasses(...window), RangeError);
    for (const ut1 of ["strict", "permissive"]) {
      assert.throws(() => sat.findPassesWithValidity(...window, ut1), RangeError);
      assert.throws(() => sat.findExactPassesWithValidity(...window, ut1), RangeError);
    }
  }

  // A window outside the UT1 table is refused under the strict policy.
  const isUt1AfterError = (err) =>
    err?.detail?.family === "pass" &&
    err?.detail?.cause?.kind === "ut1OutsideCoverage" &&
    err?.detail?.cause?.reason === "afterCoverage";
  assert.throws(
    () => sat.findPasses(station, afterStartUs, afterEndUs, 10.0, 60.0, 0.0),
    isUt1AfterError,
  );
  assert.throws(
    () => sat.findPassesWithValidity(station, afterStartUs, afterEndUs, 10.0, 60.0, 0.0, "strict"),
    isUt1AfterError,
  );
  assert.deepEqual(
    sat.findPassesWithValidity(station, afterStartUs, afterStartUs, 10.0, 60.0, 0.0, "permissive"),
    { value: [], ut1Degraded: "afterCoverage" },
  );
  assert.throws(() => sat.findPasses(station, startUs, endUs, Number.NaN), RangeError);
  assert.throws(
    () => sat.findPassesWithValidity(station, startUs, endUs, 10.0, -5.0, 0.0, "strict"),
    RangeError,
  );
  assert.throws(
    () => sat.findPassesWithValidity(station, startUs, endUs, 10.0, 60.0, 0.0, "bogus"),
    TypeError,
  );

  const satPasses = sat.findExactPasses(station, startUs, endUs, 10.0, 60.0, 0.0);
  const satStandalone = s.findExactPasses(
    satEl,
    station,
    startUs,
    endUs,
    10.0,
    60.0,
    0.0,
    sat.opsmode,
  );
  assert.equal(satPasses.length, fx.passCount);
  assert.ok(satPasses[0].equals(satStandalone[0]));
  const satPassesVal = sat.findExactPassesWithValidity(
    station,
    startUs,
    endUs,
    10.0,
    60.0,
    0.0,
    "permissive",
  );
  assert.equal(satPassesVal.value.length, fx.validatedPassCount);
  assert.ok(satPassesVal.value[0].equals(satPasses[0]));

  // Constellation.exactPasses / exactPassOutcomes / lookAngleArcsAtInstants
  const fleetTles = parseStationsTles();
  const fleet = new s.Constellation([fleetTles[0], fleetTles[2]]);
  const fleetExact = fleet.exactPasses(station, startUs, endUs, 10.0, 60.0, 0.0);
  assert.equal(fleetExact.length, fx.batchCounts[0] + fx.batchCounts[1]);
  assert.equal(typeof fleetExact[0].satelliteIndex, "number");
  assert.ok(fleetExact[0].aos.jdWhole > 0);
  assert.ok(fleetExact[0].los.jdWhole > 0);
  assert.ok(fleetExact[0].culmination.jdWhole > 0);
  assert.ok(fleetExact[0].maxElevationDeg >= 10.0);
  assert.ok(fleetExact[0].toUtcPass() != null);
  const fleetOutcomes = fleet.exactPassOutcomes(station, startUs, endUs, 10.0, 60.0, 0.0);
  assert.deepEqual(
    fleetOutcomes.map((o) => o.value.length),
    fx.batchCounts,
  );
  const fleetOutcomesVal = fleet.exactPassOutcomesWithValidity(
    station,
    startUs,
    endUs,
    10.0,
    60.0,
    0.0,
    "permissive",
  );
  assert.deepEqual(
    fleetOutcomesVal.map((o) => o.value.length),
    fx.batchCounts,
  );

  // Look angles at instants (single, arc, fleet, batch) — verify ClockInstant[] and Tle[] are NOT consumed!
  const instants = [first.aos, first.culmination, first.los];
  const lookSingle = s.lookAngleAtInstant(issEl, station, first.culmination);
  assertBits(lookSingle.azimuthDeg, fx.lookCulm.azHex, "lookSingle.azimuthDeg");
  assertBits(lookSingle.elevationDeg, fx.lookCulm.elHex, "lookSingle.elevationDeg");
  assertBits(lookSingle.rangeKm, fx.lookCulm.rangeHex, "lookSingle.rangeKm");

  const lookVal = s.lookAngleAtInstantWithValidity(issEl, station, first.culmination, "permissive");
  assertBits(lookVal.value.azimuthDeg, fx.lookCulmValAzHex, "lookVal.azimuthDeg");

  const tleLook = iss.lookAngleAtInstant(station, first.culmination);
  assert.ok(tleLook.equals(lookSingle));
  const tleLookVal = iss.lookAngleAtInstantWithValidity(station, first.culmination, "permissive");
  assert.ok(tleLookVal.value.equals(lookSingle));
  const satLook = sat.lookAngleAtInstant(station, first.culmination);
  const satLookStandalone = s.lookAngleAtInstant(satEl, station, first.culmination);
  assert.ok(satLook.equals(satLookStandalone));
  const satLookVal = sat.lookAngleAtInstantWithValidity(station, first.culmination, "permissive");
  assert.ok(satLookVal.value.equals(satLookStandalone));

  const arcTle = iss.lookAngleArcAtInstants(station, instants);
  assertBitsArray(arcTle.azimuthDeg, fx.arcAzHex, "arcTle.azimuthDeg");
  assertBitsArray(arcTle.elevationDeg, fx.arcElHex, "arcTle.elevationDeg");
  assertBitsArray(arcTle.rangeKm, fx.arcRangeHex, "arcTle.rangeKm");

  // Reuse the EXACT same `instants` array and `iss`/`css` handles across multiple calls!
  const arcSat = sat.lookAngleArcAtInstants(station, instants);
  assertBits(arcSat.azimuthDeg[1], f64Hex(satLookStandalone.azimuthDeg), "arcSat.azimuthDeg[1]");
  assertBits(
    arcSat.elevationDeg[1],
    f64Hex(satLookStandalone.elevationDeg),
    "arcSat.elevationDeg[1]",
  );
  const arcTleVal = iss.lookAngleArcAtInstantsWithValidity(station, instants, "permissive");
  assertBitsArray(arcTleVal.value.elevationDeg, fx.arcElHex, "arcTleVal.elevationDeg");
  const arcSatVal = sat.lookAngleArcAtInstantsWithValidity(station, instants, "permissive");
  assertBits(arcSatVal.value.rangeKm[1], f64Hex(satLookStandalone.rangeKm), "arcSatVal.rangeKm[1]");

  const fleetArcs = fleet.lookAngleArcsAtInstants(station, instants);
  assert.equal(fleetArcs.length, 2);
  assertBits(fleetArcs[1].elevationDeg[1], fx.batchCssCulmElHex, "fleetArcs[1].el[1]");
  const fleetArcOutcomes = fleet.lookAngleArcOutcomesAtInstants(station, instants);
  assertBits(
    fleetArcOutcomes[1].value.elevationDeg[1],
    fx.batchCssCulmElHex,
    "fleetArcOutcomes[1].el[1]",
  );
  const fleetArcOutcomesVal = fleet.lookAngleArcOutcomesAtInstantsWithValidity(
    station,
    instants,
    "permissive",
  );
  assertBits(
    fleetArcOutcomesVal[1].value.elevationDeg[1],
    fx.batchCssCulmElHex,
    "fleetArcOutcomesVal[1].el[1]",
  );

  const batchLooks = s.lookAngleBatchAtInstants([iss, css], station, instants);
  assertBits(batchLooks[1].value.elevationDeg[1], fx.batchCssCulmElHex, "batchLooks[1].el[1]");
  const batchLooksVal = s.lookAngleBatchAtInstantsWithValidity(
    [iss, css],
    station,
    instants,
    "permissive",
  );
  assertBits(
    batchLooksVal[1].value.elevationDeg[1],
    fx.batchCssCulmElHex,
    "batchLooksVal[1].el[1]",
  );
  // Verify `iss`, `css`, and all `instants` are still live after batch calls!
  assert.equal(iss.catalogNumber, "25544");
  assert.equal(css.catalogNumber, "48274");
  assertBits(instants[1].fraction, fx.firstCulmination.jdFracHex, "instants[1] still live");

  // passInstantToUtcEpoch + tropo / IONEX at RtklibEpoch
  const rtkEpoch = s.passInstantToUtcEpoch(first.culmination);
  const [rtkWholeS, rtkFracS] = rtkEpoch.parts();
  assert.equal(rtkWholeS, BigInt(fx.rtkEpoch.wholeSeconds));
  assertBits(rtkFracS, fx.rtkEpoch.secondFractionHex, "rtkEpoch.secondFraction");

  const met = { pressureHpa: 1005.0, temperatureK: 290.15, relativeHumidity: 0.55 };
  const mapNiell = s.tropoMappingFactorsAtRtklibEpoch(25.0, 37.7749, 3000.0, rtkEpoch);
  assertBits(mapNiell.dry, fx.tropoNiellDryHex, "tropoNiell.dry");
  assertBits(mapNiell.wet, fx.tropoNiellWetHex, "tropoNiell.wet");
  const mapVmf1 = s.tropoMappingFactorsAtRtklibEpoch(25.0, 37.7749, 3000.0, rtkEpoch, {
    kind: "vmf1",
    ah: 0.00123,
    aw: 0.00058,
  });
  assertBits(mapVmf1.dry, fx.tropoVmf1DryHex, "tropoVmf1.dry");
  assertBits(mapVmf1.wet, fx.tropoVmf1WetHex, "tropoVmf1.wet");
  const tropoSlant = s.tropoSlantDelayAtRtklibEpoch(
    25.0,
    37.7749,
    -122.4194,
    3000.0,
    met,
    rtkEpoch,
  );
  assertBits(tropoSlant, fx.tropoSlantHex, "tropoSlant");

  const ionex = s.loadIonex(readFixtureBytes("synthetic_2map_7x7.20i"));
  const ionexEpoch = new s.RtklibEpoch(BigInt(fx.ionexEpochWholeS), hexToF64(fx.ionexEpochFracHex));
  const ionexDelayMethod = ionex.slantDelayAtRtklibEpoch(
    40.0,
    10.0,
    135.0,
    25.0,
    ionexEpoch,
    1575.42e6,
    3000.0,
  );
  assertBits(ionexDelayMethod, fx.ionexDelayHex, "ionex.slantDelayAtRtklibEpoch");
  const ionexDelayFn = s.ionexSlantDelayAtRtklibEpoch(
    ionex,
    40.0,
    10.0,
    135.0,
    25.0,
    ionexEpoch,
    1575.42e6,
    3000.0,
  );
  assertBits(ionexDelayFn, fx.ionexDelayHex, "ionexSlantDelayAtRtklibEpoch");

  const holdEpoch = new s.RtklibEpoch(
    BigInt(fx.ionexHoldEpochWholeS),
    hexToF64(fx.ionexHoldEpochFracHex),
  );
  const ionexEval = ionex.slantDelayWithPolicyAtRtklibEpoch(
    40.0,
    10.0,
    135.0,
    25.0,
    holdEpoch,
    1575.42e6,
    { coverage: "hold" },
    3000.0,
  );
  assertBits(ionexEval.delayM, fx.ionexHoldDelayHex, "ionex.slantDelayWithPolicyAtRtklibEpoch");
  const ionexEvalFn = s.ionexSlantDelayWithPolicyAtRtklibEpoch(
    ionex,
    40.0,
    10.0,
    135.0,
    25.0,
    holdEpoch,
    1575.42e6,
    { coverage: "hold" },
    3000.0,
  );
  assertBits(ionexEvalFn.delayM, fx.ionexHoldDelayHex, "ionexSlantDelayWithPolicyAtRtklibEpoch");

  // IonexSelection.slantDelayAtRtklibEpoch (exact & diurnal-shifted)
  const ionexSelExact = s.selectIonex(
    [s.loadIonex(readFixtureBytes("synthetic_2map_7x7.20i"))],
    fx.ionexEpochWholeS,
  );
  assertBits(
    ionexSelExact.slantDelayAtRtklibEpoch(40.0, 10.0, 135.0, 25.0, ionexEpoch, 1575.42e6, 3000.0),
    fx.ionexDelayHex,
    "ionexSelExact.slantDelayAtRtklibEpoch",
  );
  const shiftedEpoch = new s.RtklibEpoch(
    BigInt(fx.ionexSelShiftedEpochWholeS),
    hexToF64(fx.ionexSelShiftedEpochFracHex),
  );
  const ionexSelShifted = s.selectIonex(
    [s.loadIonex(readFixtureBytes("synthetic_2map_7x7.20i"))],
    fx.ionexSelShiftedEpochWholeS,
    { maxStalenessDays: 3 },
  );
  assertBits(
    ionexSelShifted.slantDelayAtRtklibEpoch(
      40.0,
      10.0,
      135.0,
      25.0,
      shiftedEpoch,
      1575.42e6,
      3000.0,
    ),
    fx.ionexSelShiftedDelayHex,
    "ionexSelShifted.slantDelayAtRtklibEpoch",
  );
  assert.throws(
    () =>
      ionexSelShifted.slantDelayAtRtklibEpoch(
        Number.NaN,
        10.0,
        135.0,
        25.0,
        shiftedEpoch,
        1575.42e6,
        3000.0,
      ),
    RangeError,
  );
  assert.throws(
    () =>
      ionexSelShifted.slantDelayAtRtklibEpoch(
        40.0,
        10.0,
        135.0,
        25.0,
        holdEpoch,
        1575.42e6,
        3000.0,
      ),
    (err) => err?.detail?.kind === "COVERAGE",
  );

  // Error paths: inverted window, overflowing/non-bigint timestamps, non-finite elevation,
  // non-positive step, IONEX coverage, invalid array

  // Checked i64 BigInt bounds on all 13 pass-search entry points
  const wrappedStart = (1n << 64n) + startUs;
  const wrappedEnd = (1n << 64n) + endUs;
  const hugePos = 1n << 80n;
  const hugeNeg = -(1n << 80n);
  const passSearchCallers = [
    ["Sgp4Satellite.findPasses", (a, b) => sat.findPasses(station, a, b)],
    ["Sgp4Satellite.findPassesWithValidity", (a, b) => sat.findPassesWithValidity(station, a, b)],
    ["Sgp4Satellite.findExactPasses", (a, b) => sat.findExactPasses(station, a, b)],
    [
      "Sgp4Satellite.findExactPassesWithValidity",
      (a, b) => sat.findExactPassesWithValidity(station, a, b),
    ],
    ["Tle.findExactPasses", (a, b) => iss.findExactPasses(station, a, b)],
    ["Tle.findExactPassesWithValidity", (a, b) => iss.findExactPassesWithValidity(station, a, b)],
    ["Constellation.exactPasses", (a, b) => fleet.exactPasses(station, a, b)],
    ["Constellation.exactPassOutcomes", (a, b) => fleet.exactPassOutcomes(station, a, b)],
    [
      "Constellation.exactPassOutcomesWithValidity",
      (a, b) => fleet.exactPassOutcomesWithValidity(station, a, b),
    ],
    ["findExactPasses", (a, b) => s.findExactPasses(issEl, station, a, b)],
    ["findExactPassesWithValidity", (a, b) => s.findExactPassesWithValidity(issEl, station, a, b)],
    ["findExactPassesBatch", (a, b) => s.findExactPassesBatch([issEl], station, a, b)],
    [
      "findExactPassesBatchWithValidity",
      (a, b) => s.findExactPassesBatchWithValidity([issEl], station, a, b),
    ],
  ];
  const allPassCallers = [
    ...passSearchCallers,
    ["Tle.findPasses", (a, b) => iss.findPasses(station, a, b)],
    ["Tle.findPassesWithValidity", (a, b) => iss.findPassesWithValidity(station, a, b)],
    ["Constellation.passes", (a, b) => fleet.passes(station, a, b)],
    ["Constellation.passOutcomes", (a, b) => fleet.passOutcomes(station, a, b)],
  ];
  for (const [label, call] of allPassCallers) {
    assert.throws(
      () => call(endUs, startUs),
      (err) => err instanceof RangeError && err.message.includes("endUnixUs"),
      `${label}: end before start`,
    );
    // Equal ends are a window of one instant, without a pass.
    const found = [call(startUs, startUs)].flat().map((row) => row.value ?? row);
    assert.deepEqual(found.flat(), [], `${label}: equal ends`);
  }
  for (const [label, call] of passSearchCallers) {
    assert.throws(() => call(hugePos, hugePos + 1000n), RangeError, `${label}: hugePos`);
    assert.throws(() => call(wrappedStart, wrappedEnd), RangeError, `${label}: wrapped 2^64`);
    assert.throws(() => call(startUs, hugeNeg), RangeError, `${label}: hugeNeg end`);
    assert.throws(() => call(0, endUs), TypeError, `${label}: non-bigint start`);
    assert.throws(() => call(startUs, "1000"), TypeError, `${label}: non-bigint end`);
  }

  assert.throws(() => iss.findExactPasses(station, startUs, endUs, Number.NaN), RangeError);
  assert.throws(() => iss.findExactPasses(station, startUs, endUs, 10.0, -5.0), RangeError);
  assert.throws(
    () => s.tropoSlantDelayAtRtklibEpoch(Number.NaN, 37.7749, -122.4194, 3000.0, met, rtkEpoch),
    RangeError,
  );
  assert.throws(
    () => ionex.slantDelayAtRtklibEpoch(40.0, 10.0, 135.0, 25.0, holdEpoch, 1575.42e6, 3000.0),
    (err) => err?.detail?.kind === "COVERAGE",
  );
  assert.throws(() => iss.lookAngleArcAtInstants(station, "not-an-array"), TypeError);
});

test("covarianceFrame: split-TT TimeScales, TEME-to-GCRS matrix/covariance, and tcaCollisionProbability match engine bits", () => {
  const fx = fixtureJson("v470_goldens.json").covarianceFrame;
  const ttWhole = hexToF64(fx.ttWholeHex);
  const ttFrac = hexToF64(fx.ttFracHex);

  const scales = s.TimeScales.fromTtSplit(ttWhole, ttFrac);
  assertBits(scales.ut1JdSplit.whole, fx.scalesJdWholeHex, "scales.ut1JdSplit.whole");
  assertBits(scales.ut1JdSplit.fraction, fx.scalesUt1FracHex, "scales.ut1JdSplit.fraction");
  assertBits(scales.tdbJdSplit.whole, fx.scalesJdWholeHex, "scales.tdbJdSplit.whole");
  assertBits(scales.tdbJdSplit.fraction, fx.scalesTdbFracHex, "scales.tdbJdSplit.fraction");

  const scalesVal = s.TimeScales.fromTtSplitValidated(ttWhole, ttFrac, "permissive");
  assertBits(scalesVal.value.ut1JdSplit.fraction, fx.scalesValUt1FracHex, "scalesVal.ut1Frac");

  const rotFromMethod = scales.temeToGcrsMatrix();
  assertBitsArray(rotFromMethod, fx.rotFlatHex, "scales.temeToGcrsMatrix");
  const rotFromFn = s.temeToGcrsMatrix(scales);
  assertBitsArray(rotFromFn, fx.rotFlatHex, "temeToGcrsMatrix");

  const covTeme = Float64Array.of(0.04, 0.005, -0.002, 0.005, 0.09, 0.003, -0.002, 0.003, 0.016);
  const covGcrs = s.temeToGcrsPositionCovariance(covTeme, ttWhole, ttFrac);
  assertBitsArray(covGcrs, fx.covGcrsFlatHex, "temeToGcrsPositionCovariance");

  // Conjunction + tcaCollisionProbability (ISS & chaser TLE pair)
  const issL1 = "1 25544U 98067A   18184.80969102  .00001614  00000-0  31745-4 0  9993";
  const issL2 = "2 25544  51.6414 295.8524 0003435 262.6267 204.2868 15.54005638121106";
  const chaserL2 = "2 25544  51.6414 295.8524 0003435 262.6267 202.7868 15.64005638121100";
  const startUs = 1_530_640_800_000_000n; // 2018-07-03T18:00:00Z = JD(2458302.5, 0.75)
  const endUs = 1_530_662_400_000_000n; // 2018-07-04T00:00:00Z = JD(2458303.5, 0.0)
  const conjs = s.findTcaCandidates(
    { line1: issL1, line2: issL2 },
    { line1: issL1, line2: chaserL2 },
    startUs,
    endUs,
  );
  assert.ok(conjs.length > 0);
  const conj = conjs[0];

  const secondaryCov = Float64Array.of(0.03, 0, 0, 0, 0.05, 0, 0, 0, 0.02);
  const pcFoster = s.tcaCollisionProbability(conj, {
    hardBodyRadiusKm: 0.025,
    method: "foster_equal_area",
    primaryCovarianceKm2: covGcrs,
    secondaryCovarianceKm2: secondaryCov,
  });
  assertBits(pcFoster.pc, fx.pcFosterHex, "pcFoster.pc");
  assertBits(pcFoster.missKm, fx.pcFosterMissHex, "pcFoster.missKm");

  const pcAlfano = s.tcaCollisionProbability(conj, {
    hardBodyRadiusKm: 0.025,
    method: "alfano_2005",
    primaryCovarianceKm2: covGcrs,
    secondaryCovarianceKm2: secondaryCov,
  });
  assertBits(pcAlfano.pc, fx.pcAlfanoHex, "pcAlfano.pc");

  // Error paths
  assert.throws(
    () => s.temeToGcrsPositionCovariance(Float64Array.of(1, 2, 3), ttWhole, ttFrac),
    TypeError,
  );
  assert.throws(
    () => s.TimeScales.fromTtSplit(Number.NaN, 0.0),
    (err) => err.name === "CoverageError",
  );
  assert.throws(
    () => s.tcaCollisionProbability(conj, { hardBodyRadiusKm: 0.025, unknownKey: 1 }),
    TypeError,
  );
});

test("timeFormats: ISO 8601/RFC 3339, GPS coord, MJD split, CCSDS CDS & CUC match engine bits and report error positions", () => {
  const fx = fixtureJson("v470_goldens.json").timeFormats;

  // Constants
  assert.equal(s.iso8601GuaranteedFractionalDigits(), 11);
  assert.equal(s.iso8601LeapSecondGuaranteedFractionalDigits(), 14);
  assert.equal(s.iso8601MaxFixedFractionalDigits(), 18);
  assert.equal(s.gpsEpochJd(), 2444244.5);
  assert.equal(s.gpsEpochMjd(), 44244.0);
  assert.equal(s.gpsEpochJdn(), 2444245n);
  assert.equal(s.ccsdsEpochMjd(), 36204);
  assert.equal(s.ccsdsEpochJd(), 2436204.5);
  assert.equal(s.ccsdsAgency1950EpochMjd(), 33282);

  // ISO 8601 with non-zero UTC offset (+08:30)
  const utcOffset = s.parseIso8601("2026-07-04T15:30:45.125+08:30", s.TimeScale.Utc);
  assertBits(utcOffset.jdWhole, fx.utcOffset.jdWholeHex, "utcOffset.jdWhole");
  assertBits(utcOffset.fraction, fx.utcOffset.jdFracHex, "utcOffset.fraction");
  assert.equal(s.formatIso8601(utcOffset, 6), fx.utcOffset.formatted6);
  assert.equal(utcOffset.toIso8601(6), fx.utcOffset.formatted6);
  assert.equal(s.formatIso8601FullPrecision(utcOffset), fx.utcOffset.fullPrecision);
  assert.equal(utcOffset.toIso8601FullPrecision(), fx.utcOffset.fullPrecision);

  // Ordinal date with space separator and -0700 offset
  const ordinal = s.ClockInstant.parseIso8601("2024-060 23:59:59.5-0700", s.TimeScale.Utc);
  assertBits(ordinal.jdWhole, fx.ordinal.jdWholeHex, "ordinal.jdWhole");
  assertBits(ordinal.fraction, fx.ordinal.jdFracHex, "ordinal.fraction");
  const formattedOrdinal = s.formatIso8601WithOptions(ordinal, {
    dateFormat: s.Iso8601DateFormat.Ordinal,
    separator: s.Iso8601Separator.Space,
    utcSuffix: s.Iso8601UtcSuffix.None,
    precision: 3,
  });
  assert.equal(formattedOrdinal, fx.ordinal.formatted);
  assert.equal(
    ordinal.toIso8601WithOptions({
      dateFormat: s.Iso8601DateFormat.Ordinal,
      separator: s.Iso8601Separator.Space,
      utcSuffix: s.Iso8601UtcSuffix.None,
      precision: 3,
    }),
    fx.ordinal.formatted,
  );
  assert.throws(() => ordinal.toIso8601WithOptions({ unknownOption: true }), TypeError);

  // Leap second (:60) and 24:00:00
  const leap = s.parseIso8601("2016-12-31T23:59:60.25Z", s.TimeScale.Utc);
  assertBits(leap.jdWhole, fx.leap.jdWholeHex, "leap.jdWhole");
  assertBits(leap.fraction, fx.leap.jdFracHex, "leap.fraction");
  assert.equal(s.formatIso8601(leap, 3), fx.leap.formatted3);

  const eod = s.parseIso8601("2025-12-31T24:00:00Z", s.TimeScale.Utc);
  assert.equal(s.formatIso8601(eod, 0), fx.endOfDayFmt);

  // Iso8601DateTime parsed components (converted to UTC from +08:30), toTimeScales, & Iso8601Error
  const dt = s.Iso8601DateTime.parse("2026-07-04T15:30:45.125+08:30", s.TimeScale.Utc);
  assert.equal(dt.year, 2026);
  assert.equal(dt.month, 7);
  assert.equal(dt.day, 4);
  assert.equal(dt.hour, 7);
  assert.equal(dt.minute, 0);
  assert.equal(dt.second, 45);
  assert.equal(dt.attosecond, BigInt(fx.dtToTimeScales.attosecond));
  assert.equal(dt.offsetMinutes, 510);
  assert.equal(dt.wasOrdinal, false);
  assert.equal(dt.wasEndOfDay, false);
  assert.equal(dt.dayOfYear(), fx.dtToTimeScales.dayOfYear);
  assert.ok(dt.toInstant().equals(utcOffset));
  const dtScales = dt.toTimeScales();
  assertBits(dtScales.ut1JdSplit.whole, fx.dtToTimeScales.jdWholeHex, "dt.toTimeScales.whole");
  assertBits(dtScales.ut1JdSplit.fraction, fx.dtToTimeScales.ut1FracHex, "dt.toTimeScales.ut1");
  assertBits(dtScales.ttJdSplit.fraction, fx.dtToTimeScales.ttFracHex, "dt.toTimeScales.tt");
  assertBits(dtScales.tdbJdSplit.fraction, fx.dtToTimeScales.tdbFracHex, "dt.toTimeScales.tdb");
  const dtOrdinal = s.Iso8601DateTime.parse("2024-060T12:00:00Z", s.TimeScale.Utc);
  assert.equal(dtOrdinal.wasOrdinal, true);
  assert.equal(dtOrdinal.dayOfYear(), 60);
  const dtEod = s.Iso8601DateTime.parse("2025-12-31T24:00:00Z", s.TimeScale.Utc);
  assert.equal(dtEod.wasEndOfDay, true);
  // Out-of-coverage date -> CoverageError from Iso8601DateTime.toTimeScales
  assert.throws(
    () => s.Iso8601DateTime.parse("1950-01-01T00:00:00Z", s.TimeScale.Utc).toTimeScales(),
    (err) => err.name === "CoverageError",
  );

  // Non-UTC scale with explicit UTC offset must fail with Iso8601Error and exact byte position
  assert.throws(
    () => s.parseIso8601("2026-07-04T15:30:45+02:00", s.TimeScale.Tai),
    (err) => err.name === "Iso8601Error" && err.detail.kind === "OFFSET_REQUIRES_UTC",
  );
  assert.throws(
    () => s.parseIso8601("2026-13-01T00:00:00Z", s.TimeScale.Utc),
    (err) => err.name === "Iso8601Error" && typeof err.detail.position === "number",
  );

  // GPS coordinate seconds/days & MJD split
  const gpst = s.parseIso8601("2026-01-04T00:00:00.125", s.TimeScale.Gpst);
  const gpsSec = gpst.gpsCoordSeconds();
  assertBits(gpsSec, fx.gpsCoord.secondsHex, "gpsSec");
  const gpsSplit = gpst.gpsCoordSecondsSplit();
  assert.equal(gpsSplit.wholeS, BigInt(fx.gpsCoord.splitWholeS));
  assertBits(gpsSplit.fracS, fx.gpsCoord.splitFracHex, "gpsSplit.fracS");
  const gpsDays = gpst.gpsCoordDays();
  assert.equal(gpsDays.days, BigInt(fx.gpsCoord.days));
  assertBits(gpsDays.fraction, fx.gpsCoord.daysFracHex, "gpsDays.fraction");
  const mjd = gpst.mjdSplit();
  assertBits(mjd.mjdWhole, fx.gpsCoord.mjdWholeHex, "mjd.mjdWhole");
  assertBits(mjd.fraction, fx.gpsCoord.mjdFracHex, "mjd.fraction");

  // Direct constructors, fromSeconds, fromInstant, and toSeconds / toDays / toMjd + error paths
  const gpsSplitCtor = new s.GpsCoordSeconds(
    s.TimeScale.Gpst,
    BigInt(fx.gpsCoord.splitWholeS),
    hexToF64(fx.gpsCoord.splitFracHex),
  );
  assert.ok(gpsSplitCtor.equals(gpsSplit));
  assert.equal(gpsSplitCtor.scale, s.TimeScale.Gpst);
  assertBits(gpsSplitCtor.toSeconds(), fx.gpsCoord.splitToSecondsHex, "gpsSplit.toSeconds");
  assert.ok(gpsSplitCtor.toInstant().equals(s.ClockInstant.fromGpsCoordSecondsSplit(gpsSplit)));
  const gpsFromInstant = s.GpsCoordSeconds.fromInstant(gpst);
  assert.ok(gpsFromInstant.equals(gpsSplit));
  assertBits(gpsFromInstant.toSeconds(), fx.gpsCoord.splitToSecondsHex, "gpsFromInst.toSeconds");
  const gpsFromSec = s.GpsCoordSeconds.fromSeconds(s.TimeScale.Gpst, gpsSec);
  assert.equal(gpsFromSec.wholeS, BigInt(fx.gpsCoord.fromSecondsDirectWholeS));
  assertBits(gpsFromSec.fracS, fx.gpsCoord.fromSecondsDirectFracHex, "gpsFromSec.fracS");
  assertBits(
    gpsFromSec.toSeconds(),
    fx.gpsCoord.fromSecondsDirectToSecondsHex,
    "gpsFromSec.toSeconds",
  );
  for (const badSec of [Number.NaN, Number.POSITIVE_INFINITY, Number.NEGATIVE_INFINITY]) {
    assert.throws(
      () => s.GpsCoordSeconds.fromSeconds(s.TimeScale.Gpst, badSec),
      (err) => err instanceof RangeError && err.detail?.family === "TimeModelError",
    );
  }
  assert.throws(() => s.GpsCoordSeconds.fromSeconds(99, 0.0), RangeError);
  assert.throws(
    () => new s.GpsCoordSeconds(s.TimeScale.Gpst, 0n, 1.5),
    (err) => err instanceof RangeError && err.detail?.family === "TimeModelError",
  );
  assert.throws(() => new s.GpsCoordSeconds(s.TimeScale.Gpst, 1n << 80n, 0.0), RangeError);
  assert.throws(
    () => s.GpsCoordSeconds.fromInstant(leap),
    (err) => err instanceof RangeError && err.detail?.family === "TimeModelError",
  );

  const gpsDaysCtor = new s.GpsCoordDays(
    s.TimeScale.Gpst,
    BigInt(fx.gpsCoord.days),
    hexToF64(fx.gpsCoord.daysFracHex),
  );
  assert.ok(gpsDaysCtor.equals(gpsDays));
  assertBits(gpsDaysCtor.toDays(), fx.gpsCoord.daysToDaysHex, "gpsDays.toDays");
  assert.ok(gpsDaysCtor.toInstant().equals(s.ClockInstant.fromGpsCoordDays(gpsDays)));
  const gpsDaysFromInst = s.GpsCoordDays.fromInstant(gpst);
  assert.ok(gpsDaysFromInst.equals(gpsDays));
  assertBits(gpsDaysFromInst.toDays(), fx.gpsCoord.daysToDaysHex, "gpsDaysFromInst.toDays");
  assert.throws(
    () => new s.GpsCoordDays(s.TimeScale.Gpst, 0n, -0.1),
    (err) => err instanceof RangeError && err.detail?.family === "TimeModelError",
  );
  assert.throws(() => new s.GpsCoordDays(s.TimeScale.Gpst, 1n << 80n, 0.0), RangeError);
  assert.throws(
    () => s.GpsCoordDays.fromInstant(leap),
    (err) => err instanceof RangeError && err.detail?.family === "TimeModelError",
  );

  const mjdCtor = new s.ModifiedJulianDateSplit(
    s.TimeScale.Gpst,
    hexToF64(fx.gpsCoord.mjdWholeHex),
    hexToF64(fx.gpsCoord.mjdFracHex),
  );
  assert.ok(mjdCtor.equals(mjd));
  assertBits(mjdCtor.toMjd(), fx.gpsCoord.mjdToMjdHex, "mjd.toMjd");
  assert.ok(mjdCtor.toInstant().equals(s.ClockInstant.fromMjdSplit(mjd)));
  const mjdFromInst = s.ModifiedJulianDateSplit.fromInstant(gpst);
  assert.ok(mjdFromInst.equals(mjd));
  assertBits(mjdFromInst.toMjd(), fx.gpsCoord.mjdToMjdHex, "mjdFromInst.toMjd");
  assert.throws(
    () => new s.ModifiedJulianDateSplit(s.TimeScale.Gpst, Number.NaN, 0.0),
    (err) => err instanceof RangeError && err.detail?.family === "TimeModelError",
  );
  assert.throws(
    () => s.ModifiedJulianDateSplit.fromInstant(leap),
    (err) => err instanceof RangeError && err.detail?.family === "TimeModelError",
  );

  const rebuiltFromSec = s.ClockInstant.fromGpsCoordSeconds(s.TimeScale.Gpst, gpsSec);
  assertBits(rebuiltFromSec.jdWhole, fx.gpsCoord.fromSecJdWholeHex, "rebuiltFromSec.jdWhole");
  assertBits(rebuiltFromSec.fraction, fx.gpsCoord.fromSecJdFracHex, "rebuiltFromSec.fraction");
  const rebuiltFromSplit = s.ClockInstant.fromGpsCoordSecondsSplit(gpsSplit);
  assertBits(rebuiltFromSplit.jdWhole, fx.gpsCoord.fromSplitJdWholeHex, "rebuiltFromSplit.jdWhole");
  assertBits(
    rebuiltFromSplit.fraction,
    fx.gpsCoord.fromSplitJdFracHex,
    "rebuiltFromSplit.fraction",
  );
  const rebuiltFromDays = s.ClockInstant.fromGpsCoordDays(gpsDays);
  assertBits(rebuiltFromDays.jdWhole, fx.gpsCoord.fromDaysJdWholeHex, "rebuiltFromDays.jdWhole");
  assertBits(rebuiltFromDays.fraction, fx.gpsCoord.fromDaysJdFracHex, "rebuiltFromDays.fraction");
  const rebuiltFromMjd = s.ClockInstant.fromMjdSplit(mjd);
  assertBits(rebuiltFromMjd.jdWhole, fx.gpsCoord.fromMjdJdWholeHex, "rebuiltFromMjd.jdWhole");
  assertBits(rebuiltFromMjd.fraction, fx.gpsCoord.fromMjdJdFracHex, "rebuiltFromMjd.fraction");

  // Leap second refused by GPS coord / MJD split
  assert.throws(
    () => leap.gpsCoordSeconds(),
    (err) => err.name === "TimeModelError" || err.name === "RangeError",
  );

  // CCSDS CDS helper functions + (24-bit, picoseconds, leap second) + non-consuming CcsdsCdsPField
  assert.equal(s.cdsDayWidthMaxDays(s.CdsDayWidth.Bits16), fx.ccsdsCds.dayWidth16MaxDays);
  assert.equal(s.cdsDayWidthMaxDays(s.CdsDayWidth.Bits24), fx.ccsdsCds.dayWidth24MaxDays);
  assert.equal(s.cdsDayWidthOctets(s.CdsDayWidth.Bits16), fx.ccsdsCds.dayWidth16Octets);
  assert.equal(s.cdsDayWidthOctets(s.CdsDayWidth.Bits24), fx.ccsdsCds.dayWidth24Octets);
  assert.equal(
    s.cdsSubmillisResolutionOctets(s.CdsSubmillisResolution.None),
    fx.ccsdsCds.resNoneOctets,
  );
  assert.equal(
    s.cdsSubmillisResolutionOctets(s.CdsSubmillisResolution.Microseconds),
    fx.ccsdsCds.resMicrosOctets,
  );
  assert.equal(
    s.cdsSubmillisResolutionOctets(s.CdsSubmillisResolution.Picoseconds),
    fx.ccsdsCds.resPicosOctets,
  );
  assert.throws(() => s.cdsDayWidthMaxDays(99), RangeError);
  assert.throws(() => s.cdsDayWidthOctets(99), RangeError);
  assert.throws(() => s.cdsSubmillisResolutionOctets(99), RangeError);

  const cds = new s.CcsdsCdsTime(
    { kind: "standard1958" },
    s.CdsDayWidth.Bits24,
    21549,
    86_400_250,
    { kind: "picoseconds", value: 123_456 },
  );
  const cdsBytes = s.encodeCcsdsCds(cds, true);
  assert.deepEqual(Array.from(cdsBytes), fx.ccsdsCds.encodedWithPField);
  const cdsRaw = s.encodeCcsdsCds(cds, false);
  assert.deepEqual(Array.from(cdsRaw), fx.ccsdsCds.encodedRaw);
  const cdsPf = new s.CcsdsCdsPField(
    false,
    s.CdsDayWidth.Bits24,
    s.CdsSubmillisResolution.Picoseconds,
  );
  assert.equal(cdsPf.toByte(), fx.ccsdsCds.pFieldByte);
  assert.equal(cdsPf.tFieldLen(), fx.ccsdsCds.tFieldLen);
  assert.equal(cdsPf.agencyEpoch, false);
  assert.equal(cdsPf.dayWidth, s.CdsDayWidth.Bits24);
  assert.equal(cdsPf.submillisResolution, s.CdsSubmillisResolution.Picoseconds);
  const cdsPfDecoded = s.CcsdsCdsPField.fromByte(fx.ccsdsCds.pFieldByte);
  assert.ok(cdsPfDecoded.equals(cdsPf));
  assert.equal(cdsPfDecoded.tFieldLen(), fx.ccsdsCds.tFieldLen);
  // CcsdsCdsPField.fromByte error paths (reserved submillis bits, extension bit, wrong code ID, non-u8)
  assert.throws(
    () => s.CcsdsCdsPField.fromByte(0x43),
    (err) => err.name === "CcsdsTimeError" && err.detail.kind === "RESERVED_SUBMILLIS_CODE",
  );
  assert.throws(
    () => s.CcsdsCdsPField.fromByte(0xc0),
    (err) => err.name === "CcsdsTimeError" && err.detail.kind === "UNSUPPORTED_EXTENSION",
  );
  assert.throws(
    () => s.CcsdsCdsPField.fromByte(0x10),
    (err) => err.name === "CcsdsTimeError" && err.detail.kind === "UNSUPPORTED_CODE_ID",
  );
  for (const badByte of [-1, 256, 1.5, Number.NaN]) {
    assert.throws(() => s.CcsdsCdsPField.fromByte(badByte), RangeError);
  }

  const cdsDec = s.decodeCcsdsCds(cdsRaw, cdsPf);
  // cdsPf must remain live after decodeCcsdsCds!
  assert.equal(cdsPf.toByte(), fx.ccsdsCds.pFieldByte);
  const cdsInst = cdsDec.toInstant();
  assertBits(cdsInst.jdWhole, fx.ccsdsCds.instJdWholeHex, "cdsInst.jdWhole");
  assertBits(cdsInst.fraction, fx.ccsdsCds.instJdFracHex, "cdsInst.fraction");
  const cdsViaInstant = s.ClockInstant.fromCcsdsCds(cdsDec);
  assertBits(cdsViaInstant.jdWhole, fx.ccsdsCds.instJdWholeHex, "fromCcsdsCds.jdWhole");
  assertBits(cdsViaInstant.fraction, fx.ccsdsCds.instJdFracHex, "fromCcsdsCds.fraction");
  const leapToCds = leap.toCcsdsCds(
    { kind: "standard1958" },
    s.CdsDayWidth.Bits24,
    s.CdsSubmillisResolution.Picoseconds,
  );
  const cdsFromInstant = s.CcsdsCdsTime.fromInstant(
    leap,
    { kind: "standard1958" },
    s.CdsDayWidth.Bits24,
    s.CdsSubmillisResolution.Picoseconds,
  );
  assert.ok(cdsFromInstant.equals(leapToCds));
  assert.ok(cdsFromInstant.pField().equals(cdsPf));
  assert.equal(cdsFromInstant.pFieldByte(), fx.ccsdsCds.pFieldByte);
  assert.equal(cdsFromInstant.isAgencyEpoch, false);
  assert.equal(cdsFromInstant.dayWidth, s.CdsDayWidth.Bits24);
  assert.equal(cdsFromInstant.submillisResolution, s.CdsSubmillisResolution.Picoseconds);
  assert.equal(cdsFromInstant.epochMjd, 36204);
  assert.deepEqual(cdsFromInstant.epoch, { kind: "standard1958" });
  assert.throws(
    () =>
      s.CcsdsCdsTime.fromInstant(
        gpst,
        { kind: "standard1958" },
        s.CdsDayWidth.Bits24,
        s.CdsSubmillisResolution.Picoseconds,
      ),
    (err) => err.name === "CcsdsTimeError" && err.detail.kind === "UNSUPPORTED_SCALE",
  );
  assert.equal(leapToCds.days, fx.ccsdsCds.toCdsDays);
  assert.equal(leapToCds.millisOfDay, fx.ccsdsCds.toCdsMsOfDay);
  assert.deepEqual(leapToCds.subMillis, {
    kind: "picoseconds",
    value: fx.ccsdsCds.toCdsSubmillisPicos,
  });
  assert.deepEqual(
    Array.from(s.encodeCcsdsCds(leapToCds, true)),
    fx.ccsdsCds.toCdsEncodedWithPField,
  );
  assert.throws(
    () =>
      gpst.toCcsdsCds(
        { kind: "standard1958" },
        s.CdsDayWidth.Bits24,
        s.CdsSubmillisResolution.Picoseconds,
      ),
    (err) => err.name === "CcsdsTimeError",
  );

  // CCSDS CUC (2-octet P-field with agencyReservedBits = 2) + non-consuming CcsdsCucPField
  const cucPf = new s.CcsdsCucPField(true, 5, 4, 2);
  assert.equal(cucPf.agencyReservedBits, 2);
  assert.equal(cucPf.agencyEpoch, true);
  assert.equal(cucPf.coarseOctets, 5);
  assert.equal(cucPf.fineOctets, 4);
  assert.equal(cucPf.tFieldLen(), fx.ccsdsCuc.tFieldLen);
  assert.deepEqual(Array.from(cucPf.toBytes()), fx.ccsdsCuc.pFieldBytes);
  const cucPfDecoded = s.CcsdsCucPField.fromBytes(new Uint8Array(fx.ccsdsCuc.pFieldBytes));
  assert.equal(cucPfDecoded.length, 2);
  assert.ok(cucPfDecoded.pField.equals(cucPf));
  assert.equal(cucPfDecoded.pField.tFieldLen(), fx.ccsdsCuc.tFieldLen);
  assert.throws(
    () => s.CcsdsCucPField.fromBytes(new Uint8Array()),
    (err) => err.name === "CcsdsTimeError" && err.detail.kind === "EMPTY_INPUT",
  );
  assert.throws(
    () => s.CcsdsCucPField.fromBytes(new Uint8Array([0x40])),
    (err) => err.name === "CcsdsTimeError" && err.detail.kind === "UNSUPPORTED_CODE_ID",
  );
  const cuc = new s.CcsdsCucTime(
    { kind: "agency", scale: s.TimeScale.Gpst, epochMjd: 44244 },
    5,
    4,
    5_000_000_123n,
    0x1234_5678n,
  );
  const cucBytes = s.encodeCcsdsCuc(cuc, true);
  assert.deepEqual(Array.from(cucBytes), fx.ccsdsCuc.encodedWithPField);
  const cucRaw = s.encodeCcsdsCuc(cuc, false);
  assert.deepEqual(Array.from(cucRaw), fx.ccsdsCuc.encodedRaw);
  const cucDec = s.decodeCcsdsCuc(cucRaw, cucPf, { scale: s.TimeScale.Gpst, epochMjd: 44244 });
  // cucPf must remain live after decodeCcsdsCuc!
  assert.equal(cucPf.agencyReservedBits, 2);
  const cucInst = cucDec.toInstant();
  assertBits(cucInst.jdWhole, fx.ccsdsCuc.instJdWholeHex, "cucInst.jdWhole");
  assertBits(cucInst.fraction, fx.ccsdsCuc.instJdFracHex, "cucInst.fraction");
  const cucViaInstant = s.ClockInstant.fromCcsdsCuc(cucDec);
  assertBits(cucViaInstant.jdWhole, fx.ccsdsCuc.instJdWholeHex, "fromCcsdsCuc.jdWhole");
  assertBits(cucViaInstant.fraction, fx.ccsdsCuc.instJdFracHex, "fromCcsdsCuc.fraction");
  const gpstToCuc = gpst.toCcsdsCuc(
    { kind: "agency", scale: s.TimeScale.Gpst, epochMjd: 44244 },
    5,
    4,
  );
  const cucFromInstant = s.CcsdsCucTime.fromInstant(
    gpst,
    { kind: "agency", scale: s.TimeScale.Gpst, epochMjd: 44244 },
    5,
    4,
  );
  assert.ok(cucFromInstant.equals(gpstToCuc));
  assert.equal(cucFromInstant.isAgencyEpoch, true);
  assert.equal(cucFromInstant.coarseOctets, 5);
  assert.equal(cucFromInstant.fineOctets, 4);
  assert.equal(cucFromInstant.scale, s.TimeScale.Gpst);
  assert.equal(cucFromInstant.epochMjd, 44244);
  assert.deepEqual(cucFromInstant.epoch, {
    kind: "agency",
    scale: s.TimeScale.Gpst,
    epochMjd: 44244,
  });
  const cucFromInstantPf = cucFromInstant.pField();
  assert.equal(cucFromInstantPf.tFieldLen(), fx.ccsdsCuc.tFieldLen);
  assert.deepEqual(Array.from(cucFromInstantPf.toBytes()), fx.ccsdsCuc.toCucPFieldBytes);
  assert.throws(
    () =>
      s.CcsdsCucTime.fromInstant(
        utcOffset,
        { kind: "agency", scale: s.TimeScale.Gpst, epochMjd: 44244 },
        5,
        4,
      ),
    (err) => err.name === "CcsdsTimeError" && err.detail.kind === "UNSUPPORTED_SCALE",
  );
  assert.throws(
    () =>
      s.CcsdsCucTime.fromInstant(
        gpst,
        { kind: "agency", scale: s.TimeScale.Gpst, epochMjd: 44244 },
        0,
        0,
      ),
    (err) => err.name === "CcsdsTimeError" && err.detail.kind === "INVALID_FORMAT",
  );
  assert.equal(gpstToCuc.coarseSeconds, BigInt(fx.ccsdsCuc.toCucCoarse));
  assert.equal(gpstToCuc.fineFraction, BigInt(fx.ccsdsCuc.toCucFine));
  assert.deepEqual(
    Array.from(s.encodeCcsdsCuc(gpstToCuc, true)),
    fx.ccsdsCuc.toCucEncodedWithPField,
  );
  assert.throws(
    () => utcOffset.toCcsdsCuc({ kind: "agency", scale: s.TimeScale.Gpst, epochMjd: 44244 }, 5, 4),
    (err) => err.name === "CcsdsTimeError",
  );

  // CCSDS errors
  assert.throws(
    () => new s.CcsdsCucPField(true, 5, 4, 4),
    (err) => err.name === "CcsdsTimeError",
  );
  assert.throws(
    () => s.decodeCcsdsCds(new Uint8Array([0x40, 0x00])),
    (err) => err.name === "CcsdsTimeError",
  );
});

test("whole-day split-JD carry, nextIssueDue UTC Date conversion, and empty-column LLS row validation", () => {
  // Whole-day split-JD carry check across the 11:58:51..11:59:22 UTC rollover window:
  // the splits carry it, and TimeScales.fromTtSplit and split-JD almanac calls accept
  // a fraction above one day as well.
  const noonRollover = s.TimeScales.fromUtc(2026, 6, 15, 11, 59, 0.0);
  const ttSplit = noonRollover.ttJdSplit;
  assert.ok(ttSplit.fraction >= 0.0 && ttSplit.fraction < 1e-3);
  const fromTt = s.TimeScales.fromTtSplit(ttSplit.whole - 1, ttSplit.fraction + 1);
  assertBits(
    fromTt.tdbJdSplit.whole,
    f64Hex(noonRollover.tdbJdSplit.whole),
    "fromTt.tdbJdSplit.whole",
  );
  assertBits(
    fromTt.tdbJdSplit.fraction,
    f64Hex(noonRollover.tdbJdSplit.fraction),
    "fromTt.tdbJdSplit.fraction",
  );
  const phaseDeg = s.moonPhaseDegJd(s.AlmanacTimeScale.Tt, ttSplit);
  assert.ok(Number.isFinite(phaseDeg) && phaseDeg >= 0.0 && phaseDeg < 360.0);

  // nextIssueDue reads UTC epoch milliseconds regardless of local TZ
  const issue = s.nextIssueDue("igs_ult", "sp3", new Date("2026-08-04T02:59:59Z"));
  assert.equal(issue.dueAt.toISOString(), "2026-08-04T03:00:00.000Z");

  // Empty-column LLS (n = 0) refuses b.length !== m
  assert.throws(
    () => s.nnls(new Float64Array(0), Float64Array.of(1.0, 2.0), 3, 0),
    (err) => err.name === "LinearLeastSquaresError" && err.detail.kind === "INVALID_ARGUMENT",
  );
  assert.throws(
    () =>
      s.lsqLinearBvls(
        new Float64Array(0),
        Float64Array.of(1.0, 2.0),
        3,
        0,
        new Float64Array(0),
        new Float64Array(0),
      ),
    (err) => err.name === "LinearLeastSquaresError" && err.detail.kind === "INVALID_ARGUMENT",
  );
});
