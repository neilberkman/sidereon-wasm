// A custom section can declare records for several subjects. Keep the types
// reachable from this entry's signatures, including declaration merging.
import ts from "typescript";

export function entryTypes(text, entry) {
  let marked = text.replace(
    /^export class (\w+) \{$/gm,
    `$&\n    private readonly __sidereonEntry?: "${entry}";`,
  );
  // Keep the record interfaces structural. Only the record alternative of a
  // handle union excludes disposable objects, including other entries' handles.
  marked = marked
    .replace(
      /\| (AlmanacRecordInput|CcsdsCucPFieldInput|ClockPolynomialInput|ClockSampleInput|GeoidReferenceInput|GeometryQualityThresholdsObject|IonexSlantPolicyInput|KeplerianElementsInput|SbasIonoGridInput)\b/g,
      "| ($1 & { free?: never })",
    )
    .replaceAll("CnavParametersJs | {", "CnavParametersJs | { free?: never;");
  if (entry === "full") return marked;
  // Domain errors are a union across subjects. Other error records describe
  // thrown values, so signatures alone cannot tell us which ones to retain.
  const orbitErrors = /^(Anomaly|Elements|Equinoctial|Propagation|Sgp4|Tle|LookAngle|Pass|Ndm)/;
  const positionErrors =
    /^(Ppp|Relpos|Rtk|Araim|Bias|Velocity|ScalarObservable|ExactCache|CoreIonex|CoreDted|CoreRtcm|CoreSbas)/;
  const hidden = (name) =>
    name === "ScenarioErrorDetail" ||
    (entry === "orbits" && name === "RinexSppAssemblySourceInput") ||
    (entry === "orbits" ? positionErrors : orbitErrors).test(name);
  marked = marked.replace(
    /export type DomainErrorDetail = ([^;]+);/,
    (_, types) =>
      "export type DomainErrorDetail = " +
      types
        .split(" | ")
        .filter((name) => !hidden(name))
        .join(" | ") +
      ";",
  );
  if (entry === "orbits") {
    marked = marked.replace(
      /^ *\| \{ kind: "(?:MISSING_TERRAIN_TILE|UNKNOWN_TERRAIN_ELEVATION|NON_WGS84_TERRAIN_TILE|TERRAIN_TILE|TERRAIN_TILE_ORIGIN|IONEX_\w+|SBAS_ENCODE|RTCM_ENCODE|RTCM_CONVERSION)"; [^\n]+ \}\n/gm,
      "",
    );
  }
  const file = ts.createSourceFile("entry.d.ts", marked, ts.ScriptTarget.Latest, true);
  const records = new Map();
  const keep = new Set();
  const follow = (node) => {
    if (keep.has(node)) return;
    keep.add(node);
    const visit = (part) => {
      if (
        ts.isIdentifier(part) &&
        (ts.isTypeReferenceNode(part.parent) || ts.isExpressionWithTypeArguments(part.parent))
      ) {
        for (const declaration of records.get(part.text) ?? []) follow(declaration);
      }
      ts.forEachChild(part, visit);
    };
    visit(node);
  };
  for (const node of file.statements) {
    if (!ts.isInterfaceDeclaration(node) && !ts.isTypeAliasDeclaration(node)) continue;
    const name = node.name.text;
    if (!records.has(name)) records.set(name, []);
    records.get(name).push(node);
  }
  // Public names for documented records, option variants and error details
  // that do not appear directly in the signatures.
  const helpers =
    entry === "orbits"
      ? ["NdmTextIssue"]
      : [
          "SppInputRequest",
          "SppInputRequestArgument",
          "SppNoPolicyRequest",
          "PppCycleSlipPolicy",
          "PppRaimStatus",
          "PppTecErrorKind",
          "SsrReferencePointTag",
          "SsrRtcmIngestReport",
        ];
  for (const name of ["Matrix3", "ProductSelectionFailure", ...helpers]) {
    if (!records.has(name)) throw new Error(`${entry}: missing type ${name}`);
    for (const node of records.get(name)) follow(node);
  }
  for (const node of file.statements) {
    if (!ts.isInterfaceDeclaration(node) && !ts.isTypeAliasDeclaration(node)) follow(node);
    else if (/Error(Detail)?$/.test(node.name.text) && !hidden(node.name.text)) follow(node);
  }
  // Keep aliases of public records, even when only the other spelling
  // appears in a function signature.
  for (const [name, nodes] of records) {
    for (const node of nodes) {
      if (
        !ts.isTypeAliasDeclaration(node) ||
        !ts.isTypeReferenceNode(node.type) ||
        node.type.typeArguments
      )
        continue;
      const target = node.type.typeName.getText(file);
      if (records.get(target)?.some((n) => keep.has(n)) && !hidden(name)) follow(node);
    }
  }
  return (
    file.statements
      .filter((node) => keep.has(node))
      .map((node) => node.getFullText(file))
      .join("") + "\n"
  );
}
