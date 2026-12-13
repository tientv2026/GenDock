//! Gold, exchange rates and fuel in Vietnam, from the sellers themselves:
//! SJC (gold), Vietcombank (rates) and Petrolimex (fuel). Asked only while
//! the Prices tab is open, at most every half hour; nothing is sent but the
//! request. What was seen each day is kept (`data\market.json`) for "since
//! yesterday" and the seven-day line.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::events::{AppEvent, EventSender};
use crate::log;
use crate::net::Net;

pub const GOLD_URL: &str = "https://sjc.com.vn/GoldPrice/Services/PriceService.ashx?method=GetCurrentGoldPricesByBranch&BranchId=1";
pub const RATES_URL: &str = "https://www.vietcombank.com.vn/api/exchangerates?date=";
/// Petrolimex's own price list, as its website asks for it (`__vieapps.prices.fetch`
/// in its `all.js`): base64url of a JSON filter. The site changed these ids in
/// 2026; if fuel stops answering (400), look there for the new ones.
pub const FUEL_URL: &str = "https://portals.petrolimex.com.vn/~apis/portals/cms.item/search?x-request=eyJGaWx0ZXJCeSI6eyJBbmQiOlt7IlN5c3RlbUlEIjp7IkVxdWFscyI6IjY3ODNkYzEyNzFmZjQ0OWU5NWI3NGE5NTIwOTY0MTY5In19LHsiUmVwb3NpdG9yeUlEIjp7IkVxdWFscyI6ImE5NTQ1MWUyM2I0NzRmZTU4ODZiZmI3Y2Y4NDNmNTNjIn19LHsiUmVwb3NpdG9yeUVudGl0eUlEIjp7IkVxdWFscyI6IjM4MDEzNzhmZTFlMDQ1YjFhZmExMGRlN2M1Nzc2MTI0In19LHsiU3RhdHVzIjp7IkVxdWFscyI6IlB1Ymxpc2hlZCJ9fV19LCJTb3J0QnkiOnsiTGFzdE1vZGlmaWVkIjoiRGVzY2VuZGluZyJ9LCJQYWdpbmF0aW9uIjp7IlRvdGFsUmVjb3JkcyI6LTEsIlRvdGFsUGFnZXMiOjAsIlBhZ2VTaXplIjowLCJQYWdlTnVtYmVyIjowfX0";

/// One price. Gold is in million đồng a lượng; rates and fuel in đồng.
#[derive(Clone, Debug, PartialEq)]
pub struct Quote {
    pub name: String,
    pub buy: Option<f64>,
    pub sell: f64,
}

/// What came back; a part that failed is empty, the others still show.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Prices {
    pub gold: Vec<Quote>,
    pub rates: Vec<Quote>,
    pub fuel: Vec<Quote>,
}

/// A number written either way: 26250, "26250.00", "26,250.00", "132,000".
fn number(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => {
            let s = s.trim();
            // "26,250.00": commas group; "132,000": also a group of thousands.
            let plain: String = s.chars().filter(|c| *c != ',').collect();
            plain.parse::<f64>().ok()
        }
        _ => None,
    }
    .filter(|n| n.is_finite() && *n > 0.0)
}

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// SJC's answer: the bars (the first line, "Vàng SJC 1L…") and the first
/// ring of 99.99 ("nhẫn"), in million đồng.
pub fn read_gold(v: &Value) -> Vec<Quote> {
    let Some(rows) = v.get("data").and_then(Value::as_array) else { return Vec::new() };
    let quote = |row: &Value, name: &str| {
        let million = |key: &str| row.get(key).and_then(number).map(|n| n / 1_000_000.0);
        Some(Quote { name: name.into(), buy: million("BuyValue"), sell: million("SellValue")? })
    };
    let bar = rows.iter().find(|r| text(r, "TypeName").contains("SJC")).and_then(|r| quote(r, "SJC"));
    let ring = rows.iter().find(|r| text(r, "TypeName").to_lowercase().contains("nhẫn")).and_then(|r| quote(r, "Nhẫn 9999"));
    bar.into_iter().chain(ring).collect()
}

/// Vietcombank's answer: USD and EUR, bought by transfer and sold.
pub fn read_rates(v: &Value) -> Vec<Quote> {
    let Some(rows) = v.get("Data").and_then(Value::as_array) else { return Vec::new() };
    ["USD", "EUR"]
        .iter()
        .filter_map(|code| {
            let row = rows.iter().find(|r| text(r, "currencyCode").eq_ignore_ascii_case(code))?;
            Some(Quote { name: (*code).into(), buy: row.get("transfer").and_then(number), sell: row.get("sell").and_then(number)? })
        })
        .collect()
}

