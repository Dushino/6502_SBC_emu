//! What the windows of the parallel interface chips (6520 PIA, 6522 VIA,
//! 6526 CIA) share, as in the mockup `work/image_68132ea7.jpg`: the pins of a
//! port and its control lines with direction and level, inputs switched by
//! a click, pin points and analyser channels set by a right click. The lines
//! are of the chip's own type (`ControlLine` of the PIA and the VIA,
//! `CiaLine` of the CIA).

use dear_imgui_rs::{TableColumnFlags, TableFlags, TableOptions, TableSizingPolicy, Ui};
use sbc_core::bus::ItemId;
use sbc_core::devices::cia::CiaLine;
use sbc_core::devices::{Cia, ControlLine, LineState, Pia, Riot6530, Via};

use crate::panel::px;
use crate::pin_watch::{self, PinMarks, PinRequest};
use crate::session::Session;

/// One pin of a port, or a control line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pin {
    /// Its name, e.g. `PA7` or `CA1`.
    pub name: String,
    /// Whether it is an output.
    pub output: bool,
    /// Its level.
    pub high: bool,
    /// Its bit in the port (0 for a control line).
    pub mask: u8,
    /// The pin point at the pin and whether the analyser records it.
    pub marks: PinMarks,
    /// Who drives the pin from outside, if anybody (`the pattern generator
    /// (kbd.stim)`, `keypad 1`): clicks do not change it then.
    pub driven: Option<String>,
}

/// The pins of port `port` (`'A'` or `'B'`), bit 7 first.
pub fn pins(port: char, outputs: u8, levels: u8) -> Vec<Pin> {
    (0..8)
        .rev()
        .map(|bit| {
            let mask = 1 << bit;
            Pin {
                name: format!("P{port}{bit}"),
                output: outputs & mask != 0,
                high: levels & mask != 0,
                mask,
                marks: PinMarks::default(),
                driven: None,
            }
        })
        .collect()
}

/// The direction of a pin as the table shows it: `In` or `Out` (`I` and
/// `O` would be mistaken for 1 and 0).
pub fn direction_label(output: bool) -> &'static str {
    if output { "Out" } else { "In" }
}

/// The outside levels after a click on an input pin: its level is
/// inverted.
pub fn toggled(levels: u8, pin: &Pin) -> u8 {
    levels ^ pin.mask
}

/// The colour of the level dot of a pin, as in the mockup: a high input
/// green, a high output amber, a low pin grey.
pub fn level_color(pin: &Pin) -> [f32; 4] {
    match (pin.high, pin.output) {
        (false, _) => LOW_COLOR,
        (true, false) => INPUT_COLOR_HIGH,
        (true, true) => OUTPUT_COLOR,
    }
}

/// The pin of a control line called `name`.
pub fn line_pin(name: &str, state: LineState) -> Pin {
    Pin {
        name: name.to_string(),
        output: state.output,
        high: state.high,
        mask: 0,
        marks: PinMarks::default(),
        driven: None,
    }
}

/// The control lines of port `port` (`'A'`: CA1, CA2; `'B'`: CB1, CB2).
pub fn port_lines(port: char) -> [ControlLine; 2] {
    if port == 'A' {
        [ControlLine::Ca1, ControlLine::Ca2]
    } else {
        [ControlLine::Cb1, ControlLine::Cb2]
    }
}

/// The active edge, as text.
pub fn edge_text(positive: bool) -> &'static str {
    if positive {
        "rising edge"
    } else {
        "falling edge"
    }
}

const INPUT_COLOR: [f32; 4] = [0.4, 0.8, 1.0, 1.0];
pub const INPUT_COLOR_HIGH: [f32; 4] = [0.3, 0.9, 0.4, 1.0];
pub const OUTPUT_COLOR: [f32; 4] = [1.0, 0.75, 0.3, 1.0];
pub const LOW_COLOR: [f32; 4] = [0.35, 0.35, 0.4, 1.0];

/// Width of the column of one pin.
const PIN_WIDTH: f32 = 34.0;
/// Space between the two ports when they are side by side.
const PORT_SPACING: f32 = 16.0;

