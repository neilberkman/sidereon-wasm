// Compact RINEX records, station records, clock jumps and multipath of an observation file.
import assert from "node:assert/strict";
import { test } from "node:test";

import * as s from "../pkg-node/sidereon.js";
import { fixture, fixtureText, splitlines } from "./helpers.mjs";

const V3 = "obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim";
const V1 = "obs/algo0010_2015001_v1_trim";
const bytes = (text) => new TextEncoder().encode(text);
const obsOf = (name) => s.parseRinexObs(fixture(`${name}.rnx`));
const near = (a, b, tolerance) =>
  assert.ok(Math.abs(a - b) <= tolerance, `${a} is not ${b} within ${tolerance}`);

for (const [name, version] of [
  [V1, 1],
  [V3, 3],
]) {
  test(`the records of a Compact RINEX ${version} file are those of the plain file`, () => {
    const stream = s.parseCrinexStream(fixture(`${name}.crx`));
    assert.equal(stream.version, version);
    const plain = splitlines(fixtureText(`${name}.rnx`));
    assert.deepEqual(stream.header, plain.slice(0, stream.header.length));
    assert.match(stream.header.at(-1), /END OF HEADER/);
    using obs = obsOf(name);
    assert.equal(stream.epochs.length, obs.epochCount);
    stream.epochs.forEach((epoch, index) => {
      assert.equal(epoch.kind, "observations");
      using plainEpoch = obs.epoch(index);
      assert.equal(epoch.satellites.length, plainEpoch.satellites.length);
      for (const row of epoch.satellites) {
        assert.ok(row.flags.length <= 2 * row.values.length);
      }
    });
  });

  test(`the records of a Compact RINEX ${version} file are written and read back`, () => {
    const source = fixture(`${name}.crx`);
    const stream = s.parseCrinexStream(source);
    const written = bytes(s.encodeCrinexStream(stream));
    assert.deepEqual(s.parseCrinexStream(written), stream);
    assert.equal(s.decodeCrinex(written), s.decodeCrinex(source));
  });
}

test("a value of a Compact RINEX file can be changed", () => {
  const stream = s.parseCrinexStream(fixture(`${V3}.crx`));
  const [satellite] = stream.epochs[0].satellites;
  const index = satellite.values.findIndex((value) => value !== null);
  const before = s.decodeCrinex(bytes(s.encodeCrinexStream(stream)));
  satellite.values[index] += 1000;
  const after = s.decodeCrinex(bytes(s.encodeCrinexStream(stream)));
  const old = splitlines(before);
  const changed = splitlines(after).filter((line, i) => line !== old[i]);
  assert.equal(changed.length, 1);
  assert.ok(changed[0].startsWith(satellite.satellite));
  assert.ok(changed[0].includes((satellite.values[index] / 1000).toFixed(3)));
});

test("records that Compact RINEX cannot hold are refused", () => {
  const stream = s.parseCrinexStream(fixture(`${V3}.crx`));
  const [first] = stream.epochs;
  const refused = (changes, error) =>
    assert.throws(() => s.encodeCrinexStream({ ...stream, ...changes }), error);
  const cannotHold = { name: "RangeError", message: /cannot hold these records/ };
  refused({ epochs: [{ ...first, satellites: first.satellites.slice(1) }] }, cannotHold);
  refused({ header: [] }, cannotHold);
  refused({ version: 2 }, { name: "RangeError", message: /version/ });
  refused({ epochs: [{ ...first, kind: "event" }] }, { name: "TypeError", message: /which has/ });
  refused({ epochs: [{ ...first, lines: [] }] }, { name: "TypeError", message: /no lines/ });
  refused({ epochs: [{ ...first, kind: "epoch" }] }, TypeError);
  refused({ epochs: [{ kind: "event", descriptor: ">" }] }, { message: /lines is required/ });
  assert.throws(() => s.parseCrinexStream(bytes("no file")), Error);
});

test("station records change in the product and in its text", () => {
  using obs = obsOf(V3);
  using header = obs.header;
  const changes = obs.editHeader({
    markerName: "NEWMARK",
    receiver: { number: "1", receiverType: "RECEIVER", version: "2.0" },
    antenna: { number: "7", antennaType: "ANTENNA" },
    antennaHeightM: 1.5,
    antennaEccentricityEnM: [0.1, 0.2],
    approxPositionM: [3582105, 532590, 5232755],
  });
  assert.deepEqual(changes[0], {
    field: "MARKER NAME",
    oldValue: header.markerName,
    newValue: "NEWMARK",
    warning: null,
  });
  assert.deepEqual(
    changes.map((change) => change.field),
    [
      "MARKER NAME",
      "REC # / TYPE / VERS",
      "ANT # / TYPE",
      "APPROX POSITION XYZ",
      "ANTENNA: DELTA H/E/N",
    ],
  );
  using again = s.parseRinexObs(bytes(obs.toRinexString()));
  using edited = again.header;
  assert.equal(edited.markerName, "NEWMARK");
  assert.deepEqual([...edited.antennaDeltaHenM], [1.5, 0.1, 0.2]);
  assert.equal(again.epochCount, obs.epochCount);
});

