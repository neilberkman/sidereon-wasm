// Bit-exact verification for 4.7 terrain_horizon, geoid, geodesic, and plate motion APIs.

import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

import * as s from "../pkg-node/sidereon.js";
import { f64Bits, fixtureJson } from "./helpers.mjs";

const f64Hex = (x) => f64Bits(x).toString(16).padStart(16, "0");
const f64HexArray = (arr) => Array.from(arr, f64Hex);
const readFixture = (rel) => readFileSync(new URL(`./fixtures/${rel}`, import.meta.url));
const hexToBytes = (hex) => {
  const out = new Uint8Array(hex.length / 2);
  for (let i = 0; i < out.length; i += 1) {
    out[i] = parseInt(hex.slice(i * 2, i * 2 + 2), 16);
  }
  return out;
};

function assertMaskMatches(mask, expected, label) {
  assert.equal(mask.length, expected.len, `${label}: len`);
  assert.equal(mask.isEmpty, expected.len === 0, `${label}: isEmpty`);
  assert.deepEqual(f64HexArray(mask.observerEcefM), expected.observerEcefMHex, `${label}: ecef`);
  using geo = mask.observerGeodetic;
  assert.deepEqual(
    [f64Hex(geo.latRad), f64Hex(geo.lonRad), f64Hex(geo.heightM)],
    expected.observerGeodeticHex,
    `${label}: geodetic`,
  );
  const sectors = mask.sectors;
  assert.equal(sectors.length, expected.sectors.length, `${label}: sectors.length`);
  const azDeg = mask.azimuthsDeg;
  const azRad = mask.azimuthsRad;
  const elRad = mask.elevationsRad;
  const elDeg = mask.elevationsDeg;
  const ranges = mask.rangesM;
  const hRanges = mask.horizontalRangesM;
  for (let i = 0; i < sectors.length; i += 1) {
    const sec = sectors[i];
    const exp = expected.sectors[i];
    assert.equal(f64Hex(sec.azimuthDeg), exp.azimuthDegHex, `${label}[${i}].azDeg`);
    assert.equal(f64Hex(azDeg[i]), exp.azimuthDegHex, `${label}[${i}].azimuthsDeg`);
    assert.equal(f64Hex(azRad[i]), exp.azimuthRadHex, `${label}[${i}].azimuthsRad`);
    assert.equal(sec.status.kind, exp.kind, `${label}[${i}].kind`);
    if (exp.kind === "known") {
      assert.equal(sec.isKnown, true);
      assert.equal(f64Hex(sec.elevationRad), exp.elevationRadHex, `${label}[${i}].elRad`);
      assert.equal(f64Hex(elRad[i]), exp.elevationRadHex, `${label}[${i}].elevationsRad`);
      assert.equal(f64Hex(elDeg[i]), exp.elevationDegHex, `${label}[${i}].elevationsDeg`);
      assert.equal(f64Hex(ranges[i]), exp.rangeMHex, `${label}[${i}].rangesM`);
      assert.equal(f64Hex(hRanges[i]), exp.horizontalRangeMHex, `${label}[${i}].hRanges`);
    } else {
      assert.equal(sec.isKnown, false);
      assert.deepEqual(sec.unknownReason, exp.reason, `${label}[${i}].reason`);
      assert.ok(Number.isNaN(elRad[i]));
      assert.ok(Number.isNaN(elDeg[i]));
      assert.ok(Number.isNaN(ranges[i]));
      assert.ok(Number.isNaN(hRanges[i]));
    }
  }
}

// --- 1. terrain_horizon -----------------------------------------------------

