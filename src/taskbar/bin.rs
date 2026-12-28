//! The Recycle Bin on the dock (#364): a click opens it, files dropped on it
//! go into it, and a right click offers to empty it. Windows does all three
//! itself, with its own questions; this only asks it to, on threads of their
//! own, since a full bin or a big folder takes its time.

use std::path::{Component, Path};
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::UI::Shell::{
    FOF_ALLOWUNDO, FOF_WANTNUKEWARNING, FOFX_ADDUNDORECORD, FOFX_RECYCLEONDELETE, FOLDERID_RecycleBinFolder, FileOperation, IFileOperation, ILFree,
    IShellItem, SHCNE_CREATE, SHCNE_DELETE, SHCNE_MKDIR, SHCNE_RENAMEFOLDER, SHCNE_RENAMEITEM, SHCNE_RMDIR, SHCNE_UPDATEDIR, SHCNE_UPDATEITEM,
    SHCNRF_ShellLevel, SHChangeNotifyDeregister, SHChangeNotifyEntry, SHChangeNotifyRegister, SHCreateItemFromParsingName, SHEmptyRecycleBinW,
    SHGetKnownFolderIDList, SHQUERYRBINFO, SHQueryRecycleBinW,
};
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, PostMessageW, SetTimer};
use windows::core::{HSTRING, PCWSTR, Result, w};

use super::tray::settings::reg_text;
use super::{Host, TIMER_BIN, drop, icons, jumplist};
use crate::events::{WM_APP_BIN, WM_APP_BIN_FULL};
use crate::log;

/// How Windows names the bin, to open it.
const BIN: &str = "shell:RecycleBinFolder";
/// The bin's icons, as the user's theme or icon settings have them.
const ICON_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\CLSID\{645FF040-5081-101B-9F08-00AA002F954E}\DefaultIcon");
/// Windows' own pictures of it, full and empty.
const ICON_FILE: &str = r"%SystemRoot%\System32\imageres.dll";
const FULL_ICON: i32 = -54;
const EMPTY_ICON: i32 = -55;
/// The folder on each drive the bin keeps its files in.
const BIN_FOLDER: &str = "$Recycle.Bin";
/// Many files deleted at once are one piece of news.
const SETTLE_MS: u32 = 400;

/// The dock window told how full the bin is; 0 for none.
static TARGET: AtomicIsize = AtomicIsize::new(0);
/// How often it was asked for since the asking thread started; 0: no thread.
static ASKED: AtomicU32 = AtomicU32::new(0);

/// The icon source for the bin, `full` or not.
pub(super) fn icon_sources(full: bool) -> Vec<String> {
    let (value, index) = if full { (w!("full"), FULL_ICON) } else { (w!("empty"), EMPTY_ICON) };
    let own = reg_text(HKEY_CURRENT_USER, ICON_KEY, value).and_then(|v| icon_place(&v));
    let windows = (jumplist::expand_env(ICON_FILE), index);
    own.into_iter().chain([windows]).map(|(path, index)| icons::file_icon_source(&path, index)).collect()
}

/// The file and index in an icon's registry value: `C:\a.dll,-55`.
fn icon_place(value: &str) -> Option<(String, i32)> {
    let (path, index) = match value.rsplit_once(',') {
        Some((path, index)) if index.trim().parse::<i32>().is_ok() => (path, index.trim().parse().ok()?),
        _ => (value, 0),
    };
    let path = jumplist::expand_env(path.trim().trim_matches('"'));
    (!path.is_empty()).then_some((path, index))
}

/// Whether a file or folder may go into the bin from here: a whole path to
/// something on a drive, never a drive itself, nor what is in the bin
/// already (that would delete it for good). Nor a name ending in a dot or
/// a space: Windows leaves those off, and would take the file beside it.
fn recyclable(path: &str) -> bool {
    let p = Path::new(path);
    let in_bin = p.components().any(|c| matches!(c, Component::Normal(n) if n.eq_ignore_ascii_case(BIN_FOLDER)));
    let climbs = p.components().any(|c| c == Component::ParentDir);
    let unclear = path.split('\\').any(|part| part.ends_with(['.', ' ']));
    drop::sound(path) && p.file_name().is_some() && p.has_root() && !in_bin && !climbs && !unclear
}

