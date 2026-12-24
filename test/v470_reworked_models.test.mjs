import assert from "node:assert/strict";
import { test } from "node:test";

import * as s from "../pkg-node/sidereon.js";
import { f64Bits, fixture, fixtureJson, hexToF64 } from "./helpers.mjs";

const fx = fixtureJson("v470_goldens.json").reworkedModels;

function assertBits(actual, expectedHex, label) {
  assert.equal(
    f64Bits(actual).toString(16).padStart(16, "0"),
    expectedHex.replace(/^0x/, ""),
    `${label}: got ${actual} (${f64Bits(actual).toString(16).padStart(16, "0")})`,
  );
}

function assertBitsVec(actual, expectedHexes, label) {
  assert.equal(actual.length, expectedHexes.length, `${label} length`);
  for (let i = 0; i < expectedHexes.length; i += 1) {
    assertBits(actual[i], expectedHexes[i], `${label}[${i}]`);
  }
}

function araimFixtureGeometry() {
  const rows = [
    ["G01", [0.4, 0.2, 0.8944271909999159], 0.9],
    ["G02", [-0.5, 0.3, 0.812403840463596], 0.8],
    ["G03", [0.2, -0.6, 0.7745966692414834], 0.75],
    ["G04", [-0.3, -0.4, 0.8660254037844386], 0.85],
    ["G05", [0.6, -0.1, 0.7937253933193772], 0.78],
    ["G06", [-0.2, 0.5, 0.8426149773176359], 0.82],
    ["E01", [0.3, 0.5, 0.812403840463596], 0.81],
    ["E02", [-0.4, 0.4, 0.8246211251235321], 0.83],
    ["E03", [0.5, -0.4, 0.7681145747868608], 0.74],
    ["E04", [-0.5, -0.2, 0.8426149773176359], 0.82],
  ].map(([id, los, elevationRad]) => ({
    id,
    lineOfSight: los,
    elevationRad,
  }));
  return {
    rows,
    receiver: { latRad: 0.7, lonRad: -1.3, heightM: 50.0 },
    clockSystems: ["GPS", "Galileo"],
  };
}

function araimFixtureIsm(overrides = {}) {
  const defaultSat = {
    sigmaUraM: 0.75,
    sigmaUreM: 0.5,
    bNomM: 0.75,
    pSat: 1.0e-5,
    ...overrides.defaultSat,
  };
  return {
    constellations: [
      { system: "GPS", pConst: overrides.pConstGps ?? 1.0e-8, defaultSat },
      { system: "Galileo", pConst: overrides.pConstGal ?? 1.0e-4, defaultSat },
    ],
    satellites: overrides.satellites ?? [],
  };
}

test("Clohessy-Wiltshire cwStm and cwPropagate match reworked engine bits", () => {
  const n = s.meanMotionCircular(7000.0);
  assertBits(n, fx.cw.nRadSHex, "meanMotionCircular(7000)");
  const rel0 = {
    epochS: 0.0,
    positionKm: [0.5, -1.25, 0.3],
    velocityKmS: [1.0e-4, -2.5e-4, 5.0e-5],
  };
  for (const row of fx.cw.cases) {
    const stm = s.cwStm(n, row.dtS);
    assertBitsVec(stm, row.stmHex, `cwStm(${row.dtS})`);
    const prop = s.cwPropagate(rel0, n, row.dtS);
    assertBitsVec(prop.positionKm, row.posHex, `cwPropagate(${row.dtS}).pos`);
    assertBitsVec(prop.velocityKmS, row.velHex, `cwPropagate(${row.dtS}).vel`);
    if (row.dtS === 0.0) {
      assert.deepEqual(prop.positionKm, rel0.positionKm);
      assert.deepEqual(prop.velocityKmS, rel0.velocityKmS);
    }
  }
  assert.throws(
    () =>
      s.cwPropagate(
        { epochS: 0.0, positionKm: [1e308, 0.0, 0.0], velocityKmS: [0.0, 0.0, 0.0] },
        n,
        1000.0,
      ),
    Error,
  );
});

test("Shapiro-Wilk shapiroWilk matches reworked engine bits including n=3 boundary", () => {
  for (const row of fx.shapiroWilk) {
    const out = s.shapiroWilk(Float64Array.from(row.x));
    assertBits(out.w, row.wHex, `shapiroWilk(${row.name}).w`);
    assertBits(out.pValue, row.pValueHex, `shapiroWilk(${row.name}).pValue`);
    if (row.name === "bound3") {
      assert.equal(out.w, 0.75);
      assert.equal(out.pValue, 0.0);
    }
  }
});

test("NeQuick-G matches reworked engine bits for mid-latitude, polar, and large-longitude rays", () => {
  const l1Hz = 1_575_420_000.0;
  for (const row of fx.nequickG) {
    const stec = s.nequickGStecTecu(row.eval);
    const delay = s.nequickGDelayM(row.eval, l1Hz);
    assertBits(stec, row.stecHex, `nequickG(${row.name}).stec`);
    assertBits(delay, row.delayL1Hex, `nequickG(${row.name}).delayL1`);
  }
  // Modulo-360° wrapping preserves exact agreement for large longitudes.
  const mid = fx.nequickG.find((r) => r.name === "midLat");
  const large = fx.nequickG.find((r) => r.name === "largeLon");
  assert.equal(s.nequickGStecTecu(large.eval), s.nequickGStecTecu(mid.eval));
});

test("NRLMSISE-00 atmosphereDensity matches reworked engine bits and enforces input limits", () => {
  for (const row of fx.nrlmsise00) {
    using out = s.atmosphereDensity(
      row.latDeg,
      row.lonDeg,
      row.altKm,
      row.year,
      row.doy,
      row.sec,
      row.f107,
      row.f107a,
      row.ap,
    );
    assertBits(out.densityKgM3, row.densityHex, `atmosphereDensity(${row.name}).density`);
    assertBits(out.temperatureK, row.temperatureHex, `atmosphereDensity(${row.name}).temperature`);
  }

  // Out-of-domain limits: doy outside 1..=366, latDeg outside [-90, 90], altKm outside [0, 1000], negative flux/Ap.
  const outOfDomainCases = [
    ["doy=0", [40, -75, 400, 2024, 0, 43200, 150, 150, 4], "doy"],
    ["doy=367", [40, -75, 400, 2024, 367, 43200, 150, 150, 4], "doy"],
    ["lat=-90.1", [-90.1, 0, 400, 2024, 172, 43200, 150, 150, 4], "g_lat"],
    ["lat=90.1", [90.1, 0, 400, 2024, 172, 43200, 150, 150, 4], "g_lat"],
    ["alt=-1", [40, 0, -1, 2024, 172, 43200, 150, 150, 4], "alt"],
    ["alt=1001", [40, 0, 1001, 2024, 172, 43200, 150, 150, 4], "alt"],
    ["f107=-1", [40, 0, 400, 2024, 172, 43200, -1, 150, 4], "f107"],
    ["f107a=-1", [40, 0, 400, 2024, 172, 43200, 150, -1, 4], "f107a"],
    ["ap=-1", [40, 0, 400, 2024, 172, 43200, 150, 150, -1], "ap"],
  ];
  for (const [label, args, field] of outOfDomainCases) {
    assert.throws(
      () => s.atmosphereDensity(...args),
      (err) => {
        assert.equal(err instanceof Error, true, label);
        assert.deepEqual(err.detail, { kind: "outOfDomain", field }, label);
        return true;
      },
      label,
    );
  }

  // Non-finite numeric inputs surface structured nonFiniteInput.
  for (const [label, args, field] of [
    ["lat=NaN", [Number.NaN, 0, 400, 2024, 172, 43200, 150, 150, 4], "g_lat"],
    ["f107=Inf", [40, 0, 400, 2024, 172, 43200, Number.POSITIVE_INFINITY, 150, 4], "f107"],
  ]) {
    assert.throws(
      () => s.atmosphereDensity(...args),
      (err) => {
        assert.equal(err instanceof Error, true, label);
        assert.deepEqual(err.detail, { kind: "nonFiniteInput", field }, label);
        return true;
      },
      label,
    );
  }

  // A year or day of year that is not an integer has the same error shape.
  for (const [bad, kind] of [
    [1.5, "outOfDomain"],
    [2 ** 40, "outOfDomain"],
    [Number.NaN, "nonFiniteInput"],
    [Number.POSITIVE_INFINITY, "nonFiniteInput"],
  ]) {
    for (const [field, call] of [
      ["doy", () => s.atmosphereDensity(40, 0, 400, 2024, bad, 43200, 150, 150, 4)],
      ["year", () => s.atmosphereDensity(40, 0, 400, bad, 172, 43200, 150, 150, 4)],
    ]) {
      assert.throws(call, (err) => {
        assert.equal(err.name, "Error", `${field}=${bad}`);
        assert.deepEqual(err.detail, { kind, field }, `${field}=${bad}`);
        return true;
      });
    }
  }
});

