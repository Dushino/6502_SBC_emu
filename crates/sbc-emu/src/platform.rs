//! The platform of the user interface (decision D1): an SDL3 window with
//! OpenGL, Dear ImGui with docking and multi-viewport, and the frame loop.
//! The main window and the user interface test window are [`App`]s run by
//! [`run`].

use std::error::Error;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use dear_imgui_rs::{
    BackendFlags, ConfigFlags, Context, FontId, FontSource, MouseButton, Style, TextureId, Ui,
};
use dear_imgui_sdl3::Sdl3OpenGl3Backend;
use glow::HasContext;
use sdl3::VideoSubsystem;
use sdl3::event::{Event, WindowEvent};
use sdl3::video::{GLProfile, SwapInterval, SystemTheme};

use crate::fonts::{DEFAULT_FONT_SIZE, FontSettings, TextFont};
use crate::layout::{ScreenArea, WindowGeometry};
use crate::panel;
use crate::theme::{self, GtkWatcher, Scheme};

/// The smallest size of a panel that is not docked, in screen pixels, so
/// that it cannot be made too small to use.
pub const PANEL_MIN_SIZE: [f32; 2] = [320.0, 120.0];

/// How long after the start other desktop windows of the program may not
/// keep the keyboard focus (see [`StartupFocus`]).
pub const STARTUP_FOCUS_TIME: Duration = Duration::from_secs(2);

/// What matters for the keyboard focus at the start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusEvent {
    /// Another desktop window of the program got the focus.
    OtherWindowFocused,
    /// The user pressed a key or a mouse button.
    UserInput,
}

/// Keeps the keyboard focus on the main window while the desktop windows of
/// dragged-out panels appear at the start, so that e.g. Alt+F4 closes the
/// program and not a panel (found by the author). Dear ImGui asks for
/// these windows not to be focused, but on X11 (Xfce) the window manager
/// focuses them anyway, one after another. The main window takes the focus
/// back until [`STARTUP_FOCUS_TIME`] has passed or the user pressed a key or
/// a mouse button.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupFocus {
    active: bool,
}

impl Default for StartupFocus {
    fn default() -> Self {
        Self { active: true }
    }
}

impl StartupFocus {
    /// Whether the main window must take the focus back after `event`,
    /// which came `elapsed` after the start.
    pub fn take_back(&mut self, event: FocusEvent, elapsed: Duration) -> bool {
        if elapsed >= STARTUP_FOCUS_TIME || event == FocusEvent::UserInput {
            self.active = false;
        }
        self.active && event == FocusEvent::OtherWindowFocused
    }
}

/// The event as far as [`StartupFocus`] is concerned; `main` is the id of
/// the main window.
fn focus_event(event: &Event, main: u32) -> Option<FocusEvent> {
    match event {
        Event::Window {
            window_id,
            win_event: WindowEvent::FocusGained,
            ..
        } if *window_id != main => Some(FocusEvent::OtherWindowFocused),
        Event::KeyDown { .. } | Event::MouseButtonDown { .. } => Some(FocusEvent::UserInput),
        _ => None,
    }
}

/// How the window is opened.
pub struct WindowSettings {
    /// Title of the main window.
    pub title: String,
    /// Initial size of the main window in screen pixels.
    pub size: (u32, u32),
    /// Position and size of the main window saved at the last start; its
    /// position is used only if it lies on a screen.
    pub geometry: Option<WindowGeometry>,
    /// The settings of Dear ImGui to start with (the panels and their
    /// docking, in its INI format); empty: none.
    pub layout: String,
    /// Close the window after this many frames (for automated tests).
    pub max_frames: Option<u64>,
    /// Save the main window's picture of the last frame of `max_frames`
    /// into this file (PPM), for checking the drawing without a screen.
    pub screenshot: Option<PathBuf>,
    /// The font and its size at the start.
    pub font: FontSettings,
}

/// Creates an RGBA texture of `width` × `height` pixels with sharp
/// (nearest) scaling, for pictures such as the VGA display.
///
/// # Safety
///
/// The OpenGL context behind `gl` must be current on this thread.
pub unsafe fn create_texture(
    gl: &glow::Context,
    width: usize,
    height: usize,
) -> Result<glow::Texture, Box<dyn Error>> {
    let pixels = vec![0u8; width * height * 4];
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
            width as i32,
            height as i32,
            0,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(Some(&pixels)),
        );
        gl.bind_texture(glow::TEXTURE_2D, None);
        Ok(texture)
    }
}

