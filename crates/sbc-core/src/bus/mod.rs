//! The bus: the 16-bit address space of the machine.
//!
//! The bus decides what the CPU reaches at every address: RAM, ROM, the
//! bank switch (`MBANK`) with its banked window, areas that always show one
//! bank (`RAM BANK <n>`), peripheral chips, or nothing (unmapped). The VGA
//! areas lie over the rest and only listen to writes. The bus is built by
//! [`BusBuilder`], which checks the layout (specification, sections 4.3, 6
//! and 7.9).
//!
//! Every address points through a table of 65536 entries to a region, so an
//! access costs one table look-up regardless of the layout. A second table
//! names the VGA area listening at every address. With incomplete address
//! decoding (`MIRROR`, or RAM smaller than its range) a third table gives
//! the address the access reaches.

mod builder;
mod device;
mod error;
mod event;
mod load;

#[cfg(test)]
mod tests;

pub use builder::BusBuilder;
pub use device::{Device, DeviceWarning, DeviceWarningKind};
pub use error::{ItemId, MapError, MapErrorKind};
pub use event::{Access, AccessKind, BusEvent, BusEventKind};
pub use load::LoadError;

use crate::address::AddressRange;
use crate::devices::{Vga, VgaArea};

/// Value read from an unmapped address.
pub const UNMAPPED_VALUE: u8 = 0xFF;

/// What a region of the address space is.
enum RegionKind {
    /// Nothing connected.
    Unmapped,
    /// RAM with its own memory.
    Ram(Vec<u8>),
    /// ROM content.
    Rom(Vec<u8>),
    /// The write-only bank select register of `MBANK`.
    BankRegister,
    /// The window showing the selected bank.
    BankWindow,
    /// An area always showing the given bank.
    BankMirror(u8),
    /// A peripheral chip; `register_mask` selects the register from the
    /// low address bits.
    Device { index: usize, register_mask: u16 },
}

/// A contiguous part of the address space with one meaning.
struct Region {
    /// First address of the region; offsets are counted from it.
    start: u16,
    kind: RegionKind,
}

/// State and memory of the bank switch (`MBANK`).
struct Banks {
    /// Bank number mask; there are `mask + 1` banks.
    mask: u8,
    /// The bank currently shown in the window.
    selected: u8,
    /// Where the selected bank appears.
    window: AddressRange,
    /// All banks one after another, each `window.size()` bytes.
    memory: Vec<u8>,
}

impl Banks {
    fn new(mask: u8, window: AddressRange) -> Self {
        Self {
            mask,
            selected: 0,
            window,
            memory: vec![0; (usize::from(mask) + 1) * window.size() as usize],
        }
    }

    /// Number of banks.
    fn count(&self) -> usize {
        usize::from(self.mask) + 1
    }

    /// Index into `memory` of byte `offset` of bank `bank`.
    fn index(&self, bank: u8, offset: usize) -> usize {
        usize::from(bank) * self.window.size() as usize + offset
    }
}

/// The VGA adapter with the addresses it listens to.
struct VgaPort {
    /// For every address the VGA area listening there, if any.
    areas: Box<[Option<VgaArea>]>,
    vga: Vga,
}

/// A device on the bus with the place it occupies.
pub struct DeviceEntry<'a> {
    /// The item that added the device.
    pub item: ItemId,
    /// The addresses of the device.
    pub range: AddressRange,
    /// The device.
    pub device: &'a dyn Device,
}

