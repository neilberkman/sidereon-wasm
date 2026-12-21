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
  assert.equal(s.iauBodyName(s.IauBody.Mars), fx.iauHelpers.marsName);
  assert.equal(s.iauBodyName(s.IauBody.Moon), fx.iauHelpers.moonName);
  assert.equal(s.iauBodyFrameName(s.IauBody.Mars), "IAU_MARS");
  assert.equal(s.iauBodyIsRetrograde(s.IauBody.Venus), true);
  assert.equal(s.iauBodyIsRetrograde(s.IauBody.Mars), false);
  assert.equal(s.iauBodyRadiiKm(s.IauBody.Phobos).length, 3);
  const marsHelperFrame = s.iauBodyFrame(s.IauBody.Mars);
  assert.ok(marsHelperFrame.equals(s.BodyFixedFrame.iau(s.IauBody.Mars)));
  assert.equal(marsHelperFrame.centerBodyId, fx.iauHelpers.marsFrameCenter);
  assert.equal(marsHelperFrame.iauBody, s.IauBody.Mars);
  assert.equal(marsHelperFrame.moonSeries, undefined);
  assert.equal(marsHelperFrame.frameId, undefined);
  assert.equal(marsHelperFrame.bodyId, undefined);
  assert.deepEqual(marsHelperFrame.toJSON(), {
    kind: "iau",
    body: s.IauBody.Mars,
    centerBodyId: 499,
  });
  assert.throws(() => s.iauBodyName(999), RangeError);
  assert.throws(() => s.iauBodyFrame(999), RangeError);

  const marsAngles = s.iauOrientationAngles(s.IauBody.Mars, etIau);
  assertBits(marsAngles.etTdbS, fx.etIauHex, "marsAngles.etTdbS");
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
  assertBits(
    marsAngles.primeMeridian02piRad(),
    fx.marsAngles.primeMeridian02piHex,
    "marsAngles.primeMeridian02piRad",
  );
  assertBits(marsAngles.poleRa02piRad(), fx.marsAngles.poleRa02piHex, "marsAngles.poleRa02piRad");

  const marsOrient = s.iauOrientation(s.IauBody.Mars, etIau);
  assertBits(marsOrient.etTdbS, fx.etIauHex, "marsOrient.etTdbS");
  const marsOrientFromAngles = marsAngles.toOrientation();
  assert.ok(marsOrientFromAngles.equals(marsOrient));
  assertBitsArray(marsOrientFromAngles.rotationIcrfToFixed, fx.marsRotHex, "fromAngles.R");
  assertBitsArray(marsOrientFromAngles.rotationRateIcrfToFixed, fx.marsRateHex, "fromAngles.dRdt");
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

  // Constants & MoonFrameSeries helpers
  assert.equal(s.moonPaDe421FrameId(), 31006);
  assert.equal(s.moonPaDe440FrameId(), 31008);
  assert.equal(s.moonMeDe421FrameId(), 31007);
  assert.equal(s.moonMeDe440Me421FrameId(), 31009);
  assert.equal(s.naifMoonId(), 301);
  assert.equal(s.moonMeanRadiusKm(), 1737.4);
  assert.equal(s.moonFrameSeriesPaFrameId(s.MoonFrameSeries.De421), fx.moonSeries.de421Pa);
  assert.equal(s.moonFrameSeriesPaFrameId(s.MoonFrameSeries.De440), fx.moonSeries.de440Pa);
  assert.equal(s.moonFrameSeriesMeFrameId(s.MoonFrameSeries.De421), fx.moonSeries.de421Me);
  assert.equal(s.moonFrameSeriesMeFrameId(s.MoonFrameSeries.De440), fx.moonSeries.de440Me);
  assertBitsArray(
    s.moonFrameSeriesMeToPaEulerArcsec(s.MoonFrameSeries.De421),
    fx.moonSeries.de421EulerArcsecHex,
    "moonSeries.de421Euler",
  );
  assertBitsArray(
    s.moonFrameSeriesMeToPaEulerArcsec(s.MoonFrameSeries.De440),
    fx.moonSeries.de440EulerArcsecHex,
    "moonSeries.de440Euler",
  );
  assert.throws(() => s.moonFrameSeriesPaFrameId(99), RangeError);
  assert.throws(() => s.moonFrameSeriesMeFrameId(99), RangeError);
  assert.throws(() => s.moonFrameSeriesMeToPaEulerArcsec(99), RangeError);

  const moon440Bytes = readFixtureBytes("body_frames/moon_pa_de440_excerpt.bpc");
  const moon421Bytes = readFixtureBytes("body_frames/moon_pa_de421_excerpt.bpc");
  const earthBytes = readFixtureBytes("body_frames/earth_itrf93_excerpt.bpc");
  const t3Bytes = readFixtureBytes("body_frames/synthetic_type3.bpc");
  const t20Bytes = readFixtureBytes("body_frames/synthetic_type20.bpc");

  const daf = s.parseDafPck(moon440Bytes);
  assert.equal(daf.fileRecord.idWord, "DAF/PCK");
  assert.ok(daf.segments.length >= 1);
  assert.equal(daf.segments[0].frameId, 31008);
  assert.equal(daf.segments[0].baseFrameId, 1);
  assert.ok(daf.segments[0].startEt < daf.segments[0].stopEt);
  assert.ok(
    daf.segments[0].startAddress > 0 && daf.segments[0].endAddress >= daf.segments[0].startAddress,
  );

  const moon440Pck = new s.BinaryPck(moon440Bytes);
  const moon440FromBytes = s.BinaryPck.fromBytes(moon440Bytes);
  assert.ok(moon440FromBytes.equals(moon440Pck));
  assert.equal(typeof moon440Pck.internalName, "string");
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
  assert.equal(pool.isEmpty, true);
  pool.push(moon421Pck);
  pool.push(moon440Pck);
  pool.pushBytes(earthBytes);
  assert.equal(pool.isEmpty, false);
  assert.equal(pool.length, 3);
  const poolKernels = pool.kernels();
  assert.equal(poolKernels.length, 3);
  assert.ok(poolKernels[0].equals(moon421Pck));
  assert.ok(poolKernels[1].equals(moon440Pck));
  assert.ok(poolKernels[2].equals(earthPck));
  const poolMe = s.moonMeOrientationFromKernels(pool, s.MoonFrameSeries.De440, etMoon440);
  assertBitsArray(poolMe.rotationIcrfToFixed, fx.pck.poolMeRotHex, "poolMe.R");
  const poolPa = s.moonPaOrientationFromKernels(pool, s.MoonFrameSeries.De440, etMoon440);
  assert.ok(poolPa.frame.equals(s.BodyFixedFrame.moonPa(s.MoonFrameSeries.De440)));
  assert.equal(poolPa.frame.moonSeries, s.MoonFrameSeries.De440);
  assertBitsArray(poolPa.rotationIcrfToFixed, fx.pck.poolPaRotHex, "poolPa.R");
  assertBitsArray(poolPa.rotationRateIcrfToFixed, fx.pck.poolPaRateHex, "poolPa.dRdt");

  // BinaryPckKernels.rawTransform & BinaryPckKernels.orientation + BodyFixedFrame.pckFrame
  const poolRaw = pool.rawTransform(31008, etMoon440);
  assert.equal(poolRaw.frameId, 31008);
  assert.equal(poolRaw.baseFrameId, fx.pck.poolRaw31008BaseFrameId);
  assertBits(poolRaw.etTdbS, fx.pck.etMoon440Hex, "poolRaw.etTdbS");
  assertBitsArray(poolRaw.rotation, fx.pck.poolRaw31008RotHex, "poolRaw.R");
  assertBitsArray(poolRaw.rotationRate, fx.pck.poolRaw31008RateHex, "poolRaw.dRdt");
  const poolEarthOrient = pool.orientation(fx.pck.earthFrameId, 399, etEarth);
  assertBitsArray(
    poolEarthOrient.rotationIcrfToFixed,
    fx.pck.poolEarthOrientRotHex,
    "poolEarthOrient.R",
  );
  assertBitsArray(
    poolEarthOrient.rotationRateIcrfToFixed,
    fx.pck.poolEarthOrientRateHex,
    "poolEarthOrient.dRdt",
  );
  const pckFrameObj = s.BodyFixedFrame.pckFrame(fx.pck.earthFrameId, 399);
  assert.equal(pckFrameObj.kind, "pckFrame");
  assert.equal(pckFrameObj.frameId, fx.pck.earthFrameId);
  assert.equal(pckFrameObj.bodyId, 399);
  assert.equal(pckFrameObj.centerBodyId, 399);
  assert.ok(pckFrameObj.equals(poolEarthOrient.frame));
  assert.deepEqual(pckFrameObj.toJSON(), {
    kind: "pckFrame",
    frameId: fx.pck.earthFrameId,
    bodyId: 399,
    centerBodyId: 399,
  });
  assert.throws(() => s.BodyFixedFrame.pckFrame(1.5, 399), RangeError);
  assert.throws(() => s.BodyFixedFrame.pckFrame(31008, Number.NaN), RangeError);
  assert.throws(
    () => pool.pushBytes(new Uint8Array([1, 2, 3])),
    (err) => err.name === "PckError" && err.detail.kind === "TRUNCATED",
  );
  assert.throws(
    () => pool.rawTransform(999_999, etMoon440),
    (err) => err.name === "PckError" && err.detail.kind === "UNKNOWN_FRAME",
  );
  assert.throws(
    () => pool.rawTransform(31008, -1.0e12),
    (err) => err.name === "PckError" && err.detail.kind === "COVERAGE_GAP",
  );
  assert.throws(
    () => pool.orientation(999_999, 399, etEarth),
    (err) => err.name === "PckError" && err.detail.kind === "UNKNOWN_FRAME",
  );
  assert.throws(() => pool.rawTransform(1.5, etMoon440), RangeError);
  assert.throws(() => pool.orientation(31008, 1.5, etMoon440), RangeError);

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

  // BodyEllipsoid constructors (triaxial, sphere, oblate, fromFlattening) & surfacePointAtDirection
  const triEll = s.BodyEllipsoid.triaxial(13.0, 11.4, 9.1);
  assertBits(triEll.aKm, fx.surface.triaxial.aHex, "triEll.aKm");
  assertBits(triEll.bKm, fx.surface.triaxial.bHex, "triEll.bKm");
  assertBits(triEll.cKm, fx.surface.triaxial.cHex, "triEll.cKm");
  assertBitsArray(
    triEll.radiiKm,
    [fx.surface.triaxial.aHex, fx.surface.triaxial.bHex, fx.surface.triaxial.cHex],
    "triEll.radiiKm",
  );
  assert.equal(triEll.isBiaxial, fx.surface.triaxial.isBiaxial);
  assertBits(triEll.flattening, fx.surface.triaxial.flatteningHex, "triEll.flattening");
  assertBitsArray(
    triEll.surfacePointAtDirection(Float64Array.of(3.0, -4.0, 5.0)),
    fx.surface.triaxial.surfDirHex,
    "triEll.surfacePointAtDirection",
  );

  const sphereEll = s.BodyEllipsoid.sphere(1737.4);
  assertBits(sphereEll.aKm, fx.surface.sphere.aHex, "sphereEll.aKm");
  assertBits(sphereEll.bKm, fx.surface.sphere.bHex, "sphereEll.bKm");
  assertBits(sphereEll.cKm, fx.surface.sphere.cHex, "sphereEll.cKm");
  assert.equal(sphereEll.isBiaxial, fx.surface.sphere.isBiaxial);
  assertBits(sphereEll.flattening, fx.surface.sphere.flatteningHex, "sphereEll.flattening");

  const oblateEll = s.BodyEllipsoid.oblate(3396.19, 3376.2);
  assertBits(oblateEll.aKm, fx.surface.oblate.aHex, "oblateEll.aKm");
  assertBits(oblateEll.bKm, fx.surface.oblate.bHex, "oblateEll.bKm");
  assertBits(oblateEll.cKm, fx.surface.oblate.cHex, "oblateEll.cKm");
  assert.equal(oblateEll.isBiaxial, fx.surface.oblate.isBiaxial);
  assertBits(oblateEll.flattening, fx.surface.oblate.flatteningHex, "oblateEll.flattening");

  const flatEll = s.BodyEllipsoid.fromFlattening(6378.137, 1.0 / 298.257223563);
  assertBits(flatEll.aKm, fx.surface.fromFlattening.aHex, "flatEll.aKm");
  assertBits(flatEll.bKm, fx.surface.fromFlattening.bHex, "flatEll.bKm");
  assertBits(flatEll.cKm, fx.surface.fromFlattening.cHex, "flatEll.cKm");
  assert.equal(flatEll.isBiaxial, fx.surface.fromFlattening.isBiaxial);
  assertBits(flatEll.flattening, fx.surface.fromFlattening.flatteningHex, "flatEll.flattening");

  // BodyEllipsoid validation error paths
  for (const badCall of [
    () => s.BodyEllipsoid.triaxial(0.0, 1.0, 1.0),
    () => s.BodyEllipsoid.triaxial(-1.0, 1.0, 1.0),
    () => s.BodyEllipsoid.triaxial(Number.NaN, 1.0, 1.0),
    () => s.BodyEllipsoid.sphere(0.0),
    () => s.BodyEllipsoid.sphere(-5.0),
    () => s.BodyEllipsoid.oblate(100.0, 0.0),
    () => s.BodyEllipsoid.fromFlattening(6378.137, 1.0),
    () => s.BodyEllipsoid.fromFlattening(6378.137, Number.NaN),
    () => s.BodyEllipsoid.fromFlattening(0.0, 0.003),
    () => triEll.surfacePointAtDirection(Float64Array.of(0.0, 0.0, 0.0)),
    () => triEll.surfacePointAtDirection(Float64Array.of(Number.NaN, 0.0, 0.0)),
  ]) {
    assert.throws(badCall, (err) => err.name === "BodyFrameError");
  }
  assert.throws(() => triEll.surfacePointAtDirection(Float64Array.of(1.0, 2.0)), TypeError);

  // PositiveLongitudeSense helpers
  const senseMap = {
    east: s.PositiveLongitudeSense.East,
    west: s.PositiveLongitudeSense.West,
  };
  assert.equal(
    s.positiveLongitudeSenseForIauBody(s.IauBody.Mars),
    senseMap[fx.iauHelpers.marsLonSense],
  );
  assert.equal(
    s.positiveLongitudeSenseForIauBody(s.IauBody.Earth),
    senseMap[fx.iauHelpers.earthLonSense],
  );
  assert.equal(
    s.positiveLongitudeSenseForIauBody(s.IauBody.Venus),
    senseMap[fx.iauHelpers.venusLonSense],
  );
  assert.equal(s.positiveLongitudeSenseSign(s.PositiveLongitudeSense.East), fx.iauHelpers.eastSign);
  assert.equal(s.positiveLongitudeSenseSign(s.PositiveLongitudeSense.West), fx.iauHelpers.westSign);
  assert.throws(() => s.positiveLongitudeSenseForIauBody(999), RangeError);
  assert.throws(() => s.positiveLongitudeSenseSign(99), RangeError);

  const pc = s.PlanetocentricPosition.fromDegrees(45.0, -20.0, 3400.0);
  const pcFixed = s.planetocentricToBodyFixed(marsFrame, pc);
  assertBitsArray(pcFixed.positionKm, fx.surface.pcFixedHex, "pcFixed");
  const pcBack = s.bodyFixedToPlanetocentric(pcFixed);
  assertBits(pcBack.longitudeEastRad, fx.surface.pcBackLonHex, "pcBack.lon");
  assertBits(pcBack.latitudeRad, fx.surface.pcBackLatHex, "pcBack.lat");
  assertBits(pcBack.radiusKm, fx.surface.pcBackRadiusHex, "pcBack.radius");

  // PlanetocentricPosition.fromRadians & validation errors
  const pcRad = s.PlanetocentricPosition.fromRadians(0.75, -0.35, 3400.0);
  assertBits(pcRad.longitudeEastDeg, fx.surface.pcRad.lonDegHex, "pcRad.lonDeg");
  assertBits(pcRad.latitudeDeg, fx.surface.pcRad.latDegHex, "pcRad.latDeg");
  assertBitsArray(
    s.planetocentricToBodyFixed(marsFrame, pcRad).positionKm,
    fx.surface.pcRad.fixedHex,
    "pcRad.fixed",
  );
  assert.throws(
    () => s.PlanetocentricPosition.fromRadians(0.0, 0.0, -1.0),
    (err) => err.name === "BodyFrameError",
  );
  assert.throws(
    () => s.PlanetocentricPosition.fromRadians(0.0, 2.0, 3400.0),
    (err) => err.name === "BodyFrameError",
  );
  assert.throws(
    () => s.PlanetocentricPosition.fromRadians(Number.NaN, 0.0, 3400.0),
    (err) => err.name === "BodyFrameError",
  );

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
  assert.equal(pgWest.longitudeSense, s.PositiveLongitudeSense.West);
  const pgFixed = s.planetographicToBodyFixed(marsFrame, marsEll, pgWest);
  assertBitsArray(pgFixed.positionKm, fx.surface.pgFixedHex, "pgFixed");
  const pgBack = s.bodyFixedToPlanetographic(pgFixed, marsEll, s.PositiveLongitudeSense.West);
  assertBits(pgBack.longitudeRad, fx.surface.pgBackLonHex, "pgBack.lon");
  assertBits(pgBack.latitudeRad, fx.surface.pgBackLatHex, "pgBack.lat");
  assertBits(pgBack.altitudeKm, fx.surface.pgBackAltHex, "pgBack.alt");

  // PlanetographicPosition.fromRadians & validation errors
  const pgRad = s.PlanetographicPosition.fromRadians(2.0, 0.3, 12.5, s.PositiveLongitudeSense.West);
  assert.equal(pgRad.longitudeSense, s.PositiveLongitudeSense.West);
  assertBits(pgRad.longitudeDeg, fx.surface.pgRad.lonDegHex, "pgRad.lonDeg");
  assertBits(pgRad.latitudeDeg, fx.surface.pgRad.latDegHex, "pgRad.latDeg");
  assertBitsArray(
    s.planetographicToBodyFixed(marsFrame, marsEll, pgRad).positionKm,
    fx.surface.pgRad.fixedHex,
    "pgRad.fixed",
  );
  assert.throws(
    () => s.PlanetographicPosition.fromRadians(0.0, 2.0, 0.0, s.PositiveLongitudeSense.West),
    (err) => err.name === "BodyFrameError",
  );
  assert.throws(
    () => s.PlanetographicPosition.fromRadians(Number.NaN, 0.0, 0.0, s.PositiveLongitudeSense.East),
    (err) => err.name === "BodyFrameError",
  );
  assert.throws(() => s.PlanetographicPosition.fromRadians(0.0, 0.0, 0.0, 99), RangeError);

  // BodySurfaceObserver.fromBodyFixed & fromPlanetocentric + origin errors
  const obsFromFixed = s.BodySurfaceObserver.fromBodyFixed(pcFixed, marsEll);
  const obsFromPc = s.BodySurfaceObserver.fromPlanetocentric(marsFrame, marsEll, pc);
  assert.ok(obsFromFixed.equals(obsFromPc));
  assert.ok(obsFromFixed.frame.equals(marsFrame));
  assert.ok(obsFromFixed.ellipsoid.equals(marsEll));
  assert.ok(obsFromFixed.position.equals(pcFixed));
  assertBitsArray(obsFromFixed.positionKm, fx.surface.obsFromFixed.posHex, "obsFromFixed.pos");
  assertBitsArray(
    obsFromFixed.surfaceNormal(),
    fx.surface.obsFromFixed.normalHex,
    "obsFromFixed.normal",
  );
  const obsFixedEnu = obsFromFixed.localEnuBasis();
  assertBitsArray(obsFixedEnu.east, fx.surface.obsFromFixed.enuEastHex, "obsFixedEnu.east");
  assertBitsArray(obsFixedEnu.north, fx.surface.obsFromFixed.enuNorthHex, "obsFixedEnu.north");
  assertBitsArray(obsFixedEnu.up, fx.surface.obsFromFixed.enuUpHex, "obsFixedEnu.up");
  // Origin observer constructs cleanly, then refuses undefined surfaceNormal / localEnuBasis
  const originObsFromFixed = s.BodySurfaceObserver.fromBodyFixed(
    new s.BodyFixedPositionKm(marsFrame, Float64Array.of(0.0, 0.0, 0.0)),
    marsEll,
  );
  assert.throws(
    () => originObsFromFixed.surfaceNormal(),
    (err) => err.name === "BodyFrameError" && err.detail.kind === "DEGENERATE_GEOMETRY",
  );
  assert.throws(
    () => originObsFromFixed.localEnuBasis(),
    (err) => err.name === "BodyFrameError" && err.detail.kind === "DEGENERATE_GEOMETRY",
  );
  const originObsFromPc = s.BodySurfaceObserver.fromPlanetocentric(
    marsFrame,
    marsEll,
    s.PlanetocentricPosition.fromRadians(0.0, 0.0, 0.0),
  );
  assert.throws(
    () => originObsFromPc.surfaceNormal(),
    (err) => err.name === "BodyFrameError" && err.detail.kind === "DEGENERATE_GEOMETRY",
  );
  assert.throws(
    () => new s.BodyFixedPositionKm(marsFrame, Float64Array.of(Number.NaN, 0.0, 0.0)),
    (err) =>
      err.name === "BodyFrameError" &&
      err.detail.kind === "INVALID_INPUT" &&
      err.detail.field === "position_km",
  );

  const obsPos = new s.BodyFixedPositionKm(marsFrame, Float64Array.of(5000.0, 3000.0, 2000.0));
  const sunPos = new s.BodyFixedPositionKm(
    marsFrame,
    Float64Array.of(200_000_000.0, 50_000_000.0, 10_000_000.0),
  );
  const subNear = s.subObserverPointOnBody(marsEll, obsPos, s.SubPointMethod.NearPoint);
  assertBitsArray(subNear.surfacePoint.positionKm, fx.surface.subNearPtHex, "subNear.surfacePoint");
  assertBitsArray(
    subNear.observerToSurfaceKm,
    fx.surface.subNearObsToSurfHex,
    "subNear.observerToSurfaceKm",
  );
  assertBits(subNear.altitudeKm, fx.surface.subNearAltHex, "subNear.altitudeKm");
  const subInt = s.subObserverPointOnBody(marsEll, obsPos, s.SubPointMethod.Intercept);
  assertBitsArray(subInt.surfacePoint.positionKm, fx.surface.subIntPtHex, "subInt.surfacePoint");

  const illum = s.surfaceIlluminationAngles(marsEll, subNear.surfacePoint, obsPos, sunPos);
  assertBits(illum.phaseRad, fx.surface.illumPhaseHex, "illum.phaseRad");
  assertBits(illum.incidenceRad, fx.surface.illumIncHex, "illum.incidenceRad");
  assertBits(illum.emissionRad, fx.surface.illumEmHex, "illum.emissionRad");
  assertBits(illum.incidenceDeg, fx.surface.illumIncDegHex, "illum.incidenceDeg");
  assertBits(illum.emissionDeg, fx.surface.illumEmDegHex, "illum.emissionDeg");
  assertBits(
    illum.illuminatorElevationDeg,
    fx.surface.illumElevDegHex,
    "illum.illuminatorElevationDeg",
  );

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
  assertBits(obsApp.lookAngle.azimuthRad, fx.observe.appAzRadHex, "obsApp.azRad");
  assertBits(obsApp.lookAngle.elevationRad, fx.observe.appElRadHex, "obsApp.elRad");
  assertBits(obsApp.lookAngle.rangeKm, fx.observe.appRangeHex, "obsApp.range");
  assertBits(obsApp.lightTimeS, fx.observe.appLtHex, "obsApp.lt");
  assertBitsArray(
    obsApp.astrometricIcrfKm,
    fx.observe.appAstrometricIcrfHex,
    "obsApp.astrometricIcrfKm",
  );
  assertBitsArray(obsApp.apparentIcrfKm, fx.observe.appApparentIcrfHex, "obsApp.apparentIcrfKm");
  assertBitsArray(
    obsApp.apparentBodyFixedKm,
    fx.observe.appApparentFixedHex,
    "obsApp.apparentBodyFixedKm",
  );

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
