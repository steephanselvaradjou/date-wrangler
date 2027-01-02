import assert from "node:assert/strict";
import { test } from "node:test";

import * as dw from "date-wrangler";

const { DateRange, WranglerConfig, calendars } = dw;
const today = "2026-10-08";
const q1 = new DateRange({ start: "2025-04-01", end: "2025-07-01", grain: "quarter", basis: "fiscal" });

test("a date has its range and its place", () => {
  const text = "😀 revenue for Q1 FY25 vs last month";
  const [first, second] = dw.parse(text, { today });
  assert.equal(text.slice(...first.span), "Q1 FY25");
  assert.deepEqual([first.start, first.end, first.range.endInclusive], ["2024-04-01", "2024-07-01", "2024-06-30"]);
  assert.deepEqual([first.joinedBy, second.joinedBy, first.group === second.group], [null, "compare", true]);
  assert.equal(dw.parseOne(text, { today }).text, "Q1 FY25");
  assert.equal(dw.parseOne("nothing here"), null);
  const [span] = dw.parse("from 2012 to 2013", { today });
  assert.deepEqual(span.endpoints.map((r) => r.start), ["2012-01-01", "2013-01-01"]);
});

test("today is a text, a Date where the program runs, or a Date in a time zone", () => {
  const day = (options) => dw.parseOne("today", options).start;
  assert.equal(day({ today }), today);
  assert.equal(day({ today: new Date(2026, 9, 8, 0, 0) }), today);
  assert.equal(day({ today: new Date(2026, 9, 8, 23, 59) }), today);
  const moment = new Date("2026-10-08T20:00:00Z");
  assert.equal(day({ today: moment, timeZone: "Asia/Kolkata" }), "2026-10-09");
  assert.equal(day({ today: moment, timeZone: "America/New_York" }), today);
  assert.equal(day({ today, timeZone: "Asia/Kolkata" }), today);
  assert.match(day({}), /^\d{4}-\d\d-\d\d$/);
  const early = new Date(0);
  early.setFullYear(33, 3, 3);
  assert.equal(day({ today: early }), "0033-04-03");
});

test("what cannot be is an error that says what", () => {
  const wrong = [
    [() => dw.parse(5), TypeError, /^text must be a string, got number$/],
    [() => dw.parse(null), TypeError, /got null/],
    [() => dw.parse("x", { toady: today }), TypeError, /no option "toady"/],
    [() => dw.parse("x", { today: "8 October" }), RangeError, /YYYY-MM-DD/],
    [() => dw.parse("x", { today: new Date(NaN) }), RangeError, /invalid Date/],
    [() => dw.parse("x", { today: 5 }), TypeError, /got number/],
    [() => dw.parse("x", { today, config: { date_order: "DMY" } }), TypeError, /no option "date_order"/],
    [() => dw.parse("x", { today, config: { weekStartsOn: 7 } }), RangeError, /WranglerConfig\.weekStartsOn must be 0-6/],
    [() => new WranglerConfig({ dateOrder: "DYM" }), RangeError, /dateOrder must be one of "DMY", "MDY", "YMD"/],
    [() => new WranglerConfig({ weekend: "fri" }), TypeError, /weekend must be a list/],
    [() => new WranglerConfig({ twoDigitPivot: 1.5 }), TypeError, /whole number/],
    [() => new WranglerConfig({ holidays: ["2026-02-30"] }), RangeError, /holidays/],
    [() => new dw.FiscalCalendar(13), RangeError, /FiscalCalendar\.startMonth must be 1-12, got 13/],
    [() => new DateRange({ start: "2025-04-01", end: "2025-03-01", grain: "day" }), RangeError, /precedes/],
    [() => new DateRange({ start: "2025-04-01", grain: "day" }), TypeError, /start and end/],
    [() => new DateRange({ start: null, end: null, grain: "decade" }), RangeError, /grain must be one of/],
    [() => new dw.SqlDialect({ quoteOpen: "[" }), RangeError, /both quote characters/],
    [() => q1.overlaps({}), TypeError, /other must be a DateRange/],
    [() => q1.union(q1.shift(3)), RangeError, /./],
    [() => q1.shift(1e6), dw.DateRangeOverflow, /9999/],
    [() => q1.shift(0.5), TypeError, /whole number/],
    [() => new DateRange({ start: today, end: null, grain: "day" }).previous(), RangeError, /./],
    [() => dw.makeFormatter({ closed: "{begin}" }), RangeError, /begin/],
    [() => dw.substitute("Q1 FY25", { formatter: () => 5 }), TypeError, /formatter must give a string/],
    [() => calendars.isoWeekRange(2025, 53), dw.DateRangeOverflow, /53/],
    [() => dw.tool.call({ text: "x", fiscal_start_month: 13 }), dw.ToolInputError, /fiscal_start_month/],
    [() => dw.tool.call({ text: "x", two_digit_pivot: NaN }), dw.ToolInputError, /not JSON/],
    [() => dw.tool.call({ text: 5 }), dw.ToolInputError, /text/],
    [() => dw.tool.call(null), dw.ToolInputError, /object/],
  ];
  for (const [run, kind, message] of wrong) {
    assert.throws(run, (e) => e.constructor === kind && e.name === kind.name && message.test(e.message), String(run));
  }
  for (const kind of [dw.DateRangeOverflow, dw.UnresolvableSpec, dw.ToolInputError]) assert.ok(new kind("x") instanceof RangeError);
});

