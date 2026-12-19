import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = dirname(dirname(fileURLToPath(import.meta.url)));
const registry = "registry+https://github.com/rust-lang/crates.io-index";
const coreVersion = "4.6.0";
const coreRevision = "5fcff301b860baa5a94c49ba6056d1e5a1ab9d06";
const trlsVersion = "0.13.1";
const trlsRevision = "7694336d9e25022fcb10df1485304e1762f84f54";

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
  for (const [name, version, revision] of [
    ["sidereon", coreVersion, coreRevision],
    ["sidereon-core", coreVersion, coreRevision],
    ["trust-region-least-squares", trlsVersion, trlsRevision],
  ]) {
    if (name !== "trust-region-least-squares" || manifest === "Cargo.toml") {
      const requirement = owner.dependencies.find((dependency) => dependency.name === name);
      assert.equal(requirement.req, `=${version}`, `${manifest}: ${name} exact version`);
      assert.equal(requirement.source, registry, `${manifest}: ${name} registry requirement`);
    }
    const packages = metadata.packages.filter((pkg) => pkg.name === name);
    assert.equal(packages.length, 1, `${manifest}: ${name} package count`);
    const pkg = packages[0];
    assert.equal(pkg.version, version, `${manifest}: ${name} version`);
    assert.equal(pkg.source, registry, `${manifest}: ${name} source`);
    const directory = dirname(pkg.manifest_path);
    const vcs = JSON.parse(readFileSync(join(directory, ".cargo_vcs_info.json"), "utf8"));
    assert.equal(vcs.git.sha1, revision, `${name}: published revision`);
    if (name !== "sidereon-core") continue;
    for (const filename of ["mod.rs", "ocean.rs", "ocean_rtklib.rs", "pole.rs"]) {
      assert.deepEqual(
        readFileSync(join(root, `third_party_source/sidereon-core-${coreVersion}/tides`, filename)),
        readFileSync(join(directory, "src/tides", filename)),
        `published tide source: ${filename}`,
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
process.stdout.write(
  "Published core versions, registry sources, revisions, and bundled tide sources match.\n",
);
