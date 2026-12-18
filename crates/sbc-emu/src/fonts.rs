//! The fonts of the user interface and their size (specification, section
//! 11): the font of the texts and the monospaced font of values and code;
//! the settings, kept for the whole program in the user's settings
//! directory (`~/.config/sbc-emu/settings`), and the fonts of the system to
//! choose from (found by fontconfig's `fc-list` and `fc-match`). Nothing
//! here draws; `platform.rs` loads the fonts, `font_window.rs` lets the user
//! choose them.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

/// The size of the built-in font, which the pixel sizes of the panels are
/// meant for (`panel::px` scales them to the chosen size).
pub const DEFAULT_FONT_SIZE: u32 = 13;
/// The smallest font size offered.
pub const MIN_FONT_SIZE: u32 = 10;
/// The largest font size offered.
pub const MAX_FONT_SIZE: u32 = 24;

/// The name of the built-in font in the list.
pub const BUILT_IN: &str = "Built-in (ProggyClean)";

/// The file with the settings of the program in the settings directory
/// `home` (see `layout::settings_home`).
pub fn settings_file(home: &Path) -> PathBuf {
    home.join("sbc-emu").join("settings")
}

/// The font of the texts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextFont {
    /// The proportional font of the system after fontconfig, or the font
    /// of the values if there is none.
    System,
    /// The font of the values.
    Values,
    /// A font file.
    File(PathBuf),
}

/// The chosen fonts and their size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontSettings {
    /// The monospaced font of values and code; `None` for the built-in font.
    pub file: Option<PathBuf>,
    /// The size in pixels, [`MIN_FONT_SIZE`] to [`MAX_FONT_SIZE`].
    pub size: u32,
    /// The font of the texts.
    pub text: TextFont,
}

impl Default for FontSettings {
    fn default() -> Self {
        Self {
            file: None,
            size: DEFAULT_FONT_SIZE,
            text: TextFont::System,
        }
    }
}

impl FontSettings {
    /// Reads the settings file; what is missing or not valid keeps its
    /// default.
    pub fn parse(text: &str) -> Self {
        let value = |key: &str| {
            text.lines()
                .filter_map(|line| line.split_once('='))
                .find(|(name, _)| name.trim() == key)
                .map(|(_, value)| value.trim())
                .filter(|value| !value.is_empty())
        };
        let size = value("font_size")
            .and_then(|size| size.parse::<u32>().ok())
            .map_or(DEFAULT_FONT_SIZE, |size| {
                size.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE)
            });
        let text = match value("text_font") {
            None | Some("system") => TextFont::System,
            Some("values") => TextFont::Values,
            Some(file) => TextFont::File(PathBuf::from(file)),
        };
        Self {
            file: value("font").map(PathBuf::from),
            size,
            text,
        }
    }

    /// The text of the settings file.
    pub fn to_text(&self) -> String {
        let file = self
            .file
            .as_ref()
            .map_or_else(String::new, |file| file.display().to_string());
        let text = match &self.text {
            TextFont::System => "system".to_string(),
            TextFont::Values => "values".to_string(),
            TextFont::File(file) => file.display().to_string(),
        };
        format!("font={file}\nfont_size={}\ntext_font={text}\n", self.size)
    }

    /// The file of the font of the texts; `None`: the font of the values.
    pub fn text_file(&self) -> Option<PathBuf> {
        match &self.text {
            TextFont::System => system_text_font(),
            TextFont::Values => None,
            TextFont::File(file) => Some(file.clone()),
        }
    }

    /// How much larger than the built-in font the text is.
    pub fn scale(&self) -> f32 {
        self.size as f32 / DEFAULT_FONT_SIZE as f32
    }
}

/// A font to choose from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontChoice {
    /// Its name, e.g. `DejaVu Sans Mono`.
    pub name: String,
    /// Its file; `None` for the built-in font.
    pub file: Option<PathBuf>,
}

/// The arguments of `fc-list` that list the monospaced TrueType fonts, one
/// `family<TAB>style<TAB>file` per line.
pub const FC_LIST_ARGUMENTS: [&str; 3] = [
    "-f",
    "%{family[0]}\\t%{style[0]}\\t%{file}\\n",
    ":spacing=mono:fontformat=TrueType",
];

