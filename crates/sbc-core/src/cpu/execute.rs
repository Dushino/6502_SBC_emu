//! Execution of single instructions: addressing modes, arithmetic and the
//! instruction semantics.

use super::opcodes::{AddressingMode, Mnemonic, OpInfo};
use super::{Cpu, CpuBus, Halt, flags, read_word, vectors};

/// Whether two addresses lie in different pages.
fn page_crossed(a: u16, b: u16) -> bool {
    a & 0xFF00 != b & 0xFF00
}

impl Cpu {
    /// Executes the instruction described by `info`; the program counter
    /// points just after the opcode. Returns the cycles taken.
    pub(super) fn execute(&mut self, bus: &mut impl CpuBus, info: OpInfo) -> u32 {
        use Mnemonic::*;
        let mut cycles = u32::from(info.cycles);
        let mode = info.mode;

        match info.mnemonic {
            // Loads and stores
            Lda => {
                let (value, extra) = self.load(bus, info);
                self.a = value;
                self.set_nz(value);
                cycles += extra;
            }
            Ldx => {
                let (value, extra) = self.load(bus, info);
                self.x = value;
                self.set_nz(value);
                cycles += extra;
            }
            Ldy => {
                let (value, extra) = self.load(bus, info);
                self.y = value;
                self.set_nz(value);
                cycles += extra;
            }
            Sta => self.store(bus, mode, self.a),
            Stx => self.store(bus, mode, self.x),
            Sty => self.store(bus, mode, self.y),

            // Transfers
            Tax => {
                self.x = self.a;
                self.set_nz(self.x);
            }
            Tay => {
                self.y = self.a;
                self.set_nz(self.y);
            }
            Txa => {
                self.a = self.x;
                self.set_nz(self.a);
            }
            Tya => {
                self.a = self.y;
                self.set_nz(self.a);
            }
            Tsx => {
                self.x = self.s;
                self.set_nz(self.x);
            }
            Txs => self.s = self.x,

            // Stack
            Pha => self.push(bus, self.a),
            Php => self.push(bus, self.p | flags::B | flags::U),
            Pla => {
                self.a = self.pull(bus);
                self.set_nz(self.a);
            }
            Plp => self.p = self.pull(bus) & !(flags::B | flags::U),

            // Logic and arithmetic
            And => {
                let (value, extra) = self.load(bus, info);
                self.a &= value;
                self.set_nz(self.a);
                cycles += extra;
            }
            Ora => {
                let (value, extra) = self.load(bus, info);
                self.a |= value;
                self.set_nz(self.a);
                cycles += extra;
            }
            Eor => {
                let (value, extra) = self.load(bus, info);
                self.a ^= value;
                self.set_nz(self.a);
                cycles += extra;
            }
            Bit => {
                let (value, extra) = self.load(bus, info);
                self.set_flag(flags::Z, self.a & value == 0);
                // BIT #imm (65C02) changes only Z.
                if mode != AddressingMode::Immediate {
                    self.set_flag(flags::N, value & 0x80 != 0);
                    self.set_flag(flags::V, value & 0x40 != 0);
                }
                cycles += extra;
            }
            Adc => {
                let (value, extra) = self.load(bus, info);
                self.adc(value);
                cycles += extra + self.decimal_cycle();
            }
            Sbc => {
                let (value, extra) = self.load(bus, info);
                self.sbc(value);
                cycles += extra + self.decimal_cycle();
            }
            Cmp => {
                let (value, extra) = self.load(bus, info);
                self.compare(self.a, value);
                cycles += extra;
            }
            Cpx => {
                let (value, _) = self.load(bus, info);
                self.compare(self.x, value);
            }
            Cpy => {
                let (value, _) = self.load(bus, info);
                self.compare(self.y, value);
            }

            // Increments and decrements
            Inc => {
                cycles += self.modify(bus, info, |cpu, value| {
                    let result = value.wrapping_add(1);
                    cpu.set_nz(result);
                    result
                })
            }
            Dec => {
                cycles += self.modify(bus, info, |cpu, value| {
                    let result = value.wrapping_sub(1);
                    cpu.set_nz(result);
                    result
                })
            }
            Inx => {
                self.x = self.x.wrapping_add(1);
                self.set_nz(self.x);
            }
            Iny => {
                self.y = self.y.wrapping_add(1);
                self.set_nz(self.y);
            }
            Dex => {
                self.x = self.x.wrapping_sub(1);
                self.set_nz(self.x);
            }
            Dey => {
                self.y = self.y.wrapping_sub(1);
                self.set_nz(self.y);
            }

            // Shifts and rotations
            Asl => {
                cycles += self.modify(bus, info, |cpu, value| {
                    cpu.set_flag(flags::C, value & 0x80 != 0);
                    let result = value << 1;
                    cpu.set_nz(result);
                    result
                })
            }
            Lsr => {
                cycles += self.modify(bus, info, |cpu, value| {
                    cpu.set_flag(flags::C, value & 0x01 != 0);
                    let result = value >> 1;
                    cpu.set_nz(result);
                    result
                })
            }
            Rol => {
                cycles += self.modify(bus, info, |cpu, value| {
                    let carry_in = cpu.p & flags::C;
                    cpu.set_flag(flags::C, value & 0x80 != 0);
                    let result = (value << 1) | carry_in;
                    cpu.set_nz(result);
                    result
                })
            }
            Ror => {
                cycles += self.modify(bus, info, |cpu, value| {
                    let carry_in = (cpu.p & flags::C) << 7;
                    cpu.set_flag(flags::C, value & 0x01 != 0);
                    let result = (value >> 1) | carry_in;
                    cpu.set_nz(result);
                    result
                })
            }

            // Jumps and subroutines
            Jmp => self.pc = self.effective_address(bus, mode).0,
            Jsr => {
                // The real chip reads the low byte, pushes the return
                // address and only then reads the high byte.
                let low = self.fetch(bus);
                self.push_word(bus, self.pc);
                let high = bus.fetch(self.pc);
                self.pc = u16::from_le_bytes([low, high]);
            }
            Rts => {
                let low = self.pull(bus);
                let high = self.pull(bus);
                self.pc = u16::from_le_bytes([low, high]).wrapping_add(1);
            }
            Rti => {
                self.p = self.pull(bus) & !(flags::B | flags::U);
                let low = self.pull(bus);
                let high = self.pull(bus);
                self.pc = u16::from_le_bytes([low, high]);
            }
            Brk => {
                // The byte after BRK is skipped (signature byte).
                self.pc = self.pc.wrapping_add(1);
                self.push_word(bus, self.pc);
                self.push(bus, self.p | flags::B | flags::U);
                self.p |= flags::I;
                if self.kind.is_cmos() {
                    self.p &= !flags::D;
                }
                self.pc = read_word(bus, vectors::IRQ);
            }

            // Branches
            Bcc => cycles += self.branch(bus, self.p & flags::C == 0),
            Bcs => cycles += self.branch(bus, self.p & flags::C != 0),
            Bne => cycles += self.branch(bus, self.p & flags::Z == 0),
            Beq => cycles += self.branch(bus, self.p & flags::Z != 0),
            Bpl => cycles += self.branch(bus, self.p & flags::N == 0),
            Bmi => cycles += self.branch(bus, self.p & flags::N != 0),
            Bvc => cycles += self.branch(bus, self.p & flags::V == 0),
            Bvs => cycles += self.branch(bus, self.p & flags::V != 0),

            // Flags
            Clc => self.p &= !flags::C,
            Sec => self.p |= flags::C,
            Cli => self.p &= !flags::I,
            Sei => self.p |= flags::I,
            Cld => self.p &= !flags::D,
            Sed => self.p |= flags::D,
            Clv => self.p &= !flags::V,

            Nop => {}

            // 65C02 additions
            Bra => cycles += self.branch(bus, true),
            Phx => self.push(bus, self.x),
            Phy => self.push(bus, self.y),
            Plx => {
                self.x = self.pull(bus);
                self.set_nz(self.x);
            }
            Ply => {
                self.y = self.pull(bus);
                self.set_nz(self.y);
            }
            Stz => self.store(bus, mode, 0),
            Tsb => {
                cycles += self.modify(bus, info, |cpu, value| {
                    cpu.set_flag(flags::Z, cpu.a & value == 0);
                    value | cpu.a
                });
            }
            Trb => {
                cycles += self.modify(bus, info, |cpu, value| {
                    cpu.set_flag(flags::Z, cpu.a & value == 0);
                    value & !cpu.a
                });
            }
            Rmb(bit) => {
                self.modify(bus, info, |_, value| value & !(1 << bit));
            }
            Smb(bit) => {
                self.modify(bus, info, |_, value| value | (1 << bit));
            }
            Bbr(bit) => cycles += self.branch_on_bit(bus, bit, false),
            Bbs(bit) => cycles += self.branch_on_bit(bus, bit, true),
            Wai => self.halt = Some(Halt::Waiting),
            Stp => self.halt = Some(Halt::Stopped),
        }
        cycles
    }

