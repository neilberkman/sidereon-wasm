import { test } from "node:test";
import assert from "node:assert/strict";

import {
  CartesianState,
  DOPPLER_GRID_EDGE_EPS_HZ,
  ECCENTRICITY_ZERO_EPS,
  FREQUENCY_DENOMINATOR_EPS_HZ,
  FREQUENCY_MATCH_EPS_HZ,
  GLONASS_TIME_EPS_S,
  GnssWeekTow,
  HAS_CLOCK_DO_NOT_USE,
  HAS_CLOCK_INVALID,
  HAS_CODE_BIAS_INVALID,
  HAS_ORBIT_ALONG_CROSS_INVALID,
  HAS_ORBIT_RADIAL_INVALID,
  HAS_PHASE_BIAS_INVALID,
  Iers2010EarthOrientationProvider,
  Iers2010EopSample,
  ItrfPositionM,
  ItrfVelocityMS,
  LAMBDA_REDUCTION_EPS,
  OrientedPreciseEphemerisStateSample,
  PIVOT_EPSILON,
  PPP_FREQUENCY_ABS_EPS_HZ,
  PPP_FREQUENCY_REL_EPS,
  PreciseEphemerisInterpolant,
  REDUCED_ORBIT_KEPLER_STEP_EPS_RAD,
  REDUCED_ORBIT_SOLVER_TOL,
  SBAS_IGP_COORD_EPS_DEG,
  SbasCorrectedEphemeris,
  SbasCorrectionStore,
  SsrCorrectedEphemeris,
  SsrCorrectionStore,
  TimeScale,
  VECTOR_NORM_ZERO_EPS,
  WHOLE_SECOND_EPS_S,
  Wgs84Geodetic,
  YAW_SINGULARITY_EPS_RAD,
  dcmMultiplier,
  decodeHasMt1,
  decodeHasMt1WithContext,
  encodeHasMt1,
  encodeHasMt1WithContext,
  erfcInv,
  errorEllipse2x2,
  errorEllipse2x2Unit,
  fitAllSp3EcefPreciseOrbitsWithValidity,
  fitAllSp3PreciseOrbits,
  fitAllSp3PreciseOrbitsWithValidity,
  fitPreciseEphemerisSampleOrbitWithInitialState,
  fitPreciseEphemerisSampleOrbitWithInitialStateWithValidity,
  fitPreciseEphemerisSampleOrbitWithValidity,
  fitPreciseEphemerisSampleOrbits,
  fitPreciseEphemerisSampleOrbitsWithValidity,
  fitPreciseEphemerisStateSampleOrbit,
  fitPreciseEphemerisStateSampleOrbitWithValidity,
  fitPreciseEphemerisStateSampleOrbits,
  fitPreciseEphemerisStateSampleOrbitsWithValidity,
  fitSp3EcefPreciseOrbitWithValidity,
  fitSp3EcefPreciseOrbitsWithValidity,
  fitSp3PreciseOrbitWithInitialState,
  fitSp3PreciseOrbitWithInitialStateWithValidity,
  fitSp3PreciseOrbitWithValidity,
  fitSp3PreciseOrbits,
  fitSp3PreciseOrbitsWithValidity,
  geocentricEast,
  geocentricNeuBasis,
  geocentricUp,
  geodeticToItrf,
  hasMt1ReferenceJ2000S,
  hasPhaseBiasConversion,
  hasPhaseBiasM,
  hasValidityIntervalS,
  itrfToGeodetic,
  loadRinexNav,
  loadSp3,
  metricCross,
  metricSigma,
  normalQ,
  normalQInv,
  openPreciseInterpolantArtifact,
  preciseEphemerisSamplesFromSamples,
  selectSp3,
  sp3PreciseEphemerisSamples,
} from "../pkg-node/sidereon.js";
import { f64Bits, fixture, fixtureJson, fixtureText, hexToF64 } from "./helpers.mjs";

const enc = new TextEncoder();
const goldens = fixtureJson("v460_goldens.json");

function eqBits(actual, expectedHex, label) {
  assert.equal(f64Bits(actual), BigInt(expectedHex), label);
}