/// Draws a texture made by [`create_texture`] at `size`, with sharp
/// pixels: the OpenGL renderer samples textures through a sampler object
/// of its own (linear), which overrides the texture's filter, so the
/// nearest sampler is chosen for the picture and the linear one again
/// after it.
pub fn sharp_image(ui: &Ui, texture: glow::Texture, size: [f32; 2]) {
    ui.with_window_draw_list(|draw| draw.set_sampler_nearest());
    ui.image(TextureId::from(texture.0.get()), size);
    ui.with_window_draw_list(|draw| draw.set_sampler_linear());
}

/// Replaces the content of a texture made by [`create_texture`] with RGBA
/// pixels, row by row from the top.
///
/// # Safety
///
/// The OpenGL context behind `gl` must be current on this thread and own
/// `texture`; `rgba` must have `width × height × 4` bytes.
pub unsafe fn update_texture(
    gl: &glow::Context,
    texture: glow::Texture,
    width: usize,
    height: usize,
    rgba: &[u8],
) {
    // SAFETY: guaranteed by the caller; all arguments describe `rgba` exactly.
    unsafe {
        gl.bind_texture(glow::TEXTURE_2D, Some(texture));
        gl.tex_sub_image_2d(
            glow::TEXTURE_2D,
            0,
            0,
            0,
            width as i32,
            height as i32,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(Some(rgba)),
        );
        gl.bind_texture(glow::TEXTURE_2D, None);
    }
}

/// A picture as a binary PPM file (`P6`), from RGB rows stored bottom row
/// first as OpenGL reads them.
pub fn ppm(width: usize, height: usize, rgb_bottom_up: &[u8]) -> Vec<u8> {
    let mut file = format!("P6\n{width} {height}\n255\n").into_bytes();
    for row in rgb_bottom_up.chunks_exact(width * 3).rev() {
        file.extend_from_slice(row);
    }
    file
}

