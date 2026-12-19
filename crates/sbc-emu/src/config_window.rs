//! The window *Machine → Configuration...* (`docs/manual.md`, section 3.12;
//! plan step 43): a draft of the configuration file of the machine (its
//! memory map, system items and files, keypads and displays), checked after
//! every change as a power cycle would build it, without opening serial
//! devices. *Save and power cycle* writes the file, its comments and order
//! kept (`sbc_core::config::document`), and asks the main window for the
//! power cycle.

use std::io;
use std::path::{Path, PathBuf};

use dear_imgui_rs::{Condition, MouseButton, TableColumnFlags, TableFlags, Ui, WindowFlags};
use sbc_core::address::AddressRange;
use sbc_core::config::document::{ConfigDocument, Entry, ItemId, ItemKind, item_count, item_text};
use sbc_core::config::{
    DiskFiles, FileSource, MapItem, Origin, ParsedItem, StartupOptions, parse_item, power_on,
};
use sbc_core::cpu::CpuKind;
use sbc_core::devices::riot6530::InterruptLine;
use sbc_core::display7::Display7;
use sbc_core::keypad::Keypad;
use sbc_core::serial::{OfflinePorts, USUAL_PORT_RATES};

use crate::config_form::{
    FileForm, FileKind, MASKS, MapForm, MapType, RiotPartChoice, free_range, relative_path,
};
use crate::device_fields::{DeviceChoice, Preview, display_fields, keypad_fields};
use crate::device_form::{DisplayForm, KeypadForm};
use crate::file_browser;
use crate::file_chooser::FileChooser;
use crate::panel;
use crate::theme::palette;

/// Size when it opens.
const SIZE: [f32; 2] = [860.0, 640.0];
/// The title of the question when the window is closed with changes.
const ASK_CLOSE: &str = "Unsaved configuration";
/// A new keypad and a new display, to be changed.
const NEW_KEYPAD: [&str; 2] = [
    "KEYPAD 4x4 ROWS $8000 PB0-PB3 LOW COLUMNS $8000 PB4-PB7 LOW \\",
    "       KEYS \"1 2 3 A\" \"4 5 6 B\" \"7 8 9 C\" \"E 0 F D\"",
];
const NEW_DISPLAY: &str = "DISPLAY7 4 SEGMENTS $8000 PA0-PA7 LOW DIGITS $8000 PB0-PB3 LOW";

/// The colours of the bar of the memory map, by what is at the addresses
/// (the same in both colour schemes).
const RAM_COLOR: [f32; 4] = [0.30, 0.65, 0.35, 1.0];
const ROM_COLOR: [f32; 4] = [0.30, 0.50, 0.85, 1.0];
const IO_COLOR: [f32; 4] = [0.90, 0.55, 0.20, 1.0];
const VGA_COLOR: [f32; 4] = [0.65, 0.40, 0.85, 1.0];
const BANK_COLOR: [f32; 4] = [0.85, 0.75, 0.25, 1.0];
const MIRROR_COLOR: [f32; 4] = [0.55, 0.55, 0.58, 1.0];

/// The files of the machine with the draft in place of the configuration
/// file.
pub struct DraftFiles<'a> {
    /// The configuration file.
    pub config: &'a Path,
    /// The text read in its place.
    pub text: &'a str,
}

impl FileSource for DraftFiles<'_> {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        if path == self.config {
            Ok(self.text.as_bytes().to_vec())
        } else {
            DiskFiles.read(path)
        }
    }
}

/// What is wrong with the draft: the message and the item it is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// The item of the line of the error, if it is about one.
    pub item: Option<ItemId>,
    /// The error for people, with the line of the draft.
    pub text: String,
}

/// Which field a chosen file goes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FileTarget {
    /// The file of the address item selected.
    Map,
    /// The file item selected.
    File,
    /// A new file item.
    NewFile(FileKind),
}

/// The bar of the memory map: where an item is drawn and in what colour;
/// `overlay` items take the lower half (they lie over others).
fn bar_segments(item: &MapItem) -> Vec<(AddressRange, [f32; 4], bool)> {
    use sbc_core::config::RiotPart;
    let range = item.range();
    match item {
        MapItem::Ram { .. } => vec![(range, RAM_COLOR, false)],
        MapItem::RamBank { .. } => vec![(range, BANK_COLOR, true)],
        MapItem::Rom { .. } => vec![(range, ROM_COLOR, false)],
        MapItem::Device { .. } => vec![(range, IO_COLOR, false)],
        MapItem::Vga { .. } => vec![(range, VGA_COLOR, true)],
        MapItem::BankSwitch { window, .. } => {
            vec![(range, IO_COLOR, false), (*window, BANK_COLOR, true)]
        }
        MapItem::Riot6530 { part, .. } => {
            let color = match part {
                RiotPart::Rom { .. } => ROM_COLOR,
                RiotPart::Ram => RAM_COLOR,
                RiotPart::Io { .. } => IO_COLOR,
            };
            vec![(range, color, false)]
        }
        MapItem::Mirror { .. } => vec![(range, MIRROR_COLOR, false)],
    }
}

/// An address item of the draft, for the table.
struct MapRow {
    entry: Entry,
    /// The item read; `None` if it cannot be read now.
    item: Option<MapItem>,
}

/// The window and its draft.
pub struct ConfigWindow {
    open: bool,
    appearing: bool,
    /// The configuration file and the command line (for the check).
    startup: StartupOptions,
    /// The text the draft was made from (the file as read or saved).
    base: String,
    /// Why the file could not be read.
    read_error: Option<String>,
    document: ConfigDocument,
    /// The text last checked and what was wrong with it.
    checked: Option<String>,
    problem: Option<Problem>,
    /// The address item selected and its form (`None`: its text, as it
    /// cannot be read).
    map_selected: Option<ItemId>,
    map_form: Option<MapForm>,
    map_text: String,
    /// The file item selected and its form.
    file_selected: Option<ItemId>,
    file_form: Option<FileForm>,
    /// The keypad or display selected and its text.
    device_selected: Option<ItemId>,
    device_text: String,
    /// The form of the keypad or display selected (`None`: it cannot be
    /// read), and whether it is edited as text.
    device_form: Option<DeviceForm>,
    device_as_text: bool,
    /// The devices with pins, the keypads and the displays of the draft as
    /// last built (for the forms and their previews).
    devices: Vec<DeviceChoice>,
    built_keypads: Vec<Keypad>,
    built_displays: Vec<Display7>,
    /// The text of the `CLOCK` field.
    clock_text: String,
    chooser: FileChooser,
    choosing: Option<FileTarget>,
    /// The serial devices connected when the window opened.
    serial_devices: Vec<String>,
    /// The question on closing with changes is to be opened.
    ask_close: bool,
    /// The question is shown.
    asking: bool,
    /// The file was changed by another program: the next *Save* writes
    /// over it.
    replace: bool,
    /// The result of the last *Save*.
    message: Option<String>,
}

