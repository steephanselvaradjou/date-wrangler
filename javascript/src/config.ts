import { ask, json, list, options } from "./core.ts";
import { type Day, dayOf } from "./days.ts";

/** Which calendar a period is measured against. */
export type Basis = "fiscal" | "calendar";
/**
 * Where the edges of a *relative* period are. "anchored" ones are whole units: asked on 4 September,
 * "last month" is 1-31 August. "rolling" ones are counted back from today: 8 August to 7 September.
 */
export type Anchor = "anchored" | "rolling";
/** How a date of numbers alone is read, such as `03/04/2024`: 3 April for "DMY", 4 March for "MDY". */
export type DateOrder = "DMY" | "MDY" | "YMD";
/** What two digits after a month's name are, as in `jan 24`: the day in prose, the year in a list. */
export type MonthNumber = "day" | "year";
/** Which week is week 1: the ISO one, or the one that holds 1 January. */
export type WeekNumbering = "iso" | "january_1";
/** Which year names a fiscal year: the one it ends in, or the one it starts in. */
export type YearLabel = "end_year" | "start_year";
/** How eagerly the bare name of a month is taken for one. "strict" needs a year or another sign. */
export type Strictness = "strict" | "balanced" | "greedy";

type RawCalendar = readonly [
  startMonth: number, labelBy: YearLabel, endMonth: number, isCalendarAligned: boolean, written: string,
];

/** The fiscal year: when it starts, and which year names it. */
export class FiscalCalendar {
  /** 1 for January to 12 for December. */
  readonly startMonth: number;
  readonly labelBy: YearLabel;
  readonly endMonth: number;
  /** Whether the fiscal year is the calendar year. */
  readonly isCalendarAligned: boolean;
  readonly #written: string;

  /** By default April to March, named by the year it ends in. */
  constructor(startMonth?: number, labelBy?: YearLabel) {
    const raw = ask<RawCalendar>("calendar", "", { fiscal: { startMonth, labelBy } });
    [this.startMonth, this.labelBy, this.endMonth, this.isCalendarAligned, this.#written] = raw;
    Object.freeze(this);
  }

  static #preset(name: string): FiscalCalendar {
    const [startMonth, labelBy] = ask<RawCalendar>("calendar", name);
    return new FiscalCalendar(startMonth, labelBy);
  }

  /** April to March. */
  static india(): FiscalCalendar {
    return FiscalCalendar.#preset("india");
  }

  /** April to March. */
  static uk(): FiscalCalendar {
    return FiscalCalendar.#preset("uk");
  }

  /** July to June. */
  static australia(): FiscalCalendar {
    return FiscalCalendar.#preset("australia");
  }

  /** October to September. */
  static usFederal(): FiscalCalendar {
    return FiscalCalendar.#preset("usFederal");
  }

  /** January to December. */
  static calendar(): FiscalCalendar {
    return FiscalCalendar.#preset("calendar");
  }

  toString(): string {
    return this.#written;
  }
}

/** A `FiscalCalendar`, or what one is made of. */
export type Fiscal = FiscalCalendar | { startMonth?: number | undefined; labelBy?: YearLabel | undefined };

export const fiscalOf = (fiscal: Fiscal | undefined): object => {
  if (fiscal instanceof FiscalCalendar) return { startMonth: fiscal.startMonth, labelBy: fiscal.labelBy };
  return options(fiscal, ["startMonth", "labelBy"], "fiscal");
};

/** The days that are not worked. */
export interface WorkCalendar {
  /**
   * The weekdays that are not worked, **0 being Monday** and 6 Sunday, unlike `Date.getDay()`.
   * `[5, 6]` by default, and `[4, 5]` for a weekend of Friday and Saturday.
   */
  weekend?: Iterable<number> | undefined;
  /** Given and never guessed: which days are holidays depends on the country and the company. */
  holidays?: Iterable<Day> | undefined;
}

export function workOf({ weekend, holidays }: WorkCalendar): { weekend?: number[]; holidays?: string[] } {
  return {
    ...(weekend !== undefined && { weekend: list(weekend, "weekend") }),
    ...(holidays !== undefined && { holidays: list(holidays, "holidays").map((day) => dayOf(day, "holidays")) }),
  };
}

