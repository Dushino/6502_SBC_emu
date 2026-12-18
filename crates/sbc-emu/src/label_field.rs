//! An input field for an address or a label with a list of the labels that
//! match what was typed (specification, section 9.4): the *Go to* fields
//! and the fields of breakpoints and watchpoints.
//!
//! The search ignores upper and lower case. One typed character finds only
//! a label of exactly that name (so that typing `a` does not list half of
//! the labels, but a label `a` is still found); from two characters on,
//! labels that start with the text or contain it are listed too. At most
//! [`MAX_MATCHES`] are listed. A click on one, or Up / Down and Enter,
//! puts its name into the field; an offset typed after the name
//! (`_CH_PTR+1`) stays.

use dear_imgui_rs::{
    HistoryDirection, InputTextCallback, InputTextCallbackHandler, TextCallbackData, Ui,
    WindowFlags,
};
use sbc_core::formats::Labels;

/// The most labels listed.
pub const MAX_MATCHES: usize = 12;

/// The fewest characters searched for as a part of a name.
pub const MIN_PART: usize = 2;

/// The labels that match a text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Matches {
    /// The labels listed (name, address), best first.
    pub list: Vec<(String, u16)>,
    /// How many more match but are not listed.
    pub more: usize,
}

/// The name part of a typed text: before an offset (`+` or `-`); `None` for
/// a number (`$8400`, `%1010`, `33792`) or nothing.
pub fn name_part(text: &str) -> Option<&str> {
    let text = text.trim();
    if text.is_empty()
        || text.starts_with(['$', '%'])
        || text.starts_with(|c: char| c.is_ascii_digit())
    {
        return None;
    }
    let name = text[..text.find(['+', '-']).unwrap_or(text.len())].trim();
    (!name.is_empty()).then_some(name)
}

/// The text with its name part replaced by `name`; an offset stays.
pub fn with_name(text: &str, name: &str) -> String {
    let text = text.trim();
    match text.find(['+', '-']) {
        Some(at) => format!("{name}{}", &text[at..]),
        None => name.to_string(),
    }
}

/// The labels that match the name part of `text`: exactly (ignoring case),
/// then those starting with it, then those containing it; the last two only
/// from [`MIN_PART`] characters on. Within each group by name.
pub fn search(labels: &Labels, text: &str) -> Matches {
    let Some(name) = name_part(text) else {
        return Matches::default();
    };
    let query = name.to_lowercase();
    let part = query.chars().count() >= MIN_PART;
    let mut found: Vec<(u8, String, &str, u16)> = labels
        .iter()
        .filter_map(|(address, label)| {
            let lower = label.to_lowercase();
            let rank = if lower == query {
                0
            } else if part && lower.starts_with(&query) {
                1
            } else if part && lower.contains(&query) {
                2
            } else {
                return None;
            };
            Some((rank, lower, label, address))
        })
        .collect();
    found.sort();
    let more = found.len().saturating_sub(MAX_MATCHES);
    let list = found
        .into_iter()
        .take(MAX_MATCHES)
        .map(|(_, _, label, address)| (label.to_string(), address))
        .collect();
    Matches { list, more }
}

/// The text with the name written as the label is, if the name is not a
/// label as typed but exactly one label has that name in another case
/// (`_init` → `_INIT`); otherwise `None`.
pub fn fix_case(labels: &Labels, text: &str) -> Option<String> {
    let name = name_part(text)?;
    if labels.address_of(name).is_some() {
        return None;
    }
    let mut same = labels
        .iter()
        .map(|(_, label)| label)
        .filter(|label| label.eq_ignore_ascii_case(name));
    let label = same.next()?;
    same.next().is_none().then(|| with_name(text, label))
}

/// Moves the highlighted match with Up and Down while typing.
struct Highlight<'a> {
    highlight: &'a mut Option<usize>,
    count: usize,
}