impl ConfigWindow {
    /// The closed window of the configuration of `startup`.
    pub fn new(startup: StartupOptions) -> Self {
        Self {
            open: false,
            appearing: false,
            startup,
            base: String::new(),
            read_error: None,
            document: ConfigDocument::new(""),
            checked: None,
            problem: None,
            map_selected: None,
            map_form: None,
            map_text: String::new(),
            file_selected: None,
            file_form: None,
            device_selected: None,
            device_text: String::new(),
            device_form: None,
            device_as_text: false,
            devices: Vec::new(),
            built_keypads: Vec::new(),
            built_displays: Vec::new(),
            clock_text: String::new(),
            chooser: FileChooser::new(),
            choosing: None,
            serial_devices: Vec::new(),
            ask_close: false,
            asking: false,
            replace: false,
            message: None,
        }
    }

    /// Opens the window: the file is read again unless the draft has
    /// changes.
    pub fn open(&mut self) {
        if !self.open && !self.changed() {
            self.reload();
        }
        self.serial_devices = sbc_host::serial::connected_devices()
            .into_iter()
            .map(|device| device.display().to_string())
            .collect();
        self.open = true;
        self.appearing = true;
    }

    /// Whether it is shown.
    #[cfg(test)]
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// The draft differs from the file.
    pub fn changed(&self) -> bool {
        self.read_error.is_none() && self.document.text() != self.base
    }

    /// What is wrong with the draft, as last checked.
    pub fn problem(&self) -> Option<&Problem> {
        self.problem.as_ref()
    }

    /// The text of the draft.
    pub fn text(&self) -> String {
        self.document.text()
    }

    /// Asks whether to save the changes of the draft (before another
    /// machine is opened); see [`ConfigWindow::is_asking`].
    pub fn ask_to_save(&mut self) {
        self.open = true;
        self.ask_close = true;
    }

    /// The question whether to save the changes is shown (or about to be).
    pub fn is_asking(&self) -> bool {
        self.ask_close || self.asking
    }

    /// The configuration is now that of `startup` (saved under another
    /// name): the window reads it.
    pub fn set_startup(&mut self, startup: StartupOptions) {
        self.startup = startup;
        self.reload();
    }

    /// The directory of the configuration file.
    fn dir(&self) -> PathBuf {
        self.startup
            .config
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default()
    }

    /// Reads the file again; the draft is dropped.
    fn reload(&mut self) {
        match std::fs::read_to_string(&self.startup.config) {
            Ok(text) => {
                self.read_error = None;
                self.start_from(text);
            }
            Err(error) => {
                self.read_error = Some(format!(
                    "`{}` cannot be read: {error}",
                    self.startup.config.display()
                ));
                self.start_from(String::new());
            }
        }
        self.replace = false;
    }

    /// Starts a draft from `text` (the file).
    fn start_from(&mut self, text: String) {
        self.document = ConfigDocument::new(&text);
        self.base = text;
        self.checked = None;
        self.problem = None;
        self.select_map(None);
        self.select_file(None);
        self.select_device(None);
        self.clock_text = self
            .first(ItemKind::Clock)
            .map(|entry| keyword_rest(&entry.text))
            .unwrap_or_default();
    }

    /// The first item of `kind`.
    fn first(&self, kind: ItemKind) -> Option<Entry> {
        self.document
            .entries()
            .into_iter()
            .find(|entry| entry.kind == kind)
    }

    /// Checks the draft as a power cycle would build the machine (without
    /// its serial devices), if it changed since the last check.
    fn check(&mut self) {
        let text = self.document.text();
        if self.checked.as_deref() == Some(text.as_str()) {
            return;
        }
        let files = DraftFiles {
            config: &self.startup.config,
            text: &text,
        };
        self.problem = match power_on(&self.startup, &files, &OfflinePorts) {
            Ok(setup) => {
                self.devices = setup
                    .machine
                    .bus()
                    .devices()
                    .filter(|entry| !entry.device.pin_names().is_empty())
                    .map(|entry| DeviceChoice {
                        name: entry.device.name().to_string(),
                        range: entry.range,
                        pins: entry.device.pin_names(),
                    })
                    .collect();
                self.built_keypads = setup.machine.keypads().to_vec();
                self.built_displays = setup.machine.displays().to_vec();
                None
            }
            Err(error) => Some(match error.origin {
                Origin::Config {
                    line: Some(line), ..
                } => Problem {
                    item: self.document.item_at_line(line),
                    text: format!("Line {line}: {}", error.message),
                },
                Origin::Config { line: None, .. } => Problem {
                    item: None,
                    text: error.message,
                },
                Origin::CommandLine { argument } => Problem {
                    item: None,
                    text: format!("Command line `{argument}`: {}", error.message),
                },
            }),
        };
        self.checked = Some(text);
    }

    /// The error of the item `id`: its own, or that of the check.
    fn item_error(&self, id: ItemId) -> Option<String> {
        let entry = self.document.entry(id)?;
        if let Err(error) = parse_item(&entry.text, &self.startup.config) {
            return Some(error);
        }
        self.problem
            .as_ref()
            .filter(|problem| problem.item == Some(id))
            .map(|problem| problem.text.clone())
    }

    /// Writes the draft into the file; returns whether it was written.
    /// A file changed by another program since it was read is written over
    /// only at the second press.
    fn save(&mut self) -> bool {
        let path = self.startup.config.clone();
        let on_disk = std::fs::read_to_string(&path).ok();
        if on_disk.as_deref().is_some_and(|text| text != self.base) && !self.replace {
            self.replace = true;
            return false;
        }
        let text = self.document.text();
        if let Err(error) = std::fs::write(&path, &text) {
            self.message = Some(format!("`{}` cannot be written: {error}", path.display()));
            return false;
        }
        let selected = [self.map_selected, self.file_selected, self.device_selected].map(|id| {
            id.and_then(|id| self.document.entry(id))
                .map(|entry| entry.text)
        });
        self.start_from(text);
        self.replace = false;
        self.message = Some("Saved; the machine was power cycled.".to_string());
        // In front of the windows of new devices, which appear after the
        // power cycle.
        self.appearing = true;
        // The same items stay selected.
        let find = |text: &Option<String>| {
            let text = text.as_ref()?;
            self.document
                .entries()
                .into_iter()
                .find(|entry| &entry.text == text)
                .map(|entry| entry.id)
        };
        let [map, file, device] = selected.each_ref().map(find);
        self.select_map(map);
        self.select_file(file);
        self.select_device(device);
        true
    }

    /// Selects the address item `id` and fills its form.
    fn select_map(&mut self, id: Option<ItemId>) {
        self.map_selected = id;
        self.map_form = None;
        self.map_text.clear();
        if let Some(entry) = id.and_then(|id| self.document.entry(id)) {
            match parse_item(&entry.text, &self.startup.config) {
                Ok(ParsedItem::Map(item)) => {
                    self.map_form = Some(MapForm::of(&item, &entry.comment));
                }
                _ => self.map_text.clone_from(&entry.text),
            }
        }
    }

    /// Selects the file item `id` and fills its form.
    fn select_file(&mut self, id: Option<ItemId>) {
        self.file_selected = id;
        self.file_form = id.and_then(|id| self.document.entry(id)).and_then(|entry| {
            let (kind, file, bank) = match parse_item(&entry.text, &self.startup.config) {
                Ok(ParsedItem::Labels(file)) => (FileKind::Labels, file, None),
                Ok(ParsedItem::DebugInfo(file)) => (FileKind::DebugInfo, file, None),
                Ok(ParsedItem::Load(load)) => (FileKind::Load, load.file, load.bank),
                Ok(ParsedItem::Stimuli(file)) => (FileKind::Stimuli, file, None),
                _ => return None,
            };
            Some(FileForm {
                kind,
                file: file.written,
                bank: bank.map_or_else(String::new, |bank| bank.to_string()),
                comment: entry.comment,
            })
        });
    }

