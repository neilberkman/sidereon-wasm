import { test } from "node:test";
import assert from "node:assert/strict";

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

import {
  AraimAlgorithm,
  araim,
  araimDetailed,
  araimFaultModes,
  araimLpv200Allocation,
  FaultModeStatus,
  loadSp3,
  RaimWeights,
  raim,
  raimForSolution,
} from "../pkg-node/sidereon.js";
import { coreGoldens, f64Bits, hexToF64 } from "./helpers.mjs";

const here = (rel) => fileURLToPath(new URL(rel, import.meta.url));

function thrownBy(fn) {
  try {
    fn();
  } catch (error) {
    return error;
  }
  assert.fail("expected function to throw");
}

const close = (actual, expected, tol, label) =>
  assert.ok(Math.abs(actual - expected) <= tol, `${label}: ${actual} vs ${expected}`);

test("direct raim runs over post-fit residual lists", () => {
  const input = {
    usedSats: ["G01", "G02", "G03", "G04", "G05", "G06"],
    residualsM: [0.2, -0.1, 0.3, 0.2, 9.0, -0.2],
  };
  const result = raim(input, { pFa: 1e-3, weights: { isUnit: true } });

  assert.equal(result.faultDetected, true);
  close(result.testStatistic, 81.22, 1e-12, "test statistic");
  assert.equal(result.dof, 2);
  assert.equal(result.testable, true);
  assert.equal(result.worstSat, "G05");
  close(result.reducedChiSquare, 40.61, 1e-12, "reduced chi-square");
  close(result.rmsM, Math.sqrt(81.22 / 6), 1e-12, "RMS residual");
  assert.equal(result.normalizedResiduals.G05, 9.0);
});

test("raw RAIM reports typed variance errors and accepts all explicit weight modes", () => {
  const input = {
    usedSats: ["G01", "G02", "G03", "G04", "G05", "G06"],
    residualsM: [0.2, -0.1, 0.3, 0.2, 9.0, -0.2],
  };
  const missing = thrownBy(() => raim(input));
  assert.equal(missing.detail.kind, "MISSING_VARIANCES");
  const invalid = thrownBy(() => raim({ ...input, variancesM2: [1] }));
  assert.equal(invalid.detail.kind, "INVALID_VARIANCE");
  const invalidWeight = thrownBy(() => raim(input, { weights: { G01: 0 } }));
  assert.equal(invalidWeight.detail.kind, "INVALID_WEIGHT");
  const result = raim(input, { weights: { isUnit: true } });
  assert.equal(result.faultDetected, true);
  assert.equal(result.normalizedResiduals.G05, 9.0);
  assert.equal(raim(input, { weightsMode: "unit" }).faultDetected, true);
  assert.equal(raim(input, { weights: "unit" }).faultDetected, true);
  for (const options of [
    { weights: "bySatellite" },
    { weightsMode: "bySatellite" },
    { weights: {} },
    { weightEntries: [] },
  ]) {
    const empty = thrownBy(() => raim(input, options));
    assert.ok(empty instanceof TypeError, JSON.stringify(options));
    assert.match(empty.message, /weight for every used satellite/);
  }
  assert.equal(raim({ ...input, variancesM2: [1, 1, 1, 1, 1, 1] }).testable, true);
  assert.equal(
    raim({ ...input, variancesM2: [1, 1, 1, 1, 1, 1] }, { weights: "solution" }).testable,
    true,
  );
  const invalidProbability = thrownBy(() => raim(input, { weightsMode: "unit", pFa: 0 }));
  assert.equal(invalidProbability.detail.kind, "INVALID_PROBABILITY");
});