/// Whether everything a drag carries may go into the bin.
pub(super) fn takes(files: &[String]) -> bool {
    !files.is_empty() && files.iter().all(|f| recyclable(f))
}

/// Runs `job` on a thread of its own that may show Windows' questions.
fn aside(name: &str, job: impl FnOnce() + Send + 'static) -> bool {
    let spawned = std::thread::Builder::new().name(name.into()).spawn(move || unsafe {
        let ready = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        job();
        if ready {
            CoUninitialize();
        }
    });
    if let Err(e) = &spawned {
        log::debug(&format!("{name} thread failed: {e}"));
    }
    spawned.is_ok()
}

/// Opens the bin in Explorer.
pub(super) fn open() {
    crate::controls::system::open(BIN);
}

/// Moves `files` into the bin. Windows asks first about any it could only
/// delete for good (too big for the bin, or on a network drive).
pub(super) fn recycle(files: Vec<String>) {
    if !takes(&files) {
        return;
    }
    aside("recycle", move || {
        if let Err(e) = recycle_now(&files) {
            log::debug(&format!("taskbar: files not recycled: {e}"));
        }
        ask();
    });
}

fn recycle_now(files: &[String]) -> Result<()> {
    unsafe {
        let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        op.SetOperationFlags(FOF_ALLOWUNDO | FOF_WANTNUKEWARNING | FOFX_RECYCLEONDELETE | FOFX_ADDUNDORECORD)?;
        for f in files {
            let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(f.as_str()), None)?;
            op.DeleteItem(&item, None)?;
        }
        op.PerformOperations()
    }
}

/// Empties the bin, once Windows' own question is answered with yes.
pub(super) fn empty() {
    aside("empty bin", || {
        // Also an error when it is empty already, or the answer was no.
        if let Err(e) = unsafe { SHEmptyRecycleBinW(None, PCWSTR::null(), 0) } {
            log::debug(&format!("taskbar: bin not emptied: {e}"));
        }
        ask();
    });
}

/// Whether anything is in the bin, on any drive.
fn is_full() -> Result<bool> {
    let mut info = SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
    unsafe { SHQueryRecycleBinW(PCWSTR::null(), &mut info) }?;
    // Read by value: the struct is packed on 32-bit Windows.
    let items = info.i64NumItems;
    Ok(items > 0)
}

/// Has the dock told how full the bin is (`WM_APP_BIN_FULL`), a moment from
/// now. Asked again meanwhile, the same thread looks once more.
fn ask() {
    if TARGET.load(Ordering::Relaxed) == 0 || ASKED.fetch_add(1, Ordering::AcqRel) > 0 {
        return;
    }
    let started = aside("bin", || {
        loop {
            let asked = ASKED.load(Ordering::Acquire);
            match is_full() {
                Ok(full) => tell(full),
                Err(e) => log::debug(&format!("taskbar: can't look into the bin: {e}")),
            }
            if ASKED.compare_exchange(asked, 0, Ordering::AcqRel, Ordering::Acquire).is_ok() {
                return;
            }
        }
    });
    if !started {
        ASKED.store(0, Ordering::Release);
    }
}

fn tell(full: bool) {
    let target = TARGET.load(Ordering::Relaxed);
    if target != 0 {
        let _ = unsafe { PostMessageW(Some(HWND(target as *mut _)), WM_APP_BIN_FULL, WPARAM(full.into()), LPARAM(0)) };
    }
}

/// Windows tells `hwnd` (`WM_APP_BIN`) of every change to the bin while this
/// is kept.
pub(super) struct Watch {
    hwnd: isize,
    /// Windows' number for it; 0 when it refused.
    id: u32,
}

impl Watch {
    fn start(hwnd: isize) -> Self {
        TARGET.store(hwnd, Ordering::Relaxed);
        let id = register(HWND(hwnd as *mut _)).unwrap_or_else(|e| {
            log::debug(&format!("taskbar: can't watch the bin: {e}"));
            0
        });
        ask();
        Self { hwnd, id }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        TARGET.store(0, Ordering::Relaxed);
        if self.id != 0 {
            let _ = unsafe { SHChangeNotifyDeregister(self.id) };
        }
    }
}

