//! Helpers for unit tests that run Dear ImGui frames without a window.

use std::sync::{Mutex, MutexGuard};

use dear_imgui_rs::Context;

static IMGUI: Mutex<()> = Mutex::new(());

/// Dear ImGui allows contexts on one thread at a time, and tests run on
/// several: a test that creates a context holds this lock until the
/// context is gone.
pub fn imgui_lock() -> MutexGuard<'static, ()> {
    IMGUI
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// A context for frames without a window: 800 × 600 pixels, 60 frames
/// per second, fonts built, nothing saved to an `.ini` file.
pub fn headless_context() -> Context {
    let mut context = Context::create();
    context
        .set_ini_filename::<std::path::PathBuf>(None)
        .expect("no ini file");
    context.io_mut().set_display_size([800.0, 600.0]);
    context.io_mut().set_delta_time(1.0 / 60.0);
    context
        .font_atlas()
        .try_claim_legacy_renderer()
        .expect("the font atlas")
        .build();
    context
}

/// A directory of its own for a test, removed at the end.
pub struct TempDir(std::path::PathBuf);

impl TempDir {
    /// An empty directory named after `name` and the process.
    pub fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("sbc-emu-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a temporary directory");
        Self(dir)
    }

    /// Its path.
    pub fn path(&self) -> &std::path::Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
