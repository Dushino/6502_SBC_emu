//! The emulation behind the main window: the machine, the debugger and the
//! timing of every frame (decision D3: one thread). Nothing here draws, so
//! it is tested with simulated time.

use std::time::Duration;

use sbc_core::config::MachineSetup;
use sbc_core::cpu::Halt;
use sbc_core::debugger::{Command, Debugger, Stop};
use sbc_core::formats::Labels;
use sbc_core::machine::{Pacer, SpeedMeter};

use crate::controls::Control;
use crate::status::{describe_command, describe_stop, format_address, format_cycles, format_speed};

/// Wall time given to the emulation in one frame at maximum speed; the rest
/// of a frame (1/60 s) is left for drawing.
pub const MAX_SPEED_TIME: Duration = Duration::from_millis(10);

/// Cycles run between two looks at the clock at maximum speed.
pub const MAX_SPEED_SLICE: u64 = 20_000;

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
    pub cpu: Option<&'static str>,
}

/// The machine with its debugger and timing.
pub struct Session {
    setup: MachineSetup,
    debugger: Debugger,
    /// Real-time pacing; `None` without `CLOCK` (always maximum speed).
    pacer: Option<Pacer>,
    speed: SpeedMeter,
    /// The maximum speed switch.
    max_speed: bool,
    /// Why the debugger stopped last; cleared by the next command.
    last_stop: Option<Stop>,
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
            debugger: Debugger::new(),
            pacer,
            speed: SpeedMeter::new(SpeedMeter::DEFAULT_WINDOW),
            max_speed: false,
            last_stop: None,
        };
        session.start(Command::Run, now);
        session
    }

    /// The debugger to change, with the labels to show.
    pub fn debugger_and_labels(&mut self) -> (&mut Debugger, &Labels) {
        (&mut self.debugger, &self.setup.labels)
    }

    /// Whether the configuration has a `CLOCK`, i.e. real time is possible.
    pub fn has_clock(&self) -> bool {
        self.pacer.is_some()
    }

    /// Whether the emulation runs at maximum speed: switched on, or no
    /// `CLOCK` configured.
    pub fn max_speed(&self) -> bool {
        self.max_speed || self.pacer.is_none()
    }

    /// Whether a command is being carried out.
    pub fn is_running(&self) -> bool {
        self.debugger.is_running()
    }

    /// Starts a command; the pacing starts again from `now`.
    pub fn start(&mut self, command: Command, now: Duration) {
        self.debugger.start(command, &self.setup.machine);
        self.last_stop = None;
        self.restart_timing(now);
    }

    /// Pauses the running command.
    pub fn pause(&mut self) {
        self.debugger.pause();
        self.speed.clear();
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
        self.setup.machine.set_irq_button(pressed);
    }

    /// Switches maximum speed on or off; without a `CLOCK` it stays on.
    pub fn set_max_speed(&mut self, on: bool, now: Duration) {
        if self.pacer.is_some() && on != self.max_speed {
            self.max_speed = on;
            self.restart_timing(now);
        }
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
            Control::MaxSpeed => self.set_max_speed(!self.max_speed, now),
            Control::Quit => {}
        }
    }

    fn restart_timing(&mut self, now: Duration) {
        if let Some(pacer) = &mut self.pacer {
            pacer.restart(now, self.setup.machine.cycles());
        }
        self.speed.clear();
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
            Some(pacer) if !self.max_speed => {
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
        self.speed.record(clock(), machine.cycles());
        if let Some(stop) = stop {
            self.last_stop = Some(stop);
            self.speed.clear();
        }
    }

    /// The fields of the status bar.
    pub fn status(&self) -> StatusLine {
        let labels = &self.setup.labels;
        let state = match self.debugger.command() {
            Some(command) => describe_command(command, self.max_speed(), labels),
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
        let speed = self.speed.hz().filter(|_| self.is_running()).map(|hz| {
            let percent = self
                .pacer
                .as_ref()
                .and_then(|pacer| self.speed.percent_of(pacer.clock_hz()));
            format_speed(hz, percent)
        });
        StatusLine {
            state,
            pc: format_address(machine.cpu().registers().pc, labels),
            cycles: format_cycles(machine.cycles()),
            speed,
            cpu: match machine.cpu().halt() {
                Some(Halt::Waiting) => Some("waiting (WAI)"),
                Some(Halt::Stopped) => Some("stopped (STP)"),
                None => None,
            },
        }
    }
}

#[cfg(test)]
mod tests;
