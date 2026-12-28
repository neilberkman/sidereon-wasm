// Defaults that come from the engine, options that a solve does not read, states
// outside the records of a product, and empty selections, which are refused.

import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

import * as s from "../pkg-node/sidereon.js";
import { coreGoldens, fixtureJson, hexToF64 } from "./helpers.mjs";

const fixture = (name) => readFileSync(new URL(`fixtures/${name}`, import.meta.url));
const loadNav = () => s.parseRinexNav(fixture("nav/ESBC00DNK_R_20201770000_01D_MN.rnx"));
const loadObs = () => s.parseRinexObs(fixture("obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx"));
const loadCod = () => s.loadSp3(fixture("sp3/COD0MGXFIN_20201770000_01D_05M_ORB.SP3"));
const distance = (a, b) => Math.hypot(...Array.from(a, (x, i) => x - b[i]));

const IONOSPHERE_DATA = ["klobuchar", "beidouKlobuchar", "galileoNequick"];

/** A copy of `object` without `names`. */
const without = (object, names) =>
  Object.fromEntries(Object.entries(object).filter(([name]) => !names.includes(name)));

/** One epoch of the station ESBC and every solve that takes its request. */
function solves() {
  const nav = loadNav();
  const sp3 = loadCod();
  const [row] = s.sppInputsFromRinexObs(nav, loadObs(), {});
  const request = without(row, ["epoch", "epochIndex"]);
  const placement = {
    pseudorangesM: request.observations.map((o) => [o.satelliteId, o.pseudorangeM]),
  };
  const store = new s.SbasCorrectionStore();
  const receive = s.ExactEpoch.fromJ2000Seconds(request.tRxJ2000S);
  return {
    nav,
    sp3,
    request,
    rows: (options) => s.sppInputsFromRinexObs(nav, loadObs(), options),
    calls: {
      solveBroadcast: (r) => nav.solveBroadcast(r),
      solveSpp: (r) => sp3.solveSpp(r),
      solveWithExactEpoch: (r) => s.solveWithExactEpoch(sp3, r, receive),
      solveSppSbas: (r) => s.solveSppSbas(nav, store, "S29", r, "mixedAugmentation"),
      placement: (r) => nav.solveSppWithPlacementPseudoranges(r, placement),
      doppler: (r) => sp3.solveSppWithDopplerVelocity(r, []).receiver,
      fde: (r) => sp3.fde(r).solution,
      fallback: (r) => s.solveWithFallback([loadCod()], nav, r, {}).solution,
      batch: (r) => {
        const batch = sp3.solveSppBatch([r]);
        if (!batch.isOk(0)) throw new Error(batch.error(0));
        return batch.solution(0);
      },
      solveStatic: (r) => sp3.solveStatic([r]),
    },
  };
}

test("the troposphere of a solve is Saastamoinen with the mapping of Niell by default", () => {
  const { request, calls } = solves();
  for (const [name, solve] of Object.entries(calls)) {
    const plain = solve(request).positionM;
    const stated = solve({ ...request, troposphereModel: "saastamoinenNiell" }).positionM;
    const former = solve({ ...request, troposphereModel: "rtklib" }).positionM;
    assert.deepEqual(stated, plain, name);
    const change = distance(former, plain);
    assert.ok(change > 0.01 && change < 2, `${name}: ${change} m`);
  }
});

test("every solve has default limits and applies stated ones", () => {
  const { request, calls } = solves();
  for (const [name, solve] of Object.entries(calls)) {
    const plain = solve(request).positionM;
    assert.deepEqual(solve({ ...request, maxPdop: 50 }).positionM, plain, name);
    for (const limits of [
      { maxPdop: 0.1 },
      { maxGdop: 0.1 },
      { minPlausibleRadiusM: 6_400_000 },
      { maxPlausibleRadiusM: 6_350_000 },
      { validation: { maxPdop: 0.1 } },
    ]) {
      assert.throws(
        () => solve({ ...request, ...limits }),
        Error,
        `${name} ${Object.keys(limits)}`,
      );
    }
    const cold = { ...request, initialGuess: [0, 0, 0, 0], coarseSearchSeeds: 16 };
    assert.ok(distance(solve(cold).positionM, plain) < 1e-2, name);
  }
});

