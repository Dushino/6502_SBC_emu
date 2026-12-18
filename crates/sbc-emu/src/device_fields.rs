//! The fields of the forms of a keypad and a seven-segment display in the
//! configuration window (plan step 44): the device and the pins of each
//! line, the selection of rows and digits, the keys, the layout, the extra
//! keys and the options. The forms themselves are `device_form.rs`.

use dear_imgui_rs::{TableColumnFlags, TableFlags, Ui};
use sbc_core::address::AddressRange;
use sbc_core::config::KeyLine;
use sbc_core::keypad::{KEY_NAMES, MORE_KEY_NAMES};

use crate::device_form::{
    COLORS, DisplayForm, ExtraForm, KeypadForm, MAX_DECODER_PINS, MAX_DIGITS, MAX_KEYPAD_LINES,
    PinsForm, SelectForm, SelectKind,
};
use crate::panel;
use crate::theme::palette;
use crate::{display7_window, keypad_window};
use sbc_core::display7::Display7;
use sbc_core::keypad::Keypad;

/// The preview of a keypad or a display: the one the check of the draft
/// built last (`None` if none was), and whether the draft has an error
/// since (the preview is older than the form).
pub struct Preview<'a, T> {
    /// The keypad or display as the machine has it.
    pub item: Option<&'a T>,
    /// The draft has an error.
    pub stale: bool,
}

/// The note above a preview; returns whether there is a preview to draw.
fn preview_note<T>(ui: &Ui, preview: &Preview<'_, T>) -> bool {
    let _wrap = ui.push_text_wrap_pos(0.0);
    match (preview.item, preview.stale) {
        (None, _) => {
            ui.text_disabled("No preview: the configuration has an error.");
            false
        }
        (Some(_), true) => {
            ui.text_colored(
                palette().notice,
                "The draft has an error: the preview shows the last state that could be built.",
            );
            true
        }
        (Some(_), false) => {
            ui.text_disabled(
                "As the window of the device will show it after Save and power cycle.",
            );
            true
        }
    }
}

/// A device with pins of the draft, to choose for the pins of a keypad or
/// a display.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceChoice {
    /// The name of the device, e.g. `6522 VIA`.
    pub name: String,
    /// Its addresses.
    pub range: AddressRange,
    /// The names of its pins.
    pub pins: &'static [&'static str],
}

impl DeviceChoice {
    /// The device and its range, as the list shows it.
    pub fn label(&self) -> String {
        format!("{} ({})", self.name, self.range)
    }
}

/// Where the labels of the fields end.
fn label_width(ui: &Ui) -> f32 {
    panel::px(ui, 120.0)
}

/// A label left of a field.
fn label(ui: &Ui, text: &str) {
    ui.align_text_to_frame_padding();
    ui.text(text);
    ui.same_line_with_pos(label_width(ui));
}

/// A number field of `1..=max`; returns the new value when it changed.
fn count_field(ui: &Ui, id: &str, value: usize, max: usize) -> Option<usize> {
    let mut number = value as i32;
    ui.set_next_item_width(panel::px(ui, 90.0));
    ui.input_int(id, &mut number)
        .then(|| (number.max(1) as usize).min(max))
        .filter(|&new| new != value)
}

/// The list of the device of `pins`; returns whether another was chosen.
fn device_combo(ui: &Ui, id: &str, pins: &mut PinsForm, devices: &[DeviceChoice]) -> bool {
    let current = devices
        .iter()
        .position(|device| device.range.contains(pins.address));
    let mut names: Vec<String> = devices.iter().map(DeviceChoice::label).collect();
    let mut index = current.unwrap_or(names.len());
    if current.is_none() {
        names.push(format!("${:04X}: no device with pins", pins.address));
    }
    ui.set_next_item_width(panel::px(ui, 280.0));
    if ui.combo_simple_string(id, &mut index, &names)
        && let Some(device) = devices.get(index)
    {
        pins.address = device.range.start();
        return true;
    }
    false
}

/// The names of the pins of the device of `pins` (none if there is no
/// such device).
fn pin_names(pins: &PinsForm, devices: &[DeviceChoice]) -> &'static [&'static str] {
    devices
        .iter()
        .find(|device| device.range.contains(pins.address))
        .map_or(&[], |device| device.pins)
}

