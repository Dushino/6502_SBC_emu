//! Building the bus: items of the address space and their validation.

use crate::address::AddressRange;
use crate::devices::vga::{AREA_SIZE, Vga, VgaArea};

use super::device::Device;
use super::error::{ItemId, MapError, MapErrorKind};
use super::{Banks, Bus, Region, RegionKind, VgaPort};

/// Name of the banked window of `MBANK` in messages.
const WINDOW_NAME: &str = "MBANK window";

/// What an item of the address space is.
enum ItemKind {
    Ram,
    /// RAM of `size` bytes repeating over the range.
    RepeatedRam {
        size: u16,
    },
    Rom(Vec<u8>),
    /// ROM content (a power of two in size) repeating over the range.
    RepeatedRom(Vec<u8>),
    BankSwitch {
        mask: u8,
        window: AddressRange,
    },
    BankMirror {
        bank: u8,
    },
    Device(Box<dyn Device>),
    Vga {
        area: VgaArea,
        content: Option<Box<[u8; AREA_SIZE]>>,
    },
    /// The range repeats the addresses of `target`.
    Mirror {
        target: AddressRange,
    },
}

/// One item of the address space, as added to the builder.
struct Item {
    range: AddressRange,
    kind: ItemKind,
    /// Its name in messages, if not that of its kind.
    name: Option<String>,
}

impl Item {
    /// Name of the item in messages.
    fn name(&self) -> String {
        if let Some(name) = &self.name {
            return name.clone();
        }
        match &self.kind {
            ItemKind::Ram | ItemKind::RepeatedRam { .. } => "RAM".to_string(),
            ItemKind::Rom(_) | ItemKind::RepeatedRom(_) => "ROM".to_string(),
            ItemKind::BankSwitch { .. } => "MBANK".to_string(),
            ItemKind::BankMirror { bank } => format!("RAM BANK {bank}"),
            ItemKind::Device(device) => device.name().to_string(),
            ItemKind::Vga { area, .. } => area.name().to_string(),
            ItemKind::Mirror { .. } => "MIRROR".to_string(),
        }
    }
}

/// How an area may share addresses with other areas.
#[derive(Clone, Copy, PartialEq, Eq)]
enum AreaKind {
    /// Plain RAM: the `MBANK` window and VGA areas may lie over it.
    Ram,
    /// The `MBANK` window: may lie over plain RAM; VGA areas may lie over it.
    Window,
    /// ROM or `RAM BANK`: VGA areas may lie over it.
    Memory,
    /// A VGA area: may lie over any memory.
    Listener,
    /// Anything else: must not share addresses.
    Exclusive,
}

/// An area of addresses occupied by an item (an `MBANK` occupies two:
/// its register and its window).
struct Area {
    item: ItemId,
    range: AddressRange,
    kind: AreaKind,
    name: String,
}

impl Area {
    /// Whether the two areas may share addresses.
    fn may_overlap(&self, other: &Area) -> bool {
        use AreaKind::{Listener, Memory, Ram, Window};
        matches!(
            (self.kind, other.kind),
            (Ram, Window)
                | (Window, Ram)
                | (Listener, Ram | Window | Memory)
                | (Ram | Window | Memory, Listener)
        )
    }
}

/// Collects the items of the address space and builds the [`Bus`].
///
/// Adding never fails; [`BusBuilder::build`] checks the whole layout and
/// reports the first problem, in the order the items were added.
#[derive(Default)]
pub struct BusBuilder {
    items: Vec<Item>,
}

impl BusBuilder {
    /// An empty address space: every address is unmapped.
    pub fn new() -> Self {
        Self::default()
    }

    fn add(&mut self, range: AddressRange, kind: ItemKind) -> ItemId {
        self.items.push(Item {
            range,
            kind,
            name: None,
        });
        ItemId(self.items.len() - 1)
    }

    /// Gives `item` a name for messages, e.g. `RAM of 6530 K002`.
    pub fn set_name(&mut self, item: ItemId, name: &str) {
        if let Some(item) = self.items.get_mut(item.0) {
            item.name = Some(name.to_string());
        }
    }

    /// Adds RAM; its content is all `$00`.
    pub fn add_ram(&mut self, range: AddressRange) -> ItemId {
        self.add(range, ItemKind::Ram)
    }

