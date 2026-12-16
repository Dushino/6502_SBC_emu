//! Pin points in the windows of the devices (specification, section 9.2):
//! a frame around a watched pin and the context menu (right click) that
//! sets which changes of the pin stop the program.

use dear_imgui_rs::Ui;
use sbc_core::bus::ItemId;
use sbc_core::debugger::{Edge, PinPoints};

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

/// A choice in the menu of a pin: stop on changes `edge`, or (`None`) no
/// longer stop on the pin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchRequest {
    /// The name of the pin, e.g. `PA3`.
    pub pin: String,
    /// The changes that stop the program from now on.
    pub edge: Option<Edge>,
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

/// The line of the tooltip of a pin about its point.
pub fn tooltip_line(watch: Option<Watch>) -> String {
    match watch {
        None => "Right-click to stop the program when it changes".to_string(),
        Some(Watch {
            edge,
            enabled: true,
        }) => format!("Stops the program on {}", edge_phrase(edge)),
        Some(Watch {
            edge,
            enabled: false,
        }) => format!("Would stop the program on {} (disabled)", edge_phrase(edge)),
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

/// The context menu of the last item, the pin `pin` with the point
/// `watch`; returns the choice.
pub fn context_menu(ui: &Ui, pin: &str, watch: Option<Watch>) -> Option<WatchRequest> {
    let _popup = ui.begin_popup_context_item_with_label(Some(&format!("pin menu {pin}")))?;
    ui.text_disabled(format!("Pin {pin}"));
    ui.separator();
    let mut chosen = None;
    for edge in Edge::ALL {
        let selected = watch.is_some_and(|watch| watch.enabled && watch.edge == edge);
        if ui.menu_item_enabled_selected_no_shortcut(menu_label(pin, edge), selected, true) {
            chosen = Some(Some(edge));
        }
    }
    if ui.menu_item_enabled_selected_no_shortcut("Do not stop", false, watch.is_some()) {
        chosen = Some(None);
    }
    chosen.map(|edge| WatchRequest {
        pin: pin.to_string(),
        edge,
    })
}

/// A ring of `radius` around `center` (the level dot of a pin) if the pin
/// is watched.
pub fn draw_ring(ui: &Ui, center: [f32; 2], radius: f32, watch: Option<Watch>) {
    if let Some(watch) = watch {
        ui.with_window_draw_list(|draw| {
            draw.add_circle(center, radius, marker_color(watch))
                .thickness(2.0)
                .build();
        });
    }
}

/// A frame around the last item if the pin is watched.
pub fn draw_frame(ui: &Ui, watch: Option<Watch>) {
    if let Some(watch) = watch {
        let [left, top] = ui.item_rect_min();
        let [right, bottom] = ui.item_rect_max();
        ui.with_window_draw_list(|draw| {
            draw.add_rect(
                [left - 2.0, top - 1.0],
                [right + 2.0, bottom + 1.0],
                marker_color(watch),
            )
            .thickness(2.0)
            .build();
        });
    }
}

/// Carries out a choice in the menu of a pin of the device added as
/// `item`.
pub fn apply(session: &mut Session, item: ItemId, request: &WatchRequest) {
    // The windows name the pins as the devices do (checked by the tests),
    // so the point is always found.
    let _ = session.set_pin_point(item, &request.pin, request.edge);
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
        assert_eq!(
            tooltip_line(Some(watch)),
            "Stops the program on a falling edge"
        );
        assert_eq!(marker_color(watch), [1.0, 0.3, 0.3, 1.0]);
        points.set_enabled(id, false);
        let watch = watch_at(&points, via, "PB0").unwrap();
        assert_eq!(
            tooltip_line(Some(watch)),
            "Would stop the program on a falling edge (disabled)"
        );
        assert_ne!(marker_color(watch), [1.0, 0.3, 0.3, 1.0]);
        assert_eq!(
            tooltip_line(None),
            "Right-click to stop the program when it changes"
        );
    }

    /// What one frame of [`frame`] showed and chose.
    #[derive(Default)]
    struct Shown {
        /// Where the button of pin `PA0` and the text of `IRQ` are.
        rects: [[f32; 2]; 2],
        /// The top left corner of the open menu, if any.
        menu: Option<[f32; 2]>,
        chosen: Option<WatchRequest>,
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
                shown.chosen = context_menu(ui, "PA0", None);
                ui.text("IRQ: inactive");
                shown.rects[1] = ui.item_rect_min();
                let watch = Some(Watch {
                    edge: Edge::Rising,
                    enabled: true,
                });
                shown.chosen = context_menu(ui, "IRQ", watch).or(shown.chosen.take());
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
    /// stop) of a menu at `menu`: under the title and the separator, one
    /// line and the spacing per item.
    fn menu_item(menu: [f32; 2], index: usize) -> [f32; 2] {
        [menu[0] + 30.0, menu[1] + 30.0 + 17.0 * index as f32 + 6.0]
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
            Some(WatchRequest {
                pin: "PA0".to_string(),
                edge: Some(Edge::Falling)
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
            Some(WatchRequest {
                pin: "IRQ".to_string(),
                edge: None
            }),
            "do not stop"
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