fn register(hwnd: HWND) -> Result<u32> {
    let events = SHCNE_CREATE.0
        | SHCNE_DELETE.0
        | SHCNE_MKDIR.0
        | SHCNE_RMDIR.0
        | SHCNE_RENAMEITEM.0
        | SHCNE_RENAMEFOLDER.0
        | SHCNE_UPDATEITEM.0
        | SHCNE_UPDATEDIR.0;
    unsafe {
        let pidl = SHGetKnownFolderIDList(&FOLDERID_RecycleBinFolder, 0, None)?;
        let entry = SHChangeNotifyEntry { pidl, fRecursive: true.into() };
        // Without SHCNRF_NewDelivery Windows keeps what the message points
        // to; it is never read here, only that something changed counts.
        let id = SHChangeNotifyRegister(hwnd, SHCNRF_ShellLevel, events as i32, WM_APP_BIN, 1, &entry);
        ILFree(Some(pidl));
        if id == 0 { Err(windows::core::Error::from_thread()) } else { Ok(id) }
    }
}

impl Host {
    /// Watches the bin for the first bar while it is on the dock.
    pub(super) fn watch_bin(&mut self) {
        let to = self.bars.first().filter(|_| self.cfg.recycle_bin).map(|b| b.hwnd.0 as isize);
        if self.bin_watch.as_ref().map(|w| w.hwnd) == to {
            return;
        }
        // The old one ends first: its end forgets whom to tell.
        self.bin_watch = None;
        self.bin_watch = to.map(Watch::start);
    }

    /// Something came into the bin or left it: a look once it settles.
    pub(super) fn on_bin_news(&self) {
        if let Some(b) = self.bars.first() {
            unsafe {
                SetTimer(Some(b.hwnd), TIMER_BIN, SETTLE_MS, None);
            }
        }
    }

    pub(super) fn on_bin_timer(&self, hwnd: HWND) {
        unsafe {
            let _ = KillTimer(Some(hwnd), TIMER_BIN);
        }
        ask();
    }

