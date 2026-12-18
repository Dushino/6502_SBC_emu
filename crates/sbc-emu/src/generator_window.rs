//! The pattern generator's window (specification, section 9.7; the
//! format: `docs/stimuli.md`): the stimuli file as a table, one row per
//! line, edited there; the file opened and saved; the generator started
//! and stopped, with the lines it is at and its mistakes. The table without
//! drawing is `stim_table`.

use std::path::{Path, PathBuf};

use dear_imgui_rs::{TableColumnFlags, TableFlags, Ui, WindowKey};
use sbc_core::config::{DiskFiles, FileSource};
use sbc_core::formats::stimuli::{AssignOp, StimCommand, StimValue, WaitFor};

use crate::panel::{self, Editing, Input};
use crate::session::Session;
use crate::stim_table::{
    DELAY_UNITS, Kind, PinDevice, Table, count_of, count_text, delay_fields, delay_of, value_of,
    value_text,
};

const ERROR_COLOR: [f32; 4] = [1.0, 0.4, 0.4, 1.0];
const RUNNING_COLOR: [f32; 4] = [0.3, 0.9, 0.45, 1.0];
const CURRENT_COLOR: [f32; 4] = [1.0, 0.9, 0.3, 1.0];
const DIM_COLOR: [f32; 4] = [0.6, 0.6, 0.65, 1.0];

/// Title of the window of a file name.
const PATH_TITLE: &str = "Stimuli file";
/// Title of the window asking to drop the changes.
const DISCARD_TITLE: &str = "Drop the changes?";

/// A field of a row edited as text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    /// The value of an assignment.
    Value,
    /// The amount of a delay.
    Amount,
    /// The count of a repeat.
    Count,
    /// The file of `$stimulate`.
    File,
    /// The comment.
    Comment,
    /// The whole line (of a line that cannot be read).
    Line,
}

/// A cell being edited.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Cell {
    row: usize,
    field: Field,
}

/// What the file name window is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PathKind {
    Open,
    SaveAs,
}

/// What waits for the answer to "drop the changes?".
#[derive(Debug, Clone, PartialEq, Eq)]
enum Pending {
    New,
    Open(PathBuf),
    Reload,
}

/// Something done to a row from its menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RowAction {
    InsertAbove,
    InsertBelow,
    Duplicate,
    MoveUp,
    MoveDown,
    Delete,
}

/// A new file: a comment and the device.
pub fn template(devices: &[PinDevice]) -> String {
    let mut text = "// Stimuli for sbc-emu, see docs/stimuli.md\n".to_string();
    if let Some(device) = devices.first() {
        text.push_str(&format!(
            "$device ${:04X}          // {}\n",
            device.range.start(),
            device.name
        ));
    }
    text
}

/// The window and what it keeps between frames.
pub struct GeneratorWindow {
    /// Whether the window is shown.
    pub open: bool,
    key: WindowKey,
    /// The file of the table.
    path: PathBuf,
    table: Table,
    editing: Option<Editing<Cell>>,
    /// The last message (an error, or what was saved).
    message: Option<(String, bool)>,
    /// The mistakes found at the last start.
    errors: Vec<String>,
    /// The text of the table when it was started.
    started: Option<String>,
    /// The file name window: what for and the name typed.
    path_window: Option<(PathKind, String)>,
    show_path_window: bool,
    /// What waits for "drop the changes?".
    pending: Option<Pending>,
    show_discard: bool,
    /// Where the tests put the window.
    #[cfg(test)]
    placement: Option<[[f32; 2]; 2]>,
}

impl GeneratorWindow {
    /// The window with a new file `new.stim` in directory `dir` (that of
    /// the configuration).
    pub fn new(dir: &Path) -> Self {
        Self {
            open: false,
            key: panel::key("generator", "Pattern generator"),
            path: dir.join("new.stim"),
            table: Table::default(),
            editing: None,
            message: None,
            errors: Vec::new(),
            started: None,
            path_window: None,
            show_path_window: false,
            pending: None,
            show_discard: false,
            #[cfg(test)]
            placement: None,
        }
    }

