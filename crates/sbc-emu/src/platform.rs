//! The platform of the user interface (decision D1): an SDL3 window with
//! OpenGL, Dear ImGui with docking and multi-viewport, and the frame loop.
//! The main window and the user interface test window are [`App`]s run by
//! [`run`].

use std::error::Error;
use std::ffi::c_void;
use std::path::PathBuf;

use dear_imgui_rs::{BackendFlags, ConfigFlags, Context, Ui};
use dear_imgui_sdl3::Sdl3OpenGl3Backend;
use glow::HasContext;
use sdl3::event::{Event, WindowEvent};
use sdl3::video::{GLProfile, SwapInterval};

/// How the window is opened.
pub struct WindowSettings {
    /// Title of the main window.
    pub title: String,
    /// Initial size of the main window in screen pixels.
    pub size: (u32, u32),
    /// Where Dear ImGui keeps the window layout; `None` keeps nothing.
    pub layout_file: Option<PathBuf>,
    /// Close the window after this many frames (for automated tests).
    pub max_frames: Option<u64>,
}

/// What the platform offers, for diagnostics.
pub struct PlatformInfo {
    /// The SDL video driver, e.g. `x11`.
    pub video_driver: String,
    /// The OpenGL version and renderer.
    pub opengl: String,
    /// Whether windows can be dragged out as separate desktop windows.
    pub viewports: bool,
}

/// Something drawn in the window, frame by frame.
pub trait App {
    /// The window and OpenGL are ready (e.g. for creating textures).
    fn start(&mut self, _gl: &glow::Context, _info: &PlatformInfo) -> Result<(), Box<dyn Error>> {
        Ok(())
    }

    /// Builds one frame; returns false to close the window.
    fn frame(&mut self, ui: &Ui, gl: &glow::Context) -> bool;

    /// The window is about to close (e.g. for deleting textures).
    fn stop(&mut self, _gl: &glow::Context) {}
}

/// Opens the window and runs `app` until the main window is closed, the
/// app asks to close it or `max_frames` frames are drawn. Returns the
/// number of frames drawn.
pub fn run(settings: &WindowSettings, app: &mut dyn App) -> Result<u64, Box<dyn Error>> {
    let sdl = sdl3::init()?;
    let video = sdl.video()?;
    {
        let gl_attr = video.gl_attr();
        gl_attr.set_context_profile(GLProfile::Core);
        gl_attr.set_context_version(3, 2);
        gl_attr.set_depth_size(0);
    }

    let window = video
        .window(&settings.title, settings.size.0, settings.size.1)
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
    imgui.set_ini_filename(settings.layout_file.clone())?;
    {
        let io = imgui.io_mut();
        io.set_config_flags(io.config_flags() | ConfigFlags::DOCKING_ENABLE);
    }
    imgui.enable_multi_viewport();

    // SAFETY: `window` and `gl_context` are declared before `imgui` and the
    // backend, so they outlive both; the backend is shut down explicitly below.
    let mut backend =
        unsafe { Sdl3OpenGl3Backend::init(&mut imgui, &window, &gl_context, "#version 150")? };

    // SAFETY: the main OpenGL context is current; these queries only read strings.
    let opengl = unsafe {
        format!(
            "{} ({})",
            gl.get_parameter_string(glow::VERSION),
            gl.get_parameter_string(glow::RENDERER)
        )
    };
    let info = PlatformInfo {
        video_driver: video.current_video_driver().to_string(),
        opengl,
        viewports: imgui
            .io()
            .backend_flags()
            .contains(BackendFlags::PLATFORM_HAS_VIEWPORTS),
    };
    app.start(&gl, &info)?;

    let mut event_pump = sdl.event_pump()?;
    let mut frames = 0;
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
            backend.new_frame(&mut imgui)?;
            let frame = imgui.begin_frame();
            let keep_open = app.frame(frame.ui(), &gl);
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

            frames += 1;
            if !keep_open || settings.max_frames.is_some_and(|max| frames >= max) {
                break 'frames;
            }
        }
        Ok(())
    })();

    window.gl_make_current(&gl_context)?;
    app.stop(&gl);
    backend.shutdown(&mut imgui)?;
    result.map(|()| frames)
}
