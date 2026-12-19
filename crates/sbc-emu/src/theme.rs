//! The colour schemes of the user interface (specification, section 11):
//! dark and light, chosen in *View → Colours* or after the scheme of the
//! desktop; the style of Dear ImGui and the palette of the program's own
//! colours for each scheme, and the scheme of the GTK theme (the platform
//! asks SDL for the XDG portal first). The seven-segment displays, the LEDs
//! of the ports, the keycaps and the VGA picture keep the colours of the
//! hardware in both schemes; their colours stay with their windows.

use std::cell::Cell;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use dear_imgui_rs::{Style, StyleColor, Theme, ThemePreset};

use crate::syntax::Kind;

/// A colour scheme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scheme {
    /// Light texts on dark windows (Dear ImGui's dark style).
    Dark,
    /// Dark texts on light windows (Dear ImGui's light style).
    Light,
}

impl Scheme {
    /// The program's own colours in this scheme.
    pub fn palette(self) -> &'static Palette {
        match self {
            Self::Dark => &DARK,
            Self::Light => &LIGHT,
        }
    }
}

/// The scheme chosen in *View → Colours*.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SchemeChoice {
    /// The scheme of the desktop.
    #[default]
    System,
    /// Always light.
    Light,
    /// Always dark.
    Dark,
}

impl SchemeChoice {
    /// The choices in the order of the menu.
    pub const ALL: [Self; 3] = [Self::System, Self::Light, Self::Dark];

    /// The item of the menu.
    pub fn label(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }

    /// The value in the settings file.
    fn key(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    /// Reads the choice from the settings file (`colours=`); missing or
    /// not valid: [`SchemeChoice::System`].
    pub fn parse(text: &str) -> Self {
        text.lines()
            .filter_map(|line| line.split_once('='))
            .find(|(name, _)| name.trim() == "colours")
            .and_then(|(_, value)| Self::ALL.into_iter().find(|c| c.key() == value.trim()))
            .unwrap_or_default()
    }

    /// The line of the settings file.
    pub fn to_text(self) -> String {
        format!("colours={}\n", self.key())
    }

    /// The scheme to draw in; `system` gives the scheme of the desktop and
    /// is asked only for [`SchemeChoice::System`].
    pub fn scheme(self, system: impl FnOnce() -> Scheme) -> Scheme {
        match self {
            Self::System => system(),
            Self::Light => Scheme::Light,
            Self::Dark => Scheme::Dark,
        }
    }
}

/// The colours of the syntax of the sources: those of the themes Light+ and
/// Dark+ of Visual Studio Code, darker or lighter where they could not be
/// read on the bar of the line of the PC.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SyntaxColors {
    /// [`Kind::Keyword`].
    pub keyword: [f32; 4],
    /// [`Kind::Type`].
    pub type_name: [f32; 4],
    /// [`Kind::Attribute`].
    pub attribute: [f32; 4],
    /// [`Kind::Comment`].
    pub comment: [f32; 4],
    /// [`Kind::Instruction`].
    pub instruction: [f32; 4],
    /// [`Kind::Directive`].
    pub directive: [f32; 4],
    /// [`Kind::Function`].
    pub function: [f32; 4],
    /// [`Kind::Label`].
    pub label: [f32; 4],
    /// [`Kind::Number`].
    pub number: [f32; 4],
    /// [`Kind::String`].
    pub string: [f32; 4],
}

impl SyntaxColors {
    /// The colour of a piece of a source.
    pub fn of(&self, kind: Kind) -> [f32; 4] {
        match kind {
            Kind::Keyword => self.keyword,
            Kind::Type => self.type_name,
            Kind::Attribute => self.attribute,
            Kind::Comment => self.comment,
            Kind::Instruction => self.instruction,
            Kind::Directive => self.directive,
            Kind::Function => self.function,
            Kind::Label => self.label,
            Kind::Number => self.number,
            Kind::String => self.string,
        }
    }
}

