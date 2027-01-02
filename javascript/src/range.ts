import type { Anchor, Basis, WorkCalendar } from "./config.ts";
import { workOf } from "./config.ts";
import { ask, options, text } from "./core.ts";
import { type Day, dayOf } from "./days.ts";
import { type DialectOptions, SqlDialect } from "./sql.ts";

/** How fine the period was named: the bucket of a GROUP BY. */
export type Grain = "day" | "week" | "month" | "quarter" | "half" | "year";
/**
 * What a range with an open end or a single day was called. "until March" ends with March, and
 * "before March" ends before it.
 */
export type Mod = "since" | "until" | "before" | "after" | "as_of";

/** What a range is made of. */
export interface RangeOptions {
  /** The first day, or null if it has none, as "until March". */
  start: Day | null;
  /** The first day **after** the range, or null if it has none, as "since March". */
  end: Day | null;
  grain: Grain;
  /** "calendar" by default. */
  basis?: Basis | undefined;
  mod?: Mod | null | undefined;
  /** "anchored" by default. */
  anchor?: Anchor | undefined;
  countedInPeriod?: boolean | undefined;
}

/** A range as the core has it: `from_range` in crates/date-wrangler-wasm/src/values.rs. */
export type RawRange = readonly [
  start: string | null, end: string | null, grain: Grain, basis: Basis, mod: Mod | null, anchor: Anchor,
  countedInPeriod: boolean,
];

/** Ranges as JSON, the same in the packages for Python and Rust. */
export interface RangeJSON {
  start: string | null;
  end: string | null;
  end_inclusive: string | null;
  days: number | null;
  grain: Grain;
  basis: Basis;
  mod: Mod | null;
  anchor: Anchor;
  counted_in_period?: true;
}

/** The range that is being made of what the core has, which needs no check. */
let made: RawRange | undefined;

export function rangeOf(raw: RawRange): DateRange {
  made = raw;
  return new DateRange(raw as unknown as RangeOptions);
}

export function rawOf(range: DateRange, name = "range"): RawRange {
  if (!(range instanceof DateRange)) throw new TypeError(`${name} must be a DateRange`);
  const { start, end, grain, basis, mod, anchor, countedInPeriod } = range;
  return [start, end, grain, basis, mod, anchor, countedInPeriod];
}

/**
 * The days from `start` to the one before `end`, either of which can be open.
 *
 * `end` is the first day *after* the range. So one period ends where the next one starts, and a query
 * with `<` is right for columns with a time too. To show a range to people, take `endInclusive`.
 */
export class DateRange {
  /** The first day, as in `"2024-04-01"`, or null if it has none. */
  readonly start: string | null;
  /** The first day after the range, or null if it has none. */
  readonly end: string | null;
  readonly grain: Grain;
  readonly basis: Basis;
  readonly mod: Mod | null;
  readonly anchor: Anchor;
  /**
   * Whether it was counted from the first day of a period, as "week 3 of FY25", and is not on the
   * calendar's own grid, as "last week": `yearEarlier` takes the same place in the year before.
   */
  readonly countedInPeriod: boolean;

  constructor(given: RangeOptions) {
    let raw = made;
    made = undefined;
    if (raw === undefined || raw !== (given as unknown)) {
      const { start, end, grain, basis, mod, anchor, countedInPeriod } = options(
        given, ["start", "end", "grain", "basis", "mod", "anchor", "countedInPeriod"], "DateRange",
      );
      if (start === undefined || end === undefined) throw new TypeError("a DateRange needs start and end, or null for an open one");
      const days = [start === null ? null : dayOf(start, "start"), end === null ? null : dayOf(end, "end")];
      raw = ask<RawRange>("check", "", { range: [...days, grain, basis, mod, anchor, countedInPeriod] });
    }
    [this.start, this.end, this.grain, this.basis, this.mod, this.anchor, this.countedInPeriod] = raw;
    Object.freeze(this);
  }

  /** The range that `toJSON` made this of, in this package or in those for Python and Rust. */
  static fromJSON(data: object): DateRange {
    return rangeOf(ask("range from JSON", "", data));
  }

  /** Whether both ends are known, so that it can be asked for as it is. */
  get isBounded(): boolean {
    return this.start !== null && this.end !== null;
  }

  /** Whether there is no day in it. */
  get isEmpty(): boolean {
    return this.isBounded && this.start === this.end;
  }

  /** The last day *in* the range, to show to people, or null if it is open. */
  get endInclusive(): string | null {
    return this.#ask("endInclusive");
  }

  /** How many days it has, or null if an end is open. */
  get days(): number | null {
    return this.#ask("days");
  }

