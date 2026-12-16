//! The breakpoints and watchpoints panel (specification, section 9.2):
//! both lists, each entry can be enabled, disabled and deleted; new ones
//! are entered by address or label, with an optional bank.

use dear_imgui_rs::{TableColumnFlags, TableFlags, TreeNodeFlags, Ui, WindowKey};
use sbc_core::debugger::{
    Breakpoint, BreakpointId, WatchKind, Watchpoint, WatchpointId, parse_location,
};

use crate::label_field::LabelField;
use crate::panel;
use crate::session::Session;

/// The choices of the bank field for a machine with `bank_count` banks.
pub fn bank_choices(bank_count: usize) -> Vec<String> {
    std::iter::once("any bank".to_string())
        .chain((0..bank_count).map(|bank| format!("bank {bank}")))
        .collect()
}

/// The bank of a position in [`bank_choices`].
pub fn bank_at(index: usize) -> Option<u8> {
    index.checked_sub(1).map(|bank| bank as u8)
}

/// The kinds of watchpoints, in the order of the field.
pub const WATCH_KINDS: [(WatchKind, &str); 3] = [
    (WatchKind::Write, "write"),
    (WatchKind::Read, "read"),
    (WatchKind::Access, "access"),
];

fn bank_text(bank: Option<u8>) -> String {
    bank.map_or("any".to_string(), |bank| bank.to_string())
}

/// A breakpoint for the list: location, bank, address.
pub fn breakpoint_cells(breakpoint: &Breakpoint) -> [String; 3] {
    [
        breakpoint.location.to_string(),
        bank_text(breakpoint.bank),
        breakpoint
            .address
            .map_or("label unknown".to_string(), |address| {
                format!("${address:04X}")
            }),
    ]
}

/// A watchpoint for the list: where (as entered), kind, bank, addresses.
pub fn watchpoint_cells(watchpoint: &Watchpoint) -> [String; 4] {
    let entered = match &watchpoint.end {
        Some(end) => format!("{} - {end}", watchpoint.start),
        None => watchpoint.start.to_string(),
    };
    let kind = WATCH_KINDS
        .iter()
        .find(|(kind, _)| *kind == watchpoint.kind)
        .map_or("", |(_, name)| name);
    [
        entered,
        kind.to_string(),
        bank_text(watchpoint.bank),
        watchpoint
            .range
            .map_or("not resolved".to_string(), |range| range.to_string()),
    ]
}

/// The panel and its entry fields.
pub struct PointsPanel {
    /// Whether the panel is shown.
    pub open: bool,
    key: WindowKey,
    breakpoint_at: LabelField,
    breakpoint_bank: usize,
    watch_from: LabelField,
    watch_to: LabelField,
    watch_kind: usize,
    watch_bank: usize,
    error: Option<String>,
}

impl Default for PointsPanel {
    fn default() -> Self {
        Self {
            open: true,
            key: panel::key("breakpoints", "Breakpoints"),
            breakpoint_at: LabelField::default(),
            breakpoint_bank: 0,
            watch_from: LabelField::default(),
            watch_to: LabelField::default(),
            watch_kind: 0,
            watch_bank: 0,
            error: None,
        }
    }
}

impl PointsPanel {
    /// Its identity in the layout.
    pub fn key(&self) -> &WindowKey {
        &self.key
    }