    /// Selects the keypad or display `id`: its form, or its text if the
    /// form cannot read it.
    fn select_device(&mut self, id: Option<ItemId>) {
        self.device_selected = id;
        let entry = id.and_then(|id| self.document.entry(id));
        self.device_text = entry
            .as_ref()
            .map_or_else(String::new, |entry| entry.lines.join("\n"));
        self.device_form =
            entry.and_then(
                |entry| match parse_item(&entry.text, &self.startup.config) {
                    Ok(ParsedItem::Keypad(keypad)) => {
                        Some(DeviceForm::Keypad(KeypadForm::of(&keypad, &entry.comment)))
                    }
                    Ok(ParsedItem::Display7(display)) => Some(DeviceForm::Display(
                        DisplayForm::of(&display, &entry.comment),
                    )),
                    _ => None,
                },
            );
        self.device_as_text = self.device_form.is_none();
    }

    /// Draws the window while it is open; returns true when the draft was
    /// saved and the machine is to be power cycled.
    pub fn draw(&mut self, ui: &Ui) -> bool {
        if !self.open {
            return false;
        }
        self.check();
        let appearing = std::mem::take(&mut self.appearing);
        let viewport = ui.main_viewport();
        let ([left, top], [width, height]) = (viewport.work_pos(), viewport.work_size());
        let size = SIZE.map(|size| panel::px(ui, size));
        let size = [size[0].min(width), size[1].min(height)];
        let position = [
            left + ((width - size[0]) / 2.0).max(0.0),
            top + ((height - size[1]) / 2.0).max(0.0),
        ];
        let name = self
            .startup
            .config
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        let title = format!("Configuration - {name}###configuration");
        let mut open = true;
        let mut saved = false;
        ui.window(&title)
            .opened(&mut open)
            .size(size, Condition::Appearing)
            .position(position, Condition::Appearing)
            .size_constraints(
                [panel::px(ui, 520.0), panel::px(ui, 360.0)],
                [f32::MAX, f32::MAX],
            )
            .focused(appearing)
            .flags(WindowFlags::NO_DOCKING | WindowFlags::NO_COLLAPSE)
            .build(|| saved = self.contents(ui));
        if !open {
            self.close();
        }
        saved |= self.ask_close(ui);
        if let Some(path) = self.chooser.draw(ui) {
            self.file_chosen(&path);
        }
        saved
    }

    /// Closes the window, or asks first if the draft has changes.
    fn close(&mut self) {
        if self.changed() {
            self.ask_close = true;
        } else {
            self.open = false;
        }
    }

    /// The question on closing with changes; returns true if the draft was
    /// saved.
    fn ask_close(&mut self, ui: &Ui) -> bool {
        if std::mem::take(&mut self.ask_close) {
            ui.open_popup(ASK_CLOSE);
            self.asking = true;
        }
        let mut saved = false;
        let mut answered = false;
        ui.modal_popup(ASK_CLOSE, || {
            ui.text("The configuration has changes that are not saved.");
            ui.spacing();
            let can_save = self.problem.is_none();
            {
                let _disabled = ui.begin_disabled_with_cond(!can_save);
                if ui.button("Save and power cycle##close") && self.save() {
                    saved = true;
                    self.open = false;
                    answered = true;
                    ui.close_current_popup();
                }
            }
            ui.same_line();
            if ui.button("Discard") {
                self.reload();
                self.open = false;
                answered = true;
                ui.close_current_popup();
            }
            ui.same_line();
            if ui.button("Cancel") {
                answered = true;
                ui.close_current_popup();
            }
            if self.replace {
                ui.text_colored(
                    palette().error,
                    "The file was changed by another program: Save again to replace it.",
                );
            }
        });
        if answered {
            self.asking = false;
        }
        saved
    }

    /// A file was chosen in the file chooser.
    fn file_chosen(&mut self, path: &Path) {
        // The file browser gives absolute paths; the configuration may have
        // been given by a relative one.
        let dir = file_browser::absolute(&self.dir());
        let written = relative_path(&dir, path).display().to_string();
        match self.choosing.take() {
            Some(FileTarget::Map) => {
                if let Some(form) = &mut self.map_form {
                    form.file = written;
                    self.map_form_changed();
                }
            }
            Some(FileTarget::File) => {
                if let Some(form) = &mut self.file_form {
                    form.file = written;
                    self.file_form_changed();
                }
            }
            Some(FileTarget::NewFile(kind)) => {
                let form = FileForm {
                    kind,
                    file: written,
                    bank: String::new(),
                    comment: String::new(),
                };
                let id = self.document.add_item(&form.text(), "");
                self.select_file(Some(id));
            }
            None => {}
        }
    }