test("data that a solve does not read are refused by name", () => {
  const { request, calls } = solves();
  const igps = [];
  for (let latDeg = 30; latDeg <= 80; latDeg += 5) {
    for (let lonDeg = -30; lonDeg <= 50; lonDeg += 5) {
      igps.push({
        latDeg,
        lonDeg,
        verticalDelayM: 2,
        giveVarianceM2: 0.3,
        t0J2000S: request.tRxJ2000S,
      });
    }
  }
  const sbasIono = { iodi: 1, igps };
  const met = { pressureHpa: 975, temperatureK: 290, relativeHumidity: 0.45 };
  assert.ok(request.klobuchar);
  const bare = without(request, [...IONOSPHERE_DATA, "met"]);
  const coefficients = { alpha: [1e-8, 0, 0, 0], beta: [9e4, 0, 0, 0] };
  for (const [name, solve] of Object.entries(calls)) {
    const refused = (input, option) =>
      assert.throws(
        () => solve(input),
        (error) => error.message.includes(`${option} has no effect`),
        `${name} ${option}`,
      );
    refused({ ...bare, sbasIono, klobuchar: coefficients }, "klobuchar");
    refused({ ...bare, sbasIono, beidouKlobuchar: coefficients }, "beidouKlobuchar");
    refused({ ...bare, sbasIono, galileoNequick: [120, 0.5, 0.01] }, "galileoNequick");
    refused({ ...bare, met, troposphereModel: "rtklib" }, "met");
    const gps = { klobuchar: coefficients, galileoNequick: "gpsKlobuchar" };
    refused({ ...bare, ...gps, nequickGArithmetic: "fast" }, "nequickGArithmetic");
    // What the solve reads, what is not stated, and a correction that is off.
    const absent = { klobuchar: null, beidouKlobuchar: undefined, galileoNequick: null };
    solve({ ...bare, ...absent, sbasIono });
    solve({ ...bare, ...gps, met });
    solve({ ...bare, ...gps, nequickGArithmetic: "exact" });
    solve({
      ...bare,
      klobuchar: coefficients,
      galileoNequick: [120, 0.5, 0.01],
      nequickGArithmetic: "fast",
    });
    solve({
      ...bare,
      met,
      troposphereModel: "rtklib",
      nequickGArithmetic: "fast",
      corrections: { ionosphere: false, troposphere: false },
    });
  }
});

test("the broadcast record sent last is the default", () => {
  using nav = loadNav();
  assert.equal(nav.selectionPolicy, s.BroadcastSelectionPolicy.LatestUsable);
  using empty = s.BroadcastEphemeris.empty();
  assert.equal(empty.selectionPolicy, s.BroadcastSelectionPolicy.LatestUsable);
});

test("states outside the records of a product are refused unless extrapolation is stated", () => {
  using sp3 = loadCod();
  const last = sp3.epochsJ2000Seconds().at(-1);
  const late = Float64Array.of(last + 300);
  const receiver = Float64Array.of(3_582_105, 532_590, 5_232_755);
  using samples = s.preciseEphemerisSamplesFromSamples(s.sp3PreciseEphemerisSamples(sp3));
  using interpolant = s.PreciseEphemerisInterpolant.fromSp3(sp3);
  using artifact = s.openPreciseInterpolantArtifact(sp3.preciseInterpolantArtifactBytes());
  for (const source of [sp3, samples, interpolant, artifact]) {
    assert.equal(source.extrapolate, false);
    using further = source.withExtrapolate(true);
    using back = further.withExtrapolate(false);
    assert.deepEqual(
      [further.extrapolate, back.extrapolate, source.extrapolate],
      [true, false, false],
    );
    const range = (from, options) => {
      using batch = s.predictBatch(from, ["G01"], receiver, late, options);
      if (!batch.isOk(0)) throw new Error(batch.error(0));
      return batch.observables(0).geometricRangeM;
    };
    assert.throws(() => range(source), /out of range/);
    assert.throws(() => range(source, { extrapolate: false }), /out of range/);
    assert.equal(range(source, { extrapolate: true }), range(further));
  }
  assert.throws(() => sp3.interpolate("G01", late), /out of range/);
  using further = sp3.withExtrapolate(true);
  assert.ok(further.interpolate("G01", late).positionM.every(Number.isFinite));
});

