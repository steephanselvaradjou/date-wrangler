/**
 * The arithmetic of periods, by the calendar and by a fiscal year.
 *
 * The label of a fiscal year and a calendar year are two kinds of number: with a start in April, FY2025
 * begins in 2024.
 */

import { type Basis, type Fiscal, fiscalOf, type WorkCalendar, workOf } from "./config.ts";
import { ask, options } from "./core.ts";
import { type Day, dayOf } from "./days.ts";
import { type DateRange, rangeOf } from "./range.ts";

const work = (given: WorkCalendar | undefined, name: string): object =>
  // A `WranglerConfig` has both, and more.
  given && "weekend" in given && "holidays" in given ? workOf(given) : workOf(options(given, ["weekend", "holidays"], name));

/** A day moved by months. The 31st becomes the last day of a shorter month. */
export function addMonths(day: Day, n: number): string {
  return ask("addMonths", "", { day: dayOf(day, "day"), n });
}

/** Whether a day is worked. Holidays are given and never guessed. */
export function isBusinessDay(day: Day, given?: WorkCalendar): boolean {
  return ask("isBusinessDay", "", { ...work(given, "isBusinessDay"), day: dayOf(day, "day") });
}

/** A day moved by days that are worked. With 0, it is the day itself or the next one that is. */
export function addBusinessDays(day: Day, n: number, given?: WorkCalendar): string {
  return ask("addBusinessDays", "", { ...work(given, "addBusinessDays"), day: dayOf(day, "day"), n });
}

/** How many days are worked from `start` to the one before `end`. */
export function countBusinessDays(start: Day, end: Day, given?: WorkCalendar): number {
  const days = { start: dayOf(start, "start"), end: dayOf(end, "end") };
  return ask("countBusinessDays", "", { ...work(given, "countBusinessDays"), ...days });
}

/** The first day of the fiscal year with this label. */
export function fiscalYearStart(label: number, fiscal?: Fiscal): string {
  return ask("fiscalYearStart", "", { label, fiscal: fiscalOf(fiscal) });
}

/** The label of the fiscal year that a day is in. */
export function fiscalYearOf(day: Day, fiscal?: Fiscal): number {
  return ask("fiscalYearOf", "", { day: dayOf(day, "day"), fiscal: fiscalOf(fiscal) });
}

export function yearRange(label: number, basis: Basis, fiscal?: Fiscal): DateRange {
  return rangeOf(ask("yearRange", "", { label, basis, fiscal: fiscalOf(fiscal) }));
}

/** The first or the second half of a year. */
export function halfRange(label: number, half: number, basis: Basis, fiscal?: Fiscal): DateRange {
  return rangeOf(ask("halfRange", "", { label, half, basis, fiscal: fiscalOf(fiscal) }));
}

/** One of the four quarters of a year. */
export function quarterRange(label: number, quarter: number, basis: Basis, fiscal?: Fiscal): DateRange {
  return rangeOf(ask("quarterRange", "", { label, quarter, basis, fiscal: fiscalOf(fiscal) }));
}

/** A month of the calendar, 1 being January, unlike `Date.getMonth()`. */
export function monthRange(year: number, month: number): DateRange {
  return rangeOf(ask("monthRange", "", { year, month }));
}

/** A month of a fiscal year, 1 being its first. */
export function fiscalMonthRange(label: number, index: number, fiscal?: Fiscal): DateRange {
  return rangeOf(ask("fiscalMonthRange", "", { label, index, fiscal: fiscalOf(fiscal) }));
}

/** The week that a day is in. `weekStartsOn` is 0 for Monday, the default, to 6 for Sunday. */
export function weekRange(day: Day, weekStartsOn?: number): DateRange {
  return rangeOf(ask("weekRange", "", { day: dayOf(day, "day"), weekStartsOn }));
}

/** An ISO week, from Monday to Sunday: "2026-W42". */
export function isoWeekRange(year: number, week: number): DateRange {
  return rangeOf(ask("isoWeekRange", "", { year, week }));
}

/** A week of a year whose week 1 is the one that holds 1 January. */
export function numberedWeekRange(year: number, week: number, weekStartsOn?: number): DateRange {
  return rangeOf(ask("numberedWeekRange", "", { year, week, weekStartsOn }));
}

/** A day as a range. */
export function dayRange(day: Day): DateRange {
  return rangeOf(ask("dayRange", "", { day: dayOf(day, "day") }));
}
