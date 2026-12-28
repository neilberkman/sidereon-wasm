// Visibility, geometry, predictions, states and samples over every kind of ephemeris source.

import assert from "node:assert/strict";
import { test } from "node:test";

import * as s from "../pkg-node/sidereon.js";
import { fixture } from "./helpers.mjs";

const C_M_S = 299792458;
const nav = s.parseRinexNav(fixture("nav/ESBC00DNK_R_20201770000_01D_MN.rnx"));
const sp3 = s.loadSp3(fixture("sp3/COD0MGXFIN_20201770000_01D_05M_ORB.SP3"));

const station = Float64Array.of(3582105, 532590, 5232755);
/** 2020-06-25 02:00 in GPS time. */
const T = 646315200 + 7200;
const SATELLITES = ["G05", "G07", "G08", "G13", "G28", "G30"];

const handle = sp3.asEphemerisSource();
const stateOfSp3 = (satellite, tJ2000S) => {
  const state = handle.positionOptionalClockSelectedAtJ2000S(satellite, tJ2000S, tJ2000S)?.value;
  return state ? { positionEcefM: state.positionEcefM, clockS: state.clockS ?? null } : null;
};
const distance = (a, b) => Math.hypot(...Array.from(a, (value, axis) => value - b[axis]));
const near = (a, b, tolerance) =>
  assert.ok(Math.abs(a - b) <= tolerance, `${a} is not ${b} within ${tolerance}`);
const tokens = (rows) => rows.map((row) => row.satellite);

test("visibility, passes and dilution of precision take every source", () => {
  using function_ = new s.EphemerisFunctionSource(stateOfSp3);
  using interpolant = s.PreciseEphemerisInterpolant.fromSp3(sp3);
  const options = { satellites: SATELLITES, elevationMaskDeg: 0 };
  const expected = tokens(s.gnssVisible(sp3, station, T, options));
  assert.ok(expected.length >= 4);
  using direct = s.gnssDopAtEpoch(sp3, station, T, options);
  const counts = s.gnssVisibilitySeries(sp3, station, T, T + 1800, 900, options);
  const passes = s.gnssPasses(sp3, station, T, T + 1800, 900, options);
  assert.equal(counts.length, 3);
  for (const source of [handle, interpolant, nav, function_]) {
    assert.deepEqual(tokens(s.gnssVisible(source, station, T, options)), expected);
    using dop = s.gnssDopAtEpoch(source, station, T, options);
    assert.deepEqual(dop.satellites, direct.satellites);
    near(dop.pdop, direct.pdop, 1e-4);
    using series = s.gnssDopSeries(source, station, Float64Array.of(T, T + 900), options);
    assert.equal(series.epochCount, 2);
    near(series.pdop[0], direct.pdop, 1e-4);
    const window = s.gnssDopSeriesWindow(source, station, T, T + 900, 900, options);
    assert.equal(window.length, 2);
    assert.deepEqual(
      s.gnssVisibilitySeries(source, station, T, T + 1800, 900, options).map((c) => c.nVisible),
      counts.map((count) => count.nVisible),
    );
    assert.deepEqual(
      tokens(s.gnssPasses(source, station, T, T + 1800, 900, options)),
      tokens(passes),
    );
  }
});

test("without satellites a source gives all it lists, and a function has none to give", () => {
  const every = tokens(s.gnssVisible(nav, station, T, { systems: ["G"] }));
  assert.ok(every.length > 4 && every.every((token) => token.startsWith("G")));
  assert.deepEqual(tokens(s.gnssVisible(nav, station, T, { satellites: every })), every);
  using source = new s.EphemerisFunctionSource(stateOfSp3);
  const window = [T, T + 900, 900];
  for (const call of [
    () => s.gnssVisible(source, station, T),
    () => s.gnssVisibilitySeries(source, station, ...window),
    () => s.gnssPasses(source, station, ...window),
    () => s.gnssDopAtEpoch(source, station, T),
    () => s.gnssDopSeries(source, station, Float64Array.of(T)),
    () => s.gnssDopSeriesWindow(source, station, ...window),
    () => s.sampleEphemeris(source, null, ...window),
  ]) {
    assert.throws(call, /satellites is required/);
  }
  assert.throws(() => s.gnssVisible(nav, station, T, { satellites: [] }), /satellites/);
  assert.throws(
    () => s.gnssVisible(nav, station, T, { satellites: ["G05"], systems: ["E"] }),
    /systems/,
  );
});