    /// Opens the file chooser for `target`, at the file `file` written in
    /// the configuration.
    fn choose_file(
        &mut self,
        target: FileTarget,
        title: &str,
        file: &str,
        extensions: &'static [&'static str],
    ) {
        let dir = self.dir();
        let file = if file.trim().is_empty() {
            PathBuf::new()
        } else {
            dir.join(file.trim())
        };
        self.chooser.open(title, &dir, &file, extensions);
        self.choosing = Some(target);
    }

    /// The contents of the window; returns true if the draft was saved.
    fn contents(&mut self, ui: &Ui) -> bool {
        if let Some(error) = &self.read_error {
            ui.text_colored(palette().error, error);
            if ui.button("Read again") {
                self.reload();
            }
            return false;
        }
        let bottom = 2.0 * ui.frame_height_with_spacing() + ui.text_line_height_with_spacing();
        let [_, height] = ui.content_region_avail();
        if let Some(_tabs) = ui.tab_bar("##configuration tabs") {
            if let Some(_tab) = ui.tab_item("Memory map") {
                ui.child_window("##memory map")
                    .size([
                        0.0,
                        (height - bottom - ui.frame_height_with_spacing()).max(100.0),
                    ])
                    .build(|| self.map_tab(ui));
            }
            if let Some(_tab) = ui.tab_item("System and files") {
                ui.child_window("##system")
                    .size([
                        0.0,
                        (height - bottom - ui.frame_height_with_spacing()).max(100.0),
                    ])
                    .build(|| self.system_tab(ui));
            }
            if let Some(_tab) = ui.tab_item("Keypads and displays") {
                ui.child_window("##devices")
                    .size([
                        0.0,
                        (height - bottom - ui.frame_height_with_spacing()).max(100.0),
                    ])
                    .build(|| self.devices_tab(ui));
            }
        }
        self.check();
        ui.separator();
        let changed = self.changed();
        if self.replace {
            ui.text_colored(
                palette().error,
                "The file was changed by another program: Save again to replace it, or Revert.",
            );
        } else if let Some(problem) = &self.problem {
            ui.text_colored(palette().error, &problem.text);
        } else if changed {
            ui.text_colored(palette().notice, "Changed; not saved yet.");
        } else if let Some(message) = &self.message {
            ui.text_disabled(message);
        } else {
            ui.text_disabled("As in the file.");
        }
        let mut saved = false;
        {
            let _disabled = ui.begin_disabled_with_cond(!changed || self.problem.is_some());
            if ui.button("Save and power cycle") {
                saved = self.save();
            }
        }
        ui.same_line();
        {
            let _disabled = ui.begin_disabled_with_cond(!changed);
            if ui.button("Revert") {
                self.reload();
                self.message = None;
            }
        }
        ui.same_line();
        if ui.button("Close") {
            self.close();
        }
        saved
    }

    /// The address items, sorted by address (those that cannot be read at
    /// the end).
    fn map_rows(&self) -> Vec<MapRow> {
        let mut rows: Vec<MapRow> = self
            .document
            .entries()
            .into_iter()
            .filter(|entry| entry.kind == ItemKind::Address)
            .map(|entry| {
                let item = match parse_item(&entry.text, &self.startup.config) {
                    Ok(ParsedItem::Map(item)) => Some(item),
                    _ => None,
                };
                MapRow { entry, item }
            })
            .collect();
        rows.sort_by_key(|row| {
            row.item.as_ref().map_or((1, 0, 0), |item| {
                (0, item.range().start(), item.range().end())
            })
        });
        rows
    }

    /// The tab of the memory map: the bar, the table and the form.
    fn map_tab(&mut self, ui: &Ui) {
        let rows = self.map_rows();
        self.map_bar(ui, &rows);
        ui.spacing();

        let [_, height] = ui.content_region_avail();
        let table_height = (height * 0.45).max(ui.frame_height() * 4.0);
        let mut clicked = None;
        let error_item = self.problem.as_ref().and_then(|problem| problem.item);
        ui.child_window("##map table")
            .size([0.0, table_height])
            .build(|| {
                let flags = TableFlags::BORDERS | TableFlags::ROW_BG | TableFlags::RESIZABLE;
                let Some(_table) = ui.begin_table_with_flags("map", 5, flags) else {
                    return;
                };
                let width = |pixels| panel::px(ui, pixels);
                ui.table_setup_column_fixed_width("From", TableColumnFlags::NONE, width(60.0));
                ui.table_setup_column_fixed_width("To", TableColumnFlags::NONE, width(60.0));
                ui.table_setup_column_fixed_width("Type", TableColumnFlags::NONE, width(90.0));
                ui.table_setup_column("Parameters", TableColumnFlags::NONE, None);
                ui.table_setup_column("Comment", TableColumnFlags::NONE, None);
                ui.table_headers_row();
                let _values = panel::values_font(ui);
                for row in &rows {
                    let id = row.entry.id;
                    ui.table_next_row();
                    ui.table_next_column();
                    let wrong = error_item == Some(id) || row.item.is_none();
                    let _color = wrong.then(|| {
                        ui.push_style_color(dear_imgui_rs::StyleColor::Text, palette().error)
                    });
                    let (from, to, kind, parameters) = match &row.item {
                        Some(item) => {
                            let form = MapForm::of(item, "");
                            let kind = MapType::of(item);
                            let head = format!("{} - {} {}", form.from, form.to, kind.name());
                            let parameters = form
                                .text()
                                .strip_prefix(&head)
                                .unwrap_or_default()
                                .trim()
                                .to_string();
                            (form.from, form.to, kind.name().to_string(), parameters)
                        }
                        None => (
                            String::new(),
                            String::new(),
                            "?".to_string(),
                            row.entry.text.clone(),
                        ),
                    };
                    if ui
                        .selectable_config(format!("{from}##map row {id}"))
                        .selected(self.map_selected == Some(id))
                        .span_all_columns(true)
                        .build()
                    {
                        clicked = Some(id);
                    }
                    ui.table_next_column();
                    ui.text(&to);
                    ui.table_next_column();
                    ui.text(&kind);
                    ui.table_next_column();
                    ui.text(&parameters);
                    ui.table_next_column();
                    ui.text(&row.entry.comment);
                }
            });
        if let Some(id) = clicked {
            self.select_map(Some(id));
        }

        if ui.button("Add##map") {
            let ranges: Vec<AddressRange> = rows
                .iter()
                .filter_map(|row| row.item.as_ref().map(MapItem::range))
                .collect();
            let range = free_range(&ranges, 0x100)
                .unwrap_or_else(|| AddressRange::new(0, 0xFF).expect("a range"));
            let form = MapForm::new(MapType::Ram, range);
            let id = self.document.add_item(&form.text(), "");
            self.select_map(Some(id));
        }
        ui.same_line();
        {
            let _disabled = ui.begin_disabled_with_cond(self.map_selected.is_none());
            if ui.button("Remove##map")
                && let Some(id) = self.map_selected
            {
                self.document.remove(id);
                self.select_map(None);
            }
        }
        ui.separator();
        self.map_form_fields(ui);
    }

    /// The bar of `$0000-$FFFF` with the items in their colours; a click
    /// selects the item under the mouse.
    fn map_bar(&mut self, ui: &Ui, rows: &[MapRow]) {
        let [width, _] = ui.content_region_avail();
        let height = panel::px(ui, 22.0);
        ui.invisible_button("##map bar", [width.max(1.0), height]);
        let hovered = ui.is_item_hovered();
        let clicked = ui.is_item_clicked_with_button(MouseButton::Left);
        let [left, top] = ui.item_rect_min();
        let x = |address: u32| left + address as f32 / 65536.0 * width;
        let mouse = ui.io().mouse_pos();
        let under = (((mouse[0] - left) / width * 65536.0).clamp(0.0, 65535.0)) as u16;
        let mut found: Vec<(bool, ItemId, String)> = Vec::new();
        ui.with_window_draw_list(|draw| {
            let frame = ui.style_color(dear_imgui_rs::StyleColor::FrameBg);
            draw.add_rect([left, top], [left + width, top + height], frame)
                .filled(true)
                .build();
            for overlay in [false, true] {
                for row in rows {
                    let Some(item) = &row.item else {
                        continue;
                    };
                    for (range, color, on_top) in bar_segments(item) {
                        if on_top != overlay {
                            continue;
                        }
                        let y = if on_top { top + height / 2.0 } else { top };
                        let start = x(u32::from(range.start()));
                        let end = x(u32::from(range.end()) + 1).max(start + 1.0);
                        draw.add_rect([start, y], [end, top + height], color)
                            .filled(true)
                            .build();
                        if self.map_selected == Some(row.entry.id) {
                            let edge = ui.style_color(dear_imgui_rs::StyleColor::Text);
                            draw.add_rect([start, y], [end, top + height], edge)
                                .thickness(2.0)
                                .build();
                        }
                        if hovered && range.contains(under) {
                            found.push((on_top, row.entry.id, row.entry.text.clone()));
                        }
                    }
                }
            }
            let border = ui.style_color(dear_imgui_rs::StyleColor::Border);
            draw.add_rect([left, top], [left + width, top + height], border)
                .build();
        });
        if hovered {
            let mut tip = format!("${under:04X}");
            for (_, _, text) in &found {
                tip.push('\n');
                tip.push_str(text);
            }
            ui.tooltip_text(tip);
        }
        if clicked {
            // The item on top first.
            found.sort_by_key(|(on_top, _, _)| !on_top);
            if let Some((_, id, _)) = found.first() {
                self.select_map(Some(*id));
            }
        }
        let _values = panel::values_font(ui);
        let dim = palette().dim;
        let line = ui.text_line_height();
        let y = top + height + 1.0;
        ui.with_window_draw_list(|draw| {
            for (address, text) in [(0u32, "$0000"), (0x8000, "$8000"), (0x1_0000, "$FFFF")] {
                let text_width = ui.calc_text_size(text)[0];
                let place = (x(address) - text_width / 2.0).clamp(left, left + width - text_width);
                draw.add_text([place, y], dim, text);
            }
        });
        ui.dummy([width, line + 2.0]);
    }

    /// The form of the address item selected.
    fn map_form_fields(&mut self, ui: &Ui) {
        let Some(id) = self.map_selected else {
            ui.text_disabled("Select an item in the table or the bar, or add one.");
            return;
        };
        let field = panel::px(ui, 80.0);
        let mut changed = false;
        if let Some(form) = &mut self.map_form {
            ui.align_text_to_frame_padding();
            ui.text("From");
            ui.same_line();
            ui.set_next_item_width(field);
            changed |= ui.input_text("##map from", &mut form.from).build();
            ui.same_line();
            ui.text("To");
            ui.same_line();
            ui.set_next_item_width(field);
            changed |= ui.input_text("##map to", &mut form.to).build();
            ui.same_line();
            ui.text("Type");
            ui.same_line();
            let labels: Vec<&str> = MapType::ALL.iter().map(|kind| kind.label()).collect();
            let mut index = MapType::ALL
                .iter()
                .position(|kind| *kind == form.kind)
                .unwrap_or(0);
            ui.set_next_item_width(panel::px(ui, 280.0));
            if ui.combo_simple_string("##map type", &mut index, &labels) {
                form.kind = MapType::ALL[index];
                changed = true;
            }
            let mut browse = false;
            changed |= type_fields(ui, form, &self.serial_devices, &mut browse);
            ui.align_text_to_frame_padding();
            ui.text("Comment");
            ui.same_line_with_pos(panel::px(ui, 110.0));
            ui.set_next_item_width(-1.0);
            changed |= ui.input_text("##map comment", &mut form.comment).build();
            if browse {
                let (file, extensions): (String, &'static [&'static str]) = match form.kind {
                    MapType::VgaFont => (form.file.clone(), &["bin", "fnt"]),
                    _ => (form.file.clone(), &["bin", "rom", "0"]),
                };
                self.choose_file(FileTarget::Map, "Choose the file", &file, extensions);
            }
        } else {
            ui.text_disabled("This item cannot be read; correct its text:");
            ui.set_next_item_width(-1.0);
            if ui.input_text("##map text", &mut self.map_text).build() {
                let comment = self
                    .document
                    .entry(id)
                    .map(|entry| entry.comment)
                    .unwrap_or_default();
                let text = self.map_text.clone();
                self.document.set_item(id, &text, &comment);
            }
        }
        if changed {
            self.map_form_changed();
        }
        if let Some(error) = self.item_error(id) {
            ui.text_colored(palette().error, error);
        }
    }

    /// The form of the address item changed: the draft follows.
    fn map_form_changed(&mut self) {
        if let (Some(id), Some(form)) = (self.map_selected, &self.map_form) {
            let (text, comment) = (form.text(), form.comment.clone());
            self.document.set_item(id, &text, &comment);
        }
    }

    /// The tab of the system items and the files.
    fn system_tab(&mut self, ui: &Ui) {
        // CPU.
        let cpu = self.first(ItemKind::Cpu);
        let current =
            cpu.as_ref().and_then(
                |entry| match parse_item(&entry.text, &self.startup.config) {
                    Ok(ParsedItem::Cpu(kind)) => Some(kind),
                    _ => None,
                },
            );
        let names = ["6502 - MOS, NMOS", "65C02 - WDC"];
        let kinds = [CpuKind::Nmos6502, CpuKind::Wdc65c02];
        let mut index = current.map_or(0, |kind| usize::from(kind == CpuKind::Wdc65c02));
        ui.align_text_to_frame_padding();
        ui.text("CPU");
        ui.same_line_with_pos(panel::px(ui, 110.0));
        ui.set_next_item_width(panel::px(ui, 200.0));
        if ui.combo_simple_string("##cpu", &mut index, &names) {
            let text = match kinds[index] {
                CpuKind::Nmos6502 => "CPU 6502",
                CpuKind::Wdc65c02 => "CPU 65C02",
            };
            self.set_system(cpu, text);
        }

        // CLOCK.
        ui.align_text_to_frame_padding();
        ui.text("Clock");
        ui.same_line_with_pos(panel::px(ui, 110.0));
        ui.set_next_item_width(panel::px(ui, 200.0));
        if ui.input_text("##clock", &mut self.clock_text).build() {
            let clock = self.first(ItemKind::Clock);
            if self.clock_text.trim().is_empty() {
                if let Some(entry) = clock {
                    self.document.remove(entry.id);
                }
            } else {
                let text = format!("CLOCK {}", self.clock_text.trim());
                self.set_system(clock, &text);
            }
        }
        ui.same_line();
        match self
            .first(ItemKind::Clock)
            .map(|entry| self.item_error(entry.id))
        {
            Some(Some(error)) => ui.text_colored(palette().error, error),
            Some(None) => ui.text_disabled("e.g. 6.125MHz, 500kHz"),
            None => ui.text_disabled("empty: maximum speed"),
        }

        // VGA_SCALE.
        let scale = self.first(ItemKind::VgaScale);
        let current =
            scale.as_ref().and_then(
                |entry| match parse_item(&entry.text, &self.startup.config) {
                    Ok(ParsedItem::VgaScale(scale)) => Some(scale as usize),
                    _ => None,
                },
            );
        let names = ["default (2)", "1", "2", "3", "4", "5", "6", "7", "8"];
        let mut index = current.unwrap_or(0);
        ui.align_text_to_frame_padding();
        ui.text("VGA scale");
        ui.same_line_with_pos(panel::px(ui, 110.0));
        ui.set_next_item_width(panel::px(ui, 200.0));
        if ui.combo_simple_string("##vga scale", &mut index, &names) {
            if index == 0 {
                if let Some(entry) = scale {
                    self.document.remove(entry.id);
                }
            } else {
                self.set_system(scale, &format!("VGA_SCALE {index}"));
            }
        }

        ui.spacing();
        ui.separator();
        ui.text("Files");
        self.files_table(ui);
    }

    /// Sets the system item `entry` (or adds it) to `text`, keeping its
    /// comment.
    fn set_system(&mut self, entry: Option<Entry>, text: &str) {
        match entry {
            Some(entry) => self.document.set_item(entry.id, text, &entry.comment),
            None => {
                self.document.add_item(text, "");
            }
        }
    }

    /// The table of the `LABELS`, `LOAD` and `STIMULI` items and the form
    /// of the one selected.
    fn files_table(&mut self, ui: &Ui) {
        let entries: Vec<Entry> = self
            .document
            .entries()
            .into_iter()
            .filter(|entry| {
                matches!(
                    entry.kind,
                    ItemKind::Labels | ItemKind::DebugInfo | ItemKind::Load | ItemKind::Stimuli
                )
            })
            .collect();
        let error_item = self.problem.as_ref().and_then(|problem| problem.item);
        let mut clicked = None;
        let rows = (entries.len() as f32 + 1.5).clamp(3.0, 8.0);
        ui.child_window("##files table")
            .size([0.0, rows * ui.frame_height_with_spacing()])
            .build(|| {
                let flags = TableFlags::BORDERS | TableFlags::ROW_BG | TableFlags::RESIZABLE;
                let Some(_table) = ui.begin_table_with_flags("files", 4, flags) else {
                    return;
                };
                let width = |pixels| panel::px(ui, pixels);
                ui.table_setup_column_fixed_width("What", TableColumnFlags::NONE, width(70.0));
                ui.table_setup_column("File", TableColumnFlags::NONE, None);
                ui.table_setup_column_fixed_width("Bank", TableColumnFlags::NONE, width(50.0));
                ui.table_setup_column("Comment", TableColumnFlags::NONE, None);
                ui.table_headers_row();
                for entry in &entries {
                    let id = entry.id;
                    ui.table_next_row();
                    ui.table_next_column();
                    let parsed = parse_item(&entry.text, &self.startup.config);
                    let wrong = error_item == Some(id) || parsed.is_err();
                    let _color = wrong.then(|| {
                        ui.push_style_color(dear_imgui_rs::StyleColor::Text, palette().error)
                    });
                    let (what, file, bank) = match parsed {
                        Ok(ParsedItem::Labels(file)) => ("Labels", file.written, String::new()),
                        Ok(ParsedItem::DebugInfo(file)) => {
                            ("Debug info", file.written, String::new())
                        }
                        Ok(ParsedItem::Load(load)) => (
                            "Program",
                            load.file.written,
                            load.bank.map_or_else(String::new, |bank| bank.to_string()),
                        ),
                        Ok(ParsedItem::Stimuli(file)) => ("Stimuli", file.written, String::new()),
                        _ => ("?", entry.text.clone(), String::new()),
                    };
                    if ui
                        .selectable_config(format!("{what}##file row {id}"))
                        .selected(self.file_selected == Some(id))
                        .span_all_columns(true)
                        .build()
                    {
                        clicked = Some(id);
                    }
                    ui.table_next_column();
                    ui.text(&file);
                    ui.table_next_column();
                    ui.text(&bank);
                    ui.table_next_column();
                    ui.text(&entry.comment);
                }
            });
        if let Some(id) = clicked {
            self.select_file(Some(id));
        }
        let has_stimuli = entries.iter().any(|entry| entry.kind == ItemKind::Stimuli);
        for kind in FileKind::ALL {
            let _disabled = ui.begin_disabled_with_cond(kind == FileKind::Stimuli && has_stimuli);
            if ui.button(format!("Add {}...", kind.label().to_lowercase())) {
                let title = format!("Add {}", kind.label().to_lowercase());
                self.choose_file(FileTarget::NewFile(kind), &title, "", kind.extensions());
            }
            ui.same_line();
        }
        {
            let _disabled = ui.begin_disabled_with_cond(self.file_selected.is_none());
            if ui.button("Remove##file")
                && let Some(id) = self.file_selected
            {
                self.document.remove(id);
                self.select_file(None);
            }
        }

        let Some(id) = self.file_selected else {
            return;
        };
        let mut changed = false;
        let mut browse = false;
        if let Some(form) = &mut self.file_form {
            ui.align_text_to_frame_padding();
            ui.text("File");
            ui.same_line_with_pos(panel::px(ui, 110.0));
            ui.set_next_item_width(-panel::px(ui, 90.0));
            changed |= ui.input_text("##file path", &mut form.file).build();
            ui.same_line();
            browse = ui.button("Browse...##file");
            if form.kind == FileKind::Load {
                ui.align_text_to_frame_padding();
                ui.text("Bank");
                ui.same_line_with_pos(panel::px(ui, 110.0));
                ui.set_next_item_width(panel::px(ui, 60.0));
                changed |= ui.input_text("##file bank", &mut form.bank).build();
                ui.same_line();
                ui.text_disabled("only with MBANK");
            }
            ui.align_text_to_frame_padding();
            ui.text("Comment");
            ui.same_line_with_pos(panel::px(ui, 110.0));
            ui.set_next_item_width(-1.0);
            changed |= ui.input_text("##file comment", &mut form.comment).build();
        } else {
            ui.text_disabled("This item cannot be read; remove it and add it again.");
        }
        if changed {
            self.file_form_changed();
        }
        if browse && let Some(form) = &self.file_form {
            let (file, extensions) = (form.file.clone(), form.kind.extensions());
            self.choose_file(FileTarget::File, "Choose the file", &file, extensions);
        }
        if let Some(error) = self.item_error(id) {
            ui.text_colored(palette().error, error);
        }
    }

    /// The form of the file item changed: the draft follows.
    fn file_form_changed(&mut self) {
        if let (Some(id), Some(form)) = (self.file_selected, &self.file_form) {
            let (text, comment) = (form.text(), form.comment.clone());
            self.document.set_item(id, &text, &comment);
        }
    }

    /// The tab of the keypads and displays: a list, and the form or the
    /// text of the one selected.
    fn devices_tab(&mut self, ui: &Ui) {
        let entries: Vec<Entry> = self
            .document
            .entries()
            .into_iter()
            .filter(|entry| matches!(entry.kind, ItemKind::Keypad | ItemKind::Display7))
            .collect();
        let error_item = self.problem.as_ref().and_then(|problem| problem.item);
        let mut clicked = None;
        let rows = (entries.len() as f32 + 0.5).clamp(2.0, 6.0);
        ui.child_window("##devices list")
            .size([0.0, rows * ui.text_line_height_with_spacing() + 8.0])
            .border(true)
            .build(|| {
                let _values = panel::values_font(ui);
                for entry in &entries {
                    let _color = (error_item == Some(entry.id)).then(|| {
                        ui.push_style_color(dear_imgui_rs::StyleColor::Text, palette().error)
                    });
                    if ui
                        .selectable_config(format!("{}##device {}", entry.text, entry.id))
                        .selected(self.device_selected == Some(entry.id))
                        .build()
                    {
                        clicked = Some(entry.id);
                    }
                }
                if entries.is_empty() {
                    ui.text_disabled("(no keypads or displays)");
                }
            });
        if let Some(id) = clicked {
            self.select_device(Some(id));
        }
        if ui.button("Add keypad") {
            let id = self
                .document
                .add_lines(NEW_KEYPAD.iter().map(|line| line.to_string()).collect());
            self.select_device(Some(id));
        }
        ui.same_line();
        if ui.button("Add display") {
            let id = self.document.add_lines(vec![NEW_DISPLAY.to_string()]);
            self.select_device(Some(id));
        }
        ui.same_line();
        {
            let _disabled = ui.begin_disabled_with_cond(self.device_selected.is_none());
            if ui.button("Remove##device")
                && let Some(id) = self.device_selected
            {
                self.document.remove(id);
                self.select_device(None);
            }
        }
        let Some(id) = self.device_selected else {
            ui.text_disabled("Select a keypad or display, or add one.");
            return;
        };
        ui.separator();
        // The keypad or display of the machine built: the n-th of its kind.
        let kind = self.document.entry(id).map(|entry| entry.kind);
        let number = self
            .document
            .entries()
            .into_iter()
            .filter(|entry| Some(entry.kind) == kind)
            .position(|entry| entry.id == id);
        let stale = self.problem.is_some();
        if !self.device_as_text
            && let Some(form) = &mut self.device_form
        {
            if ui.button("Edit as text") {
                self.device_as_text = true;
                self.device_text = self
                    .document
                    .entry(id)
                    .map_or_else(String::new, |entry| entry.lines.join("\n"));
                return;
            }
            let changed = match form {
                DeviceForm::Keypad(keypad) => {
                    let item = number.and_then(|number| self.built_keypads.get(number));
                    keypad_fields(ui, keypad, &self.devices, Preview { item, stale })
                }
                DeviceForm::Display(display) => {
                    let item = number.and_then(|number| self.built_displays.get(number));
                    display_fields(ui, display, &self.devices, Preview { item, stale })
                }
            };
            if changed {
                let (lines, comment) = form.lines();
                self.document.set_item_lines(id, &lines, &comment);
            }
            if let Some(error) = self.item_error(id) {
                ui.text_colored(palette().error, error);
            }
            return;
        }
        let readable = self
            .document
            .entry(id)
            .is_some_and(|entry| parse_item(&entry.text, &self.startup.config).is_ok());
        {
            let _disabled = ui.begin_disabled_with_cond(!readable);
            if ui.button("Edit in the form") {
                self.select_device(Some(id));
                return;
            }
        }
        ui.same_line();
        ui.text_disabled(
            "As in the configuration file (manual, section 2.2); a line ending with `\\` goes on.",
        );
        let [_, height] = ui.content_region_avail();
        let size = [
            -1.0,
            (height - ui.text_line_height_with_spacing() * 2.0).max(60.0),
        ];
        let edited = {
            let _values = panel::values_font(ui);
            ui.input_text_multiline("##device text", &mut self.device_text, size)
                .build()
        };
        let lines: Vec<String> = self.device_text.lines().map(str::to_string).collect();
        if edited && item_count(&lines) == 1 {
            self.document.set_lines(id, lines.clone());
        }
        if item_count(&lines) != 1 {
            ui.text_colored(
                palette().error,
                "Write one item: end every line but the last with `\\`.",
            );
        } else if let Err(error) = parse_item(&item_text(&lines), &self.startup.config) {
            ui.text_colored(palette().error, error);
        } else if let Some(error) = self.item_error(id) {
            ui.text_colored(palette().error, error);
        }
    }
}

