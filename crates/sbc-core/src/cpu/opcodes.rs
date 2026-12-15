//! Instruction set tables: mnemonic, addressing mode and cycle count of
//! every documented opcode. Undocumented opcodes have no entry.

/// Instruction mnemonics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[allow(missing_docs)] // the mnemonics are self-explanatory
pub enum Mnemonic {
    Adc,
    And,
    Asl,
    Bcc,
    Bcs,
    Beq,
    Bit,
    Bmi,
    Bne,
    Bpl,
    Brk,
    Bvc,
    Bvs,
    Clc,
    Cld,
    Cli,
    Clv,
    Cmp,
    Cpx,
    Cpy,
    Dec,
    Dex,
    Dey,
    Eor,
    Inc,
    Inx,
    Iny,
    Jmp,
    Jsr,
    Lda,
    Ldx,
    Ldy,
    Lsr,
    Nop,
    Ora,
    Pha,
    Php,
    Pla,
    Plp,
    Rol,
    Ror,
    Rti,
    Rts,
    Sbc,
    Sec,
    Sed,
    Sei,
    Sta,
    Stx,
    Sty,
    Tax,
    Tay,
    Tsx,
    Txa,
    Txs,
    Tya,
}

impl Mnemonic {
    /// The mnemonic as written in assembler, e.g. `"LDA"`.
    pub fn as_str(self) -> &'static str {
        use Mnemonic::*;
        match self {
            Adc => "ADC",
            And => "AND",
            Asl => "ASL",
            Bcc => "BCC",
            Bcs => "BCS",
            Beq => "BEQ",
            Bit => "BIT",
            Bmi => "BMI",
            Bne => "BNE",
            Bpl => "BPL",
            Brk => "BRK",
            Bvc => "BVC",
            Bvs => "BVS",
            Clc => "CLC",
            Cld => "CLD",
            Cli => "CLI",
            Clv => "CLV",
            Cmp => "CMP",
            Cpx => "CPX",
            Cpy => "CPY",
            Dec => "DEC",
            Dex => "DEX",
            Dey => "DEY",
            Eor => "EOR",
            Inc => "INC",
            Inx => "INX",
            Iny => "INY",
            Jmp => "JMP",
            Jsr => "JSR",
            Lda => "LDA",
            Ldx => "LDX",
            Ldy => "LDY",
            Lsr => "LSR",
            Nop => "NOP",
            Ora => "ORA",
            Pha => "PHA",
            Php => "PHP",
            Pla => "PLA",
            Plp => "PLP",
            Rol => "ROL",
            Ror => "ROR",
            Rti => "RTI",
            Rts => "RTS",
            Sbc => "SBC",
            Sec => "SEC",
            Sed => "SED",
            Sei => "SEI",
            Sta => "STA",
            Stx => "STX",
            Sty => "STY",
            Tax => "TAX",
            Tay => "TAY",
            Tsx => "TSX",
            Txa => "TXA",
            Txs => "TXS",
            Tya => "TYA",
        }
    }
}

/// Addressing modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AddressingMode {
    /// No operand, e.g. `INX`.
    Implied,
    /// The accumulator, e.g. `ASL A`.
    Accumulator,
    /// `#$nn`
    Immediate,
    /// `$nn`
    ZeroPage,
    /// `$nn,X` (wraps within the zero page)
    ZeroPageX,
    /// `$nn,Y` (wraps within the zero page)
    ZeroPageY,
    /// `$nnnn`
    Absolute,
    /// `$nnnn,X`
    AbsoluteX,
    /// `$nnnn,Y`
    AbsoluteY,
    /// `($nnnn)`, only `JMP`
    Indirect,
    /// `($nn,X)`
    IndexedIndirectX,
    /// `($nn),Y`
    IndirectIndexedY,
    /// Branch offset, `$nnnn` as the target
    Relative,
}

