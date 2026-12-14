//! The music tab for the review film. Hooked into `music/panel.rs`.

use super::*;
use crate::ui::painter::shot;

#[test]
#[ignore = "for scripts/review.py"]
fn review_music() {
    let (tx, _rx) = EventSender::new(Default::default());
    let mut m = MusicPanel::new(tx);
    m.snap = Some(MediaSnapshot {
        app_id: String::new(),
        title: "Chiều trên đồi".into(),
        artist: "Nhóm Đèn Lồng Giấy".into(),
        album: "Đường chậm".into(),
        playing: true,
        position_ms: 83_000,
        duration_ms: 214_000,
        updated_at_ms: now_ms(),
        rate: 1.0,
        art: None,
    });
    m.art_accent = Some(Rgba(0xFF, 0xA8, 0x8C, 0xFF));
    m.volume = Some((0.62, false));
    m.lyrics_on = true;
    let line = |at_ms, text: &str| LyricLine { at_ms, text: text.into() };
    m.lyrics.push_back((("Chiều trên đồi".into(), "Nhóm Đèn Lồng Giấy".into()), vec![line(80_000, "Và đèn phố lên dưới kia"), line(88_000, "Từng ngọn, từng ngọn một")]));
    shot::tab_as("review-music", PanelId::Music, |p, area, hits| {
        m.art = Some(shot::landscape(p, 320, 320, 0));
        m.draw(p, area, hits);
    });
}
