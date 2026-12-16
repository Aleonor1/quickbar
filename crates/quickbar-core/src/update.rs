//! Updates from GitHub Releases (QB-22): which release to install, the check
//! and download flow over an `Http` the shell implements, when to check, and
//! every text the user sees. No I/O here: the shell makes the requests,
//! writes the installer, and starts it.

use std::ffi::OsStr;
use std::fmt;

use serde::Deserialize;
use sha2::{Digest, Sha256};

/// The only address the update check asks.
pub const API_URL: &str = "https://api.github.com/repos/Aleonor1/quickbar/releases/latest";
/// The host the API answer must come from, after any redirect.
pub const API_HOST: &str = "api.github.com";
/// The only place an installer is downloaded from.
pub const DOWNLOAD_PREFIX: &str = "https://github.com/Aleonor1/quickbar/releases/download/";
/// The release asset that installs quickbar.
pub const ASSET_NAME: &str = "quickbar-setup.exe";
/// The largest installer accepted: 200 MB.
pub const MAX_SIZE: u64 = 200 * 1024 * 1024;
/// The largest answer accepted from the API: 1 MB.
pub const API_MAX_BYTES: u64 = 1024 * 1024;
/// Seconds after start of the first automatic check.
pub const FIRST_CHECK_SECS: u64 = 60;
/// Seconds between automatic checks.
pub const CHECK_EVERY_SECS: u64 = 24 * 60 * 60;
/// The longest the caller waits before it asks the schedule again.
pub const EVALUATE_EVERY_SECS: u64 = 60 * 60;
/// The command's answer in a debug build.
pub const DEV_BUILD: &str = "Updates are off in development builds.";

/// A release version: three numbers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

impl Version {
    /// `v0.3.1` or `0.3.1`: three numbers and nothing else.
    pub fn parse(text: &str) -> Option<Version> {
        let text = text.strip_prefix('v').unwrap_or(text);
        let numbers: Option<Vec<u64>> = text.split('.').map(number).collect();
        match numbers?[..] {
            [major, minor, patch] => Some(Version {
                major,
                minor,
                patch,
            }),
            _ => None,
        }
    }
}

/// Digits only: `parse` alone would also take a leading `+`.
fn number(part: &str) -> Option<u64> {
    if part.bytes().all(|b| b.is_ascii_digit()) {
        part.parse().ok()
    } else {
        None
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// The version of this build, `None` when the package version is not three
/// numbers (a pre-release such as `0.4.0-rc.1`). No updater runs then: there
/// is nothing to compare a release with.
pub fn current() -> Option<Version> {
    Version::parse(crate::version())
}

/// What the update check reads from GitHub's `releases/latest` answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub tag: String,
    pub draft: bool,
    pub prerelease: bool,
    /// The `quickbar-setup.exe` asset, when the release has one.
    pub asset: Option<Asset>,
}

/// A release asset as GitHub describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    pub url: String,
    pub size: u64,
    /// `sha256:<hex>`, computed by GitHub; `None` when GitHub has none.
    pub digest: Option<String>,
}

/// The fields of GitHub's answer the check reads; serde skips the others.
#[derive(Deserialize)]
struct ApiRelease {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<ApiAsset>,
}

#[derive(Deserialize)]
struct ApiAsset {
    name: String,
    browser_download_url: String,
    size: u64,
    digest: Option<String>,
}

impl Release {
    /// Reads the JSON answer of `API_URL`.
    pub fn parse(json: &[u8]) -> Result<Release, String> {
        let api: ApiRelease = serde_json::from_slice(json)
            .map_err(|e| format!("unexpected answer from GitHub ({e})"))?;
        let asset = api
            .assets
            .into_iter()
            .find(|asset| asset.name == ASSET_NAME)
            .map(|asset| Asset {
                url: asset.browser_download_url,
                size: asset.size,
                digest: asset.digest,
            });
        Ok(Release {
            tag: api.tag_name,
            draft: api.draft,
            prerelease: api.prerelease,
            asset,
        })
    }
}

/// What to do about the latest release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    /// Nothing newer to install.
    UpToDate,
    /// A newer version whose installer cannot be checked: never installed.
    Unverifiable { version: Version },
    /// A newer version, and this copy is portable: tell the user only.
    NotifyPortable { version: Version },
    /// Download, verify, and install this installer.
    Install(Install),
}

/// An installer to download and verify: where it is, its length, its SHA-256.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Install {
    pub version: Version,
    pub url: String,
    pub size: u64,
    /// Lowercase hex.
    pub sha256: String,
}

