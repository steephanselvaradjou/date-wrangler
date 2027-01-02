//! `date_wrangler._core`: the Rust core for Python.
//!
//! The rules are in the crate `date-wrangler`. Here is only what turns Python's values into its
//! values and back. The functions and classes that people use, with their documentation, are in
//! `python/date_wrangler`.

mod convert;
mod programs;
mod ranges;

use std::convert::Infallible;

use date_wrangler as dw;
use pyo3::prelude::*;
use pyo3::types::{PySlice, PyString};

use crate::convert::{
    diagnostics, in_characters, matches, raise, Day, Fiscal, One, Range, Settings, Text, Whole,
};

#[pyfunction]
fn parse<'py>(
    py: Python<'py>,
    text: Text,
    today: Day,
    settings: Settings,
) -> PyResult<Vec<Bound<'py, PyAny>>> {
    let found = py.detach(|| dw::parse(&text.0, today.0, &settings.0));
    matches(py, &text.0, found)
}

/// The matches, and what was not read.
type Diagnosed<'py> = (Vec<Bound<'py, PyAny>>, Vec<Bound<'py, PyAny>>);

#[pyfunction]
fn diagnose<'py>(
    py: Python<'py>,
    text: Text,
    today: Day,
    settings: Settings,
) -> PyResult<Diagnosed<'py>> {
    let (found, notes) = py.detach(|| dw::diagnose(&text.0, today.0, &settings.0));
    Ok((matches(py, &text.0, found)?, diagnostics(py, &text.0, notes)?))
}

/// `formatter` is a function from a range to text, or None for the library's own.
#[pyfunction]
fn substitute<'py>(
    text: Bound<'py, PyString>,
    today: Day,
    settings: Settings,
    formatter: Option<Bound<'py, PyAny>>,
    min_confidence: f64,
    keep_text: bool,
) -> PyResult<Bound<'py, PyString>> {
    let py = text.py();
    let how = dw::Rewrite { min_confidence, keep_text };
    let read = text.extract::<Text>()?.0;
    let edits = if let Some(formatter) = formatter {
        let write = |r: &dw::DateRange| -> PyResult<String> {
            Ok(formatter.call1((Range(*r),))?.extract::<Text>()?.0)
        };
        dw::edits(&read, today.0, &settings.0, how, write)?
    } else {
        let done: Result<_, Infallible> =
            py.detach(|| dw::edits(&read, today.0, &settings.0, how, dw::as_phrase));
        let Ok(done) = done;
        done
    };
    // Cut from the text as Python has it, so that what is not changed is not touched.
    let mut place = in_characters(&read);
    let mut parts: Vec<Bound<'py, PyAny>> = Vec::with_capacity(edits.len() * 2 + 1);
    let mut at = 0;
    for edit in edits {
        let (start, end) = (place(edit.span.0), place(edit.span.1));
        parts.push(text.get_item(PySlice::new(py, at as isize, start as isize, 1))?);
        parts.push(PyString::new(py, &edit.dates).into_any());
        at = end;
    }
    parts.push(text.get_item(PySlice::new(py, at as isize, isize::MAX, 1))?);
    Ok(PyString::new(py, "").call_method1("join", (parts,))?.cast_into()?)
}

#[pyfunction]
fn describe(settings: Settings, today: Day) -> String {
    dw::describe(&settings.0, today.0)
}

#[pyfunction]
fn period_of(
    py: Python<'_>,
    day: Day,
    grain: One<dw::Grain>,
    settings: Settings,
    basis: Option<One<dw::Basis>>,
) -> PyResult<Range> {
    let basis = basis.map(|basis| basis.0);
    dw::period_of(day.0, grain.0, &settings.0, basis).map(Range).map_err(|e| raise(py, e))
}

/// An error if a setting cannot be.
#[pyfunction]
fn check_config(py: Python<'_>, settings: Settings) -> PyResult<()> {
    settings.0.check().map_err(|e| raise(py, e))
}

/// The bases of a year and of a period "of" one, where one stands for the other.
#[pyfunction]
fn effective_bases<'py>(
    py: Python<'py>,
    settings: Settings,
) -> PyResult<(Bound<'py, PyAny>, Bound<'py, PyAny>)> {
    use crate::convert::Named;
    let (year, of_year) = (settings.0.effective_year_basis(), settings.0.effective_of_year_basis());
    Ok((year.to_python(py)?.clone(), of_year.to_python(py)?.clone()))
}

/// An error if the calendar cannot be, or its last month and how it is told.
#[pyfunction]
fn about_calendar(fiscal: Fiscal) -> (i64, bool, String) {
    (fiscal.0.end_month(), fiscal.0.is_calendar_aligned(), fiscal.0.to_string())
}