function eqVecBits(actual, expectedHexes, label) {
  assert.equal(actual.length, expectedHexes.length, `${label}: length`);
  for (let i = 0; i < expectedHexes.length; i++) {
    eqBits(actual[i], expectedHexes[i], `${label}[${i}]`);
  }
}

function stripClockForSat(sp3Text, satToken) {
  const prefix = `P${satToken}`;
  return (
    sp3Text
      .split(/\r?\n/)
      .filter((line, idx, arr) => !(idx === arr.length - 1 && line === ""))
      .map((line) =>
        line.startsWith(prefix) && line.length >= 60
          ? `${line.slice(0, 46)} 999999.999999${line.slice(60)}`
          : line,
      )
      .join("\n") + "\n"
  );
}

function trimGrgG01G02(sp3Text) {
  const lines = sp3Text.split(/\r?\n/);
  const out = [];
  let epochs = 0;
  let keepEpoch = false;
  for (const line of lines) {
    if (line === "") continue;
    if (line.startsWith("#c")) {
      out.push("#cP2020  6 24  0  0  0.00000000      12 TRACK IGb14 FIT GRGS");
    } else if (line.startsWith("+   75")) {
      out.push("+    2   G01G02  0  0  0  0  0  0  0  0  0  0  0  0  0  0  0");
      out.push("++         4  4  0  0  0  0  0  0  0  0  0  0  0  0  0  0  0");
    } else if (line.startsWith("+ ") || line.startsWith("++")) {
      continue;
    } else if (line.startsWith("* ")) {
      epochs += 1;
      keepEpoch = epochs <= 12;
      if (keepEpoch) out.push(line);
    } else if (line.startsWith("P")) {
      if (keepEpoch && (line.startsWith("PG01") || line.startsWith("PG02"))) {
        out.push(line);
      }
    } else {
      out.push(line);
    }
  }
  return out.join("\n") + "\n";
}

function assertOptionalClockMatches(actual, expected, label) {
  assert.notEqual(actual, null, `${label}: non-null`);
  eqVecBits(actual.value.positionEcefM, expected.positionEcefM, `${label}.positionEcefM`);
  if (expected.clockS === null) {
    assert.equal(actual.value.clockS, null, `${label}.clockS`);
  } else {
    eqBits(actual.value.clockS, expected.clockS, `${label}.clockS`);
  }
  assert.equal(actual.ut1Degraded ?? null, expected.ut1Degraded, `${label}.ut1Degraded`);
}

function assertFitMatches(fit, expected, label) {
  assert.equal(fit.satellite, expected.satellite, `${label}.satellite`);
  eqBits(fit.initialEpochS, expected.initialEpochS, `${label}.initialEpochS`);
  eqVecBits(fit.initialPositionKm, expected.initialPositionKm, `${label}.initialPositionKm`);
  eqVecBits(fit.initialVelocityKmS, expected.initialVelocityKmS, `${label}.initialVelocityKmS`);
  eqBits(fit.fitRms3dM, expected.fitRms3dM, `${label}.fitRms3dM`);
  assert.equal(fit.iterations, expected.iterations, `${label}.iterations`);
}

