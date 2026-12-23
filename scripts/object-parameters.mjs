// The parameters of the package functions that take a plain object, read from
// the generated declarations, for test/unknown_options.test.mjs.
import { fileURLToPath } from "node:url";
import ts from "typescript";

const declarations = fileURLToPath(new URL("../pkg-node/sidereon.d.ts", import.meta.url));

/** `"object"`, `"any"` or `undefined` for a parameter that takes no plain object. */
function kindOf(checker, type) {
  if (type.flags & (ts.TypeFlags.Any | ts.TypeFlags.Unknown)) return "any";
  const members = type.isUnion() ? type.types : [type];
  const isPlain = members.some((member) => {
    if (!(member.flags & (ts.TypeFlags.Object | ts.TypeFlags.Intersection))) return false;
    if (checker.isArrayLikeType(member) || member.getCallSignatures().length > 0) return false;
    const declared = member.symbol?.declarations ?? [];
    // Classes of the package and of the language are handles, not options.
    if (declared.some(ts.isClassDeclaration)) return false;
    return declared.every((node) => node.getSourceFile().fileName === declarations);
  });
  return isPlain ? "object" : undefined;
}

/** `{ [function name]: kinds of its parameters }`, with the names of scripts/option-probe.mjs. */
export function objectParameters() {
  const program = ts.createProgram([declarations], { target: ts.ScriptTarget.ESNext });
  const checker = program.getTypeChecker();
  const found = {};
  const add = (name, parameters) => {
    const kinds = parameters.map(
      (parameter) => kindOf(checker, checker.getTypeAtLocation(parameter)) ?? null,
    );
    const known = found[name];
    found[name] = known ? known.map((kind, index) => kind ?? kinds[index] ?? null) : kinds;
  };
  for (const node of program.getSourceFile(declarations).statements) {
    if (ts.isFunctionDeclaration(node)) add(node.name.text, node.parameters);
    if (!ts.isClassDeclaration(node)) continue;
    for (const member of node.members) {
      if (ts.isConstructorDeclaration(member)) add(`new ${node.name.text}`, member.parameters);
      if (!ts.isMethodDeclaration(member) || !ts.isIdentifier(member.name)) continue;
      const isStatic = member.modifiers?.some(({ kind }) => kind === ts.SyntaxKind.StaticKeyword);
      add(`${node.name.text}${isStatic ? "." : "#"}${member.name.text}`, member.parameters);
    }
  }
  return found;
}
