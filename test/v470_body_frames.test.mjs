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

test("bodyFrames: IAU WGCCRE 2015 orientation models and body metadata match engine bits", () => {
  const fx = fixtureJson("v470_goldens.json").bodyFrames;
  const etIau = hexToF64(fx.etIauHex);

  const allBodies = s.iauBodyAll();
  assert.equal(allBodies.length, 61);
  assert.equal(s.iauBodyFromNaifId(499), s.IauBody.Mars);
  assert.equal(s.iauBodyFromNaifId(999_999), undefined);
  assert.equal(s.iauBodyNaifId(s.IauBody.Mars), 499);
  assert.equal(s.iauBodyFrameName(s.IauBody.Mars), "IAU_MARS");
  assert.equal(s.iauBodyIsRetrograde(s.IauBody.Venus), true);
  assert.equal(s.iauBodyIsRetrograde(s.IauBody.Mars), false);
  assert.equal(s.iauBodyRadiiKm(s.IauBody.Phobos).length, 3);

  const marsAngles = s.iauOrientationAngles(s.IauBody.Mars, etIau);
  assertBits(marsAngles.poleRaRad, fx.marsAngles.raHex, "marsAngles.poleRaRad");
  assertBits(marsAngles.poleDecRad, fx.marsAngles.decHex, "marsAngles.poleDecRad");
  assertBits(marsAngles.primeMeridianRad, fx.marsAngles.wHex, "marsAngles.primeMeridianRad");
  assertBits(marsAngles.poleRaRateRadS, fx.marsAngles.dRaHex, "marsAngles.poleRaRateRadS");
  assertBits(marsAngles.poleDecRateRadS, fx.marsAngles.dDecHex, "marsAngles.poleDecRateRadS");
  assertBits(
    marsAngles.primeMeridianRateRadS,
    fx.marsAngles.dWHex,
    "marsAngles.primeMeridianRateRadS",
  );

  const marsOrient = s.iauOrientation(s.IauBody.Mars, etIau);
  assertBitsArray(marsOrient.rotationIcrfToFixed, fx.marsRotHex, "marsOrient.R");
  assertBitsArray(marsOrient.rotationRateIcrfToFixed, fx.marsRateHex, "marsOrient.dRdt");
  assertBitsArray(marsOrient.stateTransform6x6(), fx.marsStateTransform6x6Hex, "marsOrient.6x6");
  assertBitsArray(marsOrient.angularVelocityIcrfRadS(), fx.marsAvIcrfHex, "marsOrient.avIcrf");
  assertBitsArray(marsOrient.angularVelocityFixedRadS(), fx.marsAvFixedHex, "marsOrient.avFixed");

  const marsIcrfState = new s.BodyInertialStateKm(
    499,
    Float64Array.from(fx.marsStateTransforms.icrfPosKm),
    Float64Array.from(fx.marsStateTransforms.icrfVelKmS),
  );
  const marsFixedState = marsOrient.icrfToBodyFixedState(marsIcrfState);
  assert.ok(marsFixedState.frame.equals(s.BodyFixedFrame.iau(s.IauBody.Mars)));
  assertBitsArray(marsFixedState.positionKm, fx.marsStateTransforms.fixedPosHex, "marsFixed.pos");
  assertBitsArray(marsFixedState.velocityKmS, fx.marsStateTransforms.fixedVelHex, "marsFixed.vel");
  const marsBackIcrfState = marsOrient.bodyFixedToIcrfState(marsFixedState);
  assert.equal(marsBackIcrfState.centerBodyId, 499);
  assertBitsArray(
    marsBackIcrfState.positionKm,
    fx.marsStateTransforms.backIcrfPosHex,
    "marsBackIcrf.pos",
  );
  assertBitsArray(
    marsBackIcrfState.velocityKmS,
    fx.marsStateTransforms.backIcrfVelHex,
    "marsBackIcrf.vel",
  );
  assert.throws(
    () =>
      marsOrient.icrfToBodyFixedState(
        new s.BodyInertialStateKm(301, Float64Array.of(1, 0, 0), Float64Array.of(0, 1, 0)),
      ),
    (err) => err.name === "BodyFrameError" && err.detail.kind === "CENTER_MISMATCH",
  );
  assert.throws(
    () =>
      marsOrient.bodyFixedToIcrfState(
        new s.BodyFixedStateKm(
          s.BodyFixedFrame.iau(s.IauBody.Venus),
          Float64Array.of(1, 0, 0),
          Float64Array.of(0, 1, 0),
        ),
      ),
    (err) => err.name === "BodyFrameError" && err.detail.kind === "FRAME_MISMATCH",
  );

  const marsById = s.iauOrientationByNaifId(499, etIau);
  assert.ok(marsOrient.equals(marsById));

  const venusOrient = s.iauOrientation(s.IauBody.Venus, etIau);
  assertBitsArray(venusOrient.rotationIcrfToFixed, fx.venusRotHex, "venusOrient.R");

  const phobosOrient = s.iauOrientation(s.IauBody.Phobos, etIau);
  assertBitsArray(phobosOrient.rotationIcrfToFixed, fx.phobosRotHex, "phobosOrient.R");

  // Unknown body ID -> BodyFrameError (UNKNOWN_BODY)
  assert.throws(
    () => s.iauOrientationByNaifId(999_999, etIau),
    (err) => err.name === "BodyFrameError" && err.detail.kind === "UNKNOWN_BODY",
  );
  // Invalid enum discriminant -> RangeError
  assert.throws(() => s.iauOrientation(999, etIau), RangeError);
  // Non-finite ET -> BodyFrameError (INVALID_INPUT)
  assert.throws(
    () => s.iauOrientation(s.IauBody.Mars, Number.NaN),
    (err) => err.name === "BodyFrameError" && err.detail.kind === "INVALID_INPUT",
  );
});

