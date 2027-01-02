// The check of interface/coverage.tsv and the comparison of the shared cases.
import test from "node:test";
import assert from "node:assert/strict";
import {
  coverageProblems,
  declaredNames,
  entryProblems,
  subjectProblems,
} from "../scripts/check-interface.mjs";
import { featuresFor, parseTable } from "../scripts/interface-files.mjs";
import { errorOutcome } from "./interface/adapters.mjs";
import { decodeInput, differences, judge, numberToBits, tracked } from "./interface/runner.mjs";
import { writtenOutParameters } from "../scripts/check-declarations.mjs";

const names = declaredNames(`
  export class Sp3 { private constructor(); free(): void; readonly epochCount: number; }
  export class Tle { constructor(line1: string); }
  export interface Options { "coarse-step"?: number; step?: number }
  export type Request = { a: number } | ({ b: number } & { c: number });
  export enum Kind { One = 0 }
  export function merge(files: Sp3[]): Sp3;
  export const VERSION: string;
  interface Hidden { x: number }
`);

test("declared names include members and leave out what is not exported", () => {
  assert.deepEqual([...names].sort(), [
    "Kind",
    "Kind.One",
    "Options",
    "Options.coarse-step",
    "Options.step",
    "Request",
    "Request.a",
    "Request.b",
    "Request.c",
    "Sp3",
    "Sp3.epochCount",
    "Sp3.free",
    "Tle",
    "Tle.constructor",
    "VERSION",
    "merge",
  ]);
});

const features = [
  { feature: "sp3.merge", digest: "aaaaaaaaaaaa" },
  { feature: "sp3.read", digest: "bbbbbbbbbbbb" },
];
const merge = {
  feature: "sp3.merge",
  digest: "aaaaaaaaaaaa",
  status: "full",
  names: "merge Sp3.epochCount",
  reason: "",
};
const read = {
  feature: "sp3.read",
  digest: "bbbbbbbbbbbb",
  status: "absent",
  names: "",
  reason: "Not available yet: the reader.",
};

test("a complete table has no problem", () => {
  assert.deepEqual(coverageProblems(features, [merge, read], names), []);
});

for (const [title, rows, problem] of [
  ["a missing row", [merge], "sp3.read: no row"],
  [
    "an unknown feature",
    [merge, read, { ...read, feature: "x" }],
    "x: the engine has no such feature",
  ],
  [
    "an old digest",
    [{ ...merge, digest: "0" }, read],
    "sp3.merge: the feature changed: digest aaaaaaaaaaaa, looked at with 0",
  ],
  [
    "an unknown name",
    [{ ...merge, names: "mergeAll" }, read],
    "sp3.merge: the package does not declare mergeAll",
  ],
  ["a missing name", [{ ...merge, names: "" }, read], "sp3.merge: no names"],
  ["a missing reason", [merge, { ...read, reason: " " }], "sp3.read: no reason"],
  [
    "a reason for a full row",
    [{ ...merge, reason: "x" }, read],
    "sp3.merge: full, but a reason is given",
  ],
  ["an unknown status", [{ ...merge, status: "Full" }, read], 'sp3.merge: unknown status "Full"'],
  [
    "names of an absent row",
    [merge, { ...read, names: "merge" }],
    "sp3.read: absent, but names are listed",
  ],
  ["the wrong order", [read, merge], "sp3.merge: not in sorted order"],
  ["two rows", [merge, merge, read], "sp3.merge: two rows"],
]) {
  test(`the coverage check reports ${title}`, () => {
    const problems = coverageProblems(features, rows, names);
    assert.ok(problems.includes(problem), problems.join("\n"));
  });
}

test("a table needs its header and its number of columns", () => {
  assert.deepEqual(parseTable("# note\na\tb\n1\t2\n", ["a", "b"], "t"), [{ a: "1", b: "2" }]);
  assert.throws(() => parseTable("1\t2\n", ["a", "b"], "t"), /header/);
  assert.throws(() => parseTable("a\tb\n1\n", ["a", "b"], "t"), /1 columns, not 2/);
  assert.throws(() => parseTable("# note\n", ["a", "b"], "t"), /no header/);
});

test("numbers are compared by their bits and everything else exactly", () => {
  const zero = numberToBits(0);
  assert.deepEqual(differences(zero, 0, "x"), []);
  assert.equal(differences(zero, -0, "x").length, 1);
  assert.equal(differences(zero, null, "x").length, 1);
  assert.deepEqual(differences([1, null, "a"], [1, null, "a"], "x"), []);
  assert.equal(differences([1, 2], [1], "x").length, 1);
  assert.equal(differences(null, undefined, "x").length, 1);
  assert.equal(differences(1, "1", "x").length, 1);
  assert.equal(differences(1, true, "x").length, 1);
  assert.deepEqual(differences(7, 7n, "x"), []);
  assert.equal(differences({ a: 1 }, { a: 1, b: 2 }, "x").length, 1);
  assert.equal(differences({ a: 1 }, [1], "x").length, 1);
  assert.deepEqual(differences([zero], Float64Array.of(0), "x"), []);
  assert.ok(Number.isNaN(decodeInput({ a: ["f64:7ff8000000000000"] }).a[0]));
});

