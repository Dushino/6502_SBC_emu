//! User interface test window (`sbc-emu --ui-test`).
//!
//! Checks that the graphics libraries work on this computer (decision D1 in
//! `docs/areas.md`): an SDL3 window with OpenGL, Dear ImGui with docking and
//! multi-viewport, and a texture updated in every frame, as the VGA display
//! will need it.

use std::error::Error;
use std::ffi::c_void;

use dear_imgui_rs::{BackendFlags, Condition, ConfigFlags, Context, TextureId};
use dear_imgui_sdl3::Sdl3OpenGl3Backend;
use glow::HasContext;
use sdl3::event::{Event, WindowEvent};
use sdl3::video::{GLProfile, SwapInterval};

use crate::cli::UiTestOptions;

/// Width of the test pattern in pixels (the VGA picture width).
pub const PATTERN_WIDTH: usize = 320;
/// Height of the test pattern in pixels (the VGA picture height).
pub const PATTERN_HEIGHT: usize = 240;

/// Width of one colour cell of the test pattern: 16 cells fill a row.
const CELL_WIDTH: usize = PATTERN_WIDTH / 16;
/// Height of one colour cell of the test pattern: 16 cells fill a column.
const CELL_HEIGHT: usize = PATTERN_HEIGHT / 16;

/// Converts a VGA4 colour byte (`BBGGGRRR`) to RGBA with full opacity.
pub fn bbgggrrr_to_rgba(color: u8) -> [u8; 4] {
    let red = color & 0b111;
    let green = (color >> 3) & 0b111;
    let blue = color >> 6;
    let expand = |value: u8, max: u16| (u16::from(value) * 255 / max) as u8;
    [expand(red, 7), expand(green, 7), expand(blue, 3), 255]
}

/// Builds the RGBA test pattern for the given frame.
///
/// The picture is a 16 × 16 grid of all 256 colours (colour = row × 16 +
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
                bbgggrrr_to_rgba(color as u8)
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
    let sdl = sdl3::init()?;
    let video = sdl.video()?;
    {
        let gl_attr = video.gl_attr();
        gl_attr.set_context_profile(GLProfile::Core);
        gl_attr.set_context_version(3, 2);
        gl_attr.set_depth_size(0);
    }

    let window = video
        .window("sbc-emu - user interface test", 1100, 760)
        .opengl()
        .resizable()
        .build()?;
    let gl_context = window.gl_create_context()?;
    window.gl_make_current(&gl_context)?;
    // VSync limits the frame rate to the display; failing to set it is harmless.
    let _ = video.gl_set_swap_interval(SwapInterval::VSync);

    // SAFETY: the OpenGL context of `window` was made current on this thread above.
    let gl = unsafe {
        glow::Context::from_loader_function(|name| {
            video
                .gl_get_proc_address(name)
                .map(|function| function as *const c_void)
                .unwrap_or(std::ptr::null())
        })
    };

    let mut imgui = Context::create();
    // The test window does not save its layout.
    imgui.set_ini_filename(None::<std::path::PathBuf>)?;
    {
        let io = imgui.io_mut();
        io.set_config_flags(io.config_flags() | ConfigFlags::DOCKING_ENABLE);
    }
    imgui.enable_multi_viewport();

    // SAFETY: `window` and `gl_context` are declared before `imgui` and the
    // backend, so they outlive both; the backend is shut down explicitly below.
    let mut backend =
        unsafe { Sdl3OpenGl3Backend::init(&mut imgui, &window, &gl_context, "#version 150")? };

    let viewports = imgui
        .io()
        .backend_flags()
        .contains(BackendFlags::PLATFORM_HAS_VIEWPORTS);
    println!("SDL video driver: {}", video.current_video_driver());
    // SAFETY: the main OpenGL context is current; these queries only read strings.
    let (gl_version, gl_renderer) = unsafe {
        (
            gl.get_parameter_string(glow::VERSION),
            gl.get_parameter_string(glow::RENDERER),
        )
    };
    println!("OpenGL: {gl_version} ({gl_renderer})");
    println!(
        "Separate desktop windows (multi-viewport): {}",
        availability(viewports)
    );

    // SAFETY: the main OpenGL context is current.
    let texture = unsafe { create_pattern_texture(&gl)? };
    let mut state = FrameState {
        frame: 0,
        scale: 2,
        show_demo: true,
        viewports,
    };

    let mut event_pump = sdl.event_pump()?;
    let result = (|| -> Result<(), Box<dyn Error>> {
        'frames: loop {
            for event in event_pump.poll_iter() {
                backend.process_event(&mut imgui, &event)?;
                match event {
                    Event::Quit { .. } => break 'frames,
                    Event::Window {
                        window_id,
                        win_event: WindowEvent::CloseRequested,
                        ..
                    } if window_id == window.id() => break 'frames,
                    _ => {}
                }
            }

            window.gl_make_current(&gl_context)?;
            // SAFETY: the main OpenGL context is current and `texture` belongs to it.
            unsafe { upload_pattern(&gl, texture, state.frame) };

            backend.new_frame(&mut imgui)?;
            let frame = imgui.begin_frame();
            build_ui(frame.ui(), &mut state, texture);
            let prepared = backend.prepare(frame, || window.gl_make_current(&gl_context))?;

            window.gl_make_current(&gl_context)?;
            let (width, height) = window.size_in_pixels();
            // SAFETY: the main OpenGL context is current.
            unsafe {
                gl.viewport(0, 0, width as i32, height as i32);
                gl.clear_color(0.10, 0.12, 0.15, 1.0);
                gl.clear(glow::COLOR_BUFFER_BIT);
            }
            backend.render_main(prepared)?;
            window.gl_swap_window();

            state.frame += 1;
            if options.max_frames.is_some_and(|max| state.frame >= max) {
                break 'frames;
            }
        }
        Ok(())
    })();

    window.gl_make_current(&gl_context)?;
    // SAFETY: the main OpenGL context is current and owns `texture`.
    unsafe { gl.delete_texture(texture) };
    backend.shutdown(&mut imgui)?;
    println!("Frames drawn: {}", state.frame);
    result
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
    fn palette_extremes() {
        assert_eq!(bbgggrrr_to_rgba(0x00), [0, 0, 0, 255]);
        assert_eq!(bbgggrrr_to_rgba(0xFF), [255, 255, 255, 255]);
    }

    #[test]
    fn palette_components() {
        assert_eq!(bbgggrrr_to_rgba(0b00_000_111), [255, 0, 0, 255]);
        assert_eq!(bbgggrrr_to_rgba(0b00_111_000), [0, 255, 0, 255]);
        assert_eq!(bbgggrrr_to_rgba(0b11_000_000), [0, 0, 255, 255]);
        // Middle values: red 3 of 7, green 4 of 7, blue 1 of 3.
        assert_eq!(bbgggrrr_to_rgba(0b01_100_011), [109, 145, 85, 255]);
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
                bbgggrrr_to_rgba(color as u8),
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