test("atmosphereDensity returns every finite result at high Ap and refuses the others", () => {
  let refused = 0;
  for (const { altKm, ap, densityHex, temperatureHex } of fx.nrlmsise00HighAp) {
    const label = `alt ${altKm} km, ap ${ap}`;
    const call = () => s.atmosphereDensity(60, -70, altKm, 2024, 172, 29000, 150, 150, ap);
    if (densityHex === null) {
      refused += 1;
      assert.throws(call, (err) => {
        assert.deepEqual(err.detail, { kind: "outOfDomain", field: "model output" }, label);
        return true;
      });
      continue;
    }
    using out = call();
    assertBits(out.densityKgM3, densityHex, label);
    assertBits(out.temperatureK, temperatureHex, label);
  }
  assert.ok(refused > 0 && refused < 10);
  // Refused by 4.6.0.
  assert.ok(fx.nrlmsise00HighAp.some((row) => row.altKm < 62.5 && row.ap >= 600 && row.densityHex));
});

test("atmosphereDensity evaluates the 3-hour Ap history as the engine does", () => {
  const scalars = (row) => [
    row.latDeg,
    row.lonDeg,
    row.altKm,
    row.year,
    row.doy,
    row.sec,
    row.f107,
    row.f107a,
    row.ap,
  ];
  const { cases, tableEpochJ2000S } = fx.nrlmsise00ApHistory;
  for (const row of cases) {
    for (const history of [row.apArray, Float64Array.from(row.apArray)]) {
      using out = s.atmosphereDensity(...scalars(row), history);
      assertBits(out.densityKgM3, row.densityHex, `${row.name} density`);
      assertBits(out.temperatureK, row.temperatureHex, `${row.name} temperature`);
    }
    for (const absent of [[], [undefined], [null]]) {
      using daily = s.atmosphereDensity(...scalars(row), ...absent);
      assertBits(daily.densityKgM3, row.dailyDensityHex, `${row.name} daily density`);
      assertBits(daily.temperatureK, row.dailyTemperatureHex, `${row.name} daily temperature`);
    }
    assert.notEqual(row.densityHex, row.dailyDensityHex, row.name);
  }

  // Both table lookups return the history in the accepted shape.
  using table = s.parseSpaceWeather(fixture("space_weather/SW-All-20260702-trim.csv"));
  const tableRow = cases.find((row) => row.name === "table400");
  for (const history of [table.apArrayAt(tableEpochJ2000S), table.apHistoryAt(tableEpochJ2000S)]) {
    assert.deepEqual(Array.from(history.ap ?? history), tableRow.apArray);
    using out = s.atmosphereDensity(...scalars(tableRow), history);
    assertBits(out.densityKgM3, tableRow.densityHex, "table density");
    assertBits(out.temperatureK, tableRow.temperatureHex, "table temperature");
  }

  const valid = cases[0].apArray;
  for (const [label, history, kind] of [
    ["empty", [], "outOfDomain"],
    ["six values", valid.slice(0, 6), "outOfDomain"],
    ["eight values", Float64Array.from([...valid, 4]), "outOfDomain"],
    ["negative", valid.with(3, -1), "outOfDomain"],
    ["NaN", valid.with(6, Number.NaN), "nonFiniteInput"],
    ["infinite", Float64Array.from(valid.with(0, Number.POSITIVE_INFINITY)), "nonFiniteInput"],
    ["six values in ap", { ap: valid.slice(1) }, "outOfDomain"],
  ]) {
    assert.throws(
      () => s.atmosphereDensity(...scalars(cases[0]), history),
      (err) => {
        assert.equal(err.name, "Error", label);
        assert.deepEqual(err.detail, { kind, field: "ap_array" }, label);
        return true;
      },
      label,
    );
  }
  for (const [label, history] of [
    ["number", 4],
    ["string", "4,4,4,4,4,4,4"],
    ["string entry", valid.with(2, "4")],
    ["object without ap", {}],
    ["daily sample", table.sampleAt(tableEpochJ2000S)],
  ]) {
    assert.throws(() => s.atmosphereDensity(...scalars(cases[0]), history), TypeError, label);
  }
  // Beside a history the daily values are checked but do not enter the density.
  using otherDaily = s.atmosphereDensity(
    ...scalars(cases[1]).with(8, 50),
    cases[1].apArray.with(0, 9),
  );
  assertBits(otherDaily.densityKgM3, cases[1].densityHex, "density with other daily values");
  assert.throws(
    () => s.atmosphereDensity(40, 0, 400, 2024, 172, 43200, 150, 150, -1, valid),
    (err) => {
      assert.deepEqual(err.detail, { kind: "outOfDomain", field: "ap" });
      return true;
    },
  );
});