test("an exception of the function ends a search and is thrown as it is", () => {
  const failure = new Error("no states today");
  using source = new s.EphemerisFunctionSource(() => {
    throw failure;
  });
  const requests = [{ sat: "G05", receiverEcefM: station, tRxJ2000S: T }];
  for (const call of [
    () => s.gnssVisible(source, station, T, { satellites: SATELLITES }),
    () => s.gnssDopSeries(source, station, Float64Array.of(T), { satellites: SATELLITES }),
    () => s.observableStatesAtJ2000S(source, ["G05"], [T]),
    () => s.observableStatesAtSharedJ2000S(source, ["G05"], T),
    () => s.sampleEphemeris(source, ["G05"], T, T, 60),
    () => s.predictRanges(source, requests),
    () => s.predictRangesWithMedia(source, requests, { troposphere: true }),
    () => s.emissionMediaBatch(source, ["G05"], Float64Array.of(T), station),
    () => s.transmitTimeSatelliteState(source, "G05", station, T),
    () => s.pseudorangeTransmitState(source, "G05", station, T, 2.2e7),
  ]) {
    assert.throws(call, (thrown) => thrown === failure);
  }
});

test("states, samples and ranges of every source are those of its own methods", () => {
  const satellites = ["G05", "G07"];
  const epochs = [T, T + 60];
  assert.deepEqual(
    s.observableStatesAtJ2000S(sp3, satellites, epochs),
    sp3.observableStatesAtJ2000S(satellites, epochs),
  );
  assert.deepEqual(
    s.observableStatesAtSharedJ2000S(nav, satellites, T),
    nav.observableStatesAtSharedJ2000S(satellites, T),
  );
  assert.deepEqual(
    s.sampleEphemeris(sp3, satellites, T, T + 120, 60),
    s.sampleSp3Ephemeris(sp3, satellites, T, T + 120, 60),
  );
  const all = s.sampleEphemeris(sp3, null, T, T, 60);
  assert.deepEqual(
    all.map((row) => row.sat),
    sp3.satellites,
  );
  const requests = satellites.map((sat) => ({ sat, receiverEcefM: station, tRxJ2000S: T }));
  const ranges = s.predictRanges(sp3, requests);
  assert.deepEqual(ranges, sp3.predictRanges(requests));
  using source = new s.EphemerisFunctionSource(stateOfSp3);
  const own = s.predictRanges(source, requests);
  own.forEach((range, i) => near(range.geometricRangeM, ranges[i].geometricRangeM, 1e-6));
  const states = s.observableStatesAtSharedJ2000S(source, satellites, T);
  assert.deepEqual(states.statuses, ["valid", "valid"]);
  assert.throws(() => s.sampleEphemeris(sp3, [], T, T, 60), /satellites/);
  assert.throws(() => s.sampleEphemeris(sp3, satellites, T + 60, T, 60));
});

test("the media delays of ranges, of emissions and of a direction are the same", () => {
  const klobuchar = nav.ionoCorrections.gps;
  const ionosphere = { kind: "klobuchar", alpha: klobuchar.alpha, beta: klobuchar.beta };
  const options = { troposphere: true, ionosphere };
  const requests = [{ sat: "G05", receiverEcefM: station, tRxJ2000S: T }];
  const [range] = s.predictRangesWithMedia(nav, requests, options);
  const [plain] = s.predictRanges(nav, requests);
  assert.deepEqual(range.prediction, plain);
  assert.ok(range.media.troposphereM > 2 && range.media.ionosphereM > 1);
  near(range.rangeM, plain.geometricRangeM + range.media.totalM, 1e-6);

  using predicted = s.predictWithMedia(nav, "G05", station, T, options);
  assert.deepEqual(range.media, predicted.media);

  using receiver = s.itrfToGeodetic(new s.ItrfPositionM(...station));
  const direction = [
    (predicted.prediction.elevationDeg * Math.PI) / 180,
    (predicted.prediction.azimuthDeg * Math.PI) / 180,
  ];
  const media = s.observableMediaCorrections(receiver, ...direction, T, options);
  near(media.troposphereM, range.media.troposphereM, 1e-6);
  near(media.ionosphereM, range.media.ionosphereM, 1e-6);
  const l5 = s.observableMediaCorrections(receiver, ...direction, T, {
    ionosphere,
    carrierHz: 1176.45e6,
  });
  near(l5.ionosphereM, media.ionosphereM * (1575.42 / 1176.45) ** 2, 1e-9);
  assert.equal(l5.troposphereM, 0);
  assert.deepEqual(s.observableMediaCorrections(receiver, ...direction, T), {
    troposphereM: 0,
    ionosphereM: 0,
    totalM: 0,
  });
  assert.throws(
    () => s.observableMediaCorrections(receiver, ...direction, T, { carrierHz: 1.2e9 }),
    /carrierHz/,
  );

  const emission = Float64Array.of(plain.transmitTimeJ2000S);
  using batch = s.emissionMediaBatch(sp3, ["G05"], emission, station, options);
  using own = sp3.emissionMediaBatch(["G05"], emission, station, options);
  assert.deepEqual(batch.positionEcefM, own.positionEcefM);
  assert.deepEqual(batch.ionosphereSlantDelayM, own.ionosphereSlantDelayM);
  using broadcast = s.emissionMediaBatch(nav, ["G05"], emission, station, options);
  assert.deepEqual(broadcast.statusLabels, ["valid"]);
  near(broadcast.troposphereDelayM[0], range.media.troposphereM, 1e-3);
});

