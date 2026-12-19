//! The panel *Source* (`docs/manual.md`, section 3.4; plan steps 47 to
//! 49): a source file of the debug files of ld65 around the PC, with the
//! number of each line and the address of each line that made code; the
//! line of the PC marked as in the disassembly; *Follow PC*; breakpoints on
//! lines (the margin, a double click, F9, the menu of a line), run to the
//! line, set the PC there. A program of `zapc` is shown in its `.zap` files
//! or in its assembly (the combo of the level). Code without a `.zap` line
//! is shown in its assembly, code without any source line as disassembly
//! (plan step 50); the instructions of a `.zap` line F11 goes through are
//! shown in the assembly too (plan step 51).

use std::time::Duration;

use dear_imgui_rs::{MouseButton, Ui, WindowFlags, WindowKey};

use crate::disassembly_panel::{self as code, BREAKPOINT_COLOR, Marker, PcWatch};

use crate::layout::Options;
use crate::panel;
use crate::session::Session;
use crate::source_files::{SourceLevel, SourceRef};
use crate::syntax;
use crate::theme::{PcLine, palette};

/// The columns a tab moves the text to.
const TAB: usize = 8;

/// `text` with its tabs as spaces (Dear ImGui draws no tabs).
pub fn expand_tabs(text: &str) -> String {
    let mut expanded = String::with_capacity(text.len());
    let mut column = 0;
    for char in text.chars() {
        if char == '\t' {
            let spaces = TAB - column % TAB;
            expanded.extend(std::iter::repeat_n(' ', spaces));
            column += spaces;
        } else {
            expanded.push(char);
            column += 1;
        }
    }
    expanded
}

/// The first line of a view of `count` lines of a file of `length` lines
/// that shows the line `line` (from 0) as its line number `before`.
pub fn top_with(line: usize, before: usize, count: usize, length: usize) -> usize {
    line.saturating_sub(before)
        .min(length.saturating_sub(count.max(1)))
}

/// Whether the view from `top` of `count` lines shows `line` (from 0), the
/// last line of the view excepted (as in the disassembly).
pub fn shows(top: usize, count: usize, line: usize) -> bool {
    line >= top && line + 1 < top + count
}

/// What stands before the text of a line: the mark of the PC, the number of
/// the line (from 1) and its address (spaces for a line without code).
fn line_head(is_pc: bool, number: usize, address: &str) -> String {
    let mark = if is_pc { '>' } else { ' ' };
    format!("  {mark} {number:>5}  {address:>4}  ")
}

/// Behind how many characters of [`line_head`] the vertical lines between
/// the columns are: in the middle of the gaps before and after the address.
const COLUMNS: [usize; 2] = [10, 16];

/// The last entry of the list of files: the disassembly around the PC.
const DISASSEMBLY: &str = "(disassembly)";

/// The selected line: a source line, or an instruction of the disassembly
/// shown for code without a source (plan step 50).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cursor {
    /// A line of a source file.
    Line(SourceRef),
    /// The instruction at an address.
    Address(u16),
}

/// The panel and what it remembers between frames.
pub struct SourcePanel {
    /// Whether the panel is shown.
    pub open: bool,
    key: WindowKey,
    /// While the program runs, the view keeps the line of the PC visible.
    follow_pc: bool,
    /// The file shown (an index into the source files of the machine).
    file: usize,
    /// The name of the file shown, to find it again after a power cycle.
    file_name: String,
    /// The first line of the view, from 0.
    top: usize,
    /// The disassembly is shown instead of a file (the code at the PC has
    /// no source line).
    disassembly: bool,
    /// The first address of the disassembly.
    code_top: u16,
    /// The selected line.
    cursor: Option<Cursor>,
    /// The part of a turn of the mouse wheel not scrolled yet.
    wheel: f32,
    /// The panel had the keyboard focus in the last frame.
    focused: bool,
    /// The panel showed code in the last frame (not closed, behind another
    /// tab or without a source).
    shown: bool,
    /// The context menu of a line was open in the last frame.
    menu_open: bool,
    /// The last stop of the program the view went to.
    pc_watch: PcWatch,
    /// The line of the PC in the last frame: F11 into a `.zap` line shows
    /// the same PC in the assembly (plan step 52).
    pc_line_seen: Option<SourceRef>,
    /// Where the tests put the window.
    #[cfg(test)]
    placement: Option<[[f32; 2]; 2]>,
}