/// The program's own colours in one scheme: texts on the background of a
/// window and what the windows draw on it, each with the same meaning in
/// both schemes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    /// Behind the windows (the colour the frame is cleared with).
    pub background: [f32; 4],
    /// Plain text drawn by a window itself (the names of the lanes of the
    /// logic analyser).
    pub text: [f32; 4],
    /// Less important text (hints, ticks of the time axis).
    pub dim: [f32; 4],
    /// Errors.
    pub error: [f32; 4],
    /// A warning or the current item (a file to be replaced, the current
    /// line of the stimuli).
    pub notice: [f32; 4],
    /// Something running (the pattern generator, the analyser recording).
    pub good: [f32; 4],
    /// The text of the line of the PC while the program runs past.
    pub pc: [f32; 4],
    /// The bar behind the line of the PC where the program stands.
    pub pc_bar: [f32; 4],
    /// The thin frame around that bar.
    pub pc_frame: [f32; 4],
    /// Laid over a line of code under the mouse.
    pub line_hovered: [f32; 4],
    /// Laid over the selected line of code.
    pub line_selected: [f32; 4],
    /// The vertical lines between the columns of a source.
    pub columns: [f32; 4],
    /// The syntax of the sources.
    pub syntax: SyntaxColors,
    /// An input pin (its direction).
    pub input: [f32; 4],
    /// A high input pin (its level, the value 1).
    pub high: [f32; 4],
    /// An output pin (its direction, a high level, an active line).
    pub output: [f32; 4],
    /// A low pin (its level).
    pub low: [f32; 4],
    /// The track of a switch that is off.
    pub switch_off: [f32; 4],
    /// The frame of a pin with a pin point that stops the program.
    pub marker: [f32; 4],
    /// The frame of a pin with a disabled pin point.
    pub marker_off: [f32; 4],
    /// The mark of a pin recorded by the logic analyser.
    pub recorded: [f32; 4],
    /// The shadow under a keycap.
    pub key_shadow: [f32; 4],
    /// The edge of a locked keycap.
    pub key_locked: [f32; 4],
    /// The waveform of a pin in the logic analyser.
    pub wave: [f32; 4],
    /// A pin of the analyser changing many times within one pixel.
    pub busy: [f32; 4],
    /// The waveform of a bus.
    pub bus: [f32; 4],
    /// A write cycle in the lane of the R/W line.
    pub write: [f32; 4],
    /// A read cycle in the lane of the R/W line.
    pub read: [f32; 4],
    /// The trigger of the analyser.
    pub trigger: [f32; 4],
    /// The cursors A and B of the analyser.
    pub cursors: [[f32; 4]; 2],
    /// The text on a flag of the trigger or a cursor (in their colours).
    pub flag_text: [f32; 4],
    /// The grid of the time axis.
    pub grid: [f32; 4],
    /// The background of a lane of the analyser.
    pub lane: [f32; 4],
}

/// The colours of the dark scheme.
pub const DARK: Palette = Palette {
    background: [0.10, 0.12, 0.15, 1.0],
    text: [0.9, 0.9, 0.92, 1.0],
    dim: [0.6, 0.6, 0.65, 1.0],
    error: [1.0, 0.4, 0.4, 1.0],
    notice: [1.0, 0.9, 0.3, 1.0],
    good: [0.3, 0.9, 0.45, 1.0],
    pc: [1.0, 0.85, 0.3, 1.0],
    pc_bar: [0.26, 0.26, 0.26, 1.0],
    pc_frame: [0.35, 0.62, 1.0, 1.0],
    line_hovered: [1.0, 1.0, 1.0, 0.04],
    line_selected: [1.0, 1.0, 1.0, 0.07],
    columns: [1.0, 1.0, 1.0, 0.08],
    syntax: SyntaxColors {
        keyword: [0.82, 0.63, 0.80, 1.0],
        type_name: [0.50, 0.71, 0.88, 1.0],
        attribute: [0.29, 0.74, 0.86, 1.0],
        comment: [0.60, 0.73, 0.55, 1.0],
        instruction: [0.31, 0.79, 0.69, 1.0],
        directive: [0.82, 0.63, 0.80, 1.0],
        function: [0.86, 0.86, 0.67, 1.0],
        label: [0.61, 0.86, 1.00, 1.0],
        number: [0.71, 0.81, 0.66, 1.0],
        string: [0.84, 0.65, 0.57, 1.0],
    },
    input: [0.4, 0.8, 1.0, 1.0],
    high: [0.3, 0.9, 0.4, 1.0],
    output: [1.0, 0.75, 0.3, 1.0],
    low: [0.35, 0.35, 0.4, 1.0],
    switch_off: [0.35, 0.35, 0.40, 1.0],
    marker: [1.0, 0.3, 0.3, 1.0],
    marker_off: [0.55, 0.55, 0.6, 1.0],
    recorded: [0.3, 0.85, 0.95, 1.0],
    key_shadow: [0.08, 0.08, 0.1, 1.0],
    key_locked: [1.0, 0.85, 0.2, 1.0],
    wave: [0.3, 0.9, 0.45, 1.0],
    busy: [0.3, 0.9, 0.45, 0.55],
    bus: [0.45, 0.8, 1.0, 1.0],
    write: [1.0, 0.7, 0.3, 1.0],
    read: [0.55, 0.7, 1.0, 1.0],
    trigger: [1.0, 0.3, 0.3, 1.0],
    cursors: [[1.0, 0.9, 0.3, 1.0], [0.9, 0.5, 1.0, 1.0]],
    flag_text: [0.0, 0.0, 0.0, 1.0],
    grid: [0.55, 0.55, 0.6, 0.18],
    lane: [1.0, 1.0, 1.0, 0.035],
};

