import { test } from "node:test";
import assert from "node:assert/strict";

import {
  AttitudeMode,
  CircularElements,
  EarthShadowModel,
  EcksteinHechlerPropagator,
  EcksteinHechlerTerms,
  GnssAttitudeLaw,
  GnssBlock,
  OrbitAttitudeTrajectory,
  ZonalHarmonics,
  constellationSeasonsSerial,
  eclipseSeasons,
  gnssTurnLimits,
  gnssTurnSeasons,
  seasonGeometry,
  yawRateBetaLimitRad,
} from "@neilberkman/sidereon";
import { f64Bits, fixtureJson, hexToF64 } from "./helpers.mjs";

const goldens = fixtureJson("v460_goldens.json");

function eqBits(actual, expectedHex, label) {
  assert.equal(f64Bits(actual), BigInt(expectedHex), label);
}

function assertSpanMatches(actual, expected, label) {
  eqBits(actual.entryS, expected.entryS, `${label}.entryS`);
  eqBits(actual.exitS, expected.exitS, `${label}.exitS`);
  assert.equal(actual.entryInWindow, expected.entryInWindow, `${label}.entryInWindow`);
  assert.equal(actual.exitInWindow, expected.exitInWindow, `${label}.exitInWindow`);
  eqBits(actual.entryBetaRad, expected.entryBetaRad, `${label}.entryBetaRad`);
  eqBits(actual.exitBetaRad, expected.exitBetaRad, `${label}.exitBetaRad`);
  eqBits(actual.minAbsBetaRad, expected.minAbsBetaRad, `${label}.minAbsBetaRad`);
  eqBits(actual.minAbsBetaEpochS, expected.minAbsBetaEpochS, `${label}.minAbsBetaEpochS`);
  eqBits(actual.durationS, expected.durationS, `${label}.durationS`);
}

function assertPassMatches(actual, expected, label) {
  eqBits(actual.penumbraEntryS, expected.penumbraEntryS, `${label}.penumbraEntryS`);
  eqBits(actual.penumbraExitS, expected.penumbraExitS, `${label}.penumbraExitS`);
  if (expected.umbraEntryS === null) {
    assert.equal(actual.umbraEntryS, null, `${label}.umbraEntryS`);
    assert.equal(actual.umbraExitS, null, `${label}.umbraExitS`);
  } else {
    eqBits(actual.umbraEntryS, expected.umbraEntryS, `${label}.umbraEntryS`);
    eqBits(actual.umbraExitS, expected.umbraExitS, `${label}.umbraExitS`);
  }
  eqBits(actual.deepestS, expected.deepestS, `${label}.deepestS`);
  eqBits(actual.betaRad, expected.betaRad, `${label}.betaRad`);
  eqBits(actual.durationS, expected.durationS, `${label}.durationS`);
  eqBits(actual.umbraDurationS, expected.umbraDurationS, `${label}.umbraDurationS`);
}

function assertSeasonMatches(actual, expected, label) {
  assertSpanMatches(actual.span, expected.span, `${label}.span`);
  assert.equal(actual.passes.length, expected.passCount, `${label}.passes.length`);
  if (expected.firstPass !== null) {
    assertPassMatches(actual.passes[0], expected.firstPass, `${label}.passes[0]`);
  }
  if (expected.longestPass === null) {
    assert.equal(actual.longestPass, null, `${label}.longestPass`);
  } else {
    assertPassMatches(actual.longestPass, expected.longestPass, `${label}.longestPass`);
  }
}

function degToRad(deg) {
  return (deg * Math.PI) / 180;
}

// The reference has the spherical Earth and the mean elements of Orekit.
const sphere = EarthShadowModel.Spherical;
const orekitTerms = (epoch, elements, gravity) =>
  EcksteinHechlerPropagator.fromMeanElementsWithTerms(
    epoch,
    elements,
    gravity,
    EcksteinHechlerTerms.Orekit,
  );

test("a tagged eclipse limit reads its iterator only once", () => {
  using earth = ZonalHarmonics.earth();
  using elements = new CircularElements(26_560, 0, 0, degToRad(55), 0, 0);
  using prop = orekitTerms(0, elements, earth);
  using trajectory = OrbitAttitudeTrajectory.fromEcksteinHechler(prop);
  const seasons = (limit) => eclipseSeasons(trajectory, 0, 3600, { limit });
  const expected = seasons("umbra");
  for (const method of [null, undefined]) {
    let reads = 0;
    const limit = new Proxy(
      { kind: "umbra", [Symbol.iterator]: method },
      {
        get(target, key) {
          if (key === Symbol.iterator) reads++;
          return target[key];
        },
        has(target, key) {
          assert.notEqual(key, Symbol.iterator);
          return Reflect.has(target, key);
        },
      },
    );
    assert.deepEqual(seasons(limit), expected);
    assert.equal(reads, 1);
  }
});

