// Batch SPP through the WASM binding. `Sp3.solveSppBatch(epochs, options)`
// delegates to the serial reference batch kernel
// `sidereon_core::spp::solve_spp_batch_serial`, whose element `i` is
// byte-for-byte identical to the single `solve_spp` on `epochs[i]` under the same
// shared `withGeodetic` flag and `SolvePolicy`. The binding never spawns the
// rayon pool (wasm is single-threaded), matching the serial-only rule the
// SGP4/look-angle batches already follow. Observations are synthesized with the
// light-time iteration and Sagnac rotation the core solver itself models, so the
// per-epoch fixes converge cleanly.

import { test } from "node:test";
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";

import { loadSp3 } from "../pkg-node/sidereon.js";
import { f64Bits } from "./helpers.mjs";

const here = (rel) => fileURLToPath(new URL(rel, import.meta.url));
const C_M_S = 299792458.0;
const OMEGA_E = 7.2921151467e-5;
const norm3 = (a) => Math.hypot(a[0], a[1], a[2]);
const sub3 = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];

function geodeticToEcef(latDeg, lonDeg, hM) {
  const a = 6378137.0;
  const f = 1 / 298.257223563;
  const e2 = f * (2 - f);
  const lat = (latDeg * Math.PI) / 180;
  const lon = (lonDeg * Math.PI) / 180;
  const N = a / Math.sqrt(1 - e2 * Math.sin(lat) ** 2);
  return [
    (N + hM) * Math.cos(lat) * Math.cos(lon),
    (N + hM) * Math.cos(lat) * Math.sin(lon),
    (N * (1 - e2) + hM) * Math.sin(lat),
  ];
}

function synth(sp3, tRx, rx, rxClockS = 0) {
  const rxRadius = norm3(rx);
  const up = rx.map((c) => c / rxRadius);
  const out = [];
  for (const sat of sp3.satellites.filter((s) => s.startsWith("G"))) {
    let dtFlight = 0.075;
    let p;
    let dtSat;
    let range = 0;
    for (let it = 0; it < 4; it++) {
      const tTx = tRx - dtFlight;
      const interp = sp3.interpolate(sat, Float64Array.of(tTx));
      const raw = interp.positionM;
      dtSat = interp.clockS[0];
      if (!Number.isFinite(raw[0]) || !Number.isFinite(dtSat)) {
        p = null;
        break;
      }
      const theta = OMEGA_E * dtFlight;
      p = [
        raw[0] * Math.cos(theta) + raw[1] * Math.sin(theta),
        -raw[0] * Math.sin(theta) + raw[1] * Math.cos(theta),
        raw[2],
      ];
      range = norm3(sub3(p, rx));
      dtFlight = range / C_M_S;
    }
    if (!p) continue;
    const los = sub3(p, rx);
    const elDeg =
      (Math.asin((los[0] * up[0] + los[1] * up[1] + los[2] * up[2]) / range) * 180) / Math.PI;
    if (elDeg < 10) continue;
    out.push({ satelliteId: sat, pseudorangeM: range + C_M_S * (rxClockS - dtSat) });
  }
  return out;
}

async function loadFixtureSp3() {
  return loadSp3(await readFile(here("./fixtures/GRG0MGXFIN_20201760000_01D_15M_ORB.SP3")));
}

const rx = geodeticToEcef(48.0, 11.0, 600.0);

function requests(sp3, epochIndices) {
  const ts = sp3.epochsJ2000Seconds();
  return epochIndices.map((idx) => ({
    observations: synth(sp3, ts[idx], rx, 0.0),
    tRxJ2000S: ts[idx],
    tRxSecondOfDayS: 43200,
    dayOfYear: 176,
    initialGuess: [...rx, 0.0],
    corrections: { ionosphere: false, troposphere: false },
    withGeodetic: true,
  }));
}

