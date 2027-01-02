// Each loader has its own pointer key. Only the string property survives a
// structured clone, so a copy cannot be mistaken for an empty input record.
const helpers = `
const __ptr = Symbol("sidereon");
const __marker = "__wbg_ptr";
const __hint = " (copy or handle from another Sidereon entry or instance)";

function __foreign(name) {
    throw new TypeError("the argument must be a live " + name + " handle" + __hint);
}

// Do not invoke a marker getter or a record's presence trap.
function __hasMarker(value) {
    if (value == null) return false;
    if (Object.prototype.hasOwnProperty.call(value, __marker)) return true;
    const proto = Object.getPrototypeOf(value);
    return proto !== null && __marker in proto;
}

function __entryHint(value) {
    try {
        if (__hasMarker(value) && value[__ptr] === undefined) return __hint;
    } catch {
        // Keep the original argument error if a diagnostic read fails.
    }
    return "";
}

function __checkHandleEntry(value, name = "Sidereon") {
    if (__hasMarker(value) && value[__ptr] === undefined) __foreign(name);
}

function __handlePointer(value) {
    const pointer = value[__ptr];
    if (pointer === undefined && __hasMarker(value)) __foreign("Sidereon");
    return pointer;
}

function __recordIsArray(value) {
    __checkHandleEntry(value);
    return Array.isArray(value);
}

function __inputNames(value) {
    __checkHandleEntry(value);
    return Object.getOwnPropertyNames(value);
}
`;

export function patchHandles(text, path) {
  const classes = /^(?:export )?class (\w+)\s*\{\n[\s\S]*?^\}/gm;
  const patched = text
    .replace(classes, (body, name) => {
      const keyed = body.replaceAll("this.__wbg_ptr", "this[__ptr]");
      if (keyed === body) throw new Error(`${path}: no pointer in ${name}`);
      const destroy = `__destroy${name}`;
      let suffix = `\nconst ${destroy} = ${name}.prototype.__destroy_into_raw;`;
      if (body.includes("static __wrap(")) {
        suffix += `\nconst __wrap${name} = ${name}.__wrap;\ndelete ${name}.__wrap;`;
      }
      return (
        keyed
          .replace(
            /^ {4}(?!constructor\()(?:get |set )?\w+\([^)]*\) \{\n/gm,
            `$&        if (this[__ptr] === undefined) __foreign("${name}");\n`,
          )
          .replaceAll("this.__destroy_into_raw()", `${destroy}.call(this)`)
          .replace(
            "return jsValue.__destroy_into_raw();",
            `return jsValue[__ptr] ? ${destroy}.call(jsValue) : 0;`,
          ) + suffix
      );
    })
    .replace(/(\w+)\.__wrap\(/g, "__wrap$1(")
    .replace(/^( +)\w+Finalization\.register\((this|obj),/gm, "$1$2[__marker] = true;\n$&")
    .replaceAll(".__wbg_ptr", "[__ptr]");
  if (patched.includes("__wbg_ptr") || patched.includes(".__destroy_into_raw(")) {
    throw new Error(`${path}: unexpected handle access`);
  }
  return helpers + patched;
}
