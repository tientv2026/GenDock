//! The Calendar tab: the picked day and its reminders at the left, its month
//! at the right.

use crate::i18n::{tr, trf};
use windows::Win32::Graphics::DirectWrite::{DWRITE_TEXT_METRICS, IDWriteTextLayout};
use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::UI::WindowsAndMessaging::MB_ICONINFORMATION;

use super::dates::{Day, Month, distance, week_start};
use super::feeds;
use super::lunar::{self, Holiday};
use super::ics::Event;
use super::remind::{self, Reminder, Reminders, when_text};
use super::words::{self, DAY_MIN, Why};
use crate::config::{Rgba, data_dir};
use crate::kept;
use crate::events::{AppEvent, EventSender};
use crate::layout::RectF;
use crate::panels::{Ctx, Panel, PanelId, StripIndicator};
use crate::popups::PopupKind;
use crate::taskbar::clock::{clock_text, time_of};
use crate::ui::field::Field;
use crate::ui::glide::Request;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};

/// The day's column, and the space between it and the month (DIP).
const DAY_W: f32 = 196.0;
const GAP: f32 = 18.0;
const HEAD_H: f32 = 26.0;
const NAMES_H: f32 = 18.0;
const BUTTON: f32 = 26.0;
/// The mark on the closed island for one that was missed.
const MISSED: Rgba = Rgba(0xFF, 0xC4, 0x4D, 0xFF);
/// The round mark on today and on the picked day.
const MARK: f32 = 24.0;
const WHEEL_NOTCH: i32 = 120;
/// The months the wheel glides through, counted from year 0.
const FIRST_MONTH: i32 = 1990 * 12;
const LAST_MONTH: i32 = 2060 * 12 + 11;

fn month_number(m: Month) -> i32 {
    m.year * 12 + i32::from(m.month) - 1
}

fn month_from(n: i32) -> Month {
    Month { year: n.div_euclid(12), month: n.rem_euclid(12) as u8 + 1 }
}
/// How often the time is looked at.
const TICK_MS: u32 = 1000;

/// The day itself, a reminder's row and the box to write one in.
const DAY_H: f32 = 64.0;
const ROW_H: f32 = 25.0;
const WRITE_H: f32 = 30.0;
/// Kept free at the end of a reminder for its remove button, and of an event.
const REMOVE_W: f32 = 24.0;
const EVENT_SPARE: f32 = 2.0;
/// Four lines of a long one, and the line saying there are more.
const WORDS_MOST: f32 = 64.0;
const MORE_H: f32 = 15.0;

const GLYPH_BELL: char = '\u{EA8F}';
const GLYPH_DONE: char = '\u{E73E}';
const GLYPH_REMOVE: char = '\u{E711}';
const GLYPH_ADD: char = '\u{E710}';
const GLYPH_BACK: char = '\u{E76B}';
const GLYPH_ON: char = '\u{E76C}';

#[derive(Clone, Debug, PartialEq)]
pub enum CalAction {
    /// Months forward (or back).
    Move(i32),
    Pick(Day),
    Today,
    /// Into the box for a new reminder.
    Write,
    /// The one at this time, with these words.
    Remove(i64, String),
    /// A yearly lunar day of the user's, by its name.
    Forget(String),
}

pub struct CalendarPanel {
    month: Month,
    picked: Day,
    week_starts: u8,
    /// Wheel movement not yet worth a month.
    wheel: i32,
    /// Where the months are scrolled to while they glide (a month number with
    /// a fraction), the height of one month as drawn, and what a click asks
    /// of the glide.
    month_pos: Option<f32>,
    grid_h: f32,
    request: Option<Request>,
    reminders: Reminders,
    field: Field,
    /// Rows of the day's reminders scrolled past, and whether the wheel is
    /// over them.
    first: usize,
    over_day: bool,
    /// The day's column as drawn last.
    day_area: RectF,
    popups: Vec<PopupKind>,
    /// Lunar days already put among the reminders, so that one the user
    /// removed doesn't come back; None until read.
    told: Option<Vec<String>>,
}

impl CalendarPanel {
    /// Without reminders.
    fn bare() -> Self {
        let today = Day::today();
        CalendarPanel {
            month: Month::of(today),
            picked: today,
            week_starts: 0,
            wheel: 0,
            month_pos: None,
            grid_h: 0.0,
            request: None,
            reminders: Reminders::default(),
            field: Field::default(),
            first: 0,
            over_day: false,
            day_area: RectF::default(),
            popups: Vec::new(),
            told: None,
        }
    }

    /// They are waited for from the start, whether the tab is opened or not.
    pub fn new(tx: &EventSender) -> Self {
        feeds::start(tx.clone());
        let mut c = CalendarPanel { reminders: Reminders::load(data_dir().join("reminders.json"), Some(tx.clone())), ..Self::bare() };
        c.told = Some(kept::load(&data_dir().join("lunar-told.json")));
        c.remind_lunar(remind::now());
        c
    }

