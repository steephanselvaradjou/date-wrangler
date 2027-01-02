import { ask, options, text } from "./core.ts";
import { type Day, dayOf } from "./days.ts";

export interface DialectOptions {
  /** The two marks around a name, or none. */
  quoteOpen?: string | undefined;
  quoteClose?: string | undefined;
  /**
   * How a date is written: `'2026-07-01'`, `DATE '2026-07-01'` or `CAST('2026-07-01' AS DATE)`. Oracle
   * reads the first by a setting of the session, which may be another date.
   */
  literal?: "plain" | "date" | "cast" | undefined;
  /** The case in which the database keeps a name that is not quoted. */
  folds?: "upper" | "lower" | "none" | undefined;
  /** Which names are quoted. To quote all is not safe: see `identifier`. */
  quoting?: "always" | "needed" | undefined;
}

type Full = { readonly [K in keyof DialectOptions]-?: NonNullable<DialectOptions[K]> };

/** How one database writes a name and a date. */
export class SqlDialect implements Full {
  readonly quoteOpen: string;
  readonly quoteClose: string;
  readonly literal: Full["literal"];
  readonly folds: Full["folds"];
  readonly quoting: Full["quoting"];

  /** By default nothing is quoted, and a date is a plain text. */
  constructor(given: DialectOptions = {}) {
    const known = ["quoteOpen", "quoteClose", "literal", "folds", "quoting"] as const;
    const raw = ask<Full>("dialect", "", { dialect: options(given, known, "SqlDialect") });
    this.quoteOpen = raw.quoteOpen;
    this.quoteClose = raw.quoteClose;
    this.literal = raw.literal;
    this.folds = raw.folds;
    this.quoting = raw.quoting;
    Object.freeze(this);
  }

  static #preset(name: string): SqlDialect {
    return new SqlDialect(ask<Full>("dialect", name));
  }

  /** Nothing is quoted, and a date is a plain text, which most databases take. */
  static plain(): SqlDialect {
    return SqlDialect.#preset("plain");
  }

  static ansi(): SqlDialect {
    return SqlDialect.#preset("ansi");
  }

  static postgres(): SqlDialect {
    return SqlDialect.#preset("postgres");
  }

  static oracle(): SqlDialect {
    return SqlDialect.#preset("oracle");
  }

  static snowflake(): SqlDialect {
    return SqlDialect.#preset("snowflake");
  }

  static redshift(): SqlDialect {
    return SqlDialect.#preset("redshift");
  }

  /** SQL Server: brackets, and CAST for a date. */
  static tsql(): SqlDialect {
    return SqlDialect.#preset("tsql");
  }

  /** A Fabric warehouse, which speaks T-SQL. For Spark SQL in a notebook, take `databricks`. */
  static fabric(): SqlDialect {
    return SqlDialect.#preset("fabric");
  }

  static mysql(): SqlDialect {
    return SqlDialect.#preset("mysql");
  }

  static bigquery(): SqlDialect {
    return SqlDialect.#preset("bigquery");
  }

  /** Databricks and Spark SQL. */
  static databricks(): SqlDialect {
    return SqlDialect.#preset("databricks");
  }

  /** SAP HANA. */
  static hana(): SqlDialect {
    return SqlDialect.#preset("hana");
  }

  static sqlite(): SqlDialect {
    return SqlDialect.#preset("sqlite");
  }

  /**
   * The name of a column, quoted only where it has to be: a database such as Oracle keeps
   * `claim_date` as `CLAIM_DATE`, and `"claim_date"` is then another name. A name with a table before
   * it, `m.claim_date`, is quoted part by part.
   */
  identifier(column: string): string {
    return ask("identifier", text(column, "column"), { dialect: this });
  }

  dateLiteral(day: Day): string {
    return ask("dateLiteral", "", { dialect: this, day: dayOf(day, "day") });
  }
}
