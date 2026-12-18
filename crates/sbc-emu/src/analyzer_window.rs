//! The logic analyser's window (specification, section 9.6): the state and
//! the trigger, the channels, the lanes with the waveforms on a time axis,
//! two cursors, and the export to a VCD file. What it shows is computed by
//! `analyzer_view`; the analyser itself is `sbc_core::debugger::analyzer`.

use std::path::{Path, PathBuf};

use dear_imgui_rs::{MouseButton, TreeNodeFlags, Ui, WindowFlags, WindowKey};
use sbc_core::address::AddressRange;
use sbc_core::bus::ItemId;
use sbc_core::debugger::analyzer::{Cause, Entry, Recording, State, What, write_vcd};
use sbc_core::debugger::{Edge, WatchKind, disassemble};
use sbc_core::formats::Labels;

use crate::analyzer_settings::{
    AfterUnit, AnalyzerSettings, DeviceWithPins, SavedLane, SavedPin, TriggerForm, TriggerKind,
    access_name,
};
use crate::analyzer_view::{
    Lane, PinKey, Source, TimeView, Units, accesses, bus_text, entry_near, format_cycles,
    format_span, members, next_change, ports, previous_change, sync_lanes, ticks, value_at, waves,
};
use crate::layout::Options;
use crate::panel;
use crate::session::Session;

/// Width of the column of lane names.
pub const NAME_WIDTH: f32 = 130.0;
/// Least space between two ticks of the time axis.
const TICK_SPACING: f32 = 90.0;
/// Cycles per pixel when the window opens: about 70 ms in the window at
/// 6 MHz.
const START_PER_PIXEL: f64 = 500.0;
/// Title of the export window.
const EXPORT_TITLE: &str = "Export the recording to VCD";

/// The waveform of a pin, and a bar where it changes more than once in a
/// pixel.
pub const WAVE_COLOR: [f32; 4] = [0.3, 0.9, 0.45, 1.0];
pub const BUSY_COLOR: [f32; 4] = [0.3, 0.9, 0.45, 0.55];
const BUS_COLOR: [f32; 4] = [0.45, 0.8, 1.0, 1.0];
const WRITE_COLOR: [f32; 4] = [1.0, 0.7, 0.3, 1.0];
const READ_COLOR: [f32; 4] = [0.55, 0.7, 1.0, 1.0];
const TRIGGER_COLOR: [f32; 4] = [1.0, 0.3, 0.3, 1.0];
const CURSOR_COLORS: [[f32; 4]; 2] = [[1.0, 0.9, 0.3, 1.0], [0.9, 0.5, 1.0, 1.0]];
const GRID_COLOR: [f32; 4] = [0.55, 0.55, 0.6, 0.18];
const DIM_COLOR: [f32; 4] = [0.6, 0.6, 0.65, 1.0];
const TEXT_COLOR: [f32; 4] = [0.9, 0.9, 0.92, 1.0];
const ERROR_COLOR: [f32; 4] = [1.0, 0.4, 0.4, 1.0];
const LANE_BACKGROUND: [f32; 4] = [1.0, 1.0, 1.0, 0.035];

/// The buffer sizes offered: entries and the text.
const CAPACITIES: [(usize, &str); 5] = [
    (1 << 16, "64 K changes (1 MB)"),
    (1 << 18, "256 K changes (4 MB)"),
    (1 << 20, "1 M changes (16 MB)"),
    (1 << 22, "4 M changes (64 MB)"),
    (1 << 24, "16 M changes (256 MB)"),
];

/// A short name of a device for the lanes: `VIA $8000` for
/// `6522 VIA ($8000-$800F)`.
pub fn short_device(device: &str) -> String {
    let (name, range) = device.split_once(" (").unwrap_or((device, ""));
    let name = name.rsplit(' ').next().unwrap_or(name);
    let start = range.split('-').next().unwrap_or("");
    if start.is_empty() {
        name.to_string()
    } else {
        format!("{name} {start}")
    }
}

/// What can be added as a lane: a port of a device as a bus, or a pin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaneChoice {
    /// The text of the list, e.g. `PA (bus) - 6522 VIA ($8000-$800F)`.
    pub label: String,
    /// The lane.
    pub lane: Lane,
}

/// The lanes that can be added for `devices`: per device its ports as buses,
/// then its pins.
pub fn lane_choices(devices: &[DeviceWithPins]) -> Vec<LaneChoice> {
    let mut choices = Vec::new();
    for (item, device, pins) in devices {
        for (name, port) in ports(pins) {
            choices.push(LaneChoice {
                label: format!("{name} (bus of {} pins) - {device}", port.len()),
                lane: Lane::Bus {
                    name,
                    pins: port
                        .into_iter()
                        .map(|pin| PinKey { item: *item, pin })
                        .collect(),
                },
            });
        }
        for pin in pins.iter() {
            choices.push(LaneChoice {
                label: format!("{pin} - {device}"),
                lane: Lane::Pin(PinKey {
                    item: *item,
                    pin: pin.to_string(),
                }),
            });
        }
    }
    choices
}

/// All pins of `devices` as saved pins, for the trigger's fields.
pub fn all_pins(devices: &[DeviceWithPins]) -> Vec<SavedPin> {
    devices
        .iter()
        .flat_map(|(_, device, pins)| {
            pins.iter().map(move |pin| SavedPin {
                device: device.clone(),
                pin: pin.to_string(),
            })
        })
        .collect()
}

/// The text of a saved pin in a list, e.g. `PA0 - VIA $8000`.
fn pin_label(pin: &SavedPin) -> String {
    format!("{} - {}", pin.pin, short_device(&pin.device))
}

/// The state of the analyser for people, and its colour.
pub fn state_text(state: State) -> (String, [f32; 4]) {
    match state {
        State::Recording => ("Recording".to_string(), WAVE_COLOR),
        State::Armed => (
            "Armed: waiting for the trigger".to_string(),
            CURSOR_COLORS[0],
        ),
        State::Triggered { at, end } => (
            format!("Triggered at cycle {at}: recording until cycle {end}"),
            TRIGGER_COLOR,
        ),
        State::Complete(capture) if capture.full => (
            format!(
                "Complete: the buffer is full (trigger at cycle {})",
                capture.trigger
            ),
            TRIGGER_COLOR,
        ),
        State::Complete(capture) => (
            format!("Complete: trigger at cycle {}", capture.trigger),
            TRIGGER_COLOR,
        ),
    }
}

/// The place of `pc` for people: `$0205 _KBD`, `$0208 _KBD+3` (the nearest
/// label up to 256 bytes below) or `$0205`.
pub fn place(pc: u16, labels: &Labels) -> String {
    if let Some(name) = labels.name_at(pc) {
        return format!("${pc:04X} {name}");
    }
    let nearest = labels
        .iter()
        .filter(|(address, _)| *address <= pc && pc - *address < 0x100)
        .max_by_key(|(address, _)| *address);
    match nearest {
        Some((address, name)) => format!("${pc:04X} {name}+{}", pc - address),
        None => format!("${pc:04X}"),
    }
}

/// The instruction at `pc` with its place, e.g. `STA $8001 at $0205 _KBD`.
fn instruction_at(session: &Session, pc: u16) -> String {
    let machine = session.machine();
    let bus = machine.bus();
    let instruction = disassemble(machine.cpu().kind(), pc, |address| bus.peek(address));
    let labels = session.labels();
    format!("{} at {}", instruction.text(labels), place(pc, labels))
}

/// What a recorded change of a pin was caused by, for its tooltip.
fn cause_text(session: &Session, entry: &Entry, cause: Cause) -> String {
    let instruction = instruction_at(session, entry.pc);
    match cause {
        Cause::Program => format!("by the program: {instruction}"),
        Cause::Device => format!("by the device, during {instruction}"),
        Cause::Outside => format!("from outside (a window or RES), before {instruction}"),
        Cause::Generator => format!("by the pattern generator, during {instruction}"),
        Cause::Keypad => format!("by a keypad, after {instruction}"),
    }
}