/// The address space of the machine. Created by [`BusBuilder::build`] in
/// the power-on state: RAM and all banks hold `$00`, bank 0 is selected.
pub struct Bus {
    /// Region index for every address; region 0 is "unmapped".
    map: Box<[u16]>,
    /// For every address the address the access reaches (another one in a
    /// `MIRROR` or in RAM smaller than its range); `None`: each its own.
    alias: Option<Box<[u16]>>,
    regions: Vec<Region>,
    devices: Vec<Box<dyn Device>>,
    /// Item and range of every device, in the order of `devices`.
    device_places: Vec<(ItemId, AddressRange)>,
    /// How many times the CPU wrote to every device (in the order of
    /// `devices`), e.g. for a keypad to follow its rows only after a write.
    device_writes: Vec<u64>,
    banks: Option<Banks>,
    /// The VGA adapter, if the layout has at least one VGA area.
    vga: Option<VgaPort>,
    events: Vec<BusEvent>,
    /// Data accesses of the CPU, while the debugger needs them.
    access_log: Option<Vec<Access>>,
}

impl Bus {
    /// The address an access to `address` reaches: itself, unless it is
    /// mirrored.
    pub fn decode(&self, address: u16) -> u16 {
        match &self.alias {
            Some(alias) => alias[usize::from(address)],
            None => address,
        }
    }

    /// Region at `address` and the offset of the address it reaches within
    /// it.
    fn locate(&self, address: u16) -> (usize, usize) {
        let index = usize::from(self.map[usize::from(address)]);
        (
            index,
            usize::from(self.decode(address) - self.regions[index].start),
        )
    }

    fn banks(&self) -> &Banks {
        self.banks
            .as_ref()
            .expect("bank regions exist only with MBANK")
    }

    fn banks_mut(&mut self) -> &mut Banks {
        self.banks
            .as_mut()
            .expect("bank regions exist only with MBANK")
    }

    fn event(&mut self, kind: BusEventKind, address: u16, value: u8) {
        self.events.push(BusEvent {
            kind,
            address,
            value,
        });
    }

    /// Reads a byte as the CPU does: device reads may have side effects;
    /// reading an unmapped address returns `$FF` and records an event. The
    /// read is a data access (see [`Bus::fetch`]).
    pub fn read(&mut self, address: u16) -> u8 {
        let value = self.fetch(address);
        self.log(AccessKind::Read, address, value);
        value
    }

    /// Reads a byte of the instruction stream (an opcode or operand): like
    /// [`Bus::read`], but not recorded in the access log, so watchpoints see
    /// data accesses only.
    pub fn fetch(&mut self, address: u16) -> u8 {
        let (index, offset) = self.locate(address);
        match &self.regions[index].kind {
            RegionKind::Ram(memory) => memory[offset],
            RegionKind::Rom(content) => content[offset],
            RegionKind::BankWindow => {
                let banks = self.banks();
                banks.memory[banks.index(banks.selected, offset)]
            }
            RegionKind::BankMirror(bank) => {
                let banks = self.banks();
                banks.memory[banks.index(*bank, offset)]
            }
            &RegionKind::Device {
                index,
                register_mask,
            } if self.devices[index].readable(self.decode(address) & register_mask) => {
                let register = self.decode(address) & register_mask;
                self.devices[index].read(register)
            }
            RegionKind::Unmapped | RegionKind::BankRegister | RegionKind::Device { .. } => {
                self.event(BusEventKind::UnmappedRead, address, UNMAPPED_VALUE);
                UNMAPPED_VALUE
            }
        }
    }

    /// Passes a write to the VGA adapter; returns whether a VGA area
    /// listens at `address`.
    fn vga_listen(&mut self, address: u16, value: u8) -> bool {
        let Some(port) = &mut self.vga else {
            return false;
        };
        let Some(area) = port.areas[usize::from(address)] else {
            return false;
        };
        port.vga.write(area, usize::from(address), value);
        true
    }

