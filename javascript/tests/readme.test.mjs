// Runs the examples of README.md. A line `expression;   // "value"` has to give that value.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import * as dw from "date-wrangler";

const read = (path) => readFileSync(new URL(path, import.meta.url), "utf8");
const readme = read("../README.md");
const examples = [...readme.matchAll(/```ts\r?\n(.*?)```/gs)].map((m) => m[1]).filter((code) => !code.includes("/slim"));

test("the README's examples give what they say", () => {
  let checked = 0;
  for (const code of examples) {
    const names = [...code.matchAll(/^import \{ (.*) \} from "date-wrangler";/gm)].flatMap((m) => m[1].split(", "));
    const body = code.split(/\r?\n/).filter((line) => !line.startsWith("import ")).map((line) => {
      const said = /^(\S.*?);\s+\/\/ ("(?:[^"\\]|\\.)*"|\[.*\]|true|false|null|\d+)(?:: .*)?$/.exec(line);
      if (!said) return line;
      checked += 1;
      return `assert.deepEqual(${said[1]}, ${said[2]}, ${JSON.stringify(said[1])});`;
    });
    for (const name of names) assert.ok(name in dw, name);
    new Function("assert", ...names, body.join("\n"))(assert, ...names.map((name) => dw[name]));
  }
  assert.ok(checked >= 30, `${checked}`);
});

test("the README names the wasm-bindgen that the core is built with, and no version of the package", () => {
  const wanted = /wasm-bindgen = .*?(\d+\.\d+\.\d+)/.exec(read("../../crates/date-wrangler-wasm/Cargo.toml"))[1];
  assert.ok(readme.includes(`wasm-bindgen-cli --version ${wanted} `));
  assert.ok(!readme.includes(JSON.parse(read("../package.json")).version));
  assert.doesNotMatch(readme, /\]\((?!https:\/\/)/, "npm shows no relative link");
});

test("the methods that the README only names are there", () => {
  const [, names] = /There are also (.*?), and `calendars`/s.exec(readme);
  const methods = [...names.matchAll(/`(\w+)`/g)].map((m) => m[1]);
  assert.ok(methods.length >= 9);
  for (const name of methods) assert.equal(typeof dw.DateRange.prototype[name], "function", name);
});
