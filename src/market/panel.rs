//! The Prices tab: gold, exchange rates and fuel side by side, each with its
//! change since yesterday. It asks only while open (`prices::fetch`).

use windows::Foundation::Numerics::Vector2;

use super::prices::{self, Prices, Quote, Seen, change, line, vn_number};
use crate::calendar::dates::Day;
use crate::config::{Rgba, Theme, data_dir};
use crate::events::AppEvent;
use crate::i18n::{tr, trf};
use crate::kept;
use crate::layout::RectF;
use crate::panels::{Ctx, Panel, PanelId};
use crate::taskbar::clock::time_of;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};

const GAP: f32 = 8.0;
const PAD: f32 = 13.0;
const RADIUS: f32 = 16.0;
const TILE_ALPHA: u8 = 0x12;
/// Asked again on opening the tab after this long; after a failure, sooner.
const FRESH_MS: u64 = 30 * 60_000;
const RETRY_MS: u64 = 60_000;
const UP: Rgba = Rgba(0x4A, 0xDE, 0x80, 0xFF);
const DOWN: Rgba = Rgba(0xFF, 0x6B, 0x6B, 0xFF);
const GOLD: Rgba = Rgba(0xFF, 0xC4, 0x6B, 0xFF);
const MONEY: Rgba = Rgba(0x4A, 0xDE, 0x80, 0xFF);
const FUEL: Rgba = Rgba(0x60, 0xA5, 0xFA, 0xFF);
const GLYPH_REFRESH: char = '\u{E72C}';

#[derive(Clone, Debug, PartialEq)]
pub enum MarketAction {
    Refresh,
}

#[derive(Default)]
pub struct MarketPanel {
    prices: Option<Prices>,
    seen: Vec<Seen>,
    /// When the prices were asked for (ms since boot) and answered (minutes of the day).
    asked: Option<u64>,
    answered: Option<u16>,
    waiting: bool,
}

fn now_ms() -> u64 {
    unsafe { windows::Win32::System::SystemInformation::GetTickCount64() }
}

fn faint(c: Rgba, a: u8) -> Rgba {
    Rgba(c.0, c.1, c.2, a)
}

fn style(size: f32, weight: u16, color: Rgba) -> TextStyle {
    TextStyle { size, weight, color, ..TextStyle::default() }
}

/// Whether to ask again on opening the tab.
fn stale(asked: Option<u64>, failed: bool, now: u64) -> bool {
    let keep = if failed { RETRY_MS } else { FRESH_MS };
    asked.is_none_or(|t| now.saturating_sub(t) >= keep)
}

/// "▲ 0,80" or "▼ 15": the arrow, and the colour it is drawn in.
pub fn moved(by: f64, decimals: usize) -> Option<(String, Rgba)> {
    let shown = vn_number(by.abs(), decimals);
    if shown.chars().all(|c| matches!(c, '0' | ',' | '.')) {
        return None;
    }
    Some(if by > 0.0 { (format!("▲ {shown}"), UP) } else { (format!("▼ {shown}"), DOWN) })
}

/// The line through `values`, scaled into `r`.
fn spark(values: &[f64], r: RectF) -> Vec<Vector2> {
    let (lo, hi) = values.iter().fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
    let span = (hi - lo).max(f64::EPSILON);
    let step = r.w / (values.len().max(2) - 1) as f32;
    values.iter().enumerate().map(|(i, v)| Vector2 { x: r.x + i as f32 * step, y: r.y + r.h - ((v - lo) / span) as f32 * r.h }).collect()
}

/// One of the three tiles.
struct Card<'a> {
    title: &'a str,
    unit: &'a str,
    colour: Rgba,
    quotes: &'a [Quote],
    decimals: usize,
    pick: fn(&Seen) -> Option<f64>,
    /// A shorter line under the title of the main price.
    what: &'a str,
}

impl MarketPanel {
    pub fn new() -> Self {
        MarketPanel { seen: kept::load(&data_dir().join("market.json")), ..Self::default() }
    }

    fn ask(&mut self, ctx: &Ctx) {
        let failed = self.prices.as_ref().is_some_and(|p| p.gold.is_empty() || p.rates.is_empty() || p.fuel.is_empty());
        if self.waiting || !stale(self.asked, failed, now_ms()) {
            return;
        }
        self.asked = Some(now_ms());
        self.waiting = true;
        let d = Day::today();
        prices::fetch(&format!("{:04}-{:02}-{:02}", d.year, d.month, d.day), ctx.tx.clone());
    }

