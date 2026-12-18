//! The windows of the peripherals (specification, section 7.1): one for
//! every ACIA, PIA, VIA, CIA, 6530 and port of the machine, the VGA display, the
//! bank switch, the keypads and the seven-segment displays.

use std::time::Duration;

use dear_imgui_rs::{Ui, WindowKey};
use sbc_core::config::MapItem;
use sbc_core::devices::{Acia, Cia, Pia, PortIn, PortOut, Riot6530, Via};

use crate::acia_window::AciaWindow;
use crate::cia_window::CiaWindow;
use crate::display7_window::Display7Window;
use crate::keypad_window::KeypadWindow;
use crate::layout::{DisplayLook, Options};
use crate::mbank_window::MbankWindow;
use crate::pia_window::PiaWindow;
use crate::port_window::{PortInWindow, PortOutWindow};
use crate::riot_window::RiotWindow;
use crate::session::Session;
use crate::vga_window::VgaWindow;
use crate::via_window::ViaWindow;

/// The windows of the peripherals the machine has.
pub struct Peripherals {
    vga: Option<VgaWindow>,
    acias: Vec<AciaWindow>,
    pias: Vec<PiaWindow>,
    vias: Vec<ViaWindow>,
    cias: Vec<CiaWindow>,
    riots: Vec<RiotWindow>,
    ports_in: Vec<PortInWindow>,
    ports_out: Vec<PortOutWindow>,
    mbank: Option<MbankWindow>,
    keypads: Vec<KeypadWindow>,
    displays: Vec<Display7Window>,
}