test("a solve names the satellites it extrapolates", () => {
  using sp3 = s.loadSp3(fixture("GRG0MGXFIN_20201760000_01D_15M_ORB.SP3"));
  const fx = coreGoldens().sppDoppler;
  const receiver = fx.receiverEcefM.map(hexToF64);
  const request = (tRxJ2000S) => {
    using further = sp3.withExtrapolate(true);
    const observations = [];
    for (const satelliteId of sp3.satellites.filter((sat) => sat.startsWith("G"))) {
      using batch = s.predictBatch(
        further,
        [satelliteId],
        Float64Array.from(receiver),
        Float64Array.of(tRxJ2000S),
      );
      if (!batch.isOk(0)) continue;
      const row = batch.observables(0);
      if (row.elevationDeg < 15) continue;
      const clockS = row.satClockS ?? 0;
      observations.push({ satelliteId, pseudorangeM: row.geometricRangeM - 299_792_458 * clockS });
    }
    return {
      observations,
      tRxJ2000S,
      tRxSecondOfDayS: 0,
      dayOfYear: 176,
      initialGuess: [...receiver, 0],
      corrections: { ionosphere: false, troposphere: false },
      maxConvergedResidualRmsM: 1e6,
    };
  };
  const inside = request(hexToF64(fx.tRxJ2000S));
  assert.deepEqual(sp3.solveSpp(inside).extrapolatedSats, []);
  const outside = request(sp3.epochsJ2000Seconds().at(-1) + 300);
  const solution = sp3.solveSpp(outside);
  assert.deepEqual([...solution.extrapolatedSats].sort(), [...solution.usedSats].sort());
  const fixed = sp3.solveStatic([inside, outside]);
  assert.deepEqual(fixed.extrapolatedSats[0], []);
  assert.ok(fixed.extrapolatedSats[1].length >= 4);
});

