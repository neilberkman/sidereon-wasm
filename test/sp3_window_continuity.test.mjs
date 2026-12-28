import { test } from "node:test";
import assert from "node:assert/strict";

import { fixture, fixtureJson } from "./helpers.mjs";
import { loadSp3, mergeSp3 } from "../pkg-node/sidereon.js";

const encode = new TextEncoder();
const intervalS = 300;
const dayStartGpsS = 432_000;

function seriesSp3(startSecondOfDay, count, globalIndex, offsetKm) {
  const startHour = Math.floor(startSecondOfDay / 3_600);
  const startMinute = Math.floor((startSecondOfDay % 3_600) / 60);
  const lines = [
    `#cP2020  6 25 ${String(startHour).padStart(2)} ${String(startMinute).padStart(2)}  0.00000000${String(count).padStart(8)} ORBIT IGS20 FIT  TST`,
    `## 2111 ${(dayStartGpsS + startSecondOfDay).toFixed(8).padStart(15)}   300.00000000 59025 ${(startSecondOfDay / 86_400).toFixed(13)}`,
    "+    1   G01  0  0  0  0  0  0  0  0  0  0  0  0  0  0  0  0",
    "++         0  0  0  0  0  0  0  0  0  0  0  0  0  0  0  0  0",
    "%c G  cc GPS ccc cccc cccc cccc cccc ccccc ccccc ccccc ccccc",
    "%c cc cc ccc ccc cccc cccc cccc cccc ccccc ccccc ccccc ccccc",
    "%f  1.2500000  1.025000000  0.00000000000  0.000000000000000",
    "%f  0.0000000  0.000000000  0.00000000000  0.000000000000000",
    "%i    0    0    0    0      0      0      0      0         0",
    "%i    0    0    0    0      0      0      0      0         0",
    "/* WINDOW CONTINUITY MAPPING FIXTURE",
  ];

  for (let index = 0; index < count; index++) {
    const secondOfDay = startSecondOfDay + index * intervalS;
    const hour = Math.floor(secondOfDay / 3_600);
    const minute = Math.floor((secondOfDay % 3_600) / 60);
    const second = secondOfDay % 60;
    const xKm = 20_000 + globalIndex + index + offsetKm;
    lines.push(
      `*  2020  6 25 ${String(hour).padStart(2)} ${String(minute).padStart(2)} ${second.toFixed(8).padStart(11)}`,
    );
    lines.push(
      `PG01${xKm.toFixed(6).padStart(14)}${(-12_000).toFixed(6).padStart(14)}${(8_000).toFixed(6).padStart(14)}${(100).toFixed(6).padStart(14)}`,
    );
  }
  lines.push("EOF");
  return loadSp3(encode.encode(`${lines.join("\n")}\n`));
}

function seamProducts() {
  return [seriesSp3(9 * 3_600 + 30 * 60, 30, 0, 0), seriesSp3(12 * 3_600, 30, 30, 3_000)];
}

test("window continuity maps inside-day, straddling, and stencil-boundary cases", () => {
  const [first, second] = seamProducts();
  const seam = first.epochsJ2000Seconds().at(-1);
  const { sp3: product, report } = mergeSp3([first, second], {
    combine: "precedence",
    minAgree: 1,
    verifyContinuity: { orbitClass: "meo_gnss", residualToleranceM: null },
  });

  const stencil = fixtureJson("sp3_bodies.json").fiveMinuteStencil;
  assert.deepEqual(product.stencilExtent(), stencil);

  const insideOneDay = report.continuityVerdict(seam - 7_200, seam - 3_600);
  assert.equal(insideOneDay.decision, "accept");
  assert.equal(insideOneDay.accepted, true);
  assert.deepEqual(insideOneDay.influencingDefects, []);
  assert.equal(insideOneDay.allDefects.length, 1);
  assert.equal(insideOneDay.allSplices.length, 1);

  const straddling = report.continuityVerdict(seam - 600, seam + 600);
  assert.equal(straddling.decision, "refuse");
  assert.equal(straddling.accepted, false);
  assert.equal(straddling.influencingDefects.length, 1);
  assert.equal(straddling.influencingSplices.length, 1);
  assert.equal(straddling.influencingDefects[0].kind, "speed_bound");
  assert.deepEqual(straddling.influencingSplices[0].fromSources, [0]);
  assert.deepEqual(straddling.influencingSplices[0].toSources, [1]);
  assert.deepEqual(straddling.influencingViolations, straddling.influencingSplices);
  assert.deepEqual(insideOneDay.influencingViolations, []);

  // A merge verdict reads the nodes the window's interpolations select, as
  // RTKLIB pephpos selects them: the last node strictly before the query and
  // five either side of it. A window ending on the node five before the seam
  // reaches the node before the seam; any later end reaches the seam record,
  // a pair end of the violation. The stencil extent no longer decides a merge
  // verdict, so a window ending at it is accepted.
  const atStencilExtent = report.continuityVerdict(seam - 7_200, seam - stencil.beforeS);
  assert.equal(atStencilExtent.decision, "accept");

  const missesSeam = report.continuityVerdict(seam - 7_200, seam - 5 * intervalS);
  assert.equal(missesSeam.decision, "accept");

  const reachesSeam = report.continuityVerdict(seam - 7_200, seam - 5 * intervalS + 0.001);
  assert.equal(reachesSeam.decision, "refuse");

  // The nodes those verdicts read: the window ending five nodes before the
  // seam reaches the node before it, and any later end reaches the seam
  // record. They are the merged product's own node selection.
  const missNodes = report.continuitySelectedNodes("G01", seam - 7_200, seam - 5 * intervalS);
  assert.equal(missNodes.at(-1), seam - intervalS);
  const reachNodes = report.continuitySelectedNodes(
    "G01",
    seam - 7_200,
    seam - 5 * intervalS + 0.001,
  );
  assert.equal(reachNodes.at(-1), seam);
  assert.deepEqual(
    reachNodes,
    product.selectedNodes("G01", seam - 7_200, seam - 5 * intervalS + 0.001),
  );
  assert.ok(reachNodes.every((node, i) => i === 0 || reachNodes[i - 1] < node));

  const direct = product.continuityVerdict(seam - 600, seam + 600, "meo_gnss", null);
  assert.equal(direct.decision, "refuse");
  assert.equal(direct.influencingDefects.length, 1);
  assert.deepEqual(direct.influencingSplices, []);

  const defaulted = product.continuityVerdict(seam - 600, seam + 600);
  assert.equal(defaulted.decision, "refuse");
});