/// A register access as text in its lane: `W1=41` (register 1 of the
/// device written with `$41`), `RD=80`.
pub fn access_label(entry: &Entry, range: AddressRange) -> String {
    match entry.what {
        What::Write { address, value } => {
            format!("W{:X}={value:02X}", address.wrapping_sub(range.start()))
        }
        What::Read { address, value } => {
            format!("R{:X}={value:02X}", address.wrapping_sub(range.start()))
        }
        What::Pin { .. } => String::new(),
    }
}

/// What is done to a lane from its menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LaneAction {
    Up(usize),
    Down(usize),
    Remove(usize),
    Split(usize),
}

/// The window and what it keeps between frames.
pub struct AnalyzerWindow {
    /// Whether the window is shown.
    pub open: bool,
    key: WindowKey,
    lanes: Vec<Lane>,
    selected: Option<usize>,
    view: TimeView,
    /// The view follows the end of the recording while it grows.
    follow: bool,
    units: Units,
    cursors: [Option<u64>; 2],
    trigger: TriggerForm,
    /// The choices of the fields: the lane to add, the device whose
    /// registers to add, the edge, the pin and level of a pattern.
    add_choice: usize,
    register_choice: usize,
    edge_kind: Edge,
    pattern_choice: usize,
    pattern_low: bool,
    /// The last message (an error, or what was exported).
    message: Option<(String, bool)>,
    export_path: String,
    show_export: bool,
    /// The left mouse button moved the view since it was pressed.
    dragged: bool,
    /// The cycle where the menu of the lanes was opened.
    menu_cycle: u64,
    /// The capture was complete in the last frame.
    was_complete: bool,
    /// Channels in the last frame: a new one opens the window.
    channel_count: usize,
    /// Where the tests put the window.
    #[cfg(test)]
    placement: Option<[[f32; 2]; 2]>,
}

impl AnalyzerWindow {
    /// Keeps *Follow* and the file to export to.
    pub fn save_options(&self, options: &mut Options) {
        options.set_flag("analyzer.follow", self.follow);
        options.set("analyzer.export", &self.export_path);
    }

    /// Takes them back.
    pub fn load_options(&mut self, options: &Options) {
        if let Some(follow) = options.flag("analyzer.follow") {
            self.follow = follow;
        }
        if let Some(path) = options.get("analyzer.export") {
            self.export_path = path.to_string();
        }
    }

    /// The window, exporting next to the configuration file `config`.
    pub fn new(config: &Path) -> Self {
        let stem = config
            .file_stem()
            .map_or_else(|| "analyser".into(), |stem| stem.to_string_lossy());
        let dir = config.parent().unwrap_or(Path::new(""));
        Self {
            open: false,
            key: panel::key("analyzer", "Logic analyser"),
            lanes: Vec::new(),
            selected: None,
            view: TimeView {
                start: 0.0,
                per_pixel: START_PER_PIXEL,
            },
            follow: true,
            units: Units::Cycles,
            cursors: [None; 2],
            trigger: TriggerForm::default(),
            add_choice: 0,
            register_choice: 0,
            edge_kind: Edge::Rising,
            pattern_choice: 0,
            pattern_low: false,
            message: None,
            export_path: dir
                .join(format!("{stem}-analyser.vcd"))
                .display()
                .to_string(),
            show_export: false,
            dragged: false,
            menu_cycle: 0,
            was_complete: false,
            channel_count: 0,
            #[cfg(test)]
            placement: None,
        }
    }

    /// Its identity in the layout.
    pub fn key(&self) -> &WindowKey {
        &self.key
    }

    /// Takes saved settings: records their channels and devices (those the
    /// machine has) and shows their lanes.
    pub fn load(&mut self, settings: &AnalyzerSettings, session: &mut Session) {
        let devices = session.devices_with_pins();
        let all = session.devices();
        {
            let (analyzer, machine) = session.analyzer_and_machine();
            analyzer.set_capacity(machine, settings.capacity);
        }
        for lane in &settings.lanes {
            let lane = match lane {
                SavedLane::Pin(pin) => pin.find(&devices).map(Lane::Pin),
                SavedLane::Bus { name, device, pins } => {
                    let pins: Vec<PinKey> = pins
                        .iter()
                        .filter_map(|pin| {
                            SavedPin {
                                device: device.clone(),
                                pin: pin.clone(),
                            }
                            .find(&devices)
                        })
                        .collect();
                    (!pins.is_empty()).then(|| Lane::Bus {
                        name: name.clone(),
                        pins,
                    })
                }
                SavedLane::Registers(device) => all
                    .iter()
                    .find(|(_, found)| found == device)
                    .map(|(item, _)| Lane::Registers(*item)),
            };
            let Some(lane) = lane else {
                continue;
            };
            self.record(session, &lane);
            self.lanes.push(lane);
        }
        self.units = settings.units;
        self.trigger = settings.trigger.clone();
    }

    /// The settings to save.
    pub fn settings(&self, session: &Session) -> AnalyzerSettings {
        let analyzer = session.debugger().analyzer();
        let registers: Vec<(ItemId, String)> = analyzer
            .register_devices()
            .iter()
            .map(|device| (device.item, device.device.clone()))
            .collect();
        AnalyzerSettings {
            capacity: analyzer.capacity(),
            units: self.units,
            lanes: AnalyzerSettings::saved_lanes(
                &self.lanes,
                &session.devices_with_pins(),
                &registers,
            ),
            trigger: self.trigger.clone(),
        }
    }

    /// Records the pins or the registers of `lane` in the analyser.
    fn record(&self, session: &mut Session, lane: &Lane) {
        match lane {
            Lane::Registers(item) => {
                let (analyzer, machine) = session.analyzer_and_machine();
                let _ = analyzer.add_register_device(machine, *item);
            }
            _ => {
                for pin in lane.pins() {
                    let _ = session.record_pin(pin.item, &pin.pin, true);
                }
            }
        }
    }

    /// Draws the window (if open); a channel added elsewhere (in a device's
    /// window) opens it.
    pub fn draw(&mut self, ui: &Ui, session: &mut Session) {
        let analyzer = session.debugger().analyzer();
        sync_lanes(
            &mut self.lanes,
            analyzer.channels(),
            analyzer.register_devices(),
        );
        let channels = analyzer.channels().len() + analyzer.register_devices().len();
        if channels > self.channel_count {
            self.open = true;
        }
        self.channel_count = channels;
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
        self.toolbar(ui, session);
        if let Some((message, error)) = &self.message {
            let color = if *error { ERROR_COLOR } else { DIM_COLOR };
            ui.text_colored(color, message);
        }
        if ui.collapsing_header("Channels", TreeNodeFlags::NONE) {
            self.channels(ui, session);
        }
        if ui.collapsing_header("Trigger", TreeNodeFlags::NONE) {
            self.trigger_fields(ui, session);
        }
        self.lanes_area(ui, session);
        self.export(ui, session);
    }