impl Default for SourcePanel {
    fn default() -> Self {
        Self {
            open: true,
            key: panel::key("source", "Source"),
            follow_pc: true,
            file: 0,
            file_name: String::new(),
            top: 0,
            disassembly: false,
            code_top: 0,
            cursor: None,
            wheel: 0.0,
            focused: false,
            shown: false,
            menu_open: false,
            pc_watch: PcWatch::default(),
            pc_line_seen: None,
            #[cfg(test)]
            placement: None,
        }
    }
}

impl SourcePanel {
    /// The panel, shown or not.
    pub fn new(open: bool) -> Self {
        Self {
            open,
            ..Self::default()
        }
    }

    /// Its identity in the layout.
    pub fn key(&self) -> &WindowKey {
        &self.key
    }

    /// Keeps *Follow PC*, the file and the line shown.
    pub fn save_options(&self, options: &mut Options) {
        options.set_flag("source.follow_pc", self.follow_pc);
        options.set("source.file", &self.file_name);
        options.set("source.top", self.top + 1);
    }

    /// Takes them back.
    pub fn load_options(&mut self, options: &Options) {
        if let Some(follow) = options.flag("source.follow_pc") {
            self.follow_pc = follow;
        }
        if let Some(name) = options.get("source.file") {
            self.file_name = name.to_string();
        }
        if let Some(top) = options.number::<usize>("source.top") {
            self.top = top.saturating_sub(1);
        }
    }

    /// Whether the panel had the keyboard focus (with a source shown) in the
    /// last frame.
    pub fn has_focus(&self) -> bool {
        self.focused
    }

    /// Whether it showed code in the last frame.
    pub fn is_shown(&self) -> bool {
        self.shown
    }

    /// The selected line, for F9 and Ctrl+F10.
    pub fn cursor(&self) -> Option<Cursor> {
        self.cursor
    }

    /// Selects `line` (as a click on it does).
    #[cfg(test)]
    pub fn select(&mut self, line: SourceRef) {
        self.cursor = Some(Cursor::Line(line));
    }

    /// Whether *Follow PC* is on.
    #[cfg(test)]
    pub fn follows(&self) -> bool {
        self.follow_pc
    }

    /// Whether the disassembly is shown instead of a file.
    #[cfg(test)]
    pub fn shows_disassembly(&self) -> bool {
        self.disassembly
    }

