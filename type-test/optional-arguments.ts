// Every option at the end of a call can be left out: the calls below state only what they need.

import * as s from "../pkg/sidereon.cjs";

export const constructors = {
  Cdm: (a: ConstructorParameters<typeof s.Cdm>) => new s.Cdm(a[0], a[1]),
  CdmObject: (a: ConstructorParameters<typeof s.CdmObject>) => new s.CdmObject(a[0], a[1], a[2]),
  Oem: (a: ConstructorParameters<typeof s.Oem>) => new s.Oem(a[0]),
  OemMetadata: (a: ConstructorParameters<typeof s.OemMetadata>) =>
    new s.OemMetadata(a[0], a[1], a[2], a[3], a[4], a[5], a[6]),
  OemSegment: (a: ConstructorParameters<typeof s.OemSegment>) => new s.OemSegment(a[0], a[1], a[2]),
  Omm: (a: ConstructorParameters<typeof s.Omm>) =>
    new s.Omm(a[0], a[1], a[2], a[3], a[4], a[5], a[6]),
  Opm: (a: ConstructorParameters<typeof s.Opm>) => new s.Opm(a[0], a[1], a[2], a[3], a[4], a[5]),
  PppKinematicConfig: () => new s.PppKinematicConfig(),
  SsrCorrectedEphemeris: (a: ConstructorParameters<typeof s.SsrCorrectedEphemeris>) =>
    new s.SsrCorrectedEphemeris(a[0], a[1]),
  SsrCorrectionStore: () => new s.SsrCorrectionStore(),
};

export const staticMethods = {
  "TdmMetadata.fromRawWithPolicy": (a: Parameters<typeof s.TdmMetadata.fromRawWithPolicy>) =>
    s.TdmMetadata.fromRawWithPolicy(a[0]),
};

export const methods = {
  "BroadcastEphemeris.ssrClockRelativityAtExactQuery": (
    self: s.BroadcastEphemeris,
    a: Parameters<s.BroadcastEphemeris["ssrClockRelativityAtExactQuery"]>,
  ) => self.ssrClockRelativityAtExactQuery(a[0], a[1], a[2], a[3]),
  "BroadcastEphemeris.ssrEphemerisVarianceAtExactQueries": (
    self: s.BroadcastEphemeris,
    a: Parameters<s.BroadcastEphemeris["ssrEphemerisVarianceAtExactQueries"]>,
  ) => self.ssrEphemerisVarianceAtExactQueries(a[0], a[1], a[2], a[3]),
  "BroadcastEphemeris.ssrPositionOptionalClockSelectedAtJ2000S": (
    self: s.BroadcastEphemeris,
    a: Parameters<s.BroadcastEphemeris["ssrPositionOptionalClockSelectedAtJ2000S"]>,
  ) => self.ssrPositionOptionalClockSelectedAtJ2000S(a[0], a[1], a[2], a[3]),
  "BroadcastEphemeris.ssrQueryTimeScale": (
    self: s.BroadcastEphemeris,
    a: Parameters<s.BroadcastEphemeris["ssrQueryTimeScale"]>,
  ) => self.ssrQueryTimeScale(a[0]),
  "BroadcastEphemeris.ssrVelocitySelectedAtExactQuery": (
    self: s.BroadcastEphemeris,
    a: Parameters<s.BroadcastEphemeris["ssrVelocitySelectedAtExactQuery"]>,
  ) => self.ssrVelocitySelectedAtExactQuery(a[0], a[1], a[2], a[3]),
  "PppCorrectionLookup.withObservationBiases": (self: s.PppCorrectionLookup) =>
    self.withObservationBiases(),
  "PppCorrectionLookup.withSsrBiases": (
    self: s.PppCorrectionLookup,
    a: Parameters<s.PppCorrectionLookup["withSsrBiases"]>,
  ) => self.withSsrBiases(a[0], a[1]),
  "TdmMetadata.replaceRawWithPolicy": (
    self: s.TdmMetadata,
    a: Parameters<s.TdmMetadata["replaceRawWithPolicy"]>,
  ) => self.replaceRawWithPolicy(a[0]),
  "TimeScales.gcrsToItrs": (self: s.TimeScales, a: Parameters<s.TimeScales["gcrsToItrs"]>) =>
    self.gcrsToItrs(a[0]),
};