    /// Draws the panel.
    pub fn draw(&mut self, ui: &Ui, session: &mut Session) {
        if !self.open {
            return;
        }
        let banks = bank_choices(session.machine().bus().bank_count());
        let window = panel::window(ui, &self.key, &mut self.open);
        let fields = (
            &mut self.breakpoint_at,
            &mut self.breakpoint_bank,
            &mut self.watch_from,
            &mut self.watch_to,
            &mut self.watch_kind,
            &mut self.watch_bank,
            &mut self.error,
        );
        let (breakpoint_at, breakpoint_bank, watch_from, watch_to, watch_kind, watch_bank, error) =
            fields;
        window.build(|| {
            if let Some(message) = error.as_ref() {
                ui.text_colored([1.0, 0.4, 0.4, 1.0], message.as_str());
            }
            if ui.collapsing_header("Breakpoints", TreeNodeFlags::DEFAULT_OPEN) {
                let entered = breakpoint_at.input(
                    ui,
                    session.labels(),
                    "##breakpoint",
                    "Address or label",
                    panel::px(ui, 180.0),
                );
                if banks.len() > 1 {
                    ui.same_line();
                    ui.set_next_item_width(panel::px(ui, 100.0));
                    ui.combo_simple_string("##breakpoint bank", breakpoint_bank, &banks);
                }
                ui.same_line();
                let add = ui.button("Add##breakpoint");
                if breakpoint_at.draw_list(ui) {
                    breakpoint_at.focus();
                }
                if add || entered {
                    let result = parse_location(&breakpoint_at.text).and_then(|location| {
                        session
                            .add_breakpoint(location, bank_at(*breakpoint_bank))
                            .map_err(|error| error.to_string())
                    });
                    match result {
                        Ok(_) => {
                            breakpoint_at.text.clear();
                            *error = None;
                        }
                        Err(message) => *error = Some(message),
                    }
                }
                draw_breakpoints(ui, session);
            }
            if ui.collapsing_header("Watchpoints", TreeNodeFlags::DEFAULT_OPEN) {
                let labels = session.labels();
                let width = panel::px(ui, 140.0);
                let mut entered = watch_from.input(ui, labels, "##watch from", "From", width);
                ui.same_line();
                entered |= watch_to.input(ui, labels, "##watch to", "To (optional)", width);
                ui.same_line();
                ui.set_next_item_width(panel::px(ui, 80.0));
                let kinds: Vec<&str> = WATCH_KINDS.iter().map(|(_, name)| *name).collect();
                ui.combo_simple_string("##watch kind", watch_kind, &kinds);
                if banks.len() > 1 {
                    ui.same_line();
                    ui.set_next_item_width(panel::px(ui, 100.0));
                    ui.combo_simple_string("##watch bank", watch_bank, &banks);
                }
                ui.same_line();
                let add = ui.button("Add##watchpoint");
                for field in [&mut *watch_from, &mut *watch_to] {
                    if field.draw_list(ui) {
                        field.focus();
                    }
                }
                if add || entered {
                    let to = watch_to.text.trim();
                    let result = parse_location(&watch_from.text).and_then(|start| {
                        let end = if to.is_empty() {
                            None
                        } else {
                            Some(parse_location(to)?)
                        };
                        session
                            .add_watchpoint(
                                start,
                                end,
                                WATCH_KINDS[*watch_kind].0,
                                bank_at(*watch_bank),
                            )
                            .map_err(|error| error.to_string())
                    });
                    match result {
                        Ok(_) => {
                            watch_from.text.clear();
                            watch_to.text.clear();
                            *error = None;
                        }
                        Err(message) => *error = Some(message),
                    }
                }
                draw_watchpoints(ui, session);
            }
        });
    }
}

fn draw_breakpoints(ui: &Ui, session: &mut Session) {
    let list: Vec<(BreakpointId, bool, [String; 3])> = session
        .debugger()
        .breakpoints()
        .iter()
        .map(|breakpoint| {
            (
                breakpoint.id,
                breakpoint.enabled,
                breakpoint_cells(breakpoint),
            )
        })
        .collect();
    let Some(_table) =
        ui.begin_table_with_flags("breakpoints", 5, TableFlags::ROW_BG | TableFlags::BORDERS)
    else {
        return;
    };
    ui.table_setup_column_fixed_width("On", TableColumnFlags::NONE, panel::px(ui, 30.0));
    ui.table_setup_column("Address or label", TableColumnFlags::NONE, None);
    ui.table_setup_column_fixed_width("Bank", TableColumnFlags::NONE, panel::px(ui, 50.0));
    ui.table_setup_column_fixed_width("Address", TableColumnFlags::NONE, panel::px(ui, 110.0));
    ui.table_setup_column_fixed_width("", TableColumnFlags::NONE, panel::px(ui, 60.0));
    ui.table_headers_row();
    for (index, (id, mut enabled, cells)) in list.into_iter().enumerate() {
        ui.table_next_row();
        ui.table_next_column();
        if ui.checkbox(format!("##breakpoint on {index}"), &mut enabled) {
            session
                .debugger_mut()
                .breakpoints_mut()
                .set_enabled(id, enabled);
        }
        for cell in &cells {
            ui.table_next_column();
            ui.text(cell);
        }
        ui.table_next_column();
        if ui.small_button(format!("Delete##breakpoint {index}")) {
            session.debugger_mut().breakpoints_mut().remove(id);
        }
    }
}

