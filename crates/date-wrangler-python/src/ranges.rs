//! What a `DateRange` can do, and how it is written.

use date_wrangler as dw;
use pyo3::prelude::*;

use crate::convert::{
    holidays, matches, raise, weekdays, Day, Dialect, DialectFields, One, Range, Text, Whole,
};

#[pyfunction]
pub fn end_inclusive(range: Range) -> Option<Day> {
    range.0.end_inclusive().map(Day)
}

#[pyfunction]
pub fn days(range: Range) -> Option<i64> {
    range.0.days()
}

#[pyfunction]
pub fn business_days(
    range: Range,
    weekend: &Bound<'_, PyAny>,
    free: &Bound<'_, PyAny>,
) -> PyResult<Option<i64>> {
    Ok(range.0.business_days(&weekdays(weekend)?, &holidays(free)?))
}

#[pyfunction]
pub fn contains(range: Range, day: Day) -> bool {
    range.0.contains(day.0)
}

#[pyfunction]
pub fn clamp(range: Range, lo: Option<Day>, hi: Option<Day>) -> Range {
    Range(range.0.clamp(lo.map(|day| day.0), hi.map(|day| day.0)))
}

#[pyfunction]
pub fn overlaps(range: Range, other: Range) -> bool {
    range.0.overlaps(&other.0)
}

#[pyfunction]
pub fn covers(range: Range, other: Range) -> bool {
    range.0.covers(&other.0)
}

#[pyfunction]
pub fn intersection(range: Range, other: Range) -> Range {
    Range(range.0.intersection(&other.0))
}

#[pyfunction]
pub fn hull(range: Range, other: Range) -> Range {
    Range(range.0.hull(&other.0))
}

#[pyfunction]
pub fn union(py: Python<'_>, range: Range, other: Range) -> PyResult<Range> {
    range.0.union(&other.0).map(Range).map_err(|e| raise(py, e))
}

#[pyfunction]
pub fn difference(range: Range, other: Range) -> Vec<Range> {
    range.0.difference(&other.0).into_iter().map(Range).collect()
}

#[pyfunction]
pub fn shift(
    py: Python<'_>,
    range: Range,
    periods: Whole,
    grain: Option<One<dw::Grain>>,
) -> PyResult<Range> {
    let grain = grain.map(|grain| grain.0);
    range.0.shift(periods.0, grain).map(Range).map_err(|e| raise(py, e))
}

#[pyfunction]
pub fn previous(py: Python<'_>, range: Range) -> PyResult<Range> {
    range.0.previous().map(Range).map_err(|e| raise(py, e))
}

#[pyfunction]
pub fn year_earlier(py: Python<'_>, range: Range) -> PyResult<Range> {
    range.0.year_earlier().map(Range).map_err(|e| raise(py, e))
}

#[pyfunction]
pub fn split(py: Python<'_>, range: Range, grain: One<dw::Grain>) -> PyResult<Vec<Range>> {
    let parts = range.0.split(grain.0).map_err(|e| raise(py, e))?;
    Ok(parts.into_iter().map(Range).collect())
}

/// The days of a range, one by one.
#[pyclass(module = "date_wrangler._core")]
pub struct Days(Box<dyn Iterator<Item = dw::Date> + Send + Sync>);