test("a stated and empty selection is refused", () => {
  using obs = loadObs();
  // A call takes its filter over.
  const none = () => new s.ObservationFilter();
  const all = () => s.ObservationFilter.all();
  const gps = () => none().withSystem(s.GnssSystem.Gps, []);
  const code = () => none().withSystem(s.GnssSystem.Gps, ["C1C"]);
  const count = (filter) => obs.observationValues(0, filter?.()).satellites.length;
  const phases = (filter) => obs.carrierPhaseRows(0, filter?.()).satellites.length;
  const empty = (name) => ({ name: "TypeError", message: new RegExp(`${name} must not be empty`) });
  assert.throws(() => count(none), empty("filter"));
  assert.throws(() => phases(none), empty("filter"));
  assert.equal(count(all), count(undefined));
  assert.equal(phases(all), phases(undefined));
  assert.ok(count(code) > 0 && count(gps) > count(code) && count(all) > count(gps));

  const ranges = (policy) => obs.pseudoranges(0, policy).satellites.length;
  assert.throws(() => ranges(new s.SignalPolicy()), empty("policy"));
  assert.ok(ranges(undefined) > 0);
  // Codes that are none, and those that no observation of the system can have.
  const policy = () => s.SignalPolicy.defaultFor(obs.header.version);
  for (const codes of [[], ["C1C", "C1C"], ["L1C"], ["C3X"]]) {
    assert.throws(() => policy().withSystem(s.GnssSystem.Gps, codes), RangeError, `${codes}`);
  }
  const satellites = (codes) => obs.pseudoranges(0, codes).satellites;
  const gpsOnly = new s.SignalPolicy().withSystem(s.GnssSystem.Gps, ["C1C"]);
  assert.ok(satellites(gpsOnly).every((name) => name.startsWith("G")));
  const kept = satellites(policy().withSystem(s.GnssSystem.Gps, ["C1C"]));
  assert.deepEqual(kept, satellites(undefined));

  using sp3 = loadCod();
  const start = sp3.epochsJ2000Seconds()[0];
  const station = Float64Array.of(3_582_105, 532_590, 5_232_755);
  const samples = (options) =>
    s.gnssDopSeriesWindow(sp3, station, start, start + 600, 300, options).length;
  assert.ok(samples({}) > 0);
  assert.equal(samples({ satellites: null, systems: undefined }), samples({}));
  assert.throws(() => samples({ satellites: [] }), empty("satellites"));
  const window = [sp3, station, start, start + 600, 300];
  const bySystem = {
    gnssDopSeriesWindow: (options) => s.gnssDopSeriesWindow(...window, options),
    gnssVisibilitySeries: (options) => s.gnssVisibilitySeries(...window, options),
    gnssPasses: (options) => s.gnssPasses(...window, options),
    gnssVisible: (options) => s.gnssVisible(sp3, station, start, options),
  };
  for (const [name, call] of Object.entries(bySystem)) {
    assert.ok(call({}).length > 0, name);
    assert.equal(call({ systems: null }).length, call({}).length, name);
    assert.throws(() => call({ systems: [] }), empty("systems"), name);
  }

  using nav = loadNav();
  const assembled = {
    sppInputsFromRinexObs: (options) => s.sppInputsFromRinexObs(nav, obs, options).length,
    solveSppFromRinexObs: (options) => s.solveSppFromRinexObs(nav, obs, options).count,
  };
  for (const [name, call] of Object.entries(assembled)) {
    assert.ok(call({ satellites: null, signalPolicy: null }) > 0, name);
    assert.throws(() => call({ satellites: [] }), empty("satellites"), name);
    assert.throws(() => call({ signalPolicy: {} }), empty("signalPolicy"), name);
  }

  const products = [sp3];
  const events = {
    sp3OrbitEvents: (satellites) => s.sp3OrbitEvents(products, { satellites }),
    sp3ClockEvents: (satellites) => s.sp3ClockEvents(products, { satellites }),
    broadcastEvents: (satellites) => s.broadcastEvents(nav, { satellites }),
  };
  for (const [name, search] of Object.entries(events)) {
    search(["G01"]);
    assert.throws(() => search([]), empty("satellites"), name);
    assert.throws(
      () => search({ kind: "satellites", satellites: [] }),
      empty("satellites.satellites"),
      name,
    );
  }

  assert.throws(() => new s.RtklibRelpos({ systems: [] }), empty("systems"));
});

test("the times of fetches and of the exact cache come from the engine", () => {
  assert.deepEqual(s.productRequestDefaults(), {
    attempts: 3,
    maxAttempts: 32,
    retryWaitMs: 500,
    stallTimeoutMs: 30_000,
    totalTimeoutMs: 15 * 60_000,
  });
  assert.equal(s.exactCacheDefaults().lockTimeoutMs, 30 * 60_000);
  assert.equal(s.exactCacheDefaults().waitTimeoutMs, 30 * 60_000);
  assert.deepEqual(
    [200, 404, 408, 428, 429, 499, 500, 599, 600].filter((status) =>
      s.isRetryableProductStatus(status),
    ),
    [408, 429, 500, 599],
  );
});

test("the geoid functions read the 1-degree grid and the coarse ones the 30-degree grid", () => {
  const rad = Math.PI / 180;
  const [lat, lon] = [-30 * rad, 109 * rad];
  assert.equal(s.geoidUndulation(lat, lon), s.egm96Undulation(lat, lon));
  const change = s.coarseGeoidUndulation(lat, lon) - s.geoidUndulation(lat, lon);
  assert.ok(Math.abs(change - 78.1) < 0.1, `${change} m`);
  const coarse = s.coarseGeoidUndulation(lat, lon);
  assert.deepEqual([...s.coarseGeoidUndulationsRad(Float64Array.of(lat, lon))], [coarse]);
  assert.ok(Math.abs(s.coarseGeoidUndulationsDeg(Float64Array.of(-30, 109))[0] - coarse) < 1e-9);
  assert.equal(s.coarseOrthometricHeightM(100, lat, lon), 100 - coarse);
  assert.equal(s.coarseEllipsoidalHeightM(100, lat, lon), 100 + coarse);
});

