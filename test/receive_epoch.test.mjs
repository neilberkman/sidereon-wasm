// The civil label of a request beside its receive time in seconds since J2000.
import test from "node:test";
import assert from "node:assert/strict";
import * as s from "../pkg-node/sidereon.js";
import { fixture, fixtureJson } from "./helpers.mjs";

const NAV = fixture("nav/ESBC00DNK_R_20201770000_01D_MN.rnx");
const OBS = fixture("obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx");
const refused = (error) =>
  error instanceof RangeError && /^epoch .* is not the instant of tRxJ2000S/.test(error.message);
/** The label `seconds` later on the same day. */
const later = (epoch, seconds) => {
  const time = epoch.hour * 3600 + epoch.minute * 60 + epoch.second + seconds;
  return {
    ...epoch,
    hour: Math.floor(time / 3600),
    minute: Math.floor((time % 3600) / 60),
    second: time % 60,
  };
};

test("a solve refuses an epoch that is another instant than tRxJ2000S", () => {
  using nav = s.parseRinexNav(NAV);
  using sp3 = s.loadSp3(fixture("sp3/GBM0MGXRAP_20201770000_01D_05M_ORB_120epoch.sp3"));
  using obs = s.parseRinexObs(OBS);
  const [row] = s.sppInputsFromRinexObs(nav, obs);
  const plain = {
    observations: row.observations,
    tRxJ2000S: row.tRxJ2000S,
    tRxSecondOfDayS: row.tRxSecondOfDayS,
    dayOfYear: row.dayOfYear,
    initialGuess: row.initialGuess,
    corrections: { ionosphere: false, troposphere: false },
  };
  using exact = s.ExactEpoch.fromJ2000Seconds(row.tRxJ2000S);
  const solves = {
    solveBroadcast: (request) => nav.solveBroadcast(request),
    broadcastFde: (request) => nav.fde(request),
    solveSpp: (request) => sp3.solveSpp(request),
    sp3Fde: (request) => sp3.fde(request),
    solveSppBatch: (request) => sp3.solveSppBatch([request]),
    solveWithFallback: (request) => s.solveWithFallback([], nav, request),
    solveWithExactEpoch: (request) => s.solveWithExactEpoch(sp3, request, exact),
    solveStatic: (request) => sp3.solveStatic([request]),
  };
  for (const [name, solve] of Object.entries(solves)) {
    const run = (epoch) => {
      try {
        solve({ ...plain, epoch });
      } catch (error) {
        return error;
      }
      return undefined;
    };
    for (const seconds of [3600, 1, 0.001, 17]) {
      assert.ok(refused(run(later(row.epoch, seconds))), `${name} ${seconds}`);
    }
    assert.match(
      String(run({ ...row.epoch, month: 13 })),
      /RangeError: epoch is not a valid/,
      name,
    );
    // The label itself, none, and that of BeiDou time, 14 s behind GPS time.
    const bdt = later({ ...row.epoch, hour: row.epoch.hour + 1 }, -14);
    for (const [epoch, tRxJ2000S] of [
      [row.epoch, row.tRxJ2000S],
      [undefined, row.tRxJ2000S],
      [null, row.tRxJ2000S],
      [bdt, row.tRxJ2000S + 3600],
    ]) {
      let error;
      try {
        solve({ ...plain, epoch, tRxJ2000S });
      } catch (thrown) {
        error = thrown;
      }
      assert.ok(!(error instanceof RangeError), `${name}: ${error}`);
    }
  }
});

test("the rows of files in other time systems keep their label and are solved", () => {
  using nav = s.parseRinexNav(NAV);
  const text = OBS.toString();
  assert.match(text, /GPS {9}TIME OF FIRST OBS/);
  for (const [system, ahead] of [
    ["GPS", 0],
    ["GAL", 0],
    ["BDT", 14],
    ["GLO", 18],
    ["TAI", -19],
  ]) {
    using obs = s.parseRinexObs(
      Buffer.from(
        text.replace("GPS         TIME OF FIRST OBS", `${system}         TIME OF FIRST OBS`),
      ),
    );
    const rows = s.sppInputsFromRinexObs(nav, obs);
    const { epoch, tRxJ2000S } = rows.at(-1);
    const { year, month, day, hour, minute, second } = epoch;
    const label = s.civilToJ2000Seconds(year, month, day, hour, minute, second);
    assert.equal(tRxJ2000S - label, ahead, system);
    try {
      nav.solveBroadcast(rows.at(-1)).free();
    } catch (error) {
      assert.equal(error.name, "PositioningError", String(error));
    }
    assert.throws(() => nav.solveBroadcast({ ...rows.at(-1), tRxJ2000S: tRxJ2000S + 1 }), refused);
  }
});

