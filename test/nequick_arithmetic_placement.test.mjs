// `nequickGArithmetic` in an object that has no use for it is refused, not
// dropped. The declared types say which objects a call takes: every one that
// does not declare the option is given it here.

import { test } from "node:test";
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import ts from "typescript";

import * as s from "../pkg-node/sidereon.js";

const HERE = dirname(fileURLToPath(import.meta.url));
const fixture = (name) => readFileSync(join(HERE, "fixtures", name));
const OPTION = "nequickGArithmetic";
const MISPLACED = { [OPTION]: "fast" };
// Calls that a caller could take for one with NeQuick-G, besides those that
// declare the option.
const SIMILAR = /AutoInit|[sS]olveSpp|solveRtklib|dgnssSolve|\.fde$/;

// --- the declared types -----------------------------------------------------

const DECLARATIONS = join(HERE, "../pkg-node/sidereon.d.ts");
const program = ts.createProgram([DECLARATIONS], {
  target: ts.ScriptTarget.ESNext,
  lib: ["lib.esnext.d.ts", "lib.dom.d.ts"],
  types: [],
  strict: true,
});
const checker = program.getTypeChecker();
const source = program.getSourceFile(DECLARATIONS);

/** Every object below `type`: its path and whether it declares the option. */
function* objects(type, path = [], above = []) {
  if (type.flags & (ts.TypeFlags.Any | ts.TypeFlags.Unknown)) {
    yield { path, untyped: true };
    return;
  }
  if (type.isUnion()) {
    for (const member of type.types) yield* objects(member, path, above);
    return;
  }
  if (!(type.flags & (ts.TypeFlags.Object | ts.TypeFlags.Intersection))) return;
  if (above.includes(type)) return;
  const inside = [...above, type];
  if (checker.isArrayType(type) || checker.isTupleType(type)) {
    const [element] = checker.getTypeArguments(type);
    if (element) yield* objects(element, [...path, "[]"], inside);
    return;
  }
  const [callback] = type.getCallSignatures();
  if (callback) {
    yield* objects(callback.getReturnType(), [...path, "()"], inside);
    return;
  }
  // Handles of this package and objects of the language hold no options.
  const declaration = type.symbol?.declarations?.[0];
  if (declaration && ts.isClassDeclaration(declaration)) return;
  if (declaration && program.isSourceFileDefaultLibrary(declaration.getSourceFile())) {
    if (!type.aliasSymbol) return;
  }
  const properties = type.getProperties();
  // A record is keyed by satellite, signal or ambiguity.
  if (properties.length === 0) return;
  yield { path, declared: properties.some((property) => property.name === OPTION) };
  for (const property of properties) {
    yield* objects(checker.getTypeOfSymbol(property), [...path, property.name], inside);
  }
}

function* callables() {
  for (const symbol of checker.getExportsOfModule(checker.getSymbolAtLocation(source))) {
    const declaration = symbol.declarations?.[0];
    if (!declaration) continue;
    if (ts.isFunctionDeclaration(declaration)) {
      yield [symbol.name, checker.getTypeOfSymbol(symbol).getCallSignatures()];
    } else if (ts.isClassDeclaration(declaration)) {
      const type = checker.getTypeOfSymbol(symbol);
      yield [`new ${symbol.name}`, type.getConstructSignatures()];
      for (const [kind, owner] of [
        ["", checker.getDeclaredTypeOfSymbol(symbol)],
        ["static ", type],
      ]) {
        for (const member of owner.getProperties()) {
          const signatures = checker.getTypeOfSymbol(member).getCallSignatures();
          if (signatures.length > 0) {
            yield [`${kind}${symbol.name}.${member.name}`, signatures];
          }
        }
      }
    }
  }
}

/** `[call, paths of the objects without the option]` of every call in question. */
const placements = [];
for (const [name, signatures] of callables()) {
  const found = signatures.flatMap((signature) =>
    signature
      .getParameters()
      .flatMap((parameter, index) => [
        ...objects(checker.getTypeOfSymbolAtLocation(parameter, source), [index]),
      ]),
  );
  if (!SIMILAR.test(name) && !found.some((object) => object.declared)) continue;
  const strays = found.filter((object) => !object.declared);
  if (strays.length > 0) placements.push([name, strays]);
}

