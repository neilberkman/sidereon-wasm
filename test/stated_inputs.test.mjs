// What a solve takes where the caller states nothing, what it reports about it,
// and results that keep the rows of the other satellites or epochs.

import assert from "node:assert/strict";
import { test } from "node:test";

import * as s from "../pkg-node/sidereon.js";
import { fixture, fixtureJson } from "./helpers.mjs";

const NAV = "nav/ESBC00DNK_R_20201770000_01D_MN.rnx";
const loadNav = () => s.parseRinexNav(fixture(NAV));
const loadObs = () => s.parseRinexObs(fixture("obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx"));
const loadCod = () => s.loadSp3(fixture("sp3/COD0MGXFIN_20201770000_01D_05M_ORB.SP3"));

/** A request of one epoch without ionosphere coefficients. */
function rowsOf(nav) {
  using obs = loadObs();
  const [row] = s.sppInputsFromRinexObs(nav, obs, {});
  const request = { ...row };
  for (const name of ["klobuchar", "beidouKlobuchar", "galileoNequick"]) delete request[name];
  return request;
}

const models = (solution) =>
  Object.fromEntries(
    solution.metadata.ionosphereModels.map(({ system, model }) => [system, model]),
  );

test("a solve names the ionosphere model of each system", () => {
  using nav = loadNav();
  const request = rowsOf(nav);
  using plain = nav.solveBroadcast(request);
  assert.equal(models(plain).GPS, "gpsKlobuchar");
  assert.equal(models(plain).Galileo, "nequickG");
  using gps = nav.solveBroadcast({ ...request, galileoNequick: "gpsKlobuchar" });
  assert.equal(models(gps).Galileo, "gpsKlobuchar");
  assert.notDeepEqual(gps.positionM, plain.positionM);
  using off = nav.solveBroadcast({ ...request, corrections: { ionosphere: false } });
  assert.deepEqual(off.metadata.ionosphereModels, []);
  assert.equal(off.metadata.troposphereApplied, true);
});

test("the coefficients of a product that has none are asked for", () => {
  using nav = loadNav();
  using sp3 = loadCod();
  const request = rowsOf(nav);
  const missing = (error) => {
    assert.equal(error.name, "PositioningError");
    assert.deepEqual([error.detail.field, error.detail.inputKind], ["klobuchar", "MISSING"]);
    return true;
  };
  assert.throws(() => sp3.solveSpp(request), missing);
  const zeros = { alpha: [0, 0, 0, 0], beta: [0, 0, 0, 0] };
  assert.throws(() => sp3.solveSpp({ ...request, klobuchar: zeros }), missing);

  const klobuchar = s.klobucharGps20040101();
  assert.equal(klobuchar.alpha.length, 4);
  assert.equal(klobuchar.beta.length, 4);
  using stated = sp3.solveSpp({ ...request, klobuchar });
  assert.equal(models(stated).GPS, "gpsKlobuchar");
  // Another set of Galileo gives other positions than that of the product.
  using own = nav.solveBroadcast(request);
  using other = nav.solveBroadcast({ ...request, galileoNequick: [180, 0, 0] });
  assert.notDeepEqual(other.positionM, own.positionM);
});

test("signalPolicy replaces the codes of the systems it names", () => {
  using nav = loadNav();
  using obs = loadObs();
  const systems = (options) => {
    const [row] = s.sppInputsFromRinexObs(nav, obs, options);
    return [...new Set(row.observations.map(({ satelliteId }) => satelliteId[0]))].sort();
  };
  const all = systems({});
  assert.ok(all.length > 2);
  assert.deepEqual(systems({ signalPolicy: { G: ["C1C"] } }), all);
  for (const signalPolicy of [
    {},
    { G: [] },
    { G: ["C1C", "C1C"] },
    { G: ["L1C"] },
    { G: ["C1C"], GPS: ["C1W"] },
  ])
    assert.throws(() => systems({ signalPolicy }), Error, JSON.stringify(signalPolicy));
  assert.ok(s.SignalPolicy.rtcmDefault() instanceof s.SignalPolicy);
});

test("a GLONASS slot has one channel", () => {
  using nav = loadNav();
  const request = rowsOf(nav);
  for (const second of [1, 2]) {
    const glonassChannels = [
      [3, 1],
      [3, second],
    ];
    assert.throws(() => nav.solveBroadcast({ ...request, glonassChannels }), {
      name: "TypeError",
      message: /glonassChannels has slot 3 twice/,
    });
  }
});

test("a limit may be stated twice with the same value", () => {
  using nav = loadNav();
  const request = rowsOf(nav);
  using once = nav.solveBroadcast({ ...request, maxPdop: 20 });
  using twice = nav.solveBroadcast({ ...request, maxPdop: 20, validation: { maxPdop: 20 } });
  assert.deepEqual(twice.positionM, once.positionM);
  assert.throws(() => nav.solveBroadcast({ ...request, maxPdop: 20, validation: { maxPdop: 9 } }), {
    name: "TypeError",
    message: /state either maxPdop or validation\.maxPdop/,
  });
});