test("direct raim builds weights from elevation and cn0 entries", () => {
  const input = {
    usedSats: ["G01", "G02", "G03", "G04", "G05", "G06"],
    residualsM: [0.2, -0.1, 0.3, 0.2, 2.0, -0.2],
  };
  const result = raim(input, {
    pFa: 1e-3,
    weightEntries: [
      { satelliteId: "G01", elevationDeg: 75.0, cn0Dbhz: 48.0 },
      { satelliteId: "G02", elevationDeg: 65.0, cn0Dbhz: 47.0 },
      { satelliteId: "G03", elevationDeg: 55.0, cn0Dbhz: 46.0 },
      { satelliteId: "G04", elevationDeg: 45.0, cn0Dbhz: 45.0 },
      { satelliteId: "G05", elevationDeg: 35.0, cn0Dbhz: 44.0 },
      { satelliteId: "G06", elevationDeg: 25.0, cn0Dbhz: 43.0 },
    ],
    varianceOptions: { model: "elevation_cn0" },
  });

  assert.equal(result.dof, 2);
  assert.equal(result.worstSat, "G05");
  assert.ok(Number.isFinite(result.testStatistic));
  assert.ok(result.normalizedResiduals.G05 > input.residualsM[4]);

  const weighted = raim(input, {
    weights: RaimWeights.bySatellite(input.usedSats, Float64Array.of(1, 1, 1, 1, 4, 1)),
  });
  close(weighted.testStatistic, 16.22, 1e-12, "class weight statistic");
  assert.equal(weighted.normalizedResiduals.G05, 4.0);
  assert.throws(
    () => raim(input, { weights: RaimWeights.bySatellite(["G05"], Float64Array.of(4)) }),
    (error) => error.detail.kind === "INVALID_WEIGHT",
  );
  const solutionMode = RaimWeights.solution();
  assert.equal(solutionMode.isSolution, true);
  const solutionWeighted = raim(
    { ...input, variancesM2: [4, 4, 4, 4, 4, 4] },
    { weights: solutionMode },
  );
  assert.equal(solutionWeighted.testable, true);
  close(solutionWeighted.testStatistic, 4.22 / 4, 1e-12, "solution variance weights");
});

test("raimForSolution runs over a real SPP solution", () => {
  // Geometric ranges without light time or the relativistic clock term at a
  // real receiver, and the engine's RAIM result over their SPP solve, all
  // reproduced natively by test/golden-gen.
  const ref = coreGoldens().raimSolution;
  const sp3 = loadSp3(
    readFileSync(here("./fixtures/sp3/GBM0MGXRAP_20201770000_01D_05M_ORB_120epoch.sp3")),
  );
  const tRx = sp3.epochsJ2000Seconds()[12];
  assert.equal(f64Bits(tRx), BigInt(ref.tRxJ2000S));
  const rx = [3582105.291, 532589.7313, 5232754.8054];
  const observations = ref.observations.map((o) => ({
    satelliteId: o.satelliteId,
    pseudorangeM: hexToF64(o.pseudorangeM),
  }));
  const solution = sp3.solveSpp({
    observations,
    tRxJ2000S: tRx,
    tRxSecondOfDayS: 3600,
    dayOfYear: 177,
    initialGuess: [rx[0], rx[1], rx[2], 0],
    corrections: { ionosphere: false, troposphere: false },
  });
  assert.equal(solution.usedSats.length, ref.usedSatCount);

  const result = raimForSolution(solution, { pFa: 1e-3 });
  assert.equal(result.faultDetected, ref.faultDetected);
  assert.equal(result.dof, ref.dof);
  assert.equal(result.dof, solution.usedSats.length - 4);
  assert.equal(result.worstSat, ref.worstSat);
  assert.equal(f64Bits(result.testStatistic), BigInt(ref.testStatistic));
  assert.equal(raimForSolution(solution, { weights: RaimWeights.unit() }).testable, true);
  assert.equal(raimForSolution(solution, { weightsMode: "unit" }).testable, true);
  assert.throws(() => raimForSolution(solution, { weightsMode: "bySatellite" }), TypeError);
  assert.equal(raimForSolution(solution).testable, true);
});

test("RaimWeights rejects invalid entries with a typed core quality kind", () => {
  assert.throws(
    () => RaimWeights.bySatellite(["G01"], Float64Array.from([0])),
    (error) => error instanceof RangeError && error.detail.kind === "INVALID_WEIGHT",
  );
  assert.throws(
    () =>
      raim(
        {
          usedSats: ["G01", "G02", "G03", "G04", "G05", "G06"],
          residualsM: [0.2],
        },
        { weightsMode: "unit" },
      ),
    (error) => error instanceof TypeError && error.detail.kind === "INVALID_RESIDUALS",
  );
});

