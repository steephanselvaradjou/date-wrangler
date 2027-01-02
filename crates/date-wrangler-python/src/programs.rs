//! The tool for AI agents, the MCP server and the command line, with Python's clock.

use std::cell::RefCell;

use date_wrangler as dw;
use dw::tool::{Host, NoZone};
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::PyString;
use serde_json::{json, Value};

use crate::convert::{raise, strictness_of, Day, Settings, Text};

/// The day it is by `clock`, a function of the name of a time zone or None. It gives the day, the
/// name that was meant, or None if there is no such zone.
struct Clock<'a, 'py> {
    clock: &'a Bound<'py, PyAny>,
    /// An error of the function itself, which the core knows nothing of.
    failed: RefCell<Option<PyErr>>,
}

impl<'a, 'py> Clock<'a, 'py> {
    fn new(clock: &'a Bound<'py, PyAny>) -> Clock<'a, 'py> {
        Clock { clock, failed: RefCell::new(None) }
    }

    fn today(&self, zone: Option<&str>) -> Result<dw::Date, NoZone> {
        let ask = || -> PyResult<Result<dw::Date, NoZone>> {
            let answer = self.clock.call1((zone,))?;
            if answer.is_none() {
                return Ok(Err(NoZone::default()));
            }
            if answer.is_instance_of::<PyString>() {
                return Ok(Err(NoZone { near: Some(answer.extract()?) }));
            }
            Ok(Ok(answer.extract::<Day>()?.0))
        };
        ask().unwrap_or_else(|error| {
            *self.failed.borrow_mut() = Some(error);
            Err(NoZone::default())
        })
    }

    /// `done`, unless the clock failed on the way.
    fn unless_failed<T>(self, done: T) -> PyResult<T> {
        self.failed.into_inner().map_or(Ok(done), Err)
    }
}

/// The schemas of what the tool takes and answers, as JSON.
#[pyfunction]
pub fn tool_schemas() -> (String, String) {
    (dw::tool::input_schema().to_string(), dw::tool::output_schema().to_string())
}

/// The answer as JSON.
#[pyfunction]
#[allow(clippy::too_many_arguments)]
pub fn tool_call(
    py: Python<'_>,
    arguments: Text,
    clock: &Bound<'_, PyAny>,
    config: Option<Settings>,
    assumed: Vec<String>,
    strictness: Option<String>,
    min_confidence: f64,
    comparisons: bool,
) -> PyResult<String> {
    let arguments: Value =
        serde_json::from_str(&arguments.0).map_err(|e| PyValueError::new_err(e.to_string()))?;
    let clock = Clock::new(clock);
    let ask = |zone: Option<&str>| clock.today(zone);
    let assumed: Vec<&str> = assumed.iter().map(String::as_str).collect();
    let host = Host {
        config: config.as_ref().map(|settings| &settings.0),
        assumed: &assumed,
        strictness: strictness.as_deref().map(strictness_of).transpose()?,
        min_confidence,
        comparisons,
        ..Host::new(&ask)
    };
    let answer = dw::tool::call(&arguments, &host);
    clock.unless_failed(answer)?.map(|answer| answer.to_string()).map_err(|e| raise(py, e))
}

/// What the command line prints, on which of its two ways out, and its exit code.
#[pyfunction]
pub fn command_line(
    arguments: Vec<Text>,
    clock: &Bound<'_, PyAny>,
) -> PyResult<(String, String, u8)> {
    let arguments: Vec<String> = arguments.into_iter().map(|a| a.0).collect();
    let clock = Clock::new(clock);
    let done = dw::cli::run(&arguments, &|zone| clock.today(zone));
    clock.unless_failed((done.out, done.err, done.code))
}

/// Serve an MCP client: `input` and `output` are files of bytes, such as `sys.stdin.buffer`.
#[pyfunction]
pub fn mcp_serve(
    input: &Bound<'_, PyAny>,
    output: &Bound<'_, PyAny>,
    clock: &Bound<'_, PyAny>,
) -> PyResult<()> {
    let clock = Clock::new(clock);
    let ask = |zone: Option<&str>| clock.today(zone);
    let mut server = dw::mcp::Server::new(Host::new(&ask));
    loop {
        // Python reads, so that Ctrl+C ends it.
        let line: Vec<u8> = input.call_method0("readline")?.extract()?;
        if line.is_empty() {
            return Ok(());
        }
        if let Some(answer) = server.answer(&String::from_utf8_lossy(&line)) {
            output.call_method1("write", ((answer + "\n").as_bytes(),))?;
            output.call_method0("flush")?;
        }
        if let Some(error) = clock.failed.borrow_mut().take() {
            return Err(error);
        }
    }
}

/// The result of one request that needs no other before it, as JSON.
#[pyfunction]
pub fn mcp_answer(method: &str) -> Option<String> {
    let none = |_: Option<&str>| Err(NoZone::default());
    let meta = json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientCapabilities": {},
    });
    let request = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": {"_meta": meta}});
    let answer = dw::mcp::Server::new(Host::new(&none)).answer(&request.to_string())?;
    let answer: Value = serde_json::from_str(&answer).ok()?;
    answer.get("result").map(Value::to_string)
}
