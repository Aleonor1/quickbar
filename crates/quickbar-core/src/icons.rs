//! App icons: the PNG encoding of the bitmaps the shell reads, a store that
//! keeps them in memory and in a cache folder, and the background work that
//! fills it. The shell reads the bitmaps; nothing here calls the OS.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{self, Cursor};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use base64::Engine as _;

/// The largest icon kept, in pixels on its longer side.
pub const ICON_SIZE: u32 = 64;

/// Encodes `pixels`, 32-bit premultiplied BGRA rows from the top down (as
/// Windows returns them), as an RGBA PNG with straight alpha. An image larger
/// than `ICON_SIZE` on a side is scaled down to fit first, keeping its aspect
/// ratio; a smaller one is never scaled up. `None` when the buffer does not
/// hold `width * height` pixels, or when every pixel is fully transparent:
/// that image is no icon.
pub fn png_from_bgra(width: u32, height: u32, pixels: &[u8]) -> Option<Vec<u8>> {
    let size = (width as usize)
        .checked_mul(height as usize)?
        .checked_mul(4)?;
    if size == 0 || pixels.len() != size || pixels.chunks_exact(4).all(|p| p[3] == 0) {
        return None;
    }
    let (width, height, pixels) = shrink(width, height, pixels);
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

/// `pixels` scaled down to fit `ICON_SIZE`, keeping the aspect ratio (a side
/// never goes below one pixel). Each new pixel is the area average of the old
/// pixels it covers, weighted by how much of each it covers; averaging the
/// premultiplied values keeps transparent pixels from darkening the edges.
/// Exact in integers: along each axis an old pixel is `new` units long and a
/// new pixel `old` units, so a new pixel's weights add up to `width * height`.
fn shrink(width: u32, height: u32, pixels: &[u8]) -> (u32, u32, Cow<'_, [u8]>) {
    let longer = width.max(height);
    if longer <= ICON_SIZE {
        return (width, height, Cow::Borrowed(pixels));
    }
    let scaled = |side: u32| {
        let side =
            (u64::from(side) * u64::from(ICON_SIZE) + u64::from(longer) / 2) / u64::from(longer);
        side.max(1)
    };
    let (w, h) = (u64::from(width), u64::from(height));
    let (new_w, new_h) = (scaled(width), scaled(height));
    let area = w * h;
    let mut out = Vec::with_capacity((new_w * new_h * 4) as usize);
    for y in 0..new_h {
        let (top, bottom) = (y * h, (y + 1) * h);
        for x in 0..new_w {
            let (left, right) = (x * w, (x + 1) * w);
            let mut sum = [0u64; 4];
            for old_y in top / new_h..=(bottom - 1) / new_h {
                let weight_y = bottom.min((old_y + 1) * new_h) - top.max(old_y * new_h);
                for old_x in left / new_w..=(right - 1) / new_w {
                    let weight =
                        weight_y * (right.min((old_x + 1) * new_w) - left.max(old_x * new_w));
                    let at = ((old_y * w + old_x) * 4) as usize;
                    for (total, &channel) in sum.iter_mut().zip(&pixels[at..at + 4]) {
                        *total += u64::from(channel) * weight;
                    }
                }
            }
            out.extend(sum.map(|total| ((total + area / 2) / area) as u8));
        }
    }
    (new_w as u32, new_h as u32, Cow::Owned(out))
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
    /// that fails returns its error, naming the file; the icon is kept all
    /// the same for this run, and the next start reads it from the shell again.
    pub fn put(&self, source: &str, png: &[u8]) -> io::Result<bool> {
        let url = data_url(png);
        {
            let mut icons = self.icons.write().unwrap();
            let key = key(source);
            if icons.get(&key) == Some(&url) {
                return Ok(false);
            }
            icons.insert(key, url);
        }
        if let Some(dir) = &self.dir {
            let path = dir.join(file_name(source));
            fs::create_dir_all(dir)
                .and_then(|()| fs::write(&path, png))
                .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))?;
        }
        Ok(true)
    }
}