    pub(super) fn on_bin_full(&mut self, full: bool) {
        if self.bin_full != full {
            self.bin_full = full;
            self.redraw_all();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_icon_is_named_by_its_file_and_number() {
        let named = |p: &str, i| Some((p.to_string(), i));
        assert_eq!(icon_place(r"C:\a.dll,-55"), named(r"C:\a.dll", -55));
        assert_eq!(icon_place(r#""C:\my icons\bin.ico",0"#), named(r"C:\my icons\bin.ico", 0));
        assert_eq!(icon_place(r"C:\bin.ico"), named(r"C:\bin.ico", 0));
        // A comma in the name isn't a number.
        assert_eq!(icon_place(r"C:\full, blue.ico"), named(r"C:\full, blue.ico", 0));
        assert_eq!(icon_place(""), None);
        assert_eq!(icon_place(",0"), None);
    }

    #[test]
    fn windows_own_picture_is_there_for_a_theme_without_one() {
        for full in [true, false] {
            let last = icon_sources(full).pop().unwrap().to_lowercase();
            assert!(last.ends_with("imageres.dll") && !last.contains('%'), "{last}");
        }
        assert_ne!(icon_sources(true), icon_sources(false));
    }

    #[test]
    fn only_files_and_folders_go_into_the_bin() {
        assert!(recyclable(r"C:\a.txt") && recyclable(r"D:\photos\2024") && recyclable(r"\\server\share\a.txt"));
        assert!(!recyclable(r"C:\") && !recyclable(r"\\server\share") && !recyclable(r"\\server\share\"), "never a whole drive");
        assert!(!recyclable("a.txt") && !recyclable("C:a.txt") && !recyclable(""));
        assert!(!recyclable(r"C:\a\..") && !recyclable(r"C:\a\..\b"));
        assert!(!recyclable(r"C:\report.") && !recyclable(r"C:\report ") && !recyclable(r"C:\old. \a.txt"), "Windows would read another name");
    }

    #[test]
    fn what_is_in_the_bin_already_stays_there() {
        assert!(!recyclable(r"C:\$Recycle.Bin\S-1-5-21\$RABCDEF.txt"));
        assert!(!recyclable(r"D:\$RECYCLE.BIN\S-1-5-21\$RABCDEF\in it.txt"));
    }

    #[test]
    fn a_drag_goes_into_the_bin_whole_or_not_at_all() {
        let files = |f: &[&str]| f.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(takes(&files(&[r"C:\a.txt", r"C:\b"])));
        assert!(!takes(&files(&[r"C:\a.txt", r"D:\"])));
        assert!(!takes(&[]));
    }

    /// The bin's own two files for `path` (its name and place, its content).
    fn in_the_bin(path: &Path) -> Option<[std::path::PathBuf; 2]> {
        let wanted: Vec<u8> = path.to_str()?.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let root = path.ancestors().last()?.join(BIN_FOLDER);
        std::fs::read_dir(root).ok()?.flatten().filter_map(|user| std::fs::read_dir(user.path()).ok()).flat_map(|d| d.flatten()).find_map(|f| {
            let name = f.file_name().into_string().ok()?;
            let rest = name.strip_prefix("$I")?;
            let about = std::fs::read(f.path()).ok()?;
            about.windows(wanted.len()).any(|w| w == wanted).then(|| [f.path(), f.path().with_file_name(format!("$R{rest}"))])
        })
    }

    /// A file of its own goes into the bin, Windows says so, and only that
    /// file is taken out again. Run: cargo test live_a_file_goes_into_the_bin -- --ignored --nocapture
    #[test]
    #[ignore = "uses the real Recycle Bin"]
    fn live_a_file_goes_into_the_bin() {
        use std::time::{Duration, Instant};
        use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, WINDOW_EX_STYLE, WINDOW_STYLE};
        // The register's news is sent, not posted: a window procedure sees it.
        static NEWS: AtomicU32 = AtomicU32::new(0);
        unsafe extern "system" fn seen(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> windows::Win32::Foundation::LRESULT {
            if msg == WM_APP_BIN {
                NEWS.fetch_add(1, Ordering::Relaxed);
                eprintln!("news {:#x}", lp.0);
            }
            unsafe { windows::Win32::UI::WindowsAndMessaging::DefWindowProcW(h, msg, wp, lp) }
        }
        let _queue = crate::ui_thread().unwrap();
        let dev = crate::render::device::RenderDevice::new().unwrap();
        for full in [true, false] {
            assert!(icons::IconCache::default().get(&dev, "bin", &icon_sources(full), 24).is_some(), "{full}");
        }
        let hwnd = unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!(""), WINDOW_STYLE(0), 0, 0, 0, 0, None, None, None, None) }.unwrap();
        #[allow(clippy::fn_to_numeric_cast)]
        unsafe {
            use windows::Win32::UI::WindowsAndMessaging::{GWLP_WNDPROC, SetWindowLongPtrW};
            SetWindowLongPtrW(hwnd, GWLP_WNDPROC, seen as *const () as isize);
        }
        let watch = Watch::start(hwnd.0 as isize);
        assert_ne!(watch.id, 0);
        let mut full = None;
        let mut pump = |done: &mut dyn FnMut(Option<bool>) -> bool| {
            let until = Instant::now() + Duration::from_secs(8);
            let mut m = MSG::default();
            while Instant::now() < until && !done(full) {
                while unsafe { PeekMessageW(&mut m, None, 0, 0, PM_REMOVE) }.as_bool() {
                    if m.message == WM_APP_BIN_FULL {
                        full = Some(m.wParam.0 != 0);
                    }
                    unsafe { DispatchMessageW(&m) };
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            done(full)
        };
        assert!(pump(&mut |full| full.is_some()), "told how full it is at the start");
        let file = std::env::temp_dir().join(format!("gendock-bin-test-{}.txt", std::process::id()));
        std::fs::write(&file, "a test of the Recycle Bin").unwrap();
        recycle(vec![file.to_str().unwrap().to_string()]);
        let gone = pump(&mut |_| !file.exists());
        let pair = in_the_bin(&file);
        let heard = pump(&mut |_| NEWS.load(Ordering::Relaxed) > 0);
        let is = pump(&mut |full| full == Some(true));
        // Only this test's own file leaves the bin.
        for f in pair.iter().flatten() {
            std::fs::remove_file(f).unwrap();
        }
        drop(watch);
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
        assert!(gone && pair.is_some(), "gone {gone}, in the bin {pair:?}");
        assert!(heard && is, "news {heard}, full {is}");
    }
}
