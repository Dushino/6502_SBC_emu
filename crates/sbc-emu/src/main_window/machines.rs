//! The machines of the main window (`docs/manual.md`, section 3.12; plan
//! step 45): *Machine → New configuration...*, *Open configuration...*,
//! *Open recent* and *Save configuration as...*. Opening another machine is
//! a switch: the window closes and its caller (`run`, or the test robot)
//! starts the new machine as a new start; a draft with changes in the
//! window *Configuration* is offered for saving first.

use std::path::{Path, PathBuf};

use dear_imgui_rs::Ui;
use sbc_core::config::{StartupOptions, power_on};
use sbc_core::serial::OfflinePorts;

use super::{Control, MainWindow, POPUP_TEXT_WIDTH};
use crate::config_window::DraftFiles;
use crate::layout::layout_path;
use crate::machine_dialog::{CONFIG_EXTENSION, MachineAction, MachineChoice, Start};
use crate::machine_files::{EMPTY_CONFIG, absolute, machines_dir, moved_config};
use crate::panel;

/// The title of the window telling why a configuration was not opened.
const NOT_OPENED: &str = "Configuration not opened";
/// The extensions offered by *Open configuration...*.
const EXTENSIONS: [&str; 1] = [CONFIG_EXTENSION];

/// Another machine to start the window with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Switch {
    /// Its configuration file.
    pub config: PathBuf,
    /// Open the window *Configuration* (a new machine).
    pub open_config_window: bool,
}

/// Builds the machine of `config` (with `text` in place of the file, if
/// given) without its serial devices, to see that it can be started.
fn check_machine(config: &Path, text: Option<&str>) -> Result<(), String> {
    let startup = StartupOptions {
        config: config.to_path_buf(),
        loads: Vec::new(),
        labels: Vec::new(),
        debug_infos: Vec::new(),
    };
    let result = match text {
        Some(text) => power_on(&startup, &DraftFiles { config, text }, &OfflinePorts),
        None => power_on(&startup, &sbc_core::config::DiskFiles, &OfflinePorts),
    };
    result.map(|_| ()).map_err(|error| error.to_string())
}

impl MainWindow {
    /// The machine to switch to: the window has closed for it.
    pub fn switch(&self) -> Option<&Switch> {
        self.switch.as_ref()
    }

    /// What is done once the window of a machine is built: the window
    /// *Configuration* opened (a new machine), or the chooser of a
    /// configuration (the empty machine of a start without one).
    pub fn after_start(&mut self, open_config_window: bool, choose: bool) {
        if open_config_window {
            self.config_window.open();
        }
        if choose {
            self.open_configuration();
        }
    }

    /// The directory of the configuration.
    fn config_dir(&self) -> PathBuf {
        absolute(&self.startup.config)
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default()
    }

    /// Opens the chooser of *Open configuration...*.
    pub(super) fn open_configuration(&mut self) {
        let dir = self.config_dir();
        let config = absolute(&self.startup.config);
        self.open_chooser
            .open("Open configuration", &dir, &config, &EXTENSIONS);
    }

    /// Opens the dialog of *New configuration...* or *Save configuration
    /// as...*.
    pub(super) fn open_machine_dialog(&mut self, action: MachineAction) {
        let name = match action {
            MachineAction::New => "new.cfg".to_string(),
            MachineAction::SaveAs => {
                let stem = self
                    .startup
                    .config
                    .file_stem()
                    .map_or_else(|| "machine".into(), |stem| stem.to_string_lossy());
                format!("{stem}-copy.cfg")
            }
        };
        let machines = machines_dir(&self.startup.config);
        let dir = self.config_dir();
        self.machine_dialog.open(action, &dir, &name, &machines);
    }

    /// Shows why a machine could not be opened.
    fn not_opened(&mut self, message: String) {
        self.machine_error = Some(message);
        self.show_machine_error = true;
    }

    /// Opens the machine of `config`, if it can be built.
    pub(super) fn open_machine(&mut self, config: &Path) {
        match check_machine(config, None) {
            Ok(()) => self.request_switch(Switch {
                config: config.to_path_buf(),
                open_config_window: false,
            }),
            Err(message) => self.not_opened(message),
        }
    }

