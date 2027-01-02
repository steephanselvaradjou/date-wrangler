/*
 * Every error of the core is a `RangeError`: a value that cannot be, such as a month of 13. These
 * three kinds have a class of their own. A value of the wrong type is a `TypeError`.
 */

/** Words that name no period that can be worked out, such as 30 February. */
export class UnresolvableSpec extends RangeError {
  override name = "UnresolvableSpec";
}

/** A period outside of the years 1 to 9999. */
export class DateRangeOverflow extends RangeError {
  override name = "DateRangeOverflow";
}

/**
 * Arguments that the tool cannot use. The message is written for the model that sent them: hand it
 * back as the tool's error result, and the model can correct the call.
 */
export class ToolInputError extends RangeError {
  override name = "ToolInputError";
}

/** The core names settings as Python and Rust do. */
const SETTING = /\b(WranglerConfig|FiscalCalendar|SqlDialect)\.(\w+)/g;

export function errorFrom({ kind, message }: { kind: string; message: string }): Error {
  const said = message.replace(
    SETTING, (_, of: string, name: string) => `${of}.${name.replace(/_(\w)/g, (_, c: string) => c.toUpperCase())}`,
  );
  switch (kind) {
    case "unresolvable":
      return new UnresolvableSpec(said);
    case "overflow":
      return new DateRangeOverflow(said);
    case "argument":
      return new ToolInputError(message);
    case "type":
      return new TypeError(said);
    default:
      return new RangeError(said);
  }
}