    /// The state, the trigger and view buttons.
    fn toolbar(&mut self, ui: &Ui, session: &mut Session) {
        let analyzer = session.debugger().analyzer();
        let state = analyzer.state();
        let recording = analyzer.recording();
        let span = (recording.start(), recording.end());
        let (text, color) = state_text(state);
        ui.text_colored(color, text);
        ui.same_line();
        ui.text_disabled(format!(
            "{} of {} entries, cycles {}-{}",
            recording.entries().len(),
            recording.capacity(),
            span.0,
            span.1
        ));

        let can_arm = self.trigger.kind != TriggerKind::None;
        {
            let _disabled = ui.begin_disabled_with_cond(!can_arm);
            if ui.button("Arm") {
                self.arm(session);
            }
        }
        if ui.is_item_hovered() {
            ui.tooltip_text(if can_arm {
                "Wait for the trigger set below"
            } else {
                "Choose a trigger below first"
            });
        }
        ui.same_line();
        {
            let armed = matches!(state, State::Armed | State::Triggered { .. });
            let _disabled = ui.begin_disabled_with_cond(!armed);
            if ui.button("Disarm") {
                session.analyzer_and_machine().0.disarm();
            }
        }
        ui.same_line();
        if ui.button("Clear") {
            let (analyzer, machine) = session.analyzer_and_machine();
            analyzer.restart(machine);
            self.cursors = [None; 2];
            self.follow = true;
        }
        if ui.is_item_hovered() {
            ui.tooltip_text("Drop the recording and start a new one");
        }
        ui.same_line();
        if ui.button("Export VCD...") {
            self.show_export = true;
        }

        let width = ui.content_region_avail()[0] - panel::px(ui, NAME_WIDTH);
        let center = f64::from(width.max(1.0)) / 2.0;
        if ui.button(" - ") {
            self.view.zoom(0.5, center);
            self.follow = false;
        }
        ui.same_line();
        if ui.button(" + ") {
            self.view.zoom(2.0, center);
            self.follow = false;
        }
        ui.same_line();
        if ui.button("Fit") {
            self.fit(span, width);
        }
        ui.same_line();
        ui.checkbox("Follow", &mut self.follow);
        if ui.is_item_hovered() {
            ui.tooltip_text("Keep the newest changes in view while recording");
        }
        ui.same_line();
        ui.set_next_item_width(panel::px(ui, 80.0));
        let mut units = usize::from(self.units == Units::Time);
        if ui.combo_simple_string("##units", &mut units, &["cycles", "time"]) {
            self.units = if units == 1 {
                Units::Time
            } else {
                Units::Cycles
            };
        }
        ui.same_line();
        let source = self
            .selected
            .and_then(|index| self.lanes.get(index))
            .cloned();
        let _disabled = ui.begin_disabled_with_cond(source.is_none());
        let mut jump = None;
        if ui.button("< Edge") {
            jump = Some(false);
        }
        ui.same_line();
        if ui.button("Edge >") {
            jump = Some(true);
        }
        if ui.is_item_hovered() {
            ui.tooltip_text("Move cursor A to the next change of the selected lane");
        }
        if let (Some(forward), Some(lane)) = (jump, source) {
            self.jump(session, &lane, forward, width);
        }
    }

    /// Sets the trigger of the form and arms it.
    fn arm(&mut self, session: &mut Session) {
        let devices = session.devices_with_pins();
        let clock_hz = session.clock_hz();
        let trigger = self
            .trigger
            .trigger(&devices, session.machine(), session.labels(), clock_hz);
        self.message = match trigger {
            Err(message) => Some((message, true)),
            Ok(None) => Some(("Choose a trigger first".to_string(), true)),
            Ok(Some(trigger)) => {
                let (analyzer, machine) = session.analyzer_and_machine();
                match analyzer.set_trigger(Some(trigger)) {
                    Ok(()) => {
                        analyzer.arm(machine);
                        self.follow = true;
                        None
                    }
                    Err(error) => Some((error.to_string(), true)),
                }
            }
        };
    }

    /// Fits the recording from cycle `span.0` to `span.1` into `width`
    /// pixels.
    fn fit(&mut self, span: (u64, u64), width: f32) {
        self.view = TimeView::fit(span.0, span.1, f64::from(width.max(1.0)));
        self.follow = false;
    }

    /// Moves cursor A to the next (`forward`) or previous change of `lane`
    /// and brings it into view.
    fn jump(&mut self, session: &Session, lane: &Lane, forward: bool, width: f32) {
        let analyzer = session.debugger().analyzer();
        let recording = analyzer.recording();
        let from = self.cursors[0]
            .unwrap_or_else(|| self.view.cycle_at(f64::from(width) / 2.0).max(0.0) as u64);
        let found_members = members(lane, recording);
        let source = match lane {
            Lane::Registers(item) => {
                let Some(range) = device_range(analyzer, *item) else {
                    return;
                };
                Source::Accesses(range)
            }
            _ => Source::Pins(&found_members),
        };
        let found = if forward {
            next_change(recording, source, from)
        } else {
            previous_change(recording, source, from)
        };
        if let Some(cycle) = found {
            self.cursors[0] = Some(cycle);
            let x = self.view.x(cycle as f64);
            if !(0.0..f64::from(width)).contains(&x) {
                self.view.start = cycle as f64 - f64::from(width) / 2.0 * self.view.per_pixel;
            }
            self.follow = false;
        }
    }

    /// Adding channels and devices, the size of the buffer.
    fn channels(&mut self, ui: &Ui, session: &mut Session) {
        let devices = session.devices_with_pins();
        let choices = lane_choices(&devices);
        if choices.is_empty() {
            ui.text_disabled("No device with pins");
        } else {
            self.add_choice = self.add_choice.min(choices.len() - 1);
            let labels: Vec<&str> = choices.iter().map(|choice| choice.label.as_str()).collect();
            ui.set_next_item_width(panel::px(ui, 300.0));
            ui.combo_simple_string("##add lane", &mut self.add_choice, &labels);
            ui.same_line();
            if ui.button("Add##lane") {
                let lane = choices[self.add_choice].lane.clone();
                if let Lane::Bus { pins, .. } = &lane {
                    // The pins move into the bus.
                    for lane in &mut self.lanes {
                        if let Lane::Bus { pins: others, .. } = lane {
                            others.retain(|pin| !pins.contains(pin));
                        }
                    }
                    self.lanes.retain(|other| match other {
                        Lane::Pin(pin) => !pins.contains(pin),
                        Lane::Bus { pins, .. } => !pins.is_empty(),
                        Lane::Registers(_) => true,
                    });
                    self.lanes.push(lane.clone());
                }
                self.record(session, &lane);
            }
        }
        let all = session.devices();
        if !all.is_empty() {
            self.register_choice = self.register_choice.min(all.len() - 1);
            let labels: Vec<&str> = all.iter().map(|(_, device)| device.as_str()).collect();
            ui.set_next_item_width(panel::px(ui, 300.0));
            ui.combo_simple_string("##add registers", &mut self.register_choice, &labels);
            ui.same_line();
            if ui.button("Add registers") {
                let item = all[self.register_choice].0;
                self.record(session, &Lane::Registers(item));
            }
        }
        let (analyzer, machine) = session.analyzer_and_machine();
        let mut capacity = CAPACITIES
            .iter()
            .position(|(size, _)| *size >= analyzer.capacity())
            .unwrap_or(CAPACITIES.len() - 1);
        ui.set_next_item_width(panel::px(ui, 300.0));
        let names: Vec<&str> = CAPACITIES.iter().map(|(_, name)| *name).collect();
        if ui.combo_simple_string("Buffer", &mut capacity, &names) {
            analyzer.set_capacity(machine, CAPACITIES[capacity].0);
        }
        ui.text_disabled(
            "Pins are also added from the menu of a pin in the device windows (right click).",
        );
        ui.text_disabled("Right-click the name of a lane to move or remove it.");
    }

