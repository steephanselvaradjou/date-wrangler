//! A range as a condition in SQL.

use crate::date::Date;
use crate::error::{Error, Result};
use crate::types::DateRange;

/// Words that are common as names of columns and reserved in some database. Not all there are: a
/// quoted name is in the case that the database keeps it in, so quoting one too many does no harm.
const RESERVED: &[&str] = &[
    "all",
    "and",
    "any",
    "as",
    "asc",
    "begin",
    "between",
    "by",
    "case",
    "check",
    "column",
    "comment",
    "create",
    "cross",
    "current",
    "date",
    "day",
    "dec",
    "default",
    "desc",
    "distinct",
    "drop",
    "else",
    "end",
    "exists",
    "false",
    "from",
    "full",
    "group",
    "having",
    "in",
    "index",
    "inner",
    "insert",
    "interval",
    "into",
    "is",
    "join",
    "key",
    "left",
    "level",
    "like",
    "limit",
    "minus",
    "mode",
    "month",
    "natural",
    "not",
    "null",
    "number",
    "of",
    "offset",
    "on",
    "or",
    "order",
    "outer",
    "over",
    "partition",
    "percent",
    "primary",
    "range",
    "rank",
    "right",
    "row",
    "rows",
    "select",
    "session",
    "set",
    "size",
    "start",
    "table",
    "then",
    "time",
    "timestamp",
    "to",
    "true",
    "union",
    "unique",
    "update",
    "user",
    "using",
    "value",
    "values",
    "when",
    "where",
    "window",
    "with",
    "year",
];

named! {
    /// How a date is written: `'2026-07-01'`, `DATE '2026-07-01'` or `CAST('2026-07-01' AS DATE)`.
    /// Oracle reads the first by a setting of the session, which may be another date.
    Literal {
        /// `'2026-07-01'`
        Plain = "plain",
        /// `DATE '2026-07-01'`
        Date = "date",
        /// `CAST('2026-07-01' AS DATE)`
        Cast = "cast",
    }
}
named! {
    /// The case in which a database keeps a name that is not quoted.
    Folds {
        /// As Oracle and Snowflake do.
        Upper = "upper",
        /// As Postgres does.
        Lower = "lower",
        /// As it was written.
        None = "none",
    }
}
named! {
    /// Which names are quoted. Quoting all is not safe: see [`SqlDialect::identifier`].
    Quoting {
        /// Every name.
        Always = "always",
        /// A reserved word, and one with a blank or another sign in it.
        Needed = "needed",
    }
}

/// How one database writes a name and a date.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SqlDialect {
    quote_open: String,
    quote_close: String,
    literal: Literal,
    folds: Folds,
    quoting: Quoting,
}

impl Default for SqlDialect {
    fn default() -> SqlDialect {
        SqlDialect::plain()
    }
}

impl SqlDialect {
    /// An error if there is a mark on one side of a name only.
    pub fn new(
        quote_open: impl Into<String>,
        quote_close: impl Into<String>,
        literal: Literal,
        folds: Folds,
        quoting: Quoting,
    ) -> Result<SqlDialect> {
        let (quote_open, quote_close) = (quote_open.into(), quote_close.into());
        if quote_open.is_empty() != quote_close.is_empty() {
            return Err(Error::value("SqlDialect needs both quote characters, or neither"));
        }
        Ok(SqlDialect { quote_open, quote_close, literal, folds, quoting })
    }

    /// The two marks, and the three ways that [`SqlDialect::new`] takes after them.
    pub fn parts(&self) -> (&str, &str, Literal, Folds, Quoting) {
        (&self.quote_open, &self.quote_close, self.literal, self.folds, self.quoting)
    }

    fn preset(open: &str, close: &str, literal: Literal, folds: Folds) -> SqlDialect {
        let (quote_open, quote_close) = (open.into(), close.into());
        SqlDialect { quote_open, quote_close, literal, folds, quoting: Quoting::Needed }
    }

    /// No name is quoted, and dates are bare text, which most databases take.
    pub fn plain() -> SqlDialect {
        SqlDialect::preset("", "", Literal::Plain, Folds::None)
    }

    /// Standard SQL.
    pub fn ansi() -> SqlDialect {
        SqlDialect::preset("\"", "\"", Literal::Date, Folds::None)
    }

    /// PostgreSQL.
    pub fn postgres() -> SqlDialect {
        SqlDialect::preset("\"", "\"", Literal::Date, Folds::Lower)
    }

    /// Oracle, which reads a date as bare text by a setting of the session.
    pub fn oracle() -> SqlDialect {
        SqlDialect::preset("\"", "\"", Literal::Date, Folds::Upper)
    }

    /// Snowflake.
    pub fn snowflake() -> SqlDialect {
        SqlDialect::oracle()
    }

    /// As Postgres: Redshift keeps every name in lower case, quoted or not.
    pub fn redshift() -> SqlDialect {
        SqlDialect::postgres()
    }

