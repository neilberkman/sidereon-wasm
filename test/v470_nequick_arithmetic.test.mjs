// NeQuick-G in exact (default) and fast arithmetic: the direct calls and every
// solve that can evaluate it have the bits of the engine's own calls.

import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

import * as s from "../pkg-node/sidereon.js";

const FIXTURES = join(dirname(fileURLToPath(import.meta.url)), "fixtures");
const fixture = (name) => readFileSync(join(FIXTURES, name));
const golden = JSON.parse(fixture("v470_goldens.json")).nequickGArithmetic;

const L1_HZ = 1575.42e6;
const RAY = {
  ai0: 63.7,
  ai1: 0.12,
  ai2: 0.004,
  month: 6,
  utcHours: 12,
  stationLonDeg: 12.5,
  stationLatDeg: 41.9,
  stationHeightM: 50,
  satelliteLonDeg: 40,
  satelliteLatDeg: 20,
  satelliteHeightM: 23_222_000,
};
// Absent is exact.
const CHOICES = [
  [{}, "exact"],
  [{ nequickGArithmetic: undefined }, "exact"],
  [{ nequickGArithmetic: null }, "exact"],
  [{ nequickGArithmetic: "exact" }, "exact"],
  [{ nequickGArithmetic: "fast" }, "fast"],
];
const UNKNOWN = ["double", "Fast", "", 1, true, ["fast"], { fast: null }, { exact: undefined }];

function hex(value) {
  const view = new DataView(new ArrayBuffer(8));
  view.setFloat64(0, value);
  return view.getBigUint64(0).toString(16).padStart(16, "0");
}
const hexes = (values) => Array.from(values, hex);

const nav = s.loadRinexNav(fixture("nav/ESBC00DNK_R_20201770000_01D_MN.rnx"));
nav.setSelectionPolicy(s.BroadcastSelectionPolicy.RtklibNearestReference);
const sp3Bytes = fixture("sp3/COD0MGXFIN_20201770000_01D_05M_ORB.SP3");
const sp3 = s.loadSp3(sp3Bytes);
const obs = s.parseRinexObs(fixture("obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx"));

// The reference solves have the troposphere model and the choice of broadcast
// records of RTKLIB.
const troposphereModel = "rtklib";

// The second epoch with the satellites of the golden solves. `label` is the
// civil label, with which solveBroadcast takes the exact epoch.
const { label, request } = (() => {
  const row = s.sppInputsFromRinexObs(nav, obs, {
    galileoIonosphere: "nequickG",
    troposphereModel,
  })[1];
  const { epoch, epochIndex, ...rest } = row;
  assert.equal(epochIndex, 1);
  const observations = rest.observations.filter((o) => golden.satellites.includes(o.satelliteId));
  assert.deepEqual(
    observations.map((o) => o.satelliteId),
    golden.satellites,
  );
  return { label: epoch, request: { ...rest, observations } };
})();
const receiveEpoch = s.ExactEpoch.fromJ2000Seconds(request.tRxJ2000S);
const placement = {
  pseudorangesM: request.observations.map((o) => [o.satelliteId, o.pseudorangeM]),
};
const doppler = { earthRotation: "rangeDerivative" };

const solved = (solution) => ({
  positionHex: hexes(solution.positionM),
  clockHex: hex(solution.rxClockS),
  variancesHex: hexes(solution.pseudorangeVariancesM2),
});
const solvedStatic = (solution) => ({
  positionHex: hexes(solution.positionM),
  baseWeightsHex: solution.residuals.map((row) => hex(row.baseWeight)),
});

