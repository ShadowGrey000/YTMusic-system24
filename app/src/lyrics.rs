//! Optional automatic lyrics lookup using LRCLIB.
//! Runs only when the user enables automatic lyrics outside a private session.
use super::http;
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LyricsResult {
    Synced(String),
    Plain(String),
    NotFound,
}

fn query_path(title: &str, artist: &str, album: &str, duration: Option<u64>) -> String {
    let mut path = format!(
        "/api/get?track_name={}&artist_name={}",
        http::encode(title.trim()),
        http::encode(artist.trim())
    );
    let album = album.trim();
    if !album.is_empty() {
        path.push_str("&album_name=");
        path.push_str(&http::encode(album));
    }
    if let Some(secs) = duration.filter(|&d| (1..=86_400).contains(&d)) {
        path.push_str(&format!("&duration={secs}"));
    }
    path
}

/// Removes what video titles add to a song's name, such as "(Official Video)" or "feat. X".
fn plain_title(title: &str) -> String {
    const EXTRAS: [&str; 10] = [
        "official",
        "video",
        "audio",
        "lyric",
        "visualizer",
        "remaster",
        "feat.",
        "ft.",
        "explicit",
        "4k",
    ];
    let mut out = String::new();
    let mut rest = title;
    while let Some(open) = rest.find(['(', '[']) {
        let Some(length) = rest[open..].find([')', ']']) else { break };
        let close = open + length + 1;
        let group = rest[open..close].to_lowercase();
        let extra = EXTRAS.iter().any(|word| group.contains(word));
        out.push_str(&rest[..if extra { open } else { close }]);
        rest = &rest[close..];
    }
    out.push_str(rest);
    let words = out.split_whitespace().collect::<Vec<_>>().join(" ");
    if words.is_empty() { title.trim().to_owned() } else { words }
}

/// The first of several names, for songs listed under only one of their artists.
fn main_artist(artist: &str) -> &str {
    artist.split([',', '&']).next().unwrap_or(artist).trim()
}

fn from_song(song: &Value) -> LyricsResult {
    let text = |name: &str| {
        song[name].as_str().map(str::trim).filter(|text| !text.is_empty()).map(str::to_owned)
    };
    text("syncedLyrics")
        .map(LyricsResult::Synced)
        .or_else(|| text("plainLyrics").map(LyricsResult::Plain))
        .unwrap_or(LyricsResult::NotFound)
}

fn parse_response(body: &[u8]) -> Result<LyricsResult, String> {
    Ok(from_song(&serde_json::from_slice(body).map_err(|_| "Invalid lyrics response.")?))
}

/// Picks the closest version in length. Timed lyrics of a longer or shorter version drift, so
/// more than three seconds apart only their words are used.
fn best_match(body: &[u8], title: &str, duration: Option<u64>) -> Result<LyricsResult, String> {
    let songs: Value = serde_json::from_slice(body).map_err(|_| "Invalid lyrics response.")?;
    let wanted = plain_title(title).to_lowercase();
    let apart = |song: &Value| {
        duration.map_or(0.0, |d| (song["duration"].as_f64().unwrap_or(f64::MAX) - d as f64).abs())
    };
    let mut close: Vec<&Value> = songs
        .as_array()
        .into_iter()
        .flatten()
        .filter(|song| {
            song["trackName"]
                .as_str()
                .is_some_and(|name| plain_title(name).to_lowercase() == wanted)
        })
        .collect();
    close.sort_by(|a, b| apart(a).total_cmp(&apart(b)));
    let synced = close
        .iter()
        .filter(|song| duration.is_some() && apart(song) <= 3.0)
        .map(|song| from_song(song))
        .find(|lyrics| matches!(lyrics, LyricsResult::Synced(_)));
    let plain = || {
        close.iter().find_map(|song| {
            let text = song["plainLyrics"].as_str()?.trim();
            (!text.is_empty()).then(|| LyricsResult::Plain(text.to_owned()))
        })
    };
    Ok(synced.or_else(plain).unwrap_or(LyricsResult::NotFound))
}