    /// Adds ROM whose content (a power of two in size) repeats over the
    /// range, as the ROM of a chip with incomplete address decoding.
    pub fn add_repeated_rom(&mut self, range: AddressRange, content: Vec<u8>) -> ItemId {
        self.add(range, ItemKind::RepeatedRom(content))
    }

    /// Adds RAM of `size` bytes (a power of two) that repeats over the
    /// range, as the RAM of a chip with incomplete address decoding; its
    /// content is all `$00`.
    pub fn add_repeated_ram(&mut self, range: AddressRange, size: u16) -> ItemId {
        self.add(range, ItemKind::RepeatedRam { size })
    }

    /// Adds a mirror: an access to `range` reaches the address of `target`
    /// at the same distance from its start (repeating if `range` is the
    /// larger), as with address lines that are not decoded.
    pub fn add_mirror(&mut self, range: AddressRange, target: AddressRange) -> ItemId {
        self.add(range, ItemKind::Mirror { target })
    }

    /// Adds ROM with the given content, which must fill the range exactly.
    pub fn add_rom(&mut self, range: AddressRange, content: Vec<u8>) -> ItemId {
        self.add(range, ItemKind::Rom(content))
    }

    /// Adds the bank switch (`MBANK`): a write-only register mirrored over
    /// `register`, selecting which bank of RAM appears in `window`. There
    /// are `mask + 1` banks; `mask` must be of the form 2^n - 1.
    pub fn add_bank_switch(
        &mut self,
        register: AddressRange,
        mask: u8,
        window: AddressRange,
    ) -> ItemId {
        self.add(register, ItemKind::BankSwitch { mask, window })
    }

    /// Adds an area that always shows bank `bank` of the `MBANK` window
    /// (`RAM BANK <n>` in the configuration).
    pub fn add_bank_mirror(&mut self, range: AddressRange, bank: u8) -> ItemId {
        self.add(range, ItemKind::BankMirror { bank })
    }

    /// Adds a peripheral chip; its registers repeat over the whole range.
    pub fn add_device(&mut self, range: AddressRange, device: Box<dyn Device>) -> ItemId {
        self.add(range, ItemKind::Device(device))
    }

    /// Adds an area of the VGA adapter. It listens to writes: a write goes
    /// to the VGA video RAM and to the memory under the area, if any. It
    /// may lie over RAM, ROM, `RAM BANK`, the `MBANK` window or unmapped
    /// addresses. Like a device, it repeats over its range, which must be
    /// aligned to `$800` and a multiple of it. Each area may be added once.
    ///
    /// `content` is the power-on content of the area's video RAM (e.g. a
    /// font file); `None` keeps the default of [`VgaArea::power_on_value`].
    pub fn add_vga_area(
        &mut self,
        range: AddressRange,
        area: VgaArea,
        content: Option<Box<[u8; AREA_SIZE]>>,
    ) -> ItemId {
        self.add(range, ItemKind::Vga { area, content })
    }

    /// Checks the layout and builds the bus in its power-on state.
    pub fn build(self) -> Result<Bus, MapError> {
        self.validate()?;
        Ok(self.assemble())
    }

