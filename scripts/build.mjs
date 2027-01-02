import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";

const entries = ["orbits", "positioning", "full"];
for (const entry of entries) {
  const subdir = entry === "full" ? "" : `/${entry}`;
  const features = entry === "full" ? [] : ["--no-default-features", "--features", entry];
  const web = "pkg" + subdir;
  const node = "pkg-node" + subdir;
  function build(target, dir, ...options) {
    execFileSync(
      "wasm-pack",
      [
        "build",
        "--target",
        target,
        "--out-dir",
        dir,
        "--out-name",
        "sidereon",
        ...options,
        "--",
        "--locked",
        ...features,
      ],
      { stdio: "inherit" },
    );
  }

  // Compare the targets before optimization. Both loaders share the single
  // optimized binary. These invocations reuse one release compilation.
  build("web", `${node}/web`, "--no-opt");
  build("nodejs", node, "--no-opt");
  build("web", web);
  if (!readFileSync(`${web}/sidereon.js`).equals(readFileSync(`${node}/web/sidereon.js`))) {
    throw new Error(`${entry}: browser loader changed during optimization`);
  }
}

for (const entry of entries) {
  execFileSync(process.execPath, ["scripts/postbuild.mjs", entry], { stdio: "inherit" });
}
