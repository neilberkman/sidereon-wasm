// Signals, biases, phase arcs and the ionosphere model of an SSR correction store.
import assert from "node:assert/strict";
import { test } from "node:test";

import * as s from "../pkg-node/sidereon.js";
import { fixture } from "./helpers.mjs";

const [WEEK, TOW] = [2425, 226860];
const RAW = { source: "rtcmSsr", system: "GPS", index: 0 };

function storeOf(name, options) {
  const store = new s.SsrCorrectionStore(undefined, options);
  const bytes = fixture(`rtcm/${name}`);
  let start = 0;
  while (start < bytes.length) {
    const length = 6 + (((bytes[start + 1] & 3) << 8) | bytes[start + 2]);
    store.ingest(bytes.subarray(start, start + length), true, WEEK, TOW);
    start += length;
  }
  return store;
}
const ssrStore = (options) => storeOf("spec_encoded_ssr.rtcm3", options);

function hasMessage(discontinuityIndicator, tohS) {
  return {
    header: {
      tohS,
      mask: true,
      orbit: false,
      clockFullSet: false,
      clockSubset: false,
      codeBias: false,
      phaseBias: true,
      reserved: 0,
      maskId: 2,
      iodSetId: 5,
    },
    mask: {
      systems: [{ system: "G", satellites: [1], signals: [0], navMessage: 0 }],
      reserved: 0,
    },
    phaseBias: {
      validityInterval: 5,
      records: [{ sat: "G01", signalId: 0, biasCycles: 1.25, discontinuityIndicator }],
    },
  };
}

/** Take a HAS message received ten seconds after the hour and `tohS`, and give its time. */
function ingestHas(store, indicator, tohS) {
  using gst = new s.GnssWeekTow(s.TimeScale.Gst, WEEK, 3610 + tohS);
  store.ingestHasMt1(hasMessage(indicator, tohS), gst);
  return s.hasMt1ReferenceJ2000S(gst, tohS);
}

test("the number of a signal belongs to the table of its source", () => {
  const signal = (source, system, index) => s.ssrSignalKey({ source, system, index });
  assert.deepEqual(signal("galileoHas", "Galileo", 0), { kind: "physical", signal: "Galileo 1B" });
  assert.deepEqual(signal("rtcmSsr", "E", 0), { kind: "physical", signal: "Galileo 1A" });
  const unassigned = { source: "igsSsr", system: "GPS", index: 9 };
  assert.deepEqual(s.ssrSignalKey(unassigned), { kind: "unknown", signal: unassigned });
  assert.throws(() => signal("other", "GPS", 0), TypeError);
  assert.throws(() => signal("igsSsr", "GPS", 256), Error);
});

test("a signal code depends on the version of the file", () => {
  assert.equal(s.rinexSignalCode("C", "C1I", 3.02), "2I");
  assert.equal(s.rinexSignalCode("BeiDou", "C2I", 3.04), "2I");
  assert.equal(s.rinexSignalCode("G", "C1", 2.11), undefined);
  assert.throws(() => s.rinexSignalCode("G", "C1", 3.04), TypeError);
  assert.throws(() => s.rinexSignalCode("G", "C1C", NaN), RangeError);
});

test("a code bias has a status and a reason", () => {
  using store = ssrStore();
  const late = store.queryCodeBias("G01", "1C", 1e9);
  assert.equal(late.status, "expired");
  assert.equal(late.details.kind, "epochExpired");
  assert.equal(late.biasM, null);
  const time = late.refEpochJ2000S;
  const now = store.queryCodeBias("G01", "1C", time);
  assert.equal(now.status, "available");
  assert.equal(now.biasM, store.codeBiasM("G01", "1C"));
  assert.deepEqual(now.signal, { kind: "physical", signal: "GPS 1C" });
  assert.deepEqual(now.sourceSignal, RAW);
  assert.equal(now.lifetime.kind, "rtcmUpdateInterval");
  for (const signal of ["C1C", "GPS 1C", RAW, now.signal, { kind: "unknown", signal: RAW }]) {
    assert.deepEqual(store.queryCodeBias("G01", signal, time), now);
    assert.equal(store.codeBiasM("G01", signal), now.biasM);
  }
  const missing = store.queryCodeBias("G01", "9Z", time);
  assert.deepEqual([missing.status, missing.details.kind], ["missing", "noRecord"]);
  assert.equal(store.codeBiasM("G01", "9Z"), undefined);
});

