//! Tom Harte's SingleStepTests (`65x02`): 10,000 random cases per opcode,
//! each with the full CPU and memory state before and after one
//! instruction. The data are downloaded by `scripts/fetch-test-data.sh`
//! into `test-data/` (not versioned).
//!
//! Compared: registers, memory and the number of cycles. The bus activity
//! of each cycle is not compared, because dummy accesses are not emulated.

use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde::de::IgnoredAny;

use sbc_core::cpu::{Cpu, CpuKind, FlatMemory, Registers, Step, flags};

/// At most this many failures are reported per opcode.
const REPORTED_FAILURES: usize = 5;

#[derive(Deserialize)]
struct Case {
    name: String,
    initial: State,
    #[serde(rename = "final")]
    expected: State,
    cycles: Vec<IgnoredAny>,
}

#[derive(Deserialize)]
struct State {
    pc: u16,
    s: u8,
    a: u8,
    x: u8,
    y: u8,
    p: u8,
    ram: Vec<(u16, u8)>,
}

/// Directory with the test files of one CPU.
fn data_dir(cpu: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../test-data/65x02")
        .join(cpu)
        .join("v1")
}

/// Runs one case; returns a description of the differences, if any.
fn run_case(kind: CpuKind, memory: &mut FlatMemory, case: &Case) -> Option<String> {
    for &(address, value) in &case.initial.ram {
        memory.set(address, value);
    }
    let mut cpu = Cpu::new(kind);
    cpu.set_registers(Registers {
        a: case.initial.a,
        x: case.initial.x,
        y: case.initial.y,
        s: case.initial.s,
        p: case.initial.p,
        pc: case.initial.pc,
    });

    let step = cpu.step(memory);
    let mut differences = Vec::new();
    if let Step::InvalidOpcode { opcode, .. } = step {
        differences.push(format!("invalid opcode ${opcode:02X}"));
    }
    let got = cpu.registers();
    let expected = &case.expected;
    for (name, got, want) in [
        ("A", got.a, expected.a),
        ("X", got.x, expected.x),
        ("Y", got.y, expected.y),
        ("S", got.s, expected.s),
    ] {
        if got != want {
            differences.push(format!("{name} ${got:02X} expected ${want:02X}"));
        }
    }
    // B and the unused bit are not real flags.
    let ignored = flags::B | flags::U;
    if got.p | ignored != expected.p | ignored {
        differences.push(format!("P ${:02X} expected ${:02X}", got.p, expected.p));
    }
    if got.pc != expected.pc {
        differences.push(format!("PC ${:04X} expected ${:04X}", got.pc, expected.pc));
    }
    if step.cycles() as usize != case.cycles.len() {
        differences.push(format!(
            "{} cycles expected {}",
            step.cycles(),
            case.cycles.len()
        ));
    }
    for &(address, want) in &expected.ram {
        let got = memory.get(address);
        if got != want {
            differences.push(format!("[${address:04X}] ${got:02X} expected ${want:02X}"));
        }
    }
    (!differences.is_empty()).then(|| differences.join(", "))
}

/// Runs all cases of one opcode file; returns the failures (limited) and
/// the number of cases.
fn run_file(kind: CpuKind, path: &Path) -> (Vec<String>, usize) {
    let text = std::fs::read_to_string(path).unwrap();
    let cases: Vec<Case> =
        serde_json::from_str(&text).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let mut memory = FlatMemory::new();
    let mut failures = Vec::new();
    let mut failed = 0;
    for case in &cases {
        if let Some(difference) = run_case(kind, &mut memory, case) {
            failed += 1;
            if failures.len() < REPORTED_FAILURES {
                failures.push(format!("  {}: {difference}", case.name));
            }
        }
    }
    if failed > failures.len() {
        failures.push(format!("  ... {} more", failed - failures.len()));
    }
    (failures, cases.len())
}

/// Runs the SingleStepTests of all documented opcodes of `kind` except
/// `excluded`, in parallel.
fn run_all(kind: CpuKind, cpu_dir: &str, excluded: &[u8]) {
    let dir = data_dir(cpu_dir);
    let opcodes: Vec<u8> = (0..=255u8)
        .filter(|&opcode| kind.opcodes()[usize::from(opcode)].is_some())
        .filter(|opcode| !excluded.contains(opcode))
        .collect();
    let missing: Vec<String> = opcodes
        .iter()
        .map(|opcode| format!("{opcode:02x}.json"))
        .filter(|name| !dir.join(name).exists())
        .collect();
    assert!(
        missing.is_empty(),
        "{} SingleStepTests files are missing in {}; run scripts/fetch-test-data.sh",
        missing.len(),
        dir.display()
    );

    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let chunks: Vec<&[u8]> = opcodes.chunks(opcodes.len().div_ceil(threads)).collect();
    let results: Vec<(u8, Vec<String>, usize)> = std::thread::scope(|scope| {
        let handles: Vec<_> = chunks
            .iter()
            .map(|chunk| {
                let dir = &dir;
                scope.spawn(move || {
                    chunk
                        .iter()
                        .map(|&opcode| {
                            let path = dir.join(format!("{opcode:02x}.json"));
                            let (failures, count) = run_file(kind, &path);
                            (opcode, failures, count)
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|handle| handle.join().unwrap())
            .collect()
    });

    let total: usize = results.iter().map(|(_, _, count)| count).sum();
    let report: Vec<String> = results
        .iter()
        .filter(|(_, failures, _)| !failures.is_empty())
        .map(|(opcode, failures, _)| format!("opcode ${opcode:02X}:\n{}", failures.join("\n")))
        .collect();
    assert!(
        report.is_empty(),
        "SingleStepTests failed for {} of {} opcodes:\n{}",
        report.len(),
        opcodes.len(),
        report.join("\n")
    );
    assert_eq!(total, opcodes.len() * 10_000, "every file has 10,000 cases");
}

#[test]
fn nmos_6502_single_step_tests() {
    run_all(CpuKind::Nmos6502, "6502", &[]);
}

#[test]
fn wdc_65c02_single_step_tests() {
    // WAI and STP halt the CPU; the SingleStepTests do not cover them
    // (their files are empty). The unit tests in `cpu/tests.rs` do.
    run_all(CpuKind::Wdc65c02, "wdc65c02", &[0xCB, 0xDB]);
}
