//! The stack panel (specification, section 9.5): page 1 around S. In the
//! CPU view: with a banked stack page, the selected bank's stack.

use dear_imgui_rs::{Ui, WindowKey};

use crate::panel;
use crate::session::Session;

/// Free bytes shown below S.
pub const FREE_SHOWN: u16 = 4;

/// One byte of the stack page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StackRow {
    /// Its address, `$0100` to `$01FF`.
    pub address: u16,
    /// Its value.
    pub value: u8,
    /// S points here: the next push goes here.
    pub is_s: bool,
    /// Pushed and not pulled yet (above S).
    pub pushed: bool,
}

/// The stack page from `free` bytes below S up to `$01FF`.
pub fn rows(read: &dyn Fn(u16) -> u8, s: u8, free: u16) -> Vec<StackRow> {
    let s_address = 0x0100 | u16::from(s);
    let first = s_address.saturating_sub(free).max(0x0100);
    (first..=0x01FF)
        .map(|address| StackRow {
            address,
            value: read(address),
            is_s: address == s_address,
            pushed: address > s_address,
        })
        .collect()
}

/// The panel.
pub struct StackPanel {
    /// Whether the panel is shown.
    pub open: bool,
    key: WindowKey,
}

impl Default for StackPanel {
    fn default() -> Self {
        Self {
            open: true,
            key: panel::key("stack", "Stack"),
        }
    }
}

impl StackPanel {
    /// Its identity in the layout.
    pub fn key(&self) -> &WindowKey {
        &self.key
    }

    /// Draws the panel.
    pub fn draw(&mut self, ui: &Ui, session: &Session) {
        if !self.open {
            return;
        }
        let Self { open, key } = self;
        panel::window(ui, key, open).build(|| {
            let _values = panel::values_font(ui);
            let machine = session.machine();
            let s = machine.cpu().registers().s;
            let bus = machine.bus();
            ui.text(format!("S = ${s:02X}"));
            ui.separator();
            for row in rows(&|address| bus.peek(address), s, FREE_SHOWN) {
                let line = format!(
                    "{} ${:04X}  {:02X}",
                    if row.is_s { "S>" } else { "  " },
                    row.address,
                    row.value
                );
                if row.pushed {
                    ui.text(line);
                } else {
                    ui.text_disabled(line);
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn memory(address: u16) -> u8 {
        (address & 0xFF) as u8
    }

    #[test]
    fn rows_from_below_s_to_the_top() {
        let rows = rows(&memory, 0xFA, 2);
        let addresses: Vec<u16> = rows.iter().map(|row| row.address).collect();
        assert_eq!(addresses, (0x01F8..=0x01FF).collect::<Vec<_>>());
        assert!(rows[2].is_s, "$01FA");
        assert!(!rows[2].pushed);
        assert!(!rows[1].pushed && !rows[1].is_s, "free");
        assert!(rows[3].pushed, "$01FB was pushed");
        assert_eq!(rows[3].value, 0xFB);
    }

    #[test]
    fn rows_at_the_ends_of_the_page() {
        assert_eq!(
            rows(&memory, 0xFF, 4).len(),
            5,
            "empty stack: free bytes and S"
        );
        let full = rows(&memory, 0x01, 4);
        assert_eq!(full[0].address, 0x0100, "not below the page");
        assert!(full[1].is_s);
    }
}