    /// Checks every item; returns the first error in the order of adding.
    fn validate(&self) -> Result<(), MapError> {
        let mut areas: Vec<Area> = Vec::new();
        let mut bank_switch: Option<(ItemId, u8, AddressRange)> = None;
        let mut vga_areas: Vec<(VgaArea, ItemId)> = Vec::new();

        for (index, item) in self.items.iter().enumerate() {
            let id = ItemId(index);
            let error = |kind| MapError { item: id, kind };

            match &item.kind {
                ItemKind::Rom(content) => {
                    if content.len() != item.range.size() as usize {
                        return Err(error(MapErrorKind::RomSize {
                            range_size: item.range.size(),
                            data_size: content.len(),
                        }));
                    }
                }
                ItemKind::Device(device) => {
                    let register_count = device.register_count();
                    if !register_count.is_power_of_two() {
                        return Err(error(MapErrorKind::DeviceSize { register_count }));
                    }
                    check_repeated_range(item.range, register_count).map_err(error)?;
                }
                ItemKind::Vga { area, .. } => {
                    check_repeated_range(item.range, AREA_SIZE as u16).map_err(error)?;
                    if let Some(&(_, other)) = vga_areas.iter().find(|(seen, _)| seen == area) {
                        return Err(error(MapErrorKind::SecondVgaArea { area: *area, other }));
                    }
                    vga_areas.push((*area, id));
                }
                ItemKind::BankSwitch { mask, window } => {
                    if mask & mask.wrapping_add(1) != 0 {
                        return Err(error(MapErrorKind::InvalidBankMask(*mask)));
                    }
                    if let Some((other, _, _)) = bank_switch {
                        return Err(error(MapErrorKind::SecondBankSwitch { other }));
                    }
                    bank_switch = Some((id, *mask, *window));
                }
                ItemKind::RepeatedRam { size } => {
                    check_repeated_range(item.range, *size).map_err(error)?;
                }
                ItemKind::RepeatedRom(content) => {
                    let size = u16::try_from(content.len()).unwrap_or(0);
                    if !size.is_power_of_two() {
                        return Err(error(MapErrorKind::DeviceSize {
                            register_count: size,
                        }));
                    }
                    check_repeated_range(item.range, size).map_err(error)?;
                }
                ItemKind::Mirror { target } => {
                    if target.overlaps(item.range) {
                        return Err(error(MapErrorKind::MirrorOfItself));
                    }
                }
                ItemKind::Ram | ItemKind::BankMirror { .. } => {}
            }

            let mut new_areas = vec![Area {
                item: id,
                range: item.range,
                kind: match item.kind {
                    ItemKind::Ram => AreaKind::Ram,
                    ItemKind::Rom(_)
                    | ItemKind::RepeatedRom(_)
                    | ItemKind::BankMirror { .. }
                    | ItemKind::RepeatedRam { .. } => AreaKind::Memory,
                    ItemKind::Vga { .. } => AreaKind::Listener,
                    ItemKind::BankSwitch { .. } | ItemKind::Device(_) | ItemKind::Mirror { .. } => {
                        AreaKind::Exclusive
                    }
                },
                name: item.name(),
            }];
            if let ItemKind::BankSwitch { window, .. } = item.kind {
                new_areas.push(Area {
                    item: id,
                    range: window,
                    kind: AreaKind::Window,
                    name: WINDOW_NAME.to_string(),
                });
            }
            for area in new_areas {
                if let Some(other) = areas
                    .iter()
                    .find(|other| other.range.overlaps(area.range) && !area.may_overlap(other))
                {
                    return Err(error(MapErrorKind::Overlap {
                        other: other.item,
                        other_name: other.name.clone(),
                        other_range: other.range,
                    }));
                }
                areas.push(area);
            }
        }

        // A mirror repeats items, not other mirrors.
        for (index, item) in self.items.iter().enumerate() {
            let ItemKind::Mirror { target } = item.kind else {
                continue;
            };
            if let Some((other, other_item)) =
                self.items.iter().enumerate().find(|(other, other_item)| {
                    *other != index
                        && matches!(other_item.kind, ItemKind::Mirror { .. })
                        && other_item.range.overlaps(target)
                })
            {
                return Err(MapError {
                    item: ItemId(index),
                    kind: MapErrorKind::MirrorOfMirror {
                        other: ItemId(other),
                        other_range: other_item.range,
                    },
                });
            }
        }

        for (index, item) in self.items.iter().enumerate() {
            let ItemKind::BankMirror { bank } = item.kind else {
                continue;
            };
            let error = |kind| MapError {
                item: ItemId(index),
                kind,
            };
            let Some((_, mask, window)) = bank_switch else {
                return Err(error(MapErrorKind::BankMirrorWithoutBankSwitch));
            };
            if bank > mask {
                return Err(error(MapErrorKind::BankOutOfRange {
                    bank,
                    bank_count: usize::from(mask) + 1,
                }));
            }
            if item.range.size() != window.size() {
                return Err(error(MapErrorKind::BankMirrorSize {
                    range_size: item.range.size(),
                    window_size: window.size(),
                }));
            }
        }
        Ok(())
    }