  /** How many days of it are worked, or null if an end is open. */
  businessDays(work: WorkCalendar = {}): number | null {
    return this.#ask("businessDays", workOf(work));
  }

  /** Whether a day, or every day of another range, is in this one. */
  contains(item: Day | DateRange): boolean {
    if (item instanceof DateRange) return this.covers(item);
    return this.#ask("contains", { day: dayOf(item, "day") });
  }

  /** The range within a first day and the day after a last one, which close an open end. */
  clamp(lo: Day | null = null, hi: Day | null = null): DateRange {
    return this.#range("clamp", { lo: lo && dayOf(lo, "lo"), hi: hi && dayOf(hi, "hi") });
  }

  /** Whether the two have a day in common. */
  overlaps(other: DateRange): boolean {
    return this.#ask("overlaps", { other: rawOf(other, "other") });
  }

  /** Whether every day of `other` is in this range too. */
  covers(other: DateRange): boolean {
    return this.#ask("covers", { other: rawOf(other, "other") });
  }

  /** The days in both. It is empty if there are none: see `isEmpty`. */
  intersection(other: DateRange): DateRange {
    return this.#range("intersection", { other: rawOf(other, "other") });
  }

  /** The smallest range with both, and with what is between them: that of Q1 and Q3 has Q2. */
  hull(other: DateRange): DateRange {
    return this.#range("hull", { other: rawOf(other, "other") });
  }

  /** The two as one range. A `RangeError` if there is a gap between them: `hull` takes that in. */
  union(other: DateRange): DateRange {
    return this.#range("union", { other: rawOf(other, "other") });
  }

  /** The days in this range and not in `other`: no range, one, or two if it is cut in the middle. */
  difference(other: DateRange): DateRange[] {
    return this.#ask<RawRange[]>("difference", { other: rawOf(other, "other") }).map(rangeOf);
  }

  /**
   * The range moved by whole units, its own if none is named: `shift(-1)` of a quarter is the one
   * before, and `shift(-1, "year")` the same one a year earlier.
   */
  shift(periods: number, grain?: Grain): DateRange {
    return this.#range("shift", { periods, grain });
  }

  /**
   * The period just before, as long as this one: Q1 FY26 gives Q4 FY25. One to date gives the same
   * stretch of the one before: 1-17 November gives 1-17 October.
   */
  previous(): DateRange {
    return this.#range("previous");
  }

  /** The same period a year before. A week of the calendar goes back 52 weeks, and stays a week. */
  yearEarlier(): DateRange {
    return this.#range("yearEarlier");
  }

  /** The range cut into units from its start on, for the axis of a chart. Only the last can be short. */
  split(grain: Grain): DateRange[] {
    return this.#ask<RawRange[]>("split", { grain }).map(rangeOf);
  }

  /** Every day in it. A `RangeError` if an end is open. */
  *iterDays(): Generator<string, void, undefined> {
    // Some at a time: a range can have millions.
    const [, ...rest] = rawOf(this);
    for (let days = this.#ask<string[]>("iterDays"); days.length > 0;) {
      yield* days;
      days = ask<string[]>("iterDays", "", { range: [days.at(-1), ...rest] }).slice(1);
    }
  }

  /** The same as `iterDays`. */
  [Symbol.iterator](): Generator<string, void, undefined> {
    return this.iterDays();
  }

  /**
   * The condition for a query: `order_date >= '2025-04-01' AND order_date < '2025-07-01'`.
   *
   * With `inclusive` it ends in `<= '2025-06-30'`. That is **only right for a column without a time**:
   * of one with a time, it drops all of the last day but midnight.
   */
  sql(column: string, given: { inclusive?: boolean | undefined; dialect?: SqlDialect | DialectOptions | undefined } = {}): string {
    const { inclusive, dialect } = options(given, ["inclusive", "dialect"], "sql");
    return ask("sql", text(column, "column"), { range: rawOf(this), inclusive, dialect });
  }

  /** Whether the two are the same range. How it was counted, `countedInPeriod`, does not matter. */
  equals(other: unknown): boolean {
    return other instanceof DateRange && rawOf(this).every((value, at) => at === 6 || value === rawOf(other)[at]);
  }

  /** For `JSON.stringify`, the same as in Python and Rust. `end` is still the first day after it. */
  toJSON(): RangeJSON {
    return this.#ask("toJSON");
  }

  /** As a person reads it, with the last day in it: `2025-04-01 .. 2025-06-30 (91 days)`. */
  toString(): string {
    return this.#ask("toString");
  }

  #ask<T>(question: string, given?: object): T {
    return ask(question, "", { ...given, range: rawOf(this) });
  }

  #range(question: string, given?: object): DateRange {
    return rangeOf(this.#ask(question, given));
  }
}
