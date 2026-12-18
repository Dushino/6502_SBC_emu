//! The text of a configuration file as items with their lines (plan step
//! 43), for the configuration window: items are changed, removed and
//! added, while the comments, the empty lines and the order of the rest of
//! the file stay as they are.
//!
//! - An item keeps its lines until it is changed. A changed item is written
//!   as given (one line in the normal form, with its comment at the end, or
//!   the lines of a `KEYPAD` as typed).
//! - A removed item takes its lines with it; if the paragraph it stands in
//!   (lines between empty lines) holds no other item, the whole paragraph
//!   goes (the comments above it are about it).
//! - A new item goes after the last item of its kind; if there is none,
//!   after the last of its group (system items, address items, files,
//!   keypads and displays); if there is none either, a system item before
//!   the first item, any other at the end of the file.

use std::ops::Range;

use super::parse::strip_comment;

/// What an item is, after its first word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ItemKind {
    /// `CPU`
    Cpu,
    /// `CLOCK`
    Clock,
    /// `VGA_SCALE`
    VgaScale,
    /// `LABELS`
    Labels,
    /// `DEBUGINFO`
    DebugInfo,
    /// `LOAD`
    Load,
    /// `STIMULI`
    Stimuli,
    /// `KEYPAD`
    Keypad,
    /// `DISPLAY7`
    Display7,
    /// An address item (`<from> - <to> <TYPE> …`).
    Address,
    /// Anything else (an error of the file).
    Other,
}

/// The groups new items are put into.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Group {
    System,
    Address,
    Files,
    Devices,
    Other,
}

impl ItemKind {
    /// The kind of the item `text` (without comment): its first word, or
    /// an address item if it starts with a number.
    pub fn of(text: &str) -> Self {
        let text = text.trim_start();
        if text.starts_with(|c: char| c == '$' || c == '%' || c.is_ascii_digit()) {
            return ItemKind::Address;
        }
        let word = text.split_whitespace().next().unwrap_or_default();
        match word.to_ascii_uppercase().as_str() {
            "CPU" => ItemKind::Cpu,
            "CLOCK" => ItemKind::Clock,
            "VGA_SCALE" => ItemKind::VgaScale,
            "LABELS" => ItemKind::Labels,
            "DEBUGINFO" => ItemKind::DebugInfo,
            "LOAD" => ItemKind::Load,
            "STIMULI" => ItemKind::Stimuli,
            "KEYPAD" => ItemKind::Keypad,
            "DISPLAY7" => ItemKind::Display7,
            _ => ItemKind::Other,
        }
    }

    fn group(self) -> Group {
        match self {
            ItemKind::Cpu | ItemKind::Clock | ItemKind::VgaScale => Group::System,
            ItemKind::Address => Group::Address,
            ItemKind::Labels | ItemKind::DebugInfo | ItemKind::Load | ItemKind::Stimuli => {
                Group::Files
            }
            ItemKind::Keypad | ItemKind::Display7 => Group::Devices,
            ItemKind::Other => Group::Other,
        }
    }
}

/// An item of a [`ConfigDocument`]: its number stays the same while the
/// document is changed.
pub type ItemId = usize;

/// An item as it is now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Its number in the document.
    pub id: ItemId,
    /// What it is.
    pub kind: ItemKind,
    /// The item as the parser reads it: without comments, its lines joined.
    pub text: String,
    /// The comment at the end of its first line, without `;`.
    pub comment: String,
    /// Its lines as written.
    pub lines: Vec<String>,
}

#[derive(Debug, Clone)]
struct Item {
    kind: ItemKind,
    /// The lines it had in the file (with its continuation lines); `None`:
    /// added.
    origin: Option<Range<usize>>,
    /// Its lines now; `None`: removed.
    lines: Option<Vec<String>>,
}

/// The text of a configuration file and the changes to its items.
#[derive(Debug, Clone)]
pub struct ConfigDocument {
    /// The lines of the file as read.
    lines: Vec<String>,
    items: Vec<Item>,
}

