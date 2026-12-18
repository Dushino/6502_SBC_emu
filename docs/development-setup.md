# Development environment setup

This guide prepares a computer for developing the 6502 SBC emulator. It is
written for someone who has never set up a Rust development environment.
Follow the sections in order.

- **Target system:** Xubuntu 26.04 LTS. The same steps work on Ubuntu 26.04
  and other Ubuntu-based distributions.
- **Verified:** sections 1–6, 8 and 9 on Xubuntu 26.04.1 LTS, December 2026
  (rustup 1.29.3, Rust 1.100.1, SDL 3.4.22, Dear ImGui 1.93.1).
- **Time needed:** about 15 minutes, mostly waiting for downloads.
- **You need:** an internet connection and your user password (for `sudo`).

## Overview

| What | Why | Section |
| --- | --- | --- |
| C/C++ compiler and build tools | Rust uses them to link programs; Dear ImGui is a C++ library that gets compiled during the build | 3 |
| `pkg-config`, `cmake` | Help the build find and compile C libraries such as SDL | 3 |
| Rust toolchain (`rustup`, `rustc`, `cargo`) | Compiler and build tool for the project | 4 |
| Development files of X11 and OpenGL | SDL3 is compiled during the build and needs them to open windows | 6 |
| Visual Studio Code with extensions | Editor with Rust support and a debugger | 7 |
| Membership in the `dialout` group | Access to the USB serial adapter for the ACIA | 9 |
| The program `sbc-emu` in `~/.local/bin` (optional) | Start the emulator as `sbc-emu` in any directory, without `cargo` | 10 |
| GTKWave and PulseView (optional) | View the waveforms the logic analyser exports (VCD files) | 11 |
| cc65 and Python 3 (optional) | Rebuild the test programs in `tests/data/` and the labels of the KIM-1 (`machines/KIM-1/make-labels.py`) | 12 |

## 1. Open a terminal

All commands in this guide are typed into a terminal.

- Open it with **Ctrl+Alt+T**, or from the menu: *Applications → Terminal Emulator*.
- To paste a copied command into the terminal, press **Ctrl+Shift+V**
  (plain Ctrl+V does not work in the terminal).
- Copy each command block as a whole and press **Enter** to run it.
- When a command starts with `sudo`, the terminal asks for your password. The
  password is **not shown while you type**, not even as asterisks. Type it
  and press Enter.

## 2. Update the system

Get the latest list of packages and install pending updates:

```bash
sudo apt update
sudo apt upgrade
```

If `apt upgrade` asks `Do you want to continue? [Y/n]`, press **Enter**
(Enter picks the capitalised answer, here *Y*).

## 3. Install the build tools

```bash
sudo apt install build-essential pkg-config cmake git curl
```

| Package | What it is |
| --- | --- |
| `build-essential` | C and C++ compilers (`gcc`, `g++`), the linker and `make` |
| `pkg-config` | Tells the build where installed C libraries are |
| `cmake` | Build system used by some C/C++ libraries |
| `git` | Version control |
| `curl` | Downloads files; used in the next section to get the Rust installer |

Packages that are already installed are skipped, so it is safe to run the
command even if some of them are present.

**Check:** each of these commands prints a version number:

```bash
gcc --version
g++ --version
pkg-config --version
cmake --version
git --version
```

## 4. Install Rust

Rust is installed with **rustup**, the official Rust installer and version
manager. It installs into your home directory (`~/.rustup` and `~/.cargo`)
and does not need `sudo`.

> **Do not** install Rust with `sudo apt install rustc cargo`. Those packages
> are often older than the current Rust release and conflict with rustup.
> **Do not** run rustup or cargo with `sudo`.

### 4.1 Run the installer

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

The command downloads the installer from the official Rust website over a
secure connection and starts it. The installer prints information about where
it will install and then shows a menu:

```text
1) Proceed with standard installation (default - just press enter)
2) Customize installation
3) Cancel installation
```

Press **Enter** to choose the standard installation. When it finishes, it
prints `Rust is installed now. Great!`.