/// Decides about `release` for the running `current` version: `installed`
/// says this copy came from the installer; `skipped` lists versions whose
/// download did not match its digest in this process.
pub fn decide(
    current: Version,
    release: &Release,
    installed: bool,
    skipped: &[Version],
) -> Decision {
    let Some(version) = Version::parse(&release.tag) else {
        return Decision::UpToDate;
    };
    if release.draft || release.prerelease || version <= current || skipped.contains(&version) {
        return Decision::UpToDate;
    }
    match release
        .asset
        .as_ref()
        .and_then(|asset| verifiable(release, asset))
    {
        None => Decision::Unverifiable { version },
        Some(_) if !installed => Decision::NotifyPortable { version },
        Some((url, size, sha256)) => Decision::Install(Install {
            version,
            url,
            size,
            sha256,
        }),
    }
}

/// The asset's URL, size, and SHA-256 when it can be installed: a SHA-256
/// digest, the size cap, and exactly this release's download address, so no
/// dot segment or encoded character can leave the repository.
fn verifiable(release: &Release, asset: &Asset) -> Option<(String, u64, String)> {
    let sha256 = asset.digest.as_deref()?.strip_prefix("sha256:")?;
    let own_url = format!("{DOWNLOAD_PREFIX}{}/{ASSET_NAME}", release.tag);
    let hex = sha256.len() == 64 && sha256.bytes().all(|b| b.is_ascii_hexdigit());
    (hex && asset.url == own_url && asset.size <= MAX_SIZE)
        .then(|| (own_url, asset.size, sha256.to_ascii_lowercase()))
}

/// The SHA-256 of `bytes` in lowercase hex.
fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Whether `bytes` are the installer `install` describes: its length and its
/// SHA-256. The shell checks the file again through a locked handle right
/// before it starts it.
pub fn is_verified(bytes: &[u8], install: &Install) -> bool {
    bytes.len() as u64 == install.size && sha256_hex(bytes) == install.sha256
}

/// Refuses the answer to `url` when redirects brought it from `host` and
/// `url` is the API: that answer decides what to install, so it comes from
/// `API_HOST` only. An installer may come from any https host GitHub
/// redirects to: its length and SHA-256 decide.
pub fn accept_answer_from(url: &str, host: Option<&str>) -> Result<(), String> {
    if url != API_URL || host == Some(API_HOST) {
        return Ok(());
    }
    let host = host.unwrap_or("an address without a host");
    Err(format!("the answer came from {host}, not {API_HOST}"))
}

/// An https GET the shell performs.
pub trait Http {
    /// The body of `url`, refused when it is longer than `max_bytes`.
    fn get(&self, url: &str, max_bytes: u64) -> Result<Vec<u8>, String>;
}

/// The check and download flow of one process.
pub struct Updater {
    current: Version,
    installed: bool,
    skipped: Vec<Version>,
}

impl Updater {
    pub fn new(current: Version, installed: bool) -> Self {
        Updater {
            current,
            installed,
            skipped: Vec::new(),
        }
    }

    /// The version this updater compares releases with.
    pub fn current(&self) -> Version {
        self.current
    }

    /// Asks GitHub for the latest release and decides about it. `Err` is the
    /// text to show.
    pub fn check(&self, http: &dyn Http) -> Result<Decision, String> {
        let body = http
            .get(API_URL, API_MAX_BYTES)
            .map_err(|e| check_failed(&e))?;
        let release = Release::parse(&body).map_err(|e| check_failed(&e))?;
        Ok(decide(
            self.current,
            &release,
            self.installed,
            &self.skipped,
        ))
    }

    /// Downloads `install` and returns its bytes when their length and
    /// SHA-256 are the expected ones. A digest mismatch skips that version
    /// for the rest of the process. `Err` is a line for the log.
    pub fn download(&mut self, http: &dyn Http, install: &Install) -> Result<Vec<u8>, String> {
        let version = install.version;
        let body = http
            .get(&install.url, MAX_SIZE)
            .map_err(|e| format!("download quickbar {version} from {}: {e}", install.url))?;
        if body.len() as u64 != install.size {
            return Err(format!(
                "quickbar {version} download has {} bytes, expected {}",
                body.len(),
                install.size
            ));
        }
        if sha256_hex(&body) != install.sha256 {
            self.skipped.push(version);
            return Err(unverifiable(version));
        }
        Ok(body)
    }