test("RTCM 1264 and IGS SSR 4076 subtype 201 VTEC match reworked engine bits", () => {
  const messages = new Map(
    Object.entries(fx.ssrVtec.frames).map(([type, hex]) => [
      Number(type),
      s.decodeRtcmFrame(Buffer.from(hex, "hex")).message,
    ]),
  );
  for (const row of fx.ssrVtec.cases) {
    const label = `SSR ${row.type} epoch=${row.epoch}`;
    const message = { ...messages.get(row.type), epochTimeS: row.epoch };
    const actual = s.evaluateRtcmSsrVtec(message, row.rx, row.tx, row.epoch % 86400, row.hz);
    assert.equal(actual.layers.length, row.layers.length, label);
    row.layers.forEach((expected, i) => {
      const layer = actual.layers[i];
      assertBits(layer.pierceLatitudeRad, expected.pierceLatitudeRadHex, `${label}[${i}].lat`);
      assertBits(layer.pierceLongitudeRad, expected.pierceLongitudeRadHex, `${label}[${i}].lon`);
      assertBits(
        layer.sunFixedLongitudeRad,
        expected.sunFixedLongitudeRadHex,
        `${label}[${i}].sunLon`,
      );
      assertBits(layer.mappingFactor, expected.mappingFactorHex, `${label}[${i}].mapping`);
      assertBits(layer.vtecTecu, expected.vtecTecuHex, `${label}[${i}].vtec`);
      assertBits(layer.stecTecu, expected.stecTecuHex, `${label}[${i}].stec`);
    });
    assertBits(actual.stecTecu, row.stecTecuHex, `${label}.stec`);
    assertBits(actual.pseudorangeDelayM, row.pseudorangeDelayMHex, `${label}.delay`);
    assertBits(actual.phaseRangeAdvanceM, row.phaseRangeAdvanceMHex, `${label}.advance`);
  }
});

test("ARAIM refuses out-of-range ISM parameters and allocations in documented shape", () => {
  const geometry = araimFixtureGeometry();
  const baseIsm = araimFixtureIsm();
  const baseAlloc = s.araimLpv200Allocation();

  const assertAraimError = (fn, expectedKind, label) => {
    assert.throws(
      fn,
      (err) => {
        assert.equal(err instanceof Error, true, label);
        assert.equal(err.detail?.kind, expectedKind, label);
        return true;
      },
      label,
    );
  };

  // Both phmiVert and phmiHor zero refused across all ARAIM entry points.
  const bothZero = { ...baseAlloc, phmiVert: 0.0, phmiHor: 0.0 };
  assertAraimError(() => s.araim(geometry, baseIsm, bothZero), "invalidAllocation", "araim both 0");
  assertAraimError(
    () => s.araimWithAlgorithm(geometry, baseIsm, bothZero, s.AraimAlgorithm.Conservative),
    "invalidAllocation",
    "araimWithAlgorithm both 0",
  );
  assertAraimError(
    () => s.araimDetailed(geometry, baseIsm, bothZero, s.AraimAlgorithm.MaastAutomatic),
    "invalidAllocation",
    "araimDetailed both 0",
  );

  // araimFaultModes rejects negative, >= 1, NaN, and sub-1e-100 pThresholdUnmonitored.
  for (const badThreshold of [-1e-6, 1.0, Number.NaN, 1e-120]) {
    const alloc = { ...baseAlloc, pThresholdUnmonitored: badThreshold };
    assertAraimError(
      () => s.araimFaultModes(geometry, baseIsm, alloc),
      "invalidAllocation",
      `araimFaultModes(${badThreshold})`,
    );
    assertAraimError(
      () => s.araim(geometry, baseIsm, alloc),
      "invalidAllocation",
      `araim(${badThreshold})`,
    );
  }

  // Zero pfaVert / pfaHor accepted when no fault modes are monitored, refused when monitored.
  const faultFreeIsm = araimFixtureIsm({
    pConstGps: 0.0,
    pConstGal: 0.0,
    defaultSat: { pSat: 0.0 },
  });
  const faultFreeZeroPfa = { ...baseAlloc, maxFaultOrder: 0, pfaVert: 0.0, pfaHor: 0.0 };
  const okZeroPfa = s.araim(geometry, faultFreeIsm, faultFreeZeroPfa);
  assert.equal(okZeroPfa.available, true);
  assert.ok(Number.isFinite(okZeroPfa.hplM) && Number.isFinite(okZeroPfa.vplM));
  assertAraimError(
    () => s.araim(geometry, baseIsm, { ...baseAlloc, pfaVert: 0.0, pfaHor: 0.0 }),
    "invalidAllocation",
    "zero pfa with monitored faults",
  );

  // Sub-1e-100 nonzero integrity allocation refused.
  assertAraimError(
    () =>
      s.araim(geometry, baseIsm, { ...baseAlloc, phmiTotal: 1e-120, phmiVert: 1e-120, phmiHor: 0 }),
    "invalidAllocation",
    "tiny phmiTotal",
  );

  // ISM range sigma, nominal bias, probability, and sigma-ratio limits refused with invalidIsm.
  assertAraimError(
    () => s.araim(geometry, araimFixtureIsm({ defaultSat: { sigmaUraM: 1e31 } }), baseAlloc),
    "invalidIsm",
    "sigmaUraM > 1e30",
  );
  assertAraimError(
    () =>
      s.araim(
        geometry,
        araimFixtureIsm({
          defaultSat: { effectiveSigmaIntM: 1e-31, effectiveSigmaAccM: 1e-31 },
        }),
        baseAlloc,
      ),
    "invalidIsm",
    "effectiveSigma < 1e-30",
  );
  assertAraimError(
    () =>
      s.araim(
        geometry,
        araimFixtureIsm({
          defaultSat: { effectiveSigmaIntM: 1e-5, effectiveSigmaAccM: 1e-5 },
          satellites: [
            {
              id: "G01",
              sigmaUraM: 1e12,
              sigmaUreM: 1e12,
              effectiveSigmaIntM: 1e12,
              effectiveSigmaAccM: 1e12,
              bNomM: 0.0,
              pSat: 1e-5,
            },
          ],
        }),
        baseAlloc,
      ),
    "invalidIsm",
    "sigma ratio > 1e15",
  );
  assertAraimError(
    () => s.araim(geometry, araimFixtureIsm({ defaultSat: { bNomM: 1e31 } }), baseAlloc),
    "invalidIsm",
    "bNomM > 1e30",
  );
  assertAraimError(
    () => s.araim(geometry, araimFixtureIsm({ defaultSat: { pSat: 1e-120 } }), baseAlloc),
    "invalidIsm",
    "pSat < 1e-100",
  );
  assertAraimError(
    () => s.araim(geometry, araimFixtureIsm({ pConstGps: 1e-120 }), baseAlloc),
    "invalidIsm",
    "pConst < 1e-100",
  );
});