    /// Puts the coming days of the lunar calendar among the reminders, to be
    /// said at 8:00 the day before (or now, when that is over), each once.
    fn remind_lunar(&mut self, now: i64) {
        let Some(told) = self.told.as_mut() else { return };
        let today = now.div_euclid(DAY_MIN);
        let mut changed = false;
        for (day, what) in lunar::coming_now(today + 1, LUNAR_AHEAD, lunar::moon_notes()) {
            let key = format!("{day} {what}");
            if told.contains(&key) {
                continue;
            }
            let at = ((day - 1) * DAY_MIN + LUNAR_NOTE_AT).max(now + 1);
            if self.reminders.add(&format!("{}: {what}", tr("Tomorrow")), at) {
                told.push(key);
                changed = true;
            }
        }
        // Only what is still to come needs remembering.
        let before = told.len();
        told.retain(|k| k.split_once(' ').and_then(|(d, _)| d.parse::<i64>().ok()).is_some_and(|d| d >= today));
        if (changed || told.len() != before)
            && let Err(e) = kept::save(&data_dir().join("lunar-told.json"), told)
        {
            crate::log::debug(&format!("keeping the lunar notes failed: {e}"));
        }
    }

    /// Typed "Giỗ ông nội 16/11 âm": kept in the config as a yearly lunar day.
    fn add_lunar_day(&mut self, day: &lunar::MyDay) {
        let mut days: Vec<String> = lunar::mine().iter().map(lunar::my_day_text).collect();
        days.push(lunar::my_day_text(day));
        self.save_lunar_days(&days);
        self.field.text.clear();
        // Its next day is shown.
        let today = Day::today().number();
        let year = lunar::of(today).year;
        if let Some(next) = [year, year + 1].into_iter().filter_map(|y| lunar::in_year(y, day.month, day.day)).find(|d| *d >= today) {
            self.go_to(Day::from_number(next));
        }
    }

    fn forget_lunar_day(&mut self, name: &str) {
        let days: Vec<String> = lunar::mine().iter().filter(|d| d.name != name).map(lunar::my_day_text).collect();
        self.save_lunar_days(&days);
    }

    /// Written to config.toml, which is read again by itself; set at once too
    /// so that the tab shows it now.
    fn save_lunar_days(&mut self, days: &[String]) {
        match crate::settings::edit::save_key("calendar", "lunar_days", &crate::settings::edit::toml_array(days)) {
            Ok(cfg) => lunar::set(cfg.calendar.lunar, cfg.calendar.moon_notes, &cfg.calendar.lunar_days),
            Err(e) => crate::log::debug(&format!("keeping the lunar days failed: {e}")),
        }
        self.remind_lunar(remind::now());
    }

    /// Enter: the reminder is set, and its day shown. Otherwise the words
    /// stay, with what is missing below them.
    fn set_reminder(&mut self, now: i64) {
        if lunar::shown()
            && let Some(day) = lunar::read_typed(&self.field.text)
        {
            self.add_lunar_day(&day);
            return;
        }
        let Ok((what, at)) = words::read(&self.field.text, self.picked, now) else { return };
        if self.reminders.add(&what, at) {
            self.field.text.clear();
            let day = Day::from_number(at.div_euclid(DAY_MIN));
            self.go_to(day);
            let mine = self.reminders.on(day).iter().position(|r| r.at == at && r.what == what).unwrap_or(0);
            self.first = mine;
        }
    }

    fn say_due(&mut self, now: i64) -> bool {
        let due = self.reminders.take_due(now);
        if due.is_empty() {
            return false;
        }
        self.popups.extend(due.iter().map(|r| PopupKind::Reminder { what: r.what.clone(), when: when_text(r.at, now) }));
        unsafe {
            let _ = MessageBeep(MB_ICONINFORMATION);
        }
        true
    }

    fn go_to(&mut self, d: Day) {
        self.picked = d;
        self.month = Month::of(d);
        self.month_pos = None;
        self.request = Some(Request::Stop);
        // Those still to come are what matters (events come first).
        let events = feeds::on(d).len();
        self.first = if events > 0 { 0 } else { self.reminders.on(d).iter().position(|r| !r.said).unwrap_or(0) };
    }

    fn draw_day(&self, p: &mut Painter, r: RectF, today: Day) {
        let theme = p.theme.clone();
        let d = self.picked;
        let line = |size: f32, weight: u16, color: Rgba| TextStyle { size, weight, color, ..TextStyle::default() };
        let number = line(50.0, 600, theme.text);
        let nw = p.text_width(&d.day.to_string(), &number).ceil() + 2.0;
        p.text(&d.day.to_string(), RectF { y: r.y - 4.0, w: nw, ..r }, &number);
        let side = RectF { x: r.x + nw + 10.0, w: r.w - nw - 10.0, ..r };
        p.text(&d.text("dddd"), RectF { h: 20.0, ..side }, &line(14.5, 600, theme.accent));
        p.text(&format!("{}  ·  {}", distance(d, today), trf("W{}", &[&d.week()])), RectF { y: r.y + 19.0, h: 17.0, ..side }, &line(12.0, 400, theme.subtext));
        if lunar::shown() {
            let l = lunar::of(d.number());
            // The year's name, as people say it ("Đinh Mùi"); a day's can chi read like one.
            let text = format!("{} · {}", trf("Lunar {}", &[&lunar::short(l)]), lunar::year_name(l.year));
            p.text(&text, RectF { y: r.y + 35.0, h: 19.0, ..side }, &TextStyle { ellipsis: true, ..line(12.5, 600, LUNAR) });
        } else {
            p.text(&clock_text().0, RectF { y: r.y + 35.0, h: 19.0, ..side }, &line(13.5, 600, theme.text));
        }
    }

