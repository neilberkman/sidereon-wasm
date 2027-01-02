// Record actual registrations, including each row of data-driven tests.
// Node also reports a pass for a support file with no tests.
import { relative } from "node:path";

export default async function* tests(events) {
  for await (const { type, data } of events) {
    if (type !== "test:pass") continue;
    const file = relative(".", data.file).replaceAll("\\", "/");
    if (data.name.replaceAll("\\", "/") === file) continue;
    if (data.skip || data.todo) throw new Error(`${file}: ${data.name} did not run`);
    yield JSON.stringify([file, data.name]) + "\n";
  }
}