    /// The fields of the trigger.
    fn trigger_fields(&mut self, ui: &Ui, session: &Session) {
        let form = &mut self.trigger;
        for (kind, name) in [
            (TriggerKind::None, "None"),
            (TriggerKind::Pins, "Pins"),
            (TriggerKind::Access, "Register access"),
        ] {
            if ui.radio_button(name, form.kind == kind) {
                form.kind = kind;
            }
            ui.same_line();
        }
        ui.new_line();
        let pins = all_pins(&session.devices_with_pins());
        match form.kind {
            TriggerKind::None => {
                ui.text_disabled("Without a trigger the analyser records all the time.");
            }
            TriggerKind::Pins => {
                // The edge.
                let mut labels = vec!["(no edge)".to_string()];
                labels.extend(pins.iter().map(pin_label));
                let mut chosen = form
                    .edge
                    .as_ref()
                    .and_then(|(pin, _)| pins.iter().position(|found| found == pin))
                    .map_or(0, |position| position + 1);
                ui.text("Edge   ");
                ui.same_line();
                ui.set_next_item_width(panel::px(ui, 200.0));
                if ui.combo_simple_string("##edge pin", &mut chosen, &labels) {
                    form.edge = (chosen > 0).then(|| (pins[chosen - 1].clone(), self.edge_kind));
                }
                ui.same_line();
                ui.set_next_item_width(panel::px(ui, 110.0));
                let mut edge = Edge::ALL
                    .iter()
                    .position(|edge| *edge == self.edge_kind)
                    .unwrap_or(0);
                if ui.combo_simple_string("##edge kind", &mut edge, &Edge::ALL.map(Edge::name)) {
                    self.edge_kind = Edge::ALL[edge];
                    if let Some((_, kind)) = &mut form.edge {
                        *kind = self.edge_kind;
                    }
                }
                // The pattern.
                ui.text("Pattern");
                let mut remove = None;
                for (index, (pin, high)) in form.pattern.iter().enumerate() {
                    ui.same_line();
                    ui.text(format!("{} = {}", pin_label(pin), u8::from(*high)));
                    ui.same_line();
                    if ui.small_button(format!("x##pattern {index}")) {
                        remove = Some(index);
                    }
                }
                if let Some(index) = remove {
                    form.pattern.remove(index);
                }
                if !pins.is_empty() {
                    self.pattern_choice = self.pattern_choice.min(pins.len() - 1);
                    let labels: Vec<String> = pins.iter().map(pin_label).collect();
                    ui.set_next_item_width(panel::px(ui, 200.0));
                    ui.combo_simple_string("##pattern pin", &mut self.pattern_choice, &labels);
                    ui.same_line();
                    ui.set_next_item_width(panel::px(ui, 60.0));
                    let mut level = usize::from(!self.pattern_low);
                    if ui.combo_simple_string("##pattern level", &mut level, &["0", "1"]) {
                        self.pattern_low = level == 0;
                    }
                    ui.same_line();
                    if ui.button("Add to pattern") {
                        let pin = pins[self.pattern_choice].clone();
                        form.pattern.retain(|(other, _)| *other != pin);
                        form.pattern.push((pin, !self.pattern_low));
                    }
                }
                ui.text_disabled(
                    "The edge fires while the pattern holds; a pattern alone fires when it becomes true.",
                );
            }
            TriggerKind::Access => {
                ui.text("Address");
                ui.same_line();
                ui.set_next_item_width(panel::px(ui, 140.0));
                {
                    let _values = panel::values_font(ui);
                    ui.input_text("##trigger address", &mut form.address)
                        .hint("$8001 or a label")
                        .build();
                }
                ui.same_line();
                let kinds = [WatchKind::Write, WatchKind::Read, WatchKind::Access];
                let mut kind = kinds
                    .iter()
                    .position(|kind| *kind == form.access)
                    .unwrap_or(0);
                ui.set_next_item_width(panel::px(ui, 120.0));
                if ui.combo_simple_string("##trigger access", &mut kind, &kinds.map(access_name)) {
                    form.access = kinds[kind];
                }
                ui.same_line();
                ui.text("Value");
                ui.same_line();
                ui.set_next_item_width(panel::px(ui, 60.0));
                let _values = panel::values_font(ui);
                ui.input_text("##trigger value", &mut form.value)
                    .hint("any")
                    .build();
            }
        }
        if form.kind != TriggerKind::None {
            ui.text("Record after the trigger");
            ui.same_line();
            ui.set_next_item_width(panel::px(ui, 80.0));
            ui.input_text("##after", &mut form.after).build();
            ui.same_line();
            let mut unit = AfterUnit::ALL
                .iter()
                .position(|unit| *unit == form.unit)
                .unwrap_or(0);
            ui.set_next_item_width(panel::px(ui, 80.0));
            if ui.combo_simple_string(
                "##after unit",
                &mut unit,
                &AfterUnit::ALL.map(AfterUnit::name),
            ) {
                form.unit = AfterUnit::ALL[unit];
            }
            ui.same_line();
            ui.checkbox("Stop the program then", &mut form.stop);
            ui.text_disabled("Arm takes the trigger as set here.");
        }
    }

    /// The time axis and the lanes; the cursors below.
    fn lanes_area(&mut self, ui: &Ui, session: &mut Session) {
        // The time axis, the lanes and the cursors in the font of the
        // values (their menus in that of the texts).
        let _values = panel::values_font(ui);
        let name_width = panel::px(ui, NAME_WIDTH);
        let lane_height = (ui.text_line_height() * 1.8).round();
        let ruler_height = ui.text_line_height() + panel::px(ui, 8.0);
        let [width, height] = ui.content_region_avail();
        let wave_width = (width - name_width).max(1.0);
        let status_height = ui.frame_height_with_spacing();
        let clock_hz = session.clock_hz();

        // The view.
        let analyzer = session.debugger().analyzer();
        let recording = analyzer.recording();
        let complete = matches!(analyzer.state(), State::Complete(_));
        if complete && !self.was_complete {
            self.fit((recording.start(), recording.end()), wave_width);
        } else if self.follow {
            self.view = self.view.ending_at(recording.end(), f64::from(wave_width));
        }
        self.was_complete = complete;
        let reference = recording.trigger().unwrap_or(recording.start());
        let view = self.view;
        let tick_list = ticks(
            &view,
            f64::from(wave_width),
            reference,
            self.units,
            clock_hz,
            f64::from(panel::px(ui, TICK_SPACING)),
        );

        // The time axis.
        let origin = ui.cursor_screen_pos();
        ui.dummy([width, ruler_height]);
        let x0 = origin[0] + name_width;
        ui.with_window_draw_list(|draw| {
            draw.with_clip_rect(
                [x0, origin[1]],
                [x0 + wave_width, origin[1] + ruler_height],
                || {
                    for tick in &tick_list {
                        let x = x0 + tick.x as f32;
                        draw.add_line(
                            [x, origin[1] + ruler_height - 5.0],
                            [x, origin[1] + ruler_height],
                            DIM_COLOR,
                        )
                        .build();
                        draw.add_text([x + 2.0, origin[1]], DIM_COLOR, &tick.label);
                    }
                    let flag = |cycle: u64, color: [f32; 4], text: &str| {
                        let x = x0 + view.x(cycle as f64) as f32;
                        draw.add_rect(
                            [x, origin[1] + 1.0],
                            [
                                x + ui.calc_text_size(text)[0] + 4.0,
                                origin[1] + ruler_height - 2.0,
                            ],
                            color,
                        )
                        .filled(true)
                        .build();
                        draw.add_text([x + 2.0, origin[1] + 1.0], [0.0, 0.0, 0.0, 1.0], text);
                    };
                    if let Some(trigger) = recording.trigger() {
                        flag(trigger, TRIGGER_COLOR, "T");
                    }
                    for (index, cursor) in self.cursors.iter().enumerate() {
                        if let Some(cycle) = cursor {
                            flag(*cycle, CURSOR_COLORS[index], ["A", "B"][index]);
                        }
                    }
                },
            );
        });
        ui.with_window_draw_list(|draw| {
            draw.add_text(
                [origin[0], origin[1]],
                DIM_COLOR,
                match self.units {
                    Units::Cycles => "cycles",
                    Units::Time => "time",
                },
            );
        });

        // The lanes.
        let child_height = (height - ruler_height - status_height).max(lane_height);
        let mut actions = Vec::new();
        ui.child_window("##lanes")
            .size([0.0, child_height])
            .flags(WindowFlags::NO_SCROLL_WITH_MOUSE)
            .build(|| {
                self.draw_lanes(
                    ui,
                    session,
                    LaneGeometry {
                        name_width,
                        wave_width,
                        lane_height,
                    },
                    &tick_list,
                    &mut actions,
                );
            });
        for action in actions {
            self.apply(session, action);
        }

        // The cursors.
        let span = |cycle: u64| format_span(cycle as i64 - reference as i64, clock_hz);
        let origin_name = if session
            .debugger()
            .analyzer()
            .recording()
            .trigger()
            .is_some()
        {
            "trigger"
        } else {
            "start"
        };
        match self.cursors {
            [None, None] => {
                ui.text_disabled("Click: cursor A, Shift+click: cursor B, drag: move, wheel: zoom")
            }
            [a, b] => {
                let mut parts = Vec::new();
                for (name, cursor) in [("A", a), ("B", b)] {
                    if let Some(cycle) = cursor {
                        parts.push(format!(
                            "{name}: cycle {cycle} ({} from the {origin_name})",
                            span(cycle)
                        ));
                    }
                }
                if let (Some(a), Some(b)) = (a, b) {
                    parts.push(format!(
                        "B - A: {}",
                        format_span(b as i64 - a as i64, clock_hz)
                    ));
                }
                ui.text(parts.join("    "));
            }
        }
    }

