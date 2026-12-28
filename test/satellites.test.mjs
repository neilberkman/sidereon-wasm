// Every call that takes a satellite for SGP4 takes a Tle and an Sgp4Satellite, and gives the
// same result for both, since they have the same states to the bit.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import * as s from "../pkg-node/sidereon.js";

const L1 = "1 25544U 98067A   18184.80969102  .00001614  00000-0  31745-4 0  9993";
const L2 = "2 25544  51.6414 295.8524 0003435 262.6267 204.2868 15.54005638121106";
const EPOCH_US = BigInt(Date.UTC(2018, 6, 3, 20)) * 1000n;
const EPOCHS = BigInt64Array.from({ length: 5 }, (_, i) => EPOCH_US + BigInt(i) * 60_000_000n);
const LATE_US = BigInt(Date.UTC(2045, 6, 3, 20)) * 1000n;
const STATION = new s.GroundStation(51.5, -0.1, 11);
const DAY_US = 86_400_000_000n;

const withChecksum = (line) => line.slice(0, 68) + s.tleLineChecksum(line);
const tle = (l1 = L1, l2 = L2) => new s.Tle(withChecksum(l1), withChecksum(l2));
// The whole orbit lies inside the Earth: initialized, but without a state.
const decayed = () => tle(L1, `${L2.slice(0, 52)}17.90000000${L2.slice(63)}`);
// Elements of an epoch after the UT1 table.
const late = () => tle(`${L1.slice(0, 18)}45${L1.slice(20)}`);
const OTHER_L2 = L2.replace("295.8524", "100.0000").replace("204.2868", "010.0000");
const other = () => tle(L1, OTHER_L2);
const forms = () => {
  const one = tle();
  return [one, one.satellite, s.Sgp4Satellite.fromElements(one.elementSet), one.satellite.clone()];
};
const omm = (name) =>
  s.parseOmmJson(readFileSync(new URL(`./fixtures/omm/${name}.json`, import.meta.url), "utf8"));
const near = (left, right, tolerance) => {
  assert.equal(left.length, right.length);
  left.forEach((value, i) => assert.ok(Math.abs(value - right[i]) <= tolerance, `${i}`));
};

test("a satellite of elements or an OMM has every method of a Tle", () => {
  const [one, ...others] = forms();
  const window = [STATION, EPOCH_US, EPOCH_US + DAY_US];
  for (const form of others) {
    assert.deepEqual(form.propagate(EPOCHS).positionKm, one.propagate(EPOCHS).positionKm);
    assert.deepEqual(
      form.lookAngles(STATION, EPOCHS).elevationDeg,
      one.lookAngles(STATION, EPOCHS).elevationDeg,
    );
    assert.deepEqual(form.groundTrack(EPOCHS).latitudeDeg, one.groundTrack(EPOCHS).latitudeDeg);
    assert.equal(
      form.visibilitySeries(STATION, EPOCHS).epochCount,
      one.visibilitySeries(STATION, EPOCHS).epochCount,
    );
    assert.deepEqual(
      form.findPasses(...window).map((pass) => pass.aosUnixUs),
      one.findPasses(...window).map((pass) => pass.aosUnixUs),
    );
  }
  const ofOmm = s.Sgp4Satellite.fromOmm(omm(25544));
  assert.equal(ofOmm.lines, null);
  const again = s.Sgp4Satellite.fromElements(ofOmm.elementSet, ofOmm.opsmode);
  const minutes = Float64Array.of(-30, 0, 45.5);
  assert.deepEqual(
    ofOmm.propagateMinutes(minutes).positionKm,
    again.propagateMinutes(minutes).positionKm,
  );
});

test("three lines give a satellite with its two lines", () => {
  const satellite = s.Sgp4Satellite.from3Line(`ISS\n${L1}\n${L2}\n`);
  assert.deepEqual(satellite.lines, [L1, L2]);
  assert.deepEqual(satellite.propagate(EPOCHS).positionKm, tle().propagate(EPOCHS).positionKm);
  assert.throws(() => s.Sgp4Satellite.from3Line("no element set"));
});