/// The colours of the light scheme: darker variants of the dark scheme's,
/// so that texts can be read on a light window.
pub const LIGHT: Palette = Palette {
    background: [0.86, 0.86, 0.88, 1.0],
    text: [0.1, 0.1, 0.12, 1.0],
    dim: [0.40, 0.40, 0.45, 1.0],
    error: [0.80, 0.10, 0.10, 1.0],
    notice: [0.55, 0.38, 0.0, 1.0],
    good: [0.0, 0.45, 0.12, 1.0],
    pc: [0.60, 0.35, 0.0, 1.0],
    pc_bar: [0.80, 0.80, 0.80, 1.0],
    pc_frame: [0.10, 0.42, 0.85, 1.0],
    line_hovered: [0.0, 0.0, 0.0, 0.05],
    line_selected: [0.0, 0.0, 0.0, 0.09],
    columns: [0.0, 0.0, 0.0, 0.10],
    syntax: SyntaxColors {
        keyword: [0.56, 0.00, 0.70, 1.0],
        type_name: [0.00, 0.00, 1.00, 1.0],
        attribute: [0.03, 0.36, 0.46, 1.0],
        comment: [0.00, 0.39, 0.00, 1.0],
        instruction: [0.11, 0.36, 0.44, 1.0],
        directive: [0.56, 0.00, 0.70, 1.0],
        function: [0.42, 0.32, 0.13, 1.0],
        label: [0.69, 0.00, 0.00, 1.0],
        number: [0.03, 0.38, 0.25, 1.0],
        string: [0.64, 0.08, 0.08, 1.0],
    },
    input: [0.0, 0.40, 0.75, 1.0],
    high: [0.0, 0.45, 0.12, 1.0],
    output: [0.72, 0.28, 0.0, 1.0],
    low: [0.70, 0.70, 0.74, 1.0],
    switch_off: [0.70, 0.70, 0.74, 1.0],
    marker: [0.85, 0.15, 0.15, 1.0],
    marker_off: [0.55, 0.55, 0.6, 1.0],
    recorded: [0.0, 0.45, 0.60, 1.0],
    key_shadow: [0.50, 0.50, 0.54, 1.0],
    key_locked: [0.85, 0.55, 0.0, 1.0],
    wave: [0.0, 0.55, 0.18, 1.0],
    busy: [0.0, 0.55, 0.18, 0.55],
    bus: [0.0, 0.40, 0.75, 1.0],
    write: [0.72, 0.28, 0.0, 1.0],
    read: [0.20, 0.35, 0.85, 1.0],
    trigger: [0.80, 0.10, 0.10, 1.0],
    cursors: [[0.55, 0.38, 0.0, 1.0], [0.60, 0.15, 0.75, 1.0]],
    flag_text: [1.0, 1.0, 1.0, 1.0],
    grid: [0.0, 0.0, 0.05, 0.15],
    lane: [0.0, 0.0, 0.0, 0.04],
};

/// What a line of code (of a source or the disassembly) is to the PC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PcLine {
    /// The PC is elsewhere.
    Other,
    /// The PC is there for this frame: the program runs at full speed.
    Passing,
    /// The program stands there (paused, stepped), or runs slowed down.
    Standing,
}

