import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

test("the build refuses WebAssembly files of equal length with different bytes", () => {
  const build = mkdtempSync(join(tmpdir(), "sidereon-wasm-"));
  try {
    for (const [directory, byte] of [
      ["pkg", 0],
      ["pkg-node", 1],
    ]) {
      const folder = join(build, directory);
      mkdirSync(folder);
      writeFileSync(join(folder, "sidereon_bg.wasm"), Uint8Array.of(byte));
    }
    const script = fileURLToPath(new URL("../scripts/postbuild.mjs", import.meta.url));
    const result = spawnSync(process.execPath, [script], { cwd: build, encoding: "utf8" });
    assert.equal(result.status, 1);
    assert.match(result.stderr, /cannot share one WebAssembly file/);
  } finally {
    rmSync(build, { recursive: true });
  }
});
