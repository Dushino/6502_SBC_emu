//! The controls of the main window (specification, sections 9.1 and 11):
//! what the menu, the toolbar and the keyboard shortcuts can do, and when.
//! The IRQ button is not here: it is held, not clicked.

/// How fast the machine runs: as fast as the computer can, or its clock
/// slowed down so many times (1: real time).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Speed {
    /// As fast as the computer can.
    Maximum,
    /// The clock slowed down this many times (1, 10, … 1 000 000).
    Slowed(u64),
}

impl Speed {
    /// The speeds to choose from, fastest first.
    pub const ALL: [Speed; 8] = [
        Speed::Maximum,
        Speed::Slowed(1),
        Speed::Slowed(10),
        Speed::Slowed(100),
        Speed::Slowed(1_000),
        Speed::Slowed(10_000),
        Speed::Slowed(100_000),
        Speed::Slowed(1_000_000),
    ];

    /// The name shown in the toolbar and the menu.
    pub fn label(self) -> &'static str {
        match self {
            Speed::Maximum => "Maximum speed",
            Speed::Slowed(1) => "1× (real time)",
            Speed::Slowed(10) => "10× slower",
            Speed::Slowed(100) => "100× slower",
            Speed::Slowed(1_000) => "1000× slower",
            Speed::Slowed(10_000) => "10 000× slower",
            Speed::Slowed(100_000) => "100 000× slower",
            Speed::Slowed(_) => "1 000 000× slower",
        }
    }

    /// As the layout file keeps it: `max`, `1`, `10`, … `1000000`.
    pub fn key(self) -> String {
        match self {
            Speed::Maximum => "max".to_string(),
            Speed::Slowed(slowdown) => slowdown.to_string(),
        }
    }

    /// One step slower along [`Speed::ALL`]; the slowest stays.
    pub fn slower(self) -> Speed {
        let index = Speed::ALL
            .iter()
            .position(|speed| *speed == self)
            .unwrap_or(1);
        Speed::ALL[(index + 1).min(Speed::ALL.len() - 1)]
    }

    /// One step faster along [`Speed::ALL`]; maximum speed stays.
    pub fn faster(self) -> Speed {
        let index = Speed::ALL
            .iter()
            .position(|speed| *speed == self)
            .unwrap_or(1);
        Speed::ALL[index.saturating_sub(1)]
    }

    /// The speed of a [`Speed::key`]; `None` if it is none of them.
    pub fn from_key(key: &str) -> Option<Speed> {
        Speed::ALL
            .into_iter()
            .find(|speed| speed.key() == key.trim())
    }
}

/// Something the user can do from the menu, the toolbar or the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Control {
    /// Run until a breakpoint or a pause.
    Run,
    /// Pause the running program.
    Pause,
    /// Execute one instruction.
    StepInto,
    /// Execute one instruction; a call is executed as a whole.
    StepOver,
    /// Run until the current subroutine returns.
    StepOut,
    /// Run until the instruction selected in the disassembly.
    RunToCursor,
    /// Set or remove a breakpoint at the instruction selected in the
    /// disassembly.
    ToggleBreakpoint,
    /// The RES line of the computer.
    Reset,
    /// One NMI edge.
    Nmi,
    /// Run at this speed.
    Speed(Speed),
    /// Run one step slower.
    Slower,
    /// Run one step faster.
    Faster,
    /// Open the *Load program* dialog.
    LoadProgram,
    /// Switch the machine off and on, reading all files again.
    PowerCycle,
    /// Open the *Configuration* window.
    Configuration,
    /// Open another configuration (another machine).
    OpenConfiguration,
    /// End the emulator.
    Quit,
}

impl Control {
    /// The controls of the toolbar, in their order.
    pub const TOOLBAR: [Control; 7] = [
        Control::Run,
        Control::Pause,
        Control::StepInto,
        Control::StepOver,
        Control::StepOut,
        Control::Reset,
        Control::Nmi,
    ];