test("minutes and split Julian dates agree with Unix epochs", () => {
  const satellite = tle();
  const [whole, fraction] = satellite.epochJd;
  const minutes = Float64Array.of(0, 10, 1440);
  const byMinutes = satellite.propagateMinutes(minutes);
  const byDate = satellite.propagateJd(
    new Float64Array(3).fill(whole),
    minutes.map((value) => fraction + value / 1440),
  );
  const epochUs = (whole - 2440587.5) * 86_400e6 + fraction * 86_400e6;
  const byUnix = satellite.propagate(
    BigInt64Array.from(minutes, (value) => BigInt(Math.round(epochUs + value * 60e6))),
  );
  // A microsecond of rounding is below 1e-5 km along the orbit.
  near(byMinutes.positionKm, byDate.positionKm, 1e-5);
  near(byMinutes.positionKm, byUnix.positionKm, 1e-5);
});

test("bad arguments of a satellite are refused", () => {
  const satellite = tle();
  assert.throws(() => satellite.propagateJd(new Float64Array(2), new Float64Array(3)));
  assert.throws(() => satellite.propagateMinutes(Float64Array.of(NaN)));
  assert.throws(() => satellite.propagateMinutes(Float64Array.of(0), -1), RangeError);
  assert.throws(
    () => decayed().propagateMinutes(Float64Array.of(0)),
    ({ detail }) => detail.kind === "sgp4" || detail.cause?.kind === "sgp4",
  );
  const freed = tle();
  freed.free();
  const station = [STATION];
  for (const [refused, message] of [
    [freed, /satellites\[1\] handle has been freed/],
    [{ line1: L1, line2: L2 }, /satellites\[1\] must be a Tle or an Sgp4Satellite/],
    [STATION, /satellites\[1\] must be a Tle or an Sgp4Satellite/],
    [null, /satellites\[1\] must be a Tle or an Sgp4Satellite/],
  ]) {
    const fleet = [satellite, refused];
    assert.throws(() => new s.Constellation(fleet), { name: "TypeError", message });
    assert.throws(() => s.propagateBatch(fleet, EPOCHS), { name: "TypeError", message });
    assert.throws(() => s.coverageLookAngles(fleet, station, EPOCH_US), {
      name: "TypeError",
      message,
    });
  }
  // The satellites of a refused call are still those of the caller.
  assert.equal(satellite.propagate(EPOCHS).epochCount, 5);
});

test("the latch holds for minutes and Julian dates", () => {
  const satellite = decayed();
  const latch = new s.DecayLatch();
  const outcome = satellite.propagateMinutesWithDecayLatch(Float64Array.of(0, 1), latch);
  assert.equal(outcome.epochCount, 2);
  assert.ok(outcome.errors.every((error) => error !== null));
  const first = latch.firstFailingEpochMinutes;
  assert.notEqual(first, undefined);
  const [whole, fraction] = satellite.epochJd;
  satellite.propagateJdWithDecayLatch(Float64Array.of(whole + 1), Float64Array.of(fraction), latch);
  assert.equal(latch.firstFailingEpochMinutes, first);
});

test("a limit of resonance steps stops a deep-space orbit", () => {
  // A geostationary orbit has a period of 24 hours and is integrated from its epoch.
  const satellite = tle(
    L1,
    "2 25544   0.0500  95.0000 0002000 262.6267 204.2868  1.00270000121106",
  );
  const minutes = Float64Array.of(100_000);
  assert.equal(satellite.propagateMinutes(minutes).epochCount, 1);
  assert.throws(() => satellite.propagateMinutes(minutes, 3), /step/);
});

test("batches take every form and leave the handles to the caller", () => {
  const fleet = forms();
  const states = s.propagateBatch(fleet, EPOCHS);
  const one = tle();
  const alone = one.propagate(EPOCHS).positionKm;
  fleet.forEach((_, row) =>
    assert.deepEqual(states.positionKm.slice(row * 15, row * 15 + 15), alone),
  );
  const seen = s.visibleFromSatellites(
    fleet,
    fleet.map((_, i) => `${i}`),
    STATION,
    EPOCH_US,
    -90,
  );
  assert.equal(seen.length, fleet.length);
  const grid = s.coverageLookAngles(fleet, [STATION], EPOCH_US);
  assert.equal(grid.accessCounts(-90)[0], fleet.length);
  for (const satellite of fleet) assert.equal(satellite.propagate(EPOCHS).epochCount, 5);
});

