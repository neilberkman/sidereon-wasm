// Calls for test/unknown_options.test.mjs of functions that no other test calls
// successfully with an options object. Each gets an object with an unknown
// property, by function name and argument index.
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";

const s = createRequire(import.meta.url)("../pkg-node/sidereon.js");
const fixture = (name) => readFileSync(new URL(`../test/fixtures/${name}`, import.meta.url));

export const UNKNOWN = "unknownProperty";
const x = { [UNKNOWN]: 1 };
const frame = { kind: "wgs84", ...x };
/** The number of a signal of an SSR stream. */
const rawSignal = { source: "rtcmSsr", system: "GPS", index: 0, ...x };
const vec = (...values) => Float64Array.of(...values);

const sp3 = () => s.loadSp3(fixture("sp3/g02_ecef_two_epoch.sp3"));
const nav = () => s.loadRinexNav(fixture("nav/ESBC00DNK_R_20201770000_01D_MN.rnx"));
const ionex = () => s.loadIonex(fixture("synthetic_2map_7x7.20i"));
const instant = () => s.ClockInstant.fromSplitJulianDate(s.TimeScale.Utc, 2459025, 0);
const spk = () => new s.Spk(fixture("bodies/observe_de.bsp"));
const bias = () => s.loadBiasSinex(fixture("bias/CODE.BIA"));
const finals = () => s.parseFinals2000a(fixture("eop/finals2000A_all_excerpt.txt"));
const geoid = () => s.egm96Grid();
const spp = { observations: [], tRxJ2000S: 0, tRxSecondOfDayS: 0, dayOfYear: 1 };
const station = { latitudeDeg: 0, longitudeDeg: 0, altitudeKm: 0 };
const sensors = [];
const SPAN = ["2026-06-28T00:00:00", "2026-06-28T00:10:00"];
const POINT = [vec(7000, 0, 0), vec(0, 7.5, 0)];
const pppEpoch = {
  civil: { year: 2020, month: 1, day: 1, hour: 0, minute: 0, second: 0 },
  jdWhole: 2458849.5,
  jdFraction: 0,
  tRxJ2000S: 0,
  observations: [],
};
const navState = {
  tJ2000S: 0,
  positionEcefM: [6_378_137, 0, 0],
  velocityEcefMps: [0, 0, 0],
  attitudeBodyToEcef: [
    [1, 0, 0],
    [0, 1, 0],
    [0, 0, 1],
  ],
};
const pppState = { positionM: [0, 0, 0], clocksM: [], ambiguitiesM: {} };
/** A small float solution, for the functions that start from one. */
const floatSolution = () => {
  const camel = (value) => {
    if (Array.isArray(value)) return value.map(camel);
    if (value === null || typeof value !== "object") return value;
    const name = (key) => key.replace(/_([a-z0-9])/g, (_, letter) => letter.toUpperCase());
    return Object.fromEntries(Object.entries(value).map(([key, part]) => [name(key), camel(part)]));
  };
  const { epochs, initialState, config, sp3File } = camel(JSON.parse(fixture("ppp_esbc.json")));
  const { opts, weights, ...others } = config;
  const { code: codeWeight, phase: phaseWeight, elevationWeighting } = weights;
  return s.solvePppFloat(s.loadSp3(fixture(`sp3/${sp3File}`)), epochs, initialState, {
    ...others,
    weights: { codeWeight, phaseWeight, elevationWeighting },
    options: opts,
  });
};
const insFilter = () =>
  new s.GnssInsFilter({
    initialState: {
      tJ2000S: 0,
      positionEcefM: [6_378_137, 0, 0],
      velocityEcefMps: [0, 0, 0],
      attitudeBodyToEcef: [1, 0, 0, 0, 1, 0, 0, 0, 1],
    },
    covarianceDiagonal: Array(15).fill(1),
    imuSpec: "mems",
  });
