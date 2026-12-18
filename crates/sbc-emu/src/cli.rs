//! Command-line handling of the `sbc-emu` program.
//!
//! The logic is a pure function from the arguments to an [`Action`], so it
//! can be tested without starting a process.

use std::path::PathBuf;

use sbc_core::config::{CommandLineLoad, FileSource, StartupOptions, power_on, summary};
use sbc_core::serial::SerialPorts;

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
    pub(crate) fn ok(stdout: String) -> Self {
        Self {
            exit_code: EXIT_OK,
            stdout,
            stderr: String::new(),
        }
    }

    pub(crate) fn error(exit_code: i32, stderr: String) -> Self {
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

/// How the emulator window is run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunOptions {
    /// The machine and what to load.
    pub startup: StartupOptions,
    /// Close the window after this many frames (`--frames`, for automated
    /// tests).
    pub max_frames: Option<u64>,
    /// Save the picture of the last frame (`--screenshot`, with
    /// `--frames`).
    pub screenshot: Option<PathBuf>,
    /// Keep the windows in this file instead of the one next to the
    /// configuration (`--layout`).
    pub layout: Option<PathBuf>,
}

/// What the program does after the command line has been handled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Print the outcome and exit.
    Exit(Outcome),
    /// Open the user interface test window.
    UiTest(UiTestOptions),
    /// Build the machine, print a summary and exit (`--check`).
    Check(StartupOptions),
    /// Run the emulator in its window.
    Run(RunOptions),
}

/// Text printed by `--version`.
pub fn version_text() -> String {
    format!("{PROGRAM_NAME} {}\n", sbc_core::VERSION)
}

/// Text printed by `--help`.
pub fn usage_text() -> String {
    format!(
        "{PROGRAM_NAME} {version} - emulator of a 6502 single-board computer

Usage: {PROGRAM_NAME} [<config-file>] [--load <file.com>:<bank>]... [--labels <file.lbl>]...
       [--dbg <file.dbg>]... [--layout <file.layout>] [--check]

Arguments:
  <config-file>               Machine configuration file; without it, the one of the
                              last start (or an empty machine and a choice)

Options:
  --load <file.com>:<bank>    Load an Atari .com program into a RAM bank (repeatable);
                              without MBANK in the configuration, give only the file
  --labels <file.lbl>         Load debugger labels (repeatable)
  --dbg <file.dbg>            Load a debug file of ld65: source lines and labels (repeatable)
  --layout <file.layout>      Keep the windows in this file instead of the one next to
                              the configuration (<config-file> with the extension .layout)
  --check                     Check the configuration, print a summary of the machine and exit
  -h, --help                  Print this help
  -V, --version               Print the version

Diagnostics:
  --frames <n>                Close the emulator window after n frames
  --screenshot <file.ppm>     With --frames: save the picture of the last frame
  --ui-test [--frames <n>]    Open a window that checks the graphics libraries;
                              with --frames, close it after n frames
",
        version = sbc_core::VERSION
    )
}

/// Handles the command-line arguments (without the program name).
pub fn parse(args: &[String]) -> Action {
    match args.first().map(String::as_str) {
        None => parse_startup(args),
        Some("-h" | "--help") => Action::Exit(Outcome::ok(usage_text())),
        Some("-V" | "--version") => Action::Exit(Outcome::ok(version_text())),
        Some("--ui-test") => parse_ui_test(&args[1..]),
        Some(_) => parse_startup(args),
    }
}

/// Splits the value of `--load`: `file.com:2` is file and bank; a value
/// whose part after the last `:` is not a number is just a file.
fn split_load(value: &str) -> Result<(PathBuf, Option<u8>), String> {
    if let Some((file, bank)) = value.rsplit_once(':')
        && !bank.is_empty()
        && bank.chars().all(|c| c.is_ascii_digit())
    {
        let bank = bank
            .parse::<u8>()
            .map_err(|_| format!("invalid bank in --load {value}: at most 255"))?;
        if file.is_empty() {
            return Err(format!("missing file in --load {value}"));
        }
        return Ok((PathBuf::from(file), Some(bank)));
    }
    Ok((PathBuf::from(value), None))
}

