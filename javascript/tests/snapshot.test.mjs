// The 6,000 answers that python/tests/snapshots pins, given by this package.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { diagnose, WranglerConfig } from "date-wrangler";

const lines = readFileSync(new URL("../../python/tests/snapshots/answers.txt", import.meta.url), "utf8").trimEnd().split(/\r?\n/);
const usual = new WranglerConfig();
const CONFIGS = {
  default: usual,
  join: usual,
  fiscal: usual.with({ yearBasis: "fiscal" }),
  us: usual.with({ fiscal: { startMonth: 10, labelBy: "start_year" }, dateOrder: "MDY", weekStartsOn: 6 }),
};

/** A text as Python shows it. */
const quoted = (text) => (text.includes("'") && !text.includes('"') ? `"${text}"` : `'${text.replaceAll("'", "\\'")}'`);
const days = (r) => `${r.start ?? "..."}..${r.endInclusive ?? "..."}`;

function line(name, today, phrase) {
  const { matches, diagnostics } = diagnose(phrase, { today, config: CONFIGS[name] });
  const answer = matches.map((m, at) => {
    const { range: r } = m;
    const before = at === 0 ? "" : m.group === matches[at - 1].group ? ` +${m.joinedBy}+ ` : " ; ";
    const mod = r.mod ? ` ${r.mod}` : "";
    const ends = m.endpoints ? ` ends ${days(m.endpoints[0])}|${days(m.endpoints[1])}` : "";
    return `${before}${quoted(m.text)} ${days(r)} ${r.grain} ${r.basis}${mod} c=${m.confidence}${ends}`;
  }).join("");
  const reasons = diagnostics.length ? ` !! ${diagnostics.map((d) => d.reason).join(" ; ")}` : "";
  return `${name} ${today} | ${phrase} | ${answer || "(none)"}${reasons}`;
}

test("every answer is the one of the Python package", () => {
  assert.ok(lines.length > 5900, `${lines.length}`);
  const wrong = [];
  for (const wanted of lines) {
    const [, name, today, phrase] = /^(\S+) (\S+) \| (.*) \| /.exec(wanted);
    const given = line(name, today, phrase);
    if (given !== wanted) wrong.push(`${wanted}\n  not ${given}`);
  }
  assert.deepEqual(wrong.slice(0, 10), []);
});
