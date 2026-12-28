// A known option that the chosen mode does not use is refused by name. A value
// that agrees with what happens anyway is accepted, and so are the default of the
// option and null. The data of a correction may stay where the correction is
// stated as off.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import * as s from "../pkg-node/sidereon.js";

const fixture = (name) => readFileSync(new URL(`fixtures/${name}`, import.meta.url));
const vec = (...values) => Float64Array.of(...values);
const NO_EFFECT = /has no effect with|^state (?:either|one of) /;

/** `call` refuses each of the `conflicts` by name and none of the `agreeing`. */
function check(call, conflicts, agreeing = []) {
  for (const [name, options] of conflicts) {
    assert.throws(
      () => call(options),
      (error) =>
        error instanceof TypeError && NO_EFFECT.test(error.message) && error.message.includes(name),
      `${name} in ${JSON.stringify(options)}`,
    );
  }
  for (const options of agreeing) {
    try {
      call(options);
    } catch (error) {
      assert.doesNotMatch(error.message, NO_EFFECT, JSON.stringify(options));
      assert.doesNotMatch(error.message, /is not a (?:function|constructor)|^unknown/);
    }
  }
}

const state = {
  epochS: 0,
  positionKm: [7000, 0, 0],
  velocityKmS: [0, 7.5, 1],
  timesS: [0, 60],
};
/** The default gravitational parameter of the Earth, km^3/s^2. */
const MU = 398600.4418;
const propagate = (options) => s.propagateState({ ...state, ...options });
const cartesian = () => new s.CartesianState(0, vec(7000, 0, 0), vec(0, 7.5, 1));

test("components of another force model", () => {
  const force = (forceModel) => propagate({ forceModel });
  const srp = { cr: 1.3, areaToMassM2Kg: 0.02 };
  check(
    force,
    [
      ["zonal", { kind: "two_body", zonal: true }],
      ["thirdBody", { kind: "two_body_j2", thirdBody: true }],
      ["twoBody", { kind: "two_body", twoBody: false }],
      ["relativity", { kind: "earth_phase_a", relativity: false }],
      ["thirdBody", { kind: "earth_phase_a", thirdBody: { sun: false, moon: false } }],
      ["zonal", { kind: "earth_phase_a", zonal: "j2" }],
      ["srp", { solarRadiationPressure: { cr: 1.2, areaToMassM2Kg: 0.02 }, srp }],
      ["j2", { kind: "two_body", j2: 1e-3 }],
      ["maxDegree", { kind: "earth_phase_a", maxDegree: 4 }],
      ["srp", { kind: "two_body", srp: { cr: 1.3, areaToMassM2Kg: 0.02 } }],
      ["reKm", { kind: "composite", reKm: 6378 }],
      ["muKm3S2", { twoBody: false, zonal: true, muKm3S2: 398600 }],
      ["muKm3S2", { twoBodyMuKm3S2: 398600, muKm3S2: 398601 }],
      ["degree", { kind: "earth_phase_b", maxDegree: 4, degree: 5 }],
      ["zonal.maxDegree", { zonal: { j2: true, maxDegree: 3 } }],
      ["zonal.coefficients.j3", { zonal: { maxDegree: 2, coefficients: { j3: -1e-6 } } }],
      ["thirdBody.gmMoonKm3S2", { thirdBody: { sun: true, moon: false, gmMoonKm3S2: 4900 } }],
      ["areaM2", { srp: { ...srp, areaM2: 1 } }],
      ["areaM2", { srp: { ...srp, areaM2: 3, massKg: 100 } }],
    ],
    [
      { kind: "two_body", zonal: false, thirdBody: "none", srp: false },
      { kind: "two_body", thirdBody: { sun: false, moon: false } },
      { kind: "earth_phase_a", zonal: true, thirdBody: true, relativity: true, twoBody: true },
      { zonal: { j2: true, j3: true, maxDegree: 3 } },
      { sphericalHarmonic: { maxDegree: 4 }, geopotential: { degree: 4, order: 4 } },
      { solarRadiationPressure: srp, srp: { ...srp } },
      { srp: { ...srp, areaM2: 2, massKg: 100 } },
      { kind: "earth_phase_a", srp: { cr: 1.3, areaToMassM2Kg: 0.02 } },
      { kind: "composite", reKm: 6378.137, j2: null, maxDegree: 8, order: 8 },
      { kind: "earth_phase_a", muKm3S2: MU },
      { twoBody: false, zonal: true, muKm3S2: MU },
      { twoBodyMuKm3S2: 398600, muKm3S2: 398600 },
      { kind: "earth_phase_b", maxDegree: 4, degree: 4 },
      { zonal: { j2: true, maxDegree: 6 } },
      { thirdBody: { sun: true, moon: false, gmMoonKm3S2: null } },
    ],
  );
  check(
    propagate,
    [
      ["muKm3S2", { muKm3S2: 398601, forceModel: { twoBodyMuKm3S2: 398600 } }],
      ["muKm3S2", { muKm3S2: 398601, forceModel: { twoBody: false, zonal: true } }],
    ],
    [{ muKm3S2: 398600, forceModel: { twoBodyMuKm3S2: 398600 } }],
  );
});

