//! The emulation behind the main window: the machine, the debugger and the
//! timing of every frame (decision D3: one thread). Nothing here draws, so
//! it is tested with simulated time.

use std::path::Path;
use std::time::Duration;

use sbc_core::address::AddressRange;
use sbc_core::bus::{Device, ItemId, LoadError};
use sbc_core::config::{
    Config, DeviceKind, FileSource, KeyLine, LoadedDebugInfo, LoadedProgram, MachineSetup, MapItem,
    NOMINAL_CLOCK_HZ, StartupOptions, Symbols, line_stops, power_on,
};
use sbc_core::cpu::{Halt, Registers};
use sbc_core::debugger::{
    Analyzer, BreakpointId, Command, Debugger, Edge, LineStarts, Location, PinPointError,
    PinPointId, PointError, Resolve, Stop, WatchKind, WatchpointId,
};
use sbc_core::formats::{Labels, Segment, ZapCall, parse_com};
use sbc_core::generator::{Generator, LoadError as StimuliError};
use sbc_core::machine::{Machine, Pacer, SpeedMeter};
use sbc_core::serial::{OfflinePorts, SerialPorts};

use crate::controls::{Control, Speed};
use crate::source_files::{SourceLevel, SourceRef, Sources, with_assembly, zap_level};
use crate::status::{
    STOPPED, WAITING, describe_command, describe_stop, format_address, format_cycles, format_speed,
    percent_decimals,
};
use crate::stim_table::PinDevice;

/// The opcodes of the returns from a subroutine and from an interrupt.
const RTS: u8 = 0x60;
const RTI: u8 = 0x40;

/// Wall time given to the emulation in one frame at maximum speed; the rest
/// of a frame (1/60 s) is left for drawing.
pub const MAX_SPEED_TIME: Duration = Duration::from_millis(10);

/// Cycles run between two looks at the clock at maximum speed.
pub const MAX_SPEED_SLICE: u64 = 20_000;
/// Cycles the speed meter averages over at least, when the machine runs so
/// slowly that a second holds fewer.
const METER_CYCLES: f64 = 100.0;

/// The fields of the status bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusLine {
    /// What the emulator does, e.g. `Running` or `Paused: breakpoint at
    /// $8524`.
    pub state: String,
    /// The program counter with its label.
    pub pc: String,
    /// Cycles since power-on.
    pub cycles: String,
    /// The effective speed while running.
    pub speed: Option<String>,
    /// The CPU's own halt (`WAI`, `STP`), if any.
    pub cpu: Option<String>,
}

/// Why a power cycle did not fully succeed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PowerCycleError {
    /// Why, for people: the file (and line of the configuration) and the
    /// cause.
    pub message: String,
    /// The machine was powered on anew all the same: only a serial device
    /// could not be opened, its ACIA stays unconnected. Otherwise the old
    /// machine is kept as it was.
    pub powered_on: bool,
}

/// Whether `code` holds one of `addresses`.
fn holds_any(code: &[AddressRange], addresses: &[u16]) -> bool {
    addresses
        .iter()
        .any(|address| code.iter().any(|range| range.contains(*address)))
}

/// Whether the configuration connects an ACIA to a serial device.
fn uses_serial_devices(config: &Config) -> bool {
    config.items.iter().any(|item| {
        matches!(
            item.value,
            MapItem::Device {
                kind: DeviceKind::Acia {
                    device: Some(_),
                    ..
                },
                ..
            }
        )
    })
}

/// The machine with its debugger and timing.
pub struct Session {
    setup: MachineSetup,
    debugger: Debugger,
    /// Real-time pacing; `None` without `CLOCK` (always maximum speed).
    pacer: Option<Pacer>,
    meter: SpeedMeter,
    /// The speed chosen (with a `CLOCK`).
    speed: Speed,
    /// Why the debugger stopped last; cleared by the next command.
    last_stop: Option<Stop>,
    /// The IRQ button of the toolbar is held.
    irq_button: bool,
    /// The machine runs as soon as it is powered on (also after a power
    /// cycle); otherwise it waits at the reset vector.
    run_after_start: bool,
    /// The source files of the debug files, read at power-on.
    sources: Sources,
    /// The `.zap` sources of the assembly in `sources` (none without
    /// comments of `zapc`), followed by the assembly files of the code
    /// without `.zap` lines.
    zap_sources: Sources,
    /// The debug files of the `.zap` lines.
    zap_infos: Vec<LoadedDebugInfo>,
    /// The debug files of the `.zap` level: `zap_infos` followed by the
    /// assembly lines of the code without `.zap` lines.
    zap_level_infos: Vec<LoadedDebugInfo>,
    /// The debug files of both levels, for locations of breakpoints.
    symbol_infos: Vec<LoadedDebugInfo>,
    /// The calls in the code of the `.zap` lines.
    zap_calls: Vec<ZapCall>,
    /// Where stepping by the lines of the level shown stops.
    line_stops: LineStarts,
    /// The command running is F11 at the `.zap` level: where it stops in
    /// the middle of a `.zap` line, the place is shown in the assembly
    /// (plan steps 51 and 52).
    into_line: bool,
    /// The PC and the cycle of such a place, or of the start of a `.zap`
    /// line F11 went into without executing anything yet: while the machine
    /// stands there, it is shown in the assembly.
    inside_line: Option<(u16, u64)>,
    /// The level of sources shown and stepped by.
    level: SourceLevel,
}

