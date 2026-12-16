//! User interface test window (`sbc-emu --ui-test`).
//!
//! Checks that the graphics libraries work on this computer (decision D1 in
//! `docs/areas.md`): an SDL3 window with OpenGL, Dear ImGui with docking and
//! multi-viewport, and a texture updated in every frame, as the VGA display
//! will need it.

use std::error::Error;

use dear_imgui_rs::{Condition, TextureId};
use glow::HasContext;
use sbc_core::devices::vga;

use crate::cli::UiTestOptions;
use crate::platform::{self, App, PlatformInfo, WindowSettings};

/// Width of the test pattern in pixels (the VGA picture width).
pub const PATTERN_WIDTH: usize = vga::WIDTH;
/// Height of the test pattern in pixels (the VGA picture height).
pub const PATTERN_HEIGHT: usize = vga::HEIGHT;

/// Width of one colour cell of the test pattern: 16 cells fill a row.
const CELL_WIDTH: usize = PATTERN_WIDTH / 16;
/// Height of one colour cell of the test pattern: 16 cells fill a column.
const CELL_HEIGHT: usize = PATTERN_HEIGHT / 16;

/// Builds the RGBA test pattern for the given frame.
///
/// The picture is a 16 × 16 grid of all 256 VGA colours (colour = row × 16 +
/// column) with a white vertical bar that moves one pixel per frame, so a
/// texture that is not updated every frame is easy to spot.
pub fn test_pattern(frame: u64) -> Vec<u8> {
    let bar_x = (frame % PATTERN_WIDTH as u64) as usize;
    let mut pixels = Vec::with_capacity(PATTERN_WIDTH * PATTERN_HEIGHT * 4);
    for y in 0..PATTERN_HEIGHT {
        for x in 0..PATTERN_WIDTH {
            let rgba = if x == bar_x {
                [255, 255, 255, 255]
            } else {
                let color = (y / CELL_HEIGHT) * 16 + x / CELL_WIDTH;
                vga::rgba(color as u8)
            };
            pixels.extend_from_slice(&rgba);
        }
    }
    pixels
}

/// Describes whether a feature is available, for the user.
pub fn availability(available: bool) -> &'static str {
    if available {
        "available"
    } else {
        "NOT available"
    }
}

/// Opens the test window and runs it until it is closed or the requested
/// number of frames has been drawn.
pub fn run(options: UiTestOptions) -> Result<(), Box<dyn Error>> {
    let settings = WindowSettings {
        title: "sbc-emu - user interface test".to_string(),
        size: (1100, 760),
        // The test window does not save its layout.
        geometry: None,
        layout_file: None,
        max_frames: options.max_frames,
    };
    let mut app = UiTestApp {
        state: FrameState {
            frame: 0,
            scale: 2,
            show_demo: true,
            viewports: false,
        },
        texture: None,
    };
    let finished = platform::run(&settings, &mut app)?;
    println!("Frames drawn: {}", finished.frames);
    Ok(())
}

/// The test window as an [`App`].
struct UiTestApp {
    state: FrameState,
    texture: Option<glow::Texture>,
}

impl App for UiTestApp {
    fn start(&mut self, gl: &glow::Context, info: &PlatformInfo) -> Result<(), Box<dyn Error>> {
        println!("SDL video driver: {}", info.video_driver);
        println!("OpenGL: {}", info.opengl);
        println!(
            "Separate desktop windows (multi-viewport): {}",
            availability(info.viewports)
        );
        self.state.viewports = info.viewports;
        // SAFETY: the platform calls `start` with the main OpenGL context current.
        self.texture = Some(unsafe { create_pattern_texture(gl)? });
        Ok(())
    }

    fn frame(&mut self, ui: &dear_imgui_rs::Ui, gl: &glow::Context) -> bool {
        let texture = self.texture.expect("created in start");
        // SAFETY: the platform calls `frame` with the main OpenGL context
        // current, and `texture` belongs to it.
        unsafe { upload_pattern(gl, texture, self.state.frame) };
        build_ui(ui, &mut self.state, texture);
        self.state.frame += 1;
        true
    }

    fn stop(&mut self, gl: &glow::Context) {
        if let Some(texture) = self.texture.take() {
            // SAFETY: the platform calls `stop` with the main OpenGL context
            // current, and it owns `texture`.
            unsafe { gl.delete_texture(texture) };
        }
    }
}

/// State of the test window kept between frames.
struct FrameState {
    frame: u64,
    scale: i32,
    show_demo: bool,
    viewports: bool,
}

