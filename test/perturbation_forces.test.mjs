// Single forces, the derivative of a state, difference quotients and tide coefficients.
import { test } from "node:test";
import assert from "node:assert/strict";
import * as s from "../pkg-node/sidereon.js";

const vec = (...values) => Float64Array.from(values);
/** 2024-01-01 in TDB seconds from J2000, near enough. */
const TDB = 757339269.184;
const state = new s.CartesianState(TDB, vec(6800, 1500, 2100), vec(-1.2, 6.9, 2.4));
const plain = new s.PropagationContext();
const context = plain.withBodyFixedFrameProvider(
  new s.Iers2010EarthOrientationProvider(
    [60309, 60310, 60311].map((day) => new s.Iers2010EopSample(day, 0.2, 0.4, 0, 0.001, 0, 0)),
  ),
);
const only = (parts) => s.ForceModel.fromOptions({ twoBody: false, ...parts });
const near = (left, right, relative, absolute = 0) => {
  assert.equal(left.length, right.length);
  left.forEach((value, i) => {
    const tolerance = absolute + relative * Math.abs(right[i]);
    assert.ok(Math.abs(value - right[i]) <= tolerance, `${i}: ${value} ${right[i]}`);
  });
};
const sum = (vectors) => [0, 1, 2].map((i) => vectors.reduce((total, v) => total + v[i], 0));

test("the parts of a composite force one by one", () => {
  const parts = {
    zonal: "j2_j6",
    thirdBody: true,
    relativity: true,
    solidEarthTide: true,
    solidEarthPoleTide: true,
  };
  const single = Object.entries(parts).map(([name, value]) =>
    only({ [name]: value }).acceleration(state, context),
  );
  const together = s.stateDerivative(only(parts), state, context);
  near(together.velocityRateKmS2, sum(single), 1e-12);
  assert.deepEqual(together.positionRateKmS, state.velocityKmS);
  assert.throws(() => s.ForceModel.fromOptions(null), TypeError);
  assert.throws(() => only({ tide: true }), TypeError);
});

test("the constants of the tides of a force", () => {
  const acceleration = (tide) => only({ solidEarthPoleTide: tide }).acceleration(state, context);
  // The change of a coefficient does not depend on the constants, the acceleration does.
  near(
    acceleration({ muEarthKm3S2: 398600.4415 * 2 }),
    acceleration(true).map((a) => 2 * a),
    1e-9,
  );
  const solid = (tide) => only({ solidEarthTide: tide }).acceleration(state, context);
  assert.deepEqual(solid({ tideSystem: "tideFree", frequencyDependent: true }), solid(true));
  assert.notDeepEqual(solid({ frequencyDependent: false }), solid(true));
  assert.notDeepEqual(solid({ gmMoonKm3S2: 1 }), solid(true));
  assert.throws(() => solid({ referenceRadiusKm: -1 }));
  assert.throws(() => acceleration({ tideSystem: "tideFree" }), TypeError);
});

test("the equations of motion", () => {
  const body = s.ForceModel.twoBody();
  const { positionRateKmS, velocityRateKmS2 } = s.stateDerivative(body, state, plain);
  assert.deepEqual(positionRateKmS, vec(-1.2, 6.9, 2.4));
  assert.deepEqual(velocityRateKmS2, body.acceleration(state, plain));
  assert.throws(() => s.stateDerivative(only({ solidEarthTide: true }), state, plain));
});

test("difference quotients of a force and of a function", () => {
  const body = s.ForceModel.twoBody();
  const exact = body.accelerationPartials(
    body.parameters().map(({ value }) => value),
    state,
    plain,
  );
  const ofModel = s.differenceQuotientPartials(body, state);
  const ofFunction = s.differenceQuotientPartials((at) => body.acceleration(at, plain), state);
  assert.ok(ofFunction.equals(ofModel));
  near(ofModel.wrtPosition, exact.wrtPosition, 1e-6);
  const drag = s.differenceQuotientPartials(
    ({ velocityKmS }) => Array.from(velocityKmS, (rate) => -0.5 * rate),
    state,
  );
  near(drag.wrtVelocity, [-0.5, 0, 0, 0, -0.5, 0, 0, 0, -0.5], 0, 1e-9);

  const tide = only({ solidEarthPoleTide: true });
  assert.throws(() => s.differenceQuotientPartials(tide, state));
  assert.ok(
    s.differenceQuotientPartials(tide, state, { context }).wrtPosition.some((v) => v !== 0),
  );

  // A function that uses the same call for another function.
  const inner = (at) => {
    const partials = s.differenceQuotientPartials(({ positionKm }) => [...positionKm], at);
    return at.positionKm.map((value) => value * partials.wrtPosition[0]);
  };
  near(
    s.differenceQuotientPartials(inner, state).wrtPosition,
    [1, 0, 0, 0, 1, 0, 0, 0, 1],
    0,
    1e-6,
  );
});

