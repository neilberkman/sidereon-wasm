import { patchHandles } from "../scripts/entry-handles.mjs";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import {
  catchHandleReads,
  inlineInputReads,
  memoryDeclarations,
} from "../scripts/input-readers.mjs";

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

const reads =
  `function debugString() {}
function handleError(f, args) {
    try {
        return f.apply(this, args);
    } catch (e) {
        const idx = addToExternrefTable0(e);
        wasm.__wbindgen_exn_store(idx);
    }
}
` +
  ["length", "done"]
    .map(
      (field) => `function() { return handleError(function (arg0) {
    const ret = arg0.${field};
    return ret;
}, arguments); }`,
    )
    .join("\n");

test("changed scalar reads or handle conversions stop the build", () => {
  const code = inlineInputReads(reads, "loader");
  assert.match(code, /return arg0\.length >>> 0;/);
  assert.match(code, /return !!arg0\.done;/);
  for (const changed of [
    reads.replace("arg0.length", "(arg0.length)"),
    reads.replace("const ret = arg0.done", "let ret = arg0.done"),
    reads.replace("function handleError", "function handleErr"),
    reads.replace("__wbindgen_exn_store", "__exn_store"),
    reads + reads,
  ])
    assert.throws(() => inlineInputReads(changed, "loader"), /loader/);
  const handle = `__catchNextHandle();
    static __unwrap(jsValue) {}
    __wbg_sp3_unwrap: function(arg0) {
      const ret = Sp3.__unwrap(arg0);
      return ret;
    }`;
  assert.match(catchHandleReads(handle, "loader"), /handleError/);
  assert.throws(() => catchHandleReads(handle.replace("__catchNextHandle();", ""), "loader"));
  assert.throws(
    () => catchHandleReads(handle + handle.replace("const ret", "let ret"), "loader"),
    /loader/,
  );
});

test("memory declarations have one checked order in each output", () => {
  for (const prefix of ["export const ", "    readonly "]) {
    const lines = (names) => names.map((name) => prefix + name + ": T;\n").join("");
    const first = lines(["__wbindgen_malloc", "__wbindgen_realloc"]);
    const last = lines([
      "__wbindgen_exn_store",
      "__externref_table_alloc",
      "__wbindgen_externrefs",
    ]);
    for (const input of [first + last, last + first]) {
      assert.equal(memoryDeclarations(input, "types"), first + last);
      for (const changed of [
        input.replace("malloc:", "malloc :"),
        input.replace("realloc", "other"),
        input + first,
      ]) {
        assert.throws(() => memoryDeclarations(changed, "types"), /types/);
      }
    }
  }
});

test("the build replaces pointer access in every class and argument", () => {
  const loader = `class Source {
    __destroy_into_raw() {
        return this.__wbg_ptr;
    }
    free() {
        this.__destroy_into_raw();
    }
}
function read(source) {
    _assertClass(source, Source);
    return source.__wbg_ptr;
}`;
  const guard = (code) => patchHandles(code, "loader");
  for (const code of [
    loader,
    loader.replace("class Source {", "class Source  {"),
    loader.replace("_assertClass(source, Source)", "_assertClass(source,Source)"),
    loader.replace("_assertClass(source, Source);", ""),
  ]) {
    const result = guard(code);
    assert.match(result, /if \(this\[__ptr\] === undefined\)/);
    assert.match(result, /return source\[__ptr\]/);
    assert.doesNotMatch(result, /\.__wbg_ptr/);
  }
  assert.throws(() => guard(loader.replace("source.__wbg_ptr", 'source["__wbg_ptr"]')), /loader/);
  assert.throws(() => guard(loader.replace("this.__wbg_ptr", 'this["__wbg_ptr"]')), /loader/);
  assert.throws(() => guard(loader + "\nclass Other {\n}"), /no pointer in Other/);
});
