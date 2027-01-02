// The shared cases of the engine, run through the public interface.
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { featuresFor, interfaceDir, subjects } from "../scripts/interface-files.mjs";
import { adapters, errorOutcome } from "./interface/adapters.mjs";
import { decodeInput, judge, readCases, readExceptions, tracked } from "./interface/runner.mjs";

const dir = interfaceDir();
const cases = readCases(join(dir, "cases"));
const exceptions = readExceptions(
  fileURLToPath(new URL("../interface/case-exceptions.tsv", import.meta.url)),
);
const file = (input) =>
  input.text === undefined ? readFileSync(join(dir, input.file)) : Buffer.from(input.text);
let ran = 0;

const entry = process.env.SIDEREON_ENTRY;
const selected = entry && featuresFor(subjects(), entry);
for (const item of cases) {
  if (selected && !selected.has(item.feature)) continue;
  test(`${item.id}: ${item.title}`, () => {
    const adapter = adapters[item.call];
    const whole = exceptions.some((row) => row.case === item.id && row.what === "*");
    if (adapter === undefined) {
      assert.ok(whole, `no adapter for the call ${item.call}`);
      return;
    }
    const input = tracked(decodeInput(item.input ?? {}), "input");
    const options = tracked(decodeInput(item.options ?? {}), "options");
    let outcome;
    try {
      const values = adapter(input.view, options.view, file);
      outcome = { values };
    } catch (error) {
      outcome = { error: errorOutcome(error) };
    }
    ran += 1;
    assert.deepEqual(judge(item, outcome, exceptions), []);
    const unread = [...input.unread(), ...options.unread()];
    assert.deepEqual(unread, [], "the adapter does not read every input and option");
  });
}

test("every exception names a case, and cases ran", (t) => {
  const ids = new Set(cases.map((item) => item.id));
  for (const row of exceptions) assert.ok(ids.has(row.case), `no case ${row.case}`);
  assert.ok(ran > 0);
  t.diagnostic(`${ran} of ${cases.length} cases ran, ${exceptions.length} exceptions`);
});