test("what difference quotients refuse", () => {
  const thrown = { reason: "function" };
  const fail = () => {
    throw thrown;
  };
  assert.throws(
    () => s.differenceQuotientPartials(fail, state),
    (error) => error === thrown,
  );
  const zero = () => [0, 0, 0];
  assert.throws(() => s.differenceQuotientPartials(zero, state, { context }), /context/);
  assert.throws(() => s.differenceQuotientPartials(zero, state, { parameters: [] }), /parameters/);
  assert.throws(() => s.differenceQuotientPartials(() => [0, 0], state), TypeError);
  assert.throws(() => s.differenceQuotientPartials(() => "0", state), TypeError);
  assert.throws(() => s.differenceQuotientPartials("two_body", state), TypeError);
  assert.equal(state.epochTdbSeconds, TDB);
});

test("difference quotients at stated parameters", () => {
  const force = new s.EmpiricalRtnAcceleration()
    .withTerm(s.RtnAxis.Radial, s.EmpiricalHarmonic.Constant, 1e-9)
    .asForceModel();
  const values = force.parameters().map(({ value }) => value);
  const first = s.differenceQuotientPartials(force, state);
  assert.ok(first.equals(s.differenceQuotientPartials(force, state, { parameters: values })));
  const twice = s.differenceQuotientPartials(force, state, {
    parameters: values.map((value) => 2 * value),
  });
  near(
    twice.wrtPosition,
    first.wrtPosition.map((value) => 2 * value),
    1e-6,
    1e-20,
  );
});

test("the coefficients of the solid tides", () => {
  const distances = { sun: 149597870.7, moon: 384400 };
  const bodies = [vec(0, 0, distances.sun), vec(0, 0, distances.moon)];
  const constants = {
    ...{ muEarthKm3S2: 398600.4415, referenceRadiusKm: 6378.1363 },
    ...{ gmSunKm3S2: 132712440041.9394, gmMoonKm3S2: 4902.800066 },
  };
  const corrections = s.solidEarthTideCorrectionsForBodies(...bodies, constants);
  assert.equal(corrections.length, 10);
  const of = (degree, order) =>
    corrections.find((one) => one.degree === degree && one.order === order);
  // IERS Conventions (2010), equation 6.6, for a Sun and a Moon over the pole, where the
  // normalized Legendre function of degree 3 is the root of 7.
  const raised = (gm, distance) =>
    (gm / constants.muEarthKm3S2) * (constants.referenceRadiusKm / distance) ** 4;
  const both =
    raised(constants.gmSunKm3S2, distances.sun) + raised(constants.gmMoonKm3S2, distances.moon);
  const expected = (0.093 / 7) * both;
  near([of(3, 0).c], [expected * Math.sqrt(7)], 1e-6);
  near([of(2, 2).c], [0], 0, 1e-20);

  const zero = s.solidEarthTideCorrectionsForBodies(...bodies, {
    ...constants,
    tideSystem: "zeroTide",
  });
  // Equation 6.14, the permanent part.
  near([Math.abs(zero[0].c - corrections[0].c)], [4.4228e-8 * 0.3146 * 0.3019], 1e-6);

  const [still, full] = [false, undefined].map((frequencyDependent) =>
    s.solidEarthTideCorrections(TDB, context, { frequencyDependent }),
  );
  assert.deepEqual(
    still.map((one, i) => one.equals(full[i])),
    [false, false, false, true, true, true, true, true, true, true],
  );
  assert.throws(() => s.solidEarthTideCorrections(TDB, plain));
  assert.throws(
    () => s.solidEarthTideCorrectionsForBodies(...bodies, { frequencyDependent: true }),
    /frequencyDependent/,
  );
  assert.throws(() => s.solidEarthTideCorrections(TDB, context, { tide: 1 }), TypeError);
});

test("the coefficient of the pole tide", () => {
  const scales = s.TimeScales.fromUtc(2024, 1, 1);
  const pole = { xpArcsec: 0.2, ypArcsec: 0.4 };
  const correction = s.poleTideCorrection(scales, pole);
  assert.deepEqual([correction.degree, correction.order], [2, 1]);
  assert.ok(Math.abs(correction.c) > 0 && Math.abs(correction.c) < 1e-8);
  assert.throws(() => s.poleTideCorrection(scales, null), TypeError);
  assert.throws(() => s.poleTideCorrection(scales, pole, { tideSystem: "tideFree" }), TypeError);
});

test("the state between the steps and the work of an integrator", () => {
  const propagator = new s.StatePropagator(state, {
    integratorOptions: { method: s.IntegrationMethod.DormandPrince54 },
  });
  const result = propagator.propagateTo(TDB + 600, { denseOutput: true });
  const at = result.dense.stateAt(TDB + 321.5);
  const direct = propagator.propagateTo(TDB + 321.5).finalState;
  near(at.positionKm, direct.positionKm, 1e-7);
  assert.equal(at.epochTdbSeconds, TDB + 321.5);
  assert.throws(() => result.dense.stateAt(TDB + 700), RangeError);
  assert.throws(() => result.dense.stateAt(NaN), RangeError);
  const { acceptedSteps, rejectedSteps, evaluations } = result.stats;
  assert.equal(acceptedSteps, result.points.length - 1);
  assert.ok(rejectedSteps >= 0 && evaluations > 6 * acceptedSteps);
});
