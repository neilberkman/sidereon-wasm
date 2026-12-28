// Code and phase biases of an SSR store and of the caller in a precise point position.

import assert from "node:assert/strict";
import { test } from "node:test";

import * as s from "../pkg-node/sidereon.js";
import { fixture, fixtureJson } from "./helpers.mjs";

const fx = fixtureJson("ppp_esbc.json");
const nav = s.parseRinexNav(fixture("nav/ESBC00DNK_R_20201770000_01D_MN.rnx"));
const F1 = 1575.42e6;
const F2 = 1227.6e6;
const GAMMA = F1 ** 2 / (F1 ** 2 - F2 ** 2);
const ionosphereFree = ([first, second]) => GAMMA * first + (1 - GAMMA) * second;
/** GPS signal numbers of the Galileo HAS message: L1 C/A and L2 P. */
const [L1CA, L2P] = [0, 9];
const CODE_BIASES_M = [0.6, -0.4];
const PHASE_BIASES_CYCLES = [0.5, -0.25];

/** Three epochs of the fixture, whose combinations are of L1 C/A and L2 P, within the 90 s a correction is used. */
const epochs = fx.epochs.slice(1, 4).map((epoch) => ({
  civil: { ...epoch.civil },
  jdWhole: epoch.jd_whole,
  jdFraction: epoch.jd_fraction,
  tRxJ2000S: epoch.t_rx_j2000_s,
  observations: epoch.observations.map((row) => ({
    satelliteId: row.satellite_id,
    ambiguityId: row.ambiguity_id,
    codeM: row.code_m,
    phaseM: row.phase_m,
    freq1Hz: F1,
    freq2Hz: F2,
    signals: { code1: "1C", code2: "2P", phase1: "1C", phase2: "2P" },
  })),
}));
const satellites = [
  ...new Set(epochs.flatMap((epoch) => epoch.observations.map((row) => row.satelliteId))),
].sort();
const rowCount = epochs.reduce((sum, epoch) => sum + epoch.observations.length, 0);
/** GST, whose weeks count from the GPS epoch, just before the arc. */
const receptionGst = () => new s.GnssWeekTow(s.TimeScale.Gst, 2111, 345600);

/** The issue of the broadcast record nearest to the start of the arc. */
function issueOf(satellite) {
  const distance = (record) => Math.abs(record.elements.toeSow - 345600);
  const [first] = nav.records
    .filter((record) => record.satellite === satellite && record.issue !== undefined)
    .sort((a, b) => distance(a) - distance(b));
  return first.issue;
}

/** A Galileo HAS message with no orbit and clock change and the biases of every satellite. */
function message({ without = [], discontinuity = 0, tohS = 0 } = {}) {
  const biased = satellites.filter((sat) => !without.includes(sat));
  const perSignal = (row) =>
    biased.flatMap((sat) => [L1CA, L2P].map((signalId, i) => ({ sat, signalId, ...row(i) })));
  return {
    header: {
      tohS,
      mask: true,
      orbit: true,
      clockFullSet: true,
      clockSubset: false,
      codeBias: true,
      phaseBias: true,
      reserved: 0,
      maskId: 1,
      iodSetId: 1,
    },
    mask: {
      systems: [
        {
          system: "G",
          satellites: satellites.map((sat) => Number(sat.slice(1))),
          signals: [L1CA, L2P],
          navMessage: 0,
        },
      ],
      reserved: 0,
    },
    orbit: {
      validityInterval: 11,
      records: satellites.map((sat) => ({
        sat,
        navMessage: 0,
        iode: issueOf(sat),
        radialM: 0,
        alongM: 0,
        crossM: 0,
      })),
    },
    clockFullSet: {
      validityInterval: 11,
      systems: [{ system: "G", multiplierIndex: 0 }],
      records: satellites.map((sat) => ({ sat, navMessage: 0, correctionM: 0 })),
    },
    codeBias: { validityInterval: 11, records: perSignal((i) => ({ biasM: CODE_BIASES_M[i] })) },
    phaseBias: {
      validityInterval: 11,
      records: perSignal((i) => ({
        biasCycles: PHASE_BIASES_CYCLES[i],
        discontinuityIndicator: discontinuity,
      })),
    },
  };
}