/// One port as the window shows it, with control lines of type `L`.
pub struct PortView<L> {
    /// `'A'` or `'B'`.
    pub name: char,
    /// Its pins, bit 7 first.
    pub pins: Vec<Pin>,
    /// The levels of its pins.
    pub levels: u8,
    /// The outside levels of its inputs, changed by a click.
    pub input: u8,
    /// Its control lines with the levels driven from outside.
    pub lines: Vec<(L, Pin, bool)>,
    /// What the control lines do (three lines of text).
    pub texts: [String; 3],
}

impl<L> PortView<L> {
    /// Gives its pins and control lines the pin points, the analyser's
    /// channels and the pattern generator's pins of the device added as
    /// `item`.
    pub fn mark(&mut self, session: &Session, item: ItemId) {
        let debugger = session.debugger();
        let names = session
            .machine()
            .bus()
            .device(item)
            .map_or(&[][..], |device| device.pin_names());
        let lines = self.lines.iter_mut().map(|(_, pin, _)| pin);
        for pin in self.pins.iter_mut().chain(lines) {
            pin.marks = pin_watch::marks_at(debugger, item, &pin.name);
            pin.driven = names
                .iter()
                .position(|name| *name == pin.name)
                .and_then(|index| session.pin_owner(item, index));
        }
    }
}

/// The names of pins and control lines of `ports` that are not among
/// `names`, the pins of the chip (for the tests: a pin point is set by the
/// name the window shows).
#[cfg(test)]
pub fn unknown_names<L>(ports: &[PortView<L>], names: &[&str]) -> Vec<String> {
    ports
        .iter()
        .flat_map(|port| {
            port.pins
                .iter()
                .chain(port.lines.iter().map(|(_, pin, _)| pin))
        })
        .filter(|pin| !names.contains(&pin.name.as_str()))
        .map(|pin| pin.name.clone())
        .collect()
}

/// What the user clicked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Click<L> {
    /// A port's input pins get these outside levels.
    Port(char, u8),
    /// A control line input gets this outside level.
    Line(L, bool),
    /// A choice in the menu of a pin.
    Menu(PinRequest),
}

/// A chip whose pins and control lines can be driven from its window.
pub trait PortChip: 'static {
    /// Its control lines.
    type Line: Copy;
    /// Sets the outside levels of port `port`.
    fn set_port_input(&mut self, port: char, levels: u8);
    /// Sets the outside level of a control line.
    fn set_line_input(&mut self, line: Self::Line, high: bool);
}

impl PortChip for Via {
    type Line = ControlLine;

    fn set_port_input(&mut self, port: char, levels: u8) {
        if port == 'A' {
            self.set_port_a_input(levels);
        } else {
            self.set_port_b_input(levels);
        }
    }

    fn set_line_input(&mut self, line: ControlLine, high: bool) {
        self.set_control_input(line, high);
    }
}

impl PortChip for Pia {
    type Line = ControlLine;

    fn set_port_input(&mut self, port: char, levels: u8) {
        if port == 'A' {
            self.set_port_a_input(levels);
        } else {
            self.set_port_b_input(levels);
        }
    }

    fn set_line_input(&mut self, line: ControlLine, high: bool) {
        self.set_control_input(line, high);
    }
}

impl PortChip for Cia {
    type Line = CiaLine;

    fn set_port_input(&mut self, port: char, levels: u8) {
        if port == 'A' {
            self.set_port_a_input(levels);
        } else {
            self.set_port_b_input(levels);
        }
    }

    fn set_line_input(&mut self, line: CiaLine, high: bool) {
        Cia::set_line_input(self, line, high);
    }
}

impl PortChip for Riot6530 {
    /// The 6530 has no control lines.
    type Line = std::convert::Infallible;

    fn set_port_input(&mut self, port: char, levels: u8) {
        if port == 'A' {
            self.set_port_a_input(levels);
        } else {
            self.set_port_b_input(levels);
        }
    }

    fn set_line_input(&mut self, line: Self::Line, _high: bool) {
        match line {}
    }
}

/// Carries out a click on the chip `T` added as `item`.
pub fn apply<T: PortChip>(session: &mut Session, item: ItemId, click: Click<T::Line>) {
    if let Click::Menu(request) = &click {
        pin_watch::apply(session, item, request);
        return;
    }
    let Some(chip) = session
        .device_mut(item)
        .and_then(|device| device.as_any_mut().downcast_mut::<T>())
    else {
        return;
    };
    match click {
        Click::Port(port, levels) => chip.set_port_input(port, levels),
        Click::Line(line, high) => chip.set_line_input(line, high),
        Click::Menu(_) => {}
    }
}