/// The arguments of `fc-list` that list the TrueType fonts with Czech
/// letters (the fonts for the texts), as [`FC_LIST_ARGUMENTS`].
pub const FC_LIST_TEXT_ARGUMENTS: [&str; 3] = [
    "-f",
    "%{family[0]}\\t%{style[0]}\\t%{file}\\n",
    ":lang=cs:fontformat=TrueType",
];

/// The arguments of `fc-match` that give the file of the proportional font
/// of the system.
pub const FC_MATCH_ARGUMENTS: [&str; 3] = ["-f", "%{file}", "sans-serif:lang=cs"];

/// The names of the regular cut of a font.
const REGULAR_STYLES: [&str; 3] = ["Regular", "Book", "Normal"];

/// Whether a font file holds a variable font (all weights in one file).
fn variable(file: &Path) -> bool {
    let name = file.to_string_lossy();
    name.contains("Variable") || name.contains('[')
}

/// The fonts in the output of `fc-list` (see [`FC_LIST_ARGUMENTS`]): the
/// regular cut of each family, a static file rather than a variable one,
/// by name; colour emoji fonts and files that are not `.ttf` or `.otf` are
/// left out.
pub fn parse_fc_list(output: &str) -> Vec<FontChoice> {
    let mut fonts: Vec<FontChoice> = Vec::new();
    for line in output.lines() {
        let mut fields = line.split('\t');
        let (Some(name), Some(style), Some(file)) = (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        let (name, file) = (name.trim(), Path::new(file.trim()));
        let font_file = file
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| {
                extension.eq_ignore_ascii_case("ttf") || extension.eq_ignore_ascii_case("otf")
            });
        if name.is_empty()
            || !font_file
            || name.contains("Emoji")
            || !REGULAR_STYLES.contains(&style.trim())
        {
            continue;
        }
        match fonts.iter_mut().find(|font| font.name == name) {
            Some(font) => {
                if font.file.as_deref().is_some_and(variable) && !variable(file) {
                    font.file = Some(file.to_path_buf());
                }
            }
            None => fonts.push(FontChoice {
                name: name.to_string(),
                file: Some(file.to_path_buf()),
            }),
        }
    }
    fonts.sort_by_key(|font| font.name.to_lowercase());
    fonts
}

/// The output of a fontconfig program run with `arguments`; empty if it is
/// not there or fails.
fn fontconfig(program: &str, arguments: &[&str]) -> String {
    Command::new(program)
        .args(arguments)
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
        .unwrap_or_default()
}

/// The fonts to choose from for the values: the built-in one first, then
/// the monospaced fonts of the system (none if `fc-list` is not there).
pub fn font_choices() -> Vec<FontChoice> {
    std::iter::once(FontChoice {
        name: BUILT_IN.to_string(),
        file: None,
    })
    .chain(parse_fc_list(&fontconfig("fc-list", &FC_LIST_ARGUMENTS)))
    .collect()
}

/// The fonts to choose from for the texts: the fonts of the system with
/// Czech letters, proportional or not.
pub fn text_choices() -> Vec<FontChoice> {
    parse_fc_list(&fontconfig("fc-list", &FC_LIST_TEXT_ARGUMENTS))
}

/// The file of the proportional font of the system after fontconfig, if
/// any (`.ttf` or `.otf`); asked once.
pub fn system_text_font() -> Option<PathBuf> {
    static FONT: OnceLock<Option<PathBuf>> = OnceLock::new();
    FONT.get_or_init(|| font_file(&fontconfig("fc-match", &FC_MATCH_ARGUMENTS)))
        .clone()
}

