// Reads the shared cases of the engine and compares what this package returns
// for them, bit for bit.
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { parseTable } from "../../scripts/interface-files.mjs";

export const EXCEPTION_COLUMNS = ["case", "what", "reason"];
const BITS = /^f64:([0-9a-f]{16})$/;

/** The number of a text `f64:<16 hex digits>`. */
export function bitsToNumber(text) {
  const view = new DataView(new ArrayBuffer(8));
  view.setBigUint64(0, BigInt(`0x${BITS.exec(text)[1]}`), false);
  return view.getFloat64(0, false);
}

export function numberToBits(value) {
  const view = new DataView(new ArrayBuffer(8));
  view.setFloat64(0, value, false);
  return `f64:${view.getBigUint64(0, false).toString(16).padStart(16, "0")}`;
}

/** The input or options of a case with its bit patterns as numbers. */
export function decodeInput(value) {
  if (typeof value === "string") return BITS.test(value) ? bitsToNumber(value) : value;
  if (Array.isArray(value)) return value.map(decodeInput);
  if (value === null || typeof value !== "object") return value;
  return Object.fromEntries(Object.entries(value).map(([key, part]) => [key, decodeInput(part)]));
}

/**
 * A view of the input or options of a case that notes which members are read.
 * `unread()` gives the paths of the others. Listing the names of an object
 * reads none of them.
 */
export function tracked(value, path) {
  const open = new Set();
  const view = (part, at) => {
    if (!isObject(part) && !(Array.isArray(part) && part.some(isObject))) {
      return part;
    }
    const inner = new Map();
    for (const key of Object.keys(part)) {
      const child = `${at}.${key}`;
      open.add(child);
      inner.set(key, child);
    }
    const views = new Map();
    return new Proxy(part, {
      get(target, key, receiver) {
        if (!inner.has(key)) return Reflect.get(target, key, receiver);
        open.delete(inner.get(key));
        if (!views.has(key)) views.set(key, view(target[key], inner.get(key)));
        return views.get(key);
      },
    });
  };
  return { view: view(value, path), unread: () => [...open].sort() };
}

const isObject = (value) => value !== null && typeof value === "object" && !Array.isArray(value);

const show = (value) =>
  typeof value === "number"
    ? `${value} (${numberToBits(value)})`
    : typeof value === "bigint"
      ? `${value}`
      : value === undefined
        ? "nothing"
        : JSON.stringify(value, (_key, part) => (typeof part === "bigint" ? `${part}` : part));

/** What differs between an expected and a returned value, one text for each. */
export function differences(expected, actual, path) {
  const differs = () => [`${path}: expected ${show(expected)}, got ${show(actual)}`];
  if (typeof expected === "string" && BITS.test(expected)) {
    return typeof actual === "number" && numberToBits(actual) === expected ? [] : differs();
  }
  if (Array.isArray(expected)) {
    const list = ArrayBuffer.isView(actual) ? Array.from(actual) : actual;
    if (!Array.isArray(list)) return differs();
    if (list.length !== expected.length) {
      return [`${path}: expected ${expected.length} entries, got ${list.length}`];
    }
    return expected.flatMap((part, index) => differences(part, list[index], `${path}[${index}]`));
  }
  if (expected !== null && typeof expected === "object") {
    if (actual === null || typeof actual !== "object" || Array.isArray(actual)) return differs();
    const missing = Object.keys(actual).filter((key) => !(key in expected));
    return [
      ...missing.map((key) => `${path}.${key}: not expected`),
      ...Object.entries(expected).flatMap(([key, part]) =>
        differences(part, actual[key], `${path}.${key}`),
      ),
    ];
  }
  if (typeof actual === "bigint" && Number.isInteger(expected)) {
    return actual === BigInt(expected) ? [] : differs();
  }
  return actual === expected ? [] : differs();
}

/** All case files below `dir`, sorted by path. */
export function readCases(dir) {
  const cases = readdirSync(dir, { recursive: true })
    .filter((name) => name.endsWith(".json"))
    .sort()
    .map((name) => ({ name, ...JSON.parse(readFileSync(join(dir, name), "utf8")) }));
  if (cases.length === 0) throw new Error(`no cases in ${dir}`);
  const ids = new Set();
  for (const item of cases) {
    if (item.format !== 1) throw new Error(`${item.name}: format ${item.format}, not 1`);
    if (ids.has(item.id)) throw new Error(`${item.name}: the id ${item.id} is used twice`);
    ids.add(item.id);
    const { values, error } = item.expect ?? {};
    if ((values === undefined) === (error === undefined)) {
      throw new Error(`${item.name}: expects neither or both of values and error`);
    }
  }
  return cases;
}

export function readExceptions(path) {
  if (!existsSync(path)) return [];
  const rows = parseTable(readFileSync(path, "utf8"), EXCEPTION_COLUMNS, "case-exceptions.tsv");
  for (const row of rows) {
    if (row.reason.trim() === "") throw new Error(`${row.case}: an exception without a reason`);
  }
  return rows;
}

/**
 * The failures of one case. `outcome` is `{ values }` or `{ error }`, where
 * `error` is `{ kind, field }`. An excepted value has to differ, and an
 * exception for `*` stands for the whole case: a value that agrees, or a case
 * that passes, no longer needs its exception.
 */
export function judge(item, outcome, exceptions) {
  const own = new Set(exceptions.filter((row) => row.case === item.id).map((row) => row.what));
  const failures = [];
  const { values, error } = item.expect;
  if (error !== undefined) {
    if (outcome.error === undefined) failures.push(["error", "expected an error, got values"]);
    else {
      failures.push(
        ...differences(error.kind, outcome.error.kind, "error.kind").map((text) => ["error", text]),
      );
      if (error.field !== undefined) {
        failures.push(
          ...differences(error.field, outcome.error.field, "error.field").map((text) => [
            "error.field",
            text,
          ]),
        );
      }
    }
  } else if (outcome.error !== undefined) {
    const { kind, field, message } = outcome.error;
    failures.push(["error", `unexpected error ${kind} ${field ?? ""}: ${message ?? ""}`]);
  } else {
    if (Object.keys(values).length === 0) failures.push(["values", "the case expects no value"]);
    for (const [name, expected] of Object.entries(values)) {
      failures.push(
        ...differences(expected, outcome.values[name], name).map((text) => [name, text]),
      );
    }
  }
  if (own.has("*")) return failures.length > 0 ? [] : ["the exception is no longer needed"];
  const left = failures.filter(([what]) => !own.has(what)).map(([, text]) => text);
  for (const what of own) {
    if (!failures.some(([name]) => name === what)) {
      left.push(`the exception for ${what} is no longer needed`);
    }
  }
  return left;
}
