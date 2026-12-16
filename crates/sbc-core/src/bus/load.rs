//! Loading programs into memory (specification, section 10).

use std::fmt;

use crate::address::AddressRange;
use crate::formats::Segment;

use super::{Bus, RegionKind};

/// Why a program could not be loaded. Nothing is loaded in that case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadError {
    /// The machine has `MBANK`, but no bank was given.
    BankRequired,
    /// A bank was given, but the machine has no `MBANK`.
    NoBankSwitch,
    /// The bank does not exist.
    BankOutOfRange {
        /// The bank given.
        bank: u8,
        /// Number of banks.
        bank_count: usize,
    },
    /// A segment touches an address that is not RAM.
    NotRam {
        /// The segment.
        segment: AddressRange,
        /// The first address that is not RAM.
        address: u16,
        /// What is there, e.g. `"ROM"` or `"6522 VIA"`.
        what: String,
    },
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::BankRequired => write!(
                f,
                "the machine has MBANK: the RAM bank to load into must be given"
            ),
            LoadError::NoBankSwitch => {
                write!(f, "a RAM bank was given, but the machine has no MBANK")
            }
            LoadError::BankOutOfRange { bank, bank_count } => write!(
                f,
                "bank {bank} does not exist; MBANK has {bank_count} banks (0-{})",
                bank_count - 1
            ),
            LoadError::NotRam {
                segment,
                address,
                what,
            } => write!(
                f,
                "segment {segment}: address ${address:04X} is {what}, not RAM"
            ),
        }
    }
}

impl std::error::Error for LoadError {}

impl Bus {
    /// Whether `address` is RAM (also banked or a `RAM BANK` area, also
    /// under a VGA area): the memory that [`Bus::load`] and the debugger's
    /// memory editing may change.
    pub fn is_ram(&self, address: u16) -> bool {
        self.non_ram(address).is_none()
    }

    /// What lies at `address`, if it is not writable memory.
    fn non_ram(&self, address: u16) -> Option<String> {
        let (index, _) = self.locate(address);
        match &self.regions[index].kind {
            RegionKind::Ram(_) | RegionKind::BankWindow | RegionKind::BankMirror(_) => None,
            RegionKind::Rom(_) => Some("ROM".to_string()),
            RegionKind::BankRegister => Some("the MBANK register".to_string()),
            RegionKind::Device { index, .. } => Some(self.devices[*index].name().to_string()),
            RegionKind::Unmapped => Some("unmapped".to_string()),
        }
    }

    /// Loads program segments into RAM, as if bank `bank` were selected;
    /// the bank select register is not changed. `bank` must be given when
    /// the machine has `MBANK` and must be `None` when it has not. A byte
    /// in a VGA area reaches the VGA video RAM too, as a CPU write would.
    ///
    /// Everything is checked first: if any segment touches ROM, a device or
    /// an unmapped address, nothing is loaded. A VGA area does not change
    /// that: what counts is the memory under it.
    pub fn load(&mut self, segments: &[Segment], bank: Option<u8>) -> Result<(), LoadError> {
        match (&self.banks, bank) {
            (Some(_), None) => return Err(LoadError::BankRequired),
            (None, Some(_)) => return Err(LoadError::NoBankSwitch),
            (Some(banks), Some(bank)) if usize::from(bank) >= banks.count() => {
                return Err(LoadError::BankOutOfRange {
                    bank,
                    bank_count: banks.count(),
                });
            }
            _ => {}
        }

        for segment in segments {
            let range = segment.range();
            for address in range.addresses() {
                if let Some(what) = self.non_ram(address) {
                    return Err(LoadError::NotRam {
                        segment: range,
                        address,
                        what,
                    });
                }
            }
        }

        for segment in segments {
            for (address, &value) in segment.range().addresses().zip(&segment.data) {
                self.store(address, value, bank.unwrap_or(0));
                self.vga_listen(address, value);
            }
        }
        Ok(())
    }