test("an exception covers its value only, and only while it is needed", () => {
  const item = { id: "c", expect: { values: { a: 1, b: 2 } } };
  const except = (what) => [{ case: "c", what, reason: "r" }];
  assert.deepEqual(judge(item, { values: { a: 1, b: 2 } }, []), []);
  assert.equal(judge(item, { values: { a: 1 } }, []).length, 1);
  assert.deepEqual(judge(item, { values: { a: 1 } }, except("b")), []);
  assert.equal(judge(item, { values: { a: 0 } }, except("b")).length, 1);
  assert.equal(judge(item, { values: { a: 1, b: 2 } }, except("b")).length, 1);
  assert.equal(judge(item, { values: { a: 1, b: 2 } }, except("*")).length, 1);
  assert.deepEqual(judge(item, { error: { kind: "parse" } }, except("*")), []);
});

test("an expected error is compared by kind, and by field where one is stated", () => {
  const item = { id: "c", expect: { error: { kind: "invalid_input", field: "systems" } } };
  const outcome = (field) => ({ error: { kind: "invalid_input", field } });
  assert.deepEqual(judge(item, outcome("systems"), []), []);
  assert.equal(judge(item, outcome("other"), []).length, 1);
  assert.equal(judge(item, { values: {} }, []).length, 1);
  assert.equal(judge(item, { error: { kind: "parse", field: "systems" } }, []).length, 1);
  const open = { id: "c", expect: { error: { kind: "invalid_input" } } };
  assert.deepEqual(judge(open, outcome("other"), []), []);
});

test("a crash and an error without a known text are no refusal", () => {
  const thrown = (error) => {
    error.stack = `${error.message}\n    at call (/package/pkg/sidereon.cjs:1:1)`;
    return error;
  };
  for (const error of [
    new WebAssembly.RuntimeError("unreachable"),
    new Error("null pointer passed to rust"),
    new TypeError("sp3 must be a live Sp3 handle"),
    new Error("something else"),
    new TypeError("Cannot read properties of undefined"),
  ]) {
    assert.throws(
      () => errorOutcome(thrown(error)),
      (again) => again === error,
    );
  }
  const refused = thrown(new RangeError("latitudeDeg must be finite"));
  assert.equal(errorOutcome(refused).field, "latitude_deg");
});

test("members that nobody reads are reported", () => {
  const { view, unread } = tracked(
    { time: { scale: "UTC", second: 1 }, rows: [{ a: 1 }] },
    "input",
  );
  Object.keys(view);
  assert.deepEqual(unread(), ["input.rows", "input.time"]);
  assert.equal(view.time.second, 1);
  assert.deepEqual(
    view.rows.map(({ a }) => a),
    [1],
  );
  assert.deepEqual(unread(), ["input.time.scale"]);
  assert.equal(view.time.scale, "UTC");
  assert.deepEqual(unread(), []);
});

test("a parameter that takes undefined and ends the required ones is written out", () => {
  const text = `
    export function options(a: number, b: string | null | undefined): void;
    export function middle(a: string | undefined, b?: number | null): void;
    export function needed(a: string | null | undefined, b: number, c?: number | null): void;
    export function left(a: number, b?: string | null): void;
    export class Handle {
      constructor(a: (string | undefined) | null, b?: number);
      method(a: number, b: number | undefined): void;
    }`;
  assert.deepEqual(writtenOutParameters(text), [
    "options(b)",
    "middle(a)",
    "Handle.new(a)",
    "Handle.method(b)",
  ]);
});

test("a subject names each feature once and checks the declarations in both directions", () => {
  const coverage = [
    { feature: "read", names: "Sp3 Sp3.epochCount" },
    { feature: "orbit", names: "Tle Tle.constructor" },
  ];
  const rows = [
    { feature: "read", subject: "both" },
    { feature: "orbit", subject: "orbits" },
  ];
  assert.deepEqual(subjectProblems(rows, coverage), []);
  assert.ok(subjectProblems(rows.slice(1), coverage).length);
  assert.ok(subjectProblems([...rows, rows[0]], coverage).length);
  assert.ok(subjectProblems([rows[0], { ...rows[1], subject: "other" }], coverage).length);
  const all = featuresFor(rows, "orbits");
  assert.deepEqual(entryProblems(coverage, all, names), []);
  assert.deepEqual(entryProblems(coverage, featuresFor(rows, "positioning"), names), [
    "orbit: offered outside its subject: Tle Tle.constructor",
  ]);
  assert.deepEqual(entryProblems(coverage, all, new Set(["Sp3", "Tle", "Tle.constructor"])), [
    "read: missing Sp3.epochCount",
  ]);
});
