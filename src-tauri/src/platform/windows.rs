//! Open windows for the windows provider (QB-19): a snapshot of the top-level
//! windows, taken on a thread of its own each time the bar shows, and the
//! switch to one of them. Which windows are listed is decided by the core
//! (`quickbar_core::windows::is_switchable`); this file only collects facts.
//! No input is injected. Windows only; elsewhere the list is empty and
//! switching is not supported.

use std::sync::mpsc::{self, Sender};
use std::sync::Arc;

use quickbar_core::windows::{WindowFacts, WindowsProvider};
use tauri::{AppHandle, Emitter, Manager};

/// The snapshot thread's signal, kept in the app state for `window::show`.
struct Snapshots(Sender<()>);

/// Starts the snapshot thread for `provider`: on each signal it takes a
/// snapshot, publishes it, and tells the UI to run its query again. A publish
/// that brought a program not seen before also wakes the icon thread
/// (`icons`); reading the icon is that thread's work, never this one's.
pub fn start(provider: Arc<WindowsProvider>, icons: Sender<()>, app: &AppHandle) {
    let (signal, requests) = mpsc::channel();
    app.manage(Snapshots(signal));
    let app = app.clone();
    let own_pid = std::process::id();
    std::thread::spawn(move || {
        while requests.recv().is_ok() {
            // Shows that queued during a snapshot are one: the next one is fresh.
            while requests.try_recv().is_ok() {}
            if provider.publish(snapshot(own_pid)) {
                // Fails only when the icon thread has ended; windows keep their glyph.
                let _ = icons.send(());
            }
            if let Err(e) = app.emit("quickbar://index-updated", ()) {
                log::warn!("index-updated: {e}");
            }
        }
    });
}

/// Asks the snapshot thread for a fresh window list. This is all the show
/// path does for windows, so showing the bar stays instant.
pub fn request_snapshot(app: &AppHandle) {
    if let Some(snapshots) = app.try_state::<Snapshots>() {
        // Fails only when the thread has ended; the list then stays as it was.
        let _ = snapshots.0.send(());
    }
}

#[cfg(windows)]
use windows_sys::Win32::Foundation::{HWND, LPARAM};

/// Every top-level window, top of the z-order first. The windows of
/// `own_pid` (quickbar) get no title and no program: the core never lists
/// them, and reading their title would send a message to quickbar's own UI
/// thread.
#[cfg(windows)]
pub fn snapshot(own_pid: u32) -> Vec<WindowFacts> {
    use std::collections::HashMap;
    use windows_sys::Win32::UI::WindowsAndMessaging::EnumWindows;

    let mut handles: Vec<HWND> = Vec::new();
    // SAFETY: `collect` runs only during this call, with the pointer to
    // `handles` given here, which outlives the call.
    unsafe { EnumWindows(Some(collect), &mut handles as *mut Vec<HWND> as LPARAM) };
    let mut programs = HashMap::new();
    handles
        .into_iter()
        .map(|hwnd| facts(hwnd, own_pid, &mut programs))
        .collect()
}

/// The enumeration callback: adds each handle to the `Vec<HWND>` that
/// `lparam` points at, and goes on.
#[cfg(windows)]
unsafe extern "system" fn collect(hwnd: HWND, lparam: LPARAM) -> windows_sys::core::BOOL {
    // SAFETY: `lparam` is the pointer to a live `Vec<HWND>` that `snapshot`
    // or `store_app_pid` passed to the enumeration running now.
    let handles = unsafe { &mut *(lparam as *mut Vec<HWND>) };
    handles.push(hwnd);
    1
}