// [call, golden solve, call with one request]
const SOLVES = [
  ["solveBroadcast", "broadcast", (r) => solved(nav.solveBroadcast(r))],
  [
    "solveBroadcast with the civil label",
    "broadcastExactEpoch",
    (r) => solved(nav.solveBroadcast({ ...r, epoch: label })),
  ],
  ["Sp3.solveSpp", "sp3", (r) => solved(sp3.solveSpp(r))],
  ["solveSppBatch", "sp3", (r) => solved(sp3.solveSppBatch([r]).solution(0))],
  [
    "solveWithExactEpoch",
    "sp3ExactEpoch",
    (r) => solved(s.solveWithExactEpoch(sp3, r, receiveEpoch)),
  ],
  [
    "solveSppWithSsrExactEpoch",
    "ssrExactEpoch",
    (r) =>
      solved(
        s.solveSppWithSsrExactEpoch(nav, new s.SsrCorrectionStore(), r, receiveEpoch, true, null),
      ),
  ],
  [
    "solveSppSbas",
    "sbas",
    (r) => solved(s.solveSppSbas(nav, new s.SbasCorrectionStore(), "S29", r, "mixedAugmentation")),
  ],
  [
    "Sp3.solveSppWithPlacementPseudoranges",
    "sp3Placement",
    (r) => solved(sp3.solveSppWithPlacementPseudoranges(r, placement)),
  ],
  [
    "BroadcastEphemeris.solveSppWithPlacementPseudoranges",
    "broadcastPlacement",
    (r) => solved(nav.solveSppWithPlacementPseudoranges(r, placement)),
  ],
  [
    "solveSppWithPlacementPseudoranges",
    "broadcastPlacement",
    (r) => solved(s.solveSppWithPlacementPseudoranges(nav.asEphemerisSource(), r, placement)),
  ],
  [
    "Sp3.solveSppWithDopplerVelocity",
    "sp3Doppler",
    (r) => solved(sp3.solveSppWithDopplerVelocity(r, []).receiver),
  ],
  [
    "Sp3.solveSppWithDopplerVelocityWithOptions",
    "sp3Doppler",
    (r) => solved(sp3.solveSppWithDopplerVelocityWithOptions(r, [], doppler).receiver),
  ],
  [
    "BroadcastEphemeris.solveSppWithDopplerVelocityWithOptions",
    "broadcastDoppler",
    (r) => solved(nav.solveSppWithDopplerVelocityWithOptions(r, [], doppler).receiver),
  ],
  [
    "solveSppWithDopplerVelocityWithOptions",
    "sp3Doppler",
    (r) =>
      solved(
        s.solveSppWithDopplerVelocityWithOptions(sp3.asEphemerisSource(), r, [], doppler).receiver,
      ),
  ],
  ["Sp3.fde", "sp3Fde", (r) => solved(sp3.fde(r).solution)],
  ["BroadcastEphemeris.fde", "broadcastFde", (r) => solved(nav.fde(r).solution)],
  [
    "Sp3.sppRobustFdeDriver",
    "sp3RobustFde",
    (r) => solved(sp3.sppRobustFdeDriver({ ...r, robust: {} }).solution),
  ],
  [
    "solveWithFallback on SP3",
    "fallbackPrecise",
    (r) =>
      solved(s.solveWithFallback([s.loadSp3(sp3Bytes)], nav, r, { maxStalenessDays: 3 }).solution),
  ],
  [
    "solveWithFallback on broadcast",
    "fallbackBroadcast",
    (r) => solved(s.solveWithFallback([], nav, r, { maxStalenessDays: 3 }).solution),
  ],
  ["Sp3.solveStatic", "static", (r) => solvedStatic(sp3.solveStatic([r]))],
  ["solveStatic", "static", (r) => solvedStatic(s.solveStatic(sp3, [r]))],
];

test("nequickGStecTecu and nequickGDelayM take the arithmetic, exact by default", () => {
  assert.notDeepEqual(golden.direct.exact, golden.direct.fast);
  for (const [choice, name] of CHOICES) {
    const ray = { ...RAY, ...choice };
    assert.deepEqual(
      { stecHex: hex(s.nequickGStecTecu(ray)), delayL1Hex: hex(s.nequickGDelayM(ray, L1_HZ)) },
      golden.direct[name],
      `${name} ${JSON.stringify(choice)}`,
    );
  }
  for (const nequickGArithmetic of UNKNOWN) {
    const ray = { ...RAY, nequickGArithmetic };
    assert.throws(() => s.nequickGStecTecu(ray), TypeError);
    assert.throws(() => s.nequickGDelayM(ray, L1_HZ), TypeError);
  }
});

for (const [call, name, solve] of SOLVES) {
  test(`${call} takes the NeQuick-G arithmetic, exact by default`, () => {
    assert.notDeepEqual(golden.solves.exact[name], golden.solves.fast[name]);
    for (const [choice, arithmetic] of CHOICES) {
      assert.deepEqual(
        solve({ ...request, ...choice }),
        golden.solves[arithmetic][name],
        JSON.stringify(choice),
      );
    }
    for (const nequickGArithmetic of UNKNOWN) {
      assert.throws(() => solve({ ...request, nequickGArithmetic }), TypeError);
    }
  });
}

test("each epoch of a batch keeps its own arithmetic", () => {
  const batch = sp3.solveSppBatch([
    { ...request, nequickGArithmetic: "fast" },
    request,
    { ...request, nequickGArithmetic: "fast" },
  ]);
  for (const [index, name] of ["fast", "exact", "fast"].entries()) {
    assert.deepEqual(solved(batch.solution(index)), golden.solves[name].sp3);
  }
});

test("a static solve has the arithmetic of its options or of its epochs", () => {
  const fast = { ...request, nequickGArithmetic: "fast" };
  for (const [epoch, option, name] of [
    [request, "fast", "fast"],
    [fast, undefined, "fast"],
    [fast, "fast", "fast"],
  ]) {
    assert.deepEqual(
      solvedStatic(sp3.solveStatic([epoch], { nequickGArithmetic: option })),
      golden.solves[name].static,
    );
  }
  const exact = { ...request, nequickGArithmetic: "exact" };
  for (const [epochs, option] of [
    [[exact, fast], undefined],
    [[fast], "exact"],
  ])
    assert.throws(() => sp3.solveStatic(epochs, { nequickGArithmetic: option }), {
      name: "TypeError",
      message: /different nequickGArithmetic values|options\.nequickGArithmetic differs/,
    });
  assert.throws(() => sp3.solveStatic([request], { nequickGArithmetic: "double" }), TypeError);
});

