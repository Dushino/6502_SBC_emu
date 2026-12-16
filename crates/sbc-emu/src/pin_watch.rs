//! Pin points and the logic analyser in the windows of the devices
//! (specification, sections 9.2 and 9.6): a frame around a watched or
//! recorded pin and the context menu (right click) that sets which changes
//! of the pin stop the program and whether the analyser records it.

use dear_imgui_rs::Ui;
use sbc_core::bus::ItemId;
use sbc_core::debugger::{Debugger, Edge, PinPoints};

use crate::session::Session;

/// A pin point at a pin, as the windows show it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Watch {
    /// The changes that stop the program.
    pub edge: Edge,
    /// A disabled point does not stop the program.
    pub enabled: bool,
}

/// The point at `pin` of the device added as `item`, if any.
pub fn watch_at(points: &PinPoints, item: ItemId, pin: &str) -> Option<Watch> {
    points.at(item, pin).map(|point| Watch {
        edge: point.edge,
        enabled: point.enabled,
    })
}

/// What is set at a pin: a pin point, and whether the logic analyser
/// records it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PinMarks {
    /// The pin point, if any.
    pub point: Option<Watch>,
    /// The pin is a channel of the logic analyser.
    pub recorded: bool,
}

/// What is set at `pin` of the device added as `item`.
pub fn marks_at(debugger: &Debugger, item: ItemId, pin: &str) -> PinMarks {
    PinMarks {
        point: watch_at(debugger.pin_points(), item, pin),
        recorded: debugger
            .analyzer()
            .channels()
            .iter()
            .any(|channel| channel.item == item && channel.pin == pin),
    }
}

/// A choice in the menu of a pin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuChoice {
    /// Stop on changes `edge`, or (`None`) no longer stop on the pin.
    Stop(Option<Edge>),
    /// Record the pin in the logic analyser, or no longer.
    Record(bool),
}

/// A choice in the menu of the pin `pin`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinRequest {
    /// The name of the pin, e.g. `PA3`.
    pub pin: String,
    /// What to do.
    pub choice: MenuChoice,
}

/// The menu item that stops on `edge` of pin `pin`; an `IRQ` output is
/// active low, which the items say.
pub fn menu_label(pin: &str, edge: Edge) -> &'static str {
    match (edge, pin.starts_with("IRQ")) {
        (Edge::Rising, false) => "Stop on rising edge",
        (Edge::Rising, true) => "Stop on rising edge (becomes inactive)",
        (Edge::Falling, false) => "Stop on falling edge",
        (Edge::Falling, true) => "Stop on falling edge (becomes active)",
        (Edge::Any, _) => "Stop on any change",
    }
}

/// The changes `edge` in a sentence, e.g. `a rising edge`.
fn edge_phrase(edge: Edge) -> &'static str {
    match edge {
        Edge::Rising => "a rising edge",
        Edge::Falling => "a falling edge",
        Edge::Any => "any change",
    }
}

/// The lines of the tooltip of a pin about its point and the analyser.
pub fn tooltip_line(marks: PinMarks) -> String {
    let point = match marks.point {
        None if marks.recorded => "Right-click to stop the program when it changes".to_string(),
        None => "Right-click to stop the program when it changes, or to record it".to_string(),
        Some(Watch {
            edge,
            enabled: true,
        }) => format!("Stops the program on {}", edge_phrase(edge)),
        Some(Watch {
            edge,
            enabled: false,
        }) => format!("Would stop the program on {} (disabled)", edge_phrase(edge)),
    };
    if marks.recorded {
        format!("{point}\nRecorded by the logic analyser")
    } else {
        point
    }
}

/// The colour of the frame around a watched pin: red while the point
/// stops the program, grey while it is disabled.
pub fn marker_color(watch: Watch) -> [f32; 4] {
    if watch.enabled {
        [1.0, 0.3, 0.3, 1.0]
    } else {
        [0.55, 0.55, 0.6, 1.0]
    }
}

/// The colour of the mark of a pin recorded by the logic analyser.
pub const RECORDED_COLOR: [f32; 4] = [0.3, 0.85, 0.95, 1.0];

/// The menu item that records the pin in the logic analyser.
pub const RECORD_LABEL: &str = "Record in analyser";

/// The context menu of the last item, the pin `pin` with `marks`; returns
/// the choice.
pub fn context_menu(ui: &Ui, pin: &str, marks: PinMarks) -> Option<PinRequest> {
    let _popup = ui.begin_popup_context_item_with_label(Some(&format!("pin menu {pin}")))?;
    ui.text_disabled(format!("Pin {pin}"));
    ui.separator();
    let watch = marks.point;
    let mut chosen = None;
    for edge in Edge::ALL {
        let selected = watch.is_some_and(|watch| watch.enabled && watch.edge == edge);
        if ui.menu_item_enabled_selected_no_shortcut(menu_label(pin, edge), selected, true) {
            chosen = Some(MenuChoice::Stop(Some(edge)));
        }
    }
    if ui.menu_item_enabled_selected_no_shortcut("Do not stop", false, watch.is_some()) {
        chosen = Some(MenuChoice::Stop(None));
    }
    ui.separator();
    if ui.menu_item_enabled_selected_no_shortcut(RECORD_LABEL, marks.recorded, true) {
        chosen = Some(MenuChoice::Record(!marks.recorded));
    }
    chosen.map(|choice| PinRequest {
        pin: pin.to_string(),
        choice,
    })
}

