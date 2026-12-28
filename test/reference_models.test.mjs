import { test } from "node:test";
import assert from "node:assert/strict";

import * as s from "../pkg-node/sidereon.js";
import { f64Bits, fixture, fixtureJson, hexToF64 } from "./helpers.mjs";

const goldens = fixtureJson("reference_models.json");

const fromHex = (hex) => hexToF64(`0x${hex}`);
const fromHexArray = (arr) => arr.map(fromHex);

function assertBitsEqual(actual, expectedHex, label) {
  const actualHex = f64Bits(actual).toString(16).padStart(16, "0");
  assert.equal(actualHex, expectedHex, label);
}

function assertBitsArrayEqual(actual, expectedHexes, label) {
  assert.equal(actual.length, expectedHexes.length, `${label} length`);
  for (let i = 0; i < expectedHexes.length; i++) {
    assertBitsEqual(actual[i], expectedHexes[i], `${label}[${i}]`);
  }
}

function typed(name, detail) {
  return (error) => {
    assert.equal(error.name, name);
    assert.equal(error.kind, detail.kind);
    assert.deepEqual(error.detail, detail);
    return true;
  };
}

test("RtklibEpoch construction, arithmetic, equality and refusals", () => {
  const fx = goldens.rtklib.epoch;
  using e0 = new s.RtklibEpoch(646_272_000n, 0.25);
  using e0Copy = new s.RtklibEpoch(646_272_000n, 0.25);
  using e1 = e0.checkedAddSeconds(1.875);
  using eCivil = s.RtklibEpoch.fromCivil(2020, 6, 25, 0, 0, 12.5);
  using eCivilDateOnly = s.RtklibEpoch.fromCivil(2020, 6, 25);

  assert.equal(e0.parts()[0], BigInt(fx.e0Parts[0]));
  assertBitsEqual(e0.parts()[1], fx.e0Parts[1], "e0.frac");
  assert.equal(e1.parts()[0], BigInt(fx.e1Parts[0]));
  assertBitsEqual(e1.parts()[1], fx.e1Parts[1], "e1.frac");
  assert.equal(eCivil.parts()[0], BigInt(fx.eCivilParts[0]));
  assertBitsEqual(eCivil.parts()[1], fx.eCivilParts[1], "eCivil.frac");
  assert.equal(eCivilDateOnly.parts()[0], eCivil.parts()[0] - 12n);
  assert.equal(eCivilDateOnly.parts()[1], 0);
  assertBitsEqual(e1.secondsSince(e0), fx.secondsSince, "secondsSince");
  assert.ok(e0.equals(e0Copy));
  assert.ok(!e0.equals(e1));

  // Refusals: fraction outside [0, 1), non-finite, invalid civil date, non-finite add
  const missingFraction = { name: "TypeError", message: "fractionS must be a number" };
  assert.throws(() => new s.RtklibEpoch(0n), missingFraction);
  assert.throws(() => new s.RtklibEpoch(0n, null), missingFraction);
  assert.throws(() => new s.RtklibEpoch(0n, -0.01), RangeError);
  assert.throws(() => new s.RtklibEpoch(0n, 1.0), RangeError);
  assert.throws(() => new s.RtklibEpoch(0n, Number.NaN), RangeError);
  assert.throws(() => s.RtklibEpoch.fromCivil(2020, 13, 1, 0, 0, 0), RangeError);
  assert.throws(() => s.RtklibEpoch.fromCivil(2020, 2, 30, 0, 0, 0), RangeError);
  assert.throws(() => s.RtklibEpoch.fromCivil(2020, 6, 25, 25, 0, 0), RangeError);
  assert.throws(() => e0.checkedAddSeconds(Number.NaN), RangeError);
  assert.throws(() => e0.checkedAddSeconds(Number.POSITIVE_INFINITY), RangeError);
});

test("SP3 RTKLIB interpolation and transmit state match core bits", () => {
  const fx = goldens.rtklib.sp3;
  // The last record of the product is at 01:55.
  using product = s.loadSp3(fixture("sp3/GBM0MGXRAP_20201770000_01D_05M_ORB_120epoch.sp3"));
  using sp3 = product.withExtrapolate(true);
  using epoch = s.RtklibEpoch.fromCivil(2020, 6, 25, 2, 0, 0.25);
  assert.throws(
    () => product.positionRtklib("G01", epoch),
    (error) => error.cause?.kind === "EPOCH_OUT_OF_RANGE",
  );

  using state = sp3.positionRtklib("G01", epoch);
  assertBitsArrayEqual(state.positionM, fx.positionM, "sp3.positionRtklib.positionM");
  assertBitsArrayEqual(state.velocityMS, fx.velocityMS, "sp3.positionRtklib.velocityMS");
  assertBitsEqual(state.clockS, fx.clockS, "sp3.positionRtklib.clockS");

  const tx = sp3.transmitStateRtklib("G01", epoch, 21_500_000.0);
  try {
    assert.equal(tx.transmitEpoch.parts()[0], BigInt(fx.txEpochParts[0]));
    assertBitsEqual(tx.transmitEpoch.parts()[1], fx.txEpochParts[1], "tx.epoch.frac");
    assertBitsArrayEqual(tx.state.positionM, fx.txPositionM, "tx.state.positionM");
    assertBitsEqual(tx.state.clockS, fx.txClockS, "tx.state.clockS");
  } finally {
    tx.transmitEpoch.free();
    tx.state.free();
  }

  assert.throws(
    () => sp3.positionRtklib("G99", epoch),
    (error) => error.cause?.kind === "UNKNOWN_SATELLITE" && error.cause?.satelliteId === "G99",
  );
  assert.throws(
    () => sp3.transmitStateRtklib("G01", epoch, Number.NaN),
    (error) => error instanceof Error,
  );
});

test("RTKLIB SPP solve, fault exclusion, handle reuse and every RtklibSppError variant", () => {
  const fx = goldens.rtklib.spp;
  using nav = s.loadRinexNav(fixture("nav/ESBC00DNK_R_20201770000_01D_MN.rnx"));
  using rxEpoch = new s.RtklibEpoch(BigInt(fx.rxEpochParts[0]), fromHex(fx.rxEpochParts[1]));
  const observations = fx.observations.map(([satelliteId, prHex]) => ({
    satelliteId,
    pseudorangeM: fromHex(prHex),
  }));

  using defaultOpts = s.RtklibSppOptions.default();
  using emptyOpts = new s.RtklibSppOptions();
  assert.equal(emptyOpts.elevationMaskRad, defaultOpts.elevationMaskRad);
  assert.equal(emptyOpts.faultExclusion, s.RtklibFaultExclusion.Off);

  const request = {
    observations,
    initialPositionM: [3_546_000.0, 527_000.0, 5_231_000.0],
    corrections: { ionosphere: true, troposphere: true },
    klobuchar: { alpha: [0, 0, 0, 0], beta: [0, 0, 0, 0] },
    pseudorangeCode: "singleFrequency",
  };

  // Call twice reusing the same options handle (must not consume it)
  for (let call = 0; call < 2; call++) {
    using sol = s.solveRtklib(nav, request, rxEpoch, defaultOpts);
    assertBitsArrayEqual(sol.positionM, fx.nominal.positionM, "spp.positionM");
    assertBitsEqual(sol.gpsClockS, fx.nominal.gpsClockS, "spp.gpsClockS");
    assertBitsArrayEqual(sol.interSystemClockS, fx.nominal.interSystemClockS, "spp.isc");
    assert.equal(sol.iterations, fx.nominal.iterations);
    assertBitsEqual(sol.chiSquare, fx.nominal.chiSquare, "spp.chiSquare");
    assert.deepEqual(sol.usedSatellites, fx.nominal.usedSatellites);
    assertBitsArrayEqual(sol.residualsM, fx.nominal.residualsM, "spp.residualsM");
    assertBitsArrayEqual(sol.variancesM2, fx.nominal.variancesM2, "spp.variancesM2");
    assert.equal(sol.excluded, undefined);
    using dop = sol.dop;
    assertBitsArrayEqual(
      [dop.gdop, dop.pdop, dop.hdop, dop.vdop, dop.tdop],
      fx.nominal.dop,
      "spp.dop",
    );
  }

  // Always fault exclusion drops the 500 m faulted satellite
  const faultedObs = observations.map((obs, idx) =>
    idx === 0 ? { ...obs, pseudorangeM: obs.pseudorangeM + 500.0 } : obs,
  );
  using alwaysOpts = new s.RtklibSppOptions(null, s.RtklibFaultExclusion.Always);
  assert.equal(alwaysOpts.faultExclusion, s.RtklibFaultExclusion.Always);
  using exclSol = s.solveRtklib(nav, { ...request, observations: faultedObs }, rxEpoch, alwaysOpts);
  assertBitsArrayEqual(exclSol.positionM, fx.excludedAlways.positionM, "excl.positionM");
  assertBitsEqual(exclSol.chiSquare, fx.excludedAlways.chiSquare, "excl.chiSquare");
  assert.equal(exclSol.excluded, fx.excludedAlways.excluded);
  assert.deepEqual(exclSol.usedSatellites, fx.excludedAlways.usedSatellites);

  // The corrections are on unless the request states otherwise
  const klobuchar = { alpha: [1e-8, 0, 0, 0], beta: [1e5, 0, 0, 0] };
  const chiSquare = (more) => {
    using sol = s.solveRtklib(nav, { ...request, klobuchar, ...more }, rxEpoch);
    return sol.chiSquare;
  };
  assert.equal(chiSquare({ corrections: undefined }), chiSquare({}));
  assert.notEqual(chiSquare({ corrections: { ionosphere: false } }), chiSquare({}));
  const off = { ionosphere: false };
  assert.doesNotThrow(() =>
    s.solveRtklib(nav, { observations, klobuchar, corrections: off }, rxEpoch).free(),
  );

  // Variant 1: RtklibSppError("invalidInput")
  assert.throws(
    () => s.solveRtklib(nav, { ...request, pseudorangeCode: "ionosphereFree" }, rxEpoch),
    typed("RtklibSppError", { kind: "invalidInput" }),
  );
  assert.throws(
    () => s.solveRtklib(nav, { ...request, initialPositionM: [Number.NaN, 0, 0] }, rxEpoch),
    typed("RtklibSppError", { kind: "invalidInput" }),
  );

  // Variant 2: RtklibSppError("singular")
  assert.throws(
    () => s.solveRtklib(nav, { ...request, observations: observations.slice(0, 2) }, rxEpoch),
    typed("RtklibSppError", { kind: "singular" }),
  );

  // Variant 3: RtklibSppError("gdop")
  const bySat = new Map(observations.map((o) => [o.satelliteId, o]));
  using zeroMaskOpts = new s.RtklibSppOptions(0.0, s.RtklibFaultExclusion.Off);
  assert.throws(
    () =>
      s.solveRtklib(
        nav,
        { ...request, observations: ["G02", "G05", "G09", "G30"].map((id) => bySat.get(id)) },
        rxEpoch,
        zeroMaskOpts,
      ),
    typed("RtklibSppError", { kind: "gdop" }),
  );

  // Variant 4: RtklibSppError("iterationLimit")
  const divergentObs = observations.map((obs, idx) => ({
    satelliteId: obs.satelliteId,
    pseudorangeM: obs.pseudorangeM + (idx % 2 === 0 ? 2.0e6 : -2.0e6),
  }));
  using wideMaskOpts = new s.RtklibSppOptions(-Math.PI, s.RtklibFaultExclusion.Off);
  assert.throws(
    () =>
      s.solveRtklib(
        nav,
        {
          ...request,
          observations: divergentObs,
          corrections: { ionosphere: false, troposphere: false },
        },
        rxEpoch,
        wideMaskOpts,
      ),
    typed("RtklibSppError", { kind: "iterationLimit" }),
  );

  // Unknown keys and invalid enum refusals
  assert.throws(() => s.solveRtklib(nav, { ...request, maxPdop: 10 }, rxEpoch), TypeError);
  assert.throws(
    () => s.solveRtklib(nav, { ...request, corrections: { unknown: true } }, rxEpoch),
    TypeError,
  );
  assert.throws(
    () => s.solveRtklib(nav, { ...request, klobuchar: { extra: [0, 0, 0, 0] } }, rxEpoch),
    TypeError,
  );
  assert.throws(() => new s.RtklibSppOptions(0.1, 99), RangeError);
});

