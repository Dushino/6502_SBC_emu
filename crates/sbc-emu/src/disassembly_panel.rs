//! The disassembly panel (specification, section 9.5): the code around the
//! PC with labels, breakpoint markers and the current instruction; the
//! cursor for run to cursor and breakpoints (F9, Ctrl+F10, context menu).

use std::time::Duration;

use dear_imgui_rs::{
    ImColor32, MouseButton, SelectableFlags, StyleColor, Ui, WindowFlags, WindowKey,
};
use sbc_core::cpu::CpuKind;
use sbc_core::debugger::{
    Location, disassemble, disassemble_around, disassemble_from, parse_location,
};
use sbc_core::formats::Labels;

use crate::controls::Speed;
use crate::label_field::LabelField;
use crate::layout::Options;
use crate::panel;
use crate::session::Session;
use crate::source_panel::expand_tabs;
use crate::syntax::{self, Piece};
use crate::theme::{PcLine, palette};

/// The breakpoint marker of a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Marker {
    /// No breakpoint.
    None,
    /// An enabled breakpoint.
    Enabled,
    /// Only disabled breakpoints.
    Disabled,
}

/// One instruction of the disassembly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    /// Address of the instruction.
    pub address: u16,
    /// Labels at the address, shown above it.
    pub labels: Vec<String>,
    /// The bytes in hexadecimal, e.g. `20 A5 84`.
    pub bytes: String,
    /// The instruction, e.g. `JSR _VGA_INIT`.
    pub text: String,
    /// Whether the PC points here.
    pub is_pc: bool,
    /// The breakpoint marker.
    pub marker: Marker,
    /// The source line that starts here (`bios.s:42  JSR …`), shown above
    /// the instruction.
    pub source: Option<String>,
}

/// `count` lines of disassembly from `top`; `marker` tells the breakpoint
/// marker of an address.
pub fn lines(
    kind: CpuKind,
    read: &dyn Fn(u16) -> u8,
    labels: &Labels,
    marker: &dyn Fn(u16) -> Marker,
    pc: u16,
    top: u16,
    count: usize,
) -> Vec<Line> {
    disassemble_from(kind, top, count, read)
        .into_iter()
        .map(|instruction| Line {
            address: instruction.address,
            labels: labels.names_at(instruction.address).to_vec(),
            bytes: instruction
                .bytes()
                .iter()
                .map(|byte| format!("{byte:02X}"))
                .collect::<Vec<_>>()
                .join(" "),
            text: instruction.text(labels),
            is_pc: instruction.address == pc,
            marker: marker(instruction.address),
            source: None,
        })
        .collect()
}

/// The first address of a view showing `address` as its line number
/// `before` (counted from 0).
pub fn top_with(kind: CpuKind, read: &dyn Fn(u16) -> u8, address: u16, before: usize) -> u16 {
    disassemble_around(kind, address, before, 1, read)
        .first()
        .map_or(address, |instruction| instruction.address)
}

/// The first address of the view after scrolling `delta` instructions
/// (negative: up).
pub fn scroll(kind: CpuKind, read: &dyn Fn(u16) -> u8, top: u16, delta: i32) -> u16 {
    if delta >= 0 {
        (0..delta).fold(top, |address, _| {
            disassemble(kind, address, read).next_address()
        })
    } else {
        top_with(kind, read, top, delta.unsigned_abs() as usize)
    }
}

/// How many of the `lines` fit into `rows` rows of text: every label and
/// the source line take a row of their own above the instruction.
pub fn fitting(lines: &[Line], rows: usize) -> usize {
    let mut used = 0;
    lines
        .iter()
        .take_while(|line| {
            used += line.labels.len() + usize::from(line.source.is_some()) + 1;
            used <= rows
        })
        .count()
}

/// Whether `address` is the start of one of the lines, the last one
/// excepted (so the PC is never on the very last line).
pub fn shows(lines: &[Line], address: u16) -> bool {
    let shown = lines.len().saturating_sub(1);
    lines[..shown].iter().any(|line| line.address == address)
}