test("positionOptionalClockSelectedAtJ2000S matches engine across all ephemeris sources", () => {
  const ref = goldens.optionalClock;
  const sp3Text = fixtureText("GRG0MGXFIN_20201760000_01D_15M_ORB.SP3");
  const clocklessText = stripClockForSat(sp3Text, "G01");

  using sp3 = loadSp3(enc.encode(sp3Text));
  using clocklessSp3 = loadSp3(enc.encode(clocklessText));
  using artifact = openPreciseInterpolantArtifact(clocklessSp3.preciseInterpolantArtifactBytes());
  using sampleSource = preciseEphemerisSamplesFromSamples(sp3PreciseEphemerisSamples(clocklessSp3));
  using interpolant = PreciseEphemerisInterpolant.fromPreciseEphemerisSamples(sampleSource);
  using selection = selectSp3([loadSp3(enc.encode(clocklessText))], hexToF64(ref.tSp3J2000S), {
    maxAgeSeconds: 86_400.0,
  });

  const tSp3 = hexToF64(ref.tSp3J2000S);
  assertOptionalClockMatches(
    sp3.positionOptionalClockSelectedAtJ2000S("G01", tSp3, tSp3),
    ref.sp3Clocked,
    "sp3Clocked",
  );
  assertOptionalClockMatches(
    clocklessSp3.positionOptionalClockSelectedAtJ2000S("G01", tSp3, tSp3),
    ref.sp3Clockless,
    "sp3Clockless",
  );
  assertOptionalClockMatches(
    artifact.positionOptionalClockSelectedAtJ2000S("G01", tSp3, tSp3),
    ref.artifactClockless,
    "artifactClockless",
  );
  assertOptionalClockMatches(
    sampleSource.positionOptionalClockSelectedAtJ2000S("G01", tSp3, tSp3),
    ref.interpolantClockless,
    "sampleSourceClockless",
  );
  assertOptionalClockMatches(
    interpolant.positionOptionalClockSelectedAtJ2000S("G01", tSp3, tSp3),
    ref.interpolantClockless,
    "interpolantClockless",
  );
  assertOptionalClockMatches(
    selection.positionOptionalClockSelectedAtJ2000S("G01", tSp3, tSp3),
    ref.selectionClockless,
    "selectionClockless",
  );
  assert.equal(clocklessSp3.positionOptionalClockSelectedAtJ2000S("G99", tSp3, tSp3), null);

  using nav = loadRinexNav(fixture("nav/ESBC00DNK_R_20201770000_01D_MN.rnx"));
  const tNav = hexToF64(ref.tNavJ2000S);
  assertOptionalClockMatches(
    nav.positionOptionalClockSelectedAtJ2000S("G01", tNav, tNav),
    ref.broadcast,
    "broadcast",
  );

  using ssrStore = new SsrCorrectionStore();
  using ssrEph = new SsrCorrectedEphemeris(nav, ssrStore, { fallback: "broadcast" });
  assertOptionalClockMatches(
    ssrEph.positionOptionalClockSelectedAtJ2000S("G01", tNav, tNav),
    ref.ssr,
    "ssrEph",
  );
  assertOptionalClockMatches(
    nav.ssrPositionOptionalClockSelectedAtJ2000S(ssrStore, "G01", tNav, tNav, true, null, null),
    ref.ssr,
    "nav.ssrPositionOptionalClockSelectedAtJ2000S",
  );

  using sbasStore = new SbasCorrectionStore();
  using sbasEph = new SbasCorrectedEphemeris(nav, sbasStore, "S29");
  assert.equal(sbasEph.queryTimeScale, TimeScale.Gpst);
  assert.equal(sbasEph.ionoGrid, null);
  assertOptionalClockMatches(
    sbasEph.positionOptionalClockSelectedAtJ2000S("G01", tNav, tNav),
    ref.sbas,
    "sbasEph",
  );
  assertOptionalClockMatches(
    nav.sbasPositionOptionalClockSelectedAtJ2000S(sbasStore, "S29", "G01", tNav, tNav),
    ref.sbas,
    "nav.sbasPositionOptionalClockSelectedAtJ2000S",
  );
});