impl Session {
    /// The session of a machine just powered on; it starts running at once
    /// (`now` is the current time of the caller's clock).
    pub fn new(setup: MachineSetup, now: Duration) -> Self {
        let pacer = setup
            .config
            .clock_hz
            .map(|clock_hz| Pacer::new(clock_hz, now, setup.machine.cycles()));
        let mut session = Self {
            setup,
            sources: Sources::default(),
            zap_sources: Sources::default(),
            zap_infos: Vec::new(),
            zap_level_infos: Vec::new(),
            symbol_infos: Vec::new(),
            zap_calls: Vec::new(),
            line_stops: LineStarts::default(),
            into_line: false,
            inside_line: None,
            level: SourceLevel::default(),
            debugger: Debugger::new(),
            pacer,
            meter: SpeedMeter::new(SpeedMeter::DEFAULT_WINDOW),
            speed: Speed::Slowed(1),
            last_stop: None,
            irq_button: false,
            run_after_start: true,
        };
        session.report_load_warnings();
        session.load_sources();
        session.start(Command::Run, now);
        session
    }

    /// Reads the source files of the debug files and their `.zap` level.
    fn load_sources(&mut self) {
        self.sources = Sources::load(&self.setup.debug_infos);
        let (zap_infos, zap_sources, zap_calls) = zap_level(&self.setup.debug_infos, &self.sources);
        let (level_infos, level_sources) = with_assembly(
            (&zap_infos, &zap_sources),
            (&self.setup.debug_infos, &self.sources),
        );
        self.zap_infos = zap_infos;
        self.zap_calls = zap_calls;
        self.zap_level_infos = level_infos;
        self.zap_sources = level_sources;
        self.symbol_infos = self
            .setup
            .debug_infos
            .iter()
            .chain(&self.zap_infos)
            .cloned()
            .collect();
        self.update_line_starts();
    }

    /// Lets the debugger step by the lines of the level shown, and by
    /// instructions where there is no line; at the `.zap` level over calls
    /// made as jumps too.
    fn update_line_starts(&mut self) {
        self.line_stops = line_stops(self.level_infos());
        let jumps = match self.source_level() {
            SourceLevel::Zap => self
                .zap_calls
                .iter()
                .filter_map(|call| Some((call.address, call.jump?)))
                .collect(),
            SourceLevel::Assembly => Vec::new(),
        };
        self.debugger.set_jump_calls(jumps);
    }

    /// Whether the program has a `.zap` level (its assembly was made by
    /// `zapc`).
    pub fn has_zap(&self) -> bool {
        !self.zap_infos.is_empty()
    }

    /// The level of sources shown and stepped by: assembly when the
    /// program has no `.zap` level.
    pub fn source_level(&self) -> SourceLevel {
        if self.has_zap() {
            self.level
        } else {
            SourceLevel::Assembly
        }
    }

    /// Shows and steps by the sources of `level` (kept also for programs
    /// without a `.zap` level, for the next one with it).
    pub fn set_source_level(&mut self, level: SourceLevel) {
        self.level = level;
        self.update_line_starts();
    }

    /// The debug files of the level shown.
    fn level_infos(&self) -> &[LoadedDebugInfo] {
        match self.source_level() {
            SourceLevel::Zap => &self.zap_level_infos,
            SourceLevel::Assembly => &self.setup.debug_infos,
        }
    }