/// A list of the pin of each line (`names(line)` labels it), side by side
/// as far as there is room, and *Fill up* and *Fill down*; returns whether
/// a pin changed.
fn pin_fields(
    ui: &Ui,
    id: &str,
    pins: &mut PinsForm,
    devices: &[DeviceChoice],
    names: impl Fn(usize) -> String,
) -> bool {
    let available = pin_names(pins, devices);
    let mut choices: Vec<&str> = vec!["-"];
    choices.extend(available.iter().copied());
    let mut changed = false;
    let start = label_width(ui);
    let width = panel::px(ui, 64.0);
    let [region, _] = ui.content_region_avail();
    let mut x = start;
    ui.set_cursor_pos([start, ui.cursor_pos()[1]]);
    for (line, pin) in pins.pins.iter_mut().enumerate() {
        let name = names(line);
        let item = ui.calc_text_size(&name)[0] + width + panel::px(ui, 16.0);
        if line > 0 {
            if x + item > region.max(start + item) {
                x = start;
                ui.set_cursor_pos([start, ui.cursor_pos()[1]]);
            } else {
                ui.same_line();
            }
        }
        x += item;
        ui.align_text_to_frame_padding();
        ui.text(&name);
        ui.same_line();
        let mut chosen = choices
            .iter()
            .position(|choice| *choice == pin.as_str())
            .unwrap_or(0);
        let mut shown = choices.clone();
        if chosen == 0 && !pin.is_empty() {
            // A pin the device does not have stays shown as it is.
            shown[0] = pin.as_str();
        }
        let shown: Vec<String> = shown.iter().map(|choice| choice.to_string()).collect();
        ui.set_next_item_width(width);
        if ui.combo_simple_string(format!("##{id} pin {line}"), &mut chosen, &shown) {
            *pin = if chosen == 0 {
                String::new()
            } else {
                choices[chosen].to_string()
            };
            changed = true;
        }
    }
    ui.set_cursor_pos([start, ui.cursor_pos()[1]]);
    let first = pins.pins.first().cloned().unwrap_or_default();
    {
        let _disabled = ui.begin_disabled_with_cond(first.is_empty() || pins.pins.len() < 2);
        if ui.button(format!("Fill up##{id}")) {
            pins.fill(&first, false, available);
            changed = true;
        }
        ui.same_line();
        if ui.button(format!("Fill down##{id}")) {
            pins.fill(&first, true, available);
            changed = true;
        }
    }
    ui.same_line();
    ui.text_disabled("from the pin of the first line");
    changed
}

/// A list of two levels; returns whether the other was chosen.
fn level_combo(ui: &Ui, id: &str, high: &mut bool, low_text: &str, high_text: &str) -> bool {
    let mut index = usize::from(*high);
    ui.set_next_item_width(panel::px(ui, 280.0));
    if ui.combo_simple_string(id, &mut index, &[low_text, high_text]) {
        *high = index == 1;
        return true;
    }
    false
}

/// The fields of the selection of `lines` lines (`noun`: `row` or
/// `digit`): one pin per line or a decoder, and its details; returns
/// whether one changed.
fn select_fields(
    ui: &Ui,
    id: &str,
    select: &mut SelectForm,
    lines: usize,
    noun: &str,
    devices: &[DeviceChoice],
) -> bool {
    let mut changed = false;
    label(ui, "Selected by");
    let kinds = [format!("one pin per {noun}"), "a decoder".to_string()];
    let mut index = usize::from(select.kind == SelectKind::Decoder);
    ui.set_next_item_width(panel::px(ui, 280.0));
    if ui.combo_simple_string(format!("##{id} kind"), &mut index, &kinds) {
        let kind = [SelectKind::Pins, SelectKind::Decoder][index];
        select.set_kind(kind, lines);
        changed = true;
    }
    changed | select_details(ui, id, select, noun, devices)
}

