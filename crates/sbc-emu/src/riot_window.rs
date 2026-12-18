//! The window of a 6530 RRIOT (specification, sections 7.1 and 7.5): the
//! pins of both ports with direction and level, inputs switched by a click,
//! the registers, the interval timer and the interrupt output PB7. Pins
//! used as chip selects cannot be clicked.

use std::convert::Infallible;

use dear_imgui_rs::{Ui, WindowKey};
use sbc_core::address::AddressRange;
use sbc_core::bus::ItemId;
use sbc_core::devices::Riot6530;
use sbc_core::devices::riot6530::Timer;

use crate::panel;
use crate::port_view::{self, PortView, pins};
use crate::session::Session;

/// What drives a pin that is a chip select, for its tooltip.
const CHIP_SELECT: &str = "the address decoder (a chip select of the 6530)";

/// The timer as text: the count and the divider, or the cycles after the
/// time-out.
pub fn timer_text(timer: Timer) -> String {
    if timer.timed_out {
        format!(
            "Timer: count ${:02X}, timed out: one per cycle (divide by {} after a read)",
            timer.count, timer.divider
        )
    } else {
        format!(
            "Timer: count ${:02X}, divide by {}",
            timer.count, timer.divider
        )
    }
}

/// The interrupt as text: the flag, whether it is enabled and where PB7
/// goes.
pub fn interrupt_text(riot: &Riot6530) -> String {
    let timer = riot.timer();
    let flag = if timer.flag { "set" } else { "clear" };
    let enabled = if timer.enabled { "enabled" } else { "disabled" };
    let wire = riot
        .interrupt_line()
        .map_or("not wired".to_string(), |line| {
            format!("wired to {}", line.name())
        });
    format!("Interrupt flag {flag}, {enabled}; PB7 {wire}")
}

/// Port `name` of `riot` as the window shows it.
fn port_view(riot: &Riot6530, name: char) -> PortView<Infallible> {
    let registers = riot.registers();
    let (outputs, levels, input, data, ddr) = if name == 'A' {
        (
            riot.port_a_outputs(),
            riot.port_a_pins(),
            riot.port_a_input(),
            registers.pa,
            registers.padd,
        )
    } else {
        (
            riot.port_b_outputs(),
            riot.port_b_pins(),
            riot.port_b_input(),
            registers.pb,
            registers.pbdd,
        )
    };
    let selects = if name == 'B' { riot.chip_selects() } else { 0 };
    let mut texts = [
        format!("P{name}  ${data:02X}"),
        format!("P{name}DD ${ddr:02X}"),
        String::new(),
    ];
    if selects != 0 {
        let names: Vec<String> = (5..7)
            .filter(|bit| selects & 1 << bit != 0)
            .map(|bit| format!("PB{bit}"))
            .collect();
        texts[2] = format!("Chip select: {}", names.join(", "));
    }
    PortView {
        name,
        pins: pins(name, outputs, levels),
        levels,
        input,
        lines: Vec::new(),
        texts,
    }
}

/// The window of one 6530.
pub struct RiotWindow {
    /// Whether the window is shown.
    pub open: bool,
    key: WindowKey,
    item: ItemId,
}

impl RiotWindow {
    /// The window of the 6530 `riot` added as `item` at `range`.
    pub fn new(item: ItemId, range: AddressRange, riot: &Riot6530) -> Self {
        use sbc_core::bus::Device;
        Self {
            open: true,
            key: panel::key(
                &format!("riot {:04X}", range.start()),
                &format!("{} ({range})", riot.name()),
            ),
            item,
        }
    }

    /// Its identity in the layout.
    pub fn key(&self) -> &WindowKey {
        &self.key
    }

    /// Draws the window; clicks on input pins change their levels.
    pub fn draw(&mut self, ui: &Ui, session: &mut Session) {
        if !self.open {
            return;
        }
        let Self { open, key, item } = self;
        let Some((mut ports, timer, interrupt, selects)) = session
            .machine()
            .bus()
            .devices()
            .find(|entry| entry.item == *item)
            .and_then(|entry| {
                let riot = entry.device.as_any().downcast_ref::<Riot6530>()?;
                let ports = [port_view(riot, 'A'), port_view(riot, 'B')];
                Some((
                    ports,
                    timer_text(riot.timer()),
                    interrupt_text(riot),
                    riot.chip_selects(),
                ))
            })
        else {
            return;
        };
        for port in &mut ports {
            port.mark(session, *item);
        }
        for pin in &mut ports[1].pins {
            if selects & pin.mask != 0 {
                pin.driven = Some(CHIP_SELECT.to_string());
            }
        }
        panel::window(ui, key, open).build(|| {
            if let Some(click) = port_view::draw_ports(ui, &ports) {
                port_view::apply::<Riot6530>(session, *item, click);
            }
            ui.separator();
            {
                let _values = panel::values_font(ui);
                ui.text(&timer);
            }
            ui.text(&interrupt);
        });
    }
}

#[cfg(test)]
mod tests {
    use sbc_core::bus::Device;
    use sbc_core::devices::riot6530::{InterruptLine, reg};

    use super::*;

    #[test]
    fn the_window_names_the_pins_as_the_chip() {
        let riot = Riot6530::new("K002", 0x40, None);
        let ports = [port_view(&riot, 'A'), port_view(&riot, 'B')];
        assert_eq!(
            port_view::unknown_names(&ports, riot.pin_names()),
            Vec::<String>::new()
        );
        assert_eq!(ports[1].texts[2], "Chip select: PB6");
        assert_eq!(ports[0].texts[2], "");
    }

    #[test]
    fn the_registers_the_timer_and_the_interrupt_as_text() {
        let mut riot = Riot6530::new("K003", 0, Some(InterruptLine::Irq));
        riot.write(reg::PADD, 0x7F);
        riot.write(reg::PA, 0x12);
        let view = port_view(&riot, 'A');
        assert_eq!(view.texts[0], "PA  $12");
        assert_eq!(view.texts[1], "PADD $7F");
        assert_eq!(timer_text(riot.timer()), "Timer: count $FF, divide by 1024");
        assert_eq!(
            interrupt_text(&riot),
            "Interrupt flag clear, disabled; PB7 wired to IRQ"
        );
        riot.write(reg::TIMER + 1 + reg::ENABLE, 0);
        riot.tick(2);
        assert_eq!(
            timer_text(riot.timer()),
            "Timer: count $FE, timed out: one per cycle (divide by 8 after a read)"
        );
        assert_eq!(
            interrupt_text(&riot),
            "Interrupt flag set, enabled; PB7 wired to IRQ"
        );
        let riot = Riot6530::new("K002", 0, None);
        assert!(interrupt_text(&riot).ends_with("PB7 not wired"));
    }
}
