import { test } from "node:test";
import assert from "node:assert/strict";

import { propagateState, Tle, GroundStation, IntegrationMethod } from "../pkg-node/sidereon.js";
import { fixtureJson, hexToF64 } from "./helpers.mjs";

test("numerical propagation matches core bit for bit", () => {
  const fx = fixtureJson("numerical_propagation.json");
  const opts = fx.options;

  // The reference leaves the method to the engine.
  const eph = propagateState({
    epochS: hexToF64(fx.epoch_s_hex),
    positionKm: fx.position_km_hex.map(hexToF64),
    velocityKmS: fx.velocity_km_s_hex.map(hexToF64),
    timesS: fx.samples.map((s) => hexToF64(s.time_s_hex)),
    forceModel: fx.force_model,
    absTol: opts.abs_tol,
    relTol: opts.rel_tol,
    initialStepS: opts.initial_step_s,
    minStepS: opts.min_step_s,
    maxStepS: opts.max_step_s,
    maxSteps: opts.max_steps,
  });

  const n = fx.samples.length;
  assert.equal(eph.epochCount, n);
  const times = eph.timesS;
  const pos = eph.positionKm;
  const vel = eph.velocityKmS;
  const states = eph.states;
  assert.equal(times.length, n);
  assert.equal(pos.length, n * 3);
  assert.equal(vel.length, n * 3);
  assert.equal(states.length, n * 6);

  fx.samples.forEach((sample, i) => {
    // Output epochs are passed straight through: bit-exact, no tolerance.
    assert.equal(times[i], hexToF64(sample.time_s_hex));
    const expPos = sample.position_km_hex.map(hexToF64);
    const expVel = sample.velocity_km_s_hex.map(hexToF64);
    for (let axis = 0; axis < 3; axis++) {
      assert.equal(pos[i * 3 + axis], expPos[axis], `pos[${i}][${axis}]`);
      assert.equal(vel[i * 3 + axis], expVel[axis], `vel[${i}][${axis}]`);
      // states layout is [x, y, z, vx, vy, vz].
      assert.equal(states[i * 6 + axis], expPos[axis], `states pos[${i}][${axis}]`);
      assert.equal(states[i * 6 + axis + 3], expVel[axis], `states vel[${i}][${axis}]`);
    }
  });
});

test("first numerical sample echoes the initial state bit-exact", () => {
  const fx = fixtureJson("numerical_propagation.json");
  const opts = fx.options;
  const eph = propagateState({
    epochS: hexToF64(fx.epoch_s_hex),
    positionKm: fx.position_km_hex.map(hexToF64),
    velocityKmS: fx.velocity_km_s_hex.map(hexToF64),
    timesS: fx.samples.map((s) => hexToF64(s.time_s_hex)),
    forceModel: fx.force_model,
    integrator: fx.integrator,
    absTol: opts.abs_tol,
    relTol: opts.rel_tol,
    initialStepS: opts.initial_step_s,
    minStepS: opts.min_step_s,
    maxStepS: opts.max_step_s,
    maxSteps: opts.max_steps,
  });
  const expPos = fx.position_km_hex.map(hexToF64);
  const pos = eph.positionKm;
  // The sampler holds the initial state until the first requested epoch, so the
  // first sample is the input verbatim regardless of libm.
  for (let axis = 0; axis < 3; axis++) {
    assert.equal(pos[axis], expPos[axis]);
  }
});

test("two-body circular orbit returns to its start after one period", () => {
  const mu = 398600.4418;
  const r = 7000.0;
  const v = Math.sqrt(mu / r);
  const period = hexToF64(fixtureJson("numerical_models.json").onePeriodTdbSeconds);
  const eph = propagateState({
    epochS: 0.0,
    positionKm: [r, 0.0, 0.0],
    velocityKmS: [0.0, v, 0.0],
    timesS: [0.0, period],
    forceModel: "two_body",
    integrator: "dp54",
    absTol: 1e-12,
    relTol: 1e-12,
  });
  const pos = eph.positionKm;
  assert.ok(Math.abs(pos[3] - r) < 1e-6);
  assert.ok(Math.abs(pos[4]) < 1e-6);
});

test("empty times returns an empty ephemeris", () => {
  const eph = propagateState({
    epochS: 0.0,
    positionKm: [7000.0, 0.0, 0.0],
    velocityKmS: [0.0, 7.5, 0.0],
    timesS: [],
  });
  assert.equal(eph.epochCount, 0);
  assert.equal(eph.timesS.length, 0);
  assert.equal(eph.positionKm.length, 0);
  assert.equal(eph.velocityKmS.length, 0);
  assert.equal(eph.states.length, 0);
});