test("tolerances constants match engine binary64 values", () => {
  const ref = goldens.tolerances;
  eqBits(PIVOT_EPSILON(), ref.PIVOT_EPSILON, "PIVOT_EPSILON");
  eqBits(FREQUENCY_MATCH_EPS_HZ(), ref.FREQUENCY_MATCH_EPS_HZ, "FREQUENCY_MATCH_EPS_HZ");
  eqBits(
    FREQUENCY_DENOMINATOR_EPS_HZ(),
    ref.FREQUENCY_DENOMINATOR_EPS_HZ,
    "FREQUENCY_DENOMINATOR_EPS_HZ",
  );
  eqBits(WHOLE_SECOND_EPS_S(), ref.WHOLE_SECOND_EPS_S, "WHOLE_SECOND_EPS_S");
  eqBits(ECCENTRICITY_ZERO_EPS(), ref.ECCENTRICITY_ZERO_EPS, "ECCENTRICITY_ZERO_EPS");
  eqBits(VECTOR_NORM_ZERO_EPS(), ref.VECTOR_NORM_ZERO_EPS, "VECTOR_NORM_ZERO_EPS");
  eqBits(YAW_SINGULARITY_EPS_RAD(), ref.YAW_SINGULARITY_EPS_RAD, "YAW_SINGULARITY_EPS_RAD");
  eqBits(GLONASS_TIME_EPS_S(), ref.GLONASS_TIME_EPS_S, "GLONASS_TIME_EPS_S");
  eqBits(DOPPLER_GRID_EDGE_EPS_HZ(), ref.DOPPLER_GRID_EDGE_EPS_HZ, "DOPPLER_GRID_EDGE_EPS_HZ");
  eqBits(SBAS_IGP_COORD_EPS_DEG(), ref.SBAS_IGP_COORD_EPS_DEG, "SBAS_IGP_COORD_EPS_DEG");
  eqBits(PPP_FREQUENCY_REL_EPS(), ref.PPP_FREQUENCY_REL_EPS, "PPP_FREQUENCY_REL_EPS");
  eqBits(PPP_FREQUENCY_ABS_EPS_HZ(), ref.PPP_FREQUENCY_ABS_EPS_HZ, "PPP_FREQUENCY_ABS_EPS_HZ");
  eqBits(LAMBDA_REDUCTION_EPS(), ref.LAMBDA_REDUCTION_EPS, "LAMBDA_REDUCTION_EPS");
  eqBits(REDUCED_ORBIT_SOLVER_TOL(), ref.REDUCED_ORBIT_SOLVER_TOL, "REDUCED_ORBIT_SOLVER_TOL");
  eqBits(
    REDUCED_ORBIT_KEPLER_STEP_EPS_RAD(),
    ref.REDUCED_ORBIT_KEPLER_STEP_EPS_RAD,
    "REDUCED_ORBIT_KEPLER_STEP_EPS_RAD",
  );
});

test("frame geocentric basis and ITRF/geodetic value types match engine", () => {
  const ref = goldens.frame;
  const pos = Float64Array.from(ref.positionM.map(hexToF64));
  const up = geocentricUp(pos);
  eqVecBits(up, ref.geocentricUp, "geocentricUp");
  eqVecBits(geocentricEast(up), ref.geocentricEast, "geocentricEast");

  const neu = geocentricNeuBasis(pos);
  eqVecBits(neu.north, ref.geocentricNeu.north, "neu.north");
  eqVecBits(neu.east, ref.geocentricNeu.east, "neu.east");
  eqVecBits(neu.up, ref.geocentricNeu.up, "neu.up");

  using posObj = new ItrfPositionM(pos[0], pos[1], pos[2]);
  using posObj2 = new ItrfPositionM(pos[0], pos[1], pos[2]);
  assert.equal(posObj.toString(), ref.itrfDisplay);
  assert.equal(posObj.equals(posObj2), true);
  eqVecBits(posObj.asArray(), ref.positionM, "posObj.asArray");

  const [lat, lon, h] = ref.geodeticInput.map(hexToF64);
  using geo = new Wgs84Geodetic(lat, lon, h);
  using itrf = geodeticToItrf(geo);
  eqVecBits(itrf.asArray(), ref.geodeticToItrf, "geodeticToItrf");
  using back = itrfToGeodetic(itrf);
  eqBits(back.latRad, ref.itrfToGeodetic[0], "itrfToGeodetic.latRad");
  eqBits(back.lonRad, ref.itrfToGeodetic[1], "itrfToGeodetic.lonRad");
  eqBits(back.heightM, ref.itrfToGeodetic[2], "itrfToGeodetic.heightM");

  const velCoords = ref.velocity.map(hexToF64);
  using vel = new ItrfVelocityMS(velCoords[0], velCoords[1], velCoords[2]);
  eqVecBits(vel.asArray(), ref.velocity, "vel.asArray");
  eqBits(vel.vxMS, ref.velocity[0], "vel.vxMS");
  eqBits(vel.vyMS, ref.velocity[1], "vel.vyMS");
  eqBits(vel.vzMS, ref.velocity[2], "vel.vzMS");

  assert.throws(() => new ItrfPositionM(Number.NaN, 0, 0), RangeError);
  assert.throws(() => new ItrfVelocityMS(Number.POSITIVE_INFINITY, 0, 0), RangeError);
});