    fn take(&mut self, p: &Prices) {
        self.waiting = false;
        self.seen = prices::remember(std::mem::take(&mut self.seen), Day::today().number(), p);
        if let Err(e) = kept::save(&data_dir().join("market.json"), &self.seen) {
            crate::log::debug(&format!("keeping the prices failed: {e}"));
        }
        let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
        self.answered = Some(t.wHour * 60 + t.wMinute);
        self.prices = Some(p.clone());
    }

    fn draw_card(&self, p: &mut Painter, r: RectF, c: &Card, theme: &Theme) {
        p.round_rect(r, RADIUS, faint(theme.text, TILE_ALPHA));
        let r = r.inset(PAD);
        let dot = RectF { x: r.x, y: r.y + 4.0, w: 9.0, h: 9.0 };
        p.round_rect(dot, 4.5, c.colour);
        let head = style(12.5, 700, theme.text);
        let title_w = p.text_width(c.title, &head).ceil() + 2.0;
        p.text(c.title, RectF { x: r.x + 15.0, h: 18.0, w: (r.w - 15.0).min(title_w), ..r }, &TextStyle { ellipsis: true, ..head });
        // The unit only where it fits beside the title, never over it.
        let unit = style(10.5, 500, theme.subtext);
        let room = r.w - 15.0 - title_w - 8.0;
        if p.text_width(c.unit, &unit) <= room {
            p.text(c.unit, RectF { h: 18.0, ..r }, &TextStyle { align: Align::Right, ..unit });
        }
        let Some(main) = c.quotes.first() else {
            let note = if self.waiting { tr("Looking…") } else { tr("No answer this time") };
            p.text(note, RectF { y: r.y + 30.0, h: 18.0, ..r }, &style(12.0, 400, theme.subtext));
            return;
        };
        let big = style(24.0, 700, theme.text);
        let value = vn_number(main.sell, c.decimals);
        let vw = p.text_width(&value, &big).ceil() + 2.0;
        p.text(&value, RectF { y: r.y + 21.0, h: 32.0, w: vw, ..r }, &big);
        p.text(c.what, RectF { x: r.x + vw + 6.0, y: r.y + 33.0, h: 16.0, w: r.w - vw - 6.0 }, &TextStyle { ellipsis: true, ..style(11.0, 500, theme.subtext) });
        if let Some((words, colour)) = change(&self.seen, c.pick).and_then(|by| moved(by, c.decimals)) {
            p.text(&trf("{} since yesterday", &[&words]), RectF { y: r.y + 53.0, h: 16.0, ..r }, &style(11.5, 600, colour));
        }
        let values = line(&self.seen, c.pick);
        // The rows sit at the bottom of the card; the line takes what is left.
        const ROW: f32 = 19.0;
        let rows = c.quotes.len().min(3) as f32;
        let rows_y = r.y + r.h - rows * ROW + 2.0;
        let graph = RectF { y: r.y + 74.0, h: (rows_y - 8.0 - (r.y + 74.0)).clamp(0.0, 26.0), ..r };
        if values.len() >= 2 && graph.h >= 10.0 {
            let pts = spark(&values, graph);
            p.stroke(&pts, 2.0, c.colour);
            if let Some(last) = pts.last() {
                p.circle(last.x, last.y, 3.0, c.colour);
            }
        }
        let cell = |p: &mut Painter, text: &str, x: f32, w: f32, y: f32, align: Align, weight: u16| {
            p.text(text, RectF { x, y, w, h: 17.0 }, &TextStyle { align, ..style(11.5, weight, theme.text) });
        };
        let col = 64.0f32.min(r.w / 3.2);
        // Without buying prices (fuel), the name gets that column too.
        let cols = if c.quotes.iter().any(|q| q.buy.is_some()) { 2.0 } else { 1.0 };
        for (i, q) in c.quotes.iter().take(3).enumerate() {
            let y = rows_y + i as f32 * ROW;
            cell(p, &q.name, r.x, r.w - cols * col, y, Align::Left, 500);
            if let Some(buy) = q.buy {
                cell(p, &vn_number(buy, c.decimals), r.x + r.w - 2.0 * col, col, y, Align::Right, 400);
            }
            cell(p, &vn_number(q.sell, c.decimals), r.x + r.w - col, col, y, Align::Right, 600);
        }
    }
}

impl Panel for MarketPanel {
    fn id(&self) -> PanelId {
        PanelId::Market
    }