/// The comment of a line: the column of its `;` and the text after it
/// (trimmed); `None` without one. A `;` in a quoted path is no comment.
pub fn line_comment(line: &str) -> Option<(usize, &str)> {
    let content = strip_comment(line);
    (content.len() < line.len()).then(|| {
        let column = line[..content.len()].chars().count();
        (column, line[content.len() + 1..].trim())
    })
}

/// The item of `lines` as the parser reads it: the comments removed, the
/// lines that end with `\` joined with the next ones.
pub fn item_text(lines: &[String]) -> String {
    let mut text = String::new();
    for line in lines {
        let content = strip_comment(line).trim();
        if content.is_empty() {
            continue;
        }
        if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(content.strip_suffix('\\').unwrap_or(content).trim_end());
    }
    text
}

/// How many items `lines` hold (a line without `\` at its end ends one).
pub fn item_count(lines: &[String]) -> usize {
    let mut count = 0;
    let mut open = false;
    for line in lines {
        let content = strip_comment(line).trim();
        if content.is_empty() {
            continue;
        }
        open = content.ends_with('\\');
        if !open {
            count += 1;
        }
    }
    count + usize::from(open)
}

/// The line of an item with its comment: the `;` at `column` if the item
/// is shorter (at least one space after it), otherwise, and without a
/// column, two spaces after it.
pub fn line_with_comment(item: &str, comment: &str, column: Option<usize>) -> String {
    let item = item.trim();
    let comment = comment.trim();
    if comment.is_empty() {
        return item.to_string();
    }
    let length = item.chars().count();
    let spaces = column.map_or(
        2,
        |column| {
            if column > length { column - length } else { 2 }
        },
    );
    format!("{item}{}; {comment}", " ".repeat(spaces))
}

impl ConfigDocument {
    /// The document of the text of a configuration file.
    pub fn new(text: &str) -> Self {
        let lines: Vec<String> = text.lines().map(str::to_string).collect();
        let mut items = Vec::new();
        let mut current: Option<(usize, ItemKind)> = None;
        for (index, line) in lines.iter().enumerate() {
            let content = strip_comment(line).trim();
            if content.is_empty() {
                continue;
            }
            let (start, kind) = current.take().unwrap_or((index, ItemKind::of(content)));
            if content.ends_with('\\') {
                current = Some((start, kind));
                continue;
            }
            items.push(Item {
                kind,
                origin: Some(start..index + 1),
                lines: Some(lines[start..=index].to_vec()),
            });
        }
        if let Some((start, kind)) = current {
            items.push(Item {
                kind,
                origin: Some(start..lines.len()),
                lines: Some(lines[start..].to_vec()),
            });
        }
        Self { lines, items }
    }

    /// The items as they are now, in the order of the text.
    pub fn entries(&self) -> Vec<Entry> {
        let (_, owners) = self.render();
        let mut order: Vec<ItemId> = Vec::new();
        for id in owners.into_iter().flatten() {
            if !order.contains(&id) {
                order.push(id);
            }
        }
        order.into_iter().filter_map(|id| self.entry(id)).collect()
    }

    /// The item `id` as it is now; `None` if it was removed.
    pub fn entry(&self, id: ItemId) -> Option<Entry> {
        let item = self.items.get(id)?;
        let lines = item.lines.clone()?;
        Some(Entry {
            id,
            kind: item.kind,
            text: item_text(&lines),
            comment: lines
                .first()
                .and_then(|line| line_comment(line))
                .map_or_else(String::new, |(_, comment)| comment.to_string()),
            lines,
        })
    }

    /// Replaces the lines of the item `id` (it may become another kind).
    pub fn set_lines(&mut self, id: ItemId, lines: Vec<String>) {
        if let Some(item) = self.items.get_mut(id) {
            item.kind = ItemKind::of(&item_text(&lines));
            item.lines = Some(lines);
        }
    }

    /// Writes the item `id` as one line, `text` with `comment` at its end
    /// (where its comment was, if it had one); nothing if it is the same.
    pub fn set_item(&mut self, id: ItemId, text: &str, comment: &str) {
        self.set_item_lines(id, &[text.to_string()], comment);
    }

