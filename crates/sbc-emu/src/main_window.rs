//! The main window (specification, section 11): menu, toolbar, status bar
//! and the dockspace for the panels. Every frame it lets the emulation run
//! the cycles owed (decision D3), then draws.

#[cfg(test)]
use std::cell::Cell;
use std::path::{Path, PathBuf};
#[cfg(test)]
use std::rc::Rc;
use std::time::{Duration, Instant};

use dear_imgui_rs::{
    Condition, DockLayout, DockLayoutApply, DockSplit, Key, Ui, WindowFlags, WindowKey,
};
use sbc_core::config::{DiskFiles, StartupOptions, power_on};
use sbc_core::debugger::Event;
use sbc_core::serial::OfflinePorts;
use sbc_host::HostSerialPorts;

use crate::analyzer_settings::AnalyzerSettings;
use crate::analyzer_window::AnalyzerWindow;
use crate::cli::{EXIT_FAILURE, EXIT_OK, Outcome, RunOptions};
use crate::config_window::ConfigWindow;
use crate::controls::{Control, ShortcutKey, Speed, control_for_key};
use crate::debug_setup::DebugSetup;
use crate::disassembly_panel::{DisassemblyPanel, Request};
use crate::file_chooser::FileChooser;
use crate::font_window::FontWindow;
use crate::fonts::{FontSettings, settings_file};
use crate::generator_window::GeneratorWindow;
use crate::layout::{
    LayoutFile, Options, SavedScale, WindowFile, WindowGeometry, layout_path, settings_home,
};
use crate::load_dialog::LoadDialog;
use crate::machine_dialog::{MachineAction, MachineDialog};
use crate::machine_files::{Recent, empty_config};
use crate::memory_panel::MemoryPanel;
use crate::messages_panel::MessagesPanel;
use crate::panel;
use crate::peripherals::Peripherals;
use crate::platform::{self, App, FontsLoaded, WindowSettings};
use crate::points_panel::PointsPanel;
use crate::registers_panel::RegistersPanel;
use crate::session::{PowerCycleError, Session, StatusLine};
use crate::setup_dialog::{SetupAction, SetupDialog};
use crate::source_files::SourceLevel;
use crate::source_panel::{SourcePanel, run_to_cursor, toggle_breakpoint};
use crate::stack_panel::StackPanel;
use crate::status::StatusDisplay;
use crate::theme::{Scheme, SchemeChoice};
use crate::trace_panel::TracePanel;

/// The keys of the shortcuts.
const SHORTCUT_KEYS: [(Key, ShortcutKey); 12] = [
    (Key::F5, ShortcutKey::F5),
    (Key::F6, ShortcutKey::F6),
    (Key::F9, ShortcutKey::F9),
    (Key::F10, ShortcutKey::F10),
    (Key::F11, ShortcutKey::F11),
    (Key::K, ShortcutKey::K),
    (Key::O, ShortcutKey::O),
    (Key::Q, ShortcutKey::Q),
    (Key::PageDown, ShortcutKey::PageDown),
    (Key::PageUp, ShortcutKey::PageUp),
    (Key::KeypadSubtract, ShortcutKey::KeypadSubtract),
    (Key::KeypadAdd, ShortcutKey::KeypadAdd),
];

/// Title of the window telling that a power cycle failed.
const POWER_CYCLE_FAILED: &str = "Power cycle failed";
/// Width of the text in that window.
const POPUP_TEXT_WIDTH: f32 = 520.0;

/// Where the time of the window comes from: the emulation runs the cycles
/// owed at that time (decision D3).
#[derive(Clone)]
pub enum Clock {
    /// Real time since the clock was (re)started.
    Real(Instant),
    /// A time set by a test: it stands still until it is set again, except
    /// within the run of one frame at maximum speed, which sees 1 ms pass at
    /// every reading, so that the frame ends.
    #[cfg(test)]
    Set(Rc<Cell<Duration>>),
}

impl Clock {
    /// Real time from now on.
    pub fn real() -> Self {
        Self::Real(Instant::now())
    }

    /// The time now.
    fn now(&self) -> Duration {
        match self {
            Self::Real(started) => started.elapsed(),
            #[cfg(test)]
            Self::Set(now) => now.get(),
        }
    }

    /// Real time starts again from zero; a set time stays.
    fn restart(&mut self) {
        match self {
            Self::Real(started) => *started = Instant::now(),
            #[cfg(test)]
            Self::Set(_) => {}
        }
    }

    /// The clock for the run of one frame.
    fn for_frame(&self) -> impl FnMut() -> Duration + use<> {
        let clock = self.clone();
        #[cfg(test)]
        let mut readings = 0u32;
        move || match &clock {
            Self::Real(started) => started.elapsed(),
            #[cfg(test)]
            Self::Set(now) => {
                readings += 1;
                now.get() + Duration::from_millis(u64::from(readings - 1))
            }
        }
    }
}

/// The panels that show the code: F11, F10, F9 and Ctrl+F10 act on one of
/// them, by source lines or by instructions.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum CodePanel {
    /// The panel *Disassembly*.
    #[default]
    Disassembly,
    /// The panel *Source*.
    Source,
}

/// The panels of the debugger.
#[derive(Default)]
struct Panels {
    /// Which of the panels with the code had the keyboard focus last.
    last_code: CodePanel,
    registers: RegistersPanel,
    disassembly: DisassemblyPanel,
    source: SourcePanel,
    memory: MemoryPanel,
    stack: StackPanel,
    points: PointsPanel,
    trace: TracePanel,
    messages: MessagesPanel,
}

impl Panels {
    /// Remembers which panel with the code has the keyboard focus, after
    /// they were drawn.
    fn follow_focus(&mut self) {
        if self.source.has_focus() {
            self.last_code = CodePanel::Source;
        } else if self.disassembly.has_focus() {
            self.last_code = CodePanel::Disassembly;
        }
    }

