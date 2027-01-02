/** For Node.js, Deno and Bun: the core is read from the file beside this one. */

import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

import { loadWith } from "./webassembly.ts";

loadWith(() => {
  let bytes: Uint8Array;
  try {
    bytes = readFileSync(fileURLToPath(new URL("./date-wrangler.wasm", import.meta.url)));
  } catch (cause) {
    throw new Error(
      "date-wrangler.wasm is not beside this script, as when a bundler has packed it: import " +
        '"date-wrangler/inline", which has it inside, or leave date-wrangler out of the bundle',
      { cause },
    );
  }
  return new WebAssembly.Module(bytes as BufferSource);
});

export * from "../index.ts";