    /// Writes a byte as the CPU does. A write into a VGA area goes to the
    /// VGA video RAM and to what lies under the area. Writes to ROM and to
    /// unmapped addresses have no effect there and record an event, unless
    /// a VGA area listens to them.
    pub fn write(&mut self, address: u16, value: u8) {
        self.log(AccessKind::Write, address, value);
        let heard = self.vga_listen(self.decode(address), value);
        let register = self.decode(address);
        let (index, offset) = self.locate(address);
        match &mut self.regions[index].kind {
            RegionKind::Ram(memory) => memory[offset] = value,
            RegionKind::Rom(_) => {
                if !heard {
                    self.event(BusEventKind::RomWrite, address, value);
                }
            }
            RegionKind::BankRegister => {
                let banks = self.banks_mut();
                banks.selected = value & banks.mask;
            }
            RegionKind::BankWindow => {
                let banks = self.banks_mut();
                let at = banks.index(banks.selected, offset);
                banks.memory[at] = value;
            }
            &mut RegionKind::BankMirror(bank) => {
                let banks = self.banks_mut();
                let at = banks.index(bank, offset);
                banks.memory[at] = value;
            }
            &mut RegionKind::Device {
                index,
                register_mask,
            } => {
                self.device_writes[index] += 1;
                self.devices[index].write(register & register_mask, value);
            }
            RegionKind::Unmapped => {
                if !heard {
                    self.event(BusEventKind::UnmappedWrite, address, value);
                }
            }
        }
    }

    /// Reads a byte without any side effect and without recording events,
    /// for the debugger. The banked window shows the selected bank.
    pub fn peek(&self, address: u16) -> u8 {
        let (index, offset) = self.locate(address);
        match &self.regions[index].kind {
            RegionKind::Ram(memory) => memory[offset],
            RegionKind::Rom(content) => content[offset],
            RegionKind::BankWindow => {
                let banks = self.banks();
                banks.memory[banks.index(banks.selected, offset)]
            }
            RegionKind::BankMirror(bank) => {
                let banks = self.banks();
                banks.memory[banks.index(*bank, offset)]
            }
            &RegionKind::Device {
                index,
                register_mask,
            } if self.devices[index].readable(self.decode(address) & register_mask) => {
                self.devices[index].peek(self.decode(address) & register_mask)
            }
            RegionKind::Unmapped | RegionKind::BankRegister | RegionKind::Device { .. } => {
                UNMAPPED_VALUE
            }
        }
    }

    /// Like [`Bus::peek`], but the banked window shows bank `bank` instead
    /// of the selected one. `None` if there is no `MBANK` or no such bank.
    pub fn peek_in_bank(&self, address: u16, bank: u8) -> Option<u8> {
        let banks = self.banks.as_ref()?;
        if usize::from(bank) >= banks.count() {
            return None;
        }
        let address = self.decode(address);
        if banks.window.contains(address) {
            let offset = usize::from(address - banks.window.start());
            Some(banks.memory[banks.index(bank, offset)])
        } else {
            Some(self.peek(address))
        }
    }

    /// The bank currently selected by `MBANK`; `None` without `MBANK`.
    pub fn selected_bank(&self) -> Option<u8> {
        self.banks.as_ref().map(|banks| banks.selected)
    }

    /// The banked window of `MBANK`; `None` without `MBANK`.
    pub fn bank_window(&self) -> Option<AddressRange> {
        self.banks.as_ref().map(|banks| banks.window)
    }

    /// Number of banks of `MBANK`; 0 without `MBANK`.
    pub fn bank_count(&self) -> usize {
        self.banks.as_ref().map_or(0, Banks::count)
    }

    /// The VGA adapter; `None` if the layout has no VGA area.
    pub fn vga(&self) -> Option<&Vga> {
        self.vga.as_ref().map(|port| &port.vga)
    }

    /// The VGA area listening at `address`, if any.
    pub fn vga_area_at(&self, address: u16) -> Option<VgaArea> {
        self.vga
            .as_ref()
            .and_then(|port| port.areas[usize::from(address)])
    }

    /// Advances all devices by the given number of CPU cycles.
    pub fn tick(&mut self, cycles: u32) {
        for device in &mut self.devices {
            device.tick(cycles);
        }
    }

    /// Advances all devices but those added as `items`.
    pub fn tick_others(&mut self, items: &[ItemId], cycles: u32) {
        for (device, (item, _)) in self.devices.iter_mut().zip(&self.device_places) {
            if !items.contains(item) {
                device.tick(cycles);
            }
        }
    }