    /// The panel with the code in use: the one shown, or of both the one
    /// used last. A click elsewhere (the toolbar, the registers) does not
    /// change it, so that every step moves the line the user looks at.
    fn code(&self) -> CodePanel {
        match (self.source.is_shown(), self.disassembly.is_shown()) {
            (true, true) => self.last_code,
            (true, false) => CodePanel::Source,
            (false, _) => CodePanel::Disassembly,
        }
    }
}

/// The main window and its state between frames.
pub struct MainWindow {
    session: Session,
    /// The configuration file and the command line, read again by a power
    /// cycle.
    startup: StartupOptions,
    /// The clock of the session.
    clock: Clock,
    panels: Panels,
    peripherals: Peripherals,
    load_dialog: LoadDialog,
    /// *File → Save / Open debug setup*.
    setup_dialog: SetupDialog,
    /// The logic analyser.
    analyzer: AnalyzerWindow,
    /// The pattern generator.
    generator: GeneratorWindow,
    /// The last power cycle failed; shown until the user closes it.
    power_cycle_error: Option<PowerCycleError>,
    /// The window of the error still has to be opened.
    show_power_cycle_error: bool,
    /// How the default layout is used in the next frame: `IfMissing` until
    /// the first frame when no saved layout existed, `Replace` after *View
    /// → Reset layout*, otherwise `None` (the saved layout is kept).
    ///
    /// Whether a layout was saved cannot be told from the dock tree: at
    /// start Dear ImGui drops a saved dockspace that holds no window (e.g.
    /// after its only panel was dragged out), and `IfMissing` would then
    /// dock the panel again.
    apply_layout: Option<DockLayoutApply>,
    /// Help → About was chosen.
    show_about: bool,
    /// What the status bar shows (refreshed a few times per second).
    status: StatusDisplay,
    /// *View → Font...*.
    font_window: FontWindow,
    /// *Machine → Configuration...*.
    config_window: ConfigWindow,
    /// *View → Colours*.
    colours: SchemeChoice,
    /// Where the settings of the program are saved (the fonts and the
    /// colours), and what was saved last.
    settings_path: Option<PathBuf>,
    saved_font: FontSettings,
    saved_colours: SchemeChoice,
    /// The configurations started last (*Machine → Open recent*), and
    /// what was saved last.
    recent: Recent,
    saved_recent: Recent,
    /// *Machine → New configuration...* and *Save configuration as...*.
    machine_dialog: MachineDialog,
    /// *Machine → Open configuration...*.
    open_chooser: FileChooser,
    /// The machine to switch to (the window closes for it), and one
    /// waiting for the question about the draft of the configuration.
    switch: Option<Switch>,
    pending_switch: Option<Switch>,
    /// Where the layout is saved (next to the configuration, or that of
    /// `--layout`).
    layout_path: PathBuf,
    /// Why the last machine could not be opened; the window of the error
    /// is still to be opened.
    machine_error: Option<String>,
    show_machine_error: bool,
    /// No frame was drawn yet.
    first_frame: bool,
}