test("the trust-region step is an option of every fit that has one", () => {
  const golden = coreGoldens().tleFit;
  const samples = golden.samples.map((sample) => ({
    epoch: sample.epoch.map(hexToF64),
    positionTemeKm: sample.positionTemeKm.map(hexToF64),
    velocityTemeKmS: sample.velocityTemeKmS.map(hexToF64),
  }));
  const sensors = [
    [0, 0, 0],
    [1000, 0, 0],
    [0, 1000, 0],
    [0, 0, 1000],
    [900, 800, 700],
  ].map((positionM) => ({ positionM }));
  const arrivals = sensors.map(({ positionM }) => distance(positionM, [310, 420, 130]) / 1500);
  const { request, sp3 } = solves();
  const years = Array.from({ length: 40 }, (_, i) => 2010 + i / 8);
  const series = {
    frame: "enu",
    samples: years.map((epochYear, i) => ({
      epochYear,
      positionM: [0.01 * i, 0.002 * i, 0.001 * (i % 3)],
    })),
  };
  for (const [name, fit] of [
    ["fitTle", (options) => [s.fitTle(samples, options).line2]],
    ["locateSource", (options) => s.locateSource(sensors, arrivals, 1500, options).positionM],
    ["fitTrajectory", (options) => s.fitTrajectory(series, {}, options).components],
    ["solveStatic", (options) => [...sp3.solveStatic([request], options).positionM]],
  ]) {
    const plain = fit({});
    for (const subproblem of [
      undefined,
      null,
      "minpackLmpar",
      s.TrustRegionSubproblem.MinpackLmpar,
    ]) {
      assert.deepEqual(fit({ subproblem }), plain, name);
    }
    assert.deepEqual(
      fit({ subproblem: "scipy" }),
      fit({ subproblem: s.TrustRegionSubproblem.SciPy }),
      name,
    );
    assert.throws(() => fit({ subproblem: "dogleg" }), /unknown subproblem/, name);
  }
  const options = s.broadcastFitOptionsForMessage(s.BroadcastFitMessage.GpsLnav);
  assert.equal(options.subproblem, "minpackLmpar");
});

/** The orbits and the epochs of a short static arc of the station ESBC. */
function esbcArc() {
  const fx = fixtureJson("ppp_esbc.json");
  const sp3 = s.loadSp3(fixture(`sp3/${fx.sp3_file}`));
  const epochs = fx.epochs.map((epoch) => ({
    civil: epoch.civil,
    jdWhole: epoch.jd_whole,
    jdFraction: epoch.jd_fraction,
    tRxJ2000S: epoch.t_rx_j2000_s,
    observations: epoch.observations.map((o) => ({
      satelliteId: o.satellite_id,
      ambiguityId: o.ambiguity_id,
      codeM: o.code_m,
      phaseM: o.phase_m,
      freq1Hz: o.freq1_hz,
      freq2Hz: o.freq2_hz,
    })),
  }));
  return { sp3, epochs };
}

const NO_WEATHER = { pressureHpa: 0, temperatureK: 0, relativeHumidity: 0 };
const SEA_LEVEL = { pressureHpa: 1013.25, temperatureK: 288.15, relativeHumidity: 0.5 };

