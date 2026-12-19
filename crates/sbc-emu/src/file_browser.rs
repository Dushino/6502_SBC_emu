//! The file browser of the *Load program* dialog and of the debug setups
//! (decision D5: drawn with
//! Dear ImGui, no system dialog): the entries of a directory, filtered and
//! sorted, and moving between directories. Nothing here draws, so it is
//! tested on a temporary directory.

use std::cmp::Ordering;
use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};

/// The extensions of programs (Atari DOS `.com` / `.xex`), in lower case.
pub const PROGRAM_EXTENSIONS: [&str; 2] = ["com", "xex"];

/// Whether `path` has one of `extensions` (in lower case; any case in the
/// path).
pub fn has_extension(path: &Path, extensions: &[&str]) -> bool {
    path.extension()
        .and_then(OsStr::to_str)
        .is_some_and(|extension| {
            extensions
                .iter()
                .any(|wanted| extension.eq_ignore_ascii_case(wanted))
        })
}

/// An entry of a directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Its name, for showing.
    pub name: String,
    /// Its path.
    pub path: PathBuf,
    /// Whether it is a directory (also through a symbolic link).
    pub is_dir: bool,
}

/// Directories first, then files; each by name ignoring case.
fn order(a: &Entry, b: &Entry) -> Ordering {
    b.is_dir
        .cmp(&a.is_dir)
        .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        .then_with(|| a.name.cmp(&b.name))
}

/// The entries of `dir`, directories first: hidden ones (starting with
/// `.`) left out, files only if they have one of `extensions` or
/// `all_files` is set.
pub fn read_entries(dir: &Path, all_files: bool, extensions: &[&str]) -> io::Result<Vec<Entry>> {
    let mut entries = Vec::new();
    // An entry that cannot be read (e.g. removed meanwhile) is left out.
    for entry in std::fs::read_dir(dir)?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        let is_dir = std::fs::metadata(&path).is_ok_and(|metadata| metadata.is_dir());
        if is_dir || all_files || has_extension(&path, extensions) {
            entries.push(Entry { name, path, is_dir });
        }
    }
    entries.sort_by(order);
    Ok(entries)
}

/// `path` as an absolute path without `.`, `..` and symbolic links if
/// possible; an empty path is the current directory.
pub fn absolute(path: &Path) -> PathBuf {
    let path = if path.as_os_str().is_empty() {
        Path::new(".")
    } else {
        path
    };
    path.canonicalize()
        .or_else(|_| std::path::absolute(path))
        .unwrap_or_else(|_| path.to_path_buf())
}

/// What the browser shows and which file is selected.
#[derive(Debug, Clone)]
pub struct FileBrowser {
    dir: PathBuf,
    entries: Vec<Entry>,
    error: Option<String>,
    all_files: bool,
    selected: Option<PathBuf>,
    /// The extensions of the files shown (without *All files*).
    extensions: &'static [&'static str],
}

impl FileBrowser {
    /// A browser showing the programs in `dir`.
    pub fn new(dir: &Path) -> Self {
        Self::with_extensions(dir, &PROGRAM_EXTENSIONS)
    }