/// The icon work the shell runs on its icon thread after each apps index
/// publish. It remembers, for this process, which sources are done and which
/// failures it has logged.
#[derive(Debug, Default)]
pub struct IconWork {
    /// Sources with an icon read or refreshed in this process: never asked again.
    done: HashSet<String>,
    /// Sources whose failure is logged.
    failed: HashSet<String>,
    save_failed: bool,
}

impl IconWork {
    pub fn new() -> Self {
        Self::default()
    }

    /// One pass over `sources`, the apps' icon sources. `extract` reads the
    /// icon of a source as PNG bytes, or says why there is none.
    ///
    /// First the sources the store has no icon for, then the ones it already
    /// had (saved by an earlier run), so a changed app icon is picked up. A
    /// source that has an icon is asked once per process; one without is
    /// asked again on each pass (each apps index refresh), so a failure that
    /// passes (an app still installing) heals without a restart. `changed` is
    /// called once after each of the two batches that added or replaced an
    /// icon. `log` gets the first failure of each source, a panic in `extract`
    /// counted as one, and the first failed save, never image bytes.
    pub fn run(
        &mut self,
        store: &IconStore,
        sources: &[String],
        extract: impl Fn(&str) -> Result<Vec<u8>, String>,
        mut changed: impl FnMut(),
        mut log: impl FnMut(&str),
    ) {
        let mut this_pass = HashSet::new();
        let (missing, stored): (Vec<&str>, Vec<&str>) = sources
            .iter()
            .map(String::as_str)
            .filter(|source| !self.done.contains(*source) && this_pass.insert(*source))
            .partition(|source| !store.contains(source));
        for (batch, has_icon) in [(missing, false), (stored, true)] {
            let mut any = false;
            for source in batch {
                let icon = catch_unwind(AssertUnwindSafe(|| extract(source)))
                    .unwrap_or_else(|_| Err("the icon reader panicked".into()));
                if icon.is_ok() || has_icon {
                    self.done.insert(source.to_string());
                }
                match icon.map(|png| store.put(source, &png)) {
                    Ok(Ok(new)) => any |= new,
                    Ok(Err(e)) => {
                        any = true;
                        if !std::mem::replace(&mut self.save_failed, true) {
                            log(&format!("icons not saved: {e}"));
                        }
                    }
                    Err(reason) => {
                        if self.failed.insert(source.to_string()) {
                            log(&format!("icon of {source}: {reason}"));
                        }
                    }
                }
            }
            if any {
                changed();
            }
        }
    }
}

