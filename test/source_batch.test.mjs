// locateSourceBatch against locateSource, event by event.

import assert from "node:assert/strict";
import { test } from "node:test";

import * as s from "../pkg-node/sidereon.js";

const SPEED = 343;
const sensors = [
  [0, 0],
  [410, 5],
  [395, 300],
  [-10, 320],
  [180, 140],
].map((positionM) => ({ positionM }));

const arrivals = ([x, y], originS) =>
  sensors.map(({ positionM: [a, b] }) => originS + Math.hypot(x - a, y - b) / SPEED);

/** 40 events; those of `FAILED` cannot be solved, each for a reason of its own. */
function mixedEvents() {
  const events = Array.from({ length: 40 }, (_, i) => arrivals([12 + 7 * i, 90 - 3 * i], 0.25 * i));
  events[3].pop();
  events[8][1] = NaN;
  events[13] = [];
  events[17][4] = Infinity;
  events[21] = [1e200, -1e200, 3e200, 0, 1];
  events[30][4] += 0.5;
  return events.map((times, i) => (i % 2 ? Float64Array.from(times) : times));
}
const FAILED = [3, 8, 13, 17, 21];

/** Every value with its place; a number as its 64 bits. */
function bits(value) {
  if (typeof value === "number") {
    return `f64:${new BigUint64Array(Float64Array.of(value).buffer)[0].toString(16)}`;
  }
  if (Array.isArray(value)) return value.map(bits);
  if (value !== null && typeof value === "object") {
    return Object.fromEntries(Object.entries(value).map(([key, item]) => [key, bits(item)]));
  }
  return value;
}

/** What `locateSource` gives for `times`, in the form of a row without the cause. */
function single(sensorList, times, speed, options) {
  try {
    const solution = s.locateSource(sensorList, times, speed, options);
    return { ok: true, solution, error: null, detail: null };
  } catch (error) {
    return { ok: false, solution: null, error: error.message, detail: { name: error.name } };
  }
}

function compare(sensorList, events, speed, options) {
  const rows = s.locateSourceBatch(sensorList, events, speed, options);
  assert.equal(rows.length, events.length);
  rows.forEach((row, i) => {
    const expected = single(sensorList, events[i], speed, options);
    assert.deepEqual(Object.keys(row), ["ok", "solution", "error", "detail"]);
    assert.equal(row.ok, expected.ok, `event ${i}`);
    assert.deepEqual(bits(row.solution), bits(expected.solution), `event ${i}`);
    assert.equal(row.error, expected.error, `event ${i}`);
    assert.equal(row.detail?.name, expected.detail?.name, `event ${i}`);
    assert.equal(row.detail?.message, expected.error ?? undefined, `event ${i}`);
  });
  return rows;
}

const failed = (rows) => rows.flatMap(({ ok }, i) => (ok ? [] : [i]));

test("every row is the single call, bit for bit", () => {
  const events = mixedEvents();
  for (const options of [
    undefined,
    null,
    { includeInfluence: false },
    { mode: "tdoa", referenceSensor: 2 },
    { mode: "tdoa", referenceSensor: 2, includeInfluence: false },
    { loss: "huber", fScaleS: 0.01, timingSigmaS: 0.001, subproblem: "scipy" },
  ]) {
    const rows = compare(sensors, events, SPEED, options);
    for (const i of FAILED) assert.equal(rows[i].ok, false, `event ${i}`);
    assert.ok(failed(rows).length < 10);
    const influence = options?.includeInfluence === false ? 0 : sensors.length;
    assert.equal(rows[0].solution.perSensorInfluence.length, influence);
  }
});

test("a sensor with a speed of its own", () => {
  const events = mixedEvents();
  const own = sensors.map((sensor, i) =>
    i === 4 ? { ...sensor, propagationSpeedMS: 300 } : sensor,
  );
  for (const options of [{}, { mode: "tdoa", referenceSensor: 4 }]) {
    const rows = compare(own, events, SPEED, options);
    const shared = s.locateSourceBatch(sensors, events, SPEED, options);
    assert.equal(rows[0].ok, true);
    assert.notDeepEqual(rows[0].solution.positionM, shared[0].solution.positionM);
  }
});