impl Highlight<'_> {
    /// One step up or down, around the ends.
    fn step(&mut self, direction: HistoryDirection) {
        if self.count == 0 {
            return;
        }
        *self.highlight = Some(match (*self.highlight, direction) {
            (None, HistoryDirection::Down) => 0,
            (None, HistoryDirection::Up) => self.count - 1,
            (Some(at), HistoryDirection::Down) => (at + 1) % self.count,
            (Some(at), HistoryDirection::Up) => (at + self.count - 1) % self.count,
        });
    }
}

impl InputTextCallbackHandler for Highlight<'_> {
    fn on_history(&mut self, direction: HistoryDirection, _data: TextCallbackData<'_>) {
        self.step(direction);
    }
}

/// A field for an address or a label, with its list of matching labels.
#[derive(Debug, Clone, Default)]
pub struct LabelField {
    /// The text typed.
    pub text: String,
    /// The text the matches were found for.
    searched: String,
    matches: Matches,
    /// The match chosen with Up / Down.
    highlight: Option<usize>,
    /// The list is shown.
    open: bool,
    /// Where the list was in the last frame (top left, bottom right).
    list_rect: Option<([f32; 2], [f32; 2])>,
    /// The width of the field, for the list.
    width: f32,
    /// A name was just taken: no list until the text changes.
    taken: bool,
    /// The field takes the keyboard focus in the next frame.
    refocus: bool,
}

impl LabelField {
    /// Draws the field, `width` pixels wide; returns true when Enter was
    /// pressed. With a match highlighted (Up / Down), Enter takes its name;
    /// a name in the wrong case is corrected (see [`fix_case`]).
    pub fn input(&mut self, ui: &Ui, labels: &Labels, id: &str, hint: &str, width: f32) -> bool {
        if self.searched != self.text {
            self.matches = search(labels, &self.text);
            self.searched = self.text.clone();
            self.highlight = None;
            self.taken = false;
        }
        self.width = width;
        if std::mem::take(&mut self.refocus) {
            ui.set_keyboard_focus_here();
        }
        ui.set_next_item_width(width);
        let count = self.matches.list.len();
        // An address or a label: in the font of the values.
        let values = crate::panel::values_font(ui);
        let entered = ui
            .input_text(id, &mut self.text)
            .hint(hint)
            .enter_returns_true(true)
            .callback_flags(InputTextCallback::HISTORY)
            .callback(Highlight {
                highlight: &mut self.highlight,
                count,
            })
            .build();
        drop(values);
        let active = ui.is_item_active();
        // The list stays while the mouse is over it: a click on it ends the
        // editing of the field first. Dear ImGui's hovering would not tell,
        // as it ignores other windows while the field is the active item.
        let over_list = self
            .list_rect
            .is_some_and(|(min, max)| ui.is_mouse_hovering_rect_with_clip(min, max, false));
        self.open =
            (active || (self.open && over_list)) && !self.taken && !self.matches.list.is_empty();
        if entered {
            if let Some((name, _)) = self.highlight.and_then(|at| self.matches.list.get(at)) {
                self.text = with_name(&self.text, name);
            } else if let Some(fixed) = fix_case(labels, &self.text) {
                self.text = fixed;
            }
            self.take();
        }
        entered
    }

    /// The field takes the keyboard focus in the next frame, e.g. after a
    /// label was chosen, so that Enter uses it.
    pub fn focus(&mut self) {
        self.refocus = true;
    }

    /// The text is final for now: the list closes until it changes.
    fn take(&mut self) {
        self.open = false;
        self.taken = true;
        self.searched = self.text.clone();
    }

