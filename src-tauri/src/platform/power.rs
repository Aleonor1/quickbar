//! Sleep and the Recycle Bin: the two system commands with no command line.

/// Puts the PC to sleep (not hibernate), through `SetSuspendState`.
#[cfg(windows)]
pub fn sleep() -> Result<(), String> {
    use windows_sys::Win32::System::Power::SetSuspendState;
    // SAFETY: a plain call with three value arguments and no pointers.
    if unsafe { SetSuspendState(false, false, false) } {
        Ok(())
    } else {
        Err("Could not put the PC to sleep".into())
    }
}

/// Empties the Recycle Bin of every drive without asking, showing progress,
/// or playing a sound, through `SHEmptyRecycleBinW`.
#[cfg(windows)]
pub fn empty_recycle_bin() -> Result<(), String> {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::E_UNEXPECTED;
    use windows_sys::Win32::UI::Shell::{
        SHEmptyRecycleBinW, SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI, SHERB_NOSOUND,
    };
    let flags = SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND;
    // SAFETY: a null window and a null root mean every drive; the flags are
    // value arguments.
    let result = unsafe { SHEmptyRecycleBinW(null_mut(), null(), flags) };
    // Windows answers E_UNEXPECTED when the bin is already empty.
    if result >= 0 || result == E_UNEXPECTED {
        Ok(())
    } else {
        Err(format!(
            "Could not empty the Recycle Bin (error {result:#x})"
        ))
    }
}

#[cfg(not(windows))]
pub fn sleep() -> Result<(), String> {
    Err("Not supported on this system".into())
}

#[cfg(not(windows))]
pub fn empty_recycle_bin() -> Result<(), String> {
    Err("Not supported on this system".into())
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;

    #[test]
    fn elsewhere_both_commands_report_that_they_are_not_supported() {
        assert_eq!(sleep(), Err("Not supported on this system".into()));
        assert_eq!(
            empty_recycle_bin(),
            Err("Not supported on this system".into())
        );
    }
}