/// A ring of `radius` around `center` (the level dot of a pin) if the pin
/// is watched, and one a little larger if it is recorded.
pub fn draw_ring(ui: &Ui, center: [f32; 2], radius: f32, marks: PinMarks) {
    ui.with_window_draw_list(|draw| {
        if let Some(watch) = marks.point {
            draw.add_circle(center, radius, marker_color(watch))
                .thickness(2.0)
                .build();
        }
        if marks.recorded {
            draw.add_circle(center, radius + 3.0, RECORDED_COLOR)
                .thickness(1.5)
                .build();
        }
    });
}

/// A frame around the last item if the pin is watched, and one a little
/// larger if it is recorded.
pub fn draw_frame(ui: &Ui, marks: PinMarks) {
    let [left, top] = ui.item_rect_min();
    let [right, bottom] = ui.item_rect_max();
    ui.with_window_draw_list(|draw| {
        if let Some(watch) = marks.point {
            draw.add_rect(
                [left - 2.0, top - 1.0],
                [right + 2.0, bottom + 1.0],
                marker_color(watch),
            )
            .thickness(2.0)
            .build();
        }
        if marks.recorded {
            draw.add_rect(
                [left - 4.0, top - 3.0],
                [right + 4.0, bottom + 3.0],
                RECORDED_COLOR,
            )
            .thickness(1.5)
            .build();
        }
    });
}

/// Carries out a choice in the menu of a pin of the device added as
/// `item`.
pub fn apply(session: &mut Session, item: ItemId, request: &PinRequest) {
    // The windows name the pins as the devices do (checked by the tests),
    // so the point and the channel are always found.
    let _ = match request.choice {
        MenuChoice::Stop(edge) => session.set_pin_point(item, &request.pin, edge).map(|_| ()),
        MenuChoice::Record(on) => session.record_pin(item, &request.pin, on),
    };
}

#[cfg(test)]
mod tests {
    use dear_imgui_rs::{Condition, Context, MouseButton, WindowFlags};
    use sbc_core::address::AddressRange;
    use sbc_core::bus::BusBuilder;
    use sbc_core::devices::Via;

    use super::*;
    use crate::test_support::{headless_context, imgui_lock};

    #[test]
    fn a_point_as_the_windows_show_it() {
        let mut builder = BusBuilder::new();
        let via = builder.add_device(
            AddressRange::new(0x8000, 0x800F).unwrap(),
            Box::new(Via::new()),
        );
        let bus = builder.build().unwrap();
        let mut points = PinPoints::new();
        assert_eq!(watch_at(&points, via, "PB0"), None);
        let id = points.add(&bus, via, "PB0", Edge::Falling).unwrap();
        let watch = watch_at(&points, via, "PB0").unwrap();
        assert_eq!(
            watch,
            Watch {
                edge: Edge::Falling,
                enabled: true
            }
        );
        let marks = |point| PinMarks {
            point,
            recorded: false,
        };
        assert_eq!(
            tooltip_line(marks(Some(watch))),
            "Stops the program on a falling edge"
        );
        assert_eq!(marker_color(watch), [1.0, 0.3, 0.3, 1.0]);
        points.set_enabled(id, false);
        let watch = watch_at(&points, via, "PB0").unwrap();
        assert_eq!(
            tooltip_line(marks(Some(watch))),
            "Would stop the program on a falling edge (disabled)"
        );
        assert_ne!(marker_color(watch), [1.0, 0.3, 0.3, 1.0]);
        assert_eq!(
            tooltip_line(marks(None)),
            "Right-click to stop the program when it changes, or to record it"
        );
        assert_eq!(
            tooltip_line(PinMarks {
                point: Some(watch),
                recorded: true
            }),
            "Would stop the program on a falling edge (disabled)\nRecorded by the logic analyser"
        );
    }

    /// What one frame of [`frame`] showed and chose.
    #[derive(Default)]
    struct Shown {
        /// Where the button of pin `PA0` and the text of `IRQ` are.
        rects: [[f32; 2]; 2],
        /// The top left corner of the open menu, if any.
        menu: Option<[f32; 2]>,
        chosen: Option<PinRequest>,
    }