/// The IRQ output `name` as text: `name: active` highlighted, or greyed
/// out; framed if watched or recorded (`marks`). Returns the choice in its
/// menu.
pub fn draw_irq(ui: &Ui, name: &str, active: bool, marks: PinMarks) -> Option<PinRequest> {
    if active {
        ui.text_colored(OUTPUT_COLOR, format!("{name}: active"));
    } else {
        ui.text_disabled(format!("{name}: inactive"));
    }
    pin_watch::draw_frame(ui, marks);
    if ui.is_item_hovered() {
        ui.tooltip_text(format!(
            "{name}: output, active low\n{}",
            pin_watch::tooltip_line(marks)
        ));
    }
    pin_watch::context_menu(ui, name, marks)
}

/// Both ports, side by side when the window is wide enough; returns what
/// was clicked.
pub fn draw_ports<L: Copy>(ui: &Ui, ports: &[PortView<L>; 2]) -> Option<Click<L>> {
    let port_width = ui.calc_text_size("Port A (PA7 - PA0)  $FF")[0].max(8.0 * px(ui, PIN_WIDTH));
    let spacing = px(ui, PORT_SPACING);
    let side_by_side = ui.content_region_avail()[0] >= 2.0 * port_width + spacing;
    let mut clicked = None;
    for (index, port) in ports.iter().enumerate() {
        if index > 0 && side_by_side {
            ui.same_line_with_spacing(0.0, spacing);
        }
        ui.group(|| {
            if let Some(click) = draw_port(ui, port) {
                clicked = Some(click);
            }
        });
    }
    clicked
}

/// A port: its pins, its control lines and what they do; returns what was
/// clicked.
fn draw_port<L: Copy>(ui: &Ui, port: &PortView<L>) -> Option<Click<L>> {
    let name = port.name;
    ui.text(format!("Port {name} (P{name}7 - P{name}0)"));
    ui.same_line();
    {
        let _values = crate::panel::values_font(ui);
        ui.text_disabled(format!("${:02X}", port.levels));
    }
    let mut clicked =
        draw_pins(ui, &format!("port {name}"), &port.pins).map(|action| match action {
            PinAction::Toggle(index) => Click::Port(name, toggled(port.input, &port.pins[index])),
            PinAction::Menu(request) => Click::Menu(request),
        });
    let lines: Vec<Pin> = port.lines.iter().map(|(_, pin, _)| pin.clone()).collect();
    if !lines.is_empty()
        && let Some(action) = draw_pins(ui, &format!("lines {name}"), &lines)
    {
        clicked = Some(match action {
            PinAction::Toggle(index) => {
                let (line, _, outside) = port.lines[index];
                Click::Line(line, !outside)
            }
            PinAction::Menu(request) => Click::Menu(request),
        });
    }
    ui.same_line();
    ui.group(|| {
        for text in &port.texts {
            ui.text_disabled(text);
        }
    });
    clicked
}

/// What was done to a pin in a table of pins.
enum PinAction {
    /// The input at this index was clicked.
    Toggle(usize),
    /// A choice in the menu of a pin.
    Menu(PinRequest),
}