### 4.2 Make the new commands available

The installer adds `~/.cargo/bin` to your command search path, but only for
terminals opened from now on. Either close the terminal and open a new one, or
run this in the current one:

```bash
. "$HOME/.cargo/env"
```

**Then log out of the desktop and log back in** (or restart the computer).
Without this, programs started from the menu, such as Visual Studio Code, will
not find `cargo`.

### 4.3 Check the installation

Each command prints a version number:

```bash
rustc --version
cargo --version
rustup --version
cargo clippy --version
cargo fmt --version
```

`clippy` (finds common mistakes) and `fmt` (formats code) are installed
automatically with the standard installation.

### 4.4 Later maintenance

| Task | Command |
| --- | --- |
| Update Rust to the newest version | `rustup update` |
| Remove Rust completely | `rustup self uninstall` |

## 5. Test the toolchain

Create, build and run a small test program in a temporary directory:

```bash
cd /tmp
cargo new hello-rust
cd hello-rust
cargo run
```

The last command compiles the program and runs it. The output ends with:

```text
Hello, world!
```

If you see `Hello, world!`, Rust works. Remove the test program:

```bash
cd ~
rm -rf /tmp/hello-rust
```

## 6. Graphics libraries (SDL3, Dear ImGui)

The emulator's windows use **SDL3** and **Dear ImGui**. You do not install
them: both are downloaded and compiled automatically during the first build
of the project. SDL3, however, needs the development files of the X11 window
system and of OpenGL to be able to open windows. Install them:

```bash
sudo apt install libx11-dev libxext-dev libxrandr-dev libxcursor-dev \
  libxfixes-dev libxi-dev libxss-dev libxtst-dev libxkbcommon-dev \
  libgl-dev libegl-dev libgles-dev libdbus-1-dev libudev-dev
```

