//! The command line.

use std::io::Write;
use std::process::ExitCode;

fn main() -> ExitCode {
    let arguments: Vec<String> =
        std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    let done = date_wrangler::cli::main(&arguments);
    // A closed pipe, as with `| head`, is no fault of this program.
    let _ = std::io::stdout().write_all(done.out.as_bytes());
    let _ = std::io::stderr().write_all(done.err.as_bytes());
    ExitCode::from(done.code)
}
