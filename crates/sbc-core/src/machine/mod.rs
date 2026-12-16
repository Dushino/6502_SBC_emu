//! The machine: the CPU and the bus with its devices, wired together
//! (specification, sections 7.1 and 8).
//!
//! The machine executes the CPU step by step. Before every step it sets the
//! CPU's IRQ input from the devices and the IRQ button; after every step it
//! advances the devices by the cycles the step took, and attaches the
//! program counter and cycle count to the events the bus recorded. The
//! devices with watched pins, and those the pattern generator drives or
//! watches while it runs, are advanced one cycle at a time.

mod timing;

#[cfg(test)]
mod tests;

pub use timing::{Pacer, SpeedMeter};

use crate::bus::{Bus, BusEvent, DeviceWarning, ItemId};
use crate::cpu::{Cpu, CpuKind, Halt, NextStep, Step};
use crate::display7::Display7;
use crate::generator::{Generator, GeneratorEvent};
use crate::keypad::Keypad;

/// What happened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventKind {
    /// Something on the bus, e.g. an access to an unmapped address.
    Bus(BusEvent),
    /// A warning of a device, e.g. a transmit overrun of the ACIA.
    Device {
        /// The configuration item of the device.
        item: ItemId,
        /// The warning.
        warning: DeviceWarning,
    },
    /// Something in the pattern generator, e.g. `$break`.
    Generator(GeneratorEvent),
}

/// An event with the moment it happened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MachineEvent {
    /// Cycle count of the machine when the step that caused the event began.
    pub cycle: u64,
    /// Address of the instruction (or the program counter at the start of
    /// the interrupt sequence) that caused the event.
    pub pc: u16,
    /// What happened.
    pub kind: EventKind,
}

/// Who changed a pin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Origin {
    /// The machine: the instruction by a register access, or the device
    /// itself (a timer, a pulse).
    Machine,
    /// Something outside the machine between two instructions, e.g. a
    /// click in the device's window.
    Outside,
    /// The pattern generator.
    Generator,
    /// A keypad (its columns follow its rows and keys).
    Keypad,
}

/// A change of a watched pin of a device (see [`Machine::set_pin_watches`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PinEdge {
    /// The configuration item of the device.
    pub item: ItemId,
    /// The pin: its position in `Device::pin_names`.
    pub pin: usize,
    /// The new level.
    pub high: bool,
    /// The cycle it changed in: the start of the instruction if the
    /// instruction changed it (by a register access), a later cycle if the
    /// device did.
    pub cycle: u64,
    /// Who changed it.
    pub origin: Origin,
}

/// The watched pins of one device and their levels at the last look.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PinWatch {
    item: ItemId,
    mask: u64,
    levels: u64,
}

/// Why [`Machine::run`] ended before its cycle budget was used up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopReason {
    /// The CPU met an undocumented or reserved opcode.
    InvalidOpcode {
        /// Address of the opcode.
        address: u16,
        /// The opcode.
        opcode: u8,
    },
}

/// Result of [`Machine::run`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunOutcome {
    /// Cycles actually run; may exceed the budget by less than one
    /// instruction.
    pub cycles: u64,
    /// Set when the run ended early.
    pub stop: Option<StopReason>,
}

/// The emulated computer.
pub struct Machine {
    cpu: Cpu,
    bus: Bus,
    /// The IRQ button of the user interface: one more input of the wired
    /// AND of all IRQ outputs.
    irq_button: bool,
    /// Whether a device pulls the NMI input low (e.g. a 6530 wired to NMI).
    device_nmi: bool,
    events: Vec<MachineEvent>,
    /// Cycles the CPU spent waiting for an interrupt (`WAI`).
    waiting_cycles: u64,
    /// Watched pins; their devices are ticked one cycle at a time.
    pin_watches: Vec<PinWatch>,
    /// The devices of `pin_watches`.
    watched_items: Vec<ItemId>,
    /// Changes of watched pins not taken yet.
    pin_edges: Vec<PinEdge>,
    /// The pattern generator, if one is loaded.
    generator: Option<Generator>,
    /// The devices of `pin_watches` and of the generator.
    exact_items: Vec<ItemId>,
    /// The keypads, updated after every step.
    keypads: Vec<Keypad>,
    /// Their column pins (device, mask), which the generator must not drive.
    keypad_pins: Vec<(ItemId, u64)>,
    /// The seven-segment displays, which look at their pins after a write
    /// to their devices.
    displays: Vec<Display7>,
}

