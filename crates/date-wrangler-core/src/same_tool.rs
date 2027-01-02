//! Every call of the tool, and every command, gives what it gives in Python. Not in CI: the answers
//! come from a script.

use serde_json::Value;

use crate::cli;
use crate::config::{Config, Strictness};
use crate::date::Date;
use crate::same_parse::whole_config;
use crate::tool::{call, definition, output_schema, Host, NoZone};

/// Where two answers first differ, or nothing.
fn differs(got: &Value, want: &Value, at: &str) -> Option<String> {
    match (got, want) {
        (Value::Object(a), Value::Object(b)) => {
            let (names, wanted): (Vec<_>, Vec<_>) = (a.keys().collect(), b.keys().collect());
            if names != wanted {
                return Some(format!("{at}: keys {names:?}, not {wanted:?}"));
            }
            a.iter().find_map(|(key, value)| differs(value, &b[key], &format!("{at}.{key}")))
        }
        (Value::Array(a), Value::Array(b)) if a.len() == b.len() => {
            let mut pairs = a.iter().zip(b).enumerate();
            pairs.find_map(|(i, (a, b))| differs(a, b, &format!("{at}[{i}]")))
        }
        _ if got == want => None,
        _ => Some(format!("{at}: {got}\n     not {want}")),
    }
}

#[test]
fn every_call_and_command_is_the_one_of_the_python_code() {
    let Ok(path) = std::env::var("DW_CALLS") else { return };
    let all: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let list = |key: &str| all[key].as_array().unwrap();
    let configs: Vec<Config> = list("configs").iter().map(whole_config).collect();
    let now = list("now");
    let clock = |zone: Option<&str>| {
        let found = now.iter().find(|pair| pair[0].as_str() == zone);
        found
            .map(|pair| pair[1].as_str().unwrap().parse::<Date>().unwrap())
            .ok_or(NoZone::default())
    };
    let mut wrong = vec![];
    wrong.extend(differs(&definition(), &all["definition"], "definition"));
    wrong.extend(differs(&output_schema(), &all["output_schema"], "output"));
    let start = std::time::Instant::now();
    for row in list("calls") {
        let how = &row[1];
        let assumed = how["assumed"].as_array().into_iter().flatten();
        let assumed: Vec<&str> = assumed.map(|name| name.as_str().unwrap()).collect();
        let host = Host {
            config: how["config"].as_u64().map(|at| &configs[at as usize]),
            assumed: &assumed,
            strictness: how["strictness"].as_str().and_then(Strictness::from_name),
            min_confidence: how["min_confidence"].as_f64().unwrap(),
            comparisons: how["comparisons"] == true,
            ..Host::new(&clock)
        };
        let got = match call(&row[0], &host) {
            Ok(mut answer) => {
                answer.as_object_mut().unwrap().shift_remove("version");
                answer
            }
            Err(error) => error.message().into(),
        };
        if let Some(what) = differs(&got, &row[2], "") {
            wrong.push(format!("{} {how}\n  {what}", row[0]));
        }
    }
    println!(
        "{} calls in {:?} each",
        list("calls").len(),
        start.elapsed() / list("calls").len() as u32
    );
    for row in list("lines") {
        let line: Vec<String> =
            row[0].as_array().unwrap().iter().map(|word| word.as_str().unwrap().into()).collect();
        let done = cli::run(&line, &clock);
        // What is said of a wrong option is not in Python's words.
        let refused = done.code == 2 && row[3] == 2 && row[2] == "";
        let version = format!("\"version\": \"{}\"", env!("CARGO_PKG_VERSION"));
        let out = done.out.replace(&version, "\"version\": \"2.8.0\"");
        if !refused
            && (Some(&*out), Some(&*done.err), done.code)
                != (row[1].as_str(), row[2].as_str(), row[3].as_u64().unwrap() as u8)
        {
            wrong.push(format!(
                "{line:?}\n--py {}\n{}{}--rs {}\n{out}{}",
                row[3],
                row[1].as_str().unwrap(),
                row[2].as_str().unwrap(),
                done.code,
                done.err
            ));
        }
    }
    println!(
        "{} calls and {} commands, {} differ",
        list("calls").len(),
        list("lines").len(),
        wrong.len()
    );
    wrong.iter().take(12).for_each(|one| println!("{one}\n"));
    assert!(wrong.is_empty());
}
