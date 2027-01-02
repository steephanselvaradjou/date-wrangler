// What has to hold for every text, tried on random ones.
import assert from "node:assert/strict";
import { test } from "node:test";

import * as dw from "date-wrangler";
import * as fc from "fast-check";

const today = "2026-10-08";
const PARTS = [
  "Q1", "FY25", "2024", "-", "–", "25", "March", "mar", "15", "15th", "last", "next", "3", "months", "week", "to", "and", "vs",
  "since", "from", "between", "until", "of", "the", "year", "ago", "YTD", "/", ",", ".", " ", "  ", "\u00a0", "İ", "ı", "é", "٣",
  "😀", "\ud83d", "\u0000", "\n", "first", "half", "business days", "Monday", "eve", "(", ")", "'", "9999", "0001",
];
const words = fc.array(fc.constantFrom(...PARTS), { maxLength: 9 });
const text = fc.oneof(words.map((p) => p.join(" ")), words.map((p) => p.join("")), fc.string({ unit: "binary" }));
const always = (...property) => fc.assert(fc.property(...property), { numRuns: 1500 });

test("a match is where it says, and in order", () => {
  always(text, (given) => {
    const { matches, diagnostics } = dw.diagnose(given, { today });
    let end = 0;
    for (const m of matches) {
      assert.ok(end <= m.span[0] && m.span[0] < m.span[1] && m.span[1] <= given.length);
      // The core has "\ufffd" for half a surrogate pair.
      assert.equal(given.slice(...m.span).toWellFormed(), m.text);
      [, end] = m.span;
    }
    for (const d of diagnostics) assert.equal(given.slice(...d.span).toWellFormed(), d.text);
  });
});

test("only the dates are changed", () => {
  always(text, (given) => {
    const kept = dw.substitute(given, { today, minConfidence: 0, formatter: () => "" });
    let [rest, at] = ["", 0];
    for (const { span: [start, end] } of dw.parse(given, { today })) {
      rest += given.slice(at, start);
      at = end;
    }
    assert.equal(kept, rest + given.slice(at));
  });
});

test("a tool call has an answer or says what is wrong", () => {
  const value = fc.oneof(text, fc.double(), fc.boolean(), fc.constant(null), fc.array(text, { maxLength: 3 }));
  const NAMES = Object.keys(dw.tool.definition().input_schema.properties);
  const args = fc.dictionary(fc.constantFrom(...NAMES, "other"), value, { maxKeys: 3 });
  fc.assert(fc.property(text, args, (given, more) => {
    try {
      assert.equal(dw.tool.call({ ...more, text: given }).text, given);
    } catch (e) {
      if (!(e instanceof dw.ToolInputError)) throw e;
    }
  }), { numRuns: 400 });
});
