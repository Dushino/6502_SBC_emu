//! `sbc-emu`: emulator of a 6502 single-board computer.

mod acia_window;
mod analyzer_settings;
mod analyzer_view;
mod analyzer_window;
mod cia_window;
mod cli;
mod config_form;
mod config_window;
mod controls;
mod debug_setup;
mod device_fields;
mod device_form;
mod disassembly_panel;
mod display7_window;
mod file_browser;
mod file_chooser;
mod font_window;
mod fonts;
mod generator_window;
mod keypad_window;
mod label_field;
mod layout;
mod load_dialog;
mod machine_dialog;
mod machine_files;
mod main_window;
mod mbank_window;
mod memory_panel;
mod messages_panel;
mod panel;
mod peripherals;
mod pia_window;
mod pin_watch;
mod platform;
mod points_panel;
mod port_view;
mod port_window;
mod registers_panel;
mod riot_window;
mod session;
mod setup_dialog;
mod source_files;
mod source_panel;
mod stack_panel;
mod status;
mod stim_table;
mod syntax;
#[cfg(test)]
mod test_support;
mod theme;
mod trace_panel;
mod ui_test;
mod vga_window;
mod via_window;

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
