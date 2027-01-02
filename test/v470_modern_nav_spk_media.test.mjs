import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import zlib from "node:zlib";
import { fileURLToPath } from "node:url";

import * as s from "@neilberkman/sidereon";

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

test("batchMedia: predictBatch, predictWithMedia*, predictBatchWithMedia*, and MmapTerrain DTED constructors", () => {
  const fx = fixtureJson("v470_goldens.json").batchMedia;
  const sp3 = s.loadSp3(readFixtureBytes("GRG0MGXFIN_20201760000_01D_15M_ORB.SP3"));
  const nav = s.loadRinexNav(readFixtureBytes("nav/ESBC00DNK_R_20201770000_01D_MN.rnx"));
  nav.setSelectionPolicy(s.BroadcastSelectionPolicy.RtklibNearestReference);
  const ionex = s.loadIonex(readFixtureBytes("synthetic_2map_7x7.20i"));

  const rx = Float64Array.from(fx.rxM);
  const tSp3 = hexToF64(fx.tSp3Hex);
  const tNav = hexToF64(fx.tNavHex);
  const sats = fx.sp3Sats;
  const rxFlat3 = Float64Array.from([...rx, ...rx, ...rx]);
  const epochs3 = Float64Array.of(tSp3, tSp3, tSp3);

  // Polymorphic predictBatch accepts Sp3 directly or EphemerisSource
  const batchFromSp3 = s.predictBatch(sp3, sats, rxFlat3, epochs3);
  assert.equal(batchFromSp3.count, 3);
  for (let i = 0; i < 3; i += 1) {
    assert.equal(batchFromSp3.isOk(i), true);
    assertBits(
      batchFromSp3.observables(i).geometricRangeM,
      fx.sp3BatchRangesHex[i],
      `predictBatch[${i}]`,
    );
  }
  const ephSource = sp3.asEphemerisSource();
  const batchFromSource = s.predictBatch(ephSource, sats, rxFlat3, epochs3);
  assertBits(
    batchFromSource.observables(0).geometricRangeM,
    fx.sp3BatchRangesHex[0],
    "predictBatch(EphemerisSource)[0]",
  );

  // predictWithMedia* + predictBatchWithMedia* with VMF1 + custom Met + inline Ionex (non-consuming!)
  const mediaOptsIonex = {
    troposphere: {
      met: { pressureHpa: 980.0, temperatureK: 285.15, relativeHumidity: 0.45 },
      mapping: { kind: "vmf1", ah: 0.00123, aw: 0.00058 },
    },
    ionosphere: {
      kind: "ionex",
      ionex,
      policy: { coverage: "hold" },
    },
  };
  const scalarMedia = s.predictWithMedia(sp3, sats[0], rx, tSp3, mediaOptsIonex);
  assertBits(scalarMedia.rangeM, fx.sp3MediaScalar.rangeHex, "scalarMedia.rangeM");
  assertBits(scalarMedia.troposphereM, fx.sp3MediaScalar.tropoHex, "scalarMedia.troposphereM");
  assertBits(scalarMedia.ionosphereM, fx.sp3MediaScalar.ionoHex, "scalarMedia.ionosphereM");
  assertBits(scalarMedia.mediaTotalM, fx.sp3MediaScalar.totalHex, "scalarMedia.mediaTotalM");
  assertBits(
    scalarMedia.prediction.geometricRangeM,
    fx.sp3MediaScalar.geomRangeHex,
    "scalarMedia.prediction.geometricRangeM",
  );
  const scalarMediaObj = scalarMedia.media;
  assertBits(scalarMediaObj.troposphereM, fx.sp3MediaScalar.tropoHex, "scalarMedia.media.tropo");
  assertBits(scalarMediaObj.ionosphereM, fx.sp3MediaScalar.ionoHex, "scalarMedia.media.iono");
  assertBits(scalarMediaObj.totalM, fx.sp3MediaScalar.totalHex, "scalarMedia.media.total");

  // Trailing explicit ionex arg works too, and ionex handle stays live across both calls!
  const scalarSp3 = s.predictWithMediaSp3(
    sp3,
    sats[0],
    rx,
    tSp3,
    {
      troposphere: mediaOptsIonex.troposphere,
      ionosphere: { kind: "ionex", policy: { coverage: "hold" } },
    },
    ionex,
  );
  assertBits(scalarSp3.rangeM, fx.sp3MediaScalar.rangeHex, "scalarSp3.rangeM");

  const batchMedia = s.predictBatchWithMedia(sp3, sats, rxFlat3, epochs3, mediaOptsIonex);
  assert.equal(batchMedia.count, 3);
  for (let i = 0; i < 3; i += 1) {
    assert.equal(batchMedia.isOk(i), true);
    assert.equal(batchMedia.error(i), undefined);
    assert.equal(batchMedia.errorDetail(i), undefined);
    assert.equal(batchMedia.detail(i), undefined);
    assertBits(batchMedia.observables(i).rangeM, fx.sp3MediaBatchRangesHex[i], `batchMedia[${i}]`);
  }
  const batchMediaSp3 = s.predictBatchWithMediaSp3(sp3, sats, rxFlat3, epochs3, mediaOptsIonex);
  assertBits(batchMediaSp3.observables(0).rangeM, fx.sp3MediaScalar.rangeHex, "batchMediaSp3[0]");

  // PredictMediaBatch per-item failure marshaling (out-of-coverage SP3, missing sat, strict IONEX)
  const mixedBatch = s.predictBatchWithMedia(
    sp3,
    [sats[0], sats[0], "G04"],
    rxFlat3,
    Float64Array.of(tSp3, tSp3 - 10_000_000.0, tSp3),
    mediaOptsIonex,
  );
  assert.equal(mixedBatch.count, 3);
  assert.equal(mixedBatch.isOk(0), true);
  assert.equal(mixedBatch.error(0), undefined);
  assert.equal(mixedBatch.errorDetail(0), undefined);
  assert.equal(mixedBatch.detail(0), undefined);
  assertBits(mixedBatch.observables(0).rangeM, fx.sp3MediaScalar.rangeHex, "mixedBatch[0]");

  assert.equal(mixedBatch.isOk(1), false);
  assert.equal(mixedBatch.error(1), fx.sp3MediaFailBatch.row1Error);
  const row1Detail = mixedBatch.errorDetail(1);
  assert.equal(row1Detail.kind, fx.sp3MediaFailBatch.row1Kind);
  assert.equal(row1Detail.message, fx.sp3MediaFailBatch.row1Error);
  assert.deepEqual(mixedBatch.detail(1), row1Detail);
  assert.throws(
    () => mixedBatch.observables(1),
    (err) => {
      assert.deepEqual(err.detail, row1Detail);
      assert.deepEqual(err.cause, row1Detail);
      return err instanceof Error;
    },
  );

  assert.equal(mixedBatch.isOk(2), false);
  assert.equal(mixedBatch.error(2), fx.sp3MediaFailBatch.row2Error);
  const row2Detail = mixedBatch.errorDetail(2);
  assert.equal(row2Detail.kind, fx.sp3MediaFailBatch.row2Kind);
  assert.equal(row2Detail.message, fx.sp3MediaFailBatch.row2Error);
  assert.deepEqual(mixedBatch.detail(2), row2Detail);
  assert.throws(
    () => mixedBatch.observables(2),
    (err) => {
      assert.deepEqual(err.detail, row2Detail);
      return err instanceof Error;
    },
  );

  // Non-finite batch epoch is rejected at the boundary with RangeError
  assert.throws(
    () => s.predictBatchWithMedia(sp3, [sats[0]], rx, Float64Array.of(Number.NaN), mediaOptsIonex),
    RangeError,
  );

  const strictIonexBatch = s.predictBatchWithMedia(sp3, [sats[0]], rx, Float64Array.of(tSp3), {
    troposphere: mediaOptsIonex.troposphere,
    ionosphere: { kind: "ionex", ionex, policy: { coverage: "strict" } },
  });
  assert.equal(strictIonexBatch.isOk(0), false);
  assert.equal(strictIonexBatch.error(0), fx.sp3MediaFailBatch.strictIonexError);
  const strictDetail = strictIonexBatch.errorDetail(0);
  assert.equal(strictDetail.kind, fx.sp3MediaFailBatch.strictIonexKind);
  assert.deepEqual(strictIonexBatch.detail(0), strictDetail);
  assert.throws(
    () => strictIonexBatch.observables(0),
    (err) => err instanceof Error && err.detail?.kind === fx.sp3MediaFailBatch.strictIonexKind,
  );

  // PredictMediaBatch invalid / out-of-range index rejection
  for (const badIdx of [-1, 3, 0.5, Number.NaN, Number.POSITIVE_INFINITY]) {
    assert.throws(() => mixedBatch.isOk(badIdx), RangeError);
    assert.throws(() => mixedBatch.observables(badIdx), RangeError);
    assert.throws(() => mixedBatch.error(badIdx), RangeError);
    assert.throws(() => mixedBatch.errorDetail(badIdx), RangeError);
    assert.throws(() => mixedBatch.detail(badIdx), RangeError);
  }

  // Broadcast with Niell + Klobuchar
  const rxFlat2 = Float64Array.from([...rx, ...rx]);
  const epochs2 = Float64Array.of(tNav, tNav);
  const klobOpts = {
    media: {
      troposphere: true,
      ionosphere: {
        kind: "klobuchar",
        alpha: [1.1176e-8, 7.4506e-9, -5.9605e-8, -5.9605e-8],
        beta: [9.0112e4, 1.6384e4, -1.9661e5, -6.5536e4],
      },
    },
  };
  const navBatch = s.predictBatchWithMediaBroadcast(nav, fx.navSats, rxFlat2, epochs2, klobOpts);
  assertBits(navBatch.observables(0).rangeM, fx.navMediaBatchRangesHex[0], "navBatch[0]");
  assertBits(navBatch.observables(1).rangeM, fx.navMediaBatchRangesHex[1], "navBatch[1]");
  const navScalar = s.predictWithMediaBroadcast(nav, fx.navSats[0], rx, tNav, klobOpts);
  assertBits(navScalar.rangeM, fx.navMediaBatchRangesHex[0], "navScalar == navBatch[0]");

  // Galileo NeQuick-G
  const neqScalar = s.predictWithMedia(sp3, fx.galileoSat, rx, tSp3, {
    ionosphere: { kind: "galileoNequickG", ai0: 63.7, ai1: 0.12, ai2: 0.004 },
  });
  assertBits(neqScalar.rangeM, fx.sp3NequickRangeHex, "neqScalar.rangeM");
  assertBits(neqScalar.ionosphereM, fx.sp3NequickIonoHex, "neqScalar.ionosphereM");

  // Error paths: unknown key, both inline + trailing ionex, conflicting flat + nested options
  assert.throws(() => s.predictBatch(sp3, sats, rxFlat3, epochs3, { unknownOpt: true }), TypeError);
  assert.throws(() => s.predictWithMedia(sp3, sats[0], rx, tSp3, mediaOptsIonex, ionex), TypeError);
  assert.throws(
    () =>
      s.predictWithMedia(sp3, sats[0], rx, tSp3, {
        prediction: { lightTime: true },
        lightTime: false,
      }),
    TypeError,
  );

  // null beside a nested option counts as not stated, like undefined
  const nested = { prediction: { lightTime: true }, media: mediaOptsIonex };
  const withoutNull = s.predictWithMedia(sp3, sats[0], rx, tSp3, nested);
  const withNull = s.predictWithMedia(sp3, sats[0], rx, tSp3, {
    ...nested,
    carrierHz: null,
    lightTime: null,
    sagnac: null,
    extrapolate: null,
    troposphere: null,
    ionosphere: null,
  });
  assert.equal(withNull.rangeM, withoutNull.rangeM);

  // null turns off the ionosphere of a product passed at the end, also beside a media without one
  const onMedia = (options) => s.predictWithMedia(sp3, sats[0], rx, tSp3, options, ionex);
  const inherited = Object.create(structuredClone(sp3));
  inherited.ionosphere = null;
  for (const options of [inherited, { media: inherited }]) {
    assert.throws(() => onMedia(options), /another Sidereon entry or instance/);
  }
  // the product ends before the epoch, so that applying it is refused
  assert.throws(() => onMedia({ media: {} }), /IONEX out of coverage/);
  for (const options of [
    { ionosphere: null },
    { media: { ionosphere: null } },
    { media: {}, ionosphere: null },
  ])
    assert.ok(!onMedia(options).ionosphereM, JSON.stringify(options));

  // MmapTerrain.fromDtedTileList / fromDtedTree validation + typed Io refusal under wasm32
  assert.throws(
    () => s.MmapTerrain.fromDtedTileList([{ latIndex: 0, lonIndex: 0, path: "/tile.dt0", bad: 1 }]),
    TypeError,
  );
  assert.throws(
    () => s.MmapTerrain.fromDtedTileList([{ latIndex: 1.5, lonIndex: 0, path: "/tile.dt0" }]),
    RangeError,
  );
  assert.throws(
    () => s.MmapTerrain.fromDtedTree("/nonexistent/dted"),
    (err) => err.name === "Io" || err.kind === "Io" || err.detail?.name === "Io",
  );
});