/// The kinds of fuel shown, by the start of Petrolimex's own names.
/// A word in the title, and the name shown. "Xăng RON 95-III" became
/// "Xăng E10 RON 95-III" in 2026, so titles are searched, not matched at the start.
const FUELS: [(&str, &str); 3] = [("ron 95-iii", "RON 95-III"), ("e5 ron 92", "E5 RON 92"), ("do 0,05s", "DO 0,05S")];

/// Petrolimex's answer: the price in zone 1 (most of the country).
pub fn read_fuel(v: &Value) -> Vec<Quote> {
    let Some(rows) = v.get("Objects").and_then(Value::as_array) else { return Vec::new() };
    FUELS
        .iter()
        .filter_map(|(start, name)| {
            let row = rows.iter().find(|r| text(r, "Title").to_lowercase().contains(start))?;
            Some(Quote { name: (*name).into(), buy: None, sell: row.get("Zone1Price").and_then(number)? })
        })
        .collect()
}

/// Asks all three, each on its own, and answers with `AppEvent::Market`.
pub fn fetch(today: &str, tx: EventSender) {
    let rates_url = format!("{RATES_URL}{today}");
    crate::net::spawn("market", move || {
        let Ok(net) = Net::new() else { return tx.send(AppEvent::Market(Prices::default())) };
        let get = |url: &str, read: fn(&Value) -> Vec<Quote>| match net.json(url) {
            Ok(Some(v)) => read(&v),
            Ok(None) => Vec::new(),
            Err(e) => {
                log::debug(&format!("market: {e}"));
                Vec::new()
            }
        };
        let prices = Prices { gold: get(GOLD_URL, read_gold), rates: get(&rates_url, read_rates), fuel: get(FUEL_URL, read_fuel) };
        tx.send(AppEvent::Market(prices));
    });
}

/// The day's last prices of the three that have a line: SJC, USD, RON 95.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Seen {
    /// Days since 1970.
    pub day: i64,
    pub gold: Option<f64>,
    pub usd: Option<f64>,
    pub fuel: Option<f64>,
}

/// Days of prices kept.
pub const KEEP: usize = 8;

/// The history with today's prices in it, oldest first, at most `KEEP` days.
pub fn remember(mut seen: Vec<Seen>, day: i64, p: &Prices) -> Vec<Seen> {
    let first = |v: &[Quote]| v.first().map(|q| q.sell);
    let mut today = Seen { day, gold: first(&p.gold), usd: first(&p.rates), fuel: first(&p.fuel) };
    seen.retain(|s| s.day <= day);
    if let Some(last) = seen.last().filter(|s| s.day == day) {
        // A part that failed now keeps what it had earlier today.
        today.gold = today.gold.or(last.gold);
        today.usd = today.usd.or(last.usd);
        today.fuel = today.fuel.or(last.fuel);
        seen.pop();
    }
    seen.push(today);
    let extra = seen.len().saturating_sub(KEEP);
    seen.drain(..extra);
    seen
}

/// Since the last day before today that had a price.
pub fn change(seen: &[Seen], pick: fn(&Seen) -> Option<f64>) -> Option<f64> {
    let (today, before) = seen.split_last()?;
    let now = pick(today)?;
    let then = before.iter().rev().find_map(pick)?;
    Some(now - then)
}

/// The values for the line, oldest first.
pub fn line(seen: &[Seen], pick: fn(&Seen) -> Option<f64>) -> Vec<f64> {
    seen.iter().filter_map(pick).collect()
}