impl MainWindow {
    /// The window of `session`, started from `startup`, whose times come
    /// from `clock`; `saved_layout` tells whether a saved window layout
    /// exists (then the default layout is not applied).
    pub fn new(
        session: Session,
        startup: StartupOptions,
        clock: Clock,
        saved_layout: bool,
    ) -> Self {
        // Programs are looked for first next to the configuration.
        let config_dir = startup
            .config
            .parent()
            .filter(|dir| !dir.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let config_window = ConfigWindow::new(startup.clone());
        let layout_path = layout_path(&startup.config);
        Self {
            clock,
            load_dialog: LoadDialog::new(config_dir),
            setup_dialog: SetupDialog::new(
                config_dir,
                &startup
                    .config
                    .with_extension("debug")
                    .file_name()
                    .map_or_else(String::new, |name| name.to_string_lossy().into_owned()),
            ),
            analyzer: AnalyzerWindow::new(&startup.config),
            generator: GeneratorWindow::new(config_dir),
            startup,
            power_cycle_error: None,
            show_power_cycle_error: false,
            peripherals: Peripherals::new(&session),
            panels: Panels {
                // The source of a program with a debug file only.
                source: SourcePanel::new(!session.sources().files.is_empty()),
                ..Panels::default()
            },
            apply_layout: (!saved_layout).then_some(DockLayoutApply::IfMissing),
            show_about: false,
            status: StatusDisplay::default(),
            font_window: FontWindow::new(FontSettings::default()),
            config_window,
            colours: SchemeChoice::default(),
            settings_path: None,
            saved_font: FontSettings::default(),
            saved_colours: SchemeChoice::default(),
            recent: Recent::default(),
            saved_recent: Recent::default(),
            machine_dialog: MachineDialog::new(),
            open_chooser: FileChooser::new(),
            switch: None,
            pending_switch: None,
            layout_path,
            machine_error: None,
            show_machine_error: false,
            first_frame: true,
            session,
        }
    }

    fn now(&self) -> Duration {
        self.clock.now()
    }

    /// Takes over what was saved with the layout of the configuration (its
    /// Dear ImGui part goes to the platform): the VGA scale, the looks of
    /// the displays, the logic analyser, the file of the pattern generator
    /// (relative to `layout_dir`) and the options of the windows.
    pub fn restore(&mut self, saved: &LayoutFile, layout_dir: &Path) {
        let vga_scale = SavedScale::choose(saved.window.vga_scale, self.session.config().vga_scale);
        self.peripherals.set_vga_scale(vga_scale);
        self.peripherals.set_display_looks(&saved.window.displays);
        if let Some(text) = &saved.analyzer {
            let settings = AnalyzerSettings::parse(text);
            self.analyzer.load(&settings, &mut self.session);
        }
        // The stimuli file of `STIMULI`, or the one shown last (a relative
        // path is in the directory of the layout).
        if self.session.generator().is_some() {
            self.generator.follow(&self.session);
        } else if let Some(file) = saved
            .generator
            .as_ref()
            .map(|file| layout_dir.join(file))
            .filter(|file| file.exists())
        {
            let _ = self.generator.open_file(&file, &DiskFiles, false);
        }
        self.load_options(&saved.options);
    }

    /// What is saved with the layout when the window closes: `imgui` (the
    /// settings of Dear ImGui), the place of the main window, what
    /// [`MainWindow::restore`] takes back. `saved` is the layout read at the
    /// start from `layout_dir`: what it had stays saved.
    pub fn layout_file(
        &mut self,
        imgui: String,
        geometry: Option<WindowGeometry>,
        saved: &LayoutFile,
        layout_dir: &Path,
    ) -> LayoutFile {
        let options = self.save_options();
        let analyzer = self.analyzer.settings(&self.session);
        let generator = self.generator.path();
        LayoutFile {
            options,
            window: WindowFile {
                geometry,
                vga_scale: self.peripherals.vga_scale().map(|scale| SavedScale {
                    scale,
                    configured: self.session.config().vga_scale,
                }),
                displays: self.peripherals.display_looks(),
            },
            analyzer: (analyzer != AnalyzerSettings::default() || saved.analyzer.is_some())
                .then(|| analyzer.to_text()),
            // Relative to the layout when it lies in its directory, so that
            // a versioned layout works in any copy of the files.
            generator: (generator.exists() || saved.generator.is_some()).then(|| {
                generator
                    .strip_prefix(layout_dir)
                    .ok()
                    .filter(|_| !layout_dir.as_os_str().is_empty())
                    .map_or_else(|| generator.to_path_buf(), Path::to_path_buf)
            }),
            imgui,
        }
    }

    /// Carries out controls; returns false when the window must close.
    fn apply(&mut self, gl: Option<&glow::Context>, controls: &[Control]) -> bool {
        for &control in controls {
            let now = self.now();
            let cursor = self.panels.disassembly.cursor();
            let in_source = self.panels.code() == CodePanel::Source;
            match control {
                Control::Quit => return false,
                Control::LoadProgram => {
                    if !self.session.is_running() {
                        self.load_dialog.open(&self.session);
                    }
                }
                // SAFETY: `apply` is called only from `draw`, whose caller
                // guarantees that with `gl` the main OpenGL context is
                // current.
                Control::PowerCycle => unsafe { self.power_cycle(gl, now) },
                Control::Configuration => self.config_window.open(),
                Control::OpenConfiguration => self.open_configuration(),
                // With the panel Source in use, on source lines.
                Control::RunToCursor if in_source => {
                    if let Some(line) = self.panels.source.cursor() {
                        run_to_cursor(&mut self.session, line, now);
                    }
                }
                Control::ToggleBreakpoint if in_source => {
                    if let Some(line) = self.panels.source.cursor() {
                        toggle_breakpoint(&mut self.session, line);
                    }
                }
                Control::StepInto | Control::StepOver
                    if in_source && !self.session.is_running() =>
                {
                    self.session.step_line(control == Control::StepOver, now);
                }
                Control::RunToCursor => {
                    if let Some(address) = cursor {
                        self.session.run_to(address, now);
                    }
                }
                Control::ToggleBreakpoint => {
                    if let Some(address) = cursor {
                        self.session.toggle_breakpoint(address);
                    }
                }
                _ => self.session.apply(control, now),
            }
        }
        true
    }

    /// Switches the machine off and on; the peripheral windows follow the
    /// new machine.
    ///
    /// # Safety
    ///
    /// With `gl`, the main OpenGL context must be current.
    unsafe fn power_cycle(&mut self, gl: Option<&glow::Context>, now: Duration) {
        let result = self
            .session
            .power_cycle(&self.startup, &DiskFiles, &HostSerialPorts, now);
        let powered_on = result
            .as_ref()
            .map_or_else(|error| error.powered_on, |()| true);
        if powered_on {
            // SAFETY: guaranteed by the caller.
            unsafe { self.peripherals.renew(gl, &self.session) };
            self.generator.follow(&self.session);
        }
        self.show_power_cycle_error = result.is_err();
        self.power_cycle_error = result.err();
    }

    /// The window telling why the last power cycle failed.
    /// Whether each panel (not of a peripheral) is open, by the stable id
    /// of its window.
    fn panel_flags(&mut self) -> Vec<(String, &mut bool)> {
        let panels = &mut self.panels;
        let id = |key: &WindowKey| key.stable_id().to_string();
        vec![
            (id(panels.registers.key()), &mut panels.registers.open),
            (id(panels.disassembly.key()), &mut panels.disassembly.open),
            (id(panels.source.key()), &mut panels.source.open),
            (id(panels.memory.key()), &mut panels.memory.open),
            (id(panels.stack.key()), &mut panels.stack.open),
            (id(panels.points.key()), &mut panels.points.open),
            (id(panels.trace.key()), &mut panels.trace.open),
            (id(panels.messages.key()), &mut panels.messages.open),
            (id(self.analyzer.key()), &mut self.analyzer.open),
            (id(self.generator.key()), &mut self.generator.open),
        ]
    }

    /// The options of the windows and panels, for the layout file
    /// (`docs/manual.md`, section 3.5).
    pub fn save_options(&mut self) -> Options {
        let mut options = Options::default();
        for (id, open) in self.panel_flags() {
            options.set_flag(&format!("open.{id}"), *open);
        }
        self.peripherals.save_options(&mut options);
        options.set("speed", self.session.speed().key());
        options.set_flag("run_after_start", self.session.run_after_start());
        self.panels.disassembly.save_options(&mut options);
        self.panels.source.save_options(&mut options);
        // Only a program of `zapc` has a level to choose.
        if self.session.has_zap() {
            options.set("source.level", self.session.source_level().key());
        }
        self.panels.memory.save_options(&mut options);
        self.analyzer.save_options(&mut options);
        self.load_dialog.save_options(&mut options);
        let settings = self.session.debugger().settings();
        for event in Event::ALL {
            let setting = settings.get(event);
            options.set(
                &format!("event.{event:?}"),
                format!(
                    "message={} stop={}",
                    u8::from(setting.message),
                    u8::from(setting.stop)
                ),
            );
        }
        options
    }

    /// Takes the options of the layout file back.
    pub fn load_options(&mut self, options: &Options) {
        for (id, open) in self.panel_flags() {
            if let Some(flag) = options.flag(&format!("open.{id}")) {
                *open = flag;
            }
        }
        self.peripherals.load_options(options);
        // The speed; a layout of an earlier version has the switch of
        // maximum speed.
        let speed = options.get("speed").and_then(Speed::from_key).or_else(|| {
            options
                .flag("max_speed")
                .map(|on| if on { Speed::Maximum } else { Speed::Slowed(1) })
        });
        if let Some(speed) = speed {
            let now = self.now();
            self.session.set_speed(speed, now);
        }
        // Without running after the start, the machine just powered on
        // waits at the reset vector.
        if let Some(run) = options.flag("run_after_start") {
            self.session.set_run_after_start(run);
            if !run {
                self.session.pause();
            }
        }
        self.panels.disassembly.load_options(options);
        self.panels.source.load_options(options);
        if let Some(level) = options.get("source.level").and_then(SourceLevel::from_key) {
            self.session.set_source_level(level);
        }
        self.panels.memory.load_options(options);
        self.analyzer.load_options(options);
        self.load_dialog.load_options(options);
        for event in Event::ALL {
            let Some(value) = options.get(&format!("event.{event:?}")) else {
                continue;
            };
            let mut setting = self.session.debugger().settings().get(event);
            for part in value.split_whitespace() {
                match part.split_once('=') {
                    Some(("message", flag)) => setting.message = flag == "1",
                    Some(("stop", flag)) => setting.stop = flag == "1",
                    _ => {}
                }
            }
            // An event that always stops keeps stopping.
            setting.stop = (setting.stop || event.always_stops()) && event.can_stop();
            self.session
                .debugger_mut()
                .settings_mut()
                .set(event, setting);
        }
    }

    /// The name of the configuration file, for the files written.
    fn config_name(&self) -> String {
        self.startup.config.file_name().map_or_else(
            || self.startup.config.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        )
    }

    /// Saves the debug setup into `path`.
    fn save_setup(&self, path: &Path) -> Result<Vec<String>, String> {
        let setup = DebugSetup::collect(&self.session, &self.peripherals);
        std::fs::write(path, setup.to_text(&self.config_name()))
            .map(|()| Vec::new())
            .map_err(|error| format!("`{}` cannot be written: {error}", path.display()))
    }

    /// Opens the debug setup of `path`; returns what could not be set.
    fn open_setup(&mut self, path: &Path) -> Result<Vec<String>, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|error| format!("`{}` cannot be read: {error}", path.display()))?;
        let (setup, mut problems) = DebugSetup::parse(&text);
        problems.extend(setup.apply(&mut self.session, &mut self.peripherals));
        Ok(problems)
    }

    fn draw_power_cycle_error(&mut self, ui: &Ui) {
        if std::mem::take(&mut self.show_power_cycle_error) {
            ui.open_popup(POWER_CYCLE_FAILED);
        }
        let Some(error) = &self.power_cycle_error else {
            return;
        };
        let mut close = false;
        ui.modal_popup(POWER_CYCLE_FAILED, || {
            // Wrapped: a popup wider than the main window would become a
            // desktop window of its own.
            let _wrap = ui.push_text_wrap_pos(ui.cursor_pos()[0] + panel::px(ui, POPUP_TEXT_WIDTH));
            ui.text(&error.message);
            ui.spacing();
            if error.powered_on {
                ui.text("The machine was powered on without this serial device;");
                ui.text("its ACIA is not connected until the next power cycle.");
            } else {
                ui.text("Nothing was changed: the machine runs on as before.");
            }
            ui.spacing();
            if ui.button("Close") {
                ui.close_current_popup();
                close = true;
            }
        });
        if close {
            self.power_cycle_error = None;
        }
    }

    /// The default arrangement of the panels: registers and stack on the
    /// left, the disassembly in the middle, the VGA display and the memory
    /// on the right, the messages, the other peripherals, trace and
    /// breakpoints at the bottom.
    fn default_layout(&self) -> DockLayout {
        let panels = &self.panels;
        let tabs = |keys: &[&WindowKey]| DockLayout::tabs(keys.iter().copied());
        let mut bottom = vec![panels.messages.key()];
        bottom.extend(self.peripherals.other_keys());
        bottom.extend([
            panels.trace.key(),
            panels.points.key(),
            self.analyzer.key(),
            self.generator.key(),
        ]);
        let mut right: Vec<&WindowKey> = self.peripherals.vga_key().into_iter().collect();
        right.push(panels.memory.key());
        right.push(panels.source.key());
        DockLayout::split(
            DockSplit::Down,
            0.3,
            tabs(&bottom),
            DockLayout::split(
                DockSplit::Left,
                0.22,
                DockLayout::split(
                    DockSplit::Down,
                    0.45,
                    tabs(&[panels.stack.key()]),
                    tabs(&[panels.registers.key()]),
                ),
                DockLayout::split(
                    DockSplit::Right,
                    0.5,
                    tabs(&right),
                    tabs(&[panels.disassembly.key()]),
                ),
            ),
        )
    }

    fn menu(&mut self, ui: &Ui, controls: &mut Vec<Control>) {
        let mut chosen = MenuChoices::default();
        self.menu_bar(ui, controls, &mut chosen);
        if let Some(choice) = chosen.colours {
            self.colours = choice;
            self.save_settings();
        }
        if let Some(run) = chosen.run_after_start {
            self.session.set_run_after_start(run);
        }
        if chosen.new_config {
            self.open_machine_dialog(MachineAction::New);
        }
        if chosen.save_as {
            self.open_machine_dialog(MachineAction::SaveAs);
        }
        if let Some(path) = chosen.recent {
            self.open_machine(&path);
        }
    }

    /// The menu bar; `chosen` gets what is not a [`Control`].
    fn menu_bar(&mut self, ui: &Ui, controls: &mut Vec<Control>, chosen: &mut MenuChoices) {
        let session = &self.session;
        let item = |ui: &Ui, control: Control, selected: bool| {
            ui.menu_item_enabled_selected(
                control.label(),
                control.shortcut(),
                selected,
                control.is_enabled(session.is_running(), session.has_clock()),
            )
        };
        ui.main_menu_bar(|| {
            if let Some(_menu) = ui.begin_menu("File") {
                if item(ui, Control::LoadProgram, false) {
                    controls.push(Control::LoadProgram);
                }
                ui.separator();
                if ui.menu_item("Save debug setup...") {
                    self.setup_dialog.open(SetupAction::Save);
                }
                if ui.menu_item("Open debug setup...") {
                    self.setup_dialog.open(SetupAction::Open);
                }
                ui.separator();
                if item(ui, Control::Quit, false) {
                    controls.push(Control::Quit);
                }
            }
            if let Some(_menu) = ui.begin_menu("Machine") {
                if ui.menu_item("New configuration...") {
                    chosen.new_config = true;
                }
                if item(ui, Control::OpenConfiguration, false) {
                    controls.push(Control::OpenConfiguration);
                }
                if let Some(_recent) =
                    ui.begin_menu_with_enabled("Open recent", !self.recent.paths().is_empty())
                {
                    for path in self.recent.paths() {
                        if ui.menu_item(home_path(path)) {
                            chosen.recent = Some(path.clone());
                        }
                    }
                }
                if ui.menu_item("Save configuration as...") {
                    chosen.save_as = true;
                }
                ui.separator();
                for control in [Control::Configuration, Control::PowerCycle] {
                    if item(ui, control, false) {
                        controls.push(control);
                    }
                }
            }
            if let Some(_menu) = ui.begin_menu("Run") {
                for control in [Control::Run, Control::Pause] {
                    if item(ui, control, false) {
                        controls.push(control);
                    }
                }
                ui.separator();
                for control in [
                    Control::StepInto,
                    Control::StepOver,
                    Control::StepOut,
                    Control::RunToCursor,
                    Control::ToggleBreakpoint,
                ] {
                    if item(ui, control, false) {
                        controls.push(control);
                    }
                }
                ui.separator();
                for control in [Control::Reset, Control::Nmi] {
                    if item(ui, control, false) {
                        controls.push(control);
                    }
                }
                ui.separator();
                if let Some(_speeds) = ui.begin_menu_with_enabled("Speed", session.has_clock()) {
                    for control in [Control::Slower, Control::Faster] {
                        if item(ui, control, false) {
                            controls.push(control);
                        }
                    }
                    ui.separator();
                    for speed in Speed::ALL {
                        let control = Control::Speed(speed);
                        if item(ui, control, session.speed() == speed) {
                            controls.push(control);
                        }
                    }
                }
                ui.separator();
                let run = session.run_after_start();
                if ui.menu_item_enabled_selected_no_shortcut("Run after start", run, true) {
                    chosen.run_after_start = Some(!run);
                }
            }
            if let Some(_menu) = ui.begin_menu("View") {
                let panels = &mut self.panels;
                for (name, open) in [
                    ("Registers", &mut panels.registers.open),
                    ("Disassembly", &mut panels.disassembly.open),
                    ("Source", &mut panels.source.open),
                    ("Memory", &mut panels.memory.open),
                    ("Stack", &mut panels.stack.open),
                    ("Breakpoints", &mut panels.points.open),
                    ("Trace", &mut panels.trace.open),
                    ("Messages", &mut panels.messages.open),
                ] {
                    ui.menu_item_toggle_no_shortcut(name, open, true);
                }
                ui.menu_item_toggle_no_shortcut("Logic analyser", &mut self.analyzer.open, true);
                ui.menu_item_toggle_no_shortcut(
                    "Pattern generator",
                    &mut self.generator.open,
                    true,
                );
                ui.separator();
                self.peripherals.menu(ui);
                ui.separator();
                if ui.menu_item("Font...") {
                    self.font_window.open();
                }
                if let Some(_colours) = ui.begin_menu("Colours") {
                    for choice in SchemeChoice::ALL {
                        let selected = self.colours == choice;
                        if ui.menu_item_enabled_selected_no_shortcut(choice.label(), selected, true)
                        {
                            chosen.colours = Some(choice);
                        }
                    }
                }
                if ui.menu_item("Reset layout") {
                    self.apply_layout = Some(DockLayoutApply::Replace);
                }
            }
            if let Some(_menu) = ui.begin_menu("Help")
                && ui.menu_item("About")
            {
                self.show_about = true;
            }
        });
    }

    /// The window covering the main viewport: toolbar, dockspace, status
    /// bar. Returns whether the IRQ button is held.
    fn host(&mut self, ui: &Ui, controls: &mut Vec<Control>) -> bool {
        let viewport = ui.main_viewport();
        ui.set_next_window_viewport(viewport.id());
        let flags = WindowFlags::NO_TITLE_BAR
            | WindowFlags::NO_COLLAPSE
            | WindowFlags::NO_RESIZE
            | WindowFlags::NO_MOVE
            | WindowFlags::NO_BRING_TO_FRONT_ON_FOCUS
            | WindowFlags::NO_NAV_FOCUS
            | WindowFlags::NO_DOCKING
            | WindowFlags::NO_SAVED_SETTINGS
            | WindowFlags::NO_SCROLLBAR
            | WindowFlags::NO_SCROLL_WITH_MOUSE;
        let layout = self.default_layout();
        let apply = self.apply_layout.take();
        let now = self.now();
        let session = &self.session;
        let machine = session.machine();
        let status = self
            .status
            .update(
                session.status(),
                session.is_running(),
                machine.cycles(),
                machine.waiting_cycles(),
                now,
            )
            .clone();
        ui.window("##main")
            .position(viewport.work_pos(), Condition::Always)
            .size(viewport.work_size(), Condition::Always)
            .flags(flags)
            .build(|| {
                let irq = toolbar(ui, session, controls);
                ui.separator();
                let status_height = ui.frame_height_with_spacing() + 4.0;
                let [width, height] = ui.content_region_avail();
                let size = [width, (height - status_height).max(50.0)];
                let dockspace = ui
                    .dockspace()
                    .root_id(ui.get_id("panels"))
                    .current_window(size);
                let result = match apply {
                    Some(apply) => dockspace.layout(&layout, apply).build(),
                    None => dockspace.build(),
                };
                if let Err(error) = result {
                    eprintln!("dockspace failed: {error}");
                }
                ui.separator();
                status_bar(ui, &status);
                irq
            })
            .unwrap_or(false)
    }

    /// Saves the fonts and the colours chosen, if they changed, in the
    /// settings of the program.
    fn save_settings(&mut self) {
        let font = self.font_window.settings().clone();
        let colours = self.colours;
        let Some(path) = &self.settings_path else {
            return;
        };
        if font == self.saved_font
            && colours == self.saved_colours
            && self.recent == self.saved_recent
        {
            return;
        }
        let text = font.to_text() + &colours.to_text() + &self.recent.to_text();
        let written = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(path, text));
        match written {
            Ok(()) => {
                self.saved_font = font;
                self.saved_colours = colours;
                self.saved_recent = self.recent.clone();
            }
            Err(error) => eprintln!("warning: the settings are not saved: {error}"),
        }
    }

    fn about(&mut self, ui: &Ui) {
        const TITLE: &str = "About sbc-emu";
        if std::mem::take(&mut self.show_about) {
            ui.open_popup(TITLE);
        }
        ui.modal_popup(TITLE, || {
            ui.text(format!("sbc-emu {}", sbc_core::VERSION));
            ui.text("Emulator of a 6502 single-board computer");
            ui.text("Licence: GPL-3.0-only");
            if ui.button("Close") {
                ui.close_current_popup();
            }
        });
    }
}