const trackConfig = {
  frame: "ecef",
  initialTS: 0,
  initialPositionM: [0],
  positionCovarianceM2: [[1]],
  initialVelocityVarianceM2S2: 25,
  accelerationVarianceSpectralDensityM2S3: 0.05,
};
const track = () => s.TrackFilter.fromPosition(trackConfig);

export const calls = {
  "C04Table#toIers2010Provider 0": () =>
    s.parseEop20C04(fixture("eop/eopc04_20_excerpt.txt")).toIers2010Provider(x),
  "C04Table#toIers2010Samples 0": () =>
    s.parseEop20C04(fixture("eop/eopc04_20_excerpt.txt")).toIers2010Samples(x),
  "FinalsTable#toIers2010Provider 0": () => finals().toIers2010Provider(x),
  "GeodesicPolygon#computeWith 0": () => s.GeodesicEllipsoid.wgs84().polygon().computeWith(x),
  "GeoidGrid#checkFrameCompatibility 0": () => geoid().checkFrameCompatibility(frame),
  "GeoidGrid#ellipsoidalHeightCheckedRad 3": () =>
    geoid().ellipsoidalHeightCheckedRad(0, 0, 0, frame, 0),
  "GeoidGrid#ellipsoidalHeightOrGapDeg 3": () =>
    geoid().ellipsoidalHeightOrGapDeg(0, 0, 0, frame, 0),
  "GeoidGrid#ellipsoidalHeightOrGapRad 3": () =>
    geoid().ellipsoidalHeightOrGapRad(0, 0, 0, frame, 0),
  "GeoidGrid#orthometricHeightCheckedRad 3": () =>
    geoid().orthometricHeightCheckedRad(0, 0, 0, frame, 0),
  "GeoidGrid#orthometricHeightOrGapDeg 3": () =>
    geoid().orthometricHeightOrGapDeg(0, 0, 0, frame, 0),
  "GeoidGrid#orthometricHeightOrGapRad 3": () =>
    geoid().orthometricHeightOrGapRad(0, 0, 0, frame, 0),
  "GeoidGrid.fromNgsBinWithReference 1": () =>
    s.GeoidGrid.fromNgsBinWithReference(new Uint8Array(1), x),
  "GeoidGrid#setReference 0": () => geoid().setReference(x),
  "GeoidGrid#withReference 0": () => geoid().withReference(x),
  "new GeoidReference 0": () => new s.GeoidReference(frame, "egm96"),
  "new GeoidReference 1": () => new s.GeoidReference("wgs84", { kind: "wgs84Ellipsoid", ...x }),
  "geoidReferenceFrameDisplay 0": () => s.geoidReferenceFrameDisplay(frame),
  "GnssInsFilter#configureTimeSync 0": () => insFilter().configureTimeSync(x),
  "GnssInsFilter.fromStateBytes 0": () => s.GnssInsFilter.fromStateBytes(x, new Uint8Array(1)),
  "NtripClientMachine#ggaMessage 1": () =>
    new s.NtripClientMachine({ host: "caster.example", mountpoint: "MOUNT" }).ggaMessage(0, x, 0),
  "new Oem 1": () => {
    const metadata = new s.OemMetadata("A", "2026-9Z", "EARTH", "EME2000", "UTC", ...SPAN);
    const segment = new s.OemSegment(metadata, [new s.OemState(SPAN[0], ...POINT)], []);
    return new s.Oem([segment], x);
  },
  "new Opm 6": () => {
    const metadata = new s.OpmMetadata("A", "2026-9Z", "EARTH", "EME2000", "UTC");
    return new s.Opm(metadata, new s.OpmState(SPAN[0], ...POINT), null, null, null, [], x);
  },
  "PppPhaseContinuity#queryPhaseBias 3": () =>
    new s.PppPhaseContinuity().queryPhaseBias(new s.SsrCorrectionStore(), "a", "G01", rawSignal, 0),
  "SsrCorrectionStore#phaseBiasM 1": () => new s.SsrCorrectionStore().phaseBiasM("G01", rawSignal),
  "SsrCorrectionStore#queryPhaseBias 1": () =>
    new s.SsrCorrectionStore().queryPhaseBias("G01", rawSignal, 0),
  "StrapdownMechanizer#setImuErrorModel 0": () =>
    new s.StrapdownMechanizer(navState).setImuErrorModel(x),
  "TrackFilter#stateInnovation 0": () => track().stateInnovation(x),
  "TrackFilter#updatePosition 0": () => track().updatePosition(x),
  "TrackFilter#updatePositionGated 0": () => track().updatePositionGated(x),
  "TrackFilter#updateState 0": () => track().updateState(x),
  "TrackFilterConfig.fromPosition 0": () => s.TrackFilterConfig.fromPosition(x),
  "alphaBetaApplyMeasurement 3": () => s.alphaBetaApplyMeasurement({ level: 0, rate: 0 }, 0, 1, x),
  "buildPppLookupWithCodeBias 5": () =>
    s.buildPppLookupWithCodeBias(sp3(), [], vec(0, 0, 0), null, bias(), x),
  "chanHoInitialGuess 3": () => s.chanHoInitialGuess(sensors, [], 340, x),
  "closedFormInitialGuess 3": () => s.closedFormInitialGuess(sensors, [], 340, x),
  "correctKinematicState 2": () => {
    const config = s.PppKinematicConfig.default();
    return s.correctKinematicState(sp3(), 0, { ...pppEpoch, ...x }, config.initialState, config);
  },
  "errorStateProcessNoise 0": () => s.errorStateProcessNoise({ preset: "mems", ...x }, 1),
  "linearizeErrorState 2": () =>
    s.linearizeErrorState(
      { ...navState, attitudeBodyToEcef: navState.attitudeBodyToEcef.flat() },
      { specificForceBodyMps2: [0, 0, 9.8], angularRateBodyRps: [0, 0, 0] },
      { preset: "mems", ...x },
      1,
    ),
  "selectIonexAtInstant 2": () => s.selectIonexAtInstant([ionex()], instant(), x),
  "selectIonexOverInstantRange 3": () =>
    s.selectIonexOverInstantRange([ionex()], instant(), instant(), x),
  "decodeCcsdsCuc 1": () => s.decodeCcsdsCuc(new Uint8Array(8), x),
  "detectSteps 0": () => s.detectSteps({ samples: [], ...x }),
  "detectSteps 1": () => s.detectSteps({ samples: [] }, x),
  "findMoonElevationCrossingsWithValidity 5": () =>
    s.findMoonElevationCrossingsWithValidity(0, 0, 0, 0n, 1n, x),
  "fitAllSp3EcefPreciseOrbits 1": () => s.fitAllSp3EcefPreciseOrbits(sp3(), x),
  "fitSp3EcefPreciseOrbits 2": () => s.fitSp3EcefPreciseOrbits(sp3(), ["G02"], x),
  "fitSp3PreciseOrbit 2": () => s.fitSp3PreciseOrbit(sp3(), "G02", x),
  "fitTrajectory 1": () => s.fitTrajectory({ samples: [] }, x, null),
  "fitTrajectory 2": () => s.fitTrajectory({ samples: [] }, null, x),
  "geofenceCrossingProbability 2": () =>
    s.geofenceCrossingProbability(vec(0, 0, 0, 0.1, 0.1, 0), [], x),
  "gnssVisible 3": () => s.gnssVisible(sp3(), vec(6378137, 0, 0), 0, x),
  "loadCodeDcb 1": () => s.loadCodeDcb(new Uint8Array(1), x),
  "loadCodeDcbLossy 1": () => s.loadCodeDcbLossy(new Uint8Array(1), x),
  "mergeSp3 1": () => s.mergeSp3([sp3()], x),
  "moonPhaseDegSpkJd 2": () => s.moonPhaseDegSpkJd(spk(), 0, x),
  "moonPhasesJd 1": () => s.moonPhasesJd(0, x, x, 1, 1),
  "moonPhasesJd 2": () => s.moonPhasesJd(0, { jdWhole: 0, fraction: 0 }, x, 1, 1),
  "seasonsSpkJd 2": () => s.seasonsSpkJd(spk(), 0, x, x, 1, 1),
  "seasonsSpkJd 3": () => s.seasonsSpkJd(spk(), 0, { jdWhole: 0, fraction: 0 }, x, 1, 1),
  "networkField 0": () => s.networkField(x),
  "observeBarycentricState 5": () =>
    s.observeBarycentricState(station, 0n, spk(), vec(1, 0, 0), vec(0, 0, 0), x),
  "observeWithValidity 3": () => s.observeWithValidity(station, 0n, "sun", x),
  "pppCorrectionsWithCodeBias 5": () =>
    s.pppCorrectionsWithCodeBias(sp3(), [], vec(0, 0, 0), null, bias(), x),
  "propagateVariational 4": () =>
    s.propagateVariational(
      new s.CartesianState(0, vec(7000, 0, 0), vec(0, 7.5, 0)),
      [],
      new s.VariationalEquations(s.ForceModel.twoBody(), vec(), vec()),
      null,
      x,
      new s.PropagationContext(),
    ),
  "selectIonex 2": () => s.selectIonex([ionex()], 0, x),
  "selectIonexOverRange 3": () => s.selectIonexOverRange([ionex()], 0, 1, x),
  "selectSp3 2": () => s.selectSp3([sp3()], 0, x),
  "selectSp3OverRange 3": () => s.selectSp3OverRange([sp3()], 0, 1, x),
  "siderealFilter 2": () => s.siderealFilter([], 1, x),
  "solvePppFixedWithCorrections 3": () =>
    s.solvePppFixedWithCorrections(
      sp3(),
      [],
      floatSolution(),
      x,
      new s.PppRangeCorrections(null, true),
    ),
  "solvePppFixedWithSsr 4": () =>
    s.solvePppFixedWithSsr(nav(), new s.SsrCorrectionStore(), [], floatSolution(), x),
  "solvePppFloatEpoch 1": () => s.solvePppFloatEpoch(sp3(), { ...pppEpoch, ...x }, pppState, {}),
  "solvePppFloatEpoch 3": () => s.solvePppFloatEpoch(sp3(), pppEpoch, pppState, x),
  "solvePppFloatEpochWithRaim 1": () =>
    s.solvePppFloatEpochWithRaim(sp3(), { ...pppEpoch, ...x }, pppState, {}),
  "solvePppFloatEpochWithRaim 3": () => s.solvePppFloatEpochWithRaim(sp3(), pppEpoch, pppState, x),
  "solvePppFloatWithSsr 4": () =>
    s.solvePppFloatWithSsr(nav(), new s.SsrCorrectionStore(), [], pppState, x),
  "solveVelocityBroadcast 4": () => s.solveVelocityBroadcast(nav(), [], vec(0, 0, 0), 0, x),
  "solveWithFallback 2": () => s.solveWithFallback([sp3()], nav(), { ...spp, ...x }),
  "solveWithFallback 3": () => s.solveWithFallback([sp3()], nav(), spp, x),
  "solveWithFallback 4": () => s.solveWithFallback([sp3()], nav(), spp, null, { ...spp, ...x }),
  "tropoMappingFactorsAtRtklibEpoch 4": () =>
    s.tropoMappingFactorsAtRtklibEpoch(45, 0, 0, s.RtklibEpoch.fromCivil?.(2020, 1, 1, 0, 0, 0), {
      kind: "niell",
      ...x,
    }),
};
