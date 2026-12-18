//! The trace panel (specification, section 9.5): the last executed
//! instructions and interrupts with the registers before them, newest at
//! the bottom.

use dear_imgui_rs::{ListClipper, TableColumnFlags, TableFlags, Ui, WindowKey};
use sbc_core::cpu::{CpuKind, InterruptKind};
use sbc_core::debugger::{Trace, TraceKind};
use sbc_core::formats::Labels;

use crate::panel;
use crate::registers_panel::flags_text;
use crate::session::Session;
use crate::status::{format_address, format_cycles};

/// One row of the trace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraceRow {
    /// Cycle count when the step began.
    pub cycle: String,
    /// The selected bank, if there is `MBANK`.
    pub bank: String,
    /// The PC with its label.
    pub pc: String,
    /// A, X, Y and S before the step.
    pub registers: String,
    /// The flags before the step.
    pub flags: String,
    /// The instruction or the interrupt.
    pub text: String,
}

/// The rows of a trace, oldest first.
pub fn rows(trace: &Trace, kind: CpuKind, labels: &Labels) -> Vec<TraceRow> {
    trace
        .iter()
        .map(|entry| {
            let registers = entry.registers;
            TraceRow {
                cycle: format_cycles(entry.cycle),
                bank: entry.bank.map_or(String::new(), |bank| bank.to_string()),
                pc: format_address(registers.pc, labels),
                registers: format!(
                    "{:02X} {:02X} {:02X} {:02X}",
                    registers.a, registers.x, registers.y, registers.s
                ),
                flags: flags_text(registers.p),
                text: match entry.kind {
                    TraceKind::Instruction { .. } => entry
                        .instruction(kind)
                        .map_or(String::new(), |instruction| instruction.text(labels)),
                    TraceKind::Interrupt(InterruptKind::Irq) => "-> IRQ".to_string(),
                    TraceKind::Interrupt(InterruptKind::Nmi) => "-> NMI".to_string(),
                },
            }
        })
        .collect()
}

/// The panel and what it remembers between frames.
pub struct TracePanel {
    /// Whether the panel is shown.
    pub open: bool,
    key: WindowKey,
    /// The newest entry shown in the last frame (cycle): a newer one
    /// scrolls the table down.
    newest: Option<u64>,
}

impl Default for TracePanel {
    fn default() -> Self {
        Self {
            open: true,
            key: panel::key("trace", "Trace"),
            newest: None,
        }
    }
}

impl TracePanel {
    /// Its identity in the layout.
    pub fn key(&self) -> &WindowKey {
        &self.key
    }

    /// Draws the panel.
    pub fn draw(&mut self, ui: &Ui, session: &mut Session) {
        if !self.open {
            return;
        }
        let Self { open, key, newest } = self;
        panel::window(ui, key, open).build(|| {
            if ui.button("Clear##trace") {
                session.debugger_mut().trace_mut().clear();
            }
            ui.same_line();
            let trace = session.debugger().trace();
            ui.text(format!(
                "last {} of {} steps",
                trace.len(),
                trace.capacity()
            ));
            let kind = session.machine().cpu().kind();
            let rows = rows(trace, kind, session.labels());
            let flags = TableFlags::SCROLL_Y
                | TableFlags::ROW_BG
                | TableFlags::BORDERS
                | TableFlags::RESIZABLE;
            let Some(_table) = ui.begin_table_with_flags("trace", 6, flags) else {
                return;
            };
            ui.table_setup_scroll_freeze(0, 1);
            for (name, width) in [
                ("Cycle", 100.0),
                ("Bank", 36.0),
                ("PC", 150.0),
                ("A  X  Y  S", 90.0),
                ("Flags", 70.0),
            ] {
                ui.table_setup_column_fixed_width(
                    name,
                    TableColumnFlags::NONE,
                    panel::px(ui, width),
                );
            }
            ui.table_setup_column("Instruction", TableColumnFlags::NONE, None);
            ui.table_headers_row();
            // The rows in the font of the values.
            let _values = panel::values_font(ui);
            let mut clipper = ListClipper::new(rows.len()).begin(ui);
            while clipper.step() {
                for row in &rows[clipper.display_start()..clipper.display_end()] {
                    ui.table_next_row();
                    for cell in [
                        &row.cycle,
                        &row.bank,
                        &row.pc,
                        &row.registers,
                        &row.flags,
                        &row.text,
                    ] {
                        ui.table_next_column();
                        ui.text(cell);
                    }
                }
            }
            let last = trace.iter().last().map(|entry| entry.cycle);
            if last != *newest {
                ui.set_scroll_here_y(1.0);
                *newest = last;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use sbc_core::cpu::Registers;
    use sbc_core::debugger::TraceEntry;

    use super::*;

    #[test]
    fn rows_of_instructions_and_interrupts() {
        let mut trace = Trace::new(10);
        let registers = Registers {
            a: 0x41,
            x: 0x02,
            y: 0x03,
            s: 0xFD,
            p: 0x24,
            pc: 0x8400,
        };
        trace.push(TraceEntry {
            cycle: 1234,
            registers,
            bank: Some(2),
            kind: TraceKind::Instruction {
                bytes: [0x20, 0xA5, 0x84],
            },
        });
        trace.push(TraceEntry {
            cycle: 1240,
            registers: Registers {
                pc: 0x84A5,
                ..registers
            },
            bank: None,
            kind: TraceKind::Interrupt(InterruptKind::Irq),
        });
        let mut labels = Labels::new();
        labels.add("_VGA_INIT", 0x84A5);
        let rows = rows(&trace, CpuKind::Wdc65c02, &labels);
        assert_eq!(
            rows[0],
            TraceRow {
                cycle: "1 234".to_string(),
                bank: "2".to_string(),
                pc: "$8400".to_string(),
                registers: "41 02 03 FD".to_string(),
                flags: "nv-bdIzc".to_string(),
                text: "JSR _VGA_INIT".to_string(),
            }
        );
        assert_eq!(rows[1].text, "-> IRQ");
        assert_eq!(rows[1].pc, "$84A5 _VGA_INIT");
        assert_eq!(rows[1].bank, "");
    }
}
