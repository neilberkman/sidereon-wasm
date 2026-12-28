import { test } from "node:test";
import assert from "node:assert/strict";

import {
  ExactEpochQuery,
  loadSp3,
  sp3PreciseEphemerisAccuracySamples,
  sp3PreciseEphemerisSamples,
  preciseEphemerisSamplesFromCubicClockSamples,
  preciseEphemerisSamplesFromCubicClockSamplesWithAccuracy,
  preciseEphemerisSamplesFromSamples,
  PreciseEphemerisInterpolant,
  sampleSp3Ephemeris,
} from "../pkg-node/sidereon.js";
import { f64Bits, fixture, fixtureJson, hexToF64 } from "./helpers.mjs";

const clocks = fixtureJson("sp3_bodies.json").predictionClocks;
const setup = () => loadSp3(fixture("GRG0MGXFIN_20201760000_01D_15M_ORB.SP3"));

const RECEIVERS = [
  [4_027_894.0, 307_046.0, 4_919_474.0],
  [1_130_000.0, -4_830_000.0, 3_994_000.0],
];

// Interior query grid: nodes and midpoints, away from the coverage edges.
function queryGrid(sp3) {
  const epochs = sp3.epochsJ2000Seconds();
  const qs = [];
  for (let i = 3; i < epochs.length - 3; i += 8) {
    qs.push(epochs[i]);
    qs.push(0.5 * (epochs[i] + epochs[i + 1]));
  }
  return qs;
}

function gpsSats(sp3) {
  return sp3.satellites.filter((s) => s.startsWith("G")).slice(0, 3);
}

test("sp3PreciseEphemerisSamples extracts the canonical samples", () => {
  const sp3 = setup();
  const samples = sp3PreciseEphemerisSamples(sp3);
  assert.ok(samples.length > 0);
  const s = samples[0];
  assert.equal(typeof s.sat, "string");
  assert.equal(typeof s.epoch, "number");
  assert.equal(s.positionEcefM.length, 3);
  assert.equal(typeof s.clockEvent, "boolean");
  // A source built from the extraction interpolates the same satellite set.
  const src = preciseEphemerisSamplesFromSamples(samples);
  assert.deepEqual([...src.satellites].sort(), [...sp3.satellites].sort());
});

test("extracted SP3 samples and cached interpolants reproduce parsed range predictions", () => {
  using sp3 = setup();
  const samples = sp3PreciseEphemerisSamples(sp3);
  using src = preciseEphemerisSamplesFromSamples(samples);
  using cached = PreciseEphemerisInterpolant.fromSamples(samples);

  const qs = queryGrid(sp3);
  const sats = gpsSats(sp3);
  assert.ok(qs.length > 0 && sats.length > 0);

  for (const [idx, options] of [
    undefined,
    { lightTime: false, sagnac: false },
    { sagnac: true },
  ].entries()) {
    const requests = [];
    for (const q of qs)
      for (const rx of RECEIVERS)
        for (const sat of sats) requests.push({ sat, receiverEcefM: rx, tRxJ2000S: q });

    const fromSp3 = sp3.predictRanges(requests, options);
    assert.deepEqual(src.predictRanges(requests, options), fromSp3);
    assert.deepEqual(cached.predictRanges(requests, options), fromSp3);
    for (let i = 0; i < requests.length; i++) {
      assert.equal(fromSp3[i].satClockS, hexToF64(clocks[idx].parsed[i]));
      assert.equal(fromSp3[i].satClockS, hexToF64(clocks[idx].samples[i]));
    }
  }
});