#[pymethods]
impl Days {
    fn __iter__(this: PyRef<'_, Self>) -> PyRef<'_, Self> {
        this
    }

    fn __next__(&mut self) -> Option<Day> {
        self.0.next().map(Day)
    }
}

#[pyfunction]
pub fn iter_days(py: Python<'_>, range: Range) -> PyResult<Days> {
    Ok(Days(Box::new(range.0.iter_days().map_err(|e| raise(py, e))?)))
}

#[pyfunction]
pub fn sql(range: Range, column: Text, inclusive: bool, dialect: Option<Dialect>) -> String {
    let dialect = dialect.map_or_else(dw::SqlDialect::plain, |dialect| dialect.0);
    range.0.sql(&column.0, inclusive, &dialect)
}

#[pyfunction]
pub fn to_text(range: Range) -> String {
    range.0.to_string()
}

#[pyfunction]
pub fn range_to_json(range: Range) -> String {
    range.0.to_json().to_string()
}

fn json(py: Python<'_>, data: &Text) -> PyResult<serde_json::Value> {
    let wrong = |e: serde_json::Error| pyo3::exceptions::PyValueError::new_err(e.to_string());
    let _ = py;
    serde_json::from_str(&data.0).map_err(wrong)
}

#[pyfunction]
pub fn range_from_json(py: Python<'_>, data: Text) -> PyResult<Range> {
    dw::DateRange::from_json(&json(py, &data)?).map(Range).map_err(|e| raise(py, e))
}

#[pyfunction]
pub fn match_from_json(py: Python<'_>, data: Text) -> PyResult<Bound<'_, PyAny>> {
    let found = dw::DateMatch::from_json(&json(py, &data)?).map_err(|e| raise(py, e))?;
    // Its place is in characters already, and an empty text leaves places as they are.
    Ok(matches(py, "", vec![found])?.remove(0))
}

#[pyfunction]
pub fn format_iso(range: Range) -> String {
    dw::format_iso(&range.0)
}

#[pyfunction]
pub fn format_range(range: Range) -> String {
    dw::format_range(&range.0)
}

/// An error if the dialect cannot be.
#[pyfunction]
pub fn check_dialect(dialect: Dialect) {
    drop(dialect);
}

#[pyfunction]
pub fn sql_identifier(dialect: Dialect, column: Text) -> String {
    dialect.0.identifier(&column.0)
}

#[pyfunction]
pub fn sql_date(dialect: Dialect, day: Day) -> String {
    dialect.0.date_literal(day.0)
}

/// The fields of the dialect of a database.
#[pyfunction]
pub fn preset_dialect<'py>(py: Python<'py>, name: &str) -> PyResult<Bound<'py, PyAny>> {
    use dw::SqlDialect as D;
    let dialect = match name {
        "ansi" => D::ansi(),
        "postgres" => D::postgres(),
        "oracle" => D::oracle(),
        "snowflake" => D::snowflake(),
        "redshift" => D::redshift(),
        "tsql" => D::tsql(),
        "fabric" => D::fabric(),
        "mysql" => D::mysql(),
        "bigquery" => D::bigquery(),
        "databricks" => D::databricks(),
        "hana" => D::hana(),
        "sqlite" => D::sqlite(),
        _ => D::plain(),
    };
    let (open, close, literal, folds, quoting) = dialect.parts();
    let fields: DialectFields = (open, close, literal.name(), folds.name(), quoting.name());
    Ok(fields.into_pyobject(py)?.into_any())
}

/// Python's own `strftime` and `str.format`: months are named in the language of the program, and a
/// template can say more, as `{start:>12}` does.
struct Python3 {
    /// From a pattern and a date to text.
    date: Py<PyAny>,
    /// From a template and the two texts to text.
    fill: Py<PyAny>,
}

impl dw::Words for Python3 {
    type Error = PyErr;

    fn date(&self, pattern: &str, day: dw::Date) -> PyResult<String> {
        Python::attach(|py| Ok(self.date.bind(py).call1((pattern, Day(day)))?.extract::<Text>()?.0))
    }

    fn fill(&self, template: &str, start: &str, end: &str) -> PyResult<String> {
        Python::attach(|py| {
            Ok(self.fill.bind(py).call1((template, start, end))?.extract::<Text>()?.0)
        })
    }
}

/// What `make_formatter` gives.
#[pyclass(frozen, module = "date_wrangler._core")]
pub struct Formatter(dw::Formatter<Python3>);

/// The texts of `make_formatter`, in its order.
#[derive(FromPyObject)]
pub struct Style(
    String,
    String,
    String,
    String,
    String,
    String,
    String,
    String,
    String,
    bool,
    Option<String>,
);

#[pymethods]
impl Formatter {
    #[new]
    fn new(style: Style, date: Py<PyAny>, fill: Py<PyAny>) -> PyResult<Formatter> {
        let Style(
            date_format,
            closed,
            single,
            since,
            until,
            before,
            after,
            as_of,
            unbounded,
            inclusive_end,
            day_format,
        ) = style;
        let style = dw::Style {
            date_format,
            closed,
            single,
            since,
            until,
            before,
            after,
            as_of,
            unbounded,
            inclusive_end,
            day_format,
        };
        dw::Formatter::with(style, Python3 { date, fill }).map(Formatter)
    }

    fn write(&self, range: Range) -> PyResult<String> {
        self.0.try_write(&range.0)
    }
}
