/** Days, as this library writes them, and the clock, which the core does not have. */

import { ZONES } from "./zones.ts";

/**
 * A day: `"2026-10-08"`, or a `Date`.
 *
 * Every day that this library gives is such a text. A `Date` is a moment and not a day, and which
 * day it is depends on where one stands: as an argument, it is the day that it is on where the
 * program runs.
 */
export type Day = string | Date;

const written = (year: number, month: number, day: number): string =>
  [String(year).padStart(4, "0"), String(month).padStart(2, "0"), String(day).padStart(2, "0")].join("-");

/** The core checks a text. */
export function dayOf(day: Day, name: string): string {
  if (typeof day === "string") return day;
  if (!(day instanceof Date)) {
    throw new TypeError(`${name} must be a day such as "2026-10-08" or a Date, got ${day === null ? "null" : typeof day}`);
  }
  if (Number.isNaN(day.getTime())) throw new RangeError(`${name} is an invalid Date`);
  return written(day.getFullYear(), day.getMonth() + 1, day.getDate());
}

/** The day that `moment` is on in a time zone. A `RangeError` if there is no such zone. */
export function dayIn(timeZone: string, moment: Date): string {
  if (Number.isNaN(moment.getTime())) throw new RangeError("today is an invalid Date");
  const parts = new Intl.DateTimeFormat("en-u-ca-iso8601-nu-latn", {
    timeZone, year: "numeric", month: "numeric", day: "numeric",
  }).formatToParts(moment);
  const part = (type: string): number => Number(parts.find((one) => one.type === type)?.value);
  return written(part("year"), part("month"), part("day"));
}

export interface TodayOptions {
  /**
   * The day that "yesterday" is before. By default it is today, where the program runs or in
   * `timeZone`. Give it on a server, whose day is not always that of the reader.
   */
  today?: Day | null | undefined;
  /** The time zone whose day counts, such as `"Asia/Kolkata"`. It changes no day given as text. */
  timeZone?: string | null | undefined;
}

export function todayOf({ today, timeZone }: TodayOptions): string {
  if (typeof today === "string") return today;
  if (timeZone === undefined || timeZone === null) return dayOf(today ?? new Date(), "today");
  if (today && !(today instanceof Date)) return dayOf(today, "today");
  return dayIn(timeZone, today ?? new Date());
}

let names: Map<string, string> | undefined;

/**
 * The day it is, for the core: here, or in a time zone. "~" and the name that was meant if only its
 * capitals are wrong, and nothing if there is no such zone.
 */
export function clock(zone?: string | null): string | undefined {
  if (zone === undefined || zone === null) return dayOf(new Date(), "today");
  names ??= new Map(ZONES.split(" ").map((name) => [name.toLowerCase(), name]));
  const known = names.get(zone.toLowerCase());
  if (known !== undefined && known !== zone) return `~${known}`;
  try {
    // JavaScript also takes "+05:30" and any capitals, which are no names of zones.
    const { timeZone } = new Intl.DateTimeFormat("en", { timeZone: zone }).resolvedOptions();
    if (known === undefined && timeZone !== zone) return undefined;
    return /^[+-]/.test(zone) ? undefined : dayIn(zone, new Date());
  } catch {
    return undefined;
  }
}
