import { test } from "node:test";
import assert from "node:assert/strict";

import {
  EphemerisSource,
  TimeScale,
  Tle,
  fitPiecewiseReducedOrbitSp3,
  fitPiecewiseReducedOrbitTle,
  fitReducedOrbit,
  fitReducedOrbitSp3,
  fitReducedOrbitTle,
  gcrsToItrs,
  loadSp3,
} from "@neilberkman/sidereon";
import { fixture } from "./helpers.mjs";

const BASE = { year: 2020, month: 6, day: 24 };
const NODE_STEP_S = 900;
const FIRST = 4;
const COUNT = 12;

const epochForNode = (i) => {
  const total = i * NODE_STEP_S;
  return {
    ...BASE,
    hour: Math.floor(total / 3600),
    minute: Math.floor((total % 3600) / 60),
    second: 0.0,
  };
};

const sp3Source = () => {
  const sp3 = loadSp3(fixture("sp3/GRG0MGXFIN_20201760000_01D_15M_ORB.SP3"));
  return { sp3, satellite: sp3.satellites.find((s) => s.startsWith("G")) };
};

const sp3Options = () => ({
  t0: epochForNode(FIRST),
  t1: epochForNode(FIRST + COUNT - 1),
  cadenceS: NODE_STEP_S,
  model: "circular_secular",
});

const sp3DriftOptions = () => ({
  t0: epochForNode(FIRST),
  t1: epochForNode(FIRST + COUNT - 1),
  cadenceS: NODE_STEP_S,
  thresholdM: 1.0e8,
});

const TLE_L1 = "1 25544U 98067A   18184.80969102  .00001614  00000-0  31745-4 0  9993";
const TLE_L2 = "2 25544  51.6414 295.8524 0003435 262.6267 204.2868 15.54005638121106";

const tleWindow = {
  t0: { year: 2018, month: 7, day: 3, hour: 20, minute: 0, second: 0.0 },
  t1: { year: 2018, month: 7, day: 3, hour: 21, minute: 0, second: 0.0 },
  cadenceS: 600,
};

const finiteDrift = (drift, requested) => {
  assert.equal(drift.requestedSamples, requested);
  assert.equal(drift.usedSamples, requested);
  assert.equal(drift.errorsM.length, requested);
  assert.ok(drift.errorsM.every(Number.isFinite));
  assert.ok(Number.isFinite(drift.maxM));
  assert.ok(Number.isFinite(drift.rmsM));
};

test("source-backed reduced-orbit fit and drift sample SP3 and TLE sources", () => {
  const { sp3, satellite } = sp3Source();
  const fit = fitReducedOrbitSp3(sp3, satellite, sp3Options());
  assert.equal(fit.requestedSamples, COUNT);
  assert.equal(fit.usedSamples, COUNT);
  assert.equal(fit.orbit.model, "circular_secular");
  finiteDrift(fit.orbit.driftSp3(sp3, satellite, sp3DriftOptions()), COUNT);

  const piecewiseFit = fitPiecewiseReducedOrbitSp3(sp3, satellite, {
    ...sp3Options(),
    segmentSeconds: 5400,
  });
  assert.equal(piecewiseFit.requestedSamples, COUNT);
  assert.equal(piecewiseFit.orbit.model, "circular_secular");
  assert.ok(piecewiseFit.orbit.segmentCount >= 1);
  finiteDrift(piecewiseFit.orbit.driftSp3(sp3, satellite, sp3DriftOptions()), COUNT);

  const tle = new Tle(TLE_L1, TLE_L2, "afspc");
  const tleFit = fitReducedOrbitTle(tle, { ...tleWindow, model: "circular_secular" });
  assert.equal(tleFit.requestedSamples, 7);
  assert.ok(tleFit.usedSamples >= 4);
  finiteDrift(tleFit.orbit.driftTle(tle, { ...tleWindow, thresholdM: 1.0e9 }), 7);

  const tlePiecewiseFit = fitPiecewiseReducedOrbitTle(tle, {
    ...tleWindow,
    model: "circular_secular",
    segmentSeconds: 1800,
  });
  assert.equal(tlePiecewiseFit.requestedSamples, 7);
  assert.ok(tlePiecewiseFit.orbit.segmentCount >= 1);
  finiteDrift(tlePiecewiseFit.orbit.driftTle(tle, { ...tleWindow, thresholdM: 1.0e9 }), 7);
});

test("drift can reuse the orbit after a refused option or a failed property read", () => {
  const { sp3, satellite } = sp3Source();
  using product = sp3;
  using fit = fitReducedOrbitSp3(product, satellite, sp3Options());
  using orbit = fit.orbit;
  const cause = new RangeError("cadence unavailable");
  const options = {
    get cadenceS() {
      throw cause;
    },
  };
  assert.throws(() => orbit.driftSp3(product, satellite, []), /options must be an object/);
  assert.throws(
    () => orbit.driftSp3(product, satellite, { ...sp3DriftOptions(), t1: [] }),
    /t1 must be an object, got an array/,
  );
  assert.throws(
    () => orbit.driftSp3(product, satellite, options),
    (e) => e === cause,
  );
  finiteDrift(orbit.driftSp3(product, satellite, sp3DriftOptions()), COUNT);
});