/// The device and the pins of `select` with their level, or the inputs
/// and outputs of its decoder; returns whether one changed.
fn select_details(
    ui: &Ui,
    id: &str,
    select: &mut SelectForm,
    noun: &str,
    devices: &[DeviceChoice],
) -> bool {
    let mut changed = false;
    label(ui, "Device");
    changed |= device_combo(ui, &format!("##{id} device"), &mut select.pins, devices);
    match select.kind {
        SelectKind::Pins => {
            changed |= pin_fields(ui, id, &mut select.pins, devices, |line| line.to_string());
            label(ui, "Active");
            changed |= level_combo(
                ui,
                &format!("##{id} level"),
                &mut select.high,
                &format!("a {noun} is selected while its pin is low"),
                &format!("a {noun} is selected while its pin is high"),
            );
        }
        SelectKind::Decoder => {
            label(ui, "Inputs");
            if let Some(bits) = count_field(
                ui,
                &format!("##{id} bits"),
                select.pins.pins.len(),
                MAX_DECODER_PINS,
            ) {
                select.pins.resize(bits);
                changed = true;
            }
            ui.same_line();
            ui.text_disabled("pins of the binary number, bit 0 first");
            changed |= pin_fields(ui, id, &mut select.pins, devices, |bit| {
                format!("bit {bit}")
            });
            label(ui, &format!("Output of {noun} 0"));
            let mut first = select.first as i32;
            ui.set_next_item_width(panel::px(ui, 90.0));
            if ui.input_int(format!("##{id} first"), &mut first) {
                select.first = first.max(0) as u32;
                changed = true;
            }
            ui.same_line();
            let mut down = usize::from(select.down);
            ui.set_next_item_width(panel::px(ui, 230.0));
            let directions = [
                format!("the next {noun}s the outputs above"),
                format!("the next {noun}s the outputs below"),
            ];
            if ui.combo_simple_string(format!("##{id} direction"), &mut down, &directions) {
                select.down = down == 1;
                changed = true;
            }
        }
    }
    changed
}

/// The keys of the computer to choose for a key: none, then all names.
fn key_choices() -> Vec<&'static str> {
    let mut keys = vec![""];
    keys.extend(KEY_NAMES.iter().chain(MORE_KEY_NAMES.iter()).copied());
    keys
}