test("the conical shadow uses the stated figure of the Earth", () => {
  const position = (earthShadowModel) => {
    const srp = { cr: 1.3, areaToMassM2Kg: 0.05, shadowFunction: s.ShadowFunction.Conical };
    const timesS = [646315200, 646318800];
    const forceModel = { srp: { ...srp, earthShadowModel } };
    return propagate({
      epochS: timesS[0],
      positionKm: [6778, 0, 0],
      velocityKmS: [0, 5.4, 5.4],
      timesS,
      integrator: "dp54",
      forceModel,
    }).positionKm;
  };
  assert.deepEqual(position(null), position(s.EarthShadowModel.Wgs84Oblate));
  assert.notDeepEqual(position(null), position(s.EarthShadowModel.Spherical));
});

test("two forms of drag, two sources of space weather and the solver of another estimator", () => {
  const drag = { bcFactorM2Kg: 0.02 };
  const both = { ...drag, cd: 2.2, areaM2: 1, massKg: 100 };
  const fixed = { ...drag, spaceWeather: { f107: 160 } };
  const same = [
    { bcFactorM2Kg: 0.022, cd: 2.2, areaM2: 1, massKg: 100 },
    { ...drag, ballisticCoefficientKgM2: 50 },
  ].map((forms) => ({ drag: forms }));
  const conflicts = [
    ["bcFactorM2Kg", { drag: both }],
    ["ballisticCoefficientKgM2", { drag: { ...drag, ballisticCoefficientKgM2: 40 } }],
    ["areaM2", { drag: { ...drag, areaM2: 1 } }],
  ];
  check(propagate, conflicts, [{ drag }, { drag: fixed }, ...same]);
  const covariance = new Float64Array(36);
  check((options) => s.propagateCovariance({ ...state, covariance, ...options }), conflicts, [
    { drag },
    ...same,
  ]);
  const source = { f107: 150, f107a: 150, ap: 4 };
  using sp3 = s.loadSp3(fixture("sp3/g02_ecef_two_epoch.sp3"));
  using context = new s.PropagationContext();
  check(
    (options) => s.propagateStateWithSpaceWeather({ ...state, ...options }, source, context),
    [["drag.spaceWeather", { drag: fixed }]],
    [{ drag }, { drag: { ...drag, spaceWeather: { f107: 150 } } }],
  );
  check(
    (options) => {
      using initial = cartesian();
      new s.StatePropagator(initial, options).free();
    },
    [["drag.spaceWeather", { drag: fixed, spaceWeather: source }]],
    [
      { drag: fixed },
      { drag, spaceWeather: source },
      { drag: fixed, spaceWeather: { f107: 160, f107a: 150, ap: 4 } },
    ],
  );
  check(
    (options) => s.fitSp3PreciseOrbit(sp3, "G02", options),
    [
      ["drag.spaceWeather", { drag: fixed, spaceWeather: source }],
      ["linearSolve", { estimator: "normalizedQr", linearSolve: "nalgebraLu" }],
      ["solverOptions.gtol", { estimator: "normalizedQr", solverOptions: { gtol: 1e-3 } }],
    ],
    [
      { estimator: "trustRegion", solverOptions: { gtol: 1e-3 } },
      { estimator: "normalizedQr", solverOptions: { maxNfev: 100 } },
    ],
  );
  check(
    (options) => new s.OrbitParameterFitOptions(options).free(),
    [["drag.spaceWeather", { drag: fixed, spaceWeather: source }]],
    [{ drag: fixed }, { drag, spaceWeather: source }],
  );
});