/// The colours of a line of code.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LineColors {
    /// The background; drawn only for a selected line or the bar of the PC.
    pub still: [f32; 4],
    /// The background with the mouse over the line.
    pub hovered: [f32; 4],
    /// The whole text, if not in the usual colour and those of the syntax.
    pub text: Option<[f32; 4]>,
    /// The frame around the line.
    pub frame: Option<[f32; 4]>,
}

/// The colour seen when `layer` is laid over `base`.
fn laid_over(layer: [f32; 4], base: [f32; 4]) -> [f32; 4] {
    let below = base[3] * (1.0 - layer[3]);
    let alpha = layer[3] + below;
    if alpha == 0.0 {
        return [0.0; 4];
    }
    let mix = |index: usize| (layer[index] * layer[3] + base[index] * below) / alpha;
    [mix(0), mix(1), mix(2), alpha]
}

impl Palette {
    /// The colours of a line of code. The bar of the PC is the base; the
    /// selection and the mouse only lay a thin grey over it. The bar is grey
    /// too, so that the colours of the syntax can be read on it; its frame
    /// makes the line of the PC stand out most.
    pub fn line(&self, pc: PcLine, selected: bool) -> LineColors {
        let mut still = match pc {
            PcLine::Standing => self.pc_bar,
            PcLine::Other | PcLine::Passing => [0.0; 4],
        };
        if selected {
            still = laid_over(self.line_selected, still);
        }
        LineColors {
            still,
            hovered: laid_over(self.line_hovered, still),
            text: match pc {
                PcLine::Other | PcLine::Standing => None,
                PcLine::Passing => Some(self.pc),
            },
            frame: (pc == PcLine::Standing).then_some(self.pc_frame),
        }
    }
}

thread_local! {
    /// The scheme of the frame being drawn (set by the platform and the
    /// test robot together with the style).
    static SCHEME: Cell<Scheme> = const { Cell::new(Scheme::Dark) };
}

/// The frames from now on are drawn in `scheme`.
pub fn set_scheme(scheme: Scheme) {
    SCHEME.with(|current| current.set(scheme));
}

/// The scheme of the frame being drawn.
pub fn scheme() -> Scheme {
    SCHEME.with(Cell::get)
}

/// The program's own colours in the scheme of the frame being drawn.
pub fn palette() -> &'static Palette {
    scheme().palette()
}

/// Sets the colours of `style` to Dear ImGui's style of `scheme`, with
/// frames (check boxes, input fields, combo boxes, buttons) that have a
/// border and stand out from the window, so that an unticked check box or
/// an empty input field can be seen (found by the author: *Follow PC*
/// could hardly be found in the dark style).
pub fn apply_style(style: &mut Style, scheme: Scheme) {
    let preset = match scheme {
        Scheme::Dark => ThemePreset::Dark,
        Scheme::Light => ThemePreset::Light,
    };
    Theme {
        preset,
        ..Theme::default()
    }
    .apply_to_style(style);
    style.set_frame_border_size(1.0);
    match scheme {
        Scheme::Dark => {
            style.set_color(StyleColor::Border, [0.50, 0.50, 0.58, 0.80]);
            style.set_color(StyleColor::FrameBg, [0.25, 0.26, 0.30, 1.00]);
            style.set_color(StyleColor::FrameBgHovered, [0.32, 0.36, 0.44, 1.00]);
            style.set_color(StyleColor::FrameBgActive, [0.34, 0.40, 0.52, 1.00]);
        }
        Scheme::Light => {
            style.set_color(StyleColor::Border, [0.40, 0.40, 0.45, 0.80]);
        }
    }
}

/// The scheme of a GTK theme after its name: dark if the name says so
/// (`Adwaita-dark`, `Greybird-dark`, `Adwaita:dark`), otherwise light.
pub fn scheme_of_theme(name: &str) -> Scheme {
    if name.to_ascii_lowercase().contains("dark") {
        Scheme::Dark
    } else {
        Scheme::Light
    }
}

