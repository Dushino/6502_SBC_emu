//! The *Load program* dialog (specification, section 10; decision D5): a
//! file browser drawn with Dear ImGui, the RAM bank, *Load* and *Cancel*.
//! It is an ordinary window, so the program can be paused while it is
//! open; loading works only while paused.

use std::path::{Path, PathBuf};

use dear_imgui_rs::{Condition, MouseButton, Ui, WindowFlags};
use sbc_core::config::DiskFiles;

use crate::file_browser::FileBrowser;
use crate::layout::Options;
use crate::panel;
use crate::session::Session;

/// Title of the window.
const TITLE: &str = "Load program";
/// Size when it opens.
const SIZE: [f32; 2] = [600.0, 440.0];
/// The colour of the error under the list.
pub const ERROR_COLOR: [f32; 4] = [1.0, 0.4, 0.4, 1.0];

/// The choices of the bank field.
pub fn bank_names(bank_count: usize) -> Vec<String> {
    (0..bank_count).map(|bank| format!("bank {bank}")).collect()
}

/// The label of an entry: directories end with `/`.
pub fn entry_label(name: &str, is_dir: bool) -> String {
    if is_dir {
        format!("{name}/")
    } else {
        name.to_string()
    }
}

/// The dialog and what it keeps between openings (the directory, the
/// filter).
pub struct LoadDialog {
    open: bool,
    /// Opened in this frame: placed in the middle and focused.
    appearing: bool,
    browser: FileBrowser,
    /// The directory field.
    dir_text: String,
    /// The file name field.
    file_text: String,
    /// What the fields were last set from: they follow the browser only
    /// when it changes, so that typing into them is not overwritten.
    shown_dir: PathBuf,
    shown_selection: Option<PathBuf>,
    /// The chosen bank (with `MBANK`).
    bank: usize,
    /// Why the last load failed.
    error: Option<String>,
}

impl LoadDialog {
    /// The dialog, first showing `dir`.
    pub fn new(dir: &Path) -> Self {
        let browser = FileBrowser::new(dir);
        Self {
            open: false,
            appearing: false,
            dir_text: browser.dir().display().to_string(),
            shown_dir: browser.dir().to_path_buf(),
            browser,
            file_text: String::new(),
            shown_selection: None,
            bank: 0,
            error: None,
        }
    }

    /// Keeps the directory shown and *All files*.
    pub fn save_options(&self, options: &mut Options) {
        options.set("load.dir", self.browser.dir().display());
        options.set_flag("load.all_files", self.browser.all_files());
    }

    /// Takes them back (a directory that is gone is left out).
    pub fn load_options(&mut self, options: &Options) {
        if let Some(dir) = options
            .get("load.dir")
            .map(Path::new)
            .filter(|dir| dir.is_dir())
        {
            self.browser.open_dir(dir);
        }
        if let Some(all_files) = options.flag("load.all_files") {
            self.browser.set_all_files(all_files);
        }
    }

    /// Opens the dialog in the directory shown last, read again; the bank
    /// selected now is offered.
    pub fn open(&mut self, session: &Session) {
        self.open = true;
        self.appearing = true;
        self.browser.refresh();
        self.error = None;
        self.bank = session
            .machine()
            .bus()
            .selected_bank()
            .map_or(0, usize::from);
    }

    /// Lets the fields follow the browser after it changed.
    fn follow_browser(&mut self) {
        if self.browser.dir() != self.shown_dir {
            self.shown_dir = self.browser.dir().to_path_buf();
            self.dir_text = self.shown_dir.display().to_string();
        }
        let selection = self.browser.selected().map(Path::to_path_buf);
        if selection != self.shown_selection {
            self.file_text = selection
                .as_deref()
                .and_then(Path::file_name)
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            self.shown_selection = selection;
        }
    }

    /// Draws the dialog while it is open; loads the chosen program.
    pub fn draw(&mut self, ui: &Ui, session: &mut Session) {
        if !self.open {
            return;
        }
        let appearing = std::mem::take(&mut self.appearing);
        let viewport = ui.main_viewport();
        let ([left, top], [width, height]) = (viewport.work_pos(), viewport.work_size());
        let size = SIZE.map(|size| panel::px(ui, size));
        let position = [
            left + ((width - size[0]) / 2.0).max(0.0),
            top + ((height - size[1]) / 2.0).max(0.0),
        ];
        let mut open = true;
        let mut chosen = None;
        ui.window(TITLE)
            .opened(&mut open)
            .size(size, Condition::Appearing)
            .position(position, Condition::Appearing)
            .size_constraints(
                [panel::px(ui, 360.0), panel::px(ui, 260.0)],
                [f32::MAX, f32::MAX],
            )
            .focused(appearing)
            .flags(WindowFlags::NO_DOCKING | WindowFlags::NO_COLLAPSE)
            .build(|| chosen = self.contents(ui, session));
        self.open &= open;
        if let Some(path) = chosen {
            self.load(&path, session);
        }
    }

