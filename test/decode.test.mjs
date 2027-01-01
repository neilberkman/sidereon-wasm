import assert from "node:assert/strict";
import { test } from "node:test";

import {
  detectSteps,
  leastSquares,
  loadIonex,
  loadSp3,
  NormalizedQrOptions,
  PppSatelliteClockCorrections,
  RtklibRelpos,
  simulateScenario,
  simulateScenarioWithIonex,
  velocityMidas,
} from "@neilberkman/sidereon";
import { fixture, fixtureJson } from "./helpers.mjs";

const samples = Array.from({ length: 5 }, (_, i) => ({
  epochYear: 2020 + i,
  positionM: [i, i / 2, -i],
}));

test("a list reads the iterable before the properties of its records", () => {
  const reads = [];
  class Sample {
    constructor(sample) {
      this.sample = sample;
    }
    get epochYear() {
      reads.push("epoch");
      return this.sample.epochYear;
    }
    get positionM() {
      reads.push("position");
      return Float64Array.from(this.sample.positionM);
    }
  }
  function* series() {
    for (const sample of samples) yield new Sample(sample);
    reads.push("end");
  }
  const expected = velocityMidas({ samples });
  assert.deepEqual(velocityMidas({ samples: series() }), expected);
  assert.deepEqual(reads, ["end", ...samples.flatMap(() => ["epoch", "position"])]);
  assert.deepEqual(velocityMidas({ samples: new Set(samples) }), expected);
});

test("arrays cannot stand for options or records, even with named fields", () => {
  for (const options of [[], [{ minPairs: 3 }], Object.assign([], { minPairs: 3 })]) {
    assert.throws(() => velocityMidas({ samples }, options), {
      name: "TypeError",
      message: /MIDAS options: .*must be an object, got an array/,
    });
    assert.throws(() => detectSteps({ samples }, { midas: options }), {
      name: "TypeError",
      message: /midas must be an object, got an array/,
    });
  }
  assert.throws(() => velocityMidas({ samples: [samples[0], []] }), {
    name: "TypeError",
    message: /samples\[1\] must be an object, got an array/,
  });
  assert.throws(() => simulateScenario({ epochs: [] }), {
    name: "TypeError",
    message: /epochs must be an object, got an array/,
  });
});

test("a list looks up its iterator once, even when absent", () => {
  for (const present of [true, false]) {
    let reads = 0;
    class Series {
      get [Symbol.iterator]() {
        reads++;
        return present ? samples.values.bind(samples) : undefined;
      }
    }
    const input = new Series();
    if (present) assert.deepEqual(velocityMidas({ samples: input }), velocityMidas({ samples }));
    else assert.throws(() => velocityMidas({ samples: input }), TypeError);
    assert.equal(reads, 1);
  }
});

const namedEntries = [Object.fromEntries, (pairs) => new Map(pairs), (pairs) => new Set(pairs)];

test("orbit limits check each named option in objects and iterable pairs", () => {
  using product = loadSp3(fixture("sp3/g02_ecef_two_epoch.sp3"));
  const check = (systems) => product.checkContinuity(undefined, undefined, undefined, { systems });
  const limits = { minSemiMajorAxisM: 2.6e7, maxEccentricity: 0.03 };
  const expected = check({ G: limits });
  for (const entries of [...namedEntries, (pairs) => pairs]) {
    assert.deepEqual(check(entries([["G", limits]])), expected);
    for (const absent of [null, undefined]) {
      assert.deepEqual(check(entries([["G", absent]])), check(new Map()));
      const incomplete = { ...limits, maxEccentricity: absent };
      assert.throws(() => check(entries([["G", incomplete]])), {
        name: "TypeError",
        message: /missing field `maxEccentricity`/,
      });
    }
    assert.throws(() => check(entries([["G", []]])), {
      name: "TypeError",
      message: /systems\.G must be an object, got an array/,
    });
    assert.throws(() => check(entries([["G", { ...limits, max_eccentricity: 0.01 }]])), {
      name: "TypeError",
      message: /unknown property 'systems.G.max_eccentricity'; did you mean 'maxEccentricity'\?/,
    });
  }
  assert.throws(() => check(new Map([[true, limits]])), /boolean `true`, expected a string/);
});

test("named scales and clock series omit null entries and read stated map values", () => {
  for (const entries of namedEntries) {
    const forceParameterScales = entries([
      ["srp.cr", 0.5],
      ["drag.cd", null],
    ]);
    using options = new NormalizedQrOptions({ forceParameterScales });
    assert.deepEqual(options.forceParameterScales, { "srp.cr": 0.5 });
    const rows = [[0, 0.25]];
    using clock = new PppSatelliteClockCorrections(
      entries([
        ["G01", rows],
        ["G02", undefined],
      ]),
    );
    assert.deepEqual(clock.series, { G01: rows });
  }
  assert.throws(() => new PppSatelliteClockCorrections([]), /clock series must be an object/);
});

test("an invalid map value stops the iterator at that pair", () => {
  using product = loadSp3(fixture("sp3/g02_ecef_two_epoch.sp3"));
  const reads = [];
  const limits = {
    get minSemiMajorAxisM() {
      reads.push("min");
      return 2.6e7;
    },
    get maxEccentricity() {
      reads.push("max");
      return "bad";
    },
  };
  const systems = {
    get [Symbol.iterator]() {
      reads.push("iterator");
      return function* () {
        reads.push("first");
        yield ["G", limits];
        throw new Error("unexpected second pair");
      };
    },
  };
  assert.throws(() => product.checkContinuity(undefined, undefined, undefined, { systems }), {
    name: "TypeError",
    message: /invalid type: string "bad", expected f64/,
  });
  assert.deepEqual(reads, ["iterator", "first", "min", "max"]);
});