impl Machine {
    /// Builds the machine and performs the power-on reset. The bus must
    /// already hold everything loaded at power-on (ROM, programs), because
    /// the CPU reads the reset vector here.
    pub fn new(kind: CpuKind, bus: Bus) -> Self {
        let mut machine = Self {
            cpu: Cpu::new(kind),
            bus,
            irq_button: false,
            device_nmi: false,
            events: Vec::new(),
            waiting_cycles: 0,
            pin_watches: Vec::new(),
            watched_items: Vec::new(),
            pin_edges: Vec::new(),
            generator: None,
            exact_items: Vec::new(),
            keypads: Vec::new(),
            keypad_pins: Vec::new(),
            displays: Vec::new(),
        };
        machine.reset();
        machine
    }

    /// The RES line: resets the devices and the bank switch, then the CPU.
    /// Memory keeps its content.
    pub fn reset(&mut self) {
        self.bus.reset();
        let cycles = self.cpu.reset(&mut self.bus);
        self.bus.tick(cycles);
        self.collect_events(self.cpu.registers().pc, self.cpu.cycles());
        // RES changes pins (e.g. outputs become inputs): not reported.
        self.sync_pins();
        let now = self.cycles();
        for display in &mut self.displays {
            display.update(now, &self.bus);
        }
    }

    /// Generates one NMI edge (the NMI button).
    pub fn trigger_nmi(&mut self) {
        // While a device holds the input low, the button changes nothing.
        if !self.device_nmi {
            self.cpu.set_nmi(true);
            self.cpu.set_nmi(false);
        }
    }

    /// The NMI input follows the devices: a device that starts pulling it
    /// low gives an NMI.
    fn update_nmi(&mut self) {
        let nmi = self.bus.nmi();
        if nmi != self.device_nmi {
            self.device_nmi = nmi;
            self.cpu.set_nmi(nmi);
        }
    }

    /// Presses (`true`) or releases the IRQ button.
    pub fn set_irq_button(&mut self, pressed: bool) {
        self.irq_button = pressed;
    }

    /// Whether the IRQ button is pressed.
    pub fn irq_button(&self) -> bool {
        self.irq_button
    }

    /// Whether the IRQ input of the CPU is active (a device requests an
    /// interrupt or the IRQ button is pressed).
    pub fn irq_active(&self) -> bool {
        self.irq_button || self.bus.irq()
    }

    /// What the next [`Machine::step`] will do: execute an instruction,
    /// serve an interrupt or stay halted.
    pub fn next_step(&self) -> NextStep {
        self.cpu.next_step(self.irq_active())
    }

    /// Executes one CPU step and advances the devices by its cycles.
    pub fn step(&mut self) -> Step {
        let pc = self.cpu.registers().pc;
        let start = self.cpu.cycles();
        let generating = self.generator.as_ref().is_some_and(Generator::is_running);
        if generating {
            // What is due before the instruction.
            self.run_generator(start);
        }
        self.cpu.set_irq(self.irq_active());
        self.update_nmi();
        let step = self.cpu.step(&mut self.bus);
        if let Step::Halted {
            halt: Halt::Waiting,
            cycles,
        } = step
        {
            self.waiting_cycles += u64::from(cycles);
        }
        let pc = match step {
            Step::Instruction { address, .. } | Step::InvalidOpcode { address, .. } => address,
            Step::Interrupt { .. } | Step::Halted { .. } => pc,
        };
        if self.pin_watches.is_empty() && !generating {
            self.bus.tick(step.cycles());
        } else {
            self.tick_exact(start, step.cycles(), generating);
        }
        if !self.keypads.is_empty() {
            self.update_keypads();
        }
        if !self.displays.is_empty() {
            self.update_displays();
        }
        self.collect_events(pc, start);
        step
    }

    /// The columns of the keypads follow their rows and keys now.
    fn update_keypads(&mut self) {
        let now = self.cycles();
        let mut changed = false;
        for keypad in &mut self.keypads {
            if keypad.wants_update(&self.bus) {
                changed |= keypad.update(now, &mut self.bus);
            }
        }
        if changed {
            self.check_pins(now, Origin::Keypad);
        }
    }

    /// The displays look at their pins if the program wrote to their
    /// devices.
    fn update_displays(&mut self) {
        let now = self.cycles();
        for display in &mut self.displays {
            if display.wants_update(&self.bus) {
                display.update(now, &self.bus);
            }
        }
    }