test("integrity functions and typed IntegrityError match engine", () => {
  const ref = goldens.integrity;
  const cov = Float64Array.from(ref.covariance.map(hexToF64));

  using e95 = errorEllipse2x2(cov, 0.95);
  eqBits(e95.confidence, ref.ellipse95.confidence, "e95.confidence");
  eqBits(e95.chiSquareScale, ref.ellipse95.chiSquareScale, "e95.chiSquareScale");
  eqBits(e95.semiMajor, ref.ellipse95.semiMajor, "e95.semiMajor");
  eqBits(e95.semiMinor, ref.ellipse95.semiMinor, "e95.semiMinor");
  eqBits(e95.orientationRad, ref.ellipse95.orientationRad, "e95.orientationRad");

  using e1 = errorEllipse2x2Unit(cov);
  eqBits(e1.confidence, ref.ellipseUnit.confidence, "e1.confidence");
  eqBits(e1.chiSquareScale, ref.ellipseUnit.chiSquareScale, "e1.chiSquareScale");
  eqBits(e1.semiMajor, ref.ellipseUnit.semiMajor, "e1.semiMajor");
  eqBits(e1.semiMinor, ref.ellipseUnit.semiMinor, "e1.semiMinor");
  eqBits(e1.orientationRad, ref.ellipseUnit.orientationRad, "e1.orientationRad");

  const ga = Float64Array.from(ref.gainRowA.map(hexToF64));
  const gb = Float64Array.from(ref.gainRowB.map(hexToF64));
  const sigmas = Float64Array.from(ref.sigmasM.map(hexToF64));
  eqBits(metricSigma(ga, sigmas), ref.metricSigma, "metricSigma");
  eqBits(metricCross(ga, gb, sigmas), ref.metricCross, "metricCross");
  eqBits(erfcInv(0.25), ref.erfcInv025, "erfcInv(0.25)");
  assert.equal(erfcInv(0.0), undefined);
  assert.equal(erfcInv(2.0), undefined);
  eqBits(normalQ(1.96), ref.normalQ196, "normalQ(1.96)");
  eqBits(normalQInv(0.025), ref.normalQInv0025, "normalQInv(0.025)");
  assert.equal(normalQInv(0.0), undefined);
  assert.equal(normalQInv(1.0), undefined);

  assert.throws(
    () => errorEllipse2x2(Float64Array.of(1, 0, 0, 1), 1.0),
    (err) => err.name === "IntegrityError" && err.detail.kind === "INVALID_PROBABILITY",
  );
  assert.throws(
    () => errorEllipse2x2Unit(Float64Array.of(-1, 0, 0, 1)),
    (err) => err.name === "IntegrityError" && err.detail.kind === "NOT_POSITIVE_SEMIDEFINITE",
  );
  assert.throws(
    () => errorEllipse2x2Unit(Float64Array.of(Number.NaN, 0, 0, 1)),
    (err) => err.name === "IntegrityError" && err.detail.kind === "NON_FINITE",
  );
});

