//! The calendar for the review film: lunar dates, Tết, a yearly lunar day
//! typed in, and a reminder typed in. Hooked into `calendar/panel.rs`.

use super::*;
use crate::ui::painter::shot;

/// Each step of typing `text` into the box, then what it gives: `<name>-NNN`.
fn typing(c: &mut CalendarPanel, name: &str, text: &str) -> usize {
    let chars: Vec<char> = text.chars().collect();
    for i in 0..=chars.len() {
        c.field = Field::typed(&chars[..i].iter().collect::<String>());
        shot::tab_as(&format!("{name}-{i:03}"), PanelId::Calendar, |p, area, hits| c.draw(p, area, hits));
    }
    chars.len()
}

#[test]
#[ignore = "for scripts/review.py"]
fn review_calendar() {
    lunar::set(true, true, &[]);
    let mut c = CalendarPanel::bare();
    let today = Day::today().number() * DAY_MIN;
    for (what, day, hour) in [("Tưới cây", 0, 19), ("Gọi điện cho mẹ", 0, 21), ("Khám răng", 3, 10), ("Nộp báo cáo", 8, 9)] {
        c.reminders.add(what, today + day * DAY_MIN + hour * 60);
    }
    shot::tab_as("review-calendar", PanelId::Calendar, |p, area, hits| c.draw(p, area, hits));

    // Mùng 1 Tết Đinh Mùi.
    c.go_to(Day::from_number(lunar::gregorian(2027, 2, 6)));
    shot::tab_as("review-calendar-tet", PanelId::Calendar, |p, area, hits| c.draw(p, area, hits));

    // A yearly lunar day: typed, then kept (as the config would keep it).
    c.go_to(Day::today());
    let n = typing(&mut c, "review-calendar-gio", "Giỗ ông nội 16/11 âm");
    lunar::set(true, true, &["16/11 Giỗ ông nội".into()]);
    c.field = Field::default();
    let year = lunar::of(Day::today().number()).year;
    let gio = [year, year + 1].into_iter().filter_map(|y| lunar::in_year(y, 11, 16)).find(|d| *d >= Day::today().number());
    if let Some(d) = gio {
        c.go_to(Day::from_number(d));
    }
    shot::tab_as(&format!("review-calendar-gio-{:03}", n + 1), PanelId::Calendar, |p, area, hits| c.draw(p, area, hits));

    // A reminder for today, in the box's own words.
    c.go_to(Day::today());
    let hour = (remind::now().rem_euclid(DAY_MIN) / 60 + 2).min(23);
    let n = typing(&mut c, "review-calendar-call", &format!("Gọi lại cho khách {hour}:30"));
    c.set_reminder(remind::now());
    shot::tab_as(&format!("review-calendar-call-{:03}", n + 1), PanelId::Calendar, |p, area, hits| c.draw(p, area, hits));
    lunar::set(true, true, &[]);
}
