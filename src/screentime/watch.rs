//! Looks every few seconds which app is in front and whether anyone is
//! there, on a thread of its own.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::Power::{CallNtPowerInformation, ES_DISPLAY_REQUIRED, SystemExecutionState};
use windows::Win32::System::SystemInformation::{GetTickCount, GetTickCount64};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::WindowsAndMessaging::{GA_ROOTOWNER, GetAncestor, GetForegroundWindow, GetWindowThreadProcessId};

use super::{App, Icon, Log, News, RECENT, too_old};
use crate::calendar::dates::Day;
use crate::config::KeepTime;
use crate::events::{AppEvent, EventSender};
use crate::taskbar::icons::icon_pixels;
use crate::taskbar::winwatch::{class_of, process_of};
use crate::taskmgr::calc::display_fallback;
use crate::taskmgr::sys::{ProcReader, exe_path, file_description};
use crate::{kept, log, net};

const EVERY: Duration = Duration::from_secs(5);
/// What runs behind the front is looked for at every so many looks.
const LOOKS: u32 = 6;
/// A longer gap was sleep, not use.
const MOST_MS: u64 = 10_000;
/// Nobody is there after this long without keys or mouse, unless something
/// plays.
const AWAY_MS: u32 = 2 * 60_000;
const SAVE_MS: u64 = 60_000;
/// Days are sorted once the date has been the same for so long: Windows may
/// still have to put the clock right after a start.
const SETTLED_MS: u64 = 10 * 60_000;
const DAY_MS: u64 = 24 * 60 * 60_000;
/// The older days are tried again after so long when they can't be read.
const AGAIN: Duration = Duration::from_secs(2);
/// Icons read within so long come together: each time, the tab is drawn anew.
const TOGETHER: Duration = Duration::from_millis(250);
/// Read at this size and drawn smaller.
const ICON_PX: i32 = 64;

/// Days that are kept, with today (`[screentime] keep`).
static KEEP: AtomicI64 = AtomicI64::new(KeepTime::TwoWeeks.days());

/// Files that are to be gone but could not be deleted yet. It is held while the
/// file of the older days is sorted or deleted, and is everyone's: a counter
/// that is switched off may still be sorting. Taken before a `State`, never
/// after.
static LEFTOVER: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

/// Taken up at the next start or when the next day begins: whoever only tries
/// the choices in Settings loses nothing.
pub fn set_keep(days: i64) {
    KEEP.store(days, Ordering::Relaxed);
}

fn keep() -> i64 {
    KEEP.load(Ordering::Relaxed)
}

/// Windows' own surfaces, and the lock screen: no app is used.
const NOT_APPS: [&str; 8] = [
    "lockapp.exe",
    "logonui.exe",
    "searchhost.exe",
    "searchapp.exe",
    "startmenuexperiencehost.exe",
    "shellexperiencehost.exe",
    "textinputhost.exe",
    "screenclippinghost.exe",
];
/// Explorer's folders; its other windows are the desktop and the taskbar.
const FOLDERS: [&str; 2] = ["CabinetWClass", "ExploreWClass"];

#[derive(Default)]
struct State {
    /// The last days; those before them are only in their file.
    log: Log,
    /// The first of the older days.
    older_from: Option<i64>,
    /// How often everything was cleared: what was read before doesn't count.
    cleared: u32,
    /// The file of the last days is there but could not be read yet: until
    /// then nothing is written over it, and `log` has only what was counted
    /// since.
    unread: bool,
    off: bool,
    dirty: bool,
    saved_at: u64,
}

/// The counting; it ends when this is dropped.
pub struct Counter {
    state: Arc<Mutex<State>>,
    file: PathBuf,
}

fn locked<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

fn save(s: &mut State, file: &Path) {
    if !s.dirty || s.unread {
        return;
    }
    s.saved_at = unsafe { GetTickCount64() };
    match kept::save(file, &s.log) {
        Ok(()) => s.dirty = false,
        Err(e) => log::debug(&format!("keeping the screen time failed: {e}")),
    }
}

/// The file of the days before the last ones, beside `file`.
fn older_file(file: &Path) -> PathBuf {
    let name = file.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    file.with_file_name(format!("{name}-older.json"))
}

/// What `file` holds, for whoever writes it next: one that is damaged is put
/// aside, and once it is `late`, one that can't be decrypted, as that stays so.
/// An error when it can't be read just now: writing it anew would lose it.
fn load(file: &Path, late: bool) -> io::Result<Log> {
    kept::try_load(file).or_else(|e| {
        if !kept::is_damaged(&e) && !(late && e.kind() == io::ErrorKind::Other) {
            return Err(e);
        }
        log::debug(&format!("{} is put aside: {e}", file.display()));
        kept::put_aside(file).map(|()| Log::default())
    })
}

/// Whether `file` is gone.
fn delete(file: &Path) -> bool {
    match std::fs::remove_file(file) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => {
            log::debug(&format!("deleting {} failed: {e}", file.display()));
            false
        }
        _ => true,
    }
}

/// What a write that failed left beside `file`.
fn unfinished(file: &Path) -> PathBuf {
    file.with_extension("json.tmp")
}

/// Everything that clearing deletes beside `file`, also what was put aside.
fn beside(file: &Path) -> [PathBuf; 4] {
    let older = older_file(file);
    [unfinished(&older), older.with_extension("bad"), file.with_extension("bad"), older]
}

