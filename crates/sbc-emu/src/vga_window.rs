//! The VGA window (specification, section 7.9): the 320 × 240 picture of
//! VGA4, drawn from its video RAM when that changed (`Vga::changes`) and
//! scaled by an integer factor (`VGA_SCALE`, changeable in the window).

use dear_imgui_rs::{Ui, WindowKey};
use glow::HasContext;
use sbc_core::config::MAX_VGA_SCALE;
use sbc_core::devices::vga::{HEIGHT, WIDTH};

use crate::panel;
use crate::platform;
use crate::session::Session;

/// Size of the picture on the screen at `scale`.
pub fn picture_size(scale: u32) -> [f32; 2] {
    let scale = scale.clamp(1, MAX_VGA_SCALE) as f32;
    [WIDTH as f32 * scale, HEIGHT as f32 * scale]
}

/// Whether the picture has to be drawn again: the texture holds the
/// picture of `drawn` changes of the video RAM (`None`: nothing yet), the
/// video RAM is at `changes` now.
pub fn needs_drawing(drawn: Option<u64>, changes: u64) -> bool {
    drawn != Some(changes)
}

/// The window, its texture and the picture of the last frame.
pub struct VgaWindow {
    /// Whether the window is shown.
    pub open: bool,
    key: WindowKey,
    scale: u32,
    /// Made when the window is first drawn.
    texture: Option<glow::Texture>,
    /// Why the texture could not be made.
    error: Option<String>,
    rgba: Vec<u8>,
    /// The changes of the video RAM the texture shows.
    drawn: Option<u64>,
}

impl VgaWindow {
    /// The window, first at `scale`.
    pub fn new(scale: u32) -> Self {
        Self {
            open: true,
            key: panel::key("vga", "VGA4 (320 x 240)"),
            scale: scale.clamp(1, MAX_VGA_SCALE),
            texture: None,
            error: None,
            rgba: vec![0; WIDTH * HEIGHT * 4],
            drawn: None,
        }
    }

    /// Its identity in the layout.
    pub fn key(&self) -> &WindowKey {
        &self.key
    }

    /// The picture is drawn again in the next frame, e.g. for a new
    /// machine after a power cycle (its count of changes starts anew).
    pub fn redraw(&mut self) {
        self.drawn = None;
    }

    /// The scale of the picture.
    pub fn scale(&self) -> u32 {
        self.scale
    }

    /// Sets the scale of the picture (1 to [`MAX_VGA_SCALE`]).
    pub fn set_scale(&mut self, scale: u32) {
        self.scale = scale.clamp(1, MAX_VGA_SCALE);
    }

    /// Deletes the texture.
    ///
    /// # Safety
    ///
    /// The main OpenGL context must be current.
    pub unsafe fn stop(&mut self, gl: &glow::Context) {
        self.drawn = None;
        if let Some(texture) = self.texture.take() {
            // SAFETY: guaranteed by the caller; the context owns the texture.
            unsafe { gl.delete_texture(texture) };
        }
    }

    /// Draws the window: the picture is made anew from the video RAM.
    /// Without OpenGL (`gl` is `None`, in tests) the place of the picture
    /// stays empty.
    ///
    /// # Safety
    ///
    /// With `gl`, the main OpenGL context must be current.
    pub unsafe fn draw(&mut self, ui: &Ui, gl: Option<&glow::Context>, session: &Session) {
        if !self.open {
            return;
        }
        if let Some(gl) = gl
            && self.texture.is_none()
            && self.error.is_none()
        {
            // SAFETY: guaranteed by the caller of `draw`.
            match unsafe { platform::create_texture(gl, WIDTH, HEIGHT) } {
                Ok(texture) => self.texture = Some(texture),
                Err(error) => self.error = Some(format!("the picture cannot be shown: {error}")),
            }
        }
        let Self {
            open,
            key,
            scale,
            texture,
            error,
            rgba,
            drawn,
        } = self;
        let Some(vga) = session.machine().bus().vga() else {
            return;
        };
        panel::window(ui, key, open).build(|| {
            if let Some(error) = error {
                ui.text_wrapped(error);
                return;
            }
            ui.set_next_item_width(panel::px(ui, 120.0));
            panel::slider(ui, "Scale", scale, 1, MAX_VGA_SCALE);
            let (Some(gl), Some(texture)) = (gl, *texture) else {
                ui.dummy(picture_size(*scale));
                return;
            };
            if needs_drawing(*drawn, vga.changes()) {
                vga.render(rgba);
                // SAFETY: guaranteed by the caller of `draw`; `rgba` has the
                // size of the texture.
                unsafe { platform::update_texture(gl, texture, WIDTH, HEIGHT, rgba) };
                *drawn = Some(vga.changes());
            }
            platform::sharp_image(ui, texture, picture_size(*scale));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_is_drawn_only_after_a_change() {
        assert!(needs_drawing(None, 0), "nothing drawn yet");
        assert!(!needs_drawing(Some(7), 7));
        assert!(needs_drawing(Some(7), 8));
        let mut window = VgaWindow::new(2);
        window.drawn = Some(3);
        window.redraw();
        assert_eq!(window.drawn, None);
    }

    #[test]
    fn the_scale_stays_in_its_range() {
        let mut window = VgaWindow::new(3);
        assert_eq!(window.scale(), 3);
        window.set_scale(5);
        assert_eq!(window.scale(), 5);
        window.set_scale(0);
        assert_eq!(window.scale(), 1);
        window.set_scale(99);
        assert_eq!(window.scale(), MAX_VGA_SCALE);
    }

    #[test]
    fn picture_sizes() {
        assert_eq!(picture_size(1), [320.0, 240.0]);
        assert_eq!(picture_size(3), [960.0, 720.0]);
        assert_eq!(picture_size(0), [320.0, 240.0], "at least 1");
        assert_eq!(picture_size(20), [2560.0, 1920.0], "at most 8");
    }
}
