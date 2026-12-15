//! Smoke test of the user interface libraries.
//!
//! Runs `sbc-emu --ui-test` with SDL's `offscreen` video driver, so no window
//! appears on the desktop. The test proves that SDL3, OpenGL, Dear ImGui and
//! the texture upload work together and shut down cleanly. It needs the
//! packages from section 6 of `docs/development-setup.md` and working OpenGL
//! (EGL) drivers.

use std::process::Command;

#[test]
fn ui_test_draws_frames_offscreen() {
    let output = Command::new(env!("CARGO_BIN_EXE_sbc-emu"))
        .args(["--ui-test", "--frames", "10"])
        .env("SDL_VIDEO_DRIVER", "offscreen")
        .output()
        .expect("sbc-emu must start");

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "sbc-emu --ui-test failed\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(stdout.contains("SDL video driver: offscreen"), "{stdout}");
    assert!(stdout.contains("Frames drawn: 10"), "{stdout}");
}