/// Reads the main window's picture and saves it as PPM.
///
/// # Safety
///
/// The OpenGL context of the main window must be current.
unsafe fn save_screenshot(
    gl: &glow::Context,
    width: u32,
    height: u32,
    file: &std::path::Path,
) -> Result<(), Box<dyn Error>> {
    let (width, height) = (width as usize, height as usize);
    let mut pixels = vec![0; width * height * 3];
    // SAFETY: guaranteed by the caller; `pixels` holds exactly the area read.
    unsafe {
        gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
        gl.read_pixels(
            0,
            0,
            width as i32,
            height as i32,
            glow::RGB,
            glow::UNSIGNED_BYTE,
            glow::PixelPackData::Slice(Some(&mut pixels)),
        );
    }
    std::fs::write(file, ppm(width, height, &pixels))?;
    Ok(())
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

/// How the window ended.
pub struct Finished {
    /// Frames drawn.
    pub frames: u64,
    /// Position and size of the main window when it closed; `None` if it
    /// was minimised.
    pub geometry: Option<WindowGeometry>,
    /// The settings of Dear ImGui when the window closed (INI format).
    pub layout: String,
}

/// The mouse buttons Dear ImGui uses, with their bits in SDL's button
/// flags.
const MOUSE_BUTTONS: [(MouseButton, u32); 3] = [
    (MouseButton::Left, sdl3::sys::mouse::SDL_BUTTON_LMASK.0),
    (MouseButton::Right, sdl3::sys::mouse::SDL_BUTTON_RMASK.0),
    (MouseButton::Middle, sdl3::sys::mouse::SDL_BUTTON_MMASK.0),
];

/// The video drivers whose global mouse state is the real one of the
/// desktop (the same list as Dear ImGui's SDL3 backend uses).
const GLOBAL_MOUSE_DRIVERS: [&str; 3] = ["x11", "windows", "cocoa"];

/// The buttons that Dear ImGui holds (`held`, by [`MOUSE_BUTTONS`]) but
/// that are up on the desktop (`desktop`, SDL's button flags): their
/// release was lost, e.g. while a window dragged out of the main window
/// took over the pointer.
pub fn lost_releases(held: [bool; 3], desktop: u32) -> Vec<MouseButton> {
    MOUSE_BUTTONS
        .iter()
        .zip(held)
        .filter(|((_, mask), held)| *held && desktop & mask == 0)
        .map(|((button, _), _)| *button)
        .collect()
}

/// Gives Dear ImGui the release of every button it holds that is up on the
/// desktop (`desktop`, SDL's button flags): the desktop (X11) decides
/// whether a button is held, so that a lost release cannot leave a window
/// following the mouse.
pub fn release_lost_buttons(imgui: &mut Context, desktop: u32) {
    let held = MOUSE_BUTTONS.map(|(button, _)| imgui.io().mouse_down(button));
    for button in lost_releases(held, desktop) {
        imgui.io_mut().add_mouse_button_event(button, false);
    }
}

/// The usable area of a screen (without e.g. the desktop's panels).
fn usable_area(display: &sdl3::video::Display) -> Option<ScreenArea> {
    display.get_usable_bounds().ok().map(|bounds| ScreenArea {
        x: bounds.x(),
        y: bounds.y(),
        width: bounds.width(),
        height: bounds.height(),
    })
}

/// The usable areas of all screens.
fn screens(video: &VideoSubsystem) -> Vec<ScreenArea> {
    video
        .displays()
        .unwrap_or_default()
        .iter()
        .filter_map(usable_area)
        .collect()
}

/// The usable area of the primary screen.
fn primary_screen(video: &VideoSubsystem) -> Option<ScreenArea> {
    video
        .get_primary_display()
        .ok()
        .and_then(|display| usable_area(&display))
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

    /// A new font or size, asked for after a frame; it is loaded before
    /// the next one.
    fn font_request(&mut self) -> Option<FontSettings> {
        None
    }

    /// Tells whether the fonts of the start or of the last request could
    /// be loaded (if not, the built-in font is used for the values, the
    /// font of the values for the texts).
    fn font_loaded(&mut self, _loaded: FontsLoaded) {}

    /// The colour scheme of the next frame, asked for before it; `system`
    /// gives the scheme of the desktop (ask it only if needed: it may
    /// start a thread).
    fn scheme(&mut self, _system: &mut dyn FnMut() -> Scheme) -> Scheme {
        Scheme::Dark
    }

    /// The title of the main window now; `None` keeps the one it was
    /// opened with.
    fn title(&self) -> Option<String> {
        None
    }
}

/// The colour scheme of the desktop: the XDG portal through SDL, otherwise
/// the GTK theme (watched by a thread from the first time it is needed);
/// dark if neither tells.
#[derive(Default)]
pub struct SystemScheme {
    gtk: Option<GtkWatcher>,
}

impl SystemScheme {
    /// The scheme of the desktop now.
    pub fn current(&mut self) -> Scheme {
        match VideoSubsystem::get_system_theme() {
            SystemTheme::Dark => Scheme::Dark,
            SystemTheme::Light => Scheme::Light,
            SystemTheme::Unknown => self
                .gtk
                .get_or_insert_with(GtkWatcher::start)
                .scheme()
                .unwrap_or(Scheme::Dark),
        }
    }
}

/// The fonts of the window: the font of the texts, which the window is
/// drawn in, and the monospaced font of values and code
/// (`panel::values_font` puts it in place).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fonts {
    /// The font of values and code.
    pub values: FontId,
    /// The font of the texts (the font of the values if none other).
    pub text: FontId,
}

/// Whether each font could be loaded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontsLoaded {
    /// The font of the values; if not, the built-in font is used.
    pub values: Result<(), String>,
    /// The font of the texts; if not, the font of the values is used.
    pub text: Result<(), String>,
}

impl FontsLoaded {
    /// What is loaded of `settings`: the built-in font for values that
    /// could not be loaded, the values font for texts that could not.
    pub fn applied(&self, settings: &FontSettings) -> FontSettings {
        FontSettings {
            file: settings.file.clone().filter(|_| self.values.is_ok()),
            size: settings.size,
            text: if self.text.is_ok() {
                settings.text.clone()
            } else {
                TextFont::Values
            },
        }
    }
}

/// Whether going from the fonts `old` to `new` needs the fonts loaded
/// again: another file, or the built-in font between its bitmap version (at
/// its own size) and its scalable one. Otherwise only the size changes,
/// which a loaded font draws at any size.
pub fn reload_needed(old: &FontSettings, new: &FontSettings) -> bool {
    old.file != new.file
        || old.text_file() != new.text_file()
        || (new.file.is_none()
            && (old.size == DEFAULT_FONT_SIZE) != (new.size == DEFAULT_FONT_SIZE))
}