    /// The extra cycle of `ADC` and `SBC` in decimal mode on the 65C02.
    fn decimal_cycle(&self) -> u32 {
        u32::from(self.kind.is_cmos() && self.p & flags::D != 0)
    }

    /// `BBR`/`BBS`: tests bit `bit` of a zero-page byte and branches when
    /// it equals `set`. Returns the extra cycles of the branch.
    fn branch_on_bit(&mut self, bus: &mut impl CpuBus, bit: u8, set: bool) -> u32 {
        let address = u16::from(self.fetch(bus));
        let value = bus.read(address);
        self.branch(bus, (value >> bit) & 1 == u8::from(set))
    }

    /// Reads the byte at PC and advances PC.
    fn fetch(&mut self, bus: &mut impl CpuBus) -> u8 {
        let value = bus.fetch(self.pc);
        self.pc = self.pc.wrapping_add(1);
        value
    }

    /// Reads the word at PC and advances PC by two.
    fn fetch_word(&mut self, bus: &mut impl CpuBus) -> u16 {
        let low = self.fetch(bus);
        let high = self.fetch(bus);
        u16::from_le_bytes([low, high])
    }

    /// Reads a pointer from the zero page; the high byte wraps within it.
    fn zero_page_pointer(bus: &mut impl CpuBus, address: u8) -> u16 {
        let low = bus.read(u16::from(address));
        let high = bus.read(u16::from(address.wrapping_add(1)));
        u16::from_le_bytes([low, high])
    }

