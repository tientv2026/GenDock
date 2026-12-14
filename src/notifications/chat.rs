//! Messages from chat apps (GenDock's own): on the island they say who wrote
//! and what, not just the app's name, and stay a little longer to be read.
//! Only what Windows' notification already holds is shown; replying happens
//! in the app, which a click on the popup opens.

/// Chat apps, by a word in their name or app id (lower case).
const CHATS: [&str; 11] = ["zalo", "messenger", "facebook", "telegram", "whatsapp", "viber", "discord", "teams", "skype", "signal", "instagram"];

/// How long a message stays on the island (ms).
pub const SHOWS_MS: u64 = 6000;
/// The most of a message shown.
const MOST_CHARS: usize = 140;

/// Whether the app (its name or its id) is one people chat in.
pub fn is_chat(app: &str, aumid: &str) -> bool {
    let (app, id) = (app.to_lowercase(), aumid.to_lowercase());
    CHATS.iter().any(|c| app.contains(c) || id.contains(c))
}

/// The popup's two lines for a notification: (heading, line under it).
/// A chat's are who wrote and what, with `text` on; otherwise the app and
/// the notification's title, as before.
pub fn popup_lines(app: &str, aumid: &str, title: &str, body: &str, text: bool) -> (String, String) {
    if !is_chat(app, aumid) || title.trim().is_empty() {
        return (app.to_string(), title.to_string());
    }
    if !text {
        return (title.trim().to_string(), app.to_string());
    }
    let first = body.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default();
    let mut said: String = first.chars().take(MOST_CHARS).collect();
    if first.chars().count() > MOST_CHARS {
        said.push('…');
    }
    if said.is_empty() { (title.trim().to_string(), app.to_string()) } else { (title.trim().to_string(), said) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chat_apps_are_known_by_name_or_id() {
        assert!(is_chat("Zalo", ""));
        assert!(is_chat("", "FACEBOOK.317180B0BB486_8xx8rvfyw5nnt!App"));
        assert!(is_chat("Messenger", "msedge"));
        assert!(!is_chat("Outlook", "Microsoft.OutlookForWindows_8wekyb3d8bbwe!App"));
    }

    #[test]
    fn a_message_says_who_wrote_and_what() {
        let (who, what) = popup_lines("Zalo", "", "Chị Hoa", "Shop ơi còn size M không em?\nẢnh", true);
        assert_eq!((who.as_str(), what.as_str()), ("Chị Hoa", "Shop ơi còn size M không em?"));
        // Without the text: who, and from where.
        assert_eq!(popup_lines("Zalo", "", "Chị Hoa", "Shop ơi", false), ("Chị Hoa".into(), "Zalo".into()));
        // Other apps stay as they were.
        assert_eq!(popup_lines("Outlook", "", "Meeting", "at 3", true), ("Outlook".into(), "Meeting".into()));
    }

    #[test]
    fn a_long_message_is_cut() {
        let long = "a".repeat(300);
        let (_, what) = popup_lines("Telegram", "", "Bob", &long, true);
        assert_eq!(what.chars().count(), MOST_CHARS + 1);
        assert!(what.ends_with('…'));
        // An empty body falls back to the app's name.
        assert_eq!(popup_lines("Telegram", "", "Bob", "  ", true).1, "Telegram");
    }
}
