// Preload for test/unknown_options.test.mjs (`node --import`). It repeats each
// successful call of a package function with one more property in every plain
// object of its arguments, and with an object of only that property for a plain
// object that the call leaves out. It writes the outcome for each place.
import { appendFileSync, readFileSync } from "node:fs";
import { createRequire } from "node:module";

const pkg = createRequire(import.meta.url)("../pkg-node/sidereon.js");
const records = JSON.parse(readFileSync(new URL("data-records.json", import.meta.url), "utf8"));
const parameters = JSON.parse(readFileSync(process.env.OPTION_PROBE_PARAMETERS, "utf8"));
const EXTRA = "unknownProperty";
const DATA_KEY = /^(?:[A-Z]\d\d.*|[A-Z]|-?\d+|.*[:/].*)$/;
const NOT_A_CALL = new Set(["constructor", "free", "prototype", "name", "length"]);

const isPlain = (value) =>
  value !== null &&
  typeof value === "object" &&
  [Object.prototype, null].includes(Object.getPrototypeOf(value));

/** Paths of the plain objects in `value`; the first element stands for its array. */
function* objects(value, path = []) {
  if (Array.isArray(value)) {
    if (value.length > 0) yield* objects(value[0], [...path, 0]);
  } else if (isPlain(value)) {
    const keys = Object.keys(value);
    const isMap = keys.length > 0 && keys.every((key) => DATA_KEY.test(key));
    if (!isMap) yield path;
    for (const key of isMap ? keys.slice(0, 1) : keys) yield* objects(value[key], [...path, key]);
  }
}

/** A copy of `value` with the extra property in the object at `path`. */
function extended(value, [head, ...rest]) {
  if (head === undefined) return { ...value, [EXTRA]: 1 };
  const copy = Array.isArray(value) ? [...value] : { ...value };
  copy[head] = extended(value[head], rest);
  return copy;
}

const placeName = (path) =>
  path.map((part) => (part === 0 ? "[]" : DATA_KEY.test(part) ? "*" : part)).join(".");

// A handle or a stream position that the first call used up.
const USED_UP =
  /null pointer|must be a live \w+ handle|array contains a value of the wrong type|strictly (?:ordered|increasing)/;

const seen = new Set();
let nested = false;

function isRecord(name, place) {
  return records[name]?.some(
    (record) =>
      place === record || place.startsWith(`${record} `) || place.startsWith(`${record}.`),
  );
}

function reports(result) {
  const text = JSON.stringify(result, (_, value) =>
    typeof value === "bigint" ? `${value}` : value,
  );
  return text?.includes(EXTRA) ?? false;
}

function tryPlace(name, place, call, args) {
  const id = `${name} ${place}`;
  if (seen.has(id) || isRecord(name, place)) return;
  seen.add(id);
  let outcome = "accepted";
  try {
    // A batch reports the refusal in the row of the result.
    if (reports(call(args))) outcome = "refused";
  } catch (error) {
    const text = String(error?.message ?? error);
    if (text.includes(EXTRA)) outcome = "refused";
    else if (USED_UP.test(text)) outcome = "not repeatable";
    else outcome = `not named: ${text}`;
  }
  appendFileSync(process.env.OPTION_PROBE_LOG, `${JSON.stringify([id, outcome])}\n`);
}

function probe(name, call, args) {
  const kinds = parameters[name] ?? [];
  for (let index = 0; index < Math.max(args.length, kinds.length); index += 1) {
    const arg = args[index];
    if ((arg === undefined || arg === null) && kinds[index]) {
      const changed = [...args];
      changed[index] = { [EXTRA]: 1 };
      tryPlace(name, String(index), call, changed);
    }
    for (const path of objects(arg)) {
      const changed = [...args];
      changed[index] = extended(arg, path);
      tryPlace(name, [index, placeName(path)].join(" ").trim(), call, changed);
    }
  }
}

function wrapped(name, target, isClass) {
  return function (...args) {
    const call = (values) => (isClass ? new target(...values) : target.apply(this, values));
    if (nested) return call(args);
    nested = true;
    try {
      const result = call(args);
      probe(name, call, args);
      return result;
    } finally {
      nested = false;
    }
  };
}

for (const [name, value] of Object.entries(pkg)) {
  if (typeof value !== "function") continue;
  if (!Function.prototype.toString.call(value).startsWith("class")) {
    pkg[name] = wrapped(name, value, false);
    continue;
  }
  for (const [holder, mark] of [
    [value.prototype, "#"],
    [value, "."],
  ]) {
    for (const [key, property] of Object.entries(Object.getOwnPropertyDescriptors(holder))) {
      if (key.startsWith("_") || NOT_A_CALL.has(key) || typeof property.value !== "function") {
        continue;
      }
      holder[key] = wrapped(`${name}${mark}${key}`, property.value, false);
    }
  }
  const construct = wrapped(`new ${name}`, value, true);
  pkg[name] = new Proxy(value, {
    construct: (target, args, newTarget) =>
      nested ? Reflect.construct(target, args, newTarget) : construct(...args),
  });
}