/// The apps' and the windows' icon sources as the one list the icon pass
/// reads: each source once, the apps first, the order of each list kept, empty
/// paths skipped (QB-23).
pub fn union_sources(apps: Vec<String>, windows: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    apps.into_iter()
        .chain(windows)
        .filter(|source| !source.is_empty() && seen.insert(source.clone()))
        .collect()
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
        assert!(store.put("app.lnk", &sample_png(10)).unwrap());
        let url = store.get("app.lnk").unwrap();
        assert_eq!(url, data_url(&sample_png(10)));
        assert!(url.starts_with("data:image/png;base64,iVBORw0KGgo"));
        assert_eq!(store.get("other.lnk"), None);
    }

    #[test]
    fn put_reports_a_change_only_for_a_new_or_different_icon() {
        let store = IconStore::new(None);
        assert!(store.put("app.lnk", &sample_png(10)).unwrap());
        assert!(!store.put("app.lnk", &sample_png(10)).unwrap());
        assert!(store.put("app.lnk", &sample_png(20)).unwrap());
        assert_eq!(store.get("app.lnk"), Some(data_url(&sample_png(20))));
    }

    #[test]
    fn a_saved_icon_loads_back_after_a_restart() {
        let dir = temp_dir("icons-restart").join("icons");
        let first = IconStore::new(Some(dir.clone()));
        // The folder is made on the first save.
        assert!(first.put("C:\\Menu\\Notepad.lnk", &sample_png(10)).unwrap());
        assert!(first
            .put("shell:AppsFolder\\calc!App", &sample_png(20))
            .unwrap());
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
        store.put("app.lnk", &sample_png(10)).unwrap();
        store.put("app.lnk", &sample_png(20)).unwrap();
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

    /// A store whose cache folder path is taken by a file, so nothing can be
    /// saved there.
    fn blocked_store(name: &str) -> (IconStore, PathBuf) {
        let blocked = temp_dir(name).join("icons");
        fs::write(&blocked, b"").unwrap();
        (IconStore::new(Some(blocked.clone())), blocked)
    }

    #[test]
    fn a_save_that_fails_returns_the_error_and_keeps_the_icon_for_this_run() {
        let (store, blocked) = blocked_store("icons-blocked");
        let error = store.put("app.lnk", &sample_png(10)).unwrap_err();
        // The error names where it tried to save.
        assert!(
            error.to_string().contains(&blocked.display().to_string()),
            "{error}"
        );
        assert_eq!(store.get("app.lnk"), Some(data_url(&sample_png(10))));
        assert_eq!(fs::read(&blocked).unwrap(), b"");
        // The same icon again is no change, so no save is tried.
        assert!(!store.put("app.lnk", &sample_png(10)).unwrap());
    }

    fn size_of(png: &[u8]) -> (u32, u32) {
        let (width, height, _) = decode(png);
        (width, height)
    }

    /// `width` x `height` pixels, all `bgra`.
    fn uniform(width: u32, height: u32, bgra: [u8; 4]) -> Vec<u8> {
        bgra.repeat((width * height) as usize)
    }

    #[test]
    fn a_large_icon_is_scaled_down_to_fit_64_pixels_keeping_its_aspect_ratio() {
        let cases = [
            ((256, 256), (64, 64)),
            ((96, 96), (64, 64)),
            ((128, 64), (64, 32)),
            ((64, 128), (32, 64)),
            ((65, 65), (64, 64)),
            ((100, 30), (64, 19)),
            ((1, 200), (1, 64)),
            ((200, 1), (64, 1)),
        ];
        for ((width, height), expected) in cases {
            let png = png_from_bgra(width, height, &uniform(width, height, [0, 0, 255, 255]));
            assert_eq!(size_of(&png.unwrap()), expected, "{width}x{height}");
        }
    }

    #[test]
    fn an_icon_that_fits_is_never_scaled() {
        for side in [48, 64, 1] {
            let pixels: Vec<u8> = (0..side * side)
                .flat_map(|i| [(i % 256) as u8, (i / side % 256) as u8, 7, 255])
                .collect();
            let (width, height, rgba) = decode(&png_from_bgra(side, side, &pixels).unwrap());
            assert_eq!((width, height), (side, side));
            let swapped: Vec<u8> = pixels
                .chunks_exact(4)
                .flat_map(|p| [p[2], p[1], p[0], p[3]])
                .collect();
            assert_eq!(rgba, swapped, "{side}");
        }
    }

    #[test]
    fn the_colour_of_a_uniform_block_survives_scaling() {
        let colour = [40, 80, 120, 200];
        let (_, _, one) = decode(&png_from_bgra(1, 1, &colour).unwrap());
        for (width, height) in [(96, 96), (256, 256), (100, 30), (1, 200)] {
            let png = png_from_bgra(width, height, &uniform(width, height, colour)).unwrap();
            let (_, _, rgba) = decode(&png);
            assert!(rgba.chunks_exact(4).all(|p| p == one), "{width}x{height}");
        }
    }

    #[test]
    fn scaling_averages_the_premultiplied_pixels_each_new_pixel_covers() {
        // Columns alternate opaque white and transparent: each new pixel
        // covers one of each, so it is white at half alpha, not a grey fringe.
        let row: Vec<u8> = (0..128)
            .flat_map(|x| if x % 2 == 0 { [255; 4] } else { [0; 4] })
            .collect();
        let (width, height, rgba) = decode(&png_from_bgra(128, 2, &row.repeat(2)).unwrap());
        assert_eq!((width, height), (64, 1));
        assert!(rgba.chunks_exact(4).all(|p| p == [255, 255, 255, 128]));
        // 96 to 64 columns: a new pixel covers one and a half old ones. Every
        // third column is opaque white, so new pixels alternate between two
        // thirds white (alpha 170) and nothing.
        let row: Vec<u8> = (0..96)
            .flat_map(|x| if x % 3 == 0 { [255; 4] } else { [0; 4] })
            .collect();
        let (width, height, rgba) = decode(&png_from_bgra(96, 1, &row).unwrap());
        assert_eq!((width, height), (64, 1));
        for (x, pixel) in rgba.chunks_exact(4).enumerate() {
            let expected = if x % 2 == 0 {
                [255, 255, 255, 170]
            } else {
                [0; 4]
            };
            assert_eq!(pixel, expected, "column {x}");
        }
    }

    /// An extractor that counts its calls per source and answers from `icons`;
    /// it panics for a source in `panics`.
    struct Fake {
        icons: RefCell<HashMap<String, Vec<u8>>>,
        panics: Vec<String>,
        asked: RefCell<Vec<String>>,
    }

    impl Fake {
        fn new(icons: &[(&str, u8)]) -> Self {
            Fake {
                icons: RefCell::new(
                    icons
                        .iter()
                        .map(|(source, red)| (source.to_string(), sample_png(*red)))
                        .collect(),
                ),
                panics: Vec::new(),
                asked: RefCell::default(),
            }
        }

        fn extract(&self, source: &str) -> Result<Vec<u8>, String> {
            self.asked.borrow_mut().push(source.into());
            if self.panics.iter().any(|p| p == source) {
                panic!("fake extractor panics for {source}");
            }
            let icon = self.icons.borrow().get(source).cloned();
            icon.ok_or_else(|| format!("no image for {source}"))
        }

        /// From now on `source` has this icon.
        fn give(&self, source: &str, red: u8) {
            self.icons
                .borrow_mut()
                .insert(source.into(), sample_png(red));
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
        pass_logged(work, store, list, fake).0
    }

    /// Runs one pass and returns how many times it reported a change, and
    /// what it asked to log.
    fn pass_logged(
        work: &mut IconWork,
        store: &IconStore,
        list: &[&str],
        fake: &Fake,
    ) -> (usize, Vec<String>) {
        let (mut changes, mut log) = (0, Vec::new());
        work.run(
            store,
            &sources(list),
            |s| fake.extract(s),
            || changes += 1,
            |line| log.push(line.to_string()),
        );
        (changes, log)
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
    fn an_app_without_a_usable_icon_keeps_its_glyph_is_asked_each_pass_and_logged_once() {
        let store = IconStore::new(None);
        let fake = Fake::new(&[]);
        let mut work = IconWork::new();
        let (changes, log) = pass_logged(&mut work, &store, &["none.lnk"], &fake);
        assert_eq!(
            (changes, log),
            (
                0,
                vec!["icon of none.lnk: no image for none.lnk".to_string()]
            )
        );
        assert_eq!(fake.take_asked(), ["none.lnk"]);
        assert_eq!(store.get("none.lnk"), None);
        // Each later pass (every 10 minutes) asks again; the log has it once.
        for _ in 0..2 {
            let (changes, log) = pass_logged(&mut work, &store, &["none.lnk"], &fake);
            assert_eq!((changes, log), (0, Vec::new()));
            assert_eq!(fake.take_asked(), ["none.lnk"]);
        }
        // A new process logs it again.
        let (_, log) = pass_logged(&mut IconWork::new(), &store, &["none.lnk"], &fake);
        assert_eq!(log.len(), 1);
    }

    #[test]
    fn a_source_that_fails_then_succeeds_gets_its_icon_on_the_next_pass() {
        let store = IconStore::new(None);
        store.put("stored.lnk", &sample_png(1)).unwrap();
        let fake = Fake::new(&[("stored.lnk", 1), ("ok.lnk", 2)]);
        let mut work = IconWork::new();
        let list = ["stored.lnk", "ok.lnk", "late.lnk"];
        assert_eq!(pass(&mut work, &store, &list, &fake), 1);
        assert_eq!(fake.take_asked(), ["ok.lnk", "late.lnk", "stored.lnk"]);
        assert_eq!(store.get("late.lnk"), None);
        // The installer finished: late.lnk has an icon now.
        fake.give("late.lnk", 3);
        assert_eq!(pass(&mut work, &store, &list, &fake), 1);
        // Only the source without an icon is asked again.
        assert_eq!(fake.take_asked(), ["late.lnk"]);
        assert_eq!(store.get("late.lnk"), Some(data_url(&sample_png(3))));
        // Once it has an icon it is never asked again in this process.
        assert_eq!(pass(&mut work, &store, &list, &fake), 0);
        assert!(fake.take_asked().is_empty());
    }

    #[test]
    fn a_panic_in_the_extractor_is_no_icon_for_that_source_and_is_logged_once() {
        let store = IconStore::new(None);
        let mut fake = Fake::new(&[("ok.lnk", 1)]);
        fake.panics.push("boom.lnk".into());
        let mut work = IconWork::new();
        let list = ["boom.lnk", "ok.lnk"];
        let (changes, log) = pass_logged(&mut work, &store, &list, &fake);
        // The next source is still asked and stored.
        assert_eq!(fake.take_asked(), ["boom.lnk", "ok.lnk"]);
        assert_eq!(changes, 1);
        assert!(store.get("ok.lnk").is_some());
        assert_eq!(store.get("boom.lnk"), None);
        assert_eq!(log, ["icon of boom.lnk: the icon reader panicked"]);
        let (_, log) = pass_logged(&mut work, &store, &list, &fake);
        assert_eq!(fake.take_asked(), ["boom.lnk"]);
        assert!(log.is_empty());
    }

    #[test]
    fn a_save_failure_is_logged_once_and_the_icons_still_show() {
        let (store, blocked) = blocked_store("icons-work-blocked");
        let fake = Fake::new(&[("a.lnk", 1), ("b.lnk", 2), ("c.lnk", 3)]);
        let mut work = IconWork::new();
        let (changes, log) = pass_logged(&mut work, &store, &["a.lnk", "b.lnk"], &fake);
        assert_eq!(changes, 1);
        assert_eq!(log.len(), 1, "{log:?}");
        assert!(log[0].starts_with("icons not saved: "), "{log:?}");
        assert!(log[0].contains(&blocked.display().to_string()), "{log:?}");
        assert!(store.get("a.lnk").is_some() && store.get("b.lnk").is_some());
        // Later failures are not logged again in this process.
        let (changes, log) = pass_logged(&mut work, &store, &["a.lnk", "c.lnk"], &fake);
        assert_eq!((changes, log), (1, Vec::new()));
        assert!(store.get("c.lnk").is_some());
    }

    #[test]
    fn the_refresh_after_a_start_asks_each_stored_icon_once_and_replaces_only_changed_ones() {
        let dir = temp_dir("icons-work-refresh");
        {
            let before = IconStore::new(Some(dir.clone()));
            before.put("same.lnk", &sample_png(1)).unwrap();
            before.put("changed.lnk", &sample_png(2)).unwrap();
            before.put("gone.lnk", &sample_png(3)).unwrap();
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
        store.put("same.lnk", &sample_png(1)).unwrap();
        let fake = Fake::new(&[("same.lnk", 1)]);
        assert_eq!(pass(&mut IconWork::new(), &store, &["same.lnk"], &fake), 0);
        assert_eq!(fake.take_asked(), ["same.lnk"]);
    }

    #[test]
    fn an_app_that_appears_later_is_refreshed_once_too() {
        // The first publish lists shortcuts only; Store apps follow.
        let store = IconStore::new(None);
        store.put("a.lnk", &sample_png(1)).unwrap();
        store
            .put("shell:AppsFolder\\calc!App", &sample_png(2))
            .unwrap();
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

    fn strings(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn the_union_of_the_sources_has_each_once_in_order_without_empty_paths() {
        let apps = strings(&["C:\\a.exe", "", "C:\\b.lnk", "C:\\a.exe"]);
        let windows = strings(&["C:\\b.lnk", "C:\\w.exe", "", "C:\\w.exe"]);
        assert_eq!(
            union_sources(apps, windows),
            strings(&["C:\\a.exe", "C:\\b.lnk", "C:\\w.exe"])
        );
        // A list that is empty adds nothing; a windows-only source is kept.
        assert_eq!(
            union_sources(vec![], strings(&["C:\\w.exe"])),
            strings(&["C:\\w.exe"])
        );
        assert_eq!(
            union_sources(strings(&["C:\\a.exe"]), vec![]),
            strings(&["C:\\a.exe"])
        );
        assert!(union_sources(vec![], vec![]).is_empty());
    }
}