/// A list of the keys of the computer; returns whether another was
/// chosen.
fn key_combo(ui: &Ui, id: &str, key: &mut String, keys: &[&'static str]) -> bool {
    let mut index = keys
        .iter()
        .position(|name| name.eq_ignore_ascii_case(key.trim()))
        .unwrap_or(0);
    let shown: Vec<&str> = keys
        .iter()
        .map(|name| if name.is_empty() { "-" } else { name })
        .collect();
    if ui.combo_simple_string(id, &mut index, &shown) {
        *key = keys[index].to_string();
        return true;
    }
    false
}

/// The form of a keypad, in three tabs; returns whether a field changed.
pub fn keypad_fields(
    ui: &Ui,
    form: &mut KeypadForm,
    devices: &[DeviceChoice],
    preview: Preview<'_, Keypad>,
) -> bool {
    let mut changed = false;
    label(ui, "Comment");
    ui.set_next_item_width(-1.0);
    changed |= ui.input_text("##keypad comment", &mut form.comment).build();
    if let Some(_tabs) = ui.tab_bar("##keypad parts") {
        if let Some(_tab) = ui.tab_item("Matrix and pins") {
            changed |= keypad_pins(ui, form, devices);
        }
        if let Some(_tab) = ui.tab_item("Keys of the matrix") {
            changed |= keypad_keys(ui, form);
        }
        if let Some(_tab) = ui.tab_item("Extra keys and layout") {
            changed |= keypad_extras(ui, form);
        }
        if let Some(_tab) = ui.tab_item("Preview")
            && preview_note(ui, &preview)
            && let Some(keypad) = preview.item
        {
            keypad_window::draw_preview(ui, keypad);
        }
    }
    changed
}

/// The size of the matrix and the pins of its rows and columns.
fn keypad_pins(ui: &Ui, form: &mut KeypadForm, devices: &[DeviceChoice]) -> bool {
    let mut changed = false;
    label(ui, "Rows x columns");
    if let Some(rows) = count_field(ui, "##keypad rows", form.rows, MAX_KEYPAD_LINES) {
        form.resize(rows, form.columns);
        changed = true;
    }
    ui.same_line();
    ui.text("x");
    ui.same_line();
    if let Some(columns) = count_field(ui, "##keypad columns", form.columns, MAX_KEYPAD_LINES) {
        form.resize(form.rows, columns);
        changed = true;
    }

    ui.separator_with_text("Rows");
    let rows = form.rows;
    changed |= select_fields(ui, "rows", &mut form.row_select, rows, "row", devices);

    ui.separator_with_text("Columns");
    label(ui, "Device");
    changed |= device_combo(ui, "##columns device", &mut form.column_pins, devices);
    changed |= pin_fields(ui, "columns", &mut form.column_pins, devices, |line| {
        line.to_string()
    });
    label(ui, "A pressed key");
    changed |= level_combo(
        ui,
        "##columns level",
        &mut form.column_high,
        "pulls its column low",
        "pulls its column high",
    );

    changed
}

/// The keys of the matrix: a label and a key of the computer each.
fn keypad_keys(ui: &Ui, form: &mut KeypadForm) -> bool {
    let mut changed = false;
    ui.text_disabled("A label (empty: no key there) and a key of the computer for each key.");
    let keys = key_choices();
    let cell = panel::px(ui, 92.0);
    let height = (form.rows as f32 * 2.0 + 1.5) * ui.frame_height_with_spacing() + 4.0;
    let [_, room] = ui.content_region_avail();
    let outer = [0.0, height.min(room.max(panel::px(ui, 120.0)))];
    {
        let flags = TableFlags::BORDERS | TableFlags::SCROLL_X | TableFlags::SCROLL_Y;
        let inner = panel::px(ui, 24.0) + form.columns as f32 * (cell + panel::px(ui, 8.0));
        if let Some(_table) =
            ui.begin_table_with_sizing("keys", form.columns + 1, flags, outer, inner)
        {
            ui.table_setup_column_fixed_width("", TableColumnFlags::NONE, panel::px(ui, 24.0));
            for column in 0..form.columns {
                ui.table_setup_column_fixed_width(
                    format!("{column}"),
                    TableColumnFlags::NONE,
                    cell,
                );
            }
            ui.table_headers_row();
            for (row, line) in form.keys.iter_mut().enumerate() {
                ui.table_next_row();
                ui.table_next_column();
                ui.text(row.to_string());
                for (column, key) in line.iter_mut().enumerate() {
                    ui.table_next_column();
                    ui.set_next_item_width(-1.0);
                    changed |= ui
                        .input_text(format!("##key label {row} {column}"), &mut key.label)
                        .build();
                    ui.set_next_item_width(-1.0);
                    changed |= key_combo(ui, &format!("##key {row} {column}"), &mut key.key, &keys);
                }
            }
        }
    }

    changed
}

/// The keys outside the matrix, the layout of the window and the options.
fn keypad_extras(ui: &Ui, form: &mut KeypadForm) -> bool {
    let mut changed = false;
    let keys = key_choices();
    let cell = panel::px(ui, 92.0);
    ui.separator_with_text("Extra keys");
    ui.text_disabled("Keys outside the matrix, wired to RES, NMI or IRQ.");
    let mut remove = None;
    if !form.extras.is_empty() {
        let flags = TableFlags::BORDERS;
        if let Some(_table) = ui.begin_table_with_flags("extra keys", 4, flags) {
            ui.table_setup_column_fixed_width("Label", TableColumnFlags::NONE, cell);
            ui.table_setup_column_fixed_width("Wired to", TableColumnFlags::NONE, cell);
            ui.table_setup_column_fixed_width("Key", TableColumnFlags::NONE, cell);
            ui.table_setup_column_fixed_width("", TableColumnFlags::NONE, cell);
            ui.table_headers_row();
            for (index, extra) in form.extras.iter_mut().enumerate() {
                ui.table_next_row();
                ui.table_next_column();
                ui.set_next_item_width(-1.0);
                changed |= ui
                    .input_text(format!("##extra label {index}"), &mut extra.label)
                    .build();
                ui.table_next_column();
                let lines = [KeyLine::Reset, KeyLine::Nmi, KeyLine::Irq];
                let mut line = lines
                    .iter()
                    .position(|line| *line == extra.line)
                    .unwrap_or(0);
                ui.set_next_item_width(-1.0);
                if ui.combo_simple_string(
                    format!("##extra line {index}"),
                    &mut line,
                    &["RESET", "NMI", "IRQ"],
                ) {
                    extra.line = lines[line];
                    changed = true;
                }
                ui.table_next_column();
                ui.set_next_item_width(-1.0);
                changed |= key_combo(ui, &format!("##extra key {index}"), &mut extra.key, &keys);
                ui.table_next_column();
                if ui.button(format!("Remove##extra {index}")) {
                    remove = Some(index);
                }
            }
        }
    }
    if let Some(index) = remove {
        form.extras.remove(index);
        changed = true;
    }
    if ui.button("Add extra key") {
        form.extras.push(ExtraForm {
            label: String::new(),
            line: KeyLine::Reset,
            key: String::new(),
        });
        changed = true;
    }

    ui.separator_with_text("Layout of the window");
    ui.text_disabled(
        "The labels of each line of the window, apart by spaces; empty: as the matrix.",
    );
    let lines = form.layout.lines().count().clamp(2, 10) as f32;
    let size = [-1.0, (lines + 1.0) * ui.text_line_height_with_spacing()];
    changed |= ui
        .input_text_multiline("##keypad layout", &mut form.layout, size)
        .build();
    if ui.button("From the matrix") {
        form.layout = form.matrix_layout();
        changed = true;
    }
    ui.same_line();
    if ui.button("As the matrix") {
        form.layout.clear();
        changed = true;
    }

    ui.separator_with_text("Options");
    changed |= ui.checkbox("Ghosting (no diodes: phantom keys)", &mut form.ghosting);
    label(ui, "Bounce");
    ui.set_next_item_width(panel::px(ui, 90.0));
    changed |= ui.input_text("##keypad bounce", &mut form.bounce).build();
    ui.same_line();
    ui.text_disabled("milliseconds after a press and a release; empty: none");
    changed
}

/// The form of a seven-segment display; returns whether a field changed.
pub fn display_fields(
    ui: &Ui,
    form: &mut DisplayForm,
    devices: &[DeviceChoice],
    preview: Preview<'_, Display7>,
) -> bool {
    let mut changed = false;
    label(ui, "Comment");
    ui.set_next_item_width(-1.0);
    changed |= ui
        .input_text("##display comment", &mut form.comment)
        .build();
    label(ui, "Digits");
    if let Some(digits) = count_field(ui, "##display digits", form.digits, MAX_DIGITS) {
        form.set_digits(digits);
        changed = true;
    }
    ui.same_line();
    ui.text_disabled("digit 0 on the left");

    ui.separator_with_text("Segments");
    label(ui, "Device");
    changed |= device_combo(ui, "##segments device", &mut form.segments, devices);
    let mut point = form.has_point();
    ui.same_line();
    if ui.checkbox("Decimal point", &mut point) {
        form.set_point(point);
        changed = true;
    }
    changed |= pin_fields(ui, "segments", &mut form.segments, devices, |segment| {
        ["a", "b", "c", "d", "e", "f", "g", "dp"]
            .get(segment)
            .map_or_else(|| segment.to_string(), |name| name.to_string())
    });
    label(ui, "Lit");
    changed |= level_combo(
        ui,
        "##segments level",
        &mut form.segment_high,
        "while the pin of the segment is low",
        "while the pin of the segment is high",
    );

    ui.separator_with_text("Digits");
    label(ui, "Selected by");
    let kinds = [
        "nothing: one digit, always lit",
        "one pin per digit",
        "a decoder",
    ];
    let mut index = match &form.digit_select {
        None => 0,
        Some(select) if select.kind == SelectKind::Pins => 1,
        Some(_) => 2,
    };
    ui.set_next_item_width(panel::px(ui, 280.0));
    if ui.combo_simple_string("##digits kind", &mut index, &kinds) {
        let address = form.segments.address;
        let digits = form.digits;
        form.digit_select = match index {
            0 => None,
            _ => {
                let mut select = form
                    .digit_select
                    .take()
                    .unwrap_or_else(|| SelectForm::new(address, digits));
                let kind = if index == 1 {
                    SelectKind::Pins
                } else {
                    SelectKind::Decoder
                };
                select.set_kind(kind, digits);
                Some(select)
            }
        };
        changed = true;
    }
    if let Some(select) = &mut form.digit_select {
        changed |= select_details(ui, "digits", select, "digit", devices);
    }

    ui.separator_with_text("Look");
    label(ui, "Groups");
    ui.set_next_item_width(panel::px(ui, 120.0));
    changed |= ui.input_text("##display groups", &mut form.groups).build();
    ui.same_line();
    ui.text_disabled("digits of each group, e.g. 4 2; empty: one group");
    label(ui, "Colour");
    let names = ["Red", "Green", "Yellow", "Blue"];
    let mut index = COLORS
        .iter()
        .position(|(color, _)| *color == form.color)
        .unwrap_or(0);
    ui.set_next_item_width(panel::px(ui, 120.0));
    if ui.combo_simple_string("##display colour", &mut index, &names) {
        form.color = COLORS[index].0;
        changed = true;
    }
    ui.separator_with_text("Preview");
    if preview_note(ui, &preview)
        && let Some(display) = preview.item
    {
        display7_window::draw_preview(ui, display);
    }
    changed
}