    fn draw_reminders(&mut self, p: &mut Painter, r: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let of_day = self.reminders.on(self.picked);
        let events = feeds::on(self.picked);
        let days = lunar::holidays_on(self.picked.number());
        if of_day.is_empty() && events.is_empty() && days.is_empty() {
            let st = TextStyle { size: 12.0, color: theme.subtext, ..TextStyle::default() };
            let next = self.reminders.next().next().map(|n| (when_text(n.at, remind::now()), n.what.clone()));
            p.text(tr("Nothing on this day"), RectF { h: 20.0, ..r }, &st);
            if let Some((when, what)) = next {
                p.text(&trf("Next: {}", &[&when]), RectF { y: r.y + 28.0, h: 17.0, ..r }, &TextStyle { weight: 600, ..st });
                p.text(&what, RectF { y: r.y + 45.0, h: 18.0, ..r }, &TextStyle { color: theme.text, ..st });
            }
            return;
        }
        let mut items: Vec<Item> = days.into_iter().map(Item::Day).chain(events.into_iter().map(|(c, e)| Item::Event(c, e))).chain(of_day.iter().map(|one| Item::Mine(one))).collect();
        items.sort_by_key(Item::order);
        let rows: Vec<Row> = items.iter().map(|i| i.row(p, r.w, self.picked)).collect();
        let heights: Vec<f32> = rows.iter().map(|w| w.h).collect();
        let (first, shown) = fitting(&heights, self.first, r.h, MORE_H);
        self.first = first;
        let mut y = r.y;
        for ((item, row), h) in items.iter().zip(&rows).zip(&heights).skip(first).take(shown) {
            let at = RectF { y, h: *h, ..r };
            match item {
                Item::Mine(one) => {
                    row.draw(p, at, one);
                    let x = RectF { x: r.x + r.w - 22.0, w: 22.0, h: ROW_H, ..at };
                    p.icon(GLYPH_REMOVE, x, 9.0, theme.subtext);
                    hits.push(HitRegion { rect: x, action: Action::Cal(CalAction::Remove(one.at, one.what.clone())), drag: false });
                }
                Item::Event(colour, e) => draw_event(p, at, *colour, e, self.picked, row),
                Item::Day(h) => {
                    let e = holiday_event(h);
                    let colour = if h.mine { MY_DAY } else { LUNAR };
                    if h.mine {
                        let x = RectF { x: r.x + r.w - 22.0, w: 22.0, h: ROW_H, ..at };
                        p.icon(GLYPH_REMOVE, x, 9.0, theme.subtext);
                        hits.push(HitRegion { rect: x, action: Action::Cal(CalAction::Forget(h.name.clone())), drag: false });
                        draw_event(p, RectF { w: r.w - 24.0, ..at }, colour, &e, self.picked, row);
                    } else {
                        draw_event(p, at, colour, &e, self.picked, row);
                    }
                }
            }
            y += h;
        }
        let hidden = items.len() - shown;
        if hidden > 0 {
            let st = TextStyle { size: 11.0, color: theme.subtext, ..TextStyle::default() };
            p.text(&trf("{} more, scroll here", &[&hidden]), RectF { x: r.x + 20.0, y, w: r.w - 20.0, h: MORE_H }, &st);
        }
    }

    /// The box for a new one, and above it what is understood so far.
    fn draw_write(&self, p: &mut Painter, r: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        p.round_rect(r, r.h / 2.0, Rgba(theme.text.0, theme.text.1, theme.text.2, if self.field.active() { 0x2A } else { 0x17 }));
        p.icon(GLYPH_ADD, RectF { x: r.x + 10.0, w: 14.0, ..r }, 10.0, theme.accent);
        self.field.draw(p, RectF { x: r.x + 31.0, w: r.w - 43.0, ..r }, tr("Add a reminder, e.g. Meeting 15:30"), 12.5);
        hits.push(HitRegion { rect: r, action: Action::Cal(CalAction::Write), drag: false });
    }

    fn understood(&self, now: i64) -> Option<(String, bool)> {
        if !self.field.active() || self.field.text.trim().is_empty() {
            return None;
        }
        if lunar::shown()
            && let Some(day) = lunar::read_typed(&self.field.text)
        {
            return Some((format!("{}  ·  Enter", trf("Every year on {} of the lunar calendar", &[&format!("{}/{}", day.day, day.month)])), true));
        }
        Some(match words::read(&self.field.text, self.picked, now) {
            Ok((_, at)) => (format!("{}  ·  Enter", when_text(at, now)), true),
            Err(Why::NoTime) => (tr("Add a time, like 6pm or tomorrow").into(), false),
            Err(Why::Past) => (tr("That time is over").into(), false),
        })
    }

