//! The examples of `docs/stimuli.md` are valid stimuli files: each block
//! marked `stim` is read and bound to a machine with a VIA at `$8000` and
//! an input port at `$8300` (as in the examples).

use std::path::Path;

use sbc_core::address::AddressRange;
use sbc_core::bus::{Bus, BusBuilder};
use sbc_core::devices::{PortIn, Via};
use sbc_core::generator::{Generator, LoadError};

const DOC: &str = include_str!("../../../docs/stimuli.md");

/// The blocks marked `stim`.
fn examples() -> Vec<String> {
    let mut blocks = Vec::new();
    let mut lines = DOC.lines();
    while let Some(line) = lines.next() {
        if line.trim() == "```stim" {
            let block: Vec<&str> = lines
                .by_ref()
                .take_while(|line| line.trim() != "```")
                .collect();
            blocks.push(block.join("\n"));
        }
    }
    blocks
}

fn bus() -> Bus {
    let range = |start, end| AddressRange::new(start, end).unwrap();
    let mut builder = BusBuilder::new();
    builder.add_ram(range(0x0000, 0x7FFF));
    builder.add_device(range(0x8000, 0x80FF), Box::new(Via::new()));
    builder.add_device(range(0x8300, 0x8300), Box::new(PortIn::new()));
    builder.add_ram(range(0x9000, 0xFFFF));
    builder.build().unwrap()
}

#[test]
fn the_examples_of_the_documentation_are_valid() {
    let blocks = examples();
    assert!(blocks.len() >= 8, "{} examples", blocks.len());
    let bus = bus();
    // A file started by `$stimulate` is the example whose first line names it.
    let read = |path: &Path| -> Result<String, LoadError> {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        blocks
            .iter()
            .find(|block| block.lines().next() == Some(&format!("// {name}")))
            .cloned()
            .ok_or(LoadError {
                file: name,
                line: None,
                message: "no such example".to_string(),
            })
    };
    for block in &blocks {
        if let Err(errors) = Generator::from_text(
            Path::new("/doc/example.stim"),
            block,
            &read,
            &bus,
            6_125_000,
        ) {
            panic!("{errors:?} in\n{block}");
        }
    }
}
