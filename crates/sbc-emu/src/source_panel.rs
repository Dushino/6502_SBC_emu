//! The panel *Source* (`docs/manual.md`, section 3.4; plan steps 47 to
//! 49): a source file of the debug files of ld65 around the PC, with the
//! number of each line and the address of each line that made code; the
//! line of the PC marked as in the disassembly; *Follow PC*; breakpoints on
//! lines (the margin, a double click, F9, the menu of a line), run to the
//! line, set the PC there. A program of `zapc` is shown in its `.zap` files
//! or in its assembly (the combo of the level).

use std::time::Duration;

use dear_imgui_rs::{MouseButton, SelectableFlags, StyleColor, Ui, WindowFlags, WindowKey};

use crate::disassembly_panel::BREAKPOINT_COLOR;

use crate::layout::Options;
use crate::panel;
use crate::session::Session;
use crate::source_files::{SourceLevel, SourceRef};
use crate::theme::palette;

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

/// The panel and what it remembers between frames.
pub struct SourcePanel {
    /// Whether the panel is shown.
    pub open: bool,
    key: WindowKey,
    /// The view keeps the line of the PC visible.
    follow_pc: bool,
    /// The file shown (an index into the source files of the machine).
    file: usize,
    /// The name of the file shown, to find it again after a power cycle.
    file_name: String,
    /// The first line of the view, from 0.
    top: usize,
    /// The selected line.
    cursor: Option<SourceRef>,
    /// The part of a turn of the mouse wheel not scrolled yet.
    wheel: f32,
    /// The panel had the keyboard focus in the last frame (F11, F10, F9
    /// and Ctrl+F10 then act on source lines).
    focused: bool,
    /// The context menu of a line was open in the last frame.
    menu_open: bool,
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
            cursor: None,
            wheel: 0.0,
            focused: false,
            menu_open: false,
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

    /// Whether the panel has the keyboard focus (with a source shown): F11,
    /// F10, F9 and Ctrl+F10 act on source lines.
    pub fn has_focus(&self) -> bool {
        self.open && self.focused
    }

    /// The selected line, for F9 and Ctrl+F10.
    pub fn cursor(&self) -> Option<SourceRef> {
        self.cursor
    }

    /// Selects `line` (as a click on it does).
    #[cfg(test)]
    pub fn select(&mut self, line: SourceRef) {
        self.cursor = Some(line);
    }

