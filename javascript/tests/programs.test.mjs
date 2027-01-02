// The two commands, and the other ways to load the package.
import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

import { McpServer } from "date-wrangler";

const file = (name) => fileURLToPath(new URL(`../dist/${name}`, import.meta.url));
const run = (name, args, input) => spawnSync(process.execPath, [file(name), ...args], { input, encoding: "utf8" });
const START = "2024-04-01";
const read = (dw) => dw.parseOne("sales in Q1 FY25").start;

test("date-wrangler says what a phrase means", () => {
  const { stdout, status } = run("cli.js", ["--today", "2026-10-08", "q1", "fy25"]);
  assert.match(stdout, /April 2024 to June 2024/);
  assert.equal(status, 0);
  assert.equal(JSON.parse(run("cli.js", ["--json", "é Q1 FY25"]).stdout).matches[0].first_day, START);
  assert.equal(run("cli.js", ["nothing"]).status, 1);
  const wrong = run("cli.js", ["--fiscal-start", "13", "Q1"]);
  assert.match(wrong.stderr, /must be a month number/);
  assert.equal(wrong.status, 2);
});

const OPEN = { jsonrpc: "2.0", id: 1, method: "initialize", params: { protocolVersion: "2025-06-18", capabilities: {}, clientInfo: { name: "t", version: "1" } } };
const CALL = { jsonrpc: "2.0", id: 2, method: "tools/call", params: { name: "resolve_dates", arguments: { text: "\u2028é Q1 FY25", today: "2026-10-08" } } };

test("date-wrangler-mcp serves a client", () => {
  // A raw U+2028 ends no line of JSON, and the last line has no end.
  const lines = [OPEN, { jsonrpc: "2.0", method: "notifications/initialized" }, CALL].map((m) => JSON.stringify(m));
  const { stdout, status } = run("mcp.js", [], lines.join("\n"));
  const answers = stdout.trimEnd().split("\n").map((line) => JSON.parse(line));
  assert.deepEqual(answers.map((a) => a.id), [1, 2]);
  assert.equal(answers[1].result.structuredContent.matches[0].first_day, START);
  assert.equal(status, 0);
});

test("a server of one's own remembers its client, and no other", () => {
  const [one, other] = [new McpServer(), new McpServer()];
  assert.equal(JSON.parse(one.answer(JSON.stringify(OPEN))).result.protocolVersion, "2025-06-18");
  assert.equal(one.answer(JSON.stringify({ jsonrpc: "2.0", method: "notifications/initialized" })), null);
  assert.ok(JSON.parse(one.answer(JSON.stringify(CALL))).result);
  assert.match(JSON.parse(other.answer(JSON.stringify(CALL))).error.data, /initialize/);
  assert.equal(JSON.parse(one.answer("{")).error.code, -32700);
});

test("every entry reads the same", async () => {
  const require = createRequire(import.meta.url);
  assert.equal(read(await import("date-wrangler")), START);
  assert.equal(read(require("date-wrangler")), START);
  assert.equal(read(await import("date-wrangler/inline")), START);
  assert.equal(read(require("date-wrangler/inline")), START);
  const bytes = readFileSync(new URL(import.meta.resolve("date-wrangler/date-wrangler.wasm")));
  const slim = await import("date-wrangler/slim");
  assert.throws(() => read(slim), /await init\(\)/);
  await slim.init(bytes);
  assert.equal(read(slim), START);
  const early = require("date-wrangler/slim");
  early.initSync(new WebAssembly.Module(bytes));
  assert.equal(read(early), START);
});

test("the slim entry loads the core from wherever it is", async () => {
  const bytes = readFileSync(file("date-wrangler.wasm"));
  const address = `data:application/wasm;base64,${bytes.toString("base64")}`;
  const sources = [address, new URL(address), new Response(bytes), Promise.resolve(new Response(bytes)), bytes, new WebAssembly.Module(bytes)];
  for (const [at, source] of sources.entries()) {
    const slim = await import(`../dist/slim.js?${at}`);
    await slim.init(source);
    assert.equal(read(slim), START, `source ${at}`);
  }
  const { init } = await import("../dist/slim.js?missing");
  await assert.rejects(init(new Response("", { status: 404 })), /could not be loaded: 404/);
});

test("a long text takes no long time", () => {
  const code = `
    import { parse, diagnose } from "date-wrangler";
    for (const part of ["Q1 to 2024 to 2023 to ", "sales in March and ", "1, 2, 3 ", "from ", "((((", "\\ud83d"]) {
      const start = performance.now();
      parse(part.repeat(40_000 / part.length), { today: "2026-10-08" });
      console.log(Math.round(performance.now() - start), JSON.stringify(part));
    }`;
  const out = execFileSync(process.execPath, ["--input-type=module", "-e", code], { cwd: fileURLToPath(new URL("..", import.meta.url)), encoding: "utf8" });
  for (const line of out.trimEnd().split("\n")) assert.ok(Number(line.split(" ")[0]) < 3000, line);
});