test("bodyFrames: binary PCK Types 2, 3, and 20, kernel pools, and lunar PA<->ME frames match engine bits", () => {
  const fx = fixtureJson("v470_goldens.json").bodyFrames;

  // Constants
  assert.equal(s.moonPaDe421FrameId(), 31006);
  assert.equal(s.moonPaDe440FrameId(), 31008);
  assert.equal(s.moonMeDe421FrameId(), 31007);
  assert.equal(s.moonMeDe440Me421FrameId(), 31009);
  assert.equal(s.naifMoonId(), 301);
  assert.equal(s.moonMeanRadiusKm(), 1737.4);

  const moon440Bytes = readFixtureBytes("body_frames/moon_pa_de440_excerpt.bpc");
  const moon421Bytes = readFixtureBytes("body_frames/moon_pa_de421_excerpt.bpc");
  const earthBytes = readFixtureBytes("body_frames/earth_itrf93_excerpt.bpc");
  const t3Bytes = readFixtureBytes("body_frames/synthetic_type3.bpc");
  const t20Bytes = readFixtureBytes("body_frames/synthetic_type20.bpc");

  const daf = s.parseDafPck(moon440Bytes);
  assert.equal(daf.fileRecord.idWord, "DAF/PCK");
  assert.ok(daf.segments.length >= 1);

  const moon440Pck = new s.BinaryPck(moon440Bytes);
  const moon421Pck = new s.BinaryPck(moon421Bytes);
  const earthPck = new s.BinaryPck(earthBytes);
  const t3Pck = new s.BinaryPck(t3Bytes);
  const t20Pck = new s.BinaryPck(t20Bytes);

  const etMoon440 = hexToF64(fx.pck.etMoon440Hex);
  const etMoon421 = hexToF64(fx.pck.etMoon421Hex);
  const etEarth = hexToF64(fx.pck.etEarthHex);
  const etT3 = hexToF64(fx.pck.etT3Hex);
  const etT20 = hexToF64(fx.pck.etT20Hex);

  const moon440Pa = s.moonPaOrientationFromPck(moon440Pck, s.MoonFrameSeries.De440, etMoon440);
  assertBitsArray(moon440Pa.rotationIcrfToFixed, fx.pck.moon440PaRotHex, "moon440Pa.R");
  const moon440Me = s.moonMeOrientationFromPck(moon440Pck, s.MoonFrameSeries.De440, etMoon440);
  assertBitsArray(moon440Me.rotationIcrfToFixed, fx.pck.moon440MeRotHex, "moon440Me.R");
  const moon421Me = s.moonMeOrientationFromPck(moon421Pck, s.MoonFrameSeries.De421, etMoon421);
  assertBitsArray(moon421Me.rotationIcrfToFixed, fx.pck.moon421MeRotHex, "moon421Me.R");

  const pool = new s.BinaryPckKernels();
  pool.push(moon421Pck);
  pool.push(moon440Pck);
  assert.equal(pool.length, 2);
  const poolMe = s.moonMeOrientationFromKernels(pool, s.MoonFrameSeries.De440, etMoon440);
  assertBitsArray(poolMe.rotationIcrfToFixed, fx.pck.poolMeRotHex, "poolMe.R");
  const poolPa = s.moonPaOrientationFromKernels(pool, s.MoonFrameSeries.De440, etMoon440);
  assert.ok(poolPa.frame.equals(s.BodyFixedFrame.moonPa(s.MoonFrameSeries.De440)));
  assertBitsArray(poolPa.rotationIcrfToFixed, fx.pck.poolPaRotHex, "poolPa.R");
  assertBitsArray(poolPa.rotationRateIcrfToFixed, fx.pck.poolPaRateHex, "poolPa.dRdt");

  // BinaryPck.transformFromInertialFrame & BinaryPckKernels.transformFromInertialFrame (ECLIPJ2000 = 17)
  const fromEclipPck = moon440Pck.transformFromInertialFrame(31008, 17, etMoon440);
  assertBitsArray(fromEclipPck.rotation, fx.pck.moon440FromEclipRotHex, "fromEclipPck.R");
  assertBitsArray(fromEclipPck.rotationRate, fx.pck.moon440FromEclipRateHex, "fromEclipPck.dRdt");
  assertBitsArray(
    fromEclipPck.stateTransform6x6(),
    fx.pck.moon440FromEclipState6x6Hex,
    "fromEclipPck.6x6",
  );
  assertBitsArray(
    fromEclipPck.angularVelocityBaseRadS(),
    fx.pck.moon440FromEclipAvBaseHex,
    "fromEclipPck.avBase",
  );
  const fromEclipPool = pool.transformFromInertialFrame(31008, 17, etMoon440);
  assert.ok(fromEclipPool.equals(fromEclipPck));
  assert.throws(
    () => moon440Pck.transformFromInertialFrame(31008, 100_001, etMoon440),
    (err) => err.name === "PckError",
  );

  const earthOrient = earthPck.orientation(fx.pck.earthFrameId, 399, etEarth);
  assertBitsArray(earthOrient.rotationIcrfToFixed, fx.pck.earthRotHex, "earthOrient.R");
  const t3Tf = t3Pck.rawTransform(fx.pck.t3FrameId, etT3);
  assertBitsArray(t3Tf.rotation, fx.pck.t3RotHex, "t3Tf.R");
  const t20Tf = t20Pck.rawTransform(fx.pck.t20FrameId, etT20);
  assertBitsArray(t20Tf.rotation, fx.pck.t20RotHex, "t20Tf.R");

  // Moon PA <-> ME transforms & frame-mixing refusal
  assertBitsArray(
    s.moonPaToMeMatrix(s.MoonFrameSeries.De440),
    fx.moonTransforms.de440PaToMeHex,
    "de440PaToMe",
  );
  assertBitsArray(
    s.moonMeToPaMatrix(s.MoonFrameSeries.De421),
    fx.moonTransforms.de421MeToPaHex,
    "de421MeToPa",
  );

  const paFrame = s.BodyFixedFrame.moonPa(s.MoonFrameSeries.De440);
  const meFrame = s.BodyFixedFrame.moonMe(s.MoonFrameSeries.De440);
  const paPos = new s.BodyFixedPositionKm(paFrame, Float64Array.of(1500.0, 600.0, -500.0));
  const mePos = s.moonPaToMePosition(paPos);
  assert.ok(mePos.frame.equals(meFrame));
  assertBitsArray(mePos.positionKm, fx.moonTransforms.mePosHex, "mePos");
  const backToPa = s.moonMeToPaPosition(mePos);
  assertBitsArray(backToPa.positionKm, fx.moonTransforms.backToPaPosHex, "backToPa");

  const paState = new s.BodyFixedStateKm(
    paFrame,
    Float64Array.of(1500.0, 600.0, -500.0),
    Float64Array.of(0.1, -0.2, 0.05),
  );
  const meState = s.moonPaToMeState(paState);
  assertBitsArray(meState.velocityKmS, fx.moonTransforms.meVelHex, "meState.velocity");
  const backToPaState = s.moonMeToPaState(meState);
  assert.ok(backToPaState.frame.equals(paFrame));
  assertBitsArray(
    backToPaState.positionKm,
    fx.moonTransforms.backToPaStatePosHex,
    "backToPaState.pos",
  );
  assertBitsArray(
    backToPaState.velocityKmS,
    fx.moonTransforms.backToPaStateVelHex,
    "backToPaState.vel",
  );
  const paToMeOrient = s.moonPaToMeOrientation(moon440Pa);
  assert.ok(paToMeOrient.frame.equals(meFrame));
  assertBitsArray(
    paToMeOrient.rotationIcrfToFixed,
    fx.moonTransforms.paToMeOrientRotHex,
    "paToMeOrient.R",
  );
  assertBitsArray(
    paToMeOrient.rotationRateIcrfToFixed,
    fx.moonTransforms.paToMeOrientRateHex,
    "paToMeOrient.dRdt",
  );
  const meToPaOrient = s.moonMeToPaOrientation(moon440Me);
  assert.ok(meToPaOrient.frame.equals(paFrame));
  assertBitsArray(
    meToPaOrient.rotationIcrfToFixed,
    fx.moonTransforms.meToPaOrientRotHex,
    "meToPaOrient.R",
  );
  assertBitsArray(
    meToPaOrient.rotationRateIcrfToFixed,
    fx.moonTransforms.meToPaOrientRateHex,
    "meToPaOrient.dRdt",
  );

  // Mixing frames MUST throw typed BodyFrameError (FRAME_MISMATCH)
  assert.throws(
    () => s.moonPaToMePosition(mePos),
    (err) => err.name === "BodyFrameError" && err.detail.kind === "FRAME_MISMATCH",
  );
  assert.throws(
    () => s.moonMeToPaState(paState),
    (err) => err.name === "BodyFrameError" && err.detail.kind === "FRAME_MISMATCH",
  );
  assert.throws(
    () => s.moonPaToMeOrientation(moon440Me),
    (err) => err.name === "BodyFrameError" && err.detail.kind === "FRAME_MISMATCH",
  );
  assert.throws(
    () => s.moonMeToPaOrientation(moon440Pa),
    (err) => err.name === "BodyFrameError" && err.detail.kind === "FRAME_MISMATCH",
  );
  assert.throws(
    () => moon440Pa.bodyFixedToIcrfPosition(mePos),
    (err) => err.name === "BodyFrameError" && err.detail.kind === "FRAME_MISMATCH",
  );
  assert.throws(
    () =>
      moon440Pa.icrfToBodyFixedPosition(
        new s.BodyInertialPositionKm(499, Float64Array.of(1000.0, 0.0, 0.0)),
      ),
    (err) => err.name === "BodyFrameError" && err.detail.kind === "CENTER_MISMATCH",
  );
  assert.throws(
    () => moon440Pck.rawTransform(999_999, etMoon440),
    (err) => err.name === "PckError" && err.detail.kind === "UNKNOWN_FRAME",
  );
  assert.throws(
    () => moon440Pck.rawTransform(31008, -1.0e12),
    (err) => err.name === "PckError" && err.detail.kind === "COVERAGE_GAP",
  );
});