    /// Writes the item `id` as `lines` (continued by `\`), with `comment`
    /// at the end of the first one (where its comment was, if it had one);
    /// nothing if the item and its comment are the same.
    pub fn set_item_lines(&mut self, id: ItemId, lines: &[String], comment: &str) {
        let Some(entry) = self.entry(id) else {
            return;
        };
        if entry.text == item_text(lines) && entry.comment == comment.trim() {
            return;
        }
        let column = entry
            .lines
            .first()
            .and_then(|line| line_comment(line))
            .map(|(column, _)| column);
        let mut lines = lines.to_vec();
        if let Some(first) = lines.first_mut() {
            *first = line_with_comment(first, comment, column);
        }
        self.set_lines(id, lines);
    }

    /// Removes the item `id`.
    pub fn remove(&mut self, id: ItemId) {
        if let Some(item) = self.items.get_mut(id) {
            item.lines = None;
        }
    }

    /// Adds an item with `lines`; it goes after the last item of its kind
    /// or group.
    pub fn add_lines(&mut self, lines: Vec<String>) -> ItemId {
        self.items.push(Item {
            kind: ItemKind::of(&item_text(&lines)),
            origin: None,
            lines: Some(lines),
        });
        self.items.len() - 1
    }

    /// Adds the item `text` with `comment` as one line.
    pub fn add_item(&mut self, text: &str, comment: &str) -> ItemId {
        self.add_lines(vec![line_with_comment(text, comment, None)])
    }

    /// The text of the file now.
    pub fn text(&self) -> String {
        let (lines, _) = self.render();
        let mut text = lines.join("\n");
        if !lines.is_empty() {
            text.push('\n');
        }
        text
    }

    /// The item of line `line` (counted from 1) of [`ConfigDocument::text`].
    pub fn item_at_line(&self, line: usize) -> Option<ItemId> {
        let (_, owners) = self.render();
        owners.get(line.checked_sub(1)?).copied().flatten()
    }

    /// Where the new item `id` goes: after the last line of an item of
    /// the file (`Some`), or at the start or at the end (`None`, with
    /// whether at the start).
    fn anchor(&self, id: ItemId) -> (Option<usize>, bool) {
        let kind = self.items[id].kind;
        let last = |matches: &dyn Fn(ItemKind) -> bool| {
            self.items
                .iter()
                .filter(|item| matches(item.kind))
                .filter_map(|item| item.origin.as_ref())
                .map(|origin| origin.end - 1)
                .max()
        };
        if let Some(line) = last(&|other| other == kind) {
            return (Some(line), false);
        }
        if let Some(line) = last(&|other| other.group() == kind.group()) {
            return (Some(line), false);
        }
        (None, kind.group() == Group::System)
    }

