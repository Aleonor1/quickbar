//! App icons: the PNG encoding of the bitmaps the shell reads, a store that
//! keeps them in memory and in a cache folder, and the background work that
//! fills it. The shell reads the bitmaps; nothing here calls the OS.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use base64::Engine as _;

/// Encodes `pixels`, 32-bit premultiplied BGRA rows from the top down (as
/// Windows returns them), as an RGBA PNG with straight alpha. `None` when the
/// buffer does not hold `width * height` pixels, or when every pixel is fully
/// transparent: that image is no icon.
pub fn png_from_bgra(width: u32, height: u32, pixels: &[u8]) -> Option<Vec<u8>> {
    let size = (width as usize)
        .checked_mul(height as usize)?
        .checked_mul(4)?;
    if size == 0 || pixels.len() != size || pixels.chunks_exact(4).all(|p| p[3] == 0) {
        return None;
    }
    let rgba: Vec<u8> = pixels
        .chunks_exact(4)
        .flat_map(|p| {
            let alpha = p[3];
            let straight = |channel| unpremultiply(channel, alpha);
            [straight(p[2]), straight(p[1]), straight(p[0]), alpha]
        })
        .collect();
    let mut png = Vec::new();
    let mut encoder = png::Encoder::new(&mut png, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    // Writing a buffer of the size checked above into memory cannot fail.
    let mut writer = encoder.write_header().ok()?;
    writer.write_image_data(&rgba).ok()?;
    writer.finish().ok()?;
    Some(png)
}

/// A premultiplied channel as a straight one, rounded; clamped so a channel
/// above its alpha (invalid input) cannot wrap around.
fn unpremultiply(channel: u8, alpha: u8) -> u8 {
    if alpha == 0 {
        return 0;
    }
    let (channel, alpha) = (u32::from(channel), u32::from(alpha));
    ((channel * 255 + alpha / 2) / alpha).min(255) as u8
}

/// The 64-bit FNV-1a hash of the UTF-8 bytes of `source`: the same on every
/// run and platform, and no allocation on the search path.
fn key(source: &str) -> u64 {
    source.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// The cache file name of the icon of `source`: its key in hex.
pub fn file_name(source: &str) -> String {
    format!("{:016x}.png", key(source))
}

/// The key a cache file name stands for; `None` for any other file.
fn key_of_file(name: &str) -> Option<u64> {
    let hex = name.strip_suffix(".png").filter(|hex| hex.len() == 16)?;
    u64::from_str_radix(hex, 16).ok()
}

fn data_url(png: &[u8]) -> Arc<str> {
    let base64 = base64::engine::general_purpose::STANDARD.encode(png);
    format!("data:image/png;base64,{base64}").into()
}

/// Whether `bytes` decode as a whole PNG; a file cut short does not.
fn is_png(bytes: &[u8]) -> bool {
    let Ok(mut reader) = png::Decoder::new(Cursor::new(bytes)).read_info() else {
        return false;
    };
    let mut pixels = vec![0; reader.output_buffer_size().unwrap_or(0)];
    reader.next_frame(&mut pixels).is_ok()
}

/// The icons of the apps by source, as `data:` URLs the UI shows as they are,
/// each also saved as a PNG file in a cache folder so the next start has them
/// at once. Shared by the apps provider (reads) and the icon thread (writes).
#[derive(Debug, Default)]
pub struct IconStore {
    dir: Option<PathBuf>,
    /// By key, which is all a saved icon's file name tells of its source.
    icons: RwLock<HashMap<u64, Arc<str>>>,
}

impl IconStore {
    /// An empty store that saves into `dir` (`None`: memory only). Nothing is
    /// read until `load`.
    pub fn new(dir: Option<PathBuf>) -> Self {
        IconStore {
            dir,
            icons: RwLock::default(),
        }
    }

    /// Reads the icons saved in the folder. A missing folder, a file that
    /// cannot be read or is not a whole PNG, and a file not named as `put`
    /// names them are skipped: that app shows its glyph until its icon is
    /// read again. Returns whether any icon loaded.
    pub fn load(&self) -> bool {
        let Some(entries) = self.dir.as_ref().and_then(|dir| fs::read_dir(dir).ok()) else {
            return false;
        };
        let loaded: Vec<(u64, Arc<str>)> = entries
            .flatten()
            .filter_map(|entry| {
                let key = key_of_file(entry.file_name().to_str()?)?;
                let bytes = fs::read(entry.path()).ok().filter(|bytes| is_png(bytes))?;
                Some((key, data_url(&bytes)))
            })
            .collect();
        let any = !loaded.is_empty();
        self.icons.write().unwrap().extend(loaded);
        any
    }

    /// The icon of `source` as a `data:image/png;base64,` URL, shared: a
    /// result that carries it copies no image.
    pub fn get(&self, source: &str) -> Option<Arc<str>> {
        self.icons.read().unwrap().get(&key(source)).cloned()
    }

    fn contains(&self, source: &str) -> bool {
        self.icons.read().unwrap().contains_key(&key(source))
    }

    /// Keeps `png` as the icon of `source` and saves it, unless it is the icon
    /// already kept. Returns whether the icon was added or replaced. A save
    /// that fails keeps the icon for this run; the next start reads it from
    /// the shell again.
    pub fn put(&self, source: &str, png: &[u8]) -> bool {
        let url = data_url(png);
        {
            let mut icons = self.icons.write().unwrap();
            let key = key(source);
            if icons.get(&key) == Some(&url) {
                return false;
            }
            icons.insert(key, url);
        }
        if let Some(dir) = &self.dir {
            let path = dir.join(file_name(source));
            let _ = fs::create_dir_all(dir).and_then(|()| fs::write(path, png));
        }
        true
    }
}

/// The icon work the shell runs on its icon thread after each apps index
/// publish. It remembers which sources it asked for during this process.
#[derive(Debug, Default)]
pub struct IconWork {
    asked: HashSet<String>,
}

impl IconWork {
    pub fn new() -> Self {
        Self::default()
    }

    /// One pass over `sources`, the apps' icon sources. `extract` reads the
    /// icon of a source as PNG bytes, or `None` when there is no usable one.
    ///
    /// First the sources the store has no icon for, then the ones it already
    /// had (saved by an earlier run), so a changed app icon is picked up.
    /// Each source is asked at most once per process: a later pass (after an
    /// apps index refresh) asks only new sources, and a source with no icon
    /// keeps its glyph until the next start. `changed` is called once after
    /// each of the two batches that added or replaced an icon.
    pub fn run(
        &mut self,
        store: &IconStore,
        sources: &[String],
        extract: impl Fn(&str) -> Option<Vec<u8>>,
        mut changed: impl FnMut(),
    ) {
        let (missing, stored): (Vec<&String>, Vec<&String>) = sources
            .iter()
            .filter(|source| !self.asked.contains(*source))
            .partition(|source| !store.contains(source));
        for batch in [missing, stored] {
            let mut any = false;
            for source in batch {
                if self.asked.insert(source.clone()) {
                    if let Some(png) = extract(source) {
                        any |= store.put(source, &png);
                    }
                }
            }
            if any {
                changed();
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::tests::temp_dir;
    use std::cell::RefCell;
    use std::fs;
    use std::io::Cursor;

    /// A 2x2 image: opaque red, half-transparent green (premultiplied),
    /// fully transparent, opaque white.
    const BGRA: [u8; 16] = [
        0, 0, 255, 255, // opaque red
        0, 64, 0, 128, // green at half alpha, premultiplied: 128 * 128 / 255
        0, 0, 0, 0, // fully transparent
        255, 255, 255, 255, // opaque white
    ];

    /// The RGBA pixels and size of a PNG.
    fn decode(png: &[u8]) -> (u32, u32, Vec<u8>) {
        let mut reader = png::Decoder::new(Cursor::new(png)).read_info().unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut pixels).unwrap();
        assert_eq!(info.color_type, png::ColorType::Rgba);
        assert_eq!(info.bit_depth, png::BitDepth::Eight);
        pixels.truncate(info.buffer_size());
        (info.width, info.height, pixels)
    }

    /// A small valid PNG whose one pixel has this red value.
    pub(crate) fn sample_png(red: u8) -> Vec<u8> {
        png_from_bgra(1, 1, &[0, 0, red, 255]).unwrap()
    }

    fn data_url(png: &[u8]) -> Arc<str> {
        use base64::Engine;
        let base64 = base64::engine::general_purpose::STANDARD.encode(png);
        format!("data:image/png;base64,{base64}").into()
    }

    #[test]
    fn encodes_premultiplied_bgra_as_straight_rgba_and_decodes_back() {
        let png = png_from_bgra(2, 2, &BGRA).unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        let (width, height, rgba) = decode(&png);
        assert_eq!((width, height), (2, 2));
        assert_eq!(
            rgba,
            [
                255, 0, 0, 255, // red stays red
                0, 128, 0, 128, // 64 * 255 / 128, rounded: full green at half alpha
                0, 0, 0, 0, // transparent stays transparent
                255, 255, 255, 255,
            ]
        );
    }

    #[test]
    fn a_premultiplied_channel_above_its_alpha_is_clamped() {
        // Not valid premultiplied data, but it must not wrap around.
        let (_, _, rgba) = decode(&png_from_bgra(1, 1, &[200, 10, 90, 100]).unwrap());
        assert_eq!(rgba, [230, 26, 255, 100]);
    }

    #[test]
    fn a_buffer_of_the_wrong_length_is_rejected() {
        assert_eq!(png_from_bgra(2, 2, &BGRA[..12]), None);
        assert_eq!(png_from_bgra(2, 2, &[BGRA, BGRA].concat()), None);
        assert_eq!(png_from_bgra(1, 2, &BGRA), None);
        assert_eq!(png_from_bgra(0, 0, &[]), None);
        assert_eq!(png_from_bgra(u32::MAX, u32::MAX, &BGRA), None);
    }

    #[test]
    fn an_all_transparent_image_is_no_icon() {
        // Colour without alpha is still nothing to see.
        let clear = [9, 9, 9, 0].repeat(4);
        assert_eq!(png_from_bgra(2, 2, &clear), None);
        let mut one_dot = clear.clone();
        one_dot[7] = 1;
        assert!(png_from_bgra(2, 2, &one_dot).is_some());
    }

    #[test]
    fn the_file_name_of_a_source_is_a_stable_hash() {
        // Fixed values: a change here orphans every cached icon.
        assert_eq!(file_name(""), "cbf29ce484222325.png");
        assert_eq!(
            file_name("C:\\ProgramData\\Microsoft\\Windows\\Start Menu\\Programs\\Notepad.lnk"),
            "5f09ca5683a0f3a5.png"
        );
        assert_eq!(
            file_name("shell:AppsFolder\\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"),
            "c66942804269a448.png"
        );
        assert_ne!(file_name("a"), file_name("A"));
    }

    #[test]
    fn a_stored_icon_is_a_png_data_url() {
        let store = IconStore::new(None);
        assert_eq!(store.get("app.lnk"), None);
        assert!(store.put("app.lnk", &sample_png(10)));
        let url = store.get("app.lnk").unwrap();
        assert_eq!(url, data_url(&sample_png(10)));
        assert!(url.starts_with("data:image/png;base64,iVBORw0KGgo"));
        assert_eq!(store.get("other.lnk"), None);
    }

    #[test]
    fn put_reports_a_change_only_for_a_new_or_different_icon() {
        let store = IconStore::new(None);
        assert!(store.put("app.lnk", &sample_png(10)));
        assert!(!store.put("app.lnk", &sample_png(10)));
        assert!(store.put("app.lnk", &sample_png(20)));
        assert_eq!(store.get("app.lnk"), Some(data_url(&sample_png(20))));
    }

    #[test]
    fn a_saved_icon_loads_back_after_a_restart() {
        let dir = temp_dir("icons-restart").join("icons");
        let first = IconStore::new(Some(dir.clone()));
        // The folder is made on the first save.
        assert!(first.put("C:\\Menu\\Notepad.lnk", &sample_png(10)));
        assert!(first.put("shell:AppsFolder\\calc!App", &sample_png(20)));
        let saved = dir.join(file_name("C:\\Menu\\Notepad.lnk"));
        assert_eq!(fs::read(saved).unwrap(), sample_png(10));

        let second = IconStore::new(Some(dir));
        assert_eq!(second.get("C:\\Menu\\Notepad.lnk"), None);
        assert!(second.load());
        for source in ["C:\\Menu\\Notepad.lnk", "shell:AppsFolder\\calc!App"] {
            assert_eq!(second.get(source), first.get(source));
            assert!(second.get(source).is_some());
        }
    }

    #[test]
    fn a_replaced_icon_is_saved_over_the_old_file() {
        let dir = temp_dir("icons-replace");
        let store = IconStore::new(Some(dir.clone()));
        store.put("app.lnk", &sample_png(10));
        store.put("app.lnk", &sample_png(20));
        assert_eq!(
            fs::read(dir.join(file_name("app.lnk"))).unwrap(),
            sample_png(20)
        );
        let restarted = IconStore::new(Some(dir));
        restarted.load();
        assert_eq!(restarted.get("app.lnk"), Some(data_url(&sample_png(20))));
    }

    #[test]
    fn a_corrupt_or_unreadable_file_gives_no_icon() {
        let dir = temp_dir("icons-corrupt");
        let good = sample_png(10);
        fs::write(dir.join(file_name("good.lnk")), &good).unwrap();
        fs::write(dir.join(file_name("text.lnk")), b"not a png").unwrap();
        fs::write(dir.join(file_name("empty.lnk")), b"").unwrap();
        // A PNG cut short: the signature and header are there, the pixels not.
        fs::write(dir.join(file_name("cut.lnk")), &good[..good.len() / 2]).unwrap();
        // A folder where a file should be cannot be read as one.
        fs::create_dir(dir.join(file_name("folder.lnk"))).unwrap();
        let store = IconStore::new(Some(dir));
        assert!(store.load());
        assert!(store.get("good.lnk").is_some());
        for source in ["text.lnk", "empty.lnk", "cut.lnk", "folder.lnk"] {
            assert_eq!(store.get(source), None, "{source}");
        }
    }

    #[test]
    fn a_file_not_named_as_a_saved_icon_is_not_loaded() {
        let dir = temp_dir("icons-stray");
        for name in [
            "notes.png",
            "cbf29ce484222325.PNG",
            "cbf29ce484222325.png.bak",
            "xbf29ce484222325.png",
            "0cbf29ce484222325.png",
        ] {
            fs::write(dir.join(name), sample_png(10)).unwrap();
        }
        let store = IconStore::new(Some(dir));
        assert!(!store.load());
        // "cbf29ce484222325" is the key of the empty source.
        assert_eq!(store.get(""), None);
    }

    #[test]
    fn a_missing_or_empty_folder_loads_nothing() {
        let missing = IconStore::new(Some(temp_dir("icons-missing").join("gone")));
        assert!(!missing.load());
        assert_eq!(missing.get("app.lnk"), None);
        assert!(!IconStore::new(Some(temp_dir("icons-empty"))).load());
        assert!(!IconStore::new(None).load());
    }

    #[test]
    fn a_save_that_fails_keeps_the_icon_for_this_run() {
        // The cache folder path is taken by a file, so nothing can be saved.
        let blocked = temp_dir("icons-blocked").join("icons");
        fs::write(&blocked, b"").unwrap();
        let store = IconStore::new(Some(blocked.clone()));
        assert!(store.put("app.lnk", &sample_png(10)));
        assert!(store.get("app.lnk").is_some());
        assert_eq!(fs::read(&blocked).unwrap(), b"");
    }

    /// An extractor that counts its calls per source and answers from `icons`.
    struct Fake {
        icons: HashMap<String, Vec<u8>>,
        asked: RefCell<Vec<String>>,
    }

    impl Fake {
        fn new(icons: &[(&str, u8)]) -> Self {
            Fake {
                icons: icons
                    .iter()
                    .map(|(source, red)| (source.to_string(), sample_png(*red)))
                    .collect(),
                asked: RefCell::default(),
            }
        }

        fn extract(&self, source: &str) -> Option<Vec<u8>> {
            self.asked.borrow_mut().push(source.into());
            self.icons.get(source).cloned()
        }

        fn take_asked(&self) -> Vec<String> {
            self.asked.take()
        }
    }

    fn sources(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    /// Runs one pass and returns how many times it reported a change.
    fn pass(work: &mut IconWork, store: &IconStore, list: &[&str], fake: &Fake) -> usize {
        let mut changes = 0;
        work.run(store, &sources(list), |s| fake.extract(s), || changes += 1);
        changes
    }

    #[test]
    fn missing_icons_are_asked_once_each_and_stored() {
        let dir = temp_dir("icons-work-missing");
        let store = IconStore::new(Some(dir.clone()));
        let fake = Fake::new(&[("a.lnk", 1), ("b.lnk", 2)]);
        let mut work = IconWork::new();
        assert_eq!(pass(&mut work, &store, &["a.lnk", "b.lnk"], &fake), 1);
        assert_eq!(fake.take_asked(), ["a.lnk", "b.lnk"]);
        assert_eq!(store.get("a.lnk"), Some(data_url(&sample_png(1))));
        assert!(dir.join(file_name("b.lnk")).is_file());
        // A later pass (the 10-minute refresh) asks only what is new.
        assert_eq!(pass(&mut work, &store, &["a.lnk", "b.lnk"], &fake), 0);
        assert!(fake.take_asked().is_empty());
    }

    #[test]
    fn a_source_listed_twice_is_asked_once() {
        let store = IconStore::new(None);
        let fake = Fake::new(&[("a.lnk", 1)]);
        let mut work = IconWork::new();
        assert_eq!(pass(&mut work, &store, &["a.lnk", "a.lnk"], &fake), 1);
        assert_eq!(fake.take_asked(), ["a.lnk"]);
    }

    #[test]
    fn an_app_without_a_usable_icon_keeps_its_glyph_and_is_not_asked_again() {
        let store = IconStore::new(None);
        let fake = Fake::new(&[]);
        let mut work = IconWork::new();
        assert_eq!(pass(&mut work, &store, &["none.lnk"], &fake), 0);
        assert_eq!(fake.take_asked(), ["none.lnk"]);
        assert_eq!(store.get("none.lnk"), None);
        // Asked again only after a restart, so a failure is logged once.
        assert_eq!(pass(&mut work, &store, &["none.lnk"], &fake), 0);
        assert!(fake.take_asked().is_empty());
        assert_eq!(pass(&mut IconWork::new(), &store, &["none.lnk"], &fake), 0);
        assert_eq!(fake.take_asked(), ["none.lnk"]);
    }

    #[test]
    fn the_refresh_after_a_start_asks_each_stored_icon_once_and_replaces_only_changed_ones() {
        let dir = temp_dir("icons-work-refresh");
        {
            let before = IconStore::new(Some(dir.clone()));
            before.put("same.lnk", &sample_png(1));
            before.put("changed.lnk", &sample_png(2));
            before.put("gone.lnk", &sample_png(3));
        }
        let store = IconStore::new(Some(dir.clone()));
        store.load();
        // The new icon of changed.lnk; gone.lnk has none any more; new.lnk is new.
        let fake = Fake::new(&[("same.lnk", 1), ("changed.lnk", 22), ("new.lnk", 4)]);
        let mut work = IconWork::new();
        let list = ["same.lnk", "changed.lnk", "gone.lnk", "new.lnk"];
        // One change for the missing icons, one for the refresh.
        assert_eq!(pass(&mut work, &store, &list, &fake), 2);
        // Missing first, then each stored one once; new.lnk is not asked twice.
        assert_eq!(
            fake.take_asked(),
            ["new.lnk", "same.lnk", "changed.lnk", "gone.lnk"]
        );
        assert_eq!(store.get("changed.lnk"), Some(data_url(&sample_png(22))));
        assert_eq!(store.get("same.lnk"), Some(data_url(&sample_png(1))));
        // An icon the shell cannot read now keeps the saved one.
        assert_eq!(store.get("gone.lnk"), Some(data_url(&sample_png(3))));
        assert_eq!(
            fs::read(dir.join(file_name("changed.lnk"))).unwrap(),
            sample_png(22)
        );
        // Once per start: the next pass asks nothing.
        assert_eq!(pass(&mut work, &store, &list, &fake), 0);
        assert!(fake.take_asked().is_empty());
    }

    #[test]
    fn a_refresh_that_changes_nothing_reports_no_change() {
        let store = IconStore::new(None);
        store.put("same.lnk", &sample_png(1));
        let fake = Fake::new(&[("same.lnk", 1)]);
        assert_eq!(pass(&mut IconWork::new(), &store, &["same.lnk"], &fake), 0);
        assert_eq!(fake.take_asked(), ["same.lnk"]);
    }

    #[test]
    fn an_app_that_appears_later_is_refreshed_once_too() {
        // The first publish lists shortcuts only; Store apps follow.
        let store = IconStore::new(None);
        store.put("a.lnk", &sample_png(1));
        store.put("shell:AppsFolder\\calc!App", &sample_png(2));
        let fake = Fake::new(&[("a.lnk", 1), ("shell:AppsFolder\\calc!App", 5)]);
        let mut work = IconWork::new();
        assert_eq!(pass(&mut work, &store, &["a.lnk"], &fake), 0);
        assert_eq!(fake.take_asked(), ["a.lnk"]);
        let both = ["a.lnk", "shell:AppsFolder\\calc!App"];
        assert_eq!(pass(&mut work, &store, &both, &fake), 1);
        assert_eq!(fake.take_asked(), ["shell:AppsFolder\\calc!App"]);
        assert_eq!(
            store.get("shell:AppsFolder\\calc!App"),
            Some(data_url(&sample_png(5)))
        );
    }
}
