import { type Basis, type Config, WranglerConfig } from "./config.ts";
import { ask, options, text as textOf } from "./core.ts";
import { type Day, dayOf, todayOf, type TodayOptions } from "./days.ts";
import type { Formatter } from "./format.ts";
import { DateMatch, type RawMatch } from "./match.ts";
import { type DateRange, type Grain, type RawRange, rangeOf } from "./range.ts";

/** What a period without its year has as its `confidence`. */
export const YEAR_GUESSED = 0.7;

export interface ReadOptions extends TodayOptions {
  config?: Config;
}

/** Words that looked like a date and were not read, and why. */
export interface Diagnostic {
  readonly text: string;
  /** Where they are: `text.slice(span[0], span[1])` of the whole text. */
  readonly span: readonly [start: number, end: number];
  readonly rule: string;
  readonly reason: string;
}

const READ = ["today", "timeZone", "config"] as const;

/**
 * Every date in a text.
 *
 * ```ts
 * const [match] = parse("revenue for Q1 FY25");
 * match.range.start   // "2024-04-01"
 * match.range.end     // "2024-07-01", the first day after it
 * ```
 */
export function parse(text: string, given?: ReadOptions): DateMatch[] {
  return read<RawMatch[]>("parse", text, options(given, READ, "parse")).map((raw) => new DateMatch(raw));
}

/** The first date in a text, or null. */
export function parseOne(text: string, given?: ReadOptions): DateMatch | null {
  const [raw] = read<RawMatch[]>("parse one", text, options(given, READ, "parseOne"));
  return raw ? new DateMatch(raw) : null;
}

/** `parse`, and with it what looked like a date and was not read. */
export function diagnose(text: string, given?: ReadOptions): { matches: DateMatch[]; diagnostics: Diagnostic[] } {
  type RawNote = [text: string, span: [number, number], rule: string, reason: string];
  const [found, notes] = read<[RawMatch[], RawNote[]]>("diagnose", text, options(given, READ, "diagnose"));
  return {
    matches: found.map((raw) => new DateMatch(raw)),
    diagnostics: notes.map(([text, span, rule, reason]) => ({ text, span, rule, reason })),
  };
}

export interface SubstituteOptions extends ReadOptions {
  /** How the dates are written. `formatRange` by default. */
  formatter?: Formatter | null | undefined;
  /**
   * Matches below this stay as they are. By default, 0.6, those are the guesses that `diagnose`
   * explains. 0 changes them all, and 0.75 leaves a period without its year as it is.
   */
  minConfidence?: number | undefined;
  /** Whether the words stay, with the dates after them in brackets: "Q4 (October 2026 to December 2026)". */
  keepText?: boolean | undefined;
}

/** The formatter of the call that is being answered: `substitute` can be called in one. */
let writing: ((raw: RawRange) => string | undefined) | undefined;

/** For the core: a range as text. */
export const write = (range: string): string | undefined => writing?.(JSON.parse(range));

/**
 * The text with its dates written out. Nothing else in it is changed.
 *
 * ```ts
 * substitute("sales of Q4", { today: "2026-10-08" })   // "sales of October 2026 to December 2026"
 * ```
 */
export function substitute(text: string, given?: SubstituteOptions): string {
  const { formatter, minConfidence, keepText, ...rest } = options(
    given, [...READ, "formatter", "minConfidence", "keepText"], "substitute",
  );
  const before = writing;
  let failed: { why: unknown } | undefined;
  writing = (raw) => {
    try {
      const written = formatter?.(rangeOf(raw));
      if (typeof written === "string") return written;
      throw new TypeError(`the formatter must give a string, got ${typeof written}`);
    } catch (why) {
      failed = { why };
      return undefined;
    }
  };
  type Edits = [span: [number, number], dates: string][];
  let edits: Edits;
  try {
    edits = read<Edits>("edits", text, rest, { formatter: Boolean(formatter), minConfidence, keepText });
  } catch (why) {
    throw failed ? failed.why : why;
  } finally {
    writing = before;
  }
  let at = 0;
  const parts = edits.flatMap(([[start, end], dates]) => {
    const kept = text.slice(at, start);
    at = end;
    return [kept, dates];
  });
  return parts.join("") + text.slice(at);
}

/** How dates are read by these settings, in plain words, for the prompt of a model. */
export function describe(config?: Config, given?: TodayOptions): string {
  const today = todayOf(options(given, ["today", "timeZone"], "describe"));
  return ask("describe", "", { today }, WranglerConfig.written(config));
}

/**
 * The whole period that a day is in: its week, month, quarter, half or year. So the axis of a
 * chart has the same periods as a text that was read.
 *
 * ```ts
 * periodOf("2026-11-18", "quarter", { config: { yearBasis: "fiscal" } })   // October to December 2026
 * ```
 */
export function periodOf(day: Day, grain: Grain, given?: { config?: Config; basis?: Basis | null | undefined }): DateRange {
  const { config, basis } = options(given, ["config", "basis"], "periodOf");
  return rangeOf(ask("periodOf", "", { day: dayOf(day, "day"), grain, basis }, WranglerConfig.written(config)));
}

function read<T>(question: string, text: string, given: ReadOptions, more?: object): T {
  return ask(question, textOf(text, "text"), { today: todayOf(given), ...more }, WranglerConfig.written(given.config));
}