    /// The labels and the source lines of both levels.
    fn symbols(&self) -> Symbols<'_> {
        Symbols {
            labels: &self.setup.labels,
            debug_infos: &self.symbol_infos,
        }
    }

    /// Writes the warnings of the power-on into the messages.
    fn report_load_warnings(&mut self) {
        for warning in &self.setup.warnings {
            self.debugger
                .report_load_warning(&self.setup.machine, warning.clone());
        }
    }

    /// The debugger to change, with the labels to show.
    pub fn debugger_and_labels(&mut self) -> (&mut Debugger, &Labels) {
        (&mut self.debugger, &self.setup.labels)
    }

    /// The machine.
    pub fn machine(&self) -> &Machine {
        &self.setup.machine
    }

    /// The labels of all label files.
    pub fn labels(&self) -> &Labels {
        &self.setup.labels
    }

    /// The source files of the level shown.
    pub fn sources(&self) -> &Sources {
        match self.source_level() {
            SourceLevel::Zap => &self.zap_sources,
            SourceLevel::Assembly => &self.sources,
        }
    }

    /// The source line (of the level shown) of the byte at `address`.
    pub fn source_line_at(&self, address: u16) -> Option<SourceRef> {
        self.sources().line_at(self.level_infos(), address)
    }

    /// The rest of the code of the `.zap` line at `pc` (from `pc` to the
    /// end of this place of its code), if the line has no call there: F11
    /// goes through its instructions. `None` at the assembly level and in
    /// code without a `.zap` line.
    fn rest_without_call(&self, pc: u16) -> Option<AddressRange> {
        if self.source_level() != SourceLevel::Zap {
            return None;
        }
        let place = self.zap_infos.iter().find_map(|debug| {
            let ranges = &debug.info.line_at(pc)?.ranges;
            ranges.iter().find(|range| range.contains(pc)).copied()
        })?;
        let rest = AddressRange::new(pc, place.end())?;
        let calls = self
            .zap_calls
            .iter()
            .any(|call| rest.contains(call.address));
        (!calls).then_some(rest)
    }

    /// Where the machine stands: the PC and the cycle.
    fn place(&self) -> (u16, u64) {
        let machine = self.machine();
        (machine.cpu().registers().pc, machine.cycles())
    }

    /// Whether `pc` is in the middle of the code of a `.zap` line.
    fn in_the_middle(&self, pc: u16) -> bool {
        self.zap_infos
            .iter()
            .filter_map(|debug| debug.info.line_at(pc))
            .any(|line| line.ranges.iter().all(|range| range.start() != pc))
    }

    /// The `.zap` line whose instructions F11 goes through: the machine
    /// stands before one of them, shown in the assembly.
    pub fn stepped_line(&self) -> Option<SourceRef> {
        let place = self.place();
        if self.source_level() != SourceLevel::Zap || self.inside_line != Some(place) {
            return None;
        }
        self.source_line_at(place.0)
            .filter(|line| !self.sources().files[line.file].fallback)
    }

    /// The source line of the PC as the panel *Source* shows it: of the
    /// level shown, but in the assembly while F11 goes through the
    /// instructions of a `.zap` line.
    pub fn pc_line(&self) -> Option<SourceRef> {
        let pc = self.machine().cpu().registers().pc;
        let line = self.source_line_at(pc);
        if self.stepped_line().is_none() {
            return line;
        }
        let assembly = self.sources.line_at(&self.setup.debug_infos, pc);
        assembly
            .and_then(|assembly| {
                let source = &self.sources.files[assembly.file];
                // At the `.zap` level the assembly files come after the
                // `.zap` files, in the same order.
                let file = self.zap_sources.files.iter().position(|file| {
                    file.debug == self.zap_infos.len() + source.debug && file.file == source.file
                })?;
                Some(SourceRef {
                    file,
                    line: assembly.line,
                })
            })
            .or(line)
    }

    /// The source line (of the level shown) whose bytes start at
    /// `address`.
    pub fn source_line_starting_at(&self, address: u16) -> Option<SourceRef> {
        self.sources().line_starting_at(self.level_infos(), address)
    }

    /// The first address of the source line `line`, if it made code (a line
    /// of the assembly also when its code belongs to a `.zap` line).
    pub fn source_address(&self, line: SourceRef) -> Option<u16> {
        let source = self.sources().files.get(line.file)?;
        if !source.fallback {
            return self.sources().address_of(self.level_infos(), line);
        }
        let debug = source.debug.checked_sub(self.zap_infos.len())?;
        let info = &self.setup.debug_infos.get(debug)?.info;
        let range = info.line(source.file, line.line)?.ranges.first()?;
        Some(range.start())
    }

    /// The configuration the machine was built from.
    pub fn config(&self) -> &Config {
        &self.setup.config
    }

    /// The device added as `item`, e.g. for switching input pins from its
    /// window (possible also while running: it is outside hardware).
    pub fn device_mut(&mut self, item: ItemId) -> Option<&mut dyn Device> {
        self.setup.machine.bus_mut().device_mut(item)
    }

    /// The debugger.
    pub fn debugger(&self) -> &Debugger {
        &self.debugger
    }

    /// The debugger, e.g. for removing breakpoints or resetting the
    /// stopwatch.
    pub fn debugger_mut(&mut self) -> &mut Debugger {
        &mut self.debugger
    }

    /// The clock for converting cycles to time: `CLOCK`, or 1 MHz without
    /// it (as for the peripherals).
    pub fn clock_hz(&self) -> u64 {
        self.setup.config.clock_hz.unwrap_or(NOMINAL_CLOCK_HZ)
    }

    /// Changes the CPU registers; only while paused. Returns whether they
    /// were changed.
    pub fn set_registers(&mut self, registers: Registers) -> bool {
        if self.is_running() {
            return false;
        }
        self.setup.machine.cpu_mut().set_registers(registers);
        true
    }

    /// Changes a byte of RAM; only while paused. `bank` is the bank the
    /// `MBANK` window shows for this change (`None` without `MBANK`). The
    /// byte is written like a loaded program: no bus events, the VGA video
    /// RAM gets it too; ROM, device registers and unmapped addresses cannot
    /// be changed.
    pub fn poke(&mut self, address: u16, value: u8, bank: Option<u8>) -> Result<(), String> {
        if self.is_running() {
            return Err("memory can be changed only while paused".to_string());
        }
        let segment = Segment {
            start: address,
            data: vec![value],
        };
        self.setup
            .machine
            .bus_mut()
            .load(&[segment], bank)
            .map_err(|error| match error {
                LoadError::NotRam { what, .. } => {
                    format!("${address:04X} is {what}; only RAM can be changed")
                }
                other => other.to_string(),
            })
    }

    /// Removes all breakpoints, watchpoints and pin points.
    pub fn clear_points(&mut self) {
        let breakpoints: Vec<_> = self
            .debugger
            .breakpoints()
            .iter()
            .map(|point| point.id)
            .collect();
        for id in breakpoints {
            self.debugger.breakpoints_mut().remove(id);
        }
        let watchpoints: Vec<_> = self
            .debugger
            .watchpoints()
            .iter()
            .map(|point| point.id)
            .collect();
        for id in watchpoints {
            self.debugger.watchpoints_mut().remove(id);
        }
        let pins: Vec<_> = self
            .debugger
            .pin_points()
            .iter()
            .map(|point| point.id)
            .collect();
        for id in pins {
            self.debugger.pin_points_mut().remove(id);
        }
    }

    /// Adds a breakpoint at `location`, limited to `bank` if given.
    pub fn add_breakpoint(
        &mut self,
        location: Location,
        bank: Option<u8>,
    ) -> Result<BreakpointId, PointError> {
        let symbols = Symbols {
            labels: &self.setup.labels,
            debug_infos: &self.symbol_infos,
        };
        self.debugger
            .breakpoints_mut()
            .add(location, bank, &symbols, self.setup.machine.bus())
    }

    /// The source line a breakpoint on `line` goes to (the line itself or
    /// the next one with code), as a location: the file as the debug file
    /// names it.
    fn source_location(&self, line: SourceRef) -> Option<(Location, Vec<u16>)> {
        let source = self.sources().files.get(line.file)?;
        let symbols = self.symbols();
        let (file, number) = symbols.line_with_code(&source.name, line.line)?;
        let location = Location::Source { file, line: number };
        let addresses = location.addresses(&symbols);
        Some((location, addresses))
    }

    /// The first address of the source line `line`, or of the next line
    /// with code (run to cursor, set the PC there).
    pub fn source_line_address(&self, line: SourceRef) -> Option<u16> {
        self.source_location(line)?.1.first().copied()
    }

    /// The addresses of the code of the line `line` of the source file
    /// `file` (as the debug files of either level name it).
    fn line_code(&self, file: &str, line: u32) -> Vec<AddressRange> {
        self.symbol_infos
            .iter()
            .filter_map(|debug| {
                let index = debug.info.file_named(file)?;
                Some(debug.info.line(index, line)?.ranges.clone())
            })
            .flatten()
            .collect()
    }

    /// Removes the breakpoints of the source line `line` (or of the next
    /// line with code) if there are any, also those at addresses of its
    /// code; otherwise adds one on the line (a click on the margin of the
    /// panel *Source*, F9 there).
    pub fn toggle_source_breakpoint(&mut self, line: SourceRef) {
        let Some((location, _)) = self.source_location(line) else {
            return;
        };
        let code = match &location {
            Location::Source { file, line } => self.line_code(file, *line),
            _ => Vec::new(),
        };
        let existing: Vec<BreakpointId> = self
            .debugger
            .breakpoints()
            .iter()
            .filter(|breakpoint| {
                breakpoint.location == location || holds_any(&code, &breakpoint.addresses)
            })
            .map(|breakpoint| breakpoint.id)
            .collect();
        if existing.is_empty() {
            // The line has code: no error but a duplicate, which is not.
            let _ = self.add_breakpoint(location, None);
        } else {
            for id in existing {
                self.debugger.breakpoints_mut().remove(id);
            }
        }
    }

    /// The marker of the source line `line`: whether breakpoints stop at
    /// an address of its code (only disabled ones, or none), whatever level
    /// they were set at.
    pub fn source_marker(&self, line: SourceRef) -> Option<bool> {
        let source = self.sources().files.get(line.file)?;
        let code = self.line_code(&source.name, line.line);
        self.debugger
            .breakpoints()
            .iter()
            .filter(|breakpoint| holds_any(&code, &breakpoint.addresses))
            .fold(None, |found, breakpoint| {
                Some(found.unwrap_or(false) || breakpoint.enabled)
            })
    }

    /// Steps one source line (F11 and F10 in the panel *Source*): into
    /// calls, or `over` them and interrupts. Into a `.zap` line without a
    /// call means through its instructions (plan step 51): the first step
    /// only shows the one at the PC in the assembly, without executing it
    /// (plan step 52), each of the next ones executes one.
    pub fn step_line(&mut self, over: bool, now: Duration) {
        let place = self.place();
        let pc = place.0;
        let into = !over && self.source_level() == SourceLevel::Zap;
        let rest = if into {
            self.rest_without_call(pc)
        } else {
            None
        };
        if rest.is_some() && self.inside_line != Some(place) {
            self.inside_line = Some(place);
            self.last_stop = None;
            return;
        }
        // A return may lead into the middle of a `.zap` line: it stops
        // there, so that the rest of the line is not executed unseen.
        let opcode = self.machine().bus().peek(pc);
        if into && matches!(opcode, RTS | RTI) {
            self.start(Command::StepInto, now);
            self.into_line = true;
            return;
        }
        let mut stops = self.line_stops.clone();
        if let Some(rest) = rest {
            for debug in &self.setup.debug_infos {
                for start in debug.info.all_starts().filter(|&at| rest.contains(at)) {
                    stops.insert(start);
                }
            }
        }
        self.debugger.set_line_starts(stops);
        let command = if over {
            Command::StepOverLine
        } else {
            Command::StepLine
        };
        self.start(command, now);
        self.into_line = into;
    }

    /// Removes the breakpoints at `address` if there are any, otherwise
    /// adds one for any bank (a click on the marker in the disassembly).
    pub fn toggle_breakpoint(&mut self, address: u16) {
        let existing: Vec<BreakpointId> = self
            .debugger
            .breakpoints()
            .at(address)
            .map(|breakpoint| breakpoint.id)
            .collect();
        if existing.is_empty() {
            // An address always resolves and is never a duplicate here.
            let _ = self.add_breakpoint(Location::Address(address), None);
        } else {
            for id in existing {
                self.debugger.breakpoints_mut().remove(id);
            }
        }
    }

    /// Adds a watchpoint for `start` to `end` (or `start` alone).
    pub fn add_watchpoint(
        &mut self,
        start: Location,
        end: Option<Location>,
        kind: WatchKind,
        bank: Option<u8>,
    ) -> Result<WatchpointId, PointError> {
        let symbols = Symbols {
            labels: &self.setup.labels,
            debug_infos: &self.symbol_infos,
        };
        self.debugger.watchpoints_mut().add(
            start,
            end,
            kind,
            bank,
            &symbols,
            self.setup.machine.bus(),
        )
    }

    /// Stops the program on changes `edge` of pin `pin` of the device added
    /// as `item` (a point there already gets the new edge and is enabled),
    /// or with `None` no longer stops on that pin.
    pub fn set_pin_point(
        &mut self,
        item: ItemId,
        pin: &str,
        edge: Option<Edge>,
    ) -> Result<Option<PinPointId>, PinPointError> {
        let points = self.debugger.pin_points_mut();
        match edge {
            Some(edge) => points
                .add(self.setup.machine.bus(), item, pin, edge)
                .map(Some),
            None => {
                if let Some(id) = points.at(item, pin).map(|point| point.id) {
                    points.remove(id);
                }
                Ok(None)
            }
        }
    }

    /// Records pin `pin` of the device added as `item` in the logic
    /// analyser (`on`), or no longer. Either starts a new recording.
    pub fn record_pin(&mut self, item: ItemId, pin: &str, on: bool) -> Result<(), PinPointError> {
        let (machine, analyzer) = (&self.setup.machine, self.debugger.analyzer_mut());
        if on {
            analyzer.add_channel(machine, item, pin)
        } else {
            analyzer.remove_channel(machine, item, pin);
            Ok(())
        }
    }

    /// The logic analyser with the machine its changes need (the levels
    /// and the cycle of now).
    pub fn analyzer_and_machine(&mut self) -> (&mut Analyzer, &Machine) {
        (self.debugger.analyzer_mut(), &self.setup.machine)
    }

    /// The devices with pins, as the pattern generator's table offers
    /// them.
    pub fn pin_devices(&self) -> Vec<PinDevice> {
        self.setup
            .machine
            .bus()
            .devices()
            .filter(|entry| !entry.device.pin_names().is_empty())
            .map(|entry| PinDevice {
                item: entry.item,
                name: format!("{} ({})", entry.device.name(), entry.range),
                range: entry.range,
                pins: entry.device.pin_names(),
                inputs: entry.device.input_pins(),
            })
            .collect()
    }

    /// Binds the stimuli file `path` with the text `text` (its other files
    /// read from `files`) to the machine and starts it; replaces a file
    /// running already. All mistakes come back, by file and line.
    pub fn start_generator(
        &mut self,
        path: &Path,
        text: &str,
        files: &dyn FileSource,
    ) -> Result<(), Vec<StimuliError>> {
        let read = |path: &Path| -> Result<String, StimuliError> {
            let error = |message: String| StimuliError {
                file: path.display().to_string(),
                line: None,
                message,
            };
            let bytes = files.read(path).map_err(|e| error(e.to_string()))?;
            String::from_utf8(bytes).map_err(|_| error("not a text file".to_string()))
        };
        let clock_hz = self.clock_hz();
        let machine = &mut self.setup.machine;
        let generator = Generator::from_text(path, text, &read, machine.bus(), clock_hz)?;
        machine.set_generator(Some(generator));
        machine.start_generator();
        Ok(())
    }

    /// Stops the pattern generator.
    pub fn stop_generator(&mut self) {
        self.setup.machine.stop_generator();
    }

    /// The pattern generator, if one was loaded (by the window or by
    /// `STIMULI`).
    pub fn generator(&self) -> Option<&Generator> {
        self.setup.machine.generator()
    }

    /// The pins of the device added as `item` the running pattern
    /// generator drives (bit n: pin n), with the name of its file; nothing
    /// while it does not run.
    pub fn generator_driven(&self, item: ItemId) -> (u64, Option<String>) {
        let Some(generator) = self.generator().filter(|generator| generator.is_running()) else {
            return (0, None);
        };
        let driven = generator
            .driven()
            .iter()
            .find(|(driven, _)| *driven == item)
            .map_or(0, |(_, mask)| *mask);
        let name = generator
            .path()
            .file_name()
            .map(|name| name.to_string_lossy().into_owned());
        (driven, name)
    }

    /// All devices of the machine, for people (e.g. `6522 VIA
    /// ($8000-$800F)`).
    pub fn devices(&self) -> Vec<(ItemId, String)> {
        self.setup
            .machine
            .bus()
            .devices()
            .map(|entry| {
                (
                    entry.item,
                    format!("{} ({})", entry.device.name(), entry.range),
                )
            })
            .collect()
    }

    /// The devices with pins that can stop the program, for people (e.g.
    /// `6522 VIA ($8000-$800F)`), with their pins.
    pub fn devices_with_pins(&self) -> Vec<(ItemId, String, &'static [&'static str])> {
        self.setup
            .machine
            .bus()
            .devices()
            .filter(|entry| !entry.device.pin_names().is_empty())
            .map(|entry| {
                (
                    entry.item,
                    format!("{} ({})", entry.device.name(), entry.range),
                    entry.device.pin_names(),
                )
            })
            .collect()
    }

    /// The bank a view of `address` shows in the CPU view: the selected one
    /// if the address lies in the `MBANK` window, otherwise none.
    pub fn bank_shown_at(&self, address: u16) -> Option<u8> {
        let bus = self.setup.machine.bus();
        bus.bank_window()
            .filter(|window| window.contains(address))
            .and_then(|_| bus.selected_bank())
    }

    /// Runs to `address` (run to cursor), also while running: the command
    /// carried out now gives way to it. In the `MBANK` window it stops in
    /// the bank shown now.
    pub fn run_to(&mut self, address: u16, now: Duration) {
        let bank = self.bank_shown_at(address);
        self.start(Command::RunTo { address, bank }, now);
    }

    /// Whether the configuration has a `CLOCK`, i.e. real time is possible.
    pub fn has_clock(&self) -> bool {
        self.pacer.is_some()
    }

    /// The speed of the emulation: the one chosen, or maximum speed without
    /// a `CLOCK`.
    pub fn speed(&self) -> Speed {
        if self.pacer.is_some() {
            self.speed
        } else {
            Speed::Maximum
        }
    }

    /// Whether a command is being carried out.
    pub fn is_running(&self) -> bool {
        self.debugger.is_running()
    }

    /// Starts a command; the pacing starts again from `now`.
    pub fn start(&mut self, command: Command, now: Duration) {
        self.debugger.start(command, &self.setup.machine);
        self.last_stop = None;
        self.into_line = false;
        self.inside_line = None;
        self.restart_timing(now);
    }

    /// Whether the machine runs as soon as it is powered on.
    pub fn run_after_start(&self) -> bool {
        self.run_after_start
    }

    /// Sets whether the machine runs as soon as it is powered on (from the
    /// next power cycle; the window pauses a machine just started itself).
    pub fn set_run_after_start(&mut self, run: bool) {
        self.run_after_start = run;
    }

    /// Pauses the running command.
    pub fn pause(&mut self) {
        self.debugger.pause();
        self.meter.clear();
    }

    /// The RES line. A running program goes on running from the reset
    /// vector; a step command still running is abandoned.
    pub fn reset(&mut self, now: Duration) {
        self.setup.machine.reset();
        match self.debugger.command() {
            Some(Command::Run) => self.restart_timing(now),
            Some(_) => self.pause(),
            None => {}
        }
        self.debugger.collect_events(&mut self.setup.machine);
    }

    /// Presses (`true`) or releases the IRQ button.
    pub fn set_irq_button(&mut self, pressed: bool) {
        self.irq_button = pressed;
        self.update_irq();
    }

    /// The IRQ input from the toolbar's button and the keypads' extra keys
    /// on IRQ.
    fn update_irq(&mut self) {
        let keypads = self.setup.machine.keypads().iter().any(|keypad| {
            keypad
                .setup()
                .extras
                .iter()
                .enumerate()
                .any(|(key, extra)| extra.line == KeyLine::Irq && keypad.extra_held(key))
        });
        self.setup
            .machine
            .set_irq_button(self.irq_button || keypads);
    }

    /// Holds or releases key `key` of the matrix of keypad `keypad`.
    pub fn press_key(&mut self, keypad: usize, key: usize, pressed: bool) {
        self.setup.machine.press_key(keypad, key, pressed);
    }

    /// Holds or releases extra key `key` of keypad `keypad`: on RES it
    /// resets the machine when pressed, on NMI it gives an NMI edge, on IRQ
    /// it holds the IRQ input.
    pub fn hold_extra(&mut self, keypad: usize, key: usize, held: bool, now: Duration) {
        if !self.setup.machine.hold_extra(keypad, key, held) {
            return;
        }
        let line = self.setup.machine.keypads()[keypad].setup().extras[key].line;
        match line {
            KeyLine::Reset if held => self.reset(now),
            KeyLine::Nmi if held => self.setup.machine.trigger_nmi(),
            KeyLine::Irq => self.update_irq(),
            KeyLine::Reset | KeyLine::Nmi => {}
        }
    }

    /// The pins of the device added as `item` that something else drives,
    /// with who: the running pattern generator (`the pattern generator
    /// (kbd.stim)`) and the keypads (`keypad 1`), bit n: pin n.
    pub fn pin_owners(&self, item: ItemId) -> Vec<(u64, String)> {
        let mut owners = Vec::new();
        let (driven, file) = self.generator_driven(item);
        if driven != 0 {
            owners.push((
                driven,
                format!("the pattern generator ({})", file.unwrap_or_default()),
            ));
        }
        for (index, keypad) in self.setup.machine.keypads().iter().enumerate() {
            let (device, mask) = keypad.column_mask();
            if device == item {
                owners.push((mask, format!("keypad {}", index + 1)));
            }
        }
        owners
    }

    /// Who drives pin `pin` of the device added as `item`, if anybody
    /// (see [`Session::pin_owners`]).
    pub fn pin_owner(&self, item: ItemId, pin: usize) -> Option<String> {
        self.pin_owners(item)
            .into_iter()
            .find(|(mask, _)| mask & 1 << pin != 0)
            .map(|(_, owner)| owner)
    }

    /// Runs at `speed` from `now` on; without a `CLOCK` the emulation stays
    /// at maximum speed.
    pub fn set_speed(&mut self, speed: Speed, now: Duration) {
        if self.pacer.is_some() && speed != self.speed {
            self.speed = speed;
            self.slow_down(now);
        }
    }

    /// Gives the pacer the slowdown of the chosen speed and the speed meter
    /// a window long enough to see some cycles (at least a second, at most
    /// half a minute), and starts both again from `now`.
    fn slow_down(&mut self, now: Duration) {
        let cycles = self.setup.machine.cycles();
        if let Some(pacer) = &mut self.pacer {
            let slowdown = match self.speed {
                Speed::Maximum => 1,
                Speed::Slowed(slowdown) => slowdown,
            };
            pacer.set_slowdown(slowdown, now, cycles);
            let hz = pacer.clock_hz() as f64 / slowdown as f64;
            let window = Duration::from_secs_f64((METER_CYCLES / hz).clamp(1.0, 30.0));
            self.meter.set_window(window);
        }
        self.restart_timing(now);
    }

    /// Carries out a control of the menu, toolbar or keyboard, if it is
    /// enabled now. `Quit` is left to the window.
    pub fn apply(&mut self, control: Control, now: Duration) {
        if !control.is_enabled(self.is_running(), self.has_clock()) {
            return;
        }
        match control {
            Control::Run => self.start(Command::Run, now),
            Control::Pause => self.pause(),
            Control::StepInto => self.start(Command::StepInto, now),
            Control::StepOver => self.start(Command::StepOver, now),
            Control::StepOut => self.start(Command::StepOut, now),
            Control::Reset => self.reset(now),
            Control::Nmi => self.setup.machine.trigger_nmi(),
            Control::Speed(speed) => self.set_speed(speed, now),
            Control::Slower => self.set_speed(self.speed.slower(), now),
            Control::Faster => self.set_speed(self.speed.faster(), now),
            // They need the cursor of the disassembly, a dialog, the files
            // or the window: the window does them.
            Control::RunToCursor
            | Control::ToggleBreakpoint
            | Control::LoadProgram
            | Control::PowerCycle
            | Control::Configuration
            | Control::OpenConfiguration
            | Control::Quit => {}
        }
    }

    /// Switches the machine off and on (specification, section 11): reads
    /// the configuration and every file it and `options` (the command line)
    /// name again, initialises RAM and video RAM, opens the serial devices
    /// and resets; then runs (if it runs after the start). Breakpoints, watchpoints, event settings and
    /// messages stay; the trace is emptied, the stopwatch starts at 0.
    ///
    /// The new machine is first built without its serial devices: if
    /// anything fails there, the old machine is kept as it was. Only then
    /// does the old machine close its serial devices (a device can be open
    /// only once) and the new one open them; if that fails, the new machine
    /// runs with the ACIA unconnected. Errors are also written to the
    /// messages.
    pub fn power_cycle(
        &mut self,
        options: &StartupOptions,
        files: &dyn FileSource,
        serial: &dyn SerialPorts,
        now: Duration,
    ) -> Result<(), PowerCycleError> {
        let offline = match power_on(options, files, &OfflinePorts) {
            Ok(setup) => setup,
            Err(error) => {
                let error = PowerCycleError {
                    message: error.to_string(),
                    powered_on: false,
                };
                self.report_power_cycle_error(&error);
                return Err(error);
            }
        };
        let needs_serial = uses_serial_devices(&offline.config);
        // The old machine is dropped here and closes its serial devices.
        self.setup = offline;
        let mut result = Ok(());
        if needs_serial {
            match power_on(options, files, serial) {
                Ok(setup) => self.setup = setup,
                Err(error) => {
                    result = Err(PowerCycleError {
                        message: error.to_string(),
                        powered_on: true,
                    });
                }
            }
        }
        self.pacer = self
            .setup
            .config
            .clock_hz
            .map(|clock_hz| Pacer::new(clock_hz, now, self.setup.machine.cycles()));
        self.slow_down(now);
        // The program may have been built again: its sources too.
        self.load_sources();
        let symbols = Symbols {
            labels: &self.setup.labels,
            debug_infos: &self.symbol_infos,
        };
        let lost = self.debugger.power_cycled(&symbols, &self.setup.machine);
        self.report_load_warnings();
        self.report_lost_breakpoints(&lost.breakpoints);
        if let Err(error) = &result {
            self.report_power_cycle_error(error);
        }
        if self.run_after_start {
            self.start(Command::Run, now);
        } else {
            self.pause();
        }
        result
    }

    /// Tells in the messages which breakpoints have no address after a
    /// power cycle: their label is gone, or their source line has no code
    /// now. They stay, but do not stop the program.
    fn report_lost_breakpoints(&mut self, lost: &[BreakpointId]) {
        for &id in lost {
            let Some(breakpoint) = self.debugger.breakpoints().get(id) else {
                continue;
            };
            let why = if breakpoint.location.is_source() {
                "the line has no code now"
            } else {
                "its label is not known now"
            };
            let text = format!(
                "breakpoint at `{}` does not stop: {why}",
                breakpoint.location
            );
            self.debugger.report_load_warning(&self.setup.machine, text);
        }
    }

    fn report_power_cycle_error(&mut self, error: &PowerCycleError) {
        self.debugger.report_load_failure(
            &self.setup.machine,
            format!("power cycle: {}", error.message),
        );
    }

    /// Loads an Atari `.com` program (*File → Load program*); only while
    /// paused. `bank` is the RAM bank (`None` without `MBANK`). The program
    /// is not started. If any segment cannot be loaded, nothing is; the
    /// error is also written to the messages.
    pub fn load_program(
        &mut self,
        files: &dyn FileSource,
        path: &Path,
        bank: Option<u8>,
    ) -> Result<LoadedProgram, String> {
        if self.is_running() {
            return Err("a program can be loaded only while paused".to_string());
        }
        let bus = self.setup.machine.bus_mut();
        let loaded = files
            .read(path)
            .map_err(|error| error.to_string())
            .and_then(|bytes| parse_com(&bytes).map_err(|error| error.to_string()))
            .and_then(|segments| {
                bus.load(&segments, bank)
                    .map_err(|error| error.to_string())?;
                Ok(LoadedProgram {
                    file: path.display().to_string(),
                    bank,
                    segments: segments.len(),
                    bytes: segments.iter().map(|segment| segment.data.len()).sum(),
                })
            });
        loaded.map_err(|message| {
            let text = format!("program `{}`: {message}", path.display());
            self.debugger
                .report_load_failure(&self.setup.machine, text.clone());
            text
        })
    }

    /// Starts the pacing and the speed measurement again from `now`, e.g.
    /// at the first frame, when opening the window took a while.
    pub fn restart_timing(&mut self, now: Duration) {
        if let Some(pacer) = &mut self.pacer {
            pacer.restart(now, self.setup.machine.cycles());
        }
        self.meter.clear();
    }

    /// The emulation of one frame: in real time the cycles owed since the
    /// last frame, at maximum speed as many as fit into
    /// [`MAX_SPEED_TIME`]. `clock` gives the current time; it is read
    /// several times at maximum speed.
    pub fn frame(&mut self, clock: &mut dyn FnMut() -> Duration) {
        let now = clock();
        let machine = &mut self.setup.machine;
        if !self.debugger.is_running() {
            self.debugger.collect_events(machine);
            return;
        }
        let stop = match &mut self.pacer {
            Some(pacer) if self.speed != Speed::Maximum => {
                let owed = pacer.cycles_owed(now, machine.cycles());
                self.debugger.run(machine, owed).stop
            }
            _ => {
                let deadline = now + MAX_SPEED_TIME;
                loop {
                    let report = self.debugger.run(machine, MAX_SPEED_SLICE);
                    if report.stop.is_some() || clock() >= deadline {
                        break report.stop;
                    }
                }
            }
        };
        self.meter.record(clock(), machine.cycles());
        if let Some(stop) = stop {
            let (pc, cycles) = self.place();
            if self.into_line && self.in_the_middle(pc) {
                self.inside_line = Some((pc, cycles));
            }
            self.last_stop = Some(stop);
            self.meter.clear();
        }
    }

    /// The fields of the status bar.
    pub fn status(&self) -> StatusLine {
        let labels = &self.setup.labels;
        let state = match self.debugger.command() {
            Some(command) => describe_command(command, self.speed(), labels),
            None => match self
                .last_stop
                .as_ref()
                .and_then(|stop| describe_stop(stop, &self.debugger, labels))
            {
                Some(reason) => format!("Paused: {reason}"),
                None => "Paused".to_string(),
            },
        };
        let machine = &self.setup.machine;
        let speed = self.meter.hz().filter(|_| self.is_running()).map(|hz| {
            let percent = self
                .pacer
                .as_ref()
                .and_then(|pacer| self.meter.percent_of(pacer.clock_hz()));
            format_speed(hz, percent, percent_decimals(self.speed()))
        });
        StatusLine {
            state,
            pc: format_address(machine.cpu().registers().pc, labels),
            cycles: format_cycles(machine.cycles()),
            speed,
            cpu: match machine.cpu().halt() {
                Some(Halt::Waiting) => Some(WAITING.to_string()),
                Some(Halt::Stopped) => Some(STOPPED.to_string()),
                None => None,
            },
        }
    }
}

#[cfg(test)]
mod tests;