/// What was chosen in the menu bar that is not a [`Control`].
#[derive(Debug, Default)]
struct MenuChoices {
    /// *View → Colours*.
    colours: Option<SchemeChoice>,
    /// *Run → Run after start* switched.
    run_after_start: Option<bool>,
    /// *Machine → New configuration...*.
    new_config: bool,
    /// *Machine → Save configuration as...*.
    save_as: bool,
    /// *Machine → Open recent*.
    recent: Option<PathBuf>,
}

/// `path` with the home directory written as `~`, for the menu.
fn home_path(path: &Path) -> String {
    match std::env::var_os("HOME").map(PathBuf::from) {
        Some(home) if !home.as_os_str().is_empty() && path.starts_with(&home) => {
            format!("~/{}", path.strip_prefix(&home).unwrap_or(path).display())
        }
        _ => path.display().to_string(),
    }
}

/// The toolbar; returns whether the IRQ button is held.
fn toolbar(ui: &Ui, session: &Session, controls: &mut Vec<Control>) -> bool {
    for (index, control) in Control::TOOLBAR.into_iter().enumerate() {
        if index > 0 {
            ui.same_line();
        }
        let enabled = control.is_enabled(session.is_running(), session.has_clock());
        let _disabled = ui.begin_disabled_with_cond(!enabled);
        if ui.button(control.label()) {
            controls.push(control);
        }
        if let Some(shortcut) = control.shortcut()
            && ui.is_item_hovered()
        {
            ui.tooltip_text(shortcut);
        }
    }
    ui.same_line();
    ui.button("IRQ");
    let irq = ui.is_item_active();
    if ui.is_item_hovered() {
        ui.tooltip_text("Active while held");
    }
    ui.same_line_with_spacing(0.0, panel::px(ui, 24.0));
    let _disabled = ui.begin_disabled_with_cond(!session.has_clock());
    let mut chosen = Speed::ALL
        .iter()
        .position(|speed| *speed == session.speed())
        .unwrap_or(0);
    ui.set_next_item_width(panel::px(ui, 150.0));
    if ui.combo_simple_string("Speed", &mut chosen, &Speed::ALL.map(Speed::label)) {
        controls.push(Control::Speed(Speed::ALL[chosen]));
    }
    if ui.is_item_hovered() {
        ui.tooltip_text(if session.has_clock() {
            "Real time, slower, or as fast as the computer can\n\
             Slower: Ctrl+PgDn or Ctrl and - of the keypad\n\
             Faster: Ctrl+PgUp or Ctrl and + of the keypad"
        } else {
            "Without CLOCK the machine always runs at maximum speed"
        });
    }
    irq
}

