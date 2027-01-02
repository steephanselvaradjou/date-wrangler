//! Between Python's values and the core's.

use std::collections::BTreeSet;

use date_wrangler as dw;
use pyo3::exceptions::{PyOverflowError, PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::sync::PyOnceLock;
use pyo3::types::{PyDate, PyDateAccess, PyString};

/// A class of the Python package, looked up once.
macro_rules! python {
    ($name:ident, $module:literal, $class:literal) => {
        fn $name(py: Python<'_>) -> PyResult<&Bound<'_, PyAny>> {
            static HELD: PyOnceLock<Py<PyAny>> = PyOnceLock::new();
            let held = HELD.get_or_try_init(py, || {
                PyResult::Ok(py.import($module)?.getattr($class)?.unbind())
            })?;
            Ok(held.bind(py))
        }
    };
}
python!(range_class, "date_wrangler.types", "DateRange");
python!(match_class, "date_wrangler.types", "DateMatch");
python!(diagnostic_class, "date_wrangler.types", "Diagnostic");
python!(unresolvable, "date_wrangler.types", "UnresolvableSpec");
python!(overflow, "date_wrangler.types", "DateRangeOverflow");
python!(tool_error, "date_wrangler.tool", "ToolInputError");

pub fn raise(py: Python<'_>, error: dw::Error) -> PyErr {
    let class = match error.kind() {
        dw::ErrorKind::Unresolvable => unresolvable(py),
        dw::ErrorKind::Overflow => overflow(py),
        dw::ErrorKind::Argument => tool_error(py),
        _ => return PyValueError::new_err(error.to_string()),
    };
    match class.and_then(|class| class.call1((error.to_string(),))) {
        Ok(error) => PyErr::from_value(error),
        Err(error) => error,
    }
}

/// Text that Python gave. Half a surrogate pair, which Rust's text cannot hold, is one "�", so
/// places in it stay the same.
pub struct Text(pub String);

impl<'py> FromPyObject<'_, 'py> for Text {
    type Error = PyErr;

    fn extract(object: Borrowed<'_, 'py, PyAny>) -> PyResult<Text> {
        let text = object.cast::<PyString>()?;
        if let Ok(text) = text.to_cow() {
            return Ok(Text(text.into_owned()));
        }
        let halves = |c: u32| char::from_u32(c).unwrap_or(char::REPLACEMENT_CHARACTER);
        let bytes: Vec<u8> =
            text.call_method1("encode", ("utf-32-le", "surrogatepass"))?.extract()?;
        let codes = bytes.chunks_exact(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        Ok(Text(codes.map(halves).collect()))
    }
}

/// A whole number. One that is too large for the core is the largest that it has, which it refuses.
#[derive(Clone, Copy)]
pub struct Whole(pub i64);

impl<'py> FromPyObject<'_, 'py> for Whole {
    type Error = PyErr;

    fn extract(object: Borrowed<'_, 'py, PyAny>) -> PyResult<Whole> {
        match object.extract::<i64>() {
            Err(error) if error.is_instance_of::<PyOverflowError>(object.py()) => {
                Ok(Whole(if object.gt(0)? { i64::MAX } else { i64::MIN }))
            }
            number => number.map(Whole),
        }
    }
}

/// A `date`. Of a `datetime`, its day.
#[derive(Clone, Copy)]
pub struct Day(pub dw::Date);

impl<'py> FromPyObject<'_, 'py> for Day {
    type Error = PyErr;

    fn extract(object: Borrowed<'_, 'py, PyAny>) -> PyResult<Day> {
        let day = object.cast::<PyDate>()?;
        let (year, month) = (day.get_year().into(), day.get_month().into());
        dw::Date::new(year, month, day.get_day().into())
            .map(Day)
            .ok_or_else(|| PyValueError::new_err("not a day of the calendar"))
    }
}

impl<'py> IntoPyObject<'py> for Day {
    type Target = PyDate;
    type Output = Bound<'py, PyDate>;
    type Error = PyErr;

    fn into_pyobject(self, py: Python<'py>) -> PyResult<Bound<'py, PyDate>> {
        PyDate::new(py, self.0.year() as i32, self.0.month() as u8, self.0.day() as u8)
    }
}

/// An enum of the Python package: the values as the core has them, and its members once made.
pub trait Named: Copy + PartialEq + Sized + 'static {
    const CLASS: &'static str;
    const MODULE: &'static str;

    fn all() -> &'static [Self];
    fn name(self) -> &'static str;
    fn members() -> &'static PyOnceLock<Vec<Py<PyAny>>>;