test("dgnss: duplicate base observations and duplicate corrections (identical and distinct spellings) throw PositioningError", () => {
  const sp3 = s.loadSp3(readFixtureBytes("GRG0MGXFIN_20201760000_01D_15M_ORB.SP3"));
  const t = sp3.epochsJ2000Seconds()[10];
  const basePos = Float64Array.of(4_000_000.0, 1_000_000.0, 4_800_000.0);

  // Duplicate base observations in dgnssCorrections: identical token & alias ("G05" / "G5")
  for (const baseObs of [
    [
      { satelliteId: "G05", pseudorangeM: 22_000_000.0 },
      { satelliteId: "G05", pseudorangeM: 22_000_010.0 },
    ],
    [
      { satelliteId: "G05", pseudorangeM: 22_000_000.0 },
      { satelliteId: "G5", pseudorangeM: 22_000_010.0 },
    ],
  ]) {
    assert.throws(
      () =>
        sp3.dgnssCorrections({
          basePositionM: basePos,
          baseObservations: baseObs,
          tRxJ2000S: t,
        }),
      (err) => err.name === "PositioningError" && err.detail.kind === "DGNSS_INVALID_INPUT",
    );
  }

  // Duplicate corrections in dgnssApply: identical token & alias ("G05" / "G5")
  const roverObs = [{ satelliteId: "G05", pseudorangeM: 22_000_100.0 }];
  for (const corrections of [
    [
      { satelliteId: "G05", correctionM: 1.0 },
      { satelliteId: "G05", correctionM: 2.0 },
    ],
    [
      { satelliteId: "G05", correctionM: 1.0 },
      { satelliteId: "G5", correctionM: 2.0 },
    ],
  ]) {
    assert.throws(
      () => s.dgnssApply(roverObs, corrections),
      (err) => err.name === "PositioningError" && err.detail.kind === "DGNSS_INVALID_INPUT",
    );
  }

  // Duplicate base observations in dgnssSolve
  assert.throws(
    () =>
      sp3.dgnssSolve({
        basePositionM: basePos,
        baseObservations: [
          { satelliteId: "G05", pseudorangeM: 22_000_000.0 },
          { satelliteId: "G5", pseudorangeM: 22_000_005.0 },
        ],
        roverObservations: roverObs,
        tRxJ2000S: t,
        tRxSecondOfDayS: 0.0,
        dayOfYear: 176.0,
        glonassChannels: [[1, 0]],
      }),
    (err) => err.name === "PositioningError" && err.detail.kind === "DGNSS_INVALID_INPUT",
  );
});