    /// Switches to another machine, once a draft with changes is saved or
    /// dropped.
    fn request_switch(&mut self, switch: Switch) {
        if self.config_window.changed() {
            self.config_window.ask_to_save();
            self.pending_switch = Some(switch);
        } else {
            self.switch = Some(switch);
        }
    }

    /// A switch waiting for the question about the draft: it goes on when
    /// the draft was saved or dropped, and is given up when the question
    /// was cancelled.
    fn follow_pending_switch(&mut self) {
        if self.pending_switch.is_none() {
            return;
        }
        if !self.config_window.changed() {
            self.switch = self.pending_switch.take();
        } else if !self.config_window.is_asking() {
            self.pending_switch = None;
        }
    }

    /// Carries out *New configuration* or *Save configuration as*; returns
    /// whether the machine is to be power cycled (a draft with changes
    /// saved under the new name).
    fn machine_chosen(&mut self, choice: &MachineChoice) -> Result<bool, String> {
        let path = absolute(&choice.path);
        match (&choice.action, &choice.start) {
            (MachineAction::New, start) => {
                let text = match start {
                    Start::Empty => EMPTY_CONFIG.to_string(),
                    Start::Copy(copy) => {
                        let copy = absolute(copy);
                        let text = std::fs::read_to_string(&copy).map_err(|error| {
                            format!("`{}` cannot be read: {error}", copy.display())
                        })?;
                        moved_config(&text, &copy, &path)
                    }
                };
                check_machine(&path, Some(&text))?;
                write(&path, &text)?;
                self.request_switch(Switch {
                    config: path,
                    open_config_window: true,
                });
                Ok(false)
            }
            (MachineAction::SaveAs, _) => {
                let old = absolute(&self.startup.config);
                let changed = self.config_window.changed();
                if let Some(problem) = self.config_window.problem().filter(|_| changed) {
                    return Err(format!(
                        "The draft of the configuration has an error: {}",
                        problem.text
                    ));
                }
                let text = if changed {
                    self.config_window.text()
                } else {
                    std::fs::read_to_string(&old)
                        .map_err(|error| format!("`{}` cannot be read: {error}", old.display()))?
                };
                write(&path, &moved_config(&text, &old, &path))?;
                // The machine goes on with the new file and its layout.
                self.startup = StartupOptions {
                    config: path.clone(),
                    loads: self.startup.loads.clone(),
                    labels: self.startup.labels.clone(),
                    debug_infos: self.startup.debug_infos.clone(),
                };
                self.layout_path = layout_path(&path);
                self.config_window.set_startup(self.startup.clone());
                self.recent.opened(&path);
                self.save_settings();
                Ok(changed)
            }
        }
    }

    /// The dialogs of the machines and the switch waiting for the draft.
    pub(super) fn draw_machines(&mut self, ui: &Ui, controls: &mut Vec<Control>) {
        if let Some(path) = self.open_chooser.draw(ui) {
            self.open_machine(&path);
        }
        if let Some(choice) = self.machine_dialog.draw(ui) {
            let result = self.machine_chosen(&choice);
            if let Ok(true) = result {
                controls.push(Control::PowerCycle);
            }
            self.machine_dialog.done(result.map(|_| ()));
        }
        self.follow_pending_switch();
        self.draw_machine_error(ui);
    }

    /// The window telling why a machine was not opened.
    fn draw_machine_error(&mut self, ui: &Ui) {
        if std::mem::take(&mut self.show_machine_error) {
            ui.open_popup(NOT_OPENED);
        }
        let Some(message) = &self.machine_error else {
            return;
        };
        let mut close = false;
        ui.modal_popup(NOT_OPENED, || {
            let _wrap = ui.push_text_wrap_pos(ui.cursor_pos()[0] + panel::px(ui, POPUP_TEXT_WIDTH));
            ui.text(message);
            ui.spacing();
            ui.text("The machine runs on as before.");
            ui.spacing();
            if ui.button("Close") {
                ui.close_current_popup();
                close = true;
            }
        });
        if close {
            self.machine_error = None;
        }
    }
}

/// Writes `text` into the file `path`.
fn write(path: &Path, text: &str) -> Result<(), String> {
    std::fs::write(path, text)
        .map_err(|error| format!("`{}` cannot be written: {error}", path.display()))
}