impl AddressingMode {
    /// Number of operand bytes following the opcode.
    pub fn operand_len(self) -> u16 {
        use AddressingMode::*;
        match self {
            Implied | Accumulator => 0,
            Immediate | ZeroPage | ZeroPageX | ZeroPageY | IndexedIndirectX | IndirectIndexedY
            | Relative => 1,
            Absolute | AbsoluteX | AbsoluteY | Indirect => 2,
        }
    }
}

/// Description of one opcode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpInfo {
    /// The instruction.
    pub mnemonic: Mnemonic,
    /// How the operand is addressed.
    pub mode: AddressingMode,
    /// Base cycle count.
    pub cycles: u8,
    /// One more cycle when the indexed address crosses a page boundary.
    pub page_penalty: bool,
}

/// Builds a 256-entry opcode table from a list of opcodes.
const fn build(list: &[(u8, Mnemonic, AddressingMode, u8, bool)]) -> [Option<OpInfo>; 256] {
    let mut table = [None; 256];
    let mut index = 0;
    while index < list.len() {
        let (opcode, mnemonic, mode, cycles, page_penalty) = list[index];
        table[opcode as usize] = Some(OpInfo {
            mnemonic,
            mode,
            cycles,
            page_penalty,
        });
        index += 1;
    }
    table
}

use AddressingMode::{
    Absolute as Abs, AbsoluteX as AbsX, AbsoluteY as AbsY, Accumulator as Acc, Immediate as Imm,
    Implied as Imp, IndexedIndirectX as IzX, Indirect as Ind, IndirectIndexedY as IzY,
    Relative as Rel, ZeroPage as Zp, ZeroPageX as ZpX, ZeroPageY as ZpY,
};
use Mnemonic::*;

