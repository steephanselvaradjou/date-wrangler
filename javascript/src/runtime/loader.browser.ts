/** For browsers and bundlers: the core is inside the script, so there is no file to find. */

import { loadWith } from "./webassembly.ts";
import bytes from "../wasm/date-wrangler.wasm";

loadWith(() => new WebAssembly.Module(bytes as BufferSource));

export * from "../index.ts";
