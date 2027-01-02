// Run in an installed package, under both Node and browser conditions.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { join } from "node:path";
import * as full from "@neilberkman/sidereon";
import * as orbits from "@neilberkman/sidereon/orbits";
import * as positioning from "@neilberkman/sidereon/positioning";

const require = createRequire(import.meta.url);
const entries = [full, orbits, positioning];
for (const [index, api] of entries.entries()) {
  const specifier = "@neilberkman/sidereon" + ["", "/orbits", "/positioning"][index];
  const loader = import.meta.resolve(specifier);
  const bytes = readFileSync(new URL("./sidereon_bg.wasm", loader));
  const binary = new WebAssembly.Module(bytes);
  if (loader.endsWith(".cjs")) {
    assert.equal(require(specifier), api.default);
  } else {
    await api.default({ module_or_path: binary });
  }
  const exports = new Set(WebAssembly.Module.exports(binary).map((item) => item.name));
  const source = readFileSync(new URL(loader), "utf8");
  for (const [, name] of source.matchAll(/\bwasm\.(\w+)/g)) {
    assert.ok(exports.has(name), specifier + " calls a missing WebAssembly export " + name);
  }
  const types = readFileSync(
    new URL(loader.endsWith(".cjs") ? "sidereon.d.cts" : "sidereon.d.ts", loader),
    "utf8",
  );
  const declared = new Set(["default", "module.exports"]);
  for (const [, name] of types.matchAll(/^export (?:class|enum|function|const) (\w+)/gm)) {
    declared.add(name);
    assert.ok(name in api, specifier + " declares a missing export " + name);
  }
  assert.deepEqual(
    Object.keys(api).filter((name) => !declared.has(name)),
    [],
    specifier,
  );
  for (const [, name, body] of types.matchAll(/^export class (\w+) \{([\s\S]*?)^\}/gm)) {
    assert.ok(body.includes("private readonly __sidereonEntry"), name);
    const members = new Set(["constructor"]);
    for (const [, isStatic, member] of body.matchAll(
      /^ {4}(static )?(?:readonly |get |set )?(\w+)[(:]/gm,
    )) {
      if (!isStatic) members.add(member);
      assert.ok(
        member in (isStatic ? api[name] : api[name].prototype),
        specifier + " lacks " + name + "." + member,
      );
    }
    for (const key of Object.getOwnPropertyNames(api[name].prototype)) {
      assert.ok(
        key.startsWith("__") || members.has(key),
        specifier + " has no declaration for " + name + "." + key,
      );
    }
  }
}

const fixture = (name) => readFileSync(join(process.argv[2], name));
const day = fixture("sp3/made_up_day_20201770000_01D_05M.sp3");
const navigation = fixture("nav/ESBC00DNK_R_20201770000_01D_MN.rnx");
const observations = fixture("obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx");
const foreign = {
  name: "TypeError",
  message: /must be a live \w+ handle .*another Sidereon entry or instance/,
};
for (const a of entries) {
  using clock = a.ClockInstant.fromUnixSeconds(a.TimeScale.Utc, 0n);
  using sp3 = a.loadSp3(day);
  using leaps = a.parseLeapSecondsList(fixture("eop/iers_leap-seconds.list"));
  assert.ok(clock.equals(clock));
  using limits = new a.GeometryQualityThresholds(100, 4);
  const classify = (thresholds) => a.classifyGeometryQuality(4, 4, 2, 120, 2, false, thresholds);
  using quality = classify(limits);
  assert.equal(quality.tier, a.ObservabilityTier.Weak);
  assert.throws(() => classify(structuredClone(limits)), foreign);
  assert.throws(() => a.mergeSp3([structuredClone(sp3)], {}), foreign);

  // Even restoring the original prototype cannot make a copy own a pointer.
  const clone = structuredClone(clock);
  for (const copy of [clone, Object.assign(Object.create(a.ClockInstant.prototype), clone)]) {
    assert.throws(() => clock.equals(copy), foreign);
    assert.throws(() => clock.toUnixSeconds.call(copy), foreign);
    assert.throws(() => clock.free.call(copy), foreign);
    assert.throws(() => clock[Symbol.dispose].call(copy), foreign);
    assert.equal(clock.toUnixSeconds(), 0n);
  }
  const unexpected = () => {
    throw new Error("unexpected diagnostic read");
  };
  assert.throws(() => clock.equals(new Proxy({}, { get: unexpected })), {
    name: "TypeError",
    message: /must be a live ClockInstant handle/,
  });
  class Limits extends a.GeometryQualityThresholds {}
  using subclass = new Limits(100, 4);
  using result = classify(subclass);
  assert.equal(result.tier, quality.tier);
  const freed = a.ClockInstant.fromUnixSeconds(a.TimeScale.Utc, 0n);
  freed.free();
  assert.throws(() => clock.equals(freed), {
    name: "TypeError",
    message: /^other must be a live ClockInstant handle$/,
  });
  assert.throws(() => freed.toUnixSeconds(), /null pointer passed to rust/);
  if (a.sp3OrbitEvents) {
    let reads = 0;
    const products = [null];
    Object.defineProperty(products, 0, {
      get() {
        if (++reads > 1) unexpected();
        return null;
      },
    });
    assert.throws(() => a.sp3OrbitEvents(products, {}), {
      name: "TypeError",
      message: /products\[0\] must be a live Sp3 handle/,
    });
    assert.equal(reads, 1);
  }
  for (const b of entries) {
    if (a === b) continue;
    using other = b.ClockInstant.fromUnixSeconds(b.TimeScale.Utc, 0n);
    assert.throws(() => other.equals(clock), foreign);
    assert.throws(() => b.classifyGeometryQuality(4, 4, 2, 120, 2, false, limits), foreign);
    assert.throws(() => other.equals.call(clock, other), foreign);
    assert.throws(() => new b.TimeTables(leaps, []), foreign);
    assert.throws(() => b.mergeSp3([sp3], {}), foreign);
    if (b.solveSpp) assert.throws(() => b.solveSpp(sp3, {}), foreign);
    if (a.PropagationContext && b.PropagationContext) {
      using context = new a.PropagationContext();
      using local = new b.PropagationContext();
      using product = b.loadSp3(day);
      assert.throws(
        () =>
          b.sp3OrbitEvents([product], {
            gapFit: { maxGapS: 3600, fit: { propagationContext: context } },
          }),
        foreign,
      );
      assert.equal(local.ut1Departure(), undefined);
    }
  }
  assert.ok(clock.equals(clock));
  assert.ok(sp3.epochCount > 0);
}

// Compare typed arrays as bytes, including signed zeros and NaN payloads.
const bytes = (array) =>
  Buffer.from(new Uint8Array(array.buffer, array.byteOffset, array.byteLength));
const numbers = (array) => bytes(Float64Array.from(array));
const epochs = BigInt64Array.from(
  { length: 64 },
  (_, i) => 1704110400000000n + BigInt(i) * 60000000n,
);
function refused(call) {
  try {
    call();
  } catch (error) {
    assert.ok(error instanceof Error && !(error instanceof WebAssembly.RuntimeError));
    return [error.name, error.message, error.detail];
  }
  assert.fail("invalid input accepted");
}
function common(s) {
  using sp3 = s.loadSp3(day);
  const times = Float64Array.from(
    { length: 64 },
    (_, i) => sp3.declaredStartJ2000Seconds + 600 + 31.25 * i,
  );
  const samples = sp3.satellites.slice(0, 8).map((id) => {
    using result = sp3.interpolate(id, times);
    return [bytes(result.positionM), bytes(result.clockS)];
  });
  using frames = s.temeToGcrs(
    Float64Array.from({ length: 3 * epochs.length }, (_, i) => [7000, 1, 200][i % 3]),
    Float64Array.from({ length: 3 * epochs.length }, (_, i) => [0, 7.5, -1][i % 3]),
    epochs,
    true,
  );
  return [
    samples,
    bytes(frames.positionKm),
    bytes(frames.velocityKmS),
    refused(() => sp3.interpolate("G99", times)),
    refused(() => s.parseRinexNav(Buffer.from("bad"))),
    refused(() => s.Instant.fromUtc(2024, 13, 1, 0, 0, 0)),
  ];
}
function trajectory(s) {
  using tle = new s.Tle(
    "1 25544U 98067A   24001.50000000  .00016717  00000-0  10270-3 0  9009",
    "2 25544  51.6400 208.8657 0002644 250.3037 109.7782 15.49560812999990",
  );
  using arc = tle.propagate(epochs);
  using bodies = s.sunMoonEci(epochs);
  return [
    bytes(arc.positionKm),
    bytes(arc.velocityKmS),
    bytes(bodies.sun),
    bytes(bodies.moon),
    numbers(Array.from(epochs, (_, i) => s.meanToEccentric(i / 12, 0.17))),
    refused(() => new s.Tle("bad", "bad")),
  ];
}
function fixes(s) {
  using sp3 = s.loadSp3(day);
  using nav = s.parseRinexNav(navigation);
  using obs = s.parseRinexObs(observations);
  const solutions = s
    .sppInputsFromRinexObs(nav, obs, {})
    .slice(0, 3)
    .map((row) => {
      const request = {
        ...row,
        observations: row.observations.filter((o) => o.satelliteId.startsWith("G")),
      };
      return [nav, sp3].map((source) => {
        using solution = s.solveSpp(source, request);
        return [
          bytes(solution.positionM),
          bytes(solution.residualsM),
          bytes(solution.positionCovarianceEcefM2),
        ];
      });
    });
  assert.ok(solutions.length);
  return [
    solutions,
    numbers(Object.values(s.araimLpv200Allocation())),
    numbers([
      s.pppSlantTecFromCodeGeometryFreeM(2, 1575420000, 1227600000),
      s.dopplerToRangeRate(123.4, 1575420000),
    ]),
    refused(() => s.dopplerToRangeRate(10, 0)),
    refused(() => s.pppSlantTecFromCodeGeometryFreeM(1, 1, 1)),
  ];
}
// Two 120-epoch arcs. Translate the field names of the reference data.
function arc(name) {
  return JSON.parse(fixture(name), (_, value) => {
    if (!value || typeof value !== "object" || Array.isArray(value)) return value;
    return Object.fromEntries(
      Object.entries(value).map(([key, part]) => [
        key.replace(/_([a-z0-9])/g, (_, letter) => letter.toUpperCase()),
        part,
      ]),
    );
  });
}
function precise(s) {
  const { sp3File, epochs, initialState, config } = arc("ppp_esbc.json");
  const { opts, weights, ...model } = config;
  using product = s.loadSp3(fixture("sp3/" + sp3File));
  using solution = s.solvePppFloat(product, epochs, initialState, {
    ...model,
    options: opts,
    weights: {
      codeWeight: weights.code,
      phaseWeight: weights.phase,
      elevationWeighting: weights.elevationWeighting,
    },
  });
  return [
    bytes(solution.positionM),
    bytes(solution.positionCovarianceEcefM2),
    bytes(solution.epochClocksM),
    numbers(Object.values(solution.ambiguitiesM)),
    solution.residuals,
  ];
}
function baseline(s) {
  const {
    epochs,
    baseArpM,
    ambiguityIds,
    ambiguitySatellites,
    wavelengthsM,
    offsetsM,
    model,
    floatOpts,
    fixedOpts,
    residualOpts,
    floatOnlySystems,
    initialBaselineM,
  } = arc("rtk_wtzr.json");
  using solution = s.solveRtkFixed({
    epochs,
    base: baseArpM,
    ambiguityIds,
    ambiguitySatellites,
    wavelengthsM,
    offsetsM,
    model: {
      ...model,
      stochastic: model.stochastic.kind,
      elevationWeighting: model.stochastic.elevationWeighting,
    },
    floatOptions: floatOpts,
    fixedOptions: fixedOpts,
    residualOptions: residualOpts,
    floatOnlySystems,
    initialBaselineM,
  });
  return [
    bytes(solution.floatBaselineM),
    bytes(solution.fixedBaselineM),
    numbers(Object.values(solution.fixedAmbiguitiesM)),
    solution.fixedAmbiguitiesCycles,
  ];
}

const reference = common(full);
for (const entry of [orbits, positioning]) assert.deepEqual(common(entry), reference);
assert.deepEqual(trajectory(orbits), trajectory(full));
assert.deepEqual(fixes(positioning), fixes(full));
assert.deepEqual(precise(positioning), precise(full));
assert.deepEqual(baseline(positioning), baseline(full));
