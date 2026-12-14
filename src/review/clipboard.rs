//! The clipboard tab for the review film. Hooked into `clipboard/panel.rs`.

use super::*;

#[test]
#[ignore = "for scripts/review.py"]
fn review_clipboard() {
    use crate::ui::painter::shot;
    let now = now_unix_ms();
    let item = |id: u64, kind, text: &str, ago: i64, pinned| ClipItem { id, kind, text: Some(text.into()), files: Vec::new(), image_file: None, pinned, at_ms: now - ago * 60_000, private: false, app: None };
    let mut c = ClipPanel::new();
    c.store = ClipStore::new(50);
    c.store.items = vec![
        item(1, ClipKind::Text, "Mã giảm giá: GENDOCK2027", 1, false),
        item(2, ClipKind::Link, "https://github.com/tientv2026/GenDock", 3, true),
        ClipItem { text: None, image_file: Some("x".into()), ..item(3, ClipKind::Image, "", 9, false) },
        ClipItem { text: None, files: vec!["D:\\Du lịch\\Lịch trình.pdf".into()], ..item(4, ClipKind::Files, "", 50, false) },
        item(5, ClipKind::Text, "Số 12 Nguyễn Huệ, Quận 1, TP.HCM", 200, false),
    ];
    shot::tab_as("review-clipboard", PanelId::Clipboard, |p, area, hits| {
        c.thumbs.insert(3, shot::landscape(p, 320, 200, 1));
        c.draw(p, area, hits);
    });
}