test("terrain_horizon: all station forms, policies, geoid no-data, and verdicts match engine bits", () => {
  const fx = fixtureJson("v470_goldens.json").terrainHorizon;
  using terrain = s.MmapTerrain.fromBytes(hexToBytes(fx.dtedStoreHex));

  const optsDeg = {
    azimuthStepDeg: 45.0,
    minRangeM: 500.0,
    maxRangeM: 5_000.0,
    rangeStepM: 500.0,
    antennaHeightM: 10.0,
    interpolation: "bilinear",
    coverage: s.HorizonCoveragePolicy.RequireComplete,
  };

  // TerrainSurfaceDeg via handle (non-consuming) and plain object.
  using stDeg = s.HorizonStation.terrainSurfaceDeg(36.5, -106.0);
  assert.equal(stDeg.kind, "terrainSurfaceDeg");
  using maskDeg = s.HorizonMask.compute(terrain, stDeg, optsDeg);
  assertMaskMatches(maskDeg, fx.maskDeg, "maskDeg");
  using maskDegObj = s.horizonMask(
    terrain,
    { kind: "terrainSurfaceDeg", latDeg: 36.5, lonDeg: -106.0 },
    optsDeg,
  );
  assertMaskMatches(maskDegObj, fx.maskDeg, "maskDegObj");
  assert.equal(stDeg.kind, "terrainSurfaceDeg"); // handle still live

  // TerrainSurface (rad) with NearestPosting.
  using stRad = s.HorizonStation.terrainSurfaceRad(
    (36.5 * Math.PI) / 180.0,
    (-106.0 * Math.PI) / 180.0,
  );
  using maskRad = s.horizonMask(terrain, stRad, { ...optsDeg, interpolation: "nearestPosting" });
  assertMaskMatches(maskRad, fx.maskRad, "maskRad");

  // Geodetic station (both HorizonStation.geodetic and Wgs84Geodetic handle).
  using wgs = new s.Wgs84Geodetic((36.5 * Math.PI) / 180.0, (-106.0 * Math.PI) / 180.0, 2500.0);
  using maskGeo = s.HorizonMask.compute(terrain, wgs, optsDeg);
  assertMaskMatches(maskGeo, fx.maskGeo, "maskGeo");

  // ITRF station (ItrfPositionM handle).
  const obs = maskGeo.observerEcefM;
  using itrf = new s.ItrfPositionM(obs[0], obs[1], obs[2]);
  using maskItrf = s.HorizonMask.compute(terrain, itrf, optsDeg);
  assertMaskMatches(maskItrf, fx.maskItrf, "maskItrf");

  // Verdicts and sector lookup.
  const verdictName = (v) => s.HorizonVerdict[v];
  assert.equal(verdictName(maskDeg.verdictDeg(45.0, 60.0)), fx.verdictDegClear);
  assert.equal(verdictName(maskDeg.verdictDeg(45.0, -45.0)), fx.verdictDegBlocked);
  assert.equal(
    verdictName(maskDeg.verdictForTarget(Float64Array.from(fx.targetHighEcefM))),
    fx.targetHighVerdict,
  );
  using lowTarget = new s.ItrfPositionM(...fx.targetLowEcefM);
  assert.equal(verdictName(maskDeg.verdictForTarget(lowTarget)), fx.targetLowVerdict);
  assert.equal(maskDeg.sectorAt(0).azimuthDeg, 0);
  assert.equal(maskDeg.sectorAtAzimuthDeg(45.0).azimuthDeg, 45.0);
  assert.throws(() => maskDeg.sectorAt(999), RangeError);
  assert.throws(() => maskDeg.sectorAt(-1), RangeError);

  // AllowPartial vs RequireComplete across missing tile boundary.
  using stEdge = s.HorizonStation.terrainSurfaceDeg(36.99, -106.0);
  const partialOpts = {
    azimuthStepDeg: 90.0,
    minRangeM: 500.0,
    maxRangeM: 4_000.0,
    rangeStepM: 1_000.0,
    antennaHeightM: 10.0,
    interpolation: "bilinear",
    coverage: s.HorizonCoveragePolicy.AllowPartial,
  };
  using maskPartial = s.HorizonMask.compute(terrain, stEdge, partialOpts);
  assertMaskMatches(maskPartial, fx.maskPartialTile, "maskPartialTile");
  assert.equal(verdictName(maskPartial.verdictDeg(0.0, 10.0)), fx.verdictPartialNorth);

  assert.throws(
    () =>
      s.HorizonMask.compute(terrain, stEdge, {
        ...partialOpts,
        coverage: s.HorizonCoveragePolicy.RequireComplete,
      }),
    (e) => e.name === "HorizonMaskError" && e.detail.kind === "missingTile",
  );

  // Custom GeoidGrid with no-data cells: AllowPartial -> Unknown(geoidNoData),
  // RequireComplete -> HorizonMaskError(geoidNoData), and station over no-data -> stationGeoidNoData.
  using nodataGrid = s.GeoidGrid.fromSamples(
    {
      latMinDeg: 36.0,
      lonMinDeg: -107.0,
      dlatDeg: 0.5,
      dlonDeg: 0.5,
      nLat: 3,
      nLon: 3,
      reference: s.GeoidReference.egm96(),
    },
    Float64Array.from([-20.0, -20.5, -21.0, -20.2, -20.7, -21.2, -20.4, -20.9, -9999.0]),
    -9999.0,
  );
  const nodataOpts = {
    azimuthStepDeg: 90.0,
    minRangeM: 5_000.0,
    maxRangeM: 25_000.0,
    rangeStepM: 5_000.0,
    earthModel: nodataGrid,
    coverage: s.HorizonCoveragePolicy.AllowPartial,
  };
  using maskGeoidNd = s.HorizonMask.compute(
    terrain,
    { kind: "terrainSurfaceDeg", latDeg: 36.4, lonDeg: -106.4 },
    nodataOpts,
  );
  assertMaskMatches(maskGeoidNd, fx.maskGeoidNodata, "maskGeoidNodata");
  assert.equal(nodataGrid.hasNodata, true); // non-consuming

  assert.throws(
    () =>
      s.HorizonMask.compute(
        terrain,
        { kind: "terrainSurfaceDeg", latDeg: 36.4, lonDeg: -106.4 },
        { ...nodataOpts, coverage: s.HorizonCoveragePolicy.RequireComplete },
      ),
    (e) => e.name === "HorizonMaskError" && e.detail.kind === "geoidNoData",
  );
  assert.throws(
    () =>
      s.HorizonMask.compute(
        terrain,
        { kind: "terrainSurfaceDeg", latDeg: 36.8, lonDeg: -106.1 },
        nodataOpts,
      ),
    (e) => e.name === "HorizonMaskError" && e.detail.kind === "stationGeoidNoData",
  );
  assert.throws(() => s.HorizonMask.compute(terrain, stDeg, { ...optsDeg, badKey: 1 }), TypeError);
});

