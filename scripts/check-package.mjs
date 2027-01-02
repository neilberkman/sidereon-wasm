import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import ts from "typescript";

const packageRoot = dirname(dirname(fileURLToPath(import.meta.url)));
const packageJson = JSON.parse(readFileSync(join(packageRoot, "package.json"), "utf8"));

// The npm package and the wasm crate must state the same release number; the
// 1.1.1 lockstep restoration made this a hard gate.
const crateVersion = readFileSync(join(packageRoot, "Cargo.toml"), "utf8").match(
  /^version = "([^"]+)"$/m,
)[1];
if (crateVersion !== packageJson.version) {
  throw new Error(
    `Cargo.toml version ${crateVersion} does not match package.json version ${packageJson.version}`,
  );
}
const scratch = mkdtempSync(join(tmpdir(), "sidereon-wasm-package-"));
const packDirectory = join(scratch, "pack");
const consumerDirectory = join(scratch, "consumer");
mkdirSync(packDirectory);
mkdirSync(consumerDirectory);

function run(command, args, cwd = packageRoot) {
  execFileSync(command, args, {
    cwd,
    encoding: "utf8",
    stdio: ["ignore", "inherit", "inherit"],
  });
}

function writeConsumer(path, contents) {
  writeFileSync(join(consumerDirectory, path), contents);
}

function sha256(path) {
  return createHash("sha256").update(readFileSync(path)).digest("hex");
}

/** The parameters of functions, methods and constructors whose declared type contains `any`. */
function untypedParameters(path, text) {
  const source = ts.createSourceFile(path, text, ts.ScriptTarget.ESNext, true);
  const containsAny = (node) =>
    node.kind === ts.SyntaxKind.AnyKeyword || ts.forEachChild(node, containsAny) === true;
  const found = [];
  const check = (name, node) => {
    for (const parameter of node.parameters ?? []) {
      if (parameter.type === undefined || containsAny(parameter.type)) {
        found.push(`${name}(${parameter.name.getText(source)})`);
      }
    }
  };
  for (const node of source.statements) {
    if (ts.isFunctionDeclaration(node)) check(node.name.text, node);
    if (!ts.isClassDeclaration(node)) continue;
    for (const member of node.members) {
      const name = ts.isConstructorDeclaration(member)
        ? "constructor"
        : member.name?.getText(source);
      check(`${node.name.text}.${name}`, member);
    }
  }
  return found;
}

/**
 * Optional input properties that do not take `null`, by interface and property, with the reason.
 */
const REFUSED_NULL = {
  "required for one kind of request and refused for the other": [
    "LeastSquaresRequest.a",
    "LeastSquaresRequest.b",
    "LeastSquaresRequest.degree",
    "LeastSquaresRequest.m",
    "LeastSquaresRequest.n",
    "LeastSquaresRequest.t",
    "LeastSquaresRequest.y",
  ],
};
const refusedNull = new Set(Object.values(REFUSED_NULL).flat());

/** The optional properties without `null` that the arguments of the package can have. */
function optionalInputsWithoutNull(file) {
  const program = ts.createProgram([file], { target: ts.ScriptTarget.ESNext, strict: true });
  const checker = program.getTypeChecker();
  const source = program.getSourceFile(file);
  const isOwn = (node) => !program.isSourceFileDefaultLibrary(node.getSourceFile());
  const ownerOf = (node) => {
    while (node.parent !== node.getSourceFile()) node = node.parent;
    return node.name?.text;
  };
  const seen = new Set();
  const found = new Set();
  const visit = (type) => {
    if (seen.has(type)) return;
    seen.add(type);
    if (type.isUnion()) return type.types.forEach(visit);
    if (!(type.flags & (ts.TypeFlags.Object | ts.TypeFlags.Intersection))) return;
    if (checker.isArrayType(type) || checker.isTupleType(type)) {
      return checker.getTypeArguments(type).forEach(visit);
    }
    // What a callback returns is an input of the package.
    for (const signature of type.getCallSignatures()) visit(signature.getReturnType());
    if (type.symbol?.declarations?.some((node) => ts.isClassDeclaration(node))) return;
    const index = type.getStringIndexType();
    if (index) visit(index);
    for (const property of checker.getPropertiesOfType(type)) {
      const declaration = property.declarations?.find(
        (node) => ts.isPropertySignature(node) && isOwn(node),
      );
      if (declaration === undefined) continue;
      const propertyType = checker.getTypeOfSymbol(property);
      visit(propertyType);
      const parts = propertyType.isUnion() ? propertyType.types : [propertyType];
      if (
        property.flags & ts.SymbolFlags.Optional &&
        !parts.some((part) => part.flags & (ts.TypeFlags.Null | ts.TypeFlags.Unknown)) &&
        // `property?: never` marks a property that must be left out.
        !parts.every((part) => part.flags & (ts.TypeFlags.Undefined | ts.TypeFlags.Never))
      ) {
        found.add(`${ownerOf(declaration)}.${property.name}`);
      }
    }
  };
  const visitParameters = (node) => {
    for (const parameter of node.parameters ?? []) visit(checker.getTypeAtLocation(parameter));
  };
  for (const node of source.statements) {
    if (ts.isFunctionDeclaration(node)) visitParameters(node);
    if (ts.isClassDeclaration(node)) node.members.forEach(visitParameters);
  }
  return found;
}