test("sp3OrbitEvents gapFit.fit exposes every OrbitFitOptions field and validates geometryThresholds", () => {
  using day4 = s.loadSp3(fixture("sp3/IGS0OPSFIN_20240040000_01D_15M_ORB_G03_G04_G05.SP3"));
  using day5 = s.loadSp3(fixture("sp3/IGS0OPSFIN_20240050000_01D_15M_ORB_G03_G04_G05.SP3"));
  using day6 = s.loadSp3(fixture("sp3/IGS0OPSFIN_20240060000_01D_15M_ORB_G03_G04_G05.SP3"));

  const arcFitRms = (report) => {
    using tl = report.timeline("G03");
    const events = tl.events;
    try {
      for (const ev of events) {
        const hit = ev.evidence.find((e) => e.kind === "arcFitResidual");
        if (hit) return hit.rms3dM;
      }
      return undefined;
    } finally {
      for (const ev of events) ev.free();
    }
  };

  // Setting geometryThresholds alone preserves EarthPhaseA default and matches engine bits.
  using withThresholds = s.sp3OrbitEvents([day4, day5, day6], {
    satellites: ["G03"],
    productDisagreementBoundM: null,
    holdOutToleranceM: null,
    gapFit: {
      fit: { geometryThresholds: { condCutoff: 1e6, gdopCutoff: 5.0 } },
    },
  });
  assertBits(arcFitRms(withThresholds), fx.gapFit.defaultRmsHex, "gapFit default EarthPhaseA");

  // Passing a GeometryQualityThresholds handle also works without consuming it.
  using gtHandle = new s.GeometryQualityThresholds(1e6, 5.0);
  using withHandle = s.sp3OrbitEvents([day4, day5, day6], {
    satellites: ["G03"],
    productDisagreementBoundM: null,
    holdOutToleranceM: null,
    gapFit: { fit: { geometryThresholds: gtHandle } },
  });
  assertBits(
    arcFitRms(withHandle),
    fx.gapFit.defaultRmsHex,
    "gapFit GeometryQualityThresholds handle",
  );
  assert.equal(gtHandle.condCutoff, 1e6);

  // Overriding GapFitOptions.fit fields changes the arc-fit residual bit-for-bit to engine.
  using withCustomFit = s.sp3OrbitEvents([day4, day5, day6], {
    satellites: ["G03"],
    productDisagreementBoundM: null,
    holdOutToleranceM: null,
    gapFit: {
      fit: {
        estimator: "trustRegion",
        forceModel: "two_body",
        integrator: "rk4",
        integratorOptions: { initialStepS: 60.0 },
        solverOptions: { maxNfev: 200 },
        linearSolve: "nalgebraLu",
        geometryThresholds: { condCutoff: 1e6, gdopCutoff: 5.0 },
        minLedgerSamples: 3,
      },
    },
  });
  const customRms = arcFitRms(withCustomFit);
  assertBits(customRms, fx.gapFit.customTwoBodyRmsHex, "gapFit custom two_body fit");
  assert.notEqual(f64Bits(customRms), BigInt(`0x${fx.gapFit.defaultRmsHex}`));

  // Non-consuming drag, spaceWeather, and propagationContext handles also work inside gapFit.fit.
  using table = s.parseSpaceWeather(fixture("space_weather/SW-All-20260702-trim.csv"));
  using ctx = new s.PropagationContext();
  using withDragAndCtx = s.sp3OrbitEvents([day4, day5, day6], {
    satellites: ["G03"],
    productDisagreementBoundM: null,
    holdOutToleranceM: null,
    gapFit: {
      maxGapS: 3600.0,
      fit: {
        drag: { bcFactorM2Kg: 0.02, cutoffAltitudeKm: 100.0 },
        spaceWeather: { table, policy: "lenient" },
        propagationContext: ctx,
      },
    },
  });
  using dragTl = withDragAndCtx.timeline("G03");
  assert.ok(dragTl !== undefined);
  assert.equal(ctx.ut1Departure(), undefined);

  // A space-weather source without drag is refused, not reported as a failed fit of every gap.
  for (const spaceWeather of [{ f107: 150, f107a: 150, ap: 4 }, table, { table }]) {
    assert.throws(
      () =>
        s.sp3OrbitEvents([day4, day5, day6], {
          satellites: ["G03"],
          productDisagreementBoundM: null,
          holdOutToleranceM: null,
          gapFit: { fit: { spaceWeather } },
        }),
      (err) => {
        assert.equal(err.name, "SatelliteEventError");
        assert.equal(err.detail?.kind, "GAP_FIT_OPTIONS");
        assert.equal(err.detail?.cause?.kind, "PROPAGATION");
        assert.equal(err.detail?.cause?.source?.kind, "invalidInput");
        assert.match(err.message, /space weather source without drag/);
        return true;
      },
    );
  }

  // integratorOptions.denseOutput is refused, as in the orbit fits.
  assert.throws(
    () =>
      s.sp3OrbitEvents([day4, day5, day6], {
        satellites: ["G03"],
        gapFit: { fit: { integratorOptions: { denseOutput: true } } },
      }),
    TypeError,
  );

  // Geometry thresholds change geometryQuality.tier on direct orbit fitting.
  const samples = s
    .sp3PreciseEphemerisSamples(day4)
    .filter((row) => row.sat === "G03")
    .slice(0, 6);
  const fitOpts = {
    forceModel: "two_body",
    integrator: "rk4",
    integratorOptions: { initialStepS: 60 },
  };
  const looseTier = s.fitPreciseEphemerisSampleOrbit(samples, "G03", {
    ...fitOpts,
    geometryThresholds: { condCutoff: 1e12, gdopCutoff: 1e6 },
  }).fits[0].geometryQuality.tier;
  const strictTier = s.fitPreciseEphemerisSampleOrbit(samples, "G03", {
    ...fitOpts,
    geometryThresholds: { condCutoff: 1.0, gdopCutoff: 1e-6 },
  }).fits[0].geometryQuality.tier;
  assert.equal(looseTier, "Nominal");
  assert.equal(strictTier, "Weak");

  // Invalid geometryThresholds refused with RangeError (non-finite / non-positive) or TypeError.
  for (const bad of [0, -1, Number.NaN, Number.POSITIVE_INFINITY, Number.NEGATIVE_INFINITY]) {
    assert.throws(
      () =>
        s.sp3OrbitEvents([day4], {
          gapFit: { fit: { geometryThresholds: { condCutoff: bad } } },
        }),
      RangeError,
    );
    assert.throws(
      () =>
        s.sp3OrbitEvents([day4], {
          gapFit: { fit: { geometryThresholds: { gdopCutoff: bad } } },
        }),
      RangeError,
    );
    assert.throws(
      () =>
        s.fitPreciseEphemerisSampleOrbit(samples, "G03", {
          ...fitOpts,
          geometryThresholds: { condCutoff: bad },
        }),
      RangeError,
    );
    assert.throws(
      () =>
        s.fitPreciseEphemerisSampleOrbit(samples, "G03", {
          ...fitOpts,
          geometryThresholds: { gdopCutoff: bad },
        }),
      RangeError,
    );
  }
  assert.throws(
    () =>
      s.sp3OrbitEvents([day4], {
        gapFit: { fit: { geometryThresholds: { condCutoff: 100, bogus: 1 } } },
      }),
    TypeError,
  );
  assert.throws(
    () =>
      s.sp3OrbitEvents([day4], {
        gapFit: { fit: { geometryThresholds: { condCutoff: "100" } } },
      }),
    TypeError,
  );
  // The orbit fits refuse the same values and names, handles included.
  using infiniteGt = new s.GeometryQualityThresholds(Number.POSITIVE_INFINITY, 5);
  for (const [geometryThresholds, ErrorType] of [
    [infiniteGt, RangeError],
    [{ condCutoff: 100, bogus: 1 }, TypeError],
  ]) {
    assert.throws(
      () => s.fitPreciseEphemerisSampleOrbit(samples, "G03", { ...fitOpts, geometryThresholds }),
      ErrorType,
    );
  }
  const freedGt = new s.GeometryQualityThresholds(100, 5);
  freedGt.free();
  assert.throws(
    () =>
      s.sp3OrbitEvents([day4], {
        gapFit: { fit: { geometryThresholds: freedGt } },
      }),
    TypeError,
  );
  assert.throws(() => s.sp3OrbitEvents([day4], { gapFit: { fit: { bogusKey: 1 } } }), TypeError);
  assert.throws(
    () => s.sp3OrbitEvents([day4], { gapFit: { fit: { solverOptions: { bogusKey: 1 } } } }),
    TypeError,
  );
  assert.throws(
    () => s.sp3OrbitEvents([day4], { gapFit: { fit: { integratorOptions: { bogusKey: 1 } } } }),
    TypeError,
  );
});

