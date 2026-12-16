//! The dialog of *File → Save debug setup* and *File → Open debug setup*
//! (`docs/manual.md`, section 3.11): a file browser of the debug setups
//! (`.debug`), the file name, *Save* or *Open* and *Cancel*. Saving over a
//! file needs a second press; what could not be loaded is listed.

use std::path::{Path, PathBuf};

use dear_imgui_rs::{Condition, MouseButton, Ui, WindowFlags};

use crate::debug_setup::SETUP_EXTENSION;
use crate::file_browser::FileBrowser;
use crate::load_dialog::entry_label;
use crate::panel;

/// Size when it opens.
const SIZE: [f32; 2] = [600.0, 440.0];
const ERROR_COLOR: [f32; 4] = [1.0, 0.4, 0.4, 1.0];
const EXTENSIONS: [&str; 1] = [SETUP_EXTENSION];

/// What the dialog does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupAction {
    /// Save the debug setup.
    Save,
    /// Open a debug setup.
    Open,
}

impl SetupAction {
    fn title(self) -> &'static str {
        match self {
            SetupAction::Save => "Save debug setup",
            SetupAction::Open => "Open debug setup",
        }
    }

    fn button(self) -> &'static str {
        match self {
            SetupAction::Save => "Save",
            SetupAction::Open => "Open",
        }
    }
}

/// The file of `name` typed in the directory `dir`: with the extension
/// `.debug` if it has none.
pub fn setup_path(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name.trim());
    if path.extension().is_none() {
        path.with_extension(SETUP_EXTENSION)
    } else {
        path
    }
}

/// The dialog and what it keeps between openings.
pub struct SetupDialog {
    open: bool,
    appearing: bool,
    action: SetupAction,
    browser: FileBrowser,
    dir_text: String,
    file_text: String,
    shown_dir: PathBuf,
    shown_selection: Option<PathBuf>,
    /// The file that exists and is saved over at the next press.
    replace: Option<PathBuf>,
    /// The error of the last attempt, or what could not be loaded.
    messages: Vec<String>,
    error: bool,
}

impl SetupDialog {
    /// The dialog, first showing `dir`, offering `name` to save.
    pub fn new(dir: &Path, name: &str) -> Self {
        let browser = FileBrowser::with_extensions(dir, &EXTENSIONS);
        Self {
            open: false,
            appearing: false,
            action: SetupAction::Open,
            dir_text: browser.dir().display().to_string(),
            shown_dir: browser.dir().to_path_buf(),
            browser,
            file_text: name.to_string(),
            shown_selection: None,
            replace: None,
            messages: Vec::new(),
            error: false,
        }
    }

    /// Opens the dialog for `action`.
    pub fn open(&mut self, action: SetupAction) {
        self.open = true;
        self.appearing = true;
        self.action = action;
        self.browser.refresh();
        self.replace = None;
        self.messages.clear();
    }