test("batch options replace the arithmetic of the epochs", () => {
  const fast = { ...request, nequickGArithmetic: "fast" };
  for (const [nequickGArithmetic, names] of [
    ["fast", ["fast", "fast"]],
    ["exact", ["exact", "exact"]],
    [undefined, ["exact", "fast"]],
    [null, ["exact", "fast"]],
  ]) {
    using batch = sp3.solveSppBatch([request, fast], { nequickGArithmetic });
    for (const [index, name] of names.entries()) {
      assert.deepEqual(solved(batch.solution(index)), golden.solves[name].sp3);
    }
  }
  for (const nequickGArithmetic of UNKNOWN) {
    assert.throws(() => sp3.solveSppBatch([request], { nequickGArithmetic }), TypeError);
  }
});

test("the solve options of the RINEX solve replace the arithmetic of its RINEX options", () => {
  const run = (inRinex, inSolve) => {
    using batch = s.solveSppFromRinexObs(
      nav,
      obs,
      {
        galileoIonosphere: "nequickG",
        troposphereModel,
        satellites: golden.satellites,
        nequickGArithmetic: inRinex,
      },
      { nequickGArithmetic: inSolve },
    );
    return solved(batch.solution(1));
  };
  for (const [inRinex, inSolve, name] of [
    [undefined, "fast", "fast"],
    ["fast", "exact", "exact"],
    ["fast", undefined, "fast"],
  ]) {
    assert.deepEqual(run(inRinex, inSolve), golden.solves[name].rinex, `${inRinex} ${inSolve}`);
  }
  for (const unknown of UNKNOWN) {
    assert.throws(() => run("fast", unknown), TypeError);
  }
});

test("objects that have no use for the arithmetic refuse it", () => {
  const stray = { nequickGArithmetic: "fast" };
  const refused = { name: "TypeError", message: /nequickGArithmetic/ };
  const corrections = { ionosphere: true, troposphere: true, ...stray };
  const calls = {
    "SPP corrections": () => sp3.solveSpp({ ...request, corrections }),
    "fault exclusion corrections": () => sp3.fde({ ...request, corrections }),
    "RINEX corrections": () => s.solveSppFromRinexObs(nav, obs, { corrections }),
    placement: () => sp3.solveSppWithPlacementPseudoranges(request, { ...placement, ...stray }),
    Doppler: () => sp3.solveSppWithDopplerVelocityWithOptions(request, [], stray),
    validation: () => sp3.solveSpp({ ...request, validation: stray }),
    "fallback policy": () => s.solveWithFallback([], nav, request, stray),
  };
  for (const [name, call] of Object.entries(calls)) assert.throws(call, refused, name);
});

test("the RINEX solve takes the arithmetic with its NeQuick-G model", () => {
  const options = {
    galileoIonosphere: "nequickG",
    troposphereModel,
    satellites: golden.satellites,
  };
  const run = (choice) => {
    using batch = s.solveSppFromRinexObs(nav, obs, { ...options, ...choice });
    return solved(batch.solution(1));
  };
  assert.notDeepEqual(golden.solves.exact.rinex, golden.solves.fast.rinex);
  for (const [choice, name] of CHOICES) {
    assert.deepEqual(run(choice), golden.solves[name].rinex, JSON.stringify(choice));
  }
  // GPS Klobuchar does not evaluate NeQuick-G.
  assert.throws(() => run({ galileoIonosphere: "gpsKlobuchar", nequickGArithmetic: "fast" }), {
    name: "TypeError",
    message: /nequickGArithmetic has no effect/,
  });
  run({ galileoIonosphere: "gpsKlobuchar", nequickGArithmetic: "exact" });
  // The model left out takes the coefficients of the product.
  for (const [choice, name] of CHOICES) {
    assert.deepEqual(
      run({ galileoIonosphere: undefined, ...choice }),
      golden.solves[name].rinex,
      JSON.stringify(choice),
    );
  }
  for (const nequickGArithmetic of UNKNOWN) {
    assert.throws(() => run({ nequickGArithmetic }), TypeError);
  }
});

test("assembled rows do not carry the arithmetic", () => {
  const assemble = (nequickGArithmetic) =>
    s.sppInputsFromRinexObs(nav, obs, { galileoIonosphere: "nequickG", nequickGArithmetic });
  assert.deepEqual(assemble("fast"), assemble("exact"));
  assert.throws(() => assemble("double"), TypeError);
});

test("solves that do not evaluate NeQuick-G refuse the option", () => {
  const refused = { name: "TypeError", message: /unknown .* property 'nequickGArithmetic'/ };
  assert.throws(() => sp3.dgnssSolve({ nequickGArithmetic: "fast" }), refused);
  assert.throws(
    () =>
      s.solveRtklib(
        nav,
        { observations: request.observations, nequickGArithmetic: "fast" },
        s.RtklibEpoch.fromCivil(2020, 6, 25, 0, 0, 30),
      ),
    refused,
  );
});