    /// The names and waveforms of the lanes, inside their child window.
    fn draw_lanes(
        &mut self,
        ui: &Ui,
        session: &Session,
        geometry: LaneGeometry,
        tick_list: &[crate::analyzer_view::Tick],
        actions: &mut Vec<LaneAction>,
    ) {
        let LaneGeometry {
            name_width,
            wave_width,
            lane_height,
        } = geometry;
        let analyzer = session.debugger().analyzer();
        let recording = analyzer.recording();
        let top = ui.cursor_screen_pos();
        let visible = ui.content_region_avail()[1];
        let total_height = (self.lanes.len() as f32 * lane_height)
            .max(visible - 2.0)
            .max(1.0);
        let x0 = top[0] + name_width;
        let view = self.view;
        let devices = session.devices_with_pins();

        // The names, with their menus.
        for (index, lane) in self.lanes.iter().enumerate() {
            let y = top[1] + index as f32 * lane_height;
            ui.set_cursor_screen_pos([top[0], y]);
            if ui
                .selectable_config(format!("##lane {index}"))
                .selected(self.selected == Some(index))
                .size([name_width - 6.0, lane_height - 2.0])
                .build()
            {
                self.selected = Some(index);
            }
            let (name, device) = lane_name(lane, &devices, analyzer.register_devices());
            if ui.is_item_hovered() {
                ui.tooltip_text(format!("{name} of {device}"));
            }
            ui.with_window_draw_list(|draw| {
                let clip = ([top[0], y], [top[0] + name_width - 6.0, y + lane_height]);
                draw.with_clip_rect(clip.0, clip.1, || {
                    let text_y = y + (lane_height - ui.text_line_height()) / 2.0;
                    draw.add_text([top[0] + 4.0, text_y], TEXT_COLOR, &name);
                    let offset = ui.calc_text_size(&name)[0] + 10.0;
                    draw.add_text(
                        [top[0] + 4.0 + offset, text_y],
                        DIM_COLOR,
                        short_device(&device),
                    );
                });
            });
            if let Some(_menu) =
                ui.begin_popup_context_item_with_label(Some(&format!("lane menu {index}")))
            {
                let _text = panel::text_font(ui);
                if ui.menu_item_enabled_selected_no_shortcut("Move up", false, index > 0) {
                    actions.push(LaneAction::Up(index));
                }
                if ui.menu_item_enabled_selected_no_shortcut(
                    "Move down",
                    false,
                    index + 1 < self.lanes.len(),
                ) {
                    actions.push(LaneAction::Down(index));
                }
                if matches!(lane, Lane::Bus { .. }) && ui.menu_item("Show the pins one by one") {
                    actions.push(LaneAction::Split(index));
                }
                if ui.menu_item("Remove") {
                    actions.push(LaneAction::Remove(index));
                }
            }
        }

        // The canvas: one item for the mouse over the waveforms.
        ui.set_cursor_screen_pos([x0, top[1]]);
        let clicked = ui.invisible_button("##canvas", [wave_width, total_height]);
        let hovered = ui.is_item_hovered();
        let active = ui.is_item_active();
        let io = ui.io();
        let mouse = ui.mouse_pos();
        let mouse_x = f64::from(mouse[0] - x0);
        if hovered {
            let wheel = io.mouse_wheel();
            if wheel != 0.0 {
                self.view.zoom(1.25f64.powf(f64::from(wheel)), mouse_x);
                self.follow = false;
            }
        }
        if active && ui.is_mouse_dragging(MouseButton::Left) {
            let dx = io.mouse_delta()[0];
            if dx != 0.0 {
                self.view.pan(-f64::from(dx));
                self.follow = false;
            }
            self.dragged = true;
        }
        if clicked && !self.dragged {
            let cycle = view.cycle_at(mouse_x).round().max(0.0) as u64;
            let cursor = usize::from(io.key_shift());
            self.cursors[cursor] = Some(cycle);
        }
        if !active {
            self.dragged = false;
        }
        if hovered && ui.is_mouse_clicked(MouseButton::Right) {
            self.menu_cycle = view.cycle_at(mouse_x).round().max(0.0) as u64;
        }
        if let Some(_menu) = ui.begin_popup_context_item_with_label(Some("canvas menu")) {
            let _text = panel::text_font(ui);
            if ui.menu_item("Cursor A here") {
                self.cursors[0] = Some(self.menu_cycle);
            }
            if ui.menu_item("Cursor B here") {
                self.cursors[1] = Some(self.menu_cycle);
            }
            if ui.menu_item("Clear the cursors") {
                self.cursors = [None; 2];
            }
        }

        // The waveforms.
        let lane_members: Vec<Vec<Option<u16>>> = self
            .lanes
            .iter()
            .map(|lane| members(lane, recording))
            .collect();
        let wave_list = waves(recording, &lane_members, &view, f64::from(wave_width));
        let window_top = ui.window_pos()[1];
        let window_bottom = window_top + ui.window_size()[1];
        let from = x0 + view.x(recording.start() as f64).max(0.0) as f32;
        let to = x0 + view.x(recording.end() as f64).min(f64::from(wave_width)) as f32;
        let cursors = self.cursors;
        ui.with_window_draw_list(|draw| {
            draw.with_clip_rect([x0, window_top], [x0 + wave_width, window_bottom], || {
                for tick in tick_list {
                    let x = x0 + tick.x as f32;
                    draw.add_line([x, top[1]], [x, top[1] + total_height], GRID_COLOR)
                        .build();
                }
                for (index, lane) in self.lanes.iter().enumerate() {
                    let y = top[1] + index as f32 * lane_height;
                    if index % 2 == 0 {
                        draw.add_rect([x0, y], [x0 + wave_width, y + lane_height], LANE_BACKGROUND)
                            .filled(true)
                            .build();
                    }
                    let high = y + 4.0;
                    let low = y + lane_height - 4.0;
                    if to < from {
                        continue;
                    }
                    let wave = &wave_list[index];
                    let column_x = |column: i64| (x0 + column as f32 + 0.5).clamp(from, to);
                    match lane {
                        Lane::Pin(_) if lane_members[index][0].is_some() => {
                            let level_y = |value: u32| if value & 1 != 0 { high } else { low };
                            let mut value = wave.first;
                            let mut last = from;
                            for change in &wave.changes {
                                let x = column_x(change.column);
                                draw.add_line(
                                    [last, level_y(value)],
                                    [x, level_y(value)],
                                    WAVE_COLOR,
                                )
                                .thickness(1.5)
                                .build();
                                if change.busy {
                                    draw.add_rect([x - 1.0, high], [x + 1.0, low], BUSY_COLOR)
                                        .filled(true)
                                        .build();
                                } else {
                                    draw.add_line(
                                        [x, level_y(value)],
                                        [x, level_y(change.value)],
                                        WAVE_COLOR,
                                    )
                                    .thickness(1.5)
                                    .build();
                                }
                                value = change.value;
                                last = x;
                            }
                            draw.add_line([last, level_y(value)], [to, level_y(value)], WAVE_COLOR)
                                .thickness(1.5)
                                .build();
                        }
                        Lane::Bus { pins, .. } => {
                            let mut segments = vec![(from, wave.first, false)];
                            for change in &wave.changes {
                                segments.push((column_x(change.column), change.value, change.busy));
                            }
                            for (number, &(start, value, busy)) in segments.iter().enumerate() {
                                let end = segments.get(number + 1).map_or(to, |next| next.0);
                                if number > 0 {
                                    if busy {
                                        draw.add_rect(
                                            [start - 1.0, high],
                                            [start + 1.0, low],
                                            BUSY_COLOR,
                                        )
                                        .filled(true)
                                        .build();
                                    } else {
                                        draw.add_line(
                                            [start - 2.0, high],
                                            [start + 2.0, low],
                                            BUS_COLOR,
                                        )
                                        .build();
                                        draw.add_line(
                                            [start - 2.0, low],
                                            [start + 2.0, high],
                                            BUS_COLOR,
                                        )
                                        .build();
                                    }
                                }
                                let (left, right) = (start + 2.0, end - 2.0);
                                if right > left {
                                    draw.add_line([left, high], [right, high], BUS_COLOR)
                                        .build();
                                    draw.add_line([left, low], [right, low], BUS_COLOR).build();
                                }
                                let text = bus_text(value, pins.len());
                                let text_width = ui.calc_text_size(&text)[0];
                                if right - left > text_width + 6.0 {
                                    let x = ((left + right - text_width) / 2.0)
                                        .max(x0 + 2.0)
                                        .min(x0 + wave_width - text_width - 2.0)
                                        .max(left);
                                    let text_y = y + (lane_height - ui.text_line_height()) / 2.0;
                                    draw.add_text([x, text_y], TEXT_COLOR, &text);
                                }
                            }
                        }
                        Lane::Registers(item) => {
                            let Some(range) = device_range(analyzer, *item) else {
                                continue;
                            };
                            let marks = accesses(recording, range, &view, f64::from(wave_width));
                            for (number, mark) in marks.iter().enumerate() {
                                let x = x0 + mark.column as f32 + 0.5;
                                let color = if matches!(mark.entry.what, What::Write { .. }) {
                                    WRITE_COLOR
                                } else {
                                    READ_COLOR
                                };
                                let thickness = if mark.count > 1 { 3.0 } else { 1.5 };
                                draw.add_line([x, high], [x, low], color)
                                    .thickness(thickness)
                                    .build();
                                let label = access_label(&mark.entry, range);
                                let room = marks.get(number + 1).map_or(f32::MAX, |next| {
                                    next.column as f32 - mark.column as f32
                                });
                                if mark.count == 1 && room > ui.calc_text_size(&label)[0] + 8.0 {
                                    let text_y = y + (lane_height - ui.text_line_height()) / 2.0;
                                    draw.add_text([x + 3.0, text_y], color, &label);
                                }
                            }
                        }
                        Lane::Pin(_) => {
                            draw.add_text([x0 + 4.0, high], DIM_COLOR, "not recorded");
                        }
                    }
                }
                let line = |cycle: u64, color: [f32; 4]| {
                    let x = x0 + view.x(cycle as f64) as f32;
                    draw.add_line([x, top[1]], [x, top[1] + total_height], color)
                        .build();
                };
                if recording.start() > 0 {
                    line(recording.start(), DIM_COLOR);
                }
                if let Some(trigger) = recording.trigger() {
                    line(trigger, TRIGGER_COLOR);
                }
                for (index, cursor) in cursors.iter().enumerate() {
                    if let Some(cycle) = cursor {
                        line(*cycle, CURSOR_COLORS[index]);
                    }
                }
            });
        });

        // What is under the mouse.
        if hovered && !self.dragged {
            let row = ((mouse[1] - top[1]) / lane_height).floor();
            let lane = (row >= 0.0).then(|| self.lanes.get(row as usize)).flatten();
            let near = (view.cycle_at(mouse_x - 4.0), view.cycle_at(mouse_x + 4.0));
            let text = hover_text(
                session,
                recording,
                lane,
                lane.map(|_| lane_members[row as usize].as_slice()),
                view.cycle_at(mouse_x),
                near,
            );
            ui.tooltip_text(text);
        }
    }