test("HAS MT1 sentinels, helpers, codec, context reuse, and SSR ingestion match engine", () => {
  const ref = goldens.has;
  assert.equal(HAS_ORBIT_RADIAL_INVALID(), ref.sentinels.orbitRadialInvalid);
  assert.equal(HAS_ORBIT_ALONG_CROSS_INVALID(), ref.sentinels.orbitAlongCrossInvalid);
  assert.equal(HAS_CLOCK_INVALID(), ref.sentinels.clockInvalid);
  assert.equal(HAS_CLOCK_DO_NOT_USE(), ref.sentinels.clockDoNotUse);
  assert.equal(HAS_CODE_BIAS_INVALID(), ref.sentinels.codeBiasInvalid);
  assert.equal(HAS_PHASE_BIAS_INVALID(), ref.sentinels.phaseBiasInvalid);

  for (let i = 0; i < ref.dcmMultipliers.length; i++) {
    eqBits(dcmMultiplier(i), ref.dcmMultipliers[i], `dcmMultiplier(${i})`);
  }
  for (let i = 0; i < ref.validityIntervals.length; i++) {
    const actual = hasValidityIntervalS(i);
    if (ref.validityIntervals[i] === null) {
      assert.equal(actual, undefined, `hasValidityIntervalS(${i})`);
    } else {
      eqBits(actual, ref.validityIntervals[i], `hasValidityIntervalS(${i})`);
    }
  }

  using receptionGst = new GnssWeekTow(TimeScale.Gst, 2300, 123_456.0);
  eqBits(hasMt1ReferenceJ2000S(receptionGst, 1200), ref.referenceJ2000S, "referenceJ2000S");

  const fullBytes = Uint8Array.from(ref.fullBytes);
  const decodedDirect = decodeHasMt1(fullBytes);
  assert.deepEqual(Array.from(encodeHasMt1(decodedDirect)), ref.fullBytes);

  using decodedWithCtx = decodeHasMt1WithContext(fullBytes);
  using context = decodedWithCtx.context;
  assert.notEqual(context, undefined);
  assert.equal(context.maskId, 3);
  assert.equal(context.iodSetId, 7);

  const clockOnlyMessage = {
    header: {
      tohS: 1210,
      mask: false,
      orbit: false,
      clockFullSet: true,
      clockSubset: false,
      codeBias: false,
      phaseBias: false,
      reserved: 0,
      maskId: 3,
      iodSetId: 7,
    },
    clockFullSet: {
      validityInterval: 2,
      systems: [{ system: "E", multiplierIndex: 0 }],
      records: [
        { sat: "E01", navMessage: 0, correctionM: 0.25, doNotUse: false },
        { sat: "E02", navMessage: 0, correctionM: -0.125, doNotUse: false },
      ],
    },
  };
  const clockOnlyEncoded = encodeHasMt1WithContext(clockOnlyMessage, context);
  assert.deepEqual(Array.from(clockOnlyEncoded), ref.clockOnlyBytes);

  // Confirm context handle was not consumed by encodeHasMt1WithContext.
  using clockOnlyDecoded = decodeHasMt1WithContext(clockOnlyEncoded, context);
  assert.equal(clockOnlyDecoded.context, undefined);
  eqBits(
    clockOnlyDecoded.message.clockFullSet.records[0].correctionM,
    ref.decodedClockOnlyE01M,
    "decodedClockOnlyE01M",
  );

  const pb = decodedDirect.phaseBias.records[0];
  const conv = hasPhaseBiasConversion(pb);
  assert.equal(conv.kind, "available");
  eqBits(conv.biasM, ref.phaseBiasM, "phaseBiasM");
  eqBits(conv.frequencyHz, ref.phaseBiasFreqHz, "phaseBiasFreqHz");
  eqBits(hasPhaseBiasM(pb), ref.phaseBiasM, "hasPhaseBiasM");

  using ssrStore = new SsrCorrectionStore();
  const report = ssrStore.ingestHasMt1WithReport(decodedDirect, receptionGst);
  assert.equal(report.codeRecords.length, ref.ingestCodeRecords);
  assert.equal(report.phaseRecords.length, ref.ingestPhaseRecords);
  assert.equal(report.hasRefusals, ref.ingestHasRefusals);

  using ssrStore2 = new SsrCorrectionStore();
  ssrStore2.ingestHasMt1(decodedDirect, receptionGst);
});

