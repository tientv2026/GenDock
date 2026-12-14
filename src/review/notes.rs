//! The notes tab for the review film. Hooked into `notes/panel.rs`.

use super::*;

#[test]
#[ignore = "for scripts/review.py"]
fn review_notes() {
    let ago = |text: &str, m: i64| Note { text: text.into(), at_ms: now_unix_ms() - m * 60_000 };
    let mut n = NotesPanel::new();
    n.notes = vec![
        ago("Đi Đà Lạt cuối tuần\n\nVé xe: ghế 14 và 15, xe giường nằm\nMang theo: áo ấm, sạc dự phòng, ô\n\nHỏi chị Mai số homestay", 2),
        ago("Đi chợ", 90),
        ago("Sách muốn đọc", 60 * 26),
        ago("Wi-Fi quán cà phê chậm buổi sáng", 60 * 50),
    ];
    n.open_note(0);
    crate::ui::painter::shot::tab_as("review-notes", PanelId::Notes, |p, area, hits| n.draw(p, area, hits));
}