test("a failing satellite is named and the others stay", () => {
  const fleet = new s.Constellation([tle(), decayed()], ["good", "bad"]);
  assert.deepEqual(fleet.catalogNumbers, ["good", "bad"]);
  const minutes = Float64Array.of(0, 5);
  for (const outcomes of [
    fleet.propagateOutcomes(EPOCHS),
    fleet.propagateMinutesOutcomes(minutes),
    fleet.lookAngleArcOutcomes(STATION, EPOCHS),
    fleet.lookAngleArcOutcomesWithValidity(STATION, EPOCHS),
    fleet.groundTrackOutcomesWithValidity(EPOCHS),
    fleet.visibleOutcomes(STATION, EPOCH_US, -90).value,
  ]) {
    assert.deepEqual(
      outcomes.map((row) => row.satelliteIndex),
      [0, 1],
    );
    assert.ok(outcomes[0].error === null && outcomes[0].value !== null);
    assert.ok(outcomes[1].error instanceof Error && outcomes[1].value === null);
  }
  const { positionKm } = fleet.propagateMinutes(minutes);
  assert.deepEqual(positionKm.slice(0, 6), tle().propagateMinutes(minutes).positionKm);
  assert.ok(positionKm.slice(6).every(Number.isNaN));
  assert.deepEqual(
    fleet.propagateMinutesOutcomes(minutes)[0].value.positionKm,
    positionKm.slice(0, 6),
  );
});

test("the ids of a constellation are the catalog numbers unless they are stated", () => {
  assert.deepEqual(new s.Constellation([tle()]).catalogNumbers, [tle().catalogNumber]);
  assert.throws(() => new s.Constellation([tle(), tle()], ["one"]), TypeError);
});

test("epochs outside the UT1 table follow the stated rule", () => {
  const satellite = late().satellite;
  const fleet = new s.Constellation([satellite]);
  const epochs = BigInt64Array.of(LATE_US);
  for (const call of [
    (ut1) => satellite.lookAnglesWithValidity(STATION, epochs, ut1).ut1Degraded,
    (ut1) => satellite.groundTrackWithValidity(epochs, ut1).ut1Degraded,
  ]) {
    assert.throws(() => call());
    assert.equal(call("permissive"), "afterCoverage");
  }
  for (const call of [
    (ut1) => fleet.lookAngleArcOutcomesWithValidity(STATION, epochs, ut1)[0],
    (ut1) => fleet.groundTrackOutcomesWithValidity(epochs, ut1)[0],
  ]) {
    assert.ok(call().error instanceof Error);
    const permissive = call("permissive");
    assert.equal(permissive.error, null);
    assert.equal(permissive.ut1Degraded, "afterCoverage");
  }
});

const START = BigInt(Date.UTC(2018, 6, 3, 19, 12)) * 1000n;
const END = START + 8_640_000_000n;

test("close approaches take every form", () => {
  const second = other();
  const expected = s.findTcaCandidates(tle(), second, START, END);
  assert.ok(expected.length > 0);
  for (const form of [...forms(), { line1: L1, line2: L2 }]) {
    assert.deepEqual(s.findTcaCandidates(form, second, START, END), expected);
    const hits = s.screenTcaCandidates(form, [second, second.satellite], START, END, 1e9);
    assert.deepEqual(
      hits.filter((hit) => hit.secondaryIndex === 1).map((hit) => hit.candidate),
      expected,
    );
  }
  assert.throws(() => s.findTcaCandidates([L1, L2], second, START, END), TypeError);
  assert.equal(second.propagate(EPOCHS).epochCount, 5);
});