test("the scale of a loss with the linear loss", () => {
  const line = { kind: "polynomial", degree: 1, t: vec(0, 1, 2), y: vec(0, 1, 2), x0: vec(0, 0) };
  check(
    (options) => s.leastSquares({ ...line, ...options }),
    [["fScale", { loss: "linear", fScale: 2 }]],
    [{ fScale: 1 }, { loss: "huber", fScale: 2 }],
  );
  check(
    (options) => s.fitTrajectory({ samples: [] }, null, options),
    [["fScaleM", { loss: "linear", fScaleM: 7 }]],
    [{ loss: "huber", fScaleM: 7 }],
  );
  check(
    (options) => s.locateSource([], vec(), 340, options),
    [["fScaleS", { loss: "linear", fScaleS: 7 }]],
    [{ loss: "huber", fScaleS: 7 }],
  );
  check(
    (options) => s.fitTle([], options),
    [
      ["fScale", { loss: "linear", fScale: 7 }],
      ["velocityWeightS", { useVelocity: false, velocityWeightS: 100 }],
      ["epochSampleIndex", { epoch: "first", epochSampleIndex: 1 }],
      ["epochSampleIndex", { epochJd: [2459000.5, 0], epochSampleIndex: 1 }],
    ],
    [
      { loss: "huber", fScale: 7 },
      { useVelocity: true, velocityWeightS: 100 },
      { useVelocity: false, velocityWeightS: null },
      { epoch: "midpoint", epochJd: [2459000.5, 0] },
    ],
  );
});

test("options of time series, geofences and residual checks", () => {
  const series = { kind: "phaseSeconds", values: [0, 1, 3, 4, 7, 8] };
  check(
    (tauGrid) => s.computeAllanDeviations({ series, tau0S: 1, options: { tauGrid } }),
    [
      ["averagingFactors", { kind: "octave", averagingFactors: [1] }],
      ["explicit", { kind: "all", explicit: [1] }],
      ["explicit", { explicit: [1], averagingFactors: [2] }],
    ],
    [
      { kind: "octave" },
      { kind: "octave", explicit: [] },
      { explicit: [1] },
      { explicit: [1], averagingFactors: [1] },
    ],
  );
  check(
    (templateMethod) => s.siderealFilter([], 86164, { templateMethod }),
    [["alpha", { method: "mean", alpha: 0.5 }]],
    [{ method: "mean" }, { method: "ewma", alpha: 0.5 }],
  );
  check(
    (options) => s.pseudorangeVariance(45, options),
    [["cn0ScaleM2", { model: "elevation", cn0ScaleM2: 7 }]],
    [{ model: "elevation" }, { model: "elevation", cn0Dbhz: 45 }],
  );
  const entry = { satelliteId: "G01", elevationDeg: 30 };
  const own = [
    { ...entry, cn0Dbhz: 40 },
    { satelliteId: "G02", elevationDeg: 30 },
  ];
  const scale = { model: "elevation", cn0ScaleM2: 2500 };
  for (const make of [s.sigmas, s.weightVector]) {
    check((options) => make([entry], options), [["cn0ScaleM2", scale]]);
    check((options) => make(own, options), [], [scale, { cn0Dbhz: 40 }]);
    assert.notDeepEqual(make(own, scale).values, make(own, {}).values);
  }
  const input = {
    usedSats: ["G01", "G02", "G03", "G04", "G05", "G06"],
    residualsM: [0.2, -0.1, 0.3, 0.2, 2, -0.2],
  };
  check(
    (options) => s.raim(input, { pFa: 1e-3, ...options }),
    [
      ["varianceOptions", { weightsMode: "unit", varianceOptions: { aM: 9 } }],
      ["cn0ScaleM2", { weightEntries: [entry], varianceOptions: scale }],
    ],
    [
      { weightEntries: own, varianceOptions: scale },
      { weightsMode: "unit" },
      { weightsMode: "unit", varianceOptions: {} },
      { weightsMode: "unit", varianceOptions: { model: "elevation" } },
    ],
  );
});

