//! `sbc-emu`: emulator of a 6502 single-board computer.

mod cli;

use std::io::Write;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let outcome = cli::run(&args);

    // Printing can only fail when the output is closed; there is nothing
    // useful to do about it, so such errors are ignored.
    let _ = std::io::stdout().write_all(outcome.stdout.as_bytes());
    let _ = std::io::stderr().write_all(outcome.stderr.as_bytes());

    ExitCode::from(u8::try_from(outcome.exit_code).unwrap_or(1))
}
