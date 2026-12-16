//! Whole-disk file search through Everything (voidtools), QB-21: a thread
//! that serves the core's requests over Everything's local window-message
//! IPC (crate `everything-ipc`; no DLL, nothing leaves the machine). What is
//! asked, kept, and logged is decided in `quickbar_core::everything`; this
//! file only talks to Everything. Windows only; elsewhere no thread starts
//! and the provider stays empty.

use std::sync::Arc;

use quickbar_core::everything::EverythingProvider;
use quickbar_core::settings::Settings;
use tauri::AppHandle;

#[cfg(windows)]
use quickbar_core::files::FileEntry;

/// Starts the thread that asks Everything about the queries the provider
/// wants. Searches skip the `fileExcludes` folders and the Windows folder.
#[cfg(windows)]
pub fn start(provider: Arc<EverythingProvider>, settings: &Settings, app: &AppHandle) {
    let excludes = settings.file_excludes.clone();
    let windows_dir = std::env::var("WINDIR").ok();
    let app = app.clone();
    std::thread::spawn(move || {
        serve(&provider, &excludes, windows_dir.as_deref(), ask, || {
            announce(&app)
        })
    });
}

/// Elsewhere there is no Everything to ask.
#[cfg(not(windows))]
pub fn start(_provider: Arc<EverythingProvider>, _settings: &Settings, _app: &AppHandle) {}

/// Serves requests for as long as the process runs: logs a change of
/// availability (never a query or a path) and runs `updated` when the
/// results changed.
#[cfg(windows)]
fn serve(
    provider: &EverythingProvider,
    excludes: &[String],
    windows_dir: Option<&str>,
    ask: impl Fn(&str) -> Result<Vec<FileEntry>, String>,
    updated: impl Fn(),
) {
    loop {
        let served = provider.serve_next(excludes, windows_dir, &ask);
        if let Some(line) = served.log {
            log::info!("{line}");
        }
        if served.changed {
            updated();
        }
    }
}

/// The UI re-runs the current query when it hears this.
#[cfg(windows)]
fn announce(app: &AppHandle) {
    use tauri::Emitter;
    if let Err(e) = app.emit("quickbar://index-updated", ()) {
        log::warn!("announce Everything results: {e}");
    }
}

/// Asks Everything for `search`: at most `MAX_RESULTS` files and folders,
/// newest first, waiting at most `TIMEOUT` in all. The error says why
/// Everything did not answer, never what was asked.
#[cfg(windows)]
fn ask(search: &str) -> Result<Vec<FileEntry>, String> {
    use everything_ipc::wm::{EverythingClient, RequestFlags, Sort};
    use quickbar_core::everything::{hit, MAX_RESULTS, TIMEOUT};

    let started = std::time::Instant::now();
    let client = EverythingClient::new().map_err(|e| e.to_string())?;
    if !database_loaded(&client)? {
        return Err("database not loaded".into());
    }
    let wanted = RequestFlags::FileName
        | RequestFlags::FullPathAndFileName
        | RequestFlags::DateModified
        | RequestFlags::Attributes;
    let list = client
        .query_wait(search)
        .request_flags(wanted)
        .sort(Sort::DateModifiedDescending)
        .max_results(MAX_RESULTS)
        .timeout(TIMEOUT.saturating_sub(started.elapsed()))
        .call()
        .map_err(|e| e.to_string())?;
    let hits = list.iter().filter_map(|item| {
        let path = item.get_string(RequestFlags::FullPathAndFileName)?;
        let name = item.get_string(RequestFlags::FileName)?;
        let modified = item
            .get_time(RequestFlags::DateModified)
            .map_or(u64::MAX, |t| {
                (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)
            });
        let attributes = item.get_u32(RequestFlags::Attributes).unwrap_or(0);
        Some(hit(path, name, modified, attributes))
    });
    Ok(hits.collect())
}

/// Whether Everything's database is loaded, asked with the same timeout as
/// a query: a hung Everything, or an elevated one that refuses the message,
/// is an error rather than a wait.
#[cfg(windows)]
fn database_loaded(client: &everything_ipc::wm::EverythingClient) -> Result<bool, String> {
    use everything_ipc::wm::EVERYTHING_IPC_IS_DB_LOADED;
    use quickbar_core::everything::TIMEOUT;
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        SendMessageTimeoutW, SMTO_ABORTIFHUNG, SMTO_BLOCK, WM_USER,
    };

    // Everything's IPC message is WM_USER (SDK `EVERYTHING_WM_IPC`).
    let mut loaded = 0usize;
    // SAFETY: a plain message to a window handle; the result is written to a
    // local that outlives the call.
    let sent = unsafe {
        SendMessageTimeoutW(
            client.hwnd(),
            WM_USER,
            WPARAM(EVERYTHING_IPC_IS_DB_LOADED as usize),
            LPARAM(0),
            SMTO_ABORTIFHUNG | SMTO_BLOCK,
            TIMEOUT.as_millis() as u32,
            Some(&mut loaded),
        )
    };
    if sent.0 == 0 {
        return Err("no answer (not responding, or running as administrator)".into());
    }
    Ok(loaded != 0)
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use quickbar_core::everything::{BACKOFF_SECS, TIMEOUT};
    use quickbar_core::matcher::Query;
    use quickbar_core::provider::Provider;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    fn type_query(provider: &EverythingProvider, text: &str) {
        provider.search(&Query::new(text), &mut Vec::new());
    }

    // QB-21 criterion 8: Windows CI has no Everything installed.
    #[test]
    fn without_everything_the_adapter_reports_not_available_within_the_timeout() {
        let started = Instant::now();
        let answer = ask(r#""quickbar-qb21-probe""#);
        let took = started.elapsed();
        assert!(answer.is_err(), "Everything answered: {answer:?}");
        assert!(
            took <= TIMEOUT + Duration::from_millis(500),
            "took {took:?}"
        );
    }

    // QB-21 criterion 8: after a failure the thread goes on serving. The
    // clock moves a back-off ahead at every read, so the second request is
    // not held by the back-off the first failure starts (the core tests it).
    #[test]
    fn the_thread_keeps_serving_after_everything_is_not_available() {
        let clock = AtomicU64::new(1_000);
        let provider = Arc::new(EverythingProvider::new(
            Vec::new(),
            Box::new(move || clock.fetch_add(BACKOFF_SECS, Ordering::SeqCst)),
            None,
        ));
        let (sender, answers) = mpsc::channel();
        let shell = Arc::clone(&provider);
        std::thread::spawn(move || {
            let reporting = |search: &str| {
                let answer = ask(search);
                let _ = sender.send(answer.is_err());
                answer
            };
            serve(&shell, &[], None, reporting, || {})
        });
        let wait = TIMEOUT * 3;
        type_query(&provider, "buget");
        assert_eq!(answers.recv_timeout(wait), Ok(true));
        type_query(&provider, "raport");
        assert_eq!(answers.recv_timeout(wait), Ok(true));
    }
}