test("sample-backed reduced-orbit fits report plane, node and UT1 failures", () => {
  const model = "circular_secular";
  const zeroSamples = Array.from({ length: 4 }, (_, index) => ({
    epoch: epochForNode(index),
    xM: 0,
    yM: 0,
    zM: 0,
  }));
  assert.throws(
    () => fitReducedOrbit(zeroSamples, TimeScale.Utc, model),
    reducedError({ kind: "singularPlaneFit" }),
  );

  const equatorialGcrs = Float64Array.of(7000, 0, 0, 0, 7000, 0, -7000, 0, 0, 0, -7000, 0);
  const startUs = BigInt(Date.UTC(2020, 5, 24)) * 1000n;
  const epochsUs = BigInt64Array.from(
    zeroSamples.map((_, index) => startUs + BigInt(index * NODE_STEP_S) * 1_000_000n),
  );
  const ecef = gcrsToItrs(equatorialGcrs, epochsUs, false);
  const equatorialSamples = zeroSamples.map(({ epoch }, index) => ({
    epoch,
    xM: 1000 * ecef[index * 3],
    yM: 1000 * ecef[index * 3 + 1],
    zM: 1000 * ecef[index * 3 + 2],
  }));
  assert.throws(
    () => fitReducedOrbit(equatorialSamples, TimeScale.Utc, model),
    reducedError({ kind: "raanAmbiguous" }),
  );

  const futureSamples = zeroSamples.map((sample) => ({
    ...sample,
    epoch: { ...sample.epoch, year: 2099 },
  }));
  assert.throws(
    () => fitReducedOrbit(futureSamples, TimeScale.Utc, model),
    reducedError({ kind: "ut1OutsideCoverage", reason: "afterCoverage" }),
  );
});

test("source and piecewise drift preserve typed reduced-orbit errors", () => {
  const { sp3, satellite } = sp3Source();
  try {
    using fit = fitReducedOrbitSp3(sp3, satellite, sp3Options());
    using orbit = fit.orbit;
    using piecewiseFit = fitPiecewiseReducedOrbitSp3(sp3, satellite, {
      ...sp3Options(),
      segmentSeconds: 5400,
    });
    using piecewise = piecewiseFit.orbit;
    const refuse = reducedError({
      kind: "invalidInput",
      field: "threshold_m",
      reason: "must be finite",
    });
    assert.throws(() => orbit.drift([], Number.NaN), refuse);
    assert.throws(() => piecewise.drift([], Number.NaN), refuse);
    const options = { ...sp3DriftOptions(), thresholdM: Number.NaN };
    assert.throws(() => orbit.driftSp3(sp3, satellite, options), refuse);
    assert.throws(() => piecewise.driftSp3(sp3, satellite, options), refuse);
  } finally {
    sp3.free();
  }
});

function reducedError(detail) {
  return (error) => {
    assert.equal(error.name, "ReducedOrbitError");
    assert.equal(error.kind, detail.kind);
    assert.deepEqual(error.detail, detail);
    return true;
  };
}

test("a failed source conversion releases both kinds of orbit", () => {
  using tle = new Tle(TLE_L1, TLE_L2, "afspc");
  const options = { ...tleWindow, model: "circular_secular" };
  using whole = fitReducedOrbitTle(tle, options);
  using parts = fitPiecewiseReducedOrbitTle(tle, { ...options, segmentSeconds: 1800 });
  const cause = new Error("source unavailable");
  const drift = { ...tleWindow, thresholdM: 1e8 };
  for (const fit of [whole, parts]) {
    using orbit = fit.orbit;
    const source = {
      asEphemerisSource: () =>
        new Proxy(
          {},
          {
            getPrototypeOf() {
              throw cause;
            },
          },
        ),
    };
    assert.throws(
      () => orbit.driftSource(source, drift),
      (err) => err === cause,
    );
    assert.throws(
      () => orbit.driftSourceWithValidity(source, drift),
      (err) => err === cause,
    );
    const fail = () => {
      throw cause;
    };
    const broken = Object.create(EphemerisSource.prototype, {
      __destroy_into_raw: { value: fail },
    });
    const call = (value = broken) => orbit.driftSource({ asEphemerisSource: () => value }, drift);
    assert.throws(call, { name: "TypeError", message: /source must be/ });
    assert.throws(
      () => call(new Proxy(broken, { get: fail })),
      (err) => err === cause,
    );
    const unwrap = EphemerisSource.__unwrap;
    try {
      EphemerisSource.__unwrap = fail;
      assert.throws(call, (err) => err === cause);
    } finally {
      EphemerisSource.__unwrap = unwrap;
    }
    finiteDrift(orbit.driftTle(tle, drift), 7);
  }
});