/// Where the fields of the status bar start, in characters: a field moves
/// only when the one before it is longer than its column, so that changing
/// values do not shift the rest.
const STATUS_COLUMNS: [f32; 5] = [0.0, 30.0, 56.0, 78.0, 98.0];

/// The status bar: state, PC, cycles, speed, halt of the CPU.
fn status_bar(ui: &Ui, status: &StatusLine) {
    // In the font of the values: the fields keep their columns.
    let _values = panel::values_font(ui);
    let char_width = ui.calc_text_size("0")[0];
    let left = ui.cursor_pos()[0];
    let fields = [
        Some(status.state.clone()),
        Some(format!("PC {}", status.pc)),
        Some(format!("Cycles {}", status.cycles)),
        status.speed.clone(),
        status.cpu.as_ref().map(|cpu| format!("CPU {cpu}")),
    ];
    let mut end = left;
    for (text, column) in fields.iter().zip(STATUS_COLUMNS) {
        let Some(text) = text else {
            continue;
        };
        if end > left {
            let x = (left + column * char_width).max(end + 2.0 * char_width);
            ui.same_line_with_pos(x);
        }
        ui.text(text);
        end = ui.item_rect_max()[0] - ui.window_pos()[0];
    }
}

/// The controls of the keys pressed in this frame. They work also while
/// typing (e.g. into the terminal): no shortcut types a character.
fn shortcuts(ui: &Ui) -> Vec<Control> {
    let io = ui.io();
    SHORTCUT_KEYS
        .iter()
        .filter(|(key, _)| ui.is_key_pressed(*key))
        .filter_map(|&(_, key)| control_for_key(key, io.key_shift(), io.key_ctrl()))
        .collect()
}

