//! The window of the bank switch `MBANK` (specification, section 6.3): the
//! selected bank, the register and the window.

use dear_imgui_rs::{Ui, WindowKey};
use sbc_core::address::AddressRange;

use crate::panel;
use crate::session::Session;

/// The banks in a row, the selected one in brackets: ` 0 [1] 2  3 `.
pub fn bank_row(count: usize, selected: usize) -> String {
    (0..count)
        .map(|bank| {
            if bank == selected {
                format!("[{bank}]")
            } else {
                format!(" {bank} ")
            }
        })
        .collect()
}

/// The window.
pub struct MbankWindow {
    /// Whether the window is shown.
    pub open: bool,
    key: WindowKey,
    register: AddressRange,
}

impl MbankWindow {
    /// The window of the bank switch with its register at `register`.
    pub fn new(register: AddressRange) -> Self {
        Self {
            open: true,
            key: panel::key("mbank", &format!("MBANK ({register})")),
            register,
        }
    }

    /// Its identity in the layout.
    pub fn key(&self) -> &WindowKey {
        &self.key
    }

    /// Draws the window.
    pub fn draw(&mut self, ui: &Ui, session: &Session) {
        if !self.open {
            return;
        }
        let Self {
            open,
            key,
            register,
        } = self;
        let bus = session.machine().bus();
        let (Some(selected), Some(window)) = (bus.selected_bank(), bus.bank_window()) else {
            return;
        };
        let count = bus.bank_count();
        panel::window(ui, key, open).build(|| {
            ui.text(format!("Selected bank {selected} of {count}"));
            ui.text(format!("Register {register}, window {window}"));
            ui.text("Banks");
            ui.same_line();
            let _values = panel::values_font(ui);
            ui.text(bank_row(count, usize::from(selected)));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_selected_bank_in_brackets() {
        assert_eq!(bank_row(4, 1), " 0 [1] 2  3 ");
        assert_eq!(bank_row(2, 0), "[0] 1 ");
        assert_eq!(bank_row(1, 0), "[0]");
    }
}
