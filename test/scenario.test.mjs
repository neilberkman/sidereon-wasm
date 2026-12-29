// Deterministic scenario simulator parity: the same schema and seed must
// reproduce identical bytes and core-pinned observable arrays.

import { test } from "node:test";
import assert from "node:assert/strict";

import {
  EphemerisFunctionSource,
  IonosphereSetSource,
  PreciseEphemerisInterpolant,
  ionexContentFingerprint,
  loadIonex,
  loadSp3,
  openPreciseInterpolantArtifact,
  parseRinexObs,
  scenarioSourceTranscriptFingerprint,
  simulateScenario,
  simulateScenarioBytes,
  simulateScenarioJson,
  simulateScenarioJsonBytes,
  simulateScenarioSet,
  simulateScenarioWithIonex,
  simulateScenarioWithSource,
} from "../pkg-node/sidereon.js";
import { coreGoldens, f64Bits, fixture } from "./helpers.mjs";

const eqBits = (value, hex) => assert.equal(f64Bits(value), BigInt(hex));

const START = 820497600;
const SATELLITES = [
  [1, 0, 0, 0],
  [2, 0, 0, Math.PI / 3],
  [3, 0, 0, -Math.PI / 3],
  [4, 0, Math.PI / 2, Math.PI / 3],
  [5, 0, Math.PI / 2, -Math.PI / 3],
].map(([prn, raanRad, inclinationRad, meanAnomalyRad]) => ({
  satellite_id: { system: "Gps", prn },
  semi_major_axis_m: 26560000,
  eccentricity: 0,
  inclination_rad: inclinationRad,
  raan_rad: raanRad,
  arg_perigee_rad: 0,
  mean_anomaly_rad: meanAnomalyRad,
  epoch_j2000_s: START,
  clock_bias_s: 0,
  clock_drift_s_s: 0,
}));

const SCENARIO = {
  schema_version: 1,
  seed: 123456789,
  epochs: { start_j2000_s: START, count: 2, cadence_s: 30 },
  receiver: {
    kind: "static_geodetic",
    position: { lat_rad: 0, lon_rad: 0, height_m: 0 },
  },
  constellation: { kind: "synthetic_keplerian", satellites: SATELLITES },
  signals: [
    {
      system: "Gps",
      code_observable: "C1C",
      phase_observable: "L1C",
      doppler_observable: "D1C",
      carrier_hz: 1575420000,
      carrier_phase_bias_cycles: 12.25,
    },
  ],
  error_budget: {
    receiver_clock: {
      enabled: true,
      bias_s: 1e-7,
      drift_s_s: 1e-10,
      power_law_coefficients: [1e-24, 1e-26, 1e-22, 1e-26, 1e-28],
    },
    satellite_clock: {
      enabled: false,
      bias_s: 0,
      drift_s_s: 0,
      power_law_coefficients: [0, 0, 0, 0, 0],
    },
    ionosphere: { kind: "off" },
    troposphere: { kind: "off" },
    thermal_noise: {
      enabled: true,
      pseudorange_sigma_m: 0.25,
      carrier_phase_sigma_m: 0.002,
      doppler_sigma_hz: 0.02,
    },
    multipath: {
      enabled: true,
      amplitude_m: 0.15,
      reflector_height_m: 1.25,
      phase_rad: 0.3,
    },
    elevation_mask_deg: -90,
  },
};

test("scenario simulator returns pinned arrays", () => {
  const text = JSON.stringify(SCENARIO);
  const fromJson = simulateScenarioJson(text);
  const fromObject = simulateScenario(SCENARIO);

  const ref = coreGoldens().scenario;
  assert.equal(fromObject.determinismFingerprintHex, ref.determinismFingerprintHex);
  assert.equal(fromJson.determinismFingerprintHex, ref.determinismFingerprintHex);
  assert.equal(fromJson.observationCount, ref.observationCount);
  assert.deepEqual(fromJson.observations.epochOffsets, ref.epochOffsets);
  assert.equal(fromJson.observations.satelliteId[0], ref.firstSatellite);

  eqBits(fromJson.observations.pseudorangeM[0], ref.pseudorangeM0);
  eqBits(fromJson.observations.carrierPhaseCycles[0], ref.carrierPhaseCycles0);
  eqBits(fromJson.observations.dopplerHz[0], ref.dopplerHz0);
  eqBits(fromJson.truthTerms.geometricRangeM[0], ref.geometricRangeM0);
  eqBits(fromJson.truthTerms.thermalNoiseM[0], ref.thermalNoiseM0);
  eqBits(fromJson.receiverTruth[1].positionEcefM[0], ref.receiverTruth1PositionEcefM0);
});

