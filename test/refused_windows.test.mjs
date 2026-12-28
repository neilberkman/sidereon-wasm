// Searches and sampled series refuse a window that ends before it starts and take
// equal ends as one instant. A pass search says when SGP4 refuses the elements.
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  AlmanacTimeScale,
  CircularElements,
  Constellation,
  EcksteinHechlerPropagator,
  GroundStation,
  OrbitAttitudeTrajectory,
  Tle,
  ZonalHarmonics,
  eclipseSeasons,
  findExactPasses,
  findExactPassesBatch,
  findMoonElevationCrossings,
  findMoonTransits,
  gnssDopSeriesWindow,
  gnssPasses,
  gnssVisibilitySeries,
  loadSp3,
  lunarSolarEclipses,
  lunarSolarEclipsesJd,
  meridianTransits,
  moonPhases,
  sampleSp3Ephemeris,
  seasons,
} from "../pkg-node/sidereon.js";
import { fixture } from "./helpers.mjs";

const DAY_US = 86_400_000_000n;
const DAY_S = 86_400;

test("searches for the Sun, the Moon and the seasons refuse a reversed window", () => {
  const start = BigInt(Date.UTC(2024, 2, 1)) * 1000n;
  const place = { latitudeDeg: 51.5, longitudeDeg: 0, altitudeKm: 0 };
  const searches = {
    findMoonElevationCrossings: (end) => findMoonElevationCrossings(51.5, 0, 0, start, end),
    findMoonTransits: (end) => findMoonTransits(51.5, 0, 0, start, end, 300, 1),
    meridianTransits: (end) => meridianTransits("sun", place, start, end, 300, 1),
    moonPhases: (end) => moonPhases(start, end, 3600, 1),
    seasons: (end) => seasons(start, end, 3600, 1),
    lunarSolarEclipses: (end) => lunarSolarEclipses(start, end, 3600, 1),
  };
  for (const [name, search] of Object.entries(searches)) {
    // Forty days hold events of every kind.
    assert.ok(search(start + 40n * DAY_US).length > 0, name);
    assert.deepEqual(search(start), [], `${name}: equal ends`);
    assert.throws(() => search(start - 1n), /end/, `${name}: reversed`);
  }
});

test("an eclipse search over one instant finds none, also at the maximum of an eclipse", () => {
  const start = { jdWhole: 2_460_370.5, fraction: 0 };
  const search = (from, to) => lunarSolarEclipsesJd(AlmanacTimeScale.Tt, from, to, 3600, 1);
  const found = search(start, { ...start, jdWhole: start.jdWhole + 40 });
  assert.ok(found.length > 0);
  for (const { timeMaximum: time } of found) assert.deepEqual(search(time, time), []);
});

test("sampled series refuse a reversed window and have one sample at equal ends", () => {
  const sp3 = loadSp3(fixture("sp3/GRG0MGXFIN_20201760000_01D_15M_ORB.SP3"));
  const station = Float64Array.of(3_582_105.291, 532_589.731, 5_232_754.805);
  const start = (2_459_024.5 - 2_451_545) * DAY_S + 0.5 * DAY_S;
  const series = {
    gnssDopSeriesWindow: (end) => gnssDopSeriesWindow(sp3, station, start, end, 300),
    gnssVisibilitySeries: (end) => gnssVisibilitySeries(sp3, station, start, end, 300),
    sampleSp3Ephemeris: (end) => sampleSp3Ephemeris(sp3, ["G02"], start, end, 300),
  };
  for (const [name, sample] of Object.entries(series)) {
    assert.equal(sample(start + 600).length, 3, name);
    assert.equal(sample(start).length, 1, `${name}: equal ends`);
    assert.throws(() => sample(start - 600), Error, `${name}: reversed`);
  }
  assert.throws(() => gnssPasses(sp3, station, start, start - 600, 300), Error);
});