/// Builds the windows of one frame.
fn build_ui(ui: &dear_imgui_rs::Ui, state: &mut FrameState, texture: glow::Texture) {
    // The dockspace must come before the windows that can dock into it.
    if let Err(error) = ui.dockspace().build() {
        eprintln!("dockspace failed: {error}");
    }

    ui.window("Check list")
        .size([440.0, 330.0], Condition::FirstUseEver)
        .position([20.0, 40.0], Condition::FirstUseEver)
        .build(|| {
            ui.text_wrapped("Check the following and report the results:");
            ui.separator();
            ui.bullet_text("1. Drag a window by its title bar onto the edge");
            ui.text("   of another window: it docks.");
            ui.bullet_text("2. Drag a window outside the main window:");
            ui.text("   it becomes a separate desktop window.");
            ui.bullet_text("3. Drag it back into the main window: it returns.");
            ui.bullet_text("4. The test pattern shows 16 x 16 colour cells");
            ui.text("   and a white bar moving to the right.");
            ui.bullet_text("5. The test pattern also works in a separate window.");
            ui.separator();
            ui.text(format!(
                "Separate desktop windows: {}",
                availability(state.viewports)
            ));
            ui.text(format!(
                "Frame {}   {:.0} frames/s",
                state.frame,
                ui.io().framerate()
            ));
            ui.checkbox("Show Dear ImGui demo window", &mut state.show_demo);
        });

    ui.window("VGA test pattern")
        .size([700.0, 560.0], Condition::FirstUseEver)
        .position([480.0, 40.0], Condition::FirstUseEver)
        .build(|| {
            ui.slider("Scale", &mut state.scale, 1, 4);
            let scale = state.scale as f32;
            ui.image(
                TextureId::from(texture.0.get()),
                [PATTERN_WIDTH as f32 * scale, PATTERN_HEIGHT as f32 * scale],
            );
        });

    if state.show_demo {
        ui.show_demo_window(&mut state.show_demo);
    }
}

/// Creates the texture for the test pattern.
///
/// # Safety
///
/// The OpenGL context behind `gl` must be current on this thread.
unsafe fn create_pattern_texture(gl: &glow::Context) -> Result<glow::Texture, Box<dyn Error>> {
    let pixels = test_pattern(0);
    // SAFETY: guaranteed by the caller; all arguments describe `pixels` exactly.
    unsafe {
        let texture = gl.create_texture()?;
        gl.bind_texture(glow::TEXTURE_2D, Some(texture));
        // Nearest filtering keeps the pixels sharp when the picture is scaled.
        gl.tex_parameter_i32(
            glow::TEXTURE_2D,
            glow::TEXTURE_MIN_FILTER,
            glow::NEAREST as i32,
        );
        gl.tex_parameter_i32(
            glow::TEXTURE_2D,
            glow::TEXTURE_MAG_FILTER,
            glow::NEAREST as i32,
        );
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            glow::RGBA8 as i32,
            PATTERN_WIDTH as i32,
            PATTERN_HEIGHT as i32,
            0,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(Some(&pixels)),
        );
        gl.bind_texture(glow::TEXTURE_2D, None);
        Ok(texture)
    }
}

/// Replaces the content of the texture with the test pattern of `frame`.
///
/// # Safety
///
/// The OpenGL context behind `gl` must be current on this thread and own
/// `texture`.
unsafe fn upload_pattern(gl: &glow::Context, texture: glow::Texture, frame: u64) {
    let pixels = test_pattern(frame);
    // SAFETY: guaranteed by the caller; all arguments describe `pixels` exactly.
    unsafe {
        gl.bind_texture(glow::TEXTURE_2D, Some(texture));
        gl.tex_sub_image_2d(
            glow::TEXTURE_2D,
            0,
            0,
            0,
            PATTERN_WIDTH as i32,
            PATTERN_HEIGHT as i32,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(Some(&pixels)),
        );
        gl.bind_texture(glow::TEXTURE_2D, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads the RGBA colour of one pixel of a pattern.
    fn pixel(pattern: &[u8], x: usize, y: usize) -> [u8; 4] {
        let offset = (y * PATTERN_WIDTH + x) * 4;
        pattern[offset..offset + 4].try_into().unwrap()
    }

    #[test]
    fn availability_text() {
        assert_eq!(availability(true), "available");
        assert_eq!(availability(false), "NOT available");
    }

    #[test]
    fn pattern_has_the_vga_size() {
        assert_eq!(test_pattern(0).len(), PATTERN_WIDTH * PATTERN_HEIGHT * 4);
    }

    #[test]
    fn pattern_cells_show_all_colours() {
        let pattern = test_pattern(5); // bar at x = 5, away from the sampled pixels
        for color in 0..=255usize {
            let x = (color % 16) * CELL_WIDTH + CELL_WIDTH / 2;
            let y = (color / 16) * CELL_HEIGHT + CELL_HEIGHT / 2;
            assert_eq!(
                pixel(&pattern, x, y),
                vga::rgba(color as u8),
                "colour {color}"
            );
        }
    }

    #[test]
    fn bar_moves_with_the_frame_and_wraps() {
        let white = [255, 255, 255, 255];
        assert_eq!(pixel(&test_pattern(0), 0, 100), white);
        assert_eq!(pixel(&test_pattern(7), 7, 100), white);
        assert_ne!(pixel(&test_pattern(7), 6, 100), white);
        let wrapped = PATTERN_WIDTH as u64 + 3;
        assert_eq!(pixel(&test_pattern(wrapped), 3, 100), white);
    }
}
