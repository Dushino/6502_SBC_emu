//! Command-line handling of the `sbc-emu` program.
//!
//! The logic is a pure function from the arguments to an [`Outcome`], so it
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
",
        version = sbc_core::VERSION
    )
}

/// Handles the command-line arguments (without the program name).
pub fn run(args: &[String]) -> Outcome {
    match args.first().map(String::as_str) {
        None => Outcome::error(
            EXIT_USAGE,
            format!("error: missing configuration file\n\n{}", usage_text()),
        ),
        Some("-h" | "--help") => Outcome::ok(usage_text()),
        Some("-V" | "--version") => Outcome::ok(version_text()),
        Some(_) => Outcome::error(
            EXIT_FAILURE,
            "error: running a configuration is not implemented yet\n".to_string(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn version_prints_name_and_version() {
        for flag in ["-V", "--version"] {
            let outcome = run(&args(&[flag]));
            assert_eq!(outcome.exit_code, EXIT_OK);
            assert_eq!(outcome.stdout, format!("sbc-emu {}\n", sbc_core::VERSION));
            assert!(outcome.stderr.is_empty());
        }
    }

    #[test]
    fn help_prints_usage() {
        for flag in ["-h", "--help"] {
            let outcome = run(&args(&[flag]));
            assert_eq!(outcome.exit_code, EXIT_OK);
            assert!(outcome.stdout.contains("Usage: sbc-emu <config-file>"));
            assert!(outcome.stdout.contains("--load <file.com>:<bank>"));
            assert!(outcome.stdout.contains("--labels <file.lbl>"));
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
        let outcome = run(&args(&["machine.cfg"]));
        assert_eq!(outcome.exit_code, EXIT_FAILURE);
        assert!(outcome.stderr.contains("not implemented yet"));
    }
}