test("the state at the emission comes from the geometry or from a pseudorange", () => {
  const state = s.transmitTimeSatelliteState(nav, "G05", station, T);
  const [range] = s.predictRanges(nav, [{ sat: "G05", receiverEcefM: station, tRxJ2000S: T }]);
  assert.equal(state.transmitTimeJ2000S, range.transmitTimeJ2000S);
  assert.equal(state.geometricRangeM, range.geometricRangeM);
  assert.deepEqual(state.positionEcefM, range.satPosEcefM);
  near(state.geometricRangeM, state.signalFlightTimeS * C_M_S, 1e-3);
  const turned = s.sagnacRotateEcefM(
    Float64Array.from(state.transmitPositionEcefM),
    state.signalFlightTimeS,
  );
  assert.ok(distance(turned, state.positionEcefM) < 1e-6);
  const fixed = s.transmitTimeSatelliteState(nav, "G05", station, T, { sagnac: false });
  assert.deepEqual(fixed.positionEcefM, fixed.transmitPositionEcefM);

  // The receiver clock is 1 ms ahead: only the pseudorange tells the emission.
  const receiverClockS = 1e-3;
  const pseudorangeM = state.geometricRangeM + C_M_S * (receiverClockS - state.clockS);
  const measured = s.pseudorangeTransmitState(
    nav,
    "G05",
    station,
    T + receiverClockS,
    pseudorangeM,
  );
  near(measured.transmitTimeJ2000S, state.transmitTimeJ2000S, 2e-7);
  assert.ok(distance(measured.transmitPositionEcefM, state.transmitPositionEcefM) < 1e-3);
  near(measured.geometricRangeM, state.geometricRangeM, 1e-2);
  near(
    measured.geometricRangeM,
    s.sagnacRangeFirstOrderM(Float64Array.from(measured.positionEcefM), station),
    1e-9,
  );
  const straight = s.pseudorangeTransmitState(nav, "G05", station, T, pseudorangeM, {
    sagnac: false,
  });
  near(straight.geometricRangeM, distance(straight.positionEcefM, station), 1e-6);
  assert.throws(() => s.pseudorangeTransmitState(nav, "G05", station, T, 0));
  assert.throws(
    () => s.pseudorangeTransmitState(nav, "G05", station, T, 2.2e7, { lightTime: true }),
    /lightTime/,
  );
  assert.throws(
    () => s.transmitTimeSatelliteState(nav, "G05", station, T, { carrierHz: 1 }),
    /carrierHz/,
  );
});

test("the rotation of the Earth turns a position and lengthens a range", () => {
  const position = Float64Array.of(2e7, 1e7, 1.5e7);
  assert.deepEqual(s.sagnacRotateEcefM(position, 0), position);
  const rate = 7.2921151467e-5;
  const turned = s.sagnacRotateEcefM(position, 0.07);
  const angle = rate * 0.07;
  near(turned[0], position[0] * Math.cos(angle) + position[1] * Math.sin(angle), 1e-8);
  near(turned[1], position[1] * Math.cos(angle) - position[0] * Math.sin(angle), 1e-8);
  assert.deepEqual(s.sagnacRotateEcefM(position, 0.07, rate), turned);
  const term = (rate * (position[0] * station[1] - position[1] * station[0])) / C_M_S;
  near(s.sagnacRangeFirstOrderM(position, station), distance(position, station) + term, 1e-7);
  near(s.sagnacRangeFirstOrderM(position, station, 0), distance(position, station), 1e-7);
  assert.throws(() => s.sagnacRotateEcefM(position, NaN), { name: "RangeError" });
});

