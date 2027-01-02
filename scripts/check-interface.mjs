// Compares interface/coverage.tsv with the features of the pinned engine and
// with the type declarations of the built package.
import { readFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import ts from "typescript";
import { featuresFor, interfaceDir, readTable, root, subjects } from "./interface-files.mjs";

export const FEATURE_COLUMNS = ["feature", "digest", "title", "items"];
export const COVERAGE_COLUMNS = ["feature", "digest", "status", "names", "reason"];

/** Every exported name of a declaration file, with the members as `Name.member`. */
export function declaredNames(text) {
  const names = new Set();
  const file = ts.createSourceFile("package.d.ts", text, ts.ScriptTarget.Latest, true);
  const exported = (node) =>
    node.modifiers?.some((modifier) => modifier.kind === ts.SyntaxKind.ExportKeyword);
  const hidden = (node) =>
    node.modifiers?.some((modifier) => modifier.kind === ts.SyntaxKind.PrivateKeyword);
  const members = (owner, list) => {
    for (const member of list) {
      if (hidden(member)) continue;
      if (ts.isConstructorDeclaration(member)) names.add(`${owner}.constructor`);
      else if (member.name && (ts.isIdentifier(member.name) || ts.isStringLiteral(member.name))) {
        names.add(`${owner}.${member.name.text}`);
      }
    }
  };
  const typeMembers = (owner, type) => {
    if (ts.isTypeLiteralNode(type)) members(owner, type.members);
    else if (ts.isUnionTypeNode(type) || ts.isIntersectionTypeNode(type)) {
      for (const part of type.types) typeMembers(owner, part);
    } else if (ts.isParenthesizedTypeNode(type)) typeMembers(owner, type.type);
  };
  for (const node of file.statements) {
    if (!exported(node)) continue;
    if (ts.isVariableStatement(node)) {
      for (const declaration of node.declarationList.declarations) {
        names.add(declaration.name.text);
      }
      continue;
    }
    if (!node.name) continue;
    const name = node.name.text;
    names.add(name);
    if (
      ts.isClassDeclaration(node) ||
      ts.isInterfaceDeclaration(node) ||
      ts.isEnumDeclaration(node)
    ) {
      members(name, node.members);
    } else if (ts.isTypeAliasDeclaration(node)) {
      typeMembers(name, node.type);
    }
  }
  return names;
}

/** Every disagreement between the coverage table, the features and the names. */
export function coverageProblems(features, coverage, names) {
  const problems = [];
  const known = new Map(features.map((row) => [row.feature, row]));
  const covered = new Set();
  let previous = "";
  for (const row of coverage) {
    const say = (text) => problems.push(`${row.feature}: ${text}`);
    if (covered.has(row.feature)) say("two rows");
    else if (row.feature < previous) say("not in sorted order");
    covered.add(row.feature);
    previous = row.feature;
    const feature = known.get(row.feature);
    if (!feature) say("the engine has no such feature");
    else if (feature.digest !== row.digest) {
      say(`the feature changed: digest ${feature.digest}, looked at with ${row.digest}`);
    }
    const listed = row.names.split(" ").filter((name) => name !== "");
    if (!["full", "partial", "absent"].includes(row.status)) say(`unknown status "${row.status}"`);
    if (row.status === "absent" && listed.length > 0) say("absent, but names are listed");
    if (row.status !== "absent" && listed.length === 0) say("no names");
    for (const name of listed) if (!names.has(name)) say(`the package does not declare ${name}`);
    const reason = row.reason.trim();
    if (row.status === "full" && reason !== "") say("full, but a reason is given");
    if (row.status !== "full" && reason === "") say("no reason");
  }
  for (const { feature } of features)
    if (!covered.has(feature)) problems.push(`${feature}: no row`);
  return problems;
}

/** Names of both builds, and of the exact cache, which is a module of its own. */
function packageNames() {
  const read = (path) => declaredNames(readFileSync(join(root, path), "utf8"));
  const node = read("pkg/sidereon.d.cts");
  const names = new Set([...read("pkg/sidereon.d.ts")].filter((name) => node.has(name)));
  for (const name of read("types/exact-cache.d.ts")) names.add(name);
  return names;
}

export function subjectProblems(rows, coverage) {
  const problems = [];
  for (const [index, { feature, subject }] of rows.entries()) {
    if (feature !== coverage[index]?.feature)
      problems.push(`subjects.tsv: unexpected ${feature} at row ${index + 1}`);
    if (!["orbits", "positioning", "both", "full only"].includes(subject))
      problems.push(`${feature}: unknown subject "${subject}"`);
  }
  if (rows.length !== coverage.length)
    problems.push("subjects.tsv: expected one subject per feature");
  return problems;
}

export function entryProblems(coverage, features, names) {
  const problems = [];
  // A name used by two features is required if either one belongs here.
  const expected = new Set(
    coverage.filter((row) => features.has(row.feature)).flatMap((row) => row.names.split(" ")),
  );
  for (const { feature, names: listed } of coverage) {
    if (!listed) continue;
    const missing = listed.split(" ").filter((name) => !names.has(name));
    if (features.has(feature)) {
      if (missing.length) problems.push(`${feature}: missing ${missing.join(" ")}`);
    } else {
      const extra = listed.split(" ").filter((name) => names.has(name) && !expected.has(name));
      if (extra.length)
        problems.push(`${feature}: offered outside its subject: ${extra.join(" ")}`);
    }
  }
  return problems;
}

// Classes, constants, enums and functions that coverage.tsv does not
// already assign to a feature. A member also accounts for its owner.
export function helperProblems(text, coverage, helpers, entry) {
  const covered = new Set(
    coverage.flatMap((row) => row.names.split(" ").map((name) => name.split(".")[0])),
  );
  const actual = new Set();
  for (const [, name] of text.matchAll(/^export (?:class|enum|function|const) (\w+)/gm)) {
    if (!covered.has(name) && name !== "initSync") actual.add(name);
  }
  const problems = [];
  for (const { name, subject } of helpers) {
    if (!["orbits", "positioning", "both", "full only"].includes(subject))
      problems.push(`${name}: unknown subject "${subject}"`);
    if (entry === "full" || subject === entry || subject === "both") {
      if (!actual.delete(name)) problems.push(`missing or duplicate helper: ${name}`);
    }
  }
  for (const name of actual) problems.push(`unexpected helper: ${name}`);
  return problems;
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const features = readTable(join(interfaceDir(), "features.tsv"), FEATURE_COLUMNS, "features.tsv");
  const coverage = readTable(
    join(root, "interface/coverage.tsv"),
    COVERAGE_COLUMNS,
    "interface/coverage.tsv",
  );
  if (features.length === 0) throw new Error("features.tsv has no rows");
  const problems = coverageProblems(features, coverage, packageNames());
  const rows = subjects();
  problems.push(...subjectProblems(rows, coverage));
  const helpers = readTable(
    join(root, "interface/helpers.tsv"),
    ["name", "subject"],
    "interface/helpers.tsv",
  );
  for (const entry of ["full", "orbits", "positioning"]) {
    const selected = featuresFor(rows, entry);
    for (const ext of ["ts", "cts"]) {
      const path = `pkg/${entry === "full" ? "" : entry + "/"}sidereon.d.${ext}`;
      const text = readFileSync(join(root, path), "utf8");
      for (const issue of helperProblems(text, coverage, helpers, entry))
        problems.push(`${path}: ${issue}`);
      if (entry === "full") continue;
      const names = declaredNames(text);
      for (const issue of entryProblems(coverage, selected, names))
        problems.push(`${path}: ${issue}`);
    }
    if (entry !== "full") process.stdout.write(`${entry}: ${selected.size} features\n`);
  }
  for (const problem of problems) process.stderr.write(`${problem}\n`);
  const count = (status) => coverage.filter((row) => row.status === status).length;
  process.stdout.write(
    `${features.length} features: ${count("full")} full, ${count("partial")} partial, ` +
      `${count("absent")} absent; ${problems.length} problems\n`,
  );
  if (problems.length > 0) process.exitCode = 1;
}