/// What the taskbar rule needs about `hwnd`. `programs` caches the program
/// path of each process for one snapshot.
#[cfg(windows)]
fn facts(
    hwnd: HWND,
    own_pid: u32,
    programs: &mut std::collections::HashMap<u32, String>,
) -> WindowFacts {
    use quickbar_core::windows::is_frame_host;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetPropW, GetWindow, GetWindowLongPtrW, IsWindowVisible, GWL_EXSTYLE, GW_OWNER,
        WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
    };

    let pid = process_id(hwnd);
    // SAFETY: each call takes the handle by value and only reads; a window
    // that closed meanwhile gives empty answers. The property name is a
    // NUL-terminated wide string literal.
    let (visible, owned, ex_style, task_list_deleted) = unsafe {
        (
            IsWindowVisible(hwnd) != 0,
            !GetWindow(hwnd, GW_OWNER).is_null(),
            GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32,
            !GetPropW(hwnd, windows_sys::w!("ITaskList_Deleted")).is_null(),
        )
    };
    let mut facts = WindowFacts {
        handle: hwnd as usize as u64,
        class_name: class_name(hwnd),
        pid,
        visible,
        owned,
        tool_window: ex_style & WS_EX_TOOLWINDOW != 0,
        app_window: ex_style & WS_EX_APPWINDOW != 0,
        cloaked: is_cloaked(hwnd),
        task_list_deleted,
        ..WindowFacts::default()
    };
    if pid != own_pid {
        facts.title = title(hwnd);
        facts.exe_path = program(pid, programs);
        // A Store app's window is drawn by the frame host; the app is the
        // process of its core window inside, as PowerToys reads it.
        if is_frame_host(&facts.exe_path) {
            if let Some(app_pid) = store_app_pid(hwnd) {
                facts.exe_path = program(app_pid, programs);
            }
        }
    }
    facts
}

/// The text a Win32 call writes into a buffer of `N` UTF-16 units; `read`
/// gets the buffer and its size and returns how many units it wrote.
#[cfg(windows)]
fn read_text<const N: usize>(read: impl FnOnce(*mut u16, i32) -> i32) -> String {
    let mut buffer = [0u16; N];
    let written = read(buffer.as_mut_ptr(), N as i32).clamp(0, N as i32) as usize;
    String::from_utf16_lossy(&buffer[..written])
}

/// The window's title, cut at 511 characters.
#[cfg(windows)]
fn title(hwnd: HWND) -> String {
    use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowTextW;
    // SAFETY: the buffer and its size come from `read_text`.
    read_text::<512>(|buffer, size| unsafe { GetWindowTextW(hwnd, buffer, size) })
}

/// The window's class name (at most 256 characters).
#[cfg(windows)]
fn class_name(hwnd: HWND) -> String {
    use windows_sys::Win32::UI::WindowsAndMessaging::GetClassNameW;
    // SAFETY: the buffer and its size come from `read_text`.
    read_text::<257>(|buffer, size| unsafe { GetClassNameW(hwnd, buffer, size) })
}

#[cfg(windows)]
fn process_id(hwnd: HWND) -> u32 {
    use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
    let mut pid = 0;
    // SAFETY: `pid` is a valid place for the id; a closed window leaves 0.
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    pid
}

/// Whether the window manager hides the window (a suspended Store app, a
/// window on another virtual desktop). Without the window manager nothing is
/// cloaked.
#[cfg(windows)]
fn is_cloaked(hwnd: HWND) -> bool {
    use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    let mut cloaked: u32 = 0;
    // SAFETY: the attribute is a u32; the pointer and size are those of
    // `cloaked`.
    let result = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED as u32,
            (&mut cloaked as *mut u32).cast(),
            std::mem::size_of::<u32>() as u32,
        )
    };
    result >= 0 && cloaked != 0
}

/// The program path of `pid`, read once per snapshot.
#[cfg(windows)]
fn program(pid: u32, programs: &mut std::collections::HashMap<u32, String>) -> String {
    programs
        .entry(pid)
        .or_insert_with(|| image_path(pid))
        .clone()
}

/// The full path of the process's exe; empty when the process cannot be
/// opened (it ended, or it is protected), never an error.
#[cfg(windows)]
fn image_path(pid: u32) -> String {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    // SAFETY: value arguments only; a null handle means it could not be opened.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return String::new();
    }
    let mut buffer = [0u16; 1024];
    let mut size = buffer.len() as u32;
    // SAFETY: `size` holds the buffer's length in characters and receives the
    // length written; the handle is open, and closed once, here.
    let read = unsafe {
        let read =
            QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, buffer.as_mut_ptr(), &mut size);
        CloseHandle(process);
        read
    };
    if read == 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buffer[..size as usize])
}

/// The process of the Store app inside the frame `frame`, when it runs.
#[cfg(windows)]
fn store_app_pid(frame: HWND) -> Option<u32> {
    use quickbar_core::windows::is_store_app_child;
    use windows_sys::Win32::UI::WindowsAndMessaging::EnumChildWindows;

    let mut children: Vec<HWND> = Vec::new();
    // SAFETY: as in `snapshot`: `collect` runs only during this call.
    unsafe {
        EnumChildWindows(
            frame,
            Some(collect),
            &mut children as *mut Vec<HWND> as LPARAM,
        )
    };
    children
        .into_iter()
        .find(|&child| is_store_app_child(&class_name(child)))
        .map(process_id)
}