    /// Its identity in the layout.
    pub fn key(&self) -> &WindowKey {
        &self.key
    }

    /// The file of the table.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Shows the file `path` in the table (read from `files`); `started`:
    /// it is the file the generator runs (from `STIMULI`).
    pub fn open_file(
        &mut self,
        path: &Path,
        files: &dyn FileSource,
        started: bool,
    ) -> Result<(), String> {
        let bytes = files
            .read(path)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        let text =
            String::from_utf8(bytes).map_err(|_| format!("{}: not a text file", path.display()))?;
        self.table = Table::from_text(&text);
        self.path = path.to_path_buf();
        self.editing = None;
        self.errors.clear();
        self.started = started.then_some(text);
        Ok(())
    }

    /// After a power cycle or at the start: opens the window and shows the
    /// file the generator of the new machine runs (`STIMULI`), unless the
    /// table holds changes.
    pub fn follow(&mut self, session: &Session) {
        let Some(generator) = session.generator() else {
            return;
        };
        self.open = true;
        if self.table.changed() {
            return;
        }
        let path = generator.path().to_path_buf();
        if let Err(message) = self.open_file(&path, &DiskFiles, true) {
            self.message = Some((message, true));
        }
    }

    /// Draws the window, if open.
    pub fn draw(&mut self, ui: &Ui, session: &mut Session) {
        if !self.open {
            return;
        }
        let key = self.key.clone();
        let mut open = self.open;
        let window = panel::window(ui, &key, &mut open);
        #[cfg(test)]
        let window = match self.placement {
            Some([position, size]) => window
                .position(position, dear_imgui_rs::Condition::Always)
                .size(size, dear_imgui_rs::Condition::Always),
            None => window,
        };
        window.build(|| self.contents(ui, session));
        self.open = open;
    }

    fn contents(&mut self, ui: &Ui, session: &mut Session) {
        self.state(ui, session);
        self.file_buttons(ui, session);
        if let Some((message, error)) = &self.message {
            let color = if *error { ERROR_COLOR } else { DIM_COLOR };
            ui.text_colored(color, message);
        }
        for error in &self.errors {
            ui.text_colored(ERROR_COLOR, error);
        }
        self.rows(ui, session);
        self.path_window(ui, session);
        self.discard_window(ui, session);
    }

    /// The state of the generator, Start and Stop.
    fn state(&mut self, ui: &Ui, session: &mut Session) {
        let running = session
            .generator()
            .is_some_and(|generator| generator.is_running());
        let label = if running { "Restart" } else { "Start" };
        if ui.button(label) {
            self.start(session, &DiskFiles);
        }
        if ui.is_item_hovered() {
            ui.tooltip_text("Start the file of the table from its first line");
        }
        ui.same_line();
        {
            let _disabled = ui.begin_disabled_with_cond(!running);
            if ui.button("Stop") {
                session.stop_generator();
            }
        }
        ui.same_line();
        match session.generator() {
            Some(generator) if generator.is_running() => {
                ui.text_colored(RUNNING_COLOR, "Running");
                let bus = session.machine().bus();
                for process in generator.processes(bus) {
                    let line = process
                        .line
                        .map_or_else(String::new, |line| format!(", line {line}"));
                    ui.text_disabled(format!("  {}{line}: {}", process.file, process.doing));
                }
                if self.started.as_deref() != Some(self.table.to_text().as_str()) {
                    ui.text_disabled("  The table changed since the start: Restart to use it.");
                }
            }
            Some(_) => ui.text_disabled("Stopped (or the file ended)"),
            None => ui.text_disabled("Not started"),
        }
    }