/// Parses `<config-file> [--load ...] [--labels ...] [--check]`; the
/// options may come in any order.
fn parse_startup(args: &[String]) -> Action {
    let mut config = None;
    let mut loads = Vec::new();
    let mut labels = Vec::new();
    let mut debug_infos = Vec::new();
    let mut check = false;
    let mut max_frames = None;
    let mut screenshot = None;
    let mut layout = None;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--load" | "--labels" => {
                let Some(value) = rest.next() else {
                    return usage_error(&format!("{arg} needs a file"));
                };
                if arg == "--labels" {
                    labels.push(PathBuf::from(value));
                    continue;
                }
                match split_load(value) {
                    Ok((file, bank)) => loads.push(CommandLineLoad {
                        file,
                        bank,
                        argument: format!("--load {value}"),
                    }),
                    Err(message) => return usage_error(&message),
                }
            }
            "--dbg" => match rest.next() {
                Some(file) => debug_infos.push(PathBuf::from(file)),
                None => return usage_error("--dbg needs a file"),
            },
            "--check" => check = true,
            "--screenshot" => match rest.next() {
                Some(file) => screenshot = Some(PathBuf::from(file)),
                None => return usage_error("--screenshot needs a file"),
            },
            "--layout" => match rest.next() {
                Some(file) => layout = Some(PathBuf::from(file)),
                None => return usage_error("--layout needs a file"),
            },
            "--frames" => match rest.next().map(|value| value.parse::<u64>()) {
                Some(Ok(frames)) if frames > 0 => max_frames = Some(frames),
                Some(_) => return usage_error("invalid number of frames"),
                None => return usage_error("--frames needs a number"),
            },
            option if option.starts_with('-') => {
                return usage_error(&format!("unknown option: {option}"));
            }
            file => {
                if config.is_some() {
                    return usage_error(&format!("more than one configuration file: {file}"));
                }
                config = Some(PathBuf::from(file));
            }
        }
    }
    // Without a configuration the window starts the one of the last start
    // (or the empty machine); a check needs one.
    let config = match config {
        Some(config) => config,
        None if check => return usage_error("missing configuration file"),
        None => PathBuf::new(),
    };
    if screenshot.is_some() && max_frames.is_none() {
        return usage_error("--screenshot needs --frames");
    }
    let options = StartupOptions {
        config,
        loads,
        labels,
        debug_infos,
    };
    if check {
        Action::Check(options)
    } else {
        Action::Run(RunOptions {
            startup: options,
            max_frames,
            screenshot,
            layout,
        })
    }
}

/// `--check`: builds the machine and describes it. Serial devices are
/// opened (and closed again), so a missing adapter or permission shows.
pub fn check(
    options: &StartupOptions,
    files: &dyn FileSource,
    serial: &dyn SerialPorts,
) -> Outcome {
    match power_on(options, files, serial) {
        Ok(setup) => Outcome {
            stderr: warnings_text(&setup.warnings),
            ..Outcome::ok(summary(&setup))
        },
        Err(error) => Outcome::error(EXIT_FAILURE, format!("error: {error}\n")),
    }
}