/// Brings the window `handle` to the front, restoring it first when it is
/// minimized. Works because quickbar is the foreground process while Enter
/// runs, before the bar hides; no input is simulated.
#[cfg(windows)]
pub fn switch_to(handle: u64) -> Result<(), String> {
    use quickbar_core::windows::{SWITCH_REFUSED, WINDOW_CLOSED};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        IsIconic, IsWindow, SetForegroundWindow, ShowWindow, SW_RESTORE,
    };

    let hwnd = handle as usize as HWND;
    // SAFETY: each call takes the handle by value and Windows checks it, so a
    // window that closed is answered, never followed.
    unsafe {
        if IsWindow(hwnd) == 0 {
            return Err(WINDOW_CLOSED.into());
        }
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
            // A window can refuse the restore (an elevated one can, to quickbar):
            // say so rather than hide the bar over a window still minimized.
            if IsIconic(hwnd) != 0 {
                return Err(SWITCH_REFUSED.into());
            }
        }
        if SetForegroundWindow(hwnd) == 0 {
            return Err(SWITCH_REFUSED.into());
        }
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn snapshot(_own_pid: u32) -> Vec<WindowFacts> {
    Vec::new()
}

#[cfg(not(windows))]
pub fn switch_to(_handle: u64) -> Result<(), String> {
    Err("Not supported on this system".into())
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;

    #[test]
    fn elsewhere_there_is_no_window_to_list_or_switch_to() {
        assert_eq!(snapshot(1), Vec::new());
        assert_eq!(switch_to(1), Err("Not supported on this system".into()));
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use quickbar_core::windows::{is_switchable, SWITCH_REFUSED, WINDOW_CLOSED};
    use std::ptr::{null, null_mut};
    use std::sync::Mutex;
    use std::time::{SystemTime, UNIX_EPOCH};
    use windows_sys::Win32::Foundation::{LRESULT, WPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, IsIconic, SetWindowLongPtrW, ShowWindow,
        GWLP_WNDPROC, SW_MINIMIZE, WM_QUERYOPEN, WS_EX_TOOLWINDOW, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
    };

    /// One test at a time makes windows: a snapshot reads the titles of this
    /// process's windows, which waits on the thread that made them.
    static WINDOWS: Mutex<()> = Mutex::new(());

    /// A top-level window of the built-in Static class, destroyed when
    /// dropped. `owner` makes it an owned window.
    struct TestWindow(HWND);

    impl TestWindow {
        fn new(title: &str, ex_style: u32, owner: HWND) -> Self {
            let title: Vec<u16> = title.encode_utf16().chain([0]).collect();
            // SAFETY: both names are NUL-terminated and outlive the call; a
            // system class needs no instance handle.
            let hwnd = unsafe {
                CreateWindowExW(
                    ex_style,
                    windows_sys::w!("Static"),
                    title.as_ptr(),
                    WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                    0,
                    0,
                    240,
                    120,
                    owner,
                    null_mut(),
                    null_mut(),
                    null(),
                )
            };
            assert!(!hwnd.is_null(), "CreateWindowExW failed");
            TestWindow(hwnd)
        }

        fn handle(&self) -> u64 {
            self.0 as usize as u64
        }
    }

    impl Drop for TestWindow {
        fn drop(&mut self) {
            // SAFETY: the window was made by this thread; destroying one that
            // is already gone only fails.
            unsafe { DestroyWindow(self.0) };
        }
    }

    fn unique(name: &str) -> String {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        format!("quickbar QB-19 {name} {} {nanos}", std::process::id())
    }

    fn find(facts: &[WindowFacts], window: &TestWindow) -> WindowFacts {
        facts
            .iter()
            .find(|f| f.handle == window.handle())
            .cloned()
            .expect("the snapshot lists the window")
    }

    #[test]
    fn the_snapshot_lists_a_new_window_with_its_title_and_program_as_switchable() {
        let _one = WINDOWS.lock().unwrap_or_else(|e| e.into_inner());
        let title = unique("plain");
        let window = TestWindow::new(&title, 0, null_mut());
        // 0: no process to skip, so this test's own windows are read in full.
        let facts = find(&snapshot(0), &window);
        assert_eq!(facts.title, title);
        assert_eq!(facts.class_name, "Static");
        assert_eq!(facts.pid, std::process::id());
        let exe = std::env::current_exe().unwrap();
        assert!(
            facts.exe_path.eq_ignore_ascii_case(&exe.to_string_lossy()),
            "{} is not {}",
            facts.exe_path,
            exe.display()
        );
        assert!(
            facts.visible && !facts.owned && !facts.tool_window,
            "{facts:?}"
        );
        assert!(is_switchable(&facts, 0), "{facts:?}");
        // As quickbar's own window it is never listed, and not even read.
        assert!(!is_switchable(&facts, std::process::id()));
        let own = find(&snapshot(std::process::id()), &window);
        assert_eq!((own.title.as_str(), own.exe_path.as_str()), ("", ""));
    }

    #[test]
    fn a_tool_window_and_an_owned_window_are_in_the_snapshot_but_not_switchable() {
        let _one = WINDOWS.lock().unwrap_or_else(|e| e.into_inner());
        let owner = TestWindow::new(&unique("owner"), 0, null_mut());
        let owned = TestWindow::new(&unique("owned"), 0, owner.0);
        let tool = TestWindow::new(&unique("tool"), WS_EX_TOOLWINDOW, null_mut());
        let facts = snapshot(0);
        let (owner, owned, tool) = (
            find(&facts, &owner),
            find(&facts, &owned),
            find(&facts, &tool),
        );
        assert!(is_switchable(&owner, 0), "{owner:?}");
        assert!(owned.owned, "{owned:?}");
        assert!(!is_switchable(&owned, 0));
        assert!(tool.tool_window, "{tool:?}");
        assert!(!is_switchable(&tool, 0));
    }

    #[test]
    fn switching_to_a_window_that_closed_says_so() {
        let _one = WINDOWS.lock().unwrap_or_else(|e| e.into_inner());
        let window = TestWindow::new(&unique("closed"), 0, null_mut());
        let handle = window.handle();
        drop(window);
        assert_eq!(switch_to(handle), Err(WINDOW_CLOSED.into()));
    }

    #[test]
    fn switching_to_a_minimized_window_restores_it() {
        let _one = WINDOWS.lock().unwrap_or_else(|e| e.into_inner());
        let window = TestWindow::new(&unique("minimized"), 0, null_mut());
        // SAFETY: value arguments on a window this thread made.
        unsafe { ShowWindow(window.0, SW_MINIMIZE) };
        // SAFETY: value argument on a window this thread made.
        assert_ne!(unsafe { IsIconic(window.0) }, 0);
        // A test runner is not the foreground process, so Windows may refuse
        // the foreground; the restore happens either way.
        let result = switch_to(window.handle());
        assert!(
            result == Ok(()) || result == Err(SWITCH_REFUSED.into()),
            "{result:?}"
        );
        // SAFETY: as above.
        assert_eq!(unsafe { IsIconic(window.0) }, 0);
    }

    /// Answers no to every restore, as an elevated window can to quickbar,
    /// and leaves every other message to the default procedure.
    unsafe extern "system" fn refuses_restore(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if msg == WM_QUERYOPEN {
            return 0;
        }
        // SAFETY: the arguments are the ones Windows passed in.
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }

    #[test]
    fn a_minimized_window_that_refuses_the_restore_gives_the_refusal() {
        let _one = WINDOWS.lock().unwrap_or_else(|e| e.into_inner());
        let window = TestWindow::new(&unique("refuses restore"), 0, null_mut());
        // SAFETY: value arguments on a window this thread made; the new
        // procedure is a function that lives as long as the process.
        unsafe {
            SetWindowLongPtrW(
                window.0,
                GWLP_WNDPROC,
                refuses_restore as *const () as isize,
            );
            ShowWindow(window.0, SW_MINIMIZE);
        }
        // SAFETY: value argument on a window this thread made.
        assert_ne!(unsafe { IsIconic(window.0) }, 0);
        assert_eq!(switch_to(window.handle()), Err(SWITCH_REFUSED.into()));
        // SAFETY: as above.
        assert_ne!(unsafe { IsIconic(window.0) }, 0);
    }
}
