//! The tool as an MCP server, for the applications that take their tools over that protocol.
//!
//! One JSON message a line comes in and at most one goes out. A client of the versions up to
//! 2025-11-25 opens with `initialize`; one of 2026-07-28 names its version in every request, and
//! each is answered by itself. Both are served, side by side if need be.
//!
//! <https://modelcontextprotocol.io/specification>

use std::io::{self, BufRead, Write};
use std::panic::{catch_unwind, AssertUnwindSafe};

use serde_json::{json, Map, Value};

use crate::error::ErrorKind;
use crate::text::quoted;
use crate::tool::{self, Host};

/// The versions that open with `initialize`, oldest first.
const HANDSHAKE: [&str; 4] = ["2024-11-05", "2025-03-26", "2025-06-18", "2025-11-25"];
/// The last version with which several messages can come as one array.
const LAST_WITH_BATCHES: &str = "2025-03-26";
/// The versions that every request names.
const STATELESS: [&str; 1] = ["2026-07-28"];

const VERSION: &str = "io.modelcontextprotocol/protocolVersion";
const CAPABILITIES: &str = "io.modelcontextprotocol/clientCapabilities";
const SERVER: &str = "io.modelcontextprotocol/serverInfo";

const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;
const UNSUPPORTED_VERSION: i64 = -32022;

const INSTRUCTIONS: &str = "One tool, resolve_dates: call it to turn dates written in words into \
     exact first and last days instead of working them out. Pass today and the organisation's \
     fiscal year, weekend and holidays when they are known, and tell the user about any \
     assumptions it reports.";

/// A request that cannot be served, as JSON-RPC tells of it.
struct Refusal {
    code: i64,
    message: String,
    data: Option<Value>,
}

impl Refusal {
    fn new(code: i64, message: impl Into<String>) -> Refusal {
        Refusal { code, message: message.into(), data: None }
    }

    fn params(why: &str) -> Refusal {
        Refusal {
            data: Some(why.into()),
            ..Refusal::new(INVALID_PARAMS, "Invalid request parameters")
        }
    }

    fn method(method: &str) -> Refusal {
        Refusal { data: Some(method.into()), ..Refusal::new(METHOD_NOT_FOUND, "Method not found") }
    }
}

type Answer = Result<Value, Refusal>;

/// One client's conversation.
pub struct Server<'a> {
    host: Host<'a>,
    /// The version agreed on by `initialize`.
    opened: Option<&'static str>,
}

impl<'a> Server<'a> {
    pub fn new(host: Host<'a>) -> Server<'a> {
        Server { host, opened: None }
    }

    /// The version that `initialize` agreed on.
    pub fn opened(&self) -> Option<&'static str> {
        self.opened
    }