// --- one valid call each ----------------------------------------------------

const nav = s.loadRinexNav(fixture("nav/ESBC00DNK_R_20201770000_01D_MN.rnx"));
const sp3 = s.loadSp3(fixture("sp3/COD0MGXFIN_20201770000_01D_05M_ORB.SP3"));
const obs = s.parseRinexObs(fixture("obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx"));
const [, request] = s.sppInputsFromRinexObs(nav, obs, {});
delete request.epochIndex;
const receiveEpoch = s.ExactEpoch.fromJ2000Seconds(request.tRxJ2000S);
const placement = {
  pseudorangesM: request.observations.map((o) => [o.satelliteId, o.pseudorangeM]),
};
const doppler = [{ satelliteId: "G01", dopplerHz: 0, carrierHz: 1575.42e6 }];
const msm = s.decodeRtcmMessage(
  Uint8Array.from(JSON.parse(fixture("reference_models.json")).rtklib.msmBody),
);
const { epoch: civil } = request;
const pppEpochs = [
  {
    civil,
    jdWhole: 2_459_025.5,
    jdFraction: 0,
    tRxJ2000S: request.tRxJ2000S,
    observations: [{ satelliteId: "G01", ambiguityId: "G01", codeM: 2e7, phaseM: 2e7 }],
  },
];
const pppFixed = { ambiguity: { wavelengthsM: {}, offsetsM: {} } };

// `[call, its arguments]` by the declared name.
const CALLS = {
  "Sp3.solveSpp": [(...a) => sp3.solveSpp(...a), [request]],
  "Sp3.solveSppBatch": [(...a) => sp3.solveSppBatch(...a), [[request], {}]],
  "Sp3.solveSppWithDopplerVelocity": [
    (...a) => sp3.solveSppWithDopplerVelocity(...a),
    [request, doppler],
  ],
  "Sp3.solveSppWithDopplerVelocityWithOptions": [
    (...a) => sp3.solveSppWithDopplerVelocityWithOptions(...a),
    [request, doppler, {}],
  ],
  "Sp3.solveSppWithPlacementPseudoranges": [
    (...a) => sp3.solveSppWithPlacementPseudoranges(...a),
    [request, placement],
  ],
  "Sp3.solveStatic": [(...a) => sp3.solveStatic(...a), [[request], {}]],
  "Sp3.fde": [(...a) => sp3.fde(...a), [request]],
  "Sp3.sppRobustFdeDriver": [(...a) => sp3.sppRobustFdeDriver(...a), [{ ...request, robust: {} }]],
  "Sp3.dgnssSolve": [(...a) => sp3.dgnssSolve(...a), [{}]],
  "BroadcastEphemeris.solveBroadcast": [(...a) => nav.solveBroadcast(...a), [request]],
  "BroadcastEphemeris.fde": [(...a) => nav.fde(...a), [request]],
  "BroadcastEphemeris.solveSppWithDopplerVelocityWithOptions": [
    (...a) => nav.solveSppWithDopplerVelocityWithOptions(...a),
    [request, doppler, {}],
  ],
  "BroadcastEphemeris.solveSppWithPlacementPseudoranges": [
    (...a) => nav.solveSppWithPlacementPseudoranges(...a),
    [request, placement],
  ],
  solveSpp: [s.solveSpp, [sp3, request, {}]],
  solveSppBatch: [s.solveSppBatch, [sp3, [request], {}]],
  solveSppWithFde: [s.solveSppWithFde, [sp3, request]],
  dgnssSolve: [s.dgnssSolve, [sp3, {}]],
  solveStatic: [s.solveStatic, [sp3, [request], {}]],
  solveRtklib: [
    s.solveRtklib,
    [
      nav,
      { observations: request.observations },
      s.RtklibEpoch.fromCivil(
        ...["year", "month", "day", "hour", "minute", "second"].map((k) => civil[k]),
      ),
    ],
  ],
  solveSppFromRinexObs: [s.solveSppFromRinexObs, [nav, obs, {}, {}]],
  solveSppSbas: [s.solveSppSbas, [nav, new s.SbasCorrectionStore(), "S29", request]],
  solveSppWithDopplerVelocityWithOptions: [
    s.solveSppWithDopplerVelocityWithOptions,
    [sp3.asEphemerisSource(), request, doppler, {}],
  ],
  solveSppWithPlacementPseudoranges: [
    s.solveSppWithPlacementPseudoranges,
    [nav.asEphemerisSource(), request, placement],
  ],
  solveSppWithSsrExactEpoch: [
    s.solveSppWithSsrExactEpoch,
    [nav, new s.SsrCorrectionStore(), request, receiveEpoch, true, null],
  ],
  solveWithExactEpoch: [s.solveWithExactEpoch, [sp3, request, receiveEpoch]],
  solveWithFallback: [s.solveWithFallback, [[], nav, request, {}, request]],
  sppInputsFromRinexObs: [s.sppInputsFromRinexObs, [nav, obs, {}]],
  sppInputsFromRtcmMsm: [
    s.sppInputsFromRtcmMsm,
    [nav, [msm], () => ({ epoch: civil, tRxJ2000S: request.tRxJ2000S }), {}],
  ],
  solvePppAutoInitFloat: [s.solvePppAutoInitFloat, [sp3, pppEpochs, {}, {}]],
  solvePppAutoInitFloatWithStrategy: [
    s.solvePppAutoInitFloatWithStrategy,
    [sp3, pppEpochs, {}, {}, "reference"],
  ],
  solvePppAutoInitFixed: [s.solvePppAutoInitFixed, [sp3, pppEpochs, {}, {}, pppFixed]],
  solvePppAutoInitFixedWithStrategy: [
    s.solvePppAutoInitFixedWithStrategy,
    [sp3, pppEpochs, {}, {}, pppFixed, "reference"],
  ],
};

