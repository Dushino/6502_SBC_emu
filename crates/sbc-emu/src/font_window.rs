//! The window *View → Font...* (specification, section 11): the font of
//! the user interface and its size, chosen from the monospaced fonts of the
//! system, with a preview. A change takes effect at once (the platform
//! loads the font before the next frame) and is saved for the whole
//! program.

use dear_imgui_rs::{Condition, Ui, WindowFlags};

use crate::fonts::{
    BUILT_IN, FontChoice, FontSettings, MAX_FONT_SIZE, MIN_FONT_SIZE, font_choices,
};
use crate::panel;

const ERROR_COLOR: [f32; 4] = [1.0, 0.4, 0.4, 1.0];

/// Text that shows how the font looks: letters, digits, the characters of
/// assembler code and a few beyond ASCII.
pub const PREVIEW: [&str; 3] = [
    "LDA #$FF   STA $8400,X   ; 0123456789",
    "The quick brown fox jumps over the lazy dog.",
    "Il1| O0 {}[]() <>=+-*/ µs × ±",
];

/// The position of the font of `settings` among `choices`; the built-in
/// font (the first) if its file is not there.
pub fn choice_index(choices: &[FontChoice], settings: &FontSettings) -> usize {
    choices
        .iter()
        .position(|choice| choice.file == settings.file)
        .unwrap_or(0)
}

/// The window and the font chosen in it.
pub struct FontWindow {
    open: bool,
    /// Opened in this frame: it takes the focus.
    appearing: bool,
    /// The fonts to choose from; read when the window first opens.
    choices: Vec<FontChoice>,
    /// The font chosen (in use once loaded).
    settings: FontSettings,
    /// A change for the platform to load.
    request: Option<FontSettings>,
    /// Why the last font could not be loaded.
    error: Option<String>,
}

impl FontWindow {
    /// The window, with the font of `settings` in use.
    pub fn new(settings: FontSettings) -> Self {
        Self {
            open: false,
            appearing: false,
            choices: Vec::new(),
            settings,
            request: None,
            error: None,
        }
    }

    /// The font chosen.
    pub fn settings(&self) -> &FontSettings {
        &self.settings
    }

    /// Opens the window; the fonts of the system are looked for the first
    /// time.
    pub fn open(&mut self) {
        self.open = true;
        self.appearing = true;
        if self.choices.is_empty() {
            self.choices = font_choices();
        }
    }

    /// The change to load, once.
    pub fn take_request(&mut self) -> Option<FontSettings> {
        self.request.take()
    }

    /// Whether the font could be loaded; if not, the built-in font is in
    /// use and chosen.
    pub fn loaded(&mut self, result: Result<(), String>) {
        match result {
            Ok(()) => self.error = None,
            Err(message) => {
                self.settings.file = None;
                self.error = Some(format!("{message}; the built-in font is used"));
            }
        }
    }

    /// Chooses `settings` and asks for them to be loaded.
    fn choose(&mut self, settings: FontSettings) {
        if settings != self.settings {
            self.settings = settings.clone();
            self.request = Some(settings);
        }
    }

    /// Draws the window while it is open.
    pub fn draw(&mut self, ui: &Ui) {
        if !self.open {
            return;
        }
        let appearing = std::mem::take(&mut self.appearing);
        let mut open = true;
        let mut chosen = None;
        let selected = choice_index(&self.choices, &self.settings);
        let mut size = self.settings.size;
        ui.window("Font")
            .opened(&mut open)
            .size(
                [panel::px(ui, 460.0), panel::px(ui, 420.0)],
                Condition::FirstUseEver,
            )
            .focused(appearing)
            .flags(WindowFlags::NO_DOCKING | WindowFlags::NO_COLLAPSE)
            .build(|| {
                ui.text("Monospaced fonts of the system:");
                // Under the list: the size, the preview between two
                // separators, maybe an error, the buttons.
                let lines = PREVIEW.len() + usize::from(self.error.is_some());
                let list_height = ui.content_region_avail()[1]
                    - lines as f32 * ui.text_line_height_with_spacing()
                    - 2.0 * ui.frame_height_with_spacing()
                    - panel::px(ui, 12.0);
                ui.child_window("##fonts")
                    .size([0.0, list_height.max(panel::px(ui, 80.0))])
                    .border(true)
                    .build(|| {
                        for (index, choice) in self.choices.iter().enumerate() {
                            if ui
                                .selectable_config(format!("{}##{index}", choice.name))
                                .selected(index == selected)
                                .build()
                            {
                                chosen = Some(choice.file.clone());
                            }
                            if index == selected && appearing {
                                ui.set_scroll_here_y(0.5);
                            }
                        }
                    });
                ui.set_next_item_width(panel::px(ui, 160.0));
                panel::slider(ui, "Size (pixels)", &mut size, MIN_FONT_SIZE, MAX_FONT_SIZE);
                ui.separator();
                for line in PREVIEW {
                    ui.text(line);
                }
                ui.separator();
                if let Some(error) = &self.error {
                    ui.text_colored(ERROR_COLOR, error);
                }
                if ui.button("Default") {
                    chosen = Some(None);
                    size = FontSettings::default().size;
                }
                if ui.is_item_hovered() {
                    ui.tooltip_text(format!(
                        "{BUILT_IN}, {} pixels",
                        FontSettings::default().size
                    ));
                }
                ui.same_line();
                if ui.button("Close") {
                    self.open = false;
                }
            });
        self.open &= open;
        let file = chosen.unwrap_or_else(|| self.settings.file.clone());
        self.choose(FontSettings { file, size });
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn choices() -> Vec<FontChoice> {
        vec![
            FontChoice {
                name: BUILT_IN.to_string(),
                file: None,
            },
            FontChoice {
                name: "DejaVu Sans Mono".to_string(),
                file: Some(PathBuf::from("/fonts/DejaVuSansMono.ttf")),
            },
        ]
    }

    #[test]
    fn the_font_in_use_is_selected_in_the_list() {
        let dejavu = FontSettings {
            file: Some(PathBuf::from("/fonts/DejaVuSansMono.ttf")),
            size: 15,
        };
        assert_eq!(choice_index(&choices(), &dejavu), 1);
        assert_eq!(choice_index(&choices(), &FontSettings::default()), 0);
        let gone = FontSettings {
            file: Some(PathBuf::from("/fonts/removed.ttf")),
            size: 15,
        };
        assert_eq!(choice_index(&choices(), &gone), 0, "not there: built-in");
    }

    #[test]
    fn a_change_is_asked_for_once() {
        let mut window = FontWindow::new(FontSettings::default());
        window.choose(FontSettings::default());
        assert_eq!(window.take_request(), None, "no change");
        let larger = FontSettings {
            file: None,
            size: 16,
        };
        window.choose(larger.clone());
        assert_eq!(window.take_request(), Some(larger.clone()));
        assert_eq!(window.take_request(), None);
        assert_eq!(window.settings(), &larger);
    }

    #[test]
    fn a_font_that_cannot_be_loaded_falls_back_to_the_built_in_one() {
        let mut window = FontWindow::new(FontSettings {
            file: Some(PathBuf::from("/fonts/removed.ttf")),
            size: 15,
        });
        window.loaded(Err(
            "the font `/fonts/removed.ttf` cannot be loaded: not found".into(),
        ));
        assert_eq!(window.settings().file, None);
        assert_eq!(window.settings().size, 15, "the size stays");
        assert!(
            window
                .error
                .as_deref()
                .unwrap()
                .ends_with("the built-in font is used")
        );
        window.loaded(Ok(()));
        assert_eq!(window.error, None);
    }
}