test("a covariance propagated from the epoch gives one probability in every call", () => {
  const second = other();
  const covariance0 = new Float64Array(36);
  [1e-6, 1.2e-6, 1.4e-6, 1e-10, 1.1e-10, 1.2e-10].forEach((value, i) => {
    covariance0[i * 7] = value;
  });
  const pair = {
    hardBodyRadiusKm: 0.02,
    primaryCovariance0: covariance0,
    secondaryCovariance0: covariance0,
  };
  const found = s.findTcaConjunctionsWithPropagatedCovariance(tle(), second, START, END, pair);
  assert.ok(found.length > 0);
  assert.deepEqual(
    s.tcaCollisionProbabilityWithPropagatedCovariance(tle(), second, found[0].candidate, pair),
    found[0],
  );
  // The lines as text give the same.
  const [one, two] = [L2, OTHER_L2].map((line2) => ({
    line1: withChecksum(L1),
    line2: withChecksum(line2),
  }));
  assert.deepEqual(
    s.findTcaConjunctionsWithPropagatedCovariance(one, two, START, END, pair),
    found,
  );
  assert.deepEqual(
    s.tcaCollisionProbabilityWithPropagatedCovariance(one, two, found[0].candidate, pair),
    found[0],
  );
  const hits = s.screenTcaConjunctionsWithPropagatedCovariance(
    tle(),
    [{ satellite: second, covariance0 }],
    START,
    END,
    1e9,
    { hardBodyRadiusKm: 0.02, primaryCovariance0: covariance0 },
  );
  assert.deepEqual(
    hits.map((hit) => hit.conjunction),
    found,
  );
  assert.deepEqual(
    s.screenTcaConjunctionsWithPropagatedCovariance(
      one,
      [{ satellite: two, covariance0 }],
      START,
      END,
      1e9,
      { hardBodyRadiusKm: 0.02, primaryCovariance0: covariance0 },
    ),
    hits,
  );
  assert.throws(
    () =>
      s.screenTcaConjunctionsWithPropagatedCovariance(
        tle(),
        [{ satellite: second, covariance: covariance0 }],
        START,
        END,
        1e9,
        { hardBodyRadiusKm: 0.02, primaryCovariance0: covariance0 },
      ),
    /covariance/,
  );
});

test("states of one epoch are screened in pairs", () => {
  const positions = [
    [7000, 0, 0],
    [7000.5, 0, 0],
    [7100, 0, 0],
  ];
  const [pair, ...rest] = s.screenCatalogPairs(Float64Array.from(positions.flat()), 1);
  assert.deepEqual(rest, []);
  assert.deepEqual([pair.firstIndex, pair.secondIndex], [0, 1]);
  assert.ok(Math.abs(pair.missKm - 0.5) < 1e-12);
  const objects = positions.map((positionKm, i) => ({
    id: ["a", "b", null][i],
    positionKm,
    velocityKmS: [0, 7.5, (0.1 * positionKm[0]) % 1],
    covarianceKm2: [1e-4, 0, 0, 0, 1e-4, 0, 0, 0, 1e-4],
    hardBodyRadiusKm: 0.01,
  }));
  const [hit, ...others] = s.screenStateVectorCatalog(objects, {
    missThresholdKm: 1,
    pcThreshold: 0,
  });
  assert.deepEqual(others, []);
  assert.deepEqual([hit.firstId, hit.secondId, hit.missKm], ["a", "b", pair.missKm]);
  assert.ok(hit.error === null && hit.collision.pc >= 0 && hit.collision.pc <= 1);
  assert.throws(() => s.screenCatalogPairs(Float64Array.of(1, 2), 1));
  assert.throws(() => s.screenCatalogPairs(Float64Array.of(1, 2, 3), NaN), RangeError);
  assert.throws(
    () => s.screenStateVectorCatalog([{ ...objects[0], hardBodyRadiusKm: -1 }]),
    /objects\[0\]\.hardBodyRadiusKm/,
  );
});

const calendar = (minute, year = 2018) => ({
  year,
  month: 7,
  day: 3,
  hour: 20,
  minute,
  second: 0,
});
const span = (last, year) => ({ t0: calendar(0, year), t1: calendar(last, year), cadenceS: 60 });

