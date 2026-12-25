import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = dirname(dirname(fileURLToPath(import.meta.url)));
const registry = "registry+https://github.com/rust-lang/crates.io-index";
const coreVersion = "4.11.0";
const coreRevision = "83343f76ea07b4ccc679928dd476b2b356447888";
const trlsVersion = "0.15.0";
const trlsRevision = "566a27b199d6e131231da2f29fd5ce2172150548";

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
    const requirement = owner.dependencies.find((dependency) => dependency.name === name);
    assert.equal(requirement.req, `=${version}`, `${manifest}: ${name} exact version`);
    assert.equal(requirement.source, registry, `${manifest}: ${name} registry requirement`);
    const packages = metadata.packages.filter((pkg) => pkg.name === name);
    assert.equal(packages.length, 1, `${manifest}: ${name} package count`);
    const pkg = packages[0];
    assert.equal(pkg.version, version, `${manifest}: ${name} version`);
    assert.equal(pkg.source, registry, `${manifest}: ${name} source`);
    const directory = dirname(pkg.manifest_path);
    const vcs = JSON.parse(readFileSync(join(directory, ".cargo_vcs_info.json"), "utf8"));
    assert.equal(vcs.git.sha1, revision, `${name}: published revision`);
    if (name !== "sidereon-core") continue;
    for (const relpath of [
      "tides/mod.rs",
      "tides/ocean.rs",
      "tides/ocean_rtklib.rs",
      "igs_erp/zonal_tides.rs",
      "rtk_filter/relpos_tide.rs",
    ]) {
      assert.deepEqual(
        readFileSync(join(root, `third_party_source/sidereon-core-${coreVersion}`, relpath)),
        readFileSync(join(directory, "src", relpath)),
        `published IERS-derived source: ${relpath}`,
      );
    }
    for (const [bundled, upstream] of [
      ["licenses/ERFA-BSD-3-Clause.txt", "ERFA-LICENSE.txt"],
      ["licenses/IERS-Conventions-Software-License.txt", "IERS-CONVENTIONS-SOFTWARE-LICENSE.txt"],
      ["licenses/SciPy-BSD-3-Clause.txt", "SCIPY-LICENSE.txt"],
      ["licenses/OREKIT-NOTICE.txt", "OREKIT-NOTICE.txt"],
      ["licenses/HIPPARCHUS-NOTICE.txt", "HIPPARCHUS-NOTICE.txt"],
      ["licenses/BOOST-LICENSE.txt", "BOOST-LICENSE.txt"],
      ["licenses/RTKLIB-LICENSE.txt", "RTKLIB-LICENSE.txt"],
      ["licenses/GEOGRAPHICLIB-LICENSE.txt", "GEOGRAPHICLIB-LICENSE.txt"],
      ["licenses/NETLIB-LICENSE.txt", "NETLIB-LICENSE.txt"],
    ]) {
      assert.deepEqual(
        readFileSync(join(root, bundled)),
        readFileSync(join(directory, upstream)),
        `published license/notice: ${bundled}`,
      );
    }
  }
}

const fixture = JSON.parse(readFileSync(join(root, "test/fixtures/core_goldens.json"), "utf8"));
assert.equal(fixture.coreRev, coreRevision, "fixture core revision");
const generator = readFileSync(join(root, "test/golden-gen/src/main.rs"), "utf8");
assert.ok(generator.includes(`const CORE_REV: &str = "${coreRevision}";`));
const notices = readFileSync(join(root, "THIRD-PARTY-NOTICES.md"), "utf8");
assert.ok(notices.includes(`\`sidereon-core\` (\`${coreVersion}\``));
assert.ok(notices.includes(coreRevision));
assert.ok(notices.includes("© EU 2011-2026"));
process.stdout.write(
  "Published core versions, registry sources, revisions, and bundled third-party sources match.\n",
);
