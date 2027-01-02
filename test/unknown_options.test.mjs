import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

import { objectParameters } from "../scripts/object-parameters.mjs";
import * as s from "@neilberkman/sidereon";
import { calls, UNKNOWN } from "../scripts/option-calls.mjs";

const here = fileURLToPath(new URL(".", import.meta.url));
const records = JSON.parse(
  readFileSync(new URL("../scripts/data-records.json", import.meta.url), "utf8"),
);

// Without a file system there is no DtedTerrain to call.
const NO_INSTANCE = ["DtedTerrain#heightBatch 1", "DtedTerrain#heightMWithOptions 2"];

test("an unknown option is refused before anything else", () => {
  for (const [place, call] of Object.entries(calls)) {
    assert.throws(
      call,
      (error) => error instanceof TypeError && error.message.includes(UNKNOWN),
      place,
    );
  }
});

test("a series refuses an unknown option", () => {
  const series = { samples: [], farme: "ecef" };
  const refused = (name) => (error) => error instanceof TypeError && error.message.includes(name);
  assert.throws(() => s.velocityMidas(series), refused("farme"));
  assert.throws(() => s.fitTrajectory(series), refused("farme"));
  assert.throws(() => s.detectSteps(series), refused("farme"));
});

// DGNSS never applies atmospheric corrections.
test("a DGNSS solve refuses switches of atmospheric corrections", () => {
  using sp3 = s.loadSp3(
    readFileSync(new URL("fixtures/sp3/g02_ecef_two_epoch.sp3", import.meta.url)),
  );
  assert.throws(
    () => sp3.dgnssSolve({ corrections: { troposphere: true } }),
    (error) => error instanceof TypeError && error.message.includes("corrections"),
  );
});

// Runs the other test files once more with scripts/option-probe.mjs, which adds
// an unknown property to every plain object that a function of the package takes.
// An argument that is a data record, where further properties are allowed, has
// its place in scripts/data-records.json. A new function with an object
// parameter that no test calls fails here too: call it in a test, or add it to
// scripts/option-calls.mjs.
test("every function refuses an unknown option by name", { timeout: 1_200_000 }, () => {
  const folder = mkdtempSync(join(tmpdir(), "option-probe-"));
  const log = join(folder, "log.jsonl");
  const parameterFile = join(folder, "parameters.json");
  try {
    const parameters = objectParameters();
    writeFileSync(parameterFile, JSON.stringify(parameters));
    const files = readdirSync(here)
      .filter((file) => file.endsWith(".test.mjs") && file !== "unknown_options.test.mjs")
      .map((file) => join(here, file));
    const env = {
      ...process.env,
      OPTION_PROBE_LOG: log,
      OPTION_PROBE_PARAMETERS: parameterFile,
    };
    // Without it the child reports to this process instead of running as its own.
    delete env.NODE_TEST_CONTEXT;
    const probe = new URL("../scripts/option-probe.mjs", import.meta.url).href;
    spawnSync(process.execPath, ["--import", probe, "--test", "--test-concurrency=2", ...files], {
      env,
      stdio: "ignore",
    });

    const outcomes = new Map();
    for (const line of readFileSync(log, "utf8").trim().split("\n")) {
      const [place, outcome] = JSON.parse(line);
      // One refusal by name is enough: another caller may lack a required part.
      if (outcomes.get(place) !== "refused") outcomes.set(place, outcome);
    }
    const faults = [...outcomes]
      .filter(([place, outcome]) => {
        return outcome !== "refused" && outcome !== "not repeatable" && !(place in calls);
      })
      .map(([place, outcome]) => `${place}: ${outcome}`)
      .sort();
    assert.deepEqual(faults, []);

    const checked = [
      ...[...outcomes].filter(([, outcome]) => outcome === "refused").map(([place]) => place),
      ...Object.keys(calls),
      ...Object.entries(records).flatMap(([name, places]) => places.map((p) => `${name} ${p}`)),
      ...NO_INSTANCE,
    ];
    const unchecked = Object.entries(parameters)
      .flatMap(([name, kinds]) =>
        kinds.flatMap((kind, index) => (kind === "object" ? [`${name} ${index}`] : [])),
      )
      .filter((id) => !checked.some((place) => place === id || place.startsWith(`${id} `)));
    assert.deepEqual(unchecked, []);
  } finally {
    rmSync(folder, { recursive: true });
  }
});