test("bad position shape throws TypeError", () => {
  assert.throws(
    () =>
      propagateState({
        epochS: 0.0,
        positionKm: [7000.0, 0.0], // length 2, not 3
        velocityKmS: [0.0, 7.5, 0.0],
        timesS: [0.0, 60.0],
      }),
    TypeError,
  );
});

test("unknown force model throws TypeError", () => {
  assert.throws(
    () =>
      propagateState({
        epochS: 0.0,
        positionKm: [7000.0, 0.0, 0.0],
        velocityKmS: [0.0, 7.5, 0.0],
        timesS: [0.0, 60.0],
        forceModel: "newtonian_soup",
      }),
    TypeError,
  );
});

test("force model tide systems are explicit and reject misspelled fields", () => {
  const baseRequest = {
    epochS: 0,
    positionKm: [7000, 0, 0],
    velocityKmS: [0, 7.5, 0],
    timesS: [0],
    integrator: "rk4",
    initialStepS: 1,
    maxStepS: 1,
  };
  assert.throws(
    () =>
      propagateState({
        ...baseRequest,
        forceModel: {
          kind: "composite",
          zonal: { coefficients: { tideSystem: "zeroTide", tideSytem: "meanTide" } },
        },
      }),
    (error) => error.name === "TypeError" && error.message.includes("tideSytem"),
  );
  assert.throws(
    () =>
      propagateState({
        ...baseRequest,
        forceModel: {
          kind: "composite",
          zonal: { coefficients: { tideSystem: "zeroTide" } },
          solidEarthTide: { tideSystem: "meanTide" },
        },
      }),
    /solid Earth tide is set for a MeanTide geopotential but the selected field is ZeroTide/,
  );
  assert.throws(
    () =>
      propagateState({
        ...baseRequest,
        forceModel: { kind: "composite", solidEarthTide: { tideSystem: "mean_tide" } },
      }),
    TypeError,
  );
});

// --- analytic / TLE (SGP4) numerical path -----------------------------------

const epochsBigInt = (fx) => BigInt64Array.from(fx.epochs.map((e) => BigInt(e.unix_microseconds)));

test("SGP4 TLE propagation reproduces the engine bit for bit", () => {
  const fx = fixtureJson("sgp4_topocentric.json");
  const tle = new Tle(fx.tle.line1, fx.tle.line2, fx.opsmode);
  const prop = tle.propagate(epochsBigInt(fx));

  const n = fx.epochs.length;
  assert.equal(prop.epochCount, n);
  const pos = prop.positionKm;
  const vel = prop.velocityKmS;
  assert.equal(pos.length, n * 3);
  assert.equal(vel.length, n * 3);

  fx.epochs.forEach((epoch, i) => {
    const expPos = epoch.position_km_hex.map(hexToF64);
    const expVel = epoch.velocity_km_s_hex.map(hexToF64);
    for (let axis = 0; axis < 3; axis++) {
      assert.equal(pos[i * 3 + axis], expPos[axis], `tle pos[${i}][${axis}]`);
      assert.equal(vel[i * 3 + axis], expVel[axis], `tle vel[${i}][${axis}]`);
    }
  });
});

test("SGP4 look angles reproduce the engine bit for bit", () => {
  const fx = fixtureJson("sgp4_topocentric.json");
  const tle = new Tle(fx.tle.line1, fx.tle.line2, fx.opsmode);
  const station = new GroundStation(
    fx.station.latitude_deg,
    fx.station.longitude_deg,
    fx.station.altitude_m,
  );
  const look = tle.lookAngles(station, epochsBigInt(fx));

  const az = look.azimuthDeg;
  const el = look.elevationDeg;
  const rng = look.rangeKm;
  fx.epochs.forEach((epoch, i) => {
    assert.equal(az[i], hexToF64(epoch.azimuth_deg_hex), `az[${i}]`);
    assert.equal(el[i], hexToF64(epoch.elevation_deg_hex), `el[${i}]`);
    assert.equal(rng[i], hexToF64(epoch.range_km_hex), `range[${i}]`);
  });
});

test("sampled propagation accepts the integration method", () => {
  const request = {
    epochS: 0,
    positionKm: [7000, 0, 0],
    velocityKmS: [0, 7.5, 0.5],
    timesS: [300],
  };
  const positions = (options) => {
    using arc = propagateState({ ...request, ...options });
    return Array.from(arc.positionKm);
  };
  const byDefault = positions({});
  assert.deepEqual(positions({ method: IntegrationMethod.DormandPrince853 }), byDefault);
  assert.notDeepEqual(positions({ method: IntegrationMethod.DormandPrince54 }), byDefault);
  assert.throws(() => positions({ method: 9 }), RangeError);
});