    /// From a member, or from the text it stands for.
    fn from_python(object: &Bound<'_, PyAny>) -> PyResult<Self> {
        let known = |text: &Bound<'_, PyAny>| {
            let text = text.cast::<PyString>().ok()?.to_cow().ok()?;
            Self::all().iter().copied().find(|value| value.name() == text)
        };
        known(object).or_else(|| known(&object.getattr("value").ok()?)).ok_or_else(|| match object
            .repr()
        {
            Ok(shown) => PyValueError::new_err(format!("not a {}: {shown}", Self::CLASS)),
            Err(error) => error,
        })
    }

    fn to_python(self, py: Python<'_>) -> PyResult<&Bound<'_, PyAny>> {
        let members = Self::members().get_or_try_init(py, || {
            let class = py.import(Self::MODULE)?.getattr(Self::CLASS)?;
            Self::all()
                .iter()
                .map(|v| Ok(class.call1((v.name(),))?.unbind()))
                .collect::<PyResult<_>>()
        })?;
        let at = Self::all().iter().position(|value| *value == self).unwrap_or(0);
        Ok(members[at].bind(py))
    }
}

macro_rules! named {
    ($($name:ident in $module:literal,)+) => {$(
        impl Named for dw::$name {
            const CLASS: &'static str = stringify!($name);
            const MODULE: &'static str = $module;

            fn all() -> &'static [Self] {
                Self::ALL
            }

            fn name(self) -> &'static str {
                dw::$name::name(self)
            }

            fn members() -> &'static PyOnceLock<Vec<Py<PyAny>>> {
                static MEMBERS: PyOnceLock<Vec<Py<PyAny>>> = PyOnceLock::new();
                &MEMBERS
            }
        }
    )+};
}
named! {
    Grain in "date_wrangler.types",
    Basis in "date_wrangler.types",
    Anchor in "date_wrangler.types",
    Mod in "date_wrangler.types",
    DateOrder in "date_wrangler.config",
    MonthNumber in "date_wrangler.config",
    WeekNumbering in "date_wrangler.config",
    YearLabel in "date_wrangler.config",
}

/// One value of an enum, as an argument or an answer.
#[derive(Clone, Copy)]
pub struct One<T>(pub T);

impl<'py, T: Named> FromPyObject<'_, 'py> for One<T> {
    type Error = PyErr;

    fn extract(object: Borrowed<'_, 'py, PyAny>) -> PyResult<One<T>> {
        T::from_python(&object).map(One)
    }
}

fn get<'py, T>(object: &Bound<'py, PyAny>, name: &str) -> PyResult<T>
where
    T: for<'a> FromPyObject<'a, 'py, Error = PyErr>,
{
    object.getattr(name)?.extract()
}

fn get_one<T: Named>(object: &Bound<'_, PyAny>, name: &str) -> PyResult<T> {
    T::from_python(&object.getattr(name)?)
}

fn maybe<T: Named>(object: &Bound<'_, PyAny>, name: &str) -> PyResult<Option<T>> {
    let value = object.getattr(name)?;
    (!value.is_none()).then(|| T::from_python(&value)).transpose()
}

/// A `DateRange`.
#[derive(Clone, Copy)]
pub struct Range(pub dw::DateRange);

impl<'py> FromPyObject<'_, 'py> for Range {
    type Error = PyErr;

    fn extract(object: Borrowed<'_, 'py, PyAny>) -> PyResult<Range> {
        if !object.is_instance(range_class(object.py())?)? {
            let kind = object.get_type().name()?;
            return Err(PyTypeError::new_err(format!("must be a DateRange, not {kind}")));
        }
        let day = |name: &str| -> PyResult<Option<dw::Date>> {
            let day = object.getattr(name)?;
            (!day.is_none()).then(|| day.extract::<Day>().map(|day| day.0)).transpose()
        };
        Ok(Range(dw::DateRange {
            start: day("start")?,
            end: day("end")?,
            grain: get_one(&object, "grain")?,
            basis: get_one(&object, "basis")?,
            modifier: maybe(&object, "mod")?,
            anchor: get_one(&object, "anchor")?,
            counted_in_period: object.getattr("counted_in_period")?.is_truthy()?,
        }))
    }
}

impl<'py> IntoPyObject<'py> for Range {
    type Target = PyAny;
    type Output = Bound<'py, PyAny>;
    type Error = PyErr;

    fn into_pyobject(self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        let r = self.0;
        range_class(py)?.call1((
            r.start.map(Day),
            r.end.map(Day),
            r.grain.to_python(py)?,
            r.basis.to_python(py)?,
            r.modifier.map(|m| m.to_python(py)).transpose()?,
            r.anchor.to_python(py)?,
            r.counted_in_period,
        ))
    }
}

/// Where a place in the core's bytes is in Python's characters. Fastest for places in order.
pub fn in_characters(text: &str) -> impl FnMut(usize) -> usize + '_ {
    let (mut bytes, mut characters) = (0, 0);
    let plain = text.is_ascii();
    move |at| {
        if plain {
            return at;
        }
        if at < bytes {
            (bytes, characters) = (0, 0);
        }
        characters += text[bytes..at].chars().count();
        bytes = at;
        characters
    }
}