#[pyfunction]
fn preset_calendar(py: Python<'_>, name: &str) -> PyResult<(i64, Py<PyAny>)> {
    use crate::convert::Named;
    let made = match name {
        "india" => dw::FiscalCalendar::india(),
        "uk" => dw::FiscalCalendar::uk(),
        "australia" => dw::FiscalCalendar::australia(),
        "us_federal" => dw::FiscalCalendar::us_federal(),
        _ => dw::FiscalCalendar::calendar(),
    };
    Ok((made.start_month(), made.label_by().to_python(py)?.clone().unbind()))
}

/// The version as Python writes it: 3.0.0b1 for 3.0.0-beta.1.
fn version() -> String {
    let version = env!("CARGO_PKG_VERSION");
    version.replace("-alpha.", "a").replace("-beta.", "b").replace("-rc.", "rc")
}

/// The arithmetic of `date_wrangler.calendars`.
mod calendars {
    use super::*;
    use crate::convert::{holidays, weekdays};
    use dw::calendars as c;

    type Any<'a, 'py> = &'a Bound<'py, PyAny>;

    fn given(py: Python<'_>, made: dw::Result<dw::DateRange>) -> PyResult<Range> {
        made.map(Range).map_err(|e| raise(py, e))
    }

    #[pyfunction]
    pub fn add_months(py: Python<'_>, day: Day, n: Whole) -> PyResult<Day> {
        c::add_months(day.0, n.0).map(Day).map_err(|e| raise(py, e))
    }

    #[pyfunction]
    pub fn is_business_day(day: Day, weekend: Any, free: Any) -> PyResult<bool> {
        Ok(c::is_business_day(day.0, &weekdays(weekend)?, &holidays(free)?))
    }

    #[pyfunction]
    pub fn add_business_days(
        py: Python<'_>,
        day: Day,
        n: Whole,
        weekend: Any,
        free: Any,
    ) -> PyResult<Day> {
        let done = c::add_business_days(day.0, n.0, &weekdays(weekend)?, &holidays(free)?);
        done.map(Day).map_err(|e| raise(py, e))
    }

    #[pyfunction]
    pub fn count_business_days(start: Day, end: Day, weekend: Any, free: Any) -> PyResult<i64> {
        Ok(c::count_business_days(start.0, end.0, &weekdays(weekend)?, &holidays(free)?))
    }

    #[pyfunction]
    pub fn fiscal_year_start(py: Python<'_>, label: Whole, cal: Fiscal) -> PyResult<Day> {
        c::fiscal_year_start(label.0, &cal.0).map(Day).map_err(|e| raise(py, e))
    }

    #[pyfunction]
    pub fn fiscal_year_of(day: Day, cal: Fiscal) -> i64 {
        c::fiscal_year_of(day.0, &cal.0)
    }

    #[pyfunction]
    pub fn year_range(
        py: Python<'_>,
        label: Whole,
        cal: Fiscal,
        basis: One<dw::Basis>,
    ) -> PyResult<Range> {
        given(py, c::year_range(label.0, &cal.0, basis.0))
    }

    #[pyfunction]
    pub fn half_range(
        py: Python<'_>,
        label: Whole,
        half: Whole,
        cal: Fiscal,
        basis: One<dw::Basis>,
    ) -> PyResult<Range> {
        given(py, c::half_range(label.0, half.0, &cal.0, basis.0))
    }

    #[pyfunction]
    pub fn quarter_range(
        py: Python<'_>,
        label: Whole,
        quarter: Whole,
        cal: Fiscal,
        basis: One<dw::Basis>,
    ) -> PyResult<Range> {
        given(py, c::quarter_range(label.0, quarter.0, &cal.0, basis.0))
    }

    #[pyfunction]
    pub fn month_range(py: Python<'_>, year: Whole, month: Whole) -> PyResult<Range> {
        given(py, c::month_range(year.0, month.0))
    }

    #[pyfunction]
    pub fn fiscal_month_range(
        py: Python<'_>,
        label: Whole,
        index: Whole,
        cal: Fiscal,
    ) -> PyResult<Range> {
        given(py, c::fiscal_month_range(label.0, index.0, &cal.0))
    }

    #[pyfunction]
    pub fn week_range(py: Python<'_>, day: Day, week_starts_on: Whole) -> PyResult<Range> {
        given(py, c::week_range(day.0, week_starts_on.0))
    }

    #[pyfunction]
    pub fn iso_week_range(py: Python<'_>, iso_year: Whole, week: Whole) -> PyResult<Range> {
        given(py, c::iso_week_range(iso_year.0, week.0))
    }