test("RTKLIB azimuth/elevation, DOP and ocean tide loading match core bits", () => {
  const fx = goldens.rtklib;
  const receiver = Float64Array.of(3_546_000.0, 527_000.0, 5_231_000.0);
  const sats = [
    [20_200_000.0, 13_000_000.0, 21_500_000.0],
    [-21_300_000.0, 14_500_000.0, 20_700_000.0],
    [15_200_000.0, -22_000_000.0, 19_500_000.0],
    [-18_200_000.0, -16_000_000.0, 21_000_000.0],
    [22_000_000.0, -12_000_000.0, 20_200_000.0],
    [-12_000_000.0, 23_000_000.0, 18_000_000.0],
  ];
  const flatAzEl = new Float64Array(sats.length * 2);
  sats.forEach((sat, idx) => {
    const satellite = Float64Array.from(sat);
    const pair = s.azimuthElevationRtklib(receiver, satellite);
    assertBitsArrayEqual(pair, fx.azel[idx], `azel[${idx}]`);
    assertBitsArrayEqual(
      s.tryAzimuthElevationRtklib(receiver, satellite),
      fx.azel[idx],
      `checked azel[${idx}]`,
    );
    flatAzEl[idx * 2] = pair[0];
    flatAzEl[idx * 2 + 1] = pair[1];
  });

  using dop0 = s.dopRtklib(flatAzEl, 0.0);
  using checked = s.tryDopRtklib(flatAzEl, 0);
  assertBitsArrayEqual(
    [checked.gdop, checked.pdop, checked.hdop, checked.vdop, checked.tdop],
    fx.dop0,
    "checked DOP",
  );
  assert.throws(() => s.tryDopRtklib(flatAzEl, NaN), RangeError);
  assert.throws(() => s.tryDopRtklib(flatAzEl.slice(0, 6), 0), TypeError);
  assert.throws(() => s.tryDopRtklib(flatAzEl.slice(1), 0), TypeError);
  assert.throws(() => s.tryDopRtklib(new Float64Array(8).fill(1), 0), /singular/);
  assert.throws(
    () => s.tryDopRtklib(Float64Array.of(0, 0.5, 1, 0.5, 2, 0.5, 3, 0.5), 0),
    /singular/,
  );
  using dop10 = s.dopRtklib(flatAzEl, (10.0 * Math.PI) / 180.0);
  assertBitsArrayEqual([dop0.gdop, dop0.pdop, dop0.hdop, dop0.vdop, dop0.tdop], fx.dop0, "dop0");
  assertBitsArrayEqual(
    [dop10.gdop, dop10.pdop, dop10.hdop, dop10.vdop, dop10.tdop],
    fx.dop10,
    "dop10",
  );

  assert.throws(() => s.azimuthElevationRtklib(Float64Array.of(1, 2), receiver), TypeError);
  assert.deepEqual(Array.from(s.azimuthElevationRtklib(receiver, receiver)), [NaN, NaN]);
  assert.throws(() => s.tryAzimuthElevationRtklib(receiver, receiver), {
    name: "RangeError",
    message: "invalid DOP input satellite: coincident with receiver",
  });
  const nonFinite = Float64Array.of(NaN, 0, 0);
  assert.throws(() => s.tryAzimuthElevationRtklib(nonFinite, receiver), {
    name: "RangeError",
    message: "invalid DOP input receiver: not finite",
  });
  assert.throws(() => s.tryAzimuthElevationRtklib(receiver, nonFinite), {
    name: "RangeError",
    message: "invalid DOP input satellite: not finite",
  });
  const short = Float64Array.of(1, 2);
  assert.throws(() => s.tryAzimuthElevationRtklib(short, receiver), {
    name: "TypeError",
    message: "receiver must have length 3, got 2",
  });
  assert.throws(() => s.tryAzimuthElevationRtklib(receiver, short), {
    name: "TypeError",
    message: "satellite must have length 3, got 2",
  });
  assert.throws(() => s.dopRtklib(Float64Array.of(0.1, 0.2, 0.3), 0.0), TypeError);

  const amplitude = Float64Array.from([
    0.00462, 0.00171, 0.00105, 0.00046, 0.00208, 0.00109, 0.00068, 0.00029, 0.00051, 0.00028,
    0.00026, 0.00148, 0.00046, 0.00033, 0.00013, 0.00055, 0.00044, 0.00018, 0.00011, 0.00017,
    0.00009, 0.00008, 0.00112, 0.00039, 0.00024, 0.00011, 0.00035, 0.00022, 0.00011, 0.00006,
    0.0001, 0.00005, 0.00004,
  ]);
  const phase = Float64Array.from([
    -63.7, -33.2, -85.2, -31.1, -67.3, -152.9, -69.5, 160.2, 6.0, 3.1, 1.5, 57.1, 86.2, 34.0, 88.5,
    92.3, 12.1, 89.4, -27.5, -173.4, -176.2, -178.1, 64.2, 95.3, 41.6, 97.2, 54.8, -45.2, 51.3,
    -98.1, 15.2, 9.8, 4.1,
  ]);
  const disp = s.oceanTideLoadingRtklib(receiver, 2024, 6, 15, 12.5, amplitude, phase);
  assertBitsArrayEqual(disp, fx.oceanTideM, "oceanTideLoadingRtklib");
  const args = [receiver, 2024, 6, 15, 12.5, amplitude, phase];
  assertBitsArrayEqual(s.oceanTideLoading(...args), fx.oceanTideM, "HARDISP");
  assertBitsArrayEqual(s.oceanTideLoadingArg2(...args), fx.oceanArg2M, "ARG2");

  // Refusals: wrong array lengths, non-finite inputs (TideError)
  assert.throws(
    () => s.oceanTideLoadingRtklib(Float64Array.of(1, 2), 2024, 6, 15, 12.5, amplitude, phase),
    TypeError,
  );
  assert.throws(
    () => s.oceanTideLoadingRtklib(receiver, 2024, 6, 15, 12.5, new Float64Array(10), phase),
    TypeError,
  );
  assert.throws(
    () =>
      s.oceanTideLoadingRtklib(
        Float64Array.of(Number.NaN, 0, 0),
        2024,
        6,
        15,
        12.5,
        amplitude,
        phase,
      ),
    (error) => error.name === "TideError" && error.detail?.kind === "INVALID_INPUT",
  );
});

test("ARAIM algorithms, detailed fault mode statuses and refusals", () => {
  const fx = goldens.araim;
  assert.equal(s.araimAlgorithmDefault(), s.AraimAlgorithm.Conservative);
  assert.notEqual(s.AraimAlgorithm.Conservative, s.AraimAlgorithm.AddFirstPass);

  const unit = (x, y, z) => {
    const n = Math.sqrt(x * x + y * y + z * z);
    return [x / n, y / n, z / n];
  };
  const rows = [
    { id: "G01", lineOfSight: unit(0.6, 0.3, 0.7), system: "G", elevationRad: 0.7 },
    { id: "G02", lineOfSight: unit(-0.5, 0.5, 0.7), system: "G", elevationRad: 0.65 },
    { id: "G03", lineOfSight: unit(0.2, -0.7, 0.68), system: "G", elevationRad: 0.6 },
    { id: "G04", lineOfSight: unit(-0.6, -0.4, 0.68), system: "G", elevationRad: 0.55 },
    { id: "G05", lineOfSight: unit(0.1, 0.1, 0.99), system: "G", elevationRad: 1.2 },
    { id: "E01", lineOfSight: unit(0.7, -0.2, 0.68), system: "E", elevationRad: 0.72 },
    { id: "E02", lineOfSight: unit(-0.3, 0.7, 0.65), system: "E", elevationRad: 0.62 },
    { id: "E03", lineOfSight: unit(-0.7, -0.1, 0.7), system: "E", elevationRad: 0.68 },
    { id: "E04", lineOfSight: unit(0.2, 0.65, 0.73), system: "E", elevationRad: 0.75 },
    { id: "E05", lineOfSight: unit(-0.1, -0.7, 0.7), system: "E", elevationRad: 0.66 },
  ];
  const geometry = {
    rows,
    receiver: { latRad: 0.85, lonRad: 0.15, heightM: 100.0 },
    clockSystems: ["G", "E"],
  };
  const defaultSat = {
    sigmaUraM: 1.0,
    sigmaUreM: 0.5,
    effectiveSigmaIntM: 1.0,
    effectiveSigmaAccM: 0.5,
    bNomM: 0.75,
    pSat: 1.0e-5,
  };
  const ism = {
    constellations: [
      { system: "G", pConst: 1.0e-4, defaultSat },
      { system: "E", pConst: 1.0e-4, defaultSat },
    ],
    satellites: [],
  };
  const allocation = {
    phmiTotal: 1.0e-7,
    phmiVert: 9.8e-8,
    phmiHor: 2.0e-9,
    pfaVert: 3.9e-6,
    pfaHor: 9.0e-8,
    pThresholdUnmonitored: 8.0e-8,
    maxFaultOrder: 2,
    pEmt: 1.0e-5,
  };

  const faultFreeOnly = { ...allocation, maxFaultOrder: 0 };
  for (const [alg, options, expected] of [
    [s.AraimAlgorithm.Conservative, allocation, fx.conservative],
    [s.AraimAlgorithm.AddFirstPass, allocation, fx.addFirstPass],
    [s.AraimAlgorithm.Conservative, faultFreeOnly, fx.conservativeOrderZero],
    [s.AraimAlgorithm.MaastAutomatic, faultFreeOnly, fx.maastAutomatic],
  ]) {
    const simple = s.araimWithAlgorithm(geometry, ism, options, alg);
    const detailed = s.araimDetailed(geometry, ism, options, alg);
    assert.deepEqual(detailed.result, simple);
    assertBitsEqual(simple.hplM, expected.hplM, `araim(${alg}).hplM`);
    assertBitsEqual(simple.vplM, expected.vplM, `araim(${alg}).vplM`);
    assertBitsEqual(simple.emtM, expected.emtM, `araim(${alg}).emtM`);
    assertBitsEqual(simple.pUnmonitored, expected.pUnmonitored, `araim(${alg}).pUnmonitored`);
    assert.equal(simple.available, expected.available);
    assert.deepEqual(detailed.modeStatuses, expected.modeStatuses);
  }
  const defaultResult = s.araim(geometry, ism, faultFreeOnly);
  assert.deepEqual(
    defaultResult,
    s.araimWithAlgorithm(geometry, ism, faultFreeOnly, s.AraimAlgorithm.Conservative),
  );
  assert.equal(defaultResult.faultModes.length, 1);
  const automatic = s.araimWithAlgorithm(
    geometry,
    ism,
    faultFreeOnly,
    s.AraimAlgorithm.MaastAutomatic,
  );
  assert.ok(automatic.faultModes.length > defaultResult.faultModes.length);

  // 5-satellite geometry produces Unmonitorable dual-fault modes
  const smallDetailed = s.araimDetailed(
    { rows: rows.slice(0, 5), receiver: geometry.receiver, clockSystems: ["G"] },
    { constellations: [ism.constellations[0]], satellites: [] },
    {
      phmiTotal: 1.0e-4,
      phmiVert: 9.0e-5,
      phmiHor: 1.0e-5,
      pfaVert: 3.9e-6,
      pfaHor: 9.0e-8,
      pThresholdUnmonitored: 1.0e-12,
      maxFaultOrder: 2,
      pEmt: 1.0e-5,
    },
    s.AraimAlgorithm.Conservative,
  );
  assert.deepEqual(smallDetailed.modeStatuses, fx.smallStatuses);
  assert.ok(smallDetailed.modeStatuses.includes(s.FaultModeStatus.Monitored));
  assert.ok(smallDetailed.modeStatuses.includes(s.FaultModeStatus.Unmonitorable));

  // Refusals: invalid algorithm enum & insufficient geometry
  assert.throws(() => s.araimWithAlgorithm(geometry, ism, allocation, 99), RangeError);
  assert.throws(() => s.araimDetailed(geometry, ism, allocation, 99), RangeError);
  assert.throws(
    () =>
      s.araimWithAlgorithm(
        { rows: rows.slice(0, 2), receiver: geometry.receiver, clockSystems: ["G"] },
        ism,
        allocation,
        s.AraimAlgorithm.Conservative,
      ),
    (error) => error.detail?.kind === "insufficientGeometry",
  );
});

test("chi-square accurate and Cephes quantiles match core bits and validate inputs", () => {
  const fx = goldens.chi2;
  assertBitsEqual(s.chi2InvAccurate(0.95, 4), fx.invAcc095_4, "invAcc095_4");
  assertBitsEqual(s.chi2IsfAccurate(0.05, 4), fx.isfAcc005_4, "isfAcc005_4");
  assertBitsEqual(s.chi2InvCephes(0.95, 4), fx.invCeph095_4, "invCeph095_4");
  assertBitsEqual(s.chi2IsfCephes(0.05, 4), fx.isfCeph005_4, "isfCeph005_4");
  assertBitsEqual(s.chi2IsfAccurate(1.0e-300, 5), fx.isfAccTail, "isfAccTail");
  assertBitsEqual(s.chi2IsfCephes(1.0e-300, 5), fx.isfCephTail, "isfCephTail");
  assertBitsEqual(s.chi2InvAccurate(1.0e-300, 5), fx.invAccTail, "invAccTail");
  assertBitsEqual(s.chi2InvCephes(1.0e-300, 5), fx.invCephTail, "invCephTail");
  assert.notEqual(s.chi2IsfAccurate(1.0e-300, 5), s.chi2IsfCephes(1.0e-300, 5));

  // Boundary p=0 / q=1 returns 0
  assert.equal(s.chi2InvAccurate(0, 3), 0);
  assert.equal(s.chi2InvCephes(0, 3), 0);
  assert.equal(s.chi2IsfAccurate(1, 3), 0);
  assert.equal(s.chi2IsfCephes(1, 3), 0);

  for (const fn of [s.chi2InvAccurate, s.chi2InvCephes]) {
    assert.throws(
      () => fn(-0.1, 3),
      (error) => error.detail?.kind === "INVALID_PROBABILITY",
    );
    assert.throws(
      () => fn(1.0, 3),
      (error) => error.detail?.kind === "INVALID_PROBABILITY",
    );
    assert.throws(
      () => fn(0.5, 0),
      (error) => error.detail?.kind === "INVALID_DOF",
    );
  }
  for (const fn of [s.chi2IsfAccurate, s.chi2IsfCephes]) {
    assert.throws(
      () => fn(0.0, 3),
      (error) => error.detail?.kind === "INVALID_PROBABILITY",
    );
    assert.throws(
      () => fn(1.1, 3),
      (error) => error.detail?.kind === "INVALID_PROBABILITY",
    );
    assert.throws(
      () => fn(0.5, 0),
      (error) => error.detail?.kind === "INVALID_DOF",
    );
  }
});

