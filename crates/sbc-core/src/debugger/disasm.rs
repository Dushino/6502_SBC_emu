//! The disassembler for both CPUs (specification, sections 9.4 and 9.5).
//!
//! The text follows the syntax of the ca65 assembler, so a disassembled
//! line can be assembled again: upper-case mnemonics, `$` hexadecimal,
//! zero-page operands with two digits and absolute ones with four, `A` for
//! the accumulator, branch targets as addresses. An operand address that
//! has a label is shown by the label's name. An opcode the CPU does not
//! know is shown as `.byte $xx`.

use crate::cpu::{AddressingMode, CpuKind, Mnemonic, OpInfo};
use crate::formats::Labels;

/// One disassembled instruction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Instruction {
    /// Address of the opcode.
    pub address: u16,
    /// The opcode and up to two operand bytes; only the first
    /// [`Instruction::len`] bytes belong to the instruction.
    bytes: [u8; 3],
    /// What the opcode means; `None` for an undocumented or reserved
    /// opcode.
    pub op: Option<OpInfo>,
}

impl Instruction {
    /// Number of bytes of the instruction: 1 to 3 (1 for an unknown opcode).
    pub fn len(&self) -> u16 {
        1 + self.op.map_or(0, |op| op.mode.operand_len())
    }

    /// Never true: an instruction has at least its opcode.
    pub fn is_empty(&self) -> bool {
        false
    }

    /// The bytes of the instruction.
    pub fn bytes(&self) -> &[u8] {
        &self.bytes[..usize::from(self.len())]
    }

    /// The opcode.
    pub fn opcode(&self) -> u8 {
        self.bytes[0]
    }

    /// Address of the next instruction (wrapping at `$FFFF`).
    pub fn next_address(&self) -> u16 {
        self.address.wrapping_add(self.len())
    }

    /// The mnemonic; `None` for an unknown opcode.
    pub fn mnemonic(&self) -> Option<Mnemonic> {
        self.op.map(|op| op.mnemonic)
    }

    /// The 16-bit operand (low byte first).
    fn word(&self) -> u16 {
        u16::from_le_bytes([self.bytes[1], self.bytes[2]])
    }

    /// Target of a branch whose offset byte is at operand position `at`
    /// (1 for ordinary branches, 2 for `BBR`/`BBS`).
    fn branch_target(&self, at: usize) -> u16 {
        let offset = self.bytes[at] as i8;
        self.next_address().wrapping_add_signed(i16::from(offset))
    }

    /// The memory address the operand names: a zero-page or absolute
    /// address (also of indexed and indirect modes: the base or the
    /// pointer) or a branch target. `None` without such an operand.
    pub fn target(&self) -> Option<u16> {
        use AddressingMode::*;
        let op = self.op?;
        match op.mode {
            Implied | Accumulator | Immediate => None,
            ZeroPage | ZeroPageX | ZeroPageY | IndexedIndirectX | IndirectIndexedY
            | ZeroPageIndirect | ZeroPageRelative => Some(u16::from(self.bytes[1])),
            Absolute | AbsoluteX | AbsoluteY | Indirect | AbsoluteIndexedIndirect => {
                Some(self.word())
            }
            Relative => Some(self.branch_target(1)),
        }
    }

    /// The instruction as text, e.g. `LDA ($44),Y` or `JSR _VGA_INIT`.
    pub fn text(&self, labels: &Labels) -> String {
        use AddressingMode::*;
        let Some(op) = self.op else {
            return format!(".byte ${:02X}", self.opcode());
        };
        let name = |address: u16, digits: usize| match labels.name_at(address) {
            Some(label) => label.to_string(),
            None => format!("${address:0digits$X}"),
        };
        let zero_page = name(u16::from(self.bytes[1]), 2);
        let absolute = name(self.word(), 4);
        let operand = match op.mode {
            Implied => String::new(),
            Accumulator => "A".to_string(),
            Immediate => format!("#${:02X}", self.bytes[1]),
            ZeroPage => zero_page,
            ZeroPageX => format!("{zero_page},X"),
            ZeroPageY => format!("{zero_page},Y"),
            Absolute => absolute,
            AbsoluteX => format!("{absolute},X"),
            AbsoluteY => format!("{absolute},Y"),
            Indirect => format!("({absolute})"),
            IndexedIndirectX => format!("({zero_page},X)"),
            IndirectIndexedY => format!("({zero_page}),Y"),
            ZeroPageIndirect => format!("({zero_page})"),
            AbsoluteIndexedIndirect => format!("({absolute},X)"),
            Relative => name(self.branch_target(1), 4),
            ZeroPageRelative => format!("{zero_page},{}", name(self.branch_target(2), 4)),
        };
        let mnemonic = op.mnemonic.as_str();
        if operand.is_empty() {
            mnemonic.to_string()
        } else {
            format!("{mnemonic} {operand}")
        }
    }
}