    /// Binds the table to the machine and starts it.
    fn start(&mut self, session: &mut Session, files: &dyn FileSource) {
        let text = self.table.to_text();
        match session.start_generator(&self.path, &text, files) {
            Ok(()) => {
                self.errors.clear();
                self.message = None;
                self.started = Some(text);
            }
            Err(errors) => {
                self.errors = errors.iter().map(ToString::to_string).collect();
                self.message = Some(("Not started: correct the mistakes".to_string(), true));
            }
        }
    }

    /// The file name and New, Open, Reload, Save, Save as.
    fn file_buttons(&mut self, ui: &Ui, session: &Session) {
        let changed = if self.table.changed() {
            " (changed)"
        } else {
            ""
        };
        ui.text_disabled(format!("File {}{changed}", self.path.display()));
        if ui.button("New") {
            self.ask(Pending::New, session);
        }
        ui.same_line();
        if ui.button("Open...") {
            self.path_window = Some((PathKind::Open, self.path.display().to_string()));
            self.show_path_window = true;
        }
        ui.same_line();
        if ui.button("Reload") {
            self.ask(Pending::Reload, session);
        }
        ui.same_line();
        if ui.button("Save") {
            self.save(None);
        }
        ui.same_line();
        if ui.button("Save as...") {
            self.path_window = Some((PathKind::SaveAs, self.path.display().to_string()));
            self.show_path_window = true;
        }
    }

    /// Carries out `pending` at once, or asks first if the table holds
    /// changes.
    fn ask(&mut self, pending: Pending, session: &Session) {
        if self.table.changed() {
            self.pending = Some(pending);
            self.show_discard = true;
        } else {
            self.carry_out(pending, session);
        }
    }

    /// New, open or reload, dropping the table.
    fn carry_out(&mut self, pending: Pending, session: &Session) {
        let path = match pending {
            Pending::New => {
                self.table = Table::from_text(&template(&session.pin_devices()));
                self.path = self.path.with_file_name("new.stim");
                self.errors.clear();
                self.message = None;
                return;
            }
            Pending::Open(path) => path,
            Pending::Reload => self.path.clone(),
        };
        self.message = self
            .open_file(&path, &DiskFiles, false)
            .err()
            .map(|message| (message, true));
    }

    /// Saves the table to its file, or to `path` (which becomes its file).
    fn save(&mut self, path: Option<PathBuf>) {
        let path = path.unwrap_or_else(|| self.path.clone());
        match std::fs::write(&path, self.table.to_text()) {
            Ok(()) => {
                self.table.saved();
                self.message = Some((format!("Saved {}", path.display()), false));
                self.path = path;
            }
            Err(error) => {
                self.message = Some((format!("{}: {error}", path.display()), true));
            }
        }
    }

    /// The window of a file name, for Open and Save as.
    fn path_window(&mut self, ui: &Ui, session: &Session) {
        if std::mem::take(&mut self.show_path_window) {
            ui.open_popup(PATH_TITLE);
        }
        let Some((kind, text)) = &mut self.path_window else {
            return;
        };
        let kind = *kind;
        let mut chosen = None;
        let mut closed = false;
        ui.modal_popup(PATH_TITLE, || {
            ui.text(match kind {
                PathKind::Open => "Open the stimuli file:",
                PathKind::SaveAs => "Save the table as:",
            });
            ui.set_next_item_width(panel::px(ui, 460.0));
            let entered = ui
                .input_text("##stimuli path", text)
                .enter_returns_true(true)
                .build();
            if kind == PathKind::SaveAs && Path::new(text.trim()).exists() {
                ui.text_colored(CURRENT_COLOR, "The file exists: Save replaces it.");
            }
            let label = match kind {
                PathKind::Open => "Open",
                PathKind::SaveAs => "Save",
            };
            if ui.button(label) || entered {
                chosen = Some(PathBuf::from(text.trim()));
                ui.close_current_popup();
            }
            ui.same_line();
            if ui.button("Cancel") {
                closed = true;
                ui.close_current_popup();
            }
        });
        if let Some(path) = chosen {
            self.path_window = None;
            match kind {
                PathKind::Open => self.ask(Pending::Open(path), session),
                PathKind::SaveAs => self.save(Some(path)),
            }
        } else if closed {
            self.path_window = None;
        }
    }