function corrected(options) {
  using store = new s.SsrCorrectionStore();
  using gst = receptionGst();
  store.ingestHasMt1(message(options), gst);
  return new s.SsrCorrectedEphemeris(nav, store);
}

const state = {
  positionM: fx.initial_state.position_m,
  clocksM: fx.initial_state.clocks_m.slice(1, 4),
  ambiguitiesM: fx.initial_state.ambiguities_m,
  ztdM: fx.initial_state.ztd_m,
};
const near = (a, b, tolerance) =>
  assert.ok(Math.abs(a - b) <= tolerance, `${a} is not ${b} within ${tolerance}`);

function solve(source, lookup) {
  using corrections = new s.PppRangeCorrections(undefined, true, undefined, lookup);
  return s.solvePppFloatWithCorrections(source, epochs, state, {}, corrections);
}

test("the biases of a store are combined for each observation", () => {
  using source = corrected();
  using lookup = new s.PppCorrectionLookup();
  using applied = lookup.withSsrBiases(source, epochs);
  const { report } = applied;
  assert.equal(report.status, "allApplied", JSON.stringify(report.observations[0], null, 1));
  assert.equal(report.codeAppliedCount, rowCount);
  assert.equal(report.phaseAppliedCount, rowCount);
  assert.equal(report.codeFailedCount + report.phaseFailedCount, 0);
  const wavelengths = [F1, F2].map((f) => 299792458 / f);
  const phaseM = ionosphereFree(PHASE_BIASES_CYCLES.map((cycles, i) => cycles * wavelengths[i]));
  for (const row of report.observations) {
    near(row.appliedCodeIfM, -ionosphereFree(CODE_BIASES_M), 1e-12);
    near(row.appliedPhaseIfM, phaseM, 1e-12);
    assert.deepEqual(
      [row.code1, row.code2].map((query) => [query.status, query.biasM]),
      CODE_BIASES_M.map((biasM) => ["available", biasM]),
    );
    assert.deepEqual([row.phase1.biasCycles, row.phase2.biasCycles], PHASE_BIASES_CYCLES);
    assert.equal(row.transmitTimeJ2000S < epochs[row.epochIndex].tRxJ2000S, true);
  }
  using biased = applied.lookup();
  assert.equal(biased.ssrCodeBiasEnabled, true);
  assert.equal(biased.phaseBiasEnabled, true);
  assert.equal(biased.ssrCodeBiasM.length, rowCount);
  assert.equal(biased.phaseBiasM.length, rowCount);
  assert.equal(lookup.ssrCodeBiasEnabled, false);
  assert.deepEqual(lookup.phaseBiasM, []);

  using plain = solve(source, lookup);
  using solution = solve(source, biased);
  assert.deepEqual(solution.ssrBiasExclusions, []);
  // A bias that all satellites share goes into the clock and the ambiguities.
  Array.from(solution.positionM).forEach((x, i) => near(x, plain.positionM[i], 1e-3));

  // The same biases stated by the caller give the same solution.
  using own = lookup.withObservationBiases(biased.ssrCodeBiasM, biased.phaseBiasM);
  using same = solve(source, own);
  assert.deepEqual(same.positionM, solution.positionM);
});