test("the longest age of a bias can be stated", () => {
  using store = ssrStore();
  const time = store.queryCodeBias("G01", "1C", 1e9).refEpochJ2000S + 20;
  assert.equal(store.queryCodeBias("G01", "1C", time).status, "available");
  using short = ssrStore({ maxStalenessS: 10 });
  assert.deepEqual([short.maxStalenessS, short.maxVtecStalenessS], [10, 10]);
  const late = short.queryCodeBias("G01", "1C", time);
  assert.equal(late.status, "expired");
  assert.equal(late.details.expiryEpochJ2000S, time - 10);
});

test("a query that cannot be answered is refused", () => {
  using store = ssrStore();
  using arcs = new s.PppPhaseContinuity();
  for (const query of [
    (...args) => store.queryCodeBias(...args),
    (...args) => store.queryPhaseBias(...args),
    (...args) => arcs.queryPhaseBias(store, "G01", ...args),
  ]) {
    assert.throws(() => query("G01", "1C", NaN), RangeError);
    assert.throws(() => query("G01", "Galileo 1C", 0), /not of the system of G01/);
    assert.throws(() => query("G01", { ...RAW, system: "E" }, 0), /not of the system of G01/);
    assert.throws(() => query("G01", "C1", 0), /not a RINEX 3/);
    assert.throws(() => query("G01", 0, 0), TypeError);
    assert.throws(() => query("G01", { kind: "other", signal: "1C" }, 0), TypeError);
  }
  const unassigned = { source: "igsSsr", system: "GPS", index: 9 };
  assert.throws(() => arcs.queryPhaseBias(store, "G01", "G01", unassigned, 0), /no arc/);
  assert.throws(() => new s.SsrCorrectionStore(undefined, { maxStalenessS: -1 }), RangeError);
  assert.throws(() => new s.SsrCorrectionStore(undefined, { maxVtecStalenessS: NaN }), RangeError);
  assert.throws(() => new s.SsrCorrectionStore(undefined, { maxAgeS: 1 }), TypeError);
});

test("a phase arc goes on until its indicator changes", () => {
  using store = new s.SsrCorrectionStore();
  using arcs = new s.PppPhaseContinuity();
  const query = (time) => arcs.queryPhaseBias(store, "G01-a", "G01", "1C", time);
  const begin = ingestHas(store, 1, 10);
  const first = query(begin);
  assert.equal(first.status, "available");
  assert.equal(first.biasCycles, 1.25);
  assert.equal(store.phaseBiasM("G01", "1C"), first.biasM);
  assert.equal(first.discontinuityDetails.kind, "initialTokenEstablished");
  assert.deepEqual(first.discontinuityIndicator, { kind: "galileoHasPdi", value: 1 });
  assert.equal(first.lifetime.seconds, s.hasValidityIntervalS(5));
  assert.deepEqual(arcs.tokens, [
    { ambiguityId: "G01-a", signal: "1C", token: first.continuityToken },
  ]);

  ingestHas(store, 1, 20);
  const same = query(begin + 10);
  assert.equal(same.status, "available");
  assert.equal(same.discontinuityDetails.kind, "continuous");
  assert.deepEqual(same.continuityToken, first.continuityToken);

  ingestHas(store, 2, 30);
  for (let repeat = 0; repeat < 2; repeat += 1) {
    const broken = query(begin + 20);
    assert.equal(broken.status, "phaseDiscontinuityNeedsReset");
    assert.deepEqual(broken.discontinuityDetails, {
      kind: "hasPdiChanged",
      previous: 1,
      current: 2,
    });
  }
  assert.equal(store.queryPhaseBias("G01", "1C", begin + 20).status, "available");
  assert.equal(arcs.delete("G01-a"), true);
  assert.equal(query(begin + 20).status, "available");
});

test("a HAS bias is not valid before its time", () => {
  using store = new s.SsrCorrectionStore();
  const begin = ingestHas(store, 1, 10);
  const early = store.queryPhaseBias("G01", "1C", begin - 1);
  assert.equal(early.status, "notYetValid");
  assert.equal(early.details.refEpochJ2000S, begin);
});

const RECEIVER = [4027894, 307046, 4919475];
const SATELLITE = [15600000, 7540000, 20140000];
const delay = (store, towS) => store.evaluateVtec(RECEIVER, SATELLITE, WEEK, towS, 1575.42e6);

