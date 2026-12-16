//! The VGA window (specification, section 7.9): the 320 × 240 picture of
//! VGA4, drawn every frame from its video RAM and scaled by an integer
//! factor (`VGA_SCALE`, changeable in the window).

use std::error::Error;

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

/// The window, its texture and the picture of the last frame.
pub struct VgaWindow {
    /// Whether the window is shown.
    pub open: bool,
    key: WindowKey,
    scale: u32,
    texture: Option<glow::Texture>,
    rgba: Vec<u8>,
}

impl VgaWindow {
    /// The window, first at `scale`.
    pub fn new(scale: u32) -> Self {
        Self {
            open: true,
            key: panel::key("vga", "VGA4 (320 x 240)"),
            scale: scale.clamp(1, MAX_VGA_SCALE),
            texture: None,
            rgba: vec![0; WIDTH * HEIGHT * 4],
        }
    }

    /// Its identity in the layout.
    pub fn key(&self) -> &WindowKey {
        &self.key
    }

    /// Creates the texture of the picture.
    ///
    /// # Safety
    ///
    /// The main OpenGL context must be current.
    pub unsafe fn start(&mut self, gl: &glow::Context) -> Result<(), Box<dyn Error>> {
        // SAFETY: guaranteed by the caller.
        self.texture = Some(unsafe { platform::create_texture(gl, WIDTH, HEIGHT)? });
        Ok(())
    }

    /// Deletes the texture.
    ///
    /// # Safety
    ///
    /// The main OpenGL context must be current.
    pub unsafe fn stop(&mut self, gl: &glow::Context) {
        if let Some(texture) = self.texture.take() {
            // SAFETY: guaranteed by the caller; the context owns the texture.
            unsafe { gl.delete_texture(texture) };
        }
    }

    /// Draws the window: the picture is made anew from the video RAM.
    ///
    /// # Safety
    ///
    /// The main OpenGL context must be current.
    pub unsafe fn draw(&mut self, ui: &Ui, gl: &glow::Context, session: &Session) {
        if !self.open {
            return;
        }
        let Self {
            open,
            key,
            scale,
            texture,
            rgba,
        } = self;
        let Some(texture) = *texture else {
            return;
        };
        let Some(vga) = session.machine().bus().vga() else {
            return;
        };
        panel::window(ui, key, open).build(|| {
            ui.set_next_item_width(120.0);
            ui.slider("Scale", scale, 1, MAX_VGA_SCALE);
            vga.render(rgba);
            // SAFETY: guaranteed by the caller of `draw`; `rgba` has the
            // size of the texture.
            unsafe { platform::update_texture(gl, texture, WIDTH, HEIGHT, rgba) };
            platform::sharp_image(ui, texture, picture_size(*scale));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picture_sizes() {
        assert_eq!(picture_size(1), [320.0, 240.0]);
        assert_eq!(picture_size(3), [960.0, 720.0]);
        assert_eq!(picture_size(0), [320.0, 240.0], "at least 1");
        assert_eq!(picture_size(20), [2560.0, 1920.0], "at most 8");
    }
}
