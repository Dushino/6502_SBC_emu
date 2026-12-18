//! The window *View → Font...* (specification, section 11): the font of
//! the texts of the user interface, chosen from the fonts of the system with
//! Czech letters, the monospaced font of values and code, chosen from the
//! monospaced fonts of the system, and their one size, with a preview of
//! each. A change takes effect at once (the platform loads the fonts before
//! the next frame) and is saved for the whole program.

use dear_imgui_rs::{Condition, Ui, WindowFlags};

use crate::fonts::{
    BUILT_IN, FontChoice, FontSettings, MAX_FONT_SIZE, MIN_FONT_SIZE, TextFont, font_choices,
    system_text_font, text_choices,
};
use crate::panel;
use crate::platform::FontsLoaded;

const ERROR_COLOR: [f32; 4] = [1.0, 0.4, 0.4, 1.0];

/// Text that shows how the font of the texts looks.
pub const TEXT_PREVIEW: &str = "The quick brown fox jumps over the lazy dog. µs × ±";

/// Text that shows how the font of the values looks: letters, digits, the
/// characters of assembler code and a few beyond ASCII.
pub const PREVIEW: [&str; 2] = [
    "LDA #$FF   STA $8400,X   ; 0123456789",
    "Il1| O0 {}[]() <>=+-*/ µs × ±",
];

/// The first two items of the list of the fonts of the texts.
pub const SYSTEM_TEXT: &str = "Font of the system";
pub const VALUES_TEXT: &str = "Font of the values";

/// The position of the font of the values of `settings` among `choices`;
/// the built-in font (the first) if its file is not there.
pub fn choice_index(choices: &[FontChoice], settings: &FontSettings) -> usize {
    choices
        .iter()
        .position(|choice| choice.file == settings.file)
        .unwrap_or(0)
}

/// The position of the font of the texts of `settings` in the list of the
/// fonts of the texts: [`SYSTEM_TEXT`], [`VALUES_TEXT`], then `choices`;
/// `None` if its file is not among them.
pub fn text_index(choices: &[FontChoice], settings: &FontSettings) -> Option<usize> {
    match &settings.text {
        TextFont::System => Some(0),
        TextFont::Values => Some(1),
        TextFont::File(file) => choices
            .iter()
            .position(|choice| choice.file.as_ref() == Some(file))
            .map(|index| index + 2),
    }
}

/// The window and the fonts chosen in it.
pub struct FontWindow {
    open: bool,
    /// Opened in this frame: it takes the focus.
    appearing: bool,
    /// The fonts to choose from for the values and for the texts; read
    /// when the window first opens.
    choices: Vec<FontChoice>,
    text_choices: Vec<FontChoice>,
    /// The fonts chosen (in use once loaded).
    settings: FontSettings,
    /// A change for the platform to load.
    request: Option<FontSettings>,
    /// Why the last fonts could not be loaded.
    errors: Vec<String>,
}

impl FontWindow {
    /// The window, with the fonts of `settings` in use.
    pub fn new(settings: FontSettings) -> Self {
        Self {
            open: false,
            appearing: false,
            choices: Vec::new(),
            text_choices: Vec::new(),
            settings,
            request: None,
            errors: Vec::new(),
        }
    }

