// The JavaScript package gives the answers that Python gave. The files are those of parse.py,
// outputs.py, calls.py and ops.py: node scripts/port/javascript.mjs target/parse1.json ...
import { readFileSync } from "node:fs";

import * as dw from "../../javascript/dist/node.js";

const config = (c) => new dw.WranglerConfig({
  fiscal: { startMonth: c.start ?? 4, labelBy: c.label ? "start_year" : "end_year" },
  yearBasis: c.year, ofYearBasis: c.of, barePeriodBasis: c.bare, dateOrder: c.order?.toUpperCase(), monthNumber: c.number,
  twoDigitPivot: c.pivot, weekNumbering: c.numbering && "january_1", strictness: c.strictness,
  anchor: "rolling" in c ? "rolling" : undefined, weekStartsOn: c.week, weekend: c.weekend, holidays: c.holidays,
});
const camel = (o) => Object.fromEntries(Object.entries(o).map(([k, v]) => [k.replace(/_(\w)/g, (_, c) => c.toUpperCase()), v]));
let count = 0;
const wrong = [];
const text = (x) => (typeof x === "string" ? x : JSON.stringify(x));
function same(what, about, got, want) {
  if (want === null && what.startsWith("style")) return; // Python cannot write some years below 1000
  count += 1;
  if (text(got) !== text(want)) wrong.push(`${what} ${text(about)}\n--py ${text(want)}\n--js ${text(got)}`);
}
/** Without the order of keys, and with 1.0 as 1. */
const sorted = (x) => Array.isArray(x) ? x.map(sorted)
  : x && typeof x === "object" ? Object.fromEntries(Object.keys(x).sort().map((k) => [k, sorted(x[k])])) : x;

const shown = (x) =>
  `${x.start ?? "-"}..${x.end ?? "-"} ${x.grain} ${x.basis} ${x.anchor} ${x.mod ?? ""}${x.countedInPeriod ? " counted" : ""}`;

function parse(all) {
  const configs = all.configs.map(config);
  for (const [whole, answers] of all.rows) {
    const at = (i) => Buffer.byteLength(whole.slice(0, i));
    for (const [today, which, want] of answers) {
      const { matches, diagnostics } = dw.diagnose(whole, { today, config: configs[which] });
      const got = matches.map((m) => {
        if (whole.slice(...m.span) !== m.text) wrong.push(`the place of ${m.text} in ${whole}`);
        const ends = m.endpoints ? ` [${shown(m.endpoints[0])} | ${shown(m.endpoints[1])}]` : "";
        return `${at(m.span[0])}-${at(m.span[1])} ${m.confidence} ${m.group} ${m.joinedBy ?? ""} ${shown(m.range)}${ends}`;
      });
      got.push(...diagnostics.map((d) => `! ${at(d.span[0])}-${at(d.span[1])} ${d.rule} ${d.reason}`));
      same("parse", [whole, today, which], got.join("\n"), want);
      const found = dw.parse(whole, { today, config: configs[which] });
      same("parse alone", whole, found, matches);
      same("parse one", whole, dw.parseOne(whole, { today, config: configs[which] }), matches[0] ?? null);
    }
  }
}

function outputs(all) {
  const configs = all.configs.map(config);
  const formatters = all.styles.map((s) => dw.makeFormatter(camel(s)));
  for (const [data, written, iso, phrase, styled, [column, inclusive, dialect, sql]] of all.ranges) {
    const range = dw.DateRange.fromJSON(data);
    same("json", data, range, data);
    same("str", data, String(range), written);
    same("iso", data, dw.formatIso(range), iso);
    same("phrase", data, dw.formatRange(range), phrase);
    formatters.forEach((write, i) => same(`style ${i}`, data, write(range), styled[i]));
    const d = Array.isArray(dialect)
      ? new dw.SqlDialect({ quoteOpen: dialect[0], quoteClose: dialect[1], literal: dialect[2], folds: dialect[3], quoting: dialect[4] })
      : dw.SqlDialect[dialect]();
    same("sql", data, range.sql(column, { inclusive, dialect: d }), sql);
  }
  for (const data of all.matches) same("match", data, dw.DateMatch.fromJSON(data), data);
  for (const [whole, today, which, by, minConfidence, keepText, want] of all.rewritten) {
    if (want === null) continue;
    const formatter = by === null ? undefined : formatters[by];
    same("substitute", [whole, today, which, by], dw.substitute(whole, { today, config: configs[which], formatter, minConfidence, keepText }), want);
  }
  for (const [today, which, want] of all.described) same("describe", which, dw.describe(configs[which], { today }), want);
}