impl App for MainWindow {
    fn stop(&mut self, gl: &glow::Context) {
        // SAFETY: the platform calls `stop` with the main OpenGL context current.
        unsafe { self.peripherals.stop(gl) };
    }

    fn frame(&mut self, ui: &Ui, gl: &glow::Context) -> bool {
        // SAFETY: the platform calls `frame` with the main OpenGL context current.
        unsafe { self.draw(ui, Some(gl)) }
    }

    fn font_request(&mut self) -> Option<FontSettings> {
        let request = self.font_window.take_request();
        if request.is_some() {
            self.save_settings();
        }
        request
    }

    fn font_loaded(&mut self, loaded: FontsLoaded) {
        if let Err(message) = &loaded.values {
            eprintln!("warning: {message}; the built-in font is used");
        }
        if let Err(message) = &loaded.text {
            eprintln!("warning: {message}; the font of the values is used");
        }
        self.font_window.loaded(loaded);
        self.save_settings();
    }

    fn scheme(&mut self, system: &mut dyn FnMut() -> Scheme) -> Scheme {
        self.colours.scheme(system)
    }

    fn title(&self) -> Option<String> {
        Some(format!("sbc-emu - {}", self.config_name()))
    }
}

impl MainWindow {
    /// Runs the emulation for one frame and draws the window; returns
    /// false when the window must close. Without OpenGL (`gl` is `None`, in
    /// tests) the VGA window has no picture.
    ///
    /// # Safety
    ///
    /// With `gl`, the main OpenGL context must be current.
    unsafe fn draw(&mut self, ui: &Ui, gl: Option<&glow::Context>) -> bool {
        // Opening the window takes a while: the emulation starts its clock
        // only now, instead of catching up that time in the first frame.
        if std::mem::take(&mut self.first_frame) {
            self.clock.restart();
            let now = self.now();
            self.session.restart_timing(now);
        }
        // Keys first, so that a step starts in this frame.
        if !self.apply(gl, &shortcuts(ui)) {
            return false;
        }
        self.session.frame(&mut self.clock.for_frame());

        let mut controls = Vec::new();
        self.menu(ui, &mut controls);
        let irq = self.host(ui, &mut controls);
        self.session.set_irq_button(irq);
        let now = self.now();
        let panels = &mut self.panels;
        let session = &mut self.session;
        // The order matters when the default layout is applied: Dear ImGui
        // orders the tabs of a dock node by the first frame drawn in, and
        // shows the first window drawn (VGA, Messages), unless the window
        // with the keyboard focus is there; new windows take the focus, so
        // the last one drawn (Disassembly) is alone in its node.
        let (debugger, labels) = session.debugger_and_labels();
        panels.messages.draw(ui, debugger, labels);
        self.peripherals.draw_others(ui, session, now);
        panels.trace.draw(ui, session);
        panels.points.draw(ui, session);
        self.analyzer.draw(ui, session);
        self.generator.draw(ui, session);
        panels.registers.draw(ui, session);
        panels.stack.draw(ui, session);
        // SAFETY: guaranteed by the caller.
        unsafe { self.peripherals.draw_vga(ui, gl, session) };
        panels.memory.draw(ui, session);
        panels.source.draw(ui, session, now);
        let request = panels.disassembly.draw(ui, session, now);
        panels.follow_focus();
        if let Some(request) = request {
            // Chosen in the menu of a line of the disassembly: on its line.
            panels.last_code = CodePanel::Disassembly;
            controls.push(match request {
                Request::RunToCursor => Control::RunToCursor,
                Request::ToggleBreakpoint => Control::ToggleBreakpoint,
            });
        }
        self.load_dialog.draw(ui, &mut self.session);
        if let Some((action, path)) = self.setup_dialog.draw(ui) {
            let result = match action {
                SetupAction::Save => self.save_setup(&path),
                SetupAction::Open => self.open_setup(&path),
            };
            self.setup_dialog.done(result);
        }
        self.font_window.draw(ui);
        if self.config_window.draw(ui) {
            controls.push(Control::PowerCycle);
        }
        self.draw_machines(ui, &mut controls);
        self.draw_power_cycle_error(ui);
        self.about(ui);
        // Another machine: the window closes, its caller starts it.
        self.apply(gl, &controls) && self.switch.is_none()
    }
}