    /// One frame with a pin as the port tables draw it (`PA0`, not watched)
    /// and an IRQ output as text (`IRQ`, watched on rising edges).
    fn frame(context: &mut Context) -> Shown {
        let ui = context.frame();
        let mut shown = Shown::default();
        ui.window("test")
            .position([0.0, 0.0], Condition::Always)
            .size([400.0, 300.0], Condition::Always)
            .flags(WindowFlags::NO_TITLE_BAR | WindowFlags::NO_MOVE | WindowFlags::NO_RESIZE)
            .build(|| {
                ui.invisible_button("##PA0", [30.0, 15.0]);
                shown.rects[0] = ui.item_rect_min();
                shown.chosen = context_menu(ui, "PA0", PinMarks::default());
                ui.text("IRQ: inactive");
                shown.rects[1] = ui.item_rect_min();
                let marks = PinMarks {
                    point: Some(Watch {
                        edge: Edge::Rising,
                        enabled: true,
                    }),
                    recorded: true,
                };
                shown.chosen = context_menu(ui, "IRQ", marks).or(shown.chosen.take());
                for pin in ["PA0", "IRQ"] {
                    // Appends nothing to the open menu; only finds it.
                    if let Some(_menu) = ui.begin_popup(format!("pin menu {pin}")) {
                        shown.menu = Some(ui.window_pos());
                    }
                }
            });
        let _ = context.render_legacy();
        shown
    }

    /// A click of `button` at `at`, over three frames; returns the last
    /// frame and what was chosen in any of them.
    fn click(context: &mut Context, button: MouseButton, at: [f32; 2]) -> Shown {
        context.io_mut().add_mouse_pos_event(at);
        let mut chosen = frame(context).chosen;
        context.io_mut().add_mouse_button_event(button, true);
        chosen = frame(context).chosen.or(chosen);
        context.io_mut().add_mouse_button_event(button, false);
        let mut shown = frame(context);
        shown.chosen = shown.chosen.or(chosen);
        shown
    }

    /// The middle of menu item `index` (0: rising edge, ..., 3: do not
    /// stop, 4: record) of a menu at `menu`: under the title and the
    /// separator, one line and the spacing per item, and the separator
    /// before the last one.
    fn menu_item(menu: [f32; 2], index: usize) -> [f32; 2] {
        let separator = if index >= 4 { 4.0 } else { 0.0 };
        [
            menu[0] + 30.0,
            menu[1] + 30.0 + 17.0 * index as f32 + separator + 6.0,
        ]
    }

    #[test]
    fn a_right_click_opens_the_menu_of_a_pin() {
        let _lock = imgui_lock();
        let mut context = headless_context();
        let rects = frame(&mut context).rects;

        // On the button of a pin.
        let on_pin = [rects[0][0] + 15.0, rects[0][1] + 7.0];
        let shown = click(&mut context, MouseButton::Right, on_pin);
        let menu = shown.menu.expect("the menu of PA0 is open");
        assert_eq!(shown.chosen, None);
        let shown = click(&mut context, MouseButton::Left, menu_item(menu, 1));
        assert_eq!(
            shown.chosen,
            Some(PinRequest {
                pin: "PA0".to_string(),
                choice: MenuChoice::Stop(Some(Edge::Falling))
            })
        );
        assert_eq!(shown.menu, None, "closed");

        // On text, which has no identity of its own.
        let on_irq = [rects[1][0] + 10.0, rects[1][1] + 6.0];
        let menu = click(&mut context, MouseButton::Right, on_irq)
            .menu
            .expect("the menu of IRQ is open");
        let shown = click(&mut context, MouseButton::Left, menu_item(menu, 3));
        assert_eq!(
            shown.chosen,
            Some(PinRequest {
                pin: "IRQ".to_string(),
                choice: MenuChoice::Stop(None)
            }),
            "do not stop"
        );

        // Recording: IRQ is recorded, so the item ends it; PA0 is not.
        let menu = click(&mut context, MouseButton::Right, on_irq)
            .menu
            .expect("the menu of IRQ is open");
        let shown = click(&mut context, MouseButton::Left, menu_item(menu, 4));
        assert_eq!(
            shown.chosen,
            Some(PinRequest {
                pin: "IRQ".to_string(),
                choice: MenuChoice::Record(false)
            })
        );
        let menu = click(&mut context, MouseButton::Right, on_pin)
            .menu
            .expect("the menu of PA0 is open");
        let shown = click(&mut context, MouseButton::Left, menu_item(menu, 4));
        assert_eq!(
            shown.chosen,
            Some(PinRequest {
                pin: "PA0".to_string(),
                choice: MenuChoice::Record(true)
            })
        );
    }

    #[test]
    fn menu_labels() {
        let labels = |pin| -> Vec<&str> {
            Edge::ALL
                .into_iter()
                .map(|edge| menu_label(pin, edge))
                .collect()
        };
        assert_eq!(
            labels("PA0"),
            [
                "Stop on rising edge",
                "Stop on falling edge",
                "Stop on any change"
            ]
        );
        assert_eq!(
            labels("IRQB"),
            [
                "Stop on rising edge (becomes inactive)",
                "Stop on falling edge (becomes active)",
                "Stop on any change"
            ]
        );
    }
}