/// What the user chose in the panel, for the main window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    /// Run to the cursor.
    RunToCursor,
    /// Toggle the breakpoint at the cursor.
    ToggleBreakpoint,
}

/// The panel and what it remembers between frames.
pub struct DisassemblyPanel {
    /// Whether the panel is shown.
    pub open: bool,
    key: WindowKey,
    /// The view keeps the PC visible.
    follow_pc: bool,
    /// The source lines are shown above their instructions.
    show_source: bool,
    /// First address of the view.
    top: u16,
    /// The selected line.
    cursor: Option<u16>,
    goto: LabelField,
    error: Option<String>,
    /// The context menu of a line was open in the last frame.
    menu_open: bool,
    /// The part of a turn of the mouse wheel not scrolled yet.
    wheel: f32,
    /// The last stop of the program the view went to.
    pc_watch: PcWatch,
    /// The panel had the keyboard focus in the last frame.
    focused: bool,
    /// The panel was drawn in the last frame (not closed or behind another
    /// tab).
    shown: bool,
    /// Where the tests put the window.
    #[cfg(test)]
    placement: Option<[[f32; 2]; 2]>,
    /// Where the lines were drawn (address, top left), for the tests.
    #[cfg(test)]
    line_places: Vec<(u16, [f32; 2])>,
}

/// Notices a new stop of the program (plan step 50): it is paused at
/// another PC or cycle than when the panel was drawn last (after a step, a
/// breakpoint, a reset, the PC set), or the panel is drawn for the first
/// time while it is paused.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PcWatch(Option<(u16, u64)>);

impl PcWatch {
    /// Whether the program stopped anew since the last call; `pc` and
    /// `cycles` are those of the machine now.
    pub fn stopped(&mut self, running: bool, pc: u16, cycles: u64) -> bool {
        let now = Some((pc, cycles));
        let changed = self.0 != now;
        self.0 = now;
        changed && !running
    }

    /// Forgets the last stop: the next frame while paused counts as a new
    /// one (*Follow PC* ticked, another level of the sources).
    pub fn reset(&mut self) {
        self.0 = None;
    }
}

/// Whether the view moves to the PC (plan step 50), when it does not show
/// it: after a new stop of the program (`stopped`: a step, a breakpoint),
/// with *Follow PC* off and the mouse over the panel too; while the program
/// runs, with *Follow PC*, unless the user is working in the panel (`held`:
/// the mouse is over it, or the menu of a line is open). Otherwise the lines
/// would move under the mouse and a click (taken when the button is released
/// on the same line) or the menu would be lost. While the program is
/// paused, the view stays where the user put it: *Follow PC* is never
/// switched off by scrolling or *Go to*.
pub fn moves_to_pc(
    follow_pc: bool,
    running: bool,
    held: bool,
    stopped: bool,
    pc_shown: bool,
) -> bool {
    !pc_shown && (stopped || (follow_pc && running && !held))
}

/// The breakpoint marker of `address`.
pub fn marker_at(session: &Session, address: u16) -> Marker {
    let (mut any, mut enabled) = (false, false);
    for breakpoint in session.debugger().breakpoints().at(address) {
        any = true;
        enabled |= breakpoint.enabled;
    }
    match (any, enabled) {
        (_, true) => Marker::Enabled,
        (true, false) => Marker::Disabled,
        (false, false) => Marker::None,
    }
}

impl Default for DisassemblyPanel {
    fn default() -> Self {
        Self {
            open: true,
            key: panel::key("disassembly", "Disassembly"),
            follow_pc: true,
            show_source: true,
            top: 0,
            cursor: None,
            goto: LabelField::default(),
            error: None,
            menu_open: false,
            wheel: 0.0,
            pc_watch: PcWatch::default(),
            focused: false,
            shown: false,
            #[cfg(test)]
            placement: None,
            #[cfg(test)]
            line_places: Vec::new(),
        }
    }
}