    /// Whether it is shown.
    #[cfg(test)]
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// What became of the file chosen: `Err` an error (the dialog stays),
    /// `Ok` with what could not be loaded (the dialog stays to show it) or
    /// nothing (the dialog closes).
    pub fn done(&mut self, result: Result<Vec<String>, String>) {
        self.replace = None;
        match result {
            Ok(problems) if problems.is_empty() => {
                self.open = false;
                self.messages.clear();
            }
            Ok(problems) => {
                self.messages = problems;
                self.error = false;
            }
            Err(message) => {
                self.messages = vec![message];
                self.error = true;
            }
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
    pub fn draw(&mut self, ui: &Ui) -> Option<(SetupAction, PathBuf)> {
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
        let title = format!("{}###setup", self.action.title());
        ui.window(&title)
            .opened(&mut open)
            .size(size, Condition::Appearing)
            .position(position, Condition::Appearing)
            .size_constraints(
                [panel::px(ui, 360.0), panel::px(ui, 260.0)],
                [f32::MAX, f32::MAX],
            )
            .focused(appearing)
            .flags(WindowFlags::NO_DOCKING | WindowFlags::NO_COLLAPSE)
            .build(|| chosen = self.contents(ui));
        self.open &= open;
        chosen.map(|path| (self.action, path))
    }

    /// The contents of the window; returns the file chosen.
    fn contents(&mut self, ui: &Ui) -> Option<PathBuf> {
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

        let lines = self.messages.len().clamp(1, 6) as f32;
        let bottom =
            2.0 * ui.frame_height_with_spacing() + lines * ui.text_line_height_with_spacing();
        let [_, height] = ui.content_region_avail();
        let mut clicked = None;
        let mut activated = None;
        ui.child_window("##setups")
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
                    ui.text_disabled("(no debug setups: .debug)");
                }
            });
        if let Some(index) = clicked {
            self.browser.click(index);
        }
        let mut chosen = None;
        if let Some(index) = activated {
            chosen = self.browser.activate(index);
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
        if self.replace.is_some() {
            ui.text_colored(
                ERROR_COLOR,
                "The file exists: press Save again to replace it.",
            );
        } else if let Some(error) = self.browser.error() {
            ui.text_colored(ERROR_COLOR, error);
        } else if self.messages.is_empty() {
            ui.text_disabled(match self.action {
                SetupAction::Save => "Breakpoints, watchpoints, pin points, switches, locked keys.",
                SetupAction::Open => "Replaces the points; sets the switches and locked keys.",
            });
        } else {
            for message in self.messages.iter().take(6) {
                if self.error {
                    ui.text_colored(ERROR_COLOR, message);
                } else {
                    ui.text_disabled(message);
                }
            }
        }

        let can = !self.file_text.trim().is_empty();
        let pressed = {
            let _disabled = ui.begin_disabled_with_cond(!can);
            ui.button(self.action.button())
        };
        ui.same_line();
        if ui.button("Cancel") {
            self.open = false;
        }
        if (pressed || entered) && can {
            chosen = self.press();
        }
        chosen
    }

    /// A press of *Save* or *Open* (or Enter): the file chosen; saving
    /// over a file that exists needs a second press.
    fn press(&mut self) -> Option<PathBuf> {
        let path = setup_path(self.browser.dir(), &self.file_text);
        match self.action {
            SetupAction::Save if path.exists() && self.replace.as_ref() != Some(&path) => {
                self.replace = Some(path);
                None
            }
            SetupAction::Save | SetupAction::Open => Some(path),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_extension_is_added_to_a_name_without_one() {
        let dir = Path::new("/m");
        assert_eq!(setup_path(dir, "irq"), Path::new("/m/irq.debug"));
        assert_eq!(setup_path(dir, " irq.debug "), Path::new("/m/irq.debug"));
        assert_eq!(setup_path(dir, "irq.txt"), Path::new("/m/irq.txt"));
        assert_eq!(setup_path(dir, "/other/a"), Path::new("/other/a.debug"));
    }

    #[test]
    fn the_dialog_closes_when_all_went_well_and_stays_to_show_problems() {
        let mut dialog = SetupDialog::new(Path::new("/nowhere"), "g3.debug");
        dialog.open(SetupAction::Open);
        assert!(dialog.is_open());
        dialog.done(Ok(vec!["keypad 1: there is no key Q".to_string()]));
        assert!(dialog.is_open(), "the problems are shown");
        dialog.done(Err("`a` cannot be read".to_string()));
        assert!(dialog.is_open() && dialog.error);
        dialog.done(Ok(Vec::new()));
        assert!(!dialog.is_open());
    }

    #[test]
    fn saving_over_a_file_needs_a_second_press() {
        let dir = std::env::temp_dir().join(format!("sbc-emu-setup-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("irq.debug"), "breakpoint=$8000\n").unwrap();
        let _lock = crate::test_support::imgui_lock();
        let mut context = crate::test_support::headless_context();
        let mut dialog = SetupDialog::new(&dir, "irq.debug");
        dialog.open(SetupAction::Save);
        let ui = context.frame();
        assert_eq!(dialog.draw(ui), None, "drawn, nothing chosen");
        let _ = context.render_legacy();
        assert_eq!(dialog.browser.entries().len(), 1, "the setup is listed");
        let path = setup_path(dialog.browser.dir(), "irq");
        dialog.file_text = "irq".to_string();
        assert_eq!(dialog.press(), None, "the first press asks");
        assert_eq!(dialog.replace.as_ref(), Some(&path));
        assert_eq!(dialog.press(), Some(path.clone()), "the second one saves");
        dialog.file_text = "new".to_string();
        assert_eq!(
            dialog.press(),
            Some(dir.join("new.debug")),
            "a new file at once"
        );
        dialog.open(SetupAction::Open);
        dialog.file_text = "irq".to_string();
        assert_eq!(dialog.press(), Some(path), "opened at once");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