test("a sample takes its time from the instant alone, and null for what is not stated", () => {
  const sp3 = setup();
  const samples = sp3PreciseEphemerisSamples(sp3).filter((sample) => sample.sat === "G01");
  const requests = queryGrid(sp3).map((tRxJ2000S) => ({
    sat: "G01",
    receiverEcefM: RECEIVERS[0],
    tRxJ2000S,
  }));
  const ranges = (list) => preciseEphemerisSamplesFromSamples(list).predictRanges(requests);
  const expected = ranges(samples);
  assert.equal(expected.length, requests.length);
  const short = samples.map(({ sat, instant, positionEcefM, clockS }) => {
    return { sat, instant, positionEcefM, clockS };
  });
  assert.deepEqual(ranges(short), expected);
  const withNull = samples.map((sample) => ({ ...sample, epoch: null, clockEvent: null }));
  assert.deepEqual(ranges(withNull), expected);
});

test("sample extraction omits a record with an SP3 coordinate sentinel", () => {
  const record = "PG16 -18542.498741   3963.044566  18565.705143   -174.186452";
  const text = fixture("GRG0MGXFIN_20201760000_01D_15M_ORB.SP3").toString("utf8");
  assert.equal(text.split(record).length, 2);
  using original = setup();
  using sp3 = loadSp3(
    Buffer.from(text.replace(record, record.replace(" -18542.498741", " 999999.999999"))),
  );
  const epoch = sp3.epochsJ2000Seconds()[0];
  // The parsed product keeps the record.
  using state = sp3.state("G16", 0);
  using originalState = original.state("G16", 0);
  assert.equal(state.clockS, originalState.clockS);
  assert.deepEqual(sp3.recordAccuracy("G16", 0), original.recordAccuracy("G16", 0));

  const isRecord = ({ sat, epoch: sampleEpoch }) => sat === "G16" && sampleEpoch === epoch;
  const samples = sp3PreciseEphemerisSamples(sp3);
  const accuracy = sp3PreciseEphemerisAccuracySamples(sp3);
  const originalSamples = sp3PreciseEphemerisSamples(original);
  const originalAccuracy = sp3PreciseEphemerisAccuracySamples(original);
  assert.equal(originalSamples.filter(isRecord).length, 1);
  assert.equal(originalAccuracy.filter(isRecord).length, 1);
  assert.deepEqual(
    samples,
    originalSamples.filter((sample) => !isRecord(sample)),
  );
  assert.deepEqual(
    accuracy,
    originalAccuracy.filter((sample) => !isRecord(sample)),
  );
});

test("cubic clock sample sources follow SciPy CubicSpline across a missing clock", () => {
  // SciPy 1.18.0 CubicSpline (not-a-knot), Reference LAPACK 3.12.1
  // (test/golden-gen/scipy_cubic_clock_samples.py).
  const reference = fixtureJson("scipy_cubic_clock_samples.json");
  using sp3 = setup();
  const sat = reference.satellite;
  const removed = sp3.epochsJ2000Seconds()[reference.removed_clock_epoch_index];
  const samples = sp3PreciseEphemerisSamples(sp3).map((sample) =>
    sample.sat === sat && sample.epoch === removed ? { ...sample, clockS: null } : sample,
  );
  const accuracy = sp3PreciseEphemerisAccuracySamples(sp3);
  // The spline's nodes: whole J2000 seconds and clocks in microseconds.
  const nodes = samples.filter((sample) => sample.sat === sat && sample.clockS !== null);
  assert.deepEqual(
    nodes.map(({ epoch }) => epoch),
    reference.x_j2000_s,
  );
  assert.deepEqual(
    nodes.map(({ clockS }) => f64Bits(clockS / 1e-6)),
    reference.clock_us_bits.map((bits) => BigInt(bits)),
  );

  using linear = preciseEphemerisSamplesFromSamples(samples);
  using cubic = preciseEphemerisSamplesFromCubicClockSamples(samples);
  using cubicWithAccuracy = preciseEphemerisSamplesFromCubicClockSamplesWithAccuracy(
    samples,
    accuracy,
  );
  const queries = reference.queries.map(({ t_j2000_s }) => t_j2000_s);
  const sats = queries.map(() => sat);
  const states = cubic.observableStatesAtJ2000S(sats, queries);
  assert.deepEqual(states.statuses, ["valid", "valid"]);
  assert.deepEqual(
    states.clocksS.map(f64Bits),
    reference.queries.map(({ clock_us_bits }) => f64Bits(hexToF64(clock_us_bits) * 1e-6)),
  );
  assert.deepEqual(cubicWithAccuracy.observableStatesAtJ2000S(sats, queries), states);

  // The linear default has no clock where an end of the interval lacks one,
  // and interpolates other intervals linearly.
  const linearStates = linear.observableStatesAtJ2000S(sats, queries);
  assert.deepEqual(linearStates.positionsEcefM, states.positionsEcefM);
  assert.equal(linearStates.clocksS[0], null);
  assert.notEqual(linearStates.clocksS[1], states.clocksS[1]);
});