test("GNSS turn timing, Galileo IOV yaw rate, Orekit provider caching and refusals", () => {
  const fx = goldens.attitude;
  assert.equal(s.turnTimingDefault(), s.TurnTiming.Geometric);
  assert.notEqual(s.TurnTiming.Geometric, s.TurnTiming.OrekitSingleEpoch);

  using gravity = s.ZonalHarmonics.earth();
  using mean = new s.CircularElements(26560.0, 0.0, 0.0, 0.409, 0.0, 4.9);
  using turnOrbit = s.EcksteinHechlerPropagator.fromMeanElementsWithTerms(
    0.0,
    mean,
    gravity,
    s.EcksteinHechlerTerms.Orekit,
  );
  using traj = s.OrbitAttitudeTrajectory.fromEcksteinHechler(turnOrbit);
  using gpsIirBlock = s.GnssBlock.GPS_IIR();
  using gpsIir = s.GnssAttitudeLaw.forBlock(gpsIirBlock);
  using galRate = s.GnssAttitudeLaw.galileoIovYawRate(0.002);

  const checkEval = (actual, expected, label) => {
    assert.equal(actual.mode, expected.mode, `${label}.mode`);
    assertBitsEqual(actual.yawRad, expected.yawRad, `${label}.yawRad`);
    if (expected.nominalYawRad === null) {
      assert.equal(actual.nominalYawRad, undefined, `${label}.nominalYawRad`);
    } else {
      assertBitsEqual(actual.nominalYawRad, expected.nominalYawRad, `${label}.nominalYawRad`);
    }
    assertBitsEqual(actual.betaRad, expected.betaRad, `${label}.betaRad`);
    if (expected.orbitAngleRad === null) {
      assert.equal(actual.orbitAngleRad, undefined, `${label}.orbitAngleRad`);
    } else {
      assertBitsEqual(actual.orbitAngleRad, expected.orbitAngleRad, `${label}.orbitAngleRad`);
    }
    assertBitsArrayEqual(actual.bodyX, expected.bodyX, `${label}.bodyX`);
    assertBitsArrayEqual(actual.bodyY, expected.bodyY, `${label}.bodyY`);
    assertBitsArrayEqual(actual.bodyZ, expected.bodyZ, `${label}.bodyZ`);
    using dyb = actual.dyb;
    if (expected.dyb === null) {
      assert.equal(dyb, undefined, `${label}.dyb`);
    } else {
      assertBitsArrayEqual(dyb.d, expected.dyb.d, `${label}.dyb.d`);
      assertBitsArrayEqual(dyb.y, expected.dyb.y, `${label}.dyb.y`);
      assertBitsArrayEqual(dyb.b, expected.dyb.b, `${label}.dyb.b`);
    }
  };

  using geo = s.gnssAttitudeWithTurnTiming(gpsIir, traj, 0.0, s.TurnTiming.Geometric);
  using geoCopy = s.gnssAttitudeWithTurnTiming(gpsIir, traj, 0.0, s.TurnTiming.Geometric);
  using single = s.gnssAttitudeWithTurnTiming(gpsIir, traj, 0.0, s.TurnTiming.OrekitSingleEpoch);
  using galEval = s.gnssAttitudeWithTurnTiming(galRate, traj, 0.0, s.TurnTiming.OrekitSingleEpoch);

  checkEval(geo, fx.geometric, "geometric");
  checkEval(single, fx.orekitSingle, "orekitSingle");
  checkEval(galEval, fx.galileoIovYawRate, "galileoIovYawRate");
  assert.ok(geo.equals(geoCopy));
  assert.ok(!geo.equals(galEval));

  // Stateful OrekitGnssAttitudeProvider caches turn spans across sequential calls
  using provider = new s.OrekitGnssAttitudeProvider(gpsIir);
  const seqEpochs = fromHexArray(fx.seqEpochs);
  seqEpochs.forEach((t, idx) => {
    using reusedEval = provider.attitude(traj, t);
    using singleEval = s.gnssAttitudeWithTurnTiming(
      gpsIir,
      traj,
      t,
      s.TurnTiming.OrekitSingleEpoch,
    );
    checkEval(reusedEval, fx.seqReused[idx], `seqReused[${idx}]`);
    checkEval(singleEval, fx.seqSingle[idx], `seqSingle[${idx}]`);
  });

  // Collinear Sun/satellite case: nominalYawRad and dyb are undefined under OrbitNormal,
  // and yaw-steering throws GnssAttitudeError("degenerateGeometry")
  const r0 = Float64Array.from(fromHexArray(fx.radialSunR0Km));
  const v0 = Float64Array.from(fromHexArray(fx.radialSunV0KmS));
  using initRadial = new s.CartesianState(0.0, r0, v0);
  using propRadial = new s.StatePropagator(initRadial, {
    forceModel: "two_body",
    integratorOptions: { method: s.IntegrationMethod.DormandPrince54 },
  });
  using propResult = propRadial.propagateTo(300.0, { denseOutput: true });
  using denseRadial = propResult.dense;
  using radialTraj = s.OrbitAttitudeTrajectory.fromDenseOutput(denseRadial);
  using orbitNormal = s.GnssAttitudeLaw.orbitNormal();
  using radialEval = s.gnssAttitudeWithTurnTiming(
    orbitNormal,
    radialTraj,
    0.0,
    s.TurnTiming.OrekitSingleEpoch,
  );
  checkEval(radialEval, fx.radialSunEval, "radialSunEval");
  assert.equal(radialEval.nominalYawRad, undefined);
  assert.equal(radialEval.dyb, undefined);

  // Geometric turn search walks past dense output start -> trajectoryUnavailable;
  // Yaw-steering law at collinear Sun/satellite -> degenerateGeometry.
  assert.throws(
    () => s.gnssAttitudeWithTurnTiming(gpsIir, radialTraj, 0.0, s.TurnTiming.Geometric),
    (error) => error.name === "GnssAttitudeError" && error.kind === "trajectoryUnavailable",
  );
  assert.throws(
    () => s.gnssAttitudeWithTurnTiming(gpsIir, radialTraj, 0.0, s.TurnTiming.OrekitSingleEpoch),
    typed("GnssAttitudeError", { kind: "degenerateGeometry", tS: 0 }),
  );
  using radialProvider = new s.OrekitGnssAttitudeProvider(gpsIir);
  assert.throws(
    () => radialProvider.attitude(radialTraj, 0.0),
    typed("GnssAttitudeError", { kind: "degenerateGeometry", tS: 0 }),
  );

  // Refusals: invalid yaw rate at evaluation time and invalid TurnTiming enum
  using badGalRate = s.GnssAttitudeLaw.galileoIovYawRate(0);
  assert.throws(
    () => s.gnssAttitudeWithTurnTiming(badGalRate, traj, 0.0, s.TurnTiming.OrekitSingleEpoch),
    (error) => error.name === "GnssAttitudeError" && error.kind === "invalidParameter",
  );
  assert.throws(() => s.gnssAttitudeWithTurnTiming(gpsIir, traj, 0.0, 99), RangeError);
});

test("Orekit eclipse lighting ratios and SRP spacecraft constructor match core bits", () => {
  const fx = goldens.eclipseSrp;
  const sun = Float64Array.of(149_597_870_700.0, 0.0, 0.0);
  const satUmbra = Float64Array.of(-7_000_000.0, 0.0, 0.0);
  const satPenumbra = Float64Array.of(-10_000_000.0, 6_410_000.0, 0.0);
  const satSunlit = Float64Array.of(7_000_000.0, 0.0, 0.0);
  const moonEclipse = Float64Array.of(384_400_000.0, 0.0, 0.0);
  const satLunar = Float64Array.of(380_000_000.0, 1_500_000.0, 0.0);
  const moonOverlap = Float64Array.of(-7_000_000.0 + 384_400_000.0, 6_410_000.0, 0.0);

  assertBitsEqual(
    s.orekitEarthLightingRatioM(satUmbra, sun, s.EarthShadowModel.Spherical),
    fx.earthUmbraSph,
    "earthUmbraSph",
  );
  assertBitsEqual(
    s.orekitEarthLightingRatioM(satPenumbra, sun, s.EarthShadowModel.Wgs84Oblate),
    fx.earthPenumbraWgs84,
    "earthPenumbraWgs84",
  );
  assertBitsEqual(
    s.orekitEarthLightingRatioM(satSunlit, sun, s.EarthShadowModel.Spherical),
    fx.earthSunlitSph,
    "earthSunlitSph",
  );
  assertBitsEqual(
    s.orekitMoonLightingRatioM(satLunar, sun, moonEclipse),
    fx.moonPartial,
    "moonPartial",
  );
  assertBitsEqual(
    s.orekitEarthMoonLightingRatioM(satPenumbra, sun, moonOverlap, s.EarthShadowModel.Wgs84Oblate),
    fx.earthMoonLighting,
    "earthMoonLighting",
  );
  assertBitsEqual(
    s.orekitEarthMoonShadowFractionM(satPenumbra, sun, moonOverlap, s.EarthShadowModel.Wgs84Oblate),
    fx.earthMoonShadow,
    "earthMoonShadow",
  );

  using srpMoon = s.SolarRadiationPressure.withPressureAndSpacecraft(
    1.25,
    15.0,
    1200.0,
    4.56e-6,
    149_597_870_700.0,
  );
  using srpNoMoon = srpMoon.withMoonEclipse(false);
  assertBitsArrayEqual(
    srpMoon.accelerationWithOrekitEclipseM(satPenumbra, sun, moonOverlap),
    fx.srpAccMoon,
    "srpAccMoon",
  );
  assertBitsArrayEqual(
    srpNoMoon.accelerationWithOrekitEclipseM(satPenumbra, sun, moonOverlap),
    fx.srpAccNoMoon,
    "srpAccNoMoon",
  );

  // Refusals: EclipseError, invalid shadow model, invalid spacecraft parameters
  assert.throws(
    () =>
      s.orekitEarthLightingRatioM(
        Float64Array.of(Number.NaN, 0, 0),
        sun,
        s.EarthShadowModel.Spherical,
      ),
    (error) => error.name === "EclipseError" && error.kind === "invalidInput",
  );
  assert.throws(() => s.orekitEarthLightingRatioM(satUmbra, sun, 99), RangeError);
  assert.throws(
    () => s.orekitMoonLightingRatioM(Float64Array.of(Number.NaN, 0, 0), sun, moonEclipse),
    (error) => error.name === "EclipseError" && error.kind === "invalidInput",
  );
  assert.throws(
    () => s.SolarRadiationPressure.withPressureAndSpacecraft(1.25, 15.0, 0.0, 4.56e-6, 1.49e11),
    (error) =>
      error.detail?.family === "propagation" && error.detail?.cause?.kind === "invalidInput",
  );
});

