//! The tool for AI agents, served over MCP.

use std::io;
use std::process::ExitCode;

fn main() -> ExitCode {
    match date_wrangler::mcp::main() {
        // The client has gone, which is how it ends.
        Err(why) if why.kind() != io::ErrorKind::BrokenPipe => {
            eprintln!("error: {why}");
            ExitCode::FAILURE
        }
        _ => ExitCode::SUCCESS,
    }
}