    /// Adds a seven-segment display; it looks at its pins at once.
    pub fn add_display(&mut self, mut display: Display7) {
        display.update(self.cycles(), &self.bus);
        self.displays.push(display);
    }

    /// The seven-segment displays, in the order of the configuration.
    pub fn displays(&self) -> &[Display7] {
        &self.displays
    }

    /// Adds a keypad; its columns are driven at once.
    pub fn add_keypad(&mut self, keypad: Keypad) {
        self.keypad_pins.push(keypad.column_mask());
        self.keypads.push(keypad);
        let now = self.cycles();
        if let Some(keypad) = self.keypads.last_mut() {
            keypad.update(now, &mut self.bus);
        }
    }

    /// The keypads, in the order of the configuration.
    pub fn keypads(&self) -> &[Keypad] {
        &self.keypads
    }

    /// Holds (`true`) or releases key `key` of keypad `keypad`; the columns
    /// follow at once.
    pub fn press_key(&mut self, keypad: usize, key: usize, pressed: bool) {
        let now = self.cycles();
        if let Some(keypad) = self.keypads.get_mut(keypad)
            && keypad.set_pressed(key, pressed, now)
        {
            keypad.update(now, &mut self.bus);
        }
    }

    /// Holds or releases extra key `key` of keypad `keypad` (what it is
    /// wired to is up to the caller); returns whether it changed.
    pub fn hold_extra(&mut self, keypad: usize, key: usize, held: bool) -> bool {
        self.keypads
            .get_mut(keypad)
            .is_some_and(|keypad| keypad.set_extra(key, held))
    }

    /// Advances the devices by the `cycles` of a step that began at cycle
    /// `start`, the watched ones (and those of the generator while it runs)
    /// one cycle at a time, and records the changes of their watched pins:
    /// first those the instruction made, then those of every cycle. The
    /// generator looks at the pins and drives them after each.
    fn tick_exact(&mut self, start: u64, cycles: u32, generating: bool) {
        let items = std::mem::take(if generating {
            &mut self.exact_items
        } else {
            &mut self.watched_items
        });
        self.check_pins(start, Origin::Machine);
        if generating {
            self.run_generator(start);
        }
        self.bus.tick_others(&items, cycles);
        for cycle in 1..=cycles {
            let now = start + u64::from(cycle);
            for &item in &items {
                self.bus.tick_device(item, 1);
            }
            self.check_pins(now, Origin::Machine);
            if generating {
                self.run_generator(now);
            }
        }
        if generating {
            self.exact_items = items;
        } else {
            self.watched_items = items;
        }
    }

    /// Lets the generator act at `cycle` and records the pins it changed.
    fn run_generator(&mut self, cycle: u64) {
        if let Some(generator) = &mut self.generator {
            generator.run(cycle, &mut self.bus, &self.keypad_pins);
        }
        self.check_pins(cycle, Origin::Generator);
    }

    /// Loads a pattern generator (`None`: removes it); it does nothing until
    /// [`Machine::start_generator`].
    pub fn set_generator(&mut self, generator: Option<Generator>) {
        self.generator = generator;
        self.update_exact_items();
    }

    /// The pattern generator, if one is loaded.
    pub fn generator(&self) -> Option<&Generator> {
        self.generator.as_ref()
    }

    /// Starts the pattern generator's first file now (from its beginning).
    pub fn start_generator(&mut self) {
        let cycle = self.cycles();
        if let Some(generator) = &mut self.generator {
            generator.start(cycle);
        }
    }

    /// Stops the pattern generator's files.
    pub fn stop_generator(&mut self) {
        if let Some(generator) = &mut self.generator {
            generator.stop();
        }
    }

    /// The devices advanced one cycle at a time while the generator runs.
    fn update_exact_items(&mut self) {
        let mut items = self.watched_items.clone();
        if let Some(generator) = &self.generator {
            for &item in generator.items() {
                if !items.contains(&item) {
                    items.push(item);
                }
            }
        }
        self.exact_items = items;
    }

    /// The pin levels of the device added as `item`.
    fn pin_levels(&self, item: ItemId) -> u64 {
        self.bus
            .device(item)
            .map_or(0, |device| device.pin_levels())
    }