    /// Writes a byte of RAM; the banked window shows bank `bank`.
    fn store(&mut self, address: u16, value: u8, bank: u8) {
        let (index, offset) = self.locate(address);
        match &mut self.regions[index].kind {
            RegionKind::Ram(memory) => memory[offset] = value,
            RegionKind::BankWindow => {
                let banks = self.banks_mut();
                let at = banks.index(bank, offset);
                banks.memory[at] = value;
            }
            &mut RegionKind::BankMirror(mirrored) => {
                let banks = self.banks_mut();
                let at = banks.index(mirrored, offset);
                banks.memory[at] = value;
            }
            _ => unreachable!("checked to be RAM before loading"),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::bus::{Bus, BusBuilder};
    use crate::devices::VgaArea;
    use crate::formats::Segment;
    use crate::test_support::{FakeDevice, range};

    use super::LoadError;

    fn segment(start: u16, data: &[u8]) -> Segment {
        Segment {
            start,
            data: data.to_vec(),
        }
    }

    /// The reference machine with a fake device at `$8000-$80FF`.
    fn g3_bus() -> Bus {
        let (device, _) = FakeDevice::boxed();
        let mut builder = BusBuilder::new();
        builder.add_bank_switch(range(0x8200, 0x82FF), 0x07, range(0x0000, 0x3FFF));
        builder.add_bank_mirror(range(0x4000, 0x7FFF), 0);
        builder.add_device(range(0x8000, 0x80FF), device);
        builder.add_rom(range(0x8400, 0xFFFF), vec![0xEA; 0x7C00]);
        builder.build().unwrap()
    }

    #[test]
    fn segments_go_into_the_given_bank() {
        let mut bus = g3_bus();
        bus.write(0x8200, 0x01); // bank 1 selected
        bus.load(
            &[segment(0x0300, &[1, 2, 3]), segment(0x02E0, &[0x00, 0x03])],
            Some(5),
        )
        .unwrap();
        assert_eq!(bus.selected_bank(), Some(1), "the register is not changed");
        assert_eq!(bus.peek(0x0300), 0x00, "bank 1 is untouched");
        assert_eq!(bus.peek_in_bank(0x0300, 5), Some(1));
        assert_eq!(bus.peek_in_bank(0x0302, 5), Some(3));
        assert_eq!(bus.peek_in_bank(0x02E1, 5), Some(0x03));
    }

    #[test]
    fn mirror_area_always_takes_its_own_bank() {
        let mut bus = g3_bus();
        bus.load(&[segment(0x4100, &[0x42])], Some(3)).unwrap();
        assert_eq!(bus.peek_in_bank(0x0100, 0), Some(0x42), "$4100 is bank 0");
        assert_eq!(bus.peek_in_bank(0x0100, 3), Some(0x00));
    }

    #[test]
    fn nothing_is_loaded_when_a_segment_hits_rom() {
        let mut bus = g3_bus();
        let error = bus
            .load(&[segment(0x0300, &[1]), segment(0x83FF, &[2, 3])], Some(0))
            .unwrap_err();
        assert_eq!(
            error,
            LoadError::NotRam {
                segment: range(0x83FF, 0x8400),
                address: 0x83FF,
                what: "unmapped".to_string()
            }
        );
        assert_eq!(bus.peek(0x0300), 0x00, "the first segment was not loaded");

        let error = bus.load(&[segment(0x8400, &[1])], Some(0)).unwrap_err();
        assert_eq!(
            error.to_string(),
            "segment $8400-$8400: address $8400 is ROM, not RAM"
        );
    }

    #[test]
    fn devices_and_the_bank_register_are_not_ram() {
        let mut bus = g3_bus();
        let error = bus.load(&[segment(0x80F0, &[1])], Some(0)).unwrap_err();
        assert_eq!(
            error.to_string(),
            "segment $80F0-$80F0: address $80F0 is fake chip, not RAM"
        );
        let error = bus.load(&[segment(0x8200, &[1])], Some(0)).unwrap_err();
        assert_eq!(
            error.to_string(),
            "segment $8200-$8200: address $8200 is the MBANK register, not RAM"
        );
    }

    #[test]
    fn bank_must_be_given_exactly_when_there_is_mbank() {
        let mut bus = g3_bus();
        assert_eq!(
            bus.load(&[segment(0x0300, &[1])], None),
            Err(LoadError::BankRequired)
        );
        assert_eq!(
            bus.load(&[segment(0x0300, &[1])], Some(8)),
            Err(LoadError::BankOutOfRange {
                bank: 8,
                bank_count: 8
            })
        );

        let mut builder = BusBuilder::new();
        builder.add_ram(range(0x0000, 0x7FFF));
        let mut plain = builder.build().unwrap();
        assert_eq!(
            plain.load(&[segment(0x0300, &[1])], Some(0)),
            Err(LoadError::NoBankSwitch)
        );
        plain.load(&[segment(0x0300, &[7])], None).unwrap();
        assert_eq!(plain.peek(0x0300), 7);
    }

    /// [`g3_bus`] with VGA text over `RAM BANK 0` and the VGA font over ROM.
    fn g3_vga_bus() -> Bus {
        let (device, _) = FakeDevice::boxed();
        let mut builder = BusBuilder::new();
        builder.add_bank_switch(range(0x8200, 0x82FF), 0x07, range(0x0000, 0x3FFF));
        builder.add_bank_mirror(range(0x4000, 0x7FFF), 0);
        builder.add_device(range(0x8000, 0x80FF), device);
        builder.add_rom(range(0x8400, 0xFFFF), vec![0xEA; 0x7C00]);
        builder.add_vga_area(range(0x6800, 0x6FFF), VgaArea::Text, None);
        builder.add_vga_area(range(0x2000, 0x27FF), VgaArea::Background, None);
        builder.add_vga_area(range(0xF000, 0xF7FF), VgaArea::Font, None);
        builder.build().unwrap()
    }

    #[test]
    fn segment_in_a_vga_area_reaches_video_ram() {
        let mut bus = g3_vga_bus();
        bus.load(&[segment(0x67FF, b"*HI")], Some(4)).unwrap();
        assert_eq!(bus.peek(0x6800), b'H', "RAM BANK 0 under the area");
        assert_eq!(bus.peek(0x6801), b'I');
        let text = bus.vga().unwrap().area(VgaArea::Text);
        assert_eq!(&text[..2], b"HI");
        assert_eq!(text[0x7FF], 0x00, "$67FF is outside the area");
    }

    #[test]
    fn segment_in_a_vga_area_over_the_window_reaches_video_ram_from_any_bank() {
        // As if the CPU wrote it with bank 5 selected: VGA4 hears the
        // address, whatever the bank.
        let mut bus = g3_vga_bus();
        bus.load(&[segment(0x2003, &[0xC0])], Some(5)).unwrap();
        assert_eq!(bus.peek_in_bank(0x2003, 5), Some(0xC0));
        assert_eq!(bus.peek_in_bank(0x2003, 0), Some(0x00));
        assert_eq!(bus.vga().unwrap().area(VgaArea::Background)[3], 0xC0);
    }

    #[test]
    fn segment_in_the_vga_font_over_rom_is_rejected() {
        let mut bus = g3_vga_bus();
        let error = bus.load(&[segment(0xF000, &[0xFF])], Some(0)).unwrap_err();
        assert_eq!(
            error.to_string(),
            "segment $F000-$F000: address $F000 is ROM, not RAM"
        );
        assert_eq!(bus.vga().unwrap().area(VgaArea::Font)[0], 0x00);
    }

    #[test]
    fn ram_is_told_apart() {
        let bus = g3_vga_bus();
        assert!(bus.is_ram(0x0000), "the banked window");
        assert!(bus.is_ram(0x6800), "RAM BANK 0 under VGA_TEXT");
        assert!(!bus.is_ram(0x8000), "a device");
        assert!(!bus.is_ram(0x8200), "the MBANK register");
        assert!(!bus.is_ram(0x8300), "unmapped");
        assert!(!bus.is_ram(0xF000), "ROM under VGA_FONT");
    }

    #[test]
    fn loading_records_no_bus_events() {
        let mut bus = g3_bus();
        bus.load(&[segment(0x0000, &[0; 16])], Some(0)).unwrap();
        assert!(bus.take_events().is_empty());
    }
}