    #[pyfunction]
    pub fn numbered_week_range(
        py: Python<'_>,
        year: Whole,
        week: Whole,
        week_starts_on: Whole,
    ) -> PyResult<Range> {
        given(py, c::numbered_week_range(year.0, week.0, week_starts_on.0))
    }

    #[pyfunction]
    pub fn day_range(py: Python<'_>, day: Day) -> PyResult<Range> {
        given(py, c::day_range(day.0))
    }
}

#[pymodule]
fn _core(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add("__version__", version())?;
    m.add("YEAR_GUESSED", dw::YEAR_GUESSED)?;
    m.add("MIN_CONFIDENCE", dw::MIN_CONFIDENCE)?;
    m.add(
        "DEFAULT_WEEKEND",
        (dw::calendars::DEFAULT_WEEKEND[0], dw::calendars::DEFAULT_WEEKEND[1]),
    )?;
    m.add("TOOL_NAME", dw::tool::NAME)?;
    m.add("TOOL_DESCRIPTION", dw::tool::DESCRIPTION)?;
    m.add_class::<ranges::Days>()?;
    m.add_class::<ranges::Formatter>()?;
    for function in [
        wrap_pyfunction!(parse, m)?,
        wrap_pyfunction!(diagnose, m)?,
        wrap_pyfunction!(substitute, m)?,
        wrap_pyfunction!(describe, m)?,
        wrap_pyfunction!(period_of, m)?,
        wrap_pyfunction!(check_config, m)?,
        wrap_pyfunction!(effective_bases, m)?,
        wrap_pyfunction!(about_calendar, m)?,
        wrap_pyfunction!(preset_calendar, m)?,
        wrap_pyfunction!(calendars::add_months, m)?,
        wrap_pyfunction!(calendars::is_business_day, m)?,
        wrap_pyfunction!(calendars::add_business_days, m)?,
        wrap_pyfunction!(calendars::count_business_days, m)?,
        wrap_pyfunction!(calendars::fiscal_year_start, m)?,
        wrap_pyfunction!(calendars::fiscal_year_of, m)?,
        wrap_pyfunction!(calendars::year_range, m)?,
        wrap_pyfunction!(calendars::half_range, m)?,
        wrap_pyfunction!(calendars::quarter_range, m)?,
        wrap_pyfunction!(calendars::month_range, m)?,
        wrap_pyfunction!(calendars::fiscal_month_range, m)?,
        wrap_pyfunction!(calendars::week_range, m)?,
        wrap_pyfunction!(calendars::iso_week_range, m)?,
        wrap_pyfunction!(calendars::numbered_week_range, m)?,
        wrap_pyfunction!(calendars::day_range, m)?,
        wrap_pyfunction!(ranges::end_inclusive, m)?,
        wrap_pyfunction!(ranges::days, m)?,
        wrap_pyfunction!(ranges::business_days, m)?,
        wrap_pyfunction!(ranges::contains, m)?,
        wrap_pyfunction!(ranges::clamp, m)?,
        wrap_pyfunction!(ranges::overlaps, m)?,
        wrap_pyfunction!(ranges::covers, m)?,
        wrap_pyfunction!(ranges::intersection, m)?,
        wrap_pyfunction!(ranges::hull, m)?,
        wrap_pyfunction!(ranges::union, m)?,
        wrap_pyfunction!(ranges::difference, m)?,
        wrap_pyfunction!(ranges::shift, m)?,
        wrap_pyfunction!(ranges::previous, m)?,
        wrap_pyfunction!(ranges::year_earlier, m)?,
        wrap_pyfunction!(ranges::split, m)?,
        wrap_pyfunction!(ranges::iter_days, m)?,
        wrap_pyfunction!(ranges::sql, m)?,
        wrap_pyfunction!(ranges::to_text, m)?,
        wrap_pyfunction!(ranges::range_to_json, m)?,
        wrap_pyfunction!(ranges::range_from_json, m)?,
        wrap_pyfunction!(ranges::match_from_json, m)?,
        wrap_pyfunction!(ranges::format_iso, m)?,
        wrap_pyfunction!(ranges::format_range, m)?,
        wrap_pyfunction!(ranges::check_dialect, m)?,
        wrap_pyfunction!(ranges::sql_identifier, m)?,
        wrap_pyfunction!(ranges::sql_date, m)?,
        wrap_pyfunction!(ranges::preset_dialect, m)?,
        wrap_pyfunction!(programs::tool_schemas, m)?,
        wrap_pyfunction!(programs::tool_call, m)?,
        wrap_pyfunction!(programs::command_line, m)?,
        wrap_pyfunction!(programs::mcp_serve, m)?,
        wrap_pyfunction!(programs::mcp_answer, m)?,
    ] {
        m.add_function(function)?;
    }
    Ok(())
}