    /// Draws the panel; a breakpoint toggled, a run to a line or the PC set
    /// there are carried out on `session`.
    pub fn draw(&mut self, ui: &Ui, session: &mut Session, now: Duration) {
        // Behind another tab nothing of the window is drawn.
        self.focused = false;
        self.shown = false;
        if !self.open {
            return;
        }
        let mut action = None;
        let Self {
            open,
            key,
            follow_pc,
            file,
            file_name,
            top,
            disassembly,
            code_top,
            cursor,
            wheel,
            focused,
            shown,
            menu_open,
            pc_watch,
            pc_line_seen,
            #[cfg(test)]
            placement,
        } = self;
        let window = panel::window(ui, key, open)
            .flags(WindowFlags::NO_SCROLLBAR | WindowFlags::NO_SCROLL_WITH_MOUSE);
        #[cfg(test)]
        let window = match placement {
            Some([position, size]) => window
                .position(*position, dear_imgui_rs::Condition::Always)
                .size(*size, dear_imgui_rs::Condition::Always),
            None => window,
        };
        let session_view: &Session = session;
        window.build(|| {
            let session = session_view;
            // Without a source the keys keep their usual meaning: the
            // panel does not count as shown.
            let sources = session.sources();
            if sources.files.is_empty() {
                let _wrap = ui.push_text_wrap_pos(0.0);
                ui.text_disabled(
                    "No source: give the debug file of ld65 (ld65 --dbgfile) with DEBUGINFO in \
                     the configuration or with --dbg on the command line.",
                );
                return;
            }
            *focused = ui.is_window_focused();
            *shown = true;
            // The file of the name kept, if it is still there.
            if let Some(found) = sources
                .files
                .iter()
                .position(|source| source.name == *file_name)
            {
                *file = found;
            }
            *file = (*file).min(sources.files.len() - 1);

            if session.has_zap() {
                let labels = SourceLevel::ALL.map(SourceLevel::label);
                let level = session.source_level();
                let mut index = SourceLevel::ALL
                    .iter()
                    .position(|item| *item == level)
                    .unwrap_or(0);
                ui.set_next_item_width(panel::px(ui, 100.0));
                if ui.combo_simple_string("##source level", &mut index, &labels) {
                    action = Some(Action::Level(SourceLevel::ALL[index]));
                }
                ui.same_line();
            }
            let mut names: Vec<&str> = sources
                .files
                .iter()
                .map(|source| source.name.as_str())
                .collect();
            names.push(DISASSEMBLY);
            let mut chosen = if *disassembly {
                sources.files.len()
            } else {
                *file
            };
            ui.set_next_item_width(panel::px(ui, 220.0));
            // Choosing a file does not switch *Follow PC* off: the next
            // step or stop goes back to the PC.
            let picked = ui.combo_simple_string("##source file", &mut chosen, &names);
            if picked {
                *disassembly = chosen == sources.files.len();
                if !*disassembly {
                    if chosen != *file {
                        *top = 0;
                    }
                    *file = chosen;
                }
            }
            ui.same_line();
            if ui.checkbox("Follow PC", follow_pc) && *follow_pc {
                pc_watch.reset();
            }

            // As in the disassembly: after a step or a stop the view goes
            // to the PC; while the program runs it follows the PC with
            // *Follow PC*, unless the user works in the panel.
            let running = session.is_running();
            let pc = session.machine().cpu().registers().pc;
            let pc_line = session.pc_line();
            let stopped = pc_watch.stopped(running, pc, session.machine().cycles())
                || (!running && pc_line != *pc_line_seen);
            *pc_line_seen = pc_line;
            let held = (ui.is_window_hovered() && running) || std::mem::take(menu_open) || picked;
            let reveal = stopped || (*follow_pc && running && !held);
            // The disassembly only at a stop: while running, the PC may
            // pass through code without a source many times a frame.
            let mut to_line = None;
            match pc_line {
                Some(line) if reveal => {
                    if *disassembly || line.file != *file {
                        *disassembly = false;
                        *file = line.file;
                        *top = usize::MAX;
                    }
                    to_line = Some(line);
                }
                None if stopped => *disassembly = true,
                _ => {}
            }

            if *disassembly {
                ui.text_disabled("Code without a source line: its disassembly");
            } else {
                let source = &sources.files[*file];
                let _wrap = ui.push_text_wrap_pos(0.0);
                if let Some(note) = &source.note {
                    ui.text_colored(palette().notice, note);
                }
                let stepped = session
                    .stepped_line()
                    .filter(|_| pc_line.is_some_and(|line| line.file == *file));
                if let Some(line) = stepped {
                    ui.text_disabled(format!(
                        "The instructions of {}:  {}",
                        sources.place(line),
                        sources.text(line).trim()
                    ));
                } else if source.fallback {
                    ui.text_disabled(
                        "The assembly of code without `.zap` lines (a block `asm`, a routine \
                         written in assembly)",
                    );
                }
            }

            let line_height = ui.text_line_height_with_spacing();
            let count = ((ui.content_region_avail()[1] / line_height) as usize).max(4);
            let wheel_lines = if ui.is_window_hovered() {
                panel::wheel_lines(wheel, ui.io().mouse_wheel())
            } else {
                0
            };
            if *disassembly {
                draw_code(
                    ui,
                    session,
                    (code_top, count, wheel_lines),
                    reveal && pc_line.is_none(),
                    cursor,
                    menu_open,
                    &mut action,
                );
                return;
            }

            let source = &sources.files[*file];
            let length = source.lines.len();
            if wheel_lines != 0 {
                let from = (*top).min(length);
                let moved = (from as i64 + i64::from(wheel_lines)).max(0) as usize;
                *top = moved.min(length.saturating_sub(count));
            }
            if let Some(line) = to_line
                && (*top == usize::MAX || !shows(*top, count, line.line as usize - 1))
            {
                *top = top_with(line.line as usize - 1, count / 4, count, length);
            }
            file_name.clone_from(&source.name);
            *top = (*top).min(length.saturating_sub(1));

            // The source in the font of the values.
            let _values = panel::values_font(ui);
            let at_pc = code::pc_line(session);
            let [left, first] = ui.cursor_screen_pos();
            for (index, text) in source.lines.iter().enumerate().skip(*top).take(count) {
                let line = SourceRef {
                    file: *file,
                    line: index as u32 + 1,
                };
                let is_pc = pc_line == Some(line);
                let address = session
                    .source_address(line)
                    .map_or_else(String::new, |address| format!("{address:04X}"));
                let head = line_head(is_pc, index + 1, &address);
                // The ID of the line alone (the mark of the PC changes).
                let clicked = code::code_line(
                    ui,
                    &index.to_string(),
                    (&head, &expand_tabs(text)),
                    source.pieces.get(index).map_or(&[], Vec::as_slice),
                    if is_pc { at_pc } else { PcLine::Other },
                    *cursor == Some(Cursor::Line(line)),
                );
                let this = Cursor::Line(line);
                if let Some(chosen) = line_events(ui, clicked, session.source_marker(line)) {
                    *cursor = Some(this);
                    if chosen {
                        action = Some(Action::Toggle(this));
                    }
                }
                if let Some(choice) = line_menu(ui, session, this, cursor, menu_open) {
                    action = Some(choice);
                }
            }
            // Over all the lines, so that they are not broken between them.
            let last = ui.cursor_screen_pos()[1];
            ui.with_window_draw_list(|draw| {
                for column in COLUMNS {
                    let x = (left + ui.calc_text_size("0".repeat(column))[0]).floor();
                    draw.add_line([x, first], [x, last], palette().columns)
                        .build();
                }
            });
        });
        match action {
            Some(Action::Level(level)) => {
                // Other files: the view starts anew (at the PC when paused
                // or with Follow PC).
                session.set_source_level(level);
                self.file = 0;
                self.file_name.clear();
                self.top = 0;
                self.disassembly = false;
                self.cursor = None;
                self.pc_watch.reset();
            }
            Some(Action::Toggle(cursor)) => toggle_breakpoint(session, cursor),
            Some(Action::RunTo(cursor)) => run_to_cursor(session, cursor, now),
            Some(Action::SetPc(cursor)) => {
                if let Some(address) = cursor_address(session, cursor) {
                    let mut registers = session.machine().cpu().registers();
                    registers.pc = address;
                    session.set_registers(registers);
                }
            }
            None => {}
        }
    }
}