test("the analytic Sun and Moon have no polar motion", () => {
  const station = { latitudeDeg: 40, longitudeDeg: -105, altitudeKm: 1.6 };
  check(
    (options) => s.observe(station, 1_600_000_000_000_000n, "sun", options),
    [["polarMotion", { polarMotion: { xpArcsec: 0.1, ypArcsec: 0.2 } }]],
    [
      { deflection: false },
      { deflection: true, aberration: true },
      { polarMotion: { xpArcsec: 0, ypArcsec: 0 } },
    ],
  );
});

test("an explicit satellite list replaces the choice of systems", () => {
  using sp3 = s.loadSp3(fixture("sp3/g02_ecef_two_epoch.sp3"));
  check(
    (options) => s.gnssDopAtEpoch(sp3, vec(6378137, 0, 0), 0, options),
    [["systems", { satellites: ["G02"], systems: ["E"] }]],
    [{ satellites: ["G02"] }, { systems: ["G"] }, { satellites: ["G02"], systems: ["G", "E"] }],
  );
});

test("models of a correction that is switched off", () => {
  using sp3 = s.loadSp3(fixture("sp3/g02_ecef_two_epoch.sp3"));
  const request = {
    observations: [{ satelliteId: "G02", pseudorangeM: 22e6 }],
    tRxJ2000S: 0,
    tRxSecondOfDayS: 0,
    dayOfYear: 1,
  };
  const models = ["rtklib", "saastamoinenNiell"];
  const refusals = models.filter((troposphereModel) => {
    try {
      sp3.solveSpp({ ...request, troposphereModel });
    } catch (error) {
      return /troposphereModel has no effect/.test(error.message);
    }
    return false;
  });
  // The other one is the default.
  assert.equal(refusals.length, 1);
  check(
    (options) => sp3.solveSpp({ ...request, ...options }),
    [],
    [{ troposphereModel: refusals[0], corrections: { troposphere: true } }],
  );

  check(
    (options) => s.pppCorrections(sp3, [], vec(6378137, 0, 0), options),
    [["stationTideConstants", { stationTideConstants: s.StationTideConstants.IersRoutine }]],
    [
      { solidEarthTide: true, stationTideConstants: s.StationTideConstants.IersRoutine },
      { solidEarthTide: false, stationTideConstants: s.StationTideConstants.IersRoutine },
    ],
  );
});