/// Tries again what could not be deleted, and once nothing of it is left, takes
/// back that the older days were cleared.
fn delete_leftover(leftover: &mut BTreeSet<PathBuf>, s: &mut State, file: &Path) {
    let files = beside(file);
    for f in &files {
        if leftover.contains(f) && delete(f) {
            leftover.remove(f);
        }
    }
    if s.log.older_cleared && !files.iter().any(|f| leftover.contains(f)) {
        s.log.older_cleared = false;
        s.dirty = true;
        save(s, file);
        // As long as the file says so, the next start deletes the older days:
        // none may be written until then.
        s.log.older_cleared = s.dirty;
    }
}

/// Does what could not be done before: reads the last days, and deletes what is
/// to be gone.
fn catch_up(leftover: &mut BTreeSet<PathBuf>, state: &Mutex<State>, file: &Path, now: u64) {
    let read = {
        let s = locked(state);
        if s.off {
            return;
        }
        // Until it was read, `saved_at` is the start.
        s.unread.then(|| now.saturating_sub(s.saved_at) >= SETTLED_MS)
    }
    // Without the state, which the tab takes to draw. Clearing and switching
    // off wait for `leftover`, so only more was counted meanwhile.
    .map(|late| load(file, late));
    let mut s = locked(state);
    match read {
        Some(Ok(log)) => {
            if log.older_cleared {
                leftover.extend(beside(file));
            }
            let counted = std::mem::replace(&mut s.log, log);
            s.log.add_up(counted);
            s.unread = false;
        }
        Some(Err(e)) => log::debug(&format!("reading the screen time failed: {e}")),
        None => {}
    }
    delete_leftover(leftover, &mut s, file);
}

/// Whether days in `file` or beside it would go if only two weeks were kept.
/// When it can't be read, they may.
pub fn has_older(file: &Path, today: i64) -> bool {
    let older = older_file(file);
    older.exists() || older.with_extension("bad").exists() || kept::try_load::<Log>(file).map_or(true, |l| !too_old(&l.numbers(), today, RECENT, RECENT as usize).is_empty())
}

/// The older days to show: none when they only could not be deleted yet. That
/// they were cleared may be in the file of the last days, so it comes first.
fn read_days(state: &Mutex<State>, older: &Path) -> io::Result<Log> {
    if locked(state).unread {
        return Err(io::Error::other("the last days could not be read yet"));
    }
    if locked(&LEFTOVER).contains(older) { Ok(Log::default()) } else { kept::try_load(older) }
}

/// Finds the first of the older days, for the tab's arrows.
fn look_back(state: &Mutex<State>, file: &Path, today: i64) -> io::Result<()> {
    let cleared = locked(state).cleared;
    let first = read_days(state, &older_file(file))?.first(today, keep());
    let mut s = locked(state);
    if s.cleared == cleared {
        s.older_from = first;
    }
    Ok(())
}

/// Puts the days that aren't among the last ones any more into their own
/// file, and forgets those that were kept for `keep` days. The file comes
/// first: cut off in between, a day is in both, and counts once. Days that a
/// wrong date had put there come back.
fn sort_out(state: &Mutex<State>, file: &Path, today: i64, keep: impl Fn() -> i64) -> io::Result<()> {
    let to = older_file(file);
    // Held from reading to the end: whoever clears or switches off meanwhile
    // waits, and nobody else writes the file.
    let mut leftover = locked(&LEFTOVER);
    {
        let s = locked(state);
        if s.off {
            return Ok(());
        }
        if s.unread || s.log.older_cleared || leftover.contains(&to) {
            return Err(io::Error::other("something has to be read or deleted first"));
        }
    }
    // It is never sorted in the first ten minutes.
    let mut older = load(&to, true)?;
    // Only now: a longer time chosen meanwhile counts.
    let keep = keep();
    if keep <= RECENT {
        // Two weeks are two weeks, also for what was put aside.
        leftover.extend(Some(to.with_extension("bad")).filter(|f| !delete(f)));
    }
    let (mut going, moved, mut all) = {
        let s = locked(state);
        let going = too_old(&s.log.numbers(), today, RECENT, 2 * RECENT as usize);
        let moved = s.log.part(&going);
        (going, moved, s.log.numbers())
    };
    older.join(moved);
    let had = older.numbers();
    all.extend(&had);
    let gone = too_old(&all, today, keep, keep as usize);
    older.remove(&gone);
    let left = older.numbers();
    if left.is_empty() {
        leftover.extend([unfinished(&to), to].into_iter().filter(|f| !delete(f)));
    } else if !going.is_empty() || left != had {
        kept::save(&to, &older)?;
    }
    let back = older.part(&left.range(today - RECENT + 1..=today).copied().collect());
    let mut s = locked(state);
    // The last days too: with few of them, some are older than wanted.
    going.extend(gone);
    if !going.is_disjoint(&s.log.numbers()) {
        s.log.remove(&going);
        s.dirty = true;
    }
    if back != Log::default() {
        s.log.join(back);
        s.dirty = true;
    }
    s.older_from = older.first(today, keep);
    Ok(())
}

impl Counter {
    pub fn start(file: PathBuf) -> Counter {
        let now = unsafe { GetTickCount64() };
        let state = Arc::new(Mutex::new(State { unread: true, saved_at: now, ..State::default() }));
        catch_up(&mut locked(&LEFTOVER), &state, &file, now);
        let (shared, to) = (state.clone(), file.clone());
        net::spawn("screen-time", move || run(&shared, &to));
        Counter { state, file }
    }

