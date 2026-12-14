//! Keeps the apps provider's index current: the Start menu shortcuts at
//! startup, `Get-StartApps` a moment later, then every 10 minutes. After each
//! publish it asks the icon thread for the icon work. Windows only; elsewhere
//! it does nothing.

use std::sync::mpsc::Sender;
use std::sync::Arc;

use quickbar_core::apps::AppsProvider;
use tauri::AppHandle;

/// Starts the background indexer for `provider`; `icons` is the icon thread.
pub fn start(provider: Arc<AppsProvider>, icons: Sender<()>, app: AppHandle) {
    #[cfg(windows)]
    std::thread::spawn(move || index_forever(&provider, &icons, &app));
    #[cfg(not(windows))]
    let _ = (provider, icons, app);
}

#[cfg(windows)]
fn index_forever(provider: &AppsProvider, icons: &Sender<()>, app: &AppHandle) {
    use quickbar_core::apps::{parse_start_apps, scan_shortcuts, start_menu_roots, AppsIndexer};
    use std::time::Duration;

    const REFRESH: Duration = Duration::from_secs(10 * 60);
    let mut indexer = AppsIndexer::new();
    let mut first = true;
    loop {
        let roots = start_menu_roots(std::env::var_os("ProgramData"), std::env::var_os("APPDATA"));
        let shortcuts = scan_shortcuts(&roots);
        if first {
            // Shortcuts at once; Get-StartApps follows.
            publish(
                provider,
                icons,
                app,
                indexer.publish(shortcuts.clone(), None),
            );
            first = false;
        }
        let start_apps = match get_start_apps() {
            Ok(json) => Some(parse_start_apps(&json)),
            Err(e) => {
                log::warn!("Get-StartApps: {e}");
                None
            }
        };
        publish(provider, icons, app, indexer.publish(shortcuts, start_apps));
        std::thread::sleep(REFRESH);
    }
}

#[cfg(windows)]
fn publish(
    provider: &AppsProvider,
    icons: &Sender<()>,
    app: &AppHandle,
    entries: Vec<quickbar_core::apps::AppEntry>,
) {
    use tauri::Emitter;

    provider.replace(entries);
    if let Err(e) = app.emit("quickbar://index-updated", ()) {
        log::warn!("index-updated: {e}");
    }
    // Fails only when the icon thread has ended (COM unavailable): no icons to read then.
    let _ = icons.send(());
}

/// The output of `Get-StartApps`, UTF-8 encoded. An error names why there is
/// none; the shortcut list still serves.
#[cfg(windows)]
fn get_start_apps() -> Result<String, String> {
    use std::process::Stdio;
    use std::time::Duration;

    const TIMEOUT: Duration = Duration::from_secs(15);
    let mut command = super::command("powershell.exe");
    command
        .args(["-NoProfile", "-NonInteractive", "-Command"])
        .arg(
            "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; \
             Get-StartApps | ConvertTo-Json -Compress",
        )
        .stdin(Stdio::null());
    run_with_timeout(command, TIMEOUT)
}

/// Runs `command` and returns its standard output, or kills it after
/// `timeout`. A reader thread drains the pipe so a large output cannot block
/// the child; `try_wait` is polled because std has no wait with a timeout.
#[cfg(any(windows, test))]
fn run_with_timeout(
    mut command: std::process::Command,
    timeout: std::time::Duration,
) -> Result<String, String> {
    use std::io::Read;
    use std::process::Stdio;
    use std::time::{Duration, Instant};

    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("could not start: {e}"))?;
    let mut stdout = child.stdout.take().ok_or("no output pipe")?;
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = stdout.read_to_end(&mut bytes);
        bytes
    });
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                // Not joined: a grandchild may hold the pipe open, and the
                // reader ends on its own when the pipe closes.
                return Err(format!("timed out after {timeout:?}"));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => return Err(format!("could not wait: {e}")),
        }
    };
    let bytes = reader.join().map_err(|_| "reader thread failed")?;
    if status.success() {
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    } else {
        Err(format!("exited with {status}"))
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::run_with_timeout;
    use std::process::Command;
    use std::time::{Duration, Instant};

    fn sh(script: &str) -> Command {
        let mut command = Command::new("sh");
        command.args(["-c", script]);
        command
    }

    #[test]
    fn returns_the_output_of_a_command_that_finishes() {
        let out = run_with_timeout(sh("printf '[{}]'"), Duration::from_secs(5));
        assert_eq!(out, Ok("[{}]".to_string()));
    }

    #[test]
    fn reads_an_output_larger_than_a_pipe() {
        let out = run_with_timeout(sh("head -c 300000 /dev/zero"), Duration::from_secs(10));
        assert_eq!(out.unwrap().len(), 300_000);
    }

    #[test]
    fn kills_a_command_that_runs_too_long() {
        let started = Instant::now();
        let out = run_with_timeout(sh("sleep 30"), Duration::from_millis(200));
        assert!(out.unwrap_err().starts_with("timed out"));
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn reports_a_failing_or_missing_program() {
        let out = run_with_timeout(sh("exit 3"), Duration::from_secs(5));
        assert!(out.unwrap_err().starts_with("exited with"));
        let missing = Command::new("quickbar-no-such-program");
        assert!(run_with_timeout(missing, Duration::from_secs(1))
            .unwrap_err()
            .starts_with("could not start"));
    }
}
