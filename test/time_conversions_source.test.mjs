// Times are converted by the engine only. This test reads the sources of the
// package and refuses a hand-built conversion: the constants of the day, the
// epochs and the Unix units, and arithmetic on the parts of a split Julian date.

import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync, statSync } from "node:fs";
import { dirname, join, relative } from "node:path";
import { fileURLToPath } from "node:url";

const root = dirname(dirname(fileURLToPath(import.meta.url)));

const digits = (text) => text.split("").join("_?");
// `number` not inside a longer number or a name.
const number = (text) => `(?<![\\w.])${text}(?![\\d_]*\\d)`;
const FORMS = [
  ["day length", number(digits("86400"))],
  ["week length", number(digits("604800"))],
  ["J2000 Julian date", number(`${digits("24515")}_?4_?[45]`)],
  ["Unix epoch Julian date", number(`${digits("244058")}_?[78]`)],
  ["MJD origin", number(`${digits("240000")}_?[01]`)],
  ["J2000 Unix time", number(digits("946728000"))],
  ["GPS epoch Unix time", number(digits("315964800"))],
  ["1e6 or 1e9 step", number(`(?:${digits("1000000")}(?:_?0_?0_?0)?|1(?:\\.0)?[eE]\\+?[69])`)],
  ["millisecond to microsecond step", "\\*\\s*1_?000n\\b"],
  ["engine time constant", "\\b(?:J2000_JD|UNIX_EPOCH_\\w+|J2000_UNIX_\\w+|\\w+_PER_DAY\\w*)\\b"],
  ["split date built by hand", "(?<!-> |for )\\bJulianDateSplit\\s*\\{|\\bJulianDateSplit::new\\b"],
  [
    "arithmetic on a split date",
    "\\b(?:jd_whole|mjd_whole|tt_fraction|ut1_fraction|tdb_fraction|jd_fraction)\\)?\\s*[-+*/]" +
      "(?!/)|[-+*/]\\s*(?:\\w+\\.)*(?:jd_whole|mjd_whole|tt_fraction|ut1_fraction|tdb_fraction|jd_fraction)\\b",
  ],
  [
    "older split-date function",
    "(?<!fn |\\.)\\b(?:split_julian_date|split_julian_date_from_j2000_seconds|split_julian_date_add_seconds|j2000_seconds_from_split)\\s*\\(",
  ],
].map(([name, source]) => [name, new RegExp(source)]);

// Lines that hold one of the forms and convert no time. The key is the file
// and the trimmed line; every entry has to be in use.
const ALLOWED = new Map(
  [
    [
      "src/frames.rs",
      "const SECONDS_PER_DAY: f64 = 86_400.0;",
      "scales Delta-T, a difference of two scales, to seconds",
    ],
    [
      "src/frames.rs",
      "(self.inner.tt_fraction - self.inner.ut1_fraction) * SECONDS_PER_DAY",
      "Delta-T; the engine has no function for it",
    ],
    [
      "src/frames.rs",
      "Ok((ts.tt_fraction - ts.ut1_fraction) * SECONDS_PER_DAY)",
      "Delta-T; the engine has no function for it",
    ],
    [
      "src/frames.rs",
      "j2000_seconds_from_split(jd_whole, jd_fraction)",
      "splitJdToJ2000Seconds, which is this engine function",
    ],
    ["src/frames.rs", "const LAST_UTC_JD: [f64; 2] = [1.0e9, 0.0];", "limit of an input check"],
    [
      "src/marshal.rs",
      "normalize_julian_date_split(whole, fraction).unwrap_or(JulianDateSplit {",
      "hands a refused pair on unchanged",
    ],
    [
      "src/marshal.rs",
      "j2000_seconds_from_split(split.jd_whole, split.fraction)",
      "a date beyond the f64 range of seconds",
    ],
    ["src/broadcast_comparison.rs", "let max_epochs = 1_000_000usize;", "a number of epochs"],
    [
      "src/sat_metadata.rs",
      'integer_u32(second_of_day, "second of day above 86400").map_err(sat_metadata_error)?;',
      "text of an error",
    ],
    [
      "src/sgp4.rs",
      "(self.los_unix_us - self.aos_unix_us) as f64 / 1.0e6",
      "the duration of a pass",
    ],
  ].map(([file, line, reason]) => [`${file}: ${line}`, reason]),
);

