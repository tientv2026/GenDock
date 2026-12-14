//! The notifications tab for the review film. Hooked into
//! `notifications/panel.rs`.

use super::*;

#[test]
#[ignore = "for scripts/review.py"]
fn review_notifications() {
    let (tx, _rx) = crate::events::EventSender::new(Default::default());
    let mut panel = NotifPanel::new(&tx);
    panel.access = Access::Allowed;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as i64;
    let item = |id: u32, app: &str, title: &str, body: &str| NotifItem { id, aumid: String::new(), app: app.into(), title: title.into(), body: body.into(), at_ms: now - id as i64 * 240_000 };
    panel.store.items = vec![
        item(1, "Zalo", "Chị Hoa", "Shop ơi, áo trắng còn size M không em?"),
        item(2, "Messenger", "Minh Anh", "7 giờ tối nay đi cà phê nhé!"),
        item(3, "Mail", "Vé xe Tết đã đặt", "Hai ghế, xe giường nằm, khởi hành 20:00."),
        item(4, "Lịch", "Khám răng", "Thứ Năm lúc 10:00"),
    ];
    crate::ui::painter::shot::tab_as("review-notifications", PanelId::Notifications, |p, area, hits| panel.draw(p, area, hits));
}
