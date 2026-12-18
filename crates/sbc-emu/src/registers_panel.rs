//! The registers panel (specification, section 9.5): A, X, Y, S, PC and the
//! flags, editable while paused; the cycle counter and the stopwatch.

use dear_imgui_rs::{Ui, WindowKey};
use sbc_core::cpu::{Registers, flags};
use sbc_core::debugger::Stopwatch;

use crate::panel::{self, Editing, Input, parse_hex};
use crate::session::Session;
use crate::status::{format_address, format_cycles};
use crate::theme::palette;

/// A register of the CPU.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Register {
    /// Accumulator.
    A,
    /// Index register X.
    X,
    /// Index register Y.
    Y,
    /// Stack pointer.
    S,
    /// Program counter.
    Pc,
    /// Processor status.
    P,
}

impl Register {
    /// All registers, in the order shown.
    pub const ALL: [Register; 6] = [
        Register::A,
        Register::X,
        Register::Y,
        Register::S,
        Register::Pc,
        Register::P,
    ];

    /// The name shown.
    pub fn name(self) -> &'static str {
        match self {
            Register::A => "A",
            Register::X => "X",
            Register::Y => "Y",
            Register::S => "S",
            Register::Pc => "PC",
            Register::P => "P",
        }
    }

    fn get(self, registers: &Registers) -> u16 {
        match self {
            Register::A => registers.a.into(),
            Register::X => registers.x.into(),
            Register::Y => registers.y.into(),
            Register::S => registers.s.into(),
            Register::Pc => registers.pc,
            Register::P => registers.p.into(),
        }
    }

    fn max(self) -> u32 {
        if self == Register::Pc { 0xFFFF } else { 0xFF }
    }
}

/// The value of a register in hexadecimal, e.g. `41` or `8524`.
pub fn value_text(register: Register, registers: &Registers) -> String {
    let value = register.get(registers);
    if register == Register::Pc {
        format!("{value:04X}")
    } else {
        format!("{value:02X}")
    }
}

/// The registers with `register` set to the hexadecimal value `text`.
pub fn edit(mut registers: Registers, register: Register, text: &str) -> Result<Registers, String> {
    let value = parse_hex(text, register.max())?;
    match register {
        Register::A => registers.a = value as u8,
        Register::X => registers.x = value as u8,
        Register::Y => registers.y = value as u8,
        Register::S => registers.s = value as u8,
        Register::Pc => registers.pc = value as u16,
        Register::P => registers.p = value as u8,
    }
    Ok(registers)
}

/// The flags of P from bit 7 to bit 0, with whether they can be changed
/// (the unused bit 5 and B exist only on the stack).
pub const FLAGS: [(char, u8, bool); 8] = [
    ('N', flags::N, true),
    ('V', flags::V, true),
    ('-', flags::U, false),
    ('B', flags::B, false),
    ('D', flags::D, true),
    ('I', flags::I, true),
    ('Z', flags::Z, true),
    ('C', flags::C, true),
];

/// The flags as letters: upper case when set, lower case when clear, e.g.
/// `nv-bdIzc`; the unused bit as `-`.
pub fn flags_text(p: u8) -> String {
    FLAGS
        .iter()
        .map(|&(letter, mask, _)| match letter {
            '-' => '-',
            _ if p & mask != 0 => letter,
            _ => letter.to_ascii_lowercase(),
        })
        .collect()
}

/// Microseconds with three decimals and grouped thousands, e.g.
/// `10 000.000 µs`.
pub fn format_micros(cycles: u64, clock_hz: u64) -> String {
    let micros = Stopwatch::micros(cycles, clock_hz);
    let whole = micros.trunc() as u64;
    let thousandths = ((micros - micros.trunc()) * 1000.0).round() as u64;
    let (whole, thousandths) = if thousandths == 1000 {
        (whole + 1, 0)
    } else {
        (whole, thousandths)
    };
    format!("{}.{thousandths:03} µs", format_cycles(whole))
}

/// The panel and what it remembers between frames.
pub struct RegistersPanel {
    /// Whether the panel is shown.
    pub open: bool,
    key: WindowKey,
    editing: Option<Editing<Register>>,
    error: Option<String>,
}

impl Default for RegistersPanel {
    fn default() -> Self {
        Self {
            open: true,
            key: panel::key("registers", "Registers"),
            editing: None,
            error: None,
        }
    }
}

impl RegistersPanel {
    /// Its identity in the layout.
    pub fn key(&self) -> &WindowKey {
        &self.key
    }

