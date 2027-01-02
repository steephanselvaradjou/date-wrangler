import { ask, options } from "./core.ts";
import { type DateRange, rawOf } from "./range.ts";

/** What writes a range as text. */
export type Formatter = (range: DateRange) => string;

/** `2024-04-01/2024-07-01`, with the first day after it and ".." for an open end. */
export function formatIso(range: DateRange): string {
  return ask("formatIso", "", { range: rawOf(range) });
}

/** A phrase, at the grain that the range was named at: "April 2024 to June 2024". */
export function formatRange(range: DateRange): string {
  return ask("formatRange", "", { range: rawOf(range) });
}

/**
 * How a formatter writes. The dates are patterns of `strftime`, with the names of months in English,
 * and the rest are texts with `{start}` and `{end}` in them, one for each kind of range. A brace that
 * is meant as one is written twice.
 */
export interface Style {
  /** `"%Y-%m-%d"` by default. */
  dateFormat?: string | undefined;
  /** `"{start} to {end}"` by default. */
  closed?: string | undefined;
  /** For a range whose two ends are written the same. `"{start}"` by default. */
  single?: string | undefined;
  /** `"{start} onwards"` by default. */
  since?: string | undefined;
  /** `"up to {end}"` by default. */
  until?: string | undefined;
  /** `"before {end}"` by default. */
  before?: string | undefined;
  /** `"{start} onwards"` by default. */
  after?: string | undefined;
  /** `"as of {start}"` by default. */
  asOf?: string | undefined;
  /** `"any date"` by default. */
  unbounded?: string | undefined;
  /** Whether `{end}` is the last day in the range, the default, or the first after it. */
  inclusiveEnd?: boolean | undefined;
  /**
   * For both ends of a range that `dateFormat` would make longer than it is: by "%B %Y", 1 April to
   * 15 October is "April 2026 to October 2026". `"%Y-%m-%d"` by default. Null writes just that.
   */
  dayFormat?: string | null | undefined;
}

const STYLE = [
  "dateFormat", "closed", "single", "since", "until", "before", "after", "asOf", "unbounded", "inclusiveEnd", "dayFormat",
] as const satisfies readonly (keyof Style)[];

/**
 * A formatter of your own.
 *
 * ```ts
 * const formatter = makeFormatter({ dateFormat: "%d/%m/%Y", closed: "{start} - {end}" });
 * substitute("sales in Q1 FY25", { formatter })   // "sales in 01/04/2024 - 30/06/2024"
 * ```
 */
export function makeFormatter(given: Style = {}): Formatter {
  const style = options(given, STYLE, "makeFormatter");
  ask("check style", "", style);
  return (range) => ask("write", "", { range: rawOf(range), style });
}