    /// The last days, and the first day of all that are kept.
    pub fn log(&self, today: i64) -> (Log, Option<i64>) {
        let s = locked(&self.state);
        let first = s.log.first(today, keep()).into_iter().chain(s.older_from).min();
        (s.log.clone(), first.map(|d| d.max(today - keep() + 1)))
    }

    /// Reads the older days on a thread of its own; they come as an event with
    /// the number this returns. An answer to an earlier question has another
    /// one: it may be from before everything was cleared.
    pub fn read_older(&self, tx: EventSender) -> u64 {
        static ASKED: AtomicU64 = AtomicU64::new(0);
        let number = ASKED.fetch_add(1, Ordering::Relaxed);
        let (state, older) = (self.state.clone(), older_file(&self.file));
        net::spawn("older-screen-time", move || {
            let read = read_days(&state, &older).map(Arc::new);
            if let Err(e) = &read {
                log::debug(&format!("reading older screen time failed: {e}"));
                // The tab asks again as soon as it hears of it.
                std::thread::sleep(AGAIN);
            }
            tx.send(AppEvent::ScreenTime(News::Older(number, read.ok())));
        });
        number
    }

    pub fn clear(&self) {
        let mut leftover = locked(&LEFTOVER);
        let mut s = locked(&self.state);
        // Written before anything is deleted: if that fails, or the app ends in
        // between, the next start goes on with it.
        s.log = Log { older_cleared: true, ..Log::default() };
        s.older_from = None;
        s.cleared += 1;
        s.unread = false;
        s.dirty = true;
        save(&mut s, &self.file);
        if s.dirty {
            // This needs neither room on the disk nor encryption.
            delete(&self.file);
            delete(&unfinished(&self.file));
        }
        leftover.extend(beside(&self.file));
        delete_leftover(&mut leftover, &mut s, &self.file);
    }
}

/// Reads the icons of these apps (name, program) on a thread of its own: a
/// program of long ago may be on a drive that takes seconds to say it's gone.
pub fn read_icons(apps: Vec<(String, String)>, tx: EventSender) {
    let spawned = std::thread::Builder::new().name("screen-time-icons".into()).spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let (mut icons, mut sent) = (Vec::new(), Instant::now());
        for (name, exe) in apps {
            if !icons.is_empty() && sent.elapsed() >= TOGETHER {
                tx.send(AppEvent::ScreenTime(News::Icons(std::mem::take(&mut icons))));
                sent = Instant::now();
            }
            if let Ok((w, h, pixels)) = icon_pixels(&exe, ICON_PX) {
                icons.push(Icon { name, size: (w, h), pixels });
            }
        }
        if !icons.is_empty() {
            tx.send(AppEvent::ScreenTime(News::Icons(icons)));
        }
    });
    if let Err(e) = spawned {
        log::debug(&format!("screen-time-icons thread failed: {e}"));
    }
}

impl Drop for Counter {
    fn drop(&mut self) {
        // Held to the end: a sort that still runs changes the last days at its
        // end, and they are saved after it.
        let mut leftover = locked(&LEFTOVER);
        catch_up(&mut leftover, &self.state, &self.file, unsafe { GetTickCount64() });
        let mut s = locked(&self.state);
        s.off = true;
        save(&mut s, &self.file);
    }
}

/// Whether it can be `today`, so long after the day it was at the start. One
/// more or less is midnight, or a journey.
fn fits(start: i64, today: i64, since_ms: u64) -> bool {
    (today - start - (since_ms / DAY_MS) as i64).abs() <= 1
}

/// Sorts when it is time to (`next`). What failed is tried again on the same
/// day; nothing is lost, the days stay where they are until then.
fn sort_when_due(next: &mut Option<u64>, now: u64, sort: impl FnOnce() -> io::Result<()>) {
    if next.is_some_and(|at| now >= at) {
        *next = sort().err().map(|e| {
            log::debug(&format!("putting older screen time away failed: {e}"));
            now + SETTLED_MS
        });
    }
}

/// What one look has found.
struct Look {
    now: u64,
    today: i64,
    ms: u64,
    here: bool,
    app: Option<App>,
}

/// Counts a look, unless everything was `cleared` since the one before.
fn count(s: &mut State, file: &Path, cleared: &mut u32, running: &mut BTreeSet<String>, look: Look) {
    let Look { now, today, ms, here, app } = look;
    if s.cleared != *cleared {
        // What still runs would be back at once.
        *cleared = s.cleared;
        running.clear();
    } else if here {
        let front = app.as_ref().map(|a| a.name.as_str());
        for name in running.iter().filter(|n| Some(n.as_str()) != front) {
            s.log.add_behind(today, name, ms);
            s.dirty = true;
        }
        if let Some(app) = app {
            s.log.add(today, &app, ms);
            s.dirty = true;
        }
    }
    // Clearing may have saved after this look was taken.
    if now.saturating_sub(s.saved_at) >= SAVE_MS {
        save(s, file);
    }
}