    /// The window asking to drop the changes of the table.
    fn discard_window(&mut self, ui: &Ui, session: &Session) {
        if std::mem::take(&mut self.show_discard) {
            ui.open_popup(DISCARD_TITLE);
        }
        let mut answer = None;
        ui.modal_popup(DISCARD_TITLE, || {
            ui.text("The table has changes that are not saved.");
            if ui.button("Drop them") {
                answer = Some(true);
                ui.close_current_popup();
            }
            ui.same_line();
            if ui.button("Cancel") {
                answer = Some(false);
                ui.close_current_popup();
            }
        });
        match answer {
            Some(true) => {
                if let Some(pending) = self.pending.take() {
                    self.carry_out(pending, session);
                }
            }
            Some(false) => self.pending = None,
            None => {}
        }
    }

    /// The lines the generator is at in the first file, if the table is
    /// what runs.
    fn current_lines(&self, session: &Session) -> Vec<usize> {
        let Some(generator) = session.generator() else {
            return Vec::new();
        };
        if self.started.as_deref() != Some(self.table.to_text().as_str()) {
            return Vec::new();
        }
        generator
            .processes(session.machine().bus())
            .into_iter()
            .filter(|process| process.first)
            .filter_map(|process| process.line)
            .collect()
    }

    /// The table: number, command, its arguments, device, comment.
    fn rows(&mut self, ui: &Ui, session: &Session) {
        let devices = session.pin_devices();
        let row_devices = self.table.devices(&devices);
        let current = self.current_lines(session);
        let mut actions: Vec<(usize, RowAction)> = Vec::new();
        let mut changes: Vec<(usize, Option<StimCommand>)> = Vec::new();
        let [_, height] = ui.content_region_avail();
        let add_height = ui.frame_height_with_spacing();
        ui.child_window("##stimuli rows")
            .size([0.0, (height - add_height).max(ui.frame_height() * 3.0)])
            .build(|| {
                let flags = TableFlags::BORDERS | TableFlags::ROW_BG | TableFlags::RESIZABLE;
                let Some(_table) = ui.begin_table_with_flags("stimuli", 5, flags) else {
                    return;
                };
                ui.table_setup_column_fixed_width("#", TableColumnFlags::NONE, panel::px(ui, 44.0));
                ui.table_setup_column_fixed_width(
                    "Command",
                    TableColumnFlags::NONE,
                    panel::px(ui, 100.0),
                );
                ui.table_setup_column("Arguments", TableColumnFlags::NONE, None);
                ui.table_setup_column_fixed_width(
                    "Device",
                    TableColumnFlags::NONE,
                    panel::px(ui, 100.0),
                );
                ui.table_setup_column("Comment", TableColumnFlags::NONE, None);
                ui.table_headers_row();
                // The lines in the font of the values (their menus in that
                // of the texts).
                let _values = panel::values_font(ui);
                let rows = self.table.rows().to_vec();
                for (index, row) in rows.iter().enumerate() {
                    let line = index + 1;
                    let device = row_devices[index].and_then(|position| devices.get(position));
                    ui.table_next_row();

                    // The number, with the menu of the row.
                    ui.table_next_column();
                    let marker = if current.contains(&line) { ">" } else { " " };
                    let color = if current.contains(&line) {
                        CURRENT_COLOR
                    } else if row.error.is_some() {
                        ERROR_COLOR
                    } else {
                        DIM_COLOR
                    };
                    let _color = ui.push_style_color(dear_imgui_rs::StyleColor::Text, color);
                    ui.selectable(format!("{marker}{line}##row {index}"));
                    drop(_color);
                    if let Some(_menu) =
                        ui.begin_popup_context_item_with_label(Some(&format!("row menu {index}")))
                    {
                        let _text = panel::text_font(ui);
                        for (label, action) in [
                            ("Insert a line above", RowAction::InsertAbove),
                            ("Insert a line below", RowAction::InsertBelow),
                            ("Duplicate", RowAction::Duplicate),
                            ("Move up", RowAction::MoveUp),
                            ("Move down", RowAction::MoveDown),
                            ("Delete", RowAction::Delete),
                        ] {
                            if ui.menu_item(label) {
                                actions.push((index, action));
                            }
                        }
                    }

                    // The command.
                    ui.table_next_column();
                    let kind = Kind::of(row.line.command.as_ref());
                    if row.error.is_none() {
                        let mut chosen = Kind::ALL
                            .iter()
                            .position(|known| *known == kind)
                            .unwrap_or(0);
                        ui.set_next_item_width(-1.0);
                        let names = Kind::ALL.map(Kind::name);
                        if ui.combo_simple_string(format!("##kind {index}"), &mut chosen, &names)
                            && Kind::ALL[chosen] != kind
                        {
                            changes.push((index, Kind::ALL[chosen].new_command(device, &devices)));
                        }
                    }

                    // The arguments.
                    ui.table_next_column();
                    if let Some(error) = &row.error {
                        let cell = Cell {
                            row: index,
                            field: Field::Line,
                        };
                        let _color =
                            ui.push_style_color(dear_imgui_rs::StyleColor::Text, ERROR_COLOR);
                        if let Some(text) = self.text_cell(ui, cell, &row.line.text, -1.0)
                            && let Some(error) = self.table.set_text(index, &text)
                        {
                            self.message = Some((format!("line {line}: {error}"), true));
                        }
                        drop(_color);
                        if ui.is_item_hovered() {
                            ui.tooltip_text(error);
                        }
                    } else if let Some(command) = &row.line.command
                        && let Some(change) = self.arguments(ui, index, command, device, &devices)
                    {
                        changes.push((index, Some(change)));
                    }

                    // The device.
                    ui.table_next_column();
                    if matches!(kind, Kind::Assign | Kind::Wait) {
                        match device {
                            Some(device) => {
                                ui.text_disabled(crate::analyzer_window::short_device(&device.name))
                            }
                            None => ui.text_colored(ERROR_COLOR, "none"),
                        }
                        if ui.is_item_hovered() {
                            ui.tooltip_text(
                                device.map_or("No device: add a $device line above", |device| {
                                    device.name.as_str()
                                }),
                            );
                        }
                    }

                    // The comment.
                    ui.table_next_column();
                    if row.error.is_none() {
                        let cell = Cell {
                            row: index,
                            field: Field::Comment,
                        };
                        let comment = row.line.comment.clone().unwrap_or_default();
                        if let Some(text) = self.text_cell(ui, cell, &comment, -1.0) {
                            self.table.set_comment(index, &text);
                        }
                    }
                }
            });
        if ui.button("+ Line") {
            let rows = self.table.rows().len();
            self.table.insert(rows);
        }
        if ui.is_item_hovered() {
            ui.tooltip_text("Add a line at the end; right-click a line number for more");
        }
        for (index, command) in changes {
            self.table.set_command(index, command);
        }
        for (index, action) in actions {
            match action {
                RowAction::InsertAbove => self.table.insert(index),
                RowAction::InsertBelow => self.table.insert(index + 1),
                RowAction::Duplicate => self.table.duplicate(index),
                RowAction::MoveUp if index > 0 => self.table.swap_down(index - 1),
                RowAction::MoveDown => self.table.swap_down(index),
                RowAction::Delete => self.table.remove(index),
                RowAction::MoveUp => {}
            }
            self.editing = None;
        }
    }