test("PPP options of a part that is not used", () => {
  using sp3 = s.loadSp3(fixture("sp3/g02_ecef_two_epoch.sp3"));
  const pppFloat = (options, tropo) =>
    s.solvePppAutoInitFloat(sp3, [], options, {
      weights: { code: 1, phase: 100, elevationWeighting: true },
      tropo,
      options: {},
    });
  const initialGuess = { positionM: [6378137, 0, 0], clockM: 0 };
  check(
    (options) => pppFloat(options, { enabled: false }),
    [
      ["sppTroposphere", { initialGuess, sppTroposphere: true }],
      ["sppInitialGuess", { initialGuess, sppInitialGuess: [1, 0, 0, 0] }],
      ["sppMet", { sppMet: { pressureHpa: 1000, temperatureK: 290, relativeHumidity: 0.5 } }],
    ],
    [
      { initialGuess },
      { sppTroposphere: true },
      {
        sppTroposphere: false,
        sppMet: { pressureHpa: 1000, temperatureK: 290, relativeHumidity: 0.5 },
      },
      { initialGuess, sppTroposphere: false, sppInitialGuess: [0, 0, 0, 0], sppMet: {} },
    ],
  );
  check(
    (tropo) => pppFloat(null, tropo),
    [
      ["tropo.estimateZtd", { enabled: false, estimateZtd: true }],
      ["tropo.pressureHpa", { pressureHpa: 900 }],
      ["tropo.vmf1", { vmf1: [{ mjd: 59000, ah: 1e-3, aw: 1e-4 }] }],
    ],
    [
      { enabled: false, estimateZtd: false },
      { enabled: false, pressureHpa: 900, vmf1: [{ mjd: 59000, ah: 1e-3, aw: 1e-4 }] },
      { enabled: true, estimateZtd: true },
    ],
  );
});

test("RTK options of another mode", () => {
  const arc = {
    baseM: [6378137, 0, 0],
    model: { codeSigmaM: 0.3, phaseSigmaM: 0.003 },
    baselinePriorSigmaM: 30,
    ambiguityPriorSigmaM: 30,
  };
  const sequential = (options) => s.solveRtkArc([], { ...arc, ...options });
  check(
    sequential,
    [
      ["reference.satellite", { reference: { mode: "auto", satellite: "G02" } }],
      [
        "reference.references",
        { reference: { mode: "satellite", satellite: "G02", references: { G: "G03" } } },
      ],
      [
        "elevationWeighting",
        { model: { ...arc.model, stochastic: "rtklib", elevationWeighting: true } },
      ],
    ],
    [
      { reference: { mode: "satellite", satellite: "G02" } },
      { reference: { mode: "satellite", satellite: "G02", references: { G: "G02" } } },
      { reference: { mode: "perSystem", satellite: "G02", references: { G: "G02" } } },
      { updateOpts: { holdSigmaM: 0.5, maxIterations: 3 } },
    ],
  );
  const fixedOnly = (options) => s.solveStaticRtkArc([], { arc: { ...arc, ...options }, opts: {} });
  check(
    fixedOnly,
    [
      ["updateOpts.holdSigmaM", { updateOpts: { holdSigmaM: 0.5 } }],
      ["updateOpts.maxIterations", { updateOpts: { maxIterations: 3 } }],
      ["updateOpts.dynamicsModel", { updateOpts: { dynamicsModel: "velocityPropagated" } }],
    ],
    [{ updateOpts: { floatOnlySystems: ["R"] } }],
  );
  check(
    (fixed) => s.solveStaticRtkArc([], { arc, opts: { fixed } }),
    [["partialMinAmbiguities", { partialAmbiguityResolution: false, partialMinAmbiguities: 7 }]],
    [{ partialAmbiguityResolution: true, partialMinAmbiguities: 7 }],
  );
});

test("a sensor preset states every value of the sensor", () => {
  const config = {
    initialState: {
      tJ2000S: 0,
      positionEcefM: [6378137, 0, 0],
      velocityEcefMps: [0, 0, 0],
      attitudeBodyToEcef: [1, 0, 0, 0, 1, 0, 0, 0, 1],
    },
    layout: "fifteen",
    covarianceDiagonal: Array(15).fill(1),
  };
  check(
    (imuSpec) => new s.GnssInsFilter({ ...config, imuSpec }).free(),
    [["accelVrwMpsSqrtS", { preset: "mems", accelVrwMpsSqrtS: 0 }]],
    [{ preset: "mems" }, { preset: "mems", accelVrwMpsSqrtS: 0.05 }],
  );
});