test("a numeric or named option distinguishes unsigned and out-of-range integers", () => {
  const solve = (subproblem) =>
    leastSquares({ kind: "linear", x0: [0], a: [1, 2], b: [2, 4], m: 2, n: 1, subproblem });
  assert.throws(() => solve(2n ** 64n - 1n), RangeError);
  for (const value of [-(2n ** 63n) - 1n, 2n ** 64n]) {
    assert.throws(() => solve(value), {
      name: "TypeError",
      message: /BigInt outside i64::MIN\.\.u64::MAX bounds/,
    });
  }
});

test("scenario records distinguish a missing field from a present null and report getter errors", () => {
  assert.throws(() => simulateScenario({}), /missing field `schema_version`/);
  for (const schema_version of [null, undefined]) {
    assert.throws(() => simulateScenario({ schema_version }), /unit value, expected u32/);
  }
  const scenario = {
    get schema_version() {
      throw cause;
    },
  };
  assert.throws(() => simulateScenario(scenario), {
    name: "TypeError",
    message: /invalid scenario schema: RangeError: unavailable/,
  });
});

const cause = new RangeError("unavailable");
function fail() {
  throw cause;
}
function unreadable(object, key) {
  return Object.defineProperty(object, key, { get: fail, enumerable: true });
}

test("a refused pair or throwing accessor leaves an SP3 product usable", () => {
  const product = loadSp3(fixture("sp3/g02_ecef_two_epoch.sp3"));
  const check = (systems) => product.checkContinuity(undefined, undefined, undefined, { systems });
  const expected = check(new Map());
  class Empty {
    [Symbol.iterator]() {
      return { next: () => ({ done: Symbol("done") }) };
    }
  }
  assert.deepEqual(check(new Empty()), expected);
  for (const systems of [[null], [undefined], [[]], [["G"]]]) {
    assert.throws(() => check(systems), TypeError);
    assert.deepEqual(check(new Map()), expected);
  }
  for (const systems of [
    unreadable({}, "G"),
    unreadable({}, Symbol.iterator),
    { [Symbol.iterator]: fail },
    { [Symbol.iterator]: () => unreadable({}, "next") },
    { [Symbol.iterator]: () => ({ next: fail }) },
    { [Symbol.iterator]: () => ({ next: () => unreadable({}, "done") }) },
    { [Symbol.iterator]: () => ({ next: () => unreadable({}, "value") }) },
    [unreadable([], 0)],
    [unreadable(["G"], 1)],
    new Map([["G", unreadable({}, "minSemiMajorAxisM")]]),
    new Map([["G", { minSemiMajorAxisM: unreadable([], 0) }]]),
    new Map([["G", { minSemiMajorAxisM: unreadable({}, Symbol.toStringTag) }]]),
    new Map([["G", new Proxy({}, { ownKeys: fail })]]),
  ]) {
    assert.throws(() => check(systems), { name: "TypeError", message: /RangeError: unavailable/ });
    assert.deepEqual(check(new Map()), expected);
  }
  const reason = unreadable({}, "toString");
  assert.throws(
    () =>
      check({
        get G() {
          throw reason;
        },
      }),
    /unreadable exception/,
  );
  assert.deepEqual(check(new Map()), expected);
  assert.doesNotThrow(() => product.free());
});

test("failed array reads leave an IONEX product and a mutable filter usable", () => {
  const ionex = loadIonex(fixture("synthetic_2map_7x7.20i"));
  const { proxy, revoke } = Proxy.revocable([], {});
  revoke();
  for (const input of [{}, proxy, [proxy]]) {
    assert.throws(() => ionex.slantDelaysBatchResults(input), TypeError);
  }
  assert.deepEqual(ionex.slantDelaysBatchResults([]), []);
  const rows = new Proxy([], { get: () => unreadable({}, Symbol.toPrimitive) });
  assert.throws(
    () => ionex.slantDelaysBatchResults(rows),
    (e) => e === cause,
  );
  assert.throws(
    () => ionex.slantDelaysBatchResults(unreadable([], 0)),
    (e) => e === cause,
  );
  assert.deepEqual(ionex.slantDelaysBatchResults([]), []);
  assert.throws(() => simulateScenarioWithIonex(unreadable({}, "schema_version"), ionex, {}), {
    name: "TypeError",
    message: /invalid scenario schema: RangeError: unavailable/,
  });
  assert.deepEqual(ionex.slantDelaysBatchResults([]), []);
  assert.doesNotThrow(() => ionex.free());

  const { options, epochs } = fixtureJson("relpos.json");
  const filter = new RtklibRelpos(options);
  const { input, ok } = epochs[0];
  assert.throws(() => filter.update({}), TypeError);
  assert.equal(filter.relativeEpochs, 0n);
  assert.throws(
    () => filter.update({ ...input, observations: unreadable([], 0) }),
    (e) => e === cause,
  );
  assert.equal(filter.update(input), ok);
  assert.doesNotThrow(() => filter.free());
});
