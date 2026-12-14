//! Sets of apps (GenDock's own): one dock button that opens several apps at
//! once, such as "Bán hàng" with Facebook, TikTok Studio, Zalo and a sheet.
//!
//! A set is kept in `[taskbar] sets` and sits among the pins as
//! `gendock-set:<name>`. Its button has no windows of its own. A click opens
//! it like a folder: a glass list of its apps, the running ones in bold, where
//! one click brings an app forward or opens it, and a last line opens them
//! all, one after another. Nothing here moves or arranges the apps' windows
//! (see CLAUDE.md, "Decisions already made").

use std::sync::Mutex;
use std::time::Duration;

use serde::Deserialize;

/// How a set is named among the pins.
pub const PREFIX: &str = "gendock-set:";
/// The most apps one set opens; its icon shows the first four.
pub const MOST: usize = 12;
/// Between one app and the next, so that they don't all ask for the disk at once.
const PAUSE: Duration = Duration::from_millis(350);

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AppSet {
    pub name: String,
    /// Pin entries: paths, or `shell:AppsFolder\<id>`.
    pub apps: Vec<String>,
}

static SETS: Mutex<Vec<AppSet>> = Mutex::new(Vec::new());

/// From the config.
pub fn set_all(sets: &[AppSet]) {
    *SETS.lock().unwrap_or_else(|e| e.into_inner()) = sets.to_vec();
}

/// The set a pin entry names, if it names one.
pub fn name_of(entry: &str) -> Option<&str> {
    entry.strip_prefix(PREFIX).filter(|n| !n.is_empty())
}

pub fn entry(name: &str) -> String {
    format!("{PREFIX}{name}")
}

pub fn find(name: &str) -> Option<AppSet> {
    SETS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|s| s.name == name).cloned()
}

/// The set of a pin entry, when it is one.
pub fn of_entry(entry: &str) -> Option<AppSet> {
    name_of(entry).and_then(find)
}

/// Opens every app of the set, in the background. False when there is no
/// such set, or it is empty.
pub fn open(name: &str) -> bool {
    let Some(set) = find(name).filter(|s| !s.apps.is_empty()) else { return false };
    crate::net::spawn("open set", move || {
        for (i, app) in set.apps.iter().take(MOST).enumerate() {
            if i > 0 {
                std::thread::sleep(PAUSE);
            }
            // A set inside a set would open itself for ever.
            if name_of(app).is_none() {
                super::pins::launch(app);
            }
        }
    });
    true
}

/// One app in a set's list: its pin entry, and the dock's button for it
/// (group key) when the dock has one, with whether it runs.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub entry: String,
    pub key: Option<String>,
    pub running: bool,
}

/// The set's list, given the dock's buttons as (key, entry, running).
pub fn lines(set: &AppSet, on_dock: &[(String, String, bool)]) -> Vec<Line> {
    set.apps
        .iter()
        .take(MOST)
        .filter(|a| name_of(a).is_none())
        .map(|a| {
            let same = || on_dock.iter().filter(|(_, e, _)| e.eq_ignore_ascii_case(a));
            // A running button beats a pin of the same app.
            let best = same().find(|(_, _, r)| *r).or_else(|| same().next());
            Line { entry: a.clone(), key: best.map(|(k, _, _)| k.clone()), running: best.is_some_and(|(_, _, r)| *r) }
        })
        .collect()
}

/// What the button's tip says: the set's name and its apps.
pub fn tip(set: &AppSet, name_of_app: impl Fn(&str) -> String) -> String {
    let names: Vec<String> = set.apps.iter().take(MOST).map(|a| name_of_app(a)).collect();
    if names.is_empty() { set.name.clone() } else { format!("{}: {}", set.name, names.join(", ")) }
}

/// A short name for an app entry when the shell has none: its file's.
pub fn plain_name(entry: &str) -> String {
    let last = entry.rsplit(['\\', '/', '!']).next().unwrap_or(entry);
    let stem = last.rsplit_once('.').map_or(last, |(s, ext)| if ext.len() <= 4 { s } else { last });
    stem.to_string()
}

/// The first name `make(n)` gives, for n = 1, 2, …, that no set has yet.
pub fn new_name(sets: &[AppSet], make: impl Fn(usize) -> String) -> String {
    (1..).map(make).find(|n| !sets.iter().any(|s| s.name.eq_ignore_ascii_case(n))).unwrap_or_default()
}

/// The apps to save as a set: each once, not sets themselves, not GenDock.
pub fn apps_to_save(running: &[String], own_exe: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for e in running {
        let ours = !own_exe.is_empty() && e.eq_ignore_ascii_case(own_exe);
        if !e.is_empty() && !ours && name_of(e).is_none() && !out.iter().any(|o| o.eq_ignore_ascii_case(e)) {
            out.push(e.clone());
        }
    }
    out.truncate(MOST);
    out
}

/// `[taskbar] sets` as one line of TOML.
pub fn to_toml(sets: &[AppSet]) -> String {
    use crate::settings::edit::{toml_array, toml_string};
    let one = |s: &AppSet| format!("{{ name = {}, apps = {} }}", toml_string(&s.name), toml_array(&s.apps));
    format!("[{}]", sets.iter().map(one).collect::<Vec<_>>().join(", "))
}

