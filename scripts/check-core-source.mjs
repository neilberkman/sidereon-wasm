import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = dirname(dirname(fileURLToPath(import.meta.url)));
const coreVersion = "4.3.0";
const coreRevision = "cb192e33bae1625df8818aca83bce5dac69d7dfb";
const source = `git+https://github.com/neilberkman/sidereon?rev=${coreRevision}`;

for (const manifest of ["Cargo.toml", "test/golden-gen/Cargo.toml"]) {
  const metadata = JSON.parse(
    execFileSync(
      "cargo",
      ["metadata", "--locked", "--format-version", "1", "--manifest-path", manifest],
      { cwd: root, encoding: "utf8", maxBuffer: 16 * 1024 * 1024 },
    ),
  );
  const owner = metadata.packages.find((pkg) => pkg.manifest_path === join(root, manifest));
  assert.ok(owner, `${manifest}: missing package`);
  const direct = ["sidereon", "sidereon-core"];
  if (manifest === "Cargo.toml") direct.push("trust-region-least-squares");
  for (const name of direct) {
    const requirement = owner.dependencies.find((dependency) => dependency.name === name);
    assert.equal(requirement.source, source, `${manifest}: ${name} revision requirement`);
  }
  for (const [name, version] of [
    ["sidereon", coreVersion],
    ["sidereon-core", coreVersion],
    ["trust-region-least-squares", "0.12.0"],
  ]) {
    const packages = metadata.packages.filter((pkg) => pkg.name === name);
    assert.equal(packages.length, 1, `${manifest}: ${name} package count`);
    const pkg = packages[0];
    assert.equal(pkg.version, version, `${manifest}: ${name} version`);
    assert.equal(pkg.source, `${source}#${coreRevision}`, `${manifest}: ${name} source`);
    if (name !== "sidereon-core") continue;
    const directory = dirname(pkg.manifest_path);
    for (const filename of ["mod.rs", "ocean.rs", "ocean_rtklib.rs", "pole.rs"]) {
      assert.deepEqual(
        readFileSync(join(root, `third_party_source/sidereon-core-${coreVersion}/tides`, filename)),
        readFileSync(join(directory, "src/tides", filename)),
        `pinned tide source: ${filename}`,
      );
    }
  }
}

const fixture = JSON.parse(readFileSync(join(root, "test/fixtures/core_goldens.json"), "utf8"));
assert.equal(fixture.coreRev, coreRevision, "fixture core revision");
const generator = readFileSync(join(root, "test/golden-gen/src/main.rs"), "utf8");
assert.ok(generator.includes(`const CORE_REV: &str = "${coreRevision}";`));
const notices = readFileSync(join(root, "THIRD-PARTY-NOTICES.md"), "utf8");
assert.ok(notices.includes(`sidereon-core\` ${coreVersion}`));
assert.ok(notices.includes(coreRevision));
process.stdout.write("Core versions, locked revisions, and bundled tide sources match.\n");