test("time-zone offsets and sub-epsilon negative J2000 bias epochs normalize cleanly to UTC", () => {
  using utc = s.nextIssueDue("igs_ult", "sp3", new Date("2026-08-04T02:59:59Z"));
  using pacific = s.nextIssueDue("igs_ult", "sp3", new Date("2026-08-03T19:59:59-07:00"));
  using india = s.nextIssueDue("igs_ult", "sp3", new Date("2026-08-04T08:29:59+05:30"));
  assert.equal(pacific.identity.issue, utc.identity.issue);
  assert.equal(pacific.dueAt.toISOString(), utc.dueAt.toISOString());
  assert.equal(india.identity.issue, utc.identity.issue);
  assert.equal(india.dueAt.toISOString(), utc.dueAt.toISOString());

  using isoInstant = s.parseIso8601("2026-08-03T19:59:59-07:00", s.TimeScale.Utc);
  assert.equal(isoInstant.toIso8601(0), "2026-08-04T02:59:59Z");
  using isoDt = s.Iso8601DateTime.parse("2026-08-03T19:59:59-07:00", s.TimeScale.Utc);
  assert.equal(isoDt.year, 2026);
  assert.equal(isoDt.month, 8);
  assert.equal(isoDt.day, 4);
  assert.equal(isoDt.hour, 2);
  assert.equal(isoDt.minute, 59);
  assert.equal(isoDt.second, 59);
  assert.equal(isoDt.offsetMinutes, -420);
  assert.throws(() => s.parseIso8601("2026-08-03T19:59:59-07:00", s.TimeScale.Gpst), Error);

  // Bias lookup at a sub-epsilon negative J2000 epoch must carry split-JD instead of throwing.
  using biases = s.loadBiasSinex(fixture("bias/CODE.BIA"));
  const res = biases.codeOsbSeconds("G01", "C1W", -1e-12);
  assert.ok(res === null || typeof res === "object");
});

test("elliptic anomaly conversions match the pinned equations", () => {
  const word = (hex) => hexToF64(`0x${hex}`);
  for (const row of fx.ellipticAnomalies.mean) {
    const mean = word(row.argHex);
    const e = word(row.eccHex);
    assertBitsVec([s.meanToEccentric(mean, e), s.meanToTrue(mean, e)], row.outHex, "mean");
    assertBits(s.solveKepler(mean, e).anomaly, row.outHex[0], "solveKepler");
  }
  for (const row of fx.ellipticAnomalies.eccentric) {
    const eccentric = word(row.argHex);
    const e = word(row.eccHex);
    assertBitsVec(
      [s.eccentricToMean(eccentric, e), s.eccentricToTrue(eccentric, e)],
      row.outHex,
      "eccentric",
    );
  }
  for (const row of fx.ellipticAnomalies.trueAnomaly) {
    const truth = word(row.argHex);
    const e = word(row.eccHex);
    assertBitsVec([s.trueToEccentric(truth, e), s.trueToMean(truth, e)], row.outHex, "trueAnomaly");
  }
});

test("reliabilityAraim enforces its ISM effective-sigma subset with structured AraimError details", () => {
  const geometry = araimFixtureGeometry();
  const baseIsm = araimFixtureIsm();

  const assertReliabilityError = (fn, expectedKind, label) => {
    assert.throws(
      fn,
      (err) => {
        assert.equal(err instanceof Error, true, label);
        assert.deepEqual(err.detail, { kind: expectedKind }, label);
        return true;
      },
      label,
    );
  };

  // Enforced: effective sigmas in [1e-30, 1e30] m with sigmaAcc <= sigmaInt, positive finite
  // elevationRad, and finite positive combined variance when effective sigmas are omitted.
  assertReliabilityError(
    () =>
      s.reliabilityAraim(
        geometry,
        araimFixtureIsm({ defaultSat: { effectiveSigmaIntM: 1e-31, effectiveSigmaAccM: 1e-31 } }),
        undefined,
      ),
    "invalidIsm",
    "effectiveSigma < 1e-30",
  );
  assertReliabilityError(
    () =>
      s.reliabilityAraim(
        geometry,
        araimFixtureIsm({ defaultSat: { effectiveSigmaIntM: 1e31, effectiveSigmaAccM: 1e31 } }),
        undefined,
      ),
    "invalidIsm",
    "effectiveSigma > 1e30",
  );
  assertReliabilityError(
    () =>
      s.reliabilityAraim(
        geometry,
        araimFixtureIsm({ defaultSat: { effectiveSigmaIntM: 1.0, effectiveSigmaAccM: 2.0 } }),
        undefined,
      ),
    "invalidIsm",
    "effectiveSigmaAccM > effectiveSigmaIntM",
  );
  assertReliabilityError(
    () =>
      s.reliabilityAraim(
        {
          ...geometry,
          rows: geometry.rows.map((row, idx) => (idx === 0 ? { ...row, elevationRad: 0 } : row)),
        },
        baseIsm,
        undefined,
      ),
    "invalidIsm",
    "elevationRad = 0",
  );
  assertReliabilityError(
    () =>
      s.reliabilityAraim(
        geometry,
        araimFixtureIsm({ defaultSat: { sigmaUraM: 1e31, sigmaUreM: 1.0 } }),
        undefined,
      ),
    "invalidIsm",
    "derived effective sigma > 1e30",
  );
  assertReliabilityError(
    () =>
      s.reliabilityAraim(
        geometry,
        araimFixtureIsm({ defaultSat: { sigmaUraM: 1e200, sigmaUreM: 1.0 } }),
        undefined,
      ),
    "invalidIsm",
    "derived variance overflow",
  );
  assertReliabilityError(
    () => s.reliabilityAraim(geometry, baseIsm, { alpha: 0 }),
    "invalidAllocation",
    "invalid reliability options",
  );
  assertReliabilityError(
    () => s.reliabilityAraim({ ...geometry, rows: geometry.rows.slice(0, 2) }, baseIsm, undefined),
    "insufficientGeometry",
    "insufficient geometry",
  );

  // Not enforced by reliabilityAraim: bNomM, pSat/pConst, and the 1e15 cross-row sigma ratio.
  const largeBias = s.reliabilityAraim(
    geometry,
    araimFixtureIsm({ defaultSat: { bNomM: 1e31 } }),
    undefined,
  );
  assert.equal(largeBias.summary.dof, 5);
  const tinyProb = s.reliabilityAraim(
    geometry,
    araimFixtureIsm({ pConstGps: 1e-120, defaultSat: { pSat: 1e-120 } }),
    undefined,
  );
  assert.equal(tinyProb.summary.dof, 5);
  const wideRatio = s.reliabilityAraim(
    geometry,
    araimFixtureIsm({
      defaultSat: { effectiveSigmaIntM: 1e-5, effectiveSigmaAccM: 1e-5 },
      satellites: [
        {
          id: "G01",
          sigmaUraM: 1e12,
          sigmaUreM: 1e12,
          effectiveSigmaIntM: 1e12,
          effectiveSigmaAccM: 1e12,
          bNomM: 0.0,
          pSat: 1e-5,
        },
      ],
    }),
    undefined,
  );
  assert.equal(wideRatio.summary.dof, 5);
});