    /// The lines of the text and the item of each line.
    fn render(&self) -> (Vec<String>, Vec<Option<ItemId>>) {
        let count = self.lines.len();
        let mut owner: Vec<Option<ItemId>> = vec![None; count];
        for (id, item) in self.items.iter().enumerate() {
            if let Some(origin) = &item.origin {
                for line in origin.clone() {
                    owner[line] = Some(id);
                }
            }
        }
        // Paragraphs whose items are all removed go as a whole, with the
        // empty lines before them (after them at the start of the file).
        let blank = |line: usize| self.lines[line].trim().is_empty();
        let mut dropped = vec![false; count];
        let mut start = 0;
        while start < count {
            if blank(start) {
                start += 1;
                continue;
            }
            let mut end = start;
            while end < count && !blank(end) {
                end += 1;
            }
            let ids: Vec<ItemId> = owner[start..end].iter().flatten().copied().collect();
            let removed = |id: &ItemId| self.items[*id].lines.is_none();
            if !ids.is_empty() && ids.iter().all(removed) {
                dropped[start..end].fill(true);
                let mut before = start;
                while before > 0 && blank(before - 1) {
                    before -= 1;
                }
                if before > 0 {
                    dropped[before..start].fill(true);
                } else {
                    let mut after = end;
                    while after < count && blank(after) {
                        dropped[after] = true;
                        after += 1;
                    }
                }
            }
            start = end;
        }

        // The new items by where they go.
        let mut after: Vec<Vec<ItemId>> = vec![Vec::new(); count];
        let mut at_start = Vec::new();
        let mut at_end = Vec::new();
        for (id, item) in self.items.iter().enumerate() {
            if item.origin.is_some() || item.lines.is_none() {
                continue;
            }
            match self.anchor(id) {
                (Some(line), _) => after[line].push(id),
                (None, true) => at_start.push(id),
                (None, false) => at_end.push(id),
            }
        }
        // After an item, the new ones of its kind first.
        for (line, ids) in after.iter_mut().enumerate() {
            if let Some(kind) = owner[line].map(|id| self.items[id].kind) {
                ids.sort_by_key(|&id| self.items[id].kind != kind);
            }
        }
        let first_item = self
            .items
            .iter()
            .filter_map(|item| item.origin.as_ref().map(|origin| origin.start))
            .min()
            .unwrap_or(count);

        let mut lines = Vec::new();
        let mut owners = Vec::new();
        let put = |lines: &mut Vec<String>, owners: &mut Vec<Option<ItemId>>, id: ItemId| {
            for line in self.items[id].lines.iter().flatten() {
                lines.push(line.clone());
                owners.push(Some(id));
            }
        };
        for line in 0..count {
            if line == first_item {
                for &id in &at_start {
                    put(&mut lines, &mut owners, id);
                }
            }
            match owner[line] {
                Some(id) => {
                    let item = &self.items[id];
                    let origin = item.origin.as_ref().expect("an item of the file");
                    let changed = item
                        .lines
                        .as_ref()
                        .is_none_or(|now| now.as_slice() != &self.lines[origin.clone()]);
                    if !changed {
                        lines.push(self.lines[line].clone());
                        owners.push(Some(id));
                    } else if line == origin.start {
                        put(&mut lines, &mut owners, id);
                    }
                }
                None if !dropped[line] => {
                    lines.push(self.lines[line].clone());
                    owners.push(None);
                }
                None => {}
            }
            for &id in &after[line] {
                put(&mut lines, &mut owners, id);
            }
        }
        if first_item == count {
            for &id in &at_start {
                put(&mut lines, &mut owners, id);
            }
        }
        if !at_end.is_empty() && lines.last().is_some_and(|line| !line.trim().is_empty()) {
            lines.push(String::new());
            owners.push(None);
        }
        for &id in &at_end {
            put(&mut lines, &mut owners, id);
        }
        (lines, owners)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "\
; A machine.
CPU 65C02
CLOCK 1MHz

$0000 - $7FFF RAM           ; the RAM
$8000 - $80FF VIA

; The keypad.
KEYPAD 1x2 ROWS $8000 PB0 LOW COLUMNS $8000 PB1-PB2 LOW \\
       KEYS \"1 2\"   ; two keys

LABELS a.lbl
";

    fn ids(document: &ConfigDocument, kind: ItemKind) -> Vec<ItemId> {
        document
            .entries()
            .into_iter()
            .filter(|entry| entry.kind == kind)
            .map(|entry| entry.id)
            .collect()
    }

    #[test]
    fn the_items_are_found_with_their_lines_and_comments() {
        let document = ConfigDocument::new(FILE);
        assert_eq!(document.text(), FILE, "unchanged");
        let entries = document.entries();
        let kinds: Vec<ItemKind> = entries.iter().map(|entry| entry.kind).collect();
        assert_eq!(
            kinds,
            [
                ItemKind::Cpu,
                ItemKind::Clock,
                ItemKind::Address,
                ItemKind::Address,
                ItemKind::Keypad,
                ItemKind::Labels
            ]
        );
        assert_eq!(entries[2].text, "$0000 - $7FFF RAM");
        assert_eq!(entries[2].comment, "the RAM");
        assert_eq!(
            entries[4].text,
            "KEYPAD 1x2 ROWS $8000 PB0 LOW COLUMNS $8000 PB1-PB2 LOW KEYS \"1 2\""
        );
        assert_eq!(entries[4].lines.len(), 2);
        assert_eq!(entries[4].comment, "", "the comment of the first line");
        assert_eq!(document.item_at_line(9), Some(entries[4].id));
        assert_eq!(document.item_at_line(10), Some(entries[4].id));
        assert_eq!(document.item_at_line(8), None, "a comment line");
    }

    #[test]
    fn a_changed_item_is_one_line_with_its_comment_where_it_was() {
        let mut document = ConfigDocument::new(FILE);
        let ram = ids(&document, ItemKind::Address)[0];
        document.set_item(ram, "$0000 - $3FFF RAM", "the RAM");
        assert_eq!(
            document.text(),
            FILE.replace(
                "$0000 - $7FFF RAM           ; the RAM",
                "$0000 - $3FFF RAM           ; the RAM"
            )
        );
        let via = ids(&document, ItemKind::Address)[1];
        document.set_item(via, "$8000 - $800F VIA", "a comment");
        assert!(
            document
                .text()
                .contains("\n$8000 - $800F VIA  ; a comment\n")
        );
        let keypad = ids(&document, ItemKind::Keypad)[0];
        document.set_item(
            keypad,
            "KEYPAD 1x1 ROWS $8000 PB0 LOW COLUMNS $8000 PB1 LOW KEYS \"1\"",
            "",
        );
        assert!(document.text().contains(
            "; The keypad.\nKEYPAD 1x1 ROWS $8000 PB0 LOW COLUMNS $8000 PB1 LOW KEYS \"1\"\n\nLABELS"
        ));
        // The same again changes nothing.
        let text = document.text();
        document.set_item(ram, "$0000 - $3FFF RAM", "the RAM");
        assert_eq!(document.text(), text);
    }

    #[test]
    fn an_item_of_several_lines_has_its_comment_on_the_first() {
        let mut document = ConfigDocument::new(FILE);
        let keypad = ids(&document, ItemKind::Keypad)[0];
        let lines = [
            "KEYPAD 1x1 ROWS $8000 PB0 LOW COLUMNS $8000 PB1 LOW \\".to_string(),
            "       KEYS \"1\"".to_string(),
        ];
        document.set_item_lines(keypad, &lines, "one key");
        assert!(document.text().contains(
            "; The keypad.\nKEYPAD 1x1 ROWS $8000 PB0 LOW COLUMNS $8000 PB1 LOW \\  ; one key\n       \
             KEYS \"1\"\n\nLABELS"
        ));
        let entry = document.entry(keypad).unwrap();
        assert_eq!(entry.comment, "one key");
        assert_eq!(
            entry.text,
            "KEYPAD 1x1 ROWS $8000 PB0 LOW COLUMNS $8000 PB1 LOW KEYS \"1\""
        );
    }

    #[test]
    fn a_removed_item_takes_its_paragraph_if_it_is_alone_there() {
        let mut document = ConfigDocument::new(FILE);
        let keypad = ids(&document, ItemKind::Keypad)[0];
        document.remove(keypad);
        assert_eq!(
            document.text(),
            "; A machine.\nCPU 65C02\nCLOCK 1MHz\n\n$0000 - $7FFF RAM           ; the RAM\n\
             $8000 - $80FF VIA\n\nLABELS a.lbl\n"
        );
        assert_eq!(document.entry(keypad), None);
        // In a paragraph with another item only its own lines go.
        let via = ids(&document, ItemKind::Address)[1];
        document.remove(via);
        assert!(document.text().contains("; the RAM\n\nLABELS"));
        // The last paragraph takes the empty line before it.
        let labels = ids(&document, ItemKind::Labels)[0];
        document.remove(labels);
        assert!(
            document.text().ends_with("; the RAM\n"),
            "{}",
            document.text()
        );
    }

    #[test]
    fn a_new_item_goes_after_the_last_of_its_kind_or_group() {
        let mut document = ConfigDocument::new(FILE);
        let ram = document.add_item("$9000 - $9FFF RAM", "");
        assert!(
            document
                .text()
                .contains("$8000 - $80FF VIA\n$9000 - $9FFF RAM\n\n; The keypad.")
        );
        document.add_item("$A000 - $AFFF RAM", "more");
        assert!(
            document
                .text()
                .contains("$9000 - $9FFF RAM\n$A000 - $AFFF RAM  ; more\n")
        );
        document.add_item("VGA_SCALE 3", "");
        assert!(document.text().contains("CLOCK 1MHz\nVGA_SCALE 3\n"));
        document.add_item("LOAD p.com", "");
        assert!(document.text().ends_with("LABELS a.lbl\nLOAD p.com\n"));
        document.add_item("LABELS b.lbl", "");
        assert!(
            document
                .text()
                .contains("LABELS a.lbl\nLABELS b.lbl\nLOAD p.com\n")
        );
        document.add_item("DISPLAY7 1 SEGMENTS $8000 PA0-PA6 HIGH", "");
        assert!(document.text().contains(
            "KEYS \"1 2\"   ; two keys\nDISPLAY7 1 SEGMENTS $8000 PA0-PA6 HIGH\n\nLABELS"
        ));
        // A new item changed and removed.
        document.set_item(ram, "$9000 - $97FF RAM", "");
        assert!(document.text().contains("$9000 - $97FF RAM\n"));
        document.remove(ram);
        assert!(!document.text().contains("$9000"));
        // The lines of each item for errors.
        let text = document.text();
        let line = text
            .lines()
            .position(|line| line.starts_with("$A000"))
            .unwrap();
        let entry = document
            .entry(document.item_at_line(line + 1).unwrap())
            .unwrap();
        assert_eq!(entry.text, "$A000 - $AFFF RAM");
    }

    #[test]
    fn new_items_in_a_file_without_their_group() {
        let mut document = ConfigDocument::new("; Nothing yet.\nCPU 6502\n");
        document.add_item("$0000 - $FFFF RAM", "");
        document.add_item(
            "KEYPAD 1x1 ROWS $8000 PB0 LOW COLUMNS $8000 PB1 LOW KEYS \"1\"",
            "",
        );
        assert_eq!(
            document.text(),
            "; Nothing yet.\nCPU 6502\n\n$0000 - $FFFF RAM\n\
             KEYPAD 1x1 ROWS $8000 PB0 LOW COLUMNS $8000 PB1 LOW KEYS \"1\"\n"
        );
        let mut empty = ConfigDocument::new("");
        empty.add_item("$0000 - $FFFF RAM", "");
        empty.add_item("CPU 6502", "");
        assert_eq!(empty.text(), "CPU 6502\n\n$0000 - $FFFF RAM\n");
        let mut comments = ConfigDocument::new("; A header.\n\n$0000 - $FFFF RAM\n");
        comments.add_item("CPU 6502", "");
        assert_eq!(
            comments.text(),
            "; A header.\n\nCPU 6502\n$0000 - $FFFF RAM\n"
        );
    }

    #[test]
    fn lines_of_an_item_are_counted_and_joined() {
        let lines = |text: &str| text.lines().map(str::to_string).collect::<Vec<_>>();
        assert_eq!(
            item_count(&lines("KEYPAD 1x1 \\\n ; a comment\n KEYS \"1\"")),
            1
        );
        assert_eq!(item_count(&lines("CPU 6502\nCLOCK 1MHz")), 2);
        assert_eq!(item_count(&lines("KEYPAD \\")), 1, "unfinished");
        assert_eq!(item_count(&lines("; only a comment")), 0);
        assert_eq!(item_text(&lines("A \\\n; x\n  B ; y")), "A B");
        assert_eq!(line_comment("ROM \"a;b.bin\" ; c"), Some((14, "c")));
        assert_eq!(line_comment("ROM \"a;b.bin\""), None);
        assert_eq!(line_with_comment("CPU 6502", "", Some(20)), "CPU 6502");
        assert_eq!(
            line_with_comment("CPU 6502", "the CPU", Some(12)),
            "CPU 6502    ; the CPU"
        );
    }
}
