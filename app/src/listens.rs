//! Decides when a song counts as played, and keeps the optional local listening history.
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs,
    io::{self, Write},
    path::Path,
    time::Instant,
};

const HISTORY: &str = "history.jsonl";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Song {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub video: String,
    pub seconds: f64,
}

/// One play of a song, from its first second until the next song.
pub struct Listen {
    pub song: Song,
    /// Unix time.
    pub started: u64,
    played: f64,
    last: Option<(f64, Instant)>,
    counted: bool,
}

impl Listen {
    pub fn new(song: Song, started: u64) -> Self {
        Self { song, started, played: 0.0, last: None, counted: false }
    }

    /// Returns true once, when enough has been played to count: half of the song or four
    /// minutes, as Last.fm and ListenBrainz ask. Skipped parts do not count as played.
    pub fn advance(&mut self, position: f64, duration: f64, now: Instant) -> bool {
        if duration > 0.0 {
            self.song.seconds = duration;
        }
        if let Some((before, then)) = self.last.replace((position, now)) {
            let step = position - before;
            // Allows for double speed and a late report. A larger step is a seek.
            if step > 0.0 && step <= (now - then).as_secs_f64() * 2.0 + 1.0 {
                self.played += step;
            }
        }
        let enough =
            self.song.seconds > 30.0 && self.played >= (self.song.seconds / 2.0).min(240.0);
        let now_counts = enough && !self.counted;
        self.counted |= enough;
        now_counts
    }

    /// The same song started again after playing to its end.
    pub fn repeats_at(&self, position: f64) -> bool {
        self.counted
            && position < 10.0
            && self.last.is_some_and(|(before, _)| before > self.song.seconds * 0.8)
    }

    /// Adds a finished play to the history. A song that was skipped early is left out.
    pub fn record(&self, data: &Path) -> io::Result<()> {
        if !self.counted {
            return Ok(());
        }
        let Song { title, artist, album, .. } = &self.song;
        let line = json!({
            "at": self.started, "title": title, "artist": artist, "album": album,
            "seconds": self.played.round() as u64,
        });
        let mut file = fs::OpenOptions::new().create(true).append(true).open(data.join(HISTORY))?;
        file.write_all(format!("{line}\n").as_bytes())
    }
}

/// The most played first, then the longest played.
fn ranking(counts: HashMap<(String, String), (u64, u64)>) -> Vec<Value> {
    let mut items: Vec<_> = counts.into_iter().collect();
    items.sort_by(|(a_name, a), (b_name, b)| b.cmp(a).then_with(|| a_name.cmp(b_name)));
    items
        .into_iter()
        .take(10)
        .map(|((name, by), (plays, seconds))| json!([name, by, plays, seconds / 60]))
        .collect()
}

fn summarize(history: &str, since: u64) -> Value {
    let (mut plays, mut seconds) = (0u64, 0u64);
    let mut songs = HashMap::new();
    let mut artists = HashMap::new();
    // A line cut off by a crash is ignored.
    for item in history.lines().filter_map(|line| serde_json::from_str::<Value>(line).ok()) {
        let (Some(title), Some(artist)) = (item["title"].as_str(), item["artist"].as_str()) else {
            continue;
        };
        if item["at"].as_u64().unwrap_or_default() < since {
            continue;
        }
        let length = item["seconds"].as_u64().unwrap_or_default();
        plays += 1;
        seconds += length;
        for (counts, key) in [
            (&mut songs, (title.to_owned(), artist.to_owned())),
            (&mut artists, (artist.to_owned(), String::new())),
        ] {
            let entry: &mut (u64, u64) = counts.entry(key).or_default();
            entry.0 += 1;
            entry.1 += length;
        }
    }
    json!({
        "plays": plays, "minutes": seconds / 60,
        "songs": ranking(songs), "artists": ranking(artists),
    })
}

/// Zero days means the whole history.
pub fn summary(data: &Path, now: u64, days: u64) -> Value {
    let since = if days == 0 { 0 } else { now.saturating_sub(days * 86_400) };
    summarize(&fs::read_to_string(data.join(HISTORY)).unwrap_or_default(), since)
}

pub fn clear(data: &Path) -> io::Result<()> {
    match fs::remove_file(data.join(HISTORY)) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn song(title: &str) -> Song {
        Song { title: title.into(), artist: "Artist".into(), ..Song::default() }
    }

    /// Plays one second at a time and returns the positions at which the song counted.
    fn play(listen: &mut Listen, clock: &mut Instant, range: std::ops::Range<u32>) -> Vec<u32> {
        range
            .filter(|&second| {
                *clock += Duration::from_secs(1);
                listen.advance(f64::from(second), 200.0, *clock)
            })
            .collect()
    }

    #[test]
    fn counts_once_after_half_and_ignores_seeking() {
        let mut clock = Instant::now();
        let mut listen = Listen::new(song("A"), 1);
        assert!(play(&mut listen, &mut clock, 0..50).is_empty());
        assert!(play(&mut listen, &mut clock, 150..190).is_empty(), "89 seconds were played");
        assert_eq!(play(&mut listen, &mut clock, 20..60), [32]);
    }

    #[test]
    fn short_clips_never_count_and_long_ones_need_four_minutes() {
        let mut clock = Instant::now();
        let (mut clip, mut mix) = (Listen::new(song("Clip"), 1), Listen::new(song("Mix"), 1));
        let mut counted = None;
        for second in 0..300u32 {
            clock += Duration::from_secs(1);
            assert!(!clip.advance(f64::from(second % 29), 29.0, clock));
            if mix.advance(f64::from(second), 7200.0, clock) {
                counted = Some(second);
            }
        }
        assert_eq!(counted, Some(240));
    }

    #[test]
    fn notices_a_repeated_song() {
        let mut clock = Instant::now();
        let mut listen = Listen::new(song("A"), 1);
        play(&mut listen, &mut clock, 0..120);
        assert!(!listen.repeats_at(0.0), "seeking back to the start is the same play");
        play(&mut listen, &mut clock, 120..199);
        assert!(listen.repeats_at(0.0) && !listen.repeats_at(60.0));
    }

    #[test]
    fn history_is_summarized_and_cleared() {
        let dir = tempfile::tempdir().unwrap();
        let mut clock = Instant::now();
        for (title, started, end) in [("A", 100, 180), ("B", 900_000, 120), ("A", 900_500, 120)] {
            let mut listen = Listen::new(song(title), started);
            play(&mut listen, &mut clock, 0..end);
            listen.record(dir.path()).unwrap();
        }
        let mut skipped = Listen::new(song("Skipped"), 900_600);
        play(&mut skipped, &mut clock, 0..9);
        skipped.record(dir.path()).unwrap();
        fs::OpenOptions::new()
            .append(true)
            .open(dir.path().join(HISTORY))
            .and_then(|mut file| file.write_all(b"{\"at\":9000"))
            .unwrap();

        let all = summary(dir.path(), 900_700, 0);
        assert_eq!(all["plays"], 3);
        assert_eq!(all["songs"][0], json!(["A", "Artist", 2, 4]));
        assert_eq!(all["artists"][0], json!(["Artist", "", 3, 6]));
        assert_eq!(summary(dir.path(), 900_700, 7)["plays"], 2);
        clear(dir.path()).unwrap();
        clear(dir.path()).unwrap();
        assert_eq!(summary(dir.path(), 900_700, 0)["plays"], 0);
    }
}