/// The name of the theme in the output of `xfconf-query` or `gsettings`
/// (which puts it in quotes); `None` if there is none.
pub fn theme_name(output: &str) -> Option<String> {
    let name = output.trim().trim_matches('\'').trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// The programs asked for the name of the GTK theme, in this order: Xfce's
/// settings, then GNOME's (both part of their desktops).
const THEME_COMMANDS: [&[&str]; 2] = [
    &["xfconf-query", "-c", "xsettings", "-p", "/Net/ThemeName"],
    &[
        "gsettings",
        "get",
        "org.gnome.desktop.interface",
        "gtk-theme",
    ],
];

/// The name of the GTK theme of the desktop: `GTK_THEME`, which overrides
/// it for GTK programs, otherwise the first of [`THEME_COMMANDS`] that
/// gives one; `None` if none does.
pub fn gtk_theme_name() -> Option<String> {
    if let Some(name) = std::env::var("GTK_THEME")
        .ok()
        .as_deref()
        .and_then(theme_name)
    {
        return Some(name);
    }
    THEME_COMMANDS.iter().find_map(|command| {
        let output = Command::new(command[0]).args(&command[1..]).output().ok()?;
        output
            .status
            .success()
            .then(|| theme_name(&String::from_utf8_lossy(&output.stdout)))
            .flatten()
    })
}

/// The scheme of the GTK theme; `None` if no theme is found.
pub fn gtk_scheme() -> Option<Scheme> {
    gtk_theme_name().map(|name| scheme_of_theme(&name))
}

/// How often the GTK theme is asked for again.
pub const GTK_INTERVAL: Duration = Duration::from_secs(2);

/// The scheme of the GTK theme, asked for at the start and then again and
/// again by a thread of its own (a theme changed in the settings of the
/// desktop is followed while the program runs). The thread ends after the
/// watcher is dropped.
pub struct GtkWatcher {
    latest: Arc<Mutex<Option<Scheme>>>,
}

impl GtkWatcher {
    /// Asks [`gtk_scheme`] now and every [`GTK_INTERVAL`].
    pub fn start() -> Self {
        Self::with(GTK_INTERVAL, gtk_scheme)
    }

    /// Asks `detect` now and every `interval`.
    pub fn with(interval: Duration, detect: impl Fn() -> Option<Scheme> + Send + 'static) -> Self {
        let latest = Arc::new(Mutex::new(detect()));
        let weak = Arc::downgrade(&latest);
        // Without the thread the scheme of the start stays.
        let _ = std::thread::Builder::new()
            .name("gtk-theme".to_string())
            .spawn(move || {
                loop {
                    std::thread::sleep(interval);
                    let scheme = detect();
                    let Some(latest) = weak.upgrade() else {
                        break;
                    };
                    *latest.lock().unwrap_or_else(|error| error.into_inner()) = scheme;
                }
            });
        Self { latest }
    }

    /// The scheme found last; `None` if no theme was found.
    pub fn scheme(&self) -> Option<Scheme> {
        *self
            .latest
            .lock()
            .unwrap_or_else(|error| error.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Instant;

    #[test]
    fn the_choice_is_read_and_written() {
        for choice in SchemeChoice::ALL {
            assert_eq!(SchemeChoice::parse(&choice.to_text()), choice);
        }
        assert_eq!(SchemeChoice::Light.to_text(), "colours=light\n");
        let file = "font=\nfont_size=13\ntext_font=system\ncolours=dark\n";
        assert_eq!(SchemeChoice::parse(file), SchemeChoice::Dark);
        assert_eq!(
            SchemeChoice::parse("font=\n"),
            SchemeChoice::System,
            "missing"
        );
        assert_eq!(
            SchemeChoice::parse("colours=pink\n"),
            SchemeChoice::System,
            "not valid"
        );
    }

    #[test]
    fn only_the_choice_of_the_system_asks_the_system() {
        let asked = Cell::new(false);
        let system = || {
            asked.set(true);
            Scheme::Light
        };
        assert_eq!(SchemeChoice::Dark.scheme(system), Scheme::Dark);
        assert_eq!(SchemeChoice::Light.scheme(system), Scheme::Light);
        assert!(!asked.get());
        assert_eq!(SchemeChoice::System.scheme(|| Scheme::Dark), Scheme::Dark);
        assert_eq!(SchemeChoice::System.scheme(system), Scheme::Light);
        assert!(asked.get());
    }

    #[test]
    fn the_scheme_follows_the_name_of_the_gtk_theme() {
        for dark in ["Adwaita-dark", "Greybird-dark", "Adwaita:dark", "Yaru-Dark"] {
            assert_eq!(scheme_of_theme(dark), Scheme::Dark, "{dark}");
        }
        for light in ["Adwaita", "Greybird", "Yaru", "Arc"] {
            assert_eq!(scheme_of_theme(light), Scheme::Light, "{light}");
        }
    }

    #[test]
    fn the_name_is_read_from_xfconf_and_gsettings() {
        assert_eq!(theme_name("Adwaita\n").as_deref(), Some("Adwaita"));
        assert_eq!(theme_name("'Yaru-dark'\n").as_deref(), Some("Yaru-dark"));
        assert_eq!(theme_name("''\n"), None);
        assert_eq!(theme_name(""), None);
    }

    #[test]
    fn the_watcher_follows_a_change_of_the_theme() {
        let dark = Arc::new(AtomicBool::new(false));
        let theme = Arc::clone(&dark);
        let watcher = GtkWatcher::with(Duration::from_millis(5), move || {
            Some(if theme.load(Ordering::Relaxed) {
                Scheme::Dark
            } else {
                Scheme::Light
            })
        });
        assert_eq!(watcher.scheme(), Some(Scheme::Light), "found at the start");
        dark.store(true, Ordering::Relaxed);
        let start = Instant::now();
        while watcher.scheme() != Some(Scheme::Dark) {
            assert!(start.elapsed() < Duration::from_secs(5), "not followed");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// The relative luminance of a colour (WCAG 2; the alpha is ignored).
    fn luminance([red, green, blue, _]: [f32; 4]) -> f32 {
        let linear = |c: f32| {
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(red) + 0.7152 * linear(green) + 0.0722 * linear(blue)
    }

    /// The contrast of two colours (WCAG 2): 1 to 21.
    fn contrast(a: [f32; 4], b: [f32; 4]) -> f32 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn the_colours_of_each_scheme_can_be_read_on_its_windows() {
        let _lock = crate::test_support::imgui_lock();
        let mut imgui = dear_imgui_rs::Context::create();
        for scheme in [Scheme::Dark, Scheme::Light] {
            apply_style(imgui.style_mut(), scheme);
            let window = imgui.style().color(StyleColor::WindowBg);
            let colors = scheme.palette();
            // Texts: as WCAG asks of normal text (4.5).
            for (name, color) in [
                ("text", colors.text),
                ("dim", colors.dim),
                ("error", colors.error),
                ("notice", colors.notice),
                ("good", colors.good),
                ("pc", colors.pc),
                ("input", colors.input),
                ("high", colors.high),
                ("output", colors.output),
            ] {
                let contrast = contrast(color, window);
                assert!(contrast >= 4.5, "{scheme:?} {name}: {contrast}");
            }
            // Lines and marks: as WCAG asks of graphics (3).
            for (name, color) in [
                ("marker", colors.marker),
                ("recorded", colors.recorded),
                ("wave", colors.wave),
                ("bus", colors.bus),
                ("write", colors.write),
                ("read", colors.read),
                ("trigger", colors.trigger),
                ("cursor A", colors.cursors[0]),
                ("cursor B", colors.cursors[1]),
            ] {
                let contrast = contrast(color, window);
                assert!(contrast >= 3.0, "{scheme:?} {name}: {contrast}");
            }
            // The text on the flags of the trigger and the cursors.
            for flag in [colors.trigger, colors.cursors[0], colors.cursors[1]] {
                let contrast = contrast(colors.flag_text, flag);
                assert!(contrast >= 4.5, "{scheme:?} flag {flag:?}: {contrast}");
            }
            // A low pin and a switch that is off look duller than a high
            // pin and one that is on.
            assert!(contrast(colors.low, window) < contrast(colors.high, window));
        }
    }

    #[test]
    fn the_line_of_the_pc_stands_out_most() {
        let _lock = crate::test_support::imgui_lock();
        let mut imgui = dear_imgui_rs::Context::create();
        for scheme in [Scheme::Dark, Scheme::Light] {
            apply_style(imgui.style_mut(), scheme);
            let window = imgui.style().color(StyleColor::WindowBg);
            let text = imgui.style().color(StyleColor::Text);
            let colors = scheme.palette();
            let seen = |color| contrast(laid_over(color, window), window);
            let other = colors.line(PcLine::Other, false);
            let selected = colors.line(PcLine::Other, true);
            assert_eq!(other.still[3], 0.0, "nothing behind a plain line");
            // The mouse is faint, the selection clearer, both together
            // clearer still, and all of them less than the bar of the PC,
            // which has a frame besides.
            let (mouse, chosen, both) = (
                seen(other.hovered),
                seen(selected.still),
                seen(selected.hovered),
            );
            assert!(1.1 < mouse && mouse < chosen && chosen < both, "{scheme:?}");
            assert!(seen(colors.pc_bar) > both, "{scheme:?}");
            for selected in [false, true] {
                let pc = colors.line(PcLine::Standing, selected);
                for bar in [pc.still, pc.hovered] {
                    assert_eq!(bar[3], 1.0, "the bar is never seen through");
                    assert!(contrast(text, bar) >= 4.5, "{scheme:?}: the text");
                    let frame = contrast(pc.frame.unwrap(), bar);
                    assert!(frame >= 2.0, "{scheme:?}: the frame {frame}");
                }
                assert_ne!(pc.still, pc.hovered, "the mouse is seen on the bar");
            }
            assert_eq!((other.frame, selected.frame), (None, None));
            // The syntax can be read in the window and on the bar, and
            // still well enough on the bar selected under the mouse.
            let pressed = colors.line(PcLine::Standing, true).hovered;
            for kind in [
                Kind::Keyword,
                Kind::Type,
                Kind::Attribute,
                Kind::Comment,
                Kind::Instruction,
                Kind::Directive,
                Kind::Function,
                Kind::Label,
                Kind::Number,
                Kind::String,
            ] {
                let color = colors.syntax.of(kind);
                for (least, ground) in [(4.5, window), (4.5, colors.pc_bar), (3.0, pressed)] {
                    let readable = contrast(color, ground);
                    assert!(readable >= least, "{scheme:?} {kind:?}: {readable}");
                }
            }
            // The lines between the columns: hardly seen, but seen, also on
            // the bar of the PC.
            for ground in [window, colors.pc_bar] {
                let line = contrast(laid_over(colors.columns, ground), ground);
                assert!((1.15..1.4).contains(&line), "{scheme:?}: {line}");
            }
            // The usual text on the grey lines.
            for line in [other.hovered, selected.still, selected.hovered] {
                assert!(contrast(text, laid_over(line, window)) >= 4.5);
            }
            // While the program runs past: the colour of the text alone.
            let passing = colors.line(PcLine::Passing, false);
            assert_eq!(
                (passing.still, passing.text),
                (other.still, Some(colors.pc))
            );
        }
    }

    #[test]
    fn frames_stand_out_from_the_background() {
        let _lock = crate::test_support::imgui_lock();
        let mut imgui = dear_imgui_rs::Context::create();
        for scheme in [Scheme::Dark, Scheme::Light, Scheme::Dark] {
            apply_style(imgui.style_mut(), scheme);
            let style = imgui.style();
            assert_eq!(style.frame_border_size(), 1.0, "frames have a border");
            let window = style.color(StyleColor::WindowBg);
            let frame = style.color(StyleColor::FrameBg);
            let border = style.color(StyleColor::Border);
            let brightness =
                |[red, green, blue, _]: [f32; 4]| 0.2126 * red + 0.7152 * green + 0.0722 * blue;
            assert!(
                (brightness(frame) - brightness(window)).abs() > 0.05,
                "{scheme:?}: the inside of a frame"
            );
            assert!(contrast(border, window) > 2.0, "{scheme:?}: the border");
            assert!(border[3] >= 0.8, "{scheme:?}: the border is opaque enough");
            let text = style.color(StyleColor::Text);
            assert!(contrast(text, window) > 10.0, "{scheme:?}: the text");
        }
    }

    #[test]
    fn the_scheme_of_the_frame_gives_its_palette() {
        set_scheme(Scheme::Light);
        assert_eq!(palette(), &LIGHT);
        set_scheme(Scheme::Dark);
        assert_eq!(palette(), &DARK);
    }
}
