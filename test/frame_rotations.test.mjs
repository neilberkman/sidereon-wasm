// Frame conversions with polar motion and at any epoch, and the places of the Sun and Moon.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import * as s from "../pkg-node/sidereon.js";

const US = BigInt(Date.UTC(2025, 5, 25, 9)) * 1000n;
const FAR = BigInt(Date.UTC(2100, 0, 1)) * 1000n;
const EPOCHS = BigInt64Array.of(US, US + 86_400_000_000n);
const FAR_EPOCHS = BigInt64Array.of(US, FAR);
const POSITION = Float64Array.of(7000, -1200, 3400, -6500, 2300, 1500);
const VELOCITY = Float64Array.of(1, 7, 0.5, 2, -6, 3);
const POLE = { xpArcsec: 0.1, ypArcsec: 0.4 };
const STATION = { latitudeDeg: 47, longitudeDeg: 8, altitudeKm: 0.4 };
const SITE = [47, 8, 0.4];
const instant = s.Instant.fromUnixMicros(US);
const scales = instant.timeScales();
const spk = new s.Spk(
  readFileSync(new URL("./fixtures/almanac/almanac_de421.spk", import.meta.url)),
);

const near = (left, right, tolerance) => {
  assert.equal(left.length, right.length);
  left.forEach((value, i) => {
    assert.ok(Math.abs(value - right[i]) <= tolerance, `${i}: ${value} ${right[i]}`);
  });
};
const multiply = (matrix, [x, y, z]) =>
  [0, 3, 6].map((row) => matrix[row] * x + matrix[row + 1] * y + matrix[row + 2] * z);
const first = (values) => values.slice(0, 3);

test("GCRS and TEME states are inverse", () => {
  const gcrs = s.temeToGcrs(POSITION, VELOCITY, EPOCHS);
  const teme = s.gcrsToTeme(gcrs.positionKm, gcrs.velocityKmS, EPOCHS);
  near(teme.positionKm, POSITION, 1e-9);
  near(teme.velocityKmS, VELOCITY, 1e-12);
  assert.throws(() => s.gcrsToTeme(POSITION, first(VELOCITY), EPOCHS));

  const one = scales.gcrsToTeme(first(gcrs.positionKm), first(gcrs.velocityKmS));
  assert.deepEqual(one.positionKm, first(teme.positionKm));
  const tables = s.TimeTables.embedded();
  const stated = s.gcrsToTemeWithTables(gcrs.positionKm, gcrs.velocityKmS, EPOCHS, tables);
  assert.equal(stated.ut1Degraded, null);
  assert.deepEqual(stated.value.positionKm, teme.positionKm);
});

test("polar motion of the caller", () => {
  const plain = s.gcrsToItrs(POSITION, EPOCHS);
  const turned = s.gcrsToItrs(POSITION, EPOCHS, undefined, POLE);
  const moved = Math.max(...turned.map((value, i) => Math.abs(value - plain[i])));
  assert.ok(moved > 1e-4 && moved < 0.05, String(moved));
  const each = s.gcrsToItrs(POSITION, EPOCHS, false, [{ xpArcsec: 0, ypArcsec: 0 }, POLE]);
  near(first(each), first(plain), 1e-11);
  assert.deepEqual(each.slice(3), turned.slice(3));
  near(s.itrsToGcrs(turned, EPOCHS, POLE), POSITION, 1e-9);

  const tables = s.TimeTables.embedded();
  for (const { value, ut1Degraded } of [
    s.gcrsToItrsWithValidity(POSITION, EPOCHS, false, "strict", POLE),
    s.gcrsToItrsWithTables(POSITION, EPOCHS, tables, false, "strict", POLE),
  ]) {
    assert.equal(ut1Degraded, null);
    assert.deepEqual(value, turned);
  }
  const back = s.itrsToGcrs(turned, EPOCHS, POLE);
  assert.deepEqual(s.itrsToGcrsWithValidity(turned, EPOCHS, "strict", POLE).value, back);
  assert.deepEqual(s.itrsToGcrsWithTables(turned, EPOCHS, tables, "strict", POLE).value, back);
  assert.deepEqual(scales.gcrsToItrs(first(POSITION), false, POLE), first(turned));
  assert.deepEqual(scales.itrsToGcrs(first(turned), POLE), first(back));

  assert.throws(() => s.gcrsToItrs(POSITION, EPOCHS, false, [POLE]), /polarMotion/);
  assert.throws(() => s.itrsToGcrs(POSITION, EPOCHS, 0.1), TypeError);
  assert.throws(() => s.itrsToGcrs(POSITION, EPOCHS, { xpArcsec: 0.1 }), TypeError);
  assert.throws(() => s.itrsToGcrs(POSITION, EPOCHS, { ...POLE, zp: 1 }), TypeError);
});

