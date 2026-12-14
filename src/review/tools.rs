//! The tools tab for the review film. Hooked into `tools/panel.rs`.

use super::*;

#[test]
#[ignore = "for scripts/review.py"]
fn review_tools() {
    // Ctrl+Print Screen would run into the Vietnamese title.
    let mut t = ToolsPanel { key: "Ctrl+Shift+S".into(), engine: Some(Engine::Office), ..ToolsPanel::new() };
    t.work = Work::Ready { kind: Kind::Document, files: vec!["D:\\Du lịch\\Kế hoạch Đà Lạt.docx".into()] };
    use crate::ui::painter::shot;
    shot::tab_as("review-tools", PanelId::Tools, |p, area, hits| {
        t.shots = (1..3).map(|i| (PathBuf::from(format!("{i}.png")), shot::landscape(p, 320, 180, i), (1920, 1080))).collect();
        t.draw(p, area, hits);
    });
}
