//! The shelf for the review film: a photo dragged in, then several files.
//! Hooked into `shelf/panel.rs`.

use super::*;
use crate::ui::painter::shot;

fn filled(p: &mut Painter, count: usize) -> ShelfPanel {
    let mut s = ShelfPanel::new();
    let names = ["Ảnh Đà Lạt.jpg", "Báo cáo 2026.docx", "Chi tiêu.xlsx", "Bài hát.mp3", "Hoàng hôn.png", "Lịch trình.pdf", "Dự án", "Một tệp có tên rất dài.txt"];
    s.items = names.iter().map(|n| Item { path: format!("D:/{n}"), out: false }).collect();
    let looks = [
        (1, '\u{E8A5}', Rgba(0x2B, 0x7C, 0xD3, 0xFF)),
        (2, '\u{E80A}', Rgba(0x21, 0x8C, 0x5A, 0xFF)),
        (3, '\u{E8D6}', Rgba(0xE0, 0x5A, 0x8A, 0xFF)),
        (5, '\u{EA90}', Rgba(0xD2, 0x3B, 0x3B, 0xFF)),
        (6, '\u{E8B7}', Rgba(0xE8, 0xA8, 0x38, 0xFF)),
        (7, '\u{E8A5}', Rgba(0x6C, 0x74, 0x80, 0xFF)),
    ];
    for (i, glyph, c) in looks {
        let icon = shot::app_icon(p, 88, glyph, c);
        s.pictures.insert(s.items[i].path.clone(), icon);
    }
    for (i, kind) in [(0, 1), (4, 3)] {
        let photo = shot::landscape(p, 112, 76, kind);
        s.pictures.insert(s.items[i].path.clone(), photo);
    }
    s.items.truncate(count);
    s
}

#[test]
#[ignore = "for scripts/review.py"]
fn review_shelf() {
    let mut over = ShelfPanel { dragged: Some(true), at: (150.0, 130.0), ..ShelfPanel::default() };
    shot::tab_as("review-shelf-over", PanelId::Shelf, |p, area, hits| over.draw(p, area, hits));
    shot::tab_as("review-shelf-one", PanelId::Shelf, |p, area, hits| filled(p, 1).draw(p, area, hits));
    shot::tab_as("review-shelf", PanelId::Shelf, |p, area, hits| filled(p, 8).draw(p, area, hits));
}
