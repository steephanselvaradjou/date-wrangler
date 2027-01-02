export * as calendars from "./calendars.ts";
export {
  type Anchor, type Basis, type Config, type DateOrder, type Fiscal, FiscalCalendar, type MonthNumber, type Settings,
  type Strictness, type WeekNumbering, type WorkCalendar, WranglerConfig, type YearLabel,
} from "./config.ts";
export type { Day, TodayOptions } from "./days.ts";
export { DateRangeOverflow, ToolInputError, UnresolvableSpec } from "./errors.ts";
export { type Formatter, formatIso, formatRange, makeFormatter, type Style } from "./format.ts";
export { DateMatch, type JoinedBy, type MatchJSON } from "./match.ts";
export { McpServer } from "./mcp.ts";
export { DateRange, type Grain, type Mod, type RangeJSON, type RangeOptions } from "./range.ts";
export {
  describe, type Diagnostic, diagnose, parse, parseOne, periodOf, type ReadOptions, substitute, type SubstituteOptions,
  YEAR_GUESSED,
} from "./read.ts";
export { type DialectOptions, SqlDialect } from "./sql.ts";
export * as tool from "./tool.ts";

import { ask } from "./core.ts";

/** The version of the package. */
export function version(): string {
  return ask<[string]>("constants")[0];
}
