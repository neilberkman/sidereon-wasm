// A parameter that a call can leave out is declared so. Without the question mark a
// parameter of the type `T | null | undefined` has to be written out, also where only
// optional parameters follow it.

import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";
import ts from "typescript";

const PATHS = [
  "pkg/sidereon.d.ts",
  "pkg/sidereon.d.cts",
  "pkg/orbits/sidereon.d.ts",
  "pkg/orbits/sidereon.d.cts",
  "pkg/positioning/sidereon.d.ts",
  "pkg/positioning/sidereon.d.cts",
  "types/exact-cache.d.ts",
  "types/sidereon-extra.d.ts",
];

const takesUndefined = (type) =>
  type !== undefined &&
  (type.kind === ts.SyntaxKind.UndefinedKeyword ||
    (ts.isUnionTypeNode(type) && type.types.some(takesUndefined)) ||
    (ts.isParenthesizedTypeNode(type) && takesUndefined(type.type)));

/** The parameters of `text` that take `undefined`, are not optional and end the required ones. */
export function writtenOutParameters(text) {
  const source = ts.createSourceFile("package.d.ts", text, ts.ScriptTarget.ESNext, true);
  const found = [];
  const visit = (node, owner) => {
    const name = node.name?.getText(source) ?? (ts.isConstructorDeclaration(node) ? "new" : "");
    const path = [owner, name].filter(Boolean).join(".");
    if (node.parameters !== undefined) {
      for (const parameter of [...node.parameters].reverse()) {
        if (parameter.questionToken || parameter.dotDotDotToken) continue;
        if (!takesUndefined(parameter.type)) break;
        found.push(`${path}(${parameter.name.getText(source)})`);
      }
    }
    ts.forEachChild(node, (child) => visit(child, path));
  };
  visit(source, "");
  return found;
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const root = resolve(fileURLToPath(new URL("..", import.meta.url)));
  let count = 0;
  for (const path of process.argv.length > 2 ? process.argv.slice(2) : PATHS) {
    for (const parameter of writtenOutParameters(readFileSync(resolve(root, path), "utf8"))) {
      process.stderr.write(`${path}: ${parameter} takes undefined and is not optional\n`);
      count += 1;
    }
  }
  if (count > 0) process.exitCode = 1;
}
