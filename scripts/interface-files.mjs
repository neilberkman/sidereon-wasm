// The shared interface files of the engine: where they are, and how to read
// their tables. SIDEREON_CORE_DIR names the folder of the crate sidereon-core;
// without it the folder is the one of the crate this package pins.
import { execFileSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

export const root = dirname(dirname(fileURLToPath(import.meta.url)));

/** The folder `interface` of the pinned engine crate. */
export function interfaceDir() {
  let crate = process.env.SIDEREON_CORE_DIR;
  if (!crate) {
    const metadata = JSON.parse(
      execFileSync(
        "cargo",
        ["metadata", "--locked", "--format-version", "1", "--manifest-path", "Cargo.toml"],
        { cwd: root, encoding: "utf8", maxBuffer: 64 * 1024 * 1024 },
      ),
    );
    const packages = metadata.packages.filter((pkg) => pkg.name === "sidereon-core");
    if (packages.length !== 1) throw new Error(`sidereon-core: ${packages.length} packages`);
    crate = dirname(packages[0].manifest_path);
  }
  const dir = join(crate, "interface");
  if (!existsSync(dir)) throw new Error(`the engine crate has no interface folder: ${dir}`);
  return dir;
}

/** The rows of a table with a header line; `#` starts a comment line. */
export function parseTable(text, columns, name) {
  const rows = [];
  let header = false;
  for (const [index, line] of text.split("\n").entries()) {
    if (line === "" || line.startsWith("#")) continue;
    const cells = line.split("\t");
    if (!header) {
      if (cells.join("\t") !== columns.join("\t")) {
        throw new Error(`${name}:${index + 1}: the header is not ${columns.join(", ")}`);
      }
      header = true;
      continue;
    }
    if (cells.length !== columns.length) {
      throw new Error(`${name}:${index + 1}: ${cells.length} columns, not ${columns.length}`);
    }
    rows.push(Object.fromEntries(columns.map((column, at) => [column, cells[at]])));
  }
  if (!header) throw new Error(`${name}: no header line`);
  return rows;
}

export function readTable(path, columns, name) {
  return parseTable(readFileSync(path, "utf8"), columns, name);
}

export function subjects() {
  return readTable(
    join(root, "interface/subjects.tsv"),
    ["feature", "subject"],
    "interface/subjects.tsv",
  );
}

export function featuresFor(rows, entry) {
  return new Set(
    rows
      .filter(({ subject }) => subject === entry || subject === "both")
      .map(({ feature }) => feature),
  );
}
