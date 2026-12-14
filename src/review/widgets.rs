//! The widgets tab for the review film: Hà Nội's weather. Hooked into
//! `widgets/panel.rs`.

use super::*;

#[test]
#[ignore = "for scripts/review.py"]
fn review_widgets() {
    let day = |n: u8, sky, high, low| DayAhead { day: crate::calendar::dates::Day { year: 2026, month: 12, day: n }, sky, high, low };
    let days = vec![day(14, Sky::Partly, 22.0, 16.0), day(15, Sky::Clear, 24.0, 15.0), day(16, Sky::Cloudy, 21.0, 16.0), day(17, Sky::Rain, 19.0, 15.0), day(18, Sky::Partly, 20.0, 14.0)];
    let report = Report { place: "Hà Nội".into(), country: "VN".into(), now: 20.0, feels: 19.0, sky: Sky::Partly, words: "Partly cloudy", is_day: true, days };
    let drive = |letter, free: &str, value| Drive { letter, free: free.into(), value };
    let mut w = WidgetsPanel { report: Some(report), place: "Hà Nội".into(), ..WidgetsPanel::new() };
    w.drives = vec![drive('C', "182 GB", 0.62), drive('D', "640 GB", 0.34)];
    crate::ui::painter::shot::tab_as("review-widgets", PanelId::Widgets, |p, area, hits| w.draw(p, area, hits));
}
