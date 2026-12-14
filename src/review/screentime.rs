//! The screen time tab for the review film. Hooked into `screentime/panel.rs`.

use super::*;
use crate::screentime::App;
use crate::ui::painter::shot;

#[test]
#[ignore = "for scripts/review.py"]
fn review_screentime() {
    let mut t = TimePanel::bare();
    let today = Day::today().number();
    let apps = [
        ("Google Chrome", '\u{E774}', Rgba(0x2B, 0x7C, 0xD3, 0xFF), 124),
        ("Zalo", '\u{E8BD}', Rgba(0x06, 0x68, 0xFF, 0xFF), 70),
        ("Visual Studio Code", '\u{E943}', Rgba(0x3A, 0x8F, 0xB7, 0xFF), 52),
        ("Facebook", '\u{E8F2}', Rgba(0x18, 0x77, 0xF2, 0xFF), 35),
        ("Nhạc", '\u{E8D6}', Rgba(0x1D, 0xA8, 0x5A, 0xFF), 18),
        ("Ảnh", '\u{EB9F}', Rgba(0xE0, 0x9A, 0x38, 0xFF), 7),
    ];
    for (back, part) in [(6, 60), (5, 85), (4, 40), (3, 110), (2, 75), (1, 125), (0, 100)] {
        for (name, _, _, minutes) in apps {
            t.log.add(today - back, &App { name: name.into(), exe: String::new() }, minutes * 600 * part);
        }
    }
    for (name, minutes) in [("Zalo", 185), ("Nhạc", 142)] {
        t.log.add_behind(today, name, minutes * 60_000);
    }
    shot::tab_as("review-screentime", PanelId::ScreenTime, |p, area, hits| {
        for (name, glyph, c, _) in apps {
            let icon = shot::app_icon(p, 40, glyph, c);
            t.icons.insert(name.into(), Some(icon));
        }
        t.draw(p, area, hits);
    });
}