/// The form of a keypad or a display.
#[derive(Debug, Clone, PartialEq, Eq)]
enum DeviceForm {
    Keypad(KeypadForm),
    Display(DisplayForm),
}

impl DeviceForm {
    /// The lines of the item in the normal form and its comment.
    fn lines(&self) -> (Vec<String>, String) {
        match self {
            DeviceForm::Keypad(keypad) => (keypad.lines(), keypad.comment.clone()),
            DeviceForm::Display(display) => (vec![display.text()], display.comment.clone()),
        }
    }
}

/// The text of a system item after its keyword (`CLOCK 1MHz` → `1MHz`).
fn keyword_rest(text: &str) -> String {
    text.trim()
        .split_once(char::is_whitespace)
        .map_or_else(String::new, |(_, rest)| rest.trim().to_string())
}

/// The fields of the form that depend on the type; returns whether one
/// changed. `browse` is set when *Browse...* is pressed.
fn type_fields(ui: &Ui, form: &mut MapForm, serial_devices: &[String], browse: &mut bool) -> bool {
    let mut changed = false;
    let label = |text: &str| {
        ui.align_text_to_frame_padding();
        ui.text(text);
        ui.same_line_with_pos(panel::px(ui, 110.0));
    };
    let field = panel::px(ui, 80.0);
    let file_field = |form: &mut MapForm, changed: &mut bool, browse: &mut bool, name: &str| {
        label(name);
        ui.set_next_item_width(-panel::px(ui, 90.0));
        *changed |= ui.input_text("##map file", &mut form.file).build();
        ui.same_line();
        *browse |= ui.button("Browse...##map");
    };
    match form.kind {
        MapType::RamBank => {
            label("Bank");
            ui.set_next_item_width(field);
            changed |= ui.input_text("##map bank", &mut form.bank).build();
        }
        MapType::Rom => {
            file_field(form, &mut changed, browse, "File");
            label("Offset");
            ui.set_next_item_width(field);
            changed |= ui.input_text("##map offset", &mut form.offset).build();
            ui.same_line();
            ui.text_disabled("the first byte of the file used; empty: 0");
        }
        MapType::Mbank => {
            label("Banks");
            let names: Vec<String> = MASKS
                .iter()
                .map(|mask| format!("{} (mask ${mask:02X})", u32::from(*mask) + 1))
                .collect();
            let mut index = MASKS
                .iter()
                .position(|mask| *mask == form.mask)
                .unwrap_or(1);
            ui.set_next_item_width(panel::px(ui, 160.0));
            if ui.combo_simple_string("##map mask", &mut index, &names) {
                form.mask = MASKS[index];
                changed = true;
            }
            label("Window from");
            changed |= target_fields(ui, form, field);
        }
        MapType::Mirror => {
            label("Repeats from");
            changed |= target_fields(ui, form, field);
        }
        MapType::Acia => {
            label("Serial device");
            ui.set_next_item_width(-panel::px(ui, 90.0));
            changed |= ui.input_text("##map device", &mut form.device).build();
            ui.same_line();
            if ui.button("Devices...") {
                ui.open_popup("serial devices");
            }
            if let Some(_popup) = ui.begin_popup("serial devices") {
                if ui.selectable("(none: the terminal window)") {
                    form.device.clear();
                    changed = true;
                }
                for device in serial_devices {
                    if ui.selectable(device) {
                        form.device.clone_from(device);
                        changed = true;
                    }
                }
                if serial_devices.is_empty() {
                    ui.text_disabled("No serial device is connected.");
                }
            }
            label("Fixed speed");
            let mut names = vec!["none: as the ACIA sets".to_string()];
            names.extend(USUAL_PORT_RATES.iter().map(|rate| format!("{rate} baud")));
            let mut index = form
                .baud
                .and_then(|baud| USUAL_PORT_RATES.iter().position(|rate| *rate == baud))
                .map_or(0, |index| index + 1);
            ui.set_next_item_width(panel::px(ui, 200.0));
            if ui.combo_simple_string("##map baud", &mut index, &names) {
                form.baud = index.checked_sub(1).map(|index| USUAL_PORT_RATES[index]);
                changed = true;
            }
            if form.device.trim().is_empty() {
                ui.text_disabled("Without a device the ACIA is connected to its terminal window.");
            }
        }
        MapType::VgaFont => {
            file_field(form, &mut changed, browse, "Font file");
            ui.text_disabled("2048 bytes; empty: the program writes the font itself.");
        }
        MapType::Riot6530 => {
            label("Chip");
            ui.set_next_item_width(field);
            changed |= ui.input_text("##map chip", &mut form.chip).build();
            ui.same_line();
            ui.text_disabled("the name that binds the parts of one 6530");
            label("Part");
            let names: Vec<&str> = RiotPartChoice::ALL.iter().map(|part| part.name()).collect();
            let mut index = RiotPartChoice::ALL
                .iter()
                .position(|part| *part == form.part)
                .unwrap_or(2);
            ui.set_next_item_width(field);
            if ui.combo_simple_string("##map part", &mut index, &names) {
                form.part = RiotPartChoice::ALL[index];
                changed = true;
            }
            match form.part {
                RiotPartChoice::Rom => {
                    file_field(form, &mut changed, browse, "File");
                    label("Offset");
                    ui.set_next_item_width(field);
                    changed |= ui.input_text("##map offset", &mut form.offset).build();
                }
                RiotPartChoice::Ram => {}
                RiotPartChoice::Io => {
                    label("Chip selects");
                    changed |= ui.checkbox("PB5", &mut form.chip_selects[0]);
                    ui.same_line();
                    changed |= ui.checkbox("PB6", &mut form.chip_selects[1]);
                    label("PB7 to");
                    let names = ["not wired", "IRQ", "NMI"];
                    let mut index = match form.line {
                        None => 0,
                        Some(InterruptLine::Irq) => 1,
                        Some(InterruptLine::Nmi) => 2,
                    };
                    ui.set_next_item_width(panel::px(ui, 120.0));
                    if ui.combo_simple_string("##map line", &mut index, &names) {
                        form.line =
                            [None, Some(InterruptLine::Irq), Some(InterruptLine::Nmi)][index];
                        changed = true;
                    }
                }
            }
        }
        MapType::Ram
        | MapType::Pia
        | MapType::Via
        | MapType::Cia
        | MapType::PortIn
        | MapType::PortOut
        | MapType::VgaText
        | MapType::VgaFg
        | MapType::VgaBg => {}
    }
    changed
}

