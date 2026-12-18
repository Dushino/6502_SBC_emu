//! The dialog of *Machine → New configuration...* and *Machine → Save
//! configuration as...* (`docs/manual.md`, section 3.12; plan step 45): a
//! file browser of the configurations (`.cfg`), the name of the new file
//! and, for a new one, what it starts from: the empty machine or a copy of
//! another configuration. Writing over a file needs a second press.

use std::path::{Path, PathBuf};

use dear_imgui_rs::{Condition, MouseButton, Ui, WindowFlags};

use crate::file_browser::FileBrowser;
use crate::file_chooser::FileChooser;
use crate::load_dialog::entry_label;
use crate::panel;
use crate::theme::palette;

/// Size when it opens.
const SIZE: [f32; 2] = [620.0, 480.0];
/// The extension of a configuration file.
pub const CONFIG_EXTENSION: &str = "cfg";
const EXTENSIONS: [&str; 1] = [CONFIG_EXTENSION];

/// What the dialog does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MachineAction {
    /// A new configuration.
    New,
    /// The configuration under another name.
    SaveAs,
}

impl MachineAction {
    fn title(self) -> &'static str {
        match self {
            MachineAction::New => "New configuration",
            MachineAction::SaveAs => "Save configuration as",
        }
    }

    fn button(self) -> &'static str {
        match self {
            MachineAction::New => "Create",
            MachineAction::SaveAs => "Save",
        }
    }
}

/// What a new configuration starts from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Start {
    /// The empty machine.
    Empty,
    /// A copy of this configuration.
    Copy(PathBuf),
}

/// The file chosen in the dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MachineChoice {
    /// What is to be done.
    pub action: MachineAction,
    /// The new configuration file.
    pub path: PathBuf,
    /// What a new configuration starts from.
    pub start: Start,
}

/// The file of `name` typed in the directory `dir`: with the extension
/// `.cfg` if it has none.
pub fn config_path(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name.trim());
    if path.extension().is_none() {
        path.with_extension(CONFIG_EXTENSION)
    } else {
        path
    }
}

/// The dialog and what it keeps between openings.
pub struct MachineDialog {
    open: bool,
    appearing: bool,
    action: MachineAction,
    browser: FileBrowser,
    dir_text: String,
    file_text: String,
    shown_dir: PathBuf,
    shown_selection: Option<PathBuf>,
    /// A new configuration is a copy (of `copy_text`), not the empty
    /// machine.
    copy: bool,
    copy_text: String,
    /// Where the configurations to copy are looked for first.
    machines: PathBuf,
    chooser: FileChooser,
    /// The file that exists and is written over at the next press.
    replace: Option<PathBuf>,
    /// Why the last press did nothing.
    error: Option<String>,
}

impl MachineDialog {
    /// A closed dialog.
    pub fn new() -> Self {
        let browser = FileBrowser::with_extensions(Path::new("."), &EXTENSIONS);
        Self {
            open: false,
            appearing: false,
            action: MachineAction::New,
            dir_text: browser.dir().display().to_string(),
            shown_dir: browser.dir().to_path_buf(),
            browser,
            file_text: String::new(),
            shown_selection: None,
            copy: false,
            copy_text: String::new(),
            machines: PathBuf::new(),
            chooser: FileChooser::new(),
            replace: None,
            error: None,
        }
    }

    /// Opens the dialog for `action` in the directory `dir`, offering the
    /// name `name`; the configurations to copy are looked for in
    /// `machines` first.
    pub fn open(&mut self, action: MachineAction, dir: &Path, name: &str, machines: &Path) {
        self.action = action;
        self.browser = FileBrowser::with_extensions(dir, &EXTENSIONS);
        self.shown_dir = self.browser.dir().to_path_buf();
        self.dir_text = self.shown_dir.display().to_string();
        self.shown_selection = None;
        self.file_text = name.to_string();
        self.machines = machines.to_path_buf();
        self.replace = None;
        self.error = None;
        self.open = true;
        self.appearing = true;
    }

    /// Whether it is shown.
    #[cfg(test)]
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// What became of the file chosen: `Ok` closes the dialog, `Err` shows
    /// why nothing was done.
    pub fn done(&mut self, result: Result<(), String>) {
        self.replace = None;
        match result {
            Ok(()) => {
                self.open = false;
                self.error = None;
            }
            Err(error) => self.error = Some(error),
        }
        self.browser.refresh();
    }

    /// Lets the fields follow the browser after it changed.
    fn follow_browser(&mut self) {
        if self.browser.dir() != self.shown_dir {
            self.shown_dir = self.browser.dir().to_path_buf();
            self.dir_text = self.shown_dir.display().to_string();
        }
        let selection = self.browser.selected().map(Path::to_path_buf);
        if selection != self.shown_selection {
            if let Some(name) = selection.as_deref().and_then(Path::file_name) {
                self.file_text = name.to_string_lossy().into_owned();
            }
            self.shown_selection = selection;
        }
    }