test("static epochs that state different settings of the whole solve", () => {
  using sp3 = s.loadSp3(fixture("sp3/g02_ecef_two_epoch.sp3"));
  const epoch = {
    observations: [{ satelliteId: "G02", pseudorangeM: 22e6 }],
    tRxJ2000S: 0,
    tRxSecondOfDayS: 0,
    dayOfYear: 1,
  };
  const message = (epochs, options) => {
    try {
      sp3.solveStatic(epochs, options).free();
    } catch (error) {
      return error.message;
    }
    return "";
  };
  const differ = (name) => new RegExp(`different ${name} values|options\\.${name} differs`);
  const corrections = { ionosphere: true, troposphere: true };
  const applied = { ...epoch, corrections };
  for (const [name, one, other] of [
    ["robust", { huberK: 2 }, { huberK: 3 }],
    ["withGeodetic", false, true],
    ["qzssClock", "gps", "separate"],
    ["troposphereModel", "rtklib", "saastamoinenNiell"],
    ["nequickGArithmetic", "exact", "fast"],
  ]) {
    const first = { ...applied, [name]: one };
    const second = { ...applied, [name]: other };
    for (const [epochs, options] of [
      [[first, second], {}],
      [[first, second], { [name]: one }],
      [[first, applied], { [name]: other }],
    ])
      assert.match(message(epochs, options), differ(name));
    for (const [epochs, options] of [
      [[first, first], {}],
      [[first, applied], {}],
      [[applied, second], {}],
      [[applied, { ...applied, [name]: null }, second], {}],
      [[first, applied], { [name]: one }],
      [[applied, applied], { [name]: other }],
    ])
      assert.doesNotMatch(message(epochs, options), differ(name));
  }
  const uncorrected = { ionosphere: false, troposphere: false };
  for (const [name, one, other] of [
    ["troposphereModel", "rtklib", "saastamoinenNiell"],
    ["nequickGArithmetic", "exact", "fast"],
  ]) {
    const without = { ...epoch, corrections: uncorrected, [name]: one };
    const epochs = [without, { ...applied, [name]: other }];
    assert.doesNotMatch(message(epochs), differ(name));
    assert.doesNotMatch(message(epochs, { [name]: other }), differ(name));
  }

  const unused = /troposphereModel has no effect/;
  const troposphereModel = "rtklib";
  assert.match(message([epoch], { troposphereModel }), unused);
  const corrected = { ...epoch, corrections: { troposphere: true } };
  assert.doesNotMatch(message([corrected], { troposphereModel }), unused);
  const off = { ...epoch, corrections: { troposphere: false } };
  assert.doesNotMatch(message([off, corrected], { troposphereModel }), unused);
  assert.doesNotMatch(message([off, off], { troposphereModel }), unused);
  assert.match(message([off, epoch], { troposphereModel }), unused);

  const limited = (maxGdop) => ({ ...epoch, maxGdop });
  assert.match(message([limited(5), limited(6)]), differ("maxGdop"));
  for (const epochs of [[limited(5), limited(5)], [limited(5), limited(null)], [limited(null)]])
    assert.doesNotMatch(message(epochs), /maxGdop/);
});

