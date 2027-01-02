/**
 * Without the core, which you load yourself: `date-wrangler/date-wrangler.wasm`.
 *
 * It is a quarter smaller to download, and the way for places that compile no WebAssembly from
 * bytes. A page with a content security policy needs `'wasm-unsafe-eval'` in either case.
 */

import { start } from "./runtime/webassembly.ts";

/** Load the core: from its address, a response, its bytes or its compiled module. */
export async function init(
  source: string | URL | Response | Promise<Response> | BufferSource | WebAssembly.Module,
): Promise<void> {
  let given = await source;
  if (typeof given === "string" || given instanceof URL) given = await fetch(given);
  if (typeof Response !== "undefined" && given instanceof Response) {
    if (!given.ok) throw new Error(`the core could not be loaded: ${given.status} ${given.url}`);
    given = await given.arrayBuffer();
  }
  start(given instanceof WebAssembly.Module ? given : await WebAssembly.compile(given as BufferSource));
}

/** Load the core at once, from its bytes or its compiled module. */
export function initSync(source: BufferSource | WebAssembly.Module): void {
  start(source instanceof WebAssembly.Module ? source : new WebAssembly.Module(source));
}

export * from "./index.ts";