/// The warnings of a power-on for standard error, one per line.
pub fn warnings_text(warnings: &[String]) -> String {
    warnings
        .iter()
        .map(|warning| format!("warning: {warning}\n"))
        .collect()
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

    #[test]
    fn check_gives_the_warnings_on_standard_error() {
        struct Files;
        impl FileSource for Files {
            fn read(&self, path: &std::path::Path) -> std::io::Result<Vec<u8>> {
                match path.to_str() {
                    Some("/m/machine.cfg") => {
                        Ok(b"CPU 65C02\n$0000-$FFFF RAM\nLABELS bios.lbl\n".to_vec())
                    }
                    Some("/m/bios.lbl") => Ok(b"al 5D75C8 .CPU_FREQ\n".to_vec()),
                    _ => Err(std::io::ErrorKind::NotFound.into()),
                }
            }
        }
        let options = StartupOptions {
            config: std::path::PathBuf::from("/m/machine.cfg"),
            loads: Vec::new(),
            labels: Vec::new(),
            debug_infos: Vec::new(),
        };
        let outcome = check(&options, &Files, &sbc_core::serial::NoSerialPorts);
        assert_eq!(outcome.exit_code, EXIT_OK);
        assert!(outcome.stdout.contains("Labels:        0\n"));
        assert_eq!(
            outcome.stderr,
            "warning: label file `bios.lbl`, line 1: `CPU_FREQ` = $5D75C8 exceeds $FFFF: a constant, not an address; left out\n"
        );
    }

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
            assert!(outcome.stdout.contains("Usage: sbc-emu [<config-file>]"));
            assert!(outcome.stdout.contains("--load <file.com>:<bank>"));
            assert!(outcome.stdout.contains("--labels <file.lbl>"));
            assert!(outcome.stdout.contains("--ui-test [--frames <n>]"));
            assert!(outcome.stderr.is_empty());
        }
    }

    #[test]
    fn without_a_configuration_the_window_chooses_one() {
        match parse(&args(&[])) {
            Action::Run(options) => {
                assert_eq!(options.startup.config, PathBuf::new(), "none given");
            }
            other => panic!("expected run, got {other:?}"),
        }
        match parse(&args(&["--frames", "5"])) {
            Action::Run(options) => assert_eq!(options.max_frames, Some(5)),
            other => panic!("expected run, got {other:?}"),
        }
        let outcome = run(&["--check"]);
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
    fn debug_files_are_given_with_dbg() {
        let (check, options) = startup(&["--dbg", "a.dbg", "m.cfg", "--dbg", "b.dbg", "--check"]);
        assert!(check);
        assert_eq!(
            options.debug_infos,
            [PathBuf::from("a.dbg"), PathBuf::from("b.dbg")]
        );
        let outcome = run(&["m.cfg", "--dbg"]);
        assert_eq!(outcome.exit_code, EXIT_USAGE);
        assert!(outcome.stderr.starts_with("error: --dbg needs a file"));
    }

    fn startup(list: &[&str]) -> (bool, StartupOptions) {
        match parse(&args(list)) {
            Action::Check(options) => (true, options),
            Action::Run(options) => (false, options.startup),
            other => panic!("expected check or run, got {other:?}"),
        }
    }

    #[test]
    fn config_file_with_options_in_any_order() {
        let (check, options) = startup(&[
            "--load",
            "a.com:2",
            "machine.cfg",
            "--labels",
            "bios.lbl",
            "--load",
            "b.com",
            "--check",
        ]);
        assert!(check);
        assert_eq!(options.config, PathBuf::from("machine.cfg"));
        assert_eq!(
            options.loads,
            [
                CommandLineLoad {
                    file: PathBuf::from("a.com"),
                    bank: Some(2),
                    argument: "--load a.com:2".to_string()
                },
                CommandLineLoad {
                    file: PathBuf::from("b.com"),
                    bank: None,
                    argument: "--load b.com".to_string()
                }
            ]
        );
        assert_eq!(options.labels, [PathBuf::from("bios.lbl")]);

        let (check, _) = startup(&["machine.cfg"]);
        assert!(!check, "without --check the emulator runs");
    }

    #[test]
    fn load_value_is_split_at_the_last_colon() {
        assert_eq!(
            split_load("dir:x/prog.com:7"),
            Ok((PathBuf::from("dir:x/prog.com"), Some(7)))
        );
        assert_eq!(
            split_load("C:\\progs\\a.com"),
            Ok((PathBuf::from("C:\\progs\\a.com"), None)),
            "a Windows drive letter is part of the file"
        );
        assert_eq!(
            split_load("a.com:256"),
            Err("invalid bank in --load a.com:256: at most 255".to_string())
        );
        assert_eq!(
            split_load(":3"),
            Err("missing file in --load :3".to_string())
        );
    }

    #[test]
    fn startup_usage_errors() {
        for (list, message) in [
            (&["machine.cfg", "--load"][..], "error: --load needs a file"),
            (
                &["machine.cfg", "--labels"][..],
                "error: --labels needs a file",
            ),
            (
                &["machine.cfg", "--fast"][..],
                "error: unknown option: --fast",
            ),
            (
                &["a.cfg", "b.cfg"][..],
                "error: more than one configuration file: b.cfg",
            ),
            (&["--check"][..], "error: missing configuration file"),
            (
                &["a.cfg", "--load", "x.com:999"][..],
                "error: invalid bank in --load x.com:999: at most 255",
            ),
        ] {
            let outcome = run(list);
            assert_eq!(outcome.exit_code, EXIT_USAGE, "{list:?}");
            assert!(
                outcome.stderr.starts_with(message),
                "{list:?}: {}",
                outcome.stderr
            );
        }
    }

    #[test]
    fn frames_close_the_emulator_window() {
        match parse(&args(&["machine.cfg", "--frames", "30"])) {
            Action::Run(options) => {
                assert_eq!(options.max_frames, Some(30));
                assert_eq!(options.startup.config, PathBuf::from("machine.cfg"));
            }
            other => panic!("expected run, got {other:?}"),
        }
        match parse(&args(&["machine.cfg"])) {
            Action::Run(options) => assert_eq!(options.max_frames, None),
            other => panic!("expected run, got {other:?}"),
        }
        match parse(&args(&[
            "machine.cfg",
            "--frames",
            "3",
            "--screenshot",
            "a.ppm",
        ])) {
            Action::Run(options) => {
                assert_eq!(options.screenshot, Some(PathBuf::from("a.ppm")));
                assert_eq!(options.layout, None, "next to the configuration");
            }
            other => panic!("expected run, got {other:?}"),
        }
        match parse(&args(&["--layout", "/tmp/a.layout", "machine.cfg"])) {
            Action::Run(options) => {
                assert_eq!(options.layout, Some(PathBuf::from("/tmp/a.layout")));
            }
            other => panic!("expected run, got {other:?}"),
        }
        for list in [
            &["machine.cfg", "--frames"][..],
            &["machine.cfg", "--frames", "0"][..],
            &["machine.cfg", "--frames", "x"][..],
            &["machine.cfg", "--screenshot", "a.ppm"][..],
            &["machine.cfg", "--frames", "3", "--screenshot"][..],
            &["machine.cfg", "--layout"][..],
        ] {
            assert_eq!(run(list).exit_code, EXIT_USAGE, "{list:?}");
        }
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