function isComment(line) {
  return /^(?:\/\/|\/\*|\*)/.test(line);
}

/** The hand-built conversions in `text`, as `{ line, form, key }`. */
function handBuilt(file, text) {
  const found = [];
  // Rust unit tests state expected values; their lines are blanked.
  const code = text.replace(/^#\[cfg\(test\)\]\nmod [\s\S]*?^\}$/gm, (tests) =>
    tests.replace(/[^\n]/g, ""),
  );
  code.split("\n").forEach((raw, index) => {
    const line = raw.trim();
    if (isComment(line)) return;
    const form = FORMS.find(([, pattern]) => pattern.test(line.replace(/\s\/\/ .*$/, "")));
    if (form) found.push({ line: index + 1, form: form[0], key: `${file}: ${line}` });
  });
  return found;
}

function sources() {
  const files = [];
  const walk = (directory) => {
    for (const name of readdirSync(directory)) {
      const path = join(directory, name);
      if (statSync(path).isDirectory()) walk(path);
      else if (/\.(?:rs|js|cjs|mjs|ts)$/.test(name)) files.push(path);
    }
  };
  walk(join(root, "src"));
  walk(join(root, "types"));
  files.push(join(root, "exact-cache.js"), join(root, "scripts", "postbuild.mjs"));
  return files.map((path) => relative(root, path).replaceAll("\\", "/"));
}

test("the sources hold no hand-built time conversion", () => {
  const files = sources();
  assert.ok(files.length > 100, "the sources were found");
  const used = new Set();
  const refused = [];
  for (const file of files) {
    for (const hit of handBuilt(file, readFileSync(join(root, file), "utf8"))) {
      if (ALLOWED.has(hit.key)) used.add(hit.key);
      else refused.push(`${file}:${hit.line} (${hit.form}) ${hit.key.slice(file.length + 2)}`);
    }
  }
  assert.deepEqual(refused, [], "use a function of sidereon_core::astro::time instead");
  assert.deepEqual(
    [...ALLOWED.keys()].filter((key) => !used.has(key)),
    [],
    "unused entries",
  );
});

test("each form of a hand-built time conversion is refused", () => {
  const planted = [
    "let days = seconds / 86_400.0;",
    "let days = seconds / 86400;",
    "let week = tow / 604_800.0;",
    "let jd = 2_451_545.0 + days;",
    "let midnight = 2451544.5;",
    "let jd = 2_440_587.5 + unix / day;",
    "let mjd = jd - 2_400_000.5;",
    "let j2000 = unix - 946_728_000;",
    "let gps = unix - 315964800;",
    "let us = seconds * 1e6;",
    "let us = seconds * 1.0e6;",
    "let ns = us.div_euclid(1_000_000);",
    "let s = nanos as f64 / 1.0e9;",
    "let s = nanos / 1_000_000_000;",
    "const us = BigInt(date.getTime()) * 1000n;",
    "let days = t / SECONDS_PER_DAY;",
    "let jd = J2000_JD + days;",
    "let split = JulianDateSplit { jd_whole: a, fraction: b };",
    "let split = JulianDateSplit::new(a, b)?;",
    "let jd = split.jd_whole + split.fraction;",
    "let jd = date + self.tt_fraction;",
    "let s = j2000_seconds_from_split(a, b);",
    "let (a, b) = split_julian_date(y, m, d, 0, 0, 0.0);",
  ];
  for (const line of planted) {
    assert.equal(handBuilt("src/planted.rs", `fn f() {\n    ${line}\n}\n`).length, 1, line);
  }
  const beside = "#[cfg(test)]\nmod tests {\n    let a = 86_400;\n}\n\nlet b = 86_400;\n";
  assert.deepEqual(
    handBuilt("src/planted.rs", beside).map((hit) => hit.line),
    [6],
  );
  assert.deepEqual(
    handBuilt("src/planted.rs", "/// 86,400 s, or 86_400.0\nlet x = 186_400;\n"),
    [],
  );
});