/// The set's icon, `px` square, as premultiplied BGRA: its first apps'
/// icons, two by two, on a faint tile. `icons` are (width, height, pixels).
pub fn compose(px: u32, icons: &[(u32, u32, Vec<u8>)]) -> Vec<u8> {
    let mut out = vec![0u8; (px * px * 4) as usize];
    let side = px as f32;
    // The tile: white at 16%, its corners rounded.
    let r = side * 0.22;
    let tile = 0x29u8;
    for y in 0..px {
        for x in 0..px {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let dx = (r - fx).max(fx - (side - r)).max(0.0);
            let dy = (r - fy).max(fy - (side - r)).max(0.0);
            let cover = (r + 0.5 - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0);
            let a = (f32::from(tile) * cover).round() as u8;
            let i = ((y * px + x) * 4) as usize;
            out[i..i + 4].copy_from_slice(&[a, a, a, a]);
        }
    }
    let pad = (side * 0.12).round() as u32;
    let gap = (side * 0.06).round().max(1.0) as u32;
    let cell = (px.saturating_sub(2 * pad + gap)) / 2;
    if cell == 0 {
        return out;
    }
    for (k, (w, h, pixels)) in icons.iter().take(4).enumerate() {
        let (ox, oy) = (pad + (k as u32 % 2) * (cell + gap), pad + (k as u32 / 2) * (cell + gap));
        for y in 0..cell {
            for x in 0..cell {
                // Nearest pixel of the icon, scaled to the cell.
                let (sx, sy) = (x * w / cell, y * h / cell);
                let s = ((sy * w + sx) * 4) as usize;
                let Some(src) = pixels.get(s..s + 4) else { continue };
                let d = (((oy + y) * px + ox + x) * 4) as usize;
                let inv = 255 - u32::from(src[3]);
                for c in 0..4 {
                    out[d + c] = (u32::from(src[c]) + (u32::from(out[d + c]) * inv + 127) / 255).min(255) as u8;
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {

    #[test]
    fn a_sets_list_knows_which_apps_run() {
        let set = AppSet { name: "Work".into(), apps: vec![r"C:\Zalo.exe".into(), r"shell:AppsFolder\FB!App".into(), "gendock-set:Other".into(), r"D:\Sheet.xlsx".into()] };
        let dock = vec![
            ("pin".to_string(), r"c:\zalo.exe".to_string(), false),
            ("zalo".to_string(), r"c:\zalo.exe".to_string(), true),
            ("fb-pin".to_string(), r"shell:AppsFolder\FB!App".to_string(), false),
        ];
        let l = lines(&set, &dock);
        assert_eq!(l.len(), 3, "a set inside a set is left out");
        assert_eq!((l[0].key.as_deref(), l[0].running), (Some("zalo"), true));
        assert_eq!((l[1].key.as_deref(), l[1].running), (Some("fb-pin"), false));
        assert_eq!((l[2].key.as_deref(), l[2].running), (None, false));
    }

    use super::*;

    fn set(name: &str, apps: &[&str]) -> AppSet {
        AppSet { name: name.into(), apps: apps.iter().map(|s| s.to_string()).collect() }
    }

    #[test]
    fn a_set_is_named_among_the_pins_by_its_prefix() {
        assert_eq!(name_of(&entry("Bán hàng")), Some("Bán hàng"));
        assert_eq!(name_of("C:\\Apps\\x.exe"), None);
        assert_eq!(name_of(PREFIX), None);
    }

    #[test]
    fn saving_keeps_each_app_once_and_never_sets_or_gendock() {
        let running = ["C:\\A\\zalo.exe", "c:\\a\\ZALO.exe", "gendock-set:Old", "C:\\G\\gendock.exe", "", "shell:AppsFolder\\Facebook!App"].map(String::from);
        assert_eq!(apps_to_save(&running, "C:\\G\\gendock.exe"), ["C:\\A\\zalo.exe", "shell:AppsFolder\\Facebook!App"]);
    }

    #[test]
    fn a_new_set_takes_the_first_free_name() {
        let sets = [set("Set 1", &[]), set("set 3", &[])];
        assert_eq!(new_name(&sets, |n| format!("Set {n}")), "Set 2");
        assert_eq!(new_name(&[], |n| format!("Bộ {n}")), "Bộ 1");
    }

    #[test]
    fn the_tip_names_the_set_and_its_apps() {
        let s = set("Bán hàng", &["C:\\Office\\EXCEL.EXE", "shell:AppsFolder\\Zalo.Desktop!App"]);
        assert_eq!(tip(&s, plain_name), "Bán hàng: EXCEL, App");
        assert_eq!(plain_name("C:\\Users\\me\\Sổ đơn.xlsx"), "Sổ đơn");
        assert_eq!(tip(&set("Empty", &[]), plain_name), "Empty");
    }

    #[test]
    fn sets_are_written_so_the_config_reads_them_back() {
        let sets = vec![set("Bán \"hàng\"", &["C:\\A\\x.exe", "https://studio.tiktok.com"]), set("Học", &[])];
        let text = crate::settings::edit::set_value("", "taskbar", "sets", &to_toml(&sets));
        let cfg = crate::config::parse(&text).expect("parses");
        assert_eq!(cfg.taskbar.sets, sets);
        assert_eq!(to_toml(&[]), "[]");
    }

    #[test]
    fn the_icon_puts_four_apps_two_by_two_on_a_tile() {
        let red = (2, 2, [0u8, 0, 255, 255].repeat(4));
        let px = 32;
        let out = compose(px, &[red.clone(), red.clone(), red.clone(), red]);
        let at = |x: u32, y: u32| out[((y * px + x) * 4) as usize..][..4].to_vec();
        assert_eq!(at(0, 0)[3], 0, "the corner is round");
        assert_eq!(at(16, 2), [0x29, 0x29, 0x29, 0x29], "the tile between the icons");
        assert_eq!(at(8, 8), [0, 0, 255, 255], "an icon covers its cell");
        assert_eq!(at(24, 24), [0, 0, 255, 255]);
        // Fewer apps leave their cells empty.
        let one = compose(px, &[(1, 1, vec![255, 255, 255, 255])]);
        assert_eq!(one[((24 * px + 24) * 4) as usize + 3], 0x29);
    }
}