test("reduced orbits take a satellite as the source", () => {
  const model = "circular_secular";
  const options = { ...span(50), model };
  const fits = forms().map((form) => s.fitReducedOrbitSource(form, options));
  const { value: steps, ut1Degraded } = s.sampleReducedOrbitSource(tle(), span(50));
  assert.equal(ut1Degraded, null);
  assert.equal(steps.length, 51);
  assert.equal(fits[0].requestedSamples, 51);
  const samples = steps.map(({ epoch, positionM: [xM, yM, zM] }) => ({ epoch, xM, yM, zM }));
  const manual = s.fitReducedOrbit(samples, s.TimeScale.Utc, model);
  assert.equal(manual.timeScale, s.TimeScale.Utc);
  for (const fit of fits) assert.deepEqual(fit.orbit.elements, manual.elements);
  assert.deepEqual(s.fitReducedOrbitTle(tle(), options).orbit.elements, manual.elements);
  const drift = manual.driftSource(tle().satellite, { ...span(50), thresholdM: 1e6 });
  assert.equal(drift.maxM, manual.drift(samples, 1e6).maxM);

  const pieces = s.fitPiecewiseReducedOrbitSource(tle(), { ...options, segmentSeconds: 1500 });
  assert.equal(pieces.requestedSamples, 51);
  const bySamples = s.fitPiecewiseReducedOrbit(
    samples,
    s.TimeScale.Utc,
    model,
    calendar(0),
    calendar(50),
    1500,
  );
  assert.equal(
    pieces.orbit.driftSource(tle(), { ...span(50), thresholdM: 1e6 }).maxM,
    bySamples.drift(samples, 1e6).maxM,
  );
  const [first, second] = bySamples.segments;
  assert.equal(bySamples.segments.length, bySamples.segmentCount);
  assert.deepEqual([first.t0, first.t1], [calendar(0), calendar(25)]);
  assert.deepEqual(second.t0, calendar(25));
  assert.deepEqual(
    first.orbit.position(calendar(10), "ecef"),
    bySamples.position(calendar(10), "ecef"),
  );

  assert.throws(
    () => s.sampleReducedOrbitSource(tle(), { ...span(50), satellite: "G01" }),
    /one satellite/,
  );
  assert.throws(() => s.sampleReducedOrbitSource([L1, L2], span(50)), TypeError);
  assert.throws(() => s.sampleReducedOrbitSource(tle(), { ...span(50), maxSteps: 50 }), {
    name: "RangeError",
    message: /gives 51 steps, above maxSteps 50/,
  });
});

test("a source in another time scale than the orbit is refused", () => {
  const { value: steps } = s.sampleReducedOrbitSource(tle(), span(50));
  const samples = steps.map(({ epoch, positionM: [xM, yM, zM] }) => ({ epoch, xM, yM, zM }));
  const gps = s.fitReducedOrbit(samples, s.TimeScale.Gpst, "circular_secular");
  assert.equal(gps.timeScale, s.TimeScale.Gpst);
  assert.throws(() => gps.driftSource(tle(), { ...span(50), thresholdM: 1 }), {
    name: "RangeError",
    message: /UTC.*GPST/,
  });
});

test("steps without a position say why", () => {
  const { value: steps } = s.sampleReducedOrbitSource(decayed(), span(2));
  assert.deepEqual(
    steps.map((step) => [step.positionM, step.error.kind]),
    Array(3).fill([null, "sgp4"]),
  );
  assert.throws(() => s.sampleReducedOrbitSource(late(), span(2, 2045)), /UT1/);
  const found = s.sampleReducedOrbitSource(late(), span(2, 2045), "permissive");
  assert.equal(found.ut1Degraded, "afterCoverage");
  assert.ok(found.value.every((step) => step.error === null));
});

test("reduced orbits outside the UT1 table follow the stated rule", () => {
  const model = "circular_secular";
  const options = { ...span(50, 2045), model };
  assert.throws(() => s.fitReducedOrbitSource(late(), options), /UT1/);
  const fit = s.fitReducedOrbitSourceWithValidity(late(), options, "permissive");
  assert.equal(fit.ut1Degraded, "afterCoverage");
  const { orbit } = fit.value;
  const { value: steps } = s.sampleReducedOrbitSource(late(), span(50, 2045), "permissive");
  const samples = steps.map(({ epoch, positionM: [xM, yM, zM] }) => ({ epoch, xM, yM, zM }));
  const args = [samples, s.TimeScale.Utc, model];
  const span45 = [calendar(0, 2045), calendar(50, 2045), 1500];
  const pieces = s.fitPiecewiseReducedOrbitWithValidity(...args, ...span45, "permissive").value;
  const drift = { ...span(50, 2045), thresholdM: 1e6 };
  for (const call of [
    (ut1) => s.fitReducedOrbitWithValidity(...args, ut1),
    (ut1) => s.fitPiecewiseReducedOrbitWithValidity(...args, ...span45, ut1),
    (ut1) =>
      s.fitPiecewiseReducedOrbitSourceWithValidity(
        late(),
        { ...options, segmentSeconds: 1500 },
        ut1,
      ),
    ...[orbit, pieces].flatMap((held) => [
      (ut1) => held.positionWithValidity(calendar(10, 2045), "ecef", ut1),
      (ut1) => held.positionVelocityWithValidity(calendar(10, 2045), "ecef", ut1),
      (ut1) => held.driftWithValidity(samples, 1e6, ut1),
      (ut1) => held.driftSourceWithValidity(late(), drift, ut1),
    ]),
  ]) {
    assert.throws(() => call(), /UT1/);
    assert.equal(call("permissive").ut1Degraded, "afterCoverage");
  }
  assert.throws(() => orbit.position(calendar(10, 2045), "ecef"), /UT1/);
  assert.deepEqual(
    orbit.positionWithValidity(calendar(10, 2045), "ecef", "permissive").value.length,
    3,
  );
});