test("settings are checked once, and a copy can differ", () => {
  const config = new WranglerConfig({ fiscal: dw.FiscalCalendar.usFederal(), holidays: new Set(["2026-10-09", new Date(2026, 9, 2)]) });
  assert.deepEqual([config.fiscal.startMonth, config.fiscal.endMonth, config.holidays], [10, 9, ["2026-10-02", "2026-10-09"]]);
  const other = config.with({ yearBasis: "fiscal", weekend: [4, 5] });
  assert.deepEqual([other.effectiveYearBasis, other.weekend, other.holidays], ["fiscal", [4, 5], config.holidays]);
  assert.equal(config.effectiveYearBasis, "calendar");
  assert.throws(() => { config.anchor = "rolling"; }, TypeError);
  assert.throws(() => config.weekend.push(1), TypeError);
  const start = (config) => dw.parseOne("Q1 2024", { today, config }).start;
  assert.deepEqual([start(other), start({ yearBasis: "fiscal" }), start(null), start()], ["2023-10-01", "2023-04-01", "2024-01-01", "2024-01-01"]);
});

test("a range can be moved, cut and compared", () => {
  assert.deepEqual([q1.days, q1.isBounded, q1.isEmpty, q1.businessDays({ holidays: ["2025-05-01"] })], [91, true, false, 64]);
  assert.equal(String(q1), "2025-04-01 .. 2025-06-30 (91 days)");
  assert.deepEqual(q1.split("month").map((r) => r.start), ["2025-04-01", "2025-05-01", "2025-06-01"]);
  assert.ok(q1.shift(-1).equals(q1.previous()) && q1.shift(-1, "year").equals(q1.yearEarlier()));
  assert.ok(q1.contains("2025-06-30") && !q1.contains("2025-07-01") && q1.contains(q1.split("month")[1]));
  assert.ok(q1.contains(new Date(2025, 5, 30, 23, 59)));
  assert.equal(q1.difference(q1.split("month")[1]).length, 2);
  assert.equal(q1.sql("t.order date", { dialect: dw.SqlDialect.tsql() }), "t.[order date] >= CAST('2025-04-01' AS DATE) AND t.[order date] < CAST('2025-07-01' AS DATE)");
  assert.equal(q1.sql("d", { inclusive: true }), "d >= '2025-04-01' AND d <= '2025-06-30'");
  assert.equal(q1.sql("d", { dialect: { literal: "date" } }), "d >= DATE '2025-04-01' AND d < DATE '2025-07-01'");
  const open = new DateRange({ start: today, end: null, grain: "day", mod: "since" });
  assert.deepEqual([open.days, open.endInclusive, open.clamp(null, "2026-10-10").days], [null, null, 2]);
  assert.throws(() => { q1.start = "2020-01-01"; }, TypeError);
});

test("the days of a range come one by one", () => {
  for (const count of [0, 1, 999, 1000, 1001, 2500]) {
    const r = new DateRange({ start: "2024-01-01", end: "2024-01-01", grain: "day" }).hull(calendars.dayRange("2024-01-01"));
    const days = [...new DateRange({ start: "2024-01-01", end: calendars.weekRange("2024-01-01").shift(count, "day").start, grain: "day" })];
    assert.ok(r.contains("2024-01-01"));
    assert.equal(days.length, count);
    assert.equal(new Set(days).size, count);
  }
  const all = new DateRange({ start: "0001-01-01", end: "9999-12-31", grain: "year" });
  for (const day of all.iterDays()) {
    if (day === "0001-01-03") break;
  }
});

test("JSON goes there and back, as in Python", () => {
  const match = dw.parseOne("é from Q1 FY25 to Q2 FY25", { today });
  const written = JSON.stringify(match);
  assert.deepEqual(Object.keys(JSON.parse(written)), ["text", "span", "confidence", "range", "group", "joined_by", "endpoints"]);
  assert.deepEqual(dw.DateMatch.fromJSON(JSON.parse(written)), match);
  assert.deepEqual(DateRange.fromJSON(JSON.parse(JSON.stringify(q1))), q1);
  assert.deepEqual(JSON.parse(JSON.stringify(q1)), {
    start: "2025-04-01", end: "2025-07-01", end_inclusive: "2025-06-30", days: 91, grain: "quarter", basis: "fiscal", mod: null, anchor: "anchored",
  });
});