/// Draws the disassembly from `*top` in `count` rows instead of a file
/// (code without a source line, plan step 50), scrolled by `wheel_lines`;
/// with `reveal`, the view goes to the PC when it does not show it.
fn draw_code(
    ui: &Ui,
    session: &Session,
    (top, count, wheel_lines): (&mut u16, usize, i32),
    reveal: bool,
    cursor: &mut Option<Cursor>,
    menu_open: &mut bool,
    action: &mut Option<Action>,
) {
    let kind = session.machine().cpu().kind();
    let pc = session.machine().cpu().registers().pc;
    let bus = session.machine().bus();
    let read = |address: u16| bus.peek(address);
    let marker = |address: u16| code::marker_at(session, address);
    let view_at = |top: u16| {
        let mut view = code::lines(kind, &read, session.labels(), &marker, pc, top, count);
        view.truncate(code::fitting(&view, count));
        view
    };
    if wheel_lines != 0 {
        *top = code::scroll(kind, &read, *top, wheel_lines);
    }
    let mut view = view_at(*top);
    if reveal && !code::shows(&view, pc) {
        *top = code::top_with(kind, &read, pc, count / 4);
        view = view_at(*top);
    }
    let _values = panel::values_font(ui);
    for line in &view {
        code::draw_labels(ui, &line.labels);
        let mark = if line.is_pc { '>' } else { ' ' };
        let head = format!("  {mark} {:04X}  {:<8}  ", line.address, line.bytes);
        let this = Cursor::Address(line.address);
        let clicked = code::code_line(
            ui,
            &format!("code{:04X}", line.address),
            (&head, &line.text),
            &syntax::instruction(&line.text),
            if line.is_pc {
                code::pc_line(session)
            } else {
                PcLine::Other
            },
            *cursor == Some(this),
        );
        let marker = match line.marker {
            Marker::None => None,
            Marker::Enabled => Some(true),
            Marker::Disabled => Some(false),
        };
        if let Some(toggle) = line_events(ui, clicked, marker) {
            *cursor = Some(this);
            if toggle {
                *action = Some(Action::Toggle(this));
            }
        }
        if let Some(choice) = line_menu(ui, session, this, cursor, menu_open) {
            *action = Some(choice);
        }
    }
}

