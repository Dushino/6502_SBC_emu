//! Command-line handling of the `sbc-emu` program.
//!
//! The logic is a pure function from the arguments to an [`Action`], so it
//! can be tested without starting a process.

/// Exit code for success.
pub const EXIT_OK: i32 = 0;
/// Exit code for an error while running.
pub const EXIT_FAILURE: i32 = 1;
/// Exit code for wrong command-line arguments.
pub const EXIT_USAGE: i32 = 2;

/// Name of the program as shown to the user.
pub const PROGRAM_NAME: &str = "sbc-emu";

/// Result of handling the command line: what to print and how to exit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    /// Process exit code.
    pub exit_code: i32,
    /// Text for standard output.
    pub stdout: String,
    /// Text for standard error.
    pub stderr: String,
}

impl Outcome {
    fn ok(stdout: String) -> Self {
        Self {
            exit_code: EXIT_OK,
            stdout,
            stderr: String::new(),
        }
    }

    fn error(exit_code: i32, stderr: String) -> Self {
        Self {
            exit_code,
            stdout: String::new(),
            stderr,
        }
    }
}

/// Options of the user interface test window (`--ui-test`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct UiTestOptions {
    /// Close the window automatically after this many frames.
    pub max_frames: Option<u64>,
}

/// What the program does after the command line has been handled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Print the outcome and exit.
    Exit(Outcome),
    /// Open the user interface test window.
    UiTest(UiTestOptions),
}

/// Text printed by `--version`.
pub fn version_text() -> String {
    format!("{PROGRAM_NAME} {}\n", sbc_core::VERSION)
}

/// Text printed by `--help`.
pub fn usage_text() -> String {
    format!(
        "{PROGRAM_NAME} {version} - emulator of a 6502 single-board computer

Usage: {PROGRAM_NAME} <config-file> [--load <file.com>:<bank>]... [--labels <file.lbl>]...

Arguments:
  <config-file>               Machine configuration file

Options:
  --load <file.com>:<bank>    Load an Atari .com program into a RAM bank (repeatable)
  --labels <file.lbl>         Load debugger labels (repeatable)
  -h, --help                  Print this help
  -V, --version               Print the version

Diagnostics:
  --ui-test [--frames <n>]    Open a window that checks the graphics libraries;
                              with --frames, close it after n frames
",
        version = sbc_core::VERSION
    )
}

/// Handles the command-line arguments (without the program name).
pub fn parse(args: &[String]) -> Action {
    match args.first().map(String::as_str) {
        None => usage_error("missing configuration file"),
        Some("-h" | "--help") => Action::Exit(Outcome::ok(usage_text())),
        Some("-V" | "--version") => Action::Exit(Outcome::ok(version_text())),
        Some("--ui-test") => parse_ui_test(&args[1..]),
        Some(_) => Action::Exit(Outcome::error(
            EXIT_FAILURE,
            "error: running a configuration is not implemented yet\n".to_string(),
        )),
    }
}

/// Parses the arguments following `--ui-test`.
fn parse_ui_test(args: &[String]) -> Action {
    match args {
        [] => Action::UiTest(UiTestOptions::default()),
        [flag, value] if flag == "--frames" => match value.parse::<u64>() {
            Ok(frames) if frames > 0 => Action::UiTest(UiTestOptions {
                max_frames: Some(frames),
            }),
            _ => usage_error(&format!("invalid number of frames: {value}")),
        },
        [flag] if flag == "--frames" => usage_error("--frames needs a number"),
        [other, ..] => usage_error(&format!("unexpected argument: {other}")),
    }
}

/// A usage error: message, then the usage text, on standard error.
fn usage_error(message: &str) -> Action {
    Action::Exit(Outcome::error(
        EXIT_USAGE,
        format!("error: {message}\n\n{}", usage_text()),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    /// Parses arguments that must end the program and returns the outcome.
    fn run(list: &[&str]) -> Outcome {
        match parse(&args(list)) {
            Action::Exit(outcome) => outcome,
            other => panic!("expected an exit, got {other:?}"),
        }
    }

    #[test]
    fn version_prints_name_and_version() {
        for flag in ["-V", "--version"] {
            let outcome = run(&[flag]);
            assert_eq!(outcome.exit_code, EXIT_OK);
            assert_eq!(outcome.stdout, format!("sbc-emu {}\n", sbc_core::VERSION));
            assert!(outcome.stderr.is_empty());
        }
    }

    #[test]
    fn help_prints_usage() {
        for flag in ["-h", "--help"] {
            let outcome = run(&[flag]);
            assert_eq!(outcome.exit_code, EXIT_OK);
            assert!(outcome.stdout.contains("Usage: sbc-emu <config-file>"));
            assert!(outcome.stdout.contains("--load <file.com>:<bank>"));
            assert!(outcome.stdout.contains("--labels <file.lbl>"));
            assert!(outcome.stdout.contains("--ui-test [--frames <n>]"));
            assert!(outcome.stderr.is_empty());
        }
    }

    #[test]
    fn missing_config_is_a_usage_error() {
        let outcome = run(&[]);
        assert_eq!(outcome.exit_code, EXIT_USAGE);
        assert!(outcome.stdout.is_empty());
        assert!(
            outcome
                .stderr
                .starts_with("error: missing configuration file")
        );
        assert!(outcome.stderr.contains("Usage:"));
    }

    #[test]
    fn config_file_is_not_implemented_yet() {
        let outcome = run(&["machine.cfg"]);
        assert_eq!(outcome.exit_code, EXIT_FAILURE);
        assert!(outcome.stderr.contains("not implemented yet"));
    }

    #[test]
    fn ui_test_without_frames_runs_until_closed() {
        assert_eq!(
            parse(&args(&["--ui-test"])),
            Action::UiTest(UiTestOptions { max_frames: None })
        );
    }

    #[test]
    fn ui_test_with_frames_stops_after_them() {
        assert_eq!(
            parse(&args(&["--ui-test", "--frames", "5"])),
            Action::UiTest(UiTestOptions {
                max_frames: Some(5)
            })
        );
    }

    #[test]
    fn ui_test_rejects_wrong_frames() {
        for list in [
            &["--ui-test", "--frames"][..],
            &["--ui-test", "--frames", "0"][..],
            &["--ui-test", "--frames", "many"][..],
            &["--ui-test", "--other"][..],
        ] {
            let outcome = run(list);
            assert_eq!(outcome.exit_code, EXIT_USAGE, "arguments {list:?}");
            assert!(outcome.stderr.starts_with("error: "), "arguments {list:?}");
        }
    }
}