    /// Draws the list of matching labels under the row of the field, while
    /// the field is being edited; returns true when one was clicked (its
    /// name is then in the field).
    pub fn draw_list(&mut self, ui: &Ui) -> bool {
        self.list_rect = None;
        if !self.open {
            return false;
        }
        let rows = self.matches.list.len() + usize::from(self.matches.more > 0);
        // The list is short (at most MAX_MATCHES + 1 rows): no scroll bar.
        let height = rows as f32 * ui.text_line_height_with_spacing() + 16.0;
        let mut chosen = None;
        let Self {
            matches,
            highlight,
            width,
            ..
        } = self;
        ui.child_window("##labels")
            .size([width.max(crate::panel::px(ui, 260.0)), height])
            .border(true)
            .flags(WindowFlags::NO_SCROLLBAR)
            .build(|| {
                let _values = crate::panel::values_font(ui);
                for (index, (name, address)) in matches.list.iter().enumerate() {
                    if ui
                        .selectable_config(format!("{name}##{index}"))
                        .selected(*highlight == Some(index))
                        .build()
                    {
                        chosen = Some(name.clone());
                    }
                    ui.same_line_with_spacing(0.0, crate::panel::px(ui, 12.0));
                    ui.text_disabled(format!("${address:04X}"));
                }
                if matches.more > 0 {
                    ui.text_disabled(format!("... {} more: type more letters", matches.more));
                }
            });
        self.list_rect = Some((ui.item_rect_min(), ui.item_rect_max()));
        let Some(name) = chosen else {
            return false;
        };
        self.text = with_name(&self.text, &name);
        self.take();
        true
    }
}

#[cfg(test)]
mod tests {
    use dear_imgui_rs::{Condition, Context, Key, MouseButton};

    use super::*;
    use crate::test_support::{headless_context, imgui_lock};

    fn labels(names: &[(&str, u16)]) -> Labels {
        let mut labels = Labels::new();
        for &(name, address) in names {
            labels.add(name, address);
        }
        labels
    }

    fn names(matches: &Matches) -> Vec<&str> {
        matches.list.iter().map(|(name, _)| name.as_str()).collect()
    }

    #[test]
    fn numbers_are_not_searched() {
        assert_eq!(name_part("$8400"), None);
        assert_eq!(name_part("%1010"), None);
        assert_eq!(name_part("33792"), None);
        assert_eq!(name_part("  "), None);
        assert_eq!(name_part(" _CH_PTR+1"), Some("_CH_PTR"));
        assert_eq!(name_part("TABLE - 2"), Some("TABLE"));
    }

    #[test]
    fn exact_then_prefix_then_part_ignoring_case() {
        let labels = labels(&[
            ("_VGA_INIT", 0x84A5),
            ("_INIT", 0x8678),
            ("init", 0x9000),
            ("_CIO_INIT", 0x8673),
            ("INITIAL", 0x9100),
            ("_MAIN", 0x867D),
        ]);
        let found = search(&labels, "init");
        assert_eq!(
            names(&found),
            ["init", "INITIAL", "_CIO_INIT", "_INIT", "_VGA_INIT"]
        );
        assert_eq!(found.list[3], ("_INIT".to_string(), 0x8678));
        assert_eq!(found.more, 0);
        assert_eq!(
            names(&search(&labels, "_iNi")),
            ["_INIT", "_CIO_INIT", "_VGA_INIT"],
            "upper and lower case; starting with it first"
        );
    }

    #[test]
    fn one_character_finds_only_that_name() {
        let labels = labels(&[("a", 0x10), ("A_LONG", 0x20), ("data", 0x30), ("b", 0x40)]);
        assert_eq!(names(&search(&labels, "a")), ["a"]);
        assert_eq!(names(&search(&labels, "B")), ["b"]);
        assert!(search(&labels, "c").list.is_empty());
        assert_eq!(names(&search(&labels, "a_")), ["A_LONG"]);
    }

    #[test]
    fn the_list_is_limited() {
        let many: Vec<(String, u16)> = (0..30).map(|n| (format!("LOOP{n:02}"), n)).collect();
        let pairs: Vec<(&str, u16)> = many.iter().map(|(name, a)| (name.as_str(), *a)).collect();
        let found = search(&labels(&pairs), "lo");
        assert_eq!(found.list.len(), MAX_MATCHES);
        assert_eq!(found.more, 30 - MAX_MATCHES);
        assert_eq!(found.list[0].0, "LOOP00");
    }