/// The 151 documented opcodes of the NMOS 6502:
/// (opcode, mnemonic, mode, cycles, page-crossing penalty).
const NMOS_6502_LIST: [(u8, Mnemonic, AddressingMode, u8, bool); 151] = [
    (0x69, Adc, Imm, 2, false),
    (0x65, Adc, Zp, 3, false),
    (0x75, Adc, ZpX, 4, false),
    (0x6D, Adc, Abs, 4, false),
    (0x7D, Adc, AbsX, 4, true),
    (0x79, Adc, AbsY, 4, true),
    (0x61, Adc, IzX, 6, false),
    (0x71, Adc, IzY, 5, true),
    (0x29, And, Imm, 2, false),
    (0x25, And, Zp, 3, false),
    (0x35, And, ZpX, 4, false),
    (0x2D, And, Abs, 4, false),
    (0x3D, And, AbsX, 4, true),
    (0x39, And, AbsY, 4, true),
    (0x21, And, IzX, 6, false),
    (0x31, And, IzY, 5, true),
    (0x0A, Asl, Acc, 2, false),
    (0x06, Asl, Zp, 5, false),
    (0x16, Asl, ZpX, 6, false),
    (0x0E, Asl, Abs, 6, false),
    (0x1E, Asl, AbsX, 7, false),
    (0x90, Bcc, Rel, 2, false),
    (0xB0, Bcs, Rel, 2, false),
    (0xF0, Beq, Rel, 2, false),
    (0x30, Bmi, Rel, 2, false),
    (0xD0, Bne, Rel, 2, false),
    (0x10, Bpl, Rel, 2, false),
    (0x50, Bvc, Rel, 2, false),
    (0x70, Bvs, Rel, 2, false),
    (0x24, Bit, Zp, 3, false),
    (0x2C, Bit, Abs, 4, false),
    (0x00, Brk, Imp, 7, false),
    (0x18, Clc, Imp, 2, false),
    (0xD8, Cld, Imp, 2, false),
    (0x58, Cli, Imp, 2, false),
    (0xB8, Clv, Imp, 2, false),
    (0xC9, Cmp, Imm, 2, false),
    (0xC5, Cmp, Zp, 3, false),
    (0xD5, Cmp, ZpX, 4, false),
    (0xCD, Cmp, Abs, 4, false),
    (0xDD, Cmp, AbsX, 4, true),
    (0xD9, Cmp, AbsY, 4, true),
    (0xC1, Cmp, IzX, 6, false),
    (0xD1, Cmp, IzY, 5, true),
    (0xE0, Cpx, Imm, 2, false),
    (0xE4, Cpx, Zp, 3, false),
    (0xEC, Cpx, Abs, 4, false),
    (0xC0, Cpy, Imm, 2, false),
    (0xC4, Cpy, Zp, 3, false),
    (0xCC, Cpy, Abs, 4, false),
    (0xC6, Dec, Zp, 5, false),
    (0xD6, Dec, ZpX, 6, false),
    (0xCE, Dec, Abs, 6, false),
    (0xDE, Dec, AbsX, 7, false),
    (0xCA, Dex, Imp, 2, false),
    (0x88, Dey, Imp, 2, false),
    (0x49, Eor, Imm, 2, false),
    (0x45, Eor, Zp, 3, false),
    (0x55, Eor, ZpX, 4, false),
    (0x4D, Eor, Abs, 4, false),
    (0x5D, Eor, AbsX, 4, true),
    (0x59, Eor, AbsY, 4, true),
    (0x41, Eor, IzX, 6, false),
    (0x51, Eor, IzY, 5, true),
    (0xE6, Inc, Zp, 5, false),
    (0xF6, Inc, ZpX, 6, false),
    (0xEE, Inc, Abs, 6, false),
    (0xFE, Inc, AbsX, 7, false),
    (0xE8, Inx, Imp, 2, false),
    (0xC8, Iny, Imp, 2, false),
    (0x4C, Jmp, Abs, 3, false),
    (0x6C, Jmp, Ind, 5, false),
    (0x20, Jsr, Abs, 6, false),
    (0xA9, Lda, Imm, 2, false),
    (0xA5, Lda, Zp, 3, false),
    (0xB5, Lda, ZpX, 4, false),
    (0xAD, Lda, Abs, 4, false),
    (0xBD, Lda, AbsX, 4, true),
    (0xB9, Lda, AbsY, 4, true),
    (0xA1, Lda, IzX, 6, false),
    (0xB1, Lda, IzY, 5, true),
    (0xA2, Ldx, Imm, 2, false),
    (0xA6, Ldx, Zp, 3, false),
    (0xB6, Ldx, ZpY, 4, false),
    (0xAE, Ldx, Abs, 4, false),
    (0xBE, Ldx, AbsY, 4, true),
    (0xA0, Ldy, Imm, 2, false),
    (0xA4, Ldy, Zp, 3, false),
    (0xB4, Ldy, ZpX, 4, false),
    (0xAC, Ldy, Abs, 4, false),
    (0xBC, Ldy, AbsX, 4, true),
    (0x4A, Lsr, Acc, 2, false),
    (0x46, Lsr, Zp, 5, false),
    (0x56, Lsr, ZpX, 6, false),
    (0x4E, Lsr, Abs, 6, false),
    (0x5E, Lsr, AbsX, 7, false),
    (0xEA, Nop, Imp, 2, false),
    (0x09, Ora, Imm, 2, false),
    (0x05, Ora, Zp, 3, false),
    (0x15, Ora, ZpX, 4, false),
    (0x0D, Ora, Abs, 4, false),
    (0x1D, Ora, AbsX, 4, true),
    (0x19, Ora, AbsY, 4, true),
    (0x01, Ora, IzX, 6, false),
    (0x11, Ora, IzY, 5, true),
    (0x48, Pha, Imp, 3, false),
    (0x08, Php, Imp, 3, false),
    (0x68, Pla, Imp, 4, false),
    (0x28, Plp, Imp, 4, false),
    (0x2A, Rol, Acc, 2, false),
    (0x26, Rol, Zp, 5, false),
    (0x36, Rol, ZpX, 6, false),
    (0x2E, Rol, Abs, 6, false),
    (0x3E, Rol, AbsX, 7, false),
    (0x6A, Ror, Acc, 2, false),
    (0x66, Ror, Zp, 5, false),
    (0x76, Ror, ZpX, 6, false),
    (0x6E, Ror, Abs, 6, false),
    (0x7E, Ror, AbsX, 7, false),
    (0x40, Rti, Imp, 6, false),
    (0x60, Rts, Imp, 6, false),
    (0xE9, Sbc, Imm, 2, false),
    (0xE5, Sbc, Zp, 3, false),
    (0xF5, Sbc, ZpX, 4, false),
    (0xED, Sbc, Abs, 4, false),
    (0xFD, Sbc, AbsX, 4, true),
    (0xF9, Sbc, AbsY, 4, true),
    (0xE1, Sbc, IzX, 6, false),
    (0xF1, Sbc, IzY, 5, true),
    (0x38, Sec, Imp, 2, false),
    (0xF8, Sed, Imp, 2, false),
    (0x78, Sei, Imp, 2, false),
    (0x85, Sta, Zp, 3, false),
    (0x95, Sta, ZpX, 4, false),
    (0x8D, Sta, Abs, 4, false),
    (0x9D, Sta, AbsX, 5, false),
    (0x99, Sta, AbsY, 5, false),
    (0x81, Sta, IzX, 6, false),
    (0x91, Sta, IzY, 6, false),
    (0x86, Stx, Zp, 3, false),
    (0x96, Stx, ZpY, 4, false),
    (0x8E, Stx, Abs, 4, false),
    (0x84, Sty, Zp, 3, false),
    (0x94, Sty, ZpX, 4, false),
    (0x8C, Sty, Abs, 4, false),
    (0xAA, Tax, Imp, 2, false),
    (0xA8, Tay, Imp, 2, false),
    (0xBA, Tsx, Imp, 2, false),
    (0x8A, Txa, Imp, 2, false),
    (0x9A, Txs, Imp, 2, false),
    (0x98, Tya, Imp, 2, false),
];