    /// Advances the device added as `item`.
    pub fn tick_device(&mut self, item: ItemId, cycles: u32) {
        if let Some(device) = self.device_mut(item) {
            device.tick(cycles);
        }
    }

    /// The device added as `item`.
    pub fn device(&self, item: ItemId) -> Option<&dyn Device> {
        self.devices()
            .find(|entry| entry.item == item)
            .map(|entry| entry.device)
    }

    /// Whether at least one device requests an interrupt. The IRQ outputs
    /// behave as if connected through an AND gate to the active-low IRQ
    /// input of the CPU.
    pub fn irq(&self) -> bool {
        self.devices.iter().any(|device| device.irq())
    }

    /// Whether a device pulls the NMI input of the CPU low.
    pub fn nmi(&self) -> bool {
        self.devices.iter().any(|device| device.nmi())
    }

    /// Hardware reset: resets all devices and selects bank 0. Memory and
    /// video RAM keep their content.
    pub fn reset(&mut self) {
        if let Some(banks) = &mut self.banks {
            banks.selected = 0;
        }
        for device in &mut self.devices {
            device.reset();
        }
    }

    /// Records a data access if the access log is on.
    fn log(&mut self, kind: AccessKind, address: u16, value: u8) {
        if let Some(log) = &mut self.access_log {
            log.push(Access {
                kind,
                address,
                value,
                bank: self.banks.as_ref().map(|banks| banks.selected),
            });
        }
    }

    /// Turns the log of the CPU's data accesses on or off (off at power-on;
    /// the debugger turns it on while it has watchpoints). Turning it off
    /// discards the log.
    pub fn set_access_log(&mut self, on: bool) {
        match (on, &self.access_log) {
            (true, None) => self.access_log = Some(Vec::new()),
            (false, Some(_)) => self.access_log = None,
            _ => {}
        }
    }

    /// The data accesses logged since the last [`Bus::clear_accesses`];
    /// empty while the log is off.
    pub fn accesses(&self) -> &[Access] {
        self.access_log.as_deref().unwrap_or_default()
    }

    /// Empties the access log.
    pub fn clear_accesses(&mut self) {
        if let Some(log) = &mut self.access_log {
            log.clear();
        }
    }

    /// Returns and clears the events recorded since the last call.
    pub fn take_events(&mut self) -> Vec<BusEvent> {
        std::mem::take(&mut self.events)
    }

    /// Returns and clears the warnings of all devices, with the item of the
    /// device that reported each.
    pub fn take_device_warnings(&mut self) -> Vec<(ItemId, DeviceWarning)> {
        let mut warnings = Vec::new();
        for (device, &(item, _)) in self.devices.iter_mut().zip(&self.device_places) {
            for warning in device.take_warnings() {
                warnings.push((item, warning));
            }
        }
        warnings
    }

    /// All devices with their places, in the order they were added.
    pub fn devices(&self) -> impl Iterator<Item = DeviceEntry<'_>> {
        self.device_places
            .iter()
            .zip(&self.devices)
            .map(|(&(item, range), device)| DeviceEntry {
                item,
                range,
                device: device.as_ref(),
            })
    }

    /// How many times the CPU wrote to the registers of the device added as
    /// `item` since power-on (0 for no such device).
    pub fn device_writes(&self, item: ItemId) -> u64 {
        self.device_places
            .iter()
            .position(|&(device_item, _)| device_item == item)
            .map_or(0, |index| self.device_writes[index])
    }

    /// The device added as `item`, for changes from outside (e.g. a click
    /// on an input pin in its window).
    pub fn device_mut(&mut self, item: ItemId) -> Option<&mut dyn Device> {
        let index = self
            .device_places
            .iter()
            .position(|&(device_item, _)| device_item == item)?;
        Some(self.devices[index].as_mut())
    }
}
