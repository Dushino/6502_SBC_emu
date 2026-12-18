//! A window that chooses a file (for the files of the configuration
//! window): a file browser with *Up*, the directory, the list, *All
//! files*, the file name, *Choose* and *Cancel*.

use std::path::{Path, PathBuf};

use dear_imgui_rs::{Condition, MouseButton, Ui, WindowFlags};

use crate::file_browser::FileBrowser;
use crate::load_dialog::entry_label;
use crate::panel;
use crate::theme::palette;

/// Size when it opens.
const SIZE: [f32; 2] = [560.0, 420.0];

/// The window and what it shows.
pub struct FileChooser {
    open: bool,
    appearing: bool,
    title: String,
    browser: FileBrowser,
    dir_text: String,
    file_text: String,
    shown_dir: PathBuf,
    shown_selection: Option<PathBuf>,
}

impl FileChooser {
    /// A closed chooser.
    pub fn new() -> Self {
        let browser = FileBrowser::with_extensions(Path::new("."), &[]);
        Self {
            open: false,
            appearing: false,
            title: String::new(),
            dir_text: browser.dir().display().to_string(),
            shown_dir: browser.dir().to_path_buf(),
            browser,
            file_text: String::new(),
            shown_selection: None,
        }
    }

    /// Opens the chooser titled `title` in the directory of `file` (or in
    /// `dir` if `file` is empty), showing the files with `extensions`.
    pub fn open(
        &mut self,
        title: &str,
        dir: &Path,
        file: &Path,
        extensions: &'static [&'static str],
    ) {
        let start = file
            .parent()
            .filter(|parent| !file.as_os_str().is_empty() && parent.is_dir())
            .unwrap_or(dir);
        self.browser = FileBrowser::with_extensions(start, extensions);
        self.browser.set_all_files(extensions.is_empty());
        self.shown_dir = self.browser.dir().to_path_buf();
        self.dir_text = self.shown_dir.display().to_string();
        self.file_text = file
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        self.shown_selection = None;
        self.title = title.to_string();
        self.open = true;
        self.appearing = true;
    }

    /// Whether it is shown.
    #[cfg(test)]
    pub fn is_open(&self) -> bool {
        self.open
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

    /// Draws the window while it is open; returns the file chosen (then it
    /// closes).
    pub fn draw(&mut self, ui: &Ui) -> Option<PathBuf> {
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
        let title = format!("{}###file chooser", self.title);
        ui.window(&title)
            .opened(&mut open)
            .size(size, Condition::Appearing)
            .position(position, Condition::Appearing)
            .size_constraints(
                [panel::px(ui, 360.0), panel::px(ui, 240.0)],
                [f32::MAX, f32::MAX],
            )
            .focused(appearing)
            .flags(WindowFlags::NO_DOCKING | WindowFlags::NO_COLLAPSE)
            .build(|| chosen = self.contents(ui));
        self.open &= open && chosen.is_none();
        chosen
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
            if let Some(file) = self.browser.go_to(&text) {
                return Some(file);
            }
            self.shown_dir = PathBuf::new();
        }
        self.follow_browser();

        let bottom = 3.0 * ui.frame_height_with_spacing();
        let [_, height] = ui.content_region_avail();
        let mut clicked = None;
        let mut activated = None;
        ui.child_window("##files")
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
            });
        if let Some(index) = clicked {
            self.browser.click(index);
        }
        if let Some(index) = activated
            && let Some(file) = self.browser.activate(index)
        {
            return Some(file);
        }
        self.follow_browser();

        let mut all_files = self.browser.all_files();
        if ui.checkbox("All files", &mut all_files) {
            self.browser.set_all_files(all_files);
        }
        if let Some(error) = self.browser.error() {
            ui.same_line();
            ui.text_colored(palette().error, error);
        }
        ui.align_text_to_frame_padding();
        ui.text("File");
        ui.same_line();
        ui.set_next_item_width(-1.0);
        let entered = ui
            .input_text("##file", &mut self.file_text)
            .enter_returns_true(true)
            .build();
        let can = !self.file_text.trim().is_empty();
        let pressed = {
            let _disabled = ui.begin_disabled_with_cond(!can);
            ui.button("Choose")
        };
        ui.same_line();
        if ui.button("Cancel") {
            self.open = false;
        }
        ((pressed || entered) && can).then(|| self.browser.dir().join(self.file_text.trim()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    #[test]
    fn it_opens_where_the_file_is() {
        let temp = TempDir::new("chooser");
        let sub = temp.path().join("roms");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(sub.join("a.bin"), [0u8; 4]).unwrap();
        let mut chooser = FileChooser::new();
        chooser.open("ROM", temp.path(), &sub.join("a.bin"), &["bin"]);
        assert!(chooser.is_open());
        assert_eq!(chooser.browser.dir(), sub);
        assert_eq!(chooser.file_text, "a.bin");
        assert_eq!(chooser.browser.entries().len(), 1);
        chooser.open("ROM", temp.path(), Path::new(""), &["bin"]);
        assert_eq!(chooser.browser.dir(), temp.path());
        assert_eq!(chooser.file_text, "");
    }
}