    /// Carry on with a client that has opened with this version. An unknown one is none.
    pub fn resume(self, version: &str) -> Server<'a> {
        Server { opened: HANDSHAKE.into_iter().find(|known| *known == version), ..self }
    }

    /// The answer to one message, without the end of the line; none is due to a notification.
    pub fn answer(&mut self, message: &str) -> Option<String> {
        if message.trim().is_empty() {
            return None;
        }
        let answer = match serde_json::from_str(message) {
            Ok(Value::Array(messages)) if self.takes_batches() && !messages.is_empty() => {
                let answers: Vec<Value> = messages.iter().filter_map(|m| self.one(m)).collect();
                (!answers.is_empty()).then_some(Value::Array(answers))
            }
            Ok(message) => self.one(&message),
            Err(why) => Some(refused(
                &Value::Null,
                Refusal::new(PARSE_ERROR, format!("Parse error: {why}")),
            )),
        };
        answer.map(|answer| answer.to_string())
    }

    fn takes_batches(&self) -> bool {
        self.opened.is_some_and(|version| version <= LAST_WITH_BATCHES)
    }

    fn one(&mut self, message: &Value) -> Option<Value> {
        // The server asks nothing, so an answer is to no question of its own.
        if message.get("result").is_some() || message.get("error").is_some() {
            return None;
        }
        let id = message.get("id");
        let known = id.filter(|id| id.is_string() || id.is_i64() || id.is_u64());
        let method = message.get("method").and_then(Value::as_str);
        let (Some(method), true) = (method, message["jsonrpc"] == "2.0" && id == known) else {
            let refusal = Refusal::new(INVALID_REQUEST, "Invalid request");
            return Some(refused(known.unwrap_or(&Value::Null), refusal));
        };
        let id = known?;
        Some(match self.serve(method, message.get("params")) {
            Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
            Err(refusal) => refused(id, refusal),
        })
    }

    fn serve(&mut self, method: &str, params: Option<&Value>) -> Answer {
        let none = Map::new();
        let params = match params {
            None => &none,
            Some(Value::Object(params)) => params,
            Some(_) => return Err(Refusal::params("params must be an object")),
        };
        let meta = params.get("_meta").filter(|meta| meta.get(VERSION).is_some());
        match (method, meta) {
            // Whatever else it says: there is no such request in the versions without a handshake.
            ("initialize", _) => self.initialize(params),
            (_, Some(meta)) => self.stateless(method, params, meta),
            ("server/discover", None) => Err(Refusal::params(&format!("_meta has no {VERSION}"))),
            ("ping", None) => Ok(json!({})),
            ("tools/list" | "tools/call", None) if self.opened.is_none() => Err(Refusal::params(
                &format!("send initialize first, or name the version in _meta as {VERSION}"),
            )),
            ("tools/list", None) => Ok(json!({"tools": [listed()]})),
            ("tools/call", None) => self.call(params),
            _ => Err(Refusal::method(method)),
        }
    }

    fn initialize(&mut self, params: &Map<String, Value>) -> Answer {
        let Some(asked) = params.get("protocolVersion").and_then(Value::as_str) else {
            return Err(Refusal::params("protocolVersion must be a string"));
        };
        let last = HANDSHAKE[HANDSHAKE.len() - 1];
        let agreed = HANDSHAKE.into_iter().find(|version| *version == asked).unwrap_or(last);
        self.opened = Some(agreed);
        Ok(json!({
            "protocolVersion": agreed,
            "capabilities": capabilities(),
            "serverInfo": server_info(),
            "instructions": INSTRUCTIONS,
        }))
    }

    /// A request that says all there is to know about its client.
    fn stateless(&self, method: &str, params: &Map<String, Value>, meta: &Value) -> Answer {
        let Some(asked) = meta[VERSION].as_str() else {
            return Err(Refusal::params(&format!("{VERSION} must be a string")));
        };
        if !STATELESS.contains(&asked) {
            return Err(Refusal {
                data: Some(json!({"supported": STATELESS, "requested": asked})),
                ..Refusal::new(UNSUPPORTED_VERSION, "Unsupported protocol version")
            });
        }
        if !meta.get(CAPABILITIES).is_some_and(Value::is_object) {
            return Err(Refusal::params(&format!("_meta must have {CAPABILITIES}, an object")));
        }
        let mut result = match method {
            "server/discover" => json!({
                "supportedVersions": STATELESS,
                "capabilities": capabilities(),
                "instructions": INSTRUCTIONS,
            }),
            "tools/list" => json!({"tools": [listed()]}),
            "tools/call" => self.call(params)?,
            _ => return Err(Refusal::method(method)),
        };
        if method != "tools/call" {
            // Not to be kept: an update of the library can change it.
            result["ttlMs"] = 0.into();
            result["cacheScope"] = "private".into();
        }
        result["resultType"] = "complete".into();
        result["_meta"] = json!({SERVER: server_info()});
        Ok(result)
    }

    fn call(&self, params: &Map<String, Value>) -> Answer {
        let Some(name) = params.get("name").and_then(Value::as_str) else {
            return Err(Refusal::params("name must be a string"));
        };
        let arguments = match params.get("arguments") {
            None | Some(Value::Null) => &json!({}),
            Some(arguments @ Value::Object(_)) => arguments,
            Some(_) => return Err(Refusal::params("arguments must be an object")),
        };
        if name != tool::NAME {
            // An error of the protocol, as MCP asks for a tool that is not there: no model can put
            // that right by trying again.
            let (name, own) = (quoted(name), quoted(tool::NAME));
            let message = format!("unknown tool {name}; this server has one, {own}");
            return Err(Refusal::new(INVALID_PARAMS, message));
        }
        // Whatever goes wrong from here is a result, as MCP asks, so that the model can read it and
        // correct the call, or say what happened. The server carries on.
        let failed = |why: &str| format!("date-wrangler failed on this input: {why}");
        let done = catch_unwind(AssertUnwindSafe(|| tool::call(arguments, &self.host)));
        let (text, answer) = match done {
            // Twice, as MCP asks: for clients that read the data, and for those that show text.
            Ok(Ok(answer)) => (answer.to_string(), Some(answer)),
            Ok(Err(why)) if why.kind() == ErrorKind::Argument => (why.to_string(), None),
            Ok(Err(why)) => (failed(&why.to_string()), None),
            Err(_) => (failed("a fault in the library"), None),
        };
        let mut result =
            json!({"content": [{"type": "text", "text": text}], "isError": answer.is_none()});
        if let Some(answer) = answer {
            result["structuredContent"] = answer;
        }
        Ok(result)
    }
}