test("bodyFrames: ellipsoids, planetocentric/planetographic coordinates, sub-point, illumination, and surface observers match engine bits", () => {
  const fx = fixtureJson("v470_goldens.json").bodyFrames;

  const phobosEll = s.BodyEllipsoid.fromIauBody(s.IauBody.Phobos);
  const marsEll = s.BodyEllipsoid.fromIauBody(s.IauBody.Mars);
  const marsFrame = s.BodyFixedFrame.iau(s.IauBody.Mars);
  const phobosFrame = s.BodyFixedFrame.iau(s.IauBody.Phobos);

  const pc = s.PlanetocentricPosition.fromDegrees(45.0, -20.0, 3400.0);
  const pcFixed = s.planetocentricToBodyFixed(marsFrame, pc);
  assertBitsArray(pcFixed.positionKm, fx.surface.pcFixedHex, "pcFixed");
  const pcBack = s.bodyFixedToPlanetocentric(pcFixed);
  assertBits(pcBack.longitudeEastRad, fx.surface.pcBackLonHex, "pcBack.lon");
  assertBits(pcBack.latitudeRad, fx.surface.pcBackLatHex, "pcBack.lat");
  assertBits(pcBack.radiusKm, fx.surface.pcBackRadiusHex, "pcBack.radius");

  const phobosSurf = s.planetocentricSurfaceToBodyFixed(phobosFrame, phobosEll, 0.5, -0.3);
  assertBitsArray(phobosSurf.positionKm, fx.surface.phobosSurfHex, "phobosSurf");
  assertBitsArray(
    phobosEll.surfaceNormal(phobosSurf.positionKm),
    fx.surface.phobosNormHex,
    "phobosNorm",
  );
  const near = phobosEll.nearestPoint(Float64Array.of(20.0, 15.0, 10.0));
  assertBitsArray(near.pointKm, fx.surface.nearPtHex, "near.pointKm");
  assertBits(near.altitudeKm, fx.surface.nearAltHex, "near.altitudeKm");
  const intercept = phobosEll.surfaceIntercept(
    Float64Array.of(30.0, 0.0, 0.0),
    Float64Array.of(-1.0, 0.1, 0.05),
  );
  assertBitsArray(intercept, fx.surface.interceptHex, "intercept");

  const pgWest = s.PlanetographicPosition.fromDegrees(
    120.0,
    18.5,
    12.0,
    s.PositiveLongitudeSense.West,
  );
  const pgFixed = s.planetographicToBodyFixed(marsFrame, marsEll, pgWest);
  assertBitsArray(pgFixed.positionKm, fx.surface.pgFixedHex, "pgFixed");
  const pgBack = s.bodyFixedToPlanetographic(pgFixed, marsEll, s.PositiveLongitudeSense.West);
  assertBits(pgBack.longitudeRad, fx.surface.pgBackLonHex, "pgBack.lon");
  assertBits(pgBack.latitudeRad, fx.surface.pgBackLatHex, "pgBack.lat");
  assertBits(pgBack.altitudeKm, fx.surface.pgBackAltHex, "pgBack.alt");

  const obsPos = new s.BodyFixedPositionKm(marsFrame, Float64Array.of(5000.0, 3000.0, 2000.0));
  const sunPos = new s.BodyFixedPositionKm(
    marsFrame,
    Float64Array.of(200_000_000.0, 50_000_000.0, 10_000_000.0),
  );
  const subNear = s.subObserverPointOnBody(marsEll, obsPos, s.SubPointMethod.NearPoint);
  assertBitsArray(subNear.surfacePoint.positionKm, fx.surface.subNearPtHex, "subNear.surfacePoint");
  assertBits(subNear.altitudeKm, fx.surface.subNearAltHex, "subNear.altitudeKm");
  const subInt = s.subObserverPointOnBody(marsEll, obsPos, s.SubPointMethod.Intercept);
  assertBitsArray(subInt.surfacePoint.positionKm, fx.surface.subIntPtHex, "subInt.surfacePoint");

  const illum = s.surfaceIlluminationAngles(marsEll, subNear.surfacePoint, obsPos, sunPos);
  assertBits(illum.phaseRad, fx.surface.illumPhaseHex, "illum.phaseRad");
  assertBits(illum.incidenceRad, fx.surface.illumIncHex, "illum.incidenceRad");
  assertBits(illum.emissionRad, fx.surface.illumEmHex, "illum.emissionRad");

  // Frame mismatch in illumination angles throws BodyFrameError (FRAME_MISMATCH)
  assert.throws(
    () => s.surfaceIlluminationAngles(marsEll, phobosSurf, obsPos, sunPos),
    (err) => err.name === "BodyFrameError" && err.detail.kind === "FRAME_MISMATCH",
  );

  // Surface observer on the Moon observing Sun (10) — test all 4 BodyTarget variants + non-consuming Spk/SpkKernels!
  const moon440Pck = new s.BinaryPck(readFixtureBytes("body_frames/moon_pa_de440_excerpt.bpc"));
  const spk = new s.Spk(readFixtureBytes("body_frames/moon_mars_de440s_excerpt.bsp"));
  const spkPool = new s.SpkKernels();
  spkPool.push(spk);

  const etObs = hexToF64(fx.observe.etObsHex);
  const moonEll = s.BodyEllipsoid.fromIauBody(s.IauBody.Moon);
  const obsOrient = s.moonMeOrientationFromPck(moon440Pck, s.MoonFrameSeries.De440, etObs);
  const sitePg = s.PlanetographicPosition.fromDegrees(
    23.473,
    0.674,
    0.0,
    s.PositiveLongitudeSense.East,
  );
  const observer = s.BodySurfaceObserver.fromPlanetographic(
    s.BodyFixedFrame.moonMe(s.MoonFrameSeries.De440),
    moonEll,
    sitePg,
  );
  const enuBasis = observer.localEnuBasis();
  assertBitsArray(enuBasis.east, fx.observe.localEnuEastHex, "localEnu.east");
  assertBitsArray(enuBasis.north, fx.observe.localEnuNorthHex, "localEnu.north");
  assertBitsArray(enuBasis.up, fx.observe.localEnuUpHex, "localEnu.up");
  const fixedTarget = new s.BodyFixedPositionKm(
    s.BodyFixedFrame.moonMe(s.MoonFrameSeries.De440),
    Float64Array.from(fx.observe.fixedTargetKm),
  );
  const lookFixed = observer.lookAngleFromBodyFixed(fixedTarget);
  assertBits(lookFixed.azimuthDeg, fx.observe.lookFromFixedAzHex, "lookFixed.az");
  assertBits(lookFixed.elevationDeg, fx.observe.lookFromFixedElHex, "lookFixed.el");
  assertBits(lookFixed.rangeKm, fx.observe.lookFromFixedRangeHex, "lookFixed.range");
  assertBitsArray(lookFixed.topocentricEnuKm, fx.observe.lookFromFixedEnuHex, "lookFixed.enu");
  assert.throws(
    () =>
      observer.lookAngleFromBodyFixed(
        new s.BodyFixedPositionKm(
          s.BodyFixedFrame.moonPa(s.MoonFrameSeries.De440),
          Float64Array.from(fx.observe.fixedTargetKm),
        ),
      ),
    (err) => err.name === "BodyFrameError" && err.detail.kind === "FRAME_MISMATCH",
  );

  const obsApp = s.observeFromBodySurface(
    observer,
    obsOrient,
    { kind: "spk", kernel: spk, naifId: 10 },
    { lightTime: true, deflection: true, aberration: true },
  );
  assertBits(obsApp.lookAngle.azimuthDeg, fx.observe.appAzHex, "obsApp.az");
  assertBits(obsApp.lookAngle.elevationDeg, fx.observe.appElHex, "obsApp.el");
  assertBits(obsApp.lookAngle.rangeKm, fx.observe.appRangeHex, "obsApp.range");
  assertBits(obsApp.lightTimeS, fx.observe.appLtHex, "obsApp.lt");

  const obsAstro = s.observeFromBodySurface(
    observer,
    obsOrient,
    { kind: "spkKernels", kernels: spkPool, naifId: 10 },
    { lightTime: true, deflection: false, aberration: false },
  );
  assertBits(obsAstro.lookAngle.azimuthDeg, fx.observe.astroAzHex, "obsAstro.az");
  assertBits(obsAstro.lookAngle.elevationDeg, fx.observe.astroElHex, "obsAstro.el");

  // Reuse `spk` and `spkPool` after prior calls (proving handles are never consumed!)
  const obsGeom = s.observeFromBodySurface(
    observer,
    obsOrient,
    { kind: "spk", kernel: spk, naifId: 10 },
    { lightTime: false, deflection: false, aberration: false },
  );
  assertBits(obsGeom.lookAngle.azimuthDeg, fx.observe.geomAzHex, "obsGeom.az");
  assertBits(obsGeom.lookAngle.elevationDeg, fx.observe.geomElHex, "obsGeom.el");

  const sunBaryPos = fx.observe.sunBaryPosHex.map(hexToF64);
  const sunBaryVel = fx.observe.sunBaryVelHex.map(hexToF64);
  const moonBaryPos = fx.observe.moonBaryPosHex.map(hexToF64);
  const moonBaryVel = fx.observe.moonBaryVelHex.map(hexToF64);

  const obsBaryState = s.observeFromBodySurface(
    observer,
    obsOrient,
    {
      kind: "barycentricState",
      kernel: spk,
      positionKm: sunBaryPos,
      velocityKmS: sunBaryVel,
    },
    { lightTime: false, deflection: false, aberration: false },
  );
  assertBits(obsBaryState.lookAngle.azimuthDeg, fx.observe.baryStateAzHex, "obsBaryState.az");

  const obsDirect = s.observeFromBodySurface(
    observer,
    obsOrient,
    {
      kind: "directBarycentricStates",
      observerBodyPositionKm: moonBaryPos,
      observerBodyVelocityKmS: moonBaryVel,
      targetPositionKm: sunBaryPos,
      targetVelocityKmS: sunBaryVel,
      sunPositionKm: sunBaryPos,
    },
    { lightTime: false, deflection: false, aberration: false },
  );
  assertBits(obsDirect.lookAngle.azimuthDeg, fx.observe.directAzHex, "obsDirect.az");
  assert.equal(spk.segmentCount > 0, true);
  assert.equal(spkPool.length, 1);

  // Error paths: speed limit exceeded (finite & Infinity), frame mismatch, unknown keys
  assert.throws(
    () =>
      s.observeFromBodySurface(
        observer,
        obsOrient,
        {
          kind: "directBarycentricStates",
          observerBodyPositionKm: moonBaryPos,
          observerBodyVelocityKmS: [200_000.0, 0.0, 0.0], // > c / 2
          targetPositionKm: sunBaryPos,
          targetVelocityKmS: sunBaryVel,
        },
        { lightTime: false, deflection: false, aberration: true },
      ),
    (err) =>
      err.name === "BodyObserveError" &&
      err.detail.kind === "OBSERVER_SPEED_EXCEEDS_LIMIT" &&
      err.detail.speedKmS > err.detail.limitKmS,
  );
  assert.throws(
    () =>
      s.observeFromBodySurface(
        observer,
        obsOrient,
        {
          kind: "directBarycentricStates",
          observerBodyPositionKm: moonBaryPos,
          observerBodyVelocityKmS: [1.5e308, 1.5e308, 1.5e308], // norm overflows to Infinity
          targetPositionKm: sunBaryPos,
          targetVelocityKmS: sunBaryVel,
        },
        { lightTime: false, deflection: false, aberration: true },
      ),
    (err) =>
      err.name === "BodyObserveError" &&
      err.detail.kind === "OBSERVER_SPEED_EXCEEDS_LIMIT" &&
      err.detail.speedKmS === Number.POSITIVE_INFINITY,
  );
  const marsOrient = s.iauOrientation(s.IauBody.Mars, etObs);
  assert.throws(
    () =>
      s.observeFromBodySurface(observer, marsOrient, {
        kind: "spk",
        kernel: spk,
        naifId: 10,
      }),
    (err) => err.name === "BodyObserveError" && err.detail.kind === "BODY_FRAME",
  );
  assert.throws(
    () =>
      s.observeFromBodySurface(
        observer,
        obsOrient,
        { kind: "spk", kernel: spk, naifId: 10 },
        { lightTime: true, extraUnknownOption: 1 },
      ),
    TypeError,
  );

  // Cross-mode Spk / SpkKernels handle refusal on all 4 target modes
  assert.throws(
    () =>
      s.observeFromBodySurface(
        observer,
        obsOrient,
        { kind: "spk", kernel: spk, naifId: 10 },
        "geometric",
        undefined,
        spkPool,
      ),
    TypeError,
  );
  assert.throws(
    () =>
      s.observeFromBodySurface(
        observer,
        obsOrient,
        { kind: "spkKernels", kernels: spkPool, naifId: 10 },
        "geometric",
        spk,
      ),
    TypeError,
  );
  assert.throws(
    () =>
      s.observeFromBodySurface(
        observer,
        obsOrient,
        {
          kind: "barycentricState",
          kernel: spk,
          positionKm: sunBaryPos,
          velocityKmS: sunBaryVel,
        },
        "geometric",
        undefined,
        spkPool,
      ),
    TypeError,
  );
  assert.throws(
    () =>
      s.observeFromBodySurface(
        observer,
        obsOrient,
        {
          kind: "directBarycentricStates",
          observerBodyPositionKm: moonBaryPos,
          observerBodyVelocityKmS: moonBaryVel,
          targetPositionKm: sunBaryPos,
          targetVelocityKmS: sunBaryVel,
        },
        "geometric",
        spk,
      ),
    TypeError,
  );
  assert.throws(
    () =>
      s.observeFromBodySurface(
        observer,
        obsOrient,
        {
          kind: "directBarycentricStates",
          observerBodyPositionKm: moonBaryPos,
          observerBodyVelocityKmS: moonBaryVel,
          targetPositionKm: sunBaryPos,
          targetVelocityKmS: sunBaryVel,
        },
        "geometric",
        undefined,
        spkPool,
      ),
    TypeError,
  );
  // Both handles remain live after refused cross-mode calls
  assert.equal(spk.segmentCount > 0, true);
  assert.equal(spkPool.length, 1);
});