    /// Carries out a choice in the menu of a lane.
    fn apply(&mut self, session: &mut Session, action: LaneAction) {
        match action {
            LaneAction::Up(index) if index > 0 && index < self.lanes.len() => {
                self.lanes.swap(index, index - 1);
            }
            LaneAction::Down(index) if index + 1 < self.lanes.len() => {
                self.lanes.swap(index, index + 1);
            }
            LaneAction::Split(index) if index < self.lanes.len() => {
                if let Lane::Bus { pins, .. } = self.lanes.remove(index) {
                    for (offset, pin) in pins.into_iter().enumerate() {
                        self.lanes.insert(index + offset, Lane::Pin(pin));
                    }
                }
            }
            LaneAction::Remove(index) if index < self.lanes.len() => {
                let lane = self.lanes.remove(index);
                match lane {
                    Lane::Registers(item) => {
                        let (analyzer, machine) = session.analyzer_and_machine();
                        analyzer.remove_register_device(machine, item);
                    }
                    _ => {
                        for pin in lane.pins() {
                            let _ = session.record_pin(pin.item, &pin.pin, false);
                        }
                    }
                }
                self.selected = None;
            }
            _ => {}
        }
    }

    /// The window of the export.
    fn export(&mut self, ui: &Ui, session: &Session) {
        if std::mem::take(&mut self.show_export) {
            ui.open_popup(EXPORT_TITLE);
        }
        let mut result = None;
        ui.modal_popup(EXPORT_TITLE, || {
            ui.text("File:");
            ui.set_next_item_width(panel::px(ui, 460.0));
            ui.input_text("##export path", &mut self.export_path)
                .build();
            if Path::new(self.export_path.trim()).exists() {
                ui.text_colored(CURSOR_COLORS[0], "The file exists: Save replaces it.");
            }
            ui.text_disabled("Value Change Dump for GTKWave or PulseView; time unit 1 ns.");
            if ui.button("Save") {
                let path = PathBuf::from(self.export_path.trim());
                let recording = session.debugger().analyzer().recording();
                result = Some(export_file(&path, recording, session.clock_hz()));
                ui.close_current_popup();
            }
            ui.same_line();
            if ui.button("Cancel") {
                ui.close_current_popup();
            }
        });
        if let Some(result) = result {
            self.message = Some(match result {
                Ok(text) => (text, false),
                Err(text) => (text, true),
            });
        }
    }
}

/// Sizes of the lanes.
#[derive(Debug, Clone, Copy)]
struct LaneGeometry {
    name_width: f32,
    wave_width: f32,
    lane_height: f32,
}

/// The addresses of the device added as `item` whose registers are
/// recorded.
fn device_range(analyzer: &sbc_core::debugger::Analyzer, item: ItemId) -> Option<AddressRange> {
    analyzer
        .register_devices()
        .iter()
        .find(|device| device.item == item)
        .and_then(|device| device.range)
}