test("matrices of an epoch", () => {
  for (const matrix of [
    scales.gcrsToItrsMatrix(),
    scales.itrsToGcrsMatrix(POLE),
    scales.meanOfDateToItrsMatrix(POLE),
    scales.gcrsToTrueOfDateMatrix(),
  ]) {
    const rows = [0, 3, 6].map((row) => matrix.slice(row, row + 3));
    near(
      rows.flatMap((row) => multiply(matrix, row)),
      [1, 0, 0, 0, 1, 0, 0, 0, 1],
      1e-14,
    );
  }
  const forward = scales.gcrsToItrsMatrix(POLE);
  const back = scales.itrsToGcrsMatrix(POLE);
  forward.forEach((value, i) => assert.equal(value, back[(i % 3) * 3 + Math.floor(i / 3)]));
  near(multiply(forward, POSITION), scales.gcrsToItrs(first(POSITION), false, POLE), 1e-8);
  const mean = multiply(s.gcrsToMeanOfDateMatrix(instant), POSITION);
  near(multiply(scales.meanOfDateToItrsMatrix(), mean), scales.gcrsToItrs(first(POSITION)), 1e-8);
});

test("look angles from positions", () => {
  const fromItrs = s.itrsToTopocentric(scales.gcrsToItrs(first(POSITION)), ...SITE);
  near(scales.gcrsToTopocentric(first(POSITION), ...SITE), fromItrs, 1e-8);
  const [azimuth, elevation, range] = fromItrs;
  assert.ok(azimuth >= 0 && azimuth < 360 && Math.abs(elevation) <= 90 && range > 0);
  assert.throws(() => s.itrsToTopocentric(first(POSITION), 91, 8, 0.4));
});

test("the Sun and the Moon at one epoch and with polar motion", () => {
  const eci = s.sunMoonEci(EPOCHS);
  const ecef = s.sunMoonEcef(EPOCHS);
  for (const epoch of [US, instant, scales]) {
    assert.deepEqual(s.sunMoonEciAt(epoch).sun, first(eci.sun));
    assert.deepEqual(s.sunMoonEcefAt(epoch).moon, first(ecef.moon));
    assert.deepEqual(s.sunMoonGcrsAt(epoch).sun, s.sunMoonGcrsAt(US).sun);
  }
  assert.deepEqual([s.sunMoonEciAt(US).frame, s.sunMoonEcefAt(US).frame], ["eci", "ecef"]);
  const turned = s.sunMoonEcef(EPOCHS, POLE);
  assert.notDeepEqual(turned.moon, ecef.moon);
  assert.deepEqual(s.sunMoonEcefAt(US, POLE).moon, first(turned.moon));
  assert.deepEqual(s.sunMoonEcefWithValidity(EPOCHS, "strict", POLE).value.moon, turned.moon);

  assert.throws(() => s.sunMoonEcef(FAR_EPOCHS));
  assert.throws(() => s.sunMoonEcefWithValidity(FAR_EPOCHS));
  const late = s.sunMoonEcefWithValidity(FAR_EPOCHS, "permissive");
  assert.equal(late.ut1Degraded, "afterCoverage");
  assert.deepEqual(first(late.value.sun), first(ecef.sun));
  const usable = s.Instant.fromUnixMicros(FAR).timeScales().withUt1Validity("permissive");
  assert.deepEqual(s.sunMoonEcefAt(usable.value).sun, late.value.sun.slice(3));
  for (const refused of [
    1.5,
    null,
    "2020",
    {},
    s.ClockInstant.fromSplitJulianDate(s.TimeScale.Utc, 2459025, 0),
  ])
    assert.throws(() => s.sunMoonEciAt(refused), /epoch must be/);
});

test("observations take time scales and a rule for UT1", () => {
  const seen = s.observe(STATION, US, "sun");
  const options = { refraction: { pressureMbar: 1010, temperatureC: 10 } };
  const target = [Float64Array.of(1.5e8, 2e7, 1e7), Float64Array.of(1, 2, 3)];
  const mars = s.observeSpkBody(STATION, US, spk, 4);
  const state = s.observeBarycentricState(STATION, US, spk, ...target);
  for (const epoch of [instant, scales]) {
    assert.deepEqual(s.observe(STATION, epoch, "sun"), seen);
    assert.deepEqual(s.observeSpkBody(STATION, epoch, spk, 4), mars);
    assert.deepEqual(s.observeBarycentricState(STATION, epoch, spk, ...target), state);
  }
  const refracted = s.observeSpkBody(STATION, US, spk, 4, options);
  assert.notEqual(refracted.horizontal.elevationDeg, mars.horizontal.elevationDeg);
  assert.deepEqual(
    s.observeSpkBodyWithValidity(STATION, US, spk, 4, "strict", options).value,
    refracted,
  );
  const stated = s.observeBarycentricStateWithValidity(STATION, US, spk, ...target, "strict", {
    deflection: true,
  });
  assert.equal(stated.ut1Degraded, null);
  assert.throws(() => s.observe(STATION, FAR, "sun"));
  assert.equal(
    s.observeWithValidity(STATION, FAR, "sun", null, "permissive").ut1Degraded,
    "afterCoverage",
  );
});