    /// The name shown on a button or in the menu.
    pub fn label(self) -> &'static str {
        match self {
            Control::Run => "Run",
            Control::Pause => "Pause",
            Control::StepInto => "Step into",
            Control::StepOver => "Step over",
            Control::StepOut => "Step out",
            Control::RunToCursor => "Run to cursor",
            Control::ToggleBreakpoint => "Toggle breakpoint",
            Control::Reset => "Reset",
            Control::Nmi => "NMI",
            Control::Speed(speed) => speed.label(),
            Control::Slower => "Slower",
            Control::Faster => "Faster",
            Control::LoadProgram => "Load program...",
            Control::PowerCycle => "Power cycle",
            Control::Configuration => "Configuration...",
            Control::OpenConfiguration => "Open configuration...",
            Control::Quit => "Quit",
        }
    }

    /// The keyboard shortcut, as shown in the menu.
    pub fn shortcut(self) -> Option<&'static str> {
        match self {
            Control::Run => Some("F5"),
            Control::Pause => Some("F6"),
            Control::StepInto => Some("F11"),
            Control::StepOver => Some("F10"),
            Control::StepOut => Some("Shift+F11"),
            Control::RunToCursor => Some("Ctrl+F10"),
            Control::ToggleBreakpoint => Some("F9"),
            Control::LoadProgram => Some("Ctrl+O"),
            Control::PowerCycle => Some("Ctrl+Shift+F5"),
            Control::Configuration => Some("Ctrl+K"),
            Control::OpenConfiguration => Some("Ctrl+Shift+O"),
            Control::Quit => Some("Ctrl+Q"),
            Control::Slower => Some("Ctrl+PgDn, Ctrl+Keypad -"),
            Control::Faster => Some("Ctrl+PgUp, Ctrl+Keypad +"),
            Control::Reset | Control::Nmi | Control::Speed(_) => None,
        }
    }

    /// Whether the control can be used now: while the program runs, only
    /// pausing, reset, NMI, run to cursor, breakpoints, power cycle, the
    /// configuration and the speed make sense; while it is paused, everything but pausing. The speed can be chosen only with
    /// a configured clock (without one the emulator always runs at maximum
    /// speed).
    pub fn is_enabled(self, running: bool, has_clock: bool) -> bool {
        match self {
            Control::Pause => running,
            Control::Run
            | Control::StepInto
            | Control::StepOver
            | Control::StepOut
            | Control::LoadProgram => !running,
            Control::Speed(_) | Control::Slower | Control::Faster => has_clock,
            Control::Reset
            | Control::Nmi
            | Control::RunToCursor
            | Control::ToggleBreakpoint
            | Control::PowerCycle
            | Control::Configuration
            | Control::OpenConfiguration
            | Control::Quit => true,
        }
    }
}

/// The keys used by the shortcuts, independent of the user interface
/// library.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutKey {
    /// F5
    F5,
    /// F6
    F6,
    /// F9
    F9,
    /// F10
    F10,
    /// F11
    F11,
    /// K
    K,
    /// O
    O,
    /// Q
    Q,
    /// Page Down
    PageDown,
    /// Page Up
    PageUp,
    /// Minus of the numeric keypad
    KeypadSubtract,
    /// Plus of the numeric keypad
    KeypadAdd,
}