/// Draws the breakpoint dot of the line just drawn (`marker`: enabled, or
/// only disabled breakpoints); for a click on it (`clicked`), whether it
/// was on the margin or a double click (toggle the breakpoint).
fn line_events(ui: &Ui, clicked: bool, marker: Option<bool>) -> Option<bool> {
    let [left, top_edge] = ui.item_rect_min();
    let marker_width = ui.calc_text_size("  ")[0];
    if let Some(enabled) = marker {
        let color = if enabled {
            BREAKPOINT_COLOR
        } else {
            code::DISABLED_COLOR
        };
        let line_height = ui.text_line_height_with_spacing();
        let radius = line_height * 0.3;
        let center = [
            left + marker_width / 2.0,
            top_edge + line_height / 2.0 - 1.0,
        ];
        ui.with_window_draw_list(|draw| {
            draw.add_circle(center, radius, color).filled(true).build();
        });
    }
    clicked.then(|| {
        ui.io().mouse_pos()[0] < left + marker_width
            || ui.is_mouse_double_clicked(MouseButton::Left)
    })
}

/// The menu of the line just drawn (`this`), selecting it while open.
fn line_menu(
    ui: &Ui,
    session: &Session,
    this: Cursor,
    cursor: &mut Option<Cursor>,
    menu_open: &mut bool,
) -> Option<Action> {
    let _popup = ui.begin_popup_context_item()?;
    *menu_open = true;
    *cursor = Some(this);
    let _text = panel::text_font(ui);
    let mut action = None;
    if ui.menu_item_with_shortcut("Run to cursor", "Ctrl+F10") {
        action = Some(Action::RunTo(this));
    }
    if ui.menu_item_with_shortcut("Toggle breakpoint", "F9") {
        action = Some(Action::Toggle(this));
    }
    let paused = !session.is_running();
    if ui.menu_item_enabled_selected("Set PC here", None::<&str>, false, paused) {
        action = Some(Action::SetPc(this));
    }
    action
}

/// What the user chose on a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    /// Show the sources of another level.
    Level(SourceLevel),
    /// Toggle the breakpoint of the line.
    Toggle(Cursor),
    /// Run to the line.
    RunTo(Cursor),
    /// Set the PC to the first address of the line.
    SetPc(Cursor),
}

/// The address of the line `cursor`: of an instruction, or the first of a
/// source line (or of the next line with code).
fn cursor_address(session: &Session, cursor: Cursor) -> Option<u16> {
    match cursor {
        Cursor::Line(line) => session.source_line_address(line),
        Cursor::Address(address) => Some(address),
    }
}

/// Toggles the breakpoint of the line `cursor` (F9, the margin).
pub fn toggle_breakpoint(session: &mut Session, cursor: Cursor) {
    match cursor {
        Cursor::Line(line) => session.toggle_source_breakpoint(line),
        Cursor::Address(address) => session.toggle_breakpoint(address),
    }
}

/// Runs to the line `cursor` (Ctrl+F10): its first address, or that of the
/// next line with code.
pub fn run_to_cursor(session: &mut Session, cursor: Cursor, now: Duration) {
    if let Some(address) = cursor_address(session, cursor) {
        session.run_to(address, now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lines_between_the_columns_are_in_the_gaps() {
        for (number, address) in [(1, ""), (99_999, "FFFF")] {
            let head = line_head(true, number, address);
            assert_eq!(head.len(), 17);
            for column in COLUMNS {
                assert_eq!(&head[column - 1..=column], "  ", "`{head}` at {column}");
            }
        }
        assert_eq!(line_head(true, 202, "84BC"), "  >   202  84BC  ");
        assert_eq!(line_head(false, 7, ""), "        7        ");
    }

    #[test]
    fn tabs_become_spaces() {
        assert_eq!(expand_tabs("\tLDA #1"), "        LDA #1");
        assert_eq!(expand_tabs("reset:\tsei"), "reset:  sei");
        assert_eq!(expand_tabs("ab\tc\td"), "ab      c       d");
    }

    #[test]
    fn the_view_around_a_line() {
        assert_eq!(top_with(100, 5, 20, 500), 95);
        assert_eq!(top_with(2, 5, 20, 500), 0);
        assert_eq!(top_with(495, 5, 20, 500), 480, "the end of the file");
        assert_eq!(top_with(3, 5, 20, 10), 0, "a short file");
        assert!(shows(10, 20, 10));
        assert!(shows(10, 20, 28));
        assert!(!shows(10, 20, 29), "not on the last line");
        assert!(!shows(10, 20, 9));
    }
}