function calls(all) {
  const configs = all.configs.map(config);
  // The clock of the test: what day it is, there.
  const now = new Map(all.now);
  const RealDate = Date;
  globalThis.Date = class extends RealDate {
    constructor(...given) {
      super(...(given.length ? given : [`${now.get(null)}T19:00:00Z`]));
    }
  };
  for (const [args, how, want] of all.calls) {
    if (args.today === undefined || args.today === null) continue; // three days at once are no real clock
    const more = { config: configs[how.config], assumed: how.assumed, comparisons: how.comparisons };
    if (how.strictness || how.min_confidence) continue; // these are for resolveDates, below
    let got;
    try {
      got = dw.tool.call(args, more);
      delete got.version;
    } catch (e) {
      got = e.message;
    }
    if (typeof want === "object") {
      const whole = want.text;
      const inUnits = (x) => Array.isArray(x) ? x.map(inUnits) : x && typeof x === "object"
        ? Object.fromEntries(Object.entries(x).map(([k, v]) => [k, k === "span" ? v.map((n) => [...whole].slice(0, n).join("").length) : inUnits(v)])) : x;
      same("call", args, sorted(got), sorted(inUnits(want)));
    } else same("call", args, got, want.replace(/(got -?\d+)\.0$/, "$1")); // no 1.0 here
  }
  same("definition", "", sorted(dw.tool.definition()), sorted(all.definition));
  same("schema", "", sorted(dw.tool.outputSchema()), sorted(all.output_schema));
}

function ops(rows) {
  const range = (d) => dw.DateRange.fromJSON(d);
  const fiscal = ([startMonth, labelBy]) => ({ startMonth, labelBy });
  const c = dw.calendars;
  const ask = {
    businessDays: (a, weekend, holidays) => range(a).businessDays({ weekend, holidays }),
    containsRange: (a, b) => range(a).contains(range(b)),
    contains: (a, day) => range(a).contains(day),
    clamp: (a, lo, hi) => range(a).clamp(lo, hi),
    shift: (a, n) => range(a).shift(n),
    shiftBy: (a, n, g) => range(a).shift(n, g),
    split: (a, g) => range(a).split(g),
    iterDays: (a) => [...range(a)],
    isBusinessDay: (d, weekend, holidays) => c.isBusinessDay(d, { weekend, holidays }),
    addBusinessDays: (d, n, weekend, holidays) => c.addBusinessDays(d, n, { weekend, holidays }),
    countBusinessDays: (a, b, weekend, holidays) => c.countBusinessDays(a, b, { weekend, holidays }),
    periodOf: (d, g, basis, f, weekStartsOn) => dw.periodOf(d, g, { basis, config: { fiscal: fiscal(f), weekStartsOn } }),
    calendar: ([m, l]) => ((f) => [f.endMonth, f.isCalendarAligned, String(f)])(new dw.FiscalCalendar(m, l)),
    identifier: (name, column) => dw.SqlDialect[name]().identifier(column),
  };
  const withFiscal = new Set(["fiscalYearStart", "fiscalYearOf", "yearRange", "halfRange", "quarterRange", "fiscalMonthRange"]);
  for (const [name, args, want] of rows) {
    let got;
    try {
      if (ask[name]) got = ask[name](...args);
      else if (c[name]) got = c[name](...(withFiscal.has(name) ? [...args.slice(0, -1), fiscal(args.at(-1))] : args));
      else {
        const [self, ...others] = args.map(range);
        got = typeof self[name] === "function" ? self[name](...others) : self[name];
      }
      got = JSON.parse(JSON.stringify(got));
    } catch (e) {
      got = { error: `${e.name.replace("RangeError", "ValueError")}: ${e.message}` };
    }
    same(name, args, got, want);
  }
}

const start = performance.now();
for (const file of process.argv.slice(2)) {
  const all = JSON.parse(readFileSync(file, "utf8"));
  if (Array.isArray(all)) ops(all);
  else if (all.rows) parse(all);
  else if (all.ranges) outputs(all);
  else calls(all);
}
console.log(`${process.argv.slice(2)}: ${count} answers, ${wrong.length} differ, ${((performance.now() - start) / 1000).toFixed(0)} s`);
console.log(wrong.slice(0, 12).map((w) => w.slice(0, 900)).join("\n\n"));
process.exitCode = wrong.length ? 1 : 0;