    /// Draws the panel; a breakpoint toggled, a run to a line or the PC set
    /// there are carried out on `session`.
    pub fn draw(&mut self, ui: &Ui, session: &mut Session, now: Duration) {
        if !self.open {
            self.focused = false;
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
            cursor,
            wheel,
            focused,
            menu_open,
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
            // Without a source the keys keep their usual meaning.
            *focused = false;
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
            let names: Vec<&str> = sources
                .files
                .iter()
                .map(|source| source.name.as_str())
                .collect();
            ui.set_next_item_width(panel::px(ui, 220.0));
            if ui.combo_simple_string("##source file", file, &names) {
                *top = 0;
                *follow_pc = false;
            }
            ui.same_line();
            ui.checkbox("Follow PC", follow_pc);
            let source = &sources.files[*file];
            if let Some(note) = &source.note {
                let _wrap = ui.push_text_wrap_pos(0.0);
                ui.text_colored(palette().notice, note);
            }

            // As in the disassembly: the mouse holds the view only while the
            // program runs, a step moves it to the PC.
            let held =
                (ui.is_window_hovered() && session.is_running()) || std::mem::take(menu_open);
            let line_height = ui.text_line_height_with_spacing();
            let count = ((ui.content_region_avail()[1] / line_height) as usize).max(4);
            let length = source.lines.len();
            if ui.is_window_hovered() {
                let lines = panel::wheel_lines(wheel, ui.io().mouse_wheel());
                if lines != 0 {
                    let moved = (*top as i64 + i64::from(lines)).max(0) as usize;
                    *top = moved.min(length.saturating_sub(count));
                    *follow_pc = false;
                }
            }
            let pc = session.machine().cpu().registers().pc;
            let pc_line = session.source_line_at(pc);
            if let Some(line) = pc_line
                && *follow_pc
                && !held
                && (line.file != *file || !shows(*top, count, line.line as usize - 1))
            {
                *file = line.file;
                let length = sources.files[line.file].lines.len();
                *top = top_with(line.line as usize - 1, count / 4, count, length);
            }
            let source = &sources.files[*file];
            file_name.clone_from(&source.name);
            *top = (*top).min(source.lines.len().saturating_sub(1));

            // The source in the font of the values.
            let _values = panel::values_font(ui);
            for (index, text) in source.lines.iter().enumerate().skip(*top).take(count) {
                let line = SourceRef {
                    file: *file,
                    line: index as u32 + 1,
                };
                let is_pc = pc_line == Some(line);
                let address = session
                    .source_address(line)
                    .map_or_else(|| "    ".to_string(), |address| format!("{address:04X}"));
                let mark = if is_pc { '>' } else { ' ' };
                let text = format!(
                    "  {mark} {:>5}  {address}  {}",
                    index + 1,
                    expand_tabs(text)
                );
                let color = is_pc.then(|| ui.push_style_color(StyleColor::Text, palette().pc));
                // `###`: the ID of the line alone (the mark of the PC changes).
                let clicked = ui
                    .selectable_config(format!("{text}###{index}"))
                    .selected(*cursor == Some(line))
                    .flags(SelectableFlags::ALLOW_DOUBLE_CLICK)
                    .build();
                drop(color);
                let [left, top_edge] = ui.item_rect_min();
                let marker_width = ui.calc_text_size("  ")[0];
                if clicked {
                    *cursor = Some(line);
                    let on_marker = ui.io().mouse_pos()[0] < left + marker_width;
                    if on_marker || ui.is_mouse_double_clicked(MouseButton::Left) {
                        action = Some(Action::Toggle(line));
                    }
                }
                if let Some(enabled) = session.source_marker(line) {
                    let color = if enabled {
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
                    *cursor = Some(line);
                    let _text = panel::text_font(ui);
                    if ui.menu_item_with_shortcut("Run to cursor", "Ctrl+F10") {
                        action = Some(Action::RunTo(line));
                    }
                    if ui.menu_item_with_shortcut("Toggle breakpoint", "F9") {
                        action = Some(Action::Toggle(line));
                    }
                    let paused = !session.is_running();
                    if ui.menu_item_enabled_selected("Set PC here", None::<&str>, false, paused) {
                        action = Some(Action::SetPc(line));
                    }
                }
            }
        });
        match action {
            Some(Action::Level(level)) => {
                // Other files: the view starts anew (at the PC with Follow
                // PC).
                session.set_source_level(level);
                self.file = 0;
                self.file_name.clear();
                self.top = 0;
                self.cursor = None;
            }
            Some(Action::Toggle(line)) => session.toggle_source_breakpoint(line),
            Some(Action::RunTo(line)) => run_to_line(session, line, now),
            Some(Action::SetPc(line)) => {
                if let Some(address) = session.source_line_address(line) {
                    let mut registers = session.machine().cpu().registers();
                    registers.pc = address;
                    session.set_registers(registers);
                }
            }
            None => {}
        }
    }
}

/// What the user chose on a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    /// Show the sources of another level.
    Level(SourceLevel),
    /// Toggle the breakpoint of the line.
    Toggle(SourceRef),
    /// Run to the line.
    RunTo(SourceRef),
    /// Set the PC to the first address of the line.
    SetPc(SourceRef),
}

/// The mark of a disabled breakpoint, as in the disassembly.
const DISABLED_COLOR: dear_imgui_rs::ImColor32 =
    dear_imgui_rs::ImColor32::from_rgba(150, 110, 110, 255);

/// Runs to the first address of `line` (or of the next line with code).
pub fn run_to_line(session: &mut Session, line: SourceRef, now: Duration) {
    if let Some(address) = session.source_line_address(line) {
        session.run_to(address, now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