test("a season search over one instant gives the season under way", () => {
  using earth = ZonalHarmonics.earth();
  using orbit = new CircularElements(26_560, 0, 0, (55 * Math.PI) / 180, 0, 0);
  const start = (2_460_676.5 - 2_451_545) * DAY_S;
  using propagator = EcksteinHechlerPropagator.fromMeanElements(start, orbit, earth);
  using trajectory = OrbitAttitudeTrajectory.fromEcksteinHechler(propagator);
  const search = (from, to) => eclipseSeasons(trajectory, from, to, { shadowPasses: false });

  const { entryS, exitS } = search(start, start + 200 * DAY_S)
    .map((season) => season.span)
    .find((span) => span.entryInWindow && span.exitInWindow);
  const middle = (entryS + exitS) / 2;
  assert.equal(search(middle, middle).length, 1);
  assert.deepEqual(search(entryS - DAY_S, entryS - DAY_S), []);
  assert.throws(() => search(middle, middle - 1), { name: "SeasonError" });
});

/** The two lines with the checksums that belong to them. */
const withChecksums = (...lines) =>
  lines.map((line) => {
    const digits = line.slice(0, 68);
    const sum = [...digits].reduce((all, c) => all + (c === "-" ? 1 : Number(c) || 0), 0);
    return `${digits}${sum % 10}`;
  });

const ISS = [
  "1 25544U 98067A   18184.80969102  .00001614  00000-0  31745-4 0  9993",
  "2 25544  51.6414 295.8524 0003435 262.6267 204.2868 15.54005638121106",
];
/** The same orbit with 17.9 revolutions in a day, which lies inside the Earth. */
const INSIDE_THE_EARTH = withChecksums(ISS[0], ISS[1].replace("15.54005638", "17.90000000"));

test("a pass search names the elements SGP4 refuses", () => {
  const station = new GroundStation(51.5, 0, 0);
  const start = BigInt(Date.UTC(2018, 6, 4)) * 1000n;
  const window = [station, start, start + DAY_US, 10];
  const good = new Tle(...ISS);
  const bad = new Tle(...INSIDE_THE_EARTH);
  const decayed = (error) => {
    const { family, cause } = error.detail;
    assert.deepEqual([family, cause.kind, cause.field], ["pass", "invalidInput", "elements"]);
    assert.equal(cause.sgp4Code, 6);
    assert.match(cause.reason, /decayed/);
    return true;
  };

  assert.ok(good.findPasses(...window).length > 0);
  assert.throws(() => bad.findPasses(...window), decayed);
  assert.throws(() => bad.findExactPasses(...window), decayed);
  assert.throws(() => findExactPasses(bad.elementSet, ...window), decayed);
  assert.throws(
    () => findExactPasses({ ...good.elementSet, eccentricity: 1.5 }, ...window),
    ({ detail }) =>
      detail.cause.field === "element.eccentricity" && detail.cause.sgp4Code === undefined,
  );

  // In a batch the refused elements have their own error, and the others their passes.
  const elements = [bad.elementSet, good.elementSet];
  const fleet = new Constellation([bad, good]);
  for (const search of ["passes", "exactPasses"]) {
    assert.throws(
      () => fleet[search](...window),
      ({ message, detail }) => {
        assert.match(message, /^satellite 0: /);
        assert.deepEqual([detail.family, detail.cause.satelliteIndex], ["passBatch", 0]);
        return decayed({ detail: { family: "pass", cause: detail.cause.cause } });
      },
      search,
    );
  }
  const batches = {
    passOutcomes: fleet.passOutcomes(...window),
    exactPassOutcomes: fleet.exactPassOutcomes(...window),
    findExactPassesBatch: findExactPassesBatch(elements, ...window),
  };
  for (const [name, [first, second]] of Object.entries(batches)) {
    assert.equal(first.value, null, name);
    assert.ok(decayed(first.error), name);
    assert.equal(second.error, null, name);
    assert.ok(second.value.length > 0, name);
  }
});