/** `value` with the option added to the object at `path`. */
function misplace(value, [key, ...rest]) {
  if (key === undefined) return { ...value, ...MISPLACED };
  if (key === "[]") return [misplace(value?.[0], rest)];
  if (key === "()") return (...args) => misplace(value(...args), rest);
  if (typeof key === "number") return value.with(key, misplace(value[key], rest));
  return { ...value, [key]: misplace(value?.[key], rest) };
}

test("the calls with NeQuick-G are all covered", () => {
  assert.deepEqual(
    placements.map(([name]) => name).filter((name) => !(name in CALLS)),
    [],
  );
  assert.deepEqual(
    placements.flatMap(([name, strays]) =>
      strays.filter((object) => object.untyped).map(({ path }) => `${name} ${path.join(".")}`),
    ),
    [],
    "arguments without a type",
  );
});

for (const [name, strays] of placements) {
  test(`${name} refuses the arithmetic in objects without a use for it`, () => {
    const [call, args] = CALLS[name];
    const accepted = [];
    for (const path of new Set(strays.map((object) => object.path.join(" ")))) {
      const keys = path.split(" ").map((key, index) => (index === 0 ? Number(key) : key));
      let error;
      try {
        call(...misplace(args, keys));
      } catch (caught) {
        error = caught;
      }
      if (!(error instanceof TypeError && error.message.includes(OPTION))) {
        accepted.push(`${path}: ${error}`);
      }
    }
    assert.deepEqual(accepted, []);
  });
}

// --- the structs behind them ------------------------------------------------

/** Names that `use crate::...;` brings into a file, with the file of each. */
function imports(text) {
  const names = new Map();
  const expand = (item, path) => {
    const group = /^([\w:]*?)(?:::)?\{([^]*)\}$/.exec(item);
    if (!group) {
      const [full, alias] = item.split(/\s+as\s+/);
      const parts = [...path, ...full.split("::")];
      const name = parts.at(-1);
      if (parts.length > 1) names.set(alias ?? name, `${parts.at(-2)}::${name}`);
      return;
    }
    const inner = [""];
    let depth = 0;
    for (const char of group[2]) {
      if (char === "{") depth += 1;
      if (char === "}") depth -= 1;
      if (char === "," && depth === 0) inner.push("");
      else inner[inner.length - 1] += char;
    }
    const below = [...path, ...group[1].split("::").filter(Boolean)];
    for (const part of inner) if (part.trim()) expand(part.trim(), below);
  };
  for (const [, item] of text.matchAll(/^use (?:crate|super)::([^;]+);/gm)) expand(item.trim(), []);
  return names;
}