    /// The fields of the arguments of `command` in row `index`; returns the
    /// changed command.
    fn arguments(
        &mut self,
        ui: &Ui,
        index: usize,
        command: &StimCommand,
        device: Option<&PinDevice>,
        devices: &[PinDevice],
    ) -> Option<StimCommand> {
        let cell = |field| Cell { row: index, field };
        let mut changed = None;
        match command {
            StimCommand::Assign { target, op, value } => {
                let mut targets = device.map(PinDevice::targets).unwrap_or_default();
                if !targets.contains(target) {
                    targets.insert(0, target.clone());
                }
                let mut chosen = targets
                    .iter()
                    .position(|known| known == target)
                    .unwrap_or(0);
                ui.set_next_item_width(panel::px(ui, 64.0));
                if ui.combo_simple_string(format!("##target {index}"), &mut chosen, &targets) {
                    let target = targets[chosen].clone();
                    // A pin takes 0 or 1: a port value becomes 0.
                    let port = device.is_some_and(|device| !device.pins.contains(&target.as_str()));
                    let value = match value {
                        StimValue::Number(number) if !port && *number > 1 => StimValue::Number(0),
                        other => other.clone(),
                    };
                    changed = Some(StimCommand::Assign {
                        target,
                        op: *op,
                        value,
                    });
                }
                ui.same_line();
                let mut operator = AssignOp::ALL
                    .iter()
                    .position(|known| known == op)
                    .unwrap_or(0);
                ui.set_next_item_width(panel::px(ui, 44.0));
                if ui.combo_simple_string(
                    format!("##op {index}"),
                    &mut operator,
                    &AssignOp::ALL.map(AssignOp::symbol),
                ) {
                    changed = Some(StimCommand::Assign {
                        target: target.clone(),
                        op: AssignOp::ALL[operator],
                        value: value.clone(),
                    });
                }
                ui.same_line();
                let port = device.is_some_and(|device| !device.pins.contains(&target.as_str()));
                let shown = value_text(value, port);
                if let Some(text) =
                    self.text_cell(ui, cell(Field::Value), &shown, panel::px(ui, 70.0))
                {
                    match value_of(target, &text) {
                        Ok(value) => {
                            changed = Some(StimCommand::Assign {
                                target: target.clone(),
                                op: *op,
                                value,
                            });
                        }
                        Err(error) => self.retry(cell(Field::Value), text, error),
                    }
                }
            }
            StimCommand::Wait { pin, until } => {
                let mut pins: Vec<String> = device
                    .map(|device| device.pins.iter().map(ToString::to_string).collect())
                    .unwrap_or_default();
                if !pins.contains(pin) {
                    pins.insert(0, pin.clone());
                }
                let mut chosen = pins.iter().position(|known| known == pin).unwrap_or(0);
                ui.set_next_item_width(panel::px(ui, 64.0));
                if ui.combo_simple_string(format!("##wait pin {index}"), &mut chosen, &pins) {
                    changed = Some(StimCommand::Wait {
                        pin: pins[chosen].clone(),
                        until: *until,
                    });
                }
                ui.same_line();
                let mut condition = WaitFor::ALL
                    .iter()
                    .position(|known| known == until)
                    .unwrap_or(0);
                ui.set_next_item_width(panel::px(ui, 80.0));
                if ui.combo_simple_string(
                    format!("##wait for {index}"),
                    &mut condition,
                    &WaitFor::ALL.map(WaitFor::name),
                ) {
                    changed = Some(StimCommand::Wait {
                        pin: pin.clone(),
                        until: WaitFor::ALL[condition],
                    });
                }
            }
            StimCommand::Device(address) => {
                let mut names: Vec<String> =
                    devices.iter().map(|device| device.name.clone()).collect();
                let found = devices
                    .iter()
                    .position(|device| device.range.contains(*address));
                let mut chosen = match found {
                    Some(position) => position,
                    None => {
                        names.insert(0, format!("${address:04X}: no device"));
                        0
                    }
                };
                ui.set_next_item_width(panel::px(ui, 220.0));
                if ui.combo_simple_string(format!("##device {index}"), &mut chosen, &names) {
                    let position = if found.is_some() {
                        chosen
                    } else {
                        chosen.wrapping_sub(1)
                    };
                    if let Some(device) = devices.get(position) {
                        changed = Some(StimCommand::Device(device.range.start()));
                    }
                }
            }
            StimCommand::Delay(delay) => {
                let (amount, unit) = delay_fields(*delay);
                if let Some(text) =
                    self.text_cell(ui, cell(Field::Amount), &amount, panel::px(ui, 70.0))
                {
                    match delay_of(&text, unit) {
                        Ok(delay) => changed = Some(StimCommand::Delay(delay)),
                        Err(error) => self.retry(cell(Field::Amount), text, error),
                    }
                }
                ui.same_line();
                let mut chosen = unit;
                ui.set_next_item_width(panel::px(ui, 70.0));
                if ui.combo_simple_string(format!("##unit {index}"), &mut chosen, &DELAY_UNITS) {
                    match delay_of(&amount, chosen) {
                        Ok(delay) => changed = Some(StimCommand::Delay(delay)),
                        // A fraction of a cycle: whole cycles.
                        Err(_) => {
                            let whole = amount.split('.').next().unwrap_or("0");
                            if let Ok(delay) = delay_of(whole, chosen) {
                                changed = Some(StimCommand::Delay(delay));
                            }
                        }
                    }
                }
            }
            StimCommand::Repeat(count) => {
                let shown = count_text(*count);
                if let Some(text) =
                    self.text_cell(ui, cell(Field::Count), &shown, panel::px(ui, 60.0))
                {
                    match count_of(&text) {
                        Ok(count) => changed = Some(StimCommand::Repeat(count)),
                        Err(error) => self.retry(cell(Field::Count), text, error),
                    }
                }
                if count.is_none() {
                    ui.same_line();
                    ui.text_disabled("for ever");
                }
            }
            StimCommand::Stimulate(file) => {
                if let Some(text) = self.text_cell(ui, cell(Field::File), file, -1.0) {
                    if text.trim().is_empty() {
                        self.retry(
                            cell(Field::File),
                            text,
                            "the file of `$stimulate`".to_string(),
                        );
                    } else {
                        changed = Some(StimCommand::Stimulate(text.trim().to_string()));
                    }
                }
            }
            StimCommand::EndRepeat | StimCommand::Break | StimCommand::Quit => {}
        }
        changed
    }

