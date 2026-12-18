//! Tests of the `sbc-emu` program as a whole process.

use std::process::Command;

fn sbc_emu(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_sbc-emu"))
        .args(args)
        .output()
        .expect("sbc-emu must start")
}

#[test]
fn version_exits_with_success() {
    let output = sbc_emu(&["--version"]);
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert_eq!(stdout, format!("sbc-emu {}\n", env!("CARGO_PKG_VERSION")));
}

#[test]
fn help_exits_with_success() {
    let output = sbc_emu(&["--help"]);
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("Usage: sbc-emu"));
}

#[test]
fn a_check_without_a_configuration_is_a_usage_error() {
    let output = sbc_emu(&["--check"]);
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("missing configuration file"));
}