    /// The text that answers a check that decided `decision`.
    pub fn answer(&self, decision: &Decision) -> String {
        match decision {
            Decision::UpToDate => up_to_date(self.current),
            Decision::Unverifiable { version } => unverifiable(*version),
            Decision::NotifyPortable { version } => portable(*version),
            Decision::Install(install) => will_install(install.version),
        }
    }
}

/// "quickbar <v> is up to date."
pub fn up_to_date(version: Version) -> String {
    format!("quickbar {version} is up to date.")
}

/// "quickbar <v> is available. It installs when the bar closes."
pub fn will_install(version: Version) -> String {
    format!("quickbar {version} is available. It installs when the bar closes.")
}

/// "quickbar <v> is available. This copy is portable: ..."
pub fn portable(version: Version) -> String {
    format!(
        "quickbar {version} is available. This copy is portable: get the new one from the Releases page."
    )
}

/// "quickbar <v> could not be verified, so it was not installed."
pub fn unverifiable(version: Version) -> String {
    format!("quickbar {version} could not be verified, so it was not installed.")
}

/// "Could not check for updates: <reason>."
pub fn check_failed(reason: &str) -> String {
    format!(
        "Could not check for updates: {}.",
        reason.trim_end_matches('.')
    )
}

/// The notification after an update: "quickbar was updated to <v>."
pub fn updated(version: Version) -> String {
    format!("quickbar was updated to {version}.")
}

/// The file name of a downloaded installer of `version`.
pub fn installer_file(version: Version) -> String {
    format!("quickbar-setup-{version}.exe")
}

/// The argument quickbar gets after an update: `--updated-from=<version>`.
const UPDATED_FROM: &str = "--updated-from=";

/// The installer's parameters: silent, as an update, restart quickbar after,
/// and pass it `--updated-from=<current>`.
pub fn installer_args(current: Version) -> String {
    format!("/S /UPDATE /R /ARGS {UPDATED_FROM}{current}")
}

/// The version quickbar was updated from, when its arguments say so. An
/// argument that is not Unicode is passed over.
pub fn updated_from<I, S>(args: I) -> Option<Version>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    args.into_iter()
        .find_map(|arg| Version::parse(arg.as_ref().to_str()?.strip_prefix(UPDATED_FROM)?))
}

/// When the automatic check runs: `FIRST_CHECK_SECS` after start, then
/// `CHECK_EVERY_SECS` after the last attempt. Never when turned off.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Schedule {
    enabled: bool,
    next: u64,
}

impl Schedule {
    /// `enabled` is the `autoUpdate` setting; `started` is when quickbar
    /// started, in unix seconds.
    pub fn new(enabled: bool, started: u64) -> Self {
        Schedule {
            enabled,
            next: started + FIRST_CHECK_SECS,
        }
    }

    /// Whether an automatic check is due at `now`.
    pub fn due(&self, now: u64) -> bool {
        self.enabled && now >= self.next
    }

    /// Records a check at `now`, whatever its result.
    pub fn attempted(&mut self, now: u64) {
        self.next = now + CHECK_EVERY_SECS;
    }

