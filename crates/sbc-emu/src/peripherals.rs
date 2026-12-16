//! The windows of the peripherals (specification, section 7.1): one for
//! every ACIA and VIA of the machine, the VGA display and the bank switch.

use dear_imgui_rs::{Ui, WindowKey};
use sbc_core::config::MapItem;
use sbc_core::devices::{Acia, Via};

use crate::acia_window::AciaWindow;
use crate::mbank_window::MbankWindow;
use crate::session::Session;
use crate::vga_window::VgaWindow;
use crate::via_window::ViaWindow;

/// The windows of the peripherals the machine has.
pub struct Peripherals {
    vga: Option<VgaWindow>,
    acias: Vec<AciaWindow>,
    vias: Vec<ViaWindow>,
    mbank: Option<MbankWindow>,
}

impl Peripherals {
    /// The windows for the machine of `session`.
    pub fn new(session: &Session) -> Self {
        let bus = session.machine().bus();
        let mut acias = Vec::new();
        let mut vias = Vec::new();
        for entry in bus.devices() {
            let device = entry.device.as_any();
            if let Some(acia) = device.downcast_ref::<Acia>() {
                acias.push(AciaWindow::new(entry.item, entry.range, acia));
            } else if device.is::<Via>() {
                vias.push(ViaWindow::new(entry.item, entry.range));
            }
        }
        let mbank = session
            .config()
            .items
            .iter()
            .find_map(|item| match item.value {
                MapItem::BankSwitch { register, .. } => Some(MbankWindow::new(register)),
                _ => None,
            });
        Self {
            vga: bus
                .vga()
                .map(|_| VgaWindow::new(session.config().vga_scale)),
            acias,
            vias,
            mbank,
        }
    }

    /// The key of the VGA window, if there is one.
    pub fn vga_key(&self) -> Option<&WindowKey> {
        self.vga.as_ref().map(VgaWindow::key)
    }

    /// The keys of the other windows, in the order of the tabs.
    pub fn other_keys(&self) -> Vec<&WindowKey> {
        self.acias
            .iter()
            .map(AciaWindow::key)
            .chain(self.vias.iter().map(ViaWindow::key))
            .chain(self.mbank.iter().map(MbankWindow::key))
            .collect()
    }

    /// The items of the View menu that show or hide the windows.
    pub fn menu(&mut self, ui: &Ui) {
        let mut items: Vec<(String, &mut bool)> = Vec::new();
        if let Some(window) = &mut self.vga {
            items.push((window.key().default_title().to_string(), &mut window.open));
        }
        for window in &mut self.acias {
            items.push((window.key().default_title().to_string(), &mut window.open));
        }
        for window in &mut self.vias {
            items.push((window.key().default_title().to_string(), &mut window.open));
        }
        if let Some(window) = &mut self.mbank {
            items.push((window.key().default_title().to_string(), &mut window.open));
        }
        for (title, open) in items {
            ui.menu_item_toggle_no_shortcut(title, open, true);
        }
    }

    /// The windows for the machine after a power cycle: its devices are
    /// new, and the configuration may have changed. What the user set
    /// stays for the windows still there: whether they are shown, the VGA
    /// scale, the terminal text.
    ///
    /// # Safety
    ///
    /// The main OpenGL context must be current.
    pub unsafe fn renew(&mut self, gl: &glow::Context, session: &Session) {
        let mut new = Self::new(session);
        match (self.vga.take(), &mut new.vga) {
            (Some(old), Some(window)) => *window = old,
            // SAFETY: guaranteed by the caller.
            (Some(mut old), None) => unsafe { old.stop(gl) },
            (None, _) => {}
        }
        for window in &mut new.acias {
            if let Some(index) = self.acias.iter().position(|old| old.key() == window.key()) {
                window.keep_from(self.acias.swap_remove(index));
            }
        }
        for window in &mut new.vias {
            if let Some(old) = self.vias.iter().find(|old| old.key() == window.key()) {
                window.open = old.open;
            }
        }
        if let (Some(window), Some(old)) = (&mut new.mbank, &self.mbank) {
            window.open = old.open;
        }
        *self = new;
    }

    /// Frees what the windows took from OpenGL.
    ///
    /// # Safety
    ///
    /// The main OpenGL context must be current.
    pub unsafe fn stop(&mut self, gl: &glow::Context) {
        if let Some(window) = &mut self.vga {
            // SAFETY: guaranteed by the caller.
            unsafe { window.stop(gl) };
        }
    }

    /// Draws the VGA window.
    ///
    /// # Safety
    ///
    /// The main OpenGL context must be current.
    pub unsafe fn draw_vga(&mut self, ui: &Ui, gl: &glow::Context, session: &Session) {
        if let Some(window) = &mut self.vga {
            // SAFETY: guaranteed by the caller.
            unsafe { window.draw(ui, gl, session) };
        }
    }

    /// Draws the other windows, in the order of [`Peripherals::other_keys`].
    pub fn draw_others(&mut self, ui: &Ui, session: &mut Session) {
        for window in &mut self.acias {
            window.draw(ui, session);
        }
        for window in &mut self.vias {
            window.draw(ui, session);
        }
        if let Some(window) = &mut self.mbank {
            window.draw(ui, session);
        }
    }
}