// --- 2. geoid ---------------------------------------------------------------

test("geoid: .gtx, NOAA .bin, ISG 2.0, fromSamples, interpolations, no-data, and frame checks match engine bits", () => {
  const fx = fixtureJson("v470_goldens.json").geoid;

  // Constants and embedded egm96Grid.
  assert.equal(s.projGtxNodata(), fx.constants.projGtxNodata);
  assert.equal(s.ngsBinNodata(), fx.constants.ngsBinNodata);
  assert.equal(s.ngsBinNodataNeg(), fx.constants.ngsBinNodataNeg);
  assert.equal(s.geoidLengthUnitToMetersFactor(s.GeoidLengthUnit.Feet), 0.3048);

  using egm = s.egm96Grid();
  assert.equal(egm.nLat, fx.egm96Grid.nLat);
  assert.equal(egm.nLon, fx.egm96Grid.nLon);
  assert.equal(
    f64Hex(egm.undulationCheckedDeg(40.015, -105.2705, s.GeoidInterpolation.Bilinear)),
    fx.egm96Grid.boulderUndulationHex,
  );
  assert.equal(
    f64Hex(
      egm.orthometricHeightCheckedDeg(
        1655.0,
        40.015,
        -105.2705,
        "wgs84",
        s.GeoidInterpolation.Bilinear,
      ),
    ),
    fx.egm96Grid.boulderOrthoHex,
  );
  assert.equal(
    f64Hex(
      egm.ellipsoidalHeightCheckedDeg(
        1670.0,
        40.015,
        -105.2705,
        { kind: "wgs84" },
        s.GeoidInterpolation.Bilinear,
      ),
    ),
    fx.egm96Grid.boulderEllipHex,
  );

  // PROJ .gtx & NOAA .bin (LE + BE) on PRVI.
  using gtxPrvi = s.GeoidGrid.fromProjGtx(readFixture("geoid/geoid18_prvi_window.gtx"));
  using refPrvi = s.GeoidReference.geoid18Prvi();
  using binPrviLe = s.GeoidGrid.fromNgsBinWithReference(
    readFixture("geoid/geoid18_prvi_window_le.bin"),
    refPrvi,
  );
  using binPrviBe = s.GeoidGrid.fromNgsBinWithReference(
    readFixture("geoid/geoid18_prvi_window_be.bin"),
    refPrvi,
  );
  assert.equal(binPrviLe.equals(binPrviBe), false); // Format_pc vs Format_unix differ by <=0.05 mm
  assert.ok(Math.abs(binPrviLe.sampleM(0, 0) - binPrviBe.sampleM(0, 0)) < 1.0e-4);
  assert.equal(binPrviLe.withReference(refPrvi).equals(binPrviLe), true);
  assert.equal(binPrviLe.withReference(s.GeoidReference.unspecified()).equals(binPrviLe), false);
  assert.equal(binPrviLe.reference.equals(refPrvi), true);
  assert.equal(
    f64Hex(
      gtxPrvi.undulationCheckedDeg(fx.prvi.latDeg, fx.prvi.lonDeg, s.GeoidInterpolation.Bilinear),
    ),
    fx.prvi.gtxBilinearHex,
  );
  assert.equal(
    f64Hex(
      gtxPrvi.undulationCheckedDeg(
        fx.prvi.latDeg,
        fx.prvi.lonDeg,
        s.GeoidInterpolation.BilinearProjFused,
      ),
    ),
    fx.prvi.gtxFusedHex,
  );
  assert.equal(
    f64Hex(binPrviLe.undulationBiquadraticDeg(fx.prvi.latDeg, fx.prvi.lonDeg)),
    fx.prvi.binLeBiquadHex,
  );
  assert.equal(
    f64Hex(binPrviBe.undulationBiquadraticDeg(fx.prvi.latDeg, fx.prvi.lonDeg)),
    fx.prvi.binBeBiquadHex,
  );
  assert.equal(
    f64Hex(binPrviLe.undulationNgsIntgDeg(fx.prvi.latDeg, fx.prvi.lonDeg)),
    fx.prvi.binLeIntgHex,
  );
  assert.equal(
    f64Hex(
      binPrviLe.undulationNgsIntgRad(
        (fx.prvi.latDeg * Math.PI) / 180.0,
        (fx.prvi.lonDeg * Math.PI) / 180.0,
      ),
    ),
    fx.prvi.binLeIntgRadHex,
  );
  assert.equal(
    f64Hex(
      binPrviLe.orthometricHeightCheckedDeg(
        100.0,
        fx.prvi.latDeg,
        fx.prvi.lonDeg,
        "nad83_2011",
        s.GeoidInterpolation.NgsIntgSpline,
      ),
    ),
    fx.prvi.binLeOrthoNad83Hex,
  );
  assert.equal(
    f64Hex(
      binPrviLe.ellipsoidalHeightCheckedDeg(
        140.0,
        fx.prvi.latDeg,
        fx.prvi.lonDeg,
        "nad83_2011",
        s.GeoidInterpolation.NgsIntgSpline,
      ),
    ),
    fx.prvi.binLeEllipNad83Hex,
  );

  // Frame mismatch refusal (NAD83(2011) grid vs WGS84) and unspecified grid frame refusal.
  assert.throws(
    () =>
      binPrviLe.orthometricHeightCheckedDeg(
        100.0,
        fx.prvi.latDeg,
        fx.prvi.lonDeg,
        "wgs84",
        s.GeoidInterpolation.NgsIntgSpline,
      ),
    (e) =>
      e.name === "GeoidLookupError" &&
      e.detail.kind === "referenceFrameMismatch" &&
      e.detail.gridFrame.kind === "nad83_2011" &&
      e.detail.coordinateFrame.kind === "wgs84",
  );
  assert.throws(
    () => gtxPrvi.checkFrameCompatibility("wgs84"),
    (e) => e.name === "GeoidLookupError" && e.detail.kind === "unspecifiedGridFrame",
  );

  // Alaska antimeridian and RAF18 Greenwich.
  using gtxAk = s.GeoidGrid.fromProjGtx(readFixture("geoid/geoid12b_alaska_antimeridian.gtx"));
  using binAk = s.GeoidGrid.fromNgsBinWithReference(
    readFixture("geoid/geoid12b_alaska_antimeridian_le.bin"),
    s.GeoidReference.geoid12bAlaska(),
  );
  assert.equal(
    f64Hex(
      gtxAk.undulationCheckedDeg(fx.alaska.latDeg, fx.alaska.lonDeg, s.GeoidInterpolation.Bilinear),
    ),
    fx.alaska.gtxBilinearHex,
  );
  assert.equal(
    f64Hex(binAk.undulationBiquadraticDeg(fx.alaska.latDeg, fx.alaska.lonDeg)),
    fx.alaska.binBiquadHex,
  );
  assert.equal(
    f64Hex(binAk.undulationNgsIntgDeg(fx.alaska.latDeg, fx.alaska.lonDeg)),
    fx.alaska.binIntgHex,
  );

  using gtxRaf = s.GeoidGrid.fromProjGtx(readFixture("geoid/raf18_greenwich_window.gtx"));
  assert.equal(
    f64Hex(
      gtxRaf.undulationCheckedDeg(fx.raf18.latDeg, fx.raf18.lonDeg, s.GeoidInterpolation.Bilinear),
    ),
    fx.raf18.bilinearHex,
  );
  assert.equal(
    f64Hex(gtxRaf.undulationBiquadraticDeg(fx.raf18.latDeg, fx.raf18.lonDeg)),
    fx.raf18.biquadHex,
  );

  // NRCan no-data: checked throws GeoidLookupError(noData), orGap returns undefined.
  using gtxNd = s.GeoidGrid.fromProjGtx(readFixture("geoid/nrcan_ht2_nodata_window.gtx"));
  assert.equal(gtxNd.hasNodata, true);
  assert.equal(gtxNd.nodataCount, fx.nrcanNodata.nodataCount);
  assert.throws(
    () =>
      gtxNd.undulationCheckedDeg(
        fx.nrcanNodata.nodataLatDeg,
        fx.nrcanNodata.nodataLonDeg,
        s.GeoidInterpolation.Bilinear,
      ),
    (e) => e.name === "GeoidLookupError" && e.detail.kind === "noData",
  );
  assert.equal(
    gtxNd.undulationOrGapDeg(
      fx.nrcanNodata.nodataLatDeg,
      fx.nrcanNodata.nodataLonDeg,
      s.GeoidInterpolation.Bilinear,
    ),
    undefined,
  );

  // ISG 2.0 (DMS + deg).
  using isgDms = s.GeoidGrid.fromIsg(readFixture("geoid/colfftwg2020_dms_window.isg"));
  using isgDeg = s.GeoidGrid.fromIsg(readFixture("geoid/qgeoidcol2023_deg_window.isg"));
  assert.equal(isgDms.reference.modelName, fx.isgDms.modelName);
  assert.equal(
    f64Hex(
      isgDms.undulationCheckedDeg(
        fx.isgDms.latDeg,
        fx.isgDms.lonDeg,
        s.GeoidInterpolation.Bilinear,
      ),
    ),
    fx.isgDms.bilinearHex,
  );
  assert.equal(
    f64Hex(isgDms.undulationBiquadraticDeg(fx.isgDms.latDeg, fx.isgDms.lonDeg)),
    fx.isgDms.biquadHex,
  );
  assert.equal(isgDeg.reference.modelName, fx.isgDeg.modelName);
  assert.equal(
    f64Hex(
      isgDeg.undulationCheckedDeg(
        fx.isgDeg.latDeg,
        fx.isgDeg.lonDeg,
        s.GeoidInterpolation.Bilinear,
      ),
    ),
    fx.isgDeg.bilinearHex,
  );
  assert.equal(
    f64Hex(isgDeg.undulationNgsIntgDeg(fx.isgDeg.latDeg, fx.isgDeg.lonDeg)),
    fx.isgDeg.intgHex,
  );

  // fromSamples (CellCentered, NorthToSouth, Feet, nodata=-999, custom Named datum).
  using cellGrid = s.GeoidGrid.fromSamples(
    {
      latMinDeg: 40.0,
      lonMinDeg: -105.0,
      dlatDeg: 1.0,
      dlonDeg: 1.0,
      nLat: 3,
      nLon: 3,
      registration: s.GridRegistration.CellCentered,
      rowOrder: s.GridRowOrder.NorthToSouth,
      unit: s.GeoidLengthUnit.Feet,
      reference: {
        referenceFrame: "itrf2020",
        verticalDatum: { kind: "named", name: "TEST-DATUM" },
      },
    },
    Float64Array.from([70.0, 80.0, 90.0, 40.0, 50.0, 60.0, 10.0, 20.0, -999.0]),
    -999.0,
  );
  assert.equal(cellGrid.registration, s.GridRegistration.CellCentered);
  assert.equal(cellGrid.nodeLatMinDeg, fx.cellCentered.nodeLatMinDeg);
  assert.equal(cellGrid.nodeLonMinDeg, fx.cellCentered.nodeLonMinDeg);
  assert.equal(cellGrid.nodataCount, fx.cellCentered.nodataCount);
  assert.equal(cellGrid.isNodata(0, 2), true);
  assert.equal(cellGrid.sampleM(0, 2), undefined);
  assert.equal(cellGrid.sampleM(99, 99), undefined);
  assert.equal(
    f64Hex(cellGrid.undulationCheckedDeg(42.0, -104.0, s.GeoidInterpolation.Bilinear)),
    fx.cellCentered.nwCellBilinearHex,
  );
  assert.equal(
    f64Hex(
      cellGrid.orthometricHeightCheckedDeg(
        50.0,
        42.0,
        -104.0,
        s.geoidReferenceFrameFromTerrestrialFrame(s.TerrestrialFrame.Itrf2020),
        s.GeoidInterpolation.Bilinear,
      ),
    ),
    fx.cellCentered.nwCellOrthoItrf2020Hex,
  );
  assert.equal(
    cellGrid.orthometricHeightOrGapDeg(
      50.0,
      40.6,
      -102.6,
      "itrf2020",
      s.GeoidInterpolation.Bilinear,
    ),
    undefined,
  );
  assert.deepEqual(s.geoidReferenceFrameParseLabel("NAD 83(2011)"), { kind: "nad83_2011" });
  assert.equal(
    s.geoidReferenceFrameMatches(
      { kind: "named", name: " Test " },
      { kind: "named", name: "test" },
    ),
    true,
  );
  assert.throws(() => cellGrid.checkFrameCompatibility("notAValidFrame"), TypeError);
  assert.throws(
    () =>
      s.GeoidGrid.fromSamples(
        { latMinDeg: 0, lonMinDeg: 0, dlatDeg: 1, dlonDeg: 1, nLat: 2, nLon: 2, badField: 1 },
        Float64Array.from([1, 2, 3, 4]),
      ),
    TypeError,
  );
});

