//! Self-update glue for QB-22: the https client, the updater thread, the
//! installer start, and the startup cleanup. What to install, when, and what
//! to say come from `quickbar_core::update`. Windows release builds only;
//! elsewhere no thread starts and the command is not supported.

#[cfg(not(windows))]
use tauri::AppHandle;

#[cfg(windows)]
pub use self::windows::{check_now, start};

/// Starts the updater (Windows only).
#[cfg(not(windows))]
pub fn start(_app: &AppHandle, _auto_update: bool) {}

/// The answer to "Check for quickbar updates" (Windows only).
#[cfg(not(windows))]
pub fn check_now() -> Result<String, String> {
    Err("Not supported on this system".into())
}

/// The tray item: checks off the main thread and shows the answer as a
/// notification.
pub fn check_from_tray() {
    std::thread::spawn(|| {
        let answer = check_now().unwrap_or_else(|e| e);
        super::shell::notify_info("quickbar", &answer);
    });
}

#[cfg(windows)]
mod windows {
    use std::ffi::OsStr;
    use std::fs;
    use std::io;
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Path, PathBuf};
    use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
    use std::sync::OnceLock;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    use quickbar_core::update::{self, Decision, Http, Install, Schedule, Updater, Version};
    use tauri::{AppHandle, Manager};
    use ureq::ResponseExt;

    /// Where the answer to one command or tray check goes.
    type Reply = Sender<Result<String, String>>;

    /// The updater thread's inbox, set when the thread starts.
    static REQUESTS: OnceLock<Sender<Reply>> = OnceLock::new();

    /// How long the command waits for the updater's answer.
    const ANSWER_WAIT: Duration = Duration::from_secs(10);
    /// How often a downloaded update looks whether the bar is hidden.
    const HIDDEN_POLL: Duration = Duration::from_secs(30);

    /// Removes a leftover installer, says which version an update installed,
    /// and, in a release build, starts the updater thread: automatic checks
    /// when `auto_update` is on, and the command and the tray item either way.
    pub fn start(app: &AppHandle, auto_update: bool) {
        let dir = match app.path().app_local_data_dir() {
            Ok(local_data) => update_dir(&local_data),
            Err(e) => {
                log::warn!("updater off: no local data folder: {e}");
                return;
            }
        };
        if let Err(e) = cleanup(&dir) {
            log::warn!("remove {}: {e}", dir.display());
        }
        let Some(current) = update::current() else {
            log::warn!(
                "updater off: quickbar {} is not a release version",
                quickbar_core::version()
            );
            return;
        };
        if update::updated_from(std::env::args_os()).is_some() {
            log::info!("updated to quickbar {current}");
            crate::platform::shell::notify_info("quickbar", &update::updated(current));
        }
        if cfg!(debug_assertions) {
            return;
        }
        let (sender, requests) = mpsc::channel();
        if REQUESTS.set(sender).is_err() {
            return;
        }
        let installed = is_installed();
        log::info!("updater: quickbar {current}, installed {installed}, automatic {auto_update}");
        let schedule = Schedule::new(auto_update, unix_now());
        let updater = Updater::new(current, installed);
        let app = app.clone();
        std::thread::spawn(move || run(&app, &requests, &dir, schedule, updater));
    }

    /// Asks the updater thread and waits at most `ANSWER_WAIT` for its text.
    pub fn check_now() -> Result<String, String> {
        if cfg!(debug_assertions) {
            return Ok(update::DEV_BUILD.into());
        }
        let Some(requests) = REQUESTS.get() else {
            return Err(update::check_failed("the updater is not running"));
        };
        let (reply, answer) = mpsc::channel();
        requests
            .send(reply)
            .map_err(|_| update::check_failed("the updater stopped"))?;
        answer
            .recv_timeout(ANSWER_WAIT)
            .unwrap_or_else(|_| Err(update::check_failed("no answer within 10 seconds")))
    }

    /// The updater thread: an automatic check when the schedule says so, a
    /// check whenever the command or the tray asks.
    fn run(
        app: &AppHandle,
        requests: &Receiver<Reply>,
        dir: &Path,
        mut schedule: Schedule,
        mut updater: Updater,
    ) {
        let http = Ureq::new(updater.current());
        loop {
            let now = unix_now();
            if schedule.due(now) {
                schedule.attempted(now);
                check(app, requests, dir, &mut updater, &http, None);
            } else if let Some(reply) = next_request(requests, schedule.wait_secs(now)) {
                check(app, requests, dir, &mut updater, &http, Some(reply));
            }
        }
    }

    /// One check: answers `reply` when someone asked, then installs when the
    /// decision says so.
    fn check(
        app: &AppHandle,
        requests: &Receiver<Reply>,
        dir: &Path,
        updater: &mut Updater,
        http: &Ureq,
        reply: Option<Reply>,
    ) {
        let decision = updater.check(http);
        let answer = decision
            .as_ref()
            .map(|d| updater.answer(d))
            .map_err(Clone::clone);
        match &answer {
            Ok(text) => log::info!("update check: {text}"),
            Err(e) => log::warn!("{e}"),
        }
        if let Some(reply) = reply {
            // The command stops waiting after `ANSWER_WAIT`; a late answer is dropped.
            let _ = reply.send(answer);
        }
        if let Ok(Decision::Install(install)) = decision {
            install_when_hidden(app, requests, dir, updater, http, &install);
        }
    }

    /// Downloads and verifies `install`, writes it to the update folder,
    /// waits until the bar is hidden, starts it, and quits as the Quit command
    /// does. A failure is logged and quickbar keeps running.
    fn install_when_hidden(
        app: &AppHandle,
        requests: &Receiver<Reply>,
        dir: &Path,
        updater: &mut Updater,
        http: &Ureq,
        install: &Install,
    ) {
        let version = install.version;
        let written = updater.download(http, install).and_then(|body| {
            write_installer(dir, version, &body)
                .map_err(|e| format!("write the quickbar {version} installer: {e}"))
        });
        let path = match written {
            Ok(path) => path,
            Err(e) => {
                log::warn!("{e}");
                return;
            }
        };
        while bar_visible(app) {
            if let Some(reply) = next_request(requests, HIDDEN_POLL.as_secs()) {
                let _ = reply.send(Ok(update::will_install(version)));
            }
        }
        log::info!("starting the quickbar {version} installer");
        let current = updater.current();
        match start_verified(&path, install, || start_installer(&path, current)) {
            Ok(()) => app.exit(0),
            Err(e) => log::error!("start {}: {e}", path.display()),
        }
    }

    /// The next request within `secs` seconds, if one comes.
    fn next_request(requests: &Receiver<Reply>, secs: u64) -> Option<Reply> {
        let wait = Duration::from_secs(secs);
        match requests.recv_timeout(wait) {
            Ok(reply) => Some(reply),
            Err(RecvTimeoutError::Timeout) => None,
            // The sender lives in `REQUESTS` for the whole process; should it
            // ever go, wait instead of spinning.
            Err(RecvTimeoutError::Disconnected) => {
                std::thread::sleep(wait);
                None
            }
        }
    }

    fn bar_visible(app: &AppHandle) -> bool {
        app.get_webview_window("main")
            .is_some_and(|window| window.is_visible().unwrap_or(false))
    }

    fn unix_now() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs())
    }

    /// An installed copy has the installer's `uninstall.exe` next to it.
    fn is_installed() -> bool {
        std::env::current_exe()
            .map(|exe| exe.with_file_name("uninstall.exe").is_file())
            .unwrap_or(false)
    }

    /// `<local_data>\update`, where `local_data` is Tauri's
    /// `app_local_data_dir` (`%LOCALAPPDATA%\dev.quickbar.app`, beside the
    /// icon cache). Only this user can write there, so no other account can
    /// swap the folder between the check and the start, and it is not the
    /// install folder (`%LOCALAPPDATA%\quickbar`) that the installer
    /// replaces. A downloaded installer lives here until it has started; the
    /// next start removes the folder.
    fn update_dir(local_data: &Path) -> PathBuf {
        local_data.join("update")
    }

    /// Writes the verified `body` as the installer of `version` in a folder
    /// made afresh at `dir`: a folder or a file someone else made there is
    /// never reused.
    fn write_installer(dir: &Path, version: Version, body: &[u8]) -> io::Result<PathBuf> {
        use std::io::Write;

        cleanup(dir)?;
        // The folder above may not exist yet (QB-23); the folder itself is still made afresh.
        if let Some(parent) = dir.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::create_dir(dir)?;
        let path = dir.join(update::installer_file(version));
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?
            .write_all(body)?;
        Ok(path)
    }

    /// `FILE_SHARE_READ`: while the handle is open, others may read and run
    /// the file, but not write, rename, or delete it.
    const FILE_SHARE_READ: u32 = 0x1;

    /// Opens `path` for reading with `FILE_SHARE_READ` only.
    fn open_locked(path: &Path) -> io::Result<fs::File> {
        use std::os::windows::fs::OpenOptionsExt;

        fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(path)
    }

    /// Opens the installer at `path` so no one can change it, checks its
    /// length and SHA-256 again through that handle, and calls `start` while
    /// the handle is open. A file that changed after it was verified is not
    /// started.
    fn start_verified(
        path: &Path,
        install: &Install,
        start: impl FnOnce() -> Result<(), String>,
    ) -> Result<(), String> {
        use std::io::Read;

        let file = open_locked(path).map_err(|e| format!("open {}: {e}", path.display()))?;
        let mut bytes = Vec::new();
        (&file)
            .take(install.size + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| format!("read {}: {e}", path.display()))?;
        if !update::is_verified(&bytes, install) {
            return Err(format!(
                "the quickbar {} installer changed after it was verified, so it was not started",
                install.version
            ));
        }
        let started = start();
        drop(file);
        started
    }

    /// Removes `dir` and whatever an earlier run left in it.
    fn cleanup(dir: &Path) -> io::Result<()> {
        match fs::remove_dir_all(dir) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            other => other,
        }
    }

    /// What `ShellExecuteW` gets: the installer path and its parameters, as
    /// NUL-terminated wide strings.
    fn installer_command(path: &Path, current: Version) -> (Vec<u16>, Vec<u16>) {
        let parameters = update::installer_args(current);
        (wide(path.as_os_str()), wide(OsStr::new(&parameters)))
    }

    fn wide(text: &OsStr) -> Vec<u16> {
        text.encode_wide().chain(Some(0)).collect()
    }

    /// Starts the installer through `ShellExecuteW`, as the Tauri updater does.
    fn start_installer(path: &Path, current: Version) -> Result<(), String> {
        use std::ptr::{null, null_mut};
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOW;

        let (file, parameters) = installer_command(path, current);
        let verb = wide(OsStr::new("open"));
        // SAFETY: every pointer is a NUL-terminated wide string that lives
        // past the call; a null window and a null directory are allowed.
        let result = unsafe {
            ShellExecuteW(
                null_mut(),
                verb.as_ptr(),
                file.as_ptr(),
                parameters.as_ptr(),
                null(),
                SW_SHOW,
            )
        };
        // Success is a value above 32; anything else is an error code.
        let code = result as isize;
        if code > 32 {
            Ok(())
        } else {
            Err(format!("ShellExecuteW failed with {code}"))
        }
    }

    /// https GETs through ureq: SChannel with the Windows certificate store,
    /// https only (redirects included), `quickbar/<version>` as User-Agent,
    /// 10 s to connect, 120 s for each read.
    struct Ureq(ureq::Agent);

    impl Ureq {
        fn new(current: Version) -> Self {
            use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
            let tls = TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .build();
            let config = ureq::Agent::config_builder()
                .https_only(true)
                .user_agent(format!("quickbar/{current}"))
                .timeout_connect(Some(Duration::from_secs(10)))
                .timeout_per_read(Some(Duration::from_secs(120)))
                .tls_config(tls)
                .build();
            Ureq(config.into())
        }
    }

    impl Http for Ureq {
        fn get(&self, url: &str, max_bytes: u64) -> Result<Vec<u8>, String> {
            let mut request = self.0.get(url);
            if url == update::API_URL {
                request = request.header("Accept", "application/vnd.github+json");
            }
            let mut response = request.call().map_err(|e| e.to_string())?;
            update::accept_answer_from(url, response.get_uri().host())?;
            response
                .body_mut()
                .with_config()
                .limit(max_bytes)
                .read_to_vec()
                .map_err(|e| e.to_string())
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use quickbar_core::update::{Release, API_MAX_BYTES, API_URL};

        const URL: &str =
            "https://github.com/Aleonor1/quickbar/releases/download/v0.3.1/quickbar-setup.exe";

        /// Answers the download with "abc".
        struct Recorded;

        impl Http for Recorded {
            fn get(&self, url: &str, _max_bytes: u64) -> Result<Vec<u8>, String> {
                assert_eq!(url, URL);
                Ok(b"abc".to_vec())
            }
        }

        fn version(text: &str) -> Version {
            Version::parse(text).unwrap()
        }

        fn text(wide: &[u16]) -> String {
            assert_eq!(wide.last(), Some(&0));
            String::from_utf16(&wide[..wide.len() - 1]).unwrap()
        }

        #[test]
        fn writes_a_verified_installer_builds_its_command_line_and_the_cleanup_removes_it() {
            let dir =
                std::env::temp_dir().join(format!("quickbar-update-test-{}", std::process::id()));
            let install = Install {
                version: version("0.3.1"),
                url: URL.into(),
                size: 3,
                // SHA-256 of "abc" (FIPS 180-2, appendix B.1).
                sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into(),
            };
            let mut updater = Updater::new(version("0.3.0"), true);
            let body = updater.download(&Recorded, &install).unwrap();
            let path = write_installer(&dir, install.version, &body).unwrap();
            assert_eq!(path, dir.join("quickbar-setup-0.3.1.exe"));
            assert_eq!(fs::read(&path).unwrap(), b"abc");

            let (file, parameters) = installer_command(&path, version("0.3.0"));
            assert_eq!(text(&file), path.to_string_lossy());
            assert_eq!(
                text(&parameters),
                "/S /UPDATE /R /ARGS --updated-from=0.3.0"
            );

            cleanup(&dir).unwrap();
            assert!(!dir.exists());
            cleanup(&dir).unwrap();
        }

        /// A folder of its own in temp for the test `name`.
        fn test_dir(name: &str) -> PathBuf {
            std::env::temp_dir().join(format!(
                "quickbar-update-test-{}-{name}",
                std::process::id()
            ))
        }

        fn abc_install() -> Install {
            Install {
                version: version("0.3.1"),
                url: URL.into(),
                size: 3,
                sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into(),
            }
        }

        #[test]
        fn the_installer_is_written_to_a_folder_made_afresh() {
            let dir = test_dir("afresh");
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("other.exe"), b"left over").unwrap();
            fs::write(dir.join("quickbar-setup-0.3.1.exe"), b"planted").unwrap();
            let path = write_installer(&dir, version("0.3.1"), b"abc").unwrap();
            assert_eq!(fs::read(&path).unwrap(), b"abc");
            assert!(!dir.join("other.exe").exists());
            cleanup(&dir).unwrap();
        }

        #[test]
        fn the_installer_is_written_when_the_parent_folder_does_not_exist_yet() {
            let root = test_dir("no-parent");
            let dir = root.join("dev.quickbar.app").join("update");
            assert!(!root.exists());
            let path = write_installer(&dir, version("0.3.1"), b"abc").unwrap();
            assert_eq!(fs::read(&path).unwrap(), b"abc");
            assert!(dir.is_dir());
            // The folder is still made afresh: a file left in it by an earlier run is gone.
            fs::write(dir.join("other.exe"), b"left over").unwrap();
            write_installer(&dir, version("0.3.1"), b"abc").unwrap();
            assert!(!dir.join("other.exe").exists());
            cleanup(&root).unwrap();
        }

        #[test]
        fn an_installer_changed_after_it_was_verified_is_not_started() {
            let dir = test_dir("changed");
            let install = abc_install();
            for changed in [&b"abd"[..], b"abcd", b"ab"] {
                let path = write_installer(&dir, install.version, b"abc").unwrap();
                fs::write(&path, changed).unwrap();
                let mut started = false;
                let result = start_verified(&path, &install, || {
                    started = true;
                    Ok(())
                });
                assert_eq!(
                    result,
                    Err(
                        "the quickbar 0.3.1 installer changed after it was verified, so it was not started"
                            .into()
                    )
                );
                assert!(!started, "{changed:?}");
            }
            cleanup(&dir).unwrap();
        }

        #[test]
        fn while_it_starts_the_installer_cannot_be_changed_renamed_or_removed() {
            let dir = test_dir("locked");
            let install = abc_install();
            let path = write_installer(&dir, install.version, b"abc").unwrap();
            let moved = dir.join("moved.exe");
            let result = start_verified(&path, &install, || {
                assert!(fs::write(&path, b"abd").is_err());
                assert!(fs::OpenOptions::new().append(true).open(&path).is_err());
                assert!(fs::remove_file(&path).is_err());
                assert!(fs::rename(&path, &moved).is_err());
                // Reading, which starting it needs, is still allowed.
                assert_eq!(fs::read(&path).unwrap(), b"abc");
                Ok(())
            });
            assert_eq!(result, Ok(()));
            // The handle is closed once it returns.
            fs::remove_file(&path).unwrap();
            cleanup(&dir).unwrap();
        }

        #[test]
        fn a_start_that_fails_is_reported() {
            let dir = test_dir("fails");
            let install = abc_install();
            let path = write_installer(&dir, install.version, b"abc").unwrap();
            let result =
                start_verified(
                    &path,
                    &install,
                    || Err("ShellExecuteW failed with 2".into()),
                );
            assert_eq!(result, Err("ShellExecuteW failed with 2".into()));
            cleanup(&dir).unwrap();
            assert!(start_verified(&path, &install, || Ok(())).is_err());
        }

        #[test]
        fn shell_execute_starts_a_program_while_the_lock_is_held() {
            // A harmless program in place of the installer: whoami rejects
            // the installer's arguments and exits.
            let dir = test_dir("shell-execute");
            cleanup(&dir).unwrap();
            fs::create_dir(&dir).unwrap();
            let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
            let path = dir.join("quickbar-setup-0.3.1.exe");
            fs::copy(system.join("whoami.exe"), &path).unwrap();
            let lock = open_locked(&path).unwrap();
            assert_eq!(start_installer(&path, version("0.3.0")), Ok(()));
            drop(lock);
            // whoami may still hold its file for a moment after it starts.
            for _ in 0..50 {
                if cleanup(&dir).is_ok() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }

        #[test]
        fn the_client_waits_10_s_to_connect_and_120_s_for_each_read() {
            let client = Ureq::new(version("0.3.0"));
            let config = client.0.config();
            assert!(config.https_only());
            assert_eq!(config.timeouts().connect, Some(Duration::from_secs(10)));
            assert_eq!(config.timeout_per_read(), Some(Duration::from_secs(120)));
            // No total budget for the body or the headers: a slow line still
            // finishes, as long as each read makes progress.
            assert_eq!(config.timeouts().recv_body, None);
            assert_eq!(config.timeouts().recv_response, None);
            assert_eq!(config.timeouts().global, None);
        }

        #[test]
        fn an_api_answer_redirected_to_another_host_is_refused() {
            let api: ureq::http::Uri = API_URL.parse().unwrap();
            assert_eq!(update::accept_answer_from(API_URL, api.host()), Ok(()));
            let moved: ureq::http::Uri =
                "https://example.com/repos/Aleonor1/quickbar/releases/latest"
                    .parse()
                    .unwrap();
            assert_eq!(
                update::accept_answer_from(API_URL, moved.host()),
                Err("the answer came from example.com, not api.github.com".into())
            );
        }

        #[test]
        fn the_update_folder_is_in_local_app_data_outside_temp_and_the_install_folder() {
            // What `app_local_data_dir` resolves to in Tauri 2: the local data
            // folder joined with the bundle identifier. Canonical paths, so a
            // short (8.3) temp path compares as the long one.
            let config: serde_json::Value =
                serde_json::from_str(include_str!("../../tauri.conf.json")).unwrap();
            let local = fs::canonicalize(dirs::data_local_dir().unwrap()).unwrap();
            let dir = update_dir(&local.join(config["identifier"].as_str().unwrap()));
            assert_eq!(dir, local.join("dev.quickbar.app").join("update"));
            let temp = fs::canonicalize(std::env::temp_dir()).unwrap();
            assert!(
                !dir.starts_with(&temp),
                "{} is in {}",
                dir.display(),
                temp.display()
            );
            // The per-user installer installs to %LOCALAPPDATA%\<productName>.
            let install = local.join(config["productName"].as_str().unwrap());
            assert!(
                !dir.starts_with(&install),
                "{} is in {}",
                dir.display(),
                install.display()
            );
            // A test binary has no uninstall.exe next to it.
            assert!(!is_installed());
        }

        #[cfg(debug_assertions)]
        #[test]
        fn a_debug_build_says_updates_are_off() {
            assert_eq!(check_now(), Ok(update::DEV_BUILD.into()));
        }

        #[test]
        #[ignore = "asks the live GitHub API; run by hand"] // hygiene-allow: QB-22 AC 7 asks for this live check, run by hand only
        fn the_live_answer_of_this_repository_parses() {
            let current = update::current().unwrap();
            let body = Ureq::new(current).get(API_URL, API_MAX_BYTES).unwrap();
            let release = Release::parse(&body).unwrap();
            assert!(Version::parse(&release.tag).is_some(), "{}", release.tag);
        }
    }
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;

    #[test]
    fn elsewhere_the_check_is_not_supported() {
        assert_eq!(check_now(), Err("Not supported on this system".into()));
    }
}
