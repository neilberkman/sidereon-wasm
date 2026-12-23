// Two-body conversions, initial orbit determination and Lambert transfers
// against the engine's bits, and the documented input ranges of these calls.

import assert from "node:assert/strict";
import { test } from "node:test";

import * as s from "../pkg-node/sidereon.js";
import { f64Bits, fixtureJson } from "./helpers.mjs";

const fx = fixtureJson("v470_goldens.json").twoBody;
const MU = 398_600.4418;

function assertBitsVec(actual, expectedHexes, label) {
  assert.deepEqual(
    Array.from(actual, (value) => f64Bits(value).toString(16).padStart(16, "0")),
    expectedHexes.map((hex) => hex.replace(/^0x/, "")),
    label,
  );
}

const coeFields = (c) => [c.p, c.a, c.ecc, c.incl, c.raan, c.argp, c.nu];
const eqFields = (e) => [e.a, e.h, e.k, e.p, e.q, e.lambda];
const meeFields = (m) => [m.p, m.f, m.g, m.h, m.k, m.l];
const stateFields = (state) => [...state.positionKm, ...state.velocityKmS];
const iodFields = (v) => [...v.velocityKmS, v.theta12Rad, v.theta23Rad, v.coplanarityRad];

test("element and equinoctial conversions match the engine", () => {
  for (const row of fx.conversions) {
    const { mu, name } = row;
    const r = Float64Array.from(row.r);
    const v = Float64Array.from(row.v);
    const coe = s.rv2coe(r, v, mu);
    const eq = s.rv2eq(r, v, mu);
    const mee = s.rv2mee(r, v, mu);
    assertBitsVec(coeFields(coe), row.rv2coe, `${name} rv2coe`);
    assertBitsVec(stateFields(s.coe2rv(coe, mu)), row.coe2rv, `${name} coe2rv`);
    assertBitsVec(eqFields(eq), row.rv2eq, `${name} rv2eq`);
    assertBitsVec(stateFields(s.eq2rv(eq, mu)), row.eq2rv, `${name} eq2rv`);
    assertBitsVec(eqFields(s.coe2eq(coe)), row.coe2eq, `${name} coe2eq`);
    assertBitsVec(coeFields(s.eq2coe(eq)), row.eq2coe, `${name} eq2coe`);
    assertBitsVec(meeFields(mee), row.rv2mee, `${name} rv2mee`);
    assertBitsVec(stateFields(s.mee2rv(mee, mu)), row.mee2rv, `${name} mee2rv`);
    assertBitsVec(meeFields(s.coe2mee(coe)), row.coe2mee, `${name} coe2mee`);
    assertBitsVec(coeFields(s.mee2coe(mee)), row.mee2coe, `${name} mee2coe`);
    assertBitsVec(
      coeFields(s.propagateKepler(coe, mu, 3600)),
      row.propagateKepler3600S,
      `${name} propagateKepler`,
    );
  }
  for (const { mean, ecc, anomalyHex, iterations } of fx.kepler) {
    const solution = s.solveKepler(mean, ecc);
    assertBitsVec([solution.anomaly], [anomalyHex], `solveKepler(${mean}, ${ecc})`);
    assert.equal(solution.iterations, iterations, `solveKepler(${mean}, ${ecc}) iterations`);
  }
});

test("initial orbits and Lambert transfers match the engine", () => {
  const vectors = (rows) => rows.map((row) => Float64Array.from(row));
  using gibbs = s.iodGibbs(...vectors(fx.gibbs.r));
  assertBitsVec(iodFields(gibbs), fx.gibbs.outHex, "iodGibbs");
  using herrick = s.iodHerrickGibbs(...vectors(fx.herrickGibbs.r), ...fx.herrickGibbs.jd);
  assertBitsVec(iodFields(herrick), fx.herrickGibbs.outHex, "iodHerrickGibbs");
  const { decl, rtasc, jd, jdf, site, stateHex } = fx.gauss;
  using gauss = s.iodGaussAngles(...vectors([decl, rtasc, jd, jdf, site.flat()]));
  assertBitsVec(stateFields(gauss), stateHex, "iodGaussAngles");
  const [r1, r2] = vectors(fx.lambert.r);
  for (const { motion, dtS, velocitiesHex } of fx.lambert.transfers) {
    using transfer = s.lambertBattin(r1, r2, new Float64Array(3), dtS, motion, "low", 0);
    assertBitsVec(
      [...transfer.departureVelocityKmS, ...transfer.arrivalVelocityKmS],
      velocitiesHex,
      `lambertBattin ${motion}`,
    );
  }
});

test("an energy next to zero keeps a finite semi-major axis", () => {
  const r = Float64Array.from([7000, 0, 0]);
  const escape = Math.sqrt((2 * MU) / 7000);
  for (const [factor, sign] of [
    [1 - 5e-13, 1],
    [1 + 5e-13, -1],
  ]) {
    const v = Float64Array.from([0, escape * factor, 0]);
    const { a } = s.rv2coe(r, v, MU);
    assert.ok(Number.isFinite(a) && Math.sign(a) === sign, `a = ${a}`);
    if (sign > 0) {
      const n = s.meanMotionFromState(r, v);
      assert.ok(Math.abs(n / Math.sqrt(MU / a ** 3) - 1) < 1e-12, `n = ${n}`);
    }
  }
});