// --- 3. geodesic ------------------------------------------------------------

test("geodesic: GeodesicEllipsoid, GeodesicPolygon, polylines, holes, and testPoint/testEdge match engine bits", () => {
  const fx = fixtureJson("v470_goldens.json").geodesic;

  using grs80 = s.GeodesicEllipsoid.grs80();
  using sphere = s.GeodesicEllipsoid.sphere(6_371_000.0);
  using prolate = new s.GeodesicEllipsoid(6_378_137.0, -0.01);

  assert.equal(f64Hex(grs80.polarRadiusM), fx.grs80.polarRadiusMHex);
  assert.equal(f64Hex(grs80.totalAreaM2), fx.grs80.totalAreaM2Hex);
  const grsInv = grs80.inverse(40.64, -73.78, 1.36, 103.99);
  assert.equal(f64Hex(grsInv.s12M), fx.grs80.invS12MHex);
  assert.equal(f64Hex(grsInv.azi1Deg), fx.grs80.invAzi1DegHex);
  assert.equal(f64Hex(grsInv.azi2Deg), fx.grs80.invAzi2DegHex);
  const grsDir = grs80.direct(40.64, -73.78, 15.0, 5_000_000.0);
  assert.equal(f64Hex(grsDir.lat2Deg), fx.grs80.dirLat2DegHex);
  assert.equal(f64Hex(grsDir.lon2Deg), fx.grs80.dirLon2DegHex);
  assert.equal(f64Hex(grsDir.azi2Deg), fx.grs80.dirAzi2DegHex);

  assert.equal(f64Hex(sphere.inverse(0.0, 0.0, 0.0, 90.0).s12M), fx.sphere.invS12MHex);
  assert.equal(f64Hex(sphere.totalAreaM2), fx.sphere.totalAreaM2Hex);
  assert.equal(f64Hex(prolate.polarRadiusM), fx.prolate.polarRadiusMHex);
  assert.equal(f64Hex(prolate.inverse(10.0, 20.0, -30.0, 140.0).s12M), fx.prolate.invS12MHex);

  const octant = Float64Array.from([0.0, 0.0, 0.0, 90.0, 90.0, 0.0]);
  const wgsOct = s.geodesicPolygonAreaPerimeter(octant);
  assert.equal(wgsOct.vertices, fx.wgs84Octant.vertices);
  assert.equal(f64Hex(wgsOct.perimeterM), fx.wgs84Octant.perimeterMHex);
  assert.equal(f64Hex(wgsOct.areaM2), fx.wgs84Octant.areaM2Hex);

  const wgsOctOpt = s.geodesicPolygonAreaPerimeterWith(octant, { reverse: true, signed: false });
  assert.equal(f64Hex(wgsOctOpt.areaM2), fx.wgs84Octant.revUnsignedAreaM2Hex);

  const line = s.geodesicPolylineLength(Float64Array.from([0.0, 0.0, 0.0, 1.0, 1.0, 1.0]));
  assert.equal(line.vertices, fx.wgs84Polyline.vertices);
  assert.equal(line.areaM2, null);
  assert.equal(f64Hex(line.perimeterM), fx.wgs84Polyline.perimeterMHex);

  const outer = Float64Array.from([0.0, 0.0, 0.0, 2.0, 2.0, 2.0, 2.0, 0.0]);
  const hole = Float64Array.from([0.5, 0.5, 1.5, 0.5, 1.5, 1.5, 0.5, 1.5]);
  const wh = s.geodesicPolygonWithHolesAreaPerimeter(outer, [hole]);
  assert.equal(f64Hex(wh.exteriorAreaM2), fx.wgs84WithHoles.exteriorAreaM2Hex);
  assert.equal(f64Hex(wh.holesAreaM2), fx.wgs84WithHoles.holesAreaM2Hex);
  assert.equal(f64Hex(wh.areaM2), fx.wgs84WithHoles.areaM2Hex);
  assert.equal(f64Hex(wh.perimeterM), fx.wgs84WithHoles.perimeterMHex);
  const whRev = s.geodesicPolygonWithHolesAreaPerimeterWith(outer, [hole], {
    reverse: true,
    signed: true,
  });
  assert.equal(f64Hex(whRev.exteriorAreaM2), fx.wgs84WithHoles.revExteriorAreaM2Hex);

  // Incremental GeodesicPolygon + testPoint + testEdge + addEdge + clear.
  using poly = new s.GeodesicPolygon(grs80);
  assert.equal(poly.count, 0);
  assert.equal(poly.isPolyline, false);
  assert.equal(poly.currentPointDeg, undefined);
  assert.throws(() => poly.addEdge(0.0, 1000.0), RangeError);
  assert.throws(() => poly.testEdge(0.0, 1000.0), RangeError);

  poly.addPoint(0.0, 0.0);
  poly.addPoint(0.0, 90.0);
  const tp = poly.testPoint(90.0, 0.0);
  assert.equal(f64Hex(tp.perimeterM), fx.incrementalGrs80.testPointPerimeterMHex);
  assert.equal(f64Hex(tp.areaM2), fx.incrementalGrs80.testPointAreaM2Hex);
  assert.equal(poly.count, 2); // testPoint did not mutate
  const tpOpt = poly.testPointWith(90.0, 0.0, { reverse: true, signed: false });
  assert.equal(f64Hex(tpOpt.areaM2), fx.incrementalGrs80.testPointOptAreaM2Hex);

  const te = poly.testEdge(0.0, 5_000_000.0);
  assert.equal(f64Hex(te.perimeterM), fx.incrementalGrs80.testEdgePerimeterMHex);
  assert.equal(f64Hex(te.areaM2), fx.incrementalGrs80.testEdgeAreaM2Hex);
  const teOpt = poly.testEdgeWith(0.0, 5_000_000.0, { reverse: true, signed: false });
  assert.equal(f64Hex(teOpt.areaM2), fx.incrementalGrs80.testEdgeOptAreaM2Hex);
  assert.equal(poly.count, 2); // testEdge did not mutate

  poly.addEdge(0.0, 5_000_000.0);
  assert.equal(poly.count, 3);
  const comp = poly.compute();
  assert.equal(f64Hex(comp.perimeterM), fx.incrementalGrs80.afterEdgePerimeterMHex);
  assert.equal(f64Hex(comp.areaM2), fx.incrementalGrs80.afterEdgeAreaM2Hex);
  assert.deepEqual(f64HexArray(poly.currentPointDeg), fx.incrementalGrs80.currentPointHex);

  poly.clear();
  assert.equal(poly.count, 0);
  assert.throws(() => new s.GeodesicEllipsoid(0.0, 0.0), RangeError);
  assert.throws(
    () => s.geodesicPolygonAreaPerimeter(Float64Array.from([0.0, 0.0, 1.0])),
    TypeError,
  );
  assert.throws(() => poly.computeWith({ unknownOption: true }), TypeError);
});