test("scenario simulator is byte-deterministic for the same schema and seed", () => {
  const text = JSON.stringify(SCENARIO);
  const first = simulateScenarioJsonBytes(text);
  const second = simulateScenarioJsonBytes(text);

  assert.deepEqual(Buffer.from(first), Buffer.from(second));
  const payload = JSON.parse(Buffer.from(first).toString("utf8"));
  assert.equal(payload.schemaVersion, 1);
  assert.equal(payload.engineVersion, "4.16.0:scenario-observables-v1");
});

test("the simulation set writes the engine's RINEX text and SPP observations", () => {
  const ref = coreGoldens().scenario;
  const sim = simulateScenarioSet(SCENARIO);
  // The fingerprint includes the engine version; the fixture records the
  // core revision used by the native generator.
  assert.equal(sim.determinismFingerprintHex, ref.determinismFingerprintHex);
  assert.equal(sim.arrays.observationCount, ref.observationCount);

  // The text is the engine's own for the same scenario, reproduced natively
  // by test/golden-gen, and the product reads back to it.
  const text = sim.toRinexString();
  assert.equal(text, ref.rinexText);
  assert.equal(sim.toRinexObservationFile().toRinexString(), text);
  assert.equal(parseRinexObs(new TextEncoder().encode(text)).toRinexString(), text);

  assert.deepEqual(
    sim.sppObservationsForEpoch(0).map((obs) => [obs.satelliteId, f64Bits(obs.pseudorangeM)]),
    ref.sppObservationsEpoch0.map((obs) => [obs.satelliteId, BigInt(obs.pseudorangeM)]),
  );
  assert.deepEqual(sim.sppObservationsForEpoch(1_000_000), []);
});

const product = loadSp3(fixture("sp3/IGS0OPSFIN_20261330000_03H_15M_ORB.SP3"));
const [, SECOND] = product.epochsJ2000Seconds();

/** The scenario over the first satellite of the product, and what it declares of a source. */
function external(identity, budget = {}) {
  const satellite = { system: "Gps", prn: Number(product.satellites[0].slice(1)) };
  return {
    ...SCENARIO,
    epochs: { start_j2000_s: SECOND, count: 2, cadence_s: 30 },
    constellation: { kind: "external_products", source: identity, satellites: [satellite] },
    error_budget: { ...SCENARIO.error_budget, ...budget },
  };
}

/** The ranges of a simulation over `source`, with the digest that it has. */
function rangesOver(source, options) {
  const identity = { kind: "sp3", product_id: "fixture/orbit", content_digest: "pending" };
  const digest = scenarioSourceTranscriptFingerprint(external(identity), source, identity, options);
  const declared = { ...identity, content_digest: digest };
  using set = simulateScenarioWithSource(external(declared), source, declared, options);
  return set.arrays.truthTerms.geometricRangeM;
}

test("a scenario takes every ephemeris source", () => {
  const expected = rangesOver(product);
  assert.equal(expected.length, 2);
  assert.ok(expected.every((range) => range > 1.9e7 && range < 5e7));
  using handle = product.asEphemerisSource();
  const state = (satellite, tJ2000S, remainderS) => {
    const at = (time) => handle.positionOptionalClockSelectedAtJ2000S(satellite, time, tJ2000S);
    const [now, later] = [at(tJ2000S)?.value, at(tJ2000S + 1)?.value];
    if (!now?.clockS || !later) return null;
    const move = (value, axis) => value + (later.positionEcefM[axis] - value) * remainderS;
    return { positionEcefM: now.positionEcefM.map(move), clockS: now.clockS };
  };
  const sources = {
    handle,
    interpolant: PreciseEphemerisInterpolant.fromSp3(product),
    artifact: openPreciseInterpolantArtifact(product.preciseInterpolantArtifactBytes()),
    sets: new IonosphereSetSource(product, {
      gps: { alpha: [1e-8, 0, 0, 0], beta: [9e4, 0, 0, 0] },
    }),
    function: new EphemerisFunctionSource(state),
  };
  for (const [name, source] of Object.entries(sources)) {
    const found = rangesOver(source);
    assert.ok(
      found.every((range, index) => Math.abs(range - expected[index]) < 1e-3),
      name,
    );
  }
  const stop = new RangeError("stop");
  const failing = new EphemerisFunctionSource(() => {
    throw stop;
  });
  assert.throws(
    () => rangesOver(failing),
    (error) => error === stop,
  );
  assert.throws(() => rangesOver({}), /EphemerisSource/);
});