/// The fields of the window of `MBANK` or the target of `MIRROR`.
fn target_fields(ui: &Ui, form: &mut MapForm, width: f32) -> bool {
    ui.set_next_item_width(width);
    let mut changed = ui
        .input_text("##map target from", &mut form.target_from)
        .build();
    ui.same_line();
    ui.text("to");
    ui.same_line();
    ui.set_next_item_width(width);
    changed |= ui
        .input_text("##map target to", &mut form.target_to)
        .build();
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config_form::address_text;
    use crate::test_support::TempDir;

    const CONFIG: &str = "\
; A test machine.
CPU 65C02
CLOCK 1MHz        ; slow

$0000 - $7FFF RAM
$8000 - $80FF VIA ; the VIA
$E000 - $FFFF ROM rom.bin
";

    fn window(temp: &TempDir) -> ConfigWindow {
        let config = temp.path().join("machine.cfg");
        std::fs::write(&config, CONFIG).unwrap();
        std::fs::write(temp.path().join("rom.bin"), vec![0u8; 0x2000]).unwrap();
        let mut window = ConfigWindow::new(StartupOptions {
            config,
            loads: Vec::new(),
            labels: Vec::new(),
            debug_infos: Vec::new(),
        });
        window.open();
        window
    }

    #[test]
    fn the_draft_is_checked_as_a_power_cycle_would_build_it() {
        let temp = TempDir::new("config-window-check");
        let mut window = window(&temp);
        window.check();
        assert_eq!(window.problem(), None);
        assert!(!window.changed());
        // An overlap: the error names the line and the item.
        let id = window.document.add_item("$7000 - $70FF VIA", "");
        window.check();
        let problem = window.problem().unwrap().clone();
        assert_eq!(problem.item, Some(id), "{problem:?}");
        assert!(problem.text.starts_with("Line "), "{}", problem.text);
        assert!(window.item_error(id).is_some());
        window.document.set_item(id, "$9000 - $90FF VIA", "");
        window.check();
        assert_eq!(window.problem(), None);
        assert!(window.changed());
        // A ROM file that is not there.
        window
            .document
            .add_item("$C000 - $DFFF ROM missing.bin", "");
        window.check();
        assert!(window.problem().unwrap().text.contains("missing.bin"));
    }

    #[test]
    fn saving_keeps_the_comments_and_waits_for_a_file_changed_meanwhile() {
        let temp = TempDir::new("config-window-save");
        let mut window = window(&temp);
        let via = window
            .map_rows()
            .into_iter()
            .find(|row| row.entry.text.ends_with("VIA"))
            .unwrap()
            .entry
            .id;
        window.select_map(Some(via));
        let form = window.map_form.as_mut().unwrap();
        assert_eq!(form.comment, "the VIA");
        form.to = address_text(0x800F);
        window.map_form_changed();
        assert!(window.save());
        let text = std::fs::read_to_string(&window.startup.config).unwrap();
        assert_eq!(text, CONFIG.replace("$80FF VIA", "$800F VIA"));
        assert!(!window.changed());
        assert_eq!(
            window
                .document
                .entry(window.map_selected.unwrap())
                .unwrap()
                .text,
            "$8000 - $800F VIA",
            "the item stays selected"
        );
        // Another program changes the file: the first Save waits.
        std::fs::write(&window.startup.config, CONFIG).unwrap();
        window.clock_text = "2MHz".to_string();
        let clock = window.first(ItemKind::Clock);
        window.set_system(clock, "CLOCK 2MHz");
        assert!(!window.save());
        assert!(window.replace);
        assert!(window.save());
        let text = std::fs::read_to_string(&window.startup.config).unwrap();
        assert!(text.contains("CLOCK 2MHz        ; slow\n"), "{text}");
    }

    #[test]
    fn a_file_chosen_is_written_relative_to_the_configuration() {
        let temp = TempDir::new("config-window-file");
        let mut window = window(&temp);
        window.choosing = Some(FileTarget::NewFile(FileKind::Labels));
        let labels = temp.path().join("out").join("a.lbl");
        window.file_chosen(&labels);
        let form = window.file_form.clone().unwrap();
        assert_eq!(form.file, "out/a.lbl");
        assert!(
            window
                .document
                .text()
                .ends_with("ROM rom.bin\n\nLABELS out/a.lbl\n")
        );
    }

    /// The configuration given by a relative path, as in `sbc-emu
    /// machines/KIM-1/kim1.cfg`: the file chooser gives absolute paths.
    #[test]
    fn a_file_chosen_is_relative_to_a_configuration_with_a_relative_path() {
        // The tests run in the directory of the crate.
        for (config, chosen, written) in [
            ("tests/data/riot/riot.cfg", "tests/data/riot/a.lbl", "a.lbl"),
            ("tests/data/riot/riot.cfg", "tests/a.lbl", "../../a.lbl"),
            ("machine.cfg", "out/a.lbl", "out/a.lbl"),
        ] {
            let mut window = ConfigWindow::new(StartupOptions {
                config: PathBuf::from(config),
                loads: Vec::new(),
                labels: Vec::new(),
                debug_infos: Vec::new(),
            });
            window.choosing = Some(FileTarget::NewFile(FileKind::Labels));
            let here = Path::new(".").canonicalize().unwrap();
            window.file_chosen(&here.join(chosen));
            let form = window.file_form.clone().unwrap();
            assert_eq!(form.file, written, "{config}");
        }
    }

    #[test]
    fn a_missing_file_is_reported() {
        let mut window = ConfigWindow::new(StartupOptions {
            config: PathBuf::from("/nowhere/machine.cfg"),
            loads: Vec::new(),
            labels: Vec::new(),
            debug_infos: Vec::new(),
        });
        window.open();
        assert!(window.read_error.is_some());
        assert!(!window.changed());
    }
}