    /// Loads `path` into the chosen bank; closes the dialog if it worked.
    fn load(&mut self, path: &Path, session: &mut Session) {
        if session.is_running() {
            return;
        }
        let bus = session.machine().bus();
        let bank = (bus.bank_count() > 0).then_some(self.bank.min(bus.bank_count() - 1) as u8);
        match session.load_program(&DiskFiles, path, bank) {
            Ok(_) => {
                self.open = false;
                self.error = None;
            }
            Err(message) => self.error = Some(message),
        }
    }

    /// The contents of the window; returns the program to load.
    fn contents(&mut self, ui: &Ui, session: &Session) -> Option<PathBuf> {
        let running = session.is_running();
        let mut chosen = None;
        if ui.button("Up") {
            self.browser.up();
        }
        ui.same_line();
        ui.set_next_item_width(-1.0);
        if ui
            .input_text("##dir", &mut self.dir_text)
            .enter_returns_true(true)
            .build()
        {
            let text = self.dir_text.clone();
            chosen = self.browser.go_to(&text);
            // The field shows the directory again, also after a mistake.
            self.shown_dir = PathBuf::new();
        }
        self.follow_browser();

        let bottom =
            3.0 * ui.frame_height_with_spacing() + 2.0 * ui.text_line_height_with_spacing();
        let [_, height] = ui.content_region_avail();
        let mut clicked = None;
        let mut activated = None;
        ui.child_window("##entries")
            .size([0.0, (height - bottom).max(60.0)])
            .border(true)
            .build(|| {
                for (index, entry) in self.browser.entries().iter().enumerate() {
                    let selected = self.browser.selected() == Some(entry.path.as_path());
                    let label = format!("{}##{index}", entry_label(&entry.name, entry.is_dir));
                    if ui
                        .selectable_config(&label)
                        .selected(selected)
                        .allow_double_click(true)
                        .build()
                    {
                        if ui.is_mouse_double_clicked(MouseButton::Left) {
                            activated = Some(index);
                        } else {
                            clicked = Some(index);
                        }
                    }
                }
                if self.browser.entries().is_empty() && self.browser.error().is_none() {
                    ui.text_disabled(if self.browser.all_files() {
                        "(empty)"
                    } else {
                        "(no programs: .com, .xex)"
                    });
                }
            });
        if let Some(index) = clicked {
            self.browser.click(index);
        }
        if let Some(index) = activated {
            chosen = self.browser.activate(index).or(chosen);
        }
        self.follow_browser();

        ui.align_text_to_frame_padding();
        ui.text("File");
        ui.same_line();
        ui.set_next_item_width(-panel::px(ui, 110.0));
        let entered = ui
            .input_text("##file", &mut self.file_text)
            .enter_returns_true(true)
            .build();
        ui.same_line();
        let mut all_files = self.browser.all_files();
        if ui.checkbox("All files", &mut all_files) {
            self.browser.set_all_files(all_files);
        }
        let bank_count = session.machine().bus().bank_count();
        if bank_count > 0 {
            ui.align_text_to_frame_padding();
            ui.text("Bank");
            ui.same_line();
            ui.set_next_item_width(panel::px(ui, 120.0));
            ui.combo_simple_string("##bank", &mut self.bank, &bank_names(bank_count));
        }

        // Two lines: the error, and why nothing can be loaded now.
        let error = self.browser.error().or(self.error.as_deref());
        if let Some(error) = error {
            ui.text_colored(ERROR_COLOR, error);
        }
        if running {
            ui.text_disabled("Pause the program (F6) to load.");
        } else if error.is_none() {
            ui.text_disabled("Double-click a file, or select it and press Load.");
        }

        let can_load = !running && !self.file_text.trim().is_empty();
        let load = {
            let _disabled = ui.begin_disabled_with_cond(!can_load);
            ui.button("Load")
        };
        ui.same_line();
        if ui.button("Cancel") {
            self.open = false;
        }
        if (load || entered) && can_load {
            let text = self.file_text.clone();
            chosen = self.browser.go_to(&text).or(chosen);
            self.follow_browser();
        }
        chosen.filter(|_| !running)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bank_choices() {
        assert_eq!(bank_names(3), ["bank 0", "bank 1", "bank 2"]);
        assert!(bank_names(0).is_empty());
    }

    #[test]
    fn directories_are_marked() {
        assert_eq!(entry_label("bios", true), "bios/");
        assert_eq!(entry_label("hello.com", false), "hello.com");
    }
}