The `\` at the end of a line means the command continues on the next line;
copy all three lines at once.

| Packages | What they are for |
| --- | --- |
| `libx11-dev` … `libxtst-dev` | X11 window system: windows, mouse, keyboard, monitors |
| `libxkbcommon-dev` | Keyboard layouts |
| `libgl-dev`, `libegl-dev`, `libgles-dev` | OpenGL, used to draw the windows |
| `libdbus-1-dev` | Communication with the desktop (input methods, screen saver) |
| `libudev-dev` | Detection of input devices; also used by the serial port library to find serial devices |

Sound is not used by the emulator, so the sound development packages are not
needed.

> **Wayland:** Xubuntu uses the X11 window system. On a desktop running
> Wayland (for example the default Ubuntu desktop) also install
> `libwayland-dev libdecor-0-dev`. Under Wayland the emulator's windows
> cannot be dragged out of the main window as separate desktop windows.

**Check** that the graphics work. In the repository directory (section 8)
run the user interface test:

```bash
cargo run -p sbc-emu -- --ui-test
```

The first build compiles SDL3 and Dear ImGui and may take a few minutes. Then
a window opens with a check list, a colour test pattern and the Dear ImGui
demo window. The terminal shows the graphics in use and whether separate
desktop windows are available, for example:

```text
SDL video driver: x11
OpenGL: 4.6 (Core Profile) Mesa ...
Separate desktop windows (multi-viewport): available
```

> **Packages installed after a failed build:** if you built the project
> before installing the packages above, SDL may remember that OpenGL was
> missing and the test fails with `SDL not configured with OpenGL/GLX
> support`. Delete SDL's build and build again:
>
> ```bash
> cargo clean -p sdl3-sys
> cargo run -p sbc-emu -- --ui-test
> ```

Close the window to end the test. The full list of what to check is in
[manual-checks.md](manual-checks.md), check UI-1.

## 7. Visual Studio Code

Visual Studio Code is the recommended editor. If it is not installed yet,
download the `.deb` package from <https://code.visualstudio.com/> and open it,
or install it from the terminal:

```bash
sudo snap install code --classic
```

### 7.1 Extensions

Install these extensions. In VS Code press **Ctrl+Shift+X**, search for the
name and click *Install*:

| Extension | Identifier | Purpose |
| --- | --- | --- |
| rust-analyzer | `rust-lang.rust-analyzer` | Rust language support: completion, errors as you type, navigation |
| CodeLLDB | `vadimcn.vscode-lldb` | Debugger for Rust programs |
| Even Better TOML | `tamasfe.even-better-toml` | Syntax highlighting for `Cargo.toml` (optional) |

You can also install them from the terminal:

```bash
code --install-extension rust-lang.rust-analyzer
code --install-extension vadimcn.vscode-lldb
code --install-extension tamasfe.even-better-toml
```

> Do not install the old extension named just **Rust** (`rust-lang.rust`).
> It is deprecated and conflicts with rust-analyzer.

## 8. Get the source code and build the project

Clone the repository (skip this if you already have it):

```bash
cd ~/src
git clone https://github.com/Dushino/6502_SBC_emu.git
cd 6502_SBC_emu
```

All following commands are run in the repository directory
(`~/src/6502_SBC_emu`).

### 8.1 Build

```bash
cargo build
```

The first build downloads the dependencies and takes longer; later builds
only compile what changed. The result is the program
`target/debug/sbc-emu`.

### 8.2 Run

```bash
cargo run -p sbc-emu -- --help
```

`cargo run` builds the program if needed and starts it. Everything after
`--` is passed to the program, here `--help`, which prints the usage.

### 8.3 Check: formatting, lints and tests

```bash
scripts/check.sh
```

The script runs, in this order:

| Check | Command | What it does |
| --- | --- | --- |
| Test data | `scripts/fetch-test-data.sh` | Downloads the CPU test data the first time (see below) |
| Formatting | `cargo fmt --all -- --check` | Checks that the code is formatted by the standard Rust formatter |
| Lints | `cargo clippy --workspace --all-targets -- -D warnings` | Looks for common mistakes; any finding is an error |
| Tests | `cargo test --workspace` | Runs all tests of all crates |

Any warning printed by cargo also fails the check. When everything is fine,
the script ends with `All checks passed.`

**The first run downloads test data:** about 1.4 GB of CPU test cases
(SingleStepTests) into the directory `test-data/`, which is not part of git.
It needs an internet connection and takes a few minutes; later runs find
the files and skip the download.

If only the formatting check fails, format the code and run the check again:

```bash
cargo fmt --all
scripts/check.sh
```

The project's toolchain is set in `rust-toolchain.toml` (stable Rust with
`rustfmt` and `clippy`); rustup installs missing parts automatically.

## 9. Access to serial ports

The emulator connects its ACIA to a real device through a USB serial adapter
(for example `/dev/ttyUSB0`). On Ubuntu only members of the group `dialout`
may use serial ports.

**Check** whether you are a member:

```bash
groups
```

If the output contains `dialout`, you are done. Otherwise add yourself to the
group:

```bash
sudo usermod -aG dialout $USER
```

Then **log out of the desktop and log back in** (or restart the computer); the
new group membership takes effect only after a new login. Run `groups` again
to check.

**Finding the adapter:** plug it in and run:

```bash
ls -l /dev/serial/by-id/
```

Each line is one adapter, e.g.
`usb-1a86_USB_Serial-if00-port0 -> ../../ttyUSB0`. Use the full path
`/dev/serial/by-id/...` in the emulator configuration: unlike `/dev/ttyUSB0`
it does not change when more adapters are plugged in.

## 10. The program `sbc-emu` as one file (optional)

During development the emulator is started through cargo
(`cargo run -p sbc-emu -- <config-file>`). To start it as a normal program,
`sbc-emu <config-file>`, in any directory, build it as one executable file
and put it into a directory where the terminal looks for programs. SDL3 is
linked into the file, so nothing else needs to be installed for it.

In the terminal, in the project directory (`~/src/6502_SBC_emu`):

```bash
scripts/build.sh ~/.local/bin
```

The script builds the optimised program (the first time takes a few
minutes), copies it to `~/.local/bin/sbc-emu` (it creates the directory if
it is missing) and prints `Built: /home/<you>/.local/bin/sbc-emu`.

Check that the terminal finds it:

```bash
sbc-emu --version
```

It prints `sbc-emu 0.1.0`. If it prints `sbc-emu: command not found`
instead, the directory `~/.local/bin` did not exist when you logged in
(Xubuntu adds it to the program search path only if it exists then). **Log
out of the desktop and log back in**, open a new terminal and try again.

After changing the emulator's source code, run `scripts/build.sh
~/.local/bin` again to replace the program. Without a directory the script
puts the program into `dist/` in the project (`dist/sbc-emu`; not versioned).

To remove the program: `rm ~/.local/bin/sbc-emu`.

## 11. Waveform viewers GTKWave and PulseView (optional)

The logic analyser of the emulator can export what it recorded as a VCD
file (Value Change Dump; manual, section 3.9). The emulator shows the
waveforms itself; these two programs are needed only to look at the file
outside it, e.g. to decode a serial protocol with PulseView. Both are in the
Ubuntu package archive.

In the terminal:

```bash
sudo apt install gtkwave pulseview
```

Type your password when asked and confirm with `Y`.

Check that they are installed:

```bash
gtkwave --version
pulseview --version
```

Each prints its name and version (e.g. `GTKWave Analyzer v3.3...` and
`PulseView 0.4...`; the exact numbers do not matter).

To look at an exported file:

- **GTKWave:** `gtkwave <file>.vcd`. In the tree at the top left open `sbc`
  and a device (e.g. `6522_VIA_8000`), select the signals in the list below
  it and click *Append* (or drag them to the *Signals* column). GTKWave
  opens on the first nanoseconds: click *Zoom Fit* (the toolbar button
  with four corners) to see the whole recording.
- **PulseView:** start *PulseView* from the application menu (or
  `pulseview` in the terminal), click the small arrow next to *Open* and
  choose *Import Value Change Dump data...*, then the file. The default
  import options are fine.

## 12. cc65 and Python 3 (optional)

The test programs of the emulator (`crates/*/tests/data/*/build.sh`) are
written for the cc65 assembler (`ca65`) and linker (`ld65`); the KIM-1 labels
are made by a Python script (`machines/KIM-1/make-labels.py`) that uses them
too. The results are in the repository, so the tests do not need either;
they are needed only to rebuild them.

Check first whether they are there already:

```bash
ca65 --version
python3 --version
```

If both print a version (e.g. `ca65 V2.19` and `Python 3.14...`), nothing is
to be done. Python 3 comes with Xubuntu. If `ca65` is not found, install
cc65 from the Ubuntu package archive:

```bash
sudo apt install cc65
```

Type your password when asked and confirm with `Y`, then check again with
`ca65 --version`.

## Troubleshooting

| Problem | Solution |
| --- | --- |
| `cargo: command not found` or `rustc: command not found` | Open a new terminal, or run `. "$HOME/.cargo/env"` (section 4.2). |
| VS Code or rust-analyzer says it cannot find `cargo` | Log out of the desktop and log back in (section 4.2), then start VS Code again. |
| `error: linker 'cc' not found` | The build tools are missing; repeat section 3. |
| `sudo` does not accept the password | The password is not shown while typing; type it carefully and press Enter. |
| `E: Could not get lock /var/lib/dpkg/lock-frontend` | Another program (often the automatic updater) is installing packages. Wait a few minutes and try again. |
| `SDL not configured with OpenGL/GLX support` | SDL was built before the packages of section 6 were installed. Run `cargo clean -p sdl3-sys` and build again (section 6). |
| `Permission denied` when opening `/dev/ttyUSB0` | You are not in the `dialout` group yet, or you have not logged in again since joining it (section 9). |
| `sbc-emu: command not found` after `scripts/build.sh ~/.local/bin` | Log out of the desktop and log back in (section 10). |