test("a formatter can be one's own, fail, and use the library itself", () => {
  const text = "Q4 and tomorrow \ud83d";
  assert.equal(dw.substitute(text, { today }), "October 2026 to December 2026 and 9 October 2026 \ud83d");
  assert.equal(dw.substitute("Q4", { today, keepText: true }), "Q4 (October 2026 to December 2026)");
  assert.equal(dw.substitute("Q4", { today, minConfidence: 0.75 }), "Q4");
  const formatter = dw.makeFormatter({ dateFormat: "%d/%m/%Y", closed: "{start} - {end}" });
  assert.equal(dw.substitute("sales in Q1 FY25", { formatter }), "sales in 01/04/2024 - 30/06/2024");
  const inner = (r) => `<${dw.substitute("Q2 FY25", { formatter: () => r.start })}>`;
  assert.equal(dw.substitute("Q1 FY25, Q3 FY25", { formatter: inner }), "<2024-04-01>, <2024-10-01>");
  const mine = new Error("mine");
  assert.throws(() => dw.substitute("Q1 FY25", { formatter: () => { throw mine; } }), (e) => e === mine);
  assert.equal(dw.makeFormatter({ dateFormat: "%B %Y", dayFormat: null })(dw.parseOne("YTD", { today }).range), "January 2026 to October 2026");
});

test("the tool answers a model, and tells it what is wrong", () => {
  const { tool } = dw;
  assert.equal(tool.definition().name, "resolve_dates");
  const answer = tool.call({ text: "😀 3/4/24", today });
  assert.deepEqual(answer.matches[0].span, [3, 9]);
  assert.deepEqual(answer.assumptions.map((a) => a.setting), ["date_order"]);
  for (const key of tool.outputSchema().required) assert.ok(key in answer, key);
  assert.deepEqual(tool.call({ text: "3/4/24", today }, { config: {} }).assumptions, []);
  assert.equal(tool.call({ text: "3/4/24", today }, { config: {}, assumed: ["date_order"] }).assumptions.length, 1);
  assert.equal(tool.resolveDates("3/4/24", { today: new Date(2026, 9, 8), dateOrder: "MDY", holidays: [new Date(2026, 9, 9)] }).matches[0].first_day, "2024-03-04");
  const [match] = tool.resolveDates("Q1 FY25", { today, comparisons: true }).matches;
  assert.equal(match.comparisons.year_earlier.first_day, "2023-04-01");
  assert.equal(tool.call({ text: "\ud83d Q1", today }).text, "\ud83d Q1");
  const near = (timezone) => {
    try {
      return tool.call({ text: "today", timezone }).today;
    } catch (e) {
      assert.ok(e instanceof dw.ToolInputError);
      return e.message;
    }
  };
  assert.match(near("asia/kolkata"), /it is 'Asia\/Kolkata'/);
  assert.match(near("us/eastern"), /it is 'US\/Eastern'/);
  for (const zone of ["Asia/Kolkata", "Asia/Calcutta", "UTC", "US/Eastern"]) assert.match(near(zone), /^\d{4}-/, zone);
  for (const zone of ["+05:30", "IST", "America", "Not/A"]) assert.match(near(zone), /must be an IANA name/, zone);
});

test("the arithmetic of calendars", () => {
  assert.equal(calendars.addMonths("2024-01-31", 1), "2024-02-29");
  assert.equal(calendars.addBusinessDays("2026-10-08", 1, { holidays: ["2026-10-09"] }), "2026-10-12");
  assert.equal(calendars.isBusinessDay("2026-10-09", new WranglerConfig({ weekend: [4, 5] })), false);
  assert.throws(() => calendars.isBusinessDay("2026-10-09", { weekends: [4, 5] }), TypeError);
  assert.equal(calendars.countBusinessDays("2026-10-01", "2026-11-01"), 22);
  assert.equal(calendars.fiscalYearOf("2026-04-01"), 2027);
  assert.equal(calendars.fiscalYearStart(2027, dw.FiscalCalendar.calendar()), "2027-01-01");
  assert.equal(calendars.quarterRange(2025, 1, "fiscal").start, "2024-04-01");
  assert.equal(String(dw.periodOf("2026-11-18", "quarter", { config: { yearBasis: "fiscal" } })), "2026-10-01 .. 2026-12-31 (92 days)");
});

test("what is written twice is the same", () => {
  const core = dw.tool.call({ text: "x", today });
  assert.equal(dw.version(), core.version);
  assert.equal(dw.parseOne("Q1", { today }).confidence, dw.YEAR_GUESSED);
  assert.match(dw.describe({ yearBasis: "fiscal" }, { today }), /^A year here is the fiscal year/);
});
