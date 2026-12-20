//! Entry point for the cross-platform AIDA-X Standalone Desktop binary (`TICKET-010`).

use std::process::ExitCode;

fn main() -> ExitCode {
    match aidadx_plugin::standalone::run_standalone_from_env() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("AIDA-X Standalone error: {err}");
            ExitCode::FAILURE
        }
    }
}