test("a finished solution is checked against limits", () => {
  using nav = loadNav();
  using solution = nav.solveBroadcast(rowsOf(nav));
  const { positionM, residualsM } = solution;
  const { pdop } = solution.dop;
  const refused = (kind) => (error) =>
    error.name === "PositioningError" &&
    error.detail.kind === "SOLUTION_REJECTED" &&
    error.detail.validation.kind === kind;
  s.validateSolution(solution);
  s.validateSolution(solution, { maxPdop: pdop });
  assert.throws(
    () => s.validateSolution(solution, { maxPdop: pdop / 2 }),
    refused("DEGENERATE_GEOMETRY_PDOP"),
  );
  s.validateSolutionValues({ positionM, residualsM, pdop });
  assert.throws(
    () => s.validateSolutionValues({ positionM, residualsM }),
    refused("DEGENERATE_GEOMETRY_RANK_DEFICIENT"),
  );
  assert.throws(
    () => s.validateSolutionValues({ positionM: [0, 0, 0], residualsM, pdop }),
    refused("IMPLAUSIBLE_POSITION"),
  );
  assert.throws(
    () => s.validateSolutionValues({ positionM, residualsM, pdop }, { maxGdop: 50 }),
    refused("DEGENERATE_GEOMETRY_GDOP"),
  );
  const singleClockGdop = 3;
  s.validateSolutionValues({ positionM, residualsM, pdop, singleClockGdop }, { maxGdop: 50 });
  for (const call of [
    () => s.validateSolution(solution, { maxPDOP: 3 }),
    () => s.validateSolutionValues({ positionM, residualsM, pdop, gdop: 3 }),
    () => s.validateSolutionValues({ positionM: [1, 2], residualsM, pdop }),
  ])
    assert.throws(call, TypeError);
});

test("the options of a merge are checked without products", () => {
  s.validateSp3MergeOptions();
  s.validateSp3MergeOptions({ combine: "precedence", outlierReject: {} });
  s.validateSp3MergeOptions({
    combine: "precedence",
    outlierReject: { positionToleranceM: 0.5, clockToleranceS: 5e-9 },
  });
  for (const [options, message] of [
    [{ outlierReject: {} }, /outlier_reject/],
    [{ combine: "median", precedenceScope: "satellite_arc" }, /precedenceScope has no effect/],
    [
      { combine: "precedence", outlierReject: { positionToleranceM: 0.5 } },
      /outlierReject\.clockToleranceS is required/,
    ],
    [
      { combine: "precedence", outlierReject: { clockToleranceS: 5e-9 } },
      /outlierReject\.positionToleranceM is required/,
    ],
    [{ positionToleranceM: -1 }, /tolerance/i],
    [{ systems: [] }, /systems/],
  ])
    assert.throws(() => s.validateSp3MergeOptions(options), message, JSON.stringify(options));
});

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
const DECAYED = withChecksums(ISS[0], ISS[1].replace("15.54005638", "17.90000000"));
const EPOCH_US = BigInt(Date.UTC(2018, 6, 4)) * 1000n;

test("a satellite without a state leaves the others their visibility", () => {
  const tles = () => [new s.Tle(...DECAYED), new s.Tle(...ISS)];
  using station = new s.GroundStation(51.5, 0, 0);
  const call = [station, EPOCH_US, -90];
  using fleet = new s.Constellation(tles());
  assert.throws(() => s.visibleFromSatellites(tles(), ["a", "b"], ...call), /decayed/);
  assert.throws(() => fleet.visible(...call), /decayed/);
  for (const { value: outcomes } of [
    s.visibleFromSatellitesOutcomes(tles(), ["a", "b"], ...call),
    fleet.visibleOutcomes(...call),
  ]) {
    assert.deepEqual(
      outcomes.map(({ satelliteIndex }) => satelliteIndex),
      [0, 1],
    );
    assert.equal(outcomes[0].value, null);
    assert.ok(outcomes[0].error instanceof Error);
    assert.equal(outcomes[1].error, null);
    assert.ok(Number.isFinite(outcomes[1].value.elevationDeg));
  }
  const [, hidden] = s.visibleFromSatellitesOutcomes(
    tles(),
    ["a", "b"],
    station,
    EPOCH_US,
    90,
  ).value;
  assert.deepEqual([hidden.value, hidden.error], [null, null]);

  using grid = s.coverageLookAngles(tles(), [new s.GroundStation(51.5, 0, 0)], EPOCH_US);
  assert.throws(() => grid.maxElevationDeg());
  const [seen] = grid.stationCoverage(-90);
  assert.equal(seen.visible, 1);
  const outcomes = s.visibleFromSatellitesOutcomes(tles(), ["a", "b"], ...call).value;
  assert.equal(seen.maxElevationDeg, outcomes[1].value.elevationDeg);
  assert.deepEqual(
    seen.failed.map(({ satelliteIndex, cause }) => [satelliteIndex, typeof cause]),
    [[0, "object"]],
  );
});