test("apparent places and ecliptic coordinates", () => {
  const [SUN, MOON] = [10, 301];
  const place = s.topocentricApparent(MOON, ...SITE, US);
  const { apparent, horizontal, hourAngleDeg, ecliptic } = s.observe(STATION, US, "moon");
  near(
    [place.rightAscensionDeg, place.declinationDeg, place.altitudeDeg, place.hourAngleDeg],
    [
      ...[apparent.rightAscensionDeg, apparent.declinationDeg, horizontal.elevationDeg],
      hourAngleDeg > 180 ? hourAngleDeg - 360 : hourAngleDeg,
    ],
    1e-9,
  );
  const position = s.apparentGeocentric(SUN, scales);
  assert.ok(Math.abs(Math.hypot(...position) / 1.52e11 - 1) < 0.01);
  const sun = s.geocentricEcliptic(position, US);
  const moon = s.geocentricEcliptic(s.apparentGeocentric(MOON, US), US);
  near([sun.latitudeDeg], [0], 1e-2);
  near([s.moonPhaseDeg(US)], [(moon.longitudeDeg - sun.longitudeDeg + 360) % 360], 1e-9);
  assert.ok(Math.abs(moon.longitudeDeg - ecliptic.longitudeDeg) < 2);

  near(s.apparentGeocentricSpk(spk, SUN, US), position, 1e8);
  assert.throws(() => s.apparentGeocentric(4, US));
  assert.equal(s.apparentGeocentricSpk(spk, 4, instant).length, 3);
  const mars = s.topocentricApparentSpk(spk, 4, ...SITE, US);
  near([mars.altitudeDeg], [s.observeSpkBody(STATION, US, spk, 4).horizontal.elevationDeg], 1e-9);
  near([s.moonPhaseDegSpk(spk, US)], [s.moonPhaseDeg(US)], 0.1);
});

test("sunrise and sunset", () => {
  const day = [US, US + 86_400_000_000n];
  const crossings = s.findSunElevationCrossings(...SITE, ...day);
  assert.deepEqual(crossings.map(({ kind }) => kind).toSorted(), ["rising", "setting"]);
  for (const { timeUnixUs, elevationDeg } of crossings) {
    near([elevationDeg], [-0.833], 5e-3);
    near([s.sunElevationDeg(...SITE, timeUnixUs)], [elevationDeg], 1e-12);
  }
  assert.equal(s.sunElevationDeg(...SITE, US), s.sunAzEl(...SITE, US).elevationDeg);
  const twilight = s.findSunElevationCrossings(...SITE, ...day, { elevationThresholdDeg: -6 });
  const time = (list, name) => list.find(({ kind }) => kind === name).timeUnixUs;
  assert.ok(time(twilight, "setting") > time(crossings, "setting"));
  const stated = s.findSunElevationCrossingsWithValidity(...SITE, ...day, null, "strict");
  assert.equal(stated.ut1Degraded, null);
  assert.equal(stated.value.length, 2);
  const far = [FAR, FAR + 86_400_000_000n];
  assert.throws(() => s.findSunElevationCrossings(...SITE, ...far));
  const late = s.findSunElevationCrossingsWithValidity(...SITE, ...far, null, "permissive");
  assert.equal(late.ut1Degraded, "afterCoverage");
  assert.throws(() => s.findSunElevationCrossings(...SITE, ...day, { step: 1 }), TypeError);
});

test("the eclipse status with an Earth figure", () => {
  const sun = Float64Array.of(1.496e8, 0, 0);
  for (const model of [s.EarthShadowModel.Spherical, s.EarthShadowModel.Wgs84Oblate]) {
    assert.equal(s.statusWithModel(Float64Array.of(-7000, 0, 0), sun, model), "umbra");
    assert.equal(s.statusWithModel(Float64Array.of(7000, 0, 0), sun, model), "sunlit");
  }
});

test("one segment of a kernel by itself", () => {
  const bytes = readFileSync(new URL("./fixtures/almanac/almanac_de421.spk", import.meta.url));
  for (const segment of spk.segments) {
    const { target, center } = segment;
    const et = (segment.startEt + segment.stopEt) / 2;
    const state = s.spkSegmentState(bytes, segment, et);
    const through = spk.state(target, center, et);
    assert.deepEqual([state.target, state.center, state.frame], [target, center, segment.frame]);
    assert.deepEqual(state.positionKm, through.positionKm);
    assert.deepEqual(state.velocityKmS, through.velocityKmS);
  }
  const [segment] = spk.segments;
  assert.throws(() => s.spkSegmentState(bytes, segment, segment.stopEt + 1e9), Error);
  assert.throws(() => s.spkSegmentState(bytes, segment, NaN), RangeError);
  assert.throws(() => s.spkSegmentState(new Uint8Array(3), segment, segment.startEt), Error);
});