    /// How many seconds the caller waits before it asks `due` again: until
    /// the next check, and at most `EVALUATE_EVERY_SECS`.
    pub fn wait_secs(&self, now: u64) -> u64 {
        match self.next.saturating_sub(now) {
            0 => EVALUATE_EVERY_SECS,
            left => left.min(EVALUATE_EVERY_SECS),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::ffi::OsString;

    /// A `releases/latest` answer recorded from GitHub (v0.2.0, which has no
    /// assets), with tag v0.3.1 and the two assets `release.yml` uploads in
    /// the shape GitHub sends them.
    const RECORDED: &str = include_str!("../fixtures/github-releases-latest.json");
    const SETUP_URL: &str =
        "https://github.com/Aleonor1/quickbar/releases/download/v0.3.1/quickbar-setup.exe";
    /// SHA-256 of "abc" (FIPS 180-2, appendix B.1).
    const ABC_SHA256: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    fn v(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    /// The recorded answer with `edit` applied to its JSON.
    fn recorded_with(edit: impl FnOnce(&mut serde_json::Value)) -> Vec<u8> {
        let mut doc: serde_json::Value = serde_json::from_str(RECORDED).unwrap();
        edit(&mut doc);
        serde_json::to_vec(&doc).unwrap()
    }

    fn setup_asset(doc: &mut serde_json::Value) -> &mut serde_json::Value {
        doc["assets"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|a| a["name"] == ASSET_NAME)
            .unwrap()
    }

    /// A release of `tag` whose installer is "abc".
    fn release(tag: &str) -> Release {
        Release {
            tag: tag.into(),
            draft: false,
            prerelease: false,
            asset: Some(Asset {
                url: format!("{DOWNLOAD_PREFIX}{tag}/{ASSET_NAME}"),
                size: 3,
                digest: Some(format!("sha256:{ABC_SHA256}")),
            }),
        }
    }

    fn abc_install(version: &str) -> Install {
        Install {
            version: v(version),
            url: format!("{DOWNLOAD_PREFIX}v{version}/{ASSET_NAME}"),
            size: 3,
            sha256: ABC_SHA256.into(),
        }
    }

    /// An `Http` that answers from recorded bodies and records each request.
    struct FakeHttp {
        answers: Vec<(&'static str, Result<Vec<u8>, String>)>,
        requests: RefCell<Vec<(String, u64)>>,
    }

    impl FakeHttp {
        fn new(answers: Vec<(&'static str, Result<Vec<u8>, String>)>) -> Self {
            FakeHttp {
                answers,
                requests: RefCell::default(),
            }
        }

        fn requests(&self) -> Vec<(String, u64)> {
            self.requests.borrow().clone()
        }
    }

    impl Http for FakeHttp {
        fn get(&self, url: &str, max_bytes: u64) -> Result<Vec<u8>, String> {
            self.requests.borrow_mut().push((url.into(), max_bytes));
            let (_, answer) = self.answers.iter().find(|(u, _)| *u == url).unwrap();
            answer.clone()
        }
    }

    /// An argument that is not valid Unicode, as Windows or Unix can pass it.
    fn not_unicode() -> OsString {
        #[cfg(windows)]
        let arg = {
            use std::os::windows::ffi::OsStringExt;
            OsString::from_wide(&[0xD800])
        };
        #[cfg(not(windows))]
        let arg = {
            use std::os::unix::ffi::OsStringExt;
            OsString::from_vec(vec![0xff])
        };
        assert!(arg.to_str().is_none());
        arg
    }

    // AC 1: versions.

    #[test]
    fn a_version_parses_with_or_without_the_v() {
        assert_eq!(Version::parse("v0.3.1"), Version::parse("0.3.1"));
        assert_eq!(
            Version::parse("v0.3.1"),
            Some(Version {
                major: 0,
                minor: 3,
                patch: 1
            })
        );
        assert_eq!(v("v12.0.7").to_string(), "12.0.7");
    }

    #[test]
    fn versions_order_by_number_not_by_text() {
        assert!(v("0.10.0") > v("0.9.9"));
        assert!(v("1.0.0") > v("0.99.99"));
        assert!(v("0.3.1") > v("0.3.0"));
        assert!(v("0.3.0") == v("v0.3.0"));
    }

    #[test]
    fn anything_but_three_numbers_is_not_a_version() {
        for bad in [
            "v1.2",
            "v1.2.3-beta",
            "1.2.3.4",
            "x1.2.3",
            "",
            "v",
            "1..3",
            "1.2.+3",
            "V1.2.3",
            " 1.2.3",
            "99999999999999999999.0.0",
            "0.4.0-rc.1",
        ] {
            assert_eq!(Version::parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn the_current_version_is_the_package_version_when_it_is_a_release_version() {
        // A package version such as 0.4.0-rc.1 gives None, and then no
        // updater runs: nothing falls back to 0.0.0.
        assert_eq!(current(), Version::parse(crate::version()));
        assert_eq!(
            current().map(|version| version.to_string()),
            Some(crate::version().to_string())
        );
    }

    // AC 2: the recorded GitHub answer.

    #[test]
    fn reads_the_setup_asset_of_the_recorded_answer() {
        let release = Release::parse(RECORDED.as_bytes()).unwrap();
        assert_eq!(
            release,
            Release {
                tag: "v0.3.1".into(),
                draft: false,
                prerelease: false,
                asset: Some(Asset {
                    url: SETUP_URL.into(),
                    size: 4_718_592,
                    digest: Some(
                        "sha256:9b1e6c4f2a8d7e3b5c0f1a9d8e7c6b5a4f3e2d1c0b9a8f7e6d5c4b3a2f1e0d9c"
                            .into()
                    ),
                }),
            }
        );
        assert_eq!(
            decide(v("0.3.0"), &release, true, &[]),
            Decision::Install(Install {
                version: v("0.3.1"),
                url: SETUP_URL.into(),
                size: 4_718_592,
                sha256: "9b1e6c4f2a8d7e3b5c0f1a9d8e7c6b5a4f3e2d1c0b9a8f7e6d5c4b3a2f1e0d9c".into(),
            })
        );
    }

    #[test]
    fn a_null_digest_is_read_as_none_and_is_not_installed() {
        let json = recorded_with(|doc| setup_asset(doc)["digest"] = serde_json::Value::Null);
        let release = Release::parse(&json).unwrap();
        assert_eq!(release.asset.as_ref().unwrap().digest, None);
        assert_eq!(
            decide(v("0.3.0"), &release, true, &[]),
            Decision::Unverifiable {
                version: v("0.3.1")
            }
        );
        let json = recorded_with(|doc| {
            setup_asset(doc).as_object_mut().unwrap().remove("digest");
        });
        assert_eq!(Release::parse(&json).unwrap().asset.unwrap().digest, None);
    }

    #[test]
    fn a_release_without_the_setup_asset_is_not_installed() {
        let json = recorded_with(|doc| setup_asset(doc)["name"] = "quickbar-setup.msi".into());
        let release = Release::parse(&json).unwrap();
        assert_eq!(release.asset, None);
        assert_eq!(
            decide(v("0.3.0"), &release, true, &[]),
            Decision::Unverifiable {
                version: v("0.3.1")
            }
        );
        let json = recorded_with(|doc| doc["assets"] = serde_json::json!([]));
        assert_eq!(Release::parse(&json).unwrap().asset, None);
    }

    #[test]
    fn a_digest_of_another_algorithm_is_not_installed() {
        let sha512 = format!("sha512:{}", "ab".repeat(64));
        let json = recorded_with(|doc| setup_asset(doc)["digest"] = sha512.into());
        let release = Release::parse(&json).unwrap();
        assert_eq!(
            decide(v("0.3.0"), &release, true, &[]),
            Decision::Unverifiable {
                version: v("0.3.1")
            }
        );
    }

    #[test]
    fn a_prerelease_or_a_draft_is_not_installed() {
        for field in ["prerelease", "draft"] {
            let json = recorded_with(|doc| doc[field] = true.into());
            let release = Release::parse(&json).unwrap();
            assert!(release.prerelease || release.draft, "{field}");
            assert_eq!(
                decide(v("0.3.0"), &release, true, &[]),
                Decision::UpToDate,
                "{field}"
            );
        }
    }

    #[test]
    fn malformed_json_is_an_error() {
        for bad in [
            &b"{ \"tag_name\": "[..],
            b"",
            b"[]",
            b"{\"message\":\"Not Found\"}",
        ] {
            let error = Release::parse(bad).unwrap_err();
            assert!(
                error.starts_with("unexpected answer from GitHub"),
                "{error}"
            );
        }
    }

    // AC 3: the decision table.

    #[test]
    fn decides_every_row_of_the_table() {
        let current = v("0.3.0");
        let install = Decision::Install(abc_install("0.3.1"));
        let newer = release("v0.3.1");
        assert_eq!(decide(current, &newer, true, &[]), install);
        assert_eq!(
            decide(current, &release("v0.3.0"), true, &[]),
            Decision::UpToDate
        );
        assert_eq!(
            decide(current, &release("v0.2.9"), true, &[]),
            Decision::UpToDate
        );
        assert_eq!(
            decide(current, &release("v0.3.0"), false, &[]),
            Decision::UpToDate
        );
        assert_eq!(
            decide(current, &newer, false, &[]),
            Decision::NotifyPortable {
                version: v("0.3.1")
            }
        );
        assert_eq!(
            decide(current, &newer, true, &[v("0.3.1")]),
            Decision::UpToDate
        );
        assert_eq!(decide(current, &newer, true, &[v("0.3.2")]), install);
        let mut tagless = release("nightly");
        tagless.tag = "nightly".into();
        assert_eq!(decide(current, &tagless, true, &[]), Decision::UpToDate);
    }

    #[test]
    fn an_installer_from_anywhere_else_is_not_installed() {
        let unverifiable = Decision::Unverifiable {
            version: v("0.3.1"),
        };
        for url in [
            "https://github.com/Someone/quickbar/releases/download/v0.3.1/quickbar-setup.exe",
            "https://github.com/Aleonor1/other/releases/download/v0.3.1/quickbar-setup.exe",
            "https://example.com/Aleonor1/quickbar/releases/download/v0.3.1/quickbar-setup.exe",
            "http://github.com/Aleonor1/quickbar/releases/download/v0.3.1/quickbar-setup.exe",
            "https://github.com/Aleonor1/quickbar/releases/download/v0.3.0/quickbar-setup.exe",
            "https://github.com/Aleonor1/quickbar/releases/download/v0.3.1/evil.exe",
            "https://github.com/Aleonor1/quickbar/releases/download/../../../../Someone/x/releases/download/v0.3.1/quickbar-setup.exe",
            "https://github.com/Aleonor1/quickbar/releases/download/v0.3.1/quickbar-setup.exe?x",
        ] {
            let mut moved = release("v0.3.1");
            moved.asset.as_mut().unwrap().url = url.into();
            assert_eq!(decide(v("0.3.0"), &moved, true, &[]), unverifiable, "{url}");
            assert_eq!(decide(v("0.3.0"), &moved, false, &[]), unverifiable, "{url}");
        }
    }

    #[test]
    fn an_installer_over_the_size_cap_is_not_installed() {
        let mut big = release("v0.3.1");
        big.asset.as_mut().unwrap().size = MAX_SIZE + 1;
        assert_eq!(
            decide(v("0.3.0"), &big, true, &[]),
            Decision::Unverifiable {
                version: v("0.3.1")
            }
        );
        big.asset.as_mut().unwrap().size = MAX_SIZE;
        assert!(matches!(
            decide(v("0.3.0"), &big, true, &[]),
            Decision::Install(_)
        ));
        assert_eq!(MAX_SIZE, 200 * 1024 * 1024);
    }

    #[test]
    fn a_digest_must_be_sha256_and_64_hex_digits() {
        let unverifiable = Decision::Unverifiable {
            version: v("0.3.1"),
        };
        for digest in [
            format!("sha256:{}", &ABC_SHA256[1..]),
            format!("sha256:{ABC_SHA256}0"),
            format!("sha256:{}g", &ABC_SHA256[1..]),
            format!("SHA256:{ABC_SHA256}"),
            ABC_SHA256.to_string(),
        ] {
            let mut odd = release("v0.3.1");
            odd.asset.as_mut().unwrap().digest = Some(digest.clone());
            assert_eq!(
                decide(v("0.3.0"), &odd, true, &[]),
                unverifiable,
                "{digest}"
            );
        }
        let mut upper = release("v0.3.1");
        upper.asset.as_mut().unwrap().digest =
            Some(format!("sha256:{}", ABC_SHA256.to_uppercase()));
        assert_eq!(
            decide(v("0.3.0"), &upper, true, &[]),
            Decision::Install(abc_install("0.3.1"))
        );
    }

    #[test]
    fn a_tag_without_the_v_still_names_its_own_download() {
        let plain = release("0.3.1");
        assert_eq!(
            decide(v("0.3.0"), &plain, true, &[]),
            Decision::Install(Install {
                url: format!("{DOWNLOAD_PREFIX}0.3.1/{ASSET_NAME}"),
                ..abc_install("0.3.1")
            })
        );
    }

    // AC 4: the flow over a fake `Http`.

    #[test]
    fn check_asks_exactly_the_api_url_and_decides() {
        let http = FakeHttp::new(vec![(API_URL, Ok(RECORDED.as_bytes().to_vec()))]);
        let updater = Updater::new(v("0.3.0"), true);
        let decision = updater.check(&http).unwrap();
        assert!(
            matches!(decision, Decision::Install(Install { version, .. }) if version == v("0.3.1"))
        );
        assert_eq!(http.requests(), [(API_URL.to_string(), API_MAX_BYTES)]);
        let portable = Updater::new(v("0.3.0"), false);
        assert_eq!(
            portable.check(&http).unwrap(),
            Decision::NotifyPortable {
                version: v("0.3.1")
            }
        );
        let newest = Updater::new(v("0.3.1"), true);
        assert_eq!(newest.check(&http).unwrap(), Decision::UpToDate);
    }

    #[test]
    fn an_http_error_or_a_bad_answer_cannot_check() {
        let offline = FakeHttp::new(vec![(API_URL, Err("dns error: no such host".into()))]);
        let updater = Updater::new(v("0.3.0"), true);
        assert_eq!(
            updater.check(&offline),
            Err("Could not check for updates: dns error: no such host.".into())
        );
        let garbled = FakeHttp::new(vec![(API_URL, Ok(b"<html>".to_vec()))]);
        let error = updater.check(&garbled).unwrap_err();
        assert!(
            error.starts_with("Could not check for updates: unexpected answer from GitHub"),
            "{error}"
        );
        assert!(error.ends_with('.') && !error.ends_with(".."), "{error}");
    }

    #[test]
    fn download_asks_exactly_the_asset_url_with_the_cap_and_returns_a_correct_body() {
        let install = abc_install("0.3.1");
        let http = FakeHttp::new(vec![(SETUP_URL, Ok(b"abc".to_vec()))]);
        let mut updater = Updater::new(v("0.3.0"), true);
        assert_eq!(updater.download(&http, &install), Ok(b"abc".to_vec()));
        assert_eq!(http.requests(), [(SETUP_URL.to_string(), MAX_SIZE)]);
    }

    #[test]
    fn a_body_of_the_wrong_length_is_rejected_and_the_version_is_kept() {
        let install = abc_install("0.3.1");
        for body in [&b"ab"[..], b"abcd"] {
            let http = FakeHttp::new(vec![
                (SETUP_URL, Ok(body.to_vec())),
                (API_URL, Ok(RECORDED.as_bytes().to_vec())),
            ]);
            let mut updater = Updater::new(v("0.3.0"), true);
            let error = updater.download(&http, &install).unwrap_err();
            assert_eq!(
                error,
                format!(
                    "quickbar 0.3.1 download has {} bytes, expected 3",
                    body.len()
                )
            );
            // A short read is not a forgery: the next check offers it again.
            assert!(matches!(updater.check(&http), Ok(Decision::Install(_))));
        }
    }

    #[test]
    fn a_body_with_one_byte_changed_is_rejected_and_skipped_for_the_process() {
        let http = FakeHttp::new(vec![
            (SETUP_URL, Ok(b"abd".to_vec())),
            (API_URL, Ok(RECORDED.as_bytes().to_vec())),
        ]);
        let mut updater = Updater::new(v("0.3.0"), true);
        assert!(matches!(updater.check(&http), Ok(Decision::Install(_))));
        assert_eq!(
            updater.download(&http, &abc_install("0.3.1")),
            Err("quickbar 0.3.1 could not be verified, so it was not installed.".into())
        );
        assert_eq!(updater.check(&http), Ok(Decision::UpToDate));
        // Only that version: a later one is offered again.
        let later = recorded_with(|doc| {
            doc["tag_name"] = "v0.3.2".into();
            setup_asset(doc)["browser_download_url"] =
                format!("{DOWNLOAD_PREFIX}v0.3.2/{ASSET_NAME}").into();
        });
        let later = FakeHttp::new(vec![(API_URL, Ok(later))]);
        assert!(matches!(
            updater.check(&later),
            Ok(Decision::Install(Install { version, .. })) if version == v("0.3.2")
        ));
    }

    #[test]
    fn a_download_that_fails_says_which_version_and_why() {
        let http = FakeHttp::new(vec![(SETUP_URL, Err("timed out".into()))]);
        let mut updater = Updater::new(v("0.3.0"), true);
        assert_eq!(
            updater.download(&http, &abc_install("0.3.1")),
            Err(format!(
                "download quickbar 0.3.1 from {SETUP_URL}: timed out"
            ))
        );
    }

    #[test]
    fn an_installer_on_disk_is_verified_by_its_length_and_sha256() {
        let install = abc_install("0.3.1");
        assert!(is_verified(b"abc", &install));
        for changed in [&b"abd"[..], b"ab", b"abcd", b""] {
            assert!(!is_verified(changed, &install), "{changed:?}");
        }
    }

    #[test]
    fn the_api_answer_must_come_from_the_api_host() {
        assert_eq!(API_HOST, "api.github.com");
        assert_eq!(accept_answer_from(API_URL, Some("api.github.com")), Ok(()));
        assert_eq!(
            accept_answer_from(API_URL, Some("evil.example")),
            Err("the answer came from evil.example, not api.github.com".into())
        );
        assert_eq!(
            accept_answer_from(API_URL, None),
            Err("the answer came from an address without a host, not api.github.com".into())
        );
        // An installer may come from GitHub's download host: its length and
        // SHA-256 decide.
        assert_eq!(
            accept_answer_from(SETUP_URL, Some("release-assets.githubusercontent.com")),
            Ok(())
        );
    }

    // AC 5: installer arguments, the schedule, and the texts.

    #[test]
    fn installer_args_and_updated_from_round_trip() {
        assert_eq!(
            installer_args(v("0.3.0")),
            "/S /UPDATE /R /ARGS --updated-from=0.3.0"
        );
        let passed = installer_args(v("1.20.3"));
        let (_, after) = passed.split_once("/ARGS ").unwrap();
        assert_eq!(updated_from([after]), Some(v("1.20.3")));
        assert_eq!(
            updated_from(["quickbar.exe", "--updated-from=0.3.0"]),
            Some(v("0.3.0"))
        );
        assert_eq!(updated_from(["quickbar.exe"]), None);
        assert_eq!(updated_from(["--autostart", "--updated-from"]), None);
        assert_eq!(updated_from(["--updated-from=soon"]), None);
        // What `std::env::args_os` gives: an argument that is not Unicode
        // is passed over, not a panic.
        let args = vec![
            OsString::from("quickbar.exe"),
            not_unicode(),
            OsString::from("--updated-from=0.2.9"),
        ];
        assert_eq!(updated_from(args), Some(v("0.2.9")));
        assert_eq!(updated_from(vec![not_unicode()]), None);
        assert_eq!(installer_file(v("0.3.1")), "quickbar-setup-0.3.1.exe");
    }

    #[test]
    fn the_first_check_is_due_a_minute_after_start() {
        let schedule = Schedule::new(true, 1_000);
        assert!(!schedule.due(1_000));
        assert!(!schedule.due(1_059));
        assert!(schedule.due(1_060));
        assert!(schedule.due(5_000));
        assert_eq!(schedule.wait_secs(1_000), 60);
        assert_eq!(schedule.wait_secs(1_045), 15);
    }

    #[test]
    fn the_next_check_is_due_a_day_after_the_last_attempt() {
        let mut schedule = Schedule::new(true, 1_000);
        schedule.attempted(1_060);
        assert!(!schedule.due(1_060));
        assert!(!schedule.due(1_060 + 24 * 3600 - 1));
        assert!(schedule.due(1_060 + 24 * 3600));
        assert!(schedule.due(1_060 + 30 * 3600));
        assert_eq!(schedule.wait_secs(1_060), 3600);
        assert_eq!(schedule.wait_secs(1_060 + 24 * 3600 - 10), 10);
        assert_eq!(schedule.wait_secs(1_060 + 24 * 3600), 3600);
    }

    #[test]
    fn a_schedule_that_is_off_is_never_due() {
        let mut schedule = Schedule::new(false, 1_000);
        assert!(!schedule.due(1_060));
        assert!(!schedule.due(1_000_000));
        assert_eq!(schedule.wait_secs(1_000_000), 3600);
        schedule.attempted(1_000_000);
        assert!(!schedule.due(1_000_000 + 25 * 3600));
    }

    #[test]
    fn every_text_matches_the_spec() {
        let new = v("0.3.1");
        assert_eq!(up_to_date(v("0.3.0")), "quickbar 0.3.0 is up to date.");
        assert_eq!(
            will_install(new),
            "quickbar 0.3.1 is available. It installs when the bar closes."
        );
        assert_eq!(
            portable(new),
            "quickbar 0.3.1 is available. This copy is portable: get the new one from the Releases page."
        );
        assert_eq!(
            unverifiable(new),
            "quickbar 0.3.1 could not be verified, so it was not installed."
        );
        assert_eq!(
            check_failed("timed out"),
            "Could not check for updates: timed out."
        );
        assert_eq!(
            check_failed("http status: 403."),
            "Could not check for updates: http status: 403."
        );
        assert_eq!(DEV_BUILD, "Updates are off in development builds.");
        assert_eq!(updated(new), "quickbar was updated to 0.3.1.");
    }

    #[test]
    fn the_answer_to_a_check_names_the_version() {
        let updater = Updater::new(v("0.3.0"), true);
        let new = v("0.3.1");
        assert_eq!(updater.current(), v("0.3.0"));
        assert_eq!(updater.answer(&Decision::UpToDate), up_to_date(v("0.3.0")));
        assert_eq!(
            updater.answer(&Decision::Install(abc_install("0.3.1"))),
            will_install(new)
        );
        assert_eq!(
            updater.answer(&Decision::NotifyPortable { version: new }),
            portable(new)
        );
        assert_eq!(
            updater.answer(&Decision::Unverifiable { version: new }),
            unverifiable(new)
        );
    }

    #[test]
    fn the_addresses_are_the_repository_s_own() {
        assert_eq!(
            API_URL,
            "https://api.github.com/repos/Aleonor1/quickbar/releases/latest"
        );
        assert_eq!(
            DOWNLOAD_PREFIX,
            "https://github.com/Aleonor1/quickbar/releases/download/"
        );
        assert_eq!(ASSET_NAME, "quickbar-setup.exe");
    }
}