fn run(state: &Mutex<State>, file: &Path) {
    let mut finder = Finder::default();
    let mut last = unsafe { GetTickCount64() };
    let (mut running, mut looks) = (BTreeSet::new(), 0);
    let mut cleared = locked(state).cleared;
    // The date, and when its days are to be sorted, if they still are.
    let (mut date, mut next) = (Day::today().number(), Some(last + SETTLED_MS));
    let start = (date, last);
    // As chosen when the day began: a choice made since then can be undone.
    let mut keeping = keep();
    let mut looked = false;
    loop {
        if !looked {
            looked = look_back(state, file, date).inspect_err(|e| log::debug(&format!("reading older screen time failed: {e}"))).is_ok();
        }
        std::thread::sleep(EVERY);
        let now = unsafe { GetTickCount64() };
        let ms = now - std::mem::replace(&mut last, now);
        let here = ms <= MOST_MS && present(idle_ms(), playing());
        let app = if here { finder.in_front() } else { None };
        if here {
            if looks % LOOKS == 0 {
                let known = locked(state).log.known().clone();
                running = finder.running(&known);
            }
            looks = looks.wrapping_add(1);
        }
        let today = Day::today().number();
        if today != date {
            (date, next) = (today, Some(now + SETTLED_MS));
            keeping = keep();
        }
        if fits(start.0, today, now - start.1) {
            sort_when_due(&mut next, now, || sort_out(state, file, today, || keeping.max(keep())));
        }
        catch_up(&mut locked(&LEFTOVER), state, file, now);
        let mut s = locked(state);
        if s.off {
            return;
        }
        count(&mut s, file, &mut cleared, &mut running, Look { now, today, ms, here, app });
    }
}

fn present(idle: u32, playing: bool) -> bool {
    idle < AWAY_MS || playing
}

fn idle_ms() -> u32 {
    let mut i = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    if unsafe { GetLastInputInfo(&mut i) }.as_bool() { unsafe { GetTickCount() }.wrapping_sub(i.dwTime) } else { 0 }
}

/// Something keeps the screen on: a video, a game, a call.
fn playing() -> bool {
    let mut state = 0u32;
    let out = Some((&mut state as *mut u32).cast());
    let read = unsafe { CallNtPowerInformation(SystemExecutionState, None, 0, out, size_of::<u32>() as u32) };
    read.is_ok() && state & ES_DISPLAY_REQUIRED.0 != 0
}

/// Whether a window of this kind, of this program, is an app in use.
fn is_app(exe: &str, class: &str) -> bool {
    match file_of(exe).as_str() {
        "" => false,
        "explorer.exe" => FOLDERS.contains(&class),
        f => !NOT_APPS.contains(&f),
    }
}

fn file_of(path: &str) -> String {
    Path::new(path).file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// Windows' own programs run all the time, or sleep after they were closed.
fn is_windows_own(exe: &str) -> bool {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into()).to_lowercase();
    exe.to_lowercase().starts_with(&format!("{root}\\")) || file_of(exe) == "explorer.exe"
}

#[derive(Default)]
struct Finder {
    /// The last window looked at, and what it was.
    last: Option<(isize, u32, Option<App>)>,
    names: HashMap<String, String>,
    procs: ProcReader,
}

impl Finder {
    fn in_front(&mut self) -> Option<App> {
        // A dialog belongs to its app's window.
        let front = unsafe { GetAncestor(GetForegroundWindow(), GA_ROOTOWNER) };
        if front.is_invalid() {
            return None;
        }
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(front, Some(&mut pid)) };
        if pid == std::process::id() {
            return None;
        }
        let key = (front.0 as isize, pid);
        if let Some((hwnd, p, app)) = &self.last
            && (*hwnd, *p) == key
        {
            return app.clone();
        }
        let (app_pid, path) = process_of(front);
        let exe = if path.is_empty() { self.image(app_pid) } else { path };
        let app = is_app(&exe, &class_of(front)).then(|| App { name: self.name(&exe), exe });
        self.last = Some((key.0, key.1, app.clone()));
        app
    }

    /// Which of the `known` apps (name, program) run now, with a window or
    /// without. Others are never counted: most of what runs is no app.
    fn running(&mut self, known: &BTreeMap<String, String>) -> BTreeSet<String> {
        let files: HashMap<String, &String> = known.iter().filter(|(_, exe)| !is_windows_own(exe)).map(|(name, exe)| (file_of(exe), name)).collect();
        let mut out = BTreeSet::new();
        for p in self.procs.read() {
            let Some(name) = files.get(&p.image.to_lowercase()) else { continue };
            // Two apps may have programs of the same name; and one that was
            // updated is in another folder.
            let name = exe_path(p.id.pid).map_or_else(|| name.to_string(), |exe| self.name(&exe));
            if known.contains_key(&name) {
                out.insert(name);
            }
        }
        out
    }

    /// Only the program's name: some games don't let anyone look at them.
    fn image(&mut self, pid: u32) -> String {
        self.procs.read().into_iter().find(|p| p.id.pid == pid).map(|p| p.image).unwrap_or_default()
    }

    fn name(&mut self, exe: &str) -> String {
        if let Some(n) = self.names.get(exe) {
            return n.clone();
        }
        let file = Path::new(exe).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let name = file_description(exe).unwrap_or_else(|| display_fallback(&file));
        self.names.insert(exe.into(), name.clone());
        name
    }
}

#[cfg(test)]
mod tests {
    use std::os::windows::fs::OpenOptionsExt;

    use windows::Win32::Storage::FileSystem::FILE_SHARE_DELETE;

    use super::*;

    #[test]
    fn away_means_no_input_and_nothing_playing() {
        assert!(present(0, false) && present(AWAY_MS - 1, false));
        assert!(!present(AWAY_MS, false) && present(AWAY_MS, true));
    }

