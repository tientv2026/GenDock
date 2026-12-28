//! What's new: every version's notes, as on its release page on GitHub, read
//! from `CHANGELOG.md` (built in, so nothing is fetched). Settings shows
//! them one version at a time.

/// Built in: the release script adds each version's notes on top.
const CHANGELOG: &str = include_str!("../../CHANGELOG.md");

/// A section of a release page that is only links to download, not news.
const DOWNLOADS: &str = "Which file do I need?";

/// One part of a version's notes.
#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    /// A line of words on its own.
    Text(String),
    /// A section: "New", "Fixed".
    Heading(String),
    /// A group inside a section: "Island", "Dock".
    Group(String),
    /// A point, and how deep in a list it is (0 at the left).
    Point(String, u8),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    /// As written: 2026-12-22.
    pub date: String,
    pub blocks: Vec<Block>,
}

/// The versions up to this one, newest first.
pub fn releases() -> Vec<Release> {
    up_to(parse(CHANGELOG), env!("CARGO_PKG_VERSION"))
}

/// Only those not newer than `version`: a build of the coming version's
/// notes before it is out stays quiet about it.
pub fn up_to(all: Vec<Release>, version: &str) -> Vec<Release> {
    let mine = numbers(version);
    all.into_iter().filter(|r| numbers(&r.version) <= mine).collect()
}

fn numbers(v: &str) -> Vec<u32> {
    v.split('.').map(|n| n.trim().parse().unwrap_or(0)).collect()
}

/// The changelog's versions, in the order written. A version starts with
/// `# 1.4.0 (2026-12-22)`; anything before the first is left out.
pub fn parse(text: &str) -> Vec<Release> {
    let mut out: Vec<Release> = Vec::new();
    let mut skipping = false;
    for line in text.lines() {
        if let Some((version, date)) = version_line(line) {
            out.push(Release { version, date, blocks: Vec::new() });
            skipping = false;
            continue;
        }
        let Some(release) = out.last_mut() else { continue };
        if let Some(h) = line.strip_prefix("## ") {
            skipping = plain(h) == DOWNLOADS;
            if !skipping {
                release.blocks.push(Block::Heading(plain(h)));
            }
            continue;
        }
        if skipping {
            continue;
        }
        if let Some(b) = block(line) {
            release.blocks.push(b);
        }
    }
    out
}

fn version_line(line: &str) -> Option<(String, String)> {
    let rest = line.strip_prefix("# ")?;
    let (version, date) = rest.split_once(" (")?;
    let date = date.strip_suffix(')')?;
    let looks = |s: &str, c: char| !s.is_empty() && s.chars().all(|ch| ch.is_ascii_digit() || ch == c);
    (looks(version, '.') && looks(date, '-')).then(|| (version.to_string(), date.to_string()))
}

fn block(line: &str) -> Option<Block> {
    let trimmed = line.trim_start();
    if trimmed.is_empty() || trimmed.starts_with('|') || trimmed.starts_with("<img") {
        return None;
    }
    let indent = line.len() - trimmed.len();
    if let Some(point) = trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")) {
        return Some(Block::Point(plain(point), (indent / 2).min(3) as u8));
    }
    // A bold line of its own names a group; so does a short line ending in ':'.
    let whole_bold = trimmed.len() > 4 && trimmed.starts_with("**") && trimmed.ends_with("**") && !trimmed[2..trimmed.len() - 2].contains("**");
    if whole_bold {
        return Some(Block::Group(plain(trimmed)));
    }
    if trimmed.ends_with(':') && trimmed.len() < 40 {
        return Some(Block::Group(plain(trimmed.trim_end_matches(':'))));
    }
    Some(Block::Text(plain(trimmed)))
}

/// Markdown as plain words: no `**`, no backticks, a link's words only.
pub fn plain(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s.trim();
    while let Some(open) = rest.find('[') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        match after.find("](").and_then(|mid| after[mid + 2..].find(')').map(|end| (mid, mid + 2 + end))) {
            Some((mid, end)) => {
                out.push_str(&after[..mid]);
                rest = &after[end + 1..];
            }
            None => {
                out.push('[');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out.replace("**", "").replace('`', "").replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "# Changelog\n\nIntro words.\n\n# 1.4.1 (2026-12-29)\n\nSoon.\n\n# 1.4.0 (2026-12-22)\n\n**GenDock 1.4.0 is the most stable version so far.**\n\n## Which file do I need?\n| Your PC | Setup |\n|---|---|\n- **Not sure?** Take `GenDock-Setup.exe`.\n\n## New\n**Island**\n- **Clock size**: up to 150%. Thanks @Omer-Gever (#239)\n  - Inside a point\n- See [the wiki](https://example.com/wiki) for more\n\nFixes for the dock:\n- One fix\n\n# 1.0.0 (2026-12-07)\n\nThe first release.\n";

    #[test]
    fn versions_come_with_their_dates_newest_first() {
        let all = parse(SAMPLE);
        let names: Vec<_> = all.iter().map(|r| (r.version.as_str(), r.date.as_str())).collect();
        assert_eq!(names, [("1.4.1", "2026-12-29"), ("1.4.0", "2026-12-22"), ("1.0.0", "2026-12-07")]);
        assert_eq!(all[2].blocks, [Block::Text("The first release.".into())]);
    }

    #[test]
    fn notes_read_as_words_sections_groups_and_points_without_the_downloads() {
        let r = &parse(SAMPLE)[1];
        assert_eq!(
            r.blocks,
            [
                Block::Group("GenDock 1.4.0 is the most stable version so far.".into()),
                Block::Heading("New".into()),
                Block::Group("Island".into()),
                Block::Point("Clock size: up to 150%. Thanks @Omer-Gever (#239)".into(), 0),
                Block::Point("Inside a point".into(), 1),
                Block::Point("See the wiki for more".into(), 0),
                Block::Group("Fixes for the dock".into()),
                Block::Point("One fix".into(), 0),
            ]
        );
    }

    #[test]
    fn a_build_shows_no_version_newer_than_itself() {
        let shown = up_to(parse(SAMPLE), "1.4.0");
        assert_eq!(shown.iter().map(|r| r.version.as_str()).collect::<Vec<_>>(), ["1.4.0", "1.0.0"]);
        assert_eq!(up_to(parse(SAMPLE), "1.10.0").len(), 3, "numbers, not letters: 1.10 is after 1.4");
    }

    #[test]
    fn markdown_turns_into_plain_words() {
        assert_eq!(plain("**Bold** and `code` and [a link](https://x.y/z) & [no link"), "Bold and code and a link & [no link");
        assert_eq!(plain("Fish &amp; chips"), "Fish & chips");
    }

    #[test]
    fn the_built_in_changelog_has_every_release_with_notes() {
        let all = parse(CHANGELOG);
        // GenDock's own notes, from its first release on (GenDock).
        assert!(all.len() >= 3, "{}", all.len());
        assert_eq!(all.last().map(|r| r.version.as_str()), Some("1.2.9"));
        assert!(all.iter().all(|r| !r.blocks.is_empty()), "a version without notes");
        assert!(all.iter().all(|r| !r.blocks.iter().any(|b| matches!(b, Block::Heading(h) if h == DOWNLOADS))));
        // Newest first, and this build's own version is shown.
        let shown = releases();
        assert!(shown.windows(2).all(|w| numbers(&w[0].version) > numbers(&w[1].version)));
        assert!(shown.iter().any(|r| r.version == env!("CARGO_PKG_VERSION")));
    }
}