test("weather that is not stated is the standard atmosphere at the receiver", () => {
  const { request, calls } = solves();
  // The assembled request states no weather.
  assert.ok(!("met" in request));
  for (const [name, solve] of Object.entries(calls)) {
    const plain = solve(request).positionM;
    for (const met of [undefined, null]) {
      assert.deepEqual(solve({ ...request, met }).positionM, plain, name);
      solve({ ...request, met, troposphereModel: "rtklib" });
    }
    for (const troposphereModel of [undefined, "saastamoinenNiell", "rtklib"]) {
      assert.throws(
        () => solve({ ...request, met: NO_WEATHER, troposphereModel }),
        { name: "RangeError", message: /met\.pressureHpa must be finite and positive/ },
        name,
      );
    }
    assert.notDeepEqual(solve({ ...request, met: SEA_LEVEL }).positionM, plain, name);
    assert.throws(
      () => solve({ ...request, met: SEA_LEVEL, troposphereModel: "rtklib" }),
      /met has no effect/,
      name,
    );
  }

  const { sp3, epochs } = esbcArc();
  const ppp = (estimateZtd, weather) =>
    s.solvePppAutoInitFloat(sp3, epochs, null, {
      tropo: { enabled: true, estimateZtd, ...weather },
    }).positionM;
  // Solutions of 4.7.0, which took the values at sea level.
  for (const [estimateZtd, position] of [
    [true, [3582101.97126509, 532588.3039418211, 5232751.060288116]],
    [false, [3582104.3953286717, 532587.3651867562, 5232753.358699613]],
  ]) {
    const plain = ppp(estimateZtd, {});
    const left = { pressureHpa: null, temperatureK: undefined, relativeHumidity: null };
    assert.deepEqual(ppp(estimateZtd, left), plain);
    assert.throws(() => ppp(estimateZtd, NO_WEATHER), {
      name: "RangeError",
      message: /tropo\.pressureHpa must be finite and positive/,
    });
    assert.throws(() => ppp(estimateZtd, { ...SEA_LEVEL, temperatureK: -1 }), {
      name: "RangeError",
      message: /tropo\.temperatureK/,
    });
    assert.ok(distance(ppp(estimateZtd, SEA_LEVEL), position) < 1e-6);
    assert.ok(distance(plain, position) > 1e-3);
  }

  const start = (options) =>
    s.solvePppAutoInitFloat(sp3, epochs, options, { tropo: { enabled: true, estimateZtd: true } });
  assert.throws(() => start({ sppTroposphere: true, sppMet: NO_WEATHER }), {
    name: "RangeError",
    message: /sppMet\.pressureHpa must be finite and positive/,
  });

  using config = s.PppKinematicConfig.default();
  const { measurement } = config;
  for (const field of Object.keys(NO_WEATHER)) assert.ok(!(field in measurement.tropo), field);
  const again = (tropo) =>
    new s.PppKinematicConfig(null, null, null, null, { ...measurement, tropo });
  assert.deepEqual(again(measurement.tropo).measurement, measurement);
  again({ ...measurement.tropo, enabled: true });
  assert.throws(() => again({ ...measurement.tropo, enabled: true, ...NO_WEATHER }), /pressure/i);
});

test("the options of assembled requests state the weather that the caller states", () => {
  const { rows } = solves();
  assert.deepEqual(rows({ met: SEA_LEVEL })[0].met, SEA_LEVEL);
  assert.ok(!("met" in rows({ met: null })[0]));
  assert.throws(() => rows({ met: NO_WEATHER }), {
    name: "RangeError",
    message: /met\.pressureHpa must be finite and positive/,
  });
});

test("the code solutions that start a PPP solve have limits and the troposphere of the solve", () => {
  const { sp3, epochs } = esbcArc();
  const config = { tropo: { enabled: true, estimateZtd: true } };
  const solve = (options) => s.solvePppAutoInitFloat(sp3, epochs, options, config);
  const plain = solve(undefined);
  for (const options of [{}, { sppTroposphere: null }, { sppPolicy: {} }, { sppPolicy: null }]) {
    assert.deepEqual(solve(options).positionM, plain.positionM);
  }
  assert.throws(() => solve({ sppPolicy: { maxPdop: 0.1 } }), /PDOP/i);
  assert.throws(() => solve({ sppPolicy: { maxPDOP: 3 } }), /maxPDOP/);
  assert.deepEqual(
    s.pppExtrapolatedSats(sp3.asEphemerisSource(), epochs),
    epochs.map(() => []),
  );
});