mod machines;

pub use machines::Switch;

#[cfg(test)]
mod checks;
#[cfg(test)]
mod machine_tests;
#[cfg(test)]
mod robot;
#[cfg(test)]
mod tests;

/// Runs the emulator in its window (`sbc-emu [<config-file>]`): the
/// configuration given, without one that of the last start, without that
/// the empty machine with *Open configuration...* opened. When the window
/// switches to another machine, that one is started next, as a new start.
pub fn run(options: &RunOptions) -> Outcome {
    let home = settings_home(|name| std::env::var_os(name));
    let settings_path = home.as_ref().map(|home| settings_file(home));
    let mut stderr = String::new();
    let mut startup = options.startup.clone();
    let given = !startup.config.as_os_str().is_empty();
    let mut choose = false;
    if !given {
        let recent = Recent::parse(&read_settings(settings_path.as_deref()));
        match recent.last().filter(|last| last.is_file()) {
            Some(last) => startup.config = last.to_path_buf(),
            None => match home.as_deref().map(empty_config) {
                Some(Ok(empty)) => {
                    startup.config = empty;
                    choose = true;
                }
                Some(Err(error)) => {
                    return Outcome::error(
                        EXIT_FAILURE,
                        format!("error: the empty machine cannot be written: {error}\n"),
                    );
                }
                None => {
                    return Outcome::error(
                        EXIT_FAILURE,
                        "error: missing configuration file\n".to_string(),
                    );
                }
            },
        }
    }
    let mut start = Start {
        layout: options.layout.clone(),
        geometry: None,
        open_config_window: false,
        choose,
    };
    let mut first = true;
    loop {
        let setup = match power_on(&startup, &DiskFiles, &HostSerialPorts) {
            Ok(setup) => setup,
            Err(error) if first && given => {
                return Outcome::error(EXIT_FAILURE, format!("{stderr}error: {error}\n"));
            }
            // The last machine, or one opened in the window: without its
            // serial devices if they cannot be opened; if it cannot be
            // built at all, the empty machine to choose another.
            Err(error) => match power_on(&startup, &DiskFiles, &OfflinePorts) {
                Ok(setup) => {
                    eprintln!("warning: {error}; the machine runs without it");
                    setup
                }
                Err(error) => {
                    eprintln!("warning: {error}");
                    match home.as_deref().map(empty_config) {
                        Some(Ok(empty)) if empty != startup.config => {
                            startup = StartupOptions {
                                config: empty,
                                loads: Vec::new(),
                                labels: Vec::new(),
                                debug_infos: Vec::new(),
                            };
                            start.choose = true;
                            continue;
                        }
                        _ => {
                            return Outcome::error(
                                EXIT_FAILURE,
                                format!("{stderr}error: {error}\n"),
                            );
                        }
                    }
                }
            },
        };
        first = false;
        match run_machine(
            setup,
            &startup,
            &start,
            options,
            settings_path.as_deref(),
            &mut stderr,
        ) {
            Ended::Closed(outcome) => return outcome,
            Ended::Switch(switch, geometry) => {
                // As a new start: what the command line gave was for the
                // first machine.
                startup = StartupOptions {
                    config: switch.config,
                    loads: Vec::new(),
                    labels: Vec::new(),
                    debug_infos: Vec::new(),
                };
                start = Start {
                    layout: None,
                    geometry,
                    open_config_window: switch.open_config_window,
                    choose: false,
                };
            }
        }
    }
}