    #[test]
    fn windows_own_surfaces_are_no_apps() {
        assert!(is_app("C:\\Windows\\explorer.exe", "CabinetWClass"));
        assert!(!is_app("C:\\Windows\\explorer.exe", "Progman"));
        assert!(!is_app("C:\\Windows\\SystemApps\\x\\LockApp.exe", "Windows.UI.Core.CoreWindow"));
        assert!(is_app("D:\\game.exe", "Game") && is_app("game.exe", "Game") && !is_app("", "Game"));
    }

    #[test]
    fn only_known_apps_that_run_are_behind() {
        let exe = std::env::current_exe().unwrap().to_string_lossy().into_owned();
        let mut f = Finder::default();
        let me = f.name(&exe);
        let known = |exe: &str| BTreeMap::from([(me.clone(), exe.to_string()), ("gone".into(), "C:/gone/none.exe".into())]);
        assert_eq!(f.running(&known(&exe)), BTreeSet::from([me.clone()]));
        // After an update it is in another folder.
        assert_eq!(f.running(&known(&format!("C:\\old\\{}", file_of(&exe)))), BTreeSet::from([me.clone()]));
        assert!(f.running(&BTreeMap::new()).is_empty());
        assert!(is_windows_own("C:\\Windows\\explorer.exe") && !is_windows_own(&exe));
    }

    #[test]
    fn what_was_counted_is_kept_when_it_is_switched_off() {
        let file = kept::test_file("screentime");
        let c = Counter::start(file.clone());
        let today = Day::today().number();
        {
            let mut s = locked(&c.state);
            s.log.add(today, &App { name: "a".into(), exe: "a.exe".into() }, 90_000);
            s.dirty = true;
        }
        let state = c.state.clone();
        drop(c);
        assert!(locked(&state).off);
        let c = Counter::start(file.clone());
        assert_eq!(front(&c.log(today).0, today), 90_000);
        c.clear();
        drop(c);
        assert_eq!(kept::load::<Log>(&file), Log::default());
        std::fs::remove_file(file).unwrap();
    }

    fn front(log: &Log, day: i64) -> u64 {
        super::super::History { recent: log.clone(), ..Default::default() }.total(day..=day)
    }

    fn state_of(days: std::ops::RangeInclusive<i64>) -> Mutex<State> {
        let mut log = Log::default();
        days.for_each(|d| log.add(d, &App { name: "a".into(), exe: "a.exe".into() }, 60_000));
        Mutex::new(State { log, ..State::default() })
    }

    #[test]
    fn older_days_go_to_their_file_and_then_away() {
        let file = kept::test_file("sorted");
        let older = older_file(&file);
        let state = state_of(100..=120);
        sort_out(&state, &file, 120, || 92).unwrap();
        assert_eq!(locked(&state).log.numbers(), (107..=120).collect());
        assert_eq!(locked(&state).older_from, Some(100));
        assert!(locked(&state).dirty);
        assert_eq!(kept::load::<Log>(&older).numbers(), (100..=106).collect());
        // Again on the same day: nothing changes.
        sort_out(&state, &file, 120, || 92).unwrap();
        assert_eq!(kept::load::<Log>(&older).numbers(), (100..=106).collect());
        // Two weeks chosen: the next time they are gone, and the file too.
        sort_out(&state, &file, 120, || 14).unwrap();
        assert!(!older.exists() && locked(&state).older_from.is_none());
        assert_eq!(locked(&state).log.numbers().len(), 14);
    }

    #[test]
    fn a_day_written_to_both_files_counts_once() {
        let file = kept::test_file("twice");
        let older = older_file(&file);
        // Stopped after the older days were written, before the last ones were.
        let mut both = Log::default();
        both.add(100, &App { name: "a".into(), exe: "a.exe".into() }, 60_000);
        kept::save(&older, &both).unwrap();
        let state = state_of(100..=120);
        sort_out(&state, &file, 120, || 731).unwrap();
        assert_eq!(front(&kept::load::<Log>(&older), 100), 60_000);
        std::fs::remove_file(older).unwrap();
    }

    /// Held so that nobody else can read, write or delete it.
    fn hold(file: &Path) -> std::fs::File {
        std::fs::OpenOptions::new().read(true).share_mode(0).open(file).unwrap()
    }

    fn write_days(file: &Path, days: std::ops::RangeInclusive<i64>) {
        kept::save(file, &locked(&state_of(days)).log).unwrap();
    }