test("an observation without its bias is left out and named", () => {
  const [missing] = satellites;
  using source = corrected({ without: [missing] });
  using lookup = new s.PppCorrectionLookup();
  using applied = lookup.withSsrBiases(source, epochs);
  const { report } = applied;
  assert.equal(report.status, "partiallyApplied");
  const rows = report.observations.filter((row) => row.satelliteId === missing);
  assert.ok(rows.length > 0 && rows.every((row) => row.codeStatus === "signalUnavailable"));
  assert.ok(rows.every((row) => row.code1.status === "missing" && row.appliedCodeIfM === null));
  using biased = applied.lookup();
  using solution = solve(source, biased);
  const { ssrBiasExclusions } = solution;
  assert.equal(ssrBiasExclusions.length, rows.length);
  for (const row of ssrBiasExclusions) {
    assert.equal(row.satelliteId, missing);
    assert.equal(row.codeBiasMissing && row.phaseBiasMissing, true);
    assert.equal(row.application.codeStatus, "signalUnavailable");
  }

  using without = lookup.withSsrBiases(source, epochs, {
    applyCodeBiases: false,
    applyPhaseBiases: false,
  });
  assert.equal(without.report.status, "emptyOrOptedOut");
  using bare = without.lookup();
  using all = solve(source, bare);
  assert.deepEqual(all.ssrBiasExclusions, []);
  assert.throws(() => lookup.withSsrBiases(source, epochs, { applyCode: true }), /applyCode/);
});

test("a phase bias of another arc asks for a new ambiguity until it is deleted", () => {
  using lookup = new s.PppCorrectionLookup();
  using before = corrected();
  using first = lookup.withSsrBiases(before, epochs.slice(0, 1));
  using arcs = first.continuity();
  const ambiguities = [
    ...new Set(epochs.slice(0, 1).flatMap((e) => e.observations.map((row) => row.ambiguityId))),
  ];
  assert.equal(arcs.tokens.length, 2 * ambiguities.length);

  const rest = epochs.slice(1);
  using unchanged = lookup.withSsrBiases(before, rest, undefined, arcs);
  assert.equal(unchanged.report.phaseDiscontinuityResetsNeeded, 0);
  assert.equal(arcs.tokens.length, 2 * ambiguities.length);

  using after = corrected({ discontinuity: 1 });
  using changed = lookup.withSsrBiases(after, rest, null, arcs);
  const [row] = changed.report.observations;
  assert.equal(row.phaseStatus, "phaseDiscontinuityNeedsReset");
  assert.equal(row.codeStatus, "applied");
  assert.deepEqual(row.phase1.discontinuityDetails, {
    kind: "hasPdiChanged",
    previous: 0,
    current: 1,
  });
  using kept = changed.continuity();
  using again = lookup.withSsrBiases(after, rest, null, kept);
  assert.ok(again.report.phaseDiscontinuityResetsNeeded > 0);
  for (const id of ambiguities) assert.equal(kept.delete(id), true);
  assert.equal(kept.delete(ambiguities[0]), false);
  using restarted = lookup.withSsrBiases(after, rest, null, kept);
  assert.equal(restarted.report.phaseDiscontinuityResetsNeeded, 0);
  assert.equal(restarted.report.status, "allApplied");
  assert.throws(
    () => lookup.withSsrBiases(after, rest, { applyPhaseBiases: false }, kept),
    /continuity/,
  );
});

test("the biases of the caller are checked", () => {
  using lookup = new s.PppCorrectionLookup();
  const row = { satelliteId: "G05", epochIndex: 0, ambiguityId: "G05", valueM: 0.5 };
  using stated = lookup.withObservationBiases([row]);
  assert.deepEqual(stated.ssrCodeBiasM, [row]);
  assert.equal(stated.phaseBiasEnabled, false);
  assert.throws(() => lookup.withObservationBiases(null), /codeBiasM or phaseBiasM/);
  assert.throws(() => lookup.withObservationBiases([]), /codeBiasM/);
  assert.throws(() => lookup.withObservationBiases([row, row]), /two values/);
  assert.throws(() => lookup.withObservationBiases([{ ...row, valueM: NaN }]), {
    name: "RangeError",
  });
});