    /// Computes the effective address of a memory operand and consumes the
    /// operand bytes. Also reports whether indexing crossed a page.
    fn effective_address(&mut self, bus: &mut impl CpuBus, mode: AddressingMode) -> (u16, bool) {
        use AddressingMode::*;
        match mode {
            Immediate => {
                let address = self.pc;
                self.pc = self.pc.wrapping_add(1);
                (address, false)
            }
            ZeroPage => (u16::from(self.fetch(bus)), false),
            ZeroPageX => (u16::from(self.fetch(bus).wrapping_add(self.x)), false),
            ZeroPageY => (u16::from(self.fetch(bus).wrapping_add(self.y)), false),
            Absolute => (self.fetch_word(bus), false),
            AbsoluteX => {
                let base = self.fetch_word(bus);
                let address = base.wrapping_add(u16::from(self.x));
                (address, page_crossed(base, address))
            }
            AbsoluteY => {
                let base = self.fetch_word(bus);
                let address = base.wrapping_add(u16::from(self.y));
                (address, page_crossed(base, address))
            }
            Indirect => {
                let pointer = self.fetch_word(bus);
                let low = bus.read(pointer);
                let high_address = if self.kind.is_cmos() {
                    pointer.wrapping_add(1)
                } else {
                    // NMOS bug: the high byte comes from the same page.
                    (pointer & 0xFF00) | (pointer.wrapping_add(1) & 0x00FF)
                };
                let high = bus.read(high_address);
                (u16::from_le_bytes([low, high]), false)
            }
            ZeroPageIndirect => {
                let pointer = self.fetch(bus);
                (Self::zero_page_pointer(bus, pointer), false)
            }
            AbsoluteIndexedIndirect => {
                let pointer = self.fetch_word(bus).wrapping_add(u16::from(self.x));
                (read_word(bus, pointer), false)
            }
            IndexedIndirectX => {
                let pointer = self.fetch(bus).wrapping_add(self.x);
                (Self::zero_page_pointer(bus, pointer), false)
            }
            IndirectIndexedY => {
                let pointer = self.fetch(bus);
                let base = Self::zero_page_pointer(bus, pointer);
                let address = base.wrapping_add(u16::from(self.y));
                (address, page_crossed(base, address))
            }
            Implied | Accumulator | Relative | ZeroPageRelative => {
                unreachable!("{mode:?} has no effective address")
            }
        }
    }