    fn on_open(&mut self, ctx: &mut Ctx) {
        self.ask(ctx);
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {}

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let foot = 18.0;
        let cards = RectF { h: area.h - foot - 4.0, ..area };
        let w = (cards.w - 2.0 * GAP) / 3.0;
        let empty = Prices::default();
        let pr = self.prices.as_ref().unwrap_or(&empty);
        let all = [
            Card { title: tr("Gold"), unit: "tr/lượng", colour: GOLD, quotes: &pr.gold, decimals: 2, pick: |s| s.gold, what: "SJC" },
            Card { title: tr("Exchange rates"), unit: "Vietcombank", colour: MONEY, quotes: &pr.rates, decimals: 0, pick: |s| s.usd, what: "USD" },
            Card { title: tr("Fuel"), unit: "đ/lít", colour: FUEL, quotes: &pr.fuel, decimals: 0, pick: |s| s.fuel, what: "RON 95-III" },
        ];
        for (i, c) in all.iter().enumerate() {
            self.draw_card(p, RectF { x: cards.x + i as f32 * (w + GAP), w, ..cards }, c, &theme);
        }
        let line = RectF { y: area.y + area.h - foot, h: foot, ..area };
        let when = self.answered.map(|m| trf("Updated {}", &[&time_of(m)])).unwrap_or_default();
        let text = if when.is_empty() { "SJC · Vietcombank · Petrolimex".to_string() } else { format!("{when}  ·  SJC · Vietcombank · Petrolimex") };
        p.text(&text, RectF { x: line.x + 4.0, w: line.w - 30.0, ..line }, &style(10.5, 400, theme.subtext));
        let again = RectF { x: line.x + line.w - 22.0, w: 22.0, ..line };
        p.icon(GLYPH_REFRESH, again, 10.0, theme.subtext);
        hits.push(HitRegion { rect: again, action: Action::Market(MarketAction::Refresh), drag: false });
    }

    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool {
        let Action::Market(MarketAction::Refresh) = a else { return false };
        self.asked = None;
        self.ask(ctx);
        true
    }

    fn on_event(&mut self, e: &AppEvent, _ctx: &mut Ctx) -> bool {
        match e {
            AppEvent::Market(p) => {
                self.take(p);
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::prices::Quote;

    #[test]
    fn changes_say_up_or_down_and_nothing_for_no_change() {
        assert_eq!(moved(0.8, 2), Some(("▲ 0,80".to_string(), UP)));
        assert_eq!(moved(-15.0, 0), Some(("▼ 15".to_string(), DOWN)));
        assert_eq!(moved(0.001, 2), None);
    }

    #[test]
    fn prices_are_asked_again_after_half_an_hour_or_a_minute_after_a_failure() {
        assert!(stale(None, false, 0));
        assert!(!stale(Some(1_000), false, 1_000 + FRESH_MS - 1));
        assert!(stale(Some(1_000), false, 1_000 + FRESH_MS));
        assert!(stale(Some(1_000), true, 1_000 + RETRY_MS));
    }

    #[test]
    fn the_line_fills_its_box() {
        let pts = spark(&[1.0, 3.0, 2.0], RectF { x: 10.0, y: 0.0, w: 100.0, h: 20.0 });
        assert_eq!((pts[0].x, pts[0].y), (10.0, 20.0));
        assert_eq!((pts[1].x, pts[1].y), (60.0, 0.0));
        assert_eq!((pts[2].x, pts[2].y), (110.0, 10.0));
    }

    #[test]
    #[ignore = "a picture for the README"]
    fn picture_market() {
        let q = |name: &str, buy: Option<f64>, sell: f64| Quote { name: name.into(), buy, sell };
        let mut m = MarketPanel::default();
        let today = Day::today().number();
        for (i, (g, u, f)) in [(148.2, 26530.0, 21060.0), (149.0, 26545.0, 21060.0), (148.6, 26520.0, 21060.0), (150.1, 26510.0, 21060.0), (150.9, 26500.0, 21060.0), (151.7, 26495.0, 21060.0)].iter().enumerate() {
            m.seen.push(Seen { day: today - 6 + i as i64, gold: Some(*g), usd: Some(*u), fuel: Some(*f) });
        }
        let p = Prices {
            gold: vec![q("SJC", Some(150.5), 152.5), q("Nhẫn 9999", Some(148.2), 150.7)],
            rates: vec![q("USD", Some(26120.0), 26480.0), q("EUR", Some(27310.0), 28760.0)],
            fuel: vec![q("RON 95-III", None, 20850.0), q("E5 RON 92", None, 20110.0), q("Dầu DO 0,05S", None, 18930.0)],
        };
        m.seen = prices::remember(std::mem::take(&mut m.seen), today, &p);
        m.prices = Some(p);
        m.answered = Some(17 * 60 + 30);
        crate::ui::painter::shot::tab(PanelId::Market, |p, area, hits| m.draw(p, area, hits));
    }
}