/// Serve one client until it closes `input`.
pub fn serve(host: Host, mut input: impl BufRead, mut output: impl Write) -> io::Result<()> {
    let mut server = Server::new(host);
    let mut line = Vec::new();
    while input.read_until(b'\n', &mut line)? > 0 {
        if let Some(answer) = server.answer(&String::from_utf8_lossy(&line)) {
            output.write_all((answer + "\n").as_bytes())?;
            output.flush()?;
        }
        line.clear();
    }
    Ok(())
}

/// The program: serves whoever started it, with the clock of the machine.
#[cfg(feature = "cli")]
pub fn main() -> io::Result<()> {
    serve(Host::new(&crate::clock::today), io::stdin().lock(), io::stdout().lock())
}

fn refused(id: &Value, refusal: Refusal) -> Value {
    let mut error = json!({"code": refusal.code, "message": refusal.message});
    if let Some(data) = refusal.data {
        error["data"] = data;
    }
    json!({"jsonrpc": "2.0", "id": id, "error": error})
}

fn capabilities() -> Value {
    json!({"tools": {"listChanged": false}})
}

fn server_info() -> Value {
    json!({
        "name": "date-wrangler",
        "title": "date-wrangler",
        "version": env!("CARGO_PKG_VERSION"),
        "description": "Resolves dates written in words to exact ranges.",
    })
}

