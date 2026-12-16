//! The disassembler on every opcode of both CPUs, checked against ca65:
//! the test data are sources written as the disassembler shows each
//! instruction, built by ca65 (see `tests/data/disasm/README.md`).

use sbc_core::cpu::{AddressingMode, CpuKind};
use sbc_core::debugger::disassemble;
use sbc_core::formats::Labels;

/// Start address of the test binaries.
const ORIGIN: u16 = 0x1000;

/// The expected lines of a source: instructions as written, and for
/// `.byte` lines with a comment the text in the comment.
fn expected_lines(source: &str) -> Vec<String> {
    source
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with(';') && !line.starts_with(".setcpu"))
        .filter(|line| !line.starts_with(".org"))
        .map(|line| match line.split_once(';') {
            Some((code, comment)) if code.trim().starts_with(".byte") => comment.trim().to_string(),
            Some((code, _)) => code.trim().to_string(),
            None => line.to_string(),
        })
        .collect()
}

/// The operand bytes the sources were made from.
fn designed_operand(opcode: u8, mode: AddressingMode) -> Vec<u8> {
    match mode {
        AddressingMode::Relative => vec![if opcode & 0x20 != 0 { 0xF0 } else { 0x10 }],
        AddressingMode::ZeroPageRelative => {
            vec![0x44, if opcode & 0x80 != 0 { 0x10 } else { 0xF0 }]
        }
        mode => match mode.operand_len() {
            0 => vec![],
            1 => vec![0x44],
            _ => vec![0x55, 0x44],
        },
    }
}

fn check(kind: CpuKind, source: &str, binary: &[u8], opcode_count: usize) {
    let expected = expected_lines(source);
    assert_eq!(expected.len(), opcode_count, "lines in the source");
    let read = |address: u16| {
        binary
            .get(usize::from(address.wrapping_sub(ORIGIN)))
            .copied()
            .unwrap_or(0xEA)
    };

    let documented: Vec<u8> = (0..=255u8)
        .filter(|&opcode| kind.opcodes()[usize::from(opcode)].is_some())
        .collect();
    assert_eq!(documented.len(), opcode_count);

    let mut address = ORIGIN;
    for (line, &opcode) in expected.iter().zip(&documented) {
        let instruction = disassemble(kind, address, read);
        let op = instruction.op.expect("a documented opcode");
        assert_eq!(
            instruction.opcode(),
            opcode,
            "ca65 built `{line}` as another opcode"
        );
        assert_eq!(
            instruction.bytes()[1..],
            designed_operand(opcode, op.mode)[..],
            "ca65 built `{line}` with another operand"
        );
        assert_eq!(
            &instruction.text(&Labels::new()),
            line,
            "opcode ${opcode:02X}"
        );
        address = instruction.next_address();
    }
    assert_eq!(
        usize::from(address - ORIGIN),
        binary.len(),
        "the whole binary was disassembled"
    );
}

#[test]
fn every_nmos_6502_opcode() {
    check(
        CpuKind::Nmos6502,
        include_str!("data/disasm/nmos6502.s"),
        include_bytes!("data/disasm/nmos6502.bin"),
        151,
    );
}

#[test]
fn every_wdc_65c02_opcode() {
    check(
        CpuKind::Wdc65c02,
        include_str!("data/disasm/wdc65c02.s"),
        include_bytes!("data/disasm/wdc65c02.bin"),
        212,
    );
}
