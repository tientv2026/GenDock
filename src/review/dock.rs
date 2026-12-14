//! The dock for the review film: a set of apps pinned at its end, as one
//! button. Hooked into `taskbar/bar.rs`.

use super::*;
use crate::review::{APPS, set_icon};

/// As the README's dock (`picture_dock`).
const THICK: f32 = 48.0;
/// Where the set's button is along the dock; `scripts/review.py` says the same.
const SET_AT: f32 = 0.51;

/// As `picture`, with a set of four apps after the apps, and the pointer
/// on it when `over`.
fn with_set(name: &str, over: bool) {
    use crate::ui::painter::shot;
    let contents = Contents { no_start: false, search: true, tasks: 9, tray: 0, chevron: true, mic: true, lang: true, net: true, sound: false, net_speed: true, quick: false, battery: true, clock: true, desktop: true };
    let flat = layout_dock(THICK, 1200.0, false, contents, BUTTON_W);
    let w = flat.len.ceil();
    let h = THICK + 10.0;
    // The set is the last app; review.py's pointer goes to SET_AT of the dock.
    let set_at = flat.tasks[contents.tasks - 1].x + flat.tasks[contents.tasks - 1].w / 2.0;
    assert!((set_at / w - SET_AT).abs() < 0.01, "the set is at {:.3} of the dock", set_at / w);
    let lens = if over { Lens { at: set_at, strength: 1.0, on: true } } else { Lens::default() };
    let thick = THICK + lens.swell();
    let parts = layout_dock(thick, 1200.0, false, contents, BUTTON_W).moved(0.0, h - thick);
    shot::clear(name, w as u32, h as u32, |p| {
        let app = |p: &mut Painter, (glyph, c): (char, Rgba), (running, active), badge: Option<&str>| TaskCell {
            icon: Some(shot::app_icon(p, 40, glyph, c)),
            large: Some(shot::app_icon(p, 80, glyph, c)),
            badge: badge.map(Into::into),
            running,
            active,
            flashing: false,
        };
        let mut tasks: Vec<TaskCell> = APPS.iter().enumerate().map(|(i, a)| app(p, *a, (i < 4, i == 1), if i == 2 { Some("3") } else { None })).collect();
        tasks.push(app(p, ('\u{E8F4}', Rgba(0x22, 0x2A, 0x3A, 0xFF)), (false, false), None));
        let set = [APPS[1], APPS[2], APPS[5], APPS[3]];
        tasks.push(TaskCell { icon: Some(set_icon(p, 40, &set)), large: Some(set_icon(p, 80, &set)), badge: None, running: false, active: false, flashing: false });
        let theme = Theme::default();
        let scene = BarScene {
            clock: Some(super::super::clock::clock_text()),
            accent: theme.accent,
            hover: None,
            search: true,
            mic: Some(Mic { muted: false, in_use: false }),
            lang: Some(super::super::lang::LangLabel { lang: "VIE".into(), region: "VN".into() }),
            start_logo: StartLogo::Accent,
            start: true,
            battery: Some((84, false)),
            net: Some(Net::Wifi(Some(3))),
            net_rates: Some((250.0, 125.0)),
            sound: Some(Sound::of(0.5, false)),
            quick: false,
            tasks,
            tray: Vec::new(),
            chevron: Some(false),
            desktop: true,
            desktop_line: true,
        };
        let look = Look { theme: &theme, side: Side::Bottom, lens, hair: 0.5, icons: 1.0, radius: DOCK_RADIUS };
        paint(p, &parts, RectF { x: 0.0, y: h - thick, w, h: thick }, &scene, &look);
    });
}

#[test]
#[ignore = "for scripts/review.py"]
fn review_dock() {
    with_set("review-dock-set", false);
    with_set("review-dock-set-over", true);
}