test("an SBAS solve takes the grid of the store, and the broadcast coefficients without one", () => {
  const fx = fixtureJson("v470_goldens.json").extendedSurface.sbasStoreHandle;
  const { nav, request } = solves();
  const bare = without(request, [...IONOSPHERE_DATA, "corrections"]);
  const gps = { week: 2111, towS: 4 * 86_400 + (request.tRxJ2000S - 646_315_200) };
  using store = new s.SbasCorrectionStore();
  const solve = (ionosphere) => {
    const input = { ...bare, corrections: ionosphere === undefined ? {} : { ionosphere } };
    try {
      const solution = s.solveSppSbas(nav, store, "S20", input, "mixedAugmentation");
      return [solution.usedSats, [...solution.positionM]];
    } catch (error) {
      return error.message;
    }
  };
  const broadcast = solve(undefined);
  assert.deepEqual(broadcast, solve(true));
  assert.notDeepEqual(broadcast, solve(false));
  for (const hex of fx.framesHex) {
    store.ingest(Buffer.from(hex, "hex"), "framed250", "S20", gps.week, gps.towS);
  }
  assert.deepEqual(solve(undefined), solve(true));
  assert.notDeepEqual(solve(undefined), solve(false));
  assert.notDeepEqual(solve(undefined), broadcast);
  assert.equal(solve(false)[0].length > 4, true);
});

test("weather of a PPP solve is stated as a whole", () => {
  using sp3 = loadCod();
  const solve = (tropo) => s.solvePppAutoInitFloat(sp3, [], null, { tropo });
  const weather = { pressureHpa: 980, temperatureK: 285, relativeHumidity: 0 };
  const refusal = (tropo) => {
    try {
      solve(tropo);
    } catch (error) {
      return error.message;
    }
    return undefined;
  };
  const names = Object.keys(weather);
  for (const enabled of [true, false]) {
    for (const missing of names) {
      for (const absent of [undefined, null]) {
        const tropo = { enabled, ...weather, [missing]: absent };
        assert.match(refusal(tropo), new RegExp(`without tropo\\.${missing}`));
      }
    }
    // Without epochs the solve itself fails, after the options are accepted.
    const plain = refusal({ enabled });
    assert.doesNotMatch(plain, /tropo/);
    assert.equal(refusal({ enabled, ...weather }), plain);
    assert.equal(refusal({ enabled, ...Object.fromEntries(names.map((n) => [n, null])) }), plain);
  }
});

test("residual ionosphere states of a PPP solve sum to zero from every start", () => {
  const { sp3, epochs } = esbcArc();
  const config = {
    tropo: { enabled: true, estimateZtd: true, ...SEA_LEVEL },
    estimateResidualIonosphere: true,
  };
  const starts = [0, 1e-3, 1, 100].map((shift) => ({
    initialGuess: { positionM: [3_582_105 + shift, 532_589, 5_232_754], clockM: shift },
  }));
  for (const options of [undefined, ...starts]) {
    const solution = s.solvePppAutoInitFloat(sp3, epochs, options, config);
    const states = Object.values(solution.residualIonosphereM);
    assert.equal(states.length, 12);
    assert.ok(Math.abs(states.reduce((sum, value) => sum + value, 0)) < 1e-3);
    // Clock plus the mean of the states before they had a condition.
    assert.ok(Math.abs(solution.epochClocksM[0] - 144_175.8856) < 1e-3);
    assert.ok(distance(solution.positionM, [3582101.96333, 532588.29286, 5232751.04935]) < 1e-3);
  }
});

test("a fixed PPP solve refuses residual ionosphere states", () => {
  const { sp3, epochs } = esbcArc();
  const tropo = { enabled: true, estimateZtd: true };
  const ids = new Set(epochs.flatMap((e) => e.observations.map((o) => o.ambiguityId)));
  const each = (value) => Object.fromEntries([...ids].map((id) => [id, value]));
  const ambiguity = { wavelengthsM: each(0.1), offsetsM: each(0) };
  const estimating = { tropo, ambiguity, estimateResidualIonosphere: true };
  const float = (estimateResidualIonosphere) =>
    s.solvePppAutoInitFloat(sp3, epochs, null, { tropo, estimateResidualIonosphere });
  const name = /estimateResidualIonosphere/;
  assert.throws(() => s.solvePppFixed(sp3, epochs, float(false), estimating), name);
  assert.throws(() => s.solvePppAutoInitFixed(sp3, epochs, null, { tropo }, estimating), name);
  assert.throws(
    () => s.solvePppFixed(sp3, epochs, float(true), { tropo, ambiguity }),
    /floatSolution\.residualIonosphereM/,
  );
});
