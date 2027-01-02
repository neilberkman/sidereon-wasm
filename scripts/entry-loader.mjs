import { registerHooks } from "node:module";
import { readFileSync } from "node:fs";
import { relative } from "node:path";
import { fileURLToPath } from "node:url";
const entry = process.env.SIDEREON_ENTRY;
const plan = JSON.parse(readFileSync(`.cache/${entry}.json`, "utf8"));
registerHooks({
  resolve(specifier, context, next) {
    if (specifier === "@neilberkman/sidereon") specifier += "/" + entry;
    return next(specifier, context);
  },
  load(url, context, next) {
    const result = next(url, context);
    const edits = url.startsWith("file:") && plan[relative(".", fileURLToPath(url))];
    if (!edits) return result;
    let text = result.source.toString();
    for (const [start, end, replacement] of edits)
      text = text.slice(0, start) + replacement + text.slice(end);
    return { ...result, source: text.replaceAll("../pkg/sidereon", `../pkg/${entry}/sidereon`) };
  },
});
