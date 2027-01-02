import { ask } from "./core.ts";
import { DateRange, type RangeJSON, type RawRange, rangeOf } from "./range.ts";

/** How a date is joined to the one before it: by "and" or a comma, by "vs", or as a failed span. */
export type JoinedBy = "list" | "compare" | "range";

/** A match as the core has it: `found` in crates/date-wrangler-wasm/src/lib.rs. */
export type RawMatch = readonly [
  range: RawRange, text: string, span: [number, number], confidence: number, group: number,
  joinedBy: JoinedBy | null, endpoints: readonly [RawRange, RawRange] | null,
];

/** Matches as JSON, the same in the packages for Python and Rust, but for the units of `span`. */
export interface MatchJSON {
  text: string;
  span: [number, number];
  confidence: number;
  range: RangeJSON;
  group: number;
  joined_by: JoinedBy | null;
  endpoints: [RangeJSON, RangeJSON] | null;
}

/** A date that was found in a text. */
export class DateMatch {
  readonly range: DateRange;
  /** The words of it. */
  readonly text: string;
  /** Where they are: `text.slice(span[0], span[1])` of the whole text. */
  readonly span: readonly [start: number, end: number];
  /**
   * 1 for what was said outright, and less for a guess: 0.9 for `03/04/2024`, 0.7 for a period
   * without its year, 0.5 for one that was read only in part, which `diagnose` explains.
   */
  readonly confidence: number;
  /** Dates that were named together have the same: "Q1 and Q3", "2019 versus 2020". */
  readonly group: number;
  /** Null for the first of a group. */
  readonly joinedBy: JoinedBy | null;
  /** The two periods that a span was made of: those of "2012 to 2013" are the two years. */
  readonly endpoints: readonly [DateRange, DateRange] | null;

  /** @internal */
  constructor(raw: RawMatch) {
    const [range, text, span, confidence, group, joinedBy, endpoints] = raw;
    this.range = rangeOf(range);
    this.text = text;
    this.span = Object.freeze(span);
    this.confidence = confidence;
    this.group = group;
    this.joinedBy = joinedBy;
    this.endpoints = endpoints && Object.freeze([rangeOf(endpoints[0]), rangeOf(endpoints[1])] as const);
    Object.freeze(this);
  }

  /** The match that `toJSON` made this of. */
  static fromJSON(data: object): DateMatch {
    return new DateMatch(ask<[RawMatch]>("match from JSON", "", data)[0]);
  }

  /** The first day, or null if it has none. */
  get start(): string | null {
    return this.range.start;
  }

  /** The first day after it, or null if it has none. */
  get end(): string | null {
    return this.range.end;
  }

  /** For `JSON.stringify`. */
  toJSON(): MatchJSON {
    return {
      text: this.text,
      span: [...this.span],
      confidence: this.confidence,
      range: this.range.toJSON(),
      group: this.group,
      joined_by: this.joinedBy,
      endpoints: this.endpoints && [this.endpoints[0].toJSON(), this.endpoints[1].toJSON()],
    };
  }
}