/// The text of the settings file of the program (empty without one).
fn read_settings(path: Option<&Path>) -> String {
    path.and_then(|file| std::fs::read_to_string(file).ok())
        .unwrap_or_default()
}

/// How a machine is started by [`run`].
struct Start {
    /// The layout file of `--layout`; `None`: the one next to the
    /// configuration.
    layout: Option<PathBuf>,
    /// The place of the main window of the machine before, if its layout
    /// has none.
    geometry: Option<WindowGeometry>,
    /// Open the window *Configuration* (a new machine).
    open_config_window: bool,
    /// Open *Open configuration...* (the empty machine).
    choose: bool,
}

/// How the window of a machine ended.
enum Ended {
    /// Closed: the emulator ends with this outcome.
    Closed(Outcome),
    /// For another machine, the main window where it was.
    Switch(Switch, Option<WindowGeometry>),
}

/// Runs the window of the machine `setup` of `startup` until it closes.
fn run_machine(
    setup: sbc_core::config::MachineSetup,
    startup: &StartupOptions,
    start: &Start,
    options: &RunOptions,
    settings_path: Option<&Path>,
    stderr: &mut String,
) -> Ended {
    // Also in the messages panel.
    eprint!("{}", crate::cli::warnings_text(&setup.warnings));
    let config = &startup.config;
    let name = config.file_name().map_or_else(
        || config.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    );
    // The layout next to the configuration (or that of `--layout`); without
    // it, the one an earlier version kept in the settings directory.
    let layout_file = start.layout.clone().unwrap_or_else(|| layout_path(config));
    let layout_dir = layout_file
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default();
    let saved = match std::fs::read_to_string(&layout_file) {
        Ok(text) => LayoutFile::parse(&text),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => start
            .layout
            .is_none()
            .then(|| std::fs::canonicalize(config).ok())
            .flatten()
            .and_then(|config| {
                LayoutFile::from_old_files(&settings_home(|name| std::env::var_os(name))?, &config)
            })
            .unwrap_or_default(),
        Err(error) => {
            stderr.push_str(&format!(
                "warning: the window layout `{}` cannot be read: {error}\n",
                layout_file.display()
            ));
            LayoutFile::default()
        }
    };
    let settings_text = read_settings(settings_path);
    let font = FontSettings::parse(&settings_text);
    let colours = SchemeChoice::parse(&settings_text);
    let recent = Recent::parse(&settings_text);
    let settings = WindowSettings {
        title: format!("sbc-emu - {name}"),
        size: (1280, 800),
        geometry: saved.window.geometry.or(start.geometry),
        layout: saved.imgui.clone(),
        max_frames: options.max_frames,
        screenshot: options.screenshot.clone(),
        font: font.clone(),
    };
    let saved_layout = !saved.imgui.trim().is_empty();
    let mut window = MainWindow::new(
        Session::new(setup, Duration::ZERO),
        startup.clone(),
        Clock::real(),
        saved_layout,
    );
    window.restore(&saved, &layout_dir);
    window.font_window = FontWindow::new(font.clone());
    window.settings_path = settings_path.map(Path::to_path_buf);
    window.saved_font = font;
    window.colours = colours;
    window.saved_colours = colours;
    window.saved_recent = recent.clone();
    window.recent = recent;
    window.recent.opened(config);
    window.save_settings();
    window.layout_path = layout_file;
    window.after_start(start.open_config_window, start.choose);
    match platform::run(&settings, &mut window) {
        Ok(finished) => {
            // A minimised window keeps the place it had.
            let geometry = finished.geometry.or(saved.window.geometry);
            // Saved as another configuration, the layout goes with it.
            let layout_file = window.layout_path.clone();
            let layout_dir = layout_file
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_default();
            let file = window.layout_file(finished.layout, geometry, &saved, &layout_dir);
            if let Err(error) = std::fs::write(&layout_file, file.to_text(&window.config_name())) {
                stderr.push_str(&format!(
                    "warning: the window layout is not saved in `{}`: {error}\n",
                    layout_file.display()
                ));
            }
            if let Some(switch) = window.switch().cloned() {
                return Ended::Switch(switch, geometry);
            }
            let frames = finished.frames;
            let mut stdout = String::new();
            if options.max_frames.is_some() {
                let status = window.session.status();
                stdout = format!(
                    "Frames drawn: {frames}\nState: {}\nCycles: {}\n",
                    status.state, status.cycles
                );
            }
            Ended::Closed(Outcome {
                exit_code: EXIT_OK,
                stdout,
                stderr: std::mem::take(stderr),
            })
        }
        Err(error) => Ended::Closed(Outcome::error(
            EXIT_FAILURE,
            format!("{stderr}error: the window cannot be shown: {error}\n"),
        )),
    }
}
