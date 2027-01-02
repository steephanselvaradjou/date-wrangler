/**
 * The library as one tool that an AI agent can call.
 *
 * A model is poor at date arithmetic. So it gets a tool, `resolve_dates`, whose answer has the first
 * and the last day of each date, which settings were assumed *and changed the answer*, and why words
 * were not read.
 */

import {
  type Anchor, type Basis, type Config, type DateOrder, type MonthNumber, type Strictness, type WeekNumbering,
  WranglerConfig, type YearLabel,
} from "./config.ts";
import { ask, list, options, text as textOf } from "./core.ts";
import { type Day, dayOf } from "./days.ts";
import { ToolInputError } from "./errors.ts";
import type { MatchJSON } from "./match.ts";

type Schema = Record<string, unknown>;

/** The tool as most APIs of models take it. MCP calls the schema `inputSchema`, and others `parameters`. */
export function definition(): { name: string; description: string; input_schema: Schema } {
  return ask("tool definition");
}

/** The JSON Schema of the answer. */
export function outputSchema(): Schema {
  return ask("tool output");
}

/** The arguments of the tool that are settings. */
export type SettingName =
  | "fiscal_start_month" | "fiscal_year_label" | "year_basis" | "date_order" | "month_number" | "two_digit_pivot"
  | "week_starts_on" | "week_numbering" | "anchor" | "weekend" | "holidays";

/** What the program decides, and not the model. */
export interface HostOptions {
  /** The settings of the organisation. An argument of the model overrides one for its call. */
  config?: Config;
  /**
   * Which of those nobody chose, by the names of the tool's arguments: `["date_order"]`. They are used,
   * and reported if they changed an answer, like all of them if there is no `config`.
   */
  assumed?: Iterable<SettingName> | undefined;
  /** Whether each match has the periods it is usually set beside: the one before, and a year earlier. */
  comparisons?: boolean | undefined;
}

/** A period as the tool tells of it. */
export interface Reading {
  /** The dates as a phrase. */
  reads_as: string;
  first_day: string | null;
  /** The last day *in* it. */
  last_day: string | null;
}

export interface ToolMatch extends MatchJSON, Reading {
  /** What to know about this reading, in words. */
  notes: string[];
  relative_to_today: boolean;
  /** As `formatIso` writes it. */
  iso: string;
  /** Null for a range with an open end. Only if `comparisons` was asked for. */
  comparisons?: { previous: Reading | null; year_earlier: Reading | null };
}

/** A setting that nobody gave and that changed an answer. */
export interface Assumption {
  setting: SettingName | "today" | "timezone";
  assumed: unknown;
  note: string;
  matches: { text: string; span: [number, number]; otherwise?: (Reading & { value: unknown })[] }[];
}

/** The answer of the tool. Its JSON Schema is `outputSchema()`. */
export interface ToolAnswer {
  text: string;
  today: string;
  /** All that were used, given or not. */
  settings: Record<SettingName | "timezone" | "of_year_basis", unknown>;
  matches: ToolMatch[];
  /** Empty if no setting that was left out made a difference. */
  assumptions: Assumption[];
  /** Words that looked like a date and were not read, and why. */
  diagnostics: { text: string; span: [number, number]; rule: string; reason: string }[];
  version: string;
}

const HOST = ["config", "assumed", "comparisons"] as const;

/**
 * Run the tool on arguments as a model sent them. A `ToolInputError` says how to correct the call.
 */
export function call(args: Record<string, unknown>, host?: HostOptions): ToolAnswer {
  return run(args, options(host, HOST, "call"));
}

/** What `resolveDates` takes. A setting that is left out is assumed: see `ToolAnswer.assumptions`. */
export interface ResolveOptions extends HostOptions {
  today?: Day | null | undefined;
  timeZone?: string | null | undefined;
  fiscalStartMonth?: number | null | undefined;
  fiscalYearLabel?: YearLabel | null | undefined;
  yearBasis?: Basis | null | undefined;
  dateOrder?: DateOrder | null | undefined;
  monthNumber?: MonthNumber | null | undefined;
  twoDigitPivot?: number | null | undefined;
  /** A name, or 0 for Monday to 6 for Sunday. */
  weekStartsOn?: number | string | null | undefined;
  weekNumbering?: WeekNumbering | null | undefined;
  anchor?: Anchor | null | undefined;
  /** Names of weekdays: `["friday", "saturday"]`. */
  weekend?: readonly string[] | null | undefined;
  holidays?: readonly Day[] | null | undefined;
  /** That of `config` by default. */
  strictness?: Strictness | null | undefined;
  /** Matches below this are left out. */
  minConfidence?: number | undefined;
}

/** `call` for a program, with its arguments as options. */
export function resolveDates(text: string, given?: ResolveOptions): ToolAnswer {
  const { config, assumed, comparisons, strictness, minConfidence, ...rest } = options(given, [
    ...HOST, "strictness", "minConfidence", "today", "timeZone", "fiscalStartMonth", "fiscalYearLabel", "yearBasis",
    "dateOrder", "monthNumber", "twoDigitPivot", "weekStartsOn", "weekNumbering", "anchor", "weekend", "holidays",
  ], "resolveDates");
  const args = {
    text,
    today: rest.today,
    timezone: rest.timeZone,
    fiscal_start_month: rest.fiscalStartMonth,
    fiscal_year_label: rest.fiscalYearLabel,
    year_basis: rest.yearBasis,
    date_order: rest.dateOrder,
    month_number: rest.monthNumber,
    two_digit_pivot: rest.twoDigitPivot,
    week_starts_on: rest.weekStartsOn,
    week_numbering: rest.weekNumbering,
    anchor: rest.anchor,
    weekend: rest.weekend,
    holidays: rest.holidays,
  };
  return run(args, { config, assumed, comparisons }, { strictness, minConfidence });
}

function run(args: Record<string, unknown>, { config, assumed, comparisons }: HostOptions, more?: object): ToolAnswer {
  if (args === null || typeof args !== "object") throw new ToolInputError("the arguments must be an object");
  const given = { arguments: plain(args), assumed: list(assumed ?? [], "assumed"), comparisons, ...more };
  const written = config === undefined || config === null ? "" : WranglerConfig.written(config);
  const answer = ask<ToolAnswer>("tool", "", given, written);
  // As it came: it can have half a surrogate pair, which the core's text cannot.
  return { ...answer, text: textOf(args["text"], "text") };
}

/** The arguments as JSON has them. JSON's own way loses NaN, and moves a `Date` to another day. */
function plain(value: unknown): unknown {
  if (value instanceof Date) return dayOf(value, "a date");
  if (typeof value === "number" && !Number.isFinite(value)) {
    throw new ToolInputError(`the arguments are not JSON: ${value}`);
  }
  if (Array.isArray(value)) return value.map(plain);
  if (value === null || typeof value !== "object") return value;
  return Object.fromEntries(Object.entries(value).map(([key, one]) => [key, plain(one)]));
}