const WG_C_ROWS = [
  ["G01", "GPS", [0.0225, 0.9951, -0.0966], 3.8865, 3.574],
  ["G02", "GPS", [0.675, -0.69, -0.2612], 1.4377, 1.1252],
  ["G03", "GPS", [0.0723, -0.6601, -0.7477], 0.8604, 0.5479],
  ["G04", "GPS", [-0.9398, 0.2553, -0.2269], 1.6383, 1.3258],
  ["G05", "GPS", [-0.5907, -0.7539, -0.2877], 1.3229, 1.0104],
  ["E01", "Galileo", [-0.3236, -0.0354, -0.9455], 0.8434, 0.5309],
  ["E02", "Galileo", [-0.6748, 0.4356, -0.5957], 0.8963, 0.5838],
  ["E03", "Galileo", [0.0938, -0.7004, -0.7075], 0.8669, 0.5544],
  ["E04", "Galileo", [0.5571, 0.3088, -0.7709], 0.8573, 0.5448],
  ["E05", "Galileo", [0.6622, 0.6958, -0.278], 1.3616, 1.0491],
];

function wgCGeometry() {
  const elevation = (cAccM2) => {
    const sigmaUre = 0.5;
    const a = 0.3;
    const b = 0.3;
    return Math.asin(Math.sqrt((b * b) / (cAccM2 - sigmaUre * sigmaUre - a * a)));
  };
  return {
    receiver: { latRad: 0, lonRad: 0, heightM: 0 },
    clockSystems: ["GPS", "Galileo"],
    rows: WG_C_ROWS.map(([id, system, designEnu, , cAccM2]) => {
      const east = -designEnu[0];
      const north = -designEnu[1];
      const up = -designEnu[2];
      return {
        id,
        system,
        lineOfSight: [up, east, north],
        elevationRad: elevation(cAccM2),
      };
    }),
  };
}

function wgCIsm() {
  const model = {
    sigmaUraM: 0.75,
    sigmaUreM: 0.5,
    bNomM: 0.5,
    pSat: 1e-5,
  };
  return {
    constellations: [
      { system: "GPS", pConst: 1e-4, defaultSat: model },
      { system: "Galileo", pConst: 1e-4, defaultSat: model },
    ],
    satellites: WG_C_ROWS.map(([id, , , cIntM2, cAccM2]) => ({
      id,
      sigmaUraM: 0.75,
      sigmaUreM: 0.5,
      bNomM: 0.5,
      pSat: 1e-5,
      effectiveSigmaIntM: Math.sqrt(cIntM2),
      effectiveSigmaAccM: Math.sqrt(cAccM2),
    })),
  };
}

test("direct araim returns protection levels from geometry", () => {
  const result = araim(wgCGeometry(), wgCIsm(), araimLpv200Allocation());

  assert.equal(result.available, true);
  assert.equal(result.availability, true);
  close(result.hplM, 14.5, 0.1, "HPL m");
  close(result.vplM, 19.2, 0.1, "VPL m");
  close(result.sigmaAccHM, 0.8695570268695054, 1e-12, "horizontal accuracy sigma m");
  close(result.sigmaAccVM, 1.47, 0.02, "vertical accuracy sigma m");
});

function sparseGpsGeometry() {
  const s = 1 / Math.sqrt(3);
  return {
    receiver: { latRad: 0, lonRad: 0, heightM: 0 },
    clockSystems: ["GPS"],
    rows: [
      { id: "G01", lineOfSight: [s, s, s], elevationRad: Math.PI / 2 },
      { id: "G02", lineOfSight: [s, -s, -s], elevationRad: Math.PI / 2 },
      { id: "G03", lineOfSight: [-s, s, -s], elevationRad: Math.PI / 2 },
      { id: "G04", lineOfSight: [-s, -s, s], elevationRad: Math.PI / 2 },
    ],
  };
}

function sparseGpsIsm() {
  return {
    constellations: [
      {
        system: "GPS",
        pConst: 0,
        defaultSat: { sigmaUraM: 0.75, sigmaUreM: 0.5, bNomM: 0.75, pSat: 1e-5 },
      },
    ],
  };
}

test("direct araim returns unavailable for sparse GPS geometry", () => {
  const result = araim(sparseGpsGeometry(), sparseGpsIsm(), araimLpv200Allocation());

  assert.equal(result.available, false);
  assert.equal(result.availability, false);
  assert.equal(result.hplM, Infinity);
  assert.equal(result.vplM, Infinity);
});