test("merge continuity verdict preserves not-requested as null", () => {
  const [first, second] = seamProducts();
  const { sp3: merged, report } = mergeSp3([first, second], {
    combine: "precedence",
    minAgree: 1,
  });
  const start = merged.epochsJ2000Seconds()[0];
  assert.equal(report.continuityVerdict(start, start + intervalS), null);
  assert.equal(report.continuity, null);
  assert.equal(report.continuitySelectedNodes("G01", start, start + intervalS), undefined);
});

test("the merge continuity report names each finding's cells, contributors and measurements", () => {
  const [first, second] = seamProducts();
  const seam = first.epochsJ2000Seconds().at(-1);
  const { report } = mergeSp3([first, second], {
    combine: "precedence",
    minAgree: 1,
    verifyContinuity: { orbitClass: "meo_gnss", residualToleranceM: null },
  });
  const continuity = report.continuity;

  // With the residual check off, the speed gate finds the one seam pair: X
  // steps from 20,029 km to 23,030 km in 300 s, and Y and Z do not move.
  assert.equal(continuity.attested, false);
  assert.equal(continuity.defects.length, 1);
  assert.equal(continuity.violations.length, 1);
  assert.deepEqual(continuity.splices, continuity.violations);

  const [splice] = continuity.splices;
  const defect = splice.defect;
  assert.equal(defect.kind, "speed_bound");
  assert.equal(defect.satellite, "G01");
  assert.equal(defect.fromJ2000S, seam);
  assert.equal(defect.toJ2000S, seam + intervalS);
  assert.equal(defect.intervalS, intervalS);
  assert.equal(defect.displacementM, 3_001_000);
  assert.equal(defect.impliedSpeedMS, 3_001_000 / intervalS);
  assert.equal(defect.magnitude, defect.impliedSpeedMS);
  assert.equal(defect.bound, defect.boundMS);
  assert.ok(defect.impliedSpeedMS > defect.boundMS);
  assert.equal(defect.nodeEpochsJ2000S, undefined);
  assert.deepEqual(continuity.defects[0], defect);

  assert.deepEqual(splice.fromSources, [0]);
  assert.deepEqual(splice.toSources, [1]);
  assert.deepEqual(splice.sources, [0, 1]);
  assert.equal(splice.crossesContributors, true);
  assert.deepEqual(splice.cells, [
    { epochJ2000S: seam, role: "pair_end", selection: { kind: "single_source", source: 0 } },
    {
      epochJ2000S: seam + intervalS,
      role: "pair_end",
      selection: { kind: "single_source", source: 1 },
    },
  ]);
});

// The 300 s product as a 900 s one, with every position moved by 0.2 m along X.
function everyThirdEpochDisplaced(product) {
  let epoch = -1;
  const lines = [];
  for (const line of product.toSp3String().split("\n")) {
    if (line.startsWith("* ")) epoch += 1;
    if (epoch % 3 > 0 && line !== "EOF") continue;
    if (line.startsWith("## ")) {
      lines.push(line.replace("  300.00000000", "  900.00000000"));
    } else if (line.startsWith("P")) {
      const x = Number(line.slice(4, 18)) + 0.0002;
      lines.push(`${line.slice(0, 4)}${x.toFixed(6).padStart(14)}${line.slice(18)}`);
    } else {
      lines.push(line);
    }
  }
  return loadSp3(encode.encode(lines.join("\n")));
}

