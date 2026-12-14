//! GenDock's own: pictures for the review film (`scripts/review.py`) and for
//! the README's pictures of GenDock's features. Like the `picture_...` tests
//! they draw with the app's own code and made-up content, but the content is
//! Vietnamese, as the film is. `NP_LANG=vi` draws the words in Vietnamese too.
//!
//! Each tab's tests live in a file here, hooked into that tab's module by one
//! line, so they can fill its private state; upstream doesn't have these files.
//! All are `#[ignore]`d: they set global state (the lunar days) and only write
//! pictures. Their pictures are named `review-...`.

use windows::Win32::Graphics::Direct2D::Common::{D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT};
use windows::Win32::Graphics::Direct2D::{D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1, ID2D1Bitmap1};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Foundation::Numerics::Matrix3x2;

use crate::config::{IslandCfg, Rgba};
use crate::layout::{RectF, SizeClass, island_size_dip, shoulder_dip};
use crate::popups::PopupKind;
use crate::ui::painter::{Painter, shot};

/// The made-up apps of the film: (glyph, colour). Folders, browser, Zalo-like
/// chat, music, photos, notes, a game.
pub const APPS: [(char, Rgba); 7] = [
    ('\u{E8B7}', Rgba(0xEA, 0xB3, 0x08, 0xFF)),
    ('\u{E774}', Rgba(0x3B, 0x82, 0xF6, 0xFF)),
    ('\u{E8BD}', Rgba(0x06, 0x68, 0xFF, 0xFF)),
    ('\u{E8D6}', Rgba(0xF9, 0x73, 0x55, 0xFF)),
    ('\u{E91B}', Rgba(0xA8, 0x55, 0xF7, 0xFF)),
    ('\u{E70B}', Rgba(0x64, 0x74, 0x8B, 0xFF)),
    ('\u{E7FC}', Rgba(0x22, 0xC5, 0x5E, 0xFF)),
];

/// A set's icon as the dock shows it (`taskbar::sets::compose`): its first
/// four apps two by two on a faint tile, `px` square.
pub fn set_icon(p: &mut Painter, px: u32, apps: &[(char, Rgba)]) -> ID2D1Bitmap1 {
    let side = px as f32;
    let pad = (side * 0.12).round();
    let gap = (side * 0.06).round().max(1.0);
    let cell = ((side - 2.0 * pad - gap) / 2.0).floor();
    let icons: Vec<ID2D1Bitmap1> = apps.iter().take(4).map(|(g, c)| shot::app_icon(p, cell as u32, *g, *c)).collect();
    unsafe {
        let how = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
            ..Default::default()
        };
        let tile = p.ctx.CreateBitmap(D2D_SIZE_U { width: px, height: px }, None, 0, &how).unwrap();
        let (before, mut at) = (p.ctx.GetTarget().unwrap(), Matrix3x2::default());
        p.ctx.GetTransform(&mut at);
        p.ctx.SetTarget(&tile);
        p.ctx.SetTransform(&Matrix3x2 { m11: 1.0, m22: 1.0, ..Default::default() });
        p.ctx.Clear(None);
        let all = RectF { x: 0.0, y: 0.0, w: side, h: side };
        p.round_rect(all, side * 0.22, Rgba(0xFF, 0xFF, 0xFF, 0x29));
        for (k, icon) in icons.iter().enumerate() {
            let (x, y) = (pad + (k % 2) as f32 * (cell + gap), pad + (k / 2) as f32 * (cell + gap));
            p.scaled_image(icon, RectF { x, y, w: cell, h: cell });
        }
        p.ctx.SetTarget(&before);
        p.ctx.SetTransform(&at);
        tile
    }
}

/// A popup as the island shows it, without the island: `review-popup-<name>`.
fn popup(name: &str, k: &PopupKind) {
    let cfg = IslandCfg::default();
    let size = k.size();
    let (w, h) = island_size_dip(&cfg, size);
    let w = w - 2.0 * shoulder_dip(&cfg, size);
    shot::clear(&format!("review-popup-{name}"), w as u32, h as u32, |p| crate::popups::draw(p, RectF { x: 0.0, y: 0.0, w, h }, k));
}

/// What a chat app's notification becomes on the island (`notifications::chat`).
fn chat(app: &str, who: &str, said: &str) -> PopupKind {
    let (heading, line) = crate::notifications::chat::popup_lines(app, "", who, said, true);
    PopupKind::Notification { app: heading, title: line, aumid: String::new() }
}

#[test]
#[ignore = "for scripts/review.py"]
fn review_popups() {
    popup("zalo", &chat("Zalo", "Chị Hoa", "Shop ơi, áo trắng còn size M không em?"));
    popup("messenger", &chat("Messenger", "Minh Anh", "7 giờ tối nay đi cà phê nhé!"));
    popup("family", &chat("Zalo", "Mẹ", "Chủ nhật cả nhà về ăn giỗ ông nội nha con"));
    popup("timer", &PopupKind::Timer { minutes: 5 });
    popup("reminder", &PopupKind::Reminder { what: "Gọi lại cho khách".into(), when: "16:30".into() });
    popup("volume", &PopupKind::Volume { level: 0.62, muted: false });
}

#[test]
#[ignore = "for scripts/review.py"]
fn review_sizes_are_what_the_film_expects() {
    // review.py draws a popup's glass at its picture's size (the body, without
    // shoulders) with shoulders of 12 on each side.
    let cfg = IslandCfg::default();
    let (w, h) = island_size_dip(&cfg, SizeClass::Popup);
    assert_eq!((w - 2.0 * shoulder_dip(&cfg, SizeClass::Popup), h), (380.0, 60.0));
    assert_eq!(shoulder_dip(&cfg, SizeClass::Popup), 12.0);
}