test("eclipse_season geometry, limits, seasons, shadow passes, turns, and constellation match engine bit-for-bit", () => {
  const ref = goldens.eclipseSeason;
  const start = hexToF64(ref.startS);
  const end200d = hexToF64(ref.end200dS);

  eqBits(
    yawRateBetaLimitRad(degToRad(0.00836), degToRad(0.2)),
    ref.yawRateBetaLimitRad,
    "yawRateBetaLimitRad",
  );
  assert.throws(
    () => yawRateBetaLimitRad(-1.0, 0.01),
    (err) => err.name === "SeasonError" && err.detail.kind === "INVALID_INPUT",
  );
  assert.throws(
    () => yawRateBetaLimitRad(0.001, 0.0),
    (err) => err.name === "SeasonError" && err.detail.kind === "INVALID_INPUT",
  );

  using earth = ZonalHarmonics.earth();
  using elems0 = new CircularElements(26_560.0, 0.0, 0.0, degToRad(55.0), 0.0, 0.0);
  using elems1 = new CircularElements(26_560.0, 0.0, 0.0, degToRad(55.0), degToRad(60.0), 0.0);
  using prop0 = orekitTerms(start, elems0, earth);
  using prop1 = orekitTerms(start, elems1, earth);
  using traj0 = OrbitAttitudeTrajectory.fromEcksteinHechler(prop0);
  using traj1 = OrbitAttitudeTrajectory.fromEcksteinHechler(prop1);

  using sample0 = traj0.sample(start);
  assert.notEqual(sample0, undefined);

  const geom = seasonGeometry(sample0, { earth: sphere });
  eqBits(geom.betaRad, ref.geometry.betaRad, "geom.betaRad");
  eqBits(geom.penumbraFunctionRad, ref.geometry.penumbraFunctionRad, "geom.penumbraFunctionRad");
  eqBits(geom.umbraFunctionRad, ref.geometry.umbraFunctionRad, "geom.umbraFunctionRad");
  eqBits(geom.penumbraClearanceRad, ref.geometry.penumbraClearanceRad, "geom.penumbraClearanceRad");
  eqBits(geom.umbraClearanceRad, ref.geometry.umbraClearanceRad, "geom.umbraClearanceRad");
  eqBits(geom.eccentricity, ref.geometry.eccentricity, "geom.eccentricity");
  eqBits(geom.periodS, ref.geometry.periodS, "geom.periodS");
  eqBits(geom.noonRateRadS, ref.geometry.noonRateRadS, "geom.noonRateRadS");
  eqBits(geom.midnightRateRadS, ref.geometry.midnightRateRadS, "geom.midnightRateRadS");

  const geomOblate = seasonGeometry(sample0, {
    earth: EarthShadowModel.Wgs84Oblate,
  });
  assert.throws(
    () => seasonGeometry(sample0, { earth: sphere, shadowPasses: false }),
    (err) => err.name === "SeasonError" && err.detail.field === "shadow_passes",
  );
  eqBits(
    geomOblate.penumbraClearanceRad,
    ref.geometry.oblatePenumbraClearanceRad,
    "geomOblate.penumbraClearanceRad",
  );

  const seasons200d = eclipseSeasons(traj0, start, end200d, { earth: sphere, shadowPasses: false });
  assert.equal(seasons200d.length, ref.seasons200dCount);
  assertSeasonMatches(seasons200d[0], ref.seasons200dFirst, "seasons200d[0]");

  // The oblate Earth is the default.
  const bare = eclipseSeasons(traj0, start, end200d);
  for (const options of [{}, { earth: null }, { earth: EarthShadowModel.Wgs84Oblate }]) {
    assert.deepEqual(eclipseSeasons(traj0, start, end200d, options), bare);
  }
  assert.notDeepEqual(eclipseSeasons(traj0, start, end200d, { earth: sphere }), bare);

  const umbra200d = eclipseSeasons(traj0, start, end200d, {
    limit: "umbra",
    earth: sphere,
    shadowPasses: false,
  });
  assertSeasonMatches(umbra200d[0], ref.umbra200dFirst, "umbra200d[0]");

  const beta200d = eclipseSeasons(traj0, start, end200d, {
    limit: { kind: "beta", limitRad: degToRad(10.0) },
    earth: sphere,
    shadowPasses: false,
  });
  assertSeasonMatches(beta200d[0], ref.beta200dFirst, "beta200d[0]");

  const seasonsPasses = eclipseSeasons(
    traj0,
    hexToF64(ref.passesWindow.startS),
    hexToF64(ref.passesWindow.endS),
    { earth: sphere },
  );
  assert.equal(seasonsPasses.length, 1);
  assertSeasonMatches(seasonsPasses[0], ref.passesWindow.season, "seasonsPasses[0]");

  using blockIif = GnssBlock.GPS_IIF();
  using blockIii = GnssBlock.GPS_III();
  using blockBds2 = GnssBlock.BEIDOU2_MEO();
  using lawIif = GnssAttitudeLaw.forBlock(blockIif);
  using lawIii = GnssAttitudeLaw.forBlock(blockIii);
  using lawBds2 = GnssAttitudeLaw.forBlock(blockBds2);

  const limitsIif = gnssTurnLimits(lawIif);
  assert.equal(limitsIif.noon.mode, AttitudeMode.NoonTurn);
  assert.equal(limitsIif.noon.limit.kind, ref.limitsIifNoon.kind);
  eqBits(limitsIif.noon.limit.yawRateRadS, ref.limitsIifNoon.yawRateRadS, "limitsIif.noon");
  assert.equal(limitsIif.midnight.mode, AttitudeMode.Shadow);
  assert.equal(limitsIif.midnight.limit.kind, ref.limitsIifMidnight.kind);
  eqBits(limitsIif.midnight.limit.limitRad, ref.limitsIifMidnight.limitRad, "limitsIif.midnight");

  const limitsBds2 = gnssTurnLimits(lawBds2);
  assert.equal(limitsBds2.lowBeta.mode, AttitudeMode.OrbitNormal);
  assert.equal(limitsBds2.lowBeta.limit.kind, "hysteresis");
  eqBits(limitsBds2.lowBeta.limit.enterRad, ref.limitsBds2LowBeta.enterRad, "bds2.enterRad");
  eqBits(limitsBds2.lowBeta.limit.exitRad, ref.limitsBds2LowBeta.exitRad, "bds2.exitRad");

  const turnsIif = gnssTurnSeasons(lawIif, traj0, start, end200d);
  for (const [field, options] of [
    ["limit", { limit: "umbra" }],
    ["earth", { earth: sphere }],
    ["shadow_passes", { shadowPasses: false }],
  ]) {
    assert.throws(
      () => gnssTurnSeasons(lawIif, traj0, start, end200d, options),
      (err) => err.name === "SeasonError" && err.detail.field === field,
    );
  }
  assert.equal(turnsIif.noon.length, ref.turnsIif.noonCount);
  assert.equal(turnsIif.midnight.length, ref.turnsIif.midnightCount);
  assertSpanMatches(turnsIif.noon[0].span, ref.turnsIif.noonFirst, "turnsIif.noon[0]");
  assertSpanMatches(turnsIif.midnight[0].span, ref.turnsIif.midnightFirst, "turnsIif.midnight[0]");

  const turnsBds2 = gnssTurnSeasons(lawBds2, traj0, start, end200d, {});
  assert.equal(turnsBds2.lowBeta.length, ref.turnsBds2.lowBetaCount);
  assertSpanMatches(turnsBds2.lowBeta[0].span, ref.turnsBds2.lowBetaFirst, "turnsBds2.lowBeta[0]");

  // Test constellationSeasonsSerial with an explicit array AND with a factory callback;
  // handles must remain live across both calls.
  const laws = [lawIif, lawIii, null];
  const trajs = [traj0, traj1, traj0];
  const byArray = constellationSeasonsSerial(laws, trajs, start, end200d, {
    earth: sphere,
    shadowPasses: false,
  });
  const byFactory = constellationSeasonsSerial(laws, (i) => trajs[i], start, end200d, {
    earth: sphere,
    shadowPasses: false,
  });
  assert.deepEqual(byArray, byFactory);
  assert.equal(byArray.length, 3);
  assert.equal(byArray[0].ok, true);
  assert.equal(byArray[1].ok, true);
  assert.equal(byArray[2].ok, true);
  assertSpanMatches(
    byArray[1].seasons.turns.noon[0].span,
    ref.constellationSat1NoonFirst,
    "constellation[1].noon[0]",
  );
  assert.equal(byArray[2].seasons.eclipse.length, ref.constellationSat2EclipseCount);
  assert.equal(
    byArray[2].seasons.turns.noon.length === 0 &&
      byArray[2].seasons.turns.midnight.length === 0 &&
      byArray[2].seasons.turns.lowBeta.length === 0,
    ref.constellationSat2TurnsEmpty,
  );

  // Invalid window fails with SeasonError.
  assert.throws(
    () => eclipseSeasons(traj0, end200d, start),
    (err) => err.name === "SeasonError" && err.detail.kind === "INVALID_INPUT",
  );

  // Of the constellation too, for the whole call, with and without satellites.
  assert.deepEqual(constellationSeasonsSerial([], [], start, start), []);
  for (const n of [0, 3]) {
    assert.throws(
      () => constellationSeasonsSerial(laws.slice(0, n), trajs.slice(0, n), end200d, start),
      (err) => {
        assert.equal(err.name, "SeasonError");
        assert.deepEqual([err.detail.kind, err.detail.field], ["INVALID_INPUT", "end_s"]);
        return true;
      },
    );
  }
});