test("the data of a correction that is off", () => {
  using sp3 = s.loadSp3(fixture("sp3/g02_ecef_two_epoch.sp3"));
  using nav = s.parseRinexNav(fixture("nav/ESBC00DNK_R_20201770000_01D_MN.rnx"));
  using obs = s.parseRinexObs(fixture("obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx"));
  const [row] = s.sppInputsFromRinexObs(nav, obs, {});
  const request = { ...row };
  for (const name of ["corrections", "klobuchar", "beidouKlobuchar", "met"]) delete request[name];
  const coefficients = { alpha: [1e-8, 2e-8, -3e-8, 4e-8], beta: [1.2e5, -1e5, 3e4, 2e5] };
  const sbasIono = {
    iodi: 1,
    igps: [{ latDeg: 0, lonDeg: 0, verticalDelayM: 1, giveVarianceM2: 1, t0J2000S: 0 }],
    unavailableIgps: [],
  };
  const data = [
    ["klobuchar", "ionosphere", coefficients],
    ["beidouKlobuchar", "ionosphere", coefficients],
    ["galileoNequick", "ionosphere", [120, 0.5, 0.01]],
    ["nequickGArithmetic", "ionosphere", "fast"],
    ["met", "troposphere", { pressureHpa: 900, temperatureK: 260, relativeHumidity: 0.1 }],
    ["troposphereModel", "troposphere", "rtklib"],
  ];
  const solves = [
    (options) => nav.solveBroadcast({ ...request, ...options }),
    (options) => sp3.solveSpp({ ...request, ...options }),
    (options) => sp3.solveSppBatch([{ ...request, ...options }]),
    (options) => sp3.solveStatic([{ ...request, ...options }]),
    (options) => sp3.fde({ ...request, pFa: 1e-3, ...options }),
  ];
  for (const solve of solves) {
    check(
      solve,
      data.map(([name, , value]) => [name, { [name]: value }]),
      data.map(([name, correction, value]) => ({
        corrections: { [correction]: false },
        [name]: value,
      })),
    );
  }
  const solve = (options) => {
    using solution = nav.solveBroadcast({ ...request, ...options });
    return [solution.positionM, solution.rxClockS, solution.residualsM];
  };
  const plain = solve({});
  const corrections = { ionosphere: false, troposphere: false };
  for (const [name, , value] of data)
    assert.deepEqual(solve({ corrections, [name]: value }), plain, name);
  check(
    (options) => nav.solveBroadcast({ ...request, ...options }),
    [["sbasIono", { sbasIono }]],
    [{ corrections, sbasIono }],
  );
  assert.deepEqual(solve({ corrections, sbasIono }), plain);

  check(
    (options) => sp3.solveSppBatch([request, { ...request, corrections }], options),
    [["nequickGArithmetic", { nequickGArithmetic: "fast" }]],
    [{ nequickGArithmetic: "exact" }],
  );
  check(
    (options) => sp3.solveSppBatch([{ ...request, corrections }], options),
    [],
    [{ nequickGArithmetic: "fast" }],
  );
});

test("the output of a function is accepted where it is an input", () => {
  using sp3 = s.loadSp3(fixture("sp3/g02_ecef_two_epoch.sp3"));
  using nav = s.parseRinexNav(fixture("nav/ESBC00DNK_R_20201770000_01D_MN.rnx"));
  using obs = s.parseRinexObs(fixture("obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx"));
  const met = { pressureHpa: 975, temperatureK: 290, relativeHumidity: 0.45 };
  const switches = [true, false, undefined];
  let solved = 0;
  for (const galileoIonosphere of ["gpsKlobuchar", "nequickG"])
    for (const troposphereModel of ["rtklib", "saastamoinenNiell"])
      for (const ionosphere of switches)
        for (const troposphere of switches) {
          const corrections = { ionosphere, troposphere };
          const options = { galileoIonosphere, troposphereModel, corrections };
          // The RTKLIB model does not read the weather.
          if (troposphereModel !== "rtklib" || troposphere === false) options.met = met;
          const rows = s.sppInputsFromRinexObs(nav, obs, options);
          assert.ok(rows.length > 0);
          nav.solveBroadcast(rows[0]).free();
          solved += 1;
          check(
            (call) => call(),
            [],
            [
              () => sp3.solveSpp(rows[0]),
              () => sp3.solveSppBatch(rows),
              () => sp3.solveStatic(rows),
              () => sp3.fde({ ...rows[0], pFa: 1e-3 }),
              () => nav.fde({ ...rows[0], pFa: 1e-3 }),
            ],
          );
        }
  assert.equal(solved, 36);
  check(
    (options) => s.fitSp3PreciseOrbit(sp3, "G02", options),
    [],
    [s.orbitFitOptionsTrustRegion()],
  );
});

