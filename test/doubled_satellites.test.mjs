// A satellite or an ambiguity that one epoch or one list names twice is refused, and the
// error names it.

import assert from "node:assert/strict";
import { test } from "node:test";

import * as s from "../pkg-node/sidereon.js";
import { fixture, fixtureJson } from "./helpers.mjs";

const day = s.loadSp3(fixture("sp3/made_up_day_20201770000_01D_05M.sp3"));
const nav = s.parseRinexNav(fixture("nav/ESBC00DNK_R_20201770000_01D_MN.rnx"));
const STATION = Float64Array.of(3582105, 532590, 5232755);
const T = 646315200;

test("lists of satellites", () => {
  const twice = ["G05", "G07", "G05"];
  const refused = { name: "RangeError", message: /satellites: G05 is named twice/ };
  for (const source of [day, nav]) {
    for (const call of [
      (satellites) => s.gnssVisible(source, STATION, T, { satellites }),
      (satellites) => s.gnssVisibilitySeries(source, STATION, T, T + 600, 300, { satellites }),
      (satellites) => s.gnssPasses(source, STATION, T, T + 600, 300, { satellites }),
      (satellites) => s.gnssDopAtEpoch(source, STATION, T, { satellites }),
      (satellites) => s.gnssDopSeries(source, STATION, Float64Array.of(T), { satellites }),
    ]) {
      assert.throws(() => call(twice), refused);
    }
    s.gnssVisible(source, STATION, T, { satellites: ["G05", "G07"] });
    assert.throws(
      () => s.gnssDopSeries(source, STATION, Float64Array.of(T), { elevationMaskDeg: 95 }),
      RangeError,
    );
  }
});

test("rows of a precise point position", () => {
  const { epochs: rows } = fixtureJson("ppp_esbc.json");
  const observations = rows[0].observations.map((row) => ({
    satelliteId: row.satellite_id,
    ambiguityId: row.ambiguity_id,
    codeM: row.code_m,
    phaseM: row.phase_m,
    freq1Hz: row.freq1_hz,
    freq2Hz: row.freq2_hz,
  }));
  const [first] = rows;
  const epoch = (added = []) => ({
    civil: first.civil,
    jdWhole: first.jd_whole,
    jdFraction: first.jd_fraction,
    tRxJ2000S: first.t_rx_j2000_s,
    observations: [...observations, ...added],
  });
  const state = {
    positionM: [...STATION],
    clocksM: [0],
    ambiguitiesM: Object.fromEntries(observations.map((row) => [row.ambiguityId, 0])),
    ztdM: 0,
  };
  const solve = (added, more = {}) =>
    s.solvePppFloat(
      day,
      [epoch(added)],
      { ...state, ambiguitiesM: { ...state.ambiguitiesM, ...more } },
      { tropo: { enabled: false } },
    );
  using single = solve([]);
  const id = observations[0].ambiguityId;
  assert.throws(
    () => solve([observations[0]]),
    (error) =>
      new RegExp(`PPP ambiguity ${id} is missing, or an epoch names it`).test(error.message),
  );
  const other = `${id}:second`;
  assert.throws(
    () => solve([{ ...observations[0], ambiguityId: other }], { [other]: 0 }),
    new RegExp(`${other} is missing, or an epoch names it or its satellite twice`),
  );
  // Two signals of a satellite have an ambiguity and carriers of their own.
  const second = { ...observations[0], ambiguityId: other, freq2Hz: 1176.45e6 };
  using both = solve([second], { [other]: 0 });
  assert.equal(Object.keys(both.ambiguitiesM).length, Object.keys(single.ambiguitiesM).length + 1);
});

test("rows of a velocity, of a fault test and of protection levels", () => {
  const row = (satelliteId, position) => ({
    satelliteId,
    satellitePositionM: position,
    satelliteVelocityMS: [0, 0, 0],
    measuredRangeRateMS: 0,
    sigmaMS: 1,
    satelliteClockDriftMS: 0,
  });
  const rows = [
    row("G01", [2e7, 0, 0]),
    row("G02", [0, 2e7, 0]),
    row("G03", [0, 0, 2e7]),
    row("G04", [-2e7, 1e7, 1e7]),
  ];
  s.solveVelocityLeastSquares(rows, [0, 0, 0]);
  assert.throws(
    () => s.solveVelocityLeastSquares([...rows, rows[0]], [0, 0, 0]),
    /velocity observations/,
  );
  const design = ["a", "b", "c", "a"].map((id, index) => ({
    id,
    designRow: [1, index],
    residualM: 0,
    weight: 1,
  }));
  assert.throws(() => s.raimFdeDesign(design), Error);
  assert.throws(
    () => s.reliabilityDesign(design.map(({ id, designRow }) => ({ id, designRow, sigmaM: 1 }))),
    Error,
  );
});

test("an arc of an RTK solve", () => {
  const { epochs } = fixtureJson("rtk_wtzr.json");
  const [first] = epochs;
  const rows = [...first.references, ...first.nonref];
  const side = (code, phase) =>
    rows.map((row) => ({
      satelliteId: row.sat,
      ambiguityId: row.sat,
      codeM: row[code],
      phaseM: row[phase],
    }));
  const positions = Object.fromEntries(rows.map((row) => [row.sat, row.pos]));
  const base = side("base_code_m", "base_phase_m");
  const arc = (rover) => [{ base, rover, satellitePositionsM: positions }];
  const rover = side("rover_code_m", "rover_phase_m");
  const scales = (value) => Object.fromEntries(rows.map((row) => [row.sat, value]));
  const config = {
    baseM: fixtureJson("rtk_wtzr.json").base_arp_m,
    model: { codeSigmaM: 0.3, phaseSigmaM: 0.003, sagnac: true, stochastic: "simple" },
    wavelengthsM: scales(299792458 / 1575.42e6),
    offsetsM: scales(0),
    baselinePriorSigmaM: 100,
    ambiguityPriorSigmaM: 1000,
  };
  s.solveRtkArc(arc(rover), config);
  assert.throws(
    () => s.solveRtkArc(arc([...rover, rover[0]]), config),
    new RegExp(`names satellite ${rover[0].satelliteId} twice in one epoch`),
  );
});

test("the geometry of protection levels", () => {
  const directions = [
    [15, 15],
    [80, 70],
    [155, 25],
    [230, 55],
    [310, 35],
    [15, 80],
  ];
  const receiver = new s.Wgs84Geodetic(0, 0, 0);
  const geometry = (ids) => ({
    rows: directions.map(([azimuthDeg, elevationDeg], index) => ({
      id: ids[index],
      lineOfSight: s.lineOfSightFromAzElDeg(azimuthDeg, elevationDeg, receiver),
      system: "G",
      elevationRad: (elevationDeg * Math.PI) / 180,
    })),
    receiver: { latRad: 0, lonRad: 0, heightM: 0 },
    clockSystems: ["G"],
  });
  const ids = ["G01", "G02", "G03", "G04", "G05", "G06"];
  const model = new s.SbasErrorModel(ids.map((id) => ({ id, sigmaM: 1 })));
  const levels = (names) =>
    s.sbasProtectionLevels(geometry(names), model, s.SbasKMultipliers.precisionApproach());
  assert.ok(levels(ids).hplM > 0);
  assert.throws(() => levels([...ids.slice(0, 5), "G01"]), {
    name: "TypeError",
    message: "insufficient SBAS protection-level geometry",
  });
});