test("a catalog screening keeps the satellites beside unreadable lines", () => {
  const [line1, line2] = ISS;
  const chaser = withChecksums(line1, line2.replace("204.2868 15.5400", "202.7868 15.6400"))[1];
  using tle = new s.Tle(...ISS);
  const screen = (catalog) =>
    s.screenTcaCatalog(catalog, { startJd: tle.epochJd, durationSeconds: 12_000 }, 30);
  const readable = [
    { name: "ISS", tle },
    { name: "CHASER", line1, line2: chaser },
  ];
  const plain = screen(readable);
  assert.ok(plain.hits.length > 0);
  assert.deepEqual(plain.errors, []);
  const report = screen([{ name: "BROKEN", line1: "1 25544U", line2 }, ...readable]);
  assert.deepEqual(
    report.errors.map(({ index, name }) => [index, name]),
    [[0, "BROKEN"]],
  );
  assert.deepEqual(
    report.hits.map((hit) => [hit.primaryIndex - 1, hit.secondaryIndex - 1, hit.candidate]),
    plain.hits.map((hit) => [hit.primaryIndex, hit.secondaryIndex, hit.candidate]),
  );
});

test("the step and the tolerance of an event search have defaults", () => {
  const year = [BigInt(Date.UTC(2026, 0, 1)) * 1000n, BigInt(Date.UTC(2027, 0, 1)) * 1000n];
  const month = [year[0], BigInt(Date.UTC(2026, 1, 1)) * 1000n];
  assert.deepEqual(s.seasons(...year), s.seasons(...year, 86_400, 1));
  assert.equal(s.seasons(...year).length, 4);
  assert.deepEqual(s.moonPhases(...month), s.moonPhases(...month, 86_400, 1));
  assert.equal(s.moonPhases(...month).length >= 4, true);
  assert.throws(() => s.seasons(...year, 0), /step_seconds/);
});

test("the noise of a PPP solve is a sigma or a weight", () => {
  const fx = fixtureJson("ppp_esbc.json");
  using sp3 = s.loadSp3(fixture(`sp3/${fx.sp3_file}`));
  const solve = (weights) => s.solvePppAutoInitFloat(sp3, [], null, { weights });
  const refusal = (weights) => {
    try {
      solve(weights);
    } catch (error) {
      return error.message;
    }
    return "";
  };
  assert.match(refusal({ codeSigmaM: 1, codeWeight: 1 }), /both codeSigmaM and codeWeight/);
  assert.match(refusal({ phaseSigmaM: 1, phaseWeight: 1 }), /both phaseSigmaM and phaseWeight/);
  assert.match(refusal({ codeSigmaM: 0 }), /codeSigmaM/);
  assert.match(refusal({ code: 1 }), /unknown property 'weights\.code'/);
  assert.doesNotMatch(refusal({ codeSigmaM: 1, phaseWeight: 100 }), /weights|igmaM|Weight/);
});

test("a filter states the noise of its inertial sensor", () => {
  const config = {
    initialState: {
      tJ2000S: 0,
      positionEcefM: [6_378_137, 0, 0],
      velocityEcefMps: [0, 0, 0],
      attitudeBodyToEcef: [1, 0, 0, 0, 1, 0, 0, 0, 1],
    },
    covarianceDiagonal: Array(15).fill(1),
  };
  assert.throws(() => new s.GnssInsFilter(config), { name: "TypeError", message: /imuSpec/ });
  using filter = new s.GnssInsFilter({ ...config, imuSpec: "mems" });
  filter.configureTimeSync({});
  filter.configureTimeSync({ imuCapacity: 8 });
  assert.throws(() => filter.configureTimeSync({ imuCapacity: 0 }));
});

test("the repair of a navigation file refuses options for observation files", () => {
  const nav = fixture("nav/BRD400DLR_S_20261800000_01H_MN_trim.rnx");
  for (const options of [
    { setInterval: true },
    { setTimeOfLastObs: true },
    { setObsCounts: true },
    { dropEmptyRecords: true },
  ]) {
    const [name] = Object.keys(options);
    assert.throws(
      () => s.repairRinexNav(nav, options),
      (error) => error instanceof TypeError && error.message.includes(name),
    );
  }
});

test("the repair of an observation file keeps the order of its epochs without sortRecords", () => {
  const text = fixture("obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx").toString();
  const [header, first, second] = text.split(/^(?=>)/m);
  const swapped = Buffer.from(header + second.replace(/\n?$/, "\n") + first);
  const order = (options) => {
    const { repairedText } = s.repairRinexObs(swapped, options);
    return repairedText.match(/^> \d+ \d+ \d+ +\d+ +\d+ +[\d.]+/gm);
  };
  const sorted = order({ sortRecords: true });
  assert.equal(sorted.length, 2);
  assert.deepEqual(order({ sortRecords: false }), [...sorted].reverse());
});