/** The structs in `files` (`[module, text]`) that can swallow the option. */
function openStructs(files) {
  const structs = new Map();
  const imported = new Map();
  for (const [module, source] of files) {
    const text = source.replace(/^[ \t]*\/\/[^\n]*\n/gm, "").replace(/ \/\/ [^\n]*/g, "");
    imported.set(module, imports(text));
    // An attribute ends on its line or, after indented lines, at the margin.
    const item =
      /((?:^#\[(?:[^\n]*\]|[^\n]*\n(?:[ \t][^\n]*\n)*[^\n]*\])\n)+)(?:pub(?:\([^)]*\))? )?struct (\w+)[^{;(]*\{\n([^]*?)^\}/gm;
    for (const [, attributes, name, fields] of text.matchAll(item)) {
      if (/\bDeserialize\b/.test(attributes)) {
        structs.set(`${module}::${name}`, { module, attributes, fields });
      }
    }
  }
  const holds = ({ fields }) => /\b_?nequick_g_arithmetic:/.test(fields);
  const reached = new Set([...structs].filter(([, item]) => holds(item)).map(([name]) => name));
  const holders = reached.size;
  const missing = [];
  for (const name of reached) {
    const { module, fields } = structs.get(name);
    for (const [, owner, type] of fields.matchAll(/(?:\b(\w+)::)?\b([A-Z]\w*)/g)) {
      const next = owner
        ? `${owner}::${type}`
        : (imported.get(module).get(type) ?? `${module}::${type}`);
      if (!structs.has(next) || reached.has(next)) continue;
      reached.add(next);
      const item = structs.get(next);
      if (!holds(item) && !item.attributes.includes("deny_unknown_fields")) {
        missing.push(`${next} in ${name}`);
      }
    }
  }
  return { holders, missing };
}

test("every struct below one with the option holds it or refuses it", () => {
  const directory = join(HERE, "../src");
  const files = readdirSync(directory)
    .filter((name) => name.endsWith(".rs"))
    .map((name) => [name.slice(0, -3), readFileSync(join(directory, name), "utf8")]);
  const { holders, missing } = openStructs(files);
  assert.ok(holders > 30, `${holders} structs with the option`);
  assert.deepEqual(missing, []);
});

test("the struct search reads every form of a declaration", () => {
  const request = `use serde::Deserialize;
use crate::{met::{MetInput, Other as Renamed}, exact};
use super::robust::RobustInput;

#[derive(Deserialize)]
struct Request {
    met: Option<MetInput>, // Vec<Ignored>
    other: Renamed,
    robust: RobustInput,
    local: Vec<Local>,
    strict: Strict,
    path: crate::path::ByPath,
    #[serde(default)]
    _nequick_g_arithmetic: Misplaced,
}

#[derive(Clone, Deserialize)]
#[serde(
    rename_all = "camelCase",
    default
)]
struct Local {
    a: f64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Strict {
    a: f64,
}

#[derive(Deserialize)]
struct Ignored {
    a: f64,
}
`;
  const plain = (name) => `#[derive(Deserialize)]\nstruct ${name} {\n    a: f64,\n}\n`;
  const { holders, missing } = openStructs([
    ["request", request],
    [
      "met",
      `${plain("MetInput")}\n#[derive(Deserialize)]\n/// Text.\npub(super) struct Other {\n    a: f64,\n}\n`,
    ],
    [
      "robust",
      `#[derive(\n    Clone,\n    Deserialize,\n)]\npub(crate) struct RobustInput {\n    a: f64,\n}\n`,
    ],
    ["path", `#[derive(Deserialize)]\npub(in crate::path) struct ByPath {\n    a: f64,\n}\n`],
  ]);
  assert.equal(holders, 1);
  assert.deepEqual(missing.map((entry) => entry.split(" ")[0]).sort(), [
    "met::MetInput",
    "met::Other",
    "path::ByPath",
    "request::Local",
    "robust::RobustInput",
  ]);
});