    #[test]
    fn older_days_that_cannot_be_read_now_are_not_written_over() {
        let file = kept::test_file("locked");
        let older = older_file(&file);
        write_days(&older, 1..=5);
        let state = state_of(100..=120);
        // May be replaced, but not read.
        let held = std::fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_DELETE.0).open(&older).unwrap();
        // With two weeks too: on a PC that is seldom used they may still count.
        for keep in [731, 14] {
            assert!(sort_out(&state, &file, 120, || keep).is_err());
            assert_eq!(locked(&state).log.numbers().len(), 21);
        }
        drop(held);
        sort_out(&state, &file, 120, || 731).unwrap();
        assert_eq!(kept::load::<Log>(&older).numbers().len(), 12);
        std::fs::remove_file(older).unwrap();
    }

    #[test]
    fn older_days_of_another_account_are_put_aside() {
        let file = kept::test_file("foreign");
        let older = older_file(&file);
        let bad = older.with_extension("bad");
        std::fs::write(&older, "sealed:by someone else").unwrap();
        let state = state_of(100..=120);
        assert!(read_days(&state, &older).is_err() && older.exists());
        sort_out(&state, &file, 120, || 731).unwrap();
        assert_eq!(std::fs::read(&bad).unwrap(), b"sealed:by someone else");
        assert_eq!(read_days(&state, &older).unwrap().numbers(), (100..=106).collect());
        // Two weeks stay two weeks.
        sort_out(&state, &file, 120, || 14).unwrap();
        assert!(!older.exists() && !bad.exists() && locked(&state).log.numbers().len() == 14);
    }

    #[test]
    fn only_sorting_puts_damaged_older_days_aside() {
        let file = kept::test_file("damaged");
        let older = older_file(&file);
        let bad = older.with_extension("bad");
        std::fs::write(&older, "{\"days\":{\"1").unwrap();
        let state = state_of(100..=120);
        assert!(read_days(&state, &older).is_err() && look_back(&state, &file, 120).is_err());
        assert!(older.exists() && !bad.exists());
        sort_out(&state, &file, 120, || 731).unwrap();
        assert_eq!(std::fs::read(&bad).unwrap(), b"{\"days\":{\"1");
        assert_eq!(kept::load::<Log>(&older).numbers(), (100..=106).collect());
        [older, bad].iter().for_each(|f| std::fs::remove_file(f).unwrap());
    }

    #[test]
    fn last_days_that_cannot_be_read_at_the_start_are_waited_for() {
        let file = kept::test_file("unread");
        let older = older_file(&file);
        write_days(&file, 100..=120);
        write_days(&older, 1..=5);
        let held = hold(&file);
        let c = Counter::start(file.clone());
        {
            let mut s = locked(&c.state);
            s.log.add(120, &App { name: "a".into(), exe: "new.exe".into() }, 5_000);
            s.dirty = true;
        }
        catch_up(&mut locked(&LEFTOVER), &c.state, &file, 0);
        // Whether the older days were cleared isn't known yet either.
        assert!(read_days(&c.state, &older).is_err());
        assert!(sort_out(&c.state, &file, 120, || 731).is_err());
        drop(held);
        save(&mut locked(&c.state), &file);
        assert_eq!(kept::load::<Log>(&file), locked(&state_of(100..=120)).log);
        catch_up(&mut locked(&LEFTOVER), &c.state, &file, 0);
        drop(c);
        let read = kept::load::<Log>(&file);
        assert_eq!((read.numbers().len(), front(&read, 120), front(&read, 119)), (21, 65_000, 60_000));
        assert_eq!(read.known()["a"], "new.exe");

        // Nobody waits for what was cleared.
        let held = hold(&file);
        let c = Counter::start(file.clone());
        c.clear();
        drop(held);
        drop(c);
        assert_eq!(kept::load::<Log>(&file), Log::default());
        assert!(!older.exists());
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn last_days_of_another_account_are_put_aside_after_a_while() {
        let file = kept::test_file("foreign-last");
        let bad = file.with_extension("bad");
        std::fs::write(&file, "sealed:by someone else").unwrap();
        let state = Mutex::new(State { unread: true, saved_at: 1_000, ..State::default() });
        let look = |now| catch_up(&mut locked(&LEFTOVER), &state, &file, now);
        look(1_000 + SETTLED_MS - 1);
        assert!(locked(&state).unread && file.exists());
        look(1_000 + SETTLED_MS);
        assert!(!locked(&state).unread && !file.exists());
        assert_eq!(std::fs::read(&bad).unwrap(), b"sealed:by someone else");
        std::fs::remove_file(bad).unwrap();
    }

    #[test]
    fn older_days_are_found_in_either_file() {
        let file = kept::test_file("has-older");
        assert!(!has_older(&file, 120));
        write_days(&file, 107..=120);
        assert!(!has_older(&file, 120));
        // As when they could not be put away.
        write_days(&file, 106..=120);
        assert!(has_older(&file, 120));
        let held = hold(&file);
        assert!(has_older(&file, 120));
        drop(held);
        // Used once a month: the last 14 days of use stay.
        let mut log = Log::default();
        (0..14).for_each(|m| log.add(30 * m, &App { name: "a".into(), exe: "a.exe".into() }, 60_000));
        kept::save(&file, &log).unwrap();
        assert!(!has_older(&file, 420));
        log.add(420, &App { name: "a".into(), exe: "a.exe".into() }, 60_000);
        kept::save(&file, &log).unwrap();
        assert!(has_older(&file, 420));
        std::fs::remove_file(&file).unwrap();
        for beside in [older_file(&file), older_file(&file).with_extension("bad")] {
            std::fs::write(&beside, "{").unwrap();
            assert!(has_older(&file, 120));
            std::fs::remove_file(beside).unwrap();
        }
    }

    #[test]
    fn damaged_last_days_are_put_aside() {
        let file = kept::test_file("damaged-last");
        std::fs::write(&file, "{").unwrap();
        let c = Counter::start(file.clone());
        assert!(!locked(&c.state).unread);
        drop(c);
        assert!(!file.exists());
        std::fs::remove_file(file.with_extension("bad")).unwrap();
    }

    #[test]
    fn clearing_takes_the_older_days_too() {
        let file = kept::test_file("cleared");
        let older = older_file(&file);
        kept::save(&older, &state_of(1..=5).into_inner().unwrap().log).unwrap();
        // As a write leaves it that could not be finished.
        let unfinished = older.with_extension("json.tmp");
        std::fs::copy(&older, &unfinished).unwrap();
        let state = Arc::new(state_of(100..=120));
        let c = Counter { state, file: file.clone() };
        // And what was put aside as damaged.
        let aside = [older.with_extension("bad"), file.with_extension("bad")];
        aside.iter().for_each(|f| std::fs::write(f, "{").unwrap());
        let held = hold(&aside[0]);
        c.clear();
        assert!(!older.exists() && !unfinished.exists() && !aside[1].exists());
        drop(held);
        catch_up(&mut locked(&LEFTOVER), &c.state, &file, 0);
        assert!(!aside[0].exists());
        assert_eq!(c.log(120), (Log::default(), None));
        drop(c);
        std::fs::remove_file(file).unwrap();
    }

    /// As a new start finds it: nothing is known but what the files say.
    fn forget_leftover(file: &Path) {
        locked(&LEFTOVER).retain(|f| !beside(file).contains(f));
    }

    #[test]
    fn what_was_cleared_stays_so_after_a_restart() {
        let file = kept::test_file("restart");
        let older = older_file(&file);
        write_days(&older, 1..=5);
        let c = Counter { state: Arc::new(state_of(100..=120)), file: file.clone() };
        let held = hold(&older);
        c.clear();
        drop(c);
        forget_leftover(&file);
        let c = Counter::start(file.clone());
        drop(held);
        assert_eq!(read_days(&c.state, &older).unwrap(), Log::default());
        catch_up(&mut locked(&LEFTOVER), &c.state, &file, 0);
        assert!(!older.exists());
        // From now on, older days are none that were cleared.
        assert_eq!(kept::load::<Log>(&file), Log::default());
        drop(c);
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn no_older_days_are_written_that_the_next_start_would_delete() {
        let file = kept::test_file("mark");
        let older = older_file(&file);
        let state = state_of(100..=120);
        locked(&state).log.older_cleared = true;
        kept::save(&file, &locked(&state).log).unwrap();
        // Nothing is left to delete, but the file can't say so.
        let held = hold(&file);
        catch_up(&mut locked(&LEFTOVER), &state, &file, 0);
        assert!(sort_out(&state, &file, 120, || 731).is_err() && !older.exists());
        drop(held);
        catch_up(&mut locked(&LEFTOVER), &state, &file, 0);
        assert!(!kept::load::<Log>(&file).older_cleared);
        sort_out(&state, &file, 120, || 731).unwrap();
        [older, file].iter().for_each(|f| std::fs::remove_file(f).unwrap());
    }

    #[test]
    fn clearing_works_when_nothing_can_be_written() {
        let file = kept::test_file("full");
        write_days(&file, 100..=120);
        // A folder in the way of what is written first.
        let blocked = unfinished(&file);
        std::fs::create_dir(&blocked).unwrap();
        let c = Counter::start(file.clone());
        c.clear();
        assert!(!file.exists());
        drop(c);
        std::fs::remove_dir(blocked).unwrap();
    }

    #[test]
    fn a_look_from_before_clearing_counts_for_nothing() {
        let file = kept::test_file("look");
        let c = Counter { state: Arc::new(state_of(120..=120)), file: file.clone() };
        let (mut cleared, mut running) = (0, BTreeSet::from(["b".to_string()]));
        let look = |now| Look { now, today: 120, ms: 5_000, here: true, app: Some(App { name: "a".into(), exe: "a.exe".into() }) };
        c.clear();
        // Taken before it was saved, too.
        let saved_at = locked(&c.state).saved_at;
        count(&mut locked(&c.state), &file, &mut cleared, &mut running, look(saved_at - 1));
        assert_eq!(locked(&c.state).log, Log::default());
        count(&mut locked(&c.state), &file, &mut cleared, &mut running, look(saved_at + 1));
        assert_eq!(front(&locked(&c.state).log, 120), 5_000);
        assert!(locked(&c.state).log.behind.is_empty());
        drop(c);
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn sorting_that_failed_is_tried_again_later() {
        let mut next = Some(100);
        let failed = || Err(io::Error::other("locked"));
        sort_when_due(&mut next, 99, || panic!("too early"));
        sort_when_due(&mut next, 100, failed);
        sort_when_due(&mut next, 100 + SETTLED_MS - 1, || panic!("too early"));
        let mut again = false;
        sort_when_due(&mut next, 100 + SETTLED_MS, || {
            again = true;
            Ok(())
        });
        assert!(again);
        sort_when_due(&mut next, u64::MAX, || panic!("done for the day"));
    }

    #[test]
    fn a_longer_time_chosen_while_sorting_waits_counts() {
        let file = kept::test_file("longer");
        let older = older_file(&file);
        write_days(&older, 1..=5);
        let (state, chosen) = (state_of(100..=120), AtomicI64::new(14));
        std::thread::scope(|on| {
            let busy = locked(&LEFTOVER);
            let sorting = on.spawn(|| sort_out(&state, &file, 120, || chosen.load(Ordering::Relaxed)));
            std::thread::sleep(Duration::from_millis(50));
            chosen.store(731, Ordering::Relaxed);
            drop(busy);
            sorting.join().unwrap().unwrap();
        });
        assert_eq!(kept::load::<Log>(&older).numbers().len(), 12);
        std::fs::remove_file(older).unwrap();
    }

    #[test]
    fn switching_off_saves_what_a_sort_has_changed() {
        let file = kept::test_file("off");
        let state = Arc::new(state_of(100..=120));
        locked(&state).dirty = true;
        let c = Counter { state: state.clone(), file: file.clone() };
        std::thread::scope(|on| {
            let sorting = locked(&LEFTOVER);
            on.spawn(|| drop(c));
            std::thread::sleep(Duration::from_millis(50));
            let mut s = locked(&state);
            s.log.remove(&(100..=106).collect());
            s.dirty = true;
            drop(s);
            drop(sorting);
        });
        assert_eq!(kept::load::<Log>(&file).numbers(), (107..=120).collect());
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn what_could_not_be_deleted_is_tried_again_and_not_shown() {
        let file = kept::test_file("leftover");
        let older = older_file(&file);
        // Something in a folder of that name: it can't be deleted as a file.
        std::fs::create_dir(&older).unwrap();
        let state = Arc::new(state_of(100..=120));
        let c = Counter { state: state.clone(), file: file.clone() };
        c.clear();
        assert!(locked(&LEFTOVER).contains(&older));
        assert!(sort_out(&state, &file, 120, || 731).is_err());
        assert!(locked(&state).older_from.is_none());
        drop(c);
        // Switched on again before it could be deleted: still not shown.
        let next = state_of(100..=120);
        look_back(&next, &file, 120).unwrap();
        assert!(locked(&next).older_from.is_none());
        assert_eq!(read_days(&next, &older).unwrap(), Log::default());
        std::fs::remove_dir(&older).unwrap();
        catch_up(&mut locked(&LEFTOVER), &next, &file, 0);
        assert!(!locked(&LEFTOVER).contains(&older));
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn a_sort_that_still_runs_brings_nothing_back() {
        let file = kept::test_file("late");
        let older = older_file(&file);
        let state = Arc::new(state_of(100..=120));
        // Switched off before it came to it, on again, and cleared there.
        drop(Counter { state: state.clone(), file: file.clone() });
        let next = Counter { state: Arc::new(state_of(100..=120)), file: file.clone() };
        next.clear();
        sort_out(&state, &file, 120, || 731).unwrap();
        assert!(!older.exists());

        // What counts now is still put away.
        locked(&next.state).log = state_of(100..=120).into_inner().unwrap().log;
        sort_out(&next.state, &file, 120, || 731).unwrap();
        assert_eq!(kept::load::<Log>(&older).numbers(), (100..=106).collect());
        next.clear();
        assert!(!older.exists());
        drop(next);
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn clearing_waits_for_what_is_being_written() {
        let file = kept::test_file("waits");
        let older = older_file(&file);
        let c = Counter { state: Arc::new(state_of(100..=120)), file: file.clone() };
        std::thread::scope(|on| {
            // As in `sort_out`: held from the look at the state to the end.
            let writing = locked(&LEFTOVER);
            let clearing = on.spawn(|| c.clear());
            std::thread::sleep(Duration::from_millis(50));
            assert!(!clearing.is_finished());
            kept::save(&older, &state_of(1..=5).into_inner().unwrap().log).unwrap();
            drop(writing);
        });
        assert!(!older.exists());
        drop(c);
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn a_clock_that_was_moved_is_noticed() {
        let hours = |h: u64| h * 60 * 60_000;
        // Over midnight, after a weekend asleep, and in another time zone.
        assert!(fits(100, 101, hours(1)) && fits(100, 103, hours(65)) && fits(100, 99, hours(1)));
        for moved in [-365, -20, -2, 2, 5, 10, 14, 20, 365] {
            assert!(!fits(100, 100 + moved, hours(1)), "{moved}");
        }
    }

    #[test]
    fn days_put_away_by_a_wrong_date_come_back() {
        let file = kept::test_file("back");
        let state = state_of(100..=120);
        // Two weeks ahead, already when the PC started.
        sort_out(&state, &file, 134, || 731).unwrap();
        assert!(!locked(&state).log.numbers().contains(&115));
        sort_out(&state, &file, 120, || 731).unwrap();
        assert_eq!(locked(&state).log.numbers(), (107..=120).collect());
        assert_eq!(kept::load::<Log>(&older_file(&file)).numbers().first(), Some(&100));
        std::fs::remove_file(older_file(&file)).unwrap();
    }

    #[test]
    fn with_few_days_the_last_ones_go_by_their_age_too() {
        let file = kept::test_file("seldom");
        let mut log = Log::default();
        (0..5).for_each(|w| log.add(100 + 7 * w, &App { name: "a".into(), exe: "a.exe".into() }, 60_000));
        let state = Mutex::new(State { log, ..State::default() });
        sort_out(&state, &file, 128, || 14).unwrap();
        assert_eq!(locked(&state).log.numbers(), [121, 128].into());
        assert!(!older_file(&file).exists());
    }

    #[test]
    fn the_first_day_is_never_before_what_is_kept() {
        let state = state_of(118..=120);
        let kept = 120 - keep() + 1;
        locked(&state).older_from = Some(kept + 1);
        let c = Counter { state: Arc::new(state), file: kept::test_file("first") };
        assert_eq!(c.log(120).1, Some(kept + 1));
        locked(&c.state).older_from = Some(20);
        assert_eq!(c.log(120).1, Some(kept));
    }

    /// Live check (run with --ignored): the calls work here. Names nothing.
    #[test]
    #[ignore]
    fn live_screen_time_calls_work() {
        let app = Finder::default().in_front();
        println!("app found {}, idle {} s, playing {}", app.is_some_and(|a| !a.name.is_empty()), idle_ms() / 1000, playing());
    }
}