/// The control of a key pressed with or without Shift and Ctrl.
pub fn control_for_key(key: ShortcutKey, shift: bool, ctrl: bool) -> Option<Control> {
    match (key, shift, ctrl) {
        (ShortcutKey::F5, false, false) => Some(Control::Run),
        (ShortcutKey::F5, true, true) => Some(Control::PowerCycle),
        (ShortcutKey::F6, false, false) => Some(Control::Pause),
        (ShortcutKey::F9, false, false) => Some(Control::ToggleBreakpoint),
        (ShortcutKey::F10, false, true) => Some(Control::RunToCursor),
        (ShortcutKey::F10, false, false) => Some(Control::StepOver),
        (ShortcutKey::F11, false, false) => Some(Control::StepInto),
        (ShortcutKey::F11, true, false) => Some(Control::StepOut),
        (ShortcutKey::K, false, true) => Some(Control::Configuration),
        (ShortcutKey::O, false, true) => Some(Control::LoadProgram),
        (ShortcutKey::O, true, true) => Some(Control::OpenConfiguration),
        (ShortcutKey::Q, false, true) => Some(Control::Quit),
        (ShortcutKey::PageDown | ShortcutKey::KeypadSubtract, false, true) => Some(Control::Slower),
        (ShortcutKey::PageUp | ShortcutKey::KeypadAdd, false, true) => Some(Control::Faster),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_match_the_keys() {
        let keys = [
            (ShortcutKey::F5, false, false),
            (ShortcutKey::F6, false, false),
            (ShortcutKey::F9, false, false),
            (ShortcutKey::F10, false, false),
            (ShortcutKey::F10, false, true),
            (ShortcutKey::F11, false, false),
            (ShortcutKey::F11, true, false),
            (ShortcutKey::F5, true, true),
            (ShortcutKey::K, false, true),
            (ShortcutKey::O, false, true),
            (ShortcutKey::O, true, true),
            (ShortcutKey::Q, false, true),
        ];
        for (key, shift, ctrl) in keys {
            let control = control_for_key(key, shift, ctrl).unwrap();
            let text = control.shortcut().unwrap();
            assert_eq!(text.contains("Shift+"), shift, "{text}");
            assert_eq!(text.starts_with("Ctrl+"), ctrl, "{text}");
            assert!(text.ends_with(&format!("+{key:?}")) || text == format!("{key:?}"));
        }
        assert_eq!(
            control_for_key(ShortcutKey::F5, true, true),
            Some(Control::PowerCycle)
        );
        assert_eq!(control_for_key(ShortcutKey::Q, false, false), None);
        assert_eq!(control_for_key(ShortcutKey::F5, true, false), None);
        assert_eq!(control_for_key(ShortcutKey::F10, true, true), None);
    }

    #[test]
    fn controls_while_running_and_paused() {
        let running: Vec<Control> = Control::TOOLBAR
            .into_iter()
            .filter(|control| control.is_enabled(true, true))
            .collect();
        assert_eq!(running, [Control::Pause, Control::Reset, Control::Nmi]);
        let paused: Vec<Control> = Control::TOOLBAR
            .into_iter()
            .filter(|control| control.is_enabled(false, true))
            .collect();
        assert_eq!(
            paused,
            [
                Control::Run,
                Control::StepInto,
                Control::StepOver,
                Control::StepOut,
                Control::Reset,
                Control::Nmi
            ]
        );
    }

    #[test]
    fn cursor_controls() {
        assert!(Control::RunToCursor.is_enabled(false, true));
        assert!(
            Control::RunToCursor.is_enabled(true, true),
            "also while running"
        );
        assert!(Control::ToggleBreakpoint.is_enabled(true, true));
    }

    #[test]
    fn the_speed_needs_a_clock() {
        for speed in Speed::ALL {
            assert!(Control::Speed(speed).is_enabled(true, true));
            assert!(!Control::Speed(speed).is_enabled(false, false));
        }
        assert!(Control::Quit.is_enabled(true, false));
    }

    #[test]
    fn speeds_step_by_step_to_the_ends() {
        assert_eq!(Speed::Slowed(1).slower(), Speed::Slowed(10));
        assert_eq!(Speed::Maximum.slower(), Speed::Slowed(1));
        assert_eq!(Speed::Slowed(1_000_000).slower(), Speed::Slowed(1_000_000));
        assert_eq!(Speed::Slowed(10).faster(), Speed::Slowed(1));
        assert_eq!(Speed::Slowed(1).faster(), Speed::Maximum);
        assert_eq!(Speed::Maximum.faster(), Speed::Maximum);
        let mut speed = Speed::Maximum;
        for expected in Speed::ALL.into_iter().skip(1) {
            speed = speed.slower();
            assert_eq!(speed, expected);
        }
    }

    #[test]
    fn the_keys_of_the_speed() {
        for key in [ShortcutKey::PageDown, ShortcutKey::KeypadSubtract] {
            assert_eq!(control_for_key(key, false, true), Some(Control::Slower));
            assert_eq!(control_for_key(key, false, false), None, "only with Ctrl");
        }
        for key in [ShortcutKey::PageUp, ShortcutKey::KeypadAdd] {
            assert_eq!(control_for_key(key, false, true), Some(Control::Faster));
            assert_eq!(control_for_key(key, true, true), None);
        }
        assert!(Control::Slower.is_enabled(true, true));
        assert!(!Control::Faster.is_enabled(false, false), "without a clock");
        assert_eq!(Control::Slower.shortcut(), Some("Ctrl+PgDn, Ctrl+Keypad -"));
    }

    #[test]
    fn speeds_by_name_and_key() {
        let labels = Speed::ALL.map(Speed::label);
        assert_eq!(
            labels,
            [
                "Maximum speed",
                "1× (real time)",
                "10× slower",
                "100× slower",
                "1000× slower",
                "10 000× slower",
                "100 000× slower",
                "1 000 000× slower"
            ]
        );
        for speed in Speed::ALL {
            assert_eq!(Speed::from_key(&speed.key()), Some(speed));
        }
        assert_eq!(Speed::Maximum.key(), "max");
        assert_eq!(Speed::Slowed(1000).key(), "1000");
        assert_eq!(Speed::from_key("3"), None);
    }

    #[test]
    fn loading_only_while_paused_power_cycle_always() {
        assert!(Control::LoadProgram.is_enabled(false, true));
        assert!(!Control::LoadProgram.is_enabled(true, true));
        assert!(Control::PowerCycle.is_enabled(true, false));
        assert!(Control::PowerCycle.is_enabled(false, false));
    }

    #[test]
    fn labels() {
        assert_eq!(Control::StepOut.label(), "Step out");
        assert_eq!(Control::Speed(Speed::Maximum).label(), "Maximum speed");
        assert_eq!(Control::Reset.shortcut(), None);
    }
}