    fn draw_head(&self, p: &mut Painter, r: RectF, today: Day, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let title = TextStyle { size: 14.0, weight: 600, color: theme.text, ..TextStyle::default() };
        let on = RectF { x: r.x + r.w - BUTTON, w: BUTTON, ..r };
        let back = RectF { x: on.x - BUTTON, ..on };
        let st = TextStyle { size: 11.5, weight: 600, color: theme.text, align: Align::Center, ..TextStyle::default() };
        let away = self.month != Month::of(today) || self.picked != today;
        // As wide as its word needs, at least as before.
        let today_w = (p.text_width(tr("Today"), &st).ceil() + 20.0).max(54.0);
        // The month's name gets all but the buttons: "Tháng Mười Hai 2026" is long.
        let used = 2.0 * BUTTON + if away { today_w + 12.0 } else { 8.0 };
        p.text(&self.month.first().text("MMMM yyyy"), RectF { x: r.x + 12.0, w: r.w - 12.0 - used, ..r }, &TextStyle { ellipsis: true, ..title });
        for (cell, glyph, by) in [(back, GLYPH_BACK, -1), (on, GLYPH_ON, 1)] {
            p.icon(glyph, cell, 11.0, theme.text);
            hits.push(HitRegion { rect: cell, action: Action::Cal(CalAction::Move(by)), drag: false });
        }
        if away {
            let w = today_w;
            let b = RectF { x: back.x - 4.0 - w, y: r.y + 2.0, w, h: r.h - 4.0 };
            p.round_rect(b, b.h / 2.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x1F));
            p.text(tr("Today"), b, &st);
            hits.push(HitRegion { rect: b, action: Action::Cal(CalAction::Today), drag: false });
        }
    }

    fn draw_month(&self, p: &mut Painter, r: RectF, today: Day, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let cw = r.w / 7.0;
        let name = TextStyle { size: 10.5, weight: 600, color: theme.subtext, align: Align::Center, ..TextStyle::default() };
        for (i, d) in self.month.grid(self.week_starts)[..7].iter().enumerate() {
            p.text(&d.text("ddd"), RectF { x: r.x + i as f32 * cw, y: r.y, w: cw, h: NAMES_H }, &name);
        }
        // The months lie one under the other; the wheel glides along them and
        // the one that is nearest is the one the title names.
        let grid = RectF { y: r.y + NAMES_H, h: r.h - NAMES_H, ..r };
        let at = self.month_pos.unwrap_or(month_number(self.month) as f32);
        if (FIRST_MONTH..=LAST_MONTH).contains(&(at.round() as i32)) {
            let months = (LAST_MONTH - FIRST_MONTH + 1) as f32;
            crate::ui::scroll::report_paged(grid, (at - FIRST_MONTH as f32) * grid.h, months * grid.h, grid.h);
        }
        let first_hit = hits.len();
        p.push_clip(grid);
        let base = at.floor() as i32;
        for n in base..=base + 1 {
            let dy = (n as f32 - at) * grid.h;
            if dy.abs() < grid.h {
                self.draw_grid(p, grid, month_from(n), dy, today, hits);
            }
        }
        p.pop_clip();
        // Days scrolled out of view must not take clicks.
        let tail: Vec<HitRegion> = hits.split_off(first_hit);
        let (top, bottom) = (grid.y, grid.y + grid.h);
        hits.extend(tail.into_iter().filter_map(|h| {
            let (y0, y1) = (h.rect.y.max(top), (h.rect.y + h.rect.h).min(bottom));
            (y1 - y0 > 1.0).then_some(HitRegion { rect: RectF { y: y0, h: y1 - y0, ..h.rect }, ..h })
        }));
    }

    /// The six weeks of `month`, `dy` lower than `grid`'s top.
    fn draw_grid(&self, p: &mut Painter, grid: RectF, month: Month, dy: f32, today: Day, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let days = month.grid(self.week_starts);
        let (cw, ch) = (grid.w / 7.0, grid.h / 6.0);
        for (i, d) in days.iter().enumerate() {
            let cell = RectF { x: grid.x + (i % 7) as f32 * cw, y: grid.y + dy + (i / 7) as f32 * ch, w: cw, h: ch };
            let mark = RectF { x: cell.x + (cw - MARK) / 2.0, y: cell.y + (ch - MARK) / 2.0, w: MARK, h: MARK };
            p.light_as(mark, MARK / 2.0);
            let ours = Month::of(*d) == month;
            let color = if *d == today {
                p.round_rect(mark, MARK / 2.0, theme.accent);
                on_accent(theme.accent)
            } else {
                if *d == self.picked {
                    p.round_rect(mark, MARK / 2.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x2E));
                }
                let dim = Rgba(theme.subtext.0, theme.subtext.1, theme.subtext.2, theme.subtext.3 / 2);
                if ours { theme.text } else { dim }
            };
            let weight = if *d == today || *d == self.picked { 700 } else { 400 };
            let mine = self.reminders.on(*d).iter().any(|r| !r.said).then_some(theme.accent);
            let days = lunar::holidays_on(d.number());
            let noted = days.iter().map(|h| if h.mine { MY_DAY } else { LUNAR }).next();
            let dots: Vec<Rgba> = mine.into_iter().chain(noted).chain(feeds::colours_on(*d)).take(MOST_DOTS).collect();
            let dots: Vec<Rgba> = if *d == today { dots.iter().map(|_| on_accent(theme.accent)).collect() } else { dots };
            let number = TextStyle { size: 12.0, weight, color, align: Align::Center, ..TextStyle::default() };
            if !lunar::shown() {
                for (k, c) in dots.iter().enumerate() {
                    let x = cell.x + cw / 2.0 + (k as f32 - (dots.len() as f32 - 1.0) / 2.0) * DOT_GAP;
                    p.circle(x, mark.y + MARK - 3.5, 1.8, *c);
                }
                p.text(&d.day.to_string(), cell, &number);
            } else {
                // The lunar day under the number, the dots beside it.
                let mid = cell.y + ch / 2.0;
                p.text(&d.day.to_string(), RectF { y: mid - 11.5, h: 15.0, ..cell }, &TextStyle { size: 11.5, ..number });
                let l = lunar::of(d.number());
                let soft = if lunar::is_moon_day(l) && *d != today { LUNAR } else { Rgba(color.0, color.1, color.2, color.3 / 5 * 3) };
                let lw = if lunar::is_moon_day(l) { 700 } else { 500 };
                p.text(&lunar::cell(l), RectF { y: mid + 2.0, h: 10.0, ..cell }, &TextStyle { size: 7.5, weight: lw, color: soft, align: Align::Center, ..TextStyle::default() });
                for (k, c) in dots.iter().enumerate() {
                    p.circle(cell.x + cw / 2.0 + 10.5 + k as f32 * DOT_GAP, mid - 7.5, 1.8, *c);
                }
            }
            hits.push(HitRegion { rect: cell, action: Action::Cal(CalAction::Pick(*d)), drag: false });
        }
    }
}