    /// Reads the operand; returns it and the extra cycle for a page
    /// crossing, if the instruction has that penalty.
    fn load(&mut self, bus: &mut impl CpuBus, info: OpInfo) -> (u8, u32) {
        let (address, crossed) = self.effective_address(bus, info.mode);
        let extra = u32::from(info.page_penalty && crossed);
        let value = if info.mode == AddressingMode::Immediate {
            bus.fetch(address)
        } else {
            bus.read(address)
        };
        (value, extra)
    }

    fn store(&mut self, bus: &mut impl CpuBus, mode: AddressingMode, value: u8) {
        let (address, _) = self.effective_address(bus, mode);
        bus.write(address, value);
    }

    /// Read-modify-write on the accumulator or a memory operand; returns
    /// the extra cycle for a page crossing, if the instruction has it.
    fn modify(
        &mut self,
        bus: &mut impl CpuBus,
        info: OpInfo,
        operation: impl FnOnce(&mut Self, u8) -> u8,
    ) -> u32 {
        if info.mode == AddressingMode::Accumulator {
            let value = self.a;
            self.a = operation(self, value);
            0
        } else {
            let (address, crossed) = self.effective_address(bus, info.mode);
            let value = bus.read(address);
            let result = operation(self, value);
            bus.write(address, result);
            u32::from(info.page_penalty && crossed)
        }
    }

    /// Conditional branch; returns the extra cycles (1 when taken, 2 when
    /// taken to another page).
    fn branch(&mut self, bus: &mut impl CpuBus, condition: bool) -> u32 {
        let offset = self.fetch(bus) as i8;
        if !condition {
            return 0;
        }
        let from = self.pc;
        self.pc = from.wrapping_add_signed(i16::from(offset));
        if page_crossed(from, self.pc) { 2 } else { 1 }
    }

    fn set_flag(&mut self, flag: u8, on: bool) {
        if on {
            self.p |= flag;
        } else {
            self.p &= !flag;
        }
    }

    fn set_nz(&mut self, value: u8) {
        self.set_flag(flags::Z, value == 0);
        self.set_flag(flags::N, value & 0x80 != 0);
    }

    fn compare(&mut self, register: u8, value: u8) {
        self.set_flag(flags::C, register >= value);
        self.set_nz(register.wrapping_sub(value));
    }

    fn adc(&mut self, value: u8) {
        if self.p & flags::D == 0 {
            self.adc_binary(value);
        } else if self.kind.is_cmos() {
            self.adc_decimal_cmos(value);
        } else {
            self.adc_decimal_nmos(value);
        }
    }

    fn sbc(&mut self, value: u8) {
        if self.p & flags::D == 0 {
            self.adc_binary(!value);
        } else if self.kind.is_cmos() {
            self.sbc_decimal_cmos(value);
        } else {
            self.sbc_decimal_nmos(value);
        }
    }

    /// Binary addition with carry; sets N, V, Z, C.
    fn adc_binary(&mut self, value: u8) {
        let carry = u16::from(self.p & flags::C);
        let sum = u16::from(self.a) + u16::from(value) + carry;
        let result = sum as u8;
        self.set_flag(flags::C, sum > 0xFF);
        self.set_flag(
            flags::V,
            (!(self.a ^ value) & (self.a ^ result) & 0x80) != 0,
        );
        self.set_nz(result);
        self.a = result;
    }