test("cubic clock sample sources refuse invalid samples as the core does", () => {
  using sp3 = setup();
  const samples = sp3PreciseEphemerisSamples(sp3);
  const accuracy = sp3PreciseEphemerisAccuracySamples(sp3);
  const rangeKind = (kind) => (error) => error instanceof RangeError && error.detail.kind === kind;
  assert.throws(() => preciseEphemerisSamplesFromCubicClockSamples([]), rangeKind("EMPTY"));
  // Unlike the default, every satellite needs two samples.
  const single = [...samples.filter(({ sat }) => sat === "G16"), samples[0]];
  assert.doesNotThrow(() => preciseEphemerisSamplesFromSamples(single).free());
  assert.throws(
    () => preciseEphemerisSamplesFromCubicClockSamples(single),
    (error) =>
      rangeKind("SINGLE_SAMPLE_SATELLITE")(error) && error.detail.satellite === samples[0].sat,
  );
  assert.throws(
    () => preciseEphemerisSamplesFromCubicClockSamplesWithAccuracy(samples, accuracy.slice(1)),
    (error) =>
      error.name === "PreciseSamplesError" && error.detail.kind === "ACCURACY_SAMPLES_MISMATCH",
  );
  // An invalid gap threshold factor is refused as the default constructor refuses it.
  const refusal = (build) => {
    try {
      build();
    } catch ({ name, message, detail }) {
      return { name, message, detail };
    }
    return assert.fail("expected a refusal");
  };
  assert.deepEqual(
    refusal(() => preciseEphemerisSamplesFromCubicClockSamples(samples, 0)),
    refusal(() => preciseEphemerisSamplesFromSamples(samples, 0)),
  );
  using restricted = preciseEphemerisSamplesFromCubicClockSamples(samples, 13);
  assert.equal(restricted.gapThresholdFactor, 13);
});

test("sample and parsed orbits agree at nodes and midpoints", () => {
  const sp3 = setup();
  const src = preciseEphemerisSamplesFromSamples(sp3PreciseEphemerisSamples(sp3));
  const qs = queryGrid(sp3);

  const sats = gpsSats(sp3);
  for (const [s, sat] of sats.entries()) {
    // Range prediction with light-time and Sagnac off exposes the raw
    // interpolated state at the query epoch.
    const requests = qs.map((q) => ({ sat, receiverEcefM: RECEIVERS[0], tRxJ2000S: q }));
    const predicted = src.predictRanges(requests, { lightTime: false, sagnac: false });
    const interp = sp3.interpolate(sat, Float64Array.from(qs));
    for (let i = 0; i < qs.length; i++) {
      assert.deepEqual(
        predicted[i].satPosEcefM,
        Array.from(interp.positionM.slice(i * 3, i * 3 + 3)),
      );
      const index = i * RECEIVERS.length * sats.length + s;
      assert.equal(predicted[i].satClockS, hexToF64(clocks[1].samples[index]));
      assert.equal(interp.clockS[i], hexToF64(clocks[1].parsed[index]));
    }
  }
});

