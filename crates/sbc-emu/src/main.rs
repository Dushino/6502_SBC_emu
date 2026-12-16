//! `sbc-emu`: emulator of a 6502 single-board computer.

mod cli;
mod controls;
mod layout;
mod main_window;
mod messages_panel;
mod platform;
mod session;
mod status;
mod ui_test;

use std::io::Write;
use std::process::ExitCode;

use cli::Action;
use sbc_core::config::DiskFiles;
use sbc_host::HostSerialPorts;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match cli::parse(&args) {
        Action::Exit(outcome) => finish(outcome),
        Action::Check(options) => finish(cli::check(&options, &DiskFiles, &HostSerialPorts)),
        Action::Run(options) => finish(main_window::run(&options)),
        Action::UiTest(options) => match ui_test::run(options) {
            Ok(()) => exit_code(cli::EXIT_OK),
            Err(error) => {
                eprintln!("error: user interface test failed: {error}");
                exit_code(cli::EXIT_FAILURE)
            }
        },
    }
}

/// Prints the outcome and returns its exit code.
fn finish(outcome: cli::Outcome) -> ExitCode {
    // Printing can only fail when the output is closed; there is nothing
    // useful to do about it, so such errors are ignored.
    let _ = std::io::stdout().write_all(outcome.stdout.as_bytes());
    let _ = std::io::stderr().write_all(outcome.stderr.as_bytes());
    exit_code(outcome.exit_code)
}

/// Converts an exit code to the process exit code.
fn exit_code(code: i32) -> ExitCode {
    ExitCode::from(u8::try_from(code).unwrap_or(1))
}