    /// The fonts chosen.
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
            self.text_choices = text_choices();
        }
    }

    /// The change to load, once.
    pub fn take_request(&mut self) -> Option<FontSettings> {
        self.request.take()
    }

    /// Whether the fonts could be loaded; one that could not is no longer
    /// chosen: the built-in font is used for the values, the font of the
    /// values for the texts.
    pub fn loaded(&mut self, loaded: FontsLoaded) {
        self.errors.clear();
        if let Err(message) = loaded.values {
            self.settings.file = None;
            self.errors
                .push(format!("{message}; the built-in font is used"));
        }
        if let Err(message) = loaded.text {
            self.settings.text = TextFont::Values;
            self.errors
                .push(format!("{message}; the font of the values is used"));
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
        let mut settings = self.settings.clone();
        ui.window("Font")
            .opened(&mut open)
            .size(
                [panel::px(ui, 640.0), panel::px(ui, 440.0)],
                Condition::FirstUseEver,
            )
            .focused(appearing)
            .flags(WindowFlags::NO_DOCKING | WindowFlags::NO_COLLAPSE)
            .build(|| {
                // Under the lists: the size, the previews between two
                // separators, maybe errors, the buttons.
                let lines = 1 + PREVIEW.len() + self.errors.len();
                let list_height = ui.content_region_avail()[1]
                    - (lines + 1) as f32 * ui.text_line_height_with_spacing()
                    - 2.0 * ui.frame_height_with_spacing()
                    - panel::px(ui, 12.0);
                let height = list_height.max(panel::px(ui, 80.0));
                let spacing = ui.clone_style().item_spacing()[0];
                let width = ((ui.content_region_avail()[0] - spacing) / 2.0).max(1.0);
                ui.group(|| {
                    ui.text("Texts: menus, labels, buttons");
                    self.text_list(ui, &mut settings, [width, height], appearing);
                });
                ui.same_line();
                ui.group(|| {
                    ui.text("Values and code (monospaced)");
                    self.values_list(ui, &mut settings, [width, height], appearing);
                });
                ui.set_next_item_width(panel::px(ui, 160.0));
                panel::slider(
                    ui,
                    "Size (pixels)",
                    &mut settings.size,
                    MIN_FONT_SIZE,
                    MAX_FONT_SIZE,
                );
                ui.separator();
                ui.text(TEXT_PREVIEW);
                {
                    let _values = panel::values_font(ui);
                    for line in PREVIEW {
                        ui.text(line);
                    }
                }
                ui.separator();
                for error in &self.errors {
                    ui.text_colored(ERROR_COLOR, error);
                }
                if ui.button("Default") {
                    settings = FontSettings::default();
                }
                if ui.is_item_hovered() {
                    ui.tooltip_text(format!(
                        "Texts: the font of the system; values: {BUILT_IN}; {} pixels",
                        FontSettings::default().size
                    ));
                }
                ui.same_line();
                if ui.button("Close") {
                    self.open = false;
                }
            });
        self.open &= open;
        self.choose(settings);
    }

    /// The list of the fonts of the texts.
    fn text_list(&self, ui: &Ui, settings: &mut FontSettings, size: [f32; 2], appearing: bool) {
        let selected = text_index(&self.text_choices, settings);
        let system = system_text_font()
            .and_then(|file| {
                self.text_choices
                    .iter()
                    .find(|choice| choice.file.as_ref() == Some(&file))
            })
            .map_or_else(
                || SYSTEM_TEXT.to_string(),
                |choice| format!("{SYSTEM_TEXT} ({})", choice.name),
            );
        ui.child_window("##text fonts")
            .size(size)
            .border(true)
            .build(|| {
                let items = [
                    (system, TextFont::System),
                    (VALUES_TEXT.to_string(), TextFont::Values),
                ]
                .into_iter()
                .chain(self.text_choices.iter().filter_map(|choice| {
                    let file = choice.file.clone()?;
                    Some((choice.name.clone(), TextFont::File(file)))
                }));
                for (index, (name, text)) in items.enumerate() {
                    if ui
                        .selectable_config(format!("{name}##text {index}"))
                        .selected(selected == Some(index))
                        .build()
                    {
                        settings.text = text;
                    }
                    if selected == Some(index) && appearing {
                        ui.set_scroll_here_y(0.5);
                    }
                }
            });
    }

    /// The list of the monospaced fonts of the values.
    fn values_list(&self, ui: &Ui, settings: &mut FontSettings, size: [f32; 2], appearing: bool) {
        let selected = choice_index(&self.choices, settings);
        ui.child_window("##value fonts")
            .size(size)
            .border(true)
            .build(|| {
                for (index, choice) in self.choices.iter().enumerate() {
                    if ui
                        .selectable_config(format!("{}##values {index}", choice.name))
                        .selected(index == selected)
                        .build()
                    {
                        settings.file = choice.file.clone();
                    }
                    if index == selected && appearing {
                        ui.set_scroll_here_y(0.5);
                    }
                }
            });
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
    fn the_fonts_in_use_are_selected_in_the_lists() {
        let dejavu = FontSettings {
            file: Some(PathBuf::from("/fonts/DejaVuSansMono.ttf")),
            size: 15,
            text: TextFont::File(PathBuf::from("/fonts/DejaVuSansMono.ttf")),
        };
        assert_eq!(choice_index(&choices(), &dejavu), 1);
        assert_eq!(choice_index(&choices(), &FontSettings::default()), 0);
        let gone = FontSettings {
            file: Some(PathBuf::from("/fonts/removed.ttf")),
            text: TextFont::File(PathBuf::from("/fonts/removed.ttf")),
            ..dejavu.clone()
        };
        assert_eq!(choice_index(&choices(), &gone), 0, "not there: built-in");
        // The fonts of the texts: the system's, the values', then the list.
        assert_eq!(text_index(&choices(), &FontSettings::default()), Some(0));
        let values = FontSettings {
            text: TextFont::Values,
            ..FontSettings::default()
        };
        assert_eq!(text_index(&choices(), &values), Some(1));
        assert_eq!(text_index(&choices(), &dejavu), Some(3));
        assert_eq!(text_index(&choices(), &gone), None);
    }

    #[test]
    fn a_change_is_asked_for_once() {
        let mut window = FontWindow::new(FontSettings::default());
        window.choose(FontSettings::default());
        assert_eq!(window.take_request(), None, "no change");
        let larger = FontSettings {
            size: 16,
            ..FontSettings::default()
        };
        window.choose(larger.clone());
        assert_eq!(window.take_request(), Some(larger.clone()));
        assert_eq!(window.take_request(), None);
        assert_eq!(window.settings(), &larger);
    }

    #[test]
    fn fonts_that_cannot_be_loaded_fall_back() {
        let mut window = FontWindow::new(FontSettings {
            file: Some(PathBuf::from("/fonts/removed.ttf")),
            size: 15,
            text: TextFont::File(PathBuf::from("/fonts/gone.ttf")),
        });
        window.loaded(FontsLoaded {
            values: Err("the font `/fonts/removed.ttf` cannot be loaded: not found".into()),
            text: Err("the font `/fonts/gone.ttf` cannot be loaded: not found".into()),
        });
        assert_eq!(window.settings().file, None);
        assert_eq!(window.settings().text, TextFont::Values);
        assert_eq!(window.settings().size, 15, "the size stays");
        assert!(window.errors[0].ends_with("the built-in font is used"));
        assert!(window.errors[1].ends_with("the font of the values is used"));
        window.loaded(FontsLoaded {
            values: Ok(()),
            text: Ok(()),
        });
        assert!(window.errors.is_empty());
    }
}