test("predictRanges batch equals per-request calls", () => {
  const sp3 = setup();
  const src = preciseEphemerisSamplesFromSamples(sp3PreciseEphemerisSamples(sp3));
  const qs = queryGrid(sp3);
  const sats = gpsSats(sp3);

  const requests = [];
  for (const q of qs)
    for (const sat of sats) requests.push({ sat, receiverEcefM: RECEIVERS[0], tRxJ2000S: q });

  const batch = src.predictRanges(requests, undefined);
  assert.equal(batch.length, requests.length);
  requests.forEach((req, i) => {
    const single = src.predictRanges([req], undefined);
    assert.equal(single.length, 1);
    // The batch is amortization of the call boundary only, so a single-request
    // call is bit-identical to the batch element.
    assert.equal(single[0].geometricRangeM, batch[i].geometricRangeM);
    assert.equal(single[0].transmitTimeJ2000S, batch[i].transmitTimeJ2000S);
    assert.equal(single[0].satClockS, batch[i].satClockS);
    assert.deepEqual(single[0].satPosEcefM, batch[i].satPosEcefM);
  });
});

test("preciseEphemerisSamplesFromSamples throws on a validation failure", () => {
  const sp3 = setup();
  const samples = sp3PreciseEphemerisSamples(sp3);
  const oneG01 = samples.filter((s) => s.sat === "G01").slice(0, 1);
  const assertSampleError = (call, kind, satellite, message) => {
    assert.throws(call, (error) => {
      assert.ok(error instanceof RangeError);
      assert.equal(error.message, message);
      assert.deepEqual(error.detail, { kind, satellite, message });
      return true;
    });
  };
  assertSampleError(
    () => preciseEphemerisSamplesFromSamples([]),
    "EMPTY",
    null,
    "no precise-ephemeris samples supplied",
  );
  assertSampleError(
    () => PreciseEphemerisInterpolant.fromSamples(oneG01),
    "SINGLE_SAMPLE_SATELLITE",
    "G01",
    "satellite G01 has a single sample; need at least two",
  );
  assertSampleError(
    () =>
      preciseEphemerisSamplesFromSamples([
        {
          sat: "G01",
          epoch: 0,
          positionEcefM: [NaN, 0, 0],
          clockS: null,
          clockEvent: false,
        },
      ]),
    "NON_FINITE_SAMPLE",
    "G01",
    "satellite G01 has a non-finite sample",
  );
});

test("observable-state rows retain typed refusal details beside legacy error text", () => {
  let sp3 = setup();
  let other;
  try {
    const epoch = sp3.epochsJ2000Seconds()[4];
    const batch = sp3.observableStatesAtJ2000S(["G01", "G99"], [epoch, epoch]);

    assert.equal(batch.count, 2);
    assert.equal(batch.elementResults[0].ok, true);
    assert.equal(batch.elementResults[0].error, null);
    assert.equal(batch.elementResults[0].detail, null);
    assert.equal(batch.elementResults[1].ok, false);
    assert.equal(batch.statuses[1], "gap");
    assert.deepEqual(batch.positionsEcefM[1].map(Number.isNaN), [true, true, true]);
    assert.equal(typeof batch.elementResults[1].error, "string");
    assert.equal(batch.elementResults[1].detail.kind, "EPHEMERIS");
    assert.equal(batch.elementResults[1].detail.cause.kind, "UNKNOWN_SATELLITE");
    assert.equal(batch.elementResults[1].detail.cause.satelliteId, "G99");
    assert.equal(batch.elementResults[1].error, batch.elementResults[1].detail.message);

    const retainedDetail = JSON.stringify(batch.elementResults[1].detail);
    sp3.free();
    sp3 = null;
    other = setup();
    assert.equal(other.observableStatesAtSharedJ2000S(["G01"], epoch).elementResults[0].ok, true);
    assert.equal(JSON.stringify(batch.elementResults[1].detail), retainedDetail);
  } finally {
    sp3?.free();
    other?.free();
  }
});

