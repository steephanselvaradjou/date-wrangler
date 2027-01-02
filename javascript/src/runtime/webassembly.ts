/** The core as WebAssembly, which is loaded the first time that something is asked. */

import { connect } from "../core.ts";
import { clock } from "../days.ts";
import { write } from "../read.ts";
import * as wasm from "../wasm/date_wrangler_wasm.js";

let ready = false;

/** Start the core from its compiled module. */
export function start(module: WebAssembly.Module): void {
  if (ready) return;
  wasm.initSync({ module });
  wasm.connect({ today: clock, write });
  ready = true;
  connect(wasm.ask);
}

/** Say how the core is loaded when it is needed. */
export function loadWith(load: () => WebAssembly.Module): void {
  connect((question, text, given, config) => {
    start(load());
    return wasm.ask(question, text, given, config);
  });
}
