//! A new song whose player still tells the last one's time (#373): some
//! send the new title and length along with the time the last song had come
//! to, and nothing more until the next pause or seek.

use super::MediaSnapshot;
use super::timeline::estimate_position;

/// The title, the length and the time of a new song come this close together.
const TOGETHER_MS: u64 = 2_000;
/// How near the last song's time counts as that time.
const NEAR_MS: u64 = 1_500;
/// A song this new is where it says: starting it over would change little.
const STARTED_MS: u64 = 3_000;

/// What one player told last, to know a time that is the last song's.
#[derive(Default)]
pub struct NewSong {
    last: Option<MediaSnapshot>,
    change: Option<Change>,
}

struct Change {
    /// The last thing told before the title or the length changed.
    before: MediaSnapshot,
    at: u64,
}

fn same_song(a: &MediaSnapshot, b: &MediaSnapshot) -> bool {
    a.title == b.title && a.artist == b.artist
}

impl Change {
    /// Whether `s` is another song with the time of the one before. A title
    /// that changes in one long stream keeps its length, and its time.
    fn carried_over(&self, s: &MediaSnapshot) -> bool {
        let b = &self.before;
        let near = |t: u64| s.position_ms.abs_diff(t) <= NEAR_MS;
        !same_song(b, s)
            && s.duration_ms > 0
            && s.duration_ms != b.duration_ms
            && s.position_ms >= STARTED_MS
            && s.updated_at_ms <= self.at + TOGETHER_MS
            && (near(b.position_ms) || near(estimate_position(b, s.updated_at_ms)))
    }
}

impl NewSong {
    /// `s` as the player told it at `now`, counted from the start of the
    /// song when its time is still the last song's.
    pub fn settle(&mut self, s: MediaSnapshot, now: u64) -> MediaSnapshot {
        let told = MediaSnapshot { art: None, ..s.clone() };
        let changed = self.last.take().filter(|last| !same_song(last, &told) || last.duration_ms != told.duration_ms);
        if let Some(last) = changed {
            let new_song = !same_song(&last, &told);
            self.change = Some(match self.change.take().filter(|c| now.saturating_sub(c.at) <= TOGETHER_MS) {
                Some(c) => Change { at: if new_song { now } else { c.at }, ..c },
                None => Change { before: last, at: now },
            });
        }
        let start = self.change.as_ref().filter(|c| c.carried_over(&told)).map(|c| c.at);
        self.last = Some(told);
        match start {
            Some(at) => MediaSnapshot { position_ms: 0, updated_at_ms: at, ..s },
            None => s,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(title: &str, dur: u64, pos: u64, at: u64) -> MediaSnapshot {
        MediaSnapshot { title: title.into(), playing: true, rate: 1.0, duration_ms: dur, position_ms: pos, updated_at_ms: at, ..Default::default() }
    }

    /// Where the bar is at `now` after each thing told, in order.
    fn shown(list: &[(MediaSnapshot, u64)]) -> Vec<u64> {
        let mut n = NewSong::default();
        list.iter().map(|(s, now)| estimate_position(&n.settle(s.clone(), *now), *now)).collect()
    }

    #[test]
    fn a_new_song_with_the_last_ones_time_starts_at_nought() {
        // Seeked to 2:00, then skipped ten seconds later: the new length
        // with the old time, the new title, and the time run on (#373).
        let got = shown(&[
            (told("A", 200_000, 120_000, 10_000), 10_000),
            (told("A", 180_000, 120_000, 20_000), 20_000),
            (told("B", 180_000, 120_000, 20_000), 20_010),
            (told("B", 180_000, 130_020, 20_020), 20_020),
            (told("B", 180_000, 130_020, 20_020), 60_010),
        ]);
        assert_eq!(got[2..], [0, 10, 40_000]);
    }

    #[test]
    fn the_title_may_come_before_the_length() {
        let got = shown(&[
            (told("A", 200_000, 120_000, 10_000), 10_000),
            (told("B", 200_000, 120_000, 10_000), 20_000),
            (told("B", 180_000, 130_100, 20_100), 20_100),
        ]);
        assert_eq!(got[2], 100);
    }

    #[test]
    fn what_the_player_says_later_is_taken() {
        let start = [(told("A", 200_000, 120_000, 10_000), 10_000), (told("B", 180_000, 130_000, 20_000), 20_000)];
        let after = |s: MediaSnapshot, now: u64| shown(&[start[0].clone(), start[1].clone(), (s, now)])[2];
        assert_eq!(after(told("B", 180_000, 0, 20_500), 20_500), 0, "its own start");
        assert_eq!(after(told("B", 180_000, 90_000, 21_000), 21_000), 90_000, "a seek at once");
        assert_eq!(after(told("B", 180_000, 135_000, 25_000), 25_000), 135_000, "a seek near the old time, later");
    }

    #[test]
    fn songs_that_tell_their_own_time_are_left_alone() {
        let a = || (told("A", 200_000, 120_000, 10_000), 10_000);
        assert_eq!(shown(&[a(), (told("B", 180_000, 0, 20_000), 20_000)])[1], 0);
        assert_eq!(shown(&[a(), (told("B", 180_000, 45_000, 20_000), 20_000)])[1], 45_000, "a video gone on with");
        // The next title in one long mix, and in a stream without an end.
        assert_eq!(shown(&[a(), (told("B", 200_000, 130_000, 20_000), 20_000)])[1], 130_000);
        assert_eq!(shown(&[(told("A", 0, 120_000, 10_000), 10_000), (told("B", 0, 130_000, 20_000), 20_000)])[1], 130_000);
        // The same song, its length told late.
        assert_eq!(shown(&[(told("A", 0, 5_000, 10_000), 10_000), (told("A", 200_000, 5_000, 10_000), 11_000)])[1], 6_000);
    }

    #[test]
    fn skipping_twice_quickly_starts_the_last_song_at_nought() {
        let got = shown(&[
            (told("A", 200_000, 120_000, 10_000), 10_000),
            (told("B", 180_000, 130_000, 20_000), 20_000),
            (told("C", 150_000, 131_000, 21_000), 21_000),
        ]);
        assert_eq!(got[1..], [0, 0]);
    }
}
