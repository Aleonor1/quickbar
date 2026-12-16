//! OS adapters, one file per concern, each behind `#[cfg(windows)]` with a
//! fallback elsewhere so Linux builds and tests run.

pub mod apps;
pub mod everything;
pub mod icons;

use std::process::Command;

pub mod files;
pub mod power;
pub mod shell;
pub mod windows;

/// A command that opens no console window.
#[cfg(windows)]
pub fn command(program: &str) -> Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut command = Command::new(program);
    command.creation_flags(CREATE_NO_WINDOW);
    command
}

/// A command that opens no console window.
#[cfg(not(windows))]
pub fn command(program: &str) -> Command {
    Command::new(program)
}

pub mod clipboard;
pub mod update;
