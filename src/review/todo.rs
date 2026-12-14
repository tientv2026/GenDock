//! The to-do tab for the review film. Hooked into `todo/panel.rs`.

use super::*;
use crate::calendar::words::DAY_MIN;

#[test]
#[ignore = "for scripts/review.py"]
fn review_todo() {
    let now = remind::now();
    let ms = now_unix_ms() as u64;
    let todo = |text: &str, due: Option<i64>, done| Todo { text: text.into(), due, done, added_ms: ms };
    let mut t = TodoPanel::new();
    t.items = ordered(&[
        todo("Mua quà sinh nhật mẹ", Some(now - 90), false),
        todo("Đóng tiền nhà", Some(now + 3 * DAY_MIN), false),
        todo("Mua vé xe về quê", Some(now + 5 * 60), false),
        todo("Đăng video lên YouTube", None, false),
        todo("Gửi báo giá cho khách", None, true),
        todo("Tưới cây", None, true),
    ]);
    crate::ui::painter::shot::tab_as("review-todo", PanelId::Todo, |p, area, hits| t.draw(p, area, hits));
}