test("precise sample entry points preserve core observables and interpolant errors", () => {
  const sp3 = setup();
  let interpolant;
  let query;
  let validOptions;
  try {
    const epochs = sp3.epochsJ2000Seconds();
    const assertTypedObservablesError = (call, expectedKind) => {
      assert.throws(call, (error) => {
        assert.equal(error.name, "Error");
        assert.equal(error.detail.kind, expectedKind);
        assert.equal(error.message, error.detail.message);
        assert.deepEqual(error.cause, error.detail);
        if (expectedKind === "INVALID_INPUT") {
          assert.equal(error.detail.field, "step_s");
          assert.equal(error.detail.reason, "not positive");
          assert.equal(error.detail.message, "invalid observable input step_s: not positive");
        }
        return true;
      });
    };

    assertTypedObservablesError(
      () => sampleSp3Ephemeris(sp3, ["G01"], epochs[4], epochs[5], 0),
      "INVALID_INPUT",
    );

    let predictionError;
    try {
      sp3.predictRanges(
        [{ sat: "G99", receiverEcefM: RECEIVERS[0], tRxJ2000S: epochs[4] }],
        undefined,
      );
    } catch (error) {
      predictionError = error;
    }
    assert.ok(predictionError instanceof Error);
    assert.equal(predictionError.detail.kind, "EPHEMERIS");
    assert.equal(predictionError.detail.message, predictionError.message);
    assert.equal(predictionError.detail.cause.kind, "UNKNOWN_SATELLITE");
    assert.equal(predictionError.detail.cause.satelliteId, "G99");
    assert.deepEqual(predictionError.cause, predictionError.detail);

    let optionsError;
    try {
      PreciseEphemerisInterpolant.fromSp3(sp3, 1.0);
    } catch (error) {
      optionsError = error;
    }
    assert.ok(optionsError instanceof Error);
    assert.deepEqual(optionsError.detail, {
      kind: "INVALID_INPUT",
      message: "gap_threshold_factor must be finite and greater than 1.0",
    });
    assert.deepEqual(optionsError.cause, optionsError.detail);

    validOptions = PreciseEphemerisInterpolant.fromSp3(sp3, 2.0);
    assert.equal(validOptions.gapThresholdFactor, 2.0);
    interpolant = PreciseEphemerisInterpolant.fromSp3(sp3);
    query = ExactEpochQuery.fromBinaryJ2000Seconds(epochs[4]);
    assert.throws(
      () => interpolant.evaluateExact("G99", query),
      (error) => {
        assert.equal(error.name, "Error");
        assert.equal(error.detail.kind, "UNKNOWN_SATELLITE");
        assert.equal(error.detail.satelliteId, "G99");
        assert.deepEqual(error.cause, error.detail);
        return true;
      },
    );
  } finally {
    query?.free();
    interpolant?.free();
    validOptions?.free();
    sp3.free();
  }
});

test("split instant construction preserves typed time-model validation", () => {
  const sample = (fraction) => ({
    sat: "G01",
    instant: {
      scale: "GPST",
      representation: { kind: "julianDate", jdWhole: 2451545, fraction },
    },
    positionEcefM: [20_000_000, 0, 0],
    clockS: null,
    clockEvent: false,
  });

  assert.throws(
    () => preciseEphemerisSamplesFromSamples([sample(Infinity)]),
    (error) => {
      assert.equal(error.name, "Error");
      assert.deepEqual(error.detail, {
        kind: "INVALID_INPUT",
        field: "fraction",
        reason: "must be finite",
        message: "invalid time model fraction: must be finite",
      });
      return true;
    },
  );

  // A split with whole days in its fraction is carried.
  for (const day of [0, 2]) {
    const source = preciseEphemerisSamplesFromSamples([sample(day), sample(day + 1 / 86_400)]);
    try {
      assert.deepEqual(source.satellites, ["G01"]);
    } finally {
      source.free();
    }
  }
});

test("predictRanges rejects a non-finite receiver", () => {
  const sp3 = setup();
  const q = sp3.epochsJ2000Seconds()[4];
  assert.throws(
    () => sp3.predictRanges([{ sat: "G01", receiverEcefM: [NaN, 0, 0], tRxJ2000S: q }], undefined),
    RangeError,
  );
});