test("frames transforms, Iau2006Rotation, itrfToGcrfPositionM and refusals", () => {
  const fx = goldens.frames;
  using instant = s.Instant.fromUtc(2020, 6, 24, 12, 0, 0.0);
  const vec = Float64Array.of(7000.0, -1200.0, 3400.0);
  const toMod = s.gcrsToMeanOfDateVector(vec, instant);
  const backGcrs = s.meanOfDateToGcrsVector(toMod, instant);
  assertBitsArrayEqual(toMod, fx.gcrsToMod, "gcrsToMod");
  assertBitsArrayEqual(backGcrs, fx.modToGcrs, "modToGcrs");

  const topo = s.itrsToTopocentricSkyfield(
    Float64Array.of(4200.0, 1200.0, 5100.0),
    51.4769,
    -0.0005,
    0.05,
  );
  assertBitsArrayEqual(topo, fx.topocentricSkyfield, "topocentricSkyfield");
  assert.throws(
    () => s.itrsToTopocentricSkyfield(Float64Array.of(4200.0, 1200.0, 5100.0), 51.4769, -0.0005),
    { name: "TypeError", message: "altitudeKm is required" },
  );

  using rotNew = new s.Iau2006Rotation(
    Float64Array.of(2_459_024.5, 0.5),
    Float64Array.of(2_459_024.5, 0.499_998),
    Float64Array.of(1.0e-6, 1.5e-6),
  );
  assertBitsArrayEqual(rotNew.gcrsToCirsMatrix(), fx.iauNew.gcrsToCirs, "iauNew.gcrsToCirs");
  assertBitsArrayEqual(rotNew.cirsToItrsMatrix(), fx.iauNew.cirsToItrs, "iauNew.cirsToItrs");
  assertBitsArrayEqual(rotNew.toItrs(vec), fx.iauNew.toItrs, "iauNew.toItrs");
  assertBitsArrayEqual(rotNew.toGcrs(vec), fx.iauNew.toGcrs, "iauNew.toGcrs");

  using before = new s.Iers2010EopSample(59_024, 0.12, 0.34, -0.21, 0.0005, 0.0, 0.0);
  using after = new s.Iers2010EopSample(59_025, 0.13, 0.35, -0.211, 0.0005, 0.0, 0.0);
  using rotUtc = s.Iau2006Rotation.fromUtc(Float64Array.of(2_459_024.5, 0.5), before, after);
  using rotUpper = s.Iau2006Rotation.fromUtc(Float64Array.of(2_459_025.5, 0.0), before, after);
  assertBitsArrayEqual(rotUtc.toItrs(vec), fx.iauUtcToItrs, "iauUtcToItrs");
  assertBitsArrayEqual(rotUpper.toGcrs(vec), fx.iauUpperToGcrs, "iauUpperToGcrs");

  using pre72Lo = new s.Iers2010EopSample(38_761, 0.05, 0.15, 0.01, 0.0, 0.0, 0.0);
  using pre72Hi = new s.Iers2010EopSample(38_762, 0.06, 0.16, 0.008, 0.0, 0.0, 0.0);
  using rotPre72 = s.Iau2006Rotation.fromUtc(Float64Array.of(2_438_761.5, 0.25), pre72Lo, pre72Hi);
  assertBitsArrayEqual(rotPre72.toItrs(vec), fx.iauPre72ToItrs, "iauPre72ToItrs");

  using eop = new s.Iers2010EarthOrientationProvider([
    new s.Iers2010EopSample(59_024, 0.12, 0.34, -0.21, 0.0005, 0.0, 0.0),
    new s.Iers2010EopSample(59_025, 0.13, 0.35, -0.211, 0.0005, 0.0, 0.0),
  ]);
  using orient = eop.orientationAtUtcMjd(59_024, 43_200.0);
  const gcrfPos = orient.itrfToGcrfPositionM(Float64Array.of(4_500_000.0, 500_000.0, 4_500_000.0));
  assertBitsArrayEqual(gcrfPos, fx.itrfToGcrfPositionM, "itrfToGcrfPositionM");

  // Refusals: FrameTransformError & length checks
  assert.throws(
    () =>
      new s.Iau2006Rotation(
        Float64Array.of(Number.NaN, 0),
        Float64Array.of(2_459_024.5, 0.5),
        Float64Array.of(0, 0),
      ),
    (error) =>
      error.detail?.family === "frameTransform" && error.detail?.cause?.kind === "invalidInput",
  );
  assert.throws(
    () => s.Iau2006Rotation.fromUtc(Float64Array.of(2_459_026.5, 0.5), before, after),
    (error) =>
      error.detail?.family === "frameTransform" && error.detail?.cause?.kind === "invalidInput",
  );
  assert.throws(
    () => orient.itrfToGcrfPositionM(Float64Array.of(Number.NaN, 0, 0)),
    (error) =>
      error.detail?.family === "frameTransform" && error.detail?.cause?.kind === "invalidInput",
  );
  assert.throws(
    () => s.gcrsToMeanOfDateVector(Float64Array.of(Number.NaN, 0, 0), instant),
    (error) => error.detail?.family === "frameTransform",
  );
  assert.throws(
    () => s.itrsToTopocentricSkyfield(Float64Array.of(1, 2, 3), 95.0, 0.0, 0.0),
    (error) => error.detail?.family === "frameTransform",
  );
});

test("Brouwer-Lyddane Orekit terms, gravity SI perturbation and TNW projection", () => {
  const fx = goldens.analyticGravityScoring;
  using gravity = s.ZonalHarmonics.earth();
  using meanKep = new s.KeplerianElements(7000.0, 0.03, 0.7, 0.2, 0.3, 0.4);
  using blDefaults = s.MeanConversionOptions.BROUWER_LYDDANE_DEFAULT();
  using propFromMean = s.BrouwerLyddanePropagator.fromMeanElementsWithOrekitTerms(
    0.0,
    meanKep,
    gravity,
    1e-17,
  );
  using s0 = propFromMean.propagate(0.0);
  using s600 = propFromMean.propagate(600.0);
  assertBitsArrayEqual(s0.positionKm, fx.blOrekit.s0[0], "blOrekit.s0.pos");
  assertBitsArrayEqual(s0.velocityKmS, fx.blOrekit.s0[1], "blOrekit.s0.vel");
  assertBitsArrayEqual(s600.positionKm, fx.blOrekit.s600[0], "blOrekit.s600.pos");
  assertBitsArrayEqual(s600.velocityKmS, fx.blOrekit.s600[1], "blOrekit.s600.vel");

  using propFromState = s.BrouwerLyddanePropagator.newWithOrekitTerms(
    s0,
    gravity,
    1e-17,
    blDefaults,
  );
  using fromStateMean = propFromState.meanElements();
  const kepVals = (k) => [k.aKm, k.e, k.iRad, k.argPerigeeRad, k.raanRad, k.meanAnomalyRad];
  assertBitsArrayEqual(kepVals(fromStateMean), fx.blOrekit.fromStateMean, "blOrekit.fromStateMean");

  using meanConv = s.brouwerLyddaneMeanElementsWithOrekitTerms(s0, gravity, blDefaults);
  assert.equal(meanConv.iterations, fx.blOrekit.meanIterations);
  using meanConvEl = meanConv.elements;
  assertBitsArrayEqual(kepVals(meanConvEl), fx.blOrekit.meanElements, "blOrekit.meanElements");

  using oscConv = s.brouwerLyddaneOsculatingElementsWithOrekitTerms(meanKep, gravity);
  assertBitsArrayEqual(kepVals(oscConv), fx.blOrekit.oscElements, "blOrekit.oscElements");

  // AnalyticPropagationError variants on Orekit-terms Brouwer-Lyddane
  using hyperbolic = new s.KeplerianElements(7000.0, 1.0, 0.7, 0.2, 0.3, 0.4);
  assert.throws(
    () => s.BrouwerLyddanePropagator.fromMeanElementsWithOrekitTerms(0.0, hyperbolic, gravity, 0),
    typed("AnalyticPropagationError", { kind: "notElliptic", field: "mean elements" }),
  );
  using badM2 = new s.KeplerianElements(7000.0, 0.01, 0.7, 0.2, 0.3, 0.4);
  assert.throws(
    () =>
      s.BrouwerLyddanePropagator.fromMeanElementsWithOrekitTerms(0.0, badM2, gravity, Number.NaN),
    (error) => error.name === "AnalyticPropagationError" && error.kind === "nonFinite",
  );
  using zeroIter = new s.MeanConversionOptions(1e-13, 0);
  assert.throws(
    () => s.brouwerLyddaneMeanElementsWithOrekitTerms(s0, gravity, zeroIter),
    (error) => error.name === "AnalyticPropagationError",
  );
  assert.throws(
    () => s.brouwerLyddaneOsculatingElementsWithOrekitTerms(hyperbolic, gravity),
    typed("AnalyticPropagationError", { kind: "notElliptic", field: "mean elements" }),
  );
  using nanState = new s.CartesianState(
    0.0,
    Float64Array.of(Number.NaN, 0, 0),
    Float64Array.of(0, 7, 0),
  );
  assert.throws(
    () => s.brouwerLyddaneMeanElementsWithOrekitTerms(nanState, gravity, blDefaults),
    (error) => error.name === "AnalyticPropagationError" && error.kind === "nonFinite",
  );

  // SphericalHarmonicGravity.bodyFixedPerturbationAtSi
  const gfc = [
    "begin_of_head ================================================",
    "product_type               gravity_field",
    "modelname                  TEST_SI",
    "earth_gravity_constant     3.9860044150e+14",
    "radius                     6.3781363000e+06",
    "max_degree                 2",
    "errors                     no",
    "norm                       fully_normalized",
    "tide_system                tide_free",
    "end_of_head ==================================================",
    "gfc 0 0 1.0 0.0",
    "gfc 1 0 0.0 0.0",
    "gfc 1 1 0.0 0.0",
    "gfc 2 0 -4.84165371736e-04 0.0",
    "gfc 2 1 0.0 0.0",
    "gfc 2 2 2.43914352398e-06 -1.40016683654e-06",
    "",
  ].join("\n");
  using field = s.IcgemGravityField.parse(gfc);
  using shg = field.gravity(2, 2);
  const pert = shg.bodyFixedPerturbationAtSi(
    Float64Array.of(6_800_000.0, 1_200_000.0, 2_100_000.0),
    0.0,
  );
  assertBitsEqual(pert.potentialM2S2, fx.gravitySi.potential, "gravitySi.potential");
  assertBitsArrayEqual(pert.accelerationMS2, fx.gravitySi.acceleration, "gravitySi.acceleration");
  assert.throws(
    () => shg.bodyFixedPerturbationAtSi(Float64Array.of(0, 0, 0), 0.0),
    (error) => error.detail?.family === "propagation",
  );

  // tnwComponents
  const tnw = s.tnwComponents(
    Float64Array.of(1.5, -2.25, 0.75),
    Float64Array.of(15_000_000.0, 20_000_000.0, 5_000_000.0),
    Float64Array.of(-2_200.0, 1_900.0, 2_400.0),
  );
  assertBitsArrayEqual(tnw, fx.tnw, "tnw");
  assert.throws(
    () =>
      s.tnwComponents(Float64Array.of(1, 0, 0), Float64Array.of(1, 0, 0), Float64Array.of(2, 0, 0)),
    (error) => error.name === "OrbitScoreError" && error.kind === "invalidInput",
  );
});

test("Hermite scoring uses supplied Earth orientation and reproduces the zero-EOP default", () => {
  const fx = goldens.analyticGravityScoring;
  using reference = s.loadSp3(fixture("sp3/GBM0MGXRAP_20201770000_01D_05M_ORB_120epoch.sp3"));
  const epochSeconds = reference.epochsJ2000Seconds();
  const originNanos = BigInt(Math.round(epochSeconds[0])) * 1_000_000_000n;
  using origin = s.ClockInstant.fromNanos(s.TimeScale.Gpst, originNanos);
  const trajSamples = [];
  for (let i = 0; i < 12; i++) {
    using st = reference.state("G01", i);
    const pos = st.positionM;
    const epNanos = BigInt(Math.round(epochSeconds[i])) * 1_000_000_000n;
    using ep = s.ClockInstant.fromNanos(s.TimeScale.Gpst, epNanos);
    trajSamples.push(
      new s.TrajectorySample(
        "G01",
        ep,
        Float64Array.of(pos[0] + 1.0, pos[1] - 0.5, pos[2] + 0.25),
        st.clockS,
      ),
    );
  }
  using trajectory = new s.OrbitTrajectory(reference.header.coordinateSystem, origin, trajSamples);

  using eop = new s.Iers2010EarthOrientationProvider([
    new s.Iers2010EopSample(59_024, 0.12, 0.38, -0.24, 0.0004, 0.0003, -0.00015),
    new s.Iers2010EopSample(59_026, 0.13, 0.37, -0.241, 0.0006, 0.00032, -0.00012),
  ]);
  using optsInertial = new s.OrbitScoreOptions(Float64Array.of(-1.0, 9000.0));

  // Call twice reusing eop to verify non-consumption
  for (let call = 0; call < 2; call++) {
    using report = s.scoreOrbitWithEarthOrientation(
      trajectory,
      reference,
      ["G01"],
      optsInertial,
      eop,
    );
    const bin = report.perSatellite[0].bins[0];
    assertBitsEqual(bin.radial.rmsM, fx.hermiteInertialBin.radialRms, "hermiteInertial.radial");
    assertBitsEqual(
      bin.transverse.rmsM,
      fx.hermiteInertialBin.transverseRms,
      "hermiteInertial.transverse",
    );
    assertBitsEqual(bin.normal.rmsM, fx.hermiteInertialBin.normalRms, "hermiteInertial.normal");
    assertBitsEqual(bin.orbit3d.rmsM, fx.hermiteInertialBin.rms3d, "hermiteInertial.rms3d");
  }

  using legacyReport = s.scoreOrbitWithHermiteReference(
    trajectory,
    reference,
    ["G01"],
    optsInertial,
    eop,
  );
  using fullReport = s.scoreOrbitWithEarthOrientation(
    trajectory,
    reference,
    ["G01"],
    optsInertial,
    eop,
  );
  assert.ok(legacyReport.equals(fullReport));

  using zeroStrict = new s.Iers2010EarthOrientationProvider([]);
  using zeroEop = zeroStrict.withValidity("permissive");
  using orbitSource = trajectory.asOrbitSource();
  using defaultReport = s.scoreOrbit(orbitSource, reference, ["G01"], optsInertial);
  using zeroReport = s.scoreOrbitWithEarthOrientation(
    orbitSource,
    reference,
    ["G01"],
    optsInertial,
    zeroEop,
  );
  assert.ok(zeroReport.equals(defaultReport));
  for (const scope of ["perSatellite", "perSystem"]) {
    using expectedGroup = defaultReport[scope][0];
    using actualGroup = zeroReport[scope][0];
    using expectedBin = expectedGroup.bins[0];
    using actualBin = actualGroup.bins[0];
    for (const component of [
      "radial",
      "transverse",
      "normal",
      "orbit3d",
      "sisreOrbit",
      "clock",
      "sisre",
    ]) {
      using expected = expectedBin[component];
      using actual = actualBin[component];
      assert.equal(actual === undefined, expected === undefined, component);
      if (expected === undefined) continue;
      for (const statistic of ["rmsM", "meanM", "maxAbsM"]) {
        assert.equal(
          f64Bits(actual[statistic]),
          f64Bits(expected[statistic]),
          `${scope}.${component}.${statistic}`,
        );
      }
    }
  }

  using optsEf = new s.OrbitScoreOptions(Float64Array.of(-1.0, 9000.0));
  optsEf.setTriad(s.TriadVelocity.EarthFixed);
  using reportEf = s.scoreOrbitWithHermiteReference(trajectory, reference, ["G01"], optsEf, null);
  const binEf = reportEf.perSatellite[0].bins[0];
  assertBitsEqual(binEf.radial.rmsM, fx.hermiteEfBin.radialRms, "hermiteEf.radial");
  assertBitsEqual(binEf.transverse.rmsM, fx.hermiteEfBin.transverseRms, "hermiteEf.transverse");
  assertBitsEqual(binEf.normal.rmsM, fx.hermiteEfBin.normalRms, "hermiteEf.normal");

  using defaultEf = s.scoreOrbit(trajectory, reference, ["G01"], optsEf);
  using providerEf = s.scoreOrbitWithEarthOrientation(trajectory, reference, ["G01"], optsEf, eop);
  assert.ok(providerEf.equals(defaultEf));

  using outEop = new s.Iers2010EarthOrientationProvider([
    new s.Iers2010EopSample(50_000, 0, 0, 0, 0, 0, 0),
    new s.Iers2010EopSample(50_001, 0, 0, 0, 0, 0, 0),
  ]);
  assert.throws(
    () => s.scoreOrbitWithEarthOrientation(trajectory, reference, ["G01"], optsInertial, outEop),
    typed("OrbitScoreError", {
      kind: "earthOrientation",
      error: { kind: "ut1OutsideCoverage", reason: "afterCoverage" },
    }),
  );
  assert.throws(
    () => s.scoreOrbitWithHermiteReference(trajectory, reference, ["G01"], optsInertial, null),
    typed("OrbitScoreError", {
      kind: "invalidInput",
      field: "orientation_at",
      reason: "required for an inertial frame",
    }),
  );
});