test("modernNav: BeiDou-3 CNAV and NavIC L1 parsing, construction, writing, preference, positioning, and group-delay errors match engine bits", () => {
  const fx = fixtureJson("v470_goldens.json").modernNav;
  const beidouBytes = readFixtureBytes("rinex_nav_modern/beidou.rnx");
  const navicBytes = readFixtureBytes("rinex_nav_modern/navic.rnx");
  const stationNavBytes = readFixtureBytes("rinex_nav_modern/station.rnx");
  const stationTsv = readFixtureText("rinex_nav_modern/station.tsv");

  // Enum labels & helpers
  assert.equal(s.navMessagePreferenceLabel(s.NavMessagePreference.PreferLegacy), "preferLegacy");
  assert.equal(s.navMessagePreferenceLabel(s.NavMessagePreference.PreferModern), "preferModern");
  assert.equal(s.modernNavMessageRinexToken(s.ModernNavMessage.BeidouCnav1), "CNV1");
  assert.equal(s.modernNavMessageRinexToken(s.ModernNavMessage.NavicL1), "L1NV");
  assert.equal(s.modernNavMessageLabel(s.ModernNavMessage.BeidouCnav1), "beidouCnav1");
  assert.equal(s.modernNavMessageLabel(s.ModernNavMessage.BeidouCnav2), "beidouCnav2");
  assert.equal(s.modernNavMessageLabel(s.ModernNavMessage.BeidouCnav3), "beidouCnav3");
  assert.equal(s.modernNavMessageLabel(s.ModernNavMessage.NavicL1), "navicL1");
  for (const invalidMsg of [-1, 1.5, 99, Number.NaN]) {
    assert.throws(() => s.modernNavMessageLabel(invalidMsg), RangeError);
  }
  assert.equal(
    s.modernNavMessageFromRinex(s.GnssSystem.BeiDou, "CNV2"),
    s.ModernNavMessage.BeidouCnav2,
  );
  assert.equal(s.modernNavMessageFromRinex(s.GnssSystem.Gps, "CNV1"), undefined);
  for (const invalidSystem of [3.5, Number.NaN, -1, 99, Number.POSITIVE_INFINITY]) {
    assert.throws(
      () => s.modernNavMessageFromRinex(invalidSystem, "CNV1"),
      RangeError,
      `modernNavMessageFromRinex(${invalidSystem}) must throw RangeError`,
    );
  }
  assert.equal(s.beidouSatelliteTypeCode(s.BeidouSatelliteType.Meo), 3);
  assert.equal(s.beidouSatelliteTypeFromCode(2), s.BeidouSatelliteType.Igso);
  assert.equal(s.beidouSatelliteTypeLabel(s.BeidouSatelliteType.Geo), "geo");
  assert.equal(s.beidouSatelliteTypeLabel(s.BeidouSatelliteType.Igso), "igso");
  assert.equal(s.beidouSatelliteTypeLabel(s.BeidouSatelliteType.Meo), "meo");
  assertBits(
    s.beidouSatelliteTypeReferenceAxisM(s.BeidouSatelliteType.Geo),
    fx.beidouRefAxesHex[0],
    "beidouRefAxis(Geo)",
  );
  assertBits(
    s.beidouSatelliteTypeReferenceAxisM(s.BeidouSatelliteType.Igso),
    fx.beidouRefAxesHex[1],
    "beidouRefAxis(Igso)",
  );
  assertBits(
    s.beidouSatelliteTypeReferenceAxisM(s.BeidouSatelliteType.Meo),
    fx.beidouRefAxesHex[2],
    "beidouRefAxis(Meo)",
  );
  for (const invalidSatType of [-1, 1.5, 99, Number.NaN]) {
    assert.throws(() => s.beidouSatelliteTypeLabel(invalidSatType), RangeError);
    assert.throws(() => s.beidouSatelliteTypeReferenceAxisM(invalidSatType), RangeError);
  }
  assert.equal(s.beidouSppSignalLabel(s.BeidouSppSignal.B1cPilot), "b1cPilot");
  assert.equal(s.beidouSppSignalLabel(s.BeidouSppSignal.B2bI), "b2bI");

  const beidouFile = s.parseRinexNavFile(beidouBytes);
  const navicFile = s.parseRinexNavFile(navicBytes);
  const beidouModern = beidouFile.modernEphemerides();
  const navicModern = navicFile.modernEphemerides();
  assert.equal(beidouModern.length, fx.beidouModernCount);
  assert.equal(navicModern.length, fx.navicModernCount);

  const c19 = beidouModern[0];
  const ev0 = c19.evaluate(0.0, 0.0);
  assertBitsArray(ev0.positionM, fx.c19State0.posHex, "c19.ev0.pos");
  assertBitsArray(ev0.velocityMS, fx.c19State0.velHex, "c19.ev0.vel");
  assertBits(ev0.clockS, fx.c19State0.clockHex, "c19.ev0.clock");
  assertBits(ev0.clockPolyS, fx.c19ClockPoly0Hex, "c19.ev0.clockPolyS");
  assertBits(ev0.relativityS, fx.c19State0.relHex, "c19.ev0.rel");
  assert.equal(c19.validityLimitS, fx.c19ValidityLimitS);
  assert.equal(c19.isUsable, fx.c19IsUsable);
  assert.equal(c19.transmissionTimeSow ?? null, fx.c19TransmissionTimeSow);
  if (fx.c19DeltaAMHex !== null) {
    assertBits(c19.deltaAM, fx.c19DeltaAMHex, "c19.deltaAM");
  }
  const ev600 = c19.evaluate(600.0, 600.0);
  assertBitsArray(ev600.positionM, fx.c19State600.posHex, "c19.ev600.pos");
  assertBitsArray(ev600.velocityMS, fx.c19State600.velHex, "c19.ev600.vel");
  assertBits(ev600.clockS, fx.c19State600.clockHex, "c19.ev600.clock");

  assertBits(c19.beidouCodeDelayS(s.BeidouSppSignal.B1cData), fx.c19B1cDataSHex, "c19 B1cData");
  assertBits(c19.beidouCodeDelayS(s.BeidouSppSignal.B1cPilot), fx.c19B1cPilotSHex, "c19 B1cPilot");
  assertBits(c19.beidouCodeDelayM(s.BeidouSppSignal.B1cData), fx.c19B1cDataMHex, "c19 B1cDataM");
  assertBits(c19.beidouCodeDelayM(s.BeidouSppSignal.B1cPilot), fx.c19B1cPilotMHex, "c19 B1cPilotM");
  assertBits(
    c19.beidouIonosphereFreeDelayS(s.BeidouSppSignal.B1cPilot, s.BeidouSppSignal.B3i),
    fx.c19IfB1cPilotB3iSHex,
    "c19 IF(B1cPilot, B3i)",
  );
  assert.throws(
    () => c19.beidouIonosphereFreeDelayS(s.BeidouSppSignal.B1cPilot, s.BeidouSppSignal.B2bI),
    (err) => err.detail?.kind === "MISSING_BROADCAST_GROUP_DELAY",
  );

  const navic = navicModern[0];
  const navicEv0 = navic.evaluate(0.0, 0.0);
  assertBitsArray(navicEv0.positionM, fx.navicState0.posHex, "navic.ev0.pos");
  assertBitsArray(navicEv0.velocityMS, fx.navicState0.velHex, "navic.ev0.vel");
  assertBits(navicEv0.clockS, fx.navicState0.clockHex, "navic.ev0.clock");
  assertBits(navicEv0.relativityS, fx.navicState0.relHex, "navic.ev0.rel");
  assertBits(navic.navicL1CodeDelayS(true), fx.navicL1DataSHex, "navic L1 data");
  assertBits(navic.navicL1CodeDelayS(false), fx.navicL1PilotSHex, "navic L1 pilot");
  assertBits(navic.navicL5CodeDelayS(), fx.navicL5SHex, "navic L5");

  // Programmatic construction with every field + toRinex / fromRinex + non-consuming fromModernEphemerides / extendModernRecords
  const els = c19.elements;
  const clk = c19.clock;
  const rebuiltInput = {
    satellite: c19.satellite,
    message: c19.message,
    clockEpoch: c19.clockEpoch,
    toc: c19.toc,
    toe: c19.toe,
    elements: {
      sqrtA: els.sqrtA,
      e: els.e,
      i0: els.i0,
      omega0: els.omega0,
      omega: els.omega,
      m0: els.m0,
      deltaN: els.deltaN,
      idot: els.idot,
      omegaDot: els.omegaDot,
      cuc: els.cuc,
      cus: els.cus,
      crc: els.crc,
      crs: els.crs,
      cic: els.cic,
      cis: els.cis,
      toeSow: els.toeSow,
    },
    clock: {
      af0: clk.af0,
      af1: clk.af1,
      af2: clk.af2,
      tocSow: clk.tocSow,
    },
    adotMS: c19.adotMS ?? null,
    deltaNDotRadS2: c19.deltaNDotRadS2 ?? null,
    health: c19.health ?? null,
    statedTransmissionTimeSow: c19.statedTransmissionTimeSow ?? null,
    parameters: c19.parameters,
  };
  const rebuilt = new s.ModernBroadcastRecord(rebuiltInput);
  assert.ok(rebuilt.equals(c19));
  assert.deepEqual(rebuilt.clockEpoch, c19.clockEpoch);
  // Non-finite clockEpoch.second must be rejected with RangeError instead of producing second: null
  for (const badSecond of [Number.NaN, Number.POSITIVE_INFINITY, Number.NEGATIVE_INFINITY]) {
    assert.throws(
      () =>
        new s.ModernBroadcastRecord({
          ...rebuiltInput,
          clockEpoch: { ...c19.clockEpoch, second: badSecond },
        }),
      RangeError,
      `ModernBroadcastRecord must reject clockEpoch.second=${badSecond}`,
    );
  }
  const frameText = rebuilt.toRinex();
  const parsedFrame = s.ModernBroadcastRecord.fromRinex(frameText);
  assert.equal(parsedFrame.satellite, c19.satellite);

  // Non-consuming RinexNavFile.fromModernEphemerides, pushModernEphemeris & BroadcastEphemeris.extendModernRecords
  const rtFile = s.RinexNavFile.fromModernEphemerides([c19, navic]);
  assert.equal(rtFile.modernEphemerides().length, 2);
  assert.equal(rtFile.toRinexString(), fx.rtRinexText);
  const pushFile = s.RinexNavFile.fromModernEphemerides([c19]);
  pushFile.pushModernEphemeris(navic);
  assert.equal(pushFile.modernEphemerides().length, 2);
  assert.equal(pushFile.toRinexString(), fx.rtRinexText);
  // c19 and navic must still be live!
  assert.equal(c19.satellite, "C19");
  assert.equal(navic.satellite, "I10");

  const emptyStore = s.BroadcastEphemeris.empty();
  emptyStore.extendModernRecords([c19, navic]);
  assert.equal(emptyStore.modernRecordCount, 2);
  assert.equal(c19.satellite, "C19");

  // PreferLegacy vs PreferModern
  const tBdt = hexToF64(fx.tBdtHex);
  const storeLegacy = s.loadRinexNav(beidouBytes);
  const storeModern = s.loadRinexNav(beidouBytes);
  storeModern.setMessagePreference(s.NavMessagePreference.PreferModern);
  storeModern.setBeidouSppSignals(s.BeidouSppSignal.B1cPilot, s.BeidouSppSignal.B2aPilot);
  assert.equal(storeLegacy.messagePreference, s.NavMessagePreference.PreferLegacy);
  assert.equal(storeModern.messagePreference, s.NavMessagePreference.PreferModern);
  assert.equal(storeLegacy.selectModernRecordAt("C19", tBdt) != null, fx.selectedModernUnderLegacy);
  assert.equal(storeModern.selectModernRecordAt("C19", tBdt) != null, fx.selectedModernUnderModern);
  const stateLegacy = storeLegacy.evaluate("C19", tBdt);
  const stateModern = storeModern.evaluate("C19", tBdt);
  assertBitsArray(stateLegacy.positionM, fx.c19PosLegacyHex, "c19PosLegacy");
  assertBitsArray(stateModern.positionM, fx.c19PosModernHex, "c19PosModern");

  // BroadcastEphemeris.modernRecords, selectModernByIssueAt, singleFrequencyGroupDelayS
  const storeModernRecs = storeModern.modernRecords;
  assert.deepEqual(
    storeModernRecs.map((r) => [r.satellite, s.modernNavMessageRinexToken(r.message)]),
    fx.storeModernRecords,
  );
  const byIssue = storeModern.selectModernByIssueAt(
    "C19",
    s.ModernNavMessage.BeidouCnav1,
    fx.c19Issue,
    tBdt,
  );
  assert.ok(byIssue != null);
  const byIssueEv = byIssue.evaluate(0.0, 0.0);
  assertBitsArray(byIssueEv.positionM, fx.c19ByIssuePosHex, "byIssue.pos");
  assertBits(byIssueEv.clockS, fx.c19ByIssueClockHex, "byIssue.clock");
  assert.equal(
    storeModern.selectModernByIssueAt("C19", s.ModernNavMessage.BeidouCnav1, 255, tBdt),
    undefined,
  );
  assert.throws(() => storeModern.selectModernByIssueAt("C19", 99, fx.c19Issue, tBdt), RangeError);
  assertBits(
    storeLegacy.singleFrequencyGroupDelayS("C19", tBdt),
    fx.c19SfGroupDelayLegacySHex,
    "storeLegacy.singleFrequencyGroupDelayS",
  );
  assertBits(
    storeModern.singleFrequencyGroupDelayS("C19", tBdt),
    fx.c19SfGroupDelayModernSHex,
    "storeModern.singleFrequencyGroupDelayS",
  );
  assert.equal(storeModern.singleFrequencyGroupDelayS("G01", tBdt), undefined);
  assert.throws(() => storeModern.singleFrequencyGroupDelayS("C19", Number.NaN), RangeError);

  // Nicosia station SPP with modern BeiDou B1cPilot
  const stationStore = s.loadRinexNav(stationNavBytes);
  stationStore.setMessagePreference(s.NavMessagePreference.PreferModern);
  stationStore.setBeidouSppSignals(s.BeidouSppSignal.B1cPilot, s.BeidouSppSignal.B2aPilot);
  const obsC1p = stationTsv
    .trim()
    .split(/\r?\n/)
    .slice(2)
    .map((line) => {
      const [satelliteId, c1p] = line.trim().split(/\s+/);
      return { satelliteId, pseudorangeM: Number(c1p) };
    });
  const tStation = hexToF64(fx.stationSpp.tStationHex);
  const stationSol = stationStore.solveBroadcast({
    observations: obsC1p,
    tRxJ2000S: tStation,
    tRxSecondOfDayS: 0.0,
    dayOfYear: 4.0,
    corrections: { ionosphere: false, troposphere: true },
    troposphereModel: "rtklib",
    withGeodetic: true,
  });
  assertBitsArray(stationSol.positionM, fx.stationSpp.posHex, "stationSol.pos");
  assertBits(stationSol.rxClockS, fx.stationSpp.rxClockHex, "stationSol.rxClockS");
  assert.deepEqual(stationSol.usedSats, fx.stationSpp.usedSats);

  // Nicosia station RTKLIB SPP with modern BeiDou B1cPilot
  const stationRtkEpoch = s.RtklibEpoch.fromCivil(2026, 1, 4, 0, 0, 0.0);
  const stationRtkSol = s.solveRtklib(
    stationStore,
    {
      observations: obsC1p,
      corrections: { ionosphere: false, troposphere: true },
    },
    stationRtkEpoch,
  );
  assertBitsArray(stationRtkSol.positionM, fx.stationRtklibSpp.posHex, "stationRtkSol.pos");
  assertBits(stationRtkSol.gpsClockS, fx.stationRtklibSpp.gpsClockHex, "stationRtkSol.gpsClockS");
  assertBitsArray(
    stationRtkSol.interSystemClockS,
    fx.stationRtklibSpp.interSystemClockHex,
    "stationRtkSol.interSystemClockS",
  );
  assert.deepEqual(stationRtkSol.usedSatellites, fx.stationRtklibSpp.usedSats);

  // Missing group delay in positioning (station.rnx CNV1 records lack B2bI group delay):
  // solveBroadcast -> PositioningError (INVALID_INPUT / MISSING),
  // solveRtklib -> RtklibSppError (missingGroupDelay).
  const stationStoreMissing = s.loadRinexNav(stationNavBytes);
  stationStoreMissing.setMessagePreference(s.NavMessagePreference.PreferModern);
  stationStoreMissing.setBeidouSppSignals(s.BeidouSppSignal.B2bI, s.BeidouSppSignal.B3i);
  assert.throws(
    () =>
      stationStoreMissing.solveBroadcast({
        observations: obsC1p,
        tRxJ2000S: tStation,
        tRxSecondOfDayS: 0.0,
        dayOfYear: 4.0,
        corrections: { ionosphere: false, troposphere: true },
        withGeodetic: true,
      }),
    (err) =>
      err.name === "PositioningError" &&
      err.detail?.kind === "INVALID_INPUT" &&
      err.detail?.inputKind === "MISSING",
  );
  assert.throws(
    () =>
      s.solveRtklib(
        stationStoreMissing,
        {
          observations: obsC1p,
          corrections: { ionosphere: false, troposphere: true },
        },
        stationRtkEpoch,
      ),
    (err) =>
      err.name === "RtklibSppError" &&
      err.kind === "missingGroupDelay" &&
      err.detail?.kind === "missingGroupDelay",
  );

  // Error paths: missing group delay (MISSING_BROADCAST_GROUP_DELAY) on legacy BroadcastGroupDelays and modern record
  const legacyRecs = s.parseRinexNavRecords(beidouBytes);
  const legacyBeidou = legacyRecs.find((r) => r.satellite.startsWith("C"));
  assertBits(
    legacyBeidou.groupDelays.tryBeidouCodeDelayM(s.BeidouSppSignal.B1i),
    fx.legacyTryB1iMHex,
    "legacy.tryBeidouCodeDelayM(B1i)",
  );
  assertBits(
    legacyBeidou.groupDelays.tryBeidouCodeDelayM(s.BeidouSppSignal.B3i),
    fx.legacyTryB3iMHex,
    "legacy.tryBeidouCodeDelayM(B3i)",
  );
  assert.throws(
    () => legacyBeidou.groupDelays.tryBeidouCodeDelayM(s.BeidouSppSignal.B2bI),
    (err) => err.detail?.kind === "MISSING_BROADCAST_GROUP_DELAY",
  );
  assert.throws(
    () => legacyBeidou.groupDelays.beidouCodeDelayM(s.BeidouSppSignal.B2bI),
    (err) => err.detail?.kind === "MISSING_BROADCAST_GROUP_DELAY",
  );
  // Overflowing BeiDou group delay in metres refused with MISSING_BROADCAST_GROUP_DELAY
  const overflowRec = new s.ModernBroadcastRecord({
    satellite: c19.satellite,
    message: c19.message,
    clockEpoch: c19.clockEpoch,
    toc: c19.toc,
    toe: c19.toe,
    elements: {
      sqrtA: els.sqrtA,
      e: els.e,
      i0: els.i0,
      omega0: els.omega0,
      omega: els.omega,
      m0: els.m0,
      deltaN: els.deltaN,
      idot: els.idot,
      omegaDot: els.omegaDot,
      cuc: els.cuc,
      cus: els.cus,
      crc: els.crc,
      crs: els.crs,
      cic: els.cic,
      cis: els.cis,
      toeSow: els.toeSow,
    },
    clock: { af0: clk.af0, af1: clk.af1, af2: clk.af2, tocSow: clk.tocSow },
    parameters: {
      ...c19.parameters,
      tgdB1cpS: 1e305,
    },
  });
  assert.throws(
    () => overflowRec.beidouCodeDelayM(s.BeidouSppSignal.B1cPilot),
    (err) => err.detail?.kind === "MISSING_BROADCAST_GROUP_DELAY",
  );
  assert.throws(
    () => c19.beidouCodeDelayS(s.BeidouSppSignal.B2bI),
    (err) => err.detail?.kind === "MISSING_BROADCAST_GROUP_DELAY",
  );
});