fn fetch(path: &str) -> Result<Option<Vec<u8>>, String> {
    match http::get("lrclib.net", path)? {
        (200, body) => Ok(Some(body)),
        (404, _) => Ok(None),
        (status, _) => Err(format!("LRCLIB returned HTTP {status}.")),
    }
}

pub fn lookup(
    title: &str,
    artist: &str,
    album: &str,
    duration: Option<u64>,
) -> Result<LyricsResult, String> {
    if title.trim().is_empty() || artist.trim().is_empty() {
        return Ok(LyricsResult::NotFound);
    }
    let exact = match fetch(&query_path(title, artist, album, duration))? {
        Some(body) => parse_response(&body)?,
        None => LyricsResult::NotFound,
    };
    if matches!(exact, LyricsResult::Synced(_)) {
        return Ok(exact);
    }
    let search = format!(
        "/api/search?track_name={}&artist_name={}",
        http::encode(&plain_title(title)),
        http::encode(main_artist(artist))
    );
    let found = match fetch(&search)? {
        Some(body) => best_match(&body, title, duration)?,
        None => LyricsResult::NotFound,
    };
    Ok(if matches!(found, LyricsResult::NotFound) { exact } else { found })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_video_titles_but_keeps_real_names() {
        assert_eq!(plain_title("Song (Official Video) [4K]"), "Song");
        assert_eq!(plain_title("Song (feat. Someone)"), "Song");
        assert_eq!(plain_title("(I Can't Get No) Satisfaction"), "(I Can't Get No) Satisfaction");
        assert_eq!(plain_title("(Official Video)"), "(Official Video)");
        assert_eq!(plain_title("Odd (title"), "Odd (title");
        assert_eq!(main_artist("One, Two & Three"), "One");
    }

    #[test]
    fn search_prefers_the_same_version() {
        let body = br#"[
            {"trackName":"Song","duration":260,"syncedLyrics":"[00:01.00]Live","plainLyrics":"Live words"},
            {"trackName":"Other","duration":200,"syncedLyrics":"[00:01.00]Wrong"},
            {"trackName":"Song","duration":201.4,"syncedLyrics":"[00:01.00]Right","plainLyrics":"Right"}]"#;
        let found = |duration| best_match(body, "Song (Official Audio)", duration).unwrap();
        assert_eq!(found(Some(200)), LyricsResult::Synced("[00:01.00]Right".into()));
        assert_eq!(found(Some(300)), LyricsResult::Plain("Live words".into()));
        assert_eq!(best_match(body, "Missing", Some(200)).unwrap(), LyricsResult::NotFound);
    }

    #[test]
    fn encodes_query_safely() {
        let path = query_path("A & B / C?", "Artist + Co", "Album #1", Some(215));
        assert_eq!(
            path,
            "/api/get?track_name=A%20%26%20B%20%2F%20C%3F&artist_name=Artist%20%2B%20Co&album_name=Album%20%231&duration=215"
        );
        assert!(!query_path("Song", "Singer", "", Some(0)).contains("duration="));
    }

    #[test]
    fn parses_synced_plain_and_empty_responses() {
        assert_eq!(
            parse_response(br#"{"syncedLyrics":"[00:10.00]Hello\n","plainLyrics":"Hello"}"#)
                .unwrap(),
            LyricsResult::Synced("[00:10.00]Hello".into())
        );
        assert_eq!(
            parse_response(br#"{"syncedLyrics":null,"plainLyrics":"Hello"}"#).unwrap(),
            LyricsResult::Plain("Hello".into())
        );
        assert_eq!(parse_response(br#"{"instrumental":true}"#).unwrap(), LyricsResult::NotFound);
        assert!(parse_response(b"not json").is_err());
    }
}