test("Orbit parameter integrator selection, normalized QR options and formal covariance", () => {
  const fx = goldens.fitsAndReducedOrbit;

  // IntegrationMethod.DormandPrince853 via IntegratorOptions.method
  using initial = new s.CartesianState(
    0.0,
    Float64Array.of(7000.0, 0.0, 0.0),
    Float64Array.of(0.0, 7.5, 0.5),
  );
  using prop = new s.StatePropagator(initial, {
    forceModel: "two_body",
    integrator: "dp54",
    integratorOptions: { method: s.IntegrationMethod.DormandPrince853 },
  });
  using propRes = prop.propagateTo(300.0);
  using finalState = propRes.finalState;
  assertBitsArrayEqual(finalState.positionKm, fx.dp853State[0], "dp853.pos");
  assertBitsArrayEqual(finalState.velocityKmS, fx.dp853State[1], "dp853.vel");
  const selector = { integrationSelector: s.IntegrationSelector.Automatic };
  for (const options of [
    {},
    { integratorOptions: {} },
    { integratorOptions: selector },
    { integrator: "dp54", integratorOptions: selector },
  ]) {
    using automatic = new s.StatePropagator(initial, { forceModel: "two_body", ...options });
    using result = automatic.propagateTo(300);
    using state = result.finalState;
    assertBitsArrayEqual(state.positionKm, fx.dp853State[0], "automatic position");
    assertBitsArrayEqual(state.velocityKmS, fx.dp853State[1], "automatic velocity");
  }

  // "dp54" is Dormand-Prince 5(4) in every function that takes the label.
  const dp54 = { integratorOptions: { method: s.IntegrationMethod.DormandPrince54 } };
  const states = [{ integrator: "dp54" }, dp54].map((options) => {
    using named = new s.StatePropagator(initial, { forceModel: "two_body", ...options });
    using result = named.propagateTo(300);
    using state = result.finalState;
    return [...state.positionKm, ...state.velocityKmS];
  });
  assert.deepEqual(states[0], states[1]);
  assert.notDeepEqual(states[0].slice(0, 3), Array.from(finalState.positionKm));
  const sampled = { epochS: 0, positionKm: [7000, 0, 0], velocityKmS: [0, 7.5, 0.5] };
  const ephemerides = [{ integrator: "dp54" }, dp54.integratorOptions, {}, selector].map(
    (options) => {
      using arc = s.propagateState({ ...sampled, timesS: [300], ...options });
      return Array.from(arc.positionKm);
    },
  );
  assert.deepEqual(ephemerides[0], states[0].slice(0, 3));
  assert.deepEqual(ephemerides[1], ephemerides[0]);
  assertBitsArrayEqual(ephemerides[2], fx.dp853State[0], "propagateState default");
  assertBitsArrayEqual(ephemerides[3], fx.dp853State[0], "propagateState automatic");

  // NormalizedQrOptions & OrbitParameterEstimator equality, getters, handle reuse
  using qrDef = s.NormalizedQrOptions.default();
  using qrEmpty = new s.NormalizedQrOptions();
  assert.ok(qrDef.equals(qrEmpty));
  using qrCustom = new s.NormalizedQrOptions({
    positionToleranceM: 1.0e-6,
    forceParameterScales: { "srp.cr": 0.5 },
  });
  assert.ok(!qrDef.equals(qrCustom));
  assert.equal(qrCustom.positionToleranceM, 1.0e-6);
  assert.deepEqual(qrCustom.forceParameterScales, { "srp.cr": 0.5 });

  using estDef = s.OrbitParameterEstimator.default();
  using estCol = s.OrbitParameterEstimator.columnScaled();
  using estQrDef = s.OrbitParameterEstimator.normalizedQr();
  using estQrCustom = s.OrbitParameterEstimator.normalizedQr(qrCustom);
  assert.ok(estDef.equals(estQrDef));
  assert.ok(!estDef.equals(estCol));
  assert.equal(estCol.kind, "columnScaled");
  assert.equal(estCol.normalizedQrOptions, undefined);
  assert.equal(estQrCustom.kind, "normalizedQr");
  assert.ok(estQrCustom.normalizedQrOptions.equals(qrCustom));

  // Formal covariance fit on inertial samples (multi-DOF & zero-DOF)
  using qrTol = new s.NormalizedQrOptions({ positionToleranceM: 1.0e-6 });
  using estQrTol = s.OrbitParameterEstimator.normalizedQr(qrTol);
  using fitOpts = new s.OrbitParameterFitOptions({
    forceModel: "two_body",
    estimator: estQrTol,
  });
  assert.ok(fitOpts.estimator.equals(estQrTol));

  const epochSecs = [0, 120, 240, 360, 480];
  const makeSamples = (count) =>
    epochSecs.slice(0, count).map((sec, idx) => {
      using ep = s.ClockInstant.fromNanos(s.TimeScale.Tdb, BigInt(sec) * 1_000_000_000n);
      return new s.InertialPositionSample(
        ep,
        Float64Array.from(fromHexArray(fx.inertialSamples[idx])),
      );
    });

  using formalFit = s.fitInertialOrbitParametersWithFormalCovariance(
    makeSamples(5),
    "G01",
    null,
    fitOpts,
  );
  const validated = s.fitInertialOrbitParametersWithFormalCovarianceAndValidity(
    makeSamples(5),
    "G01",
    null,
    fitOpts,
    "strict",
  );
  assert.equal(validated.ut1Degraded, null);
  assert.ok(formalFit.equals(validated.value));
  assert.equal(formalFit.evaluations, fx.inertialFormal.evaluations);
  assert.equal(validated.value.evaluations, fx.inertialFormal.evaluations);
  validated.value.free();

  using cov = formalFit.formalCovariance;
  assert.ok(cov !== undefined);
  assertBitsArrayEqual(cov.matrix, fx.inertialFormal.matrix, "inertialFormal.matrix");
  assertBitsArrayEqual(
    cov.correlation,
    fx.inertialFormal.correlation,
    "inertialFormal.correlation",
  );
  assertBitsEqual(
    cov.varianceFactor,
    fx.inertialFormal.varianceFactor,
    "inertialFormal.varianceFactor",
  );
  assert.equal(cov.degreesOfFreedom, fx.inertialFormal.degreesOfFreedom);
  assertBitsEqual(formalFit.sigma("x_km"), fx.inertialFormal.sigmaXKm, "inertialFormal.sigmaXKm");
  assertBitsEqual(
    formalFit.correlation("x_km", "vx_km_s"),
    fx.inertialFormal.corrXVx,
    "inertialFormal.corrXVx",
  );
  assert.equal(formalFit.sigma("no_such_param"), undefined);
  assert.equal(formalFit.correlation("x_km", "no_such_param"), undefined);

  // Zero-DOF arc (2 samples -> varianceFactor is undefined)
  using zeroDof = s.fitInertialOrbitParametersWithFormalCovariance(
    makeSamples(2),
    "G01",
    null,
    fitOpts,
  );
  assert.ok(!formalFit.equals(zeroDof));
  assert.equal(zeroDof.evaluations, fx.zeroDof.evaluations);
  using zeroCov = zeroDof.formalCovariance;
  assert.equal(zeroCov.degreesOfFreedom, fx.zeroDof.degreesOfFreedom);
  assert.equal(zeroCov.varianceFactor, undefined);
  assertBitsEqual(zeroDof.sigma("x_km"), fx.zeroDof.sigmaXKm, "zeroDof.sigmaXKm");

  // SP3 ECEF formal covariance fit + validity
  using sp3 = s.loadSp3(fixture("sp3/GBM0MGXRAP_20201770000_01D_05M_ORB_120epoch.sp3"));
  using eop = new s.Iers2010EarthOrientationProvider([
    new s.Iers2010EopSample(59_024, 0, 0, 0, 0, 0, 0),
    new s.Iers2010EopSample(59_026, 0, 0, 0, 0, 0, 0),
  ]);
  using sp3Opts = new s.OrbitParameterFitOptions({ forceModel: "two_body" });
  using sp3Formal = s.fitSp3EcefOrbitParametersWithFormalCovariance(sp3, "G01", eop, null, sp3Opts);
  const sp3Val = s.fitSp3EcefOrbitParametersWithFormalCovarianceAndValidity(
    sp3,
    "G01",
    eop,
    null,
    sp3Opts,
    "strict",
  );
  assert.equal(sp3Val.ut1Degraded, null);
  assert.ok(sp3Formal.equals(sp3Val.value));
  assert.equal(sp3Formal.evaluations, fx.sp3Formal.evaluations);
  assert.equal(sp3Val.value.evaluations, fx.sp3Formal.evaluations);
  sp3Val.value.free();
  using sp3Cov = sp3Formal.formalCovariance;
  assert.equal(sp3Cov.degreesOfFreedom, fx.sp3Formal.degreesOfFreedom);
  assertBitsEqual(sp3Cov.varianceFactor, fx.sp3Formal.varianceFactor, "sp3Formal.varianceFactor");
  assertBitsEqual(sp3Formal.sigma("x_km"), fx.sp3Formal.sigmaXKm, "sp3Formal.sigmaXKm");
  assertBitsEqual(sp3Formal.correlation("x_km", "y_km"), fx.sp3Formal.corrXY, "sp3Formal.corrXY");

  // Estimator and integrator validation
  assert.throws(() => new s.NormalizedQrOptions({ unknownKey: 1 }), TypeError);
  using badScaleQr = new s.NormalizedQrOptions({ positionScaleM: 0 });
  using badScaleEst = s.OrbitParameterEstimator.normalizedQr(badScaleQr);
  using badScaleFit = new s.OrbitParameterFitOptions({
    forceModel: "two_body",
    estimator: badScaleEst,
  });
  assert.throws(
    () =>
      s.fitInertialOrbitParametersWithFormalCovariance(makeSamples(3), "G01", null, badScaleFit),
    typed("OrbitParameterFitError", {
      kind: "fit",
      cause: {
        kind: "PROPAGATION",
        message: "satellite G01 propagation failed: Invalid input: Cartesian batch fit options",
        satellite: "G01",
        source: { kind: "invalidInput", message: "Cartesian batch fit options" },
      },
    }),
  );
  using badTolQr = new s.NormalizedQrOptions({ positionToleranceM: 0 });
  using badTolEst = s.OrbitParameterEstimator.normalizedQr(badTolQr);
  using badTolFit = new s.OrbitParameterFitOptions({
    forceModel: "two_body",
    estimator: badTolEst,
  });
  assert.throws(
    () => s.fitInertialOrbitParametersWithFormalCovariance(makeSamples(3), "G01", null, badTolFit),
    typed("OrbitParameterFitError", {
      kind: "fit",
      cause: {
        kind: "INVALID_OPTION",
        message: "invalid orbit-fit estimator.position_tolerance_m: not finite and positive",
        field: "estimator.position_tolerance_m",
        reason: "not finite and positive",
      },
    }),
  );
  assert.throws(
    () => new s.StatePropagator(initial, { integratorOptions: { method: 99 } }),
    RangeError,
  );
  using defaultOptions = new s.OrbitParameterFitOptions();
  assert.equal(defaultOptions.estimator.kind, "normalizedQr");
  assert.equal(defaultOptions.integratorOptions.method, null);
  assert.equal(defaultOptions.maxIterations, 40);

  const methods = [
    { integrator: "dp54", method: s.IntegrationSelector.Automatic },
    { integrator: "rk4", method: null },
    { integrator: "rk4", method: s.IntegrationMethod.DormandPrince54 },
    { integrator: "dp54", method: s.IntegrationMethod.DormandPrince853 },
    { integrator: "dp54", method: s.IntegrationMethod.RungeKutta4 },
    { integrator: "dp54", method: s.IntegrationSelector.Automatic },
    { integrator: "rk4", method: s.IntegrationSelector.Automatic },
  ];
  {
    using stated = new s.OrbitParameterFitOptions({
      integrator: "dp54",
      integratorOptions: { method: null },
    });
    assert.equal(stated.integratorOptions.method, s.IntegrationMethod.DormandPrince54);
  }
  for (const [index, config] of methods.entries()) {
    const { integrator, method } = config;
    for (const [estimatorIndex, estimator] of [estDef, estCol].entries()) {
      const columnScaled = estimator.kind === "columnScaled";
      using options = new s.OrbitParameterFitOptions({
        forceModel: "two_body",
        estimator,
        integrator,
        maxIterations: columnScaled ? 25 : 40,
        integratorOptions: {
          ...(columnScaled ? { absTol: 1e-9, minStepS: 1e-6, maxStepS: 3600 } : {}),
          ...(method === s.IntegrationSelector.Automatic
            ? { integrationSelector: method }
            : { method }),
        },
      });
      assert.equal(
        options.integratorOptions.method,
        method === s.IntegrationSelector.Automatic ? null : method,
      );
      using result = s.fitInertialOrbitParametersWithFormalCovariance(
        makeSamples(5),
        "G01",
        null,
        options,
      );
      using fit = result.fit;
      using state = fit.initialState;
      const expected = fx.integratorFits[estimatorIndex][index];
      const label = `${estimator.kind}, integrator ${integrator}, method ${method}`;
      assertBitsArrayEqual(state.positionKm, expected.positionKm, `${label} position`);
      assertBitsArrayEqual(state.velocityKmS, expected.velocityKmS, `${label} velocity`);
      assert.equal(fit.iterations, expected.iterations, label);
      assert.equal(result.evaluations, expected.evaluations ?? undefined, label);
    }
  }
});