/// The most dots under a day: a reminder's, a holiday's, then one per calendar.
const MOST_DOTS: usize = 3;
/// Lunar dates, mùng 1, rằm and Vietnam's holidays; the user's own lunar days.
const LUNAR: Rgba = Rgba(0xFF, 0xC4, 0x6B, 0xFF);
const MY_DAY: Rgba = Rgba(0xB7, 0x8C, 0xFF, 0xFF);
/// Lunar days are said at 8:00 the day before.
const LUNAR_NOTE_AT: i64 = 8 * 60;
/// Far enough that the next one is always among the reminders, which wake the
/// tab again when it is said.
const LUNAR_AHEAD: i64 = 40;
const DOT_GAP: f32 = 4.5;

/// One line of the day's list.
enum Item<'a> {
    /// A holiday, or one of the user's yearly lunar days.
    Day(Holiday),
    /// An event of a followed calendar, in its colour.
    Event(Rgba, Event),
    Mine(&'a Reminder),
}

impl Item<'_> {
    /// All-day events first, then everything by time.
    fn order(&self) -> (bool, i64) {
        match self {
            Item::Day(_) => (false, i64::MIN),
            Item::Event(_, e) => (!e.all_day, e.start),
            Item::Mine(r) => (true, r.at),
        }
    }

    /// How it is laid out in a list `w` wide.
    fn row(&self, p: &Painter, w: f32, day: Day) -> Row {
        match self {
            Item::Day(h) => {
                let spare = if h.mine { REMOVE_W } else { EVENT_SPARE };
                Row::fit(p, &event_time(&holiday_event(h), day), &h.name, w, spare, &event_style(p))
            }
            Item::Event(_, e) => Row::fit(p, &event_time(e, day), &e.title, w, EVENT_SPARE, &event_style(p)),
            Item::Mine(one) => Row::fit(p, &Row::time(one), &one.what, w, REMOVE_W, &Row::style(p, one)),
        }
    }
}

/// A holiday or lunar day, shown as an all-day event (GenDock).
fn holiday_event(h: &Holiday) -> Event {
    Event { title: h.name.as_str().into(), start: 0, end: 0, all_day: true }
}

/// When an event is, as the day's list says it.
fn event_time(e: &Event, day: Day) -> String {
    let midnight = day.number() * DAY_MIN;
    match () {
        _ if e.all_day => tr("All day").into(),
        _ if e.start < midnight => trf("Until {}", &[&time_of((e.end - midnight).clamp(0, DAY_MIN - 1) as u16)]),
        _ => time_of((e.start - midnight) as u16),
    }
}

fn event_style(p: &Painter) -> TextStyle {
    TextStyle { size: 12.0, weight: 600, color: p.theme.text, ..TextStyle::default() }
}

/// An event: its calendar's colour, when, and what; a long title goes below.
fn draw_event(p: &mut Painter, r: RectF, colour: Rgba, e: &Event, day: Day, row: &Row) {
    let line = RectF { h: ROW_H, ..r };
    p.round_rect(RectF { x: r.x + 5.0, y: line.y + 6.0, w: 3.0, h: r.h - 12.0 }, 1.5, colour);
    let when = event_time(e, day);
    let bold = event_style(p);
    let tw = p.text_width(&when, &bold).ceil() + 1.0;
    p.text(&when, RectF { x: r.x + 20.0, w: tw, ..line }, &bold);
    if row.draw_words(p, r, bold.color) {
        return;
    }
    let x = r.x + 20.0 + tw + 7.0;
    p.text(&e.title, RectF { x, w: r.x + r.w - x, ..line }, &TextStyle { weight: 400, ellipsis: true, ..bold });
}

/// Which of the rows show from `first` on in `room`, as (first, how many).
/// When not all do, `more` is kept free for saying so.
fn fitting(heights: &[f32], first: usize, room: f32, more: f32) -> (usize, usize) {
    if heights.iter().sum::<f32>() <= room {
        return (0, heights.len());
    }
    let fits = |h: &mut f32, row: &f32| {
        *h += row;
        (*h <= room - more).then_some(())
    };
    // The last page is full.
    let last = heights.iter().rev().scan(0.0, fits).count().max(1);
    let first = first.min(heights.len() - last);
    (first, heights[first..].iter().scan(0.0, fits).count().max(1))
}

/// A line of the day's list: on one line, or its words below the time.
struct Row {
    h: f32,
    lines: Option<IDWriteTextLayout>,
}

impl Row {
    fn time(one: &Reminder) -> String {
        time_of(one.at.rem_euclid(DAY_MIN) as u16)
    }

    fn style(p: &Painter, one: &Reminder) -> TextStyle {
        TextStyle { size: 12.0, weight: 600, color: if one.said { p.theme.subtext } else { p.theme.text }, ..TextStyle::default() }
    }