/// Sizes the style for the font of `settings`, starting from `base` (the
/// style for the built-in font at its size).
pub fn size_style(imgui: &mut Context, base: &Style, settings: &FontSettings) {
    let style = imgui.style_mut();
    *style = base.clone();
    style.scale_all_sizes(settings.scale());
    style.set_font_size_base(settings.size as f32);
}

/// Loads the fonts of `settings` in place of `current` (the fonts loaded
/// before) and sizes the style for them, starting from `base` (the style
/// for the built-in font at its size). The built-in font is the bitmap one
/// at its own size, a scalable version of it at other sizes. A font file of
/// the values that cannot be loaded gives the built-in font and an error,
/// one of the texts the font of the values and an error.
pub fn load_fonts(
    imgui: &mut Context,
    base: &Style,
    current: Option<Fonts>,
    settings: &FontSettings,
) -> (Fonts, FontsLoaded) {
    let atlas = imgui.font_atlas();
    // Removing a font invalidates all font handles: both go at once, the new
    // ones come after.
    if current.is_some() {
        atlas.clear_fonts();
    }
    let load = |file: &Path| {
        std::fs::read(file)
            .map_err(|error| error.to_string())
            .and_then(|bytes| {
                atlas
                    .try_add_font(&[FontSource::ttf_bytes(&bytes)])
                    .map_err(|error| error.to_string())
            })
            .map_err(|error| format!("the font `{}` cannot be loaded: {error}", file.display()))
    };
    let mut loaded = FontsLoaded {
        values: Ok(()),
        text: Ok(()),
    };
    let from_file = settings
        .file
        .as_deref()
        .and_then(|file| load(file).map_err(|error| loaded.values = Err(error)).ok());
    let values = from_file.unwrap_or_else(|| {
        let built_in = if settings.size == DEFAULT_FONT_SIZE {
            FontSource::default_bitmap()
        } else {
            FontSource::default_vector()
        };
        atlas.add_font(&[built_in])
    });
    let text = settings
        .text_file()
        .and_then(|file| load(&file).map_err(|error| loaded.text = Err(error)).ok())
        .unwrap_or(values);
    size_style(imgui, base, settings);
    (Fonts { values, text }, loaded)
}

