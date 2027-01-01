//! Optional SponsorBlock lookup for parts of a music video that are not music.
use super::{http, secure};
use serde_json::Value;

/// Start and end in seconds.
pub type Segment = (f64, f64);

/// Only the first four characters of the hash are sent, so the server does not learn which
/// video is playing.
fn query(video: &str, extras: bool) -> String {
    let hash = secure::sha256_hex(video.as_bytes());
    let categories = if extras {
        r#"["music_offtopic","sponsor","selfpromo","interaction"]"#
    } else {
        r#"["music_offtopic"]"#
    };
    format!("/api/skipSegments/{}?categories={}", &hash[..4], http::encode(categories))
}

fn parse(body: &[u8], video: &str) -> Result<Vec<Segment>, String> {
    let videos: Value =
        serde_json::from_slice(body).map_err(|_| "Invalid SponsorBlock response.")?;
    let mut found: Vec<Segment> = videos
        .as_array()
        .into_iter()
        .flatten()
        .filter(|item| item["videoID"] == video)
        .flat_map(|item| item["segments"].as_array().into_iter().flatten())
        .filter(|segment| segment["actionType"] == "skip")
        .filter_map(|segment| {
            Some((segment["segment"][0].as_f64()?, segment["segment"][1].as_f64()?))
        })
        .filter(|(start, end)| *start >= 0.0 && end - start >= 1.0)
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    Ok(found)
}

pub fn lookup(video: &str, extras: bool) -> Result<Vec<Segment>, String> {
    match http::get("sponsor.ajay.app", &query(video, extras))? {
        (200, body) => parse(&body, video),
        (404, _) => Ok(Vec::new()),
        (status, _) => Err(format!("SponsorBlock returned HTTP {status}.")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sends_only_a_hash_prefix() {
        let path = query("dQw4w9WgXcQ", false);
        assert!(path.starts_with("/api/skipSegments/5f6b?"), "{path}");
        assert!(!path.contains("dQw4w9WgXcQ") && !path.contains("sponsor"));
        assert!(query("dQw4w9WgXcQ", true).contains("selfpromo"));
    }

    #[test]
    fn keeps_only_usable_parts_of_the_right_video() {
        let body = br#"[
            {"videoID":"other","segments":[{"actionType":"skip","segment":[0,9]}]},
            {"videoID":"mine","segments":[
                {"actionType":"skip","segment":[200,212.5]},
                {"actionType":"skip","segment":[0,12]},
                {"actionType":"mute","segment":[30,40]},
                {"actionType":"skip","segment":[50,50.2]},
                {"actionType":"skip","segment":["x",60]}]}]"#;
        assert_eq!(parse(body, "mine").unwrap(), [(0.0, 12.0), (200.0, 212.5)]);
        assert!(parse(b"<html>", "mine").is_err());
    }
}