/// Disassembles the instruction at `address`; `read` gives the bytes
/// (e.g. [`Bus::peek`](crate::bus::Bus::peek), which has no side effects).
/// Addresses wrap at `$FFFF`.
pub fn disassemble(kind: CpuKind, address: u16, read: impl Fn(u16) -> u8) -> Instruction {
    let opcode = read(address);
    let op = kind.opcodes()[usize::from(opcode)];
    let mut bytes = [opcode, 0, 0];
    let operand_len = op.map_or(0, |op| op.mode.operand_len());
    for index in 1..=operand_len {
        bytes[usize::from(index)] = read(address.wrapping_add(index));
    }
    Instruction { address, bytes, op }
}

/// Disassembles `count` instructions one after another from `start`.
pub fn disassemble_from(
    kind: CpuKind,
    start: u16,
    count: usize,
    read: impl Fn(u16) -> u8,
) -> Vec<Instruction> {
    let mut instructions = Vec::with_capacity(count);
    let mut address = start;
    for _ in 0..count {
        let instruction = disassemble(kind, address, &read);
        address = instruction.next_address();
        instructions.push(instruction);
    }
    instructions
}

/// Disassembles the code around `center`: up to `before` instructions
/// before it, then `center` itself and `after - 1` more instructions.
///
/// Instructions have different lengths, so the start of the earlier ones is
/// guessed: of the start addresses up to `3 × before` bytes back, the
/// farthest one is taken whose instructions lead exactly to `center`
/// without an unknown opcode on the way; if there is none, the farthest
/// one that leads to `center` at all. Fewer than `before` instructions are
/// returned when the guess leads to fewer.
pub fn disassemble_around(
    kind: CpuKind,
    center: u16,
    before: usize,
    after: usize,
    read: impl Fn(u16) -> u8,
) -> Vec<Instruction> {
    let mut best: Option<(Vec<Instruction>, bool)> = None;
    for distance in (1..=3 * before as u32).rev() {
        let start = center.wrapping_sub(distance as u16);
        let mut lead = Vec::new();
        let mut travelled = 0u32;
        while travelled < distance {
            let instruction = disassemble(kind, start.wrapping_add(travelled as u16), &read);
            travelled += u32::from(instruction.len());
            lead.push(instruction);
        }
        if travelled != distance {
            continue;
        }
        let clean = lead.iter().all(|instruction| instruction.op.is_some());
        match &best {
            Some((_, true)) => break,
            Some((_, false)) if !clean => {}
            _ => best = Some((lead, clean)),
        }
    }
    let lead = best.map(|(lead, _)| lead).unwrap_or_default();
    let skip = lead.len().saturating_sub(before);
    let mut instructions: Vec<Instruction> = lead.into_iter().skip(skip).collect();
    instructions.extend(disassemble_from(kind, center, after, &read));
    instructions
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads `code` placed at `origin`; every other byte is `NOP`.
    fn memory(origin: u16, code: &[u8]) -> impl Fn(u16) -> u8 + '_ {
        move |address| {
            code.get(usize::from(address.wrapping_sub(origin)))
                .copied()
                .unwrap_or(0xEA)
        }
    }

    fn text(kind: CpuKind, code: &[u8], labels: &Labels) -> String {
        disassemble(kind, 0x1000, memory(0x1000, code)).text(labels)
    }

    fn labels(list: &[(&str, u16)]) -> Labels {
        let mut labels = Labels::new();
        for &(name, address) in list {
            labels.add(name, address);
        }
        labels
    }

    #[test]
    fn labels_replace_operand_addresses() {
        let labels = labels(&[
            ("_VGA_INIT", 0x84A5),
            ("_CH_PTR", 0x0011),
            ("LOOP", 0x1000),
            ("VECTOR", 0xFFFC),
        ]);
        let nmos = CpuKind::Nmos6502;
        let cmos = CpuKind::Wdc65c02;
        assert_eq!(text(nmos, &[0x20, 0xA5, 0x84], &labels), "JSR _VGA_INIT");
        assert_eq!(text(nmos, &[0xB1, 0x11], &labels), "LDA (_CH_PTR),Y");
        assert_eq!(text(nmos, &[0x95, 0x11], &labels), "STA _CH_PTR,X");
        assert_eq!(text(nmos, &[0x6C, 0xFC, 0xFF], &labels), "JMP (VECTOR)");
        assert_eq!(text(nmos, &[0xD0, 0xFE], &labels), "BNE LOOP");
        assert_eq!(text(cmos, &[0x92, 0x11], &labels), "STA (_CH_PTR)");
        assert_eq!(
            text(cmos, &[0x8F, 0x11, 0xFD], &labels),
            "BBS0 _CH_PTR,LOOP"
        );
        assert_eq!(
            text(nmos, &[0xA9, 0x11], &labels),
            "LDA #$11",
            "immediate values are not addresses"
        );
        assert_eq!(
            text(nmos, &[0xAD, 0x12, 0x00], &labels),
            "LDA $0012",
            "absolute addresses keep four digits"
        );
    }

    #[test]
    fn unknown_opcodes_are_shown_as_bytes() {
        let nmos = disassemble(CpuKind::Nmos6502, 0x1000, memory(0x1000, &[0x02, 0x44]));
        assert_eq!(nmos.text(&Labels::new()), ".byte $02");
        assert_eq!(nmos.len(), 1);
        assert_eq!(nmos.bytes(), [0x02]);
        assert_eq!(nmos.mnemonic(), None);
        assert_eq!(nmos.target(), None);
        let cmos = disassemble(CpuKind::Wdc65c02, 0x1000, memory(0x1000, &[0x03]));
        assert_eq!(
            cmos.text(&Labels::new()),
            ".byte $03",
            "reserved on the 65C02"
        );
        assert_eq!(
            text(CpuKind::Wdc65c02, &[0xCB], &Labels::new()),
            "WAI",
            "WAI exists on the 65C02 only"
        );
        assert_eq!(
            text(CpuKind::Nmos6502, &[0xCB], &Labels::new()),
            ".byte $CB"
        );
    }

    #[test]
    fn addresses_wrap_at_the_end_of_memory() {
        let read = |address: u16| match address {
            0xFFFF => 0xAD, // LDA abs
            0x0000 => 0x34,
            0x0001 => 0x12,
            _ => 0xEA,
        };
        let instruction = disassemble(CpuKind::Nmos6502, 0xFFFF, read);
        assert_eq!(instruction.text(&Labels::new()), "LDA $1234");
        assert_eq!(instruction.next_address(), 0x0002);

        // BNE +$20 at $FFF0: the target wraps to $0012.
        let branch = disassemble(CpuKind::Nmos6502, 0xFFF0, memory(0xFFF0, &[0xD0, 0x20]));
        assert_eq!(branch.target(), Some(0x0012));
        assert_eq!(branch.text(&Labels::new()), "BNE $0012");
    }

    #[test]
    fn targets_of_operands() {
        let target = |kind, code: &[u8]| disassemble(kind, 0x1000, memory(0x1000, code)).target();
        let nmos = CpuKind::Nmos6502;
        assert_eq!(target(nmos, &[0xEA]), None);
        assert_eq!(target(nmos, &[0x0A]), None, "accumulator");
        assert_eq!(target(nmos, &[0xA9, 0x44]), None, "immediate");
        assert_eq!(target(nmos, &[0xA5, 0x44]), Some(0x0044));
        assert_eq!(target(nmos, &[0xB6, 0x44]), Some(0x0044), "zp,Y");
        assert_eq!(target(nmos, &[0xA1, 0x44]), Some(0x0044), "the pointer");
        assert_eq!(target(nmos, &[0xBD, 0x55, 0x44]), Some(0x4455));
        assert_eq!(target(nmos, &[0x6C, 0x55, 0x44]), Some(0x4455));
        assert_eq!(target(nmos, &[0x10, 0x10]), Some(0x1012), "forward");
        assert_eq!(target(nmos, &[0x10, 0xF0]), Some(0x0FF2), "backward");
        let cmos = CpuKind::Wdc65c02;
        assert_eq!(target(cmos, &[0x7C, 0x55, 0x44]), Some(0x4455));
        assert_eq!(
            target(cmos, &[0x0F, 0x44, 0x10]),
            Some(0x0044),
            "BBR: the zp byte"
        );
    }

    #[test]
    fn instructions_follow_each_other() {
        // LDA #$20; JSR $1234; RTS
        let code = [0xA9, 0x20, 0x20, 0x34, 0x12, 0x60];
        let list = disassemble_from(CpuKind::Nmos6502, 0x1000, 3, memory(0x1000, &code));
        let texts: Vec<String> = list.iter().map(|i| i.text(&Labels::new())).collect();
        assert_eq!(texts, ["LDA #$20", "JSR $1234", "RTS"]);
        let addresses: Vec<u16> = list.iter().map(|i| i.address).collect();
        assert_eq!(addresses, [0x1000, 0x1002, 0x1005]);
        assert_eq!(list[1].bytes(), [0x20, 0x34, 0x12]);
        assert_eq!(list[1].opcode(), 0x20);
        assert_eq!(list[1].mnemonic(), Some(Mnemonic::Jsr));
    }

    #[test]
    fn code_around_finds_the_instructions_before() {
        // $1000: LDA #$20; JSR $1234; LDX #$A9; NOP (centre $1007)
        // Starting at $1001 would read `JSR $3420`, out of step.
        let code = [0xA9, 0x20, 0x20, 0x34, 0x12, 0xA2, 0xA9, 0xEA, 0x60];
        let read = |address: u16| match address {
            0x1000..=0x1008 => code[usize::from(address - 0x1000)],
            _ => 0xFF, // unknown opcode on the 6502
        };
        let list = disassemble_around(CpuKind::Nmos6502, 0x1007, 3, 2, read);
        let addresses: Vec<u16> = list.iter().map(|i| i.address).collect();
        assert_eq!(addresses, [0x1000, 0x1002, 0x1005, 0x1007, 0x1008]);
        assert_eq!(list[3].text(&Labels::new()), "NOP");
    }

    #[test]
    fn code_around_without_lines_before() {
        let read = |_| 0xEA;
        let list = disassemble_around(CpuKind::Nmos6502, 0x2000, 0, 3, read);
        let addresses: Vec<u16> = list.iter().map(|i| i.address).collect();
        assert_eq!(addresses, [0x2000, 0x2001, 0x2002]);
    }

    #[test]
    fn code_around_prefers_known_opcodes_but_always_reaches_the_centre() {
        // Only unknown opcodes before the centre: still exactly `before`
        // one-byte lines, ending at the centre.
        let read = |address: u16| if address < 0x2000 { 0x02 } else { 0xEA };
        let list = disassemble_around(CpuKind::Nmos6502, 0x2000, 4, 1, read);
        let addresses: Vec<u16> = list.iter().map(|i| i.address).collect();
        assert_eq!(addresses, [0x1FFC, 0x1FFD, 0x1FFE, 0x1FFF, 0x2000]);
    }

    #[test]
    fn code_around_wraps_below_zero() {
        let read = |_| 0xEA;
        let list = disassemble_around(CpuKind::Nmos6502, 0x0001, 3, 1, read);
        let addresses: Vec<u16> = list.iter().map(|i| i.address).collect();
        assert_eq!(addresses, [0xFFFE, 0xFFFF, 0x0000, 0x0001]);
    }
}