/** How dates are read. What is left out is as usual. */
export interface Settings extends WorkCalendar {
  /** April to March by default, named by the year it ends in. */
  fiscal?: Fiscal | undefined;
  /**
   * **The** setting for all that does not say fiscal or calendar: "2024", "Q4 2024", "Q1", "last
   * quarter", "YTD". "FY2024" and "fiscal Q3" are fiscal and "CY2024" is not, whatever this is.
   * Null takes `barePeriodBasis`, which is "calendar".
   */
  yearBasis?: Basis | null | undefined;
  /** For a period "of" a year alone, as in "Q1 of 2024". Null takes `yearBasis`. */
  ofYearBasis?: Basis | null | undefined;
  /** What `yearBasis` is where that is not set. */
  barePeriodBasis?: Basis | undefined;
  /** What "last month" means. "last 30 days" and "rolling 4 weeks" say it themselves. */
  anchor?: Anchor | undefined;
  /** "DMY" by default. */
  dateOrder?: DateOrder | undefined;
  /** "day" by default. */
  monthNumber?: MonthNumber | undefined;
  /** Two digits up to this are a year 20xx, and above it 19xx. 68 by default. */
  twoDigitPivot?: number | undefined;
  /** **0 is Monday**, the default, and 6 is Sunday, unlike `Date.getDay()`. */
  weekStartsOn?: number | undefined;
  /** "iso" by default. */
  weekNumbering?: WeekNumbering | undefined;
  /** "balanced" by default. */
  strictness?: Strictness | undefined;
}

const NAMES = [
  "fiscal", "yearBasis", "ofYearBasis", "barePeriodBasis", "anchor", "dateOrder", "monthNumber", "twoDigitPivot",
  "weekStartsOn", "weekNumbering", "weekend", "holidays", "strictness",
] as const satisfies readonly (keyof Settings)[];

type RawConfig = Omit<WranglerConfig, "fiscal" | "with"> & { fiscal: { startMonth: number; labelBy: YearLabel } };

/** Settings that are checked once, and used for many calls. */
export class WranglerConfig {
  readonly fiscal: FiscalCalendar;
  readonly yearBasis: Basis | null;
  readonly ofYearBasis: Basis | null;
  readonly barePeriodBasis: Basis;
  readonly anchor: Anchor;
  readonly dateOrder: DateOrder;
  readonly monthNumber: MonthNumber;
  readonly twoDigitPivot: number;
  readonly weekStartsOn: number;
  readonly weekNumbering: WeekNumbering;
  readonly weekend: readonly number[];
  readonly holidays: readonly string[];
  readonly strictness: Strictness;
  /** `yearBasis`, or what stands for it. */
  readonly effectiveYearBasis: Basis;
  /** `ofYearBasis`, or what stands for it. */
  readonly effectiveOfYearBasis: Basis;
  readonly #written: string;

  constructor(settings: Settings = {}) {
    const raw = ask<RawConfig>("config", "", undefined, written(settings));
    this.fiscal = new FiscalCalendar(raw.fiscal.startMonth, raw.fiscal.labelBy);
    this.yearBasis = raw.yearBasis;
    this.ofYearBasis = raw.ofYearBasis;
    this.barePeriodBasis = raw.barePeriodBasis;
    this.anchor = raw.anchor;
    this.dateOrder = raw.dateOrder;
    this.monthNumber = raw.monthNumber;
    this.twoDigitPivot = raw.twoDigitPivot;
    this.weekStartsOn = raw.weekStartsOn;
    this.weekNumbering = raw.weekNumbering;
    this.weekend = Object.freeze(raw.weekend);
    this.holidays = Object.freeze(raw.holidays);
    this.strictness = raw.strictness;
    this.effectiveYearBasis = raw.effectiveYearBasis;
    this.effectiveOfYearBasis = raw.effectiveOfYearBasis;
    this.#written = json(raw);
    Object.freeze(this);
  }

  /** A copy with other settings, checked the same way. */
  with(changes: Settings): WranglerConfig {
    const own = Object.fromEntries(NAMES.map((name) => [name, this[name]]));
    return new WranglerConfig({ ...own, ...options(changes, NAMES, "with") });
  }

  /** The settings as JSON, for the core. */
  static written(config: Config): string {
    if (config === undefined || config === null) return "";
    return config instanceof WranglerConfig ? config.#written : written(config);
  }
}

/** A `WranglerConfig`, or the settings as an object. One used for many calls is best made once. */
export type Config = WranglerConfig | Settings | null | undefined;

function written(settings: Settings): string {
  const { fiscal, weekend, holidays, ...rest } = options(settings, NAMES, "config");
  return json({ ...rest, ...workOf({ weekend, holidays }), fiscal: fiscalOf(fiscal) });
}