/// A table of pins: direction, name and level dot (ringed if watched or
/// recorded);
/// returns what was done.
fn draw_pins(ui: &Ui, id: &str, pins: &[Pin]) -> Option<PinAction> {
    let mut clicked = None;
    let flags = TableOptions::new()
        .flags(TableFlags::BORDERS | TableFlags::NO_HOST_EXTEND_X)
        .sizing_policy(TableSizingPolicy::FixedFit);
    let _table = ui.begin_table_with_flags(id, pins.len(), flags)?;
    for pin in pins {
        ui.table_setup_column_fixed_width(&pin.name, TableColumnFlags::NONE, px(ui, PIN_WIDTH));
    }
    // The directions and names in the font of the values.
    let values = crate::panel::values_font(ui);
    ui.table_next_row();
    for pin in pins {
        ui.table_next_column();
        let color = if pin.output {
            OUTPUT_COLOR
        } else {
            INPUT_COLOR
        };
        ui.text_colored(color, direction_label(pin.output));
    }
    ui.table_next_row();
    for pin in pins {
        ui.table_next_column();
        ui.text(&pin.name);
    }
    drop(values);
    ui.table_next_row();
    let height = ui.text_line_height();
    for (index, pin) in pins.iter().enumerate() {
        ui.table_next_column();
        let size = [px(ui, PIN_WIDTH - 8.0), height];
        let level = u8::from(pin.high);
        if ui.invisible_button(format!("##{}", pin.name), size)
            && !pin.output
            && pin.driven.is_none()
        {
            clicked = Some(PinAction::Toggle(index));
        }
        if ui.is_item_hovered() {
            let what = match (&pin.driven, pin.output) {
                (_, true) => format!("{}: output, {level}", pin.name),
                (Some(owner), false) => {
                    format!("{}: input, {level}; driven by {owner}", pin.name)
                }
                (None, false) => format!("{}: input, {level}; click to switch", pin.name),
            };
            ui.tooltip_text(format!("{what}\n{}", pin_watch::tooltip_line(pin.marks)));
        }
        let [left, top] = ui.item_rect_min();
        let center = [left + size[0] / 2.0, top + height / 2.0];
        ui.with_window_draw_list(|draw| {
            draw.add_circle(center, height * 0.3, level_color(pin))
                .filled(true)
                .build();
        });
        pin_watch::draw_ring(ui, center, height * 0.45, pin.marks);
        if let Some(request) = pin_watch::context_menu(ui, &pin.name, pin.marks) {
            clicked = Some(PinAction::Menu(request));
        }
    }
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pins_from_bit_7_down() {
        let pins = pins('A', 0b1100_0000, 0b1010_0101);
        let names: Vec<&str> = pins.iter().map(|pin| pin.name.as_str()).collect();
        assert_eq!(
            names,
            ["PA7", "PA6", "PA5", "PA4", "PA3", "PA2", "PA1", "PA0"]
        );
        assert!(pins[0].output && pins[1].output && !pins[2].output);
        let levels: Vec<bool> = pins.iter().map(|pin| pin.high).collect();
        assert_eq!(levels, [true, false, true, false, false, true, false, true]);
        assert_eq!(pins[7].mask, 0x01);
    }

    #[test]
    fn directions_are_words_not_letters() {
        assert_eq!(direction_label(false), "In");
        assert_eq!(direction_label(true), "Out");
    }

    #[test]
    fn a_click_inverts_the_input_level() {
        let pins = pins('B', 0x00, 0xFF);
        assert_eq!(toggled(0xFF, &pins[0]), 0x7F, "PB7");
        assert_eq!(toggled(0x7F, &pins[0]), 0xFF);
        assert_eq!(toggled(0xFF, &pins[7]), 0xFE, "PB0");
    }

    #[test]
    fn level_colours_as_in_the_mockup() {
        let pins = pins('A', 0b1010_0000, 0b1100_0000);
        assert_eq!(level_color(&pins[0]), OUTPUT_COLOR, "high output");
        assert_eq!(level_color(&pins[1]), INPUT_COLOR_HIGH, "high input");
        assert_eq!(level_color(&pins[2]), LOW_COLOR, "low output");
        assert_eq!(level_color(&pins[3]), LOW_COLOR, "low input");
    }

    #[test]
    fn control_lines_of_each_port() {
        assert_eq!(port_lines('A'), [ControlLine::Ca1, ControlLine::Ca2]);
        assert_eq!(port_lines('B'), [ControlLine::Cb1, ControlLine::Cb2]);
        let pin = line_pin(
            "CB2",
            LineState {
                output: true,
                high: false,
            },
        );
        assert_eq!(
            (pin.name.as_str(), pin.output, pin.high, pin.mask),
            ("CB2", true, false, 0)
        );
    }

    #[test]
    fn a_click_reaches_the_chip() {
        let mut via = Via::new();
        via.set_port_input('B', 0x0F);
        via.set_line_input(ControlLine::Ca1, false);
        assert_eq!(via.port_b_input(), 0x0F);
        assert!(!via.control_input(ControlLine::Ca1));
        let mut pia = Pia::new();
        pia.set_port_input('A', 0xF0);
        pia.set_line_input(ControlLine::Cb2, false);
        assert_eq!(pia.port_a_input(), 0xF0);
        assert!(!pia.control_input(ControlLine::Cb2));
    }
}