test("a geometry gives its accuracy without a solve", () => {
  using receiver = new s.Wgs84Geodetic(0.6, -1.2, 100);
  const directions = [
    [0, 80],
    [20, 15],
    [110, 25],
    [200, 35],
    [290, 45],
  ];
  const los = Float64Array.from(
    directions.flatMap(([azimuth, elevation]) =>
      Array.from(s.lineOfSightFromAzElDeg(azimuth, elevation, receiver)),
    ),
  );
  const weights = Float64Array.of(1, 0.5, 0.7, 0.8, 0.9);
  using dop = s.gnssDop(los, weights, receiver);
  const cofactor = s.geometryCofactor(los, receiver, weights);
  const trace = (matrix) => matrix.reduce((sum, row, i) => sum + row[i], 0);
  near(Math.sqrt(trace(cofactor.state)), dop.gdop, 1e-12);
  near(Math.sqrt(trace(cofactor.positionEcef)), dop.pdop, 1e-12);
  near(Math.sqrt(cofactor.positionEnu[2][2]), dop.vdop, 1e-12);
  using radialDop = s.dopWithConvention(los, weights, receiver, "geocentricRadial");
  const radial = s.geometryCofactor(los, receiver, weights, "geocentricRadial");
  near(Math.sqrt(radial.positionEnu[2][2]), radialDop.vdop, 1e-12);

  const sigmaM = 3;
  const covariance = s.positionCovarianceFromGeometry(los, receiver, sigmaM ** 2, weights);
  near(covariance.enuM2[2][2], sigmaM ** 2 * dop.vdop ** 2, 1e-9);
  const rotated = s.rotateCovarianceEcefToEnuM2(
    Float64Array.from(covariance.ecefM2.flat()),
    receiver,
  );
  covariance.enuM2.flat().forEach((value, i) => near(rotated[i], value, 1e-9));

  const ellipse = s.errorEllipseFromGeometry(los, receiver, sigmaM ** 2, 0.95, weights);
  const horizontal = covariance.enuM2.slice(0, 2).flatMap((row) => row.slice(0, 2));
  using expected = s.errorEllipse2(Float64Array.from(horizontal), 0.95);
  near(ellipse.semiMajorM, expected.semiMajor, 1e-9);
  near(ellipse.semiMinorM, expected.semiMinor, 1e-9);
  near(ellipse.chiSquareScale, -2 * Math.log(0.05), 1e-12);

  const rows = directions.map((_, i) => [...los.slice(3 * i, 3 * i + 3).map((x) => -x), 1]);
  const design = s.geometryCofactorFromDesignRows(rows, 3, s.ecefToEnuRotation(0.6, -1.2), weights);
  design.positionRotated
    .flat()
    .forEach((value, i) => near(value, cofactor.positionEnu.flat()[i], 1e-9));
  const flat = s.geometryCofactorFromDesignRows(
    rows.map((row) => [row[0], row[1], row[3]]),
    2,
    Float64Array.of(1, 0, 0, 0, 1, 0, 0, 0, 1),
  );
  assert.equal(flat.state.length, 3);
  assert.equal(flat.position[2][2], 0);
  assert.throws(() => s.geometryCofactor(los.slice(0, 9), receiver), { name: "TypeError" });
  assert.throws(() => s.geometryCofactor(los, receiver, null, "up"), /convention/);
});

test("code minus carrier is the pseudorange less the phase in metres", () => {
  const f = 1575.42e6;
  near(s.codeMinusCarrier(2.2e7, 1.1e8, f), 2.2e7 - s.phaseMeters(1.1e8, f), 1e-8);
  assert.throws(() => s.codeMinusCarrier(2.2e7, 1.1e8, 0));
});

test("a Doppler shift takes the time scales of the caller", () => {
  const state = [Float64Array.of(6778, 100, 200), Float64Array.of(-0.1, 7.5, 1)];
  const place = [40, -105, 1.6];
  const civil = [2024, 1, 2, 3, 4, 5.5];
  using direct = s.dopplerShift(...state, ...place, ...civil, 437e6);
  using scales = s.TimeScales.fromUtc(...civil);
  using shift = s.dopplerShiftAt(...state, ...place, scales, 437e6);
  assert.equal(shift.dopplerHz, direct.dopplerHz);
  assert.equal(shift.rangeRateKmS, direct.rangeRateKmS);
  assert.equal(shift.dopplerRatio, direct.dopplerRatio);
});