    /// A cell shown as text; a click edits it, Enter takes it (returned),
    /// Escape or a click elsewhere drops it.
    fn text_cell(&mut self, ui: &Ui, cell: Cell, shown: &str, width: f32) -> Option<String> {
        let id = format!("{}-{:?}", cell.row, cell.field);
        if let Some(editing) = self.editing.as_mut().filter(|editing| editing.cell == cell) {
            let width = if width < 0.0 {
                ui.content_region_avail()[0]
            } else {
                width
            };
            match panel::edit_text_field(ui, &id, editing, width) {
                Input::Done => {
                    let text = editing.text.clone();
                    self.editing = None;
                    return Some(text);
                }
                Input::Cancelled => self.editing = None,
                Input::Typing => {}
            }
            return None;
        }
        let size = [if width < 0.0 { 0.0 } else { width }, 0.0];
        if ui
            // `###`: the ID of the cell, not of its text.
            .selectable_config(format!("{shown}###{id}"))
            .size(size)
            .build()
        {
            self.editing = Some(Editing::new(cell, shown.to_string()));
        }
        if ui.is_item_hovered() && !shown.is_empty() {
            ui.tooltip_text("Click to change, Enter to take");
        }
        None
    }

    /// The text typed into `cell` is wrong: edit it again and say why.
    fn retry(&mut self, cell: Cell, text: String, error: String) {
        self.message = Some((format!("line {}: {error}", cell.row + 1), true));
        self.editing = Some(Editing::new(cell, text));
    }
}

#[cfg(test)]
mod tests;