// --- 4. frame_catalog plate motion models -----------------------------------

test("frame_catalog: ITRF2014-PMM and ITRF2020-PMM plate motion models match engine bits", () => {
  const fx = fixtureJson("v470_goldens.json").plateMotion;
  const wtzr = Float64Array.from(fx.wtzrM);
  const alic = Float64Array.from(fx.alicM);

  assert.equal(s.tectonicPlateCode(s.TectonicPlate.Eurasia), "EURA");
  assert.equal(s.tectonicPlateName(s.TectonicPlate.NorthAmerica), "North America");
  assert.equal(s.tectonicPlateFromName("eura"), s.TectonicPlate.Eurasia);
  assert.equal(s.tectonicPlateFromName("North-America"), s.TectonicPlate.NorthAmerica);
  assert.equal(s.tectonicPlateFromName("UNKNOWN"), undefined);
  assert.equal(
    s.plateMotionModelReferenceFrame(s.PlateMotionModel.Itrf2014Pmm),
    s.TerrestrialFrame.Itrf2014,
  );
  assert.equal(
    s.plateMotionModelReferenceFrame(s.PlateMotionModel.Itrf2020Pmm),
    s.TerrestrialFrame.Itrf2020,
  );
  assert.equal(s.itrf2014PmmPoles().length, fx.itrf2014PoleCount);
  assert.equal(s.itrf2020PmmPoles().length, fx.itrf2020PoleCount);
  assert.equal(s.plateMotionOriginRateBias(s.PlateMotionModel.Itrf2014Pmm), null);
  assert.equal(s.plateMotionOriginRateBias(s.PlateMotionModel.Itrf2020PmmRotationOnly), null);

  const orb = s.itrf2020PmmOriginRateBias();
  assert.deepEqual(f64HexArray(orb.translationMPerYear), fx.orbTranslationMPerYearHex);
  const euraPole = s.plateRotationPole(s.TectonicPlate.Eurasia, s.PlateMotionModel.Itrf2020Pmm);
  assert.deepEqual(f64HexArray(euraPole.omegaRadPerYear), fx.eura2020OmegaRadPerYearHex);
  // Amuria exists in ITRF2020-PMM but not in ITRF2014-PMM.
  assert.equal(s.plateRotationPole(s.TectonicPlate.Amuria, s.PlateMotionModel.Itrf2014Pmm), null);
  assert.throws(
    () => s.plateVelocity(wtzr, s.TectonicPlate.Amuria, s.PlateMotionModel.Itrf2014Pmm),
    RangeError,
  );

  assert.deepEqual(
    f64HexArray(s.plateVelocity(wtzr, s.TectonicPlate.Eurasia, s.PlateMotionModel.Itrf2020Pmm)),
    fx.velWtzr2020Hex,
  );
  assert.deepEqual(
    f64HexArray(
      s.plateVelocity(wtzr, s.TectonicPlate.Eurasia, s.PlateMotionModel.Itrf2020PmmRotationOnly),
    ),
    fx.velWtzrRotOnlyHex,
  );
  assert.deepEqual(
    f64HexArray(s.plateVelocity(wtzr, s.TectonicPlate.Eurasia, s.PlateMotionModel.Itrf2014Pmm)),
    fx.velWtzr2014Hex,
  );

  const enu = s.plateVelocityEnu(alic, s.TectonicPlate.Australia, s.PlateMotionModel.Itrf2020Pmm);
  assert.deepEqual(
    [f64Hex(enu.eastMPerYear), f64Hex(enu.northMPerYear), f64Hex(enu.upMPerYear)],
    fx.enuAlic2020Hex,
  );

  const disp = s.plateDisplacement(
    wtzr,
    s.TectonicPlate.Eurasia,
    s.PlateMotionModel.Itrf2014Pmm,
    2010.0,
    2020.0,
  );
  assert.deepEqual([f64Hex(disp.dxM), f64Hex(disp.dyM), f64Hex(disp.dzM)], fx.dispWtzr2014Hex);

  assert.deepEqual(
    f64HexArray(
      s.propagatePositionOnPlate(
        wtzr,
        s.TectonicPlate.Eurasia,
        s.PlateMotionModel.Itrf2020Pmm,
        2015.0,
        2025.0,
      ),
    ),
    fx.propWtzr2020Hex,
  );

  const xform = s.transformBetweenEpochs(
    wtzr,
    s.TerrestrialFrame.Itrf2014,
    2010.0,
    s.TerrestrialFrame.Itrf2020,
    2025.0,
    s.TectonicPlate.Eurasia,
    s.PlateMotionModel.Itrf2020Pmm,
  );
  assert.deepEqual(f64HexArray(xform.positionM), fx.xformItrf14To20PosHex);
  assert.deepEqual(f64HexArray(xform.velocityMPerYear), fx.xformItrf14To20VelHex);

  const xformEtrf = s.transformBetweenEpochs(
    wtzr,
    s.TerrestrialFrame.Itrf2020,
    2025.0,
    s.TerrestrialFrame.Etrf2020,
    2020.0,
    s.TectonicPlate.Eurasia,
    s.PlateMotionModel.Itrf2020PmmRotationOnly,
  );
  assert.deepEqual(f64HexArray(xformEtrf.positionM), fx.xformItrf20ToEtrfPosHex);
  assert.deepEqual(f64HexArray(xformEtrf.velocityMPerYear), fx.xformItrf20ToEtrfVelHex);

  // Invalid enum values and geocenter ENU refusal.
  assert.throws(() => s.tectonicPlateCode(99), RangeError);
  assert.throws(() => s.plateMotionPoles(99), RangeError);
  assert.throws(
    () =>
      s.plateVelocityEnu(
        Float64Array.from([0, 0, 0]),
        s.TectonicPlate.Eurasia,
        s.PlateMotionModel.Itrf2020Pmm,
      ),
    RangeError,
  );
});
