/**
 * The package, from the Rust core to `dist`.
 *
 * It needs Rust with the target wasm32-unknown-unknown, and the program wasm-bindgen in exactly
 * the version that crates/date-wrangler-wasm/Cargo.toml names, on the PATH or in WASM_BINDGEN.
 */

import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { brotliCompressSync, gzipSync } from "node:zlib";

import { build } from "esbuild";

const here = dirname(dirname(fileURLToPath(import.meta.url)));
const root = dirname(here);
const run = (program, args, cwd = root) => execFileSync(program, args, { cwd, stdio: "inherit" });
const wasm = join(here, "src/wasm");
const dist = join(here, "dist");

const target = process.env.CARGO_TARGET_DIR ?? join(root, "target");
run("cargo", ["build", "--profile", "wasm", "--target", "wasm32-unknown-unknown", "-p", "date-wrangler-wasm", "--locked"]);
run(process.env.WASM_BINDGEN ?? "wasm-bindgen", [
  "--target", "web", "--out-dir", wasm,
  join(target, "wasm32-unknown-unknown/wasm/date_wrangler_wasm.wasm"),
]);
// What Rust makes use of, which every browser has had since 2022. With all that wasm-opt knows, it would
// write modules that they cannot read yet.
const FEATURES = [
  "--mvp-features", "--enable-bulk-memory", "--enable-bulk-memory-opt", "--enable-sign-ext", "--enable-mutable-globals",
  "--enable-nontrapping-float-to-int", "--enable-reference-types", "--enable-multivalue", "--enable-call-indirect-overlong",
];
const small = join(wasm, "date-wrangler.wasm");
run(process.execPath, [
  join(here, "node_modules/binaryen/bin/wasm-opt"), "-O2", ...FEATURES, "--strip-debug", "--strip-producers",
  join(wasm, "date_wrangler_wasm_bg.wasm"), "-o", small,
]);

rmSync(dist, { recursive: true, force: true });
mkdirSync(dist);
copyFileSync(small, join(dist, "date-wrangler.wasm"));
const entries = {
  node: ["runtime/loader.node", "esm", "cjs"],
  inline: ["runtime/loader.browser", "esm", "cjs"],
  slim: ["slim", "esm", "cjs"],
  cli: ["bin/cli", "esm"],
  mcp: ["bin/mcp", "esm"],
};
for (const [name, [source, ...formats]] of Object.entries(entries)) {
  const program = source.startsWith("bin/");
  for (const format of formats) {
    await build({
      entryPoints: [join(here, `src/${source}.ts`)],
      outfile: join(dist, `${name}.${format === "esm" ? "js" : "cjs"}`),
      bundle: true,
      format,
      target: "es2022",
      platform: program || name === "node" ? "node" : "neutral",
      loader: { ".wasm": "binary" },
      legalComments: "none",
      // The core is started by an import for its effect, which "sideEffects" in package.json would drop.
      ignoreAnnotations: program,
      ...(program && { banner: { js: "#!/usr/bin/env node" } }),
      // CommonJS has no import.meta: the file's own address stands in for it.
      ...(format === "cjs" && {
        define: { "import.meta.url": "__address" },
        banner: {
          js: name === "node"
            ? 'const __address = require("node:url").pathToFileURL(__filename).href;'
            : "const __address = undefined;",
        },
      }),
    });
  }
}

run(process.execPath, [join(here, "node_modules/typescript/bin/tsc"), "-p", here], here);
// CommonJS gets the same types under the name that TypeScript wants for it.
for (const name of ["index", "slim", "calendars", "config", "days", "errors", "format", "match", "mcp", "range", "read", "sql", "tool"]) {
  const types = readFileSync(join(dist, `${name}.d.ts`), "utf8");
  writeFileSync(join(dist, `${name}.d.cts`), types.replaceAll(/(from "\.\/\w+)\.(?:ts|js)"/g, '$1.cjs"'));
}
for (const name of ["core.d.ts", "wasm.d.ts", "zones.d.ts", "runtime", "bin", "wasm"]) {
  rmSync(join(dist, name), { recursive: true, force: true });
}

for (const name of ["date-wrangler.wasm", "inline.js", "slim.js"]) {
  const bytes = readFileSync(join(dist, name));
  const kb = (n) => `${(n / 1024).toFixed(0)} KB`;
  console.log(`${name}: ${kb(statSync(join(dist, name)).size)}, gzip ${kb(gzipSync(bytes, { level: 9 }).length)}, brotli ${kb(brotliCompressSync(bytes).length)}`);
}