test("conversions refuse inputs outside their documented range", () => {
  const R = Float64Array.from([7000, 100, 200]);
  const V = Float64Array.from([0.1, 7.4, 1.0]);
  const scaled = (vector, factor) => vector.map((x) => x * factor);
  const refused = (call, detail, label) =>
    assert.throws(
      call,
      (err) => {
        assert.equal(err.name, "Error", label);
        assert.equal(err.detail?.family, detail.family, label);
        if (detail.cause) assert.equal(err.detail.cause.kind, detail.cause, label);
        if (detail.kind) assert.equal(err.detail.kind, detail.kind, label);
        return true;
      },
      label,
    );

  for (const [r, v, mu, label] of [
    [scaled(R, 1e12), V, MU, "position length"],
    [R, scaled(V, 1e9), MU, "speed"],
    [R, V, 1e16, "gravitational parameter"],
    [R, scaled(R, 1e-3), MU, "rectilinear"],
  ]) {
    refused(() => s.rv2coe(r, v, mu), { family: "elements" }, `rv2coe ${label}`);
    refused(() => s.rv2eq(r, v, mu), { family: "equinoctial" }, `rv2eq ${label}`);
    refused(() => s.rv2mee(r, v, mu), { family: "equinoctial" }, `rv2mee ${label}`);
  }

  const coe = s.rv2coe(R, V, MU);
  const elements = { family: "elements" };
  refused(() => s.coe2rv({ ...coe, ecc: 1.5, nu: 3 }, MU), elements, "beyond the asymptote");
  refused(() => s.coe2rv({ ...coe, nu: 1e10 }, MU), elements, "angle");

  for (const [convert, anomaly, ecc, cause] of [
    [s.solveKepler, 1e10, 0.1],
    [s.meanToEccentric, 1e10, 0.1],
    [s.meanToEccentric, 1e61, 2],
    [s.meanToTrue, 1, 1e7],
    [s.eccentricToMean, 1e10, 0.1],
    [s.eccentricToMean, 141, 2],
    [s.eccentricToTrue, 1e21, 1],
    [s.trueToEccentric, 3, 2, "beyondAsymptote"],
    [s.trueToMean, 1e10, 0.1, "inconsistentElements"],
    [s.trueToMean, 3, 2, "beyondAsymptote"],
    [s.trueToEccentric, Math.PI, 1, "beyondAsymptote"],
    [s.trueToMean, Math.PI, 1, "beyondAsymptote"],
  ]) {
    refused(
      () => convert(anomaly, ecc),
      { family: "anomaly", cause },
      `${convert.name}(${anomaly}, ${ecc})`,
    );
  }
  refused(() => s.propagateKepler(coe, MU, 1e16), { family: "anomaly" }, "time difference");

  // The pole of the prograde factor is an inclination of pi.
  const pole = { family: "equinoctial", cause: "retrogradePole" };
  const mee = { p: 7000, f: 0.01, g: 0, h: 1e20, k: 0, l: 0.5, retrograde: "prograde" };
  const eq = { a: 7000, h: 0.01, k: 0, p: 1e20, q: 0, lambda: 0.5, retrograde: "prograde" };
  refused(() => s.mee2coe(mee), pole, "mee2coe pole");
  refused(() => s.mee2rv(mee, MU), pole, "mee2rv pole");
  refused(() => s.eq2coe(eq), pole, "eq2coe pole");
  refused(() => s.eq2rv(eq, MU), pole, "eq2rv pole");
  refused(() => s.coe2mee({ ...coe, incl: Math.PI - 1e-11 }), pole, "coe2mee pole");
  assert.ok(s.coe2mee({ ...coe, incl: Math.PI - 1e-9 }).h > 1e8);

  const circular = { ...coe, ecc: 1e-9, orbitType: "circularInclined", arglat: 1 };
  refused(() => s.coe2rv(circular, MU), { family: "elements", cause: "degenerateOrbit" }, "coe2rv");
  for (const [name, convert, input] of [
    ["coe2eq", s.coe2eq, circular],
    ["coe2mee", s.coe2mee, circular],
    ["coe2eq sign of a", s.coe2eq, { ...coe, a: -coe.a }],
    ["coe2eq inclination", s.coe2eq, { ...coe, incl: 4 }],
    ["coe2mee inclination", s.coe2mee, { ...coe, incl: 4 }],
  ]) {
    assert.throws(
      () => convert(input),
      (err) => err.detail.cause.cause?.kind === "inconsistentElements",
      name,
    );
  }
  assert.deepEqual(s.coe2mee({ ...coe, a: 1 }), s.coe2mee(coe));
  assert.equal(s.propagateKepler({ ...coe, ecc: 1, a: 7000 }, MU, 60).p, coe.p);

  const next = Float64Array.from([0, 8000, 500]);
  const iod = (kind) => ({ family: "IodError", kind });
  refused(
    () => s.iodGibbs(R, scaled(R, 2), next),
    iod("orbit_not_possible"),
    "Gibbs collinear pair",
  );
  refused(
    () => s.iodGibbs(R, next, scaled(next, 2)),
    iod("collinear_vectors"),
    "Gibbs second pair",
  );
  for (const [end, dt, label] of [
    [scaled(R, 1e12), 3000, "length"],
    [scaled(R, 2), 3000, "parallel"],
    [next, 1e16, "time"],
  ]) {
    assert.throws(() => s.lambertBattin(R, end, V, dt, "short", "low", 0), Error, label);
  }
});