fn draw_watchpoints(ui: &Ui, session: &mut Session) {
    let list: Vec<(WatchpointId, bool, [String; 4])> = session
        .debugger()
        .watchpoints()
        .iter()
        .map(|watchpoint| {
            (
                watchpoint.id,
                watchpoint.enabled,
                watchpoint_cells(watchpoint),
            )
        })
        .collect();
    let Some(_table) =
        ui.begin_table_with_flags("watchpoints", 6, TableFlags::ROW_BG | TableFlags::BORDERS)
    else {
        return;
    };
    ui.table_setup_column_fixed_width("On", TableColumnFlags::NONE, panel::px(ui, 30.0));
    ui.table_setup_column("Addresses or labels", TableColumnFlags::NONE, None);
    ui.table_setup_column_fixed_width("Kind", TableColumnFlags::NONE, panel::px(ui, 60.0));
    ui.table_setup_column_fixed_width("Bank", TableColumnFlags::NONE, panel::px(ui, 50.0));
    ui.table_setup_column_fixed_width("Range", TableColumnFlags::NONE, panel::px(ui, 110.0));
    ui.table_setup_column_fixed_width("", TableColumnFlags::NONE, panel::px(ui, 60.0));
    ui.table_headers_row();
    for (index, (id, mut enabled, cells)) in list.into_iter().enumerate() {
        ui.table_next_row();
        ui.table_next_column();
        if ui.checkbox(format!("##watchpoint on {index}"), &mut enabled) {
            session
                .debugger_mut()
                .watchpoints_mut()
                .set_enabled(id, enabled);
        }
        for cell in &cells {
            ui.table_next_column();
            ui.text(cell);
        }
        ui.table_next_column();
        if ui.small_button(format!("Delete##watchpoint {index}")) {
            session.debugger_mut().watchpoints_mut().remove(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use sbc_core::address::AddressRange;
    use sbc_core::bus::BusBuilder;
    use sbc_core::debugger::{Breakpoints, Location, Watchpoints};
    use sbc_core::formats::Labels;

    use super::*;

    #[test]
    fn bank_field() {
        assert_eq!(bank_choices(0), ["any bank"]);
        assert_eq!(bank_choices(2), ["any bank", "bank 0", "bank 1"]);
        assert_eq!(bank_at(0), None);
        assert_eq!(bank_at(2), Some(1));
    }

    #[test]
    fn list_cells() {
        let range = |start, end| AddressRange::new(start, end).unwrap();
        let mut builder = BusBuilder::new();
        builder.add_bank_switch(range(0x8200, 0x82FF), 0x03, range(0x0000, 0x3FFF));
        builder.add_ram(range(0x4000, 0x7FFF));
        let bus = builder.build().unwrap();
        let mut labels = Labels::new();
        labels.add("_ACIA_BUF", 0x4301);
        labels.add("TASK", 0x0400);

        let mut breakpoints = Breakpoints::new();
        let label = |name: &str, offset| Location::Label {
            name: name.to_string(),
            offset,
        };
        breakpoints
            .add(label("TASK", 0), Some(2), &labels, &bus)
            .unwrap();
        let cells = breakpoint_cells(breakpoints.iter().next().unwrap());
        assert_eq!(cells, ["TASK", "2", "$0400"]);
        breakpoints.resolve(&Labels::new());
        let lost = breakpoint_cells(breakpoints.iter().next().unwrap());
        assert_eq!(lost[2], "label unknown");

        let mut watchpoints = Watchpoints::new();
        watchpoints
            .add(
                label("_ACIA_BUF", 0),
                Some(label("_ACIA_BUF", 255)),
                WatchKind::Access,
                None,
                &labels,
                &bus,
            )
            .unwrap();
        let cells = watchpoint_cells(watchpoints.iter().next().unwrap());
        assert_eq!(
            cells,
            ["_ACIA_BUF - _ACIA_BUF+255", "access", "any", "$4301-$4400"]
        );
    }
}