/// The name of a lane and its device for people.
fn lane_name(
    lane: &Lane,
    devices: &[DeviceWithPins],
    registers: &[sbc_core::debugger::analyzer::RegisterDevice],
) -> (String, String) {
    let device_of = |item: ItemId| {
        devices
            .iter()
            .find(|(found, _, _)| *found == item)
            .map(|(_, device, _)| device.clone())
            .unwrap_or_default()
    };
    match lane {
        Lane::Pin(pin) => (pin.pin.clone(), device_of(pin.item)),
        Lane::Bus { name, pins } => (
            name.clone(),
            pins.first()
                .map(|pin| device_of(pin.item))
                .unwrap_or_default(),
        ),
        Lane::Registers(item) => (
            "Registers".to_string(),
            registers
                .iter()
                .find(|device| device.item == *item)
                .map(|device| device.device.clone())
                .unwrap_or_default(),
        ),
    }
}

/// The tooltip of the waveforms: the cycle under the mouse, the lane's
/// value there and the change (or access) nearest to it within `near`.
fn hover_text(
    session: &Session,
    recording: &Recording,
    lane: Option<&Lane>,
    lane_members: Option<&[Option<u16>]>,
    at: f64,
    near: (f64, f64),
) -> String {
    let clock_hz = session.clock_hz();
    let cycle = at.round().max(0.0) as u64;
    let (reference, origin) = match recording.trigger() {
        Some(trigger) => (trigger, "trigger"),
        None => (recording.start(), "start"),
    };
    let mut lines = vec![format!(
        "Cycle {cycle} ({} from the {origin})",
        format_span(cycle as i64 - reference as i64, clock_hz)
    )];
    if cycle < recording.start() || cycle > recording.end() {
        lines.push("Not recorded".to_string());
        return lines.join("\n");
    }
    let analyzer = session.debugger().analyzer();
    match (lane, lane_members) {
        (Some(Lane::Registers(item)), _) => {
            if let Some(range) = device_range(analyzer, *item)
                && let Some(entry) =
                    entry_near(recording, Source::Accesses(range), at, near.0, near.1)
            {
                let (verb, preposition, address, value) = match entry.what {
                    What::Write { address, value } => ("Write", "to", address, value),
                    What::Read { address, value } => ("Read", "from", address, value),
                    What::Pin { .. } => ("", "", 0, 0),
                };
                lines.push(format!(
                    "{verb} ${value:02X} {preposition} ${address:04X} (register {:X}) at cycle {} ({})",
                    address.wrapping_sub(range.start()),
                    entry.cycle,
                    format_cycles(entry.cycle as i64 - reference as i64)
                ));
                lines.push(instruction_at(session, entry.pc));
            }
        }
        (Some(lane), Some(lane_members)) => {
            let value = value_at(recording, lane_members, cycle);
            match lane {
                Lane::Bus { name, pins } => {
                    lines.push(format!("{name} = {}", bus_text(value, pins.len())));
                }
                _ => lines.push(format!("{} = {value}", lane.pins()[0].pin)),
            }
            if let Some(entry) =
                entry_near(recording, Source::Pins(lane_members), at, near.0, near.1)
                && let What::Pin {
                    channel,
                    high,
                    cause,
                } = entry.what
            {
                let pin = recording
                    .channels()
                    .get(usize::from(channel))
                    .map_or("", |channel| channel.pin.as_str());
                let direction = if high { "rose" } else { "fell" };
                lines.push(format!(
                    "{pin} {direction} at cycle {} ({})",
                    entry.cycle,
                    format_cycles(entry.cycle as i64 - reference as i64)
                ));
                lines.push(cause_text(session, &entry, cause));
            }
        }
        _ => {}
    }
    lines.join("\n")
}