    /// Draws the dialog while it is open; returns the file chosen.
    pub fn draw(&mut self, ui: &Ui) -> Option<MachineChoice> {
        if !self.open {
            return None;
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
        let title = format!("{}###machine", self.action.title());
        ui.window(&title)
            .opened(&mut open)
            .size(size, Condition::Appearing)
            .position(position, Condition::Appearing)
            .size_constraints(
                [panel::px(ui, 380.0), panel::px(ui, 300.0)],
                [f32::MAX, f32::MAX],
            )
            .focused(appearing)
            .flags(WindowFlags::NO_DOCKING | WindowFlags::NO_COLLAPSE)
            .build(|| chosen = self.contents(ui));
        self.open &= open;
        if let Some(path) = self.chooser.draw(ui) {
            self.copy_text = path.display().to_string();
            self.copy = true;
        }
        chosen
    }

    /// The contents of the window; returns the file chosen.
    fn contents(&mut self, ui: &Ui) -> Option<MachineChoice> {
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
            self.browser.go_to(&text);
            self.shown_dir = PathBuf::new();
        }
        self.follow_browser();

        let lines = if self.action == MachineAction::New {
            5.0
        } else {
            3.0
        };
        let bottom = lines * ui.frame_height_with_spacing();
        let [_, height] = ui.content_region_avail();
        let mut clicked = None;
        let mut activated = None;
        ui.child_window("##configurations")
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
                    ui.text_disabled("(no configurations: .cfg)");
                }
            });
        if let Some(index) = clicked {
            self.browser.click(index);
        }
        if let Some(index) = activated {
            // A directory opens; a file is only selected.
            self.browser.activate(index);
        }
        self.follow_browser();

        ui.align_text_to_frame_padding();
        ui.text("File");
        ui.same_line();
        ui.set_next_item_width(-1.0);
        let entered = ui
            .input_text("##file", &mut self.file_text)
            .enter_returns_true(true)
            .build();
        if self.action == MachineAction::New {
            if ui.radio_button(
                "Empty: a 65C02 at 1 MHz with RAM at all addresses",
                !self.copy,
            ) {
                self.copy = false;
            }
            if ui.radio_button("Copy of", self.copy) {
                self.copy = true;
            }
            ui.same_line();
            ui.set_next_item_width(-panel::px(ui, 90.0));
            if ui.input_text("##copy", &mut self.copy_text).build() {
                self.copy = true;
            }
            ui.same_line();
            if ui.button("Browse...") {
                let file = PathBuf::from(self.copy_text.trim());
                let machines = self.machines.clone();
                self.chooser
                    .open("Copy of the configuration", &machines, &file, &EXTENSIONS);
            }
        }
        if self.replace.is_some() {
            ui.text_colored(
                palette().error,
                "The file exists: press the button again to replace it.",
            );
        } else if let Some(error) = &self.error {
            ui.text_colored(palette().error, error);
        } else if let Some(error) = self.browser.error() {
            ui.text_colored(palette().error, error);
        } else {
            ui.text_disabled(match self.action {
                MachineAction::New => "The emulator goes on with the new machine.",
                MachineAction::SaveAs => {
                    "Paths are written for the new place; the emulator goes on with the new file."
                }
            });
        }
        let can = !self.file_text.trim().is_empty()
            && (!self.copy
                || self.action == MachineAction::SaveAs
                || !self.copy_text.trim().is_empty());
        let pressed = {
            let _disabled = ui.begin_disabled_with_cond(!can);
            ui.button(self.action.button())
        };
        ui.same_line();
        if ui.button("Cancel") {
            self.open = false;
        }
        ((pressed || entered) && can)
            .then(|| self.press())
            .flatten()
    }

    /// A press of *Create* or *Save* (or Enter): the file chosen; writing
    /// over a file that exists needs a second press.
    fn press(&mut self) -> Option<MachineChoice> {
        let path = config_path(self.browser.dir(), &self.file_text);
        if path.exists() && self.replace.as_ref() != Some(&path) {
            self.replace = Some(path);
            return None;
        }
        self.replace = None;
        let start = if self.copy && self.action == MachineAction::New {
            Start::Copy(PathBuf::from(self.copy_text.trim()))
        } else {
            Start::Empty
        };
        Some(MachineChoice {
            action: self.action,
            path,
            start,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    #[test]
    fn the_extension_is_added_to_a_name_without_one() {
        let dir = Path::new("/m");
        assert_eq!(config_path(dir, "kim"), Path::new("/m/kim.cfg"));
        assert_eq!(config_path(dir, " kim.cfg "), Path::new("/m/kim.cfg"));
        assert_eq!(config_path(dir, "/o/a.txt"), Path::new("/o/a.txt"));
    }

    #[test]
    fn a_new_file_at_once_an_existing_one_at_the_second_press() {
        let temp = TempDir::new("machine-dialog");
        std::fs::write(temp.path().join("old.cfg"), "CPU 6502\n").unwrap();
        let mut dialog = MachineDialog::new();
        dialog.open(MachineAction::New, temp.path(), "new.cfg", temp.path());
        assert!(dialog.is_open());
        assert_eq!(
            dialog.press(),
            Some(MachineChoice {
                action: MachineAction::New,
                path: temp.path().join("new.cfg"),
                start: Start::Empty
            })
        );
        dialog.file_text = "old".to_string();
        dialog.copy = true;
        dialog.copy_text = "/m/kim1.cfg".to_string();
        assert_eq!(dialog.press(), None, "the first press asks");
        let choice = dialog.press().unwrap();
        assert_eq!(choice.path, temp.path().join("old.cfg"));
        assert_eq!(choice.start, Start::Copy(PathBuf::from("/m/kim1.cfg")));
        dialog.done(Err("cannot".to_string()));
        assert!(dialog.is_open());
        dialog.done(Ok(()));
        assert!(!dialog.is_open());
    }
}