    /// Draws the panel.
    pub fn draw(&mut self, ui: &Ui, session: &mut Session) {
        if !self.open {
            return;
        }
        let Self {
            open,
            key,
            editing,
            error,
        } = self;
        panel::window(ui, key, open).build(|| {
            let paused = !session.is_running();
            if !paused {
                *editing = None;
            }
            let registers = session.machine().cpu().registers();
            // The registers and flags in the font of the values.
            let values = panel::values_font(ui);
            for register in Register::ALL {
                ui.text(format!("{:<2}", register.name()));
                ui.same_line();
                match editing {
                    Some(edit_state) if edit_state.cell == register => {
                        let width = if register == Register::Pc { 60.0 } else { 40.0 };
                        match panel::edit_field(ui, register.name(), edit_state, width) {
                            Input::Typing => {}
                            Input::Cancelled => *editing = None,
                            Input::Done => {
                                match edit(registers, register, &edit_state.text) {
                                    Ok(changed) => {
                                        session.set_registers(changed);
                                        *error = None;
                                    }
                                    Err(message) => *error = Some(message),
                                }
                                *editing = None;
                            }
                        }
                    }
                    _ => {
                        let text = value_text(register, &registers);
                        let _disabled = ui.begin_disabled_with_cond(!paused);
                        let width = ui.calc_text_size(&text)[0];
                        let clicked = ui
                            // `###`: the ID of the register, not of its value.
                            .selectable_config(format!("{text}###{}", register.name()))
                            .size([width, 0.0])
                            .build();
                        if clicked {
                            *editing = Some(Editing::new(register, text));
                        }
                    }
                }
                if register == Register::Pc {
                    ui.same_line();
                    ui.text_disabled(format_address(registers.pc, session.labels()));
                }
            }
            ui.separator();
            draw_flags(ui, session, registers, paused);
            drop(values);
            if let Some(message) = error {
                ui.text_colored(palette().error, message.as_str());
            }
            ui.separator();
            draw_cycles(ui, session);
        });
    }
}

/// The flags as check boxes.
/// The flags as a row of letters; a set flag is highlighted, a click
/// toggles it (while paused).
fn draw_flags(ui: &Ui, session: &mut Session, registers: Registers, paused: bool) {
    let width = ui.calc_text_size("W")[0];
    for (index, &(letter, mask, editable)) in FLAGS.iter().enumerate() {
        if index > 0 {
            ui.same_line();
        }
        let set = registers.p & mask != 0;
        let _disabled = ui.begin_disabled_with_cond(!paused || !editable);
        let clicked = ui
            // `###`: the letter's case shows the flag; the ID stays.
            .selectable_config(format!("{letter}###flag{index}"))
            .selected(set)
            .size([width, 0.0])
            .build();
        if clicked {
            let mut changed = registers;
            changed.p ^= mask;
            session.set_registers(changed);
        }
    }
}

/// The cycle counter and the stopwatch.
fn draw_cycles(ui: &Ui, session: &mut Session) {
    let cycles = session.machine().cycles();
    let elapsed = session.debugger().stopwatch().elapsed(cycles);
    {
        let _values = panel::values_font(ui);
        ui.text(format!("Cycles     {}", format_cycles(cycles)));
        ui.text(format!("Stopwatch  {}", format_cycles(elapsed)));
    }
    ui.same_line();
    if ui.small_button("Reset##stopwatch") {
        session.debugger_mut().stopwatch_mut().reset(cycles);
    }
    let _values = panel::values_font(ui);
    ui.text(format!(
        "           {}",
        format_micros(elapsed, session.clock_hz())
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn registers() -> Registers {
        Registers {
            a: 0x41,
            x: 0x00,
            y: 0xFF,
            s: 0xFD,
            p: 0x24,
            pc: 0x8524,
        }
    }

    #[test]
    fn values_in_hexadecimal() {
        let texts: Vec<String> = Register::ALL
            .iter()
            .map(|&register| value_text(register, &registers()))
            .collect();
        assert_eq!(texts, ["41", "00", "FF", "FD", "8524", "24"]);
    }

    #[test]
    fn editing_a_register() {
        let changed = edit(registers(), Register::X, "7f").unwrap();
        assert_eq!(changed.x, 0x7F);
        assert_eq!(changed.a, 0x41, "the others stay");
        assert_eq!(edit(registers(), Register::Pc, "$F000").unwrap().pc, 0xF000);
        assert_eq!(
            edit(registers(), Register::A, "100"),
            Err("$100 is too large (at most $FF)".to_string())
        );
        assert!(edit(registers(), Register::Pc, "10000").is_err());
    }

    #[test]
    fn flags_as_letters() {
        assert_eq!(flags_text(0x24), "nv-bdIzc");
        assert_eq!(flags_text(0xFF), "NV-BDIZC");
        assert_eq!(flags_text(0x00), "nv-bdizc");
        let editable: Vec<char> = FLAGS
            .iter()
            .filter(|(_, _, editable)| *editable)
            .map(|(letter, _, _)| *letter)
            .collect();
        assert_eq!(editable, ['N', 'V', 'D', 'I', 'Z', 'C']);
    }

    #[test]
    fn microseconds() {
        assert_eq!(format_micros(61_250, 6_125_000), "10 000.000 µs");
        assert_eq!(format_micros(1, 6_125_000), "0.163 µs");
        assert_eq!(format_micros(3, 1_000_000), "3.000 µs");
        assert_eq!(format_micros(0, 1_000_000), "0.000 µs");
    }
}