test("HAS integer helpers reject non-finite, negative, fractional, and out-of-range inputs", () => {
  using receptionGst = new GnssWeekTow(TimeScale.Gst, 2300, 123_456.0);

  assert.throws(
    () => hasMt1ReferenceJ2000S(receptionGst, 3600),
    (err) => err.detail?.kind === "INVALID_INPUT",
  );
  assert.throws(
    () => hasMt1ReferenceJ2000S(receptionGst, 65_535),
    (err) => err.detail?.kind === "INVALID_INPUT",
  );

  for (const bad of [
    Number.NaN,
    Number.POSITIVE_INFINITY,
    Number.NEGATIVE_INFINITY,
    -1,
    -65_535,
    1.5,
    65_536,
    65_536 + 1200,
  ]) {
    assert.throws(() => hasMt1ReferenceJ2000S(receptionGst, bad), RangeError);
  }

  assert.equal(hasValidityIntervalS(15), undefined);
  assert.equal(hasValidityIntervalS(255), undefined);
  for (const bad of [
    Number.NaN,
    Number.POSITIVE_INFINITY,
    Number.NEGATIVE_INFINITY,
    -1,
    -255,
    1.5,
    256,
  ]) {
    assert.throws(() => hasValidityIntervalS(bad), RangeError);
  }

  assert.equal(dcmMultiplier(4), 4.0);
  assert.equal(dcmMultiplier(255), 4.0);
  for (const bad of [
    Number.NaN,
    Number.POSITIVE_INFINITY,
    Number.NEGATIVE_INFINITY,
    -1,
    -255,
    1.5,
    256,
  ]) {
    assert.throws(() => dcmMultiplier(bad), RangeError);
  }
});

