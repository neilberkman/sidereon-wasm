import { test } from "node:test";
import assert from "node:assert/strict";

import {
  defaultPppAutoInitStrategy,
  loadSp3,
  solvePppFloat,
  solvePppAutoInitFloat,
  solvePppAutoInitFixed,
  solvePppAutoInitFixedWithStrategy,
  solvePppAutoInitFloatWithStrategy,
} from "../pkg-node/sidereon.js";
import { fixture, fixtureJson } from "./helpers.mjs";

const fx = fixtureJson("ppp_esbc.json");
const sp3 = loadSp3(fixture(`sp3/${fx.sp3_file}`));

const epochs = fx.epochs.map((epoch) => ({
  civil: {
    year: epoch.civil.year,
    month: epoch.civil.month,
    day: epoch.civil.day,
    hour: epoch.civil.hour,
    minute: epoch.civil.minute,
    second: epoch.civil.second,
  },
  jdWhole: epoch.jd_whole,
  jdFraction: epoch.jd_fraction,
  tRxJ2000S: epoch.t_rx_j2000_s,
  observations: epoch.observations.map((obs) => ({
    satelliteId: obs.satellite_id,
    ambiguityId: obs.ambiguity_id,
    codeM: obs.code_m,
    phaseM: obs.phase_m,
    freq1Hz: obs.freq1_hz,
    freq2Hz: obs.freq2_hz,
  })),
}));

const mapWeights = (raw) => ({
  codeWeight: raw.code,
  phaseWeight: raw.phase,
  elevationWeighting: raw.elevation_weighting,
});
const mapTropo = (raw) => ({
  enabled: raw.enabled,
  estimateZtd: raw.estimate_ztd,
  pressureHpa: raw.pressure_hpa,
  temperatureK: raw.temperature_k,
  relativeHumidity: raw.relative_humidity,
});
const mapOptions = (raw) => ({
  maxIterations: raw.max_iterations,
  positionToleranceM: raw.position_tolerance_m,
  clockToleranceM: raw.clock_tolerance_m,
  ambiguityToleranceM: raw.ambiguity_tolerance_m,
  ztdToleranceM: raw.ztd_tolerance_m,
});

const floatConfig = {
  weights: mapWeights(fx.config.weights),
  tropo: mapTropo(fx.config.tropo),
  options: mapOptions(fx.config.opts),
  residualScreen: fx.config.residual_screen,
};
const fixedConfig = {
  ambiguity: {
    wavelengthsM: fx.fixed_config.ambiguity.wavelengths_m,
    offsetsM: fx.fixed_config.ambiguity.offsets_m,
    ratioThreshold: fx.fixed_config.ambiguity.ratio_threshold,
  },
  weights: mapWeights(fx.fixed_config.weights),
  tropo: mapTropo(fx.fixed_config.tropo),
  options: mapOptions(fx.fixed_config.opts),
};

// The reference starts from code solutions without a troposphere.
const plainStart = { sppTroposphere: false };

test("solvePppAutoInitFloat (SPP seed) matches the engine float reference", () => {
  const sol = solvePppAutoInitFloat(sp3, epochs, plainStart, floatConfig);
  assert.ok(sol.converged);
  assert.ok(sol.usedSats.length > 0);
  assert.deepEqual(Array.from(sol.positionM), fx.expected.auto_position_m);

  const seeded = solvePppFloat(
    sp3,
    epochs,
    {
      positionM: fx.initial_state.position_m,
      clocksM: fx.initial_state.clocks_m,
      ambiguitiesM: fx.initial_state.ambiguities_m,
      ztdM: fx.initial_state.ztd_m,
    },
    floatConfig,
  );
  assert.deepEqual(Array.from(seeded.positionM), fx.expected.position_m);
});

test("explicit reference strategy and core default preserve auto-init results", () => {
  assert.equal(defaultPppAutoInitStrategy(), "reference");
  const implicit = solvePppAutoInitFloat(sp3, epochs, undefined, floatConfig);
  const explicit = solvePppAutoInitFloatWithStrategy(
    sp3,
    epochs,
    undefined,
    floatConfig,
    "reference",
  );
  assert.ok(explicit.equals(implicit));
  assert.throws(
    () => solvePppAutoInitFloatWithStrategy(sp3, epochs, undefined, floatConfig, "unknown"),
    /strategy must be "reference" or "canonical"/,
  );
});

test("solvePppAutoInitFloat honours an explicit initial guess", () => {
  const guess = {
    positionM: fx.initial_state.position_m,
    clockM: fx.initial_state.clocks_m[0],
  };
  const sol = solvePppAutoInitFloat(sp3, epochs, { initialGuess: guess }, floatConfig);
  assert.ok(sol.converged);
  assert.deepEqual(Array.from(sol.positionM), fx.expected.guess_position_m);
});

test("PPP auto-init refuses the NeQuick-G arithmetic, which it does not use", () => {
  assert.throws(
    () => solvePppAutoInitFloat(sp3, epochs, { nequickGArithmetic: "fast" }, floatConfig),
    { name: "TypeError", message: /nequickGArithmetic/ },
  );
});

test("PPP auto-init honors enabled SPP meteorology validation", () => {
  assert.throws(
    () =>
      solvePppAutoInitFloat(
        sp3,
        epochs,
        {
          sppTroposphere: true,
          sppMet: {
            pressureHpa: -1,
            temperatureK: 288.15,
            relativeHumidity: 0.5,
          },
        },
        floatConfig,
      ),
    /pressure|meteorology/i,
  );
});

test("solvePppAutoInitFixed (SPP seed) matches the engine fixed reference", () => {
  const sol = solvePppAutoInitFixed(sp3, epochs, plainStart, floatConfig, fixedConfig);
  assert.deepEqual(Array.from(sol.positionM), fx.expected.auto_fixed_position_m);
  assert.equal(sol.integerStatus, fx.expected.fixed_integer_status);
  assert.ok(sol.usedSats.length > 0);
  const explicit = solvePppAutoInitFixedWithStrategy(
    sp3,
    epochs,
    plainStart,
    floatConfig,
    fixedConfig,
    "reference",
  );
  assert.ok(explicit.equals(sol));
  assert.deepEqual(explicit.ambiguitySearch.order, Object.keys(explicit.fixedAmbiguitiesCycles));
  assert.equal(
    explicit.ambiguitySearch.covarianceCycles.length,
    explicit.ambiguitySearch.order.length,
  );
});