    #[test]
    fn a_chosen_name_keeps_the_offset() {
        assert_eq!(with_name("_ch+1", "_CH_PTR"), "_CH_PTR+1");
        assert_eq!(with_name("tab - 2", "TABLE"), "TABLE- 2");
        assert_eq!(with_name("_ch", "_CH_PTR"), "_CH_PTR");
    }

    #[test]
    fn the_case_is_fixed_when_only_one_label_fits() {
        let labels = labels(&[("_INIT", 1), ("Loop", 2), ("LOOP", 3)]);
        assert_eq!(fix_case(&labels, "_init+2"), Some("_INIT+2".to_string()));
        assert_eq!(fix_case(&labels, "_INIT"), None, "already right");
        assert_eq!(fix_case(&labels, "loop"), None, "two labels fit");
        assert_eq!(fix_case(&labels, "$1234"), None);
        assert_eq!(fix_case(&labels, "nothing"), None);
    }

    #[test]
    fn up_and_down_move_through_the_matches() {
        let mut highlight = None;
        let mut move_to = |direction| {
            let mut handler = Highlight {
                highlight: &mut highlight,
                count: 3,
            };
            handler.step(direction);
            highlight
        };
        assert_eq!(move_to(HistoryDirection::Down), Some(0));
        assert_eq!(move_to(HistoryDirection::Down), Some(1));
        assert_eq!(move_to(HistoryDirection::Up), Some(0));
        assert_eq!(move_to(HistoryDirection::Up), Some(2), "around");
    }

    /// One frame with the field and its list in a window at the top left,
    /// as a panel draws them; returns whether a label was chosen and where
    /// the list is.
    fn frame(
        context: &mut Context,
        field: &mut LabelField,
        labels: &Labels,
    ) -> (bool, Option<[f32; 2]>) {
        let ui = context.frame();
        let mut result = (false, None);
        ui.window("test")
            .position([0.0, 0.0], Condition::Always)
            .size([400.0, 300.0], Condition::Always)
            .flags(WindowFlags::NO_TITLE_BAR | WindowFlags::NO_MOVE | WindowFlags::NO_RESIZE)
            .build(|| {
                field.input(ui, labels, "##field", "Go to", 160.0);
                let chosen = field.draw_list(ui);
                let list = field.open.then(|| ui.item_rect_min());
                result = (chosen, list);
            });
        let _ = context.render_legacy();
        result
    }

    /// A click of the left mouse button at `at`, over three frames; returns
    /// whether a label was chosen in one of them.
    fn click(context: &mut Context, field: &mut LabelField, labels: &Labels, at: [f32; 2]) -> bool {
        context.io_mut().add_mouse_pos_event(at);
        let mut chosen = frame(context, field, labels).0;
        context
            .io_mut()
            .add_mouse_button_event(MouseButton::Left, true);
        chosen |= frame(context, field, labels).0;
        context
            .io_mut()
            .add_mouse_button_event(MouseButton::Left, false);
        chosen |= frame(context, field, labels).0;
        chosen
    }

    #[test]
    fn a_click_on_a_listed_label_takes_it() {
        let _lock = imgui_lock();
        let mut context = headless_context();
        let labels = labels(&[("_IRQ_HANDLER", 0x855A), ("_MAIN", 0x867D)]);
        let mut field = LabelField::default();
        frame(&mut context, &mut field, &labels);
        // Click into the field and type.
        click(&mut context, &mut field, &labels, [40.0, 15.0]);
        context.io_mut().add_input_characters_utf8("IRQ_H");
        frame(&mut context, &mut field, &labels);
        let (_, list) = frame(&mut context, &mut field, &labels);
        assert_eq!(field.text, "IRQ_H");
        let list = list.expect("the list is shown");
        assert_eq!(names(&field.matches), ["_IRQ_HANDLER"]);

        // Click the first line of the list.
        let row = [list[0] + 30.0, list[1] + 8.0 + 7.0];
        assert!(click(&mut context, &mut field, &labels, row), "chosen");
        assert_eq!(field.text, "_IRQ_HANDLER");
        let (_, list) = frame(&mut context, &mut field, &labels);
        assert_eq!(list, None, "the list is closed");
    }