test("orbit_determination new state-only variants and OrientedPreciseEphemerisStateSample match engine", () => {
  const ref = goldens.orbitDetermination;
  const trimmedSp3Text = trimGrgG01G02(fixtureText("GRG0MGXFIN_20201760000_01D_15M_ORB.SP3"));
  using sp3 = loadSp3(enc.encode(trimmedSp3Text));
  const defaultOpts = { forceModel: "earthPhaseA" };

  const singleVal = fitSp3PreciseOrbitWithValidity(sp3, "G01", defaultOpts, "permissive");
  assert.equal(singleVal.ut1Degraded ?? null, ref.singleValidity.degraded);
  assertFitMatches(singleVal.value.fits[0], ref.singleValidity.fit, "singleValidity");

  const seedFit = singleVal.value.fits[0];
  using seed = new CartesianState(
    seedFit.initialEpochS,
    Float64Array.from(seedFit.initialPositionKm),
    Float64Array.from(seedFit.initialVelocityKmS),
  );
  const withSeed = fitSp3PreciseOrbitWithInitialState(sp3, "G01", seed, defaultOpts);
  assertFitMatches(withSeed.fits[0], ref.withInitialState, "withInitialState");

  const withSeedVal = fitSp3PreciseOrbitWithInitialStateWithValidity(
    sp3,
    "G01",
    seed,
    { ...defaultOpts, geometryThresholds: { condCutoff: 1e12, gdopCutoff: 1e6 } },
    "permissive",
  );
  assertFitMatches(withSeedVal.value.fits[0], ref.withInitialState, "withInitialStateWithValidity");

  const multi = fitSp3PreciseOrbits(sp3, ["G01", "G02"], defaultOpts);
  assert.equal(multi.fits.length, ref.multiCount);
  const multiVal = fitSp3PreciseOrbitsWithValidity(sp3, ["G01", "G02"], defaultOpts, "permissive");
  assert.equal(multiVal.value.fits.length, ref.multiCount);

  const all = fitAllSp3PreciseOrbits(sp3, defaultOpts);
  assert.equal(all.fits.length, ref.allCount);
  const allVal = fitAllSp3PreciseOrbitsWithValidity(sp3, defaultOpts, "permissive");
  assert.equal(allVal.value.fits.length, ref.allCount);

  const ecefVal = fitSp3EcefPreciseOrbitWithValidity(sp3, "G01", defaultOpts, "permissive");
  assert.equal(ecefVal.ut1Degraded ?? null, ref.ecefValidity.degraded);
  assertFitMatches(ecefVal.value.fits[0], ref.ecefValidity.fit, "ecefValidity");

  const ecefMultiVal = fitSp3EcefPreciseOrbitsWithValidity(
    sp3,
    ["G01", "G02"],
    defaultOpts,
    "permissive",
  );
  assert.equal(ecefMultiVal.value.fits.length, ref.multiCount);
  const ecefAllVal = fitAllSp3EcefPreciseOrbitsWithValidity(sp3, defaultOpts, "permissive");
  assert.equal(ecefAllVal.value.fits.length, ref.allCount);

  const samples = sp3PreciseEphemerisSamples(sp3);
  const sampleSingleVal = fitPreciseEphemerisSampleOrbitWithValidity(
    samples,
    "G01",
    defaultOpts,
    "permissive",
  );
  assertFitMatches(sampleSingleVal.value.fits[0], ref.singleValidity.fit, "sampleSingleVal");

  const sampleWithSeed = fitPreciseEphemerisSampleOrbitWithInitialState(
    samples,
    "G01",
    seed,
    defaultOpts,
  );
  assertFitMatches(sampleWithSeed.fits[0], ref.withInitialState, "sampleWithSeed");

  const sampleWithSeedVal = fitPreciseEphemerisSampleOrbitWithInitialStateWithValidity(
    samples,
    "G01",
    seed,
    defaultOpts,
    "permissive",
  );
  assertFitMatches(sampleWithSeedVal.value.fits[0], ref.withInitialState, "sampleWithSeedVal");

  const sampleOrbits = fitPreciseEphemerisSampleOrbits(samples, ["G01", "G02"], defaultOpts);
  const g02Fit = sampleOrbits.fits.find((f) => f.satellite === "G02");
  assertFitMatches(g02Fit, ref.sampleOrbitsG02, "sampleOrbitsG02");

  const sampleOrbitsVal = fitPreciseEphemerisSampleOrbitsWithValidity(
    samples,
    ["G01", "G02"],
    defaultOpts,
    "permissive",
  );
  assert.equal(sampleOrbitsVal.value.fits.length, ref.multiCount);

  // Build oriented state samples matching the engine golden generator.
  using strictEop = new Iers2010EarthOrientationProvider([
    new Iers2010EopSample(59023, 0, 0, 0, 0, 0, 0),
    new Iers2010EopSample(59026, 0, 0, 0, 0, 0, 0),
  ]);
  using eopProvider = strictEop.withValidity("permissive");
  const g01Samples = samples.filter((s) => s.sat === "G01");
  const oriented = [];
  try {
    for (let i = 0; i < g01Samples.length; i++) {
      const prev = g01Samples[Math.max(0, i - 1)];
      const next = g01Samples[Math.min(g01Samples.length - 1, i + 1)];
      const curr = g01Samples[i];
      const dt = next.epoch - prev.epoch;
      const vel = [
        (next.positionEcefM[0] - prev.positionEcefM[0]) / dt,
        (next.positionEcefM[1] - prev.positionEcefM[1]) / dt,
        (next.positionEcefM[2] - prev.positionEcefM[2]) / dt,
      ];
      using orientation = eopProvider.orientationAtTdbSeconds(curr.epoch);
      oriented.push(
        new OrientedPreciseEphemerisStateSample(
          {
            sat: curr.sat,
            epoch: curr.epoch,
            instant: curr.instant,
            positionEcefM: curr.positionEcefM,
            velocityEcefMS: vel,
            clockS: curr.clockS,
            clockEvent: curr.clockEvent,
          },
          orientation,
        ),
      );
    }

    const stateFit = fitPreciseEphemerisStateSampleOrbit(oriented, "G01", defaultOpts);
    assertFitMatches(stateFit.fits[0], ref.stateSampleFit, "stateSampleFit");

    // Verify handles were not consumed and work across all state-sample variants.
    const stateFitVal = fitPreciseEphemerisStateSampleOrbitWithValidity(
      oriented,
      "G01",
      defaultOpts,
      "permissive",
    );
    assertFitMatches(stateFitVal.value.fits[0], ref.stateSampleFit, "stateSampleFitVal");

    const stateMulti = fitPreciseEphemerisStateSampleOrbits(oriented, ["G01"], defaultOpts);
    assertFitMatches(stateMulti.fits[0], ref.stateSampleFit, "stateMulti");

    const stateMultiVal = fitPreciseEphemerisStateSampleOrbitsWithValidity(
      oriented,
      ["G01"],
      defaultOpts,
      "permissive",
    );
    assertFitMatches(stateMultiVal.value.fits[0], ref.stateSampleFit, "stateMultiVal");

    assert.equal(sp3.preciseEphemerisStateSamples().length, 0);
  } finally {
    for (const item of oriented) item.free();
  }
});
