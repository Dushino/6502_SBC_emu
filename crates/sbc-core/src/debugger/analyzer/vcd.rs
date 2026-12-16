//! Export of a recording as a Value Change Dump (VCD, IEEE 1364), the
//! format of the waveform viewers GTKWave and PulseView.
//!
//! Every device gets a scope named after it and its first address (e.g.
//! `6522_VIA_8000`), every channel a 1-bit wire named after its pin
//! (`PA0`). The time unit is 1 ns; time 0 is the start of the recording,
//! and the times are rounded from the cycles at the clock frequency. A
//! recording with a trigger has a wire `trigger` too, low before the
//! trigger and high from it on. Register accesses are not exported.

use std::io::{self, Write};

use super::{Recording, What};
use crate::VERSION;

/// The identifier code of the `index`th variable: printable characters
/// `!` to `~`, as many as needed.
pub(super) fn code(mut index: usize) -> String {
    const FIRST: u8 = b'!';
    const COUNT: usize = 94;
    let mut code = Vec::new();
    loop {
        // `index % COUNT` is below 94, so it fits.
        code.push(FIRST + (index % COUNT) as u8);
        index /= COUNT;
        if index == 0 {
            break;
        }
        index -= 1;
    }
    String::from_utf8(code).unwrap_or_default()
}

/// A scope name for the device `device` (`6522 VIA ($8000-$80FF)`):
/// letters and digits kept, the rest `_`, the first address appended
/// (`6522_VIA_8000`).
pub(super) fn scope_name(device: &str) -> String {
    let (name, range) = device.split_once(" ($").unwrap_or((device, ""));
    let start: String = range.chars().take_while(char::is_ascii_hexdigit).collect();
    let mut scope: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    if !start.is_empty() {
        scope.push('_');
        scope.push_str(&start);
    }
    scope
}

/// Nanoseconds from `start` to `cycle` at `clock_hz`, rounded.
fn nanoseconds(cycle: u64, start: u64, clock_hz: u64) -> u128 {
    let clock = u128::from(clock_hz.max(1));
    (u128::from(cycle.saturating_sub(start)) * 1_000_000_000 + clock / 2) / clock
}

/// Writes `recording` as VCD; `clock_hz` is the clock of the machine.
pub fn write_vcd(recording: &Recording, clock_hz: u64, out: &mut dyn Write) -> io::Result<()> {
    let start = recording.start();
    writeln!(out, "$version sbc-emu {VERSION} $end")?;
    writeln!(out, "$comment")?;
    writeln!(out, "  Logic analyser of sbc-emu, clock {clock_hz} Hz.")?;
    writeln!(
        out,
        "  Time 0 is cycle {start}; the recording ends at cycle {}.",
        recording.end()
    )?;
    if let Some(trigger) = recording.trigger() {
        writeln!(out, "  Trigger at cycle {trigger}.")?;
    }
    writeln!(out, "$end")?;
    writeln!(out, "$timescale 1 ns $end")?;
    writeln!(out, "$scope module sbc $end")?;

    // The channels grouped by device, in the order of their first channel.
    let channels = recording.channels();
    let mut devices: Vec<&str> = Vec::new();
    for channel in channels {
        if !devices.contains(&channel.device.as_str()) {
            devices.push(&channel.device);
        }
    }
    for device in devices {
        writeln!(out, "$scope module {} $end", scope_name(device))?;
        for (index, channel) in channels.iter().enumerate() {
            if channel.device == device {
                writeln!(out, "$var wire 1 {} {} $end", code(index), channel.pin)?;
            }
        }
        writeln!(out, "$upscope $end")?;
    }
    let trigger_code = code(channels.len());
    if recording.trigger().is_some() {
        writeln!(out, "$var wire 1 {trigger_code} trigger $end")?;
    }
    writeln!(out, "$upscope $end")?;
    writeln!(out, "$enddefinitions $end")?;

    // The levels at the start.
    let bit = |high: bool| if high { '1' } else { '0' };
    writeln!(out, "#0")?;
    writeln!(out, "$dumpvars")?;
    for (index, &high) in recording.initial_levels().iter().enumerate() {
        writeln!(out, "{}{}", bit(high), code(index))?;
    }
    let mut trigger = recording.trigger();
    if trigger.is_some() {
        writeln!(out, "0{trigger_code}")?;
    }
    writeln!(out, "$end")?;

    // The changes.
    let mut time = 0;
    let mut at = |out: &mut dyn Write, cycle: u64| -> io::Result<()> {
        let now = nanoseconds(cycle, start, clock_hz);
        if now != time {
            time = now;
            writeln!(out, "#{now}")?;
        }
        Ok(())
    };
    for entry in recording.entries() {
        if let Some(cycle) = trigger.filter(|&cycle| cycle <= entry.cycle) {
            at(out, cycle)?;
            writeln!(out, "1{trigger_code}")?;
            trigger = None;
        }
        if let What::Pin { channel, high, .. } = entry.what {
            at(out, entry.cycle)?;
            writeln!(out, "{}{}", bit(high), code(usize::from(channel)))?;
        }
    }
    if let Some(cycle) = trigger {
        at(out, cycle)?;
        writeln!(out, "1{trigger_code}")?;
    }
    // The end of the recording.
    let end = nanoseconds(recording.end(), start, clock_hz);
    if end != time {
        writeln!(out, "#{end}")?;
    }
    Ok(())
}