    #[test]
    fn enter_after_a_click_on_the_list_is_taken_by_the_field() {
        let _lock = imgui_lock();
        let mut context = headless_context();
        let labels = labels(&[("main", 0x84FE)]);
        let mut field = LabelField::default();
        // A frame as a panel draws the field: a label clicked in the list
        // gives the field the focus back. Returns whether Enter was pressed
        // in the field, and where the list is.
        let step = |context: &mut Context, field: &mut LabelField| {
            let ui = context.frame();
            let mut result = (false, None);
            ui.window("test")
                .position([0.0, 0.0], Condition::Always)
                .size([400.0, 300.0], Condition::Always)
                .flags(WindowFlags::NO_TITLE_BAR | WindowFlags::NO_MOVE | WindowFlags::NO_RESIZE)
                .build(|| {
                    let entered = field.input(ui, &labels, "##field", "Go to", 160.0);
                    if field.draw_list(ui) {
                        field.focus();
                    }
                    result = (entered, field.open.then(|| ui.item_rect_min()));
                });
            let _ = context.render_legacy();
            result
        };
        step(&mut context, &mut field);
        let mouse = |context: &mut Context, field: &mut LabelField, at: [f32; 2]| {
            context.io_mut().add_mouse_pos_event(at);
            step(context, field);
            for down in [true, false] {
                context
                    .io_mut()
                    .add_mouse_button_event(MouseButton::Left, down);
                step(context, field);
            }
        };
        mouse(&mut context, &mut field, [40.0, 15.0]);
        context.io_mut().add_input_characters_utf8("ma");
        step(&mut context, &mut field);
        let list = step(&mut context, &mut field).1.expect("the list is shown");
        mouse(&mut context, &mut field, [list[0] + 30.0, list[1] + 15.0]);
        assert_eq!(field.text, "main");
        for _ in 0..3 {
            step(&mut context, &mut field);
        }
        context.io_mut().add_key_event(Key::Enter, true);
        let (entered, _) = step(&mut context, &mut field);
        context.io_mut().add_key_event(Key::Enter, false);
        let (later, _) = step(&mut context, &mut field);
        assert!(entered || later, "Enter is the field's");
    }

    /// A key pressed and released, over two frames.
    fn press(context: &mut Context, field: &mut LabelField, labels: &Labels, key: Key) {
        context.io_mut().add_key_event(key, true);
        frame(context, field, labels);
        context.io_mut().add_key_event(key, false);
        frame(context, field, labels);
    }

    #[test]
    fn down_and_enter_take_a_label() {
        let _lock = imgui_lock();
        let mut context = headless_context();
        let labels = labels(&[("_IRQ_HANDLER", 0x855A), ("IRQ_END", 0x8585)]);
        let mut field = LabelField::default();
        frame(&mut context, &mut field, &labels);
        click(&mut context, &mut field, &labels, [40.0, 15.0]);
        context.io_mut().add_input_characters_utf8("irq+1");
        frame(&mut context, &mut field, &labels);
        frame(&mut context, &mut field, &labels);
        assert_eq!(names(&field.matches), ["IRQ_END", "_IRQ_HANDLER"]);
        press(&mut context, &mut field, &labels, Key::DownArrow);
        press(&mut context, &mut field, &labels, Key::DownArrow);
        assert_eq!(field.highlight, Some(1));
        press(&mut context, &mut field, &labels, Key::Enter);
        assert_eq!(field.text, "_IRQ_HANDLER+1", "the offset stays");
        let (_, list) = frame(&mut context, &mut field, &labels);
        assert_eq!(list, None);
    }
}