test("sensors in three dimensions", () => {
  const corners = [
    [0, 0, 0],
    [400, 0, 10],
    [0, 400, 20],
    [10, 20, 300],
    [390, 380, 250],
    [200, 410, 120],
  ];
  const events = [0, 1, 2, 3].map((i) =>
    corners.map(
      ([x, y, z]) => 0.5 * i + Math.hypot(x - 100 - 20 * i, y - 150, z - 80 - 5 * i) / SPEED,
    ),
  );
  events[2].pop();
  const rows = compare(
    corners.map((positionM) => ({ positionM })),
    events,
    SPEED,
  );
  assert.deepEqual(failed(rows), [2]);
  assert.equal(rows[0].solution.positionM.length, 3);
});

test("a row tells the cause of its error", () => {
  const rows = s.locateSourceBatch(sensors, mixedEvents(), SPEED);
  for (const i of FAILED.slice(0, 4)) {
    const { detail, error } = rows[i];
    assert.equal(detail.kind, "INVALID_INPUT");
    assert.equal(detail.name, "RangeError");
    assert.equal(error, `invalid source localization input ${detail.field}: ${detail.reason}`);
  }

  const [few] = compare(sensors.slice(0, 2), [[0, 1]], SPEED);
  const { message, ...cause } = few.detail;
  assert.deepEqual(cause, { kind: "TOO_FEW_SENSORS", name: "TypeError", sensors: 2, needed: 3 });
  assert.equal(message, few.error);

  const line = [0, 100, 200, 300].map((x) => ({ positionM: [x, 0] }));
  const [singular] = compare(line, [[0.1, 0.2, 0.3, 0.4]], SPEED);
  assert.deepEqual(singular.detail, {
    kind: "INITIALIZER_SINGULAR",
    name: "Error",
    message: singular.error,
  });

  const [flat] = compare(sensors, [[0, 1, 2, 1, 1]], SPEED);
  const { source, ...geometry } = flat.detail;
  assert.deepEqual(geometry, { kind: "GEOMETRY", name: "Error", message: flat.error });
  assert.equal(flat.error, `source geometry failed: ${source}`);

  const noisy = arrivals([120, 80], 0).map((time, i) => time + 0.05 * (i % 2));
  const [stopped] = compare(sensors, [noisy], SPEED, { maxNfev: 1 });
  assert.equal(stopped.detail.kind, "DID_NOT_CONVERGE");
  assert.equal(stopped.detail.name, "Error");
  assert.equal(stopped.detail.status, 0);
});

test("a fault of the shared arguments is in every row", () => {
  const events = mixedEvents();
  for (const [list, speed, options] of [
    [sensors, SPEED, { timingSigmaS: -1 }],
    [sensors, SPEED, { mode: "tdoa", referenceSensor: 9 }],
    [sensors, NaN, {}],
    [sensors.slice(0, 2), SPEED, {}],
  ]) {
    const rows = compare(list, events, speed, options);
    assert.equal(failed(rows).length, events.length);
  }
});

test("no events give no rows", () => {
  assert.deepEqual(s.locateSourceBatch(sensors, [], SPEED), []);
  assert.deepEqual(s.locateSourceBatch([], [], 0, { timingSigmaS: -1 }), []);
});

test("what the package refuses itself fails the call", () => {
  const events = mixedEvents();
  const good = events[0];
  for (const options of [
    { parallel: true },
    { mode: "aoa" },
    { loss: "cubic" },
    { referenceSensor: 2 },
    { timingSigmaS: "1" },
  ]) {
    let expected;
    try {
      s.locateSource(sensors, good, SPEED, options);
    } catch (error) {
      expected = error;
    }
    assert.ok(expected instanceof TypeError);
    for (const list of [events, []]) {
      assert.throws(
        () => s.locateSourceBatch(sensors, list, SPEED, options),
        (error) => error instanceof TypeError && error.message === expected.message,
      );
    }
  }
  const refused = (list, name) =>
    assert.throws(
      () => s.locateSourceBatch(sensors, list, SPEED),
      (error) => error instanceof TypeError && error.message.startsWith(`invalid ${name}: `),
    );
  refused([good, [0, 1, "2", 3, 4]], "arrivalTimesS[1]");
  refused([good, good, null], "arrivalTimesS[2]");
  refused(good, "arrivalTimesS[0]");
  refused(null, "arrivalTimesS");
  refused(5, "arrivalTimesS");
  assert.throws(() => s.locateSourceBatch([{}], events, SPEED), /^TypeError: invalid sensors: /);
});