/// What the line at the PC looks like now: a bar where the program stands;
/// at full speed, where the PC is elsewhere in every frame, a bar would
/// flicker over the panel, so only the text has a colour.
pub fn pc_line(session: &Session) -> PcLine {
    let fast = matches!(session.speed(), Speed::Maximum | Speed::Slowed(1));
    if session.is_running() && fast {
        PcLine::Passing
    } else {
        PcLine::Standing
    }
}

/// Draws the labels of an instruction, each on a line above it.
pub fn draw_labels(ui: &Ui, labels: &[String]) {
    for label in labels {
        ui.text_colored(palette().syntax.label, format!("     {label}:"));
    }
}

/// Draws a line of code over the whole width, in the colours of
/// [`crate::theme::Palette::line`]: `head` (the mark of the PC, the
/// address) in the usual colour, `code` in those of its `pieces`; returns
/// whether it was clicked. `id` is the ID of the line in the window.
pub fn code_line(
    ui: &Ui,
    id: &str,
    (head, code): (&str, &str),
    pieces: &[Piece],
    pc: PcLine,
    selected: bool,
) -> bool {
    let colors = palette().line(pc, selected);
    let place = ui.cursor_screen_pos();
    let clicked = {
        let _still = ui.push_style_color(StyleColor::Header, colors.still);
        let _hovered = ui.push_style_color(StyleColor::HeaderHovered, colors.hovered);
        let _pressed = ui.push_style_color(StyleColor::HeaderActive, colors.hovered);
        ui.selectable_config(format!("###{id}"))
            .selected(selected || pc == PcLine::Standing)
            .flags(SelectableFlags::ALLOW_DOUBLE_CLICK)
            .build()
    };
    let (min, max) = (ui.item_rect_min(), ui.item_rect_max());
    let usual = colors
        .text
        .unwrap_or_else(|| ui.style_color(StyleColor::Text));
    // The text over the line, piece by piece: an item has one colour only.
    ui.with_window_draw_list(|draw| {
        if let Some(frame) = colors.frame {
            draw.add_rect(min, max, frame).build();
        }
        let [mut x, y] = place;
        let runs = syntax::runs(code, pieces);
        for (text, kind) in std::iter::once((head, None)).chain(runs) {
            let color = match (kind, colors.text) {
                (Some(kind), None) => palette().syntax.of(kind),
                _ => usual,
            };
            if !text.trim().is_empty() {
                draw.add_text([x, y], color, text);
            }
            x += ui.calc_text_size(text)[0];
        }
    });
    clicked
}

/// The mark of a breakpoint.
pub const BREAKPOINT_COLOR: ImColor32 = ImColor32::from_rgba(230, 60, 60, 255);
pub const DISABLED_COLOR: ImColor32 = ImColor32::from_rgba(150, 110, 110, 255);

impl DisassemblyPanel {
    /// Its identity in the layout.
    pub fn key(&self) -> &WindowKey {
        &self.key
    }

    /// Whether the panel had the keyboard focus in the last frame.
    pub fn has_focus(&self) -> bool {
        self.focused
    }

    /// Whether it was drawn in the last frame.
    pub fn is_shown(&self) -> bool {
        self.shown
    }

    /// Keeps *Follow PC*, the address shown, the selected line and the
    /// *Go to* field.
    pub fn save_options(&self, options: &mut Options) {
        options.set_flag("disassembly.follow_pc", self.follow_pc);
        options.set_flag("disassembly.source", self.show_source);
        options.set_address("disassembly.top", self.top);
        if let Some(cursor) = self.cursor {
            options.set_address("disassembly.cursor", cursor);
        }
        options.set("disassembly.goto", &self.goto.text);
    }

    /// Takes them back.
    pub fn load_options(&mut self, options: &Options) {
        if let Some(follow) = options.flag("disassembly.follow_pc") {
            self.follow_pc = follow;
        }
        if let Some(show) = options.flag("disassembly.source") {
            self.show_source = show;
        }
        if let Some(top) = options.address("disassembly.top") {
            self.top = top;
        }
        self.cursor = options.address("disassembly.cursor").or(self.cursor);
        if let Some(text) = options.get("disassembly.goto") {
            self.goto.text = text.to_string();
        }
    }