    /// A browser showing the files with `extensions` in `dir`.
    pub fn with_extensions(dir: &Path, extensions: &'static [&'static str]) -> Self {
        let mut browser = Self {
            dir: absolute(dir),
            entries: Vec::new(),
            error: None,
            all_files: false,
            selected: None,
            extensions,
        };
        browser.refresh();
        browser
    }

    /// The directory shown.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Its entries.
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// Why the last directory or path could not be opened.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Whether all files are shown, not only programs.
    pub fn all_files(&self) -> bool {
        self.all_files
    }

    /// Shows all files or only programs.
    pub fn set_all_files(&mut self, all_files: bool) {
        if all_files != self.all_files {
            self.all_files = all_files;
            self.refresh();
        }
    }

    /// The file selected.
    pub fn selected(&self) -> Option<&Path> {
        self.selected.as_deref()
    }

    /// Reads the directory again.
    pub fn refresh(&mut self) {
        match read_entries(&self.dir, self.all_files, self.extensions) {
            Ok(entries) => {
                self.entries = entries;
                self.error = None;
            }
            Err(error) => {
                self.entries.clear();
                self.error = Some(format!("`{}` cannot be read: {error}", self.dir.display()));
            }
        }
    }

    /// Shows the directory `dir`. If it cannot be read, the browser stays
    /// where it was and tells why.
    pub fn open_dir(&mut self, dir: &Path) {
        let dir = absolute(dir);
        match read_entries(&dir, self.all_files, self.extensions) {
            Ok(entries) => {
                self.dir = dir;
                self.entries = entries;
                self.error = None;
                self.selected = None;
            }
            Err(error) => {
                self.error = Some(format!("`{}` cannot be read: {error}", dir.display()));
            }
        }
    }

    /// Shows the parent directory.
    pub fn up(&mut self) {
        if let Some(parent) = self.dir.parent().map(Path::to_path_buf) {
            self.open_dir(&parent);
        }
    }

    /// A click on the entry `index`: a file is selected. A directory is
    /// opened only by [`FileBrowser::activate`]: if a click opened it, the
    /// second click of a double click would hit an entry of the new
    /// directory.
    pub fn click(&mut self, index: usize) {
        if let Some(entry) = self.entries.get(index)
            && !entry.is_dir
        {
            self.selected = Some(entry.path.clone());
        }
    }

    /// A double click on the entry `index`: a directory is opened; a file
    /// is selected and returned, to be loaded.
    pub fn activate(&mut self, index: usize) -> Option<PathBuf> {
        let entry = self.entries.get(index)?.clone();
        if entry.is_dir {
            self.open_dir(&entry.path);
            None
        } else {
            self.selected = Some(entry.path.clone());
            Some(entry.path)
        }
    }

    /// A path typed by the user, absolute or relative to the directory
    /// shown: a directory is opened; a file is selected (its directory
    /// shown) and returned, to be loaded.
    pub fn go_to(&mut self, text: &str) -> Option<PathBuf> {
        let text = text.trim();
        if text.is_empty() {
            return None;
        }
        let path = self.dir.join(text);
        if path.is_dir() {
            self.open_dir(&path);
            return None;
        }
        if !path.is_file() {
            self.error = Some(format!("`{text}` does not exist"));
            return None;
        }
        let path = absolute(&path);
        if let Some(parent) = path.parent()
            && parent != self.dir
        {
            self.open_dir(parent);
        }
        self.error = None;
        self.selected = Some(path.clone());
        Some(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A directory of its own with some files, removed at the end.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("sbc-emu-browser-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            for sub in ["bios", "Demos", ".git"] {
                std::fs::create_dir_all(dir.join(sub)).unwrap();
            }
            for file in [
                "hello.com",
                "Game.XEX",
                "notes.txt",
                ".hidden.com",
                "bios/bios.0",
                "bios/monitor.com",
                "irq.debug",
            ] {
                std::fs::write(dir.join(file), b"").unwrap();
            }
            Self(absolute(&dir))
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn names(browser: &FileBrowser) -> Vec<&str> {
        browser
            .entries()
            .iter()
            .map(|entry| entry.name.as_str())
            .collect()
    }

    #[test]
    fn programs_by_their_extension() {
        let is_program = |path: &str| has_extension(Path::new(path), &PROGRAM_EXTENSIONS);
        assert!(is_program("a/hello.com"));
        assert!(is_program("GAME.XEX"));
        assert!(!is_program("bios.0"));
        assert!(!is_program("com"));
        assert!(!is_program("hello.com.txt"));
    }

    #[test]
    fn directories_first_then_programs_without_hidden_ones() {
        let temp = TempDir::new("list");
        let mut browser = FileBrowser::new(&temp.0);
        assert_eq!(browser.dir(), temp.0);
        assert_eq!(names(&browser), ["bios", "Demos", "Game.XEX", "hello.com"]);
        assert!(browser.entries()[1].is_dir && !browser.entries()[2].is_dir);
        browser.set_all_files(true);
        assert_eq!(
            names(&browser),
            [
                "bios",
                "Demos",
                "Game.XEX",
                "hello.com",
                "irq.debug",
                "notes.txt"
            ]
        );
        assert!(browser.error().is_none());
        let setups = FileBrowser::with_extensions(&temp.0, &["debug"]);
        assert_eq!(names(&setups), ["bios", "Demos", "irq.debug"]);
    }

    #[test]
    fn moving_between_directories() {
        let temp = TempDir::new("move");
        let mut browser = FileBrowser::new(&temp.0);
        browser.click(1);
        assert_eq!(browser.selected(), None, "a directory is not selected");
        assert_eq!(browser.dir(), temp.0, "nor opened by a click");
        assert_eq!(browser.activate(1), None);
        assert_eq!(browser.dir(), temp.0.join("Demos"));
        assert!(browser.entries().is_empty());
        browser.up();
        assert_eq!(browser.dir(), temp.0);
        assert_eq!(browser.activate(0), None, "a directory is opened");
        assert_eq!(names(&browser), ["monitor.com"]);
        assert_eq!(
            browser.activate(0),
            Some(temp.0.join("bios/monitor.com")),
            "a file is chosen"
        );
        browser.up();
        assert_eq!(browser.selected(), None, "forgotten in another directory");
        browser.click(3);
        assert_eq!(browser.selected(), Some(temp.0.join("hello.com").as_path()));
        browser.click(99);
        assert_eq!(browser.selected(), Some(temp.0.join("hello.com").as_path()));
    }

    #[test]
    fn typed_paths() {
        let temp = TempDir::new("typed");
        let mut browser = FileBrowser::new(&temp.0);
        assert_eq!(browser.go_to(" bios "), None);
        assert_eq!(browser.dir(), temp.0.join("bios"));
        assert_eq!(browser.go_to(".."), None);
        assert_eq!(browser.dir(), temp.0, "`..` is resolved");
        let chosen = browser.go_to("bios/monitor.com");
        assert_eq!(chosen, Some(temp.0.join("bios/monitor.com")));
        assert_eq!(browser.dir(), temp.0.join("bios"), "its directory shown");
        let absolute = temp.0.join("hello.com");
        assert_eq!(browser.go_to(absolute.to_str().unwrap()), Some(absolute));
        assert_eq!(browser.dir(), temp.0);
        assert_eq!(browser.go_to("nothing.com"), None);
        assert_eq!(browser.error(), Some("`nothing.com` does not exist"));
        assert_eq!(browser.go_to(""), None);
    }

    #[test]
    fn a_directory_that_cannot_be_read() {
        let temp = TempDir::new("missing");
        let mut browser = FileBrowser::new(&temp.0);
        browser.open_dir(&temp.0.join("gone"));
        assert_eq!(browser.dir(), temp.0, "stays where it was");
        assert_eq!(names(&browser).len(), 4);
        let error = browser.error().unwrap();
        assert!(error.contains("gone` cannot be read"), "{error}");

        let lost = FileBrowser::new(&temp.0.join("gone"));
        assert!(lost.entries().is_empty());
        assert!(lost.error().is_some());
    }
}
