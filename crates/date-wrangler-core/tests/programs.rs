//! The two programs, and the tool that both have.
#![cfg(feature = "cli")]

use std::io::Write;
use std::process::{Command, Stdio};

use date_wrangler::{tool, DateMatch};
use serde_json::{json, Value};

fn run(program: &str, arguments: &[&str], input: &str) -> (String, String, i32) {
    let mut child = Command::new(program)
        .args(arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    let done = child.wait_with_output().unwrap();
    let text = |bytes: Vec<u8>| String::from_utf8(bytes).unwrap();
    (text(done.stdout), text(done.stderr), done.status.code().unwrap())
}

const CLI: &str = env!("CARGO_BIN_EXE_date-wrangler");
const MCP: &str = env!("CARGO_BIN_EXE_date-wrangler-mcp");

#[test]
fn the_command_says_what_a_phrase_means() {
    let (out, _, code) = run(CLI, &["--today", "2026-10-08", "q1", "fy25"], "");
    assert!(out.contains("April 2024 to June 2024"), "{out}");
    assert_eq!(code, 0);
    let (out, _, _) = run(CLI, &["--json", "é Q1 FY25"], "");
    let answer: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(answer["matches"][0]["first_day"], "2024-04-01");
    assert_eq!(run(CLI, &["nothing"], "").2, 1);
    let (_, error, code) = run(CLI, &["--fiscal-start", "13", "Q1"], "");
    assert!(error.contains("must be a month number") && code == 2, "{error}");
}

#[test]
fn the_server_answers_a_client() {
    let open = json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
        "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t", "version": "1"}}});
    let opened = json!({"jsonrpc": "2.0", "method": "notifications/initialized"});
    let call = json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {
        "name": "resolve_dates", "arguments": {"text": "Q1 FY25", "today": "2026-10-08"}}});
    let (out, _, code) = run(MCP, &[], &format!("{open}\n{opened}\n{call}\n"));
    let answers: Vec<Value> = out.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    assert_eq!(answers.len(), 2, "{out}");
    assert_eq!(answers[1]["result"]["structuredContent"]["matches"][0]["first_day"], "2024-04-01");
    assert_eq!(code, 0);
}

#[test]
fn a_program_can_have_the_tool_itself() {
    let host = tool::Host::new(&date_wrangler::today);
    let answer = tool::call(&json!({"text": "é 3/4/24", "today": "2026-10-08"}), &host).unwrap();
    assert_eq!(answer["matches"][0]["span"], json!([2, 8]));
    assert_eq!(answer["assumptions"][0]["setting"], "date_order");
    let bytes = tool::Host { unit: tool::Unit::Bytes, ..host };
    let answer = tool::call(&json!({"text": "é 3/4/24", "today": "2026-10-08"}), &bytes).unwrap();
    assert_eq!(answer["matches"][0]["span"], json!([3, 9]));
    assert!(tool::call(&json!({"text": 5}), &host).unwrap_err().message().contains("text"));
    assert_eq!(tool::definition()["name"], "resolve_dates");

    let today = "2026-10-08".parse().unwrap();
    let found =
        date_wrangler::parse("from Q1 FY25 to Q2 FY25", today, &date_wrangler::Config::default());
    assert_eq!(DateMatch::from_json(&found[0].to_json()).unwrap(), found[0]);
}
