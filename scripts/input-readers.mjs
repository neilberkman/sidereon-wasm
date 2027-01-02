// The allocation and exception blocks can trade places according to which
// import needs them first. Both declaration formats expose the same order.
export function memoryDeclarations(text, path) {
  const allocation = ["__wbindgen_malloc", "__wbindgen_realloc"];
  const exceptions = ["__wbindgen_exn_store", "__externref_table_alloc", "__wbindgen_externrefs"];
  const expected = [...allocation, ...exceptions];
  const pattern = new RegExp(
    `^(?:export const |    readonly )(${expected.join("|")}): .+;\\n`,
    "gm",
  );
  const rows = [...text.matchAll(pattern)];
  const names = rows.map(([, name]) => name).join();
  if (names === expected.join()) return text;
  if (names === [...exceptions, ...allocation].join()) {
    const block = rows.map(([line]) => line);
    const reordered = text.replace(
      block.join(""),
      [...block.slice(3), ...block.slice(0, 3)].join(""),
    );
    if ([...reordered.matchAll(pattern)].map(([, name]) => name).join() === expected.join())
      return reordered;
  }
  throw new Error(`${path}: unexpected memory declarations`);
}

// Keep the exception handler at the read itself. Large arrays and maps otherwise
// need a function and an arguments object for every slot and iterator step.
export function inlineInputReads(text, path) {
  const handler = text.match(
    /function handleError\(f, args\) \{\s*try \{\s*return f\.apply\(this, args\);\s*\} (catch \(e\) \{\s*const idx = addToExternrefTable0\(e\);\s*wasm\.__wbindgen_exn_store\(idx\);\s*\})/,
  );
  const read =
    /function\(\) \{ return handleError\(function (\(arg\d+(?:, arg\d+)*\)) \{\s*const ret = ((?:arg0\b|Reflect\.(?:get|has)|Object\.|Array\.)[^;\n]+);\s*return ret;\s*\}, arguments\); \}/g;
  if (!handler || !text.includes("function debugString(")) {
    throw new Error(`cannot identify input readers in ${path}`);
  }
  let length = 0,
    done = 0;
  const patched = text.replace(read, (_, args, expression) => {
    // Coercion can invoke a getter and done can be any truthy value.
    if (expression === "arg0.length") {
      length++;
      expression = "arg0.length >>> 0";
    }
    if (expression === "arg0.done") {
      done++;
      expression = "!!arg0.done";
    }
    return `function${args} { try { return ${expression}; } ${handler[1]} }`;
  });
  if (length !== 1 || done !== 1) {
    throw new Error(
      `${path}: expected one catching length and done reader, found ${length} and ${done}`,
    );
  }
  return patched;
}

// Only handles::take asks for a catching read. Consume the request before
// __unwrap can call back into the module. Array elements use the direct read.
export function catchHandleReads(text, path) {
  const conversions =
    /(__wbg_\w+_unwrap: )function\(arg0\) \{\s*const ret = (\w+)\.__unwrap\(arg0\);\s*return ret;\s*\}/g;
  let count = 0;
  const patched = text.replace(conversions, (_, name, cls) => {
    count++;
    return `${name}function(value) {
            if (!__catchHandle) {
                const pointer = ${cls}.__unwrap(value);
                if (!pointer) __checkHandleEntry(value, "${cls}");
                return pointer;
            }
            __catchHandle = false;
            return handleError(function (value) {
                const pointer = ${cls}.__unwrap(value) >>> 0;
                if (!pointer) __checkHandleEntry(value, "${cls}");
                return pointer;
            }, [value]);
        }`;
  });
  if (
    !text.includes("__catchNextHandle();") ||
    !count ||
    count !== text.split("static __unwrap(").length - 1 ||
    patched.includes(".__unwrap(arg0)")
  ) {
    throw new Error(`${path}: unexpected class conversion`);
  }
  return `${patched}
let __catchHandle = false;
function __catchNextHandle() {
    __catchHandle = true;
}
`;
}