test("the PPP functions refuse a civil time that is another instant than tRxJ2000S", () => {
  const fx = fixtureJson("ppp_esbc.json");
  using sp3 = s.loadSp3(fixture(`sp3/${fx.sp3_file}`));
  using nav = s.parseRinexNav(NAV);
  const epochs = fx.epochs.slice(0, 3).map((epoch) => ({
    civil: epoch.civil,
    jdWhole: epoch.jd_whole,
    jdFraction: epoch.jd_fraction,
    tRxJ2000S: epoch.t_rx_j2000_s,
    observations: epoch.observations.map((row) => ({
      satelliteId: row.satellite_id,
      ambiguityId: row.ambiguity_id,
      codeM: row.code_m,
      phaseM: row.phase_m,
      freq1Hz: row.freq1_hz,
      freq2Hz: row.freq2_hz,
    })),
  }));
  const receiver = Float64Array.from(fx.initial_state.position_m);
  const state = {
    positionM: fx.initial_state.position_m,
    clocksM: fx.initial_state.clocks_m.slice(0, 3),
    ambiguitiesM: fx.initial_state.ambiguities_m,
  };
  const oneClock = { ...state, clocksM: state.clocksM.slice(0, 1) };
  using ranges = new s.PppRangeCorrections(undefined, false);
  using store = new s.SsrCorrectionStore();
  using bias = s.loadBiasSinex(fixture("bias/CODE.BIA"));
  using source = sp3.asEphemerisSource();
  const float = s.solvePppFloat(sp3, epochs, state, {});
  const fixed = { ambiguity: { wavelengthsM: {}, offsetsM: {} } };
  const flat = ({ civil, tRxJ2000S, observations }) => ({
    ...civil,
    tRxJ2000S,
    observations: observations.map(({ satelliteId, freq1Hz, freq2Hz }) => ({
      satelliteId,
      freq1Hz,
      freq2Hz,
    })),
  });
  const calls = {
    pppExtrapolatedSats: (rows) => s.pppExtrapolatedSats(source, rows),
    solvePppAutoInitFloat: (rows) => s.solvePppAutoInitFloat(source, rows, null, {}),
    solvePppAutoInitFloatWithStrategy: (rows) =>
      s.solvePppAutoInitFloatWithStrategy(source, rows, null, {}, "reference"),
    solvePppAutoInitFixed: (rows) => s.solvePppAutoInitFixed(source, rows, null, {}, fixed),
    solvePppAutoInitFixedWithStrategy: (rows) =>
      s.solvePppAutoInitFixedWithStrategy(source, rows, null, {}, fixed, "reference"),
    solvePppFloat: (rows) => s.solvePppFloat(sp3, rows, state, {}),
    solvePppFloatWithCorrections: (rows) =>
      s.solvePppFloatWithCorrections(sp3, rows, state, {}, ranges),
    solvePppFloatWithSsr: (rows) => s.solvePppFloatWithSsr(nav, store, rows, state, {}),
    solvePppFixed: (rows) => s.solvePppFixed(sp3, rows, float, fixed),
    solvePppFixedWithCorrections: (rows) =>
      s.solvePppFixedWithCorrections(sp3, rows, float, fixed, ranges),
    solvePppFixedWithSsr: (rows) => s.solvePppFixedWithSsr(nav, store, rows, float, fixed),
    solveKinematicPpp: (rows) => s.solveKinematicPpp(sp3, rows),
    buildPppLookup: (rows) => s.buildPppLookup(sp3, rows, receiver, {}),
    buildPppLookupWithValidity: (rows) =>
      s.buildPppLookupWithValidity(sp3, rows, receiver, {}, "strict"),
    buildPppLookupWithCodeBias: (rows) =>
      s.buildPppLookupWithCodeBias(sp3, rows, receiver, {}, bias, {}),
    buildPppLookupWithValidityAndCodeBias: (rows) =>
      s.buildPppLookupWithValidityAndCodeBias(sp3, rows, receiver, {}, bias, {}, "strict"),
    pppCorrections: (rows) => s.pppCorrections(sp3, rows.map(flat), receiver, {}),
    pppCorrectionsWithCodeBias: (rows) =>
      s.pppCorrectionsWithCodeBias(sp3, rows.map(flat), receiver, {}, bias, {}),
  };
  const single = {
    solvePppFloatEpoch: (row) => s.solvePppFloatEpoch(sp3, row, oneClock, {}),
    pppFdeFloatEpoch: (row) => s.pppFdeFloatEpoch(sp3, row, oneClock, {}),
    solvePppFloatEpochWithRaim: (row) => s.solvePppFloatEpochWithRaim(sp3, row, oneClock, {}),
    correctKinematicState: (row) => {
      using filter = s.PppKinematicState.default();
      using config = s.PppKinematicConfig.default();
      s.correctKinematicState(sp3, 0, row, filter, config);
    },
  };
  for (const [name, call] of Object.entries(single)) {
    calls[name] = (rows) => call(rows[1]);
  }
  const contradiction = (error) =>
    error instanceof RangeError && /is not the instant of tRxJ2000S/.test(error.message);
  const outcome = (call, rows) => {
    try {
      call(rows);
    } catch (error) {
      return error;
    }
    return undefined;
  };
  const labelled = (index, seconds) =>
    epochs.map((epoch, i) =>
      i === index ? { ...epoch, civil: later(epoch.civil, seconds) } : epoch,
    );
  for (const [name, call] of Object.entries(calls)) {
    for (const seconds of [3600, 1, 0.001]) {
      const error = outcome(call, labelled(1, seconds));
      assert.ok(contradiction(error), `${name} ${seconds}: ${error}`);
      if (!(name in single)) assert.match(error.message, /^epochs\[1\]/, name);
    }
    // GPS time as in the product, and TAI, 19 s ahead of it.
    for (const rows of [epochs, labelled(1, 19)]) {
      const error = outcome(call, rows);
      assert.ok(!contradiction(error), `${name}: ${error}`);
    }
  }
});