test("a verdict holds the report of its check, for a product and for a merge", () => {
  const fine = loadSp3(fixture("sp3/COD0MGXFIN_20201770000_01D_05M_ORB.SP3"));
  const text = everyThirdEpochDisplaced(fine).toSp3String();
  const found = [undefined, {}, { baseM: 0.5 }].map((orbitResidualTolerance) => {
    const { sp3: product, report: merge } = mergeSp3(
      [
        loadSp3(encode.encode(text)),
        loadSp3(fixture("sp3/COD0MGXFIN_20201770000_01D_05M_ORB.SP3")),
      ],
      {
        combine: "precedence",
        minAgree: 1,
        systems: ["G"],
        verifyContinuity: { orbitResidualTolerance },
      },
    );
    const epochs = product.epochsJ2000Seconds();
    const window = [epochs[0], epochs.at(-1)];
    const checks = [undefined, undefined, undefined, orbitResidualTolerance];

    const alone = product.checkContinuity(...checks);
    const verdict = product.continuityVerdict(...window, ...checks);
    assert.deepEqual(verdict.report, alone);
    assert.deepEqual(verdict.allDefects, alone.defects);

    const checked = merge.continuityVerdict(...window);
    assert.deepEqual(checked.report, merge.continuity);
    assert.deepEqual(checked.allDefects, checked.report.defects);
    assert.deepEqual(checked.allSplices, checked.report.splices);
    const { violations, splices, ...common } = checked.report;
    assert.deepEqual(common, alone);
    assert.ok(splices.length <= violations.length);
    return alone.defects.length;
  });
  assert.ok(found[0] > 0);
  assert.equal(found[1], found[0]);
  assert.equal(found[2], 0);
});

test("orbitResidualTolerance states the constants and limits of the residual check", () => {
  const product = loadSp3(fixture("sp3/COD0MGXFIN_20201770000_01D_05M_ORB.SP3"));
  const check = (tolerance, flat) => product.checkContinuity(undefined, flat, undefined, tolerance);

  assert.deepEqual(check({}), product.checkContinuity());
  assert.deepEqual(check({ baseM: null }), product.checkContinuity());
  assert.equal(check(null).residualsChecked, 0);
  assert.deepEqual(check(null).untested, []);
  assert.deepEqual(check({}, null), product.checkContinuity());
  assert.deepEqual(check(null, 0.2), product.checkContinuity(undefined, 0.2));

  const own = check({
    systems: { G: { minSemiMajorAxisM: 2.6e7, maxEccentricity: 0.03 } },
    satellites: { E01: { minSemiMajorAxisM: 2.9e7, maxEccentricity: 0.01 } },
    builtInLimits: false,
  });
  const unlimited = new Set(
    own.untested.filter((s) => s.reason === "no_orbit_limits").map((s) => s.satellite),
  );
  assert.ok(unlimited.size > 0);
  assert.ok([...unlimited].every((id) => id[0] !== "G" && id !== "E01"));

  assert.throws(() => check({ baseM: 0.5 }, 0.2), /cannot both have a value/);
  assert.throws(() => check({ base: 0.5 }), /unknown property 'base'/);
  for (const other of [[], [0.5], new Map([["baseM", 0.5]]), new Set(), new Date(0)]) {
    const refused = { name: "TypeError", message: /orbitResidualTolerance must be an object/ };
    assert.throws(() => check(other), refused);
    // A merge consumes its products.
    const source = loadSp3(fixture("sp3/COD0MGXFIN_20201770000_01D_05M_ORB.SP3"));
    assert.throws(
      () => mergeSp3([source], { verifyContinuity: { orbitResidualTolerance: other } }),
      refused,
    );
  }
  const limits = { minSemiMajorAxisM: 2.6e7, maxEccentricity: 0.03 };
  assert.throws(() => check({ systems: { G: limits, gps: limits } }), {
    name: "TypeError",
    message: /states the system "gps" twice/,
  });
  assert.throws(() => check({ satellites: { G1: limits, G01: limits } }), {
    name: "TypeError",
    message: /states the satellite G01 twice/,
  });
  assert.throws(
    () => check({ systems: { Q: { minSemiMajorAxisM: 2.6e7, maxEccentricity: 0 } } }),
    /unknown GNSS system "Q"/,
  );
  assert.throws(
    () => check({ baseM: 2 }),
    (error) => error.detail?.field === "maximum_m" && error.detail.reason === "outOfRange",
  );
  assert.throws(
    () => mergeSp3([product], { verifyContinuity: { orbitResidualTolerance: { baseM: -1 } } }),
    (error) => error.detail?.field === "base_m" && error.detail.reason === "negative",
  );
});