impl Peripherals {
    /// The windows for the machine of `session`.
    pub fn new(session: &Session) -> Self {
        let bus = session.machine().bus();
        let mut acias = Vec::new();
        let mut pias = Vec::new();
        let mut vias = Vec::new();
        let mut cias = Vec::new();
        let mut riots = Vec::new();
        let mut ports_in = Vec::new();
        let mut ports_out = Vec::new();
        for entry in bus.devices() {
            let device = entry.device.as_any();
            if let Some(acia) = device.downcast_ref::<Acia>() {
                acias.push(AciaWindow::new(entry.item, entry.range, acia));
            } else if device.is::<Pia>() {
                pias.push(PiaWindow::new(entry.item, entry.range));
            } else if device.is::<Via>() {
                vias.push(ViaWindow::new(entry.item, entry.range));
            } else if device.is::<Cia>() {
                cias.push(CiaWindow::new(entry.item, entry.range));
            } else if let Some(riot) = device.downcast_ref::<Riot6530>() {
                riots.push(RiotWindow::new(entry.item, entry.range, riot));
            } else if let Some(port) = device.downcast_ref::<PortIn>() {
                ports_in.push(PortInWindow::new(entry.item, entry.range, port));
            } else if device.is::<PortOut>() {
                ports_out.push(PortOutWindow::new(entry.item, entry.range));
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
            pias,
            vias,
            cias,
            riots,
            ports_in,
            ports_out,
            mbank,
            keypads: session
                .machine()
                .keypads()
                .iter()
                .enumerate()
                .map(|(index, keypad)| KeypadWindow::new(index, keypad))
                .collect(),
            displays: session
                .machine()
                .displays()
                .iter()
                .enumerate()
                .map(|(index, display)| Display7Window::new(index, display))
                .collect(),
        }
    }

    /// Whether each window is open, by the stable id of its key.
    fn open_flags(&mut self) -> Vec<(String, &mut bool)> {
        let mut flags: Vec<(String, &mut bool)> = Vec::new();
        if let Some(window) = &mut self.vga {
            let id = window.key().stable_id().to_string();
            flags.push((id, &mut window.open));
        }
        for window in &mut self.acias {
            let id = window.key().stable_id().to_string();
            flags.push((id, &mut window.open));
        }
        for window in &mut self.pias {
            let id = window.key().stable_id().to_string();
            flags.push((id, &mut window.open));
        }
        for window in &mut self.vias {
            let id = window.key().stable_id().to_string();
            flags.push((id, &mut window.open));
        }
        for window in &mut self.cias {
            let id = window.key().stable_id().to_string();
            flags.push((id, &mut window.open));
        }
        for window in &mut self.riots {
            let id = window.key().stable_id().to_string();
            flags.push((id, &mut window.open));
        }
        for window in &mut self.ports_in {
            let id = window.key().stable_id().to_string();
            flags.push((id, &mut window.open));
        }
        for window in &mut self.ports_out {
            let id = window.key().stable_id().to_string();
            flags.push((id, &mut window.open));
        }
        if let Some(window) = &mut self.mbank {
            let id = window.key().stable_id().to_string();
            flags.push((id, &mut window.open));
        }
        for window in &mut self.keypads {
            let id = window.key().stable_id().to_string();
            flags.push((id, &mut window.open));
        }
        for window in &mut self.displays {
            let id = window.key().stable_id().to_string();
            flags.push((id, &mut window.open));
        }
        flags
    }

    /// Keeps which windows are open and which bits of the input ports are
    /// push-buttons.
    pub fn save_options(&mut self, options: &mut Options) {
        for (id, open) in self.open_flags() {
            options.set_flag(&format!("open.{id}"), *open);
        }
        for window in &self.ports_in {
            options.set(
                &format!("push.{}", window.key().stable_id()),
                format!("${:02X}", window.push_buttons()),
            );
        }
    }

    /// Takes them back.
    pub fn load_options(&mut self, options: &Options) {
        for (id, open) in self.open_flags() {
            if let Some(flag) = options.flag(&format!("open.{id}")) {
                *open = flag;
            }
        }
        for window in &mut self.ports_in {
            if let Some(push) = options
                .get(&format!("push.{}", window.key().stable_id()))
                .and_then(|value| value.strip_prefix('$'))
                .and_then(|digits| u8::from_str_radix(digits, 16).ok())
            {
                window.set_push_buttons(push);
            }
        }
    }

    /// The input ports' windows.
    pub fn ports_in(&self) -> &[PortInWindow] {
        &self.ports_in
    }

    /// The keypads' windows.
    pub fn keypads(&self) -> &[KeypadWindow] {
        &self.keypads
    }

    /// The input ports' windows, for their switches.
    pub fn ports_in_mut(&mut self) -> &mut [PortInWindow] {
        &mut self.ports_in
    }

    /// The keypads' windows, for their locked keys.
    pub fn keypads_mut(&mut self) -> &mut [KeypadWindow] {
        &mut self.keypads
    }

    /// The looks of the windows of the seven-segment displays.
    pub fn display_looks(&self) -> Vec<DisplayLook> {
        self.displays.iter().map(Display7Window::look).collect()
    }

    /// Sets the looks of the windows of the seven-segment displays, e.g.
    /// those saved with the layout (in the order of the configuration).
    pub fn set_display_looks(&mut self, looks: &[DisplayLook]) {
        for (window, look) in self.displays.iter_mut().zip(looks) {
            window.set_look(*look);
        }
    }

    /// The scale of the VGA window, if there is one.
    pub fn vga_scale(&self) -> Option<u32> {
        self.vga.as_ref().map(VgaWindow::scale)
    }

    /// Sets the scale of the VGA window, e.g. the one saved with the
    /// layout.
    pub fn set_vga_scale(&mut self, scale: u32) {
        if let Some(window) = &mut self.vga {
            window.set_scale(scale);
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
            .chain(self.pias.iter().map(PiaWindow::key))
            .chain(self.vias.iter().map(ViaWindow::key))
            .chain(self.cias.iter().map(CiaWindow::key))
            .chain(self.riots.iter().map(RiotWindow::key))
            .chain(self.ports_in.iter().map(PortInWindow::key))
            .chain(self.ports_out.iter().map(PortOutWindow::key))
            .chain(self.mbank.iter().map(MbankWindow::key))
            .chain(self.keypads.iter().map(KeypadWindow::key))
            .chain(self.displays.iter().map(Display7Window::key))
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
        for window in &mut self.pias {
            items.push((window.key().default_title().to_string(), &mut window.open));
        }
        for window in &mut self.vias {
            items.push((window.key().default_title().to_string(), &mut window.open));
        }
        for window in &mut self.cias {
            items.push((window.key().default_title().to_string(), &mut window.open));
        }
        for window in &mut self.riots {
            items.push((window.key().default_title().to_string(), &mut window.open));
        }
        for window in &mut self.ports_in {
            items.push((window.key().default_title().to_string(), &mut window.open));
        }
        for window in &mut self.ports_out {
            items.push((window.key().default_title().to_string(), &mut window.open));
        }
        if let Some(window) = &mut self.mbank {
            items.push((window.key().default_title().to_string(), &mut window.open));
        }
        for window in &mut self.keypads {
            items.push((window.key().default_title().to_string(), &mut window.open));
        }
        for window in &mut self.displays {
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
    /// With `gl`, the main OpenGL context must be current.
    pub unsafe fn renew(&mut self, gl: Option<&glow::Context>, session: &Session) {
        let mut new = Self::new(session);
        match (self.vga.take(), &mut new.vga) {
            (Some(old), Some(window)) => {
                *window = old;
                // The new video RAM counts its changes from 0 again.
                window.redraw();
            }
            (Some(mut old), None) => {
                if let Some(gl) = gl {
                    // SAFETY: guaranteed by the caller.
                    unsafe { old.stop(gl) };
                }
            }
            (None, _) => {}
        }
        for window in &mut new.acias {
            if let Some(index) = self.acias.iter().position(|old| old.key() == window.key()) {
                window.keep_from(self.acias.swap_remove(index));
            }
        }
        for window in &mut new.pias {
            if let Some(old) = self.pias.iter().find(|old| old.key() == window.key()) {
                window.open = old.open;
            }
        }
        for window in &mut new.vias {
            if let Some(old) = self.vias.iter().find(|old| old.key() == window.key()) {
                window.open = old.open;
            }
        }
        for window in &mut new.cias {
            if let Some(old) = self.cias.iter().find(|old| old.key() == window.key()) {
                window.open = old.open;
            }
        }
        for window in &mut new.riots {
            if let Some(old) = self.riots.iter().find(|old| old.key() == window.key()) {
                window.open = old.open;
            }
        }
        for window in &mut new.ports_in {
            if let Some(old) = self.ports_in.iter().find(|old| old.key() == window.key()) {
                window.keep_from(old);
            }
        }
        for window in &mut new.ports_out {
            if let Some(old) = self.ports_out.iter().find(|old| old.key() == window.key()) {
                window.open = old.open;
            }
        }
        if let (Some(window), Some(old)) = (&mut new.mbank, &self.mbank) {
            window.open = old.open;
        }
        for window in &mut new.keypads {
            if let Some(old) = self.keypads.iter().find(|old| old.key() == window.key()) {
                window.keep_from(old);
            }
        }
        for window in &mut new.displays {
            if let Some(old) = self.displays.iter().find(|old| old.key() == window.key()) {
                window.keep_from(old);
            }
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

    /// Draws the VGA window; without OpenGL (`gl` is `None`) the place of
    /// its picture stays empty.
    ///
    /// # Safety
    ///
    /// With `gl`, the main OpenGL context must be current.
    pub unsafe fn draw_vga(&mut self, ui: &Ui, gl: Option<&glow::Context>, session: &Session) {
        if let Some(window) = &mut self.vga {
            // SAFETY: guaranteed by the caller.
            unsafe { window.draw(ui, gl, session) };
        }
    }

    /// Draws the other windows, in the order of [`Peripherals::other_keys`].
    pub fn draw_others(&mut self, ui: &Ui, session: &mut Session, now: Duration) {
        for window in &mut self.acias {
            window.draw(ui, session);
        }
        for window in &mut self.pias {
            window.draw(ui, session);
        }
        for window in &mut self.vias {
            window.draw(ui, session);
        }
        for window in &mut self.cias {
            window.draw(ui, session);
        }
        for window in &mut self.riots {
            window.draw(ui, session);
        }
        for window in &mut self.ports_in {
            window.draw(ui, session);
        }
        for window in &mut self.ports_out {
            window.draw(ui, session);
        }
        if let Some(window) = &mut self.mbank {
            window.draw(ui, session);
        }
        for window in &mut self.keypads {
            window.draw(ui, session, now);
        }
        for window in &mut self.displays {
            window.draw(ui, session);
        }
    }
}
