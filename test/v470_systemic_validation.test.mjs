// Systemic validation across the 4.7 surface: table-driven tests for
// unknown/wrong-mode keys, checked numeric/enum boundaries, split-JD and
// microsecond time handling, engine-consistent error reporting, non-lossy
// handle passing, error/flag preservation, and complete new-surface coverage.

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

function hexToBytes(hex) {
  const out = new Uint8Array(hex.length / 2);
  for (let i = 0; i < out.length; i += 1) {
    out[i] = Number.parseInt(hex.slice(i * 2, i * 2 + 2), 16);
  }
  return out;
}

function f64Hex(v) {
  const buf = new ArrayBuffer(8);
  new DataView(buf).setFloat64(0, v, false);
  return Array.from(new Uint8Array(buf), (b) => b.toString(16).padStart(2, "0")).join("");
}

function hexToF64(hex) {
  const clean = hex.startsWith("0x") ? hex.slice(2) : hex;
  const buf = new ArrayBuffer(8);
  const bytes = new Uint8Array(buf);
  for (let i = 0; i < 8; i += 1) {
    bytes[i] = Number.parseInt(clean.slice(i * 2, i * 2 + 2), 16);
  }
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

const ISS_L1 = "1 25544U 98067A   18184.80969102  .00001614  00000-0  31745-4 0  9993";
const ISS_L2 = "2 25544  51.6414 295.8524 0003435 262.6267 204.2868 15.54005638121106";
const CHASER_L2 = "2 25544  51.6414 295.8524 0003435 262.6267 202.7868 15.64005638121100";

function makeSppFixture() {
  const fused = fixtureJson("core_goldens.json").sppDoppler;
  const receiver = fused.receiverEcefM.map(hexToF64);
  const tRx = hexToF64(fused.tRxJ2000S);
  const observations = fused.observations.map((o) => ({
    satelliteId: o.satelliteId,
    pseudorangeM: hexToF64(o.pseudorangeM),
  }));
  const doppler = fused.doppler.map((d) => ({
    satelliteId: d.satelliteId,
    dopplerHz: hexToF64(d.dopplerHz),
    carrierHz: hexToF64(d.carrierHz),
  }));
  const req = {
    observations,
    tRxJ2000S: tRx,
    tRxSecondOfDayS: 43200,
    dayOfYear: 176,
    initialGuess: [...receiver, 0.0],
    corrections: { ionosphere: false, troposphere: false },
    withGeodetic: true,
  };
  const placement = {
    pseudorangesM: Object.fromEntries(
      observations.map((o) => [o.satelliteId, o.pseudorangeM + 1500.0]),
    ),
  };
  return { req, doppler, placement, tRx };
}

// ============================================================================
// Unknown-key and wrong-mode-key refusal across object-taking entry points
// (including nested objects).
// ============================================================================

test("object inputs: every new/changed entry point refuses unknown keys and wrong-mode keys", () => {
  const fx = fixtureJson("v470_goldens.json");
  using spk = new s.Spk(readFixtureBytes("almanac/almanac_de421.spk"));
  using finals = s.parseFinals2000a(readFixtureBytes("eop/finals2000A_all_excerpt.txt"));
  using c04 = s.parseEop20C04(readFixtureBytes("eop/eopc04_20_excerpt.txt"));
  using leaps = s.parseLeapSecondsList(readFixtureBytes("eop/iers_leap-seconds.list"));
  using sp3 = s.loadSp3(readFixtureBytes("GRG0MGXFIN_20201760000_01D_15M_ORB.SP3"));
  using ephSource = sp3.asEphemerisSource();
  using bcast = s.parseRinexNav(readFixtureBytes("nav/ESBC00DNK_R_20201770000_01D_MN.rnx"));
  using ionex = s.loadIonex(readFixtureBytes("synthetic_2map_7x7.20i"));
  using terrain = s.MmapTerrain.fromBytes(hexToBytes(fx.terrainHorizon.dtedStoreHex));
  using egm = s.egm96Grid();
  using wgsEl = s.GeodesicEllipsoid.wgs84();
  using poly = s.GeodesicPolygon.wgs84();
  poly.addPoint(0, 0);
  poly.addPoint(0, 1);
  using sem = s.GnssAlmanac.parseSem(readFixtureText("gnss_almanac/navcen_2026_w402.al3"), {
    year: 2026,
    month: 6,
    day: 1,
  });
  using g01 = sem.record("G01");
  using erp = s.IgsErpFile.parse(readFixtureText("igs_erp/COD0OPSFIN_20240350000_01D_01D_ERP.ERP"));
  using issTle = new s.Tle(ISS_L1, ISS_L2);
  using issOmm = s.Omm.fromTle(issTle.elements, "ISS");
  using issSat = s.Sgp4Satellite.fromOmm(issOmm);
  using pmRaw = new s.PolarMotionSeriesEarthOrientationProvider([
    s.PolarMotionSample.fromRadians(0, 0, 0),
    s.PolarMotionSample.fromRadians(86400, 0, 0),
  ]);

  const { req: sppReq, doppler, placement } = makeSppFixture();
  const validSpec = {
    latMinDeg: 0,
    lonMinDeg: 0,
    dlatDeg: 1,
    dlonDeg: 1,
    nLat: 2,
    nLon: 2,
  };
  const validSamples = new Float64Array([1, 2, 3, 4]);
  const validAlmanacText = readFixtureText("gnss_almanac/navcen_2026_w402.al3");
  const validYumaText = readFixtureText("gnss_almanac/navcen_2026_w402.alm");
  const validRing = Float64Array.from([0, 0, 0, 2, 2, 2, 2, 0]);
  const validHole = Float64Array.from([0.5, 0.5, 1.5, 0.5, 1.5, 1.5, 0.5, 1.5]);
  const validLin = { kind: "linear", a: [1, 0, 0, 1], b: [1, 2], m: 2, n: 2, x0: [0, 0] };
  const validPoly = { kind: "polynomial", degree: 1, t: [0, 1, 2], y: [1, 3, 5], x0: [0, 0] };
  const validExp = { kind: "exponential", t: [0, 1, 2], y: [2, 3, 5], x0: [1, 0.5, 1] };
  const aLls = new Float64Array([1, 0, 0, 1]);
  const bLls = new Float64Array([1, 2]);
  const lbLls = new Float64Array([0, 0]);
  const ubLls = new Float64Array([5, 5]);
  const hQp = new Float64Array([2, 0, 0, 2]);
  const cQp = new Float64Array([-1, -1]);
  const baseStation = { kind: "terrainSurfaceDeg", latDeg: 36.5, lonDeg: -106.0 };
  const baseHOpts = {
    azimuthStepDeg: 90,
    minRangeM: 500,
    maxRangeM: 2000,
    rangeStepM: 500,
  };

  /** @type {Array<[string, () => unknown]>} */
  const cases = [
    // Almanac split JD objects
    [
      "moonPhaseDegJd unknown key",
      () => s.moonPhaseDegJd(s.AlmanacTimeScale.Tt, { jdWhole: 2460676.5, fraction: 0, bogus: 1 }),
    ],
    [
      "moonPhaseDegSpkJd unknown key",
      () =>
        s.moonPhaseDegSpkJd(spk, s.AlmanacTimeScale.Tdb, {
          jdWhole: 2460676.5,
          fraction: 0,
          bogus: 1,
        }),
    ],
    [
      "seasonsJd unknown key",
      () =>
        s.seasonsJd(
          s.AlmanacTimeScale.Tt,
          { jdWhole: 2460676.5, fraction: 0, bogus: 1 },
          { jdWhole: 2460700.5, fraction: 0 },
          21600,
          1,
        ),
    ],
    [
      "seasonsSpkJd unknown key",
      () =>
        s.seasonsSpkJd(
          spk,
          s.AlmanacTimeScale.Tdb,
          { jdWhole: 2460676.5, fraction: 0 },
          { jdWhole: 2460700.5, fraction: 0, bogus: 1 },
          21600,
          1,
        ),
    ],
    [
      "moonPhasesJd unknown key",
      () =>
        s.moonPhasesJd(
          s.AlmanacTimeScale.Tt,
          { jdWhole: 2460676.5, fraction: 0, bogus: 1 },
          { jdWhole: 2460700.5, fraction: 0 },
          21600,
          1,
        ),
    ],
    [
      "moonPhasesSpkJd unknown key",
      () =>
        s.moonPhasesSpkJd(
          spk,
          s.AlmanacTimeScale.Tdb,
          { jdWhole: 2460676.5, fraction: 0, bogus: 1 },
          { jdWhole: 2460700.5, fraction: 0 },
          21600,
          1,
        ),
    ],
    [
      "lunarSolarEclipsesJd unknown key",
      () =>
        s.lunarSolarEclipsesJd(
          s.AlmanacTimeScale.Tt,
          { jdWhole: 2460740.5, fraction: 0, bogus: 1 },
          { jdWhole: 2460775.5, fraction: 0 },
          21600,
          1,
        ),
    ],
    [
      "lunarSolarEclipsesSpkJd unknown key",
      () =>
        s.lunarSolarEclipsesSpkJd(
          spk,
          s.AlmanacTimeScale.Tdb,
          { jdWhole: 2460740.5, fraction: 0, bogus: 1 },
          { jdWhole: 2460775.5, fraction: 0 },
          21600,
          1,
        ),
    ],

    // EOP conversion options (unknown + cross-mode Finals vs C04)
    ["FinalsTable.toUt1Entries unknown", () => finals.toUt1Entries({ bogus: 1 })],
    [
      "FinalsTable.toUt1Entries wrong-mode C04 key",
      () => finals.toUt1Entries({ usePoleRates: true }),
    ],
    ["FinalsTable.toIers2010Samples unknown", () => finals.toIers2010Samples({ bogus: 1 })],
    [
      "FinalsTable.toIers2010Provider wrong-mode",
      () => finals.toIers2010Provider({ usePoleRates: false }),
    ],
    [
      "FinalsTable.toIers2010ProviderWithLeapSeconds unknown",
      () => finals.toIers2010ProviderWithLeapSeconds(leaps, { bogus: 1 }),
    ],
    [
      "FinalsTable.toPolarMotionSamples unknown",
      () => finals.toPolarMotionSamples(leaps, { bogus: 1 }),
    ],
    [
      "FinalsTable.toPolarMotionProvider unknown",
      () => finals.toPolarMotionProvider(leaps, { bogus: 1 }),
    ],
    [
      "FinalsTable.bracketIers2010Samples unknown",
      () => finals.bracketIers2010Samples(57753, { bogus: 1 }),
    ],
    ["C04Table.toIers2010Samples unknown", () => c04.toIers2010Samples({ bogus: 1 })],
    [
      "C04Table.toIers2010Samples wrong-mode Finals key",
      () => c04.toIers2010Samples({ preferBulletinB: true }),
    ],
    [
      "C04Table.toIers2010Provider wrong-mode Finals key",
      () => c04.toIers2010Provider({ includePredictions: true }),
    ],
    [
      "C04Table.toIers2010ProviderWithLeapSeconds unknown",
      () => c04.toIers2010ProviderWithLeapSeconds(leaps, { bogus: 1 }),
    ],
    [
      "C04Table.bracketIers2010Samples unknown",
      () => c04.bracketIers2010Samples(57753, { bogus: 1 }),
    ],
    [
      "TimeTables constructor Ut1Entry unknown",
      () => new s.TimeTables(leaps, [{ mjd: 60000, ut1Utc: 0, bogus: 1 }]),
    ],
    [
      "TimeTables constructor LeapSecondEntry unknown",
      () => new s.TimeTables([{ mjd: 41317, taiUtc: 10, bogus: 1 }], [{ mjd: 60000, ut1Utc: 0 }]),
    ],
    [
      "TimeTables constructor Ut1Entry wrong-mode taiUtc",
      () => new s.TimeTables(leaps, [{ mjd: 60000, taiUtc: 37 }]),
    ],
    [
      "TimeTables constructor LeapSecondEntry wrong-mode ut1Utc",
      () => new s.TimeTables([{ mjd: 41317, ut1Utc: 0 }], [{ mjd: 60000, ut1Utc: 0 }]),
    ],
    [
      "PolarMotionSeriesEarthOrientationProvider.withTimeTableEntries Ut1Entry unknown",
      () => pmRaw.withTimeTableEntries(leaps, [{ mjd: 60000, ut1Utc: 0, bogus: 1 }]),
    ],
    [
      "PolarMotionSeriesEarthOrientationProvider.withTimeTableEntries LeapSecondEntry unknown",
      () =>
        pmRaw.withTimeTableEntries(
          [{ mjd: 41317, taiUtc: 10, bogus: 1 }],
          [{ mjd: 60000, ut1Utc: 0 }],
        ),
    ],

    // Geodesic polygon options
    ["GeodesicPolygon.computeWith unknown", () => poly.computeWith({ bogus: 1 })],
    ["GeodesicPolygon.testPointWith unknown", () => poly.testPointWith(1, 1, { bogus: 1 })],
    ["GeodesicPolygon.testEdgeWith unknown", () => poly.testEdgeWith(0, 1000, { bogus: 1 })],
    [
      "geodesicPolygonAreaPerimeterWith unknown",
      () => s.geodesicPolygonAreaPerimeterWith(validRing, { bogus: 1 }),
    ],
    [
      "geodesicPolygonWithHolesAreaPerimeterWith unknown",
      () => s.geodesicPolygonWithHolesAreaPerimeterWith(validRing, [validHole], { bogus: 1 }),
    ],
    [
      "GeodesicEllipsoid.polygonAreaPerimeterWith unknown",
      () => wgsEl.polygonAreaPerimeterWith(validRing, { bogus: 1 }),
    ],
    [
      "GeodesicEllipsoid.polygonWithHolesAreaPerimeterWith unknown",
      () => wgsEl.polygonWithHolesAreaPerimeterWith(validRing, [validHole], { bogus: 1 }),
    ],

    // Geoid objects (GeoidGridSpec, GeoidReference, GeoidReferenceFrame, GeoidVerticalDatum)
    [
      "GeoidGrid.fromSamples spec unknown",
      () => s.GeoidGrid.fromSamples({ ...validSpec, bogus: 1 }, validSamples),
    ],
    [
      "GeoidGrid.fromSamples nested reference unknown",
      () =>
        s.GeoidGrid.fromSamples(
          { ...validSpec, reference: { referenceFrame: "wgs84", bogus: 1 } },
          validSamples,
        ),
    ],
    [
      "GeoidGrid.fromSamples nested frame wrong-mode name",
      () =>
        s.GeoidGrid.fromSamples(
          { ...validSpec, reference: { referenceFrame: { kind: "wgs84", name: "x" } } },
          validSamples,
        ),
    ],
    [
      "GeoidGrid.fromSamples nested named frame unknown",
      () =>
        s.GeoidGrid.fromSamples(
          { ...validSpec, reference: { referenceFrame: { kind: "named", name: "X", bogus: 1 } } },
          validSamples,
        ),
    ],
    [
      "GeoidGrid.fromSamples nested datum wrong-mode name",
      () =>
        s.GeoidGrid.fromSamples(
          { ...validSpec, reference: { verticalDatum: { kind: "egm96", name: "x" } } },
          validSamples,
        ),
    ],
    [
      "geoidReferenceFrameDisplay wrong-mode name",
      () => s.geoidReferenceFrameDisplay({ kind: "wgs84", name: "x" }),
    ],
    [
      "geoidVerticalDatumDisplay wrong-mode name",
      () => s.geoidVerticalDatumDisplay({ kind: "egm96", name: "x" }),
    ],
    [
      "GeoidGrid.checkFrameCompatibility unknown",
      () => egm.checkFrameCompatibility({ kind: "wgs84", bogus: 1 }),
    ],

    // GNSS almanac objects + ScaleInstant nested representation
    [
      "GnssAlmanac.parseSem options unknown",
      () =>
        s.GnssAlmanac.parseSem(validAlmanacText, { year: 2026, month: 6, day: 1 }, { bogus: 1 }),
    ],
    [
      "GnssAlmanac.parseYuma options unknown",
      () => s.GnssAlmanac.parseYuma(validYumaText, { year: 2026, month: 6, day: 1 }, { bogus: 1 }),
    ],
    [
      "GnssAlmanac.parseSem civil instant unknown",
      () => s.GnssAlmanac.parseSem(validAlmanacText, { year: 2026, month: 6, day: 1, bogus: 1 }),
    ],
    [
      "GnssAlmanac.parseSem scale instant wrong-mode year",
      () =>
        s.GnssAlmanac.parseSem(validAlmanacText, {
          scale: "UTC",
          representation: { kind: "nanos", nanos: "0" },
          year: 2026,
        }),
    ],
    [
      "GnssAlmanac.parseSem representation wrong-mode jdWhole on nanos",
      () =>
        s.GnssAlmanac.parseSem(validAlmanacText, {
          scale: "UTC",
          representation: { kind: "nanos", nanos: "0", jdWhole: 2451545 },
        }),
    ],
    [
      "GnssAlmanac.parseSem representation wrong-mode nanos on julianDate",
      () =>
        s.GnssAlmanac.parseSem(validAlmanacText, {
          scale: "UTC",
          representation: { kind: "julianDate", jdWhole: 2451545, fraction: 0, nanos: "0" },
        }),
    ],
    ["GnssAlmanac.toSem options unknown", () => sem.toSem("A", { bogus: 1 })],
    ["GnssAlmanac.toYuma options unknown", () => sem.toYuma({ bogus: 1 })],
    ["AlmanacRecord ctor fields unknown", () => new s.AlmanacRecord("G01", 2421, 0, { bogus: 1 })],
    [
      "AlmanacRecord.fromObject unknown",
      () => s.AlmanacRecord.fromObject({ satellite: "G01", week: 2421, toaS: 0, bogus: 1 }),
    ],
    [
      "AlmanacRecord.satelliteStateAt nested representation unknown",
      () =>
        g01.satelliteStateAt({
          scale: "UTC",
          representation: { kind: "julianDate", jdWhole: 2461192.5, fraction: 0, bogus: 1 },
        }),
    ],

    // IGS ERP options + ScaleInstant nested representation
    [
      "IgsErpFile.evaluateAtUtcMjd options unknown",
      () => erp.evaluateAtUtcMjd(60344.25, { bogus: 1 }),
    ],
    [
      "IgsErpFile.evaluate nested representation wrong-mode",
      () =>
        erp.evaluate({
          scale: "UTC",
          representation: { kind: "nanos", nanos: "0", fraction: 0.5 },
        }),
    ],
    [
      "IgsErpFile.evaluateWithOptions options unknown",
      () => erp.evaluateWithOptions({ year: 2024, month: 2, day: 4 }, { bogus: 1 }),
    ],

    // ILS options
    [
      "lambdaIlsSearchWithOptions unknown",
      () => s.lambdaIlsSearchWithOptions(new Float64Array([1.1]), [[1]], 3.0, { bogus: 1 }),
    ],

    // Linear least squares + NNLS + QP
    [
      "lsqLinearBvls options unknown",
      () => s.lsqLinearBvls(aLls, bLls, 2, 2, lbLls, ubLls, { bogus: 1 }),
    ],
    [
      "lsqLinearBvls start wrong-mode active on parameters",
      () =>
        s.lsqLinearBvls(aLls, bLls, 2, 2, lbLls, ubLls, {
          start: { kind: "parameters", values: [0, 0], active: [0, 0] },
        }),
    ],
    [
      "lsqLinearBvls start wrong-mode values on activeMask",
      () =>
        s.lsqLinearBvls(aLls, bLls, 2, 2, lbLls, ubLls, {
          start: { kind: "activeMask", active: [0, 0], values: [0, 0] },
        }),
    ],
    ["nnlsWithOptions unknown", () => s.nnlsWithOptions(aLls, bLls, 2, 2, { bogus: 1 })],
    [
      "nnlsWithOptions wrong-mode BVLS tol",
      () => s.nnlsWithOptions(aLls, bLls, 2, 2, { tol: 1e-8 }),
    ],
    [
      "nnlsWithOptions start unknown",
      () =>
        s.nnlsWithOptions(aLls, bLls, 2, 2, {
          start: { kind: "parameters", values: [0, 0], bogus: 1 },
        }),
    ],
    [
      "solveDenseQp eq unknown",
      () => s.solveDenseQp(hQp, cQp, { matrix: [1, 1], rhs: [1], bogus: 1 }, null, lbLls, ubLls),
    ],
    [
      "solveDenseQp ineq unknown",
      () => s.solveDenseQp(hQp, cQp, null, { matrix: [1, 0], rhs: [0], bogus: 1 }, lbLls, ubLls),
    ],
    [
      "solveDenseQp options unknown",
      () => s.solveDenseQp(hQp, cQp, null, null, lbLls, ubLls, { bogus: 1 }),
    ],

    // NMEA options + writers + nested time & checksum
    [
      "parseNmeaMessage options unknown",
      () => s.parseNmeaMessage("$GPHDT,1.0,T*00\r\n", { bogus: 1 }),
    ],
    [
      "parseNmeaMessages options unknown",
      () => s.parseNmeaMessages(new Uint8Array(), { bogus: 1 }),
    ],
    ["parseNmeaMessagesStr options unknown", () => s.parseNmeaMessagesStr("", { bogus: 1 })],
    ["nmeaWriteGns unknown", () => s.nmeaWriteGns({ bogus: 1 })],
    [
      "nmeaWriteGns nested time unknown",
      () => s.nmeaWriteGns({ time: { hour: 12, minute: 0, second: 0, bogus: 1 } }),
    ],
    ["nmeaWriteHdt unknown", () => s.nmeaWriteHdt({ bogus: 1 })],
    ["nmeaWriteThs unknown", () => s.nmeaWriteThs({ bogus: 1 })],
    ["nmeaWriteRot unknown", () => s.nmeaWriteRot({ bogus: 1 })],
    ["nmeaWriteVtg unknown", () => s.nmeaWriteVtg({ bogus: 1 })],
    ["nmeaWriteGst unknown", () => s.nmeaWriteGst({ bogus: 1 })],
    [
      "nmeaWriteGst nested time unknown",
      () => s.nmeaWriteGst({ time: { hour: 12, minute: 0, second: 0, bogus: 1 } }),
    ],
    ["nmeaWriteProprietary unknown", () => s.nmeaWriteProprietary({ talker: "PUBX", bogus: 1 })],
    [
      "nmeaWriteProprietary checksum missing wrong-mode value",
      () =>
        s.nmeaWriteProprietary({
          talker: "PUBX",
          fields: ["00"],
          checksum: { kind: "missing", value: 99 },
        }),
    ],
    [
      "nmeaWriteProprietary checksum missing unknown",
      () =>
        s.nmeaWriteProprietary({
          talker: "PUBX",
          fields: ["00"],
          checksum: { kind: "missing", bogus: 1 },
        }),
    ],
    [
      "nmeaWriteProprietary checksum valid unknown",
      () =>
        s.nmeaWriteProprietary({
          talker: "PUBX",
          fields: ["00"],
          checksum: { kind: "valid", value: 0x33, bogus: 1 },
        }),
    ],

    // Relpos options
    [
      "RtklibRelpos ctor options unknown",
      () => new s.RtklibRelpos({ hydrostaticTroposphere: false, bogus: 1 }),
    ],

    // SBAS IonoGrid ctor + SppRequest.sbasIono plain
    [
      "SbasIonoGrid ctor igp unknown",
      () =>
        new s.SbasIonoGrid([{ latDeg: 0, lonDeg: 0, verticalDelayM: 1, t0J2000S: 0, bogus: 1 }], 0),
    ],
    [
      "solveSpp sbasIono unknown",
      () => sp3.solveSpp({ ...sppReq, sbasIono: { iodi: 0, igps: [], bogus: 1 } }),
    ],
    [
      "solveSpp sbasIono.igps[0] unknown",
      () =>
        sp3.solveSpp({
          ...sppReq,
          sbasIono: {
            iodi: 0,
            igps: [{ latDeg: 0, lonDeg: 0, verticalDelayM: 1, t0J2000S: 0, bogus: 1 }],
          },
        }),
    ],

    // SPP placement & Doppler with options: policy fields + top-level + nested objects
    [
      "solveSppWithPlacementPseudoranges rejects a text as coarseSearchSeeds",
      () =>
        s.solveSppWithPlacementPseudoranges(
          ephSource,
          { ...sppReq, coarseSearchSeeds: "4" },
          placement,
        ),
    ],
    [
      "solveSppWithPlacementPseudoranges validation unknown maxPdop",
      () =>
        s.solveSppWithPlacementPseudoranges(
          ephSource,
          { ...sppReq, validation: { maxPDOP: 10 } },
          placement,
        ),
    ],
    [
      "solveSppWithPlacementPseudoranges validation unknown maxGdop",
      () =>
        s.solveSppWithPlacementPseudoranges(
          ephSource,
          { ...sppReq, validation: { maxGDOP: 30 } },
          placement,
        ),
    ],
    [
      "Sp3.solveSppWithPlacementPseudoranges validation unknown maxPdop",
      () =>
        sp3.solveSppWithPlacementPseudoranges(
          { ...sppReq, validation: { maxPDOP: 10 } },
          placement,
        ),
    ],
    [
      "BroadcastEphemeris.solveSppWithPlacementPseudoranges rejects a text as coarseSearchSeeds",
      () =>
        bcast.solveSppWithPlacementPseudoranges({ ...sppReq, coarseSearchSeeds: "2" }, placement),
    ],
    [
      "solveSppWithPlacementPseudoranges request unknown",
      () => s.solveSppWithPlacementPseudoranges(ephSource, { ...sppReq, bogus: 1 }, placement),
    ],
    [
      "solveSppWithPlacementPseudoranges nested observation unknown",
      () =>
        s.solveSppWithPlacementPseudoranges(
          ephSource,
          { ...sppReq, observations: [{ ...sppReq.observations[0], bogus: 1 }] },
          placement,
        ),
    ],
    [
      "solveSppWithPlacementPseudoranges nested corrections unknown",
      () =>
        s.solveSppWithPlacementPseudoranges(
          ephSource,
          { ...sppReq, corrections: { ionosphere: false, bogus: 1 } },
          placement,
        ),
    ],
    [
      "solveSppWithPlacementPseudoranges nested klobuchar unknown",
      () =>
        s.solveSppWithPlacementPseudoranges(
          ephSource,
          { ...sppReq, klobuchar: { alpha: [0, 0, 0, 0], bogus: 1 } },
          placement,
        ),
    ],
    [
      "solveSppWithPlacementPseudoranges nested met unknown",
      () =>
        s.solveSppWithPlacementPseudoranges(
          ephSource,
          {
            ...sppReq,
            met: { pressureHpa: 1013.25, temperatureK: 288.15, relativeHumidity: 0.5, bogus: 1 },
          },
          placement,
        ),
    ],
    [
      "solveSppWithPlacementPseudoranges nested robust unknown",
      () =>
        s.solveSppWithPlacementPseudoranges(
          ephSource,
          { ...sppReq, robust: { huberK: 1.5, bogus: 1 } },
          placement,
        ),
    ],
    [
      "solveSppWithPlacementPseudoranges placement unknown",
      () => s.solveSppWithPlacementPseudoranges(ephSource, sppReq, { ...placement, bogus: 1 }),
    ],
    [
      "solveSppWithDopplerVelocityWithOptions rejects a text as coarseSearchSeeds",
      () =>
        s.solveSppWithDopplerVelocityWithOptions(
          ephSource,
          { ...sppReq, coarseSearchSeeds: "4" },
          doppler,
        ),
    ],
    [
      "solveSppWithDopplerVelocityWithOptions validation unknown maxPdop",
      () =>
        s.solveSppWithDopplerVelocityWithOptions(
          ephSource,
          { ...sppReq, validation: { maxPDOP: 10 } },
          doppler,
        ),
    ],
    [
      "solveSppWithDopplerVelocityWithOptions validation unknown maxGdop",
      () =>
        s.solveSppWithDopplerVelocityWithOptions(
          ephSource,
          { ...sppReq, validation: { maxGDOP: 30 } },
          doppler,
        ),
    ],
    [
      "Sp3.solveSppWithDopplerVelocityWithOptions validation unknown maxPdop",
      () =>
        sp3.solveSppWithDopplerVelocityWithOptions(
          { ...sppReq, validation: { maxPDOP: 10 } },
          doppler,
        ),
    ],
    [
      "BroadcastEphemeris.solveSppWithDopplerVelocityWithOptions rejects a text as coarseSearchSeeds",
      () =>
        bcast.solveSppWithDopplerVelocityWithOptions(
          { ...sppReq, coarseSearchSeeds: "2" },
          doppler,
        ),
    ],
    [
      "solveSppWithDopplerVelocityWithOptions request unknown",
      () => s.solveSppWithDopplerVelocityWithOptions(ephSource, { ...sppReq, bogus: 1 }, doppler),
    ],
    [
      "solveSppWithDopplerVelocityWithOptions doppler row unknown",
      () =>
        s.solveSppWithDopplerVelocityWithOptions(ephSource, sppReq, [{ ...doppler[0], bogus: 1 }]),
    ],
    [
      "solveSppWithDopplerVelocityWithOptions options unknown",
      () => s.solveSppWithDopplerVelocityWithOptions(ephSource, sppReq, doppler, { bogus: 1 }),
    ],

    // TCA catalog screening (entries, elements, window, options, finder)
    [
      "screenTcaCatalog entry unknown",
      () =>
        s.screenTcaCatalog(
          [{ name: "ISS", tle: issTle, bogus: 1 }],
          { startJd: issTle.epochJd, durationSeconds: 60 },
          10,
        ),
    ],
    [
      "screenTcaCatalog entry wrong-mode lines + tle",
      () =>
        s.screenTcaCatalog(
          [{ name: "ISS", line1: ISS_L1, line2: ISS_L2, tle: issTle }],
          { startJd: issTle.epochJd, durationSeconds: 60 },
          10,
        ),
    ],
    [
      "screenTcaCatalog entry wrong-mode satellite + elements",
      () =>
        s.screenTcaCatalog(
          [{ name: "ISS", satellite: issSat, elements: issTle.elementSet }],
          { startJd: issTle.epochJd, durationSeconds: 60 },
          10,
        ),
    ],
    [
      "screenTcaCatalog nested elements unknown",
      () =>
        s.screenTcaCatalog(
          [{ name: "ISS", elements: { ...issTle.elementSet, bogusKey: 123 } }],
          { startJd: issTle.epochJd, durationSeconds: 60 },
          10,
        ),
    ],
    [
      "screenTcaCatalog window unknown",
      () =>
        s.screenTcaCatalog(
          [{ name: "ISS", tle: issTle }],
          { startJd: issTle.epochJd, durationSeconds: 60, bogus: 1 },
          10,
        ),
    ],
    [
      "screenTcaCatalog window wrong-mode startUnixUs + startJd",
      () =>
        s.screenTcaCatalog(
          [{ name: "ISS", tle: issTle }],
          { startUnixUs: 0n, endUnixUs: 60_000_000n, startJd: issTle.epochJd },
          10,
        ),
    ],
    [
      "screenTcaCatalog window wrong-mode durationSeconds + endJd",
      () =>
        s.screenTcaCatalog(
          [{ name: "ISS", tle: issTle }],
          { startJd: issTle.epochJd, endJd: issTle.epochJd, durationSeconds: 60 },
          10,
        ),
    ],
    [
      "screenTcaCatalog options unknown",
      () =>
        s.screenTcaCatalog(
          [{ name: "ISS", tle: issTle }],
          { startJd: issTle.epochJd, durationSeconds: 60 },
          10,
          { bogus: 1 },
        ),
    ],
    [
      "screenTcaCatalog nested options.finder unknown",
      () =>
        s.screenTcaCatalog(
          [{ name: "ISS", tle: issTle }],
          { startJd: issTle.epochJd, durationSeconds: 60 },
          10,
          { finder: { coarseStepSeconds: 10, bogus: 1 } },
        ),
    ],

    // Terrain horizon station + options
    [
      "HorizonMask.compute itrf wrong-mode positionM + xM",
      () =>
        s.HorizonMask.compute(
          terrain,
          { kind: "itrf", positionM: [4e6, 0, 4e6], xM: null },
          baseHOpts,
        ),
    ],
    [
      "HorizonMask.compute itrf wrong-mode latRad",
      () =>
        s.HorizonMask.compute(
          terrain,
          { kind: "itrf", xM: 4e6, yM: 0, zM: 4e6, latRad: 0 },
          baseHOpts,
        ),
    ],
    [
      "HorizonMask.compute geodetic wrong-mode latDeg",
      () =>
        s.HorizonMask.compute(
          terrain,
          { kind: "geodetic", latRad: 0.6, lonRad: -1.8, heightM: 2000, latDeg: 36 },
          baseHOpts,
        ),
    ],
    [
      "HorizonMask.compute terrainSurface wrong-mode heightM",
      () =>
        s.HorizonMask.compute(
          terrain,
          { kind: "terrainSurface", latRad: 0.6, lonRad: -1.8, heightM: 0 },
          baseHOpts,
        ),
    ],
    [
      "HorizonMask.compute terrainSurfaceDeg unknown",
      () => s.HorizonMask.compute(terrain, { ...baseStation, bogus: 1 }, baseHOpts),
    ],
    [
      "horizonMask options unknown",
      () => s.horizonMask(terrain, baseStation, { ...baseHOpts, bogus: 1 }),
    ],
    [
      "horizonMask both options.earthModel and explicit earthModel",
      () =>
        s.horizonMask(
          terrain,
          baseStation,
          { ...baseHOpts, earthModel: egm },
          "wgs84Egm96OneDegree",
        ),
    ],

    // TRLS leastSquares & leastSquaresDropOne (unknown + wrong-mode)
    ["leastSquares linear unknown", () => s.leastSquares({ ...validLin, bogus: 1 })],
    ["leastSquares linear wrong-mode degree", () => s.leastSquares({ ...validLin, degree: 2 })],
    ["leastSquares linear wrong-mode t", () => s.leastSquares({ ...validLin, t: [0, 1] })],
    ["leastSquares polynomial unknown", () => s.leastSquares({ ...validPoly, bogus: 1 })],
    ["leastSquares polynomial wrong-mode m", () => s.leastSquares({ ...validPoly, m: 3 })],
    ["leastSquares exponential unknown", () => s.leastSquares({ ...validExp, bogus: 1 })],
    [
      "leastSquares exponential wrong-mode degree",
      () => s.leastSquares({ ...validExp, degree: 1 }),
    ],
    [
      "leastSquares wrong-mode both xScale and xScaleValues",
      () => s.leastSquares({ ...validLin, xScale: "unit", xScaleValues: [1, 1] }),
    ],
    ["leastSquaresDropOne linear unknown", () => s.leastSquaresDropOne({ ...validLin, bogus: 1 })],
    [
      "leastSquaresDropOne linear wrong-mode degree",
      () => s.leastSquaresDropOne({ ...validLin, degree: 2 }),
    ],
  ];

  for (const [label, fn] of cases) {
    assert.throws(
      fn,
      (err) => {
        assert.equal(
          err instanceof TypeError,
          true,
          `${label}: expected TypeError, got ${err?.name ?? typeof err}: ${err?.message ?? err}`,
        );
        assert.doesNotMatch(
          err.message,
          /is not a function|is not a constructor|Cannot read properties|Cannot destructure|undefined is not/i,
          `${label}: unexpected JS runtime TypeError: ${err.message}`,
        );
        return true;
      },
      `expected validation TypeError for: ${label}`,
    );
  }

  // IONEX slant batch returns per-row invalid_input refusal on unknown key
  const ionexRes = ionex.slantDelaysBatchResults([
    {
      latDeg: 35,
      lonDeg: -105,
      azimuthDeg: 45,
      elevationDeg: 10,
      epochJ2000S: 646275600,
      frequencyHz: 1575.42e6,
      bogus: 1,
    },
  ]);
  assert.equal(ionexRes[0].isOk, false);
  assert.equal(ionexRes[0].refusal.kind, "INVALID_INPUT");
  assert.match(ionexRes[0].refusal.message, /bogus/);
});

// ============================================================================
// Numeric and enum boundary validation across integer, count, index, and enum
// parameters.
// ============================================================================

test("numeric and enum inputs: reject NaN, Inf, fractions, negatives, and overflow with RangeError", () => {
  using spk = new s.Spk(readFixtureBytes("almanac/almanac_de421.spk"));
  using gravity = s.ZonalHarmonics.earth();
  using initState = new s.CartesianState(
    0,
    new Float64Array([6878.137, 120, -45]),
    new Float64Array([-0.08, 4.75, 5.95]),
  );
  using convOpts = new s.MeanConversionOptions(1e-11, 100);
  using circ = new s.CircularElements(7100, 0.001, -0.001, 0.9, 1.1, 0.4);
  using tables = s.TimeTables.embedded();
  using finals = s.parseFinals2000a(readFixtureBytes("eop/finals2000A_all_excerpt.txt"));
  using c04 = s.parseEop20C04(readFixtureBytes("eop/eopc04_20_excerpt.txt"));
  using leaps = s.parseLeapSecondsList(readFixtureBytes("eop/iers_leap-seconds.list"));
  using egm = s.egm96Grid();
  using gtxGrid = s.GeoidGrid.fromProjGtx(readFixtureBytes("geoid/geoid18_prvi_window.gtx"));
  using bcast = s.parseRinexNav(readFixtureBytes("nav/ESBC00DNK_R_20201770000_01D_MN.rnx"));
  const bdsRec = bcast.records.find((r) => r.satellite.startsWith("C"));
  using gd = bdsRec.groupDelays;
  using sem = s.GnssAlmanac.parseSem(readFixtureText("gnss_almanac/navcen_2026_w402.al3"), {
    year: 2026,
    month: 6,
    day: 1,
  });
  using g01 = sem.record("G01");
  using erp = s.IgsErpFile.parse(readFixtureText("igs_erp/COD0OPSFIN_20240350000_01D_01D_ERP.ERP"));
  using sbasStore = new s.SbasCorrectionStore();
  using sbasGrid = new s.SbasIonoGrid([], 0);
  using rxGeo = new s.Wgs84Geodetic(0.7, 0.1, 50);

  const BAD_ENUM_OR_UNSIGNED = [Number.NaN, Infinity, -Infinity, 1.5, -1, 999];
  const BAD_I32 = [Number.NaN, Infinity, -Infinity, 1.5, 3e9, -3e9];
  const BAD_U8 = [Number.NaN, Infinity, -Infinity, 1.5, -1, 256];
  const BAD_U16 = [Number.NaN, Infinity, -Infinity, 1.5, -1, 65536];
  const BAD_U32 = [Number.NaN, Infinity, -Infinity, 1.5, -1, 4294967296];
  const jd0 = [2460676.5, 0];
  const jd1 = [2460700.5, 0];
  const al3Text = readFixtureText("gnss_almanac/navcen_2026_w402.al3");
  const yumaText = readFixtureText("gnss_almanac/navcen_2026_w402.alm");

  /** @type {Array<[string, number[], (v: number) => unknown]>} */
  const params = [
    // almanac.rs
    ["almanacTimeScaleLabel(scale)", BAD_ENUM_OR_UNSIGNED, (v) => s.almanacTimeScaleLabel(v)],
    ["seasonsJd(scale)", BAD_ENUM_OR_UNSIGNED, (v) => s.seasonsJd(v, jd0, jd1, 21600, 1)],
    [
      "seasonsSpkJd(scale)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => s.seasonsSpkJd(spk, v, jd0, jd1, 21600, 1),
    ],
    ["moonPhasesJd(scale)", BAD_ENUM_OR_UNSIGNED, (v) => s.moonPhasesJd(v, jd0, jd1, 21600, 1)],
    [
      "moonPhasesSpkJd(scale)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => s.moonPhasesSpkJd(spk, v, jd0, jd1, 21600, 1),
    ],
    ["moonPhaseDegJd(scale)", BAD_ENUM_OR_UNSIGNED, (v) => s.moonPhaseDegJd(v, jd0)],
    ["moonPhaseDegSpkJd(scale)", BAD_ENUM_OR_UNSIGNED, (v) => s.moonPhaseDegSpkJd(spk, v, jd0)],
    [
      "lunarSolarEclipsesJd(scale)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => s.lunarSolarEclipsesJd(v, jd0, jd1, 21600, 1),
    ],
    [
      "lunarSolarEclipsesSpkJd(scale)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => s.lunarSolarEclipsesSpkJd(spk, v, jd0, jd1, 21600, 1),
    ],

    // analytic.rs
    [
      "ecksteinHechlerTermsLabel(terms)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => s.ecksteinHechlerTermsLabel(v),
    ],
    [
      "EcksteinHechlerPropagator.newWithTerms(terms)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => s.EcksteinHechlerPropagator.newWithTerms(initState, gravity, convOpts, v),
    ],
    [
      "EcksteinHechlerPropagator.fromMeanElementsWithTerms(terms)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => s.EcksteinHechlerPropagator.fromMeanElementsWithTerms(0, circ, gravity, v),
    ],
    [
      "ecksteinHechlerMeanElementsWithTerms(terms)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => s.ecksteinHechlerMeanElementsWithTerms(initState, gravity, convOpts, v),
    ],
    [
      "ecksteinHechlerOsculatingElementsWithTerms(terms)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => s.ecksteinHechlerOsculatingElementsWithTerms(circ, gravity, v),
    ],

    // data_distribution.rs
    [
      "earthOrientationProductCode(product)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => s.earthOrientationProductCode(v),
    ],
    [
      "earthOrientationFilename(product)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => s.earthOrientationFilename(v),
    ],
    [
      "earthOrientationArchiveUrl(product)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => s.earthOrientationArchiveUrl(v),
    ],
    [
      "earthOrientationCacheRelpath(product)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => s.earthOrientationCacheRelpath(v),
    ],

    // eop.rs
    ["eopFlagLabel(flag)", BAD_ENUM_OR_UNSIGNED, (v) => s.eopFlagLabel(v)],
    ["finalsValueSourceLabel(source)", BAD_ENUM_OR_UNSIGNED, (v) => s.finalsValueSourceLabel(v)],
    [
      "celestialPoleConventionLabel(conv)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => s.celestialPoleConventionLabel(v),
    ],
    ["missingFieldPolicyLabel(policy)", BAD_ENUM_OR_UNSIGNED, (v) => s.missingFieldPolicyLabel(v)],
    ["c04SeriesLabel(series)", BAD_ENUM_OR_UNSIGNED, (v) => s.c04SeriesLabel(v)],
    [
      "leapSecondFileFormatLabel(format)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => s.leapSecondFileFormatLabel(v),
    ],
    ["FinalsTable.rowAt(index)", BAD_U32, (v) => finals.rowAt(v)],
    ["FinalsTable.resolvedUt1UtcSAt(index)", BAD_U32, (v) => finals.resolvedUt1UtcSAt(v)],
    [
      "FinalsTable.resolvedPolarMotionArcsecAt(index)",
      BAD_U32,
      (v) => finals.resolvedPolarMotionArcsecAt(v),
    ],
    [
      "FinalsTable.resolvedCelestialPoleIau2000aMasAt(index)",
      BAD_U32,
      (v) => finals.resolvedCelestialPoleIau2000aMasAt(v),
    ],
    [
      "FinalsTable.resolvedCelestialPoleIau1980MasAt(index)",
      BAD_U32,
      (v) => finals.resolvedCelestialPoleIau1980MasAt(v),
    ],
    [
      "FinalsTable.bracketIers2010Samples(mjdUtc)",
      BAD_I32,
      (v) => finals.bracketIers2010Samples(v),
    ],
    ["C04Table.rowAt(index)", BAD_U32, (v) => c04.rowAt(v)],
    ["C04Table.bracketIers2010Samples(mjdUtc)", BAD_I32, (v) => c04.bracketIers2010Samples(v)],
    ["LeapSecondFile.entryAt(index)", BAD_U32, (v) => leaps.entryAt(v)],
    ["LeapSecondFile.isExpiredAtMjd(mjd)", BAD_I32, (v) => leaps.isExpiredAtMjd(v)],
    ["LeapSecondFile.expirationStatusAtMjd(mjd)", BAD_I32, (v) => leaps.expirationStatusAtMjd(v)],

    // frame_catalog.rs
    ["tectonicPlateCode(plate)", BAD_ENUM_OR_UNSIGNED, (v) => s.tectonicPlateCode(v)],
    ["tectonicPlateName(plate)", BAD_ENUM_OR_UNSIGNED, (v) => s.tectonicPlateName(v)],
    ["plateMotionModelLabel(model)", BAD_ENUM_OR_UNSIGNED, (v) => s.plateMotionModelLabel(v)],
    [
      "plateMotionModelReferenceFrame(model)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => s.plateMotionModelReferenceFrame(v),
    ],
    [
      "plateMotionModelProvenance(model)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => s.plateMotionModelProvenance(v),
    ],
    ["plateMotionPoles(model)", BAD_ENUM_OR_UNSIGNED, (v) => s.plateMotionPoles(v)],
    [
      "plateRotationPole(plate)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => s.plateRotationPole(v, s.PlateMotionModel.Itrf2020Pmm),
    ],
    [
      "plateRotationPole(model)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => s.plateRotationPole(s.TectonicPlate.Eurasia, v),
    ],
    [
      "plateMotionOriginRateBias(model)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => s.plateMotionOriginRateBias(v),
    ],
    [
      "plateVelocity(plate)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => s.plateVelocity(new Float64Array([4e6, 0, 4e6]), v, s.PlateMotionModel.Itrf2020Pmm),
    ],
    [
      "plateVelocity(model)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => s.plateVelocity(new Float64Array([4e6, 0, 4e6]), s.TectonicPlate.Eurasia, v),
    ],
    [
      "plateVelocityEnu(plate)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => s.plateVelocityEnu(new Float64Array([4e6, 0, 4e6]), v, s.PlateMotionModel.Itrf2020Pmm),
    ],
    [
      "plateDisplacement(model)",
      BAD_ENUM_OR_UNSIGNED,
      (v) =>
        s.plateDisplacement(
          new Float64Array([4e6, 0, 4e6]),
          s.TectonicPlate.Eurasia,
          v,
          2020,
          2025,
        ),
    ],
    [
      "propagatePositionOnPlate(plate)",
      BAD_ENUM_OR_UNSIGNED,
      (v) =>
        s.propagatePositionOnPlate(
          new Float64Array([4e6, 0, 4e6]),
          v,
          s.PlateMotionModel.Itrf2020Pmm,
          2020,
          2025,
        ),
    ],
    [
      "transformBetweenEpochs(fromFrame)",
      BAD_ENUM_OR_UNSIGNED,
      (v) =>
        s.transformBetweenEpochs(
          new Float64Array([4e6, 0, 4e6]),
          v,
          2010,
          s.TerrestrialFrame.Itrf2020,
          2025,
          s.TectonicPlate.Eurasia,
          s.PlateMotionModel.Itrf2020Pmm,
        ),
    ],

    // frames.rs (TimeScales constructors)
    ["TimeScales.fromUtc(year)", BAD_I32, (v) => s.TimeScales.fromUtc(v, 1, 1)],
    ["TimeScales.fromUtc(month)", BAD_I32, (v) => s.TimeScales.fromUtc(2024, v, 1)],
    ["TimeScales.fromUtc(day)", BAD_I32, (v) => s.TimeScales.fromUtc(2024, 1, v)],
    ["TimeScales.fromUtc(hour)", BAD_I32, (v) => s.TimeScales.fromUtc(2024, 1, 1, v, 0, 0)],
    ["TimeScales.fromUtc(minute)", BAD_I32, (v) => s.TimeScales.fromUtc(2024, 1, 1, 0, v, 0)],
    [
      "TimeScales.fromUtcWithTables(year)",
      BAD_I32,
      (v) => s.TimeScales.fromUtcWithTables(v, 1, 1, 0, 0, 0, tables),
    ],
    [
      "TimeScales.fromScale(scale)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => s.TimeScales.fromScale(v, 2024, 1, 1),
    ],
    [
      "TimeScales.fromScale(year)",
      BAD_I32,
      (v) => s.TimeScales.fromScale(s.TimeScale.Gpst, v, 1, 1),
    ],
    [
      "TimeScales.fromScaleWithTables(scale)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => s.TimeScales.fromScaleWithTables(v, 2024, 1, 1, 0, 0, 0, tables),
    ],
    [
      "TimeScales.fromScaleWithTables(day)",
      BAD_I32,
      (v) => s.TimeScales.fromScaleWithTables(s.TimeScale.Gpst, 2024, 1, v, 0, 0, 0, tables),
    ],

    // geoid.rs (new + touched 4.6.0 constructors)
    ["geoidInterpolationLabel(method)", BAD_ENUM_OR_UNSIGNED, (v) => s.geoidInterpolationLabel(v)],
    [
      "geoidLengthUnitToMetersFactor(unit)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => s.geoidLengthUnitToMetersFactor(v),
    ],
    [
      "geoidReferenceFrameFromTerrestrialFrame(frame)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => s.geoidReferenceFrameFromTerrestrialFrame(v),
    ],
    [
      "GeoidGrid.new(nLat)",
      BAD_U32,
      (v) => new s.GeoidGrid(0, 0, 1, 1, v, 2, new Float64Array([1, 2, 3, 4])),
    ],
    [
      "GeoidGrid.new(nLon)",
      BAD_U32,
      (v) => new s.GeoidGrid(0, 0, 1, 1, 2, v, new Float64Array([1, 2, 3, 4])),
    ],
    [
      "GeoidGrid.newCellCentered(nLat)",
      BAD_U32,
      (v) => s.GeoidGrid.newCellCentered(0, 0, 1, 1, v, 2, new Float64Array([1, 2, 3, 4])),
    ],
    [
      "GeoidGrid.newCellCentered(nLon)",
      BAD_U32,
      (v) => s.GeoidGrid.newCellCentered(0, 0, 1, 1, 2, v, new Float64Array([1, 2, 3, 4])),
    ],
    [
      "GeoidGrid.fromEgm2008Raster(spacing)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => s.GeoidGrid.fromEgm2008Raster(new Uint8Array(8), v),
    ],
    [
      "GeoidGrid.fromEgm2008RasterWindow(spacing)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => s.GeoidGrid.fromEgm2008RasterWindow(new Uint8Array(8), v, 0, 1, 0, 1),
    ],
    ["GeoidGrid.isNodata(row)", BAD_U32, (v) => gtxGrid.isNodata(v, 0)],
    ["GeoidGrid.sampleM(col)", BAD_U32, (v) => gtxGrid.sampleM(0, v)],
    [
      "GeoidGrid.undulationCheckedDeg(method)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => egm.undulationCheckedDeg(40, -105, v),
    ],

    // gnss_almanac.rs
    ["almanacFormatLabel(format)", BAD_ENUM_OR_UNSIGNED, (v) => s.almanacFormatLabel(v)],
    ["almanacHealthLabel(health)", BAD_ENUM_OR_UNSIGNED, (v) => s.almanacHealthLabel(v)],
    ["resolveWeekRollover(rawWeek)", BAD_U32, (v) => s.resolveWeekRollover(v, 2421, 1024)],
    ["resolveWeekRollover(referenceWeek)", BAD_U32, (v) => s.resolveWeekRollover(402, v, 1024)],
    ["resolveWeekRollover(modulus)", BAD_U32, (v) => s.resolveWeekRollover(402, 2421, v)],
    ["decodeGpsAlmanacHealth(raw)", BAD_U8, (v) => s.decodeGpsAlmanacHealth(v)],
    ["decodeQzssAlmanacHealth(raw)", BAD_U8, (v) => s.decodeQzssAlmanacHealth(v)],
    ["AlmanacRecord.new(week)", BAD_U32, (v) => new s.AlmanacRecord("G01", v, 0)],
    ["AlmanacRecord.withSemMetadata(svn)", BAD_U16, (v) => g01.withSemMetadata(v, 0, 0)],
    ["AlmanacRecord.withSemMetadata(ura)", BAD_U8, (v) => g01.withSemMetadata(70, v, 0)],
    ["AlmanacRecord.withSemMetadata(config)", BAD_U8, (v) => g01.withSemMetadata(70, 0, v)],
    ["GnssAlmanac.new(format)", BAD_ENUM_OR_UNSIGNED, (v) => new s.GnssAlmanac(v, [])],
    [
      "GnssAlmanac.parseSemWithReferenceWeek(week)",
      BAD_U32,
      (v) => s.GnssAlmanac.parseSemWithReferenceWeek(al3Text, v),
    ],
    [
      "GnssAlmanac.parseYumaWithReferenceWeek(week)",
      BAD_U32,
      (v) => s.GnssAlmanac.parseYumaWithReferenceWeek(yumaText, v),
    ],
    ["GnssAlmanac.recordAt(index)", BAD_U32, (v) => sem.recordAt(v)],

    // igs_erp.rs
    ["erpUt1ConventionLabel(conv)", BAD_ENUM_OR_UNSIGNED, (v) => s.erpUt1ConventionLabel(v)],
    [
      "erpUt1ConventionIsTaiReferenced(conv)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => s.erpUt1ConventionIsTaiReferenced(v),
    ],
    [
      "erpUt1ConventionHasZonalTidesRemoved(conv)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => s.erpUt1ConventionHasZonalTidesRemoved(v),
    ],
    ["erpUt1ConventionFull(conv)", BAD_ENUM_OR_UNSIGNED, (v) => s.erpUt1ConventionFull(v)],
    ["erpLodConventionLabel(conv)", BAD_ENUM_OR_UNSIGNED, (v) => s.erpLodConventionLabel(v)],
    [
      "erpLodConventionHasZonalTidesRemoved(conv)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => s.erpLodConventionHasZonalTidesRemoved(v),
    ],
    ["erpZonalTidePolicyLabel(policy)", BAD_ENUM_OR_UNSIGNED, (v) => s.erpZonalTidePolicyLabel(v)],
    [
      "erpOutOfRangePolicyLabel(policy)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => s.erpOutOfRangePolicyLabel(v),
    ],
    ["IgsErpFile.recordAt(index)", BAD_U32, (v) => erp.recordAt(v)],

    // linear_least_squares.rs
    ["bvlsStatusLabel(status)", BAD_ENUM_OR_UNSIGNED, (v) => s.bvlsStatusLabel(v)],
    ["qpStatusLabel(status)", BAD_ENUM_OR_UNSIGNED, (v) => s.qpStatusLabel(v)],
    [
      "lsqLinearBvls(m)",
      BAD_U32,
      (v) =>
        s.lsqLinearBvls(
          new Float64Array([1]),
          new Float64Array([1]),
          v,
          1,
          new Float64Array([0]),
          new Float64Array([1]),
        ),
    ],
    [
      "lsqLinearBvls(n)",
      BAD_U32,
      (v) =>
        s.lsqLinearBvls(
          new Float64Array([1]),
          new Float64Array([1]),
          1,
          v,
          new Float64Array([0]),
          new Float64Array([1]),
        ),
    ],
    ["nnls(m)", BAD_U32, (v) => s.nnls(new Float64Array([1]), new Float64Array([1]), v, 1)],
    ["nnls(n)", BAD_U32, (v) => s.nnls(new Float64Array([1]), new Float64Array([1]), 1, v)],
    [
      "nnls(maxIter)",
      BAD_U32,
      (v) => s.nnls(new Float64Array([1]), new Float64Array([1]), 1, 1, v),
    ],
    [
      "nnlsWithOptions(m)",
      BAD_U32,
      (v) => s.nnlsWithOptions(new Float64Array([1]), new Float64Array([1]), v, 1),
    ],

    // rinex_nav.rs
    [
      "broadcastSelectionPolicyLabel(policy)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => s.broadcastSelectionPolicyLabel(v),
    ],
    ["beidouSppSignalLabel(signal)", BAD_ENUM_OR_UNSIGNED, (v) => s.beidouSppSignalLabel(v)],
    [
      "beidouSppSignalFrequencyHz(signal)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => s.beidouSppSignalFrequencyHz(v),
    ],
    [
      "BroadcastGroupDelaysJs.beidouCodeDelayM(signal)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => gd.beidouCodeDelayM(v),
    ],
    [
      "BroadcastGroupDelaysJs.beidouIonosphereFreeDelayM(first)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => gd.beidouIonosphereFreeDelayM(v, s.BeidouSppSignal.B3i),
    ],
    [
      "BroadcastGroupDelaysJs.beidouIonosphereFreeDelayM(second)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => gd.beidouIonosphereFreeDelayM(s.BeidouSppSignal.B1i, v),
    ],
    [
      "BroadcastGroupDelaysJs.beidouIonosphereFreeCodeM(first)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => gd.beidouIonosphereFreeCodeM(v, s.BeidouSppSignal.B3i, 2e7, 2e7),
    ],
    [
      "BroadcastEphemeris.setSelectionPolicy(policy)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => bcast.setSelectionPolicy(v),
    ],
    [
      "BroadcastEphemeris.setBeidouSppSignals(first)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => bcast.setBeidouSppSignals(v, s.BeidouSppSignal.B3i),
    ],
    [
      "BroadcastEphemeris.setBeidouSppSignals(second)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => bcast.setBeidouSppSignals(s.BeidouSppSignal.B1i, v),
    ],

    // sbas.rs
    [
      "sbasIonoVarianceModelLabel(model)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => s.sbasIonoVarianceModelLabel(v),
    ],
    [
      "SbasCorrectionStore.ionoSlantVarianceWithModelM2(model)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => sbasStore.ionoSlantVarianceWithModelM2("S20", 0.7, 0.1, 50, 0.7, 1.0, 1575.42e6, 0, v),
    ],
    ["SbasIonoGrid.new(iodi)", BAD_U8, (v) => new s.SbasIonoGrid([], v)],
    [
      "SbasIonoGrid.setVarianceModel(model)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => sbasGrid.setVarianceModel(v),
    ],
    [
      "SbasIonoGrid.withVarianceModel(model)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => sbasGrid.withVarianceModel(v),
    ],
    [
      "SbasIonoGrid.slantVarianceWithModelM2(model)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => sbasGrid.slantVarianceWithModelM2(rxGeo, 0.7, 1.0, 1575.42e6, 0, v),
    ],

    // spp.rs
    [
      "dopplerEarthRotationLabel(mode)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => s.dopplerEarthRotationLabel(v),
    ],

    // trls.rs (new + touched 4.6.0 integer fields)
    [
      "trustRegionSubproblemLabel(subproblem)",
      BAD_ENUM_OR_UNSIGNED,
      (v) => s.trustRegionSubproblemLabel(v),
    ],
    ["finiteDiffScalingLabel(scaling)", BAD_ENUM_OR_UNSIGNED, (v) => s.finiteDiffScalingLabel(v)],
    [
      "leastSquares(m)",
      BAD_U32,
      (v) => s.leastSquares({ kind: "linear", a: [1, 0, 0, 1], b: [1, 2], m: v, n: 2, x0: [0, 0] }),
    ],
    [
      "leastSquares(n)",
      BAD_U32,
      (v) => s.leastSquares({ kind: "linear", a: [1, 0, 0, 1], b: [1, 2], m: 2, n: v, x0: [0, 0] }),
    ],
    [
      "leastSquares(degree)",
      BAD_U32,
      (v) => s.leastSquares({ kind: "polynomial", degree: v, t: [0, 1], y: [1, 2], x0: [0, 0] }),
    ],
    [
      "leastSquares(maxNfev)",
      BAD_U32,
      (v) =>
        s.leastSquares({
          kind: "linear",
          a: [1, 0, 0, 1],
          b: [1, 2],
          m: 2,
          n: 2,
          x0: [0, 0],
          maxNfev: v,
        }),
    ],
    [
      "leastSquares(subproblem)",
      BAD_ENUM_OR_UNSIGNED,
      (v) =>
        s.leastSquares({
          kind: "linear",
          a: [1, 0, 0, 1],
          b: [1, 2],
          m: 2,
          n: 2,
          x0: [0, 0],
          subproblem: v,
        }),
    ],
    [
      "leastSquares(diffStepScaling)",
      BAD_ENUM_OR_UNSIGNED,
      (v) =>
        s.leastSquares({
          kind: "linear",
          a: [1, 0, 0, 1],
          b: [1, 2],
          m: 2,
          n: 2,
          x0: [0, 0],
          diffStepScaling: v,
        }),
    ],
  ];

  for (const [label, badValues, call] of params) {
    for (const v of badValues) {
      assert.throws(() => call(v), RangeError, `expected RangeError for ${label} with ${v}`);
    }
  }
  bdsRec.free();
});

// ============================================================================
// Full-day second-by-second split-JD (86,400 seconds + 32s rollover window
// bit-exact) and microsecond-precision TCA windows.
// ============================================================================

test("split-JD and microsecond windows: all 86,400 seconds of a day and microsecond TCA match engine bits", () => {
  const fx = fixtureJson("v470_goldens.json").extendedSurface;
  using spk = new s.Spk(readFixtureBytes("almanac/almanac_de421.spk"));

  // Map golden checkpoints by second-of-day for exact bit comparison.
  const goldenBySec = new Map(fx.almanacRollover.seconds.map((row) => [row.secOfDay, row]));

  // Walk ALL 86,400 integer seconds of 2025-01-01 using TimeScales.fromUtc.
  let rolloverObserved = 0;
  let prevAnalytic = null;
  for (let sec = 0; sec < 86400; sec += 1) {
    const h = Math.floor(sec / 3600);
    const m = Math.floor((sec % 3600) / 60);
    const sSec = sec % 60;
    using ts = s.TimeScales.fromUtc(2025, 1, 1, h, m, sSec);
    using ttJd = ts.ttJdSplit;
    // The day of TT has begun and that of UTC has not.
    const rollover = sec < 43_200 && ttJd.whole === 2_460_677;
    assert.ok(ttJd.fraction >= 0 && ttJd.fraction < 1, `sec=${sec}`);
    if (rollover) {
      rolloverObserved += 1;
    }
    const degAna = s.moonPhaseDegJd(s.AlmanacTimeScale.Tt, ttJd);
    assert.ok(Number.isFinite(degAna) && degAna >= 0 && degAna < 360, `sec=${sec}`);
    if (prevAnalytic !== null) {
      const delta = (degAna - prevAnalytic + 360) % 360;
      assert.ok(delta > 0 && delta < 0.01, `non-monotonic moonPhaseDegJd at sec=${sec}: ${delta}`);
    }
    prevAnalytic = degAna;

    const want = goldenBySec.get(sec);
    if (want) {
      assertBits(degAna, want.analyticTtHex, `moonPhaseDegJd sec=${sec}`);
      using tdbJd = ts.tdbJdSplit;
      const degSpk = s.moonPhaseDegSpkJd(spk, s.AlmanacTimeScale.Tdb, tdbJd);
      assertBits(degSpk, want.spkTdbHex, `moonPhaseDegSpkJd sec=${sec}`);
      // Also verify Instant handle, plain object, and tuple forms during rollover!
      if (rollover) {
        using inst = s.Instant.fromUtc(2025, 1, 1, h, m, sSec);
        using instTt = inst.ttJdSplit;
        assertBits(
          s.moonPhaseDegJd(s.AlmanacTimeScale.Tt, instTt),
          want.analyticTtHex,
          `Instant ttJdSplit sec=${sec}`,
        );
        assertBits(
          s.moonPhaseDegJd(s.AlmanacTimeScale.Tt, {
            jdWhole: ttJd.whole - 1,
            fraction: ttJd.fraction + 1,
          }),
          want.analyticTtHex,
          `plain object rollover sec=${sec}`,
        );
        assertBits(
          s.moonPhaseDegJd(s.AlmanacTimeScale.Tt, [ttJd.whole - 1, ttJd.fraction + 1]),
          want.analyticTtHex,
          `tuple rollover sec=${sec}`,
        );
      }
    }
  }
  assert.equal(rolloverObserved, 69, "TT is 69.184 s ahead of UTC");

  // All 6 window-taking almanac split-JD calls starting inside 11:59:00 UTC!
  using tsJan = s.TimeScales.fromUtc(2025, 1, 1, 11, 59, 0);
  using tsFeb = s.TimeScales.fromUtc(2025, 2, 1, 11, 59, 0);
  using tsMar = s.TimeScales.fromUtc(2025, 3, 1, 11, 59, 0);
  using tsApr = s.TimeScales.fromUtc(2025, 4, 1, 11, 59, 0);
  using tsApr5 = s.TimeScales.fromUtc(2025, 4, 5, 11, 59, 0);
  using janTt = tsJan.ttJdSplit;
  using janTdb = tsJan.tdbJdSplit;
  using febTt = tsFeb.ttJdSplit;
  using febTdb = tsFeb.tdbJdSplit;
  using marTt = tsMar.ttJdSplit;
  using marTdb = tsMar.tdbJdSplit;
  using aprTt = tsApr.ttJdSplit;
  using aprTdb = tsApr.tdbJdSplit;
  using apr5Tt = tsApr5.ttJdSplit;
  using apr5Tdb = tsApr5.tdbJdSplit;

  const sAna = s.seasonsJd(s.AlmanacTimeScale.Tt, janTt, aprTt, 21600, 1);
  assertBits(
    sAna[0].time.jdWhole,
    fx.almanacRollover.seasonsAna0Hex[0],
    "seasonsJd rollover whole",
  );
  assertBits(
    sAna[0].time.fraction,
    fx.almanacRollover.seasonsAna0Hex[1],
    "seasonsJd rollover frac",
  );
  const sSpk = s.seasonsSpkJd(spk, s.AlmanacTimeScale.Tdb, janTdb, aprTdb, 21600, 1);
  assertBits(
    sSpk[0].time.jdWhole,
    fx.almanacRollover.seasonsSpk0Hex[0],
    "seasonsSpkJd rollover whole",
  );
  assertBits(
    sSpk[0].time.fraction,
    fx.almanacRollover.seasonsSpk0Hex[1],
    "seasonsSpkJd rollover frac",
  );

  const pAna = s.moonPhasesJd(s.AlmanacTimeScale.Tt, janTt, febTt, 21600, 1);
  assertBits(
    pAna[0].time.jdWhole,
    fx.almanacRollover.phasesAna0Hex[0],
    "moonPhasesJd rollover whole",
  );
  assertBits(
    pAna[0].time.fraction,
    fx.almanacRollover.phasesAna0Hex[1],
    "moonPhasesJd rollover frac",
  );
  const pSpk = s.moonPhasesSpkJd(spk, s.AlmanacTimeScale.Tdb, janTdb, febTdb, 21600, 1);
  assertBits(
    pSpk[0].time.jdWhole,
    fx.almanacRollover.phasesSpk0Hex[0],
    "moonPhasesSpkJd rollover whole",
  );
  assertBits(
    pSpk[0].time.fraction,
    fx.almanacRollover.phasesSpk0Hex[1],
    "moonPhasesSpkJd rollover frac",
  );

  const eAna = s.lunarSolarEclipsesJd(s.AlmanacTimeScale.Tt, marTt, apr5Tt, 21600, 1);
  assertBits(
    eAna[0].timeMaximum.jdWhole,
    fx.almanacRollover.eclipsesAna0Hex[0],
    "lunarSolarEclipsesJd rollover whole",
  );
  assertBits(
    eAna[0].timeMaximum.fraction,
    fx.almanacRollover.eclipsesAna0Hex[1],
    "lunarSolarEclipsesJd rollover frac",
  );
  const eSpk = s.lunarSolarEclipsesSpkJd(spk, s.AlmanacTimeScale.Tdb, marTdb, apr5Tdb, 21600, 1);
  assertBits(
    eSpk[0].timeMaximum.jdWhole,
    fx.almanacRollover.eclipsesSpk0Hex[0],
    "lunarSolarEclipsesSpkJd rollover whole",
  );
  assertBits(
    eSpk[0].timeMaximum.fraction,
    fx.almanacRollover.eclipsesSpk0Hex[1],
    "lunarSolarEclipsesSpkJd rollover frac",
  );

  // Scale-tagged split-JD rollover carrying in AlmanacRecord.satelliteStateAt and IgsErpFile.evaluate
  using sem = s.GnssAlmanac.parseSem(readFixtureText("gnss_almanac/navcen_2026_w402.al3"), {
    year: 2026,
    month: 6,
    day: 1,
  });
  using g01 = sem.record("G01");
  using ts2026 = s.TimeScales.fromUtc(2026, 6, 1, 11, 59, 0);
  using tt2026 = ts2026.ttJdSplit;
  const wholeDay = tt2026.fraction + 1;
  const stCarried = g01.satelliteStateAt({
    scale: "TT",
    representation: { kind: "julianDate", jdWhole: tt2026.whole - 1, fraction: wholeDay },
  });
  const stNorm = g01.satelliteStateAt({
    scale: "TT",
    representation: {
      kind: "julianDate",
      jdWhole: tt2026.whole,
      fraction: wholeDay - 1,
    },
  });
  assert.deepEqual(Array.from(stCarried.positionEcefM), Array.from(stNorm.positionEcefM));

  using erp = s.IgsErpFile.parse(readFixtureText("igs_erp/COD0OPSFIN_20240350000_01D_01D_ERP.ERP"));
  using tsErp = s.TimeScales.fromUtc(2024, 2, 4, 11, 59, 0);
  using ttErp = tsErp.ttJdSplit;
  const erpCarried = erp.evaluate({
    scale: "TT",
    representation: { kind: "julianDate", jdWhole: ttErp.whole - 1, fraction: ttErp.fraction + 1 },
  });
  assertBits(erpCarried.ut1MinusUtcS, fx.eopErpAlmanacExtra.codEvalInstUt1Hex, "erp rollover ut1");

  // Microsecond-precision TCA window: { startUnixUs, endUnixUs } matches { startJd, endJd } bit-for-bit!
  using issTle = new s.Tle(ISS_L1, ISS_L2);
  using chaserTle = new s.Tle(ISS_L1, CHASER_L2);
  const startUs = BigInt(fx.tcaMicros.startUnixUs);
  const endUs = BigInt(fx.tcaMicros.endUnixUs);
  const startJd = fx.tcaMicros.startJdHex.map(hexToF64);
  const endJd = fx.tcaMicros.endJdHex.map(hexToF64);

  const reportUs = s.screenTcaCatalog(
    [
      { name: "ISS", tle: issTle },
      { name: "CHASER", tle: chaserTle },
    ],
    { startUnixUs: startUs, endUnixUs: endUs },
    30.0,
  );
  const reportJd = s.screenTcaCatalog(
    [
      { name: "ISS", tle: issTle },
      { name: "CHASER", tle: chaserTle },
    ],
    { startJd, endJd },
    30.0,
  );
  assert.equal(reportUs.hits.length, fx.tcaMicros.hitsCount);
  assert.equal(reportJd.hits.length, fx.tcaMicros.hitsCount);
  assertBits(reportUs.hits[0].candidate.missDistanceKm, fx.tcaMicros.hit0MissHex, "tcaMicros miss");
  assertBits(reportUs.hits[0].candidate.tcaJdWhole, fx.tcaMicros.hit0JdHex[0], "tcaMicros jdWhole");
  assertBits(
    reportUs.hits[0].candidate.tcaJdFraction,
    fx.tcaMicros.hit0JdHex[1],
    "tcaMicros jdFraction",
  );
  assert.equal(
    f64Hex(reportUs.hits[0].candidate.missDistanceKm),
    f64Hex(reportJd.hits[0].candidate.missDistanceKm),
  );
});

// ============================================================================
// Least-squares results are finite: a cost beyond the double range throws, with
// and without the extended options.
// ============================================================================

test("leastSquares and leastSquaresDropOne: refuse a cost beyond the double range", () => {
  const baseReq = {
    kind: "linear",
    a: [1, 0, 0, 1, 1, 1],
    b: [1e200, 1e200, 1e200],
    m: 3,
    n: 2,
    x0: [0, 0],
    maxNfev: 1,
  };
  for (const ext of [
    {},
    { subproblem: "minpackLmpar" },
    { diffStep: 1e-6 },
    { diffStepScaling: "fromXScale" },
    {
      subproblem: s.TrustRegionSubproblem.MinpackLmpar,
      diffStep: [1e-6, 1e-6],
      diffStepScaling: 1,
    },
  ]) {
    for (const solve of [s.leastSquares, s.leastSquaresDropOne]) {
      assert.throws(
        () => solve({ ...baseReq, ...ext }),
        /beyond the range of f64/,
        JSON.stringify(ext),
      );
    }
  }

  // The message names the number that is beyond the range.
  const one = { kind: "linear", a: [1], m: 1, n: 1 };
  const scipy = { subproblem: "scipy" };
  const far = {
    kind: "polynomial",
    degree: 1,
    t: [0, 3e67, 0],
    y: [3e-77, 2e64, 0],
    x0: [1e115, 0],
  };
  for (const [request, message] of [
    [{ ...one, b: [1e160], x0: [0] }, /^the cost at the initial parameters is beyond/],
    [{ ...far, ...scipy }, /^the cost at a step is beyond/],
    [{ ...one, a: [3e297], b: [1e44], x0: [0] }, /^the gradient is beyond/],
    [
      {
        kind: "linear",
        a: [1, 1, 1, 1],
        b: [6, 8],
        m: 2,
        n: 2,
        x0: [1, 1],
        xScaleValues: [1e-160, 1e-160],
        ...scipy,
      },
      /^the sum of the squares of the parameters or of a step, as they are or divided by x_scale, is/,
    ],
    [{ ...one, a: [1e70], b: [1e70], x0: [1e-100], ...scipy }, /^a number inside a step is beyond/],
    [
      { ...one, b: [3], x0: [1], xScaleValues: [1e155], ...scipy },
      /^a number inside a step is beyond/,
    ],
  ]) {
    for (const solve of [s.leastSquares, s.leastSquaresDropOne]) {
      assert.throws(
        () => solve(request),
        (err) => err.constructor === Error && message.test(err.message),
        JSON.stringify(request),
      );
    }
  }

  // The default step stays in the range where the step of SciPy leaves it.
  for (const stated of [{}, { subproblem: null }, { subproblem: "minpackLmpar" }]) {
    using fit = s.leastSquares({ ...far, ...stated });
    assert.equal(fit.x[0], 0);
    assert.ok(Math.abs(fit.x[1] - 2e64 / 3e67) < 1e-15);
  }

  // Only the squares of the first residuals are beyond the double range.
  const problem = { kind: "linear", a: [1e200, 2e200, 0], b: [3e200, 6e200, -0.5], m: 3, n: 1 };
  for (const ext of [{}, { subproblem: "minpackLmpar" }, { diffStep: 1e-6 }]) {
    using fit = s.leastSquares({ ...problem, x0: [1], ...ext });
    assert.deepEqual([...fit.x], [3], JSON.stringify(ext));
    assert.equal(fit.cost, 0.125, JSON.stringify(ext));
    using report = s.leastSquaresDropOne({ ...problem, x0: [1], ...ext });
    assert.deepEqual([...report.costDeltas], [0, 0, -0.125], JSON.stringify(ext));
  }
});

// ============================================================================
// Passing a store-derived SbasIonoGrid handle directly to SPP and FDE
// preserves band tables and unavailableIgps without loss.
// ============================================================================

test("SbasIonoGrid handle: preserves band_entries and unavailableIgps in SPP and FDE", () => {
  const fx = fixtureJson("v470_goldens.json").extendedSurface.sbasStoreHandle;
  const { req } = makeSppFixture();
  using sp3 = s.loadSp3(readFixtureBytes("GRG0MGXFIN_20201760000_01D_15M_ORB.SP3"));

  using store = new s.SbasCorrectionStore();
  for (const hex of fx.framesHex) {
    store.ingest(hexToBytes(hex), "framed250", "S20", fx.week, fx.towS);
  }

  const degToRad = Math.PI / 180;
  const fL1 = 1575420000.0;
  assertBits(
    store.ionoSlantVarianceM2(
      "S20",
      40 * degToRad,
      0,
      50,
      40 * degToRad,
      210 * degToRad,
      fL1,
      req.tRxJ2000S,
    ),
    fx.storeVarDo229Hex,
    "store.ionoSlantVarianceM2",
  );
  assertBits(
    store.ionoSlantVarianceWithModelM2(
      "S20",
      40 * degToRad,
      0,
      50,
      40 * degToRad,
      210 * degToRad,
      fL1,
      req.tRxJ2000S,
      s.SbasIonoVarianceModel.RtklibAgeScaled,
    ),
    fx.storeVarRtkHex,
    "store.ionoSlantVarianceWithModelM2 of RTKLIB",
  );
  assertBits(
    store.ionoSlantVarianceWithModelM2(
      "S20",
      40 * degToRad,
      0,
      50,
      40 * degToRad,
      210 * degToRad,
      fL1,
      req.tRxJ2000S,
      s.SbasIonoVarianceModel.Do229,
    ),
    fx.storeVarDo229Hex,
    "store.ionoSlantVarianceWithModelM2",
  );
  assertBits(
    store.ionoSlantVarianceDo229M2("S20", 40 * degToRad, 0, 50, 40 * degToRad, 210 * degToRad, fL1),
    fx.storeVarDo229DirectHex,
    "store.ionoSlantVarianceDo229M2",
  );

  // South-east of the receiver the point 40 N 5 E of the cell is "do not use".
  const southEast = ["S20", 40 * degToRad, 0, 50, 40 * degToRad, 150 * degToRad, fL1];
  assert.equal(store.ionoSlantDelayM(...southEast), undefined);
  assert.equal(store.ionoSlantVarianceM2(...southEast, req.tRxJ2000S), undefined);
  assert.equal(store.ionoSlantVarianceDo229M2(...southEast), undefined);

  using gridHandle = store.ionoGridHandle("S20");
  assert.ok(gridHandle);
  assert.equal(gridHandle.igps.length, fx.igpCount);
  assert.equal(gridHandle.unavailableIgps.length, fx.unavailableCount);
  assert.deepEqual(gridHandle.unavailableIgps.map((u) => u.reason).sort(), [
    "doNotUse",
    "notMonitored",
  ]);

  assert.equal(gridHandle.varianceModel, s.SbasIonoVarianceModel.Do229);

  // Pass the live SbasIonoGrid handle directly into SppRequest.sbasIono and FdeRequest.sbasIono!
  const handleReq = {
    ...req,
    corrections: { ionosphere: true, troposphere: false },
    sbasIono: gridHandle,
  };
  using sol = sp3.solveSpp(handleReq);
  assert.equal(gridHandle.iodi, 2, "handle must not be consumed by solveSpp");
  assertBitsArray(sol.positionM, fx.sppPosHex, "handle SPP position");
  assertBits(sol.rxClockS, fx.sppClockHex, "handle SPP clock");
  assertBits(sol.positionCovarianceEcefM2[0], fx.sppCov00Hex, "handle SPP cov00");
  assert.deepEqual(sol.usedSats, fx.sppUsedSats);
  assert.equal(sol.rejectedSats.length, fx.sppRejectedCount);
  assert.ok(
    sol.rejectedSats.some((r) => r.reason === "sbasIonoUncovered"),
    "expected sbasIonoUncovered rejection from unavailable IGP",
  );

  using fdeSol = sp3.fde(handleReq);
  assertBitsArray(fdeSol.positionM, fx.fdePosHex, "handle FDE position");
  assert.deepEqual(fdeSol.excluded, fx.fdeExcluded);

  // Plain object with non-empty unavailableIgps must be refused instead of silently dropping state!
  assert.throws(() => sp3.solveSpp({ ...handleReq, sbasIono: gridHandle.toPlain() }), TypeError);
  // Wrong wasm handle and freed handle must be refused with TypeError!
  using wrongHandle = new s.Wgs84Geodetic(0, 0, 0);
  assert.throws(() => sp3.solveSpp({ ...handleReq, sbasIono: wrongHandle }), TypeError);
  const doomed = store.ionoGridHandle("S20");
  doomed.free();
  assert.throws(() => sp3.solveSpp({ ...handleReq, sbasIono: doomed }), TypeError);
});

// ============================================================================
// Wrapped errors keep cause fields, permissive TEME returns ut1Degraded,
// TLE SGP4-init failures go to report.errors, and nmeaWriteProprietary accepts
// fields: null.
// ============================================================================

test("error details and degraded flags: temeToGcrsWithTables, ErpError, TCA TLE init errors, and NMEA null fields", () => {
  const fx = fixtureJson("v470_goldens.json").extendedSurface;
  using finals = s.parseFinals2000a(readFixtureBytes("eop/finals2000A_all_excerpt.txt"));
  using leaps = s.parseLeapSecondsList(readFixtureBytes("eop/iers_leap-seconds.list"));
  using tables = s.TimeTables.fromFinalsAndLeaps(finals, leaps);

  const gcrsPos = new Float64Array([6878.137, 1234.5, -2345.678]);
  const temeVel = new Float64Array([-1.2, 7.1, 2.3]);
  using instBefore = s.Instant.fromUtc(2010, 1, 1, 0, 0, 0);
  using instAfter = s.Instant.fromUtc(2030, 1, 1, 0, 0, 0);
  const beforeEpochs = new BigInt64Array([instBefore.unixMicros]);
  const afterEpochs = new BigInt64Array([instAfter.unixMicros]);

  // Strict outside coverage throws CoverageError
  assert.throws(
    () => s.temeToGcrsWithTables(gcrsPos, temeVel, beforeEpochs, tables, true, "strict"),
    (err) => err.name === "CoverageError" && err.detail?.kind === "OUTSIDE_COVERAGE",
  );
  // Permissive reports beforeCoverage and afterCoverage with bit-exact states!
  const beforeRes = s.temeToGcrsWithTables(
    gcrsPos,
    temeVel,
    beforeEpochs,
    tables,
    true,
    "permissive",
  );
  assert.equal(beforeRes.ut1Degraded, "beforeCoverage");
  using beforeStates = beforeRes.value;
  assertBitsArray(beforeStates.positionKm, fx.temePermissive.beforePosHex, "teme before pos");
  assertBitsArray(beforeStates.velocityKmS, fx.temePermissive.beforeVelHex, "teme before vel");

  const afterRes = s.temeToGcrsWithTables(
    gcrsPos,
    temeVel,
    afterEpochs,
    tables,
    true,
    "permissive",
  );
  assert.equal(afterRes.ut1Degraded, "afterCoverage");
  using afterStates = afterRes.value;
  assertBitsArray(afterStates.positionKm, fx.temePermissive.afterPosHex, "teme after pos");
  assertBitsArray(afterStates.velocityKmS, fx.temePermissive.afterVelHex, "teme after vel");

  // ErpError keeps structured detail fields (ZONAL_TIDES_REMOVED, OUT_OF_COVERAGE;
  // ProviderError's nested FrameTransformCause is pinned in src/igs_erp.rs::tests in CI).
  using regularizedErp = s.IgsErpFile.parse(readFixtureText("igs_erp/made_up_ut1r_10007.erp"));
  assert.throws(
    () => regularizedErp.toIers2010Provider(s.ErpZonalTidePolicy.RefuseRegularized),
    (err) =>
      err.name === "ErpError" &&
      err.detail?.kind === "ZONAL_TIDES_REMOVED" &&
      typeof err.detail?.ut1 === "string" &&
      typeof err.detail?.lod === "string",
  );
  using codErp = s.IgsErpFile.parse(
    readFixtureText("igs_erp/COD0OPSFIN_20240350000_01D_01D_ERP.ERP"),
  );
  assert.throws(
    () => codErp.evaluateAtUtcMjd(50000.0),
    (err) =>
      err.name === "ErpError" &&
      err.detail?.kind === "OUT_OF_COVERAGE" &&
      err.detail?.requestedMjd === 50000.0 &&
      typeof err.detail?.firstMjd === "number" &&
      typeof err.detail?.lastMjd === "number",
  );

  // { name, line1, line2 } with valid syntax & checksum but mean_motion == 0 goes to report.errors.
  const zeroMmL2 = "2 25544  51.6414 295.8524 0003435 262.6267 204.2868 00.00000000121109";
  using issTle = new s.Tle(ISS_L1, ISS_L2);
  const screenRes = s.screenTcaCatalog(
    [
      { name: "ISS", tle: issTle },
      { name: "CHASER", line1: ISS_L1, line2: CHASER_L2 },
      { name: "BAD_MM", line1: ISS_L1, line2: zeroMmL2 },
    ],
    { startJd: issTle.epochJd, durationSeconds: 12000 },
    30,
  );
  assert.equal(screenRes.hits.length, 1);
  assert.equal(screenRes.errors.length, 1);
  assert.equal(screenRes.errors[0].name, "BAD_MM");
  assert.equal(screenRes.errors[0].cause.kind, "invalidInput");

  // nmeaWriteProprietary accepts fields: null.
  const nullFieldsLine = s.nmeaWriteProprietary({ talker: "PUBX", fields: null });
  assert.equal(nullFieldsLine, "$PUBX*1F\r\n");
  assert.deepEqual(s.parseNmeaMessage(nullFieldsLine).message.body.body.fields, []);

  // TcaError::EventFinder preserves structured EventFinderCause.
  assert.throws(
    () =>
      s.screenTcaCatalog(
        [
          { name: "A", tle: issTle },
          { name: "B", line1: ISS_L1, line2: CHASER_L2 },
        ],
        { startJd: issTle.epochJd, durationSeconds: 2_000_000 },
        10000,
        { finder: { coarseStepSeconds: 1 } },
      ),
    (err) =>
      err.name === "TcaError" &&
      err.detail?.kind === "eventFinder" &&
      typeof err.detail?.message === "string" &&
      err.detail?.cause?.kind === "invalidInput" &&
      err.detail?.cause?.field === "step_seconds" &&
      err.detail?.cause?.reason === "too many samples",
  );

  // AlmanacError::MalformedField preserves structured FieldError cause.
  const yumaTemplate = readFixtureText("gnss_almanac/navcen_2026_w402.alm");
  const badYumaFloat = yumaTemplate.replace(/0\.2425193787E-002/, "NOT_A_FLOAT");
  assert.throws(
    () => s.GnssAlmanac.parseYuma(badYumaFloat, { year: 2026, month: 6, day: 1 }),
    (err) =>
      err.name === "AlmanacError" &&
      err.detail?.kind === "MALFORMED_FIELD" &&
      err.detail?.field === "Eccentricity" &&
      err.detail?.reason === "invalid float" &&
      err.detail?.cause?.kind === "floatParse" &&
      err.detail?.cause?.field === "Eccentricity" &&
      err.detail?.cause?.value === "NOT_A_FLOAT",
  );
  const badYumaInt = yumaTemplate.replace(/ID:\s+01/, "ID:                         BOGUS_INT");
  assert.throws(
    () => s.GnssAlmanac.parseYuma(badYumaInt, { year: 2026, month: 6, day: 1 }),
    (err) =>
      err.name === "AlmanacError" &&
      err.detail?.kind === "MALFORMED_FIELD" &&
      err.detail?.cause?.kind === "intParse" &&
      err.detail?.cause?.value === "BOGUS_INT",
  );

  // ErpError::MalformedField preserves structured FieldError cause.
  const codErpTemplate = readFixtureText("igs_erp/COD0OPSFIN_20240350000_01D_01D_ERP.ERP");
  const badErpFloat = codErpTemplate.replace("60017", "1.2.3");
  assert.throws(
    () => s.IgsErpFile.parse(badErpFloat),
    (err) =>
      err.name === "ErpError" &&
      err.detail?.kind === "MALFORMED_FIELD" &&
      err.detail?.field === "xp" &&
      err.detail?.reason === "invalid float" &&
      err.detail?.cause?.kind === "floatParse" &&
      err.detail?.cause?.field === "xp" &&
      err.detail?.cause?.value === "1.2.3",
  );
  const badErpInt = codErpTemplate.replace("819", "819.5");
  assert.throws(
    () => s.IgsErpFile.parse(badErpInt),
    (err) =>
      err.name === "ErpError" &&
      err.detail?.kind === "MALFORMED_FIELD" &&
      err.detail?.field === "nr" &&
      err.detail?.reason === "invalid integer" &&
      err.detail?.cause?.kind === "intParse" &&
      err.detail?.cause?.field === "nr" &&
      err.detail?.cause?.value === "819.5",
  );
});

test("leastSquares and leastSquaresDropOne: accept Float64Array diffStep matching number[] bit-for-bit", () => {
  const baseReq = {
    kind: "linear",
    a: new Float64Array([1, 0, 0, 1, 1, 1]),
    b: new Float64Array([1, 2, 3]),
    m: 3,
    n: 2,
    x0: new Float64Array([0, 0]),
    subproblem: s.TrustRegionSubproblem.MinpackLmpar,
  };
  using arrSol = s.leastSquares({ ...baseReq, diffStep: [1e-6, 2e-6] });
  using f64Sol = s.leastSquares({ ...baseReq, diffStep: new Float64Array([1e-6, 2e-6]) });
  assert.deepEqual(
    Array.from(f64Sol.x, f64Hex),
    Array.from(arrSol.x, f64Hex),
    "leastSquares Float64Array diffStep x bits",
  );
  assert.equal(f64Hex(f64Sol.cost), f64Hex(arrSol.cost));
  assert.deepEqual(Array.from(f64Sol.fun, f64Hex), Array.from(arrSol.fun, f64Hex));
  assert.deepEqual(Array.from(f64Sol.jac, f64Hex), Array.from(arrSol.jac, f64Hex));

  using arrDrop = s.leastSquaresDropOne({ ...baseReq, diffStep: [1e-6, 2e-6] });
  using f64Drop = s.leastSquaresDropOne({
    ...baseReq,
    diffStep: new Float64Array([1e-6, 2e-6]),
  });
  assert.deepEqual(
    Array.from(f64Drop.costDeltas, f64Hex),
    Array.from(arrDrop.costDeltas, f64Hex),
    "leastSquaresDropOne Float64Array diffStep costDeltas bits",
  );
  using arrDropBase = arrDrop.base;
  using f64DropBase = f64Drop.base;
  assert.deepEqual(Array.from(f64DropBase.x, f64Hex), Array.from(arrDropBase.x, f64Hex));

  // Invalid diffStep shapes and non-finite Float64Array entries are refused.
  assert.throws(
    () => s.leastSquares({ ...baseReq, diffStep: "bad" }),
    (err) => err instanceof TypeError && /diffStep/.test(err.message),
  );
  assert.throws(
    () => s.leastSquares({ ...baseReq, diffStep: [1e-6, "bad"] }),
    (err) => err instanceof TypeError && /diffStep/.test(err.message),
  );
  assert.throws(
    () => s.leastSquares({ ...baseReq, diffStep: new Float64Array([1e-6, Number.NaN]) }),
    /diff_step must be finite/,
  );
  assert.throws(
    () => s.leastSquaresDropOne({ ...baseReq, diffStep: new Float64Array([1e-6]) }),
    (err) => err instanceof TypeError && /diff_step/.test(err.message),
  );
});

test("SbasRecordJs.positionClockAtJ2000S: rejects finite epochs that overflow position or clock", () => {
  const sbasOverflowNav = [
    "     3.04           N: GNSS NAV DATA    M: MIXED            RINEX VERSION / TYPE",
    "                                                            END OF HEADER",
    "S20 2020 06 25 00 00 00 1.000000000000E-06 1.000000000000E-02 3.456000000000E+05",
    "     4.216400000000E+04 1.000000000000E-02 1.000000000000E-07 0.000000000000E+00",
    "     0.000000000000E+00-1.000000000000E-02 1.000000000000E-07 2.000000000000E+00",
    "     0.000000000000E+00 0.000000000000E+00 0.000000000000E+00 7.000000000000E+00",
    "",
  ].join("\n");
  const recs = s.parseRinexSbasRecords(new TextEncoder().encode(sbasOverflowNav));
  try {
    const rec = recs[0];
    const ok = rec.positionClockAtJ2000S(rec.t0J2000S + 60);
    assert.equal(ok.positionM.length, 3);
    assert.ok(ok.positionM.every((v) => typeof v === "number" && Number.isFinite(v)));
    assert.ok(typeof ok.clockS === "number" && Number.isFinite(ok.clockS));

    for (const hugeEpoch of [1e200, 1e308, -1e200]) {
      assert.throws(
        () => rec.positionClockAtJ2000S(hugeEpoch),
        (err) => err instanceof RangeError && /non-finite/.test(err.message),
        `expected RangeError for overflowing finite epoch ${hugeEpoch}`,
      );
    }
  } finally {
    for (const r of recs) r.free();
  }
});

// ============================================================================
// Extended surface coverage of newly exposed functions, getters, and error
// paths, pinned bit-for-bit against engine goldens.
// ============================================================================

test("extended surface: Sgp4Satellite getters, BroadcastEphemeris LatestUsable & SPP methods, RINEX fields", () => {
  const fx = fixtureJson("v470_goldens.json").extendedSurface;

  // Sgp4Satellite.opsmode / elements / elementSet / epochJd
  using issTle = new s.Tle(ISS_L1, ISS_L2);
  using issOmm = s.Omm.fromTle(issTle.elements, "ISS");
  using satImp = s.Sgp4Satellite.fromOmm(issOmm);
  assert.equal(satImp.opsmode, "improved");
  assert.equal(satImp.elements.catalogNumber, 25544);
  assert.ok(Math.abs(satImp.elementSet.inclinationDeg - issTle.inclinationDeg) < 1e-6);
  assert.equal(satImp.epochJd.length, 2);
  assert.ok(
    Math.abs(satImp.epochJd[0] - issTle.epochJd[0] + (satImp.epochJd[1] - issTle.epochJd[1])) <
      1e-9,
  );

  // BroadcastEphemeris.setSelectionPolicy(LatestUsable) differs from RtklibNearestReference!
  using luStore = s.parseRinexNav(new TextEncoder().encode(fx.latestUsableDiff.navText));
  const tLu = hexToF64(fx.latestUsableDiff.queryJ2000SHex);
  assert.equal(luStore.selectionPolicy, s.BroadcastSelectionPolicy.LatestUsable);
  luStore.setSelectionPolicy(s.BroadcastSelectionPolicy.RtklibNearestReference);
  const rtkSel = luStore.positionOptionalClockSelectedAtJ2000S("G03", tLu, tLu);
  assert.equal(rtkSel === null || rtkSel === undefined, fx.latestUsableDiff.rtkIsNone);
  luStore.setSelectionPolicy(s.BroadcastSelectionPolicy.LatestUsable);
  const luSel = luStore.positionOptionalClockSelectedAtJ2000S("G03", tLu, tLu);
  assert.ok(luSel);
  assertBitsArray(luSel.value.positionEcefM, fx.latestUsableDiff.luPosHex, "LatestUsable pos");
  assertBits(luSel.value.clockS, fx.latestUsableDiff.luClockHex, "LatestUsable clock");

  // BroadcastEphemeris.solveSppWithPlacementPseudoranges, solveSppWithDopplerVelocityWithOptions, sbasRecords
  using esbc = s.parseRinexNav(readFixtureBytes("nav/ESBC00DNK_R_20201770000_01D_MN.rnx"));
  esbc.setSelectionPolicy(s.BroadcastSelectionPolicy.RtklibNearestReference);
  const bObs = fx.broadcastSpp.observations.map((o) => ({
    satelliteId: o.satelliteId,
    pseudorangeM: hexToF64(o.pseudorangeMHex),
  }));
  const bDop = fx.broadcastSpp.doppler.map((d) => ({
    satelliteId: d.satelliteId,
    dopplerHz: hexToF64(d.dopplerHzHex),
    carrierHz: hexToF64(d.carrierHzHex),
  }));
  const t177 = hexToF64(fx.broadcastSpp.tRxJ2000SHex);
  const bReq = {
    observations: bObs,
    tRxJ2000S: t177,
    tRxSecondOfDayS: ((t177 % 86400) + 86400) % 86400,
    dayOfYear: 177,
    initialGuess: fx.broadcastSpp.initialGuess,
    corrections: { ionosphere: false, troposphere: false },
    withGeodetic: true,
  };
  const bPlacement = {
    pseudorangesM: Object.fromEntries(bObs.map((o) => [o.satelliteId, o.pseudorangeM + 800.0])),
  };
  using bPlaced = esbc.solveSppWithPlacementPseudoranges(bReq, bPlacement);
  assertBitsArray(bPlaced.positionM, fx.broadcastSpp.placedPosHex, "Broadcast placed pos");
  assertBits(bPlaced.rxClockS, fx.broadcastSpp.placedClockHex, "Broadcast placed clock");

  using bDopSol = esbc.solveSppWithDopplerVelocityWithOptions(bReq, bDop, {
    earthRotation: s.DopplerEarthRotation.RangeDerivative,
  });
  assertBitsArray(bDopSol.velocity.velocityMS, fx.broadcastSpp.dopVelHex, "Broadcast dop vel");
  assertBits(bDopSol.velocity.clockDriftSS, fx.broadcastSpp.dopDriftHex, "Broadcast dop drift");

  // BroadcastEphemeris.sbasRecords getter
  const sbasNav = [
    "     3.04           N: GNSS NAV DATA    M: MIXED            RINEX VERSION / TYPE",
    "                                                            END OF HEADER",
    "S20 2020 06 25 00 00 00 0.000000000000E+00 0.000000000000E+00 3.456000000000E+05",
    "     4.216400000000E+04 0.000000000000E+00 0.000000000000E+00 0.000000000000E+00",
    "     0.000000000000E+00 0.000000000000E+00 0.000000000000E+00 2.000000000000E+00",
    "     0.000000000000E+00 0.000000000000E+00 0.000000000000E+00 1.000000000000E+00",
    "",
  ].join("\n");
  using sbasNavStore = s.parseRinexNav(new TextEncoder().encode(sbasNav));
  const storeSbasRecs = sbasNavStore.sbasRecords;
  try {
    assert.equal(storeSbasRecs.length, 1);
    assert.equal(storeSbasRecs[0].satellite, "S20");
    assert.equal(storeSbasRecs[0].knownMessageFrameTimeS, 345600);
  } finally {
    for (const r of storeSbasRecs) r.free();
  }

  // GlonassRecordJs.knownMessageFrameTimeS (both known and .9999E+09 sentinel)
  using kmsStore = s.parseRinexNav(readFixtureBytes("nav/KMS300DNK_R_20221591000_01H_MN.rnx"));
  const kmsGlos = kmsStore.glonassRecords;
  try {
    assert.equal(kmsGlos[0].satellite, fx.rinexFields.firstGloSat);
    assert.equal(kmsGlos[0].knownMessageFrameTimeS, fx.rinexFields.firstGloKnownFrameTime);
  } finally {
    for (const r of kmsGlos) r.free();
  }
  const gloSentinelNav = [
    "     3.04           N: GNSS NAV DATA    M: MIXED            RINEX VERSION / TYPE",
    "                                                            END OF HEADER",
    "R03 2022 06 08 09 45 00 5.807634443045E-05 9.094947017729E-13 9.999000000000E+08",
    "     1.200000000000E+04 0.000000000000E+00 0.000000000000E+00 0.000000000000E+00",
    "     1.200000000000E+04 0.000000000000E+00 0.000000000000E+00 0.000000000000E+00",
    "     1.800000000000E+04 0.000000000000E+00 0.000000000000E+00 0.000000000000E+00",
    "",
  ].join("\n");
  const sentinelGlos = s.parseRinexGlonassRecords(new TextEncoder().encode(gloSentinelNav));
  try {
    assert.equal(sentinelGlos[0].knownMessageFrameTimeS, undefined);
  } finally {
    for (const r of sentinelGlos) r.free();
  }

  // RinexNavFile.systemTimeOffsets & earthOrientations field values
  using kmsFile = s.parseRinexNavFile(readFixtureBytes("nav/KMS300DNK_R_20221591000_01H_MN.rnx"));
  const sto0 = kmsFile.systemTimeOffsets[0];
  assert.equal(sto0.satellite, fx.rinexFields.firstStoSat);
  assert.equal(sto0.offsetCode, fx.rinexFields.firstStoCode);
  assertBits(sto0.a0S, fx.rinexFields.firstStoA0Hex, "sto0.a0S");
  assert.equal(sto0.knownTransmissionTimeSow, fx.rinexFields.firstStoKnownTx);

  using eopFile = s.parseRinexNavFile(new TextEncoder().encode(fx.rinexFields.eopV4Text));
  const eops = eopFile.earthOrientations;
  assert.equal(eops.length, 2);
  assert.equal(eops[0].satellite, fx.rinexFields.firstEopSat);
  assert.equal(eops[0].messageToken, fx.rinexFields.firstEopToken);
  assertBits(eops[0].xp[0], fx.rinexFields.firstEopXp0Hex, "eop0.xp[0]");
  assertBits(eops[0].yp[0], fx.rinexFields.firstEopYp0Hex, "eop0.yp[0]");
  assertBits(eops[0].dut1[0], fx.rinexFields.firstEopDut10Hex, "eop0.dut1[0]");
  assert.equal(eops[0].knownTransmissionTimeSow, fx.rinexFields.firstEopKnownTx);
  assert.equal(eops[1].knownTransmissionTimeSow, fx.rinexFields.sentinelEopKnownTx);
});

test("extended surface: Geoid, Geodesic, Almanac, ERP, EOP, Frames, and LLS remaining surface", () => {
  const fx = fixtureJson("v470_goldens.json").extendedSurface;
  const degToRad = Math.PI / 180;

  // Geoid remaining constructors, *Rad methods, setReference, display/parse helpers
  using gtxFeet = s.GeoidGrid.fromProjGtxWithUnit(
    readFixtureBytes("geoid/geoid18_prvi_window.gtx"),
    s.GeoidLengthUnit.Feet,
  );
  assertBits(gtxFeet.sampleM(0, 0), fx.geoidExtra.gtxFeetSample00Hex, "gtxFeet sample(0,0)");
  using binUnspec = s.GeoidGrid.fromNgsBin(readFixtureBytes("geoid/geoid18_prvi_window_le.bin"));
  assertBits(binUnspec.sampleM(0, 0), fx.geoidExtra.binUnspecSample00Hex, "binUnspec sample(0,0)");
  assert.throws(
    () => binUnspec.checkFrameCompatibility("nad83_2011"),
    (err) => err.name === "GeoidLookupError" && err.detail?.kind === "unspecifiedGridFrame",
  );
  binUnspec.setReference(s.GeoidReference.geoid18Prvi());
  binUnspec.checkFrameCompatibility("nad83_2011");

  using cc = s.GeoidGrid.newCellCentered(
    40,
    -105,
    1,
    1,
    3,
    3,
    new Float64Array([10, 20, 30, 40, 50, 60, 70, 80, 90]),
  );
  assertBits(
    cc.undulationBiquadraticRad(41.5 * degToRad, -103.5 * degToRad),
    fx.geoidExtra.ccBiquadRadHex,
    "cc biquad rad",
  );

  using egm = s.egm96Grid();
  const latRad = 40.015 * degToRad;
  const lonRad = -105.2705 * degToRad;
  assertBits(
    egm.undulationCheckedRad(latRad, lonRad, s.GeoidInterpolation.Bilinear),
    fx.geoidExtra.egmChkRadHex,
    "egm undulationCheckedRad",
  );
  assertBits(
    egm.undulationOrGapRad(latRad, lonRad, s.GeoidInterpolation.Bilinear),
    fx.geoidExtra.egmGapRadHex,
    "egm undulationOrGapRad",
  );
  assertBits(
    egm.orthometricHeightCheckedRad(1655, latRad, lonRad, "wgs84", s.GeoidInterpolation.Bilinear),
    fx.geoidExtra.egmOrthoRadHex,
    "egm orthometricHeightCheckedRad",
  );
  assertBits(
    egm.ellipsoidalHeightCheckedRad(1670, latRad, lonRad, "wgs84", s.GeoidInterpolation.Bilinear),
    fx.geoidExtra.egmEllipRadHex,
    "egm ellipsoidalHeightCheckedRad",
  );
  assertBits(
    egm.orthometricHeightOrGapRad(1655, latRad, lonRad, "wgs84", s.GeoidInterpolation.Bilinear),
    fx.geoidExtra.egmOrthoGapRadHex,
    "egm orthometricHeightOrGapRad",
  );
  assertBits(
    egm.ellipsoidalHeightOrGapRad(1670, latRad, lonRad, "wgs84", s.GeoidInterpolation.Bilinear),
    fx.geoidExtra.egmEllipGapRadHex,
    "egm ellipsoidalHeightOrGapRad",
  );
  assertBits(
    egm.ellipsoidalHeightOrGapDeg(1670, 40.015, -105.2705, "wgs84", s.GeoidInterpolation.Bilinear),
    fx.geoidExtra.egmEllipGapDegHex,
    "egm ellipsoidalHeightOrGapDeg",
  );
  assert.equal(s.geoidReferenceFrameDisplay("wgs84"), "WGS 84");
  assert.deepEqual(s.geoidVerticalDatumParseLabel("NAVD88"), { kind: "navd88" });
  assert.equal(s.geoidVerticalDatumDisplay({ kind: "egm96" }), "EGM96");
  assert.equal(
    s.geoidInterpolationLabel(s.GeoidInterpolation.NgsIntgSpline),
    "NOAA INTG v3.4 bicubic spline",
  );

  // GeodesicEllipsoid & GeodesicPolygon remaining methods
  using wgs = s.GeodesicEllipsoid.wgs84();
  const oct = Float64Array.from([0, 0, 0, 90, 90, 0]);
  const line = Float64Array.from([0, 0, 0, 1, 1, 1]);
  const outer = Float64Array.from([0, 0, 0, 2, 2, 2, 2, 0]);
  const hole = Float64Array.from([0.5, 0.5, 1.5, 0.5, 1.5, 1.5, 0.5, 1.5]);
  assertBits(
    wgs.polygonAreaPerimeter(oct).areaM2,
    fx.geodesicExtra.wgsPolyAreaHex,
    "wgs poly area",
  );
  assertBits(
    wgs.polygonAreaPerimeter(oct).perimeterM,
    fx.geodesicExtra.wgsPolyPerimHex,
    "wgs poly perim",
  );
  assertBits(
    wgs.polygonAreaPerimeterWith(oct, { reverse: true, signed: false }).areaM2,
    fx.geodesicExtra.wgsPolyWithAreaHex,
    "wgs poly with",
  );
  assertBits(wgs.polylineLength(line).perimeterM, fx.geodesicExtra.wgsLineLenHex, "wgs line len");
  assertBits(
    wgs.polygonWithHolesAreaPerimeter(outer, [hole]).areaM2,
    fx.geodesicExtra.wgsHolesAreaHex,
    "wgs holes area",
  );
  assertBits(
    wgs.polygonWithHolesAreaPerimeterWith(outer, [hole], { reverse: true }).exteriorAreaM2,
    fx.geodesicExtra.wgsHolesWithExtHex,
    "wgs holes with",
  );

  using pFromEl = wgs.polygon();
  using pStatic = s.GeodesicPolygon.wgs84();
  for (const [la, lo] of [
    [0, 0],
    [0, 90],
    [90, 0],
  ]) {
    pFromEl.addPoint(la, lo);
    pStatic.addPoint(la, lo);
  }
  assert.equal(pFromEl.equals(pStatic), true);
  assertBits(pStatic.compute().areaM2, fx.geodesicExtra.wgsPResAreaHex, "GeodesicPolygon.wgs84");

  using plFromEl = wgs.polyline();
  using plStatic = s.GeodesicPolygon.polyline(wgs);
  using plWgs = s.GeodesicPolygon.wgs84Polyline();
  for (const [la, lo] of [
    [0, 0],
    [0, 1],
    [1, 1],
  ]) {
    plFromEl.addPoint(la, lo);
    plStatic.addPoint(la, lo);
    plWgs.addPoint(la, lo);
  }
  assert.equal(plFromEl.equals(plStatic), true);
  assert.equal(plStatic.equals(plWgs), true);
  assertBits(plWgs.compute().perimeterM, fx.geodesicExtra.wgsPlResPerimHex, "wgs84Polyline");

  // GnssAlmanac byte/week parsers & labels
  assert.equal(s.almanacFormatLabel(s.AlmanacFormat.Sem), "sem");
  assert.equal(s.almanacHealthLabel(s.AlmanacHealth.PartiallyHealthy), "partiallyHealthy");
  const ref2026 = { year: 2026, month: 6, day: 1 };
  using semBytes = s.GnssAlmanac.parseSemBytes(
    readFixtureBytes("gnss_almanac/navcen_2026_w402.al3"),
    ref2026,
  );
  using yumaBytes = s.GnssAlmanac.parseYumaBytes(
    readFixtureBytes("gnss_almanac/navcen_2026_w402.alm"),
    ref2026,
  );
  using semWeek = s.GnssAlmanac.parseSemWithReferenceWeek(
    readFixtureText("gnss_almanac/navcen_2026_w402.al3"),
    2421,
  );
  using yumaWeek = s.GnssAlmanac.parseYumaWithReferenceWeek(
    readFixtureText("gnss_almanac/navcen_2026_w402.alm"),
    2421,
  );
  assert.equal(semBytes.equals(semWeek), true);
  assert.equal(yumaBytes.equals(yumaWeek), true);
  using g01Obj = semBytes.record("G01");
  using g01Round = s.AlmanacRecord.fromObject(g01Obj.toObject());
  assert.equal(g01Round.equals(g01Obj), true);

  // IgsErpFile.parseBytes, evaluate, evaluateWithOptions, convention labels
  using erpBytes = s.IgsErpFile.parseBytes(
    readFixtureBytes("igs_erp/COD0OPSFIN_20240350000_01D_01D_ERP.ERP"),
  );
  using instErp = s.Instant.fromUtc(2024, 2, 4, 11, 59, 0);
  assertBits(
    erpBytes.evaluate(instErp).ut1MinusUtcS,
    fx.eopErpAlmanacExtra.codEvalInstUt1Hex,
    "erp.evaluate",
  );
  assertBits(
    erpBytes.evaluateWithOptions(
      { year: 2024, month: 2, day: 7 },
      { outOfRangePolicy: s.ErpOutOfRangePolicy.ExtrapolateRtklib },
    ).ut1MinusUtcS,
    fx.eopErpAlmanacExtra.codEvalOptsUt1Hex,
    "erp.evaluateWithOptions",
  );
  assert.equal(s.erpUt1ConventionLabel(s.ErpUt1Convention.Ut1MinusUtc), "ut1MinusUtc");
  assert.equal(s.erpLodConventionLabel(s.ErpLodConvention.LodR), "lodR");
  assert.equal(s.erpLodConventionHasZonalTidesRemoved(s.ErpLodConvention.LodR), true);
  assert.equal(s.erpZonalTidePolicyLabel(s.ErpZonalTidePolicy.RestoreIers2010), "restoreIers2010");
  assert.equal(
    s.erpOutOfRangePolicyLabel(s.ErpOutOfRangePolicy.ExtrapolateRtklib),
    "extrapolateRtklib",
  );

  // C04Table, TimeTables.fromC04AndLeaps, TimeScales, PolarMotionSample, PolarMotionSeries
  assert.equal(s.eopFlagLabel(s.EopFlag.Final), "final");
  assert.equal(s.finalsValueSourceLabel(s.FinalsValueSource.BulletinB), "bulletinB");
  assert.equal(s.celestialPoleConventionLabel(s.CelestialPoleConvention.Iau2000A), "iau2000A");
  assert.equal(s.missingFieldPolicyLabel(s.MissingFieldPolicy.Zero), "zero");
  assert.equal(s.c04SeriesLabel(s.C04Series.Eop20C04), "eop20C04");
  assert.equal(s.leapSecondFileFormatLabel(s.LeapSecondFileFormat.UsnoTaiUtcDat), "usnoTaiUtcDat");
  assert.ok(s.plateMotionModelLabel(s.PlateMotionModel.Itrf2020Pmm).includes("ITRF2020"));
  assert.ok(s.plateMotionModelProvenance(s.PlateMotionModel.Itrf2020Pmm).length > 0);

  using c04 = s.parseEop20C04(readFixtureBytes("eop/eopc04_20_excerpt.txt"));
  using leaps = s.parseLeapSecondsList(readFixtureBytes("eop/iers_leap-seconds.list"));
  const c04Ut1 = c04.toUt1Entries();
  assert.equal(c04Ut1.length, fx.eopErpAlmanacExtra.c04Ut1Count);
  const c04PmSamples = c04.toPolarMotionSamples(leaps);
  assert.equal(c04PmSamples.length, fx.eopErpAlmanacExtra.c04PmSamplesCount);
  for (const pm of c04PmSamples) pm.free();

  using c04PmProv = c04.toPolarMotionProvider(leaps);
  const tdb2017 = fixtureJson("v470_goldens.json").eopData.tdb2017;
  assertBitsArray(
    c04PmProv.polarMotionAtTdbSeconds(tdb2017),
    fx.eopErpAlmanacExtra.c04PmEvalHex,
    "c04.toPolarMotionProvider",
  );
  const [cb0, cb1] = c04.bracketIers2010Samples(57753);
  try {
    assert.deepEqual([cb0.mjdUtc, cb1.mjdUtc], fx.eopErpAlmanacExtra.c04BracketMjds);
  } finally {
    cb0.free();
    cb1.free();
  }

  using c04Tables = s.TimeTables.fromC04AndLeaps(c04, leaps);
  using tsC04 = s.TimeScales.fromUtcWithTables(2017, 1, 2, 6, 0, 0, c04Tables);
  assertBits(tsC04.ut1Fraction, fx.eopErpAlmanacExtra.tsC04Ut1Hex, "TimeTables.fromC04AndLeaps");

  using tsBuiltin = s.TimeScales.fromUtc(2024, 6, 15, 12, 0, 0);
  using tsScale = s.TimeScales.fromScale(s.TimeScale.Gpst, 2024, 6, 15, 12, 0, 18);
  assertBits(tsBuiltin.ut1Fraction, fx.eopErpAlmanacExtra.tsBuiltinUt1Hex, "TimeScales.fromUtc");
  assertBits(
    tsScale.ut1Fraction,
    fx.eopErpAlmanacExtra.tsScaleBuiltinUt1Hex,
    "TimeScales.fromScale",
  );
  const gmstVal = tsBuiltin.gmstRadiansWithValidity("strict");
  const gastVal = tsBuiltin.gastRadiansWithValidity("strict");
  assert.equal(gmstVal.ut1Degraded, null);
  assert.equal(gastVal.ut1Degraded, null);
  assertBits(gmstVal.value, fx.eopErpAlmanacExtra.gmstBuiltinHex, "gmstRadiansWithValidity");
  assertBits(gastVal.value, fx.eopErpAlmanacExtra.gastBuiltinHex, "gastRadiansWithValidity");
  assertBitsArray(
    tsBuiltin.gcrsToItrsMatrix(),
    fx.eopErpAlmanacExtra.matG2iHex,
    "gcrsToItrsMatrix",
  );
  assertBitsArray(
    tsBuiltin.itrsToGcrsMatrix(),
    fx.eopErpAlmanacExtra.matI2gHex,
    "itrsToGcrsMatrix",
  );

  using pmArc = s.PolarMotionSample.fromArcseconds(tdb2017 - 86400, 0.1, 0.2);
  assertBits(pmArc.xpRad, fx.eopErpAlmanacExtra.pmS0XpRadHex, "PolarMotionSample.fromArcseconds");
  using pmRad = s.PolarMotionSample.fromRadians(tdb2017 + 86400, pmArc.xpRad, pmArc.ypRad);
  using pmManualBase = new s.PolarMotionSeriesEarthOrientationProvider([
    s.PolarMotionSample.fromArcseconds(tdb2017 - 86400, 0.1, 0.2),
    s.PolarMotionSample.fromRadians(tdb2017 + 86400, pmArc.xpRad, pmArc.ypRad),
  ]);
  using pmManualEntries = pmManualBase.withTimeTableEntries(leaps, c04Ut1);
  using pmManualPerm = pmManualEntries.withValidity("permissive");
  using pmOrient = pmManualPerm.orientationAtTdbSeconds(tdb2017);
  assertBitsArray(
    pmOrient.gcrfToItrfMatrix(),
    fx.eopErpAlmanacExtra.pmManualG2iHex,
    "PolarMotionSeries withTimeTableEntries+withValidity",
  );
  assert.equal(pmRad.xpRad, pmArc.xpRad);

  // Zero-column (n = 0) mismatched-row refusal on BVLS, NNLS, and nnlsWithOptions
  const empty = new Float64Array(0);
  const b2 = new Float64Array([1, 2]);
  assert.throws(
    () => s.lsqLinearBvls(empty, b2, 3, 0, empty, empty),
    (err) => err.name === "LinearLeastSquaresError" && err.detail?.kind === "INVALID_ARGUMENT",
  );
  assert.throws(
    () => s.nnls(empty, b2, 3, 0),
    (err) => err.name === "LinearLeastSquaresError" && err.detail?.kind === "INVALID_ARGUMENT",
  );
  assert.throws(
    () => s.nnlsWithOptions(empty, b2, 3, 0),
    (err) => err.name === "LinearLeastSquaresError" && err.detail?.kind === "INVALID_ARGUMENT",
  );
});

test("extended surface: remaining constructors, helpers, and getters", () => {
  const fx = fixtureJson("v470_goldens.json");

  // LeapSecondFile remaining methods & getters
  using leaps = s.parseLeapSecondsList(readFixtureBytes("eop/iers_leap-seconds.list"));
  assert.deepEqual(leaps.expiresDate, { year: 2027, month: 6, day: 28 });
  assert.equal(leaps.expiresNtpS, "4023129600");
  assert.equal(leaps.updatedNtpS, "3992312697");
  assert.equal(leaps.isExpiredAtJd(2441317.5), false);
  assert.equal(leaps.isExpiredAtJd(2500000.5), true);
  const leapEntries = leaps.toLeapSecondEntries();
  assert.ok(leapEntries.length > 0 && leapEntries[0].taiUtc === 10);

  // TimeTables & TimeScales remaining methods & getters
  using tables = s.TimeTables.embedded();
  assert.ok(Array.isArray(tables.ut1Entries) && tables.ut1Entries.length > 0);
  using ts = s.TimeScales.fromUtc(2024, 6, 15, 12, 0, 0);
  assert.ok(Number.isFinite(ts.deltaTSeconds) && ts.deltaTSeconds > 60);
  assert.ok(Number.isFinite(ts.meanObliquityRadians) && ts.meanObliquityRadians > 0.4);
  assert.ok(Number.isFinite(ts.ut1Jd));
  using ut1Split = ts.ut1JdSplit;
  assert.ok(Number.isFinite(ut1Split.whole) && Number.isFinite(ut1Split.fraction));
  const g2mod = ts.gcrsToMeanOfDateMatrix();
  const mod2g = ts.meanOfDateToGcrsMatrix();
  const nutAng = ts.nutationAngles();
  const nutMat = ts.nutationMatrix();
  const precMat = ts.precessionMatrix();
  assert.equal(g2mod.length, 9);
  assert.equal(mod2g.length, 9);
  assert.equal(nutAng.length, 2);
  assert.equal(nutMat.length, 9);
  assert.equal(precMat.length, 9);
  // Orthogonal transpose identity between gcrsToMeanOfDateMatrix and meanOfDateToGcrsMatrix
  assert.ok(Math.abs(g2mod[1] - mod2g[3]) < 1e-14);

  // PolarMotionSample remaining getter
  using pm = s.PolarMotionSample.fromRadians(12345.0, 1e-6, 2e-6);
  assert.equal(pm.epochTdbSeconds, 12345.0);

  // GeodesicEllipsoid remaining getters
  using wgs = s.GeodesicEllipsoid.wgs84();
  assert.equal(wgs.equatorialRadiusM, 6378137.0);
  assert.ok(Math.abs(wgs.flattening - 1 / 298.257223563) < 1e-15);

  // GeoidGrid & GeoidReference remaining constructors, presets, and getters
  using egm = s.egm96Grid();
  assert.ok(Number.isFinite(egm.dlatDeg) && egm.dlatDeg > 0);
  assert.ok(Number.isFinite(egm.dlonDeg) && egm.dlonDeg > 0);
  assert.ok(Number.isFinite(egm.latMinDeg));
  assert.ok(Number.isFinite(egm.lonMinDeg));
  assert.ok(Number.isFinite(egm.nodeLatMaxDeg));
  assert.ok(Number.isFinite(egm.nodeLonMaxDeg));

  using refCtor = new s.GeoidReference("wgs84", "egm96");
  using refPlain = s.GeoidReference.fromPlain({
    referenceFrame: "wgs84",
    verticalDatum: "egm2008",
    modelName: "EGM2008",
    modelYear: "2008",
    referenceEllipsoid: "WGS 84",
    tideSystem: "tideFree",
    epsgCode: "EPSG:3855",
    prescribedInterpolation: "bilinear",
  });
  assert.equal(refCtor.referenceFrame.kind, "wgs84");
  assert.equal(refCtor.verticalDatum.kind, "egm96");
  assert.equal(refPlain.epsgCode, "EPSG:3855");
  assert.equal(refPlain.modelYear, "2008");
  assert.equal(refPlain.prescribedInterpolation, s.GeoidInterpolation.Bilinear);
  assert.equal(refPlain.referenceEllipsoid, "WGS 84");
  assert.equal(refPlain.tideSystem, "tideFree");
  for (const preset of [
    s.GeoidReference.egm2008(),
    s.GeoidReference.geoid18Conus(),
    s.GeoidReference.geoid12bConus(),
    s.GeoidReference.geoid12bHawaii(),
    s.GeoidReference.geoid12bSamoa(),
    s.GeoidReference.geoid12bGuam(),
  ]) {
    try {
      assert.ok(preset.referenceFrame && preset.verticalDatum);
    } finally {
      preset.free();
    }
  }

  // GNSS Almanac remaining methods & getters
  using sem = s.GnssAlmanac.parseSem(readFixtureText("gnss_almanac/navcen_2026_w402.al3"), {
    year: 2026,
    month: 6,
    day: 1,
  });
  using semTitled = sem.withTitle("NAVCEN W402");
  assert.equal(semTitled.title, "NAVCEN W402");
  using rec = sem.record("G01");
  const toaInst = rec.toaInstant();
  assert.equal(toaInst.scale, "GPST");
  assert.equal(rec.prn, 1);
  assert.equal(typeof rec.rawWeek, "number");
  assert.equal(typeof rec.toaS, "number");
  assert.ok(Number.isFinite(rec.eccentricity));
  assert.ok(Number.isFinite(rec.inclinationRad));
  assert.ok(Number.isFinite(rec.omegaDotRadS));
  assert.ok(Number.isFinite(rec.sqrtAMSqrt));
  assert.ok(Number.isFinite(rec.omega0Rad));
  assert.ok(Number.isFinite(rec.argumentOfPerigeeRad));
  assert.ok(Number.isFinite(rec.meanAnomalyRad));
  assert.ok(Number.isFinite(rec.af0S));
  assert.ok(Number.isFinite(rec.af1SS));
  assert.equal(typeof rec.svn, "number");
  assert.equal(typeof rec.ura, "number");
  assert.equal(typeof rec.satelliteConfig, "number");

  // IGS ERP arcsec helper
  assert.ok(Math.abs(s.igsErpArcsecToRad(1.0) - Math.PI / 648000) < 1e-18);

  // Linear least squares & QP remaining getters
  const aEye = new Float64Array([1, 0, 0, 1]);
  const bVec = new Float64Array([1, 2]);
  using bvls = s.lsqLinearBvls(
    aEye,
    bVec,
    2,
    2,
    new Float64Array([0, 0]),
    new Float64Array([5, 5]),
  );
  assert.ok(bvls.nit >= 0 && bvls.factorizations >= 0 && Number.isFinite(bvls.optimality));
  using nnlsRes = s.nnls(aEye, bVec, 2, 2);
  assert.ok(nnlsRes.factorizations >= 0);
  using qp = s.solveDenseQp(
    new Float64Array([2, 0, 0, 2]),
    new Float64Array([-2, -4]),
    null,
    null,
    new Float64Array([0, 0]),
    new Float64Array([10, 10]),
  );
  assert.ok(qp.steps >= 0);
  assert.equal(qp.lowerMultipliers.length, 2);
  assert.equal(qp.upperMultipliers.length, 2);

  // SbasRecordJs remaining getters
  const sbasNav = [
    "     3.04           N: GNSS NAV DATA    M: MIXED            RINEX VERSION / TYPE",
    "                                                            END OF HEADER",
    "S20 2020 06 25 00 00 00 1.000000000000E-06 2.000000000000E-12 3.456000000000E+05",
    "     4.216400000000E+04 0.000000000000E+00 1.000000000000E-04 0.000000000000E+00",
    "     0.000000000000E+00 0.000000000000E+00 2.000000000000E-04 2.000000000000E+00",
    "     0.000000000000E+00 0.000000000000E+00 3.000000000000E-04 7.000000000000E+00",
    "",
  ].join("\n");
  using sbasNavStore = s.parseRinexNav(new TextEncoder().encode(sbasNav));
  const sbasRecs = sbasNavStore.sbasRecords;
  try {
    const r = sbasRecs[0];
    assert.equal(r.accelerationMS2.length, 3);
    assert.ok(Number.isFinite(r.af0S));
    assert.ok(Number.isFinite(r.af1SS));
    assert.equal(r.iodn, 7);
    assert.equal(r.uraM, 2);
  } finally {
    for (const r of sbasRecs) r.free();
  }

  // Terrain Horizon remaining methods & getters
  using terrain = s.MmapTerrain.fromBytes(hexToBytes(fx.terrainHorizon.dtedStoreHex));
  using dac = s.Egm96FifteenMinuteGeoid.fromWw15mghDacBytes(new Uint8Array(721 * 1440 * 2));
  using tgm = s.TerrainGeoidModel.egm96OneDegree();
  using emOne = s.HorizonEarthModel.wgs84Egm96OneDegree();
  using em15 = s.HorizonEarthModel.wgs84Egm96FifteenMinute(dac);
  using emGrid = s.HorizonEarthModel.wgs84GeoidGrid(egm);
  using emFromTgm = s.HorizonEarthModel.fromTerrainGeoidModel(tgm);
  assert.equal(emOne.kind, "wgs84Egm96OneDegree");
  assert.equal(em15.kind, "wgs84Egm96FifteenMinute");
  assert.equal(emGrid.kind, "wgs84GeoidGrid");
  assert.equal(emFromTgm.kind, "wgs84Egm96OneDegree");

  using wgsPt = new s.Wgs84Geodetic((36.5 * Math.PI) / 180, (-106.0 * Math.PI) / 180, 2200);
  using itrfPt = new s.ItrfPositionM(-1414000, -4930000, 3774000);
  using stGeo = s.HorizonStation.fromGeodetic(wgsPt);
  using stItrf = s.HorizonStation.fromItrf(itrfPt);
  assert.equal(stGeo.kind, "geodetic");
  assert.equal(stItrf.kind, "itrf");

  using mask = s.HorizonMask.compute(
    terrain,
    stGeo,
    { azimuthStepDeg: 45, minRangeM: 500, maxRangeM: 2000, rangeStepM: 500, antennaHeightM: 12 },
    emGrid,
  );
  assert.equal(mask.antennaHeightM, 12);
  assert.equal(mask.azimuthStepDeg, 45);
  assert.equal(mask.minRangeM, 500);
  assert.equal(mask.maxRangeM, 2000);
  assert.equal(mask.rangeStepM, 500);
  const sec0 = mask.sectorAtAzimuthRad(0);
  assert.equal(sec0.azimuthDeg, 0);
  assert.equal(mask.verdictRad(0, Math.PI / 4), s.HorizonVerdict.Clear);
});

test("SbasIonoGrid: rejects non-finite IGP fields and guards slantDelayM overflow", () => {
  using rx = new s.Wgs84Geodetic((32.5 * Math.PI) / 180, (-102.5 * Math.PI) / 180, 0);
  const fL1 = 1575.42e6;
  const makeCorners = (verticalDelayM) => [
    { latDeg: 30, lonDeg: -105, verticalDelayM, giveVarianceM2: 0.5, t0J2000S: 100 },
    { latDeg: 30, lonDeg: -100, verticalDelayM, giveVarianceM2: 0.5, t0J2000S: 100 },
    { latDeg: 35, lonDeg: -105, verticalDelayM, giveVarianceM2: 0.5, t0J2000S: 100 },
    { latDeg: 35, lonDeg: -100, verticalDelayM, giveVarianceM2: 0.5, t0J2000S: 100 },
  ];

  using zeroGrid = new s.SbasIonoGrid(makeCorners(0.0), 1);
  assert.equal(zeroGrid.slantDelayM(rx, Math.PI / 2, 0, fL1), 0.0);
  assert.equal(zeroGrid.slantDelayM(rx, Math.PI / 2, 0, 1e-200), 0.0);
  assert.equal(zeroGrid.slantVarianceM2(rx, Math.PI / 2, 0, 1e-200, 160), undefined);
  assert.equal(zeroGrid.slantVarianceDo229M2(rx, Math.PI / 2, 0, 1e-200), undefined);

  using normalGrid = new s.SbasIonoGrid(makeCorners(1.0), 1);
  const l1Delay = normalGrid.slantDelayM(rx, Math.PI / 2, 0, fL1);
  assert.ok(typeof l1Delay === "number" && Number.isFinite(l1Delay) && l1Delay > 0);
  assert.equal(normalGrid.slantDelayM(rx, Math.PI / 2, 0, 1e-200), undefined);

  using hugeDelayGrid = new s.SbasIonoGrid(makeCorners(1e308), 1);
  assert.equal(hugeDelayGrid.slantDelayM(rx, (10 * Math.PI) / 180, 0, fL1), undefined);

  // Store-backed SbasCorrectionStore.ionoSlantDelayM also guards frequency overflow.
  const fx = fixtureJson("v470_goldens.json").extendedSurface.sbasStoreHandle;
  using store = new s.SbasCorrectionStore();
  for (const hex of fx.framesHex) {
    store.ingest(hexToBytes(hex), "framed250", "S20", fx.week, fx.towS);
  }
  const degToRad = Math.PI / 180;
  const storeNominal = store.ionoSlantDelayM(
    "S20",
    40 * degToRad,
    0,
    50,
    40 * degToRad,
    210 * degToRad,
    fL1,
  );
  assert.ok(typeof storeNominal === "number" && Number.isFinite(storeNominal));
  // A longitude of many turns has a result too. 4.7.0 took off one turn at a time.
  const delayAtLongitude = (lonRad) =>
    store.ionoSlantDelayM("S20", 40 * degToRad, lonRad, 50, 40 * degToRad, 210 * degToRad, fL1);
  assert.ok(Math.abs(delayAtLongitude(2 * Math.PI) - storeNominal) < 1e-9);
  for (const lonRad of [1e10, -1e10, 1e155, -1e155]) {
    const delay = delayAtLongitude(lonRad);
    assert.ok(delay === undefined || Number.isFinite(delay));
  }
  assert.equal(
    store.ionoSlantDelayM("S20", 40 * degToRad, 0, 50, 40 * degToRad, 210 * degToRad, 1e-200),
    undefined,
  );

  // Non-finite numeric IGP fields are rejected with RangeError in SbasIonoGrid, SPP, and FDE.
  const { req } = makeSppFixture();
  using sp3 = s.loadSp3(readFixtureBytes("GRG0MGXFIN_20201760000_01D_15M_ORB.SP3"));
  const badValues = [Number.NaN, Number.POSITIVE_INFINITY, Number.NEGATIVE_INFINITY];
  const fields = ["latDeg", "lonDeg", "verticalDelayM", "giveVarianceM2", "t0J2000S"];
  for (const field of fields) {
    for (const bad of badValues) {
      const igps = makeCorners(1.0);
      igps[0] = { ...igps[0], [field]: bad };
      assert.throws(
        () => new s.SbasIonoGrid(igps, 1),
        (err) => err instanceof RangeError && err.message.includes(field),
        `expected RangeError from SbasIonoGrid for ${field}=${bad}`,
      );
      assert.throws(
        () =>
          sp3.solveSpp({
            ...req,
            corrections: { ionosphere: true, troposphere: false },
            sbasIono: { iodi: 1, igps },
          }),
        (err) => err instanceof RangeError && err.message.includes(field),
        `expected RangeError from SppRequest.sbasIono for ${field}=${bad}`,
      );
      assert.throws(
        () =>
          sp3.fde({
            ...req,
            corrections: { ionosphere: true, troposphere: false },
            sbasIono: { iodi: 1, igps },
          }),
        (err) => err instanceof RangeError && err.message.includes(field),
        `expected RangeError from FdeRequest.sbasIono for ${field}=${bad}`,
      );
    }
  }
});

test("IgsErpFile: rejects extrapolated pole coordinates that overflow arcsecond conversion", () => {
  const erpText = [
    "version 2",
    "  MJD       Xpole    Ypole   UT1-UTC    LOD   Xsig   Ysig   UTsig LODsig  Nr Nf Nt     Xrt    Yrt  Xrtsig Yrtsig",
    '               10**-6"        .1us    .1us/d    10**-6"     .1us  .1us/d                10**-6"/d    10**-6"/d',
    "60344.50    56729   225125     31770    -29      4      4       0      8   0  0  0 2000000 2000000      15     15",
    "60345.50    54781   226968     32637  -1523      4      4       0      8   0  0  0 2000000 2000000      15     15",
    "",
  ].join("\n");
  using erp = s.IgsErpFile.parse(erpText);
  const opts = { outOfRangePolicy: "extrapolateRtklib" };

  const finiteVal = erp.evaluateAtUtcMjd(60350.0, opts);
  assert.equal(finiteVal.extrapolated, true);
  assert.ok(Number.isFinite(finiteVal.xpRad) && Number.isFinite(finiteVal.xpArcsec));
  assert.ok(Number.isFinite(finiteVal.ypRad) && Number.isFinite(finiteVal.ypArcsec));

  for (const mjd of [1e308, -1e308]) {
    assert.throws(
      () => erp.evaluateAtUtcMjd(mjd, opts),
      (err) =>
        err.name === "ErpError" &&
        err.detail?.kind === "INVALID_INPUT" &&
        err.detail?.field === "mjd_utc" &&
        /arcsecond/.test(err.detail?.reason ?? ""),
      `expected ErpError(INVALID_INPUT) from evaluateAtUtcMjd(${mjd})`,
    );
  }

  const highRateErpText = [
    "version 2",
    "  MJD       Xpole    Ypole   UT1-UTC    LOD   Xsig   Ysig   UTsig LODsig  Nr Nf Nt     Xrt    Yrt  Xrtsig Yrtsig",
    '               10**-6"        .1us    .1us/d    10**-6"     .1us  .1us/d                10**-6"/d    10**-6"/d',
    "60344.50    56729   225125     31770    -29      4      4       0      8   0  0  0   1e301  1e301      15     15",
    "60345.50    54781   226968     32637  -1523      4      4       0      8   0  0  0   1e301  1e301      15     15",
    "",
  ].join("\n");
  using highRateErp = s.IgsErpFile.parse(highRateErpText);
  assert.throws(
    () =>
      highRateErp.evaluateWithOptions(
        { scale: "UTC", representation: { kind: "julianDate", jdWhole: 5e13, fraction: 0 } },
        opts,
      ),
    (err) =>
      err.name === "ErpError" &&
      err.detail?.kind === "INVALID_INPUT" &&
      err.detail?.field === "mjd_utc" &&
      /arcsecond/.test(err.detail?.reason ?? ""),
    "expected ErpError(INVALID_INPUT) from evaluateWithOptions on arcsecond overflow",
  );
});