test("a source that the scenario does not declare is refused", () => {
  const identity = { kind: "sp3", product_id: "fixture/orbit", content_digest: "other" };
  assert.throws(
    () => simulateScenarioWithSource(external(identity), product, identity),
    /mismatch for constellation\.source\.content_digest: expected other/,
  );
  const broadcast = { ...identity, kind: "broadcast" };
  assert.throws(
    () => simulateScenarioWithSource(external(identity), product, broadcast),
    /mismatch for constellation\.source:/,
  );
  assert.throws(() => simulateScenarioSet(external(identity)), Error);
});

test("the ionosphere of a scenario can be an IONEX product", () => {
  using ionex = loadIonex(fixture("synthetic_2map_7x7.20i"));
  const identity = {
    kind: "ionex",
    product_id: "fixture/ionosphere",
    content_digest: ionexContentFingerprint(ionex),
  };
  const [start] = ionex.mapEpochsJ2000S;
  const ionosphere = { kind: "supplied_ionex", source: identity };
  const scenario = {
    ...SCENARIO,
    epochs: { ...SCENARIO.epochs, start_j2000_s: start + 60 },
    receiver: {
      kind: "static_geodetic",
      position: { lat_rad: 0.8, lon_rad: 0.1, height_m: 0 },
    },
    error_budget: { ...SCENARIO.error_budget, ionosphere, elevation_mask_deg: 5 },
  };
  using set = simulateScenarioWithIonex(scenario, ionex, identity);
  const { ionosphereM } = set.arrays.truthTerms;
  assert.ok(ionosphereM.length > 0 && ionosphereM.every((delay) => delay >= 0));
  assert.ok(ionosphereM.some((delay) => delay > 0));
  // The product stays usable, and one that is not declared is refused.
  assert.equal(ionexContentFingerprint(ionex), identity.content_digest);
  const other = { ...identity, product_id: "fixture/other" };
  assert.throws(() => simulateScenarioWithIonex(scenario, ionex, other), Error);
  assert.throws(() => simulateScenarioSet(scenario), Error);

  const orbit = { kind: "sp3", product_id: "fixture/orbit", content_digest: "pending" };
  const both = external(orbit, { ionosphere });
  assert.throws(() => scenarioSourceTranscriptFingerprint(both, product, orbit), Error);
  assert.throws(
    () => scenarioSourceTranscriptFingerprint(both, product, orbit, null, ionex),
    /ionexIdentity is required/,
  );
  assert.throws(
    () => scenarioSourceTranscriptFingerprint(both, product, orbit, null, null, identity),
    /ionexIdentity has no effect/,
  );
});

test("the epochs of a scenario have a limit", () => {
  const { count } = SCENARIO.epochs;
  const text = JSON.stringify(SCENARIO);
  for (const [simulate, scenario] of [
    [simulateScenario, SCENARIO],
    [simulateScenarioSet, SCENARIO],
    [simulateScenarioBytes, SCENARIO],
    [simulateScenarioJson, text],
    [simulateScenarioJsonBytes, text],
  ]) {
    simulate(scenario, { maxEpochs: count });
    assert.throws(() => simulate(scenario, { maxEpochs: count - 1 }), /epochs\.count/);
  }
  assert.deepEqual(rangesOver(product, { maxEpochs: 2 }), rangesOver(product));
  assert.throws(() => rangesOver(product, { maxEpochs: 1 }), Error);
});