test("the ionosphere model holds for its update interval", () => {
  using empty = new s.SsrCorrectionStore();
  assert.equal(empty.vtec, null);
  assert.equal(empty.maxVtecStalenessS, undefined);
  assert.deepEqual(delay(empty, TOW), { kind: "noModel" });

  using store = storeOf("igs_ssr_im201_spec.rtcm3");
  const model = store.vtec;
  const epoch = model.epochTimeS;
  const fresh = delay(store, epoch);
  assert.deepEqual(fresh, {
    kind: "evaluated",
    ageS: 0,
    evaluation: s.evaluateRtcmSsrVtec(model, RECEIVER, SATELLITE, epoch % 86400, 1575.42e6),
  });
  assert.ok(fresh.evaluation.pseudorangeDelayM > 0);
  assert.deepEqual(delay(store, epoch - 3), { kind: "beforeModel", secondsBeforeModel: 3 });
  const stale = delay(store, epoch + 1000);
  assert.deepEqual([stale.kind, stale.ageS], ["stale", 1000]);
  assert.equal(delay(store, epoch + stale.maxAgeS).kind, "evaluated");
});

test("the longest age of the ionosphere model can be stated", () => {
  const options = { maxStalenessS: 30, maxVtecStalenessS: 2000 };
  using store = storeOf("igs_ssr_im201_spec.rtcm3", options);
  assert.deepEqual([store.maxStalenessS, store.maxVtecStalenessS], [30, 2000]);
  assert.equal(delay(store, store.vtec.epochTimeS + 1000).kind, "evaluated");
  using copy = new s.SsrCorrectionStore();
  copy.ingestVtec(store.vtec, WEEK, TOW);
  assert.deepEqual(copy.vtec, store.vtec);
  const [text] = s.decodeRtcm(fixture("rtcm/spec_encoded_ssr.rtcm3"));
  assert.throws(() => copy.ingestVtec(text, WEEK, TOW), /ssrVtec/);
});

test("a stream is decoded from chunks of any length", () => {
  const bytes = fixture("rtcm/spec_encoded_ssr.rtcm3");
  const whole = s.decodeRtcmStream(bytes);
  for (const size of [1, 7, 100, bytes.length]) {
    using decoder = new s.RtcmStreamDecoder();
    const frames = [];
    for (let start = 0; start < bytes.length; start += size) {
      frames.push(...decoder.push(bytes.subarray(start, start + size)));
    }
    frames.push(...decoder.finish());
    assert.deepEqual(
      frames.map((frame) => frame.message),
      whole.messages,
    );
    assert.ok(frames.every((frame) => frame.error === null));
    assert.deepEqual(decoder.diagnostics, whole.diagnostics);
    assert.equal(decoder.retainedLength, 0);
  }
});

test("a chunked stream keeps a partial frame and counts what it skips", () => {
  const bytes = fixture("rtcm/igs_ssr_im201_spec.rtcm3");
  using decoder = new s.RtcmStreamDecoder("lenient");
  assert.deepEqual(decoder.push(Uint8Array.of(1, 2, ...bytes.subarray(0, 10))), []);
  assert.equal(decoder.retainedLength, 10);
  assert.equal(decoder.diagnostics.resyncBytes, 2);
  assert.ok(decoder.push(bytes.subarray(10)).length > 0);

  // A false start announces a long frame, behind which the whole frame waits.
  using early = new s.RtcmStreamDecoder();
  assert.deepEqual(early.push(Uint8Array.of(0xd3, 3, 255, ...bytes.subarray(0, 900))), []);
  assert.ok(early.finish().length > 0);
  assert.equal(early.retainedLength, 0);
  assert.throws(() => new s.RtcmStreamDecoder("other"), TypeError);
});

test("a frame whose body cannot be read gives an error between messages", () => {
  const bytes = fixture("rtcm/igs_ssr_im201_spec.rtcm3");
  // Message 1005 with a body of two bytes.
  const body = Uint8Array.of(0xd3, 0, 2, 0x3e, 0xd0);
  const crc = body.reduce((sum, byte) => {
    let value = sum ^ (byte << 16);
    for (let bit = 0; bit < 8; bit += 1) {
      value = value & 0x800000 ? (value << 1) ^ 0x1864cfb : value << 1;
    }
    return value & 0xffffff;
  }, 0);
  const short = [...body, crc >> 16, (crc >> 8) & 255, crc & 255];
  using decoder = new s.RtcmStreamDecoder();
  const [refused, ...others] = decoder.push(Uint8Array.of(...short, ...bytes));
  assert.equal(refused.message, null);
  assert.ok(refused.error instanceof Error);
  assert.ok(others.length > 0 && others.every((frame) => frame.error === null));
  assert.equal(decoder.diagnostics.skippedFrames.length, 1);
});
