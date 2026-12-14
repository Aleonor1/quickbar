//! App icons from the Windows shell, read on a thread of their own with COM
//! initialised, never on the keystroke or show path. The core decides what to
//! read and keeps the result (`quickbar_core::icons`). Windows only; elsewhere
//! no thread starts and app rows keep their glyph.

use std::sync::mpsc::{self, Sender};
use std::sync::Arc;

use quickbar_core::apps::AppsProvider;
use quickbar_core::icons::IconStore;
use tauri::AppHandle;

/// Starts the icon thread. It loads the saved icons at once; each send then
/// asks it for the icon work on the apps `provider` lists now.
pub fn start(provider: Arc<AppsProvider>, store: Arc<IconStore>, app: AppHandle) -> Sender<()> {
    let (work, requests) = mpsc::channel();
    #[cfg(windows)]
    std::thread::spawn(move || work_forever(&provider, &store, &app, &requests));
    #[cfg(not(windows))]
    let _ = (provider, store, app, requests);
    work
}

#[cfg(windows)]
fn work_forever(
    provider: &AppsProvider,
    store: &IconStore,
    app: &AppHandle,
    requests: &mpsc::Receiver<()>,
) {
    use quickbar_core::icons::IconWork;
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};

    // SAFETY: called once, first thing on this thread, which ends with the process.
    let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    if let Err(e) = com.ok() {
        log::warn!("icons: COM not available, apps keep their glyph: {e}");
        return;
    }
    if store.load() {
        updated(app);
    }
    let mut work = IconWork::new();
    while requests.recv().is_ok() {
        // Requests that queued during a pass are one: the provider holds the latest list.
        while requests.try_recv().is_ok() {}
        work.run(store, &provider.icon_sources(), icon, || updated(app));
    }
}

/// One `quickbar://index-updated` per batch of new icons.
#[cfg(windows)]
fn updated(app: &AppHandle) {
    use tauri::Emitter;

    if let Err(e) = app.emit("quickbar://index-updated", ()) {
        log::warn!("index-updated: {e}");
    }
}

/// The icon of `source` as PNG bytes; a failure is logged (never the bytes)
/// and gives `None`, so the app keeps its glyph.
#[cfg(windows)]
fn icon(source: &str) -> Option<Vec<u8>> {
    match bitmap(source).and_then(|(width, height, pixels)| {
        quickbar_core::icons::png_from_bgra(width, height, &pixels)
            .ok_or_else(|| "no visible pixels".to_string())
    }) {
        Ok(png) => Some(png),
        Err(e) => {
            log::warn!("icon of {source}: {e}");
            None
        }
    }
}

/// The shell's 64x64 icon of `source` (a file path or a `shell:AppsFolder\`
/// name) as width, height, and 32-bit premultiplied BGRA rows, top down. COM
/// must be initialised on the calling thread.
#[cfg(windows)]
fn bitmap(source: &str) -> Result<(u32, u32, Vec<u8>), String> {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::SIZE;
    use windows::Win32::Graphics::Gdi::DeleteObject;
    use windows::Win32::UI::Shell::{
        IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK, SIIGBF_ICONONLY,
    };

    // SAFETY: the path outlives the call; no bind context is passed.
    let factory: IShellItemImageFactory =
        unsafe { SHCreateItemFromParsingName(&HSTRING::from(source), None) }
            .map_err(|e| format!("no shell item: {e}"))?;
    let size = SIZE { cx: 64, cy: 64 };
    // SAFETY: the returned bitmap is ours and deleted below.
    let bitmap = unsafe { factory.GetImage(size, SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK) }
        .map_err(|e| format!("no image: {e}"))?;
    let pixels = read_bitmap(bitmap);
    // SAFETY: the bitmap is selected into no device context.
    let _ = unsafe { DeleteObject(bitmap.into()) };
    pixels
}

/// The pixels of `bitmap` as 32-bit BGRA rows, top down.
#[cfg(windows)]
fn read_bitmap(
    bitmap: windows::Win32::Graphics::Gdi::HBITMAP,
) -> Result<(u32, u32, Vec<u8>), String> {
    use windows::Win32::Graphics::Gdi::{
        GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
        DIB_RGB_COLORS,
    };

    let mut info = BITMAP::default();
    // SAFETY: `info` is a BITMAP, and its size is the size passed.
    let read = unsafe {
        GetObjectW(
            bitmap.into(),
            std::mem::size_of::<BITMAP>() as i32,
            Some((&mut info as *mut BITMAP).cast()),
        )
    };
    let width = u32::try_from(info.bmWidth).map_err(|_| "bad width")?;
    let height = info.bmHeight.unsigned_abs();
    if read == 0 || width == 0 || height == 0 {
        return Err("no bitmap size".into());
    }
    let mut header = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: info.bmWidth,
            // Negative: rows from the top down.
            biHeight: -(height as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels = vec![0u8; width as usize * height as usize * 4];
    // SAFETY: `pixels` holds `height` rows of `width` 32-bit pixels, as
    // `header` describes; the screen DC is released before returning.
    let lines = unsafe {
        let dc = GetDC(None);
        let lines = GetDIBits(
            dc,
            bitmap,
            0,
            height,
            Some(pixels.as_mut_ptr().cast()),
            &mut header,
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, dc);
        lines
    };
    if lines != height as i32 {
        return Err(format!("read {lines} of {height} rows"));
    }
    Ok((width, height, pixels))
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    fn com() {
        use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
        // SAFETY: once per test thread; S_FALSE (already initialised) is fine.
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    }

    #[test]
    fn reads_the_icon_of_notepad_as_a_png_with_visible_pixels() {
        com();
        let root = std::env::var("SystemRoot").unwrap();
        let notepad = format!("{root}\\System32\\notepad.exe");
        let (width, height, pixels) = bitmap(&notepad).unwrap();
        assert!(width >= 32 && height >= 32, "{width}x{height}");
        assert!(pixels.chunks_exact(4).any(|p| p[3] > 0));
        let png = icon(&notepad).unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        // The IHDR chunk: width and height, big-endian, after the signature.
        let size = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
        assert_eq!((size(16), size(20)), (width, height));
    }

    #[test]
    fn a_source_that_does_not_exist_gives_no_icon() {
        com();
        assert_eq!(icon("C:\\quickbar-no-such-folder\\No such app.lnk"), None);
    }
}