/// "152,50" for gold, "26.480" for đồng: as Vietnamese writes numbers.
pub fn vn_number(n: f64, decimals: usize) -> String {
    let s = format!("{:.*}", decimals, n.abs());
    let (int, frac) = s.split_once('.').unwrap_or((&s, ""));
    let mut grouped = String::new();
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            grouped.push('.');
        }
        grouped.push(c);
    }
    let sign = if n < 0.0 && s.chars().any(|c| c.is_ascii_digit() && c != '0') { "-" } else { "" };
    if frac.is_empty() { format!("{sign}{grouped}") } else { format!("{sign}{grouped},{frac}") }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn sjc_gives_bars_and_rings_in_millions() {
        let v = json!({"success": true, "latestDate": "08:35 12/12/2026", "data": [
            {"Id": 1, "TypeName": "Vàng SJC 1L, 10L, 1KG", "BranchName": "Hồ Chí Minh", "Buy": "132,000", "BuyValue": 132000000.0, "Sell": "136,000", "SellValue": 136000000.0},
            {"Id": 2, "TypeName": "Vàng SJC 5 chỉ", "BuyValue": 132000000.0, "SellValue": 136020000.0},
            {"Id": 3, "TypeName": "Vàng nhẫn SJC 99,99% 1 chỉ, 2 chỉ, 5 chỉ", "BuyValue": 126960396.0396, "SellValue": 129500000.0}
        ]});
        let g = read_gold(&v);
        assert_eq!(g[0], Quote { name: "SJC".into(), buy: Some(132.0), sell: 136.0 });
        assert_eq!(g[1].name, "Nhẫn 9999");
        assert!((g[1].sell - 129.5).abs() < 1e-9);
        assert!(read_gold(&json!({"success": false})).is_empty());
    }

    #[test]
    fn vietcombank_gives_usd_and_eur_whichever_way_numbers_are_written() {
        let v = json!({"Count": 3, "Date": "2026-12-13", "Data": [
            {"currencyName": "US DOLLAR", "currencyCode": "USD", "cash": "25840.00", "transfer": "25870.00", "sell": "26250.00"},
            {"currencyName": "EURO", "currencyCode": "EUR", "cash": 27000, "transfer": 27100.5, "sell": "28,760.00"},
            {"currencyCode": "DKK", "cash": "0.00", "transfer": "3900", "sell": "4100"}
        ]});
        let r = read_rates(&v);
        assert_eq!(r[0], Quote { name: "USD".into(), buy: Some(25870.0), sell: 26250.0 });
        assert_eq!(r[1], Quote { name: "EUR".into(), buy: Some(27100.5), sell: 28760.0 });
    }

    #[test]
    fn petrolimex_gives_the_three_fuels_in_zone_one() {
        let v = json!({"Objects": [
            {"Title": "Dầu hỏa 2-K", "Zone1Price": 23440, "Zone2Price": 23900},
            {"Title": "DO 0,05S-II", "Zone1Price": 23800, "Zone2Price": 24270},
            {"Title": "DO 0,001S-V", "Zone1Price": 25900, "Zone2Price": 26410},
            {"Title": "Xăng E5 RON 92-II", "Zone1Price": 17920, "Zone2Price": 18270},
            {"Title": "Xăng E10 RON 95-III", "Zone1Price": 18730, "Zone2Price": 19100},
            {"Title": "Xăng E10 RON 95-V", "Zone1Price": 21030, "Zone2Price": 21450}
        ]});
        let f = read_fuel(&v);
        assert_eq!(f.iter().map(|q| (q.name.as_str(), q.sell)).collect::<Vec<_>>(), [("RON 95-III", 18730.0), ("E5 RON 92", 17920.0), ("DO 0,05S", 23800.0)]);
        // The older title, and a price written as text, still count.
        let old = json!({"Objects": [{"Title": "Xăng RON 95-III", "Zone1Price": "20850"}]});
        assert_eq!(read_fuel(&old)[0].sell, 20850.0);
    }

    fn p(gold: f64, usd: f64) -> Prices {
        Prices { gold: vec![Quote { name: "SJC".into(), buy: None, sell: gold }], rates: vec![Quote { name: "USD".into(), buy: None, sell: usd }], fuel: vec![] }
    }

    #[test]
    fn a_day_is_kept_once_and_old_days_go() {
        let mut seen = Vec::new();
        for day in 0..10 {
            seen = remember(seen, day, &p(150.0 + day as f64, 26000.0));
        }
        assert_eq!(seen.len(), KEEP);
        assert_eq!(seen[0].day, 2);
        // Later the same day: replaced, and a part that failed keeps its value.
        seen = remember(seen, 9, &Prices { gold: vec![], ..p(0.0, 26100.0) });
        assert_eq!(seen.len(), KEEP);
        assert_eq!((seen[7].gold, seen[7].usd), (Some(159.0), Some(26100.0)));
    }

    #[test]
    fn the_change_is_against_the_last_day_with_a_price() {
        let seen = vec![
            Seen { day: 1, gold: Some(150.0), usd: Some(26000.0), fuel: None },
            Seen { day: 2, gold: None, usd: Some(26020.0), fuel: None },
            Seen { day: 3, gold: Some(152.5), usd: Some(26005.0), fuel: None },
        ];
        assert_eq!(change(&seen, |s| s.gold), Some(2.5));
        assert_eq!(change(&seen, |s| s.usd), Some(-15.0));
        assert_eq!(change(&seen, |s| s.fuel), None);
        assert_eq!(change(&seen[..1], |s| s.gold), None, "nothing to compare with yet");
        assert_eq!(line(&seen, |s| s.gold), [150.0, 152.5]);
    }

    #[test]
    fn numbers_are_written_the_vietnamese_way() {
        assert_eq!(vn_number(152.5, 2), "152,50");
        assert_eq!(vn_number(26480.0, 0), "26.480");
        assert_eq!(vn_number(1234567.0, 0), "1.234.567");
        assert_eq!(vn_number(-15.0, 0), "-15");
        assert_eq!(vn_number(0.8, 1), "0,8");
    }
}