test("lines and catalog numbers are written", () => {
  assert.deepEqual(s.encodeTle(tle().elements), [L1, L2]);
  assert.equal(s.tleLineChecksum(L1), Number(L1[68]));
  for (const [number, field] of [
    [5, "00005"],
    [99_999, "99999"],
    [100_000, "A0000"],
    [339_999, "Z9999"],
  ]) {
    assert.equal(s.encodeTleCatalogNumber(number), field);
    assert.equal(s.decodeTleCatalogNumber(field), number);
  }
  assert.throws(() => s.encodeTleCatalogNumber(340_000));
  assert.throws(() => s.encodeTleCatalogNumber(1.5));
  assert.throws(() => s.decodeTleCatalogNumber("I0000"));
});

test("several OMMs are written as one text and read back", () => {
  const messages = [omm(25544), omm(24876)];
  for (const [text, read] of [
    [s.encodeOmmJsonArray(messages), s.parseOmmJsonArray],
    [s.encodeOmmJsonArrayDiscardingComments(messages), s.parseOmmJsonArray],
    [s.encodeOmmCsvArray(messages), s.parseOmmCsvArray],
    [s.encodeOmmCsvArrayDiscardingComments(messages), s.parseOmmCsvArray],
  ]) {
    const { omms, skipped } = read(text);
    assert.deepEqual(skipped, []);
    assert.deepEqual(
      omms.map((message) => message.toJsonString()),
      messages.map((message) => message.toJsonString()),
    );
  }
  assert.equal(messages[0].clone().toJsonString(), messages[0].toJsonString());
  assert.throws(() => s.encodeOmmCsvArray([messages[0], tle()]), {
    name: "TypeError",
    message: "omms[1] must be a live Omm handle",
  });
});

test("a relative state has an inverse, and an error names the state", () => {
  const chief = { epochS: 10, positionKm: [7000, 0, 0], velocityKmS: [0, 7.5, 0.2] };
  const deputy = { epochS: 12, positionKm: [7001, 2, -1], velocityKmS: [0.01, 7.49, 0.21] };
  const back = s.absoluteFromRelative(chief, s.relativeState(chief, deputy));
  assert.equal(back.epochS, 10);
  near(back.positionKm, deputy.positionKm, 1e-9);
  near(back.velocityKmS, deputy.velocityKmS, 1e-12);
  const center = { ...chief, positionKm: [0, 0, 0] };
  for (const call of [s.relativeState, s.absoluteFromRelative]) {
    assert.throws(() => call(center, deputy), { message: "chief: zero position vector" });
    assert.throws(() => call(chief, { ...deputy, positionKm: [NaN, 0, 0] }), /positionKm/);
  }
});

test("the two sets of equinoctial elements convert into each other", () => {
  const eq = s.rv2eq(Float64Array.of(7000, 100, 50), Float64Array.of(0.1, 7.4, 1.2), 398600.4418);
  const mee = s.eq2mee(eq);
  const direct = s.rv2mee(
    Float64Array.of(7000, 100, 50),
    Float64Array.of(0.1, 7.4, 1.2),
    398600.4418,
  );
  for (const name of ["p", "f", "g", "h", "k", "l"]) near([mee[name]], [direct[name]], 1e-9);
  const back = s.mee2eq(mee);
  for (const name of ["a", "h", "k", "p", "q", "lambda"]) near([back[name]], [eq[name]], 1e-9);
  assert.equal(back.retrograde, eq.retrograde);
  const parabola = { ...mee, f: 1, g: 0 };
  assert.throws(
    () => s.mee2eq(parabola),
    ({ detail }) => detail.family === "equinoctial",
  );
});