    /// Records the changes of the watched pins since the last look.
    fn check_pins(&mut self, cycle: u64, origin: Origin) {
        for index in 0..self.pin_watches.len() {
            let watch = self.pin_watches[index];
            let levels = self.pin_levels(watch.item);
            let mut changed = (levels ^ watch.levels) & watch.mask;
            self.pin_watches[index].levels = levels;
            while changed != 0 {
                let pin = changed.trailing_zeros() as usize;
                changed &= changed - 1;
                self.pin_edges.push(PinEdge {
                    item: watch.item,
                    pin,
                    high: levels & (1 << pin) != 0,
                    cycle,
                    origin,
                });
            }
        }
    }

    /// Watches the pins `mask` of the devices added as `item` (pairs
    /// `(item, mask)`; replaces the earlier watches): their changes become
    /// [`PinEdge`]s, found after every cycle of a watched device. The
    /// other devices still advance a whole step at a time, so nothing slows
    /// down without watches. A device watched already keeps the levels of
    /// the last look, so that [`Machine::poll_pins`] finds a change made
    /// from outside since.
    pub fn set_pin_watches(&mut self, watches: &[(ItemId, u64)]) {
        let old = std::mem::take(&mut self.pin_watches);
        for &(item, mask) in watches.iter().filter(|(_, mask)| *mask != 0) {
            let levels = old
                .iter()
                .find(|watch| watch.item == item)
                .map_or_else(|| self.pin_levels(item), |watch| watch.levels);
            self.pin_watches.push(PinWatch { item, mask, levels });
        }
        self.watched_items = self.pin_watches.iter().map(|watch| watch.item).collect();
        self.update_exact_items();
    }

    /// Takes the levels of now as the last look, e.g. when the program
    /// starts again, so that changes made while it was paused are not
    /// reported.
    pub fn sync_pins(&mut self) {
        for index in 0..self.pin_watches.len() {
            self.pin_watches[index].levels = self.pin_levels(self.pin_watches[index].item);
        }
    }

    /// Records the changes of the watched pins since the last look as made
    /// from outside (between instructions).
    pub fn poll_pins(&mut self) {
        self.check_pins(self.cycles(), Origin::Outside);
    }

    /// The changes of watched pins recorded since the last call, oldest
    /// first.
    pub fn take_pin_edges(&mut self) -> Vec<PinEdge> {
        std::mem::take(&mut self.pin_edges)
    }

    /// Runs until at least `budget` cycles have passed or the CPU meets an
    /// invalid opcode.
    pub fn run(&mut self, budget: u64) -> RunOutcome {
        let start = self.cycles();
        while self.cycles() - start < budget {
            if let Step::InvalidOpcode { address, opcode } = self.step() {
                return RunOutcome {
                    cycles: self.cycles() - start,
                    stop: Some(StopReason::InvalidOpcode { address, opcode }),
                };
            }
        }
        RunOutcome {
            cycles: self.cycles() - start,
            stop: None,
        }
    }

    /// Cycles since power-on.
    pub fn cycles(&self) -> u64 {
        self.cpu.cycles()
    }

    /// Cycles the CPU spent waiting for an interrupt (`WAI`) since
    /// power-on, e.g. to show how busy the program is.
    pub fn waiting_cycles(&self) -> u64 {
        self.waiting_cycles
    }

    /// The CPU.
    pub fn cpu(&self) -> &Cpu {
        &self.cpu
    }

    /// The CPU, for changes by the debugger.
    pub fn cpu_mut(&mut self) -> &mut Cpu {
        &mut self.cpu
    }

    /// The bus with memory and devices.
    pub fn bus(&self) -> &Bus {
        &self.bus
    }

    /// The bus, for changes by the debugger and for loading programs.
    pub fn bus_mut(&mut self) -> &mut Bus {
        &mut self.bus
    }

    /// Returns and clears the events recorded since the last call. The
    /// caller should take them regularly (e.g. every frame); they are kept
    /// until then.
    pub fn take_events(&mut self) -> Vec<MachineEvent> {
        std::mem::take(&mut self.events)
    }

    /// Moves the bus events and device warnings of the last step into
    /// `events`.
    fn collect_events(&mut self, pc: u16, cycle: u64) {
        for event in self.bus.take_events() {
            self.events.push(MachineEvent {
                cycle,
                pc,
                kind: EventKind::Bus(event),
            });
        }
        for (item, warning) in self.bus.take_device_warnings() {
            self.events.push(MachineEvent {
                cycle,
                pc,
                kind: EventKind::Device { item, warning },
            });
        }
        if let Some(generator) = &mut self.generator {
            for event in generator.take_events() {
                self.events.push(MachineEvent {
                    cycle,
                    pc,
                    kind: EventKind::Generator(event),
                });
            }
        }
    }
}
