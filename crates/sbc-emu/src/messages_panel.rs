//! The messages panel (specification, sections 9.3 and 9.5): warnings and
//! errors with the PC, the address and the cycle count, and the settings of
//! the automatic stops and warnings.

use dear_imgui_rs::{TableColumnFlags, TableColumnWidth, TableFlags, TreeNodeFlags, Ui, WindowKey};
use sbc_core::debugger::{Debugger, Event, EventSetting, Messages};
use sbc_core::formats::Labels;

use crate::platform::PANEL_MIN_SIZE;
use crate::status::{format_address, format_cycles};

/// One row of the messages table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageRow {
    /// Cycle count when it (first) happened.
    pub cycle: String,
    /// The instruction that caused it, with its label.
    pub pc: String,
    /// What happened.
    pub text: String,
    /// How many times, when more than once, e.g. `×12`.
    pub count: String,
}

/// The rows of the messages table, oldest first.
pub fn rows(messages: &Messages, labels: &Labels) -> Vec<MessageRow> {
    messages
        .iter()
        .map(|message| MessageRow {
            cycle: format_cycles(message.cycle),
            pc: format_address(message.pc, labels),
            text: message.text(),
            count: if message.count > 1 {
                format!("×{}", message.count)
            } else {
                String::new()
            },
        })
        .collect()
}

/// The panel and what it remembers between frames.
pub struct MessagesPanel {
    /// Whether the panel is shown.
    pub open: bool,
    /// Its identity in the layout.
    key: WindowKey,
    /// Rows shown in the last frame: new rows scroll the table down.
    shown: usize,
}

impl Default for MessagesPanel {
    fn default() -> Self {
        Self {
            open: true,
            key: WindowKey::new("messages", "Messages").expect("a valid window key"),
            shown: 0,
        }
    }
}

impl MessagesPanel {
    /// Its identity in the layout.
    pub fn key(&self) -> &WindowKey {
        &self.key
    }

    /// Draws the panel.
    pub fn draw(&mut self, ui: &Ui, debugger: &mut Debugger, labels: &Labels) {
        if !self.open {
            return;
        }
        let shown = &mut self.shown;
        ui.window(&self.key)
            .opened(&mut self.open)
            .size_constraints(PANEL_MIN_SIZE, [f32::MAX, f32::MAX])
            .build(|| {
                if ui.button("Clear") {
                    debugger.messages_mut().clear();
                }
                ui.same_line();
                let messages = debugger.messages();
                if messages.dropped() > 0 {
                    ui.text(format!(
                        "{} messages ({} older ones dropped)",
                        messages.len(),
                        messages.dropped()
                    ));
                } else {
                    ui.text(format!("{} messages", messages.len()));
                }
                if ui.collapsing_header("Stops and warnings", TreeNodeFlags::empty()) {
                    draw_settings(ui, debugger);
                }
                draw_table(ui, &rows(debugger.messages(), labels), shown);
            });
    }
}

/// The table of messages; scrolls to the newest when new ones come.
fn draw_table(ui: &Ui, rows: &[MessageRow], shown: &mut usize) {
    let flags =
        TableFlags::SCROLL_Y | TableFlags::ROW_BG | TableFlags::BORDERS | TableFlags::RESIZABLE;
    let Some(_table) = ui.begin_table_with_flags("messages", 4, flags) else {
        return;
    };
    ui.table_setup_scroll_freeze(0, 1);
    ui.table_setup_column_fixed_width("Cycle", TableColumnFlags::NONE, 110.0);
    ui.table_setup_column_fixed_width("PC", TableColumnFlags::NONE, 160.0);
    ui.table_setup_column(
        "Message",
        TableColumnFlags::NONE,
        Some(TableColumnWidth::Stretch(1.0)),
    );
    ui.table_setup_column_fixed_width("Count", TableColumnFlags::NONE, 60.0);
    ui.table_headers_row();
    for row in rows {
        ui.table_next_row();
        for cell in [&row.cycle, &row.pc, &row.text, &row.count] {
            ui.table_next_column();
            ui.text(cell);
        }
    }
    if rows.len() > *shown {
        ui.set_scroll_here_y(1.0);
    }
    *shown = rows.len();
}

/// For every event: write a message, stop the program.
fn draw_settings(ui: &Ui, debugger: &mut Debugger) {
    let flags = TableFlags::ROW_BG | TableFlags::BORDERS;
    let Some(_table) = ui.begin_table_with_flags("events", 3, flags) else {
        return;
    };
    ui.table_setup_column(
        "Event",
        TableColumnFlags::NONE,
        Some(TableColumnWidth::Stretch(1.0)),
    );
    ui.table_setup_column_fixed_width("Message", TableColumnFlags::NONE, 70.0);
    ui.table_setup_column_fixed_width("Stop", TableColumnFlags::NONE, 50.0);
    ui.table_headers_row();
    for (index, event) in Event::ALL.into_iter().enumerate() {
        let EventSetting {
            mut message,
            mut stop,
        } = debugger.settings().get(event);
        ui.table_next_row();
        ui.table_next_column();
        ui.text(event.description());
        let _disabled = ui.begin_disabled_with_cond(event.always_stops());
        ui.table_next_column();
        let mut changed = ui.checkbox(format!("##message{index}"), &mut message);
        ui.table_next_column();
        changed |= ui.checkbox(format!("##stop{index}"), &mut stop);
        if changed {
            debugger
                .settings_mut()
                .set(event, EventSetting { message, stop });
        }
    }
}

#[cfg(test)]
mod tests {
    use sbc_core::bus::AccessKind;
    use sbc_core::debugger::Detail;

    use super::*;

    #[test]
    fn rows_show_cycle_pc_text_and_repeats() {
        let mut messages = Messages::default();
        let detail = Detail::Access {
            kind: AccessKind::Write,
            address: 0xF800,
        };
        messages.push(Event::RomWrite, 0x8524, 1_234_567, detail.clone());
        messages.push(Event::RomWrite, 0x8524, 1_234_600, detail);
        messages.push(Event::Stp, 0x8600, 2_000_000, Detail::None);
        let mut labels = Labels::new();
        labels.add("_RESET_HANDLER", 0x8524);
        assert_eq!(
            rows(&messages, &labels),
            [
                MessageRow {
                    cycle: "1 234 567".to_string(),
                    pc: "$8524 _RESET_HANDLER".to_string(),
                    text: "write to ROM at $F800".to_string(),
                    count: "×2".to_string(),
                },
                MessageRow {
                    cycle: "2 000 000".to_string(),
                    pc: "$8600".to_string(),
                    text: "STP: the CPU is stopped until reset".to_string(),
                    count: String::new(),
                },
            ]
        );
    }
}