test("solveSppBatch is bit-identical to per-epoch solveSpp", async () => {
  const sp3 = await loadFixtureSp3();
  const reqs = requests(sp3, [40, 44, 48, 52]);

  const batch = sp3.solveSppBatch(reqs, { withGeodetic: true });
  assert.equal(batch.count, reqs.length);

  for (let i = 0; i < reqs.length; i++) {
    assert.equal(batch.isOk(i), true, `epoch ${i} converged`);
    assert.equal(batch.error(i), undefined, `epoch ${i} has no error`);

    const single = sp3.solveSpp(reqs[i]);
    const fromBatch = batch.solution(i);

    Array.from(fromBatch.positionM).forEach((v, k) => {
      assert.equal(f64Bits(v), f64Bits(single.positionM[k]), `epoch ${i} position[${k}] bits`);
    });
    assert.equal(f64Bits(fromBatch.rxClockS), f64Bits(single.rxClockS), `epoch ${i} clock bits`);
    assert.deepEqual(fromBatch.usedSats, single.usedSats, `epoch ${i} usedSats`);
  }
});

test("solveSppBatch forwards QZSS clock and troposphere selectors", async () => {
  const sp3 = await loadFixtureSp3();
  const reqs = requests(sp3, [48]).map((request) => ({
    ...request,
    qzssClock: "separate",
    corrections: { ionosphere: false, troposphere: true },
    troposphereModel: "saastamoinenNiell",
  }));
  const batch = sp3.solveSppBatch(reqs);
  const single = sp3.solveSpp(reqs[0]);
  assert.equal(batch.isOk(0), true);
  const fromBatch = batch.solution(0);
  Array.from(fromBatch.positionM).forEach((value, index) => {
    assert.equal(f64Bits(value), f64Bits(single.positionM[index]));
  });
  assert.equal(f64Bits(fromBatch.rxClockS), f64Bits(single.rxClockS));
});

test("solveSppBatch with no options defaults withGeodetic to true", async () => {
  const sp3 = await loadFixtureSp3();
  const reqs = requests(sp3, [48]);
  const batch = sp3.solveSppBatch(reqs);
  assert.equal(batch.count, 1);
  assert.equal(batch.isOk(0), true);
  assert.ok(batch.solution(0).geodetic, "geodetic populated by default");
});

test("a shared maxPdop ceiling surfaces a per-epoch error, not a throw", async () => {
  const sp3 = await loadFixtureSp3();
  const reqs = requests(sp3, [40, 48]);

  // A PDOP ceiling below 1 is unreachable, so every epoch fails its policy
  // validation; the batch records the failure per epoch rather than aborting.
  const batch = sp3.solveSppBatch(reqs, { maxPdop: 1e-6 });
  assert.equal(batch.count, reqs.length);
  for (let i = 0; i < reqs.length; i++) {
    assert.equal(batch.isOk(i), false, `epoch ${i} rejected`);
    const detail = batch.error(i);
    assert.equal(detail.kind, "SOLUTION_REJECTED", `epoch ${i} carries its typed failure`);
    assert.equal(detail.validation.kind, "DEGENERATE_GEOMETRY_PDOP");
    assert.throws(
      () => batch.solution(i),
      (e) => e.name === "PositioningError" && e.detail.kind === "SOLUTION_REJECTED",
      `epoch ${i} solution() throws`,
    );
  }
});

test("an epoch without observations fails alone", async () => {
  const sp3 = await loadFixtureSp3();
  const [first, second] = requests(sp3, [40, 48]);
  const batch = sp3.solveSppBatch([first, { ...second, observations: [] }]);
  assert.equal(batch.isOk(0), true);
  assert.equal(batch.isOk(1), false);
  assert.equal(batch.error(1).kind, "TOO_FEW_SATELLITES");
});