/// Opens the window and runs `app` until the main window is closed, the
/// app asks to close it or `max_frames` frames are drawn.
pub fn run(settings: &WindowSettings, app: &mut dyn App) -> Result<Finished, Box<dyn Error>> {
    let sdl = sdl3::init()?;
    let video = sdl.video()?;
    {
        let gl_attr = video.gl_attr();
        gl_attr.set_context_profile(GLProfile::Core);
        gl_attr.set_context_version(3, 2);
        gl_attr.set_depth_size(0);
    }

    let placement = settings
        .geometry
        .map(|geometry| geometry.placement(&screens(&video), primary_screen(&video)));
    let (width, height) = placement.map_or(settings.size, |placement| {
        (placement.width, placement.height)
    });
    let mut builder = video.window(&settings.title, width, height);
    builder.opengl().resizable();
    if let Some(placement) = placement {
        if let Some((x, y)) = placement.position {
            builder.position(x, y);
        }
        if placement.maximized {
            builder.maximized();
        }
    }
    let mut window = builder.build()?;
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
    // The layout is read and written by the caller, with its own settings
    // in the same file.
    imgui.set_ini_filename(None::<PathBuf>)?;
    {
        let io = imgui.io_mut();
        io.set_config_flags(io.config_flags() | ConfigFlags::DOCKING_ENABLE);
        // Windows dragged out of the main window get the window manager's
        // frame: without it Dear ImGui resizes them itself, which is jerky
        // on X11 (the window manager applies size and position
        // asynchronously) and can leave a window too small to grab.
        io.set_config_viewports_no_decoration(false);
    }
    imgui.enable_multi_viewport();
    let mut scheme = Scheme::Dark;
    theme::apply_style(imgui.style_mut(), scheme);
    let mut base_style = imgui.style().clone();
    let (mut fonts, fonts_result) = load_fonts(&mut imgui, &base_style, None, &settings.font);
    // What is loaded: the built-in font if a file could not be.
    let mut loaded = fonts_result.applied(&settings.font);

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
    app.font_loaded(fonts_result);

    if !settings.layout.is_empty() {
        imgui.load_ini_settings(&settings.layout);
    }
    let desktop_buttons = GLOBAL_MOUSE_DRIVERS.contains(&video.current_video_driver());

    let mut event_pump = sdl.event_pump()?;
    let mut frames = 0;
    let started = Instant::now();
    let mut startup_focus = StartupFocus::default();
    let mut system_scheme = SystemScheme::default();
    let mut title = settings.title.clone();
    let result = (|| -> Result<(), Box<dyn Error>> {
        'frames: loop {
            for event in event_pump.poll_iter() {
                backend.process_event(&mut imgui, &event)?;
                if let Some(focus) = focus_event(&event, window.id())
                    && startup_focus.take_back(focus, started.elapsed())
                {
                    window.raise();
                }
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

            if desktop_buttons {
                // SAFETY: SDL is initialised; null pointers ask for no
                // position.
                let flags = unsafe {
                    sdl3::sys::mouse::SDL_GetGlobalMouseState(
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                    )
                };
                release_lost_buttons(&mut imgui, flags.0);
            }

            // The title follows the app (e.g. the configuration saved under
            // another name).
            if let Some(new) = app.title().filter(|new| *new != title) {
                // A title with a NUL byte cannot be set; the old one stays.
                let _ = window.set_title(&new);
                title = new;
            }

            // The colours may change between frames.
            let wanted = app.scheme(&mut || system_scheme.current());
            if wanted != scheme {
                scheme = wanted;
                theme::apply_style(&mut base_style, scheme);
                size_style(&mut imgui, &base_style, &loaded);
            }
            theme::set_scheme(scheme);

            window.gl_make_current(&gl_context)?;
            backend.new_frame(&mut imgui)?;
            let frame = imgui.begin_frame();
            let keep_open = {
                let ui = frame.ui();
                // The font of the texts, at the size of the style; the font
                // of the values for those who draw values.
                let _font = ui.push_font_with_size(Some(fonts.text), 0.0);
                panel::set_fonts(fonts.values, fonts.text);
                app.frame(ui, &gl)
            };
            let prepared = backend.prepare(frame, || window.gl_make_current(&gl_context))?;

            window.gl_make_current(&gl_context)?;
            let (width, height) = window.size_in_pixels();
            // SAFETY: the main OpenGL context is current.
            unsafe {
                gl.viewport(0, 0, width as i32, height as i32);
                let [red, green, blue, _] = theme::palette().background;
                gl.clear_color(red, green, blue, 1.0);
                gl.clear(glow::COLOR_BUFFER_BIT);
            }
            backend.render_main(prepared)?;
            let last = settings.max_frames.is_some_and(|max| frames + 1 >= max);
            if let (true, Some(file)) = (last, &settings.screenshot) {
                // SAFETY: the main OpenGL context is current.
                unsafe { save_screenshot(&gl, width, height, file)? };
            }
            window.gl_swap_window();

            // Between frames the font atlas may change.
            if let Some(request) = app.font_request() {
                if reload_needed(&loaded, &request) {
                    let (new_fonts, result) =
                        load_fonts(&mut imgui, &base_style, Some(fonts), &request);
                    fonts = new_fonts;
                    loaded = result.applied(&request);
                    app.font_loaded(result);
                } else {
                    size_style(&mut imgui, &base_style, &request);
                    loaded.size = request.size;
                }
            }

            frames += 1;
            if !keep_open || settings.max_frames.is_some_and(|max| frames >= max) {
                break 'frames;
            }
        }
        Ok(())
    })();

    let geometry = (!window.is_minimized()).then(|| {
        let (x, y) = window.position();
        let (width, height) = window.size();
        WindowGeometry {
            x,
            y,
            width,
            height,
            maximized: window.is_maximized(),
        }
    });
    let mut layout = String::new();
    imgui.save_ini_settings(&mut layout);
    window.gl_make_current(&gl_context)?;
    app.stop(&gl);
    backend.shutdown(&mut imgui)?;
    result.map(|()| Finished {
        frames,
        geometry,
        layout,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(milliseconds: u64) -> Duration {
        Duration::from_millis(milliseconds)
    }

    #[test]
    fn a_font_is_loaded_again_only_when_needed() {
        let built_in = |size| FontSettings {
            file: None,
            size,
            text: TextFont::Values,
        };
        let file = |size| FontSettings {
            file: Some(PathBuf::from("/fonts/mono.ttf")),
            size,
            text: TextFont::Values,
        };
        assert!(!reload_needed(&file(13), &file(20)), "a TTF at any size");
        assert!(reload_needed(&built_in(13), &file(13)), "another file");
        assert!(reload_needed(&file(13), &built_in(13)));
        assert!(
            reload_needed(&built_in(13), &built_in(14)),
            "bitmap to vector"
        );
        assert!(
            !reload_needed(&built_in(14), &built_in(20)),
            "vector at any size"
        );
        let text = FontSettings {
            text: TextFont::File(PathBuf::from("/fonts/sans.ttf")),
            ..file(13)
        };
        assert!(reload_needed(&file(13), &text), "another font of the texts");
        assert!(!reload_needed(
            &text,
            &FontSettings {
                size: 20,
                ..text.clone()
            }
        ));
    }

    #[test]
    fn what_could_not_be_loaded_is_replaced() {
        let settings = FontSettings {
            file: Some(PathBuf::from("/fonts/mono.ttf")),
            size: 15,
            text: TextFont::File(PathBuf::from("/fonts/sans.ttf")),
        };
        let failed = FontsLoaded {
            values: Err("no".into()),
            text: Err("no".into()),
        };
        assert_eq!(
            failed.applied(&settings),
            FontSettings {
                file: None,
                size: 15,
                text: TextFont::Values
            }
        );
        let fine = FontsLoaded {
            values: Ok(()),
            text: Ok(()),
        };
        assert_eq!(fine.applied(&settings), settings);
    }

    #[test]
    fn the_main_window_takes_the_focus_back_at_the_start() {
        let mut focus = StartupFocus::default();
        assert!(focus.take_back(FocusEvent::OtherWindowFocused, ms(200)));
        assert!(focus.take_back(FocusEvent::OtherWindowFocused, ms(400)));
        assert!(
            !focus.take_back(FocusEvent::OtherWindowFocused, ms(2000)),
            "too late"
        );
        assert!(
            !focus.take_back(FocusEvent::OtherWindowFocused, ms(300)),
            "and stays off"
        );
    }

    #[test]
    fn the_user_decides_after_the_first_input() {
        let mut focus = StartupFocus::default();
        assert!(!focus.take_back(FocusEvent::UserInput, ms(100)));
        assert!(!focus.take_back(FocusEvent::OtherWindowFocused, ms(150)));
    }

    #[test]
    fn ppm_turns_the_rows_upside_down() {
        // 2 x 2 pixels, bottom row first: red green / blue white.
        let rgb = [255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255];
        let file = ppm(2, 2, &rgb);
        let header = b"P6\n2 2\n255\n";
        assert_eq!(&file[..header.len()], header);
        assert_eq!(
            &file[header.len()..],
            [0, 0, 255, 255, 255, 255, 255, 0, 0, 0, 255, 0],
            "the top row first"
        );
    }

    #[test]
    fn a_button_up_on_the_desktop_is_released_in_dear_imgui() {
        let (left, right, middle) = (MOUSE_BUTTONS[0].1, MOUSE_BUTTONS[1].1, MOUSE_BUTTONS[2].1);
        assert_eq!(lost_releases([true, false, false], left), vec![]);
        assert_eq!(
            lost_releases([true, false, false], 0),
            vec![MouseButton::Left]
        );
        assert_eq!(
            lost_releases([true, true, true], left | middle),
            vec![MouseButton::Right]
        );
        assert_eq!(lost_releases([false, false, false], 0), vec![]);
        assert_eq!(lost_releases([false, true, false], right), vec![]);

        let _lock = crate::test_support::imgui_lock();
        let mut context = crate::test_support::headless_context();
        context
            .io_mut()
            .add_mouse_button_event(MouseButton::Left, true);
        let _ = context.frame();
        let _ = context.render_legacy();
        assert!(context.io().mouse_down(MouseButton::Left));
        // Still held on the desktop: nothing changes.
        release_lost_buttons(&mut context, left);
        let _ = context.frame();
        let _ = context.render_legacy();
        assert!(context.io().mouse_down(MouseButton::Left));
        // Up on the desktop, the release never came: released now.
        release_lost_buttons(&mut context, 0);
        let _ = context.frame();
        let _ = context.render_legacy();
        assert!(!context.io().mouse_down(MouseButton::Left));
    }
}