try {
  const packOutput = execFileSync(
    "npm",
    ["pack", "--json", "--ignore-scripts", "--pack-destination", packDirectory],
    {
      cwd: packageRoot,
      encoding: "utf8",
      stdio: ["ignore", "pipe", "inherit"],
    },
  );
  const [packed] = JSON.parse(packOutput);

  if (packed.name !== packageJson.name || packed.version !== packageJson.version) {
    throw new Error(
      `packed identity ${packed.name}@${packed.version} does not match ${packageJson.name}@${packageJson.version}`,
    );
  }

  const directories = ["pkg", "pkg/orbits", "pkg/positioning"];
  const paths = packed.files.map(({ path }) => path);
  assert.deepEqual(
    paths.filter((path) => path.endsWith(".wasm")).sort(),
    directories.map((dir) => dir + "/sidereon_bg.wasm").sort(),
    "each entry must contain exactly one WebAssembly file",
  );
  assert.ok(!paths.some((path) => path.startsWith("pkg-node/")), "unexpected Node build directory");
  assert.ok(
    !paths.some((path) => path.endsWith(".wasm.d.ts")),
    "unexpected raw WebAssembly declarations",
  );
  const packedPaths = new Set(paths);
  const requiredPackedPaths = [
    "package.json",
    "LICENSE",
    "README.md",
    "THIRD-PARTY-NOTICES.md",
    "licenses/Apache-2.0.txt",
    "licenses/BOOST-LICENSE.txt",
    "licenses/ERFA-BSD-3-Clause.txt",
    "licenses/GEOGRAPHICLIB-LICENSE.txt",
    "licenses/HIPPARCHUS-NOTICE.txt",
    "licenses/IERS-Conventions-Software-License.txt",
    "licenses/NETLIB-LICENSE.txt",
    "licenses/OREKIT-NOTICE.txt",
    "licenses/RTKLIB-LICENSE.txt",
    "licenses/SciPy-BSD-3-Clause.txt",
    "licenses/libloading-ISC.txt",
    "third_party_source/sidereon-core-4.18.0/igs_erp/zonal_tides.rs",
    "third_party_source/sidereon-core-4.18.0/rtk_filter/relpos_tide.rs",
    "third_party_source/sidereon-core-4.18.0/tides/mod.rs",
    "third_party_source/sidereon-core-4.18.0/tides/ocean.rs",
    "third_party_source/sidereon-core-4.18.0/tides/ocean_rtklib.rs",
    ...directories.flatMap((dir) =>
      ["sidereon.js", "sidereon.d.ts", "sidereon.cjs", "sidereon.d.cts"].map(
        (name) => dir + "/" + name,
      ),
    ),
    "exact-cache.js",
    "types/exact-cache.d.ts",
    "types/sidereon-extra.js",
    "types/sidereon-extra.cjs",
    "types/sidereon-extra.d.ts",
  ];
  for (const path of requiredPackedPaths) {
    if (!packedPaths.has(path)) {
      throw new Error(`npm package is missing required file ${path}`);
    }
  }

  const coreSourceDigests = {
    "third_party_source/sidereon-core-4.18.0/tides/mod.rs":
      "84b290c5c1385d12cf6cb6eefbdb1a6009c2e2447796244d236ef34d4ecbaef7",
    "third_party_source/sidereon-core-4.18.0/tides/ocean.rs":
      "50f8a4c699e49f48a360c0dd8c629310d19f6f719f14582e31d245511841380d",
    "third_party_source/sidereon-core-4.18.0/tides/ocean_rtklib.rs":
      "6712f496664f76b907f2d2d2f59f5077845299f12f0d0d93813832a833eb9189",
    "third_party_source/sidereon-core-4.18.0/igs_erp/zonal_tides.rs":
      "482db6a174a0f35e89764ceac7c722f9668215ce63737123463176aa8c8f2cee",
    "third_party_source/sidereon-core-4.18.0/rtk_filter/relpos_tide.rs":
      "e113d4f6f81359b90be1cd7b31b0836f65a651318753234cd0924a6bf64a9c5f",
  };
  const exactThirdPartyDigests = {
    "licenses/ERFA-BSD-3-Clause.txt":
      "510ac24f4c7b667d3922eb87099ff4cc4cce2cf0af459a122d29d7a8779f37b8",
    "licenses/IERS-Conventions-Software-License.txt":
      "a441d8ffe8151ddd5f1e0a9f82ce88ed54bd2f55e83fee6a519e50b006a8cba2",
    "licenses/SciPy-BSD-3-Clause.txt":
      "221e59f5e910fd7f94e44f0dac77436a11338c285c6346232e4a850a50da0e94",
    "licenses/OREKIT-NOTICE.txt":
      "dc8ea1d4aed11cba83d3f38de87518b274260fb529f01072af9d6c553ce8c440",
    "licenses/HIPPARCHUS-NOTICE.txt":
      "d3f82a2956ae7ddf9d810baa084df421ec2dfef584648c98ad065996914e52b3",
    "licenses/BOOST-LICENSE.txt":
      "c9bff75738922193e67fa726fa225535870d2aa1059f91452c411736284ad566",
    "licenses/RTKLIB-LICENSE.txt":
      "ade8ffb0bbc44334906e55ca346208a8b5220d169c3d2ce59e23230d88613f50",
    "licenses/GEOGRAPHICLIB-LICENSE.txt":
      "44e8d5e992a01915a3522d48296b8a684df5641e8162be44431c9911b9e9f32b",
    "licenses/NETLIB-LICENSE.txt":
      "079d6e6f9f25252a85e925ab5ab24c4ed5cbb6d085b1d144d40d880d571fbc39",
    ...coreSourceDigests,
  };
  for (const [path, expected] of Object.entries(exactThirdPartyDigests)) {
    const actual = sha256(join(packageRoot, path));
    if (actual !== expected) {
      throw new Error(`bundled third-party material drift for ${path}: ${actual}`);
    }
  }

  const requiredExports = [
    "CommonIssuePlan",
    "ExactSatellitePass",
    "ExactSp3Coverage",
    "ExactSp3ParseResult",
    "ExactSp3Request",
    "NominalIssue",
    "Sgp4Satellite",
    "Sp3ContentStartConvention",
    "BinaryPck",
    "BinaryPckKernels",
    "BodyEllipsoid",
    "BodyFixedFrame",
    "BodyOrientation",
    "BodySurfaceObserver",
    "CcsdsCdsTime",
    "CcsdsCucTime",
    "GpsCoordDays",
    "GpsCoordSeconds",
    "IauBody",
    "Iso8601DateTime",
    "MediaPredictedObservables",
    "ModernBroadcastRecord",
    "ModernNavMessage",
    "ModifiedJulianDateSplit",
    "MoonFrameSeries",
    "NavMessagePreference",
    "PredictMediaBatch",
    "acquisitionFailureFromStatus",
    "acquisitionFailureIsOwnHost",
    "acquisitionFailureKinds",
    "acquisitionFailureOutcome",
    "candidateWalkStep",
    "catalogSourceAction",
    "centerAbsenceIsFailure",
    "chanHoInitialGuess",
    "closedFormInitialGuess",
    "decodeCcsdsCds",
    "decodeCcsdsCuc",
    "defaultSampleForDate",
    "findExactPasses",
    "formatIso8601",
    "iauOrientation",
    "ionexSlantDelayAtRtklibEpoch",
    "locateSource",
    "locateSourceBatch",
    "lookAngleAtInstant",
    "maxProductRedirects",
    "nextIssueDue",
    "observeFromBodySurface",
    "parseExactSp3",
    "parseIso8601",
    "passInstantToUtcEpoch",
    "predictBatch",
    "predictBatchWithMedia",
    "predictWithMedia",
    "productCacheLayoutRoot",
    "productRequestTarget",
    "productSolutionClass",
    "resolveProductRedirect",
    "sp3ContentStartConvention",
    "sp3ContentStartOffsetSeconds",
    "summarizeCatalogSources",
    "supportedSamples",
    "tcaCollisionProbability",
    "temeToGcrsMatrix",
    "temeToGcrsPositionCovariance",
    "tropoMappingFactorsAtRtklibEpoch",
    "tropoSlantDelayAtRtklibEpoch",
    "validateExactSp3",
  ];
  const requiredExportsLiteral = JSON.stringify(requiredExports);
  const requiredDeclarations = [
    "export enum ExactSp3Coverage",
    "export enum Sp3ContentStartConvention",
    "export enum IauBody",
    "export enum MoonFrameSeries",
    "export enum ModernNavMessage",
    "export enum NavMessagePreference",
    "export class BinaryPck",
    "export class BodyOrientation",
    "export class BodySurfaceObserver",
    "export class ExactSatellitePass",
    "export class ExactSp3ParseResult",
    "export class ExactSp3Request",
    "export class MediaPredictedObservables",
    "export class ModernBroadcastRecord",
    "export class NominalIssue",
    "export class Sgp4Satellite",
    "export interface SourceLocateOptions",
    "export interface WindowContinuityVerdict",
    "export function chanHoInitialGuess(",
    "export function closedFormInitialGuess(",
    "export function defaultSampleForDate(",
    "export function findExactPasses(",
    "export function nextIssueDue(",
    "export function observeFromBodySurface(",
    "export function parseExactSp3(",
    "export function parseIso8601(",
    "export function passInstantToUtcEpoch(",
    "export function predictBatch(",
    "export function predictBatchWithMedia(",
    "export function predictWithMedia(",
    "export function productSolutionClass(",
    "export function sp3ContentStartConvention(",
    "export function sp3ContentStartOffsetSeconds(",
    "export function supportedSamples(",
    "export function tcaCollisionProbability(",
    "export function temeToGcrsMatrix(",
    "export function temeToGcrsPositionCovariance(",
    "export function tropoSlantDelayAtRtklibEpoch(",
    "export function validateExactSp3(",
    "static fromOmm(omm: Omm): Sgp4Satellite;",
    "propagate(epochs_unix_us: BigInt64Array): TlePropagation;",
    "export type Sp3SpeedBoundInput",
    "continuityVerdict(fromJ2000S: number, throughJ2000S: number, orbitClass?: Sp3SpeedBoundInput | null, residualToleranceM?: number | null, gapThresholdFactor?: number | null, orbitResidualTolerance?: Sp3OrbitResidualTolerance | null): WindowContinuityVerdict;",
    "continuityVerdict(fromJ2000S: number, throughJ2000S: number): WindowContinuityVerdict | null;",
    'readonly reason: "datum_not_observable" | "preferred_source_without_clock" | "no_consensus";',
    'readonly reason: "off_target_grid" | "not_on_tick_axis";',
    "readonly continuity: MergeContinuityReport | null;",
    "readonly provenance: MergeProvenance | null;",
    "selectedNodes(satellite: string, fromJ2000S: number, throughJ2000S: number): Float64Array;",
    "continuitySelectedNodes(satellite: string, fromJ2000S: number, throughJ2000S: number): Float64Array | undefined;",
    "export interface MergeProvenance",
    'provenance?: "summary" | "full" | null;',
    "stencilExtent(): { beforeS: number; afterS: number };",
    "readonly covers: NominalCoverage;",
    'compression: "none" | "gzip" | "unix_compress";',
    "includeInfluence?: boolean | null;",
    "* @deprecated Use `closedFormInitialGuess` instead.",
  ];
  const requiredLnavUnitDeclarations = [
    ["Mean motion difference, semicircles per second.", "deltaN"],
    ["Mean anomaly at reference time, semicircles.", "m0"],
    ["Longitude of ascending node at weekly epoch, semicircles.", "omega0"],
    ["Inclination at reference time, semicircles.", "i0"],
    ["Argument of perigee, semicircles.", "omega"],
    ["Rate of right ascension, semicircles per second.", "omegaDot"],
    ["Rate of inclination, semicircles per second.", "idot"],
    ["Cosine harmonic correction to argument of latitude, radians.", "cuc"],
    ["Sine harmonic correction to argument of latitude, radians.", "cus"],
    ["Cosine harmonic correction to inclination, radians.", "cic"],
    ["Sine harmonic correction to inclination, radians.", "cis"],
  ];
  writeConsumer("package.json", JSON.stringify({ private: true, type: "module" }, null, 2) + "\n");
  const tarball = join(packDirectory, packed.filename);
  run(
    "npm",
    [
      "--prefix",
      consumerDirectory,
      "install",
      "--ignore-scripts",
      "--no-audit",
      "--no-fund",
      "--package-lock=false",
      tarball,
    ],
    consumerDirectory,
  );

  const installedPackage = join(consumerDirectory, "node_modules", "@neilberkman", "sidereon");
  for (const path of directories.flatMap((dir) => [
    dir + "/sidereon.d.ts",
    dir + "/sidereon.d.cts",
  ])) {
    const full = dirname(path) === "pkg";
    const file = join(installedPackage, path);
    const declarations = readFileSync(file, "utf8");
    for (const declaration of full ? requiredDeclarations : []) {
      if (!declarations.includes(declaration)) {
        throw new Error(`${path} is missing declaration ${declaration}`);
      }
    }
    for (const [documentation, field] of full ? requiredLnavUnitDeclarations : []) {
      const declaration = `* ${documentation}\n     */\n    readonly ${field}: number;`;
      if (!declarations.includes(declaration)) {
        throw new Error(`${path} is missing LNAV unit declaration for ${field}`);
      }
    }
    const untyped = untypedParameters(path, declarations);
    if (untyped.length > 0) {
      throw new Error(`${path} has parameters of type any: ${untyped.join(", ")}`);
    }
    const withoutNull = optionalInputsWithoutNull(file);
    const undeclared = [...withoutNull].filter((property) => !refusedNull.has(property));
    if (undeclared.length > 0) {
      throw new Error(
        `${path} has optional inputs that do not take null: ${undeclared.join(", ")}`,
      );
    }
    const stale = [...refusedNull].filter((property) => !withoutNull.has(property));
    if (full && stale.length > 0) {
      throw new Error(`${path} takes null for the listed exceptions ${stale.join(", ")}`);
    }
  }
  const cacheWithoutNull = optionalInputsWithoutNull(
    join(installedPackage, "types/exact-cache.d.ts"),
  );
  if (cacheWithoutNull.size > 0) {
    throw new Error(
      `types/exact-cache.d.ts has optional inputs that do not take null: ${[...cacheWithoutNull].join(", ")}`,
    );
  }

  const notices = readFileSync(join(installedPackage, "THIRD-PARTY-NOTICES.md"), "utf8");
  for (const directory of directories) {
    assert.ok(
      notices.includes(directory + "/sidereon_bg.wasm"),
      "missing notices for " + directory,
    );
  }

  const apacheLicense = readFileSync(join(installedPackage, "licenses", "Apache-2.0.txt"), "utf8");
  const erfaLicense = readFileSync(
    join(installedPackage, "licenses", "ERFA-BSD-3-Clause.txt"),
    "utf8",
  );
  const iersLicense = readFileSync(
    join(installedPackage, "licenses", "IERS-Conventions-Software-License.txt"),
    "utf8",
  );
  const scipyLicense = readFileSync(
    join(installedPackage, "licenses", "SciPy-BSD-3-Clause.txt"),
    "utf8",
  );
  const libloadingLicense = readFileSync(
    join(installedPackage, "licenses", "libloading-ISC.txt"),
    "utf8",
  );
  if (!apacheLicense.includes("Apache License") || !apacheLicense.includes("Version 2.0")) {
    throw new Error("installed package has an incomplete Apache-2.0 license text");
  }
  if (
    !erfaLicense.includes("Copyright (C) 2013-2023, NumFOCUS Foundation") ||
    !erfaLicense.includes("Standards of Fundamental Astronomy")
  ) {
    throw new Error("installed package has an incomplete ERFA license text");
  }
  if (
    !iersLicense.includes("IERS Conventions Software License") ||
    !iersLicense.includes("e) The source code must be included for all routine(s)")
  ) {
    throw new Error("installed package has an incomplete IERS license text");
  }
  if (
    !scipyLicense.includes("Copyright (c) 2001-2002 Enthought, Inc. 2003, SciPy Developers") ||
    !scipyLicense.includes("Redistribution and use in source and binary forms")
  ) {
    throw new Error("installed package has an incomplete SciPy 1.18.0 license text");
  }
  if (
    !libloadingLicense.includes("Copyright © 2015, Simonas Kazlauskas") ||
    !libloadingLicense.includes("Permission to use, copy, modify, and/or distribute")
  ) {
    throw new Error("installed package has an incomplete libloading ISC license text");
  }
  for (const [path, expected] of Object.entries(exactThirdPartyDigests)) {
    const actual = sha256(join(installedPackage, path));
    if (actual !== expected) {
      throw new Error(`packed third-party material drift for ${path}: ${actual}`);
    }
  }

  writeConsumer(
    "node-esm.mjs",
    `import assert from "node:assert/strict";
import * as Sidereon from "@neilberkman/sidereon";
import {
  BrowserExactProductCache,
  ExactCachePruneOptionsError,
  ExactCacheSingleFlightOptionsError,
  ExactCacheSingleFlightOwnershipLostError,
  ExactCacheSingleFlightTimeoutError,
} from "@neilberkman/sidereon/exact-cache";
import * as LegacyTypes from "@neilberkman/sidereon/types";

assert.equal(typeof Sidereon.default, "object", "Node ESM loaded the web initializer");
for (const name of ${requiredExportsLiteral}) {
  assert.ok(name in Sidereon, \`Node ESM is missing runtime export \${name}\`);
}
assert.equal(typeof Sidereon.Sgp4Satellite, "function");
const esmOmmEpoch = new Sidereon.OmmEpoch(2026, 6, 17, 6, 0, 0, 0);
const esmOmm = new Sidereon.Omm(esmOmmEpoch, 15.5, 0.0001, 51.6, 20, 30, 40, 25544, {
  centerName: "EARTH",
  refFrame: "TEME",
  timeSystem: "UTC",
  meanElementTheory: "SGP4",
  bstar: 0.00001,
});
const esmOmmSatellite = Sidereon.Sgp4Satellite.fromOmm(esmOmm);
const esmOmmEpochs = new BigInt64Array([BigInt(Date.UTC(2026, 5, 17, 6)) * 1000n]);
const esmOmmState = esmOmmSatellite.propagate(esmOmmEpochs);
assert.equal(esmOmmState.positionKm.length, 3);
assert.equal(esmOmmState.velocityKmS.length, 3);
assert.ok(Array.from(esmOmmState.positionKm).every(Number.isFinite));
assert.ok(Array.from(esmOmmState.velocityKmS).every(Number.isFinite));
assert.equal(Sidereon.defaultSampleForDate("gfz", "sp3", 2021, 5, 17), "15M");
const contentStart = Sidereon.sp3ContentStartConvention("gfz_ult", 2022, 9, 7, "0300");
assert.equal(contentStart, Sidereon.Sp3ContentStartConvention.FilenameEpochMinusOneDay);
assert.equal(Sidereon.sp3ContentStartOffsetSeconds(contentStart), -86400n);
assert.deepEqual(Sidereon.supportedSamples("gfz_ult", "sp3", 2021, 5, 15, "0000"), ["15M", "05M"]);
const nextIssue = Sidereon.nextIssueDue("igs_ult", "sp3", new Date("2026-08-04T02:59:59Z"));
assert.equal(nextIssue.identity.issue, "0000");
assert.equal(nextIssue.dueAt.toISOString(), "2026-08-04T03:00:00.000Z");
assert.equal(nextIssue.covers.observed.from.toISOString(), "2026-08-03T00:00:00.000Z");
assert.equal(typeof BrowserExactProductCache, "function");
assert.equal(typeof BrowserExactProductCache.prototype.prune, "function");
assert.equal(typeof ExactCachePruneOptionsError, "function");
assert.equal(typeof ExactCacheSingleFlightOptionsError, "function");
assert.equal(typeof ExactCacheSingleFlightOwnershipLostError, "function");
assert.equal(typeof ExactCacheSingleFlightTimeoutError, "function");
assert.deepEqual(Object.keys(LegacyTypes), []);
`,
  );
  writeConsumer(
    "node-cjs.cjs",
    `const assert = require("node:assert/strict");
const Sidereon = require("@neilberkman/sidereon");
const LegacyTypes = require("@neilberkman/sidereon/types");

assert.equal(Object.hasOwn(Sidereon, "default"), false);
assert.deepEqual(Object.keys(LegacyTypes), []);
for (const name of ${requiredExportsLiteral}) {
  assert.ok(name in Sidereon, \`CommonJS is missing runtime export \${name}\`);
}
assert.equal(typeof Sidereon.Sgp4Satellite, "function");
const cjsOmmEpoch = new Sidereon.OmmEpoch(2026, 6, 17, 6, 0, 0, 0);
const cjsOmm = new Sidereon.Omm(cjsOmmEpoch, 15.5, 0.0001, 51.6, 20, 30, 40, 25544, {
  centerName: "EARTH",
  refFrame: "TEME",
  timeSystem: "UTC",
  meanElementTheory: "SGP4",
  bstar: 0.00001,
});
const cjsOmmSatellite = Sidereon.Sgp4Satellite.fromOmm(cjsOmm);
const cjsOmmEpochs = new BigInt64Array([BigInt(Date.UTC(2026, 5, 17, 6)) * 1000n]);
const cjsOmmState = cjsOmmSatellite.propagate(cjsOmmEpochs);
assert.equal(cjsOmmState.positionKm.length, 3);
assert.equal(cjsOmmState.velocityKmS.length, 3);
assert.ok(Array.from(cjsOmmState.positionKm).every(Number.isFinite));
assert.ok(Array.from(cjsOmmState.velocityKmS).every(Number.isFinite));
assert.equal(Sidereon.defaultSampleForDate("gfz", "sp3", 2021, 5, 17), "15M");
const contentStart = Sidereon.sp3ContentStartConvention("gfz_ult", 2022, 9, 7, "0300");
assert.equal(contentStart, Sidereon.Sp3ContentStartConvention.FilenameEpochMinusOneDay);
assert.equal(Sidereon.sp3ContentStartOffsetSeconds(contentStart), -86400n);
assert.deepEqual(Sidereon.supportedSamples("gfz_ult", "sp3", 2021, 5, 15, "0000"), ["15M", "05M"]);
const nextIssue = Sidereon.nextIssueDue("igs_ult", "sp3", new Date("2026-08-04T02:59:59Z"));
assert.equal(nextIssue.identity.issue, "0000");
assert.equal(nextIssue.dueAt.toISOString(), "2026-08-04T03:00:00.000Z");
assert.equal(nextIssue.covers.observed.from.toISOString(), "2026-08-03T00:00:00.000Z");
`,
  );
  writeConsumer(
    "browser-condition.mjs",
    `import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import initialize, * as Sidereon from "@neilberkman/sidereon";
import { BrowserExactProductCache } from "@neilberkman/sidereon/exact-cache";
import * as LegacyTypes from "@neilberkman/sidereon/types";

assert.equal(typeof initialize, "function", "browser condition did not load the web build");
assert.equal(typeof Sidereon.initSync, "function");
assert.equal(typeof BrowserExactProductCache.open, "function");
assert.deepEqual(Object.keys(LegacyTypes), []);
for (const name of ${requiredExportsLiteral}) {
  assert.ok(name in Sidereon, \`browser condition is missing runtime export \${name}\`);
}
assert.equal(typeof Sidereon.Sgp4Satellite, "function");
const wasm = new URL("./sidereon_bg.wasm", import.meta.resolve("@neilberkman/sidereon"));
const mode = process.argv[2];
if (mode === "sync") {
  Sidereon.initSync({ module: readFileSync(wasm) });
} else if (mode === "bytes") {
  await initialize({ module_or_path: readFileSync(wasm) });
} else {
  const url = new URL("./custom.wasm", import.meta.url);
  globalThis.fetch = async (input) => {
    assert.equal(input.href, mode === "url" ? url.href : wasm.href);
    return new Response(readFileSync(wasm), { headers: { "Content-Type": "application/wasm" } });
  };
  if (mode === "url") await initialize({ module_or_path: url });
  else await initialize();
}
const browserOmmEpoch = new Sidereon.OmmEpoch(2026, 6, 17, 6, 0, 0, 0);
const browserOmm = new Sidereon.Omm(
  browserOmmEpoch,
  15.5,
  0.0001,
  51.6,
  20,
  30,
  40,
  25544,
  {
    centerName: "EARTH",
    refFrame: "TEME",
    timeSystem: "UTC",
    meanElementTheory: "SGP4",
    bstar: 0.00001,
  },
);
const browserOmmSatellite = Sidereon.Sgp4Satellite.fromOmm(browserOmm);
const browserOmmEpochs = new BigInt64Array([BigInt(Date.UTC(2026, 5, 17, 6)) * 1000n]);
const browserOmmState = browserOmmSatellite.propagate(browserOmmEpochs);
assert.equal(browserOmmState.positionKm.length, 3);
assert.equal(browserOmmState.velocityKmS.length, 3);
assert.ok(Array.from(browserOmmState.positionKm).every(Number.isFinite));
assert.ok(Array.from(browserOmmState.velocityKmS).every(Number.isFinite));
`,
  );
  writeConsumer(
    "entries.mjs",
    readFileSync(join(packageRoot, "scripts/check-entries.mjs"), "utf8"),
  );
  writeConsumer("entries.ts", readFileSync(join(packageRoot, "type-test/entries.ts"), "utf8"));
  for (const flags of [[], ["--conditions=browser"]]) {
    run(
      process.execPath,
      [...flags, "entries.mjs", join(packageRoot, "test/fixtures")],
      consumerDirectory,
    );
  }
  run(process.execPath, ["node-esm.mjs"], consumerDirectory);
  run(process.execPath, ["node-cjs.cjs"], consumerDirectory);
  // Each mode must initialize a fresh instance, even when the loader caches it.
  for (const mode of ["default", "url", "bytes", "sync"]) {
    run(
      process.execPath,
      ["--conditions=browser", "browser-condition.mjs", mode],
      consumerDirectory,
    );
  }

  writeConsumer(
    "node-consumer.ts",
    `import * as Sidereon from "@neilberkman/sidereon";
import type { ExactCacheEntry } from "@neilberkman/sidereon/exact-cache";
import type {} from "@neilberkman/sidereon/types";

type Assert<Condition extends true> = Condition;
type HasWebInitializer = "initSync" extends keyof typeof Sidereon ? true : false;
type _NodeUsesNodeDeclarations = Assert<HasWebInitializer extends false ? true : false>;
const sample: string = Sidereon.defaultSampleForDate("gfz", "sp3", 2021, 5, 17);
const contentStart: Sidereon.Sp3ContentStartConvention = Sidereon.sp3ContentStartConvention(
  "gfz_ult",
  2022,
  9,
  7,
  "0300",
);
const contentStartOffset: bigint = Sidereon.sp3ContentStartOffsetSeconds(contentStart);
const samples: string[] = Sidereon.supportedSamples("gfz_ult", "sp3", 2021, 5, 15, "0000");
const entry: ExactCacheEntry | undefined = undefined;
void sample;
void samples;
void contentStartOffset;
void entry;
`,
  );
  writeConsumer(
    "node-consumer.cts",
    `import Sidereon = require("@neilberkman/sidereon");
import { defaultSampleForDate as namedDefaultSampleForDate } from "@neilberkman/sidereon";

type Assert<Condition extends true> = Condition;
type HasWebInitializer = "initSync" extends keyof typeof Sidereon ? true : false;
type _CommonJsUsesNodeDeclarations = Assert<HasWebInitializer extends false ? true : false>;
const sample: string = Sidereon.defaultSampleForDate("gfz", "sp3", 2021, 5, 17);
const namedSample: string = namedDefaultSampleForDate("gfz", "sp3", 2021, 5, 17);
const contentStart: Sidereon.Sp3ContentStartConvention = Sidereon.sp3ContentStartConvention(
  "gfz_ult",
  2022,
  9,
  7,
  "0300",
);
const contentStartOffset: bigint = Sidereon.sp3ContentStartOffsetSeconds(contentStart);
const samples: string[] = Sidereon.supportedSamples("gfz_ult", "sp3", 2021, 5, 15, "0000");
void sample;
void namedSample;
void samples;
void contentStartOffset;
`,
  );
  writeConsumer(
    "tsconfig.node.json",
    JSON.stringify(
      {
        compilerOptions: {
          target: "ESNext",
          module: "NodeNext",
          moduleResolution: "NodeNext",
          strict: true,
          noEmit: true,
          skipLibCheck: false,
          types: [],
        },
        files: ["entries.ts", "node-consumer.ts", "node-consumer.cts"],
      },
      null,
      2,
    ) + "\n",
  );
  writeConsumer(
    "browser-consumer.ts",
    `import initialize, {
  initSync,
  defaultSampleForDate,
  sp3ContentStartConvention,
  sp3ContentStartOffsetSeconds,
  supportedSamples,
  type Sp3ContentStartConvention,
} from "@neilberkman/sidereon";
import type { BrowserExactProductCache } from "@neilberkman/sidereon/exact-cache";
import type {} from "@neilberkman/sidereon/types";

const asyncInitializer: typeof initialize = initialize;
const syncInitializer: typeof initSync = initSync;
void initialize({ module_or_path: new URL("./custom.wasm", import.meta.url) });
void initialize({ module_or_path: new Uint8Array() });
initSync({ module: new Uint8Array() });
const sample: string = defaultSampleForDate("gfz", "sp3", 2021, 5, 17);
const contentStart: Sp3ContentStartConvention = sp3ContentStartConvention(
  "gfz_ult",
  2022,
  9,
  7,
  "0300",
);
const contentStartOffset: bigint = sp3ContentStartOffsetSeconds(contentStart);
const samples: string[] = supportedSamples("gfz_ult", "sp3", 2021, 5, 15, "0000");
const cache: BrowserExactProductCache | undefined = undefined;
void asyncInitializer;
void syncInitializer;
void sample;
void samples;
void contentStartOffset;
void cache;
`,
  );
  writeConsumer(
    "tsconfig.browser.json",
    JSON.stringify(
      {
        compilerOptions: {
          target: "ESNext",
          module: "ESNext",
          moduleResolution: "Bundler",
          customConditions: ["browser"],
          strict: true,
          noEmit: true,
          skipLibCheck: false,
          types: [],
        },
        files: ["entries.ts", "browser-consumer.ts"],
      },
      null,
      2,
    ) + "\n",
  );

  const typeScript = join(packageRoot, "node_modules", "typescript", "bin", "tsc");
  run(process.execPath, [typeScript, "--project", "tsconfig.node.json"], consumerDirectory);
  run(process.execPath, [typeScript, "--project", "tsconfig.browser.json"], consumerDirectory);
  if (process.env.SIDEREON_TARBALL) copyFileSync(tarball, process.env.SIDEREON_TARBALL);
} finally {
  rmSync(scratch, { recursive: true, force: true });
}
