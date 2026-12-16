//! Where the window layout of a configuration is saved (specification,
//! section 11): one Dear ImGui settings file per configuration file, in the
//! user's settings directory, e.g.
//! `~/.config/sbc-emu/layouts/Ex65C02SBC_G3-1a2b3c4d5e6f7a8b.ini`.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The user's settings directory: `$XDG_CONFIG_HOME` or `~/.config` on
/// Linux, `%APPDATA%` on Windows. `variable` reads an environment variable.
pub fn settings_home(variable: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let present = |name: &str| variable(name).filter(|value| !value.is_empty());
    if cfg!(windows) {
        return present("APPDATA").map(PathBuf::from);
    }
    present("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| present("HOME").map(|home| PathBuf::from(home).join(".config")))
}

/// The layout file of the configuration file `config` (an absolute path)
/// in the settings directory `home`. The name is the configuration's file
/// name and a hash of its full path, so two configurations with the same
/// name in different directories keep separate layouts.
pub fn layout_file(home: &Path, config: &Path) -> PathBuf {
    let stem = config
        .file_stem()
        .map_or_else(|| "config".into(), |stem| stem.to_string_lossy());
    let hash = fnv1a(config.to_string_lossy().as_bytes());
    home.join("sbc-emu")
        .join("layouts")
        .join(format!("{stem}-{hash:016x}.ini"))
}

/// The 64-bit FNV-1a hash: simple and the same in every build, unlike the
/// hasher of the standard library.
fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    fn variables(
        list: &'static [(&'static str, &'static str)],
    ) -> impl Fn(&str) -> Option<OsString> {
        move |name| {
            list.iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| OsString::from(value))
        }
    }

    #[test]
    #[cfg(not(windows))]
    fn settings_home_follows_xdg() {
        assert_eq!(
            settings_home(variables(&[
                ("XDG_CONFIG_HOME", "/xdg"),
                ("HOME", "/home/user")
            ])),
            Some(PathBuf::from("/xdg"))
        );
        assert_eq!(
            settings_home(variables(&[
                ("XDG_CONFIG_HOME", ""),
                ("HOME", "/home/user")
            ])),
            Some(PathBuf::from("/home/user/.config"))
        );
        assert_eq!(settings_home(variables(&[])), None);
    }

    #[test]
    fn layout_file_per_configuration() {
        let home = Path::new("/home/user/.config");
        let g3 = layout_file(home, Path::new("/src/emu/machines/Ex65C02SBC_G3.cfg"));
        assert!(g3.starts_with("/home/user/.config/sbc-emu/layouts"));
        let name = g3.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.starts_with("Ex65C02SBC_G3-"), "{name}");
        assert!(name.ends_with(".ini"), "{name}");
        assert_eq!(name.len(), "Ex65C02SBC_G3-".len() + 16 + ".ini".len());

        let other = layout_file(home, Path::new("/other/Ex65C02SBC_G3.cfg"));
        assert_ne!(g3, other, "same name, another directory");
        assert_eq!(
            g3,
            layout_file(home, Path::new("/src/emu/machines/Ex65C02SBC_G3.cfg")),
            "stable"
        );
    }

    #[test]
    fn fnv1a_reference_values() {
        assert_eq!(fnv1a(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a(b"a"), 0xaf63_dc4c_8601_ec8c);
    }
}