/// Opcode table of the NMOS 6502.
pub static NMOS_6502: [Option<OpInfo>; 256] = build(&NMOS_6502_LIST);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nmos_table_has_151_distinct_opcodes() {
        let mut seen = [false; 256];
        for (opcode, ..) in NMOS_6502_LIST {
            assert!(!seen[usize::from(opcode)], "opcode ${opcode:02X} twice");
            seen[usize::from(opcode)] = true;
        }
        assert_eq!(NMOS_6502.iter().filter(|op| op.is_some()).count(), 151);
    }

    #[test]
    fn table_entries_match_the_list() {
        let lda_abs_x = NMOS_6502[0xBD].unwrap();
        assert_eq!(lda_abs_x.mnemonic, Mnemonic::Lda);
        assert_eq!(lda_abs_x.mode, AddressingMode::AbsoluteX);
        assert_eq!(lda_abs_x.cycles, 4);
        assert!(lda_abs_x.page_penalty);
        assert!(NMOS_6502[0x02].is_none(), "$02 is undocumented");
        assert!(NMOS_6502[0xFF].is_none(), "$FF is undocumented");
    }

    #[test]
    fn operand_lengths() {
        assert_eq!(AddressingMode::Implied.operand_len(), 0);
        assert_eq!(AddressingMode::Accumulator.operand_len(), 0);
        assert_eq!(AddressingMode::Immediate.operand_len(), 1);
        assert_eq!(AddressingMode::Relative.operand_len(), 1);
        assert_eq!(AddressingMode::IndirectIndexedY.operand_len(), 1);
        assert_eq!(AddressingMode::Absolute.operand_len(), 2);
        assert_eq!(AddressingMode::Indirect.operand_len(), 2);
    }

    #[test]
    fn mnemonic_names_are_upper_case() {
        assert_eq!(Mnemonic::Lda.as_str(), "LDA");
        assert_eq!(Mnemonic::Tya.as_str(), "TYA");
    }
}