fn listed() -> Value {
    json!({
        "name": tool::NAME,
        "title": "Resolve dates",
        "description": tool::DESCRIPTION,
        "inputSchema": tool::input_schema(),
        "outputSchema": tool::output_schema(),
        // It reads text and computes; nothing outside the call changes.
        "annotations": {
            "readOnlyHint": true,
            "destructiveHint": false,
            "idempotentHint": true,
            "openWorldHint": false,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::date::Date;
    use crate::tool::NoZone;

    const OPEN: &str = r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"x","version":"1"}}}"#;

    fn clock(_: Option<&str>) -> Result<Date, NoZone> {
        Ok("2026-11-16".parse().unwrap())
    }

    fn server() -> Server<'static> {
        Server::new(Host::new(&clock))
    }

    fn say(server: &mut Server, message: &str) -> Value {
        let answer = server.answer(message).expect("an answer");
        assert!(!answer.contains('\n'));
        serde_json::from_str(&answer).unwrap()
    }

    fn ask(server: &mut Server, method: &str, params: Value) -> Value {
        let request = json!({"jsonrpc": "2.0", "id": "a", "method": method, "params": params});
        let answer = say(server, &request.to_string());
        assert_eq!(answer["id"], "a");
        answer
    }

    fn with_version(version: &str, mut params: Value) -> Value {
        params["_meta"] = json!({VERSION: version, CAPABILITIES: {}});
        params
    }

    #[test]
    fn a_client_that_opens_with_initialize_is_served() {
        let mut server = server();
        let refused = ask(&mut server, "tools/list", json!({}));
        assert_eq!(refused["error"]["code"], INVALID_PARAMS);
        assert_eq!(ask(&mut server, "ping", json!({}))["result"], json!({}));
        assert_eq!(say(&mut server, OPEN)["result"]["protocolVersion"], "2025-06-18");
        let initialized = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
        assert_eq!(server.answer(initialized), None);
        let tools = ask(&mut server, "tools/list", json!({}));
        assert_eq!(tools["result"]["tools"][0]["name"], tool::NAME);
        assert!(tools["result"].get("ttlMs").is_none());

        let call = json!({"name": tool::NAME, "arguments": {"text": "Q1 2024 é"}});
        let result = &ask(&mut server, "tools/call", call)["result"];
        let answer = tool::call(&json!({"text": "Q1 2024 é"}), &Host::new(&clock)).unwrap();
        assert_eq!((&result["isError"], &result["structuredContent"]), (&json!(false), &answer));
        let text = result["content"][0]["text"].as_str().unwrap();
        assert_eq!(serde_json::from_str::<Value>(text).unwrap(), answer);
    }

    #[test]
    fn a_version_is_agreed_on() {
        for (asked, agreed) in [
            ("2024-11-05", "2024-11-05"),
            ("2025-11-25", "2025-11-25"),
            ("2026-07-28", "2025-11-25"),
            ("1999-01-01", "2025-11-25"),
        ] {
            let opened = say(&mut server(), &OPEN.replace("2025-06-18", asked));
            assert_eq!(opened["result"]["protocolVersion"], agreed);
        }
        let nothing = ask(&mut server(), "initialize", json!({}));
        assert_eq!(nothing["error"]["code"], INVALID_PARAMS);
    }

    #[test]
    fn a_request_that_names_its_version_needs_no_opening() {
        let mut server = server();
        let found = ask(&mut server, "server/discover", with_version(STATELESS[0], json!({})));
        assert_eq!(found["result"]["supportedVersions"], json!(STATELESS));
        for method in ["server/discover", "tools/list"] {
            let result = &ask(&mut server, method, with_version(STATELESS[0], json!({})))["result"];
            assert_eq!((&result["ttlMs"], &result["resultType"]), (&json!(0), &json!("complete")));
            assert_eq!(result["_meta"][SERVER]["name"], "date-wrangler");
        }
        let call = json!({"name": tool::NAME, "arguments": {"text": "Q1 2024"}});
        let result = &ask(&mut server, "tools/call", with_version(STATELESS[0], call))["result"];
        assert_eq!(result["structuredContent"]["matches"][0]["range"]["start"], "2024-01-01");
        assert_eq!(result["resultType"], "complete");
        assert!(result.get("ttlMs").is_none());

        // Told before anything else: another version can ask for other things.
        let other = ask(&mut server, "tools/list", json!({"_meta": {VERSION: "2025-11-25"}}));
        assert_eq!(other["error"]["code"], UNSUPPORTED_VERSION);
        let data = json!({"supported": STATELESS, "requested": "2025-11-25"});
        assert_eq!(other["error"]["data"], data);
        for meta in [json!({VERSION: STATELESS[0]}), json!({VERSION: 5, CAPABILITIES: {}})] {
            let wrong = ask(&mut server, "tools/list", json!({"_meta": meta}));
            assert_eq!(wrong["error"]["code"], INVALID_PARAMS);
        }
        let ping = ask(&mut server, "ping", with_version(STATELESS[0], json!({})));
        assert_eq!(ping["error"]["code"], METHOD_NOT_FOUND);
        // An older client is served all the same.
        assert_eq!(say(&mut server, OPEN)["result"]["protocolVersion"], "2025-06-18");
    }

    #[test]
    fn a_wrong_call_is_told_to_the_model_and_a_wrong_request_to_the_client() {
        let mut server = server();
        say(&mut server, OPEN);
        let missing = "text is required: the words that hold the dates";
        for (call, says) in [
            (json!({"name": tool::NAME}), missing),
            (json!({"name": tool::NAME, "arguments": null}), missing),
            (json!({"name": tool::NAME, "arguments": {"text": 5}}), "text must be a string"),
        ] {
            let result = &ask(&mut server, "tools/call", call)["result"];
            assert_eq!(result["isError"], true);
            assert!(result["content"][0]["text"].as_str().unwrap().starts_with(says), "{result}");
            assert!(result.get("structuredContent").is_none());
        }
        let nope = ask(&mut server, "tools/call", json!({"name": "nope"}));
        assert_eq!(nope["error"]["code"], INVALID_PARAMS);
        let says = "unknown tool 'nope'; this server has one, 'resolve_dates'";
        assert_eq!(nope["error"]["message"], says);
        for params in [json!({}), json!([]), json!({"name": tool::NAME, "arguments": [1]})] {
            let wrong = ask(&mut server, "tools/call", params);
            assert_eq!(wrong["error"]["code"], INVALID_PARAMS);
        }
        let unknown = ask(&mut server, "prompts/list", json!({}));
        assert_eq!(unknown["error"]["code"], METHOD_NOT_FOUND);
        assert_eq!(unknown["error"]["data"], "prompts/list");
    }

    #[test]
    fn a_fault_is_told_and_the_server_carries_on() {
        let broken = |_: Option<&str>| -> Result<Date, NoZone> { panic!("no clock") };
        let config = Config { week_starts_on: 9, ..Config::default() };
        for host in [Host::new(&broken), Host { config: Some(&config), ..Host::new(&clock) }] {
            let mut server = Server::new(host);
            say(&mut server, OPEN);
            let call = json!({"name": tool::NAME, "arguments": {"text": "last month"}});
            let result = &ask(&mut server, "tools/call", call)["result"];
            let text = result["content"][0]["text"].as_str().unwrap();
            assert!(text.starts_with("date-wrangler failed on this input: "), "{text}");
            assert_eq!(result["isError"], true);
            assert_eq!(ask(&mut server, "ping", json!({}))["result"], json!({}));
        }
    }

    #[test]
    fn what_is_no_message_is_told() {
        let mut server = server();
        for (message, code, id) in [
            ("{nope", PARSE_ERROR, json!(null)),
            ("[]", INVALID_REQUEST, json!(null)),
            ("5", INVALID_REQUEST, json!(null)),
            (r#"{"jsonrpc":"2.0","id":5}"#, INVALID_REQUEST, json!(5)),
            (r#"{"jsonrpc":"1.0","id":6,"method":"ping"}"#, INVALID_REQUEST, json!(6)),
            (r#"{"jsonrpc":"2.0","id":null,"method":"ping"}"#, INVALID_REQUEST, json!(null)),
            (r#"{"jsonrpc":"2.0","id":1.5,"method":"ping"}"#, INVALID_REQUEST, json!(null)),
        ] {
            let answer = say(&mut server, message);
            assert_eq!((&answer["error"]["code"], &answer["id"]), (&json!(code), &id), "{message}");
        }
        for message in [
            "",
            " \r\n",
            r#"{"jsonrpc":"2.0","method":"nope"}"#,
            r#"{"jsonrpc":"2.0","id":4,"result":{}}"#,
        ] {
            assert_eq!(server.answer(message), None, "{message}");
        }
    }

    #[test]
    fn several_messages_come_at_once_only_in_the_old_versions() {
        let ping = |id: i64| json!({"jsonrpc": "2.0", "id": id, "method": "ping"});
        let note = json!({"jsonrpc": "2.0", "method": "notifications/cancelled"});
        let batch = json!([ping(1), note, ping(2)]).to_string();
        let mut new = server();
        say(&mut new, OPEN);
        assert_eq!(say(&mut new, &batch)["error"]["code"], INVALID_REQUEST);
        let mut old = server();
        say(&mut old, &OPEN.replace("2025-06-18", "2025-03-26"));
        let answers = say(&mut old, &batch);
        assert_eq!((&answers[0]["id"], &answers[1]["id"]), (&json!(1), &json!(2)));
        assert_eq!(answers.as_array().unwrap().len(), 2);
        assert_eq!(old.answer(&json!([note]).to_string()), None);
    }

    #[test]
    fn lines_are_answered_until_the_input_ends() {
        let input =
            format!("{OPEN}\r\n\n\u{feff}\n{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}}");
        let mut output = Vec::new();
        serve(Host::new(&clock), input.as_bytes(), &mut output).unwrap();
        let output = String::from_utf8(output).unwrap();
        assert_eq!(output.lines().count(), 3, "{output}");
        assert!(output.ends_with("{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{}}\n"));
    }
}
