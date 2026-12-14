//! The search tab for the review film. Hooked into `search/panel.rs`.

use super::*;

#[test]
#[ignore = "for scripts/review.py"]
fn review_search() {
    let mut s = SearchPanel::new();
    let names = ["Kế hoạch Tết.docx", "Chi tiêu tháng 12.xlsx", "Ảnh Đà Lạt", "Nhạc chiều.mp3", "Ghi chú.txt", "Hóa đơn điện.pdf", "Báo cáo quý 4.docx", "Thuyết trình.pptx"];
    for n in names.iter().rev() {
        s.recent.add(&Found { name: n.to_string(), detail: String::new(), target: Target::File(format!("D:\\{n}")) });
    }
    s.refresh();
    crate::ui::painter::shot::tab_as("review-search", PanelId::Search, |p, area, hits| s.draw(p, area, hits));
}