/// Writes `recording` to the VCD file `path`; the message for the window.
pub fn export_file(path: &Path, recording: &Recording, clock_hz: u64) -> Result<String, String> {
    let mut text = Vec::new();
    write_vcd(recording, clock_hz, &mut text).map_err(|error| error.to_string())?;
    std::fs::write(path, text)
        .map(|()| {
            format!(
                "Exported {} entries to {}",
                recording.entries().len(),
                path.display()
            )
        })
        .map_err(|error| format!("{}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use dear_imgui_rs::Context;
    use sbc_core::config::{FileSource, StartupOptions, power_on};
    use sbc_core::serial::NoSerialPorts;

    use super::*;
    use crate::analyzer_settings::AnalyzerSettings;
    use crate::test_support::{headless_context, imgui_lock};

    /// Files in memory.
    struct Files(Vec<(PathBuf, Vec<u8>)>);

    impl FileSource for Files {
        fn read(&self, path: &Path) -> std::io::Result<Vec<u8>> {
            self.0
                .iter()
                .find(|(name, _)| name == path)
                .map(|(_, content)| content.clone())
                .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::NotFound))
        }
    }

    const VIA: &str = "6522 VIA ($8000-$800F)";

    /// A machine at 1 MHz with a VIA at `$8000` and a ROM at `$F000`
    /// running: timer 1 makes a square wave on PB7 (a toggle every 102
    /// cycles), port A counts up.
    ///
    /// ```text
    /// F000  A9 C0     LDA #$C0
    /// F002  8D 0B 80  STA $800B   ; ACR: T1 free run, PB7
    /// F005  A9 64     LDA #100
    /// F007  8D 04 80  STA $8004
    /// F00A  A9 00     LDA #0
    /// F00C  8D 05 80  STA $8005   ; start
    /// F00F  A9 FF     LDA #$FF
    /// F011  8D 03 80  STA $8003   ; port A outputs
    /// F014  EE 01 80  INC $8001   ; loop: count on port A
    /// F017  80 FB     BRA $F014
    /// ```
    fn session() -> Session {
        let code = [
            0xA9, 0xC0, 0x8D, 0x0B, 0x80, 0xA9, 0x64, 0x8D, 0x04, 0x80, 0xA9, 0x00, 0x8D, 0x05,
            0x80, 0xA9, 0xFF, 0x8D, 0x03, 0x80, 0xEE, 0x01, 0x80, 0x80, 0xFB,
        ];
        let mut rom = vec![0xEA; 0x1000];
        rom[..code.len()].copy_from_slice(&code);
        rom[0xFFA..].copy_from_slice(&[0x00, 0xF0, 0x00, 0xF0, 0x00, 0xF0]);
        let config =
            "CPU 65C02\nCLOCK 1MHz\n$0000-$7FFF RAM\n$8000-$800F VIA\n$F000-$FFFF ROM rom.bin\n";
        let files = Files(vec![
            (PathBuf::from("/m/machine.cfg"), config.as_bytes().to_vec()),
            (PathBuf::from("/m/rom.bin"), rom),
        ]);
        let options = StartupOptions {
            config: PathBuf::from("/m/machine.cfg"),
            loads: Vec::new(),
            labels: Vec::new(),
        };
        Session::new(
            power_on(&options, &files, &NoSerialPorts).unwrap(),
            Duration::ZERO,
        )
    }

    fn saved(pin: &str) -> SavedPin {
        SavedPin {
            device: VIA.to_string(),
            pin: pin.to_string(),
        }
    }

    /// Lanes PB7, PA as a bus and the VIA's registers.
    fn settings() -> AnalyzerSettings {
        AnalyzerSettings {
            capacity: 1 << 16,
            units: Units::Time,
            lanes: vec![
                SavedLane::Pin(saved("PB7")),
                SavedLane::Bus {
                    name: "PA".to_string(),
                    device: VIA.to_string(),
                    pins: (0..8).map(|bit| format!("PA{bit}")).collect(),
                },
                SavedLane::Registers(VIA.to_string()),
            ],
            trigger: TriggerForm {
                kind: TriggerKind::Pins,
                edge: Some((saved("PB7"), Edge::Rising)),
                after: "300".to_string(),
                ..TriggerForm::default()
            },
        }
    }

    #[test]
    fn settings_are_taken_and_given_back() {
        let mut session = session();
        let mut window = AnalyzerWindow::new(Path::new("/m/machine.cfg"));
        let mut with_lost = settings();
        with_lost.lanes.push(SavedLane::Pin(SavedPin {
            device: "6522 VIA ($9000-$900F)".to_string(),
            pin: "PA0".to_string(),
        }));
        window.load(&with_lost, &mut session);
        assert_eq!(window.lanes.len(), 3, "the lost device is left out");
        let analyzer = session.debugger().analyzer();
        assert_eq!(analyzer.channels().len(), 9);
        assert_eq!(analyzer.register_devices().len(), 1);
        assert_eq!(analyzer.capacity(), 1 << 16);
        assert_eq!(window.settings(&session), settings());
        assert_eq!(window.export_path, "/m/machine-analyser.vcd");
    }

    /// One frame: the session runs `duration` of time, then the window is
    /// drawn at 800 × 600 pixels.
    fn frame(
        context: &mut Context,
        session: &mut Session,
        window: &mut AnalyzerWindow,
        now: Duration,
    ) {
        session.frame(&mut || now);
        let ui = context.frame();
        window.draw(ui, session);
        let _ = context.render_legacy();
    }

    #[test]
    fn the_window_records_draws_and_takes_the_mouse() {
        let _lock = imgui_lock();
        let mut context = headless_context();
        let mut session = session();
        let mut window = AnalyzerWindow::new(Path::new("/m/machine.cfg"));
        window.placement = Some([[0.0, 0.0], [800.0, 600.0]]);
        window.load(&settings(), &mut session);
        let mut now = Duration::ZERO;
        let mut frames = |context: &mut Context,
                          session: &mut Session,
                          window: &mut AnalyzerWindow,
                          count: u32| {
            for _ in 0..count {
                now += Duration::from_millis(16);
                frame(context, session, window, now);
            }
        };
        frames(&mut context, &mut session, &mut window, 5);
        assert!(window.open, "opened by its channels");
        assert!(window.follow);
        let recording = session.debugger().analyzer().recording();
        assert!(recording.entries().len() > 100);
        let end = recording.end() as f64;
        assert!(
            (0.0..800.0).contains(&window.view.x(end)),
            "the view follows the end"
        );

        // Over the waveforms: the wheel zooms in, a click sets cursor A.
        context.io_mut().add_mouse_pos_event([500.0, 400.0]);
        frames(&mut context, &mut session, &mut window, 1);
        let per_pixel = window.view.per_pixel;
        context.io_mut().add_mouse_wheel_event([0.0, 1.0]);
        frames(&mut context, &mut session, &mut window, 1);
        assert!(window.view.per_pixel < per_pixel, "zoomed in");
        assert!(!window.follow);
        context
            .io_mut()
            .add_mouse_button_event(MouseButton::Left, true);
        frames(&mut context, &mut session, &mut window, 1);
        context
            .io_mut()
            .add_mouse_button_event(MouseButton::Left, false);
        frames(&mut context, &mut session, &mut window, 1);
        assert!(window.cursors[0].is_some(), "cursor A");
        assert_eq!(window.cursors[1], None);

        // Armed: the capture completes and is fitted into the window.
        window.arm(&mut session);
        assert_eq!(window.message, None);
        frames(&mut context, &mut session, &mut window, 5);
        let analyzer = session.debugger().analyzer();
        let State::Complete(capture) = analyzer.state() else {
            panic!("{:?}", analyzer.state());
        };
        assert!(!session.is_running(), "the trigger stops the program");
        let recording = analyzer.recording();
        assert_eq!(recording.trigger(), Some(capture.trigger));
        assert!(window.view.x(recording.start() as f64) >= 0.0, "fitted");
        assert!(window.view.x(recording.end() as f64) <= 800.0);

        // The edge buttons: from cursor A to the next change of PB7.
        window.selected = Some(0);
        window.cursors[0] = Some(capture.trigger);
        let lane = window.lanes[0].clone();
        window.jump(&session, &lane, true, 650.0);
        let next = window.cursors[0].unwrap();
        assert!(next > capture.trigger, "{next}");
        window.jump(&session, &lane, false, 650.0);
        assert_eq!(window.cursors[0], Some(capture.trigger));

        // Removing a lane removes its channels.
        window.apply(&mut session, LaneAction::Remove(1));
        assert_eq!(session.debugger().analyzer().channels().len(), 1);
        frames(&mut context, &mut session, &mut window, 1);
        assert_eq!(window.lanes.len(), 2);
    }

    #[test]
    fn short_names_of_devices() {
        assert_eq!(short_device("6522 VIA ($8000-$800F)"), "VIA $8000");
        assert_eq!(short_device("PORT_IN ($9000-$9000)"), "PORT_IN $9000");
        assert_eq!(short_device("odd"), "odd");
    }

    #[test]
    fn places_with_labels() {
        let mut labels = Labels::new();
        labels.add("_KBD", 0x0200);
        labels.add("_FAR", 0x0100);
        assert_eq!(place(0x0200, &labels), "$0200 _KBD");
        assert_eq!(place(0x0203, &labels), "$0203 _KBD+3");
        assert_eq!(place(0x0400, &labels), "$0400");
        assert_eq!(place(0x00FF, &labels), "$00FF");
    }

    #[test]
    fn states_and_accesses_for_people() {
        use sbc_core::debugger::Capture;
        assert_eq!(state_text(State::Recording).0, "Recording");
        assert_eq!(
            state_text(State::Triggered { at: 5, end: 25 }).0,
            "Triggered at cycle 5: recording until cycle 25"
        );
        assert_eq!(
            state_text(State::Complete(Capture {
                trigger: 7,
                full: true
            }))
            .0,
            "Complete: the buffer is full (trigger at cycle 7)"
        );
        let range = AddressRange::new(0x8000, 0x800F).unwrap();
        let entry = |what| Entry {
            cycle: 0,
            pc: 0,
            what,
        };
        assert_eq!(
            access_label(
                &entry(What::Write {
                    address: 0x8001,
                    value: 0x41
                }),
                range
            ),
            "W1=41"
        );
        assert_eq!(
            access_label(
                &entry(What::Read {
                    address: 0x800D,
                    value: 0x80
                }),
                range
            ),
            "RD=80"
        );
    }

    #[test]
    fn choices_of_lanes_and_pins() {
        use sbc_core::address::AddressRange;
        use sbc_core::bus::{BusBuilder, Device};
        use sbc_core::devices::Via;

        let mut builder = BusBuilder::new();
        let item = builder.add_device(
            AddressRange::new(0x8000, 0x800F).unwrap(),
            Box::new(Via::new()),
        );
        let _bus = builder.build().unwrap();
        let devices: Vec<DeviceWithPins> = vec![(
            item,
            "6522 VIA ($8000-$800F)".to_string(),
            Via::new().pin_names(),
        )];
        let choices = lane_choices(&devices);
        assert_eq!(choices.len(), 2 + 21, "two ports and the pins");
        assert_eq!(
            choices[0].label,
            "PA (bus of 8 pins) - 6522 VIA ($8000-$800F)"
        );
        assert_eq!(choices[0].lane.pins().len(), 8);
        assert_eq!(choices[2].label, "PA0 - 6522 VIA ($8000-$800F)");
        let pins = all_pins(&devices);
        assert_eq!(pins.len(), 21);
        assert_eq!(pin_label(&pins[16]), "CA1 - VIA $8000");
    }

    #[test]
    fn export_writes_the_file() {
        use sbc_core::debugger::analyzer::Analyzer;
        let analyzer = Analyzer::new();
        let dir = std::env::temp_dir().join(format!("sbc-emu-export-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("test.vcd");
        let message = export_file(&path, analyzer.recording(), 1_000_000).unwrap();
        assert!(message.starts_with("Exported 0 entries to "));
        assert!(
            std::fs::read_to_string(&path)
                .unwrap()
                .contains("$enddefinitions $end")
        );
        let error = export_file(
            &dir.join("no/such/dir/x.vcd"),
            analyzer.recording(),
            1_000_000,
        );
        assert!(error.is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