test("a marker number is set and removed", () => {
  using obs = obsOf(V3);
  const number = () => {
    using header = obs.header;
    return header.markerNumber;
  };
  obs.editHeader({ markerNumber: "10118M001" });
  assert.equal(number(), "10118M001");
  const [change] = obs.editHeader({ markerNumber: null });
  assert.deepEqual([change.oldValue, change.newValue], ["10118M001", null]);
  assert.equal(number(), undefined);
  assert.deepEqual(obs.editHeader({ markerNumber: null }), []);
});

test("an unusual marker type has a warning", () => {
  using obs = obsOf(V3);
  const [change] = obs.editHeader({ markerType: "BALLOON-LIKE" });
  assert.match(change.warning, /marker type/);
});

test("a header edit that does not fit changes nothing", () => {
  using obs = obsOf(V3);
  const before = obs.toRinexString();
  for (const [edit, message] of [
    [{ markerName: "x".repeat(61) }, /MARKER NAME/],
    [{ observer: "" }, /OBSERVER/],
    [{ markerName: "GOOD", approxPositionM: [1, 2, 3] }, /APPROX POSITION/],
    [{ antennaHeightM: NaN }, /ANTENNA HEIGHT/],
  ]) {
    assert.throws(() => obs.editHeader(edit), { name: "RangeError", message });
  }
  assert.throws(() => obs.editHeader({}), { name: "TypeError", message: /at least one/ });
  assert.equal(obs.toRinexString(), before);
});

/** One epoch of the file, repeated every 30 s with these receiver clock offsets. */
function withClockOffsets(offsetsS) {
  const text = fixtureText(`${V3}.rnx`);
  const end = text.indexOf("\n", text.indexOf("END OF HEADER")) + 1;
  const lines = text.slice(end).split("\n");
  const satellites = lines.slice(1, 1 + Number(lines[0].slice(32, 35)));
  const epochs = offsetsS.flatMap((offset, index) => {
    const minute = String(Math.floor(index / 2)).padStart(2, "0");
    const second = ((index % 2) * 30).toFixed(7).padStart(10);
    const count = String(satellites.length).padStart(3);
    const clock = offset.toFixed(12).padStart(15);
    return [`> 2020 06 25 00 ${minute} ${second}  0${count}      ${clock}`, ...satellites];
  });
  return s.parseRinexObs(bytes(`${text.slice(0, end)}${epochs.join("\n")}\n`));
}

test("a step of the clock by a millisecond is a jump", () => {
  using obs = withClockOffsets([0, 0.00001, 0.00102, 0.00103]);
  const jumps = s.detectClockJumps(obs);
  assert.equal(jumps.length, 1);
  assert.equal(jumps[0].epochIndex, 2);
  near(jumps[0].deltaS, 1e-3, 1e-12);
  using report = s.observationQc(obs);
  assert.deepEqual(report.clockJumps, jumps);
});

test("the threshold of a clock jump can be stated", () => {
  // 1.1 ms is within 0.25 ms of a whole millisecond, and not within 0.05 ms.
  using obs = withClockOffsets([0, 0, 0.0011, 0.0011]);
  assert.equal(s.detectClockJumps(obs, 0.0005).length, 1);
  assert.deepEqual(s.detectClockJumps(obs, 0.0001), []);
  for (const threshold of [0, -1, NaN]) {
    assert.throws(() => s.detectClockJumps(obs, threshold), RangeError);
    assert.throws(() => s.observationQc(obs, { clockJumpThresholdS: threshold }), /threshold/);
  }
});

test("the multipath combination removes range and ionosphere", () => {
  const [f1, f2] = [1575.42e6, 1227.6e6];
  const [distance, delay, multipath] = [2.2e7, 4, 0.7];
  const second = distance - delay * (f1 / f2) ** 2;
  const code = distance + delay + multipath;
  near(s.multipathCombinationM(code, distance - delay, second, f1, f2), multipath, 1e-7);
  for (const bad of [
    [NaN, 0, 0, f1, f2],
    [0, 0, 0, f1, f1],
    [0, 0, 0, 0, f2],
  ]) {
    assert.throws(() => s.multipathCombinationM(...bad), RangeError);
  }
});

test("the multipath of an arc is about its mean", () => {
  assert.equal(s.multipathArcRmsM([10, 12]), 1);
  assert.equal(s.multipathArcRmsM(Float64Array.of(5)), 0);
  assert.throws(() => s.multipathArcRmsM([]), TypeError);
  assert.throws(() => s.multipathArcRmsM([1, Infinity]), RangeError);
});