test("each batch epoch is solved with the options it states", async () => {
  const sp3 = await loadFixtureSp3();
  const [first, second] = requests(sp3, [40, 48]);
  const limits = [
    [{ maxPdop: 0.5 }, "DEGENERATE_GEOMETRY_PDOP"],
    [{ maxGdop: 0.5 }, "DEGENERATE_GEOMETRY_GDOP"],
    [{ minPlausibleRadiusM: 7e6 }, "IMPLAUSIBLE_POSITION"],
    [{ maxPlausibleRadiusM: 6.35e6 }, "IMPLAUSIBLE_POSITION"],
    [{ maxConvergedResidualRmsM: 1e-12 }, "NO_CONVERGENCE"],
  ];
  for (const [limit, kind] of limits) {
    for (const stated of [limit, { validation: limit }]) {
      const batch = sp3.solveSppBatch([first, { ...second, ...stated }]);
      assert.equal(batch.isOk(0), true, kind);
      assert.equal(batch.error(1).validation.kind, kind);
    }
  }

  // An option stated for the batch replaces that of the epochs.
  const replaced = sp3.solveSppBatch([{ ...first, maxPdop: 0.5 }, second], { maxPdop: 100 });
  assert.equal(replaced.isOk(0), true);

  const flags = [{ ...first, withGeodetic: false }, second];
  assert.equal(sp3.solveSppBatch(flags).solution(0).geodetic, undefined);
  assert.ok(sp3.solveSppBatch(flags).solution(1).geodetic);
  assert.ok(sp3.solveSppBatch(flags, { withGeodetic: true }).solution(0).geodetic);

  const far = { ...second, initialGuess: [...rx.map((x) => -x), 0] };
  const seeded = sp3.solveSppBatch([far, { ...far, coarseSearchSeeds: 24 }]);
  assert.equal(seeded.isOk(0), false);
  assert.deepEqual(
    Array.from(seeded.solution(1).positionM),
    Array.from(sp3.solveSpp({ ...far, coarseSearchSeeds: 24 }).positionM),
  );

  assert.throws(() => sp3.solveSppBatch([{ ...first, maxPdop: 0 }]), RangeError);
  assert.throws(() => sp3.solveSppBatch([{ ...first, coarseSearchSeeds: 0 }]), RangeError);
  assert.throws(
    () => sp3.solveSppBatch([{ ...first, maxPdop: 5, validation: { maxPdop: 6 } }]),
    TypeError,
  );
  const twice = { ...first, maxPdop: 5, validation: { maxPdop: 5 } };
  assert.equal(sp3.solveSppBatch([twice]).isOk(0), true);
  assert.throws(() => sp3.solveSppBatch([{ ...first, validation: { bogus: 1 } }]), TypeError);
});

test("solveStatic applies the solution limits and the coarse search", async () => {
  const sp3 = await loadFixtureSp3();
  const [first, second] = requests(sp3, [40, 48]);
  const limited = { maxPdop: 0.1 };
  for (const [epochs, options] of [
    [[first, { ...second, ...limited }]],
    [[first, second], limited],
    [[first, second], { validation: limited }],
  ]) {
    assert.throws(() => sp3.solveStatic(epochs, options), /PDOP/i);
  }
  assert.throws(
    () =>
      sp3.solveStatic([
        { ...first, ...limited },
        { ...second, maxPdop: 5 },
      ]),
    /different maxPdop values/,
  );
  const plain = sp3.solveStatic([first, second]);
  for (const stated of [{ maxPdop: undefined, coarseSearchSeeds: null }, { maxPdop: 50 }]) {
    const solution = sp3.solveStatic([first, { ...second, ...stated }]);
    assert.deepEqual(solution.positionM, plain.positionM);
  }
  const searched = sp3.solveStatic([first, second], {
    initialPositionM: [0, 0, 0],
    coarseSearchSeeds: 8,
  });
  searched.positionM.forEach((x, i) => assert.ok(Math.abs(x - plain.positionM[i]) < 1e-3));
});

test("an out-of-range epoch index throws a RangeError", async () => {
  const sp3 = await loadFixtureSp3();
  const batch = sp3.solveSppBatch(requests(sp3, [48]));
  assert.throws(() => batch.isOk(5), RangeError);
  assert.throws(() => batch.error(5), RangeError);
  assert.throws(() => batch.solution(5), RangeError);
});

test("an empty batch yields a zero-count result", async () => {
  const sp3 = await loadFixtureSp3();
  const batch = sp3.solveSppBatch([], {});
  assert.equal(batch.count, 0);
  assert.throws(() => batch.solution(0), RangeError);
});