test("an undefined integration method keeps automatic selection", () => {
  using initial = new s.CartesianState(0, Float64Array.of(7000, 0, 0), Float64Array.of(0, 7.5, 0));
  const propagate = (integratorOptions) => {
    using propagator = new s.StatePropagator(initial, { integratorOptions });
    using result = propagator.propagateTo(300);
    using state = result.finalState;
    return state.positionKm;
  };
  assert.deepEqual(propagate({ minStepS: 0, method: undefined }), propagate({ minStepS: 0 }));
  assert.deepEqual(
    propagate({ minStepS: 0, integrationSelector: s.IntegrationSelector.Automatic }),
    propagate({ minStepS: 0 }),
  );
  assert.deepEqual(propagate({ minStepS: 0, method: null }), propagate({ minStepS: 0 }));
  assert.throws(
    () =>
      propagate({
        method: s.IntegrationMethod.RungeKutta4,
        integrationSelector: s.IntegrationSelector.Automatic,
      }),
    TypeError,
  );
});

test("Dormand-Prince 8(5,3) has no dense interpolant to return", () => {
  using initial = new s.CartesianState(0, Float64Array.of(7000, 0, 0), Float64Array.of(0, 7.5, 0));
  using propagator = new s.StatePropagator(initial, {
    integratorOptions: { method: s.IntegrationMethod.DormandPrince853 },
  });
  using plain = propagator.propagateTo(300);
  assert.equal(plain.dense, undefined);
  using steps = propagator.propagateTo(300, { denseOutput: true });
  assert.equal(steps.dense, undefined);
  using final = steps.finalState;
  using plainFinal = plain.finalState;
  assert.deepEqual(final.positionKm, plainFinal.positionKm);
});

const truthInput = {
  model: "eccentric_secular",
  epoch: { year: 2026, month: 4, day: 30, hour: 10, minute: 0, second: 0.0 },
  aM: 26_560_000.0,
  e: 0.01,
  iRad: 0.96,
  raanRad: 1.2,
  raanRateRadS: -1.4e-8,
  raanRateJ2RadS: 0.0,
  argLatRad: 0.4,
  meanMotionRadS: 1.4585e-4,
  h: 0.006,
  k: 0.008,
  argPerigeeRad: Math.atan2(0.006, 0.008),
};

test("ReducedOrbitElements, fitGcrsTrustRegion and positionVelocityGcrsAtOffset", () => {
  const fx = goldens.fitsAndReducedOrbit;
  // ReducedOrbitElements, ReducedOrbit.orbitElements, fitGcrsTrustRegion, positionVelocityGcrsAtOffset
  using truthEl = new s.ReducedOrbitElements(truthInput);
  using truthElCopy = new s.ReducedOrbitElements(truthInput);
  assert.ok(truthEl.equals(truthElCopy));
  for (const [field, expected] of Object.entries(truthInput)) {
    assert.deepEqual(truthEl[field], expected, field);
  }

  const offsets = [0, 900, 1800, 2700, 3600, 4500, 5400, 6300];
  const gcrsSamples = offsets.map((dt) => {
    using st = s.positionVelocityGcrsAtOffset(truthEl, dt, s.TimeScale.Utc);
    return { elapsedS: dt, positionM: Array.from(st.positionM) };
  });

  using perturbedEl = new s.ReducedOrbitElements({
    ...truthInput,
    aM: truthInput.aM + 200.0,
    iRad: truthInput.iRad + 1.0e-5,
    h: truthInput.h + 1.0e-5,
  });
  assert.ok(!truthEl.equals(perturbedEl));

  const scales = Float64Array.of(1e5, 1e-3, 1e-3, 1e-9, 1e-3, 1e-3, 1e-3, 1e-7);
  using fitted = s.fitGcrsTrustRegion(gcrsSamples, perturbedEl, s.TimeScale.Utc, scales, {
    maxNfev: 200,
  });
  // Existing 4.2.0 `elements` getter stays a Float64Array; structured getter is `orbitElements`
  assert.ok(fitted.elements instanceof Float64Array);
  using fittedEl = fitted.orbitElements;
  assertBitsArrayEqual(
    [
      fittedEl.aM,
      fittedEl.iRad,
      fittedEl.raanRad,
      fittedEl.raanRateRadS,
      fittedEl.h,
      fittedEl.k,
      fittedEl.argLatRad,
      fittedEl.meanMotionRadS,
      fitted.rmsM,
      fitted.maxM,
    ],
    fx.reducedOrbitGcrs.fitted,
    "reducedOrbitGcrs.fitted",
  );
  using evalState = s.positionVelocityGcrsAtOffset(fittedEl, 1234.5, s.TimeScale.Utc);
  assertBitsArrayEqual(evalState.positionM, fx.reducedOrbitGcrs.evalPosM, "evalPosM");
  assertBitsArrayEqual(evalState.velocityMS, fx.reducedOrbitGcrs.evalVelMS, "evalVelMS");

  assert.throws(() => new s.ReducedOrbitElements({ ...truthInput, extraKey: 1 }), TypeError);
  assert.throws(
    () => s.fitGcrsTrustRegion(gcrsSamples, perturbedEl, s.TimeScale.Utc, scales, { unknown: 1 }),
    TypeError,
  );

  assert.throws(
    () => s.fitGcrsTrustRegion(gcrsSamples.slice(0, 3), perturbedEl, s.TimeScale.Utc, scales),
    typed("ReducedOrbitError", { kind: "tooFewSamples", got: 3, required: 4 }),
  );
  assert.throws(
    () => s.fitGcrsTrustRegion(Array(4).fill(gcrsSamples[0]), perturbedEl, s.TimeScale.Utc, scales),
    typed("ReducedOrbitError", { kind: "invalidWindow" }),
  );
  assert.throws(
    () => s.fitGcrsTrustRegion(gcrsSamples, perturbedEl, s.TimeScale.Utc, scales, { maxNfev: 0 }),
    typed("ReducedOrbitError", {
      kind: "singular",
      source: { kind: "invalidInput", field: "max_nfev", reason: "not positive" },
    }),
  );
  assert.throws(
    () => s.fitGcrsTrustRegion(gcrsSamples, perturbedEl, s.TimeScale.Utc, scales, { maxNfev: 1 }),
    typed("ReducedOrbitError", { kind: "fitDidNotConverge" }),
  );
  assert.throws(
    () => s.fitGcrsTrustRegion(gcrsSamples, perturbedEl, s.TimeScale.Utc, Float64Array.of(1, 2)),
    typed("ReducedOrbitError", {
      kind: "invalidInput",
      field: "parameter scales",
      reason: "length mismatch",
    }),
  );
  assert.throws(
    () => s.positionVelocityGcrsAtOffset(fittedEl, Number.NaN, s.TimeScale.Utc),
    typed("ReducedOrbitError", {
      kind: "invalidInput",
      field: "elapsed seconds",
      reason: "must be finite",
    }),
  );
});

for (const field of ["e", "raanRateJ2RadS", "h", "k", "argPerigeeRad"]) {
  test(`ReducedOrbitElements requires ${field}`, () => {
    const missingField = { ...truthInput };
    delete missingField[field];
    assert.throws(() => new s.ReducedOrbitElements(missingField), {
      name: "TypeError",
      message: `invalid reduced orbit elements: Error: missing field \`${field}\``,
    });
  });
}

test("UTC and TAI retain split order through leap seconds and pre-1972 drift", () => {
  for (const { utc, offset, tai, inverse } of goldens.utcDates) {
    assertBitsEqual(s.tryFindLeapSeconds(utc[0] + utc[1]), offset, "TAI minus UTC");
    const atomic = s.utcToTaiJd(...utc);
    assertBitsArrayEqual(atomic, tai, "TAI");
    assertBitsArrayEqual(s.taiToUtcJd(...atomic), inverse, "UTC");
  }
  for (const convert of [s.tryFindLeapSeconds, s.utcToTaiJd, s.taiToUtcJd]) {
    for (const [jd, reason] of [
      [NaN, "NON_FINITE"],
      [2415020.5, "OUT_OF_RANGE"],
    ]) {
      assert.throws(
        () => convert(jd, 0),
        (error) => error.name === "CoverageError" && error.detail.reason === reason,
      );
    }
  }
});

test("both Julian date parts determine UTC and TAI coverage", () => {
  const firstUtc = 2436934.5;
  const [, firstTaiFraction] = s.utcToTaiJd(firstUtc, 0);
  for (const reverse of [false, true]) {
    const parts = (whole, fraction) => (reverse ? [fraction, whole] : [whole, fraction]);
    const outOfRange = (field) => (error) =>
      error.name === "CoverageError" &&
      error.detail.kind === "INVALID_INPUT" &&
      error.detail.field === field &&
      error.detail.reason === "OUT_OF_RANGE";
    for (const input of [parts(firstUtc, -(2 ** -54)), parts(1e9, 2 ** -25)]) {
      assert.throws(() => s.utcToTaiJd(...input), outOfRange("utc_jd"));
    }
    assert.throws(
      () => s.taiToUtcJd(...parts(firstUtc, firstTaiFraction - 2 ** -56)),
      outOfRange("tai_jd"),
    );
    assert.deepEqual(
      s.taiToUtcJd(...parts(firstUtc, firstTaiFraction)),
      Float64Array.of(...parts(firstUtc, 0)),
    );
    const justInside = parts(firstUtc, firstTaiFraction + 2 ** -56);
    assert.deepEqual(s.utcToTaiJd(...s.taiToUtcJd(...justInside)), Float64Array.of(...justInside));
    assert.doesNotThrow(() => s.taiToUtcJd(...parts(1e9, 0)));
    const lastTai = s.utcToTaiJd(...parts(1e9, 0));
    const lastTaiFraction = lastTai[reverse ? 0 : 1];
    assert.throws(
      () => s.taiToUtcJd(...parts(1e9, lastTaiFraction + 2 ** -25)),
      outOfRange("tai_jd"),
    );
    const afterUtcCeiling = parts(1e9, 2 ** -25);
    assert.deepEqual(
      s.utcToTaiJd(...s.taiToUtcJd(...afterUtcCeiling)),
      Float64Array.of(...afterUtcCeiling),
    );
  }
});

