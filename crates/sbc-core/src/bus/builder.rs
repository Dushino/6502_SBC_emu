//! Building the bus: items of the address space and their validation.

use crate::address::AddressRange;

use super::device::Device;
use super::error::{ItemId, MapError, MapErrorKind};
use super::{Banks, Bus, Region, RegionKind};

/// Name of the banked window of `MBANK` in messages.
const WINDOW_NAME: &str = "MBANK window";

/// What an item of the address space is.
enum ItemKind {
    Ram,
    Rom(Vec<u8>),
    BankSwitch { mask: u8, window: AddressRange },
    BankMirror { bank: u8 },
    Device(Box<dyn Device>),
}

/// One item of the address space, as added to the builder.
struct Item {
    range: AddressRange,
    kind: ItemKind,
}

impl Item {
    /// Name of the item in messages.
    fn name(&self) -> String {
        match &self.kind {
            ItemKind::Ram => "RAM".to_string(),
            ItemKind::Rom(_) => "ROM".to_string(),
            ItemKind::BankSwitch { .. } => "MBANK".to_string(),
            ItemKind::BankMirror { bank } => format!("RAM BANK {bank}"),
            ItemKind::Device(device) => device.name().to_string(),
        }
    }
}

/// How an area may share addresses with other areas.
#[derive(Clone, Copy, PartialEq, Eq)]
enum AreaKind {
    /// Plain RAM: the `MBANK` window may lie over it.
    Ram,
    /// The `MBANK` window: may lie over plain RAM.
    Window,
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
        matches!(
            (self.kind, other.kind),
            (AreaKind::Ram, AreaKind::Window) | (AreaKind::Window, AreaKind::Ram)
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
        self.items.push(Item { range, kind });
        ItemId(self.items.len() - 1)
    }

    /// Adds RAM; its content is all `$00`.
    pub fn add_ram(&mut self, range: AddressRange) -> ItemId {
        self.add(range, ItemKind::Ram)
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

    /// Checks the layout and builds the bus in its power-on state.
    pub fn build(self) -> Result<Bus, MapError> {
        self.validate()?;
        Ok(self.assemble())
    }

    /// Checks every item; returns the first error in the order of adding.
    fn validate(&self) -> Result<(), MapError> {
        let mut areas: Vec<Area> = Vec::new();
        let mut bank_switch: Option<(ItemId, u8, AddressRange)> = None;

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
                ItemKind::Device(device) => check_device_range(item.range, device.as_ref())
                    .map_err(|kind| MapError { item: id, kind })?,
                ItemKind::BankSwitch { mask, window } => {
                    if mask & mask.wrapping_add(1) != 0 {
                        return Err(error(MapErrorKind::InvalidBankMask(*mask)));
                    }
                    if let Some((other, _, _)) = bank_switch {
                        return Err(error(MapErrorKind::SecondBankSwitch { other }));
                    }
                    bank_switch = Some((id, *mask, *window));
                }
                ItemKind::Ram | ItemKind::BankMirror { .. } => {}
            }

            let mut new_areas = vec![Area {
                item: id,
                range: item.range,
                kind: if matches!(item.kind, ItemKind::Ram) {
                    AreaKind::Ram
                } else {
                    AreaKind::Exclusive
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
            let kind = match item.kind {
                ItemKind::Ram => RegionKind::Ram(vec![0; item.range.size() as usize]),
                ItemKind::Rom(content) => RegionKind::Rom(content),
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
            };
            place(&mut regions, item.range, kind);
        }
        // The window is placed last: it lies over RAM where they overlap.
        if let Some(banks) = &banks {
            place(&mut regions, banks.window, RegionKind::BankWindow);
        }

        Bus {
            map,
            regions,
            devices,
            device_places,
            banks,
            events: Vec::new(),
        }
    }
}

/// Checks that a device fits its range: power-of-two size, aligned start,
/// range size a multiple of the device size.
fn check_device_range(range: AddressRange, device: &dyn Device) -> Result<(), MapErrorKind> {
    let register_count = device.register_count();
    if !register_count.is_power_of_two() {
        return Err(MapErrorKind::DeviceSize { register_count });
    }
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