/// The matches of a text, as `DateMatch`es.
pub fn matches<'py>(
    py: Python<'py>,
    text: &str,
    found: Vec<dw::DateMatch>,
) -> PyResult<Vec<Bound<'py, PyAny>>> {
    let mut place = in_characters(text);
    let one = |m: dw::DateMatch| {
        match_class(py)?.call1((
            Range(m.range),
            m.text,
            (place(m.span.0), place(m.span.1)),
            m.confidence,
            m.group,
            m.joined_by.map(dw::JoinedBy::name),
            m.endpoints.map(|(a, b)| (Range(a), Range(b))),
        ))
    };
    found.into_iter().map(one).collect()
}

/// What was not read in a text, as `Diagnostic`s.
pub fn diagnostics<'py>(
    py: Python<'py>,
    text: &str,
    notes: Vec<dw::Diagnostic>,
) -> PyResult<Vec<Bound<'py, PyAny>>> {
    let mut place = in_characters(text);
    let one = |d: dw::Diagnostic| {
        let span = (place(d.span.0), place(d.span.1));
        diagnostic_class(py)?.call1((d.text, span, d.rule, d.reason))
    };
    notes.into_iter().map(one).collect()
}

/// A `FiscalCalendar`.
pub struct Fiscal(pub dw::FiscalCalendar);

impl<'py> FromPyObject<'_, 'py> for Fiscal {
    type Error = PyErr;

    fn extract(object: Borrowed<'_, 'py, PyAny>) -> PyResult<Fiscal> {
        let start: Whole = get(&object, "start_month")?;
        let label = get_one(&object, "label_by")?;
        dw::FiscalCalendar::new(start.0, label).map(Fiscal).map_err(|e| raise(object.py(), e))
    }
}

/// Weekdays, Monday being 0.
pub fn weekdays(days: &Bound<'_, PyAny>) -> PyResult<Vec<i64>> {
    days.try_iter()?.map(|day| Ok(day?.extract::<Whole>()?.0)).collect()
}

pub fn holidays(days: &Bound<'_, PyAny>) -> PyResult<BTreeSet<dw::Date>> {
    days.try_iter()?.map(|day| Ok(day?.extract::<Day>()?.0)).collect()
}

/// A `WranglerConfig`.
pub struct Settings(pub dw::Config);

impl<'py> FromPyObject<'_, 'py> for Settings {
    type Error = PyErr;

    fn extract(object: Borrowed<'_, 'py, PyAny>) -> PyResult<Settings> {
        let strictness: String = object.getattr("strictness")?.extract()?;
        Ok(Settings(dw::Config {
            fiscal: get::<Fiscal>(&object, "fiscal")?.0,
            bare_period_basis: get_one(&object, "bare_period_basis")?,
            of_year_basis: maybe(&object, "of_year_basis")?,
            year_basis: maybe(&object, "year_basis")?,
            anchor: get_one(&object, "anchor")?,
            date_order: get_one(&object, "date_order")?,
            month_number: get_one(&object, "month_number")?,
            two_digit_pivot: get::<Whole>(&object, "two_digit_pivot")?.0,
            week_starts_on: get::<Whole>(&object, "week_starts_on")?.0,
            week_numbering: get_one(&object, "week_numbering")?,
            weekend: weekdays(&object.getattr("weekend")?)?,
            holidays: holidays(&object.getattr("holidays")?)?,
            strictness: strictness_of(&strictness)?,
        }))
    }
}

pub fn strictness_of(name: &str) -> PyResult<dw::Strictness> {
    dw::Strictness::from_name(name).ok_or_else(|| {
        PyValueError::new_err(format!(
            "WranglerConfig.strictness must be strict/balanced/greedy, got '{name}'"
        ))
    })
}

/// A `SqlDialect`.
pub struct Dialect(pub dw::SqlDialect);

/// The fields of a `SqlDialect`, in order.
pub type DialectFields<'a> = (&'a str, &'a str, &'static str, &'static str, &'static str);

impl<'py> FromPyObject<'_, 'py> for Dialect {
    type Error = PyErr;

    fn extract(object: Borrowed<'_, 'py, PyAny>) -> PyResult<Dialect> {
        let text = |name: &str| get::<Text>(&object, name).map(|text| text.0);
        let one = |name: &str, all: &str| -> PyResult<String> {
            let shown = object.getattr(name)?.repr()?;
            Ok(format!("SqlDialect.{name} must be {all}, got {shown}"))
        };
        let wrong = |name: &str, all: &str| match one(name, all) {
            Ok(message) => PyValueError::new_err(message),
            Err(error) => error,
        };
        let literal = dw::Literal::from_name(&text("literal")?);
        let folds = dw::Folds::from_name(&text("folds")?);
        let quoting = dw::Quoting::from_name(&text("quoting")?);
        dw::SqlDialect::new(
            text("quote_open")?,
            text("quote_close")?,
            literal.ok_or_else(|| wrong("literal", "plain/date/cast"))?,
            folds.ok_or_else(|| wrong("folds", "upper/lower/none"))?,
            quoting.ok_or_else(|| wrong("quoting", "always/needed"))?,
        )
        .map(Dialect)
        .map_err(|e| raise(object.py(), e))
    }
}