test("two statements of one epoch or one probability", () => {
  const samples = [0, 0.25, 0.5].map((day) => ({
    epoch: [2459000.5, day],
    positionTemeKm: [7000, 10 * day, 0],
    velocityTemeKmS: [0, 7.5, 1],
  }));
  check(
    (options) => s.fitTle(samples, options),
    [
      ["epochSampleIndex", { epochJd: [2459000.5, 0], epochSampleIndex: 1 }],
      ["epochSampleIndex", { epochJd: [2459000.5, 0], epochSampleIndex: 7 }],
      ["epochSampleIndex", { epoch: "last", epochSampleIndex: 0 }],
    ],
    [
      { epochJd: [2459000.5, 0.25], epochSampleIndex: 1 },
      { epoch: "first", epochSampleIndex: 0 },
      { epoch: "last", epochSampleIndex: 2 },
      { epoch: "last", epochJd: [2459000.5, 0.5] },
    ],
  );
  const vertices = vec(0, 0, 0, 0.01, 0.01, 0.01);
  check(
    (options) =>
      s.geofenceContainmentProbability(vertices, 0.001, 0.002, 0, {
        kind: "cepRadiusM",
        radiusM: 5,
        ...options,
      }),
    [["probability", { probability: 0.9 }]],
    [{ probability: 0.5 }],
  );
});

test("the energy of a transfer without a revolution", () => {
  const position = (deg) => {
    const angle = (deg * Math.PI) / 180;
    return vec(7000 * Math.cos(angle), 7000 * Math.sin(angle), 0);
  };
  check(
    ([energy, revolutions]) =>
      s.lambertBattin(
        position(0),
        position(80),
        vec(0, 7.5, 0),
        20000,
        "short",
        energy,
        revolutions,
      ),
    [["directionOfEnergy", ["high", 0]]],
    [
      ["low", 0],
      ["high", 1],
    ],
  );
});

test("the conical shadow has no shadow of the Moon", () => {
  const force = (options) => {
    const srp = { cr: 1.3, areaToMassM2Kg: 0.02, ...options };
    return propagate({ forceModel: { srp } });
  };
  const shadowFunction = s.ShadowFunction.Conical;
  assert.throws(() => force({ shadowFunction, moonEclipse: true }), {
    name: "TypeError",
    message: /moonEclipse true contradicts ShadowFunction\.Conical/,
  });
  for (const moonEclipse of [false, null, undefined])
    assert.doesNotThrow(() => force({ shadowFunction, moonEclipse }));
  assert.doesNotThrow(() => force({ moonEclipse: true }));
});

test("a component that is off leaves the choice to its second name", () => {
  const position = (forceModel) =>
    propagate({ forceModel, integrator: "dp54", timesS: [0, 6000] }).positionKm;
  const srp = { cr: 1.3, areaToMassM2Kg: 0.05 };
  const field = { maxDegree: 4 };
  assert.deepEqual(position({ solarRadiationPressure: false, srp }), position({ srp }));
  assert.deepEqual(
    position({ geopotential: "none", sphericalHarmonic: field }),
    position({ sphericalHarmonic: field }),
  );
  assert.deepEqual(
    position({ sphericalHarmonic: false, geopotential: field }),
    position({ sphericalHarmonic: field }),
  );
  assert.notDeepEqual(position({ srp }), position({}));
});
