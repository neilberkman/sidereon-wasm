// Select individual tests, including those in files that cover several subjects.
// Follow references to local helpers and fixtures before selecting a test.
import { execFileSync } from "node:child_process";
import { mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import ts from "typescript";
import { createRequire } from "node:module";
import { featuresFor, subjects } from "./interface-files.mjs";

const require = createRequire(import.meta.url);
const full = require("@neilberkman/sidereon");
const fullModules = new Set(["../scripts/object-parameters.mjs", "../exact-cache.js"]);
const files = readdirSync("test")
  .filter((name) => name.endsWith(".test.mjs"))
  .map((name) => "test/" + name);
const options = "scripts/option-calls.mjs";
const program = ts.createProgram([...files, options], {
  allowJs: true,
  noLib: true,
  noResolve: true,
  target: ts.ScriptTarget.ESNext,
});
const checker = program.getTypeChecker();

function missingMembers(api) {
  const missingMethods = new Set();
  for (const [name, value] of Object.entries(api)) {
    if (!value.prototype) continue;
    for (const method of Object.getOwnPropertyNames(full[name])) {
      if (!method.startsWith("__") && !(method in value)) missingMethods.add(method);
    }
    for (const method of Object.getOwnPropertyNames(full[name].prototype)) {
      if (!method.startsWith("__") && !(method in value.prototype)) missingMethods.add(method);
    }
  }

  return missingMethods;
}

function selection(file, api, missingMethods) {
  const unavailable = new Set();
  const namespaces = new Set();
  const tests = new Set();
  const dependencies = new Map();
  const edits = [];
  const symbol = (node) => checker.getSymbolAtLocation(node);
  const absent = (key) => Object.hasOwn(full, key) && !Object.hasOwn(api, key);
  const tables = new Set();
  for (const statement of file.statements) {
    // Each property of a table used to register tests is a separate case.
    if (
      ts.isForOfStatement(statement) &&
      ts.isCallExpression(statement.expression) &&
      statement.expression.expression.getText() === "Object.entries"
    ) {
      tables.add(symbol(statement.expression.arguments[0]));
    }
    if (ts.isImportDeclaration(statement)) {
      const bindings = statement.importClause?.namedBindings;
      const source = statement.moduleSpecifier.text;
      if (source === "node:test") {
        if (statement.importClause?.name) tests.add(symbol(statement.importClause.name));
        for (const item of bindings?.elements ?? []) {
          if (["test", "it", "default"].includes((item.propertyName ?? item.name).text))
            tests.add(symbol(item.name));
        }
      }
      if (!bindings) continue;
      // These helpers inspect the entire package.
      if (fullModules.has(source)) {
        edits.push([statement.getStart(), statement.end, ""]);
        unavailable.add(statement);
      }
      if (!["@neilberkman/sidereon", "../pkg/sidereon.js"].includes(source)) continue;
      if (ts.isNamespaceImport(bindings)) namespaces.add(symbol(bindings.name));
      else {
        const supported = bindings.elements.filter((item) => {
          if (!absent((item.propertyName ?? item.name).text)) return true;
          unavailable.add(symbol(item.name));
          return false;
        });
        edits.push([
          bindings.getStart(),
          bindings.end,
          "{ " + supported.map((item) => item.getText()).join(", ") + " }",
        ]);
      }
    }
    if (ts.isVariableStatement(statement)) {
      for (const item of statement.declarationList.declarations) {
        if (
          [
            'await import("@neilberkman/sidereon")',
            'createRequire(import.meta.url)("@neilberkman/sidereon")',
          ].includes(item.initializer?.getText())
        )
          namespaces.add(symbol(item.name));
      }
    }
  }

  const tableRows = new Set();
  const registrations = new Set();
  function inspect(statement) {
    const references = new Set();
    dependencies.set(statement, references);
    function visit(node) {
      if (
        ts.isCallExpression(node) &&
        ts.isIdentifier(node.expression) &&
        tests.has(symbol(node.expression))
      )
        registrations.add(statement);
      if (
        ts.isForOfStatement(node) &&
        ts.isArrayLiteralExpression(node.expression) &&
        node.expression.elements.every((item) => namespaces.has(symbol(item))) &&
        ts.isVariableDeclarationList(node.initializer)
      ) {
        namespaces.add(symbol(node.initializer.declarations[0].name));
      }
      if (
        ts.isVariableDeclaration(node) &&
        ts.isObjectBindingPattern(node.name) &&
        node.initializer &&
        (namespaces.has(symbol(node.initializer)) ||
          node.initializer.getText() === 'await import("@neilberkman/sidereon")') &&
        node.name.elements.some((item) => absent((item.propertyName ?? item.name).text))
      ) {
        unavailable.add(statement);
      }
      if (ts.isPropertyAccessExpression(node)) {
        if (
          (namespaces.has(symbol(node.expression)) && absent(node.name.text)) ||
          missingMethods.has(node.name.text)
        )
          unavailable.add(statement);
      }
      if (ts.isIdentifier(node)) {
        const ref = symbol(node);
        if (unavailable.has(ref)) unavailable.add(statement);
        for (let decl of ref?.declarations ?? []) {
          while (decl.parent && decl.parent !== file) decl = decl.parent;
          references.add(decl);
        }
      }
      ts.forEachChild(node, visit);
    }
    visit(statement);
  }
  for (const statement of file.statements) {
    if (ts.isImportDeclaration(statement)) continue;
    const decl = ts.isVariableStatement(statement) && statement.declarationList.declarations[0];
    if (
      decl &&
      decl.initializer &&
      ts.isObjectLiteralExpression(decl.initializer) &&
      (tables.has(symbol(decl.name)) || (file.fileName === options && decl.name.text === "calls"))
    ) {
      for (const row of decl.initializer.properties) {
        tableRows.add(row);
        inspect(row);
      }
    } else inspect(statement);
  }
  let size;
  do {
    size = unavailable.size;
    for (const [statement, references] of dependencies) {
      if (!references.isDisjointFrom(unavailable)) unavailable.add(statement);
    }
  } while (size !== unavailable.size);
  let selected = file.fileName === options;
  for (const statement of dependencies.keys()) {
    if (unavailable.has(statement)) {
      const comma = tableRows.has(statement) && file.text[statement.end] === ",";
      edits.push([statement.getStart(), statement.end + Number(comma), ""]);
    } else if (registrations.has(statement)) selected = true;
  }
  return selected ? edits.sort(([a], [b]) => b - a) : null;
}

function run(entry, names = []) {
  const log = `.cache/${entry}-tests.jsonl`;
  const hooks = entry === "full" ? [] : ["--import", "./scripts/entry-loader.mjs"];
  execFileSync(
    process.execPath,
    [
      ...hooks,
      "--test",
      "--test-concurrency=2",
      "--test-reporter=spec",
      "--test-reporter-destination=stdout",
      "--test-reporter=./scripts/entry-reporter.mjs",
      "--test-reporter-destination=" + log,
      ...names,
    ],
    { env: { ...process.env, SIDEREON_ENTRY: entry === "full" ? "" : entry }, stdio: "inherit" },
  );
  return readFileSync(log, "utf8")
    .trim()
    .split("\n")
    .map((line) => JSON.parse(line).join("\t"));
}

// Compare the tests that actually ran, independent of the selection logic.
// Count duplicate titles separately. An obsolete exclusion fails too.
function checkSelection(entry, all, ran, api, missingMethods) {
  const rows = subjects();
  const included = featuresFor(rows, entry);
  const absent = new Set(rows.map(({ feature }) => feature).filter((name) => !included.has(name)));
  for (const name of Object.keys(full)) if (!Object.hasOwn(api, name)) absent.add(name);
  for (const name of missingMethods) absent.add(name);
  const expected = new Map();
  for (const name of all) expected.set(name, (expected.get(name) ?? 0) + 1);
  function account(name) {
    if (!expected.get(name)) throw new Error(`${entry}: unexpected or already counted: ${name}`);
    expected.set(name, expected.get(name) - 1);
  }
  for (const name of ran) account(name);
  for (const line of readFileSync("scripts/entry-exclusions.tsv", "utf8")
    .trim()
    .split("\n")
    .slice(1)) {
    const [subject, reason, file, title] = line.split("\t");
    if (!reason || !file || !title || !["orbits", "positioning"].includes(subject))
      throw new Error(line);
    if (subject !== entry) continue;
    if (
      !absent.has(reason) &&
      !(fullModules.has(reason) && readFileSync(file, "utf8").includes(reason))
    )
      throw new Error(`${entry}: no missing dependency named ${reason} for ${file}: ${title}`);
    account(file + "\t" + title);
  }
  const missing = [...expected].filter(([, count]) => count).map(([name]) => name);
  if (missing.length) throw new Error(`${entry}: unaccounted tests\n${missing.join("\n")}`);
  process.stdout.write(
    `${entry}: ${ran.length} ran, ${all.length - ran.length} excluded of ${all.length} tests\n`,
  );
}
mkdirSync(".cache", { recursive: true });
const all = run("full");
for (const entry of ["orbits", "positioning"]) {
  const api = require("@neilberkman/sidereon/" + entry);
  const missing = missingMembers(api);
  const plan = {};
  for (const name of files) {
    const edits = selection(program.getSourceFile(name), api, missing);
    if (edits) plan[name] = edits;
  }
  const names = Object.keys(plan);
  if (!names.length) throw new Error(`No tests for ${entry}`);
  plan[options] = selection(program.getSourceFile(options), api, missing);
  writeFileSync(`.cache/${entry}.json`, JSON.stringify(plan));
  process.stdout.write(`${entry}: ${names.length} files\n`);
  checkSelection(entry, all, run(entry, names), api, missing);
}