/// The font file in the output of `fc-match` (see [`FC_MATCH_ARGUMENTS`]),
/// if it is one the program can load.
pub fn font_file(output: &str) -> Option<PathBuf> {
    let file = Path::new(output.trim());
    let loadable = file
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            extension.eq_ignore_ascii_case("ttf") || extension.eq_ignore_ascii_case("otf")
        });
    loadable.then(|| file.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_are_read_and_written() {
        let settings = FontSettings {
            file: Some(PathBuf::from("/usr/share/fonts/DejaVuSansMono.ttf")),
            size: 16,
            text: TextFont::File(PathBuf::from("/usr/share/fonts/DejaVuSans.ttf")),
        };
        let text = settings.to_text();
        assert_eq!(
            text,
            "font=/usr/share/fonts/DejaVuSansMono.ttf\nfont_size=16\n\
             text_font=/usr/share/fonts/DejaVuSans.ttf\n"
        );
        assert_eq!(FontSettings::parse(&text), settings);
        assert_eq!(
            FontSettings::default().to_text(),
            "font=\nfont_size=13\ntext_font=system\n"
        );
        assert_eq!(
            FontSettings::parse("font=\nfont_size=13\n"),
            FontSettings::default(),
            "the settings of an earlier version: the font of the system"
        );
        let values = FontSettings::parse("text_font=values\n");
        assert_eq!(values.text, TextFont::Values);
        assert_eq!(values.text_file(), None);
        assert!(values.to_text().ends_with("text_font=values\n"));
    }

    #[test]
    fn missing_or_wrong_values_keep_their_defaults() {
        assert_eq!(FontSettings::parse(""), FontSettings::default());
        assert_eq!(FontSettings::parse("font_size=big").size, DEFAULT_FONT_SIZE);
        assert_eq!(FontSettings::parse("font_size=99").size, MAX_FONT_SIZE);
        assert_eq!(FontSettings::parse("font_size=2").size, MIN_FONT_SIZE);
    }

    #[test]
    fn the_scale_of_the_panels() {
        assert_eq!(FontSettings::default().scale(), 1.0);
        let large = FontSettings {
            size: 2 * DEFAULT_FONT_SIZE,
            ..FontSettings::default()
        };
        assert_eq!(large.scale(), 2.0);
    }

    #[test]
    fn monospaced_fonts_from_fc_list() {
        let output = "DejaVu Sans Mono\tBook\t/usr/share/fonts/DejaVuSansMono.ttf\n\
                      DejaVu Sans Mono\tBold\t/usr/share/fonts/DejaVuSansMono-Bold.ttf\n\
                      Noto Color Emoji\tRegular\t/usr/share/fonts/NotoColorEmoji.ttf\n\
                      Courier 10 Pitch\tRegular\t/usr/share/fonts/c0419bt_.pfb\n\
                      Inconsolata\tRegular\t/home/u/.fonts/Inconsolata-VariableFont_wdth,wght.ttf\n\
                      Inconsolata\tLight\t/home/u/.fonts/Inconsolata-Light.ttf\n\
                      Inconsolata\tRegular\t/home/u/.fonts/Inconsolata-Regular.ttf\n\
                      Ubuntu Mono\tRegular\t/usr/share/fonts/UbuntuMono[wght].ttf\n\
                      broken line\n";
        let fonts = parse_fc_list(output);
        let names: Vec<&str> = fonts.iter().map(|font| font.name.as_str()).collect();
        assert_eq!(names, ["DejaVu Sans Mono", "Inconsolata", "Ubuntu Mono"]);
        assert_eq!(
            fonts[0].file.as_deref(),
            Some(Path::new("/usr/share/fonts/DejaVuSansMono.ttf")),
            "the regular cut is called Book"
        );
        assert_eq!(
            fonts[1].file.as_deref(),
            Some(Path::new("/home/u/.fonts/Inconsolata-Regular.ttf")),
            "a static file rather than the variable one"
        );
        assert_eq!(
            fonts[2].file.as_deref(),
            Some(Path::new("/usr/share/fonts/UbuntuMono[wght].ttf")),
            "a variable font when there is nothing else"
        );
    }

    #[test]
    fn the_font_of_the_system_from_fc_match() {
        assert_eq!(
            font_file("/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf"),
            Some(PathBuf::from(
                "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf"
            ))
        );
        assert_eq!(font_file("/usr/share/fonts/X11/Type1/c0648bt_.pfb"), None);
        assert_eq!(font_file(""), None);
    }

    #[test]
    fn the_fonts_of_the_texts_have_czech_letters() {
        assert_eq!(FC_LIST_TEXT_ARGUMENTS[2], ":lang=cs:fontformat=TrueType");
        // On a computer with fontconfig: each is a family once.
        let choices = text_choices();
        let mut names: Vec<&str> = choices.iter().map(|font| font.name.as_str()).collect();
        names.dedup();
        assert_eq!(names.len(), choices.len());
    }

    #[test]
    fn the_built_in_font_comes_first() {
        let choices = font_choices();
        assert_eq!(choices[0].name, BUILT_IN);
        assert_eq!(choices[0].file, None);
    }

    #[test]
    fn the_settings_file_is_in_the_settings_directory() {
        assert_eq!(
            settings_file(Path::new("/home/u/.config")),
            Path::new("/home/u/.config/sbc-emu/settings")
        );
    }
}