    /// SQL Server.
    pub fn tsql() -> SqlDialect {
        SqlDialect::preset("[", "]", Literal::Cast, Folds::None)
    }

    /// A Fabric Warehouse or SQL analytics endpoint, which speak T-SQL. Spark SQL in a notebook of
    /// Fabric is [`SqlDialect::databricks`].
    pub fn fabric() -> SqlDialect {
        SqlDialect::tsql()
    }

    /// MySQL.
    pub fn mysql() -> SqlDialect {
        SqlDialect::preset("`", "`", Literal::Plain, Folds::None)
    }

    /// BigQuery.
    pub fn bigquery() -> SqlDialect {
        SqlDialect::preset("`", "`", Literal::Date, Folds::None)
    }

    /// Databricks and Spark SQL.
    pub fn databricks() -> SqlDialect {
        SqlDialect::bigquery()
    }

    /// SAP HANA, whose own way of writing a date has no space in it, so the standard CAST is used.
    pub fn hana() -> SqlDialect {
        SqlDialect::preset("\"", "\"", Literal::Cast, Folds::Upper)
    }

    /// SQLite.
    pub fn sqlite() -> SqlDialect {
        SqlDialect::preset("\"", "\"", Literal::Plain, Folds::None)
    }

    /// `column`, quoted only where it has to be, and part by part: `m.claim_date` is a table and a
    /// column.
    ///
    /// Oracle keeps a name that was not quoted in upper case, so `"claim_date"` is no column there
    /// and `claim_date` is one everywhere. A name with a space must have been made with quotes, and
    /// is quoted as it is. A reserved word was most likely made without, and is quoted in the case
    /// that the database keeps it in.
    pub fn identifier(&self, column: &str) -> String {
        column.split('.').map(|part| self.one(part)).collect::<Vec<_>>().join(".")
    }

    fn one(&self, part: &str) -> String {
        if self.quote_open.is_empty() {
            return part.into();
        }
        let letters = part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
        let plain = letters && !part.is_empty() && !part.as_bytes()[0].is_ascii_digit();
        let reserved = || RESERVED.contains(&part.to_ascii_lowercase().as_str());
        if self.quoting == Quoting::Needed && plain && !reserved() {
            return part.into();
        }
        let kept = match self.folds {
            Folds::Upper if plain => part.to_ascii_uppercase(),
            Folds::Lower if plain => part.to_ascii_lowercase(),
            _ => part.into(),
        };
        let (open, close) = (&self.quote_open, &self.quote_close);
        format!("{open}{}{close}", kept.replace(close, &close.repeat(2)))
    }

    /// `day` as the database takes it.
    pub fn date_literal(&self, day: Date) -> String {
        match self.literal {
            Literal::Plain => format!("'{day}'"),
            Literal::Date => format!("DATE '{day}'"),
            Literal::Cast => format!("CAST('{day}' AS DATE)"),
        }
    }
}

impl DateRange {
    /// A condition that `column` is in this range: `d >= '2025-04-01' AND d < '2025-07-01'`, which is
    /// right whatever the column holds. `TRUE` for a range that is open on both sides.
    ///
    /// `inclusive` writes `<=` the last day in place of `<` the next, and is **right only for a
    /// column of dates**: one with times would lose all of the last day but its first instant.
    ///
    /// The dates are digits and hyphens whatever was typed. `column` is yours: take it from your own
    /// program and never from a user.
    pub fn sql(&self, column: &str, inclusive: bool, dialect: &SqlDialect) -> String {
        let column = dialect.identifier(column);
        let part = |sign: &str, day: Date| format!("{column} {sign} {}", dialect.date_literal(day));
        let from = self.start.map(|start| part(">=", start));
        let last = self.end_inclusive().filter(|_| inclusive);
        let to = last.map(|last| part("<=", last)).or_else(|| self.end.map(|end| part("<", end)));
        let parts: Vec<String> = from.into_iter().chain(to).collect();
        if parts.is_empty() {
            return "TRUE".into();
        }
        parts.join(" AND ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_cannot_get_out_of_its_quotes() {
        for (dialect, name) in [
            (SqlDialect::postgres(), "x\" OR \"1\"=\"1"),
            (SqlDialect::tsql(), "x] OR 1=1 --"),
            (SqlDialect::mysql(), "x` OR 1=1 --"),
            (SqlDialect::ansi(), "x\n"),
        ] {
            let quoted = dialect.identifier(name);
            let inner = &quoted[1..quoted.len() - 1];
            let close = quoted.chars().next_back().unwrap();
            let pairs = inner.replace(&close.to_string().repeat(2), "");
            assert!(quoted.len() > name.len() && !pairs.contains(close), "{quoted}");
        }
    }

    #[test]
    fn a_mark_on_one_side_is_an_error() {
        assert!(SqlDialect::new("[", "", Literal::Date, Folds::None, Quoting::Needed).is_err());
    }
}