test("spkSegments: segment types 1, 5, 8, 9, 12-15, 17, 18 (0/1), 19 (0/1/2) in LE/BE match engine bits and reject unknown frames", () => {
  const fx = fixtureJson("v470_goldens.json").spkSegments;

  // Galileo type 1 excerpt (frame 11 -> J2000 frame 1)
  const galileo = new s.Spk(readFixtureBytes("spk/galileo_type1.bsp"));
  const gEt = hexToF64(fx.galileo.etHex);
  const gNative = galileo.state(fx.galileo.target, fx.galileo.center, gEt);
  assert.equal(gNative.frame, fx.galileo.nativeFrame);
  assertBitsArray(gNative.positionKm, fx.galileo.nativePosHex, "galileo.native.pos");
  assertBitsArray(gNative.velocityKmS, fx.galileo.nativeVelHex, "galileo.native.vel");
  const gJ2000 = galileo.stateInFrame(fx.galileo.target, fx.galileo.center, gEt, 1);
  assert.equal(gJ2000.frame, 1);
  assertBitsArray(gJ2000.positionKm, fx.galileo.j2000PosHex, "galileo.j2000.pos");
  assertBitsArray(gJ2000.velocityKmS, fx.galileo.j2000VelHex, "galileo.j2000.vel");

  // All 11 new segment type families in BOTH little-endian and big-endian DAF kernels
  const leBytes = new Uint8Array(zlib.gunzipSync(readFixtureBytes("spk/segment_types.bsp.gz")));
  const beBytes = new Uint8Array(zlib.gunzipSync(readFixtureBytes("spk/segment_types_big.bsp.gz")));
  const le = new s.Spk(leBytes);
  const be = new s.Spk(beBytes);
  const pool = new s.SpkKernels();
  pool.push(le);

  const seenTypes = new Set();
  for (const row of fx.segmentTypes) {
    seenTypes.add(row.dataType);
    const et = hexToF64(row.etHex);
    const sLe = le.stateInFrame(row.target, row.center, et, row.frame);
    const sBe = be.stateInFrame(row.target, row.center, et, row.frame);
    const sPool = pool.stateInFrame(row.target, row.center, et, row.frame);
    assertBitsArray(sLe.positionKm, row.posHex, `LE type ${row.dataType} (${row.name}) pos`);
    assertBitsArray(sLe.velocityKmS, row.velHex, `LE type ${row.dataType} (${row.name}) vel`);
    assertBitsArray(sBe.positionKm, row.posHex, `BE type ${row.dataType} (${row.name}) pos`);
    assertBitsArray(sBe.velocityKmS, row.velHex, `BE type ${row.dataType} (${row.name}) vel`);
    assertBitsArray(sPool.positionKm, row.posHex, `pool type ${row.dataType} (${row.name}) pos`);
  }
  for (const expectedType of [1, 5, 8, 9, 12, 13, 14, 15, 17, 18, 19]) {
    assert.ok(seenTypes.has(expectedType), `missing SPK segment type ${expectedType}`);
  }

  // Error path: unknown / non-inertial frame ID throws structured SpkError (nonInertialFrameRotation)
  const firstRow = fx.segmentTypes[0];
  assert.throws(
    () => le.stateInFrame(firstRow.target, firstRow.center, hexToF64(firstRow.etHex), 100_001),
    (err) => err.detail?.cause?.kind === "nonInertialFrameRotation",
  );
  assert.throws(
    () => s.spkInertialFrameRotation(1, 100_001),
    (err) => err.detail?.cause?.kind === "nonInertialFrameRotation",
  );
});