test("ARG2 and HARDISP require integer calendar fields before checking the civil date", () => {
  const station = Float64Array.of(4075580, 931854, 4801568);
  const blq = new Float64Array(33);
  const date = [2024, 6, 15];
  for (const loading of [s.oceanTideLoadingArg2, s.oceanTideLoading, s.oceanTideLoadingRtklib]) {
    for (const [index, field] of date.entries()) {
      for (const value of [NaN, Infinity, -Infinity, field + 0.9, field + 2 ** 32, field - 2 ** 32])
        assert.throws(
          () => loading(station, ...date.with(index, value), 12.5, blq, blq),
          RangeError,
        );
    }
  }
});

test("ocean loading retains the meridian and accepts a large finite station radius", () => {
  const date = [2024, 6, 15, 12.5];
  const zero = new Float64Array(33);
  const west = zero.with(11, 1);
  for (const [loading, y] of [
    [s.oceanTideLoadingArg2, Number.MIN_VALUE],
    [s.oceanTideLoading, 1e-7],
    [s.oceanTideLoadingRtklib, 1e-7],
  ]) {
    const [dx, dy, dz] = loading(Float64Array.of(0, y, 4801568), ...date, west, zero);
    assert.ok(dx < -0.9);
    assert.ok(Math.abs(dy) < 1e-15);
    assert.equal(dz, 0);
    const displacement = loading(Float64Array.of(0, 1e155, 0), ...date, zero, zero);
    assert.ok(displacement.every((component) => component === 0));
  }
});

test("ARG2 preserves the south component when the west terms overflow before cancellation", () => {
  const amplitude = new Float64Array(33);
  const phase = new Float64Array(33);
  amplitude.fill(1.5 * 2 ** 1023, 11, 15);
  phase.set([0, 180, 0, 180], 11);
  amplitude[22] = Number.MIN_VALUE;
  const [dx, dy, dz] = s.oceanTideLoadingArg2(
    Float64Array.of(6378137, 0, 0),
    2024,
    6,
    15,
    12.5,
    amplitude,
    phase,
  );
  assert.equal(dx, 0);
  assert.ok(Number.isFinite(dy));
  assert.equal(dz, Number.MIN_VALUE);
});

test("WGS84 geodesic lengths, angles and scales retain the GeodTest path", () => {
  const [lat1, lon1, azi1, lat2, lon2, , distance] = fixture("geodesic/geodtest_row.dat")
    .toString()
    .trim()
    .split(/\s+/)
    .map(Number);
  const d = s.geodesicDirectDetailed(lat1, lon1, azi1, distance);
  const i = s.geodesicInverseDetailed(lat1, lon1, lat2, lon2);
  assertBitsArrayEqual(
    [d.lat2Deg, d.lon2Deg, d.azi2Deg, d.s12M, d.a12Deg, d.m12M, d.scale12, d.scale21],
    goldens.geodesics.direct,
    "direct",
  );
  assertBitsArrayEqual(
    [i.s12M, i.azi1Deg, i.azi2Deg, i.a12Deg, i.m12M, i.scale12, i.scale21],
    goldens.geodesics.inverse,
    "inverse",
  );
  assert.deepEqual(s.geodesicDirect(lat1, lon1, azi1, distance), {
    lat2Deg: d.lat2Deg,
    lon2Deg: d.lon2Deg,
    finalAzimuthDeg: d.azi2Deg,
  });
  assert.deepEqual(s.geodesicInverse(lat1, lon1, lat2, lon2), {
    distanceM: i.s12M,
    initialAzimuthDeg: i.azi1Deg,
    finalAzimuthDeg: i.azi2Deg,
  });
  assert.throws(() => s.geodesicInverseDetailed(91, 0, 0, 0), RangeError);
  assert.throws(() => s.geodesicDirectDetailed(0, 0, NaN, 1), RangeError);
});

test("PPP measurement update preserves inactive entries and both buffers on error", () => {
  const state = Float64Array.of(1.25, -0, -2.5);
  const covariance = Float64Array.of(4, 0, 1, 0, 2, 0, 1, 0, 3);
  const design = Float64Array.of(1, NaN, 2, -0.5, NaN, 1);
  const innovation = Float64Array.of(0.25, -0.75);
  const noise = Float64Array.of(2, 0.25, 0.25, 1);
  s.pppFilterUpdate(state, covariance, design, innovation, noise);
  const verify = () => {
    assertBitsArrayEqual(state, goldens.pppUpdate.state, "state");
    assertBitsArrayEqual(covariance, goldens.pppUpdate.covariance, "covariance");
  };
  verify();
  for (const [h, r, kind] of [
    [design.slice(1), noise, "DIMENSIONS"],
    [design, noise.with(0, Infinity), "NON_FINITE_INPUT"],
    [new Float64Array(6), new Float64Array(4), "SINGULAR_INNOVATION"],
  ]) {
    assert.throws(
      () => s.pppFilterUpdate(state, covariance, h, innovation, r),
      (e) => e.name === "PppFilterError" && e.detail.kind === kind,
    );
    verify();
  }
});

test("PPP rejects a negative posterior variance without changing either view", () => {
  const state = Float64Array.of(1);
  const covariance = Float64Array.of(1);
  const design = Float64Array.of(3, 17);
  const innovation = Float64Array.of(1, 1);
  const noise = Float64Array.of(0, 0, 0, Number.MIN_VALUE);
  assert.throws(
    () => s.pppFilterUpdate(state, covariance, design, innovation, noise),
    (error) => {
      assert.equal(error.name, "PppFilterError");
      assert.deepEqual(error.detail, { kind: "NEGATIVE_POSTERIOR_VARIANCE", stateIndex: 0 });
      return true;
    },
  );
  assert.deepEqual(state, Float64Array.of(1));
  assert.deepEqual(covariance, Float64Array.of(1));
});

test("PPP refuses overlapping output views and accepts adjacent views", () => {
  const unit = Float64Array.of(1);
  const data = new Float64Array(6).fill(1);
  for (const [state, covariance] of [
    [unit, unit],
    [data.subarray(1, 2), data.subarray(1, 2)],
    [data.subarray(0, 2), data.subarray(1, 5)],
    [data.subarray(3, 5), data.subarray(0, 4)],
  ]) {
    assert.throws(
      () => s.pppFilterUpdate(state, covariance, data.slice(0, state.length), unit, unit),
      (e) => e.name === "PppFilterError" && e.detail.kind === "DIMENSIONS",
    );
    assert.deepEqual(unit, Float64Array.of(1));
    assert.deepEqual(data, new Float64Array(6).fill(1));
  }
  const state = unit.slice();
  const covariance = unit.slice();
  s.pppFilterUpdate(state, covariance, unit, unit, unit);
  s.pppFilterUpdate(data.subarray(1, 2), data.subarray(2, 3), unit, unit, unit);
  assert.deepEqual(data.slice(1, 3), Float64Array.of(state[0], covariance[0]));
});

test("PPP rejects overlapping shared storage across distinct buffer objects", () => {
  const unit = Float64Array.of(1);
  const state = new Float64Array(new SharedArrayBuffer(8)).fill(1);
  const covariance = new Float64Array(structuredClone(state.buffer));
  assert.notEqual(state.buffer, covariance.buffer);
  assert.throws(
    () => s.pppFilterUpdate(state, covariance, unit, unit, unit),
    (e) => e.name === "PppFilterError" && e.detail.kind === "DIMENSIONS",
  );
  assert.deepEqual(state, unit);
  assert.deepEqual(covariance, unit);
  const data = new Float64Array(new SharedArrayBuffer(16)).fill(1);
  const adjacent = new Float64Array(structuredClone(data.buffer), 8, 1);
  s.pppFilterUpdate(data.subarray(0, 1), adjacent, unit, unit, unit);
  assert.deepEqual(data, Float64Array.of(1.5, 0.5));
});

test("PPP accepts matching offsets in independent shared allocations", () => {
  const unit = Float64Array.of(1);
  for (const offset of [0, 8]) {
    const state = new Float64Array(new SharedArrayBuffer(16), offset, 1).fill(1);
    const covariance = new Float64Array(new SharedArrayBuffer(16), offset, 1).fill(1);
    s.pppFilterUpdate(state, covariance, unit, unit, unit);
    assert.deepEqual(state, Float64Array.of(1.5));
    assert.deepEqual(covariance, Float64Array.of(0.5));
  }
});

test("PPP validates both output types before changing either view", () => {
  const unit = Float64Array.of(1);
  const spoof = Object.defineProperty(Uint8Array.of(1), Symbol.toStringTag, {
    value: "Float64Array",
  });
  for (const invalid of [[1], Uint8Array.of(1), Float32Array.of(1), spoof]) {
    for (const [x, p] of [
      [unit, invalid],
      [invalid, unit],
    ]) {
      assert.throws(() => s.pppFilterUpdate(x, p, unit, unit, unit), TypeError);
      assert.deepEqual(unit, Float64Array.of(1));
      assert.deepEqual([...invalid], [1]);
    }
  }
});

test("Galileo SPP selects GPS Klobuchar or the epoch's NeQuick-G coefficients", () => {
  const navData = fixture("nav/ESBC00DNK_R_20201770000_01D_MN.rnx");
  using nav = s.parseRinexNav(navData);
  nav.setSelectionPolicy(s.BroadcastSelectionPolicy.RtklibNearestReference);
  using obs = s.parseRinexObs(fixture("obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx"));
  for (const [model, index] of [
    [undefined, 1],
    ["broadcast", 1],
    ["gpsKlobuchar", 0],
    ["nequickG", 1],
  ]) {
    const options = { galileoIonosphere: model, troposphereModel: "rtklib" };
    const expected = goldens.rtklib.galileo[index];
    const [epoch] = s.sppInputsFromRinexObs(nav, obs, options);
    assert.ok(epoch.observations.some((o) => o.satelliteId.startsWith("E")));
    if (expected.coefficients)
      assertBitsArrayEqual(epoch.galileoNequick, expected.coefficients, "GAL");
    else assert.equal(epoch.galileoNequick, "gpsKlobuchar");
    using batch = s.solveSppFromRinexObs(nav, obs, options);
    using solution = batch.solution(0);
    assertBitsArrayEqual(solution.positionM, expected.positionM, "receiver");
    using assembled = nav.solveBroadcast(epoch);
    assertBitsArrayEqual(assembled.positionM, expected.positionM, "assembled receiver");
  }
  assert.notDeepEqual(goldens.rtklib.galileo[0].positionM, goldens.rtklib.galileo[1].positionM);
  using noGal = s.parseRinexNav(Buffer.from(navData.toString().replace(/^GAL .*\n/m, "")));
  for (const assemble of [s.sppInputsFromRinexObs, s.solveSppFromRinexObs]) {
    assert.throws(
      () => assemble(noGal, obs, { galileoIonosphere: "nequickG" }),
      (error) =>
        error.detail.kind === "OTHER" &&
        error.detail.variant === "MISSING_GALILEO_NEQUICK_COEFFICIENTS" &&
        error.detail.epochIndex === 0,
    );
  }
  assert.throws(() => s.sppInputsFromRinexObs(nav, obs, { galileoIonosphere: "other" }), TypeError);
  assert.throws(
    () => s.sppInputsFromRinexObs(nav, obs, { initialGuess: [0, 0, 0, Infinity] }),
    RangeError,
  );
});

function checkSppSeeds(assemble) {
  for (const initialGuess of [
    Float64Array.of(1, 2, 3, 4, NaN),
    [1, 2, 3, 4, 5],
    Float64Array.of(1, 2, 3),
  ])
    assert.throws(() => assemble({ initialGuess }), TypeError);
  const [row] = assemble({ initialGuess: Float64Array.of(1, 2, 3, 4) });
  assert.deepEqual(row.initialGuess, [1, 2, 3, 4]);
}

function checkSppWeather(assemble) {
  const met = { pressureHpa: 975, temperatureK: 290, relativeHumidity: 0.45 };
  const active = { troposphereModel: "saastamoinenNiell", corrections: { troposphere: true } };
  for (const bad of [
    { pressureHpa: NaN },
    { pressureHpa: 0 },
    { temperatureK: Infinity },
    { temperatureK: -1 },
    { relativeHumidity: NaN },
    { relativeHumidity: -0.1 },
    { relativeHumidity: 1.1 },
  ]) {
    const options = { ...active, met: { ...met, ...bad } };
    assert.throws(() => assemble(options), RangeError);
    assert.doesNotThrow(() => assemble({ ...options, corrections: { troposphere: false } }));
    assert.throws(() => assemble({ ...options, troposphereModel: "rtklib" }), /met has no effect/);
  }
  for (const relativeHumidity of [0, 1]) {
    const [row] = assemble({ ...active, met: { ...met, relativeHumidity } });
    assert.equal(row.met.relativeHumidity, relativeHumidity);
  }
}

test("RINEX assembly requires exactly four seed values", () => {
  using nav = s.parseRinexNav(fixture("nav/ESBC00DNK_R_20201770000_01D_MN.rnx"));
  using obs = s.parseRinexObs(fixture("obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx"));
  checkSppSeeds((options) => s.sppInputsFromRinexObs(nav, obs, options));
});