    /// `spare` is what is kept free at the end of the first line.
    fn fit(p: &Painter, when: &str, words: &str, w: f32, spare: f32, bold: &TextStyle) -> Row {
        let soft = TextStyle { weight: 400, ..*bold };
        let used = p.text_width(when, bold) + p.text_width(words, &soft);
        let lines = (used + 28.0 + spare > w).then(|| p.lines(words, w - 24.0, &soft)).flatten();
        let mut m = DWRITE_TEXT_METRICS::default();
        match lines {
            Some(l) if unsafe { l.GetMetrics(&mut m) }.is_ok() => Row { h: ROW_H + m.height.min(WORDS_MOST) + 1.0, lines: Some(l) },
            _ => Row { h: ROW_H, lines: None },
        }
    }

    fn draw(&self, p: &mut Painter, r: RectF, one: &Reminder) {
        let theme = p.theme.clone();
        let line = RectF { h: ROW_H, ..r };
        let (glyph, color) = if one.said { (GLYPH_DONE, theme.subtext) } else { (GLYPH_BELL, theme.accent) };
        p.icon(glyph, RectF { w: 14.0, ..line }, 11.0, color);
        let (time, at) = (Self::style(p, one), Self::time(one));
        let tw = p.text_width(&at, &time).ceil() + 1.0;
        p.text(&at, RectF { x: r.x + 20.0, w: tw, ..line }, &time);
        if !self.draw_words(p, r, time.color) {
            let x = r.x + 20.0 + tw + 7.0;
            p.text(&one.what, RectF { x, w: r.x + r.w - REMOVE_W - x, ..line }, &TextStyle { weight: 400, ..time });
        }
    }

    /// The words below the time; false when they go beside it.
    fn draw_words(&self, p: &mut Painter, r: RectF, color: Rgba) -> bool {
        let Some(l) = &self.lines else { return false };
        p.push_clip(RectF { y: r.y + ROW_H - 4.0, h: r.h - ROW_H + 3.0, ..r });
        p.draw_lines(l, r.x + 20.0, r.y + ROW_H - 4.0, color);
        p.pop_clip();
        true
    }
}

/// Black or white, whichever reads better on the accent.
pub(crate) fn on_accent(c: Rgba) -> Rgba {
    let light = 0.299 * f32::from(c.0) + 0.587 * f32::from(c.1) + 0.114 * f32::from(c.2);
    if light > 140.0 { Rgba(0x10, 0x10, 0x12, 0xFF) } else { Rgba(0xFF, 0xFF, 0xFF, 0xFF) }
}

impl Panel for CalendarPanel {
    fn id(&self) -> PanelId {
        PanelId::Calendar
    }

    fn on_open(&mut self, _ctx: &mut Ctx) {
        self.week_starts = week_start();
        self.wheel = 0;
        self.go_to(Day::today());
        self.remind_lunar(remind::now());
        self.reminders.see();
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {
        self.field.release();
        self.reminders.see();
    }

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        let today = Day::today();
        let left = RectF { w: DAY_W, ..area };
        self.day_area = left;
        self.draw_day(p, RectF { h: DAY_H, ..left }, today);
        let write = RectF { y: left.y + left.h - WRITE_H, h: WRITE_H, ..left };
        let list = RectF { y: left.y + DAY_H, h: left.h - DAY_H - WRITE_H - 6.0, ..left };
        match self.understood(remind::now()) {
            Some((words, good)) => {
                let h = 18.0;
                self.draw_reminders(p, RectF { h: list.h - h, ..list }, hits);
                let color = if good { p.theme.accent } else { p.theme.subtext };
                p.text(&words, RectF { x: list.x + 4.0, y: write.y - h - 3.0, w: list.w - 4.0, h }, &TextStyle { size: 11.5, weight: 600, color, ..TextStyle::default() });
            }
            None => self.draw_reminders(p, list, hits),
        }
        self.draw_write(p, write, hits);
        let right = RectF { x: area.x + DAY_W + GAP, w: area.w - DAY_W - GAP, ..area };
        self.grid_h = (right.h - HEAD_H - 2.0 - NAMES_H).max(1.0);
        if let Some(at) = self.month_pos {
            self.month = month_from(at.round() as i32);
        }
        self.draw_head(p, RectF { h: HEAD_H, ..right }, today, hits);
        self.draw_month(p, RectF { y: right.y + HEAD_H + 2.0, h: right.h - HEAD_H - 2.0, ..right }, today, hits);
    }

    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool {
        let Action::Cal(a) = a else { return false };
        match a {
            CalAction::Move(by) => {
                let slides = (FIRST_MONTH..=LAST_MONTH).contains(&month_number(self.month.moved(*by)));
                if slides && self.grid_h > 1.0 && crate::ui::hover::animations_on() {
                    // Glides there; a second press goes on from where the first is going.
                    self.request = Some(Request::By(*by as f32 * self.grid_h));
                } else {
                    self.month = self.month.moved(*by);
                    self.month_pos = None;
                    self.request = Some(Request::Stop);
                }
            }
            CalAction::Pick(d) => self.go_to(*d),
            CalAction::Today => self.go_to(Day::today()),
            CalAction::Write => self.field.focus(ctx.hwnd),
            CalAction::Remove(at, what) => self.reminders.remove(*at, what),
            CalAction::Forget(name) => self.forget_lunar_day(name),
        }
        true
    }

