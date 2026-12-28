// Times are converted by the engine only. This test reads the sources of the
// package and refuses a hand-built conversion: the constants of the day, the
// epochs and the Unix units, however they are written, offsets between time
// scales, and arithmetic on the parts of a split Julian date.

import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync, statSync } from "node:fs";
import { dirname, join, relative } from "node:path";
import { fileURLToPath } from "node:url";

const root = dirname(dirname(fileURLToPath(import.meta.url)));

// Numbers are compared by value, so 86400, 86_400.0 and 8.64e4 are one form.
const NUMBER = /(?<![\w.])\d[\d_]*(?:\.\d[\d_]*|\.(?![.\w]))?(?:[eE][+-]?\d+)?/g;
const CONSTANTS = [
  ["day length", (x) => near(x, 86_400) || near(x, 1440)],
  ["hour length", (x) => near(x, 3600)],
  ["week length", (x) => near(x, 604_800)],
  ["J2000 Julian date", (x) => x >= 2_451_544 && x <= 2_451_546],
  ["Unix epoch Julian date", (x) => x >= 2_440_587 && x <= 2_440_589],
  ["GPS epoch Julian date", (x) => x >= 2_444_244 && x <= 2_444_245],
  ["MJD origin", (x) => x >= 2_400_000 && x <= 2_400_001],
  ["MJD of an epoch", (x) => [40_587, 44_244, 51_544, 51_544.5].includes(x)],
  ["J2000 Unix time", (x) => Math.abs(x - 946_728_000) <= 86_400],
  ["GPS epoch Unix time", (x) => Math.abs(x - 315_964_800) <= 86_400],
  ["GPS epoch in J2000 seconds", (x) => Math.abs(x - 630_763_200) <= 86_400],
  ["1e6 or 1e9 step", (x) => [1e6, 1e9, 1e-6, 1e-9].includes(x)],
  ["TT offset", (x) => [32.184, 51.184].includes(x)],
];
const near = (x, constant) => Math.abs(x / constant - 1) < 1e-3;

const TIME_UNIT =
  "(?:\\w*_)?(?:us|ns|ms|micros|nanos|millis|\\w*(?:microseconds|nanoseconds|milliseconds))(?:_\\w+)?";
const SCALE =
  "(?:\\w*_)?(?:tai|gps|gpst|utc|unix|tt|tdb|ut1|bdt|gst|glonasst|jd|mjd|j2000)(?:_\\w+)?";
const CAST = "\\)?(?:\\s+as\\s+\\w+)?\\)?";
const SPLIT = "(?:jd_whole|mjd_whole|whole|fraction|\\w+_fraction|fraction_\\w+)";
const FORMS = [
  [
    "day built from its parts",
    "\\*\\s*(?:60|24)(?:\\.0?)?\\b(?:.*[*/(]\\s*(?:60|24)(?:\\.0?)?\\b)",
  ],
  ["day built from its parts", "\\b(?:60|24)(?:\\.0?)?\\s*\\*.*\\b(?:60|24)(?:\\.0?)?\\b"],
  [
    "power of ten",
    "\\b1_?0(?:\\.0?)?(?:_?[iuf]\\d+)?\\s*\\.\\s*(?:pow|powi|powf)\\(\\s*-?[369]\\b",
  ],
  ["step between units of a second", `\\b${TIME_UNIT}${CAST}\\s*[*/%]\\s*1_?000\\b`],
  ["step between units of a second", `\\b1_?000(?:\\.0)?\\s*\\*\\s*${TIME_UNIT}\\b`],
  [
    "step between units of a second",
    `\\b${TIME_UNIT}${CAST}\\s*\\.\\s*(?:\\w+_)?(?:mul|div|rem|div_euclid|rem_euclid)\\(\\s*1_?000\\b`,
  ],
  ["millisecond to microsecond step", "[*/]\\s*1_?000n\\b"],
  ["offset between time scales", `\\b${SCALE}${CAST}\\s*[-+]\\s*\\d`],
  ["offset between time scales", "\\bLEAP_SECONDS?\\b|[-+]\\s*(?:\\w+\\.)*leap_seconds?\\b"],
  ["engine time constant", "\\b(?:J2000_JD|UNIX_EPOCH_\\w+|J2000_UNIX_\\w+|\\w+_PER_DAY\\w*)\\b"],
  ["split date built by hand", "(?<!-> |for )\\bJulianDateSplit\\s*\\{|\\bJulianDateSplit::new\\b"],
  [
    "arithmetic on a split date",
    `(?<![\\w:])${SPLIT}\\)?\\s*[-+*/](?![/=>])|[-+*/]\\s*(?:\\w+\\.)*${SPLIT}\\b(?!\\()`,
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
    [
      "src/frames.rs",
      "JulianDateSplit { jd_whole, fraction }.to_jd()",
      "hands the two parts of a JulianDate to the engine's sum",
    ],
    ["src/broadcast_comparison.rs", "let max_epochs = 1_000_000usize;", "a number of epochs"],
    [
      "src/broadcast_comparison.rs",
      "while t <= to_j2000_s + 1.0e-6 {",
      "keeps the last step of a window",
    ],
    [
      "src/data_distribution.rs",
      "let rounded = js_sys::Date::new(&JsValue::from_f64(round(milliseconds / 1_000.0) * 1_000.0));",
      "drops the milliseconds of a Date",
    ],
    ["src/marshal.rs", "(a - b).abs() <= 1.0e-6", "tolerance of a comparison"],
    [
      "src/rinex_clock.rs",
      '#[serde(rename = "LEAP_SECONDS", rename_all = "camelCase")]',
      "name of a header record",
    ],
    [
      "src/rinex_clock.rs",
      '| { kind: "LEAP_SECONDS"; seconds: string; secondsNumber: number | null }',
      "name of a header record",
    ],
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

/** The name of the form that `line` holds, or undefined. */
function formOf(line) {
  const values = (line.match(NUMBER) ?? []).map((text) => Number(text.replaceAll("_", "")));
  const constant = CONSTANTS.find(([, matches]) => values.some(matches));
  return (constant ?? FORMS.find(([, pattern]) => pattern.test(line)))?.[0];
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
    const form = formOf(line.replace(/\s\/\/ .*$/, ""));
    if (form) found.push({ line: index + 1, form, key: `${file}: ${line}` });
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
    "let days = seconds / (24.0 * 3600.0);",
    "let seconds = hours * 60 * 60 * 24;",
    "let seconds = hour * 3600 + minute * 60;",
    "let seconds = 8.64e4 * days;",
    "let minutes = days * 1440.0;",
    "let ns = us * 1_000;",
    "let ns = epoch_us as i64 * 1000;",
    "let ns = us.saturating_mul(1_000);",
    "let ms = us / 1_000;",
    "let ms = us.div_euclid(1000);",
    "let ms = epoch_microseconds / 1000.0;",
    "let us = 1000 * ms;",
    "let s = ns / 10_i64.pow(9);",
    "let us = s * 10f64.powi(6);",
    "let j2000 = t - 9.46728e8;",
    "let j2000 = gps + 630_763_200.0;",
    "let jd = 2.451545e6 + x;",
    "let jd = 2_451_545. + x;",
    "let mjd = 51_544.5 + days;",
    "let tt = tai + 32.184;",
    "let tai = gps + 19.0;",
    "let gps = unix + 18;",
    "let gps = unix_s as f64 - 315_964_782.0;",
    "let gps = utc_s + leap_seconds;",
    "let jd = whole + fraction;",
    "let seconds = (whole - base) + day_fraction;",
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
