//! The panel *Source* (`docs/manual.md`, section 3.4; plan step 47): a
//! source file of the debug files of ld65 around the PC, with the number of
//! each line and the address of each line that made code; the line of the
//! PC marked as in the disassembly; *Follow PC*.

use dear_imgui_rs::{StyleColor, Ui, WindowFlags, WindowKey};

use crate::layout::Options;
use crate::panel;
use crate::session::Session;
use crate::source_files::SourceRef;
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

    /// Draws the panel.
    pub fn draw(&mut self, ui: &Ui, session: &Session) {
        if !self.open {
            return;
        }
        let Self {
            open,
            key,
            follow_pc,
            file,
            file_name,
            top,
            cursor,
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
        window.build(|| {
            let sources = session.sources();
            if sources.files.is_empty() {
                let _wrap = ui.push_text_wrap_pos(0.0);
                ui.text_disabled(
                    "No source: give the debug file of ld65 (ld65 --dbgfile) with DEBUGINFO in \
                     the configuration or with --dbg on the command line.",
                );
                return;
            }
            // The file of the name kept, if it is still there.
            if let Some(found) = sources
                .files
                .iter()
                .position(|source| source.name == *file_name)
            {
                *file = found;
            }
            *file = (*file).min(sources.files.len() - 1);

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

            let held = ui.is_window_hovered();
            let line_height = ui.text_line_height_with_spacing();
            let count = ((ui.content_region_avail()[1] / line_height) as usize).max(4);
            let length = source.lines.len();
            if held {
                let wheel = ui.io().mouse_wheel();
                if wheel != 0.0 {
                    let moved = (*top as i64 - (wheel * 3.0) as i64).max(0) as usize;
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
                if ui
                    .selectable_config(format!("{text}###{index}"))
                    .selected(*cursor == Some(line))
                    .build()
                {
                    *cursor = Some(line);
                }
                drop(color);
            }
        });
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