test("RINEX assembly checks active surface weather", () => {
  using nav = s.parseRinexNav(fixture("nav/ESBC00DNK_R_20201770000_01D_MN.rnx"));
  using obs = s.parseRinexObs(fixture("obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx"));
  checkSppWeather((options) => s.sppInputsFromRinexObs(nav, obs, options));
});

test("assembled epochs retain meteorology and robust weighting through a broadcast solve", () => {
  using nav = s.parseRinexNav(fixture("nav/ESBC00DNK_R_20201770000_01D_MN.rnx"));
  using obs = s.parseRinexObs(fixture("obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx"));
  const met = { pressureHpa: 975, temperatureK: 290, relativeHumidity: 0.45 };
  const robust = { huberK: 1.6, scaleFloorM: 2, maxOuter: 8, outerTolM: 0.01 };
  const options = {
    met,
    robust,
    galileoIonosphere: "nequickG",
    troposphereModel: "saastamoinenNiell",
  };
  const [epoch] = s.sppInputsFromRinexObs(nav, obs, options);
  assert.deepEqual(epoch.met, met);
  assert.deepEqual(epoch.robust, robust);
  using batch = s.solveSppFromRinexObs(nav, obs, options);
  using direct = batch.solution(0);
  using assembled = nav.solveBroadcast(epoch);
  assert.deepEqual(assembled.positionM, direct.positionM);
  assert.deepEqual(assembled.weights, direct.weights);
});

test("a two-step NeQuick-G solve keeps the exact fractional receive epoch", () => {
  using nav = s.parseRinexNav(fixture("nav/ESBC00DNK_R_20201770000_01D_MN.rnx"));
  const data = fixture("obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx").toString();
  using obs = s.parseRinexObs(
    Buffer.from(data.replace("> 2020 06 25 00 00 00.0000000", "> 2020 06 25 00 00 00.1000000")),
  );
  const options = { galileoIonosphere: "nequickG" };
  const [epoch] = s.sppInputsFromRinexObs(nav, obs, options);
  assert.equal(epoch.epoch.second, 0.1);
  using batch = s.solveSppFromRinexObs(nav, obs, options);
  using direct = batch.solution(0);
  using assembled = nav.solveBroadcast(epoch);
  assert.deepEqual(assembled.positionM, direct.positionM);
  assert.deepEqual(assembled.weights, direct.weights);
});

test("broadcast solve and FDE require exact lengths for SPP vectors", () => {
  using nav = s.parseRinexNav(fixture("nav/ESBC00DNK_R_20201770000_01D_MN.rnx"));
  using obs = s.parseRinexObs(fixture("obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx"));
  const [row] = s.sppInputsFromRinexObs(nav, obs);
  const exact = Float64Array.of(0, 0, 0, 0);
  const malformed = Float64Array.of(0, 0, 0, 0, NaN);
  using solved = nav.solveBroadcast({ ...row, beidouKlobuchar: { alpha: exact, beta: exact } });
  assert.ok(solved.metadata.converged);
  for (const solve of [(request) => nav.solveBroadcast(request), (request) => nav.fde(request)]) {
    for (const coefficients of ["klobuchar", "beidouKlobuchar"]) {
      for (const field of ["alpha", "beta"]) {
        const request = { ...row, [coefficients]: { [field]: malformed } };
        assert.throws(() => solve(request), TypeError);
      }
    }
    assert.throws(() => solve({ ...row, initialGuess: malformed }), TypeError);
  }
});

test("Galileo MSM assembly applies the model to each mapped receive epoch", () => {
  const navData = fixture("nav/ESBC00DNK_R_20201770000_01D_MN.rnx");
  using nav = s.parseRinexNav(navData);
  using obs = s.parseRinexObs(fixture("obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx"));
  const [first] = s.sppInputsFromRinexObs(nav, obs);
  const message = s.decodeRtcmMessage(Uint8Array.from(goldens.rtklib.msmBody));
  const messages = [message];
  const mapEpoch = (system, raw) => {
    assert.equal(system, message.system);
    assert.equal(raw, message.header.epochTime);
    return first;
  };
  for (const [model, index] of [
    [undefined, 1],
    ["broadcast", 1],
    ["gpsKlobuchar", 0],
    ["nequickG", 1],
  ]) {
    const rows = s.sppInputsFromRtcmMsm(nav, messages, mapEpoch, { galileoIonosphere: model });
    assert.equal(rows.length, 1);
    const [row] = rows;
    const expected = goldens.rtklib.galileo[index].msm;
    assert.equal(row.epochIndex, 0);
    assert.deepEqual(row.epoch, first.epoch);
    assert.equal(row.tRxJ2000S, first.tRxJ2000S);
    assertBitsEqual(row.tRxSecondOfDayS, expected.seconds, "second of day");
    assertBitsEqual(row.dayOfYear, expected.day, "day of year");
    assert.equal(row.observations.length, 1);
    assert.equal(row.observations[0].satelliteId, expected.satelliteId);
    assertBitsEqual(row.observations[0].pseudorangeM, expected.range, "pseudorange");
    if (expected.coefficients)
      assertBitsArrayEqual(row.galileoNequick, expected.coefficients, "MSM GAL");
    else assert.equal(row.galileoNequick, "gpsKlobuchar");
  }
  using noGal = s.parseRinexNav(Buffer.from(navData.toString().replace(/^GAL .*\n/m, "")));
  assert.throws(
    () => s.sppInputsFromRtcmMsm(noGal, messages, mapEpoch, { galileoIonosphere: "nequickG" }),
    (e) =>
      e.detail.kind === "OTHER" &&
      e.detail.variant === "MISSING_GALILEO_NEQUICK_COEFFICIENTS" &&
      e.detail.epochIndex === 0,
  );
  assert.deepEqual(
    s.sppInputsFromRtcmMsm(nav, messages, () => null),
    [],
  );
  const missing = new Error("unknown week");
  assert.throws(
    () =>
      s.sppInputsFromRtcmMsm(nav, messages, () => {
        throw missing;
      }),
    (e) => e === missing,
  );
  assert.throws(
    () => s.sppInputsFromRtcmMsm(nav, messages, () => ({ ...first, tRxJ2000S: NaN })),
    RangeError,
  );
});

test("MSM assembly rejects invalid masks and field widths before mapping a group", () => {
  using nav = s.parseRinexNav(fixture("nav/ESBC00DNK_R_20201770000_01D_MN.rnx"));
  for (const mutate of [
    (m) => {
      m.satellites[0].id = 65;
      m.signals[0].satelliteId = 65;
    },
    (m) => Object.assign(m.signals[0], { finePseudorange: 2147483647 }),
    (m) => Object.assign(m.signals[0], { signalId: 33 }),
    (m) => m.signals.push(m.signals[0]),
    (m) => Object.assign(m, { signalMask: 0 }),
  ]) {
    const message = s.decodeRtcmMessage(Uint8Array.from(goldens.rtklib.msmBody));
    mutate(message);
    let detail;
    assert.throws(
      () => s.encodeRtcm(message),
      (e) => {
        detail = e.detail;
        return e.name === "RtcmEncodeError";
      },
    );
    assert.throws(
      () => s.sppInputsFromRtcmMsm(nav, [message], () => assert.fail("unexpected epoch")),
      (e) => {
        assert.deepEqual(e.detail, detail);
        return e.name === "RtcmEncodeError";
      },
    );
  }
});

test("MSM receive times follow civil limits and seeds must be finite", () => {
  using nav = s.parseRinexNav(fixture("nav/ESBC00DNK_R_20201770000_01D_MN.rnx"));
  const message = s.decodeRtcmMessage(Uint8Array.from(goldens.rtklib.msmBody));
  const midnight = { year: 2020, month: 6, day: 25, hour: 0, minute: 0, second: 0 };
  const assemble = (fields, options, tRxJ2000S = 646315200) =>
    s.sppInputsFromRtcmMsm(
      nav,
      [message],
      () => ({ epoch: { ...midnight, ...fields }, tRxJ2000S }),
      options,
    );
  for (const fields of [
    { second: -1 },
    { hour: 24 },
    { minute: 60 },
    { second: NaN },
    { month: 2, day: 30 },
  ])
    assert.throws(() => assemble(fields), RangeError);
  for (const value of [NaN, Infinity, -Infinity])
    assert.throws(() => assemble({}, { initialGuess: [0, 0, value, 0] }), RangeError);
  const end = (second) =>
    assemble({ hour: 23, minute: 59, second }, undefined, 646315200 + 86340 + second)[0];
  assert.equal(end(59.5).tRxSecondOfDayS, 86399.5);
  const last = end(59.99999999999999);
  // Another instant than tRxJ2000S is refused.
  assert.throws(() => assemble({ hour: 1 }), RangeError);
  assert.equal(last.tRxSecondOfDayS, 86399.99999999999);
});

test("MSM assembly accepts an inserted UTC second and rejects skipped labels", () => {
  using nav = s.parseRinexNav(fixture("nav/ESBC00DNK_R_20201770000_01D_MN.rnx"));
  const message = s.decodeRtcmMessage(Uint8Array.from(goldens.rtklib.msmBody));
  const assemble = (epoch, tRxJ2000S) =>
    s.sppInputsFromRtcmMsm(nav, [message], () => ({ epoch, tRxJ2000S }));
  const leap = { year: 2016, month: 12, day: 31, hour: 23, minute: 59, second: 60.5 };
  const tRxJ2000S = 536500800.5;
  const [row] = assemble(leap, tRxJ2000S);
  assert.deepEqual(row.epoch, leap);
  assert.equal(row.tRxJ2000S, tRxJ2000S);
  assert.equal(f64Bits(row.tRxSecondOfDayS), f64Bits(86400) - 1n);
  assert.equal(f64Bits(row.dayOfYear), f64Bits(367) - 1n);
  const invalidLabel = (error) =>
    error.name === "PositioningError" &&
    error.detail.kind === "OBSERVATION" &&
    error.detail.cause.kind === "INVALID_INPUT";
  assert.throws(() => assemble({ ...leap, day: 30 }, tRxJ2000S), invalidLabel);
  // UTC inserted no second at the end of June 2020, and none ends an ordinary minute.
  for (const epoch of [
    { year: 2020, month: 6, day: 30, hour: 23, minute: 59, second: 60 },
    { year: 2020, month: 6, day: 25, hour: 0, minute: 0, second: 60 },
  ])
    assert.throws(() => assemble(epoch, 646315260), invalidLabel);
  assert.throws(
    () => assemble({ ...leap, year: 1961, month: 7, second: 59.99 }, -1212494400.01),
    invalidLabel,
  );
});

test("simultaneous MSM groups keep each station's own pseudorange", () => {
  using nav = s.parseRinexNav(fixture("nav/ESBC00DNK_R_20201770000_01D_MN.rnx"));
  using obs = s.parseRinexObs(fixture("obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx"));
  const [first] = s.sppInputsFromRinexObs(nav, obs);
  const message = s.decodeRtcmMessage(Uint8Array.from(goldens.rtklib.msmBody));
  const other = structuredClone(message);
  other.header.referenceStationId = message.header.referenceStationId + 1;
  other.signals[0].finePseudorange += 1000;
  const one = s.sppInputsFromRtcmMsm(nav, [message], () => first)[0];
  const two = s.sppInputsFromRtcmMsm(nav, [other], () => first)[0];
  const together = s.sppInputsFromRtcmMsm(nav, [message, other], () => first);
  assert.notDeepEqual(one.observations, two.observations);
  assert.deepEqual(together, [one, { ...two, epochIndex: 1 }]);
});

test("MSM assembly keeps the selected surface and weighting options", () => {
  using nav = s.parseRinexNav(fixture("nav/ESBC00DNK_R_20201770000_01D_MN.rnx"));
  using obs = s.parseRinexObs(fixture("obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx"));
  const met = { pressureHpa: 970, temperatureK: 300, relativeHumidity: 0.4 };
  const robust = { huberK: 1.75, scaleFloorM: 2, maxOuter: 4, outerTolM: 0.01 };
  const [first] = s.sppInputsFromRinexObs(nav, obs);
  const message = s.decodeRtcmMessage(Uint8Array.from(goldens.rtklib.msmBody));
  const [row] = s.sppInputsFromRtcmMsm(nav, [message], () => first, { met, robust });
  assert.deepEqual(row.met, met);
  assert.deepEqual(row.robust, robust);
  assert.deepEqual(row.klobuchar, first.klobuchar);
});

for (const [requirement, check] of [
  ["exactly four seed values", checkSppSeeds],
  ["valid active surface weather", checkSppWeather],
]) {
  test(`MSM assembly requires ${requirement}`, () => {
    using nav = s.parseRinexNav(fixture("nav/ESBC00DNK_R_20201770000_01D_MN.rnx"));
    const message = s.decodeRtcmMessage(Uint8Array.from(goldens.rtklib.msmBody));
    const epoch = { year: 2020, month: 6, day: 25, hour: 0, minute: 0, second: 0 };
    const mapEpoch = () => ({ epoch, tRxJ2000S: 646315200 });
    check((options) => s.sppInputsFromRtcmMsm(nav, [message], mapEpoch, options));
  });
}
