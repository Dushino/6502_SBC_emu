//! Helpers shared by the unit tests of several modules.

use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;

use crate::address::AddressRange;
use crate::bus::Device;

/// Shorthand for a valid address range.
pub(crate) fn range(start: u16, end: u16) -> AddressRange {
    AddressRange::new(start, end).unwrap()
}

/// State of a [`FakeDevice`], shared with the test.
#[derive(Default)]
pub(crate) struct FakeState {
    pub(crate) registers: [u8; 16],
    pub(crate) reads: Vec<u16>,
    pub(crate) cycles: u64,
    pub(crate) irq: bool,
    pub(crate) resets: usize,
}

/// A device with plain registers that records how it is used. The test
/// keeps the shared state to look inside after the bus took the device.
pub(crate) struct FakeDevice {
    state: Rc<RefCell<FakeState>>,
    register_count: u16,
}

impl FakeDevice {
    /// A boxed fake device with 16 registers and its shared state.
    pub(crate) fn boxed() -> (Box<dyn Device>, Rc<RefCell<FakeState>>) {
        Self::with_size(16)
    }

    /// A boxed fake device with the given register count.
    pub(crate) fn with_size(register_count: u16) -> (Box<dyn Device>, Rc<RefCell<FakeState>>) {
        let state = Rc::new(RefCell::new(FakeState::default()));
        let device = FakeDevice {
            state: Rc::clone(&state),
            register_count,
        };
        (Box::new(device), state)
    }
}

impl Device for FakeDevice {
    fn name(&self) -> &str {
        "fake chip"
    }

    fn register_count(&self) -> u16 {
        self.register_count
    }

    fn read(&mut self, register: u16) -> u8 {
        let mut state = self.state.borrow_mut();
        state.reads.push(register);
        state.registers[usize::from(register % 16)]
    }

    fn peek(&self, register: u16) -> u8 {
        self.state.borrow().registers[usize::from(register % 16)]
    }

    fn write(&mut self, register: u16, value: u8) {
        self.state.borrow_mut().registers[usize::from(register % 16)] = value;
    }

    fn tick(&mut self, cycles: u32) {
        self.state.borrow_mut().cycles += u64::from(cycles);
    }

    fn irq(&self) -> bool {
        self.state.borrow().irq
    }

    fn reset(&mut self) {
        self.state.borrow_mut().resets += 1;
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