test("orbit-fit and gap-fit option parsing rejects invalid numerics cleanly without native error leaks", () => {
  using day4 = s.loadSp3(fixture("sp3/IGS0OPSFIN_20240040000_01D_15M_ORB_G03_G04_G05.SP3"));
  using day5 = s.loadSp3(fixture("sp3/IGS0OPSFIN_20240050000_01D_15M_ORB_G03_G04_G05.SP3"));
  using day6 = s.loadSp3(fixture("sp3/IGS0OPSFIN_20240060000_01D_15M_ORB_G03_G04_G05.SP3"));
  using ecefSp3 = s.loadSp3(fixture("sp3/g02_ecef_two_epoch.sp3"));

  const leakedRustTerms = [
    "usize",
    "u32",
    "u16",
    "f64",
    "Reflect.get",
    "SolverOptionsInput",
    "ForceModelInput",
    "IntegratorOptionsInput",
    "DragInput",
    "OrbitFitOptionsInput",
    "NormalizedQrOptionsInput",
    "untagged enum",
    "expected struct",
  ];
  const assertCleanError = (fn, ExpectedCtor, label) => {
    assert.throws(
      fn,
      (err) => {
        assert.equal(err instanceof ExpectedCtor, true, `${label}: got ${err}`);
        for (const term of leakedRustTerms) {
          assert.equal(
            err.message.includes(term),
            false,
            `${label}: leaked "${term}" in "${err.message}"`,
          );
        }
        return true;
      },
      label,
    );
  };
  const assertPropagationDetail = (fn, label) => {
    assert.throws(
      fn,
      (err) => {
        assert.equal(err instanceof Error, true, label);
        assert.equal(err.detail?.family, "propagation", label);
        assert.equal(err.detail?.cause?.kind, "invalidInput", label);
        return true;
      },
      label,
    );
  };

  const assertGapFitRefused = (fn, causeKind, label) => {
    assert.throws(
      fn,
      (err) => {
        assert.equal(err.name, "SatelliteEventError", `${label}: got ${err}`);
        assert.equal(err.detail?.kind, "GAP_FIT_OPTIONS", label);
        assert.equal(err.detail.message, err.message, label);
        assert.equal(err.detail.cause.kind, causeKind, `${label}: ${err.message}`);
        assert.equal("satellite" in err.detail.cause, false, label);
        return true;
      },
      label,
    );
  };

  // The engine refuses gapFit.fit that no samples can be fitted with, with or without a gap.
  const refusedGapFitOptions = [
    ["absTol=NaN", { integratorOptions: { absTol: Number.NaN } }],
    ["absTol=0", { integratorOptions: { absTol: 0 } }],
    ["relTol=Inf", { integratorOptions: { relTol: Number.POSITIVE_INFINITY } }],
    ["relTol=-1", { integratorOptions: { relTol: -1 } }],
    ["minStepS=NaN", { integratorOptions: { minStepS: Number.NaN } }],
    ["minStepS=-1", { integratorOptions: { minStepS: -1 } }],
    [
      "minStepS>maxStepS on normalizedQr",
      { estimator: "normalizedQr", integratorOptions: { minStepS: 4000, maxStepS: 3600 } },
    ],
    [
      "minStepS>maxStepS on explicit DP853",
      {
        integratorOptions: {
          method: s.IntegrationMethod.DormandPrince853,
          minStepS: 4000,
          maxStepS: 3600,
        },
      },
    ],
    [
      "normalizedQr upgraded minStepS > maxStepS=1e-4",
      { estimator: "normalizedQr", integratorOptions: { maxStepS: 1e-4 } },
    ],
    [
      "normalizedQr minStepS=500 > downgraded maxStepS=300",
      { estimator: "normalizedQr", integratorOptions: { minStepS: 500 } },
    ],
    [
      "minStepS=0 on DP54",
      {
        estimator: "trustRegion",
        integratorOptions: { method: s.IntegrationMethod.DormandPrince54, minStepS: 0 },
      },
    ],
    [
      "adaptive tolerances under rk4",
      { integrator: "rk4", integratorOptions: { absTol: 0, relTol: Number.NaN } },
    ],
    ["minStepS=0 on rk4", { integrator: "rk4", integratorOptions: { minStepS: 0 } }],
    ["maxStepS=0", { integratorOptions: { maxStepS: 0 } }],
    ["maxStepS=Inf", { integratorOptions: { maxStepS: Number.POSITIVE_INFINITY } }],
    ["maxSteps=0", { integratorOptions: { maxSteps: 0 } }],
    ["gtol=NaN", { solverOptions: { gtol: Number.NaN } }],
    ["ftol=0", { solverOptions: { ftol: 0 } }],
    ["xtol=-1", { solverOptions: { xtol: -1 } }],
    ["maxNfev=0", { solverOptions: { maxNfev: 0 } }],
    ["maxNfev=1 on normalizedQr", { estimator: "normalizedQr", solverOptions: { maxNfev: 1 } }],
    ["minLedgerSamples=0", { minLedgerSamples: 0 }],
    ["muKm3S2=NaN", { forceModel: "two_body", muKm3S2: Number.NaN }],
    [
      "muKm3S2=0 on normalizedQr",
      { estimator: "normalizedQr", forceModel: "two_body", muKm3S2: 0 },
    ],
    [
      "muKm3S2=-1 on normalizedQr",
      { estimator: "normalizedQr", forceModel: "two_body", muKm3S2: -1 },
    ],
    [
      "active thirdBody gmSunKm3S2=NaN",
      {
        forceModel: {
          kind: "composite",
          thirdBody: { sun: true, moon: false, gmSunKm3S2: Number.NaN },
        },
      },
    ],
    [
      "active zonal j3=NaN",
      {
        forceModel: {
          kind: "composite",
          zonal: { maxDegree: 3, coefficients: { j3: Number.NaN } },
        },
      },
    ],
    ["relativity cKmS=0", { forceModel: { kind: "composite", relativity: { cKmS: 0 } } }],
    [
      "relativity cKmS=-Inf",
      { forceModel: { kind: "composite", relativity: { cKmS: Number.NEGATIVE_INFINITY } } },
    ],
  ];
  const causeKinds = new Map([
    ["maxNfev=0", "LEAST_SQUARES"],
    ["gtol=NaN", "LEAST_SQUARES"],
    ["ftol=0", "LEAST_SQUARES"],
    ["xtol=-1", "LEAST_SQUARES"],
    ["minLedgerSamples=0", "INVALID_OPTION"],
    ["maxNfev=1 on normalizedQr", "DID_NOT_CONVERGE"],
  ]);
  const gapped = {
    satellites: ["G03"],
    productDisagreementBoundM: null,
    holdOutToleranceM: null,
  };
  for (const [label, fit] of refusedGapFitOptions) {
    const cause = causeKinds.get(label) ?? "PROPAGATION";
    assertGapFitRefused(
      () => s.sp3OrbitEvents([day4], { gapFit: { fit } }),
      cause,
      `gapFit(single) ${label}`,
    );
    assertGapFitRefused(
      () => s.sp3OrbitEvents([day4, day5, day6], { ...gapped, gapFit: { fit } }),
      cause,
      `gapFit(gapped) ${label}`,
    );
  }

  // The cause is the detail of the orbit fit with the same options, without a satellite.
  const thrown = (fn) => {
    try {
      fn();
    } catch (err) {
      return err;
    }
    return assert.fail("expected an error");
  };
  for (const fit of [
    { minLedgerSamples: 0 },
    { forceModel: "earthPhaseA", solverOptions: { gtol: Number.NaN } },
    { forceModel: "earthPhaseA", integratorOptions: { maxSteps: 0 } },
    { forceModel: "earthPhaseA", spaceWeather: { f107: 150, f107a: 150, ap: 4 } },
    { forceModel: "earthPhaseA", estimator: "normalizedQr", solverOptions: { maxNfev: 1 } },
  ]) {
    const { cause } = thrown(() => s.sp3OrbitEvents([day4], { gapFit: { fit } })).detail;
    const direct = thrown(() => s.fitSp3EcefPreciseOrbit(ecefSp3, "G02", fit)).detail;
    delete direct.satellite;
    assert.deepEqual({ ...cause, message: "" }, { ...direct, message: "" });
  }

  // Valid finite engine configurations and inactive mode options accepted by fitSp3EcefPreciseOrbit
  // must also be accepted by sp3OrbitEvents (gapFit.fit).
  const validGapFitConfigs = [
    ["free drift two_body muKm3S2=0", { forceModel: { kind: "two_body", muKm3S2: 0 } }],
    [
      "trustRegion negative finite muKm3S2=-1",
      { estimator: "trustRegion", forceModel: { kind: "two_body", muKm3S2: -1 } },
    ],
    [
      "Newtonian-limit relativity cKmS=Infinity",
      { forceModel: { kind: "composite", relativity: { cKmS: Number.POSITIVE_INFINITY } } },
    ],
    ["minStepS=0 on trustRegion", { estimator: "trustRegion", integratorOptions: { minStepS: 0 } }],
    [
      "zonal-only spherical harmonics without body-fixed frame provider",
      { forceModel: { kind: "earth_phase_b", maxDegree: 8, maxOrder: 0 } },
    ],
    [
      "normalizedQr explicit minStepS=0 with maxStepS=1e-4",
      { estimator: "normalizedQr", integratorOptions: { minStepS: 0, maxStepS: 1e-4 } },
    ],
  ];
  // A value of a part that is switched off is refused by name.
  const unusedGapFitOptions = [
    [
      "thirdBody sun=false with gmSunKm3S2=NaN",
      {
        forceModel: {
          kind: "composite",
          thirdBody: { sun: false, moon: true, gmSunKm3S2: Number.NaN },
        },
      },
    ],
    [
      "thirdBody moon=false with gmMoonKm3S2=NaN",
      {
        forceModel: {
          kind: "composite",
          thirdBody: { sun: true, moon: false, gmMoonKm3S2: Number.NaN },
        },
      },
    ],
    [
      "zonal degree j3=NaN with maxDegree=2",
      {
        forceModel: {
          kind: "composite",
          zonal: { maxDegree: 2, coefficients: { j3: Number.NaN } },
        },
      },
    ],
    [
      "trust-region tolerances under normalizedQr",
      { estimator: "normalizedQr", solverOptions: { gtol: 0, ftol: Number.NaN, xtol: -1 } },
    ],
  ];
  for (const [label, fit] of unusedGapFitOptions) {
    assert.throws(
      () => s.sp3OrbitEvents([day4], { gapFit: { fit } }),
      { name: "TypeError", message: /has no effect with/ },
      label,
    );
  }
  for (const [label, fit] of validGapFitConfigs) {
    using rep = s.sp3OrbitEvents([day4], { gapFit: { fit } });
    assert.ok(rep !== undefined, `gapFit should accept valid config: ${label}`);
  }
  // Confirm the direct engine configurations succeed on fitSp3EcefPreciseOrbit too.
  for (const fit of [
    { forceModel: { kind: "two_body", muKm3S2: 0 } },
    { forceModel: { kind: "composite", relativity: { cKmS: Number.POSITIVE_INFINITY } } },
  ]) {
    const sol = s.fitSp3EcefPreciseOrbit(ecefSp3, "G02", fit);
    assert.equal(sol.fits.length, 1);
  }

  // Models requiring a body-fixed frame provider must fail up front on gapFit.fit without one,
  // and succeed when a body-fixed frame provider is attached to propagationContext.
  const bodyFixedRequiredModels = [
    ["earth_phase_b maxDegree=8", { kind: "earth_phase_b", maxDegree: 8 }],
    ["composite solidEarthTide", { kind: "composite", solidEarthTide: true }],
    ["composite solidEarthPoleTide", { kind: "composite", solidEarthPoleTide: true }],
  ];
  for (const [label, forceModel] of bodyFixedRequiredModels) {
    assertGapFitRefused(
      () => s.sp3OrbitEvents([day4, day5, day6], { ...gapped, gapFit: { fit: { forceModel } } }),
      "PROPAGATION",
      `gapFit missing body-fixed provider (${label})`,
    );
  }
  using strictEopForGap = new s.Iers2010EarthOrientationProvider([
    new s.Iers2010EopSample(60_312, 0, 0, 0, 0, 0, 0),
    new s.Iers2010EopSample(60_318, 0, 0, 0, 0, 0, 0),
  ]);
  using permissiveEopForGap = strictEopForGap.withValidity("permissive");
  using ctxWithStrictBodyFixed = new s.PropagationContext().withBodyFixedFrameProvider(
    strictEopForGap,
  );
  using ctxWithBodyFixed = new s.PropagationContext().withBodyFixedFrameProvider(
    permissiveEopForGap,
  );
  assert.throws(
    () =>
      s.sp3OrbitEvents([day4], {
        gapFit: {
          fit: {
            forceModel: { kind: "earth_phase_b", maxDegree: 8 },
            propagationContext: ctxWithStrictBodyFixed,
          },
        },
      }),
    (err) => {
      assert.equal(err.name, "SatelliteEventError");
      assert.equal(err.detail?.kind, "GAP_FIT_OPTIONS");
      const { cause } = err.detail;
      assert.equal(cause.kind, "UT1_VALIDITY_MISMATCH");
      assert.equal(cause.fit, "permissive");
      assert.equal(cause.provider, "propagation");
      assert.equal(cause.providerMode, "strict");
      return true;
    },
    "gapFit strict provider with default permissive validity must throw UT1_VALIDITY_MISMATCH",
  );
  for (const [label, forceModel] of bodyFixedRequiredModels) {
    using rep = s.sp3OrbitEvents([day4], {
      gapFit: { fit: { forceModel, propagationContext: ctxWithBodyFixed } },
    });
    assert.ok(rep !== undefined, `gapFit with body-fixed provider (${label})`);
  }
  using gappedPhaseB = s.sp3OrbitEvents([day4, day5, day6], {
    satellites: ["G03"],
    productDisagreementBoundM: null,
    holdOutToleranceM: null,
    gapFit: {
      fit: {
        forceModel: { kind: "earth_phase_b", maxDegree: 8 },
        propagationContext: ctxWithBodyFixed,
      },
    },
  });
  using gappedPhaseBTl = gappedPhaseB.timeline("G03");
  assert.equal(
    gappedPhaseBTl.untested.some((u) => u.reason === s.UntestedReason.FitFailed),
    false,
    "gapFit earth_phase_b with permissive body-fixed provider must not fail fit",
  );
  using gappedStrictPhaseB = s.sp3OrbitEvents([day4, day5, day6], {
    satellites: ["G03"],
    productDisagreementBoundM: null,
    holdOutToleranceM: null,
    gapFit: {
      validity: "strict",
      fit: {
        forceModel: { kind: "earth_phase_b", maxDegree: 8 },
        propagationContext: ctxWithStrictBodyFixed,
      },
    },
  });
  using gappedStrictPhaseBTl = gappedStrictPhaseB.timeline("G03");
  assert.equal(
    gappedStrictPhaseBTl.untested.some((u) => u.reason === s.UntestedReason.FitFailed),
    false,
    "gapFit earth_phase_b with matching strict validity and strict provider must not fail fit",
  );

  // Integer range errors and wrong JS types must throw RangeError / TypeError cleanly on both
  // sp3OrbitEvents (gapFit.fit) and fitSp3EcefPreciseOrbit.
  const badRangeCases = [
    ["minLedgerSamples=-1", { minLedgerSamples: -1 }],
    ["minLedgerSamples=1.5", { minLedgerSamples: 1.5 }],
    ["maxNfev=-1", { solverOptions: { maxNfev: -1 } }],
    ["maxNfev=1.5", { solverOptions: { maxNfev: 1.5 } }],
    ["maxSteps=-1", { integratorOptions: { maxSteps: -1 } }],
    ["maxSteps=1.5", { integratorOptions: { maxSteps: 1.5 } }],
    ["initialStepS=NaN", { integratorOptions: { initialStepS: Number.NaN } }],
    ["initialStepS=Inf", { integratorOptions: { initialStepS: Number.POSITIVE_INFINITY } }],
    ["initialStepS=0", { integratorOptions: { initialStepS: 0 } }],
    ["maxDegree=-1", { forceModel: { kind: "earth_phase_b", maxDegree: -1 } }],
  ];
  const badTypeCases = [
    ["solverOptions=42", { solverOptions: 42 }],
    ["forceModel=123", { forceModel: 123 }],
    ["integratorOptions=42", { integratorOptions: 42 }],
    ["drag=123", { drag: 123 }],
    ["minLedgerSamples='3'", { minLedgerSamples: "3" }],
  ];
  for (const [label, opts] of badRangeCases) {
    assertCleanError(
      () => s.sp3OrbitEvents([day4], { gapFit: { fit: opts } }),
      RangeError,
      `gapFit ${label}`,
    );
    assertCleanError(
      () => s.fitSp3EcefPreciseOrbit(ecefSp3, "G02", opts),
      RangeError,
      `fitSp3 ${label}`,
    );
  }
  for (const [label, opts] of badTypeCases) {
    assertCleanError(
      () => s.sp3OrbitEvents([day4], { gapFit: { fit: opts } }),
      TypeError,
      `gapFit ${label}`,
    );
    assertCleanError(
      () => s.fitSp3EcefPreciseOrbit(ecefSp3, "G02", opts),
      TypeError,
      `fitSp3 ${label}`,
    );
  }

  // Invalid drag and forceModel domain values surface structured PropagationErrorDetail.
  for (const [label, opts] of [
    ["drag negative bcFactor", { drag: { bcFactorM2Kg: -1 } }],
    ["earth_phase_b maxDegree=999", { forceModel: { kind: "earth_phase_b", maxDegree: 999 } }],
  ]) {
    assertPropagationDetail(
      () => s.sp3OrbitEvents([day4], { gapFit: { fit: opts } }),
      `gapFit ${label}`,
    );
    assertPropagationDetail(
      () => s.fitSp3EcefPreciseOrbit(ecefSp3, "G02", opts),
      `fitSp3 ${label}`,
    );
  }
  assertGapFitRefused(
    () =>
      s.sp3OrbitEvents([day4], {
        gapFit: {
          fit: { forceModel: { kind: "composite", zonal: true, sphericalHarmonic: true } },
        },
      }),
    "PROPAGATION",
    "gapFit conflicting composite gravity",
  );

  // OrbitParameterFitOptions and NormalizedQrOptions also avoid serde leaks and attach typed errors.
  assertCleanError(
    () => new s.OrbitParameterFitOptions({ forceModel: 123 }),
    TypeError,
    "OrbitParameterFitOptions forceModel=123",
  );
  assertCleanError(
    () => new s.OrbitParameterFitOptions({ minLedgerSamples: -1 }),
    RangeError,
    "OrbitParameterFitOptions minLedgerSamples=-1",
  );
  assertPropagationDetail(
    () => new s.OrbitParameterFitOptions({ drag: { bcFactorM2Kg: -1 } }),
    "OrbitParameterFitOptions negative drag",
  );

  for (const [label, opts] of [
    ["maxEvaluations=-1", { maxEvaluations: -1 }],
    ["maxEvaluations=1.5", { maxEvaluations: 1.5 }],
    ["maxEvaluations=NaN", { maxEvaluations: Number.NaN }],
    ["maxEvaluations=Inf", { maxEvaluations: Number.POSITIVE_INFINITY }],
  ]) {
    assertCleanError(
      () => new s.NormalizedQrOptions(opts),
      RangeError,
      `NormalizedQrOptions ${label}`,
    );
  }
  for (const [label, opts] of [
    ["non-object", 42],
    ["array", []],
    ["maxEvaluations='10'", { maxEvaluations: "10" }],
    ["positionScaleM='x'", { positionScaleM: "x" }],
    ["positionToleranceM='x'", { positionToleranceM: "x" }],
    ["qrThreshold='x'", { qrThreshold: "x" }],
    ["covarianceThreshold='x'", { covarianceThreshold: "x" }],
    ["forceParameterScales=42", { forceParameterScales: 42 }],
    ["forceParameterScales=[]", { forceParameterScales: [] }],
    ["forceParameterScales bad entry", { forceParameterScales: { "srp.cr": "bad" } }],
  ]) {
    assertCleanError(
      () => new s.NormalizedQrOptions(opts),
      TypeError,
      `NormalizedQrOptions ${label}`,
    );
  }
  using validQr = new s.NormalizedQrOptions({
    positionScaleM: 5.0,
    positionToleranceM: 1e-5,
    qrThreshold: 1e-12,
    covarianceThreshold: 1e-12,
    maxEvaluations: 50,
    forceParameterScales: { "srp.cr": 0.5 },
  });
  assert.equal(validQr.positionScaleM, 5.0);
  assert.equal(validQr.positionToleranceM, 1e-5);
  assert.equal(validQr.maxEvaluations, 50);
  assert.deepEqual(validQr.forceParameterScales, { "srp.cr": 0.5 });
});