test("conversions accept every open-orbit true anomaly short of the asymptote", () => {
  // Doubles next to pi are 2^-51 apart.
  const short = Math.PI - 2 ** -51;
  assert.ok(
    Math.abs(s.trueToEccentric(short, 1) / (2 / (Math.PI - short + 1.2246e-16)) - 1) < 1e-4,
  );
  assert.ok(Number.isFinite(s.trueToMean(short, 1)));
  const nu = Math.acos(-1 / 1.5) - 1e-10;
  const anomaly = s.trueToEccentric(nu, 1.5);
  assert.ok(Math.abs(s.eccentricToTrue(anomaly, 1.5) - nu) < 1e-15);
  assert.ok(Number.isFinite(s.eccentricToMean(140, 2)));

  const coe = s.rv2coe(Float64Array.of(7000, 100, 200), Float64Array.of(0.1, 7.4, 1), MU);
  const open = { ...coe, ecc: 1.5, a: coe.p / (1 - 1.5 ** 2), nu };
  assert.ok(Number.isFinite(s.coe2eq(open).lambda));
  assert.ok(s.propagateKepler({ ...open, nu: -nu }, MU, 60).nu > 0);

  // Position and velocity are refused where 1 + e cos(nu) is below 5e-31.
  const parabola = { ...coe, ecc: 1, a: Infinity, nu: short };
  assert.ok(Number.isFinite(s.coe2mee(parabola).l));
  assert.throws(
    () => s.coe2rv(parabola, MU),
    (err) => err.detail.cause.kind === "degenerateOrbit",
  );
  assert.throws(
    () => s.mee2rv(s.coe2mee(parabola), MU),
    (err) => err.detail.family === "equinoctial",
  );
  assert.ok(s.coe2rv({ ...parabola, nu: Math.PI - 1e-14 }, MU).positionKm.every(Number.isFinite));
});

test("propagateKepler accepts an inclination less than 1e-10 rad outside [0, pi]", () => {
  const coe = s.rv2coe(Float64Array.of(7000, 100, 200), Float64Array.of(0.1, 7.4, 1), MU);
  for (const incl of [-5e-11, Math.PI + 5e-11]) {
    assert.equal(s.propagateKepler({ ...coe, incl }, MU, 60).incl, incl);
  }
  for (const [convert, incl] of [
    [(input) => s.propagateKepler(input, MU, 60), -1e-9],
    [(input) => s.propagateKepler(input, MU, 60), Math.PI + 1e-9],
    [s.coe2eq, -5e-11],
    [s.coe2mee, -5e-11],
  ]) {
    assert.throws(
      () => convert({ ...coe, incl }),
      (err) => {
        const { cause } = err.detail;
        return (cause.cause ?? cause).kind === "inconsistentElements";
      },
    );
  }
  const negative = { ...coe, ecc: -0.1 };
  assert.throws(
    () => s.coe2rv(negative, MU),
    (err) => err.detail.cause.kind === "degenerateOrbit",
  );
  assert.throws(
    () => s.coe2mee(negative),
    (err) => err.detail.cause.cause.kind === "negativeEccentricity",
  );
});

test("Earth Phase A and B keep their own gravitational parameter", () => {
  const finalState = (forceModel, muKm3S2) => {
    using provider = new s.Iers2010EarthOrientationProvider([
      new s.Iers2010EopSample(60_312, 0, 0, 0, 0, 0, 0),
      new s.Iers2010EopSample(60_318, 0, 0, 0, 0, 0, 0),
    ]);
    using context = new s.PropagationContext().withBodyFixedFrameProvider(provider);
    const epochS = 757_598_400; // 2024-01-04
    using arc = s.propagateState({
      epochS,
      positionKm: [7000, 100, 200],
      velocityKmS: [0.1, 7.4, 1.0],
      timesS: [epochS, epochS + 600],
      forceModel,
      muKm3S2,
      context,
    });
    return Array.from(arc.positionKm);
  };
  for (const model of ["earthPhaseA", { kind: "earthPhaseB", maxDegree: 4 }]) {
    assert.equal(finalState(model, undefined).length, 6);
    assert.throws(
      () => finalState(model, 400_000),
      (error) => error instanceof TypeError && /own gravitational parameter/.test(error.message),
    );
  }
  const composite = { kind: "composite", zonal: "j2_j6", relativity: true };
  for (const model of ["two_body", "two_body_j2", composite]) {
    assert.notDeepEqual(finalState(model, 400_000), finalState(model, undefined));
  }
});
