/** `date-wrangler "q1 fy25"`: what a phrase means, without a program to write. */

import { ask } from "../core.ts";
import "../runtime/loader.node.ts";

const [out, err, code] = ask<[string, string, number]>("command line", "", process.argv.slice(2));
// A closed pipe, as with `| head`, is no fault of this program.
process.stdout.on("error", () => {});
process.stdout.write(out);
process.stderr.write(err);
process.exitCode = code;