    fn on_event(&mut self, e: &AppEvent, _ctx: &mut Ctx) -> bool {
        match e {
            AppEvent::ReminderDue => {
                self.remind_lunar(remind::now());
                self.say_due(remind::now())
            }
            AppEvent::CalendarsChanged => true,
            AppEvent::EventSoon { what, at } => {
                self.popups.push(PopupKind::Reminder { what: what.clone(), when: when_text(*at, remind::now()) });
                true
            }
            _ => false,
        }
    }

    fn field(&mut self) -> Option<&mut Field> {
        Some(&mut self.field)
    }

    fn on_char(&mut self, c: char, ctx: &mut Ctx) -> bool {
        if !self.field.active() {
            return false;
        }
        match c {
            '\r' => self.set_reminder(remind::now()),
            '\u{1b}' if self.field.text.is_empty() => self.field.release(),
            c => self.field.on_char(c, ctx.hwnd),
        }
        true
    }

    fn holds_open(&self) -> bool {
        self.field.has_keyboard()
    }

    fn take_popups(&mut self) -> Vec<PopupKind> {
        std::mem::take(&mut self.popups)
    }

    /// One was said that the user may have missed.
    fn strip_indicator(&self) -> Option<StripIndicator> {
        self.reminders.unseen().then_some(StripIndicator { glyph: GLYPH_BELL, color: MISSED, badge: None })
    }

    fn on_hover(&mut self, x: f32, y: f32) {
        self.over_day = self.day_area.contains(x, y);
    }

    fn tick_ms(&self) -> Option<u32> {
        Some(TICK_MS)
    }

    fn smooth_wheel(&self) -> bool {
        true
    }

    fn set_scroll(&mut self, offset: f32) {
        if self.grid_h > 0.0 {
            self.month_pos = Some(FIRST_MONTH as f32 + offset / self.grid_h);
        }
    }

    fn glide_request(&mut self) -> Option<Request> {
        self.request.take()
    }

