//! The clipboard listener behind the clipboard history: a thread that polls
//! every 500 ms and hands new text to the core. What to skip is decided by
//! `quickbar_core::clipboard::should_skip`; this file only collects facts.
//! A copied text is never logged.

use std::sync::Arc;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use quickbar_core::clipboard::ClipboardProvider;
use quickbar_core::engine::Engine;
use quickbar_core::settings::Settings;
use tauri::{AppHandle, Emitter, Manager};

const POLL_INTERVAL: Duration = Duration::from_millis(500);

/// Creates the clipboard provider, adds it to the engine, keeps a handle for
/// "Clear clipboard history", and starts the listener.
pub fn register(engine: &mut Engine, settings: &Settings, app: &AppHandle) {
    let provider = Arc::new(
        ClipboardProvider::new(settings.clipboard_history_size, Box::new(unix_now))
            .on_empty_bar(settings.clipboard_on_empty_bar),
    );
    app.manage(Arc::clone(&provider));
    engine.add_provider(Box::new(Arc::clone(&provider)));
    spawn_listener(provider, app.clone());
}

/// Empties the history ("Clear clipboard history").
pub fn clear_history(app: &AppHandle) {
    app.state::<Arc<ClipboardProvider>>().clear();
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Pushes every new clipboard text into `provider` and tells the UI to run
/// its query again.
fn spawn_listener(provider: Arc<ClipboardProvider>, app: AppHandle) {
    thread::spawn(move || {
        let mut reader = imp::Reader::new();
        loop {
            thread::sleep(POLL_INTERVAL);
            if let Some(text) = reader.poll() {
                if provider.push(&text) {
                    let _ = app.emit("quickbar://index-updated", ());
                }
            }
        }
    });
}

#[cfg(windows)]
mod imp {
    use std::ptr::null_mut;
    use std::slice;

    use quickbar_core::clipboard::{should_skip, ClipboardFormatInfo, MAX_TEXT_BYTES};
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, GetClipboardData, GetClipboardSequenceNumber, IsClipboardFormatAvailable,
        OpenClipboard, RegisterClipboardFormatW,
    };
    use windows_sys::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};

    /// The predefined `CF_UNICODETEXT` format.
    const CF_UNICODETEXT: u32 = 13;

    pub struct Reader {
        last_sequence: u32,
        exclude_format: u32,
        can_include_format: u32,
    }

    impl Reader {
        pub fn new() -> Self {
            Reader {
                last_sequence: 0,
                exclude_format: register_format("ExcludeClipboardContentFromMonitorProcessing"),
                can_include_format: register_format("CanIncludeInClipboardHistory"),
            }
        }

        /// The text on the clipboard when it changed since the last call and
        /// may be kept; `None` otherwise.
        pub fn poll(&mut self) -> Option<String> {
            // SAFETY: plain Win32 calls with no pointers of ours; the
            // clipboard is closed again on every path after it opened.
            unsafe {
                let sequence = GetClipboardSequenceNumber();
                if sequence == self.last_sequence {
                    return None;
                }
                // Another process may hold the clipboard: try again at the
                // next tick, as the sequence number is not remembered yet.
                if OpenClipboard(null_mut()) == 0 {
                    return None;
                }
                self.last_sequence = sequence;
                let text = self.read_open_clipboard();
                CloseClipboard();
                text
            }
        }

        /// Safety: the clipboard must be open on this thread.
        unsafe fn read_open_clipboard(&self) -> Option<String> {
            // A format that did not register can never be seen: fail closed.
            if self.exclude_format == 0 || self.can_include_format == 0 {
                return None;
            }
            let mut formats = Vec::new();
            if IsClipboardFormatAvailable(self.exclude_format) != 0 {
                formats.push(ClipboardFormatInfo::ExcludeFromMonitorProcessing);
            }
            if IsClipboardFormatAvailable(self.can_include_format) != 0 {
                // The DWORD is the first four bytes; the allocation may be larger.
                let value = read_global(self.can_include_format, 256)
                    .and_then(|bytes| Some(u32::from_le_bytes(bytes.get(..4)?.try_into().ok()?)));
                formats.push(ClipboardFormatInfo::CanIncludeInHistory(value));
            }
            if should_skip(&formats) {
                return None;
            }
            // UTF-16 never takes more than two bytes per UTF-8 byte.
            let bytes = read_global(CF_UNICODETEXT, 2 * MAX_TEXT_BYTES + 2)?;
            let units: Vec<u16> = bytes
                .chunks_exact(2)
                .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                .take_while(|unit| *unit != 0)
                .collect();
            Some(String::from_utf16_lossy(&units))
        }
    }

    fn register_format(name: &str) -> u32 {
        let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
        // SAFETY: `wide` is a nul-terminated UTF-16 string that outlives the call.
        unsafe { RegisterClipboardFormatW(wide.as_ptr()) }
    }

    /// A copy of the bytes of clipboard format `format`; `None` when it is
    /// missing, locked, or larger than `max_bytes`.
    ///
    /// Safety: the clipboard must be open on this thread.
    unsafe fn read_global(format: u32, max_bytes: usize) -> Option<Vec<u8>> {
        let handle = GetClipboardData(format);
        if handle.is_null() {
            return None;
        }
        let size = GlobalSize(handle);
        let data = GlobalLock(handle);
        if data.is_null() {
            return None;
        }
        let bytes =
            (size <= max_bytes).then(|| slice::from_raw_parts(data as *const u8, size).to_vec());
        GlobalUnlock(handle);
        bytes
    }
}

#[cfg(not(windows))]
mod imp {
    /// Polls the text on the clipboard with `arboard`.
    pub struct Reader {
        clipboard: Option<arboard::Clipboard>,
        last: Option<String>,
    }

    impl Reader {
        pub fn new() -> Self {
            Reader {
                clipboard: None,
                last: None,
            }
        }

        /// The text on the clipboard when it differs from the last one seen.
        pub fn poll(&mut self) -> Option<String> {
            if self.clipboard.is_none() {
                self.clipboard = arboard::Clipboard::new().ok();
            }
            let text = self.clipboard.as_mut()?.get_text().ok()?;
            if self.last.as_deref() == Some(text.as_str()) {
                return None;
            }
            self.last = Some(text.clone());
            Some(text)
        }
    }
}