    /// Decimal addition of the NMOS 6502, including its flag behaviour for
    /// all inputs (also invalid BCD). Z comes from the binary sum, N and V
    /// from the intermediate result before the high-digit correction.
    /// Algorithm from Bruce Clark, "Decimal Mode", appendix A, 6502.org.
    fn adc_decimal_nmos(&mut self, value: u8) {
        let a = self.a;
        let carry = u16::from(self.p & flags::C);

        let binary = (u16::from(a) + u16::from(value) + carry) as u8;

        let mut low = u16::from(a & 0x0F) + u16::from(value & 0x0F) + carry;
        if low >= 0x0A {
            low = ((low + 0x06) & 0x0F) + 0x10;
        }
        let mut sum = u16::from(a & 0xF0) + u16::from(value & 0xF0) + low;
        let signed = i16::from((a & 0xF0) as i8) + i16::from((value & 0xF0) as i8) + low as i16;
        self.set_flag(flags::N, sum & 0x80 != 0);
        self.set_flag(flags::V, !(-128..=127).contains(&signed));
        if sum >= 0xA0 {
            sum += 0x60;
        }
        self.set_flag(flags::C, sum >= 0x100);
        self.set_flag(flags::Z, binary == 0);
        self.a = sum as u8;
    }

    /// Decimal subtraction of the NMOS 6502: the flags are those of the
    /// binary subtraction, only the accumulator is corrected.
    /// Algorithm from Bruce Clark, "Decimal Mode", appendix A, 6502.org.
    fn sbc_decimal_nmos(&mut self, value: u8) {
        let a = self.a;
        let carry = i16::from(self.p & flags::C);

        let mut low = i16::from(a & 0x0F) - i16::from(value & 0x0F) + carry - 1;
        if low < 0 {
            low = ((low - 0x06) & 0x0F) - 0x10;
        }
        let mut result = i16::from(a & 0xF0) - i16::from(value & 0xF0) + low;
        if result < 0 {
            result -= 0x60;
        }

        self.adc_binary(!value);
        self.a = result as u8;
    }

    /// Decimal addition of the 65C02: accumulator and C as on the 6502, V
    /// from the intermediate result, N and Z from the final accumulator.
    /// Algorithm from Bruce Clark, "Decimal Mode", appendix A, 6502.org.
    fn adc_decimal_cmos(&mut self, value: u8) {
        let a = self.a;
        let carry = u16::from(self.p & flags::C);

        let mut low = u16::from(a & 0x0F) + u16::from(value & 0x0F) + carry;
        if low >= 0x0A {
            low = ((low + 0x06) & 0x0F) + 0x10;
        }
        let mut sum = u16::from(a & 0xF0) + u16::from(value & 0xF0) + low;
        let signed = i16::from((a & 0xF0) as i8) + i16::from((value & 0xF0) as i8) + low as i16;
        self.set_flag(flags::V, !(-128..=127).contains(&signed));
        if sum >= 0xA0 {
            sum += 0x60;
        }
        self.set_flag(flags::C, sum >= 0x100);
        self.a = sum as u8;
        self.set_nz(self.a);
    }

    /// Decimal subtraction of the 65C02: V and C as in binary subtraction,
    /// N and Z from the corrected accumulator.
    /// Algorithm from Bruce Clark, "Decimal Mode", appendix A, 6502.org.
    fn sbc_decimal_cmos(&mut self, value: u8) {
        let a = i16::from(self.a);
        let b = i16::from(value);
        let carry = i16::from(self.p & flags::C);

        let low = (a & 0x0F) - (b & 0x0F) + carry - 1;
        let mut result = a - b + carry - 1;
        if result < 0 {
            result -= 0x60;
        }
        if low < 0 {
            result -= 0x06;
        }

        self.adc_binary(!value);
        self.a = result as u8;
        self.set_nz(self.a);
    }
}
