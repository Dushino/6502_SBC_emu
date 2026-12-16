//! `sbc-emu --check` with real files (`tests/data/check/`).

use std::process::Command;

const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/check");

fn sbc_emu(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_sbc-emu"))
        .args(args)
        .output()
        .expect("sbc-emu must start")
}

#[test]
fn check_prints_a_summary_of_the_machine() {
    let config = format!("{DATA}/machine.cfg");
    let output = sbc_emu(&[&config, "--check"]);
    let stdout = String::from_utf8(output.stdout).unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(output.status.success(), "stderr: {stderr}");
    for line in [
        "CPU:           WDC 65C02, 1 MHz",
        "  $0000-$7FFF  RAM",
        "  $FC00-$FFFF  ROM rom.bin",
        "Program:       ../../../../sbc-core/tests/data/formats/program.com: 3 segments, 18 bytes",
        "Labels:        4",
        "Reset vector:  $0300",
    ] {
        assert!(stdout.contains(line), "missing `{line}` in:\n{stdout}");
    }
}

#[test]
fn check_loads_programs_from_the_command_line_too() {
    let config = format!("{DATA}/machine.cfg");
    let program = format!("{DATA}/../../../../sbc-core/tests/data/formats/program.com");
    let output = sbc_emu(&[&config, "--check", "--load", &program]);
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(output.status.success());
    assert_eq!(stdout.matches("Program:").count(), 2);
}

#[test]
fn check_reports_configuration_errors_with_the_line() {
    let config = format!("{DATA}/bad.cfg");
    let output = sbc_emu(&[&config, "--check"]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert_eq!(
        stderr,
        format!("error: {config}:4: overlaps RAM $0000-$7FFF\n")
    );
}

#[test]
fn missing_configuration_file_is_reported() {
    let config = format!("{DATA}/none.cfg");
    let output = sbc_emu(&[&config, "--check"]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        stderr.starts_with(&format!("error: {config}: No such file or directory")),
        "{stderr}"
    );
}

/// Writes a configuration with an ACIA on `device` into a directory of its
/// own; returns the directory and the configuration file.
fn acia_config(name: &str, device: &str) -> (std::path::PathBuf, String) {
    let dir = std::env::temp_dir().join(format!("sbc-emu-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let config = dir.join("acia.cfg");
    std::fs::write(
        &config,
        format!("CPU 65C02\n$0000-$7FFF RAM\n$8100-$81FF ACIA \"{device}\"\n"),
    )
    .unwrap();
    (dir, config.display().to_string())
}

#[test]
fn check_opens_the_serial_devices() {
    let (_other_end, pty) = serialport::TTYPort::pair().unwrap();
    let device = serialport::SerialPort::name(&pty).unwrap();
    let (dir, config) = acia_config("serial", &device);
    let output = sbc_emu(&[&config, "--check"]);
    let stdout = String::from_utf8(output.stdout).unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    std::fs::remove_dir_all(dir).unwrap();
    assert!(output.status.success(), "stderr: {stderr}");
    assert!(stdout.contains(&format!("  $8100-$81FF  6551 ACIA, {device}\n")));
}

#[test]
fn check_reports_a_missing_serial_device() {
    let (dir, config) = acia_config("no-serial", "/dev/sbc-emu-test-no-such-device");
    let output = sbc_emu(&[&config, "--check"]);
    let stderr = String::from_utf8(output.stderr).unwrap();
    std::fs::remove_dir_all(dir).unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr.starts_with(&format!(
            "error: {config}:3: serial device `/dev/sbc-emu-test-no-such-device`: does not exist; \
             is the USB serial adapter plugged in?"
        )),
        "{stderr}"
    );
}