    /// The selected line, for run to cursor and F9.
    pub fn cursor(&self) -> Option<u16> {
        self.cursor
    }

    /// Whether *Follow PC* is on.
    #[cfg(test)]
    pub fn follows(&self) -> bool {
        self.follow_pc
    }

    /// The addresses of the lines drawn in the last frame, with the top
    /// left corner of each.
    #[cfg(test)]
    pub fn shown(&self) -> &[(u16, [f32; 2])] {
        &self.line_places
    }

    /// Draws the panel; returns what the user chose in its context menu.
    pub fn draw(&mut self, ui: &Ui, session: &mut Session, now: Duration) -> Option<Request> {
        // Behind another tab nothing of the window is drawn.
        self.focused = false;
        self.shown = false;
        if !self.open {
            return None;
        }
        let mut request = None;
        let Self {
            open,
            key,
            follow_pc,
            show_source,
            top,
            cursor,
            goto,
            error,
            menu_open,
            wheel,
            pc_watch,
            focused,
            shown,
            #[cfg(test)]
            placement,
            #[cfg(test)]
            line_places,
        } = self;
        #[cfg(test)]
        line_places.clear();
        let window = panel::window(ui, key, open)
            .flags(WindowFlags::NO_SCROLLBAR | WindowFlags::NO_SCROLL_WITH_MOUSE);
        #[cfg(test)]
        let window = match placement {
            Some([position, size]) => window
                .position(*position, dear_imgui_rs::Condition::Always)
                .size(*size, dear_imgui_rs::Condition::Always),
            None => window,
        };
        window.build(|| {
            *focused = ui.is_window_focused();
            *shown = true;
            // The mouse over the panel holds the view only while the
            // program runs; a step moves the PC while the lines stand
            // still, and the view follows it.
            let running = session.is_running();
            let mut held = (ui.is_window_hovered() && running) || std::mem::take(menu_open);
            let kind = session.machine().cpu().kind();
            let pc = session.machine().cpu().registers().pc;

            let entered = goto.input(
                ui,
                session.labels(),
                "##goto",
                "Go to address or label",
                panel::px(ui, 160.0),
            );
            ui.same_line();
            if ui.checkbox("Follow PC", follow_pc) && *follow_pc {
                pc_watch.reset();
            }
            let stopped = pc_watch.stopped(running, pc, session.machine().cycles());
            let sources = session.sources();
            if !sources.files.is_empty() {
                ui.same_line();
                ui.checkbox("Source lines", show_source);
            }
            if goto.draw_list(ui) || entered {
                let text = &goto.text;
                match parse_location(text).and_then(|location| {
                    location
                        .resolve(session.labels())
                        .ok_or_else(|| format!("unknown label in `{text}`"))
                }) {
                    Ok(address) => {
                        let bus = session.machine().bus();
                        *top = top_with(kind, &|a| bus.peek(a), address, 4);
                        *cursor = Some(address);
                        // Not taken back at once while the program runs.
                        held = true;
                        *error = None;
                    }
                    Err(message) => *error = Some(message),
                }
            }
            if let Some(message) = error {
                ui.text_colored(palette().error, message.as_str());
            }

            let line_height = ui.text_line_height_with_spacing();
            let count = ((ui.content_region_avail()[1] / line_height) as usize).max(4);
            let bus = session.machine().bus();
            let read = |address: u16| bus.peek(address);
            if ui.is_window_hovered() {
                let lines = panel::wheel_lines(wheel, ui.io().mouse_wheel());
                if lines != 0 {
                    *top = scroll(kind, &read, *top, lines);
                }
            }
            let marker = |address: u16| marker_at(session, address);
            let labels = session.labels();
            let show_source = *show_source;
            let view_at = |top: u16| {
                let mut view = lines(kind, &read, labels, &marker, pc, top, count);
                if show_source {
                    for line in &mut view {
                        line.source = session.source_line_starting_at(line.address).map(|at| {
                            format!(
                                "{}  {}",
                                sources.place(at),
                                expand_tabs(sources.text(at)).trim()
                            )
                        });
                    }
                }
                view.truncate(fitting(&view, count));
                view
            };
            let mut view = view_at(*top);
            if moves_to_pc(*follow_pc, running, held, stopped, shows(&view, pc)) {
                *top = top_with(kind, &read, pc, count / 4);
                view = view_at(*top);
            }

            let mut toggle = None;
            let mut menu_request = None;
            let at_pc = pc_line(session);
            // The code in the font of the values.
            let values = panel::values_font(ui);
            for line in &view {
                draw_labels(ui, &line.labels);
                if let Some(source) = &line.source {
                    ui.text_disabled(format!("     ; {source}"));
                }
                let pc_mark = if line.is_pc { '>' } else { ' ' };
                let head = format!("  {pc_mark} {:04X}  {:<8}  ", line.address, line.bytes);
                // The ID of the address alone: the text changes while
                // running (the PC marker), and the ID would change with it,
                // losing clicks and the menu.
                let clicked = code_line(
                    ui,
                    &format!("{:04X}", line.address),
                    (&head, &line.text),
                    &syntax::instruction(&line.text),
                    if line.is_pc { at_pc } else { PcLine::Other },
                    *cursor == Some(line.address),
                );
                let [left, top_edge] = ui.item_rect_min();
                #[cfg(test)]
                line_places.push((line.address, [left, top_edge]));
                let marker_width = ui.calc_text_size("  ")[0];
                if clicked {
                    *cursor = Some(line.address);
                    let on_marker = ui.io().mouse_pos()[0] < left + marker_width;
                    if on_marker || ui.is_mouse_double_clicked(MouseButton::Left) {
                        toggle = Some(line.address);
                    }
                }
                if line.marker != Marker::None {
                    let color = if line.marker == Marker::Enabled {
                        BREAKPOINT_COLOR
                    } else {
                        DISABLED_COLOR
                    };
                    let radius = line_height * 0.3;
                    let center = [
                        left + marker_width / 2.0,
                        top_edge + line_height / 2.0 - 1.0,
                    ];
                    ui.with_window_draw_list(|draw| {
                        draw.add_circle(center, radius, color).filled(true).build();
                    });
                }
                if let Some(_popup) = ui.begin_popup_context_item() {
                    *menu_open = true;
                    *cursor = Some(line.address);
                    if ui.menu_item_with_shortcut("Run to cursor", "Ctrl+F10") {
                        menu_request = Some(Request::RunToCursor);
                    }
                    if ui.menu_item_with_shortcut("Toggle breakpoint", "F9") {
                        menu_request = Some(Request::ToggleBreakpoint);
                    }
                    if let Some(bank) = session.bank_shown_at(line.address)
                        && ui.menu_item(format!("Breakpoint only in bank {bank}"))
                    {
                        let _ = session.add_breakpoint(Location::Address(line.address), Some(bank));
                    }
                    let paused = !session.is_running();
                    if ui.menu_item_enabled_selected("Set PC here", None::<&str>, false, paused) {
                        let mut registers = session.machine().cpu().registers();
                        registers.pc = line.address;
                        session.set_registers(registers);
                    }
                }
            }
            drop(values);
            if let Some(address) = toggle {
                session.toggle_breakpoint(address);
            }
            if let (Some(Request::RunToCursor), Some(address)) = (menu_request, *cursor) {
                session.run_to(address, now);
            } else {
                request = menu_request;
            }
        });
        request
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `code` at `origin`; `NOP` everywhere else.
    fn memory(origin: u16, code: &'static [u8]) -> impl Fn(u16) -> u8 {
        move |address| {
            code.get(usize::from(address.wrapping_sub(origin)))
                .copied()
                .unwrap_or(0xEA)
        }
    }

    // 8400 LDX #$FF; 8402 TXS; 8403 JSR $84A5; 8406 BRA $8406
    const CODE: &[u8] = &[0xA2, 0xFF, 0x9A, 0x20, 0xA5, 0x84, 0x80, 0xFE];

    #[test]
    fn lines_with_labels_markers_and_the_pc() {
        let read = memory(0x8400, CODE);
        let mut labels = Labels::new();
        labels.add("_RESET_HANDLER", 0x8400);
        labels.add("_VGA_INIT", 0x84A5);
        let marker = |address: u16| match address {
            0x8402 => Marker::Enabled,
            0x8403 => Marker::Disabled,
            _ => Marker::None,
        };
        let view = lines(
            CpuKind::Wdc65c02,
            &read,
            &labels,
            &marker,
            0x8403,
            0x8400,
            4,
        );
        assert_eq!(
            view[0],
            Line {
                address: 0x8400,
                labels: vec!["_RESET_HANDLER".to_string()],
                bytes: "A2 FF".to_string(),
                text: "LDX #$FF".to_string(),
                is_pc: false,
                marker: Marker::None,
                source: None,
            }
        );
        assert_eq!(view[1].marker, Marker::Enabled);
        assert_eq!(view[2].text, "JSR _VGA_INIT");
        assert_eq!(view[2].bytes, "20 A5 84");
        assert!(view[2].is_pc);
        assert_eq!(view[2].marker, Marker::Disabled);
        assert_eq!(view[3].text, "BRA $8406");
    }

    #[test]
    fn top_with_puts_the_address_on_the_given_line() {
        let read = memory(0x8400, CODE);
        assert_eq!(top_with(CpuKind::Wdc65c02, &read, 0x8406, 2), 0x8402);
        assert_eq!(top_with(CpuKind::Wdc65c02, &read, 0x8406, 0), 0x8406);
    }

    #[test]
    fn scrolling_by_instructions() {
        let read = memory(0x8400, CODE);
        let kind = CpuKind::Wdc65c02;
        assert_eq!(scroll(kind, &read, 0x8400, 2), 0x8403);
        assert_eq!(scroll(kind, &read, 0x8403, -2), 0x8400);
        assert_eq!(scroll(kind, &read, 0x8403, 0), 0x8403);
    }

    #[test]
    fn labels_take_rows_of_their_own() {
        let read = memory(0x8400, CODE);
        let mut labels = Labels::new();
        labels.add("_RESET_HANDLER", 0x8400);
        labels.add("start", 0x8400);
        labels.add("loop", 0x8406);
        let view = lines(
            CpuKind::Wdc65c02,
            &read,
            &labels,
            &|_| Marker::None,
            0,
            0x8400,
            4,
        );
        // Rows: 2 labels + LDX, TXS, JSR, 1 label + BRA = 7.
        assert_eq!(fitting(&view, 7), 4);
        assert_eq!(fitting(&view, 6), 3);
        assert_eq!(fitting(&view, 3), 1);
        assert_eq!(fitting(&view, 2), 0);
        // A source line above an instruction takes a row too.
        let mut view = view;
        view[1].source = Some("main.s:3  txs".to_string());
        assert_eq!(fitting(&view, 7), 3);
        assert_eq!(fitting(&view, 8), 4);
    }

    #[test]
    fn the_pc_must_not_be_on_the_last_line() {
        let read = memory(0x8400, CODE);
        let labels = Labels::new();
        let view = lines(
            CpuKind::Wdc65c02,
            &read,
            &labels,
            &|_| Marker::None,
            0,
            0x8400,
            3,
        );
        assert!(shows(&view, 0x8400));
        assert!(shows(&view, 0x8402));
        assert!(!shows(&view, 0x8403), "the last line");
        assert!(!shows(&view, 0x9000));
    }

    #[test]
    fn the_view_holds_while_the_user_works_in_the_panel() {
        // follow, running, held, stopped, shown
        assert!(moves_to_pc(true, true, false, false, false));
        assert!(
            !moves_to_pc(true, true, true, false, false),
            "the mouse is over it"
        );
        assert!(
            !moves_to_pc(true, true, false, false, true),
            "the PC is shown"
        );
        assert!(
            !moves_to_pc(false, true, false, false, false),
            "without Follow PC"
        );
        assert!(
            !moves_to_pc(true, false, false, false, false),
            "paused: scrolled"
        );
        // A step or a stop: to the PC, also without Follow PC and held.
        assert!(moves_to_pc(false, false, true, true, false));
        assert!(!moves_to_pc(false, false, true, true, true));
    }

    #[test]
    fn a_new_stop_of_the_program() {
        let mut watch = PcWatch::default();
        assert!(watch.stopped(false, 0x8000, 10), "first drawn while paused");
        assert!(!watch.stopped(false, 0x8000, 10));
        assert!(!watch.stopped(true, 0x8003, 20), "running");
        assert!(watch.stopped(false, 0x8003, 25), "stopped");
        assert!(watch.stopped(false, 0x9000, 25), "the PC set");
        assert!(watch.stopped(false, 0x9000, 27), "a loop on itself");
        watch.reset();
        assert!(watch.stopped(false, 0x9000, 27), "Follow PC ticked");
    }

    #[test]
    fn a_line_can_be_clicked_while_the_pc_jumps_elsewhere() {
        use std::path::{Path, PathBuf};

        use sbc_core::config::{FileSource, StartupOptions, power_on};
        use sbc_core::serial::NoSerialPorts;

        use crate::test_support::{headless_context, imgui_lock};

        struct Files;
        impl FileSource for Files {
            fn read(&self, path: &Path) -> std::io::Result<Vec<u8>> {
                match path.to_str() {
                    Some("/m/m.cfg") => {
                        Ok(b"CPU 65C02\n$0000-$7FFF RAM\n$8000-$FFFF ROM rom.bin\n".to_vec())
                    }
                    Some("/m/rom.bin") => {
                        let mut rom = vec![0xEA; 0x8000];
                        rom[0x7FFC..].copy_from_slice(&[0x00, 0x80, 0x00, 0x80]);
                        Ok(rom)
                    }
                    _ => Err(std::io::ErrorKind::NotFound.into()),
                }
            }
        }
        let options = StartupOptions {
            config: PathBuf::from("/m/m.cfg"),
            loads: Vec::new(),
            labels: Vec::new(),
            debug_infos: Vec::new(),
        };
        let setup = power_on(&options, &Files, &NoSerialPorts).unwrap();
        let mut session = Session::new(setup, Duration::ZERO);
        session.pause();
        let _lock = imgui_lock();
        let mut context = headless_context();
        let mut panel = DisassemblyPanel {
            placement: Some([[0.0, 0.0], [500.0, 400.0]]),
            ..DisassemblyPanel::default()
        };
        fn frame(
            context: &mut dear_imgui_rs::Context,
            panel: &mut DisassemblyPanel,
            session: &mut Session,
        ) {
            let ui = context.frame();
            panel.draw(ui, session, Duration::ZERO);
            let _ = context.render_legacy();
        }
        frame(&mut context, &mut panel, &mut session);
        frame(&mut context, &mut panel, &mut session);
        let near_reset = panel.top;
        assert!((0x7F00..=0x8000).contains(&near_reset), "${near_reset:04X}");
        let jump = |session: &mut Session, pc: u16| {
            let mut registers = session.machine().cpu().registers();
            registers.pc = pc;
            assert!(session.set_registers(registers));
        };

        // The mouse over the panel while the program runs: the PC elsewhere
        // does not move the view.
        context.io_mut().add_mouse_pos_event([200.0, 200.0]);
        frame(&mut context, &mut panel, &mut session);
        jump(&mut session, 0xC000);
        session.start(sbc_core::debugger::Command::Run, Duration::ZERO);
        frame(&mut context, &mut panel, &mut session);
        frame(&mut context, &mut panel, &mut session);
        assert_eq!(panel.top, near_reset, "held");

        // The mouse away: the view follows again.
        context.io_mut().add_mouse_pos_event([900.0, 900.0]);
        frame(&mut context, &mut panel, &mut session);
        frame(&mut context, &mut panel, &mut session);
        assert!((0xBF00..=0xC000).contains(&panel.top), "${:04X}", panel.top);

        // Paused (a step), the view follows also with the mouse over it.
        session.pause();
        context.io_mut().add_mouse_pos_event([200.0, 200.0]);
        frame(&mut context, &mut panel, &mut session);
        jump(&mut session, 0xA000);
        frame(&mut context, &mut panel, &mut session);
        assert!((0x9F00..=0xA000).contains(&panel.top), "${:04X}", panel.top);
        assert!(panel.follow_pc);
    }

    #[test]
    fn a_click_and_the_menu_survive_the_pc_marker_moving() {
        use std::path::{Path, PathBuf};

        use dear_imgui_rs::Context;
        use sbc_core::config::{FileSource, StartupOptions, power_on};
        use sbc_core::serial::NoSerialPorts;

        use crate::test_support::{headless_context, imgui_lock};

        // $8000: INC $00; JMP $8000 (the loop of manual check UI-17).
        struct Files;
        impl FileSource for Files {
            fn read(&self, path: &Path) -> std::io::Result<Vec<u8>> {
                match path.to_str() {
                    Some("/m/m.cfg") => {
                        Ok(b"CPU 65C02\n$0000-$7FFF RAM\n$8000-$FFFF ROM rom.bin\n".to_vec())
                    }
                    Some("/m/rom.bin") => {
                        let mut rom = vec![0xEA; 0x8000];
                        rom[..5].copy_from_slice(&[0xE6, 0x00, 0x4C, 0x00, 0x80]);
                        rom[0x7FFC..].copy_from_slice(&[0x00, 0x80, 0x00, 0x80]);
                        Ok(rom)
                    }
                    _ => Err(std::io::ErrorKind::NotFound.into()),
                }
            }
        }
        let options = StartupOptions {
            config: PathBuf::from("/m/m.cfg"),
            loads: Vec::new(),
            labels: Vec::new(),
            debug_infos: Vec::new(),
        };
        let setup = power_on(&options, &Files, &NoSerialPorts).unwrap();
        let mut session = Session::new(setup, Duration::ZERO);
        session.pause();
        let _lock = imgui_lock();
        let mut context = headless_context();
        let mut panel = DisassemblyPanel {
            placement: Some([[0.0, 0.0], [500.0, 400.0]]),
            ..DisassemblyPanel::default()
        };
        fn frame(context: &mut Context, panel: &mut DisassemblyPanel, session: &mut Session) {
            let ui = context.frame();
            panel.draw(ui, session, Duration::ZERO);
            let _ = context.render_legacy();
        }
        // The PC moves as in the loop: $8000, $8002, $8000, …
        let set_pc = |session: &mut Session, pc: u16| {
            let mut registers = session.machine().cpu().registers();
            registers.pc = pc;
            assert!(session.set_registers(registers));
        };
        frame(&mut context, &mut panel, &mut session);
        frame(&mut context, &mut panel, &mut session);
        let [left, top] = panel
            .line_places
            .iter()
            .find(|(address, _)| *address == 0x8002)
            .map(|(_, place)| *place)
            .expect("the line of $8002");
        let on_margin = [left + 2.0, top + 4.0];

        // Pressed while the PC is at $8000, released while it is at $8002.
        context.io_mut().add_mouse_pos_event(on_margin);
        frame(&mut context, &mut panel, &mut session);
        context
            .io_mut()
            .add_mouse_button_event(MouseButton::Left, true);
        frame(&mut context, &mut panel, &mut session);
        set_pc(&mut session, 0x8002);
        context
            .io_mut()
            .add_mouse_button_event(MouseButton::Left, false);
        frame(&mut context, &mut panel, &mut session);
        assert_eq!(
            session.debugger().breakpoints().at(0x8002).count(),
            1,
            "the breakpoint is set"
        );

        // The menu of the line stays open while the PC marker moves.
        context
            .io_mut()
            .add_mouse_button_event(MouseButton::Right, true);
        frame(&mut context, &mut panel, &mut session);
        context
            .io_mut()
            .add_mouse_button_event(MouseButton::Right, false);
        frame(&mut context, &mut panel, &mut session);
        for pc in [0x8000, 0x8002, 0x8000] {
            set_pc(&mut session, pc);
            frame(&mut context, &mut panel, &mut session);
            assert!(panel.menu_open, "the menu is open at PC ${pc:04X}");
        }
    }
}