test("a subset with all satellites at one elevation is not monitorable", () => {
  const row = (number, azimuthDeg, elevationDeg) => {
    const [az, el] = [azimuthDeg, elevationDeg].map((deg) => (deg * Math.PI) / 180);
    return {
      id: `G0${number}`,
      lineOfSight: [Math.sin(el), Math.cos(el) * Math.sin(az), Math.cos(el) * Math.cos(az)],
      elevationRad: el,
    };
  };
  const geometry = {
    receiver: { latRad: 0, lonRad: 0, heightM: 0 },
    clockSystems: ["GPS"],
    rows: [0, 50, 110, 170, 230, 310].map((az, index) => row(index + 1, az, 35)),
  };
  geometry.rows.push(row(7, 80, 90));
  for (const rows of [geometry.rows, geometry.rows.toReversed()]) {
    const { result, modeStatuses } = araimDetailed(
      { ...geometry, rows },
      sparseGpsIsm(),
      araimLpv200Allocation(),
      AraimAlgorithm.Conservative,
    );
    assert.equal(result.available, false);
    assert.equal(result.hplM, Infinity);
    assert.equal(result.vplM, Infinity);
    const mode = result.faultModes.findIndex(({ excluded }) => excluded.join() === "G07");
    const { monitorable, sigmaIntEnuM, biasEnuM, thresholdEnuM } = result.faultModes[mode];
    assert.equal(monitorable, false);
    for (const values of [sigmaIntEnuM, biasEnuM, thresholdEnuM]) {
      assert.deepEqual([...values], [Infinity, Infinity, Infinity]);
    }
    assert.equal(modeStatuses[mode], FaultModeStatus.Unmonitorable);
    const others = result.faultModes.filter(({ excluded }) => excluded.join() !== "G07");
    assert.ok(others.some((other) => other.excluded.length === 1 && other.monitorable));
  }
});

test("ARAIM results do not depend on the order of the satellites", () => {
  const geometry = wgCGeometry();
  const reversed = { ...geometry, rows: geometry.rows.toReversed() };
  const allocation = araimLpv200Allocation();
  for (const algorithm of [
    AraimAlgorithm.Conservative,
    AraimAlgorithm.AddFirstPass,
    AraimAlgorithm.MaastAutomatic,
  ]) {
    assert.deepEqual(
      araimDetailed(reversed, wgCIsm(), allocation, algorithm),
      araimDetailed(geometry, wgCIsm(), allocation, algorithm),
    );
  }
  assert.deepEqual(
    araimFaultModes(reversed, wgCIsm(), allocation),
    araimFaultModes(geometry, wgCIsm(), allocation),
  );
});

test("ARAIM refuses an accuracy sigma above the integrity sigma", () => {
  const ism = wgCIsm();
  ism.satellites[0].effectiveSigmaAccM = 1.001 * ism.satellites[0].effectiveSigmaIntM;
  const error = thrownBy(() => araim(wgCGeometry(), ism, araimLpv200Allocation()));
  assert.equal(error.detail.kind, "invalidIsm");
});

test("a list of fault modes beyond the memory throws and leaves the module usable", () => {
  const systems = { G: "GPS", E: "Galileo", C: "BeiDou" };
  const rows = Object.entries(systems).flatMap(([letter, system]) =>
    Array.from({ length: 33 }, (_, index) => ({
      id: `${letter}${String(index + 1).padStart(2, "0")}`,
      system,
      lineOfSight: [0.6, 0.8 * Math.sin(index), 0.8 * Math.cos(index)],
      elevationRad: 0.6,
    })),
  );
  const geometry = {
    receiver: { latRad: 0, lonRad: 0, heightM: 0 },
    clockSystems: Object.values(systems),
    rows,
  };
  const model = { sigmaUraM: 0.75, sigmaUreM: 0.5, bNomM: 0.5, pSat: 0.5 };
  const ism = {
    constellations: Object.values(systems).map((system) => ({
      system,
      pConst: 1e-4,
      defaultSat: model,
    })),
  };
  const allocation = { ...araimLpv200Allocation(), pThresholdUnmonitored: 0, maxFaultOrder: 90 };
  for (const call of [araimFaultModes, araim]) {
    assert.equal(thrownBy(() => call(geometry, ism, allocation)).detail?.kind, "numericalFailure");
  }
  assert.equal(araim(wgCGeometry(), wgCIsm(), araimLpv200Allocation()).available, true);
});

test("direct araim reports a clear bad lineOfSight length", () => {
  const geometry = sparseGpsGeometry();
  geometry.rows[0] = { ...geometry.rows[0], lineOfSight: [1, 0] };

  assert.throws(
    () => araim(geometry, sparseGpsIsm(), araimLpv200Allocation()),
    /lineOfSight|length 3|array of length 3/,
  );
});
