//! App icons from the Windows shell, read on a thread of their own with COM
//! initialised, never on the keystroke or show path. The core decides what to
//! read and keeps the result (`quickbar_core::icons`). Windows only; elsewhere
//! no thread starts and app rows keep their glyph.

use std::sync::mpsc::{self, Sender};
use std::sync::Arc;

use quickbar_core::apps::AppsProvider;
use quickbar_core::icons::IconStore;
use quickbar_core::windows::WindowsProvider;
use tauri::AppHandle;

/// Starts the icon thread. It loads the saved icons at once; each send then
/// asks it for the icon work on the apps `provider` and the `windows`
/// provider list now (QB-20: a window's icon is the icon of its program's exe
/// path). The thread ends when every sender is gone.
pub fn start(
    provider: Arc<AppsProvider>,
    windows: Arc<WindowsProvider>,
    store: Arc<IconStore>,
    app: AppHandle,
) -> Sender<()> {
    let (work, requests) = mpsc::channel();
    #[cfg(windows)]
    std::thread::spawn(move || work_forever(&provider, &windows, &store, &app, &requests));
    #[cfg(not(windows))]
    let _ = (provider, windows, store, app, requests);
    work
}

#[cfg(windows)]
fn work_forever(
    provider: &AppsProvider,
    windows: &WindowsProvider,
    store: &IconStore,
    app: &AppHandle,
    requests: &mpsc::Receiver<()>,
) {
    use quickbar_core::icons::{union_sources, IconWork};

    // Saved icons show even when the shell cannot be asked for new ones.
    if store.load() {
        updated(app);
    }
    let _com = match Com::init() {
        Ok(com) => com,
        Err(e) => {
            log::warn!("icons: COM not available, only saved icons show: {e}");
            return;
        }
    };
    let mut work = IconWork::new();
    while requests.recv().is_ok() {
        // Requests that queued during a pass are one: the provider holds the latest list.
        while requests.try_recv().is_ok() {}
        // The core's work asks each source once, however many lists name it.
        let sources = union_sources(provider.icon_sources(), windows.icon_sources());
        work.run(
            store,
            &sources,
            icon,
            || updated(app),
            |line| log::warn!("{line}"),
        );
    }
}

/// COM initialised on this thread, apartment threaded, as the shell's image
/// factory needs; uninitialised when dropped. Not `Send`, so it drops on the
/// thread that initialised it.
#[cfg(windows)]
struct Com(std::marker::PhantomData<*const ()>);

#[cfg(windows)]
impl Com {
    fn init() -> windows::core::Result<Com> {
        use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};

        // SAFETY: no pointer is passed. Every success (S_OK, or S_FALSE when
        // this thread already had COM) needs one CoUninitialize on this
        // thread, which the guard's drop makes; a failure gets no guard.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.ok()?;
        Ok(Com(std::marker::PhantomData))
    }
}

#[cfg(windows)]
impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: a `Com` exists only after `CoInitializeEx` succeeded on this
        // thread, and this is its one matching call.
        unsafe { windows::Win32::System::Com::CoUninitialize() };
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

/// The icon of `source` as PNG bytes, at most 64x64, or why there is none.
/// The core work decides what to log; it never logs the bytes.
#[cfg(windows)]
fn icon(source: &str) -> Result<Vec<u8>, String> {
    let (width, height, pixels) = bitmap(source)?;
    quickbar_core::icons::png_from_bgra(width, height, &pixels)
        .ok_or_else(|| "no visible pixels".to_string())
}

/// The shell's icon of `source` (a file path or a `shell:AppsFolder\` name)
/// as width, height, and 32-bit premultiplied BGRA rows, top down. Asked at
/// 64x64; `SIIGBF_BIGGERSIZEOK` lets the shell hand back a larger image
/// instead of stretching a small one, and the core scales it down. COM must be
/// initialised on the calling thread.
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
    use quickbar_core::icons::{file_name, IconWork};
    use std::io::Write;

    #[test]
    fn reads_the_icon_of_notepad_as_a_png_with_visible_pixels() {
        let _com = Com::init().unwrap();
        let root = std::env::var("SystemRoot").unwrap();
        let notepad = format!("{root}\\System32\\notepad.exe");
        let (width, height, pixels) = bitmap(&notepad).unwrap();
        assert!(width >= 32 && height >= 32, "{width}x{height}");
        assert!(pixels.chunks_exact(4).any(|p| p[3] > 0));
        // What the icon work stores: the PNG it saves in the cache folder.
        let dir = std::env::temp_dir().join(format!("quickbar-icons-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = IconStore::new(Some(dir.clone()));
        let failed = |line: &str| panic!("{line}");
        let sources = std::slice::from_ref(&notepad);
        IconWork::new().run(&store, sources, icon, || {}, failed);
        let png = std::fs::read(dir.join(file_name(&notepad))).unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        // The IHDR chunk: width and height, big-endian, after the signature.
        let size = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
        let (stored_width, stored_height) = (size(16), size(20));
        // Written to stderr directly, past the test harness's capture, so the
        // CI log shows both sizes.
        let _ = writeln!(
            std::io::stderr(),
            "notepad icon: the shell returned {width}x{height}, stored {stored_width}x{stored_height}"
        );
        assert!(stored_width <= 64 && stored_height <= 64);
        assert!(stored_width >= 32 && stored_height >= 32);
        assert!(store.get(&notepad).is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_window_of_notepad_shows_the_icon_read_from_its_exe_path() {
        use quickbar_core::matcher::Query;
        use quickbar_core::provider::{Candidate, Provider};
        use quickbar_core::windows::{WindowFacts, WindowsProvider};

        let _com = Com::init().unwrap();
        let root = std::env::var("SystemRoot").unwrap();
        let notepad = format!("{root}\\System32\\notepad.exe");
        let store = Arc::new(IconStore::new(None));
        let windows = WindowsProvider::with_icons(0, store.clone());
        windows.publish(vec![WindowFacts {
            handle: 0x10,
            title: "Untitled - Notepad".into(),
            class_name: "Notepad".into(),
            exe_path: notepad.clone(),
            pid: 4242,
            visible: true,
            ..WindowFacts::default()
        }]);
        let search = |windows: &WindowsProvider| {
            let mut out: Vec<Candidate> = Vec::new();
            windows.search(&Query::new("notepad"), &mut out);
            out.remove(0).item.icon
        };
        assert_eq!(search(&windows), None);
        // What the icon thread does after a publish that brought a new program.
        let failed = |line: &str| panic!("{line}");
        IconWork::new().run(&store, &windows.icon_sources(), icon, || {}, failed);
        let url = search(&windows).expect("the window row carries the icon");
        assert!(url.starts_with("data:image/png;base64,"));
        assert_eq!(Some(&*url), store.get(&notepad).as_deref());
    }

    #[test]
    fn a_source_that_does_not_exist_gives_no_icon() {
        let _com = Com::init().unwrap();
        assert!(icon("C:\\quickbar-no-such-folder\\No such app.lnk").is_err());
    }
}