export const functions = {
  findMoonElevationCrossingsWithValidity: (
    a: Parameters<typeof s.findMoonElevationCrossingsWithValidity>,
  ) => s.findMoonElevationCrossingsWithValidity(a[0], a[1], a[2], a[3], a[4]),
  findSunElevationCrossingsWithValidity: (
    a: Parameters<typeof s.findSunElevationCrossingsWithValidity>,
  ) => s.findSunElevationCrossingsWithValidity(a[0], a[1], a[2], a[3], a[4]),
  findTcaCandidates: (a: Parameters<typeof s.findTcaCandidates>) =>
    s.findTcaCandidates(a[0], a[1], a[2], a[3]),
  findTcaConjunctions: (a: Parameters<typeof s.findTcaConjunctions>) =>
    s.findTcaConjunctions(a[0], a[1], a[2], a[3], a[4]),
  findTcaConjunctionsWithPropagatedCovariance: (
    a: Parameters<typeof s.findTcaConjunctionsWithPropagatedCovariance>,
  ) => s.findTcaConjunctionsWithPropagatedCovariance(a[0], a[1], a[2], a[3], a[4]),
  fitAllSp3EcefPreciseOrbits: (a: Parameters<typeof s.fitAllSp3EcefPreciseOrbits>) =>
    s.fitAllSp3EcefPreciseOrbits(a[0]),
  fitAllSp3PreciseOrbits: (a: Parameters<typeof s.fitAllSp3PreciseOrbits>) =>
    s.fitAllSp3PreciseOrbits(a[0]),
  fitPreciseEphemerisSampleOrbit: (a: Parameters<typeof s.fitPreciseEphemerisSampleOrbit>) =>
    s.fitPreciseEphemerisSampleOrbit(a[0], a[1]),
  fitPreciseEphemerisSampleOrbitWithInitialState: (
    a: Parameters<typeof s.fitPreciseEphemerisSampleOrbitWithInitialState>,
  ) => s.fitPreciseEphemerisSampleOrbitWithInitialState(a[0], a[1], a[2]),
  fitPreciseEphemerisSampleOrbits: (a: Parameters<typeof s.fitPreciseEphemerisSampleOrbits>) =>
    s.fitPreciseEphemerisSampleOrbits(a[0], a[1]),
  fitPreciseEphemerisStateSampleOrbit: (
    a: Parameters<typeof s.fitPreciseEphemerisStateSampleOrbit>,
  ) => s.fitPreciseEphemerisStateSampleOrbit(a[0], a[1]),
  fitPreciseEphemerisStateSampleOrbits: (
    a: Parameters<typeof s.fitPreciseEphemerisStateSampleOrbits>,
  ) => s.fitPreciseEphemerisStateSampleOrbits(a[0], a[1]),
  fitSp3EcefPreciseOrbit: (a: Parameters<typeof s.fitSp3EcefPreciseOrbit>) =>
    s.fitSp3EcefPreciseOrbit(a[0], a[1]),
  fitSp3EcefPreciseOrbits: (a: Parameters<typeof s.fitSp3EcefPreciseOrbits>) =>
    s.fitSp3EcefPreciseOrbits(a[0], a[1]),
  fitSp3PreciseOrbit: (a: Parameters<typeof s.fitSp3PreciseOrbit>) =>
    s.fitSp3PreciseOrbit(a[0], a[1]),
  fitSp3PreciseOrbitWithInitialState: (
    a: Parameters<typeof s.fitSp3PreciseOrbitWithInitialState>,
  ) => s.fitSp3PreciseOrbitWithInitialState(a[0], a[1], a[2]),
  fitSp3PreciseOrbits: (a: Parameters<typeof s.fitSp3PreciseOrbits>) =>
    s.fitSp3PreciseOrbits(a[0], a[1]),
  fitTle: (a: Parameters<typeof s.fitTle>) => s.fitTle(a[0]),
  gcrsToItrs: (a: Parameters<typeof s.gcrsToItrs>) => s.gcrsToItrs(a[0], a[1]),
  gcrsToItrsWithTables: (a: Parameters<typeof s.gcrsToItrsWithTables>) =>
    s.gcrsToItrsWithTables(a[0], a[1], a[2]),
  gcrsToItrsWithValidity: (a: Parameters<typeof s.gcrsToItrsWithValidity>) =>
    s.gcrsToItrsWithValidity(a[0], a[1]),
  gcrsToTemeWithTables: (a: Parameters<typeof s.gcrsToTemeWithTables>) =>
    s.gcrsToTemeWithTables(a[0], a[1], a[2], a[3]),
  geometryCofactor: (a: Parameters<typeof s.geometryCofactor>) => s.geometryCofactor(a[0], a[1]),
  itrsToGcrsWithValidity: (a: Parameters<typeof s.itrsToGcrsWithValidity>) =>
    s.itrsToGcrsWithValidity(a[0], a[1]),
  latestUltraSp3: (a: Parameters<typeof s.latestUltraSp3>) => s.latestUltraSp3(a[0], a[1]),
  loadCodeDcb: (a: Parameters<typeof s.loadCodeDcb>) => s.loadCodeDcb(a[0]),
  loadCodeDcbLossy: (a: Parameters<typeof s.loadCodeDcbLossy>) => s.loadCodeDcbLossy(a[0]),
  observableMediaCorrections: (a: Parameters<typeof s.observableMediaCorrections>) =>
    s.observableMediaCorrections(a[0], a[1], a[2], a[3]),
  observeBarycentricStateWithValidity: (
    a: Parameters<typeof s.observeBarycentricStateWithValidity>,
  ) => s.observeBarycentricStateWithValidity(a[0], a[1], a[2], a[3], a[4]),
  observeSpkBodyWithValidity: (a: Parameters<typeof s.observeSpkBodyWithValidity>) =>
    s.observeSpkBodyWithValidity(a[0], a[1], a[2], a[3]),
  observeWithValidity: (a: Parameters<typeof s.observeWithValidity>) =>
    s.observeWithValidity(a[0], a[1], a[2]),
  preparePppWidelaneFixedEpochs: (a: Parameters<typeof s.preparePppWidelaneFixedEpochs>) =>
    s.preparePppWidelaneFixedEpochs(a[0], a[1], a[2], a[3]),
  rtcmEphemerisToBroadcastRecord: (a: Parameters<typeof s.rtcmEphemerisToBroadcastRecord>) =>
    s.rtcmEphemerisToBroadcastRecord(a[0]),
  screenTcaCandidates: (a: Parameters<typeof s.screenTcaCandidates>) =>
    s.screenTcaCandidates(a[0], a[1], a[2], a[3], a[4]),
  screenTcaConjunctions: (a: Parameters<typeof s.screenTcaConjunctions>) =>
    s.screenTcaConjunctions(a[0], a[1], a[2], a[3], a[4], a[5]),
  screenTcaConjunctionsWithPropagatedCovariance: (
    a: Parameters<typeof s.screenTcaConjunctionsWithPropagatedCovariance>,
  ) => s.screenTcaConjunctionsWithPropagatedCovariance(a[0], a[1], a[2], a[3], a[4], a[5]),
  smoothCode: (a: Parameters<typeof s.smoothCode>) => s.smoothCode(a[0]),
  smoothIonoFreeCode: (a: Parameters<typeof s.smoothIonoFreeCode>) => s.smoothIonoFreeCode(a[0]),
  solvePppFixedWithSsr: (a: Parameters<typeof s.solvePppFixedWithSsr>) =>
    s.solvePppFixedWithSsr(a[0], a[1], a[2], a[3], a[4]),
  solvePppFloatWithSsr: (a: Parameters<typeof s.solvePppFloatWithSsr>) =>
    s.solvePppFloatWithSsr(a[0], a[1], a[2], a[3], a[4]),
  solveSppWithSsrExactEpoch: (a: Parameters<typeof s.solveSppWithSsrExactEpoch>) =>
    s.solveSppWithSsrExactEpoch(a[0], a[1], a[2], a[3]),
  solveVelocityLeastSquares: (a: Parameters<typeof s.solveVelocityLeastSquares>) =>
    s.solveVelocityLeastSquares(a[0], a[1]),
  splitPppFloatCycleSlipEpochs: (a: Parameters<typeof s.splitPppFloatCycleSlipEpochs>) =>
    s.splitPppFloatCycleSlipEpochs(a[0]),
  ssrCorrectedState: (a: Parameters<typeof s.ssrCorrectedState>) =>
    s.ssrCorrectedState(a[0], a[1], a[2], a[3]),
  ssrCorrectedStateExact: (a: Parameters<typeof s.ssrCorrectedStateExact>) =>
    s.ssrCorrectedStateExact(a[0], a[1], a[2], a[3], a[4]),
  temeToGcrsWithTables: (a: Parameters<typeof s.temeToGcrsWithTables>) =>
    s.temeToGcrsWithTables(a[0], a[1], a[2], a[3]),
  validateSp3MergeOptions: () => s.validateSp3MergeOptions(),
};

export function namedInputs(product: s.Sp3) {
  const limit = { minSemiMajorAxisM: 2.6e7, maxEccentricity: 0.03 };
  product.checkContinuity(undefined, undefined, undefined, {
    systems: new Map([
      ["G", limit],
      ["R", null],
    ]),
    satellites: new Set([
      ["G02", limit],
      ["G03", undefined],
    ] as const),
  });
  using options = new s.NormalizedQrOptions({
    forceParameterScales: new Set([
      ["srp.cr", 0.5],
      ["drag.cd", null],
    ] as const),
  });
  using clock = new s.PppSatelliteClockCorrections(
    new Map([
      ["G01", [[0, 0.25]]],
      ["G02", undefined],
    ] as const),
  );
  const scales: Record<string, number> = options.forceParameterScales;
  const rows: Record<string, Array<[number, number]>> = clock.series;
  return { scales, rows };
}