    /// One notch, one month; touchpads send notches in small pieces. (Over the
    /// months the wheel glides instead, unless animations are off.)
    fn on_wheel(&mut self, delta: i32) -> bool {
        self.wheel += delta;
        let notches = self.wheel / WHEEL_NOTCH;
        self.wheel -= notches * WHEEL_NOTCH;
        if self.over_day {
            self.first = self.first.saturating_add_signed(-notches as isize);
            return notches != 0;
        }
        self.month = self.month.moved(-notches);
        self.month_pos = None;
        notches != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_event_says_when_it_is_on_the_day_shown() {
        let d = Day { year: 2026, month: 12, day: 10 };
        let midnight = d.number() * DAY_MIN;
        let ev = |start: i64, end: i64, all_day| Event { title: "".into(), start, end, all_day };
        assert_eq!(event_time(&ev(midnight, midnight + DAY_MIN, true), d), "All day");
        assert_eq!(event_time(&ev(midnight + 570, midnight + 600, false), d), time_of(570));
        assert_eq!(event_time(&ev(midnight - 60, midnight + 90, false), d), format!("Until {}", time_of(90)));
    }

    #[test]
    fn a_long_event_title_goes_on_below_its_time() {
        let e = |title: &str| Item::Event(Rgba(0, 0, 0, 0xFF), Event { title: title.into(), start: 600, end: 660, all_day: false });
        let mut heights = Vec::new();
        crate::ui::painter::shot::take("event-rows", 196, 60, |p| {
            heights = ["Stand-up", "Assignment 2: compare two sorting algorithms"].map(|t| e(t).row(p, DAY_W, Day::from_number(0)).h).to_vec();
        });
        assert_eq!(heights[0], ROW_H);
        assert!(heights[1] > ROW_H + 20.0, "{heights:?}");
    }

    #[test]
    fn the_wheel_moves_whole_months_and_collects_small_steps() {
        let mut c = CalendarPanel::bare();
        c.month = Month { year: 2026, month: 12 };
        assert!(c.on_wheel(-120));
        assert_eq!(c.month, Month { year: 2027, month: 1 });
        assert!(!c.on_wheel(60));
        assert!(c.on_wheel(60));
        assert_eq!(c.month, Month { year: 2026, month: 12 });
    }

    #[test]
    fn months_are_counted_and_named_back() {
        for (y, m) in [(1990, 1), (2026, 12), (2060, 12)] {
            let month = Month { year: y, month: m };
            assert_eq!(month_from(month_number(month)), month);
        }
        assert_eq!(month_number(Month { year: 2027, month: 1 }), month_number(Month { year: 2026, month: 12 }) + 1);
    }

    #[test]
    fn a_month_that_glides_is_named_by_the_nearest() {
        let mut c = CalendarPanel::bare();
        c.grid_h = 100.0;
        c.set_scroll((month_number(Month { year: 2026, month: 12 }) - FIRST_MONTH) as f32 * 100.0 + 60.0);
        assert_eq!(month_from(c.month_pos.unwrap().round() as i32), Month { year: 2027, month: 1 });
    }

    #[test]
    fn picking_a_neighbouring_months_day_goes_there() {
        let mut c = CalendarPanel::bare();
        c.go_to(Day { year: 2027, month: 1, day: 2 });
        assert_eq!((c.month, c.picked.day), (Month { year: 2027, month: 1 }, 2));
    }

    #[test]
    fn a_reminder_goes_to_its_day_and_words_without_a_time_stay() {
        let now = 20_794 * DAY_MIN + 14 * 60;
        let mut c = CalendarPanel::bare();
        c.picked = Day::from_number(20_794);
        c.field.text = "call mum".into();
        c.set_reminder(now);
        assert_eq!(c.field.text, "call mum");
        c.field.text = "call mum tomorrow 6pm".into();
        c.set_reminder(now);
        assert_eq!((c.field.text.as_str(), c.picked.number()), ("", 20_795));
        assert_eq!(c.reminders.on(c.picked).len(), 1);
    }

    #[test]
    fn a_full_day_scrolls_to_its_last_reminder_and_no_further() {
        assert_eq!(fitting(&[25.0, 25.0], 5, 100.0, 15.0), (0, 2));
        let many = [25.0; 7];
        assert_eq!(fitting(&many, 0, 100.0, 15.0), (0, 3));
        assert_eq!(fitting(&many, 2, 100.0, 15.0), (2, 3));
        assert_eq!(fitting(&many, 99, 100.0, 15.0), (4, 3));
        // Long ones: at least one always shows.
        assert_eq!(fitting(&[25.0, 89.0, 25.0], 1, 80.0, 15.0), (1, 1));
    }

    #[test]
    fn numbers_stay_readable_on_any_accent() {
        assert_eq!(on_accent(Rgba(0x2B, 0xE4, 0xEA, 0xFF)).0, 0x10);
        assert_eq!(on_accent(Rgba(0x10, 0x20, 0x90, 0xFF)).0, 0xFF);
    }

    /// Its other looks: typing with a full day, and an empty day.
    #[test]
    #[ignore = "pictures to look at"]
    fn look_calendar() {
        let small = std::env::var("NP_WIDTH").is_ok_and(|w| w == "520");
        let mut c = CalendarPanel::bare();
        let today = Day::today().number() * DAY_MIN;
        c.reminders.add("Ask the landlord about the broken window in the kitchen", today + 2 * DAY_MIN + 600);
        if small {
            c.picked = Day::from_number(Day::today().number() + 2);
            c.field = Field::typed("");
        } else {
            for (i, what) in ["Stretch", "Ask the landlord about the broken window", "Water the plants", "Call Mum", "Read", "Sleep"].iter().enumerate() {
                c.reminders.add(what, today + i as i64 * 60);
            }
            c.reminders.take_due(today + 100);
            c.field = Field::typed("ask about the broken window in the kitchen tomorrow at 18:30");
        }
        crate::ui::painter::shot::tab(PanelId::Calendar, |p, area, hits| c.draw(p, area, hits));
    }

    #[test]
    #[ignore = "pictures to look at"]
    fn look_calendar_with_events() {
        let mut c = CalendarPanel::bare();
        let today = Day::today().number() * DAY_MIN;
        c.reminders.add("Call Mum", today + 18 * 60);
        let ev = |title: &str, start: i64, len: i64, all_day| Event { title: title.into(), start, end: start + len, all_day };
        feeds::pretend(
            &["Work", "Todoist"],
            vec![
                (0, ev("Stand-up", today + 9 * 60 + 30, 15, false)),
                (0, ev("Design review with the whole team", today + 14 * 60, 60, false)),
                (1, ev("Pay rent", today, DAY_MIN, true)),
                (0, ev("Sync", today + 3 * DAY_MIN + 600, 30, false)),
                (1, ev("Groceries", today + 3 * DAY_MIN, DAY_MIN, true)),
            ],
        );
        crate::ui::painter::shot::tab_as("tab-calendar-events", PanelId::Calendar, |p, area, hits| c.draw(p, area, hits));
    }

    /// The lunar calendar on a December day with a giỗ, and a yearly day being typed.
    #[test]
    #[ignore = "pictures to look at"]
    fn look_calendar_lunar() {
        lunar::set(true, true, &["16/11 Giỗ ông nội".into()]);
        let mut c = CalendarPanel::bare();
        c.go_to(Day { year: 2026, month: 12, day: 24 });
        crate::ui::painter::shot::tab_as("tab-calendar-lunar", PanelId::Calendar, |p, area, hits| c.draw(p, area, hits));
        c.go_to(Day { year: 2027, month: 2, day: 6 });
        c.field = Field::typed("Giỗ bà ngoại 3/2 âm");
        crate::ui::painter::shot::tab_as("tab-calendar-lunar-typed", PanelId::Calendar, |p, area, hits| c.draw(p, area, hits));
    }

    /// A reminder being typed, letter by letter, and then set.
    #[test]
    #[ignore = "for scripts/film.py"]
    fn film_calendar() {
        use crate::ui::painter::shot;
        let text = "call mum tomorrow 6pm";
        let mut c = CalendarPanel::bare();
        for i in 0..=text.len() {
            c.field = Field::typed(&text[..i]);
            shot::tab_as(&format!("film-calendar-{i:03}"), PanelId::Calendar, |p, area, hits| c.draw(p, area, hits));
        }
        c.set_reminder(remind::now());
        shot::tab_as(&format!("film-calendar-{:03}", text.len() + 1), PanelId::Calendar, |p, area, hits| c.draw(p, area, hits));
    }

    #[test]
    #[ignore = "a picture for the README"]
    fn picture_calendar() {
        let mut c = CalendarPanel::bare();
        let today = Day::today().number() * DAY_MIN;
        for (what, day, hour) in [("Water the plants", 0, 19), ("Call Mum", 0, 21), ("Dentist", 3, 10), ("Hand in the report", 8, 9), ("Film night", 12, 20)] {
            c.reminders.add(what, today + day * DAY_MIN + hour * 60);
        }
        crate::ui::painter::shot::tab(PanelId::Calendar, |p, area, hits| c.draw(p, area, hits));
    }
}
