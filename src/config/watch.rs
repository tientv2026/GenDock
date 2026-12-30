//! Watches the data folder and reports config.toml edits.
//!
//! A background thread blocks on a change notification (no polling), waits
//! 200 ms for editors that write in several steps, then sends
//! `ConfigChanged`. Other files in the folder change all the time (notes while
//! they are written, the clipboard's history) and don't bother the UI thread.

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use windows::Win32::Foundation::WAIT_OBJECT_0;
use windows::Win32::Storage::FileSystem::{
    FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FindCloseChangeNotification,
    FindFirstChangeNotificationW, FindNextChangeNotification,
};
use windows::Win32::System::Threading::{INFINITE, WaitForSingleObject};
use windows::core::HSTRING;

use crate::events::{AppEvent, EventSender};
use crate::log;

const DEBOUNCE: Duration = Duration::from_millis(200);

/// When config.toml was last written, and how long it is.
struct Seen {
    file: PathBuf,
    last: Option<(SystemTime, u64)>,
}

impl Seen {
    fn new(file: PathBuf) -> Seen {
        let mut seen = Seen { file, last: None };
        seen.changed();
        seen
    }

    /// Whether it has been written, made or removed since it was last asked.
    fn changed(&mut self) -> bool {
        let now = std::fs::metadata(&self.file).ok().and_then(|m| Some((m.modified().ok()?, m.len())));
        std::mem::replace(&mut self.last, now) != now
    }
}

pub fn spawn(dir: PathBuf, tx: EventSender) {
    let spawned = std::thread::Builder::new().name("config-watch".into()).spawn(move || unsafe {
        let handle = match FindFirstChangeNotificationW(
            &HSTRING::from(dir.as_os_str()),
            false,
            FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_FILE_NAME,
        ) {
            Ok(h) => h,
            Err(e) => {
                log::debug(&format!("config watch unavailable: {e}"));
                return;
            }
        };
        let mut config = Seen::new(dir.join("config.toml"));
        while WaitForSingleObject(handle, INFINITE) == WAIT_OBJECT_0 {
            std::thread::sleep(DEBOUNCE);
            if config.changed() {
                tx.send(AppEvent::ConfigChanged);
            }
            if FindNextChangeNotification(handle).is_err() {
                break;
            }
        }
        let _ = FindCloseChangeNotification(handle);
    });
    if let Err(e) = spawned {
        log::debug(&format!("config watch thread failed: {e}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_config_itself_counts_as_changed() {
        let dir = std::env::temp_dir().join(format!("gendock-watch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("config.toml");
        let mut seen = Seen::new(file.clone());
        std::fs::write(dir.join("notes.json"), "[]").unwrap();
        assert!(!seen.changed(), "another file");
        std::fs::write(&file, "a = 1").unwrap();
        assert!(seen.changed() && !seen.changed());
        std::fs::write(&file, "a = 12").unwrap();
        assert!(seen.changed());
        std::fs::remove_file(&file).unwrap();
        assert!(seen.changed() && !seen.changed());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
