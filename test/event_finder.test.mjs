// Events of a function of the caller.
import { test } from "node:test";
import assert from "node:assert/strict";
import * as s from "../pkg-node/sidereon.js";

const finder = new s.EventFinder(0, 7, 0.5, 1e-9);
const near = (value, expected, tolerance) =>
  assert.ok(Math.abs(value - expected) <= tolerance, `${value} ${expected}`);

test("crossings of a threshold", () => {
  const found = finder.findCrossings((time) => Math.sin(time + 0.1), 0.5);
  assert.deepEqual(
    found.map(({ direction, threshold }) => [direction, threshold]),
    [
      ["rising", 0.5],
      ["falling", 0.5],
      ["rising", 0.5],
    ],
  );
  const times = [Math.PI / 6, (5 * Math.PI) / 6, (13 * Math.PI) / 6];
  found.forEach(({ timeSeconds, value }, i) => {
    near(timeSeconds, times[i] - 0.1, 2e-9);
    near(value, 0.5, 2e-9);
  });
});

test("extrema and changes of a state", () => {
  const [high, low, ...rest] = finder.findExtrema(Math.sin);
  assert.deepEqual([high.kind, low.kind, rest], ["maximum", "minimum", []]);
  near(high.timeSeconds, Math.PI / 2, 1e-6);
  near(low.timeSeconds, (3 * Math.PI) / 2, 1e-6);
  near(high.value, 1, 1e-12);

  const [on, off] = finder.findStateChanges((time) => time >= 1.25 && time < 3.6);
  assert.deepEqual([on.previousState, on.nextState], [false, true]);
  assert.deepEqual([off.previousState, off.nextState], [true, false]);
  near(on.timeSeconds, 1.25, 2e-9);
  near(off.timeSeconds, 3.6, 2e-9);
});

test("the window of a finder", () => {
  assert.deepEqual(new s.EventFinder(1, 1, 1, 1e-3).findCrossings(Math.sin, 0), []);
  assert.deepEqual(
    [finder.startSeconds, finder.endSeconds, finder.stepSeconds, finder.timeToleranceSeconds],
    [0, 7, 0.5, 1e-9],
  );
  for (const window of [
    [1, 0, 1, 1e-3],
    [0, 1, 0, 1e-3],
    [0, 1, 1, 0],
    [0, NaN, 1, 1e-3],
  ]) {
    assert.throws(() => new s.EventFinder(...window), RangeError);
  }
});

test("an exception of the function is raised as it is and ends the search", () => {
  const thrown = { reason: "third" };
  let calls = 0;
  const fail = (time) => {
    calls += 1;
    if (calls === 3) throw thrown;
    return time - 10;
  };
  for (const search of [
    () => finder.findCrossings(fail, 0),
    () => finder.findExtrema(fail),
    () => finder.findStateChanges((time) => fail(time) > 0),
    () => s.bisectCrossing((time) => fail(time) + 9, 0, 7, 1e-9),
    () => s.bisectCrossingByIterations((time) => fail(time) + 9, 0, 7, 40),
  ]) {
    calls = 0;
    assert.throws(search, (error) => error === thrown);
    assert.equal(calls, 3);
  }
  // The finder stays usable, also within its own function.
  const nested = finder.findCrossings(
    (time) => time - finder.findCrossings((inner) => inner - 2, 0)[0].timeSeconds,
    0,
  );
  near(nested[0].timeSeconds, 2, 2e-9);
});

test("what the function returns", () => {
  assert.throws(() => finder.findCrossings(() => "high", 0), TypeError);
  assert.throws(() => finder.findStateChanges(() => 1), TypeError);
  assert.throws(() => finder.findCrossings(() => NaN, 0), RangeError);
  assert.throws(() => finder.findCrossings(Math.sin, Infinity), RangeError);
  assert.throws(() => finder.findExtrema(1));
});

test("bisection", () => {
  near(
    s.bisectCrossing((x) => x * x - 2, 0, 2, 1e-12),
    Math.SQRT2,
    1e-12,
  );
  near(
    s.bisectCrossing((x) => 2 - x * x, 0, 2, 0),
    Math.SQRT2,
    1e-15,
  );
  assert.equal(
    s.bisectCrossingByIterations((x) => x - 0.3, 0, 1, 0),
    0.5,
  );
  assert.equal(
    s.bisectCrossingByIterations((x) => x - 0.3, 0, 1, 2),
    0.375,
  );
  for (const refused of [
    [Math.cos, 0, 1, 1e-3],
    [Math.sin, 1, -1, 1e-3],
    [Math.sin, -1, 1, -1e-3],
    [Math.sin, -Infinity, 1, 1e-3],
    [() => NaN, -1, 1, 1e-3],
  ]) {
    assert.throws(() => s.bisectCrossing(...refused), RangeError);
  }
  assert.throws(() => s.bisectCrossingByIterations(Math.sin, -1, 1, 1.5));
  assert.deepEqual(
    [s.signChangeBracketed(-1, 2), s.signChangeBracketed(-1, 0), s.signChangeBracketed(0, 2)],
    [true, true, false],
  );
  assert.throws(() => s.signChangeBracketed(NaN, 1), RangeError);
});