    /// Builds the bus from a validated layout.
    fn assemble(self) -> Bus {
        let mut map = vec![0u16; 0x10000].into_boxed_slice();
        let mut regions = vec![Region {
            start: 0,
            kind: RegionKind::Unmapped,
        }];
        let mut devices: Vec<Box<dyn Device>> = Vec::new();
        let mut device_places = Vec::new();
        let mut banks = None;
        let mut vga: Option<VgaPort> = None;
        let mut alias: Option<Box<[u16]>> = None;
        let mut mirrors = Vec::new();
        let identity = || (0..=u16::MAX).collect::<Vec<u16>>().into_boxed_slice();

        let mut place = |regions: &mut Vec<Region>, range: AddressRange, kind| {
            let index = u16::try_from(regions.len()).expect("fewer than 65536 regions");
            regions.push(Region {
                start: range.start(),
                kind,
            });
            for address in range.addresses() {
                map[usize::from(address)] = index;
            }
        };

        for (index, item) in self.items.into_iter().enumerate() {
            if let ItemKind::Vga { area, content } = item.kind {
                // A listener: the region under it stays as it is.
                let port = vga.get_or_insert_with(|| VgaPort {
                    areas: vec![None; 0x10000].into_boxed_slice(),
                    vga: Vga::new(),
                });
                for address in item.range.addresses() {
                    port.areas[usize::from(address)] = Some(area);
                }
                if let Some(content) = content {
                    port.vga.set_area(area, &content);
                }
                continue;
            }
            if let ItemKind::Mirror { target } = item.kind {
                // Placed when everything else is there.
                mirrors.push((item.range, target));
                continue;
            }
            let kind = match item.kind {
                ItemKind::Ram => RegionKind::Ram(vec![0; item.range.size() as usize]),
                ItemKind::RepeatedRam { size } => {
                    let table = alias.get_or_insert_with(identity);
                    let start = item.range.start();
                    for address in item.range.addresses() {
                        table[usize::from(address)] = start + (address - start) % size;
                    }
                    RegionKind::Ram(vec![0; usize::from(size)])
                }
                ItemKind::Rom(content) => RegionKind::Rom(content),
                ItemKind::RepeatedRom(content) => {
                    let times = item.range.size() as usize / content.len();
                    RegionKind::Rom(content.repeat(times))
                }
                ItemKind::BankSwitch { mask, window } => {
                    banks = Some(Banks::new(mask, window));
                    RegionKind::BankRegister
                }
                ItemKind::BankMirror { bank } => RegionKind::BankMirror(bank),
                ItemKind::Device(device) => {
                    let register_mask = device.register_count() - 1;
                    devices.push(device);
                    device_places.push((ItemId(index), item.range));
                    RegionKind::Device {
                        index: devices.len() - 1,
                        register_mask,
                    }
                }
                ItemKind::Vga { .. } | ItemKind::Mirror { .. } => unreachable!("handled above"),
            };
            place(&mut regions, item.range, kind);
        }
        // The window is placed last: it lies over RAM where they overlap.
        if let Some(banks) = &banks {
            place(&mut regions, banks.window, RegionKind::BankWindow);
        }
        // A mirrored address leads where its target address leads.
        for (range, target) in mirrors {
            let table = alias.get_or_insert_with(identity);
            for address in range.addresses() {
                let offset = u32::from(address - range.start()) % target.size();
                let real = usize::from(target.start()) + offset as usize;
                map[usize::from(address)] = map[real];
                table[usize::from(address)] = table[real];
                if let Some(port) = &mut vga {
                    port.areas[usize::from(address)] = port.areas[real];
                }
            }
        }

        Bus {
            map,
            alias,
            regions,
            device_writes: vec![0; devices.len()],
            devices,
            device_places,
            banks,
            vga,
            events: Vec::new(),
            access_log: None,
        }
    }
}

/// Checks that something of `register_count` bytes (a power of two) can
/// repeat over `range`: aligned start, range size a multiple of its size.
fn check_repeated_range(range: AddressRange, register_count: u16) -> Result<(), MapErrorKind> {
    if !range.start().is_multiple_of(register_count) {
        return Err(MapErrorKind::Misaligned {
            start: range.start(),
            register_count,
        });
    }
    if !range.size().is_multiple_of(u32::from(register_count)) {
        return Err(MapErrorKind::SizeNotMultiple {
            range_size: range.size(),
            register_count,
        });
    }
    Ok(())
}
